//! Pick-Off on the kit's test host: the quote rule, the posting rotation, the lottery, the flow
//! bonus, every action's errors, the late-answer rule, and whole stages with the real ONNX
//! runner behind the kit's `Loader`.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use botshot_exchange::Side;
use botshot_kit::testing::{MatchRun, StageRun, TestMatch};
use botshot_kit::{
    Actor, CheckStatus, EntryDraft, ErrorCode, FileData, Layout, Loader, Policy, PolicyError, Rng,
    Viewer,
};
use botshot_proto::policy::PolicyError as RunnerError;
use serde_json::{Value, json};

use super::PickOff;
use super::house::HOUSES;
use super::market::{Engine, Intent, LAYOUT, MakerSeed, clamp_quote};
use super::schedule;
use super::settings::{Rules, preset_rules};

// ---- A loader over the real runner ----------------------------------------------------------

/// The ONNX runner, as the server gives it, except that every deadline is long: a debug
/// build's slow calls never turn into faults, so a run depends only on its inputs.
struct Runner;

const STEADY: Duration = Duration::from_secs(10);

struct Model(botshot_runner::OnnxModel);

impl Policy for Model {
    fn call(&mut self, input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        self.0.call(input).map_err(|error| match error {
            RunnerError::Late { limit_ms } => PolicyError::Late { limit_ms },
            RunnerError::Invalid(detail) => PolicyError::Invalid(detail),
            RunnerError::Failed(detail) => PolicyError::Failed(detail),
        })
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

impl Loader for Runner {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Err("Pick-Off loads only maker/1 models".into())
    }

    fn qualify(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err("Pick-Off loads only maker/1 models".into())
    }

    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        _deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        botshot_runner::load_layout(bytes, layout, STEADY)
            .map(|model| Box::new(Model(model)) as Box<dyn Policy>)
            .map_err(|error| error.to_string())
    }

    fn qualify_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        _deadline: Duration,
    ) -> Result<String, String> {
        botshot_runner::qualify_layout(bytes, layout, STEADY)
            .map(|q| format!("{} calls answered", q.calls))
            .map_err(|error| error.to_string())
    }
}

/// A loader whose every qualification is late, for the `slow` check.
struct Slow;

impl Loader for Slow {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Runner.load(bytes, deadline)
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        Runner.qualify(bytes, deadline)
    }

    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        Runner.load_layout(bytes, layout, deadline)
    }

    fn qualify_layout(
        &self,
        _bytes: &[u8],
        _layout: &Layout,
        deadline: Duration,
    ) -> Result<String, String> {
        Err(format!("no answer within {} µs", deadline.as_micros()))
    }
}

/// The runner on a machine that stalls once: the first qualification run has a late call.
struct StallsOnce(std::sync::atomic::AtomicUsize);

impl Loader for StallsOnce {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Runner.load(bytes, deadline)
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        Runner.qualify(bytes, deadline)
    }

    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        Runner.load_layout(bytes, layout, deadline)
    }

    fn qualify_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<String, String> {
        if self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            return Err(format!(
                "qualification call 66 of 300 gave no action: no answer within {} µs",
                deadline.as_micros()
            ));
        }
        Runner.qualify_layout(bytes, layout, deadline)
    }
}

// ---- Policies for the engine's own tests -------------------------------------------------

/// The same action every call.
struct Fixed([f32; 4]);

impl Policy for Fixed {
    fn call(&mut self, _input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        Ok(self.0.to_vec())
    }

    fn reset(&mut self) {}
}

/// An action per call from a closure of the call number.
struct Script<F: FnMut(u64) -> Result<Vec<f32>, PolicyError> + Send>(u64, F);

impl<F: FnMut(u64) -> Result<Vec<f32>, PolicyError> + Send> Policy for Script<F> {
    fn call(&mut self, _input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        self.0 += 1;
        (self.1)(self.0)
    }

    fn reset(&mut self) {}
}

/// Offsets in ticks as an action, with full size both sides.
fn ticks(bid: i64, ask: i64) -> [f32; 4] {
    [bid as f32 / 40.0, ask as f32 / 40.0, 1.0, 1.0]
}

fn seed(n: usize, policy: Box<dyn Policy>) -> MakerSeed {
    MakerSeed {
        seat_id: format!("s{}", n + 1),
        name: format!("Maker {}", n + 1),
        policy: Some(policy),
    }
}

fn quick() -> Rules {
    preset_rules("quick_test").unwrap()
}

/// An engine of fixed makers and no backfill.
fn engine(rules: Rules, actions: &[[f32; 4]]) -> Engine {
    let seeds = actions
        .iter()
        .enumerate()
        .map(|(n, a)| seed(n, Box::new(Fixed(*a))))
        .collect();
    Engine::new(
        Rules {
            backfill_target: 0,
            ..rules
        },
        7,
        seeds,
    )
}

fn run_to_trading(e: &mut Engine) {
    while e.step <= e.rules.warmup_steps() {
        e.step();
    }
}

fn assert_ledger(e: &Engine) {
    assert!(
        e.ledger.ok,
        "the ledger broke at step {}: {:?}",
        e.step, e.ledger
    );
    assert_eq!(e.ledger.cash_sum, 0);
    assert_eq!(e.ledger.positions_net, 0);
    assert_eq!(e.ledger.zero_sum, 0);
}

// ---- The quote rule -----------------------------------------------------------------------

#[test]
fn an_action_becomes_offsets_and_sizes_by_the_page_rule() {
    let r = quick();
    let i = Intent::from_action(&r, &[0.025, 0.75, 1.0, -1.0]).unwrap();
    assert_eq!((i.d_bid, i.d_ask, i.bid_size, i.ask_size), (1, 30, 50, 5));
    // Offsets clamp to -max_skew..max_offset, sizes to min..max quote.
    let i = Intent::from_action(&r, &[-3.0, 9.0, 0.0, -0.99]).unwrap();
    assert_eq!((i.d_bid, i.d_ask), (-10, 40));
    assert_eq!((i.bid_size, i.ask_size), (25, 5));
    // A quote narrower than min_width moves the ask out.
    let i = Intent::from_action(&r, &[0.0, 0.0, 0.0, 0.0]).unwrap();
    assert_eq!((i.d_bid, i.d_ask), (0, 2));
    let i = Intent::from_action(&r, &[-0.25, 0.0, 0.0, 0.0]).unwrap();
    assert_eq!((i.d_bid, i.d_ask), (-10, 12));
    // Not finite, or the wrong length: no intent.
    assert!(Intent::from_action(&r, &[f32::NAN, 0.0, 0.0, 0.0]).is_none());
    assert!(Intent::from_action(&r, &[0.0, f32::INFINITY, 0.0, 0.0]).is_none());
    assert!(Intent::from_action(&r, &[0.0, 0.0, 0.0]).is_none());
}

#[test]
fn a_quote_is_clamped_a_tick_inside_the_other_makers() {
    // Nobody else: the quote stands.
    assert_eq!(
        clamp_quote(2500, 3, 3, true, true, None, None),
        (Some(2497), Some(2503), false)
    );
    // A bid at or over another's ask moves to a tick under it.
    assert_eq!(
        clamp_quote(2500, -5, 9, true, true, Some(2498), Some(2502)),
        (Some(2501), Some(2509), true)
    );
    // An ask at or under another's bid moves to a tick over it.
    assert_eq!(
        clamp_quote(2500, 9, -1, true, true, Some(2499), Some(2503)),
        (Some(2491), Some(2500), true)
    );
    // A side the maker does not post is not clamped.
    assert_eq!(
        clamp_quote(2500, -5, 9, false, true, None, Some(2502)),
        (Some(2505), Some(2509), false)
    );
}

