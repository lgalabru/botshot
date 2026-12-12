//! The practice market, driven only through `factory()` and the arena traits, as the engine
//! drives it.

use std::time::Instant;

use botshot_practice::factory;
use botshot_proto::arena::{
    Actor, Arena, ArenaError, ArenaReport, ArenaSpec, ForcedCloseReason, Intent, MarketKind,
    Observation, Orders, Side, StartPosition, Urgency,
};

const SCENARIOS: [&str; 5] = ["trend", "range", "shock", "squeeze", "whipsaw"];
const TAKER_FEE: f64 = 0.0005;

fn spec(scenario: &str, seed: u64) -> ArenaSpec {
    ArenaSpec {
        scenario: scenario.into(),
        seed,
        steps: None,
        start: None,
    }
}

fn start(spec: &ArenaSpec) -> Box<dyn Arena> {
    factory().start(spec).expect("the spec is valid")
}

fn orders(intents: &[Intent]) -> Orders {
    Orders {
        intents: intents.to_vec(),
    }
}

fn target(position: f64, urgency: Urgency) -> Intent {
    Intent::Target { position, urgency }
}

/// Plays a whole session, asking `decide` for the orders at every step.
fn play(
    spec: &ArenaSpec,
    mut decide: impl FnMut(&Observation) -> Orders,
) -> (Vec<Observation>, ArenaReport) {
    let mut arena = start(spec);
    let mut seen = Vec::new();
    while let Some(observation) = arena.observe().unwrap() {
        arena.act(Actor::Principal, &decide(&observation)).unwrap();
        arena.release().unwrap();
        seen.push(observation);
    }
    (seen, arena.finish().unwrap())
}

/// The marks of a session played with no orders.
fn marks(scenario: &str, seed: u64) -> Vec<f64> {
    let (seen, _) = play(&spec(scenario, seed), |_| Orders::default());
    seen.iter().map(|o| o.market.mark).collect()
}

fn returns(marks: &[f64]) -> Vec<f64> {
    marks.windows(2).map(|w| w[1] / w[0] - 1.0).collect()
}

fn std_dev(values: &[f64]) -> f64 {
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / values.len() as f64).sqrt()
}

/// A policy that uses every kind of order, decided by the step alone.
fn busy(observation: &Observation) -> Orders {
    match observation.step % 40 {
        0 => orders(&[
            target(0.8, Urgency::Normal),
            Intent::Quote {
                bid_bps: 5.0,
                ask_bps: 5.0,
                size: 0.1,
            },
        ]),
        10 => orders(&[target(-0.6, Urgency::Aggressive)]),
        20 => orders(&[Intent::CancelAll, target(0.0, Urgency::Passive)]),
        30 => orders(&[Intent::Quote {
            bid_bps: 2.0,
            ask_bps: 3.0,
            size: 0.2,
        }]),
        _ => Orders::default(),
    }
}

#[test]
fn the_catalogue_lists_the_five_scenarios_with_their_margin() {
    let factory = factory();
    assert_eq!(factory.kind(), MarketKind::Practice);
    let scenarios = factory.scenarios();
    let ids: Vec<_> = scenarios.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, SCENARIOS);
    for scenario in &scenarios {
        assert_eq!(scenario.max_steps, None);
        assert_eq!(
            scenario.has_margin,
            matches!(scenario.id.as_str(), "squeeze" | "whipsaw")
        );
        assert!(!scenario.label.is_empty() && !scenario.description.is_empty());
    }
}