#[test]
fn no_maker_ever_trades_with_a_maker() {
    // Makers that try to cross each other every step, from both sides.
    let actions = [ticks(-10, 12), ticks(12, -10), ticks(1, 1), ticks(-3, 5)];
    let rules = Rules {
        backfill_target: 30,
        ..quick()
    };
    let seeds = actions
        .iter()
        .enumerate()
        .map(|(n, a)| seed(n, Box::new(Fixed(*a))))
        .collect();
    let mut e = Engine::new(rules, 11, seeds);
    for _ in 0..e.rules.total_steps() {
        e.step();
        assert_ledger(&e);
        let (bid, ask) = e.touch();
        if let (Some(b), Some(a)) = (bid, ask) {
            assert!(b < a, "the book crossed at step {}: {b} / {a}", e.step);
        }
    }
    let makers: BTreeSet<usize> = (0..e.makers.len()).collect();
    assert!(!e.fills.is_empty());
    for fill in &e.fills {
        assert!(
            e.takers[fill.taker].kind == super::market::TakerKind::Backfill,
            "a fill's taker is always the crowd or backfill"
        );
        assert!(makers.contains(&fill.maker));
    }
    assert!(e.makers.iter().any(|m| m.posted.clamped) || e.fills.iter().any(|_| true));
}

#[test]
fn each_maker_is_first_at_a_shared_price_and_ahead_of_each_other_about_equally_often() {
    let n = 4;
    let steps = 2000;
    // Long enough that every step counted is inside the stage.
    let rules = Rules {
        duration_ms: 600_000,
        ..quick()
    };
    let mut e = engine(rules, &vec![ticks(2, 2); n]);
    let mut first = vec![0u32; n];
    let mut ahead = vec![vec![0u32; n]; n];
    for _ in 0..steps {
        e.step();
        let who: Vec<usize> = (0..n).filter(|&i| e.makers[i].queue_first).collect();
        assert_eq!(who.len(), 1, "one maker is first at step {}", e.step);
        let order = e.rotation(e.step);
        assert_eq!(who[0], order[0], "the step's rotation decides who is first");
        first[who[0]] += 1;
        for (x, &a) in order.iter().enumerate() {
            for &b in &order[x + 1..] {
                ahead[a][b] += 1;
            }
        }
    }
    // A quarter each, and each pair either way round half the time, within a few percent.
    let share = |c: u32, of: u32| f64::from(c) / f64::from(of);
    assert!(
        first.iter().all(|&f| (share(f, steps) - 0.25).abs() < 0.04),
        "{first:?}"
    );
    for a in 0..n {
        for b in 0..n {
            if a != b {
                assert!((share(ahead[a][b], steps) - 0.5).abs() < 0.05, "{ahead:?}");
            }
        }
    }
}

#[test]
fn a_shared_price_fills_the_maker_first_in_this_steps_rotation() {
    let n = 3;
    let mut e = engine(quick(), &vec![ticks(1, 1); n]);
    run_to_trading(&mut e);
    let t = e.spectator("c1", "Fan", 0);
    let mut at = e.step_ms(e.step);
    for _ in 0..6 {
        e.step();
        at = at.max(e.step_ms(e.step));
        let taken = e.take(t, Side::Buy, 1, at).unwrap();
        assert_eq!(taken.fills.len(), 1);
        assert_eq!(taken.fills[0].0, e.rotation(e.step)[0]);
        at += e.rules.crowd_cooldown_ms;
        let back = e.take(t, Side::Sell, 1, at).unwrap();
        assert_eq!(back.fills[0].0, e.rotation(e.step)[0]);
        at += e.rules.crowd_cooldown_ms;
    }
    assert_ledger(&e);
}

// ---- The late-answer rule -----------------------------------------------------------------

#[test]
fn a_late_invalid_or_failed_call_costs_only_that_makers_requote() {
    let rules = quick();
    let fault = |k: u64| -> Result<Vec<f32>, PolicyError> {
        match k {
            1..=3 => Ok(ticks(2, 2).to_vec()),
            4 => Err(PolicyError::Late { limit_ms: 10 }),
            5 => Ok(vec![f32::NAN, 0.0, 0.0, 0.0]),
            6 => Err(PolicyError::Failed("it broke".into())),
            _ => Ok(ticks(5, 5).to_vec()),
        }
    };
    let seeds = vec![
        seed(0, Box::new(Script(0, fault))),
        seed(1, Box::new(Fixed(ticks(3, 3)))),
    ];
    let mut e = Engine::new(
        Rules {
            backfill_target: 0,
            fair_vol_bps: 0.0,
            ..rules
        },
        5,
        seeds,
    );
    for k in 1..=7u64 {
        e.step();
        let m = &e.makers[0];
        let other = &e.makers[1];
        let r = e.now_ref();
        // The other maker requotes every step whatever the first one does.
        assert_eq!(other.posted.bid.map(|b| r - b.0), Some(3), "step {k}");
        assert_eq!(other.status, "ok");
        let expect = match k {
            1..=3 => ("ok", 2),
            4 => ("late", 2),
            5 => ("invalid", 2),
            6 => ("failed", 2),
            _ => ("ok", 5),
        };
        assert_eq!(m.status, expect.0, "step {k}");
        // The last valid action is reposted at the current ref.
        assert_eq!(m.posted.bid.map(|b| r - b.0), Some(expect.1), "step {k}");
        assert_eq!(m.posted.ask.map(|a| a.0 - r), Some(expect.1), "step {k}");
    }
    let f = e.makers[0].faults;
    assert_eq!((f.late, f.invalid, f.failed), (1, 1, 1));
    // The first fault of each kind is told once.
    let faults: Vec<&str> = e
        .outbox
        .iter()
        .filter_map(|o| match o {
            super::market::Out::Event(d) if d.kind == "model_fault" => Some(d.kind.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(faults.len(), 3);
}

#[test]
fn a_maker_with_no_valid_action_yet_quotes_the_default() {
    let fail =
        |_k: u64| -> Result<Vec<f32>, PolicyError> { Err(PolicyError::Late { limit_ms: 1 }) };
    let mut e = Engine::new(
        Rules {
            backfill_target: 0,
            ..quick()
        },
        3,
        vec![
            seed(0, Box::new(Script(0, fail))),
            seed(1, Box::new(Fixed(ticks(1, 1)))),
        ],
    );
    e.step();
    let r = e.now_ref();
    let m = &e.makers[0];
    assert_eq!(m.posted.bid, Some((r - 40, 5)));
    assert_eq!(m.posted.ask, Some((r + 40, 5)));
}

// ---- The lottery --------------------------------------------------------------------------

#[test]
fn the_draw_is_the_first_k_by_ticket_and_recomputable_from_the_salt() {
    let salt = [7u8; 32];
    let pool: Vec<String> = (1..=20).map(|n| format!("c{n}")).collect();
    let drawn = schedule::draw(&salt, 3, &pool, 4);
    assert_eq!(drawn.len(), 4);
    // Recomputed by hand: SHA-256 of the salt then "3:<account>", lowest four.
    use sha2::{Digest, Sha256};
    let mut keyed: Vec<(Vec<u8>, String)> = pool
        .iter()
        .map(|a| {
            let mut h = Sha256::new();
            h.update(salt);
            h.update(format!("3:{a}").as_bytes());
            (h.finalize().to_vec(), a.clone())
        })
        .collect();
    keyed.sort();
    let expect: Vec<String> = keyed.into_iter().take(4).map(|(_, a)| a).collect();
    assert_eq!(drawn, expect);
    // The order of the pool does not matter, and another jump draws afresh.
    let mut shuffled = pool.clone();
    shuffled.reverse();
    assert_eq!(schedule::draw(&salt, 3, &shuffled, 4), drawn);
    assert_ne!(schedule::draw(&salt, 4, &pool, 4), drawn);
    // How many: min(pool, max(tip_min, round(share x pool))).
    let r = Rules {
        tip_share: 0.1,
        tip_min: 3,
        ..quick()
    };
    assert_eq!(schedule::tip_count(&r, 0), 0);
    assert_eq!(schedule::tip_count(&r, 2), 2);
    assert_eq!(schedule::tip_count(&r, 20), 3);
    assert_eq!(schedule::tip_count(&r, 50), 5);
    assert_eq!(schedule::size_band(3.6), [3, 5]);
    assert_eq!(schedule::size_band(-0.4), [0, 1]);
}

#[test]
fn only_eligible_people_are_in_the_tip_pool() {
    let rules = Rules {
        backfill_target: 0,
        crowd_start: 1000,
        ..quick()
    };
    let mut e = engine(rules, &[ticks(1, 1), ticks(1, 1)]);
    run_to_trading(&mut e);
    let now = e.step_ms(e.step);
    let active = e.spectator("c1", "Active", now);
    let idle = e.spectator("c2", "Idle", now);
    let kicked = e.spectator("c3", "Kicked", now);
    let _never = e.spectator("c4", "Never traded", now);
    e.take(active, Side::Buy, 1, now).unwrap();
    e.take(kicked, Side::Buy, 1, now).unwrap();
    e.take(idle, Side::Buy, 1, now).unwrap();
    e.kick(kicked);
    // Idle: the last trade is older than active_s.
    let later = now + e.rules.active_ms - 1;
    e.takers[idle].last_trade_ms = Some(now - 2);
    let pool = e.tip_pool(2, later);
    assert_eq!(pool, vec!["c1".to_string()]);
    // Tipped for the jump before: out of this one's pool.
    e.takers[active].tips.push(1);
    assert!(e.tip_pool(2, later).is_empty());
    assert_eq!(e.tip_pool(3, later), vec!["c1".to_string()]);
}

#[test]
fn a_tip_reaches_only_the_drawn_and_the_draw_reproduces_from_the_opened_salt() {
    let run = field("quick_test", 21).spectators(12).crowd(12, 21).run();
    let stage = &run.stages[0];
    assert_sound(stage);
    let opened = stage.records_of("po.schedule_open");
    assert_eq!(opened.len(), 1);
    let salt_hex = opened[0]["schedule"]["salt"].as_str().unwrap();
    let salt: [u8; 32] = (0..32)
        .map(|i| u8::from_str_radix(&salt_hex[2 * i..2 * i + 2], 16).unwrap())
        .collect::<Vec<u8>>()
        .try_into()
        .unwrap();
    let rules = Rules::read(&run_settings("quick_test"));
    let tips = stage.records_of("po.tip");
    assert!(!tips.is_empty(), "a quick test has tips");
    for tip in tips {
        let jump = tip["jump_id"].as_u64().unwrap() as u32;
        let pool: Vec<String> = tip["pool"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect();
        let k = schedule::tip_count(&rules, pool.len());
        let drawn: Vec<String> = tip["drawn"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect();
        assert_eq!(schedule::draw(&salt, jump, &pool, k), drawn);
        // Only the drawn spectators were told.
        for n in 1..=12 {
            let id = format!("c{n}");
            let told = stage
                .events(&Viewer::Spectator(id.clone()))
                .iter()
                .any(|e| e.kind == "tip" && e.data["id"].as_u64() == Some(u64::from(jump)));
            assert_eq!(told, drawn.contains(&id), "{id} and jump {jump}");
        }
        // Nobody else sees a tip's direction before the jump.
        assert!(
            stage
                .events(&Viewer::Public)
                .iter()
                .all(|e| e.kind != "tip"),
        );
    }
    // The opening proves the commitment.
    let commit = stage.records_of("po.schedule_commit")[0]["commitment"]
        .as_str()
        .unwrap()
        .to_string();
    let opening = botshot_kit::commit::Opening {
        salt: opened[0]["salt"].as_str().unwrap().to_string(),
        value: opened[0]["schedule"].clone(),
    };
    assert!(botshot_kit::commit::Commitment { digest: commit }.verify(&opening));
    assert_eq!(opened[0]["verified"], json!(true));
}

// ---- The flow bonus -----------------------------------------------------------------------

#[test]
fn the_flow_bonus_counts_at_most_count_cap_lots_per_taker_and_maker() {
    let rules = Rules {
        count_cap: 6,
        crowd_cooldown_ms: 0,
        ..quick()
    };
    let mut e = engine(rules, &[ticks(1, 1)]);
    run_to_trading(&mut e);
    let t = e.spectator("c1", "Back and forth", 0);
    let u = e.spectator("c2", "Once", 0);
    let at = e.step_ms(e.step);
    // Back and forth with one maker: 20 lots traded, 6 counted.
    for n in 0..10 {
        let side = if n % 2 == 0 { Side::Buy } else { Side::Sell };
        e.take(t, side, 2, at).unwrap();
    }
    e.take(u, Side::Buy, 3, at).unwrap();
    assert_eq!(e.makers[0].volume, 23);
    assert_eq!(e.window_counted(), vec![9]);
    let pool = e.rules.flow_pool;
    let end = e.window_end();
    while e.step < end {
        e.step();
    }
    // One maker: the whole pool.
    assert_eq!(super::market::credits(e.makers[0].bonus), pool as f64);
    // The next window counts afresh.
    let at = e.step_ms(e.step);
    for n in 0..4 {
        let side = if n % 2 == 0 { Side::Buy } else { Side::Sell };
        e.take(t, side, 2, at).unwrap();
    }
    assert_eq!(e.window_counted(), vec![6]);
    assert_ledger(&e);
}

#[test]
fn an_account_under_the_funds_floor_may_only_reduce() {
    // A start of 2 credits and a maker 40 ticks wide: one buy of 5 marks the account down to
    // nothing, under 5 % of its start.
    let rules = Rules {
        crowd_start: 2,
        crowd_cooldown_ms: 0,
        ..quick()
    };
    let mut e = engine(rules, &[ticks(40, 40)]);
    run_to_trading(&mut e);
    let t = e.spectator("c1", "Broke", 0);
    let at = e.step_ms(e.step);
    e.take(t, Side::Buy, 5, at).unwrap();
    let refused = e.take(t, Side::Buy, 1, at).unwrap_err();
    assert_eq!(refused.name, "funds");
    // Reducing is still allowed.
    e.take(t, Side::Sell, 1, at).unwrap();
    assert_ledger(&e);
}

#[test]
fn a_maker_under_the_funds_floor_may_only_reduce_and_says_so() {
    // A maker that starts with 1 credit, sold or bought into the first jump by a taker who
    // knows its direction: the jump costs it more than it has, and from then on it quotes only
    // the side that works its position down, and the public document says why.
    let rules = Rules {
        maker_cash: 1,
        crowd_start: 100_000,
        crowd_max_position: 50,
        crowd_cooldown_ms: 0,
        ..quick()
    };
    let mut e = engine(rules, &[ticks(1, 1)]);
    run_to_trading(&mut e);
    let jump = e.schedule.jumps[0];
    let side = if jump.fraction > 0.0 {
        Side::Buy
    } else {
        Side::Sell
    };
    let t = e.spectator("c1", "Knows", 0);
    while e.step + 1 < jump.step {
        let at = e.step_ms(e.step);
        let _ = e.take(t, side, 5, at);
        e.step();
    }
    let account = e.makers[0].account;
    let held = e.position(account);
    assert!(held.abs() >= 20, "the maker took the informed side: {held}");
    assert!(!e.makers[0].posted.low_cash);
    e.step();
    assert_eq!(e.step, jump.step);
    let posted = e.makers[0].posted;
    assert!(
        posted.low_cash,
        "equity {} under the floor",
        e.maker_equity(0)
    );
    if held > 0 {
        assert!(posted.bid.is_none() && posted.ask.is_some(), "{posted:?}");
    } else {
        assert!(posted.ask.is_none() && posted.bid.is_some(), "{posted:?}");
    }
    assert_ledger(&e);
}

#[test]
fn an_order_with_no_opposite_quote_is_refused() {
    // The maker may sell only up to its inventory room: once that is taken no ask rests until
    // the next requote, and a buy finds nothing.
    let rules = Rules {
        max_inventory: 10,
        crowd_cooldown_ms: 0,
        ..quick()
    };
    let mut e = engine(rules, &[ticks(1, 1)]);
    run_to_trading(&mut e);
    let t = e.spectator("c1", "Buyer", 0);
    let at = e.step_ms(e.step);
    // Whatever the maker holds after warm-up, buying until the ask is gone empties it.
    let mut bought = 0;
    while e.touch().1.is_some() {
        bought += e.take(t, Side::Buy, 1, at).unwrap().filled;
        assert!(bought <= 20, "the ask never ran out");
    }
    let refused = e.take(t, Side::Buy, 1, at).unwrap_err();
    assert_eq!(refused.name, "no_quote");
    // The other side is still quoted.
    e.take(t, Side::Sell, 1, at).unwrap();
    assert_ledger(&e);
}

#[test]
fn the_bonus_splits_by_counted_lots_and_a_window_with_none_carries() {
    let rules = Rules {
        count_cap: 4,
        crowd_cooldown_ms: 0,
        flow_pool: 100,
        ..quick()
    };
    // Two makers at different prices: buys meet the tighter ask, sells the tighter bid.
    let mut e = engine(rules, &[ticks(1, 3), ticks(3, 1)]);
    run_to_trading(&mut e);
    // The first window: nobody trades, so it carries.
    let end = e.window_end();
    while e.step < end {
        e.step();
    }
    assert_eq!(e.makers.iter().map(|m| m.bonus).sum::<i128>(), 0);
    assert_eq!(super::market::credits(e.carry), 100.0);
    let at = e.step_ms(e.step);
    let a = e.spectator("c1", "A", 0);
    let b = e.spectator("c2", "B", 0);
    // Sells meet maker 0's bid; buys meet maker 1's ask. Maker 0: 4 + 2 counted, maker 1: 4.
    e.take(a, Side::Sell, 5, at).unwrap();
    e.take(b, Side::Sell, 2, at).unwrap();
    e.take(a, Side::Buy, 5, at).unwrap();
    let end = e.window_end();
    while e.step < end {
        e.step();
    }
    let bonus: Vec<f64> = e
        .makers
        .iter()
        .map(|m| super::market::credits(m.bonus))
        .collect();
    // Pool 100 plus the carry of 100, split 6 : 4.
    assert_eq!(bonus, vec![120.0, 80.0]);
    assert_eq!(e.carry, 0);
    assert_ledger(&e);
}

#[test]
fn a_sock_puppet_counts_for_no_more_than_count_cap() {
    // A team's puppet churns lots through both makers in one window, against an honest taker.
    // Churning ten times the cap earns the makers exactly what trading the cap would, and costs
    // the puppet more.
    let window = |churn: i64| {
        let rules = Rules {
            count_cap: 4,
            crowd_cooldown_ms: 0,
            crowd_max_position: 500,
            flow_pool: 100,
            ..quick()
        };
        let mut e = engine(rules, &[ticks(1, 3), ticks(3, 1)]);
        run_to_trading(&mut e);
        let end = e.window_end();
        while e.step < end {
            e.step();
        }
        let at = e.step_ms(e.step);
        let honest = e.spectator("c1", "Honest", 0);
        let puppet = e.spectator("c2", "Puppet", 0);
        e.take(honest, Side::Sell, 3, at).unwrap();
        // Sells meet maker 0's bid, buys maker 1's ask: the puppet trades with both.
        let mut left = churn;
        while left > 0 {
            let q = left.min(4);
            e.take(puppet, Side::Sell, q, at).unwrap();
            e.take(puppet, Side::Buy, q, at).unwrap();
            left -= q;
        }
        let end = e.window_end();
        while e.step < end {
            e.step();
        }
        assert_ledger(&e);
        let bonus: Vec<i128> = e.makers.iter().map(|m| m.bonus).collect();
        (bonus, e.extracted(puppet))
    };
    let (at_cap, cost_at_cap) = window(4);
    let (churned, cost_churned) = window(40);
    assert_eq!(at_cap, churned, "lots past the cap earn no bonus");
    assert!(
        cost_churned < cost_at_cap,
        "{cost_churned} against {cost_at_cap}"
    );
}

// ---- Whole stages -------------------------------------------------------------------------

const HOUSE_SEATS: [(&str, &str); 5] = [
    ("Tight", "tight_quoter"),
    ("Wide", "wide_quoter"),
    ("Skewer", "skewer"),
    ("Leaner", "momentum_leaner"),
    ("Reader", "flow_reader"),
];

fn house_bytes(id: &str) -> &'static [u8] {
    HOUSES.iter().find(|h| h.id == id).unwrap().bytes
}

fn uploaded(name: &str, bytes: &[u8]) -> EntryDraft {
    EntryDraft::default().with_file(FileData::from_bytes("maker", name, bytes.to_vec()))
}

fn run_settings(preset: &str) -> botshot_kit::Settings {
    TestMatch::new(PickOff)
        .preset(preset)
        .loader(Arc::new(Runner))
        .settings()
}

trait Crowd {
    fn spectators(self, n: usize) -> Self;
    /// Spectators `c1..cn` trading at random through the stage, every one of them scripted
    /// from `seed`.
    fn crowd(self, n: usize, seed: u64) -> Self;
}

impl Crowd for TestMatch {
    fn spectators(self, n: usize) -> Self {
        (1..=n).fold(self, |m, k| m.spectator(&format!("Fan {k}")))
    }

    fn crowd(self, n: usize, seed: u64) -> Self {
        let rules = Rules::read(&self.settings());
        let mut rng = Rng::new(seed, "test crowd");
        let mut m = self;
        for k in 1..=n {
            let id = format!("c{k}");
            let mut at = rules.warmup_ms + 300 + rng.below(4000);
            while at + 1000 < rules.duration_ms {
                let side = if rng.chance(0.5) { "buy" } else { "sell" };
                let qty = 1 + rng.below(rules.crowd_max_order as u64);
                m = m.act(
                    0,
                    at,
                    Actor::Spectator(id.clone()),
                    json!({"type": "trade", "side": side, "qty": qty}),
                );
                at += 1500 + rng.below(6000);
            }
        }
        m
    }
}

/// The five house makers and one uploaded copy of the flow reader.
fn field(preset: &str, seed: u64) -> TestMatch {
    HOUSE_SEATS
        .iter()
        .fold(
            TestMatch::new(PickOff)
                .preset(preset)
                .seed(seed)
                .loader(Arc::new(Runner)),
            |g, (name, id)| g.house(name, id),
        )
        .seat(
            "Uploaded",
            uploaded("reader.onnx", house_bytes("flow_reader")),
        )
}

/// What every stage must show: the ledger held at every check, the result rows ranked, and
/// the record's zero-sum identity.
fn assert_sound(stage: &StageRun) {
    let checks = stage.records_of("po.checks");
    assert!(!checks.is_empty());
    for check in &checks {
        assert_eq!(check["ok"], json!(true), "{check}");
    }
    if let Some(end) = &stage.end {
        let finals = stage.records_of("po.final");
        assert_eq!(finals.len(), 1);
        assert_eq!(finals[0]["zero_sum_ok"], json!(true));
        let mut ranks: Vec<u64> = end
            .rows
            .iter()
            .filter_map(|r| r.rank.map(u64::from))
            .collect();
        ranks.sort();
        assert_eq!(ranks, (1..=ranks.len() as u64).collect::<Vec<_>>());
    }
}

/// The frames a replay must repeat byte for byte.
fn frames(run: &MatchRun) -> Vec<String> {
    let kinds = [
        "po.jump",
        "po.tip",
        "po.tip_open",
        "po.quotes",
        "po.fills",
        "po.orders",
        "po.bonus",
        "po.final",
    ];
    run.stages[0]
        .records
        .iter()
        .filter(|r| kinds.contains(&r.kind.as_str()))
        .map(|r| format!("{} {}", r.kind, serde_json::to_string(&r.body).unwrap()))
        .collect()
}

#[test]
fn quick_test_plays_with_house_makers_and_an_uploaded_model() {
    let run = field("quick_test", 3).spectators(6).crowd(6, 3).run();
    assert_eq!(run.stages.len(), 1);
    let stage = &run.stages[0];
    assert_sound(stage);
    let end = stage.end.as_ref().expect("the stage ended");
    assert_eq!(end.rows.len(), 6);
    assert!(stage.records_of("po.jump").len() >= 2, "two or three jumps");
    // Every jump had a tip before it, and the tip opened at the jump.
    assert_eq!(
        stage.records_of("po.tip").len(),
        stage.records_of("po.jump").len()
    );
    assert_eq!(
        stage.records_of("po.tip_open").len(),
        stage.records_of("po.jump").len()
    );
    // The uploaded model ran: no faults, and it quoted.
    let public = stage.view(&Viewer::Public);
    let seats = public.public["seats"].as_array().unwrap();
    let uploaded = seats.iter().find(|s| s["seat_id"] == "s6").unwrap();
    assert_ne!(uploaded["status"], json!("out"), "{}", uploaded["status"]);
    assert_eq!(
        uploaded["faults"],
        json!({"late": 0, "invalid": 0, "failed": 0})
    );
    let mine = stage.view(&Viewer::Seat("s6".into()));
    assert_eq!(mine.mine["last"]["status"], json!("ok"));
    // People traded and got answers.
    let filled = stage
        .replies
        .iter()
        .filter(|r| {
            r.result
                .as_ref()
                .is_ok_and(|v| v["filled"].as_i64() > Some(0))
        })
        .count();
    assert!(filled > 10, "the crowd traded: {filled}");
    assert_eq!(run.standings.len(), 6);
}

#[test]
fn a_match_is_fixed_by_its_seed_entries_and_actions() {
    let one = field("quick_test", 5).spectators(5).crowd(5, 9).run();
    let two = field("quick_test", 5).spectators(5).crowd(5, 9).run();
    let a = frames(&one);
    assert!(a.iter().any(|f| f.starts_with("po.fills")));
    assert_eq!(a, frames(&two));
    let other = field("quick_test", 6).spectators(5).crowd(5, 9).run();
    assert_ne!(a, frames(&other));
}

#[test]
fn a_pause_holds_the_clock_and_changes_nothing() {
    let plain = field("quick_test", 8).spectators(3).crowd(3, 8).run();
    let paused = field("quick_test", 8)
        .spectators(3)
        .crowd(3, 8)
        .pause_at(0, 20_000)
        .run();
    assert_sound(&paused.stages[0]);
    assert_eq!(frames(&plain), frames(&paused));
}

#[test]
fn a_cancelled_stage_ends_at_once_and_counts_for_nothing() {
    let run = field("quick_test", 4)
        .spectators(3)
        .crowd(3, 4)
        .cancel_at(0, 20_000)
        .run();
    let stage = &run.stages[0];
    assert!(stage.end.is_none(), "a cancelled stage has no end");
    assert_eq!(stage.records_of("po.cancelled").len(), 1);
    assert!(stage.records_of("po.final").is_empty());
    assert!(stage.records_of("po.schedule_open").is_empty());
    assert!(stage.clock_ms <= 20_000 + 250);
    for check in stage.records_of("po.checks") {
        assert_eq!(check["ok"], json!(true));
    }
}

#[test]
fn a_demo_with_a_crowd_runs_whole_and_balanced() {
    // Demo's rules in a quarter of the time.
    let run = field("demo", 12)
        .setting("duration_s", json!(120))
        .setting("jump_every_s", json!(30))
        .setting("tip_lead_s", json!(8))
        .setting("herd_every_s", json!(25))
        .spectators(30)
        .crowd(30, 12)
        .run();
    let stage = &run.stages[0];
    assert_sound(stage);
    assert!(stage.records_of("po.jump").len() >= 2);
    let end = stage.end.as_ref().unwrap();
    assert_eq!(end.rows.len(), 6);
    // Crowd balances: every person's extracted is in the final frame, and makers' profits
    // and everyone's extracted sum to zero.
    let final_frame = stage.records_of("po.final")[0];
    let sum: i128 = final_frame["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            let units = a
                .get("profit_units")
                .or_else(|| a.get("extracted_units"))
                .unwrap();
            units.as_str().unwrap().parse::<i128>().unwrap()
        })
        .sum();
    assert_eq!(sum, 0);
    // People's orders arrive between steps, and the `flow` series counts them: its people
    // columns hold lots, not only the backfill's.
    let flow = &stage.view(&Viewer::Public).series["flow"];
    let people: i64 = flow
        .iter()
        .map(|p| p[1].as_i64().unwrap() + p[2].as_i64().unwrap())
        .sum();
    assert!(people > 0, "the flow series counted no order from a person");
}

// ---- Entries ------------------------------------------------------------------------------

#[test]
fn entries_are_checked_with_error_names() {
    let game = || {
        TestMatch::new(PickOff)
            .preset("quick_test")
            .loader(Arc::new(Runner))
    };
    let status = |m: TestMatch| -> Vec<(CheckStatus, Option<String>)> {
        m.checks()
            .into_iter()
            .map(|(_, c)| (c.status, c.detail))
            .collect()
    };
    let ok = status(game().seat("A", uploaded("a.onnx", house_bytes("flow_reader"))));
    assert_eq!(ok[0].0, CheckStatus::Passed, "{:?}", ok[0].1);
    let detail = |m: TestMatch| status(m)[0].1.clone().unwrap_or_default();
    assert!(
        detail(game().seat("A", uploaded("a.txt", b"This is not a model.\n")))
            .starts_with("not_a_model: ")
    );
    let big = vec![0u8; 70_000];
    assert!(detail(game().seat("A", uploaded("big.onnx", &big))).starts_with("over_cap: "));
    assert!(detail(game().seat("A", EntryDraft::default())).starts_with("missing: "));
    assert!(detail(game().house("A", "nobody")).starts_with("unknown_house: "));
    let trader = botshot_runner::samples()[0].bytes;
    assert!(detail(game().seat("A", uploaded("trader.onnx", trader))).starts_with("not_a_model: "));
    let slow = TestMatch::new(PickOff)
        .preset("quick_test")
        .loader(Arc::new(Slow))
        .seat("A", uploaded("a.onnx", house_bytes("flow_reader")));
    assert!(detail(slow).starts_with("slow: "));
    // One late call in a run is the host's stall, not the model: the run is repeated.
    let stalled = TestMatch::new(PickOff)
        .preset("quick_test")
        .loader(Arc::new(StallsOnce(Default::default())))
        .seat("A", uploaded("a.onnx", house_bytes("flow_reader")));
    assert_eq!(status(stalled)[0].0, CheckStatus::Passed);
    let none = TestMatch::new(PickOff)
        .preset("quick_test")
        .seat("A", uploaded("a.onnx", house_bytes("flow_reader")));
    assert!(detail(none).starts_with("no_runner: "));
    // Every house maker passes and is far under the cap.
    let total: usize = HOUSES.iter().map(|h| h.bytes.len()).sum();
    assert!(total < 1 << 20);
    for h in HOUSES {
        assert!(
            h.bytes.len() < 16 * 1024,
            "{} is {} bytes",
            h.id,
            h.bytes.len()
        );
        assert_eq!(status(game().house("H", h.id))[0].0, CheckStatus::Passed);
        botshot_runner::qualify_layout(h.bytes, &LAYOUT, STEADY).unwrap();
    }
}

#[test]
fn a_model_that_will_not_load_at_stage_start_quotes_the_default() {
    // Valid for the trader, not a maker: it passes no check, so put it in as a stage would
    // meet a file that broke after its check: with a loader that refuses it.
    struct Refuses;
    impl Loader for Refuses {
        fn max_model_bytes(&self) -> u64 {
            1 << 20
        }
        fn load(&self, _b: &[u8], _d: Duration) -> Result<Box<dyn Policy>, String> {
            Err("refused".into())
        }
        fn qualify(&self, _b: &[u8], _d: Duration) -> Result<String, String> {
            Err("refused".into())
        }
        fn load_layout(
            &self,
            b: &[u8],
            l: &Layout,
            d: Duration,
        ) -> Result<Box<dyn Policy>, String> {
            if b == house_bytes("wide_quoter") {
                Err("not a readable ONNX model: broken for the test".into())
            } else {
                Runner.load_layout(b, l, d)
            }
        }
        fn qualify_layout(&self, b: &[u8], l: &Layout, d: Duration) -> Result<String, String> {
            Runner.qualify_layout(b, l, d)
        }
    }
    let run = HOUSE_SEATS
        .iter()
        .fold(
            TestMatch::new(PickOff)
                .preset("quick_test")
                .seed(2)
                .loader(Arc::new(Refuses)),
            |g, (name, id)| g.house(name, id),
        )
        .run();
    let stage = &run.stages[0];
    assert_sound(stage);
    let faults: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "model_fault")
        .collect();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].data["seat_id"], json!("s2"));
    assert_eq!(faults[0].data["status"], json!("dark"));
}