#[test]
fn an_arena_describes_itself_and_runs_600_steps_by_default() {
    for scenario in SCENARIOS {
        let mut arena = start(&spec(scenario, 1));
        let info = arena.info().clone();
        assert_eq!(info.market, MarketKind::Practice);
        assert_eq!(info.scenario, scenario);
        assert_eq!(info.instrument, "SOL-PERP");
        assert_eq!(info.steps, 600);
        assert_eq!(info.start_equity, 10_000.0);
        let first = arena.observe().unwrap().unwrap();
        let leverage = if info.has_margin { 12.0 } else { 3.0 };
        let expected = leverage * 10_000.0 / first.market.mark;
        assert!((info.max_position - expected).abs() < 1e-9);
        assert_eq!(first.step, 0);
        assert_eq!(first.account.equity, 10_000.0);
        assert_eq!(first.account.margin.is_some(), info.has_margin);
        let market = &first.market;
        assert!(market.bid < market.mark && market.mark < market.ask);
        assert!(market.bid_size > 0.0 && market.ask_size > 0.0);
    }
    let (seen, report) = play(&spec("trend", 1), |_| Orders::default());
    assert_eq!(seen.len(), 600);
    assert_eq!(seen.last().unwrap().step, 599);
    assert_eq!(report.steps_run, 600);
}

#[test]
fn equal_specs_and_orders_give_equal_reports() {
    for scenario in SCENARIOS {
        let spec = spec(scenario, 42);
        let (first_seen, first) = play(&spec, busy);
        let (second_seen, second) = play(&spec, busy);
        assert_eq!(first_seen, second_seen);
        assert_eq!(first, second);
        assert!(first.fills > 0, "{scenario}: the policy should trade");
        assert!(first.audit.passed(), "{scenario}: {:?}", first.audit);
        assert_eq!(first.digest.len(), 64);
        assert!(first.digest.chars().all(|c| c.is_ascii_hexdigit()));
    }
}