// ---- Actions ------------------------------------------------------------------------------

fn error_name(reply: &Result<Value, (ErrorCode, String)>) -> (ErrorCode, String) {
    let (code, message) = reply.clone().expect_err("an error");
    let name = message.split(':').next().unwrap().to_string();
    (code, name)
}

/// A scripted action: when, who, what, and the error expected (none: it succeeds).
type Step = (u64, Actor, Value, Option<(ErrorCode, &'static str)>);

#[test]
fn every_action_answers_or_names_its_error() {
    let rules = Rules::read(&run_settings("quick_test"));
    let open = rules.warmup_ms + 1000;
    let c1 = || Actor::Spectator("c1".into());
    let c2 = || Actor::Spectator("c2".into());
    let org = || Actor::Organizer;
    let trade = |side: &str, qty: i64| json!({"type": "trade", "side": side, "qty": qty});
    let script: Vec<Step> = vec![
        (
            500,
            c1(),
            trade("buy", 1),
            Some((ErrorCode::Conflict, "closed")),
        ),
        (
            open,
            c1(),
            trade("buy", 0),
            Some((ErrorCode::BadRequest, "bad_qty")),
        ),
        (
            open + 1,
            c1(),
            trade("buy", 99),
            Some((ErrorCode::BadRequest, "bad_qty")),
        ),
        (
            open + 2,
            c1(),
            trade("hold", 1),
            Some((ErrorCode::BadRequest, "bad_side")),
        ),
        (
            open + 3,
            c1(),
            json!({"type": "flatten"}),
            Some((ErrorCode::Conflict, "flat")),
        ),
        (open + 4, c1(), trade("buy", 5), None),
        (
            open + 5,
            c1(),
            trade("buy", 5),
            Some((ErrorCode::Conflict, "cooldown")),
        ),
        (open + 300, c1(), trade("buy", 5), None),
        (open + 600, c1(), trade("buy", 5), None),
        (open + 900, c1(), trade("buy", 5), None),
        (
            open + 1200,
            c1(),
            trade("buy", 1),
            Some((ErrorCode::Conflict, "position_limit")),
        ),
        (open + 1500, c1(), json!({"type": "flatten"}), None),
        (
            open + 1600,
            c1(),
            json!({"type": "dance"}),
            Some((ErrorCode::NotFound, "unknown_action")),
        ),
        (
            open + 1700,
            Actor::Seat("s1".into()),
            trade("buy", 1),
            Some((ErrorCode::Forbidden, "not_allowed")),
        ),
        (
            open + 1800,
            c1(),
            json!({"type": "kick", "spectator_id": "c2"}),
            Some((ErrorCode::Forbidden, "forbidden")),
        ),
        (
            open + 1900,
            org(),
            trade("buy", 1),
            Some((ErrorCode::Forbidden, "forbidden")),
        ),
        (
            open + 2000,
            org(),
            json!({"type": "ruling", "text": ""}),
            Some((ErrorCode::BadRequest, "bad_text")),
        ),
        (
            open + 2100,
            org(),
            json!({"type": "ruling", "text": "The tape stands.", "seat_id": "s2"}),
            None,
        ),
        (
            open + 2200,
            org(),
            json!({"type": "disqualify", "seat_id": "s9", "reason": "x"}),
            Some((ErrorCode::NotFound, "unknown_seat")),
        ),
        (
            open + 2300,
            org(),
            json!({"type": "disqualify", "seat_id": "s2", "reason": "Test"}),
            None,
        ),
        (
            open + 2400,
            org(),
            json!({"type": "disqualify", "seat_id": "s2", "reason": "Again"}),
            Some((ErrorCode::Conflict, "seat_out")),
        ),
        (
            open + 2500,
            org(),
            json!({"type": "kick", "spectator_id": "c9", "reason": "x"}),
            Some((ErrorCode::NotFound, "unknown_spectator")),
        ),
        (open + 2600, c2(), trade("sell", 2), None),
        (
            open + 2700,
            org(),
            json!({"type": "kick", "spectator_id": "c2", "reason": "Spam"}),
            None,
        ),
        (
            open + 2800,
            org(),
            json!({"type": "kick", "spectator_id": "c2", "reason": "Again"}),
            Some((ErrorCode::Conflict, "already_kicked")),
        ),
        (
            open + 4000,
            c2(),
            trade("sell", 1),
            Some((ErrorCode::Forbidden, "kicked")),
        ),
        (rules.duration_ms - 10, c1(), trade("buy", 1), None),
    ];
    let m = script.iter().fold(
        HOUSE_SEATS
            .iter()
            .fold(
                TestMatch::new(PickOff)
                    .preset("quick_test")
                    .seed(1)
                    .loader(Arc::new(Runner)),
                |g, (name, id)| g.house(name, id),
            )
            .spectators(2),
        |m, (at, actor, action, _)| m.act(0, *at, actor.clone(), action.clone()),
    );
    let run = m.run();
    let stage = &run.stages[0];
    assert_sound(stage);
    assert_eq!(stage.replies.len(), script.len());
    for (n, (at, _, action, expect)) in script.iter().enumerate() {
        let reply = &stage.replies[n];
        assert_eq!(reply.at_ms, *at);
        match expect {
            None => assert!(reply.result.is_ok(), "{action} at {at}: {:?}", reply.result),
            Some((code, name)) => {
                assert_eq!(
                    error_name(&reply.result),
                    (*code, name.to_string()),
                    "{action} at {at}"
                );
            }
        }
    }
    // A trade answers with its fills, position and cash; a cooldown says when to retry.
    let filled = stage.reply(5).as_ref().unwrap();
    assert_eq!(filled["filled"], json!(5));
    assert_eq!(filled["position"], json!(5));
    assert!(
        filled["fills"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["seat_id"].is_string())
    );
    let (_, cooldown) = stage.reply(6).clone().unwrap_err();
    assert!(cooldown.starts_with("cooldown: retry_in_ms "), "{cooldown}");
    let (_, limit) = stage.reply(10).clone().unwrap_err();
    assert!(limit.starts_with("position_limit: max_qty 0"), "{limit}");
    // Flatten sends up to crowd_max_order toward flat.
    assert_eq!(stage.reply(11).as_ref().unwrap()["position"], json!(15));
    // The disqualified seat is out, ranked last, and the event says so.
    let end = stage.end.as_ref().unwrap();
    let last = end.rows.iter().max_by_key(|r| r.rank).unwrap();
    assert_eq!(last.seat_id, "s2");
    assert!(
        stage
            .events(&Viewer::Public)
            .iter()
            .any(|e| e.kind == "eliminated" && e.data["seat_id"] == "s2")
    );
    assert!(
        stage
            .events(&Viewer::Public)
            .iter()
            .any(|e| e.kind == "ruling")
    );
    // Trading at the very last moment is still answered: the market is open until the end.
    assert!(stage.replies.last().unwrap().result.is_ok());
}

// ---- The twenty-seed demo check ----------------------------------------------------------

/// Twenty whole demo matches of the five house makers with a simulated crowd and backfill:
/// prints who won each and what the jumps did, and checks the winner is not foregone. Slow in a debug build: run with
/// `cargo test --release -p botshot-games pick_off::tests::twenty_demo_matches -- --ignored --nocapture`.
#[test]
#[ignore]
fn twenty_demo_matches() {
    let mut wins: std::collections::BTreeMap<String, u32> = Default::default();
    let mut jumps = 0usize;
    let mut tipped_before = 0usize;
    let mut loss_seen = 0usize;
    // For tuning: `PICK_OFF_MAKERS=<dir>` seats the makers from `<dir>/<id>.onnx` as uploads,
    // and `PICK_OFF_SET=key=value,...` changes settings from the preset's.
    let makers = std::env::var("PICK_OFF_MAKERS").ok();
    let changes: Vec<(String, Value)> = std::env::var("PICK_OFF_SET")
        .unwrap_or_default()
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), serde_json::from_str(v).unwrap_or(json!(v))))
        .collect();
    for seed in 1..=20u64 {
        let start = TestMatch::new(PickOff)
            .preset("demo")
            .seed(seed)
            .loader(Arc::new(Runner));
        let start = changes
            .iter()
            .fold(start, |g, (k, v)| g.setting(k, v.clone()));
        let run = HOUSE_SEATS
            .iter()
            .fold(start, |g, (name, id)| match &makers {
                Some(dir) => {
                    let bytes = std::fs::read(format!("{dir}/{id}.onnx")).expect("a maker file");
                    g.seat(name, uploaded(&format!("{id}.onnx"), &bytes))
                }
                None => g.house(name, id),
            })
            .spectators(30)
            .crowd(30, seed)
            .run();
        let stage = &run.stages[0];
        assert_sound(stage);
        let end = stage.end.as_ref().unwrap();
        let winner = end.rows.iter().find(|r| r.rank == Some(1)).unwrap();
        let name = HOUSE_SEATS[winner.seat_id[1..].parse::<usize>().unwrap() - 1].1;
        *wins.entry(name.to_string()).or_default() += 1;
        let tips = stage.records_of("po.tip_open");
        for jump in stage.records_of("po.jump") {
            jumps += 1;
            // Tipped backfill always trades its tip; this crowd is scripted and ignores tips, so
            // a jump whose tipped are all spectators may pass with no tipped flow.
            let backfill_tipped = tips.iter().any(|t| {
                t["jump_id"] == jump["id"]
                    && t["drawn"].as_array().is_some_and(|d| {
                        d.iter()
                            .any(|a| a.as_str().is_some_and(|a| a.starts_with("bf")))
                    })
            });
            if jump["tipped_lots"].as_i64().unwrap_or(0) > 0 || !backfill_tipped {
                tipped_before += 1;
            }
            if jump["picked_off"]
                .as_object()
                .is_some_and(|p| p.values().any(|x| x["loss"].as_f64().unwrap_or(0.0) > 0.0))
            {
                loss_seen += 1;
            }
        }
        let scores: Vec<String> = end
            .rows
            .iter()
            .map(|r| format!("{} {:+.0}", r.seat_id, r.score))
            .collect();
        let pulls = stage
            .events(&Viewer::Public)
            .iter()
            .filter(|e| e.kind == "pulled")
            .count();
        println!(
            "seed {seed}: {name} wins, {pulls} pulls; {}",
            scores.join(", ")
        );
    }
    println!("wins: {wins:?}");
    println!(
        "jumps {jumps}, tipped flow before (or only spectators tipped) {tipped_before}, a maker's loss at {loss_seen}"
    );
    assert_eq!(
        tipped_before, jumps,
        "every jump with tipped backfill has tipped flow before it"
    );
    assert_eq!(loss_seen, jumps, "every jump costs some maker");
    // No house maker is the foregone winner: none wins more than half, and three or more win.
    assert!(
        wins.values().all(|&w| w <= 10),
        "no maker wins more than half: {wins:?}"
    );
    assert!(wins.len() >= 3, "three or more makers win: {wins:?}");
}

/// Twelve makers, the most a match seats: the five houses twice and two uploaded readers, in a
/// demo with a crowd. Every call answers in time, the book has a bid and an ask at every step,
/// and the slowest call and a step's own time are printed. Slow in a debug build: run with
/// `--release -- --ignored --nocapture`.
#[test]
#[ignore]
fn twelve_makers_keep_the_pace() {
    let small = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/harness/fixtures/pick_off/reader_small.onnx"
    ))
    .expect("the harness's small reader");
    let field = HOUSE_SEATS.iter().chain(HOUSE_SEATS.iter()).fold(
        TestMatch::new(PickOff)
            .preset("demo")
            .seed(12)
            .loader(Arc::new(Runner)),
        |g, (name, id)| g.house(name, id),
    );
    let started = std::time::Instant::now();
    let run = field
        .seat("Captain", uploaded("c.onnx", house_bytes("flow_reader")))
        .seat("Reader small", uploaded("r.onnx", &small))
        .spectators(30)
        .crowd(30, 12)
        .run();
    let took = started.elapsed();
    let stage = &run.stages[0];
    assert_sound(stage);
    let rules = Rules::read(&run_settings("demo"));
    let steps = rules.total_steps();
    let quotes = stage.records_of("po.quotes");
    let mut statuses = std::collections::BTreeMap::<String, usize>::new();
    let mut sides = std::collections::BTreeMap::<u64, (bool, bool)>::new();
    for frame in &quotes {
        for row in frame["rows"].as_array().unwrap() {
            *statuses
                .entry(row[7].as_str().unwrap().to_string())
                .or_default() += 1;
            let side = sides.entry(row[0].as_u64().unwrap()).or_default();
            side.0 |= !row[2].is_null();
            side.1 |= !row[4].is_null();
        }
    }
    assert_eq!(statuses.len(), 1, "every call answered: {statuses:?}");
    assert_eq!(statuses.get("ok"), Some(&(12 * steps as usize)));
    assert!(
        sides.values().all(|&(b, a)| b && a),
        "a side of the book went empty"
    );
    let admin = stage.view(&Viewer::Admin);
    let timing = admin.admin["timing"].as_object().unwrap();
    let slowest = timing
        .values()
        .map(|t| t["max_micros"].as_u64().unwrap())
        .max()
        .unwrap();
    let mean: Vec<u64> = timing
        .values()
        .map(|t| t["mean_micros"].as_u64().unwrap())
        .collect();
    assert!(
        slowest < rules.deadline_ms * 1000,
        "slowest call {slowest} µs"
    );
    println!(
        "twelve makers: {steps} steps in {took:.1?} ({:.0} µs a step with the crowd), slowest call {slowest} µs, mean calls {mean:?} µs",
        took.as_micros() as f64 / steps as f64
    );
}