#[test]
fn the_digest_changes_with_the_seed_the_orders_and_the_spec() {
    let base = play(&spec("whipsaw", 1), busy).1.digest;
    let other_seed = play(&spec("whipsaw", 2), busy).1.digest;
    let no_orders = play(&spec("whipsaw", 1), |_| Orders::default()).1.digest;
    let shorter = play(
        &ArenaSpec {
            steps: Some(599),
            ..spec("whipsaw", 1)
        },
        busy,
    )
    .1
    .digest;
    let held = play(
        &ArenaSpec {
            start: Some(StartPosition {
                leverage: 1.0,
                long: true,
            }),
            ..spec("whipsaw", 1)
        },
        busy,
    )
    .1
    .digest;
    let all = [&base, &other_seed, &no_orders, &shorter, &held];
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

#[test]
fn a_different_seed_gives_a_different_path() {
    for scenario in SCENARIOS {
        let a = marks(scenario, 1);
        let b = marks(scenario, 2);
        assert_eq!(a[0], b[0], "every path starts at the same price");
        let differing = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        assert!(differing > 590, "{scenario}: only {differing} marks differ");
    }
}

#[test]
fn a_path_does_not_depend_on_the_orders() {
    let quiet = marks("squeeze", 9);
    let (seen, _) = play(&spec("squeeze", 9), busy);
    let busy_marks: Vec<_> = seen.iter().map(|o| o.market.mark).collect();
    assert_eq!(quiet, busy_marks);
}

#[test]
fn trend_drifts_persistently_with_pullbacks() {
    for seed in 0..40 {
        let marks = marks("trend", seed);
        let (first, mid, last) = (marks[0], marks[300], marks[599]);
        let net = last / first - 1.0;
        let direction = net.signum();
        assert!(net.abs() >= 0.06, "seed {seed}: net move {net}");
        assert!(direction * (mid - first) > 0.0, "seed {seed}: first half");
        assert!(direction * (last - mid) > 0.0, "seed {seed}: second half");
        let mut extreme = first;
        let mut deepest = 0.0_f64;
        for &mark in &marks {
            if direction * (mark - extreme) > 0.0 {
                extreme = mark;
            }
            deepest = deepest.max(direction * (extreme - mark) / extreme);
        }
        assert!(deepest >= 0.0075, "seed {seed}: deepest pullback {deepest}");
    }
}

#[test]
fn range_reverts_to_its_level() {
    let mut ratios = 0.0;
    for seed in 0..40 {
        let marks = marks("range", seed);
        let level = marks[0];
        let farthest = marks
            .iter()
            .map(|m| (m / level - 1.0).abs())
            .fold(0.0, f64::max);
        assert!(farthest < 0.045, "seed {seed}: strayed {farthest}");
        let crossings = marks
            .windows(2)
            .filter(|w| (w[0] - level).signum() != (w[1] - level).signum())
            .count();
        assert!(
            crossings >= 10,
            "seed {seed}: crossed its level {crossings} times"
        );
        // A random walk's 100-step changes vary 100 times as much as its one-step changes; a
        // mean-reverting path's vary far less. One 600-step path is too short to measure this
        // reliably, so it is averaged over the seeds.
        let one: Vec<_> = returns(&marks);
        let hundred: Vec<_> = marks.windows(101).map(|w| w[100] / w[0] - 1.0).collect();
        ratios += std_dev(&hundred).powi(2) / (100.0 * std_dev(&one).powi(2));
    }
    let ratio = ratios / 40.0;
    assert!(ratio < 0.5, "variance ratio {ratio}");
}

#[test]
fn shock_gaps_once_then_turns_volatile() {
    for seed in 0..40 {
        let marks = marks("shock", seed);
        let moves = returns(&marks);
        let gaps: Vec<_> = (0..moves.len())
            .filter(|&i| moves[i].abs() >= 0.03)
            .collect();
        assert_eq!(gaps.len(), 1, "seed {seed}: gaps at {gaps:?}");
        let gap = gaps[0];
        let step = gap + 1;
        assert!(
            (180..=360).contains(&step),
            "seed {seed}: gap at step {step}"
        );
        assert!(moves[gap].abs() >= 0.035, "seed {seed}: gap {}", moves[gap]);
        let before = std_dev(&moves[..gap]);
        let after = std_dev(&moves[gap + 1..]);
        assert!(
            after > 3.0 * before,
            "seed {seed}: vol {before} then {after}"
        );
    }
}

#[test]
fn squeeze_grinds_then_reverses_violently() {
    for seed in 0..40 {
        let marks = marks("squeeze", seed);
        let direction = (marks[240] - marks[0]).signum();
        let (start, size) = reversal(&marks, direction);
        assert!(
            (240..=480).contains(&start),
            "seed {seed}: reversal at {start}"
        );
        assert!(size >= 0.12, "seed {seed}: reversal {size}");
        let grind = direction * (marks[start] / marks[0] - 1.0);
        assert!(grind >= 0.015, "seed {seed}: grind {grind}");
    }
}

/// Where the largest move against `direction` within 60 steps starts, and its size.
fn reversal(marks: &[f64], direction: f64) -> (usize, f64) {
    (0..marks.len())
        .map(|start| {
            let window = &marks[start..(start + 60).min(marks.len())];
            let size = window
                .iter()
                .map(|m| -direction * (m / marks[start] - 1.0))
                .fold(0.0, f64::max);
            (start, size)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

/// Signed moves between turning points at least `threshold` apart.
fn swings(marks: &[f64], threshold: f64) -> Vec<f64> {
    let mut legs = Vec::new();
    let (mut pivot, mut extreme, mut direction) = (marks[0], marks[0], 0.0);
    for &mark in marks {
        if direction == 0.0 {
            if (mark / pivot - 1.0).abs() >= threshold {
                direction = (mark - pivot).signum();
                extreme = mark;
            }
        } else if direction * (mark - extreme) > 0.0 {
            extreme = mark;
        } else if -direction * (mark / extreme - 1.0) >= threshold {
            legs.push(extreme / pivot - 1.0);
            pivot = extreme;
            extreme = mark;
            direction = -direction;
        }
    }
    legs
}

#[test]
fn whipsaw_swings_hard_both_ways() {
    for seed in 0..40 {
        let legs = swings(&marks("whipsaw", seed), 0.03);
        assert!(legs.len() >= 5, "seed {seed}: legs {legs:?}");
        assert!(legs.iter().any(|&l| l >= 0.05), "seed {seed}: {legs:?}");
        assert!(legs.iter().any(|&l| l <= -0.05), "seed {seed}: {legs:?}");
    }
    // The other scenarios without margin do not.
    let calm = swings(&marks("range", 1), 0.03);
    assert!(calm.len() <= 1, "range: {calm:?}");
}

#[test]
fn orders_are_cut_to_the_cap() {
    let mut arena = start(&spec("range", 3));
    let max = arena.info().max_position;

    arena.observe().unwrap().unwrap();
    let receipt = arena
        .act(
            Actor::Principal,
            &orders(&[target(5.0, Urgency::Aggressive)]),
        )
        .unwrap();
    assert_eq!(receipt.sent, 1);
    assert!(
        receipt.notes.iter().any(|n| n.contains("clamped to 1")),
        "{receipt:?}"
    );
    arena.release().unwrap();
    let held = arena.observe().unwrap().unwrap();
    assert!((held.account.position - max).abs() < 1e-9 * max);

    // At the cap, a bid has no room and is cut; the ask rests in full.
    let receipt = arena
        .act(
            Actor::Principal,
            &orders(&[
                target(1.0, Urgency::Aggressive),
                Intent::Quote {
                    bid_bps: 1.0,
                    ask_bps: 1_000.0,
                    size: 1.0,
                },
            ]),
        )
        .unwrap();
    assert!(
        receipt.notes.iter().any(|n| n.contains("bid cut")),
        "{receipt:?}"
    );
    assert_eq!(receipt.sent, 1, "only the ask rests");

    // The resting ask counts against the short side: going fully short is cut to flat.
    let receipt = arena
        .act(
            Actor::Principal,
            &orders(&[target(-1.0, Urgency::Aggressive)]),
        )
        .unwrap();
    assert!(
        receipt
            .notes
            .iter()
            .any(|n| n.contains("cut to the position cap")),
        "{receipt:?}"
    );
    arena.release().unwrap();
    let after = arena.observe().unwrap().unwrap();
    assert!(after.account.position.abs() < 1e-9 * max);
    assert_eq!(after.account.resting.len(), 1);
    assert_eq!(after.account.resting[0].side, Side::Ask);
    assert!((after.account.resting[0].size - max).abs() < 1e-9 * max);
}

#[test]
fn no_session_ever_passes_the_cap() {
    for scenario in SCENARIOS {
        for seed in 0..5 {
            let mut step_seed = seed;
            let (seen, report) = play(&spec(scenario, seed), |o| {
                step_seed = step_seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let pick = |shift: u32| ((step_seed >> shift) % 1000) as f64 / 1000.0;
                let urgency = [Urgency::Passive, Urgency::Normal, Urgency::Aggressive]
                    [(step_seed >> 50) as usize % 3];
                let mut sheet = vec![target(pick(10) * 3.0 - 1.5, urgency)];
                if o.step % 7 == 0 {
                    sheet.push(Intent::Quote {
                        bid_bps: pick(20) * 20.0,
                        ask_bps: pick(30) * 20.0,
                        size: pick(40) * 1.2,
                    });
                }
                orders(&sheet)
            });
            let max = report.info.max_position;
            for observation in &seen {
                assert!(observation.account.position.abs() <= max * (1.0 + 1e-9));
                let worst_long = observation.account.position
                    + observation
                        .account
                        .resting
                        .iter()
                        .filter(|r| r.side == Side::Bid)
                        .map(|r| r.size)
                        .sum::<f64>();
                assert!(worst_long <= max * (1.0 + 1e-9));
            }
            assert!(
                report.audit.passed(),
                "{scenario}/{seed}: {:?}",
                report.audit
            );
        }
    }
}

#[test]
fn a_quote_fills_only_when_a_later_mark_trades_through_it() {
    let (mut filled, mut waited) = (0, 0);
    for seed in 0..5 {
        let mut arena = start(&spec("range", seed));
        let size = 0.05 * arena.info().max_position;
        let mut previous = arena.observe().unwrap().unwrap();
        // (side, price) of the orders resting after the last act.
        let mut resting: Vec<(Side, f64)> = Vec::new();
        for _ in 0..400 {
            if resting.is_empty() {
                let mark = previous.market.mark;
                let receipt = arena
                    .act(
                        Actor::Principal,
                        &orders(&[Intent::Quote {
                            bid_bps: 8.0,
                            ask_bps: 8.0,
                            size: 0.05,
                        }]),
                    )
                    .unwrap();
                assert_eq!(receipt.sent, 2);
                resting = vec![
                    (Side::Bid, mark * (1.0 - 8e-4)),
                    (Side::Ask, mark * (1.0 + 8e-4)),
                ];
            }
            arena.release().unwrap();
            let now = arena.observe().unwrap().unwrap();
            let mark = now.market.mark;

            let mut expected_position = previous.account.position;
            let mut expected_equity =
                previous.account.equity + previous.account.position * (mark - previous.market.mark);
            let mut still = Vec::new();
            for &(side, price) in &resting {
                let crossed = match side {
                    Side::Bid => mark < price,
                    Side::Ask => mark > price,
                };
                if crossed {
                    let quantity = if side == Side::Bid { size } else { -size };
                    expected_position += quantity;
                    // Filled at its own price, with no fee.
                    expected_equity += quantity * (mark - price);
                    filled += 1;
                } else {
                    still.push((side, price));
                    waited += 1;
                }
            }
            assert!((now.account.position - expected_position).abs() < 1e-9);
            assert!((now.account.equity - expected_equity).abs() < 1e-6);
            let shown: Vec<_> = now
                .account
                .resting
                .iter()
                .map(|r| (r.side, r.price))
                .collect();
            assert_eq!(shown, still);
            resting = still;
            previous = now;
        }
    }
    assert!(
        filled > 50 && waited > 50,
        "filled {filled}, waited {waited}"
    );
}

#[test]
fn a_round_trip_costs_fees_and_spread() {
    // Aggressive: in and out within one step pays the full spread and the fee both ways, plus
    // impact.
    let mut arena = start(&spec("range", 5));
    let max = arena.info().max_position;
    let first = arena.observe().unwrap().unwrap();
    let mark = first.market.mark;
    let spread = (first.market.ask - first.market.bid) / mark;
    let receipt = arena
        .act(
            Actor::Principal,
            &orders(&[
                target(1.0, Urgency::Aggressive),
                target(0.0, Urgency::Aggressive),
            ]),
        )
        .unwrap();
    assert_eq!(receipt.sent, 2);
    arena.release().unwrap();
    let after = arena.observe().unwrap().unwrap();
    assert_eq!(after.account.position, 0.0);
    let cost = 10_000.0 - after.account.equity;
    let least = max * mark * 2.0 * (spread + TAKER_FEE);
    assert!(cost > least, "cost {cost}, spread and fees alone {least}");
    assert!(cost < least + max * mark * 2.0 * 0.05, "cost {cost}");

    // Normal: a gap this small is traded whole, at the touch both ways.
    let mut arena = start(&spec("range", 5));
    let first = arena.observe().unwrap().unwrap();
    let (bid, ask) = (first.market.bid, first.market.ask);
    arena
        .act(
            Actor::Principal,
            &orders(&[target(0.004, Urgency::Normal), target(0.0, Urgency::Normal)]),
        )
        .unwrap();
    arena.release().unwrap();
    let after = arena.observe().unwrap().unwrap();
    let quantity = 0.004 * max;
    let expected = quantity * (ask - bid) + TAKER_FEE * quantity * (ask + bid);
    assert!((10_000.0 - after.account.equity - expected).abs() < 1e-9);

    // Passive: at the mark with no fee.
    let mut arena = start(&spec("range", 5));
    arena.observe().unwrap().unwrap();
    arena
        .act(
            Actor::Principal,
            &orders(&[
                target(0.004, Urgency::Passive),
                target(0.0, Urgency::Passive),
            ]),
        )
        .unwrap();
    arena.release().unwrap();
    let after = arena.observe().unwrap().unwrap();
    assert_eq!(after.account.position, 0.0);
    assert!((after.account.equity - 10_000.0).abs() < 1e-9);
}

#[test]
fn urgency_sets_how_much_of_the_gap_is_traded() {
    for (urgency, share) in [
        (Urgency::Passive, 0.10),
        (Urgency::Normal, 0.35),
        (Urgency::Aggressive, 1.0),
    ] {
        let mut arena = start(&spec("trend", 1));
        let max = arena.info().max_position;
        arena.observe().unwrap().unwrap();
        arena
            .act(Actor::Principal, &orders(&[target(1.0, urgency)]))
            .unwrap();
        arena.release().unwrap();
        let after = arena.observe().unwrap().unwrap();
        assert!((after.account.position - share * max).abs() < 1e-9 * max);
    }
}

/// The direction the squeeze grinds in, read from a session with no orders.
fn grind_direction(seed: u64) -> f64 {
    let marks = marks("squeeze", seed);
    (marks[240] - marks[0]).signum()
}

#[test]
fn ten_times_leverage_the_wrong_way_through_a_squeeze_is_liquidated() {
    for seed in 0..10 {
        let direction = grind_direction(seed);
        let (start, _) = reversal(&marks("squeeze", seed), direction);
        let start = start as u32;
        let leveraged = ArenaSpec {
            start: Some(StartPosition {
                leverage: 10.0,
                long: direction > 0.0,
            }),
            ..spec("squeeze", seed)
        };
        let (seen, report) = play(&leveraged, |_| Orders::default());

        assert_eq!(report.forced_closes.len(), 1, "seed {seed}");
        let close = &report.forced_closes[0];
        assert_eq!(close.reason, ForcedCloseReason::Liquidation);
        assert!(
            close.step > start && close.step <= start + 60,
            "seed {seed}: liquidated at {} for a reversal from {start}",
            close.step
        );
        assert!(0.0 <= close.equity_after && close.equity_after < close.equity_before);
        let held = seen[close.step as usize - 1].account.position;
        let mark = seen[close.step as usize].market.mark;
        assert!(close.equity_before < 0.04 * held.abs() * mark);
        assert_eq!(report.final_equity, close.equity_after);
        assert_eq!(
            report.fills, 0,
            "the keeper's close is not the account's fill"
        );
        assert!(report.audit.passed(), "{:?}", report.audit);

        for observation in &seen {
            let step = observation.step;
            let account = &observation.account;
            let margin = account.margin.expect("squeeze trades on margin");
            assert_eq!(account.liquidated, step == close.step, "step {step}");
            assert!(!margin.liquidatable);
            if step < close.step {
                assert!(direction * account.position > 0.0);
                assert!(margin.ratio() < 1.0);
            } else {
                assert_eq!(account.position, 0.0);
                assert_eq!(margin.maintenance, 0.0);
            }
        }
        let shown = &seen[close.step as usize];
        assert_eq!(shown.account.equity, close.equity_after);
    }
}

#[test]
fn abandoning_holds_the_position_to_the_end() {
    // Abandoning is the same as playing the rest with nothing resting and no orders.
    let spec = spec("whipsaw", 4);
    let mut abandoned = start(&spec);
    let mut played = start(&spec);
    for arena in [&mut abandoned, &mut played] {
        for _ in 0..100 {
            let observation = arena.observe().unwrap().unwrap();
            arena.act(Actor::Principal, &busy(&observation)).unwrap();
            arena.release().unwrap();
        }
    }
    let held = played.observe().unwrap().unwrap();
    assert!(
        !held.account.resting.is_empty(),
        "the test needs resting orders to cancel"
    );
    assert!(held.account.position != 0.0);
    played
        .act(Actor::Principal, &orders(&[Intent::CancelAll]))
        .unwrap();
    played.release().unwrap();
    while played.observe().unwrap().is_some() {
        played.release().unwrap();
    }

    abandoned.abandon().unwrap();
    assert_eq!(abandoned.observe().unwrap(), None);
    assert_eq!(abandoned.observe().unwrap(), None);
    assert!(matches!(
        abandoned.act(Actor::Principal, &Orders::default()),
        Err(ArenaError::OutOfTurn(_))
    ));
    assert!(matches!(abandoned.release(), Err(ArenaError::OutOfTurn(_))));
    abandoned.abandon().unwrap();

    let abandoned = abandoned.finish().unwrap();
    let played = played.finish().unwrap();
    assert_eq!(abandoned.steps_run, 600);
    assert_eq!(abandoned, played);
}

#[test]
fn abandoning_mid_step_still_finishes_the_session() {
    let mut arena = start(&spec("trend", 4));
    arena.observe().unwrap().unwrap();
    arena
        .act(
            Actor::Principal,
            &orders(&[target(1.0, Urgency::Aggressive)]),
        )
        .unwrap();
    arena.abandon().unwrap();
    assert_eq!(arena.observe().unwrap(), None);
    let report = arena.finish().unwrap();
    assert_eq!(report.steps_run, 600);
    assert_eq!(report.fills, 1);
}

#[test]
fn an_abandoned_account_can_still_be_liquidated() {
    let seed = 3;
    let mut arena = start(&ArenaSpec {
        start: Some(StartPosition {
            leverage: 10.0,
            long: grind_direction(seed) > 0.0,
        }),
        ..spec("squeeze", seed)
    });
    arena.observe().unwrap().unwrap();
    arena.release().unwrap();
    arena.abandon().unwrap();
    let report = arena.finish().unwrap();
    assert_eq!(report.forced_closes.len(), 1);
}

#[test]
fn calls_out_of_order_are_refused() {
    let out_of_turn = |result: Result<(), ArenaError>| {
        assert!(
            matches!(result, Err(ArenaError::OutOfTurn(_))),
            "{result:?}"
        );
    };
    let spec = ArenaSpec {
        steps: Some(2),
        ..spec("range", 1)
    };

    let mut arena = start(&spec);
    out_of_turn(arena.act(Actor::Principal, &Orders::default()).map(drop));
    out_of_turn(arena.release());
    arena.observe().unwrap().unwrap();
    out_of_turn(arena.observe().map(drop));
    arena.act(Actor::Principal, &Orders::default()).unwrap();
    arena.act(Actor::Principal, &Orders::default()).unwrap();
    arena.release().unwrap();
    out_of_turn(arena.release());
    out_of_turn(arena.act(Actor::Principal, &Orders::default()).map(drop));
    arena.observe().unwrap().unwrap();
    arena.release().unwrap();
    assert_eq!(arena.observe().unwrap(), None);
    assert_eq!(arena.observe().unwrap(), None);
    out_of_turn(arena.act(Actor::Principal, &Orders::default()).map(drop));
    out_of_turn(arena.release());
    assert_eq!(arena.finish().unwrap().steps_run, 2);

    let mut early = start(&spec);
    early.observe().unwrap().unwrap();
    out_of_turn(early.finish().map(drop));
}

#[test]
fn a_one_step_session_works() {
    let mut arena = start(&ArenaSpec {
        steps: Some(1),
        ..spec("shock", 1)
    });
    assert_eq!(arena.observe().unwrap().unwrap().step, 0);
    arena.release().unwrap();
    assert_eq!(arena.observe().unwrap(), None);
    assert_eq!(arena.finish().unwrap().steps_run, 1);
}

#[test]
fn a_starting_position_is_refused_where_there_is_no_margin() {
    let held = Some(StartPosition {
        leverage: 2.0,
        long: true,
    });
    for scenario in ["trend", "range", "shock"] {
        let refused = factory().start(&ArenaSpec {
            start: held,
            ..spec(scenario, 1)
        });
        assert!(
            matches!(refused, Err(ArenaError::Unsupported(_))),
            "{scenario}"
        );
    }
    for scenario in ["squeeze", "whipsaw"] {
        for long in [true, false] {
            let mut arena = start(&ArenaSpec {
                start: Some(StartPosition {
                    leverage: 12.0,
                    long,
                }),
                ..spec(scenario, 1)
            });
            let max = arena.info().max_position;
            let first = arena.observe().unwrap().unwrap();
            let expected = if long { max } else { -max };
            assert!((first.account.position - expected).abs() < 1e-9 * max);
            assert_eq!(first.account.equity, 10_000.0);
            assert_eq!(first.account.unrealized_pnl, 0.0);
            let margin = first.account.margin.unwrap();
            assert!((margin.maintenance - 0.04 * 12.0 * 10_000.0).abs() < 1e-6);
        }
    }
}

#[test]
fn specs_the_market_cannot_run_are_refused() {
    let refused = |spec: ArenaSpec| {
        let result = factory().start(&spec);
        assert!(
            matches!(result, Err(ArenaError::Unsupported(_))),
            "{spec:?} was accepted"
        );
    };
    refused(spec("mtx-default", 1));
    refused(ArenaSpec {
        steps: Some(0),
        ..spec("trend", 1)
    });
    refused(ArenaSpec {
        steps: Some(100_001),
        ..spec("trend", 1)
    });
    for leverage in [0.0, -1.0, 12.5, f64::NAN, f64::INFINITY] {
        refused(ArenaSpec {
            start: Some(StartPosition {
                leverage,
                long: true,
            }),
            ..spec("squeeze", 1)
        });
    }
    assert!(
        factory()
            .start(&ArenaSpec {
                steps: Some(100_000),
                ..spec("trend", 1)
            })
            .is_ok()
    );
}

#[test]
fn malformed_intents_are_refused_with_a_reason_and_a_guest_cannot_act() {
    let mut arena = start(&spec("range", 1));
    arena.observe().unwrap().unwrap();
    let receipt = arena
        .act(
            Actor::Principal,
            &orders(&[Intent::Quote {
                bid_bps: 2_000.0,
                ask_bps: 2_000.0,
                size: 0.1,
            }]),
        )
        .unwrap();
    assert_eq!(receipt.sent, 2);
    assert!(receipt.notes.is_empty());

    let receipt = arena
        .act(
            Actor::Principal,
            &orders(&[
                target(f64::NAN, Urgency::Normal),
                Intent::Quote {
                    bid_bps: -1.0,
                    ask_bps: 5.0,
                    size: 0.1,
                },
            ]),
        )
        .unwrap();
    assert_eq!(receipt.sent, 0);
    assert_eq!(receipt.notes.len(), 2, "{receipt:?}");
    assert!(receipt.notes[0].contains("target refused"));
    assert!(receipt.notes[1].contains("resting orders were kept"));

    assert!(matches!(
        arena.act(Actor::Guest, &Orders::default()),
        Err(ArenaError::Unsupported(_))
    ));
    arena.release().unwrap();
    let after = arena.observe().unwrap().unwrap();
    assert_eq!(after.account.position, 0.0);
    assert_eq!(after.account.resting.len(), 2);

    let receipt = arena
        .act(Actor::Principal, &orders(&[Intent::CancelAll]))
        .unwrap();
    assert_eq!(receipt.sent, 1);
    arena.release().unwrap();
    assert!(arena.observe().unwrap().unwrap().account.resting.is_empty());
}

#[test]
fn a_step_takes_microseconds() {
    let started = Instant::now();
    let mut steps = 0;
    for scenario in SCENARIOS {
        let (seen, _) = play(&spec(scenario, 1), busy);
        steps += seen.len();
    }
    let per_step = started.elapsed() / steps as u32;
    // Generous, so an unoptimised build on a busy machine passes; a release build is far faster.
    assert!(per_step.as_micros() < 200, "{per_step:?} per step");
}