/// An hour of the `show` preset on the testing host, eight times: about 23 jumps spread through
/// the hour, picked-off moments and swarms in every show, and a finish still open in the last
/// minutes in at least three of the eight: the leader ten minutes from the end loses, or wins by
/// under 50. Slow: run with `--release -- --ignored`.
#[test]
#[ignore]
fn the_show_preset_plays_like_a_show() {
    let mut open = 0;
    for seed in 1..=8u64 {
        let run = HOUSE_SEATS
            .iter()
            .fold(
                TestMatch::new(PickOff)
                    .preset("show")
                    .seed(seed)
                    .loader(Arc::new(Runner)),
                |g, (name, id)| g.house(name, id),
            )
            .spectators(30)
            .crowd(30, seed)
            .run();
        let stage = &run.stages[0];
        assert_sound(stage);
        let rules = Rules::read(&run_settings("show"));
        let minute = |step: u64| step * rules.step_ms / 60_000;
        let jumps: Vec<u64> = stage
            .records_of("po.jump")
            .iter()
            .map(|j| minute(j["step"].as_u64().unwrap()))
            .collect();
        assert!((20..=27).contains(&jumps.len()), "seed {seed}: {jumps:?}");
        // Every ten minutes of the hour has two jumps or more.
        for tens in 0..6 {
            let n = jumps.iter().filter(|&&m| m / 10 == tens).count();
            assert!(
                n >= 2,
                "seed {seed}: minutes {tens}0 to {tens}9 have {n} jumps"
            );
        }
        let events = stage.events(&Viewer::Public);
        let count = |kind: &str, least: i64| {
            events
                .iter()
                .filter(|e| e.kind == kind && e.data["lots"].as_i64().unwrap_or(0) >= least)
                .count()
        };
        assert!(count("picked_off", 10) >= 20, "seed {seed}: picked off");
        assert!(count("swarm", 0) >= 1, "seed {seed}: no swarm");
        // The board ten minutes from the end against the end.
        let doc = stage.view(&Viewer::Public);
        let scores = &doc.series["scores"];
        let at = |ms: u64| -> Vec<f64> {
            let row = scores
                .iter()
                .rev()
                .find(|r| r[0].as_u64().unwrap() <= ms)
                .unwrap();
            row.as_array().unwrap()[1..]
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect()
        };
        let leader = |v: &[f64]| {
            let mut ranked: Vec<(f64, usize)> = v.iter().copied().zip(0..).collect();
            ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
            (ranked[0].1, ranked[0].0 - ranked[1].0)
        };
        let end = rules.duration_ms;
        let (before, _) = leader(&at(end - 600_000));
        let (winner, margin) = leader(&at(end));
        if before != winner || margin < 50.0 {
            open += 1;
        }
    }
    assert!(open >= 3, "the finish was open in {open} of 8 shows");
}

/// The harness's field on the testing host: two teams enter the house skewer's bytes, seated
/// apart. Over thirty demo matches neither is favoured by its seat: each trades more in at
/// least ten, and the two are within a third of each other every time. (They are not closer:
/// a skewer that has filled backs away and leaves the flow to its twin for a while.) Slow in a
/// debug build: run with `--release -- --ignored`.
#[test]
#[ignore]
fn twin_makers_trade_alike() {
    let small = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/harness/fixtures/pick_off/reader_small.onnx"
    ))
    .expect("the harness's small reader");
    let mut twin_ahead = 0;
    for seed in 1..=30u64 {
        let field = TestMatch::new(PickOff)
            .preset("demo")
            .seed(seed)
            .loader(Arc::new(Runner))
            .seat("Captain", uploaded("c.onnx", house_bytes("flow_reader")))
            .seat("Reader small", uploaded("r.onnx", &small))
            .seat("Twin", uploaded("t.onnx", house_bytes("skewer")));
        let run = HOUSE_SEATS
            .iter()
            .fold(field, |g, (name, id)| g.house(name, id))
            .spectators(30)
            .crowd(30, seed)
            .run();
        let end = run.stages[0].end.as_ref().unwrap();
        let volume = |id: &str| {
            end.rows.iter().find(|r| r.seat_id == id).unwrap().detail["volume"]
                .as_f64()
                .unwrap()
        };
        // s3 is the twin, s6 the house skewer.
        let (twin, house) = (volume("s3"), volume("s6"));
        let ratio = twin.max(house) / twin.min(house);
        assert!(
            ratio <= 4.0 / 3.0,
            "seed {seed}: the skewer {house} lots, its twin {twin}"
        );
        if twin > house {
            twin_ahead += 1;
        }
    }
    assert!(
        (10..=20).contains(&twin_ahead),
        "the twin traded more in {twin_ahead} of 30"
    );
}
