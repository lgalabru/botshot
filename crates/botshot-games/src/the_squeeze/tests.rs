//! The Squeeze on the kit's test host: the arithmetic, the entry, the market rule and whole
//! stages, with the real ONNX runner behind the kit's `Loader`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use botshot_exchange::Side;
use botshot_kit::testing::{MatchRun, StageRun, TestMatch};
use botshot_kit::{
    Actor, CheckStatus, EntryDraft, ErrorCode, FileData, Loader, Policy, PolicyError, Viewer,
};
use botshot_proto::policy::{PolicyError as TraderError, TRADER_OBSERVATION_LEN, TraderPolicy};
use serde_json::{Value, json};

use super::crowd::{Crowd, HOUSE};
use super::entry::fallback;
use super::market::{UNITS, order_for};
use super::score::{self, Broke, CutIn, Zone};
use super::settings::Rules;
use super::{RINGS, TheSqueeze, cap, house};

// ---- A loader over the real runner --------------------------------------------------------------

/// The ONNX runner, as the server gives it. `fixed` replaces every deadline, so a debug build's
/// slow calls never turn into faults and a run depends only on its inputs. `poison` is a file
/// that passes its entry check but fails to qualify at stage start.
#[derive(Default)]
struct Runner {
    fixed: Option<Duration>,
    poison: Option<Vec<u8>>,
    stage_deadline: Option<Duration>,
}

impl Runner {
    fn steady() -> Arc<Self> {
        Arc::new(Self {
            fixed: Some(Duration::from_secs(10)),
            ..Self::default()
        })
    }
}

struct RunnerPolicy(Box<dyn TraderPolicy>);

impl Policy for RunnerPolicy {
    fn call(&mut self, input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        let observation: &[f32; TRADER_OBSERVATION_LEN] = input
            .try_into()
            .map_err(|_| PolicyError::Failed("wrong length".into()))?;
        let action = self.0.decide(observation).map_err(|error| match error {
            TraderError::Late { limit_ms } => PolicyError::Late { limit_ms },
            TraderError::Invalid(detail) => PolicyError::Invalid(detail),
            TraderError::Failed(detail) => PolicyError::Failed(detail),
        })?;
        Ok(vec![action.target as f32, action.urgency as f32])
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

impl Loader for Runner {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String> {
        botshot_runner::load(bytes, self.fixed.unwrap_or(deadline))
            .map(|trader| Box::new(RunnerPolicy(Box::new(trader))) as Box<dyn Policy>)
            .map_err(|error| error.to_string())
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        if self.poison.as_deref() == Some(bytes) && self.stage_deadline == Some(deadline) {
            return Err("not a readable ONNX model: poisoned for the test".into());
        }
        botshot_runner::qualify(bytes, self.fixed.unwrap_or(deadline))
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
        Runner::default().load(bytes, deadline)
    }

    fn qualify(&self, _bytes: &[u8], deadline: Duration) -> Result<String, String> {
        Err(format!("no answer within {} ms", deadline.as_millis()))
    }
}

// ---- Fields ---------------------------------------------------------------------------------

const HOUSES: [(&str, &str); 6] = [
    ("Trend rider", "trend_rider"),
    ("Echo fader", "echo_fader"),
    ("Whisper reader", "whisper_reader"),
    ("Full stack", "full_stack"),
    ("Early dropper", "early_dropper"),
    ("Scalper", "scalper"),
];

fn sample(name: &str) -> &'static [u8] {
    botshot_runner::samples()
        .iter()
        .find(|s| s.name == name)
        .unwrap()
        .bytes
}

/// An uploaded ladder: the house ladder `ladder`'s files in the slots given (1-based).
fn uploaded(ladder: &str, rings: &[usize]) -> EntryDraft {
    let files = house::ladder(ladder).unwrap();
    rings.iter().fold(EntryDraft::default(), |entry, &k| {
        entry.with_file(FileData::from_bytes(
            &format!("r{k}"),
            &format!("{ladder}_r{k}.onnx"),
            files[k - 1].to_vec(),
        ))
    })
}

/// A ladder of one sample model in r7: it runs in every ring.
fn only(name: &str) -> EntryDraft {
    EntryDraft::default().with_file(FileData::from_bytes("r7", name, sample(name).to_vec()))
}

fn game(preset: &str, seed: u64) -> TestMatch {
    TestMatch::new(TheSqueeze)
        .preset(preset)
        .seed(seed)
        .loader(Runner::steady())
}

/// The slow tuning tools below take settings from `SQ_SET="drop_mult=13,idle_fee=600"`.
fn tuned(mut g: TestMatch) -> TestMatch {
    for pair in std::env::var("SQ_SET").unwrap_or_default().split(',') {
        if let Some((key, value)) = pair.split_once('=') {
            g = g.setting(key, serde_json::from_str(value).unwrap_or(json!(value)));
        }
    }
    g
}

/// The harness's field: the six house seats and two uploaded ladders.
fn field(preset: &str, seed: u64) -> TestMatch {
    HOUSES
        .iter()
        .fold(game(preset, seed), |g, (name, id)| g.house(name, id))
        .seat("Uploaded full", uploaded("full", &[1, 2, 3, 4, 5, 6, 7]))
        .seat(
            "Gappy trend",
            uploaded("trend", &[1, 4, 7]).option("auto_drop", json!("when_safe")),
        )
}

fn kinds(stage: &StageRun) -> BTreeSet<String> {
    stage
        .events(&Viewer::Admin)
        .iter()
        .map(|e| e.kind.clone())
        .collect()
}

fn refused_with(result: &Result<Value, (ErrorCode, String)>, name: &str) -> bool {
    matches!(result, Err((_, message)) if message.starts_with(&format!("{name}:")))
}

/// The answer to the action `actor` sent at `at_ms`: replies come back in clock order.
fn answer<'a>(
    stage: &'a StageRun,
    at_ms: u64,
    actor: &Actor,
    action: &Value,
) -> &'a Result<Value, (ErrorCode, String)> {
    &stage
        .replies
        .iter()
        .find(|r| r.at_ms == at_ms && &r.actor == actor && &r.action == action)
        .unwrap_or_else(|| panic!("no answer to {action} at {at_ms}"))
        .result
}

fn units(body: &Value, key: &str) -> i128 {
    body[key].as_str().unwrap().parse().unwrap()
}

/// The 1-based step at which the show clock reaches `step` steps into ring `ring` (1-based),
/// for a preset's timings.
fn ring_step_ms(rules: &Rules, ring: usize, step: u64) -> u64 {
    let warm = super::market::WARMUP_STEPS * rules.step_ms;
    let ring_ms = rules.steps_per_ring * rules.step_ms;
    let before = (ring as u64 - 1) * (ring_ms + rules.cut_ms + rules.swap_ms);
    warm + before + step * rules.step_ms
}

fn rules_of(preset: &str) -> Rules {
    Rules::read(&game(preset, 1).settings())
}

// ---- The arithmetic -------------------------------------------------------------------------

#[test]
fn the_cut_table_is_the_pages() {
    let table = [
        (4, "0000111"),
        (6, "0011111"),
        (8, "1111111"),
        (12, "1112222"),
        (16, "2222223"),
    ];
    for (seats, digits) in table {
        let mut live = seats;
        let mut got = String::new();
        for ring in 1..=RINGS {
            let k = score::cuts(live, ring);
            got.push_str(&k.to_string());
            live -= k;
        }
        assert_eq!(got, digits, "{seats} seats");
        assert_eq!(live, 1, "{seats} seats leave one");
    }
    // The formula, read straight: floor((s − 1) / (8 − r)).
    assert_eq!(score::cuts(6, 3), 1);
    assert_eq!(score::cuts(1, 7), 0);
}

#[test]
fn the_worked_example_scores_306_and_46() {
    let c = |x: i128| x * UNITS;
    assert_eq!(
        score::ring_score(c(10_900), Some(c(11_050)), c(11_170), 13),
        (c(150), c(120), c(306))
    );
    assert_eq!(
        score::ring_score(c(10_900), Some(c(11_050)), c(10_970), 13),
        (c(150), c(-80), c(46))
    );
    assert_eq!(
        score::ring_score(c(10_900), None, c(11_170), 13),
        (c(270), 0, c(270)),
        "no drop: all of it is pre and the multiplier never applies"
    );
    // The floor is toward minus infinity, so a loss after a drop is never rounded kinder.
    assert_eq!(score::ring_score(0, Some(0), -1, 15).2, -2);
    assert_eq!(score::ring_score(0, Some(0), 1, 15).2, 1);
}

#[test]
fn ties_go_by_equity_then_faults_then_the_draw() {
    let c = |x: i128| x * UNITS;
    let row = |seat, score, equity, faults, draw| CutIn {
        seat,
        score: c(score),
        equity: c(equity),
        faults,
        draw,
    };
    // The worked example's ring end: two at −210, the lower equity goes.
    let rows = vec![
        row(0, 1230, 12_000, 0, 5),
        row(1, 640, 11_000, 0, 4),
        row(2, 410, 10_500, 0, 3),
        row(3, 95, 10_100, 0, 2),
        row(4, -210, 9_820, 0, 1),
        row(5, -210, 9_760, 0, 0),
    ];
    let worst = score::worst_first(&rows);
    assert_eq!(worst[0].seat, 5);
    assert_eq!(score::broke(&worst[0], &worst[1]), Broke::Equity);
    assert_eq!(score::line(&worst, 1), Some(c(-210)));
    // Equal equity: more faults goes; then the draw.
    let worst = score::worst_first(&[row(0, 5, 100, 1, 9), row(1, 5, 100, 3, 0)]);
    assert_eq!(worst[0].seat, 1);
    assert_eq!(score::broke(&worst[0], &worst[1]), Broke::Faults);
    let worst = score::worst_first(&[row(0, 5, 100, 1, 9), row(1, 5, 100, 1, 2)]);
    assert_eq!(worst[0].seat, 1);
    assert_eq!(score::broke(&worst[0], &worst[1]), Broke::Draw);
    // Ranks 5 and 6 at 420 and 180 put the line at 300, as in the example.
    let worst = score::worst_first(&[row(0, 180, 0, 0, 0), row(1, 420, 0, 0, 0)]);
    assert_eq!(score::line(&worst, 1), Some(c(300)));
    assert_eq!(score::line(&worst, 0), None);
}

#[test]
fn zones_follow_the_line() {
    let band = 100 * UNITS;
    assert_eq!(score::zone(0, 0, None, band), Zone::Safe);
    assert_eq!(score::zone(0, 1, Some(-5 * UNITS), band), Zone::Danger);
    assert_eq!(score::zone(1, 1, Some(50 * UNITS), band), Zone::Line);
    assert_eq!(score::zone(2, 1, Some(500 * UNITS), band), Zone::Safe);
}

#[test]
fn the_idle_fee_puts_its_remainder_on_the_last_step() {
    let mut rules = rules_of("show");
    assert_eq!(rules.steps_per_ring, 600);
    rules.idle_fee = 400;
    let (each, last) = rules.idle_units();
    assert_eq!(each * 599 + last, 400 * UNITS);
    rules.steps_per_ring = 7;
    let (each, last) = rules.idle_units();
    assert_eq!(each * 6 + last, 400 * UNITS);
    assert!(last > each);
    assert_eq!(rules.flat_below(), 40.0, "10 % of 400 units");
}

#[test]
fn an_action_becomes_one_order_at_the_pages_price() {
    // Urgency 0 joins the touch; 1 reaches 0.3 % through it.
    let (side, price, size) =
        order_for(0.5, 0.0, 0, Some(99.99), Some(100.01), 100.0, 400).unwrap();
    assert_eq!((side, price, size), (Side::Buy, 99.99, 200));
    let (side, price, _) = order_for(0.5, 1.0, 0, Some(99.99), Some(100.01), 100.0, 400).unwrap();
    assert_eq!(side, Side::Buy);
    assert_eq!(price, 100.31, "floor(100.01 × 1.003) to the tick");
    let (side, price, size) =
        order_for(-1.0, 1.0, 100, Some(99.99), Some(100.01), 100.0, 400).unwrap();
    assert_eq!((side, size), (Side::Sell, 500));
    assert_eq!(price, 99.7, "ceil(99.99 × 0.997 = 99.690…) to the tick");
    let (_, price, _) = order_for(-1.0, 0.5, 0, Some(99.99), Some(100.01), 100.0, 400).unwrap();
    assert_eq!(price, 99.86, "halfway, rounded up for a sell");
    // A gap under one unit sends nothing; an empty side prices off the mark.
    assert_eq!(
        order_for(0.5, 0.5, 200, Some(99.0), Some(101.0), 100.0, 400),
        None
    );
    assert_eq!(
        order_for(0.001, 0.5, 0, Some(99.0), Some(101.0), 100.0, 400),
        None
    );
    let (_, price, _) = order_for(1.0, 0.0, 0, None, None, 100.0, 400).unwrap();
    assert_eq!(price, 100.0);
    // Out-of-range numbers are clamped, not trusted.
    let (_, _, size) = order_for(7.0, -3.0, 0, Some(99.99), Some(100.01), 100.0, 400).unwrap();
    assert_eq!(size, 400);
}

#[test]
fn a_missing_or_failing_rung_falls_back_to_the_next_smaller_one() {
    let all = [true; RINGS];
    assert_eq!(fallback(all), std::array::from_fn(Some));
    let gappy = [true, false, false, true, false, false, true];
    assert_eq!(
        fallback(gappy),
        [
            Some(0),
            Some(3),
            Some(3),
            Some(3),
            Some(6),
            Some(6),
            Some(6)
        ]
    );
    // Never a larger one: with r7 gone, ring 7 is dark.
    let no_r7 = [true, true, true, true, true, true, false];
    assert_eq!(fallback(no_r7)[6], None);
    assert_eq!(fallback(no_r7)[0], Some(0));
}

#[test]
fn the_pool_pays_pro_rata_and_carries_when_nobody_called_it() {
    let mut crowd = Crowd::new(200);
    for c in ["c1", "c2", "c3"] {
        assert!(crowd.fund(c));
    }
    assert!(!crowd.fund("c1"), "funded once");
    crowd.bet("c1", "s1", 50, 1).unwrap();
    crowd.bet("c2", "s2", 30, 1).unwrap();
    // Ring 1 cuts s3: nobody called it, the pool carries.
    let payout = crowd.settle(1, &["s3".into()], false);
    assert_eq!((payout.pool, payout.winners, payout.carried), (80, 0, 80));
    assert_eq!(crowd.pool(), 80);
    assert_eq!(crowd.check()["ok"], true);
    // Ring 2: 80 carried plus 10 + 20 on s2 and 10 on s1; s2 is cut.
    crowd.bet("c1", "s2", 10, 2).unwrap();
    crowd.bet("c3", "s2", 20, 2).unwrap();
    crowd.bet("c2", "s1", 10, 2).unwrap();
    let payout = crowd.settle(2, &["s2".into()], false);
    assert_eq!(payout.pool, 120);
    assert_eq!(payout.winners, 2);
    assert_eq!(payout.paid["c1"], 40, "120 × 10 / 30");
    assert_eq!(payout.paid["c3"], 80);
    assert_eq!(payout.remainder, 0);
    assert_eq!(crowd.pool(), 0);
    assert_eq!(crowd.check()["ok"], true);
    // Integer division leaves a remainder for the crowd house.
    crowd.bet("c1", "s1", 1, 3).unwrap();
    crowd.bet("c2", "s1", 1, 3).unwrap();
    crowd.bet("c3", "s1", 1, 3).unwrap();
    crowd.bet("c3", "s4", 1, 3).unwrap();
    let payout = crowd.settle(3, &["s1".into()], false);
    assert_eq!((payout.pool, payout.remainder), (4, 1));
    assert_eq!(crowd.ledger.balance(HOUSE), 1);
    // Unwon after the last ring, the pool goes to the house.
    crowd.bet("c1", "s4", 5, 7).unwrap();
    let payout = crowd.settle(7, &["s5".into()], true);
    assert_eq!((payout.carried, payout.remainder), (0, 5));
    let check = crowd.check();
    assert_eq!(check["ok"], true);
    assert_eq!(check["total"], 600);
}

#[test]
fn a_disqualified_seats_stakes_come_back() {
    let mut crowd = Crowd::new(100);
    crowd.fund("c1");
    crowd.bet("c1", "s1", 40, 1).unwrap();
    crowd.bet("c1", "s2", 10, 1).unwrap();
    assert_eq!(crowd.refund_seat("s1")["c1"], 40);
    assert_eq!(crowd.balance("c1"), 90);
    assert_eq!(crowd.check()["ok"], true);
}

// ---- The entry ------------------------------------------------------------------------------

#[test]
fn the_entry_check_names_its_errors() {
    let checks = |game: TestMatch| -> Vec<(String, botshot_kit::EntryCheck)> { game.checks() };
    let detail = |check: &botshot_kit::EntryCheck| check.detail.clone().unwrap_or_default();

    // No runner on this server: nothing can be checked.
    let got = checks(
        TestMatch::new(TheSqueeze)
            .preset("quick_test")
            .house("Full", "full_stack"),
    );
    assert_eq!(got[0].1.status, CheckStatus::Failed);
    assert!(detail(&got[0].1).starts_with("no_runner:"));

    let full = house::ladder("full").unwrap();
    let over =
        EntryDraft::default().with_file(FileData::from_bytes("r7", "big.onnx", full[5].to_vec()));
    let not_a_model = EntryDraft::default().with_file(FileData::from_bytes(
        "r7",
        "notes.onnx",
        b"not a model".to_vec(),
    ));
    let missing = uploaded("full", &[1, 2]);
    let unknown = EntryDraft::house("nobody");
    let good = uploaded("full", &[2, 7]);
    let got = checks(
        game("quick_test", 1)
            .seat("Over", over)
            .seat("Junk", not_a_model)
            .seat("Missing", missing)
            .seat("Unknown", unknown)
            .seat("Good", good)
            .house("House", "scalper"),
    );
    let by: BTreeMap<_, _> = got.into_iter().collect();
    let failed_with = |seat: &str, name: &str| {
        let check = &by[seat];
        check.status == CheckStatus::Failed && detail(check).contains(&format!("{name}:"))
    };
    assert!(failed_with("s1", "over_cap"), "{:?}", by["s1"]);
    assert!(failed_with("s2", "not_a_model"), "{:?}", by["s2"]);
    assert!(failed_with("s3", "missing_r7"), "{:?}", by["s3"]);
    assert!(failed_with("s4", "unknown_house"), "{:?}", by["s4"]);
    assert_eq!(by["s5"].status, CheckStatus::Passed, "{:?}", by["s5"]);
    assert!(
        detail(&by["s5"]).contains("r1: empty (ring 1 runs r2)"),
        "{}",
        detail(&by["s5"])
    );
    assert!(
        by["s5"].summary.starts_with("Ladder 2/7"),
        "{}",
        by["s5"].summary
    );
    assert_eq!(by["s6"].status, CheckStatus::Passed);
    assert_eq!(by["s6"].summary, "House: Scalper");

    // A model too slow for a fifth of the deadline.
    let got = checks(
        TestMatch::new(TheSqueeze)
            .preset("quick_test")
            .loader(Arc::new(Slow))
            .seat("Slow", only("hold.onnx")),
    );
    assert!(detail(&got[0].1).contains("r7: slow:"), "{:?}", got[0].1);
}

#[test]
fn every_house_rung_fits_its_cap_and_fills_most_of_it() {
    let mut total = 0;
    for ladder in ["trend", "echo", "whisper", "full", "scalper"] {
        let files = house::ladder(ladder).unwrap();
        for (k, file) in files.iter().enumerate() {
            let size = file.len() as u64;
            // Built to fill nine tenths of the cap, as wide as that allows.
            assert!(size * 10 <= cap(k + 1) * 9, "{ladder} r{} is {size}", k + 1);
            assert!(size * 10 >= cap(k + 1) * 8, "{ladder} r{} is {size}", k + 1);
            assert!(size <= 128 * 1024);
            total += size;
        }
    }
    assert!(total < 1_250_000, "{total} bytes of house ladders");
    for (_, id) in HOUSES {
        assert!(house::house(id).is_some());
    }
}

#[test]
fn the_blockers_want_four_ladders() {
    let blockers = game("quick_test", 1)
        .house("A", "scalper")
        .house("B", "scalper")
        .empty_seat("C")
        .blockers();
    assert_eq!(blockers.len(), 2, "{blockers:?}");
    assert!(blockers[0].contains("four seats"));
    assert!(blockers[1].contains("No ladder yet: C"));
}

// ---- Whole stages ---------------------------------------------------------------------------

/// What every finished stage must show: conservation held, cut seats never traded after they
/// were flat, every seat ranked once.
fn assert_sound(run: &MatchRun) {
    let stage = &run.stages[0];
    let end = stage.end.as_ref().expect("the stage finished");
    assert_eq!(end.summary["ledger_ok"], true);
    for check in stage.records_of("sq.checks") {
        assert_eq!(check["ok"], true, "{check}");
        assert_eq!(check["cash_sum"], "0");
        assert_eq!(check["positions_net"], 0);
    }
    let crowd = &stage.view(&Viewer::Admin).admin;
    assert_eq!(crowd["crowd_ledger"]["ok"], true);
    // A cut seat trades in no ring after the one in which it went flat.
    let flat: BTreeMap<String, u64> = stage
        .records_of("sq.close")
        .iter()
        .filter_map(|c| Some((c["seat_id"].as_str()?.to_string(), c["flat_step"].as_u64()?)))
        .collect();
    for frame in stage.records_of("sq.fills") {
        for fill in frame["fills"].as_array().unwrap() {
            let step = fill[0].as_u64().unwrap();
            for who in [&fill[1], &fill[2]] {
                if let Some(&at) = flat.get(who.as_str().unwrap()) {
                    assert!(step <= at, "{who} traded at step {step}, flat since {at}");
                }
            }
        }
    }
    let ranks: Vec<u32> = end.rows.iter().map(|r| r.rank.unwrap()).collect();
    assert_eq!(ranks, (1..=end.rows.len() as u32).collect::<Vec<_>>());
}

#[test]
fn quick_test_plays_seven_rings_to_one_winner() {
    let run = field("quick_test", 7).run();
    assert_sound(&run);
    let stage = &run.stages[0];
    let end = stage.end.as_ref().unwrap();
    assert_eq!(end.rows.len(), 8);
    assert_eq!(end.summary["cuts_per_ring"], json!([1, 1, 1, 1, 1, 1, 1]));
    assert!(
        end.rows[0].headline.starts_with("Won · "),
        "{}",
        end.rows[0].headline
    );
    assert!(end.rows[1].headline.starts_with("Cut in ring 7 · 2nd"));
    assert!(end.rows[7].headline.starts_with("Cut in ring 1 · 8th"));
    for row in &end.rows {
        assert_eq!(
            row.detail["rings"].as_array().unwrap().len() as u64,
            row.detail["cut_ring"].as_u64().unwrap_or(7)
        );
    }
    let kinds = kinds(stage);
    for kind in [
        "stage_started",
        "ring_started",
        "rung_swapped",
        "cut",
        "eliminated",
        "stage_ended",
    ] {
        assert!(kinds.contains(kind), "no {kind} event: {kinds:?}");
    }
    // Every frame the page lists was written.
    for kind in [
        "sq.ladders",
        "sq.market_commit",
        "sq.market_open",
        "sq.swap",
        "sq.ring",
        "sq.cut",
        "sq.fills",
        "sq.actions",
        "sq.crowd",
    ] {
        assert!(!stage.records_of(kind).is_empty(), "no {kind} frame");
    }
    assert_eq!(stage.records_of("sq.swap").len(), 7);
    assert_eq!(stage.records_of("sq.market_open")[0]["verified"], true);
    assert_eq!(stage.records_of("sq.cut").len(), 7);
    // The gappy ladder ran r1 in ring 1, r4 in rings 2 to 4, r7 after.
    let ladders = stage.records_of("sq.ladders")[0];
    let gappy = &ladders["seats"][7]["rungs"];
    let resolved: Vec<&str> = (0..7)
        .map(|k| gappy[k]["resolved"].as_str().unwrap())
        .collect();
    assert_eq!(resolved, ["r1", "r4", "r4", "r4", "r7", "r7", "r7"]);
    // The board: one winner, everyone else out.
    let public = &stage.view(&Viewer::Public).public;
    assert_eq!(public["clock"]["phase"], "over");
    let winners = public["board"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["status"] == "winner")
        .count();
    assert_eq!(winners, 1);
    assert_eq!(run.standings[0].rank, Some(1));
}

/// The seventy-minute preset the screens are built for: one winner, several seats dropping,
/// and the bigger rungs out-earning the small ones.
#[test]
fn the_show_preset_squeezes_to_one_winner() {
    let run = field("show", 3).run();
    assert_sound(&run);
    let stage = &run.stages[0];
    let end = stage.end.as_ref().unwrap();
    assert_eq!(end.summary["cuts_per_ring"], json!([1, 1, 1, 1, 1, 1, 1]));
    assert_eq!(run.standings[0].rank, Some(1));
    assert_eq!(run.standings[1].rank, Some(2));
    let rings = stage.records_of("sq.ring");
    let droppers: BTreeSet<&str> = rings
        .iter()
        .filter(|r| r["Ed"].is_string())
        .map(|r| r["seat_id"].as_str().unwrap())
        .collect();
    assert!(droppers.len() >= 3, "drops by {droppers:?}");
    let mean = |ring: u64| {
        let scores: Vec<i128> = rings
            .iter()
            .filter(|r| r["ring"] == ring)
            .map(|r| units(r, "ring_score"))
            .collect();
        scores.iter().sum::<i128>() / scores.len() as i128
    };
    assert!(
        mean(1) > mean(7),
        "ring 1 {} and ring 7 {}",
        mean(1),
        mean(7)
    );
    assert!(mean(1) > 0);
}

/// A full table: sixteen seats cut two a ring and three in the last, as the page's table says.
#[test]
fn sixteen_seats_cut_by_the_table() {
    let run = HOUSES
        .iter()
        .fold(field("demo", 16), |g, (name, id)| {
            g.house(&format!("{name} 2"), id)
        })
        .seat(
            "Uploaded whisper",
            uploaded("whisper", &[1, 2, 3, 4, 5, 6, 7]),
        )
        .seat("Uploaded echo", uploaded("echo", &[2, 4, 7]))
        .run();
    assert_sound(&run);
    let end = run.stages[0].end.as_ref().unwrap();
    assert_eq!(end.rows.len(), 16);
    assert_eq!(end.summary["cuts_per_ring"], json!([2, 2, 2, 2, 2, 2, 3]));
    let ranks: Vec<Option<u32>> = run.standings.iter().map(|s| s.rank).collect();
    assert_eq!(ranks, (1..=16).map(Some).collect::<Vec<_>>());
}

#[test]
fn a_flat_seat_pays_the_idle_fee_exactly() {
    let run = game("quick_test", 3)
        .seat("Flat", only("hold.onnx"))
        .house("A", "full_stack")
        .house("B", "trend_rider")
        .house("C", "echo_fader")
        .run();
    assert_sound(&run);
    let stage = &run.stages[0];
    let flat: Vec<&Value> = stage
        .records_of("sq.ring")
        .into_iter()
        .filter(|r| r["seat_id"] == "s1")
        .collect();
    assert!(!flat.is_empty());
    for ring in &flat {
        assert_eq!(units(ring, "idle_paid"), 400 * UNITS, "{ring}");
        assert_eq!(units(ring, "ring_score"), -400 * UNITS, "{ring}");
    }
}

#[test]
fn a_rung_that_fails_at_stage_start_falls_back_and_is_announced() {
    let full = house::ladder("full").unwrap();
    let rules = rules_of("quick_test");
    let loader = Arc::new(Runner {
        fixed: Some(Duration::from_secs(10)),
        poison: Some(full[2].to_vec()),
        stage_deadline: Some(Duration::from_millis(rules.deadline_ms)),
    });
    let run = TestMatch::new(TheSqueeze)
        .preset("quick_test")
        .seed(4)
        .loader(loader)
        .seat("Poisoned", uploaded("full", &[1, 2, 3, 4, 5, 6, 7]))
        .seat("Only r7", uploaded("full", &[7]))
        .house("A", "trend_rider")
        .house("B", "echo_fader")
        .run();
    assert_sound(&run);
    let stage = &run.stages[0];
    let ladders = stage.records_of("sq.ladders")[0];
    let poisoned = &ladders["seats"][0]["rungs"][2];
    assert_eq!(poisoned["resolved"], "r4");
    assert!(poisoned["qualify"].as_str().unwrap().contains("poisoned"));
    let faults: Vec<_> = stage
        .events(&Viewer::Admin)
        .into_iter()
        .filter(|e| e.kind == "model_fault")
        .collect();
    assert_eq!(faults.len(), 1);
    assert_eq!(
        faults[0].text,
        "Poisoned's ring 3 model failed to load: running ring 4's."
    );
    let only = &ladders["seats"][1]["rungs"];
    for k in 0..7 {
        assert_eq!(only[k]["resolved"], "r7");
    }
}

#[test]
fn drops_by_seat_rule_and_organizer_and_their_errors() {
    let rules = rules_of("quick_test");
    // quick_test: 40 steps a ring; drops close after 20.
    assert_eq!((rules.steps_per_ring, rules.drop_steps()), (40, 20));
    let at = |ring, step| ring_step_ms(&rules, ring, step);
    let s1 = Actor::Seat("s1".into());
    let script = [
        // Ring 1, after step 5: the seat asks for step 9, then asks again.
        (
            at(1, 5),
            s1.clone(),
            json!({"type": "drop", "at_step": 9}),
            Ok(""),
        ),
        (
            at(1, 6),
            s1.clone(),
            json!({"type": "drop"}),
            Err("already_dropped"),
        ),
        // Ring 2: at_step behind the clock, then past the window, then too late.
        (
            at(2, 10),
            s1.clone(),
            json!({"type": "drop", "at_step": 3}),
            Err("bad_step"),
        ),
        (
            at(2, 10),
            s1.clone(),
            json!({"type": "drop", "at_step": 30}),
            Err("bad_step"),
        ),
        (
            at(2, 25),
            s1.clone(),
            json!({"type": "drop"}),
            Err("drop_closed"),
        ),
        // A ladder of one file has no smaller rung.
        (
            at(2, 2),
            Actor::Seat("s2".into()),
            json!({"type": "drop"}),
            Err("no_smaller_rung"),
        ),
        // The organizer drops a seat for it.
        (
            at(2, 4),
            Actor::Organizer,
            json!({"type": "drop", "seat_id": "s3"}),
            Ok(""),
        ),
        (
            at(2, 4),
            Actor::Organizer,
            json!({"type": "drop", "seat_id": "s9"}),
            Err("unknown_seat"),
        ),
        (
            at(2, 4),
            Actor::Spectator("c1".into()),
            json!({"type": "drop"}),
            Err("forbidden"),
        ),
    ];
    let run = script
        .iter()
        .fold(
            game("quick_test", 11)
                .seat("Dropper", uploaded("full", &[1, 2, 3, 4, 5, 6, 7]))
                .seat("Stuck", uploaded("full", &[7]))
                .house("A", "trend_rider")
                .house("B", "echo_fader")
                .house("C", "scalper")
                .spectator("Watcher"),
            |g, (at_ms, actor, action, _)| g.act(0, *at_ms, actor.clone(), action.clone()),
        )
        .run();
    assert_sound(&run);
    let stage = &run.stages[0];
    for (at_ms, actor, action, want) in &script {
        let got = answer(stage, *at_ms, actor, action);
        match want {
            Ok(_) => assert!(got.is_ok(), "{action}: {got:?}"),
            Err(name) => assert!(refused_with(got, name), "{action}: {got:?}"),
        }
    }
    assert_eq!(
        answer(stage, script[0].0, &s1, &script[0].2)
            .as_ref()
            .unwrap(),
        &json!({"ring": 1, "from_rung": 1, "to_rung": 2, "at_step": 9, "mult": 1.3})
    );
    let drops = stage.records_of("sq.drop");
    let s1_drop = drops.iter().find(|d| d["seat_id"] == "s1").unwrap();
    assert_eq!(
        (s1_drop["ring"].as_u64(), s1_drop["step"].as_u64()),
        (Some(1), Some(9))
    );
    assert_eq!(s1_drop["by"], "seat");
    let s3_drop = drops.iter().find(|d| d["seat_id"] == "s3").unwrap();
    assert_eq!(s3_drop["by"], "organizer");
    assert!(
        drops.iter().any(|d| d["by"] == "rule"),
        "the scalper always drops"
    );
    // A drop's event names both sizes, so a screen can say what a seat dropped from and to.
    let dropped: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "dropped")
        .collect();
    assert_eq!(dropped.len(), drops.len());
    for event in &dropped {
        let (from, to) = (
            event.data["from_bytes"].as_u64().unwrap(),
            event.data["bytes"].as_u64().unwrap(),
        );
        assert!(to > 0 && to <= from, "{}", event.data);
        assert!(to <= cap(event.data["to_rung"].as_u64().unwrap() as usize));
    }
    // The ring score is pre plus the multiplied post, exactly.
    for ring in stage.records_of("sq.ring") {
        let (e0, e1) = (units(ring, "E0"), units(ring, "E1"));
        let ed = ring["Ed"].as_str().map(|e| e.parse::<i128>().unwrap());
        let mult = ring["mult"].as_i64().unwrap();
        assert_eq!(mult, if ed.is_some() { 13 } else { 10 });
        assert_eq!(
            score::ring_score(e0, ed, e1, mult).2,
            units(ring, "ring_score"),
            "{ring}"
        );
    }
    let end = stage.end.as_ref().unwrap();
    assert!(end.summary["drops"]["count"].as_u64().unwrap() >= 3);
}

#[test]
fn nobody_drops_in_ring_seven_and_a_cut_seat_cannot_drop() {
    let rules = rules_of("quick_test");
    let at = |ring, step| ring_step_ms(&rules, ring, step);
    let run = game("quick_test", 2)
        .house("A", "full_stack")
        .house("B", "trend_rider")
        .house("C", "echo_fader")
        .house("D", "whisper_reader")
        .act(
            0,
            at(7, 1),
            Actor::Organizer,
            json!({"type": "drop", "seat_id": "s1"}),
        )
        .run();
    let stage = &run.stages[0];
    assert!(refused_with(stage.reply(0), "drop_closed"));
    // With four seats ring 5 cuts first; whoever it cut is out by ring 7.
    let cut = stage.records_of("sq.cut")[4]["cut"][0]
        .as_str()
        .unwrap()
        .to_string();
    let run = game("quick_test", 2)
        .house("A", "full_stack")
        .house("B", "trend_rider")
        .house("C", "echo_fader")
        .house("D", "whisper_reader")
        .act(
            0,
            at(6, 1),
            Actor::Seat(cut.clone()),
            json!({"type": "drop"}),
        )
        .run();
    assert!(refused_with(run.stages[0].reply(0), "seat_out"));
}

#[test]
fn a_ring_that_cuts_nobody_takes_no_bets() {
    // Four seats: rings 1 to 4 cut nobody, ring 5 cuts the first.
    let rules = rules_of("quick_test");
    let at = |ring, step| ring_step_ms(&rules, ring, step);
    let bet = json!({"type": "bet_cut", "seat_id": "s1", "stake": 10});
    let c1 = Actor::Spectator("c1".into());
    let run = game("quick_test", 4)
        .house("A", "full_stack")
        .house("B", "trend_rider")
        .house("C", "echo_fader")
        .house("D", "whisper_reader")
        .spectator("Ann")
        .act(0, at(4, 2), c1.clone(), bet.clone())
        .act(0, at(5, 2), c1.clone(), bet.clone())
        .run();
    let stage = &run.stages[0];
    assert!(refused_with(stage.reply(0), "no_cut_this_ring"));
    assert!(stage.reply(1).is_ok(), "{:?}", stage.reply(1));
    let settled: Vec<u64> = stage
        .records_of("sq.crowd")
        .iter()
        .filter(|f| f["kind"] != "bet")
        .filter_map(|f| f["ring"].as_u64())
        .collect();
    assert!(settled.iter().all(|r| *r >= 5), "{settled:?}");
}

/// What betting the obvious seat is worth: one spectator backs the lowest score at the start of
/// every ring, one backs the seat the ring really cuts, and six back one of the two lowest at
/// random. Prints each one's net over the seeds.
#[test]
#[ignore = "slow: forty demo matches"]
fn what_the_obvious_bet_is_worth() {
    let rules = rules_of("demo");
    let at = |ring, step| ring_step_ms(&rules, ring, step);
    let count: u64 = std::env::var("SQ_SEEDS").map_or(20, |s| s.parse().unwrap());
    let names = ["Obvious", "Right", "R1", "R2", "R3", "R4", "R5", "R6"];
    let mut nets = [0i64; 8];
    let mut carried = 0;
    for seed in 1..=count {
        // Bets do not move the market, so a match without them gives the scores at each ring's
        // start and the seat each ring cuts.
        let dry = field("demo", seed).run();
        let stage = &dry.stages[0];
        let mut score: BTreeMap<String, i128> = BTreeMap::new();
        let mut bets: Vec<(usize, usize, String)> = Vec::new();
        let mut rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        for (k, cut) in stage.records_of("sq.cut").iter().enumerate() {
            let ring = k + 1;
            let mut order: Vec<String> = stage
                .records_of("sq.ring")
                .iter()
                .filter(|r| r["ring"] == ring as u64)
                .map(|r| r["seat_id"].as_str().unwrap().to_string())
                .collect();
            order.sort_by_key(|s| (score.get(s).copied().unwrap_or(0), s.clone()));
            bets.push((ring, 0, order[0].clone()));
            bets.push((ring, 1, cut["cut"][0].as_str().unwrap().to_string()));
            for c in 2..8 {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                bets.push((ring, c, order[(rng % 2) as usize].clone()));
            }
            for r in stage.records_of("sq.ring") {
                if r["ring"] == ring as u64 {
                    score.insert(r["seat_id"].as_str().unwrap().into(), units(r, "score"));
                }
            }
        }
        let g = names
            .iter()
            .fold(field("demo", seed), |g, n| g.spectator(n));
        let g = bets.into_iter().fold(g, |g, (ring, c, seat)| {
            g.act(
                0,
                at(ring, 2),
                Actor::Spectator(format!("c{}", c + 1)),
                json!({"type": "bet_cut", "seat_id": seat, "stake": 50}),
            )
        });
        let run = g.run();
        let stage = &run.stages[0];
        for (c, net) in nets.iter_mut().enumerate() {
            let mine = stage.view(&Viewer::Spectator(format!("c{}", c + 1))).mine;
            *net += mine["balance"].as_i64().unwrap() - 1000;
        }
        carried += stage
            .records_of("sq.crowd")
            .iter()
            .filter(|f| f["kind"] == "carry")
            .count();
    }
    for (name, net) in names.iter().zip(nets) {
        println!("{name}: {net:+} chips over {count} matches");
    }
    println!("rings carried: {carried}");
}

#[test]
fn a_demo_with_a_crowd_pays_its_pool() {
    let rules = rules_of("demo");
    let at = |ring, step| ring_step_ms(&rules, ring, step);
    let mut g = field("demo", 5)
        .spectator("Ann")
        .spectator("Ben")
        .spectator("Cy")
        .join_at(0, at(3, 1), "Late");
    // Each ring, everyone backs a different seat; Late joins in ring 3.
    for ring in 1..=7 {
        for (n, c) in ["c1", "c2", "c3"].iter().enumerate() {
            let seat = format!("s{}", (ring + n) % 8 + 1);
            g = g.act(
                0,
                at(ring, 2),
                Actor::Spectator(c.to_string()),
                json!({"type": "bet_cut", "seat_id": seat, "stake": 10}),
            );
        }
    }
    let c1 = Actor::Spectator("c1".into());
    let bet = |seat: &str, stake: i64| json!({"type": "bet_cut", "seat_id": seat, "stake": stake});
    let script = [
        (at(1, 3), c1.clone(), bet("s1", 0), Err("bad_stake")),
        (
            at(1, 3),
            c1.clone(),
            bet("s1", 100_000),
            Err("insufficient"),
        ),
        (at(1, 3), c1.clone(), bet("zz", 1), Err("unknown_seat")),
        (at(1, 200), c1.clone(), bet("s1", 1), Err("betting_closed")),
        (
            at(1, 3),
            Actor::Seat("s1".into()),
            bet("s1", 1),
            Err("forbidden"),
        ),
        (
            at(1, 4),
            Actor::Organizer,
            json!({"type": "ruling", "text": "Play on."}),
            Ok(""),
        ),
        (
            at(1, 4),
            Actor::Organizer,
            json!({"type": "ruling", "text": ""}),
            Err("bad_text"),
        ),
    ];
    for (at_ms, actor, action, _) in &script {
        g = g.act(0, *at_ms, actor.clone(), action.clone());
    }
    let run = g.run();
    assert_sound(&run);
    let stage = &run.stages[0];
    for (at_ms, actor, action, want) in &script {
        let got = answer(stage, *at_ms, actor, action);
        match want {
            Ok(_) => assert!(got.is_ok(), "{action}: {got:?}"),
            Err(name) => assert!(refused_with(got, name), "{action}: {got:?}"),
        }
    }
    // The ring bets: taken, or refused because the seat was already cut.
    let mut taken = 0;
    for ring in 1..=7 {
        for (n, c) in ["c1", "c2", "c3"].iter().enumerate() {
            let seat = format!("s{}", (ring + n) % 8 + 1);
            let got = answer(
                stage,
                at(ring, 2),
                &Actor::Spectator(c.to_string()),
                &bet(&seat, 10),
            );
            match got {
                Ok(_) => taken += 1,
                Err(_) => assert!(refused_with(got, "seat_out"), "{got:?}"),
            }
        }
    }
    assert!(taken >= 12, "{taken} bets taken");
    let kinds = kinds(stage);
    for kind in ["bets_closed", "bets_paid", "ruling", "market", "dropped"] {
        assert!(kinds.contains(kind), "no {kind} event: {kinds:?}");
    }
    let end = stage.end.as_ref().unwrap();
    assert_eq!(end.summary["crowd"]["bettors"], 3);
    assert_eq!(end.summary["crowd"]["staked"], 10 * taken);
    // Every chip handed out is a balance or the crowd house's.
    let admin = stage.view(&Viewer::Admin).admin;
    assert_eq!(admin["crowd_ledger"]["ok"], true);
    assert_eq!(admin["crowd_ledger"]["pools"], 0);
    let mine = stage.view(&Viewer::Spectator("c1".into()));
    assert_eq!(mine.mine["spectator_id"], "c1");
}

/// The frames that must repeat byte for byte.
fn frames(run: &MatchRun) -> Vec<String> {
    let stage = &run.stages[0];
    stage
        .records
        .iter()
        .filter(|r| {
            [
                "sq.ladders",
                "sq.swap",
                "sq.drop",
                "sq.ring",
                "sq.cut",
                "sq.fills",
                "sq.actions",
                "sq.close",
                "sq.crowd",
                "sq.market_commit",
            ]
            .contains(&r.kind.as_str())
        })
        .map(|r| format!("{} {} {}", r.at_ms, r.kind, r.body))
        .collect()
}

#[test]
fn a_match_is_determined_by_its_seed_entries_and_actions() {
    let rules = rules_of("quick_test");
    let play = |seed| {
        field("quick_test", seed)
            .spectator("Ann")
            .act(
                0,
                ring_step_ms(&rules, 2, 3),
                Actor::Seat("s7".into()),
                json!({"type": "drop", "at_step": 6}),
            )
            .act(
                0,
                ring_step_ms(&rules, 1, 2),
                Actor::Spectator("c1".into()),
                json!({"type": "bet_cut", "seat_id": "s2", "stake": 25}),
            )
            .run()
    };
    let (a, b, c) = (play(21), play(21), play(22));
    assert_eq!(frames(&a), frames(&b));
    assert_ne!(frames(&a), frames(&c), "another seed is another match");
}

#[test]
fn a_pause_holds_the_clock_and_changes_nothing() {
    let rules = rules_of("quick_test");
    let plain = field("quick_test", 9).run();
    let paused = field("quick_test", 9)
        .pause_at(0, ring_step_ms(&rules, 3, 10))
        .run();
    assert_sound(&paused);
    assert_eq!(frames(&plain), frames(&paused));
}

#[test]
fn a_cancelled_stage_refunds_its_bets() {
    let rules = rules_of("quick_test");
    let run = field("quick_test", 6)
        .spectator("Ann")
        .act(
            0,
            ring_step_ms(&rules, 1, 2),
            Actor::Spectator("c1".into()),
            json!({"type": "bet_cut", "seat_id": "s2", "stake": 25}),
        )
        .cancel_at(0, ring_step_ms(&rules, 1, 10))
        .run();
    let stage = &run.stages[0];
    assert!(stage.end.is_none());
    let void = stage
        .records_of("sq.crowd")
        .into_iter()
        .find(|c| c["kind"] == "void")
        .expect("a void frame");
    assert_eq!(void["refunds"]["c1"], 25);
}

#[test]
fn the_organizer_ends_a_ring_and_disqualifies() {
    let rules = rules_of("quick_test");
    let at = |ring, step| ring_step_ms(&rules, ring, step);
    let run = field("quick_test", 8)
        .spectator("Ann")
        .act(
            0,
            at(1, 2),
            Actor::Spectator("c1".into()),
            json!({"type": "bet_cut", "seat_id": "s4", "stake": 30}),
        )
        .act(
            0,
            at(1, 5),
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s4", "reason": "Asked to leave."}),
        )
        .act(
            0,
            at(1, 6),
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s4", "reason": "Again."}),
        )
        .act(0, at(2, 10), Actor::Organizer, json!({"type": "end_ring"}))
        .act(
            0,
            at(2, 10) + rules.step_ms * 3,
            Actor::Organizer,
            json!({"type": "end_ring"}),
        )
        .run();
    assert_sound(&run);
    let stage = &run.stages[0];
    assert!(stage.reply(0).is_ok());
    assert_eq!(
        stage.reply(1).as_ref().unwrap(),
        &json!({"seat_id": "s4", "ring": 1})
    );
    assert!(refused_with(stage.reply(2), "seat_out"));
    assert_eq!(stage.reply(3).as_ref().unwrap()["ring"], 2);
    assert!(
        refused_with(stage.reply(4), "not_in_ring"),
        "{:?}",
        stage.reply(4)
    );
    let end = stage.end.as_ref().unwrap();
    let last = end.rows.last().unwrap();
    assert_eq!(last.seat_id, "s4");
    assert!(last.headline.starts_with("Disqualified in ring 1"));
    // Ring 2 ended early, at step 11.
    let ring2 = stage.records_of("sq.cut")[1];
    assert_eq!(ring2["ring"], 2);
    let refund = stage
        .records_of("sq.crowd")
        .into_iter()
        .find(|c| c["kind"] == "refund")
        .unwrap();
    assert_eq!(refund["refunds"]["c1"], 30);
    // Seven seats left: cuts 1, 1, 1, 1, 1, 1 over rings 1 to 7 from floor((s − 1) / (8 − r)).
    let cuts: Vec<u64> = end.summary["cuts_per_ring"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_u64().unwrap())
        .collect();
    assert_eq!(cuts.iter().sum::<u64>(), 6);
}

#[test]
fn the_documents_carry_what_the_page_lists() {
    let rules = rules_of("quick_test");
    let run = field("quick_test", 12)
        .spectator("Ann")
        .act(
            0,
            ring_step_ms(&rules, 1, 2),
            Actor::Spectator("c1".into()),
            json!({"type": "bet_cut", "seat_id": "s2", "stake": 25}),
        )
        .run();
    let stage = &run.stages[0];
    let public = stage.view(&Viewer::Public).public;
    for key in [
        "clock",
        "board",
        "ring",
        "rings",
        "step",
        "steps_per_ring",
        "caps",
        "cap",
        "cut",
        "drop",
        "market",
        "seats",
        "tape",
        "swap",
        "last_cut",
        "crowd",
    ] {
        assert!(public.get(key).is_some(), "public has no {key}");
    }
    assert_eq!(
        public["caps"],
        json!([131072, 65536, 32768, 16384, 8192, 4096, 2048])
    );
    let seat = &public["seats"][0];
    for key in [
        "seat_id",
        "name",
        "entry",
        "zone",
        "rank",
        "rung",
        "rung_bytes",
        "digest",
        "dropped",
        "mult",
        "score",
        "ring_score",
        "margin",
        "equity",
        "position",
        "target",
        "urgency",
        "edge_60",
        "faults",
        "dark",
        "cut_ring",
    ] {
        assert!(seat.get(key).is_some(), "a seat has no {key}");
    }
    assert_eq!(seat["digest"].as_str().unwrap().len(), 12);
    let mine = stage.view(&Viewer::Seat("s1".into())).mine;
    for key in ["ladder", "auto_drop", "orders", "last"] {
        assert!(mine.get(key).is_some(), "a seat's own part has no {key}");
    }
    assert_eq!(mine["last"]["observation"].as_array().unwrap().len(), 24);
    let admin = stage.view(&Viewer::Admin).admin;
    for key in ["schedule", "ledger", "crowd_ledger", "timing"] {
        assert!(admin.get(key).is_some(), "admin has no {key}");
    }
    // A seat sees its own part, not another's.
    assert!(stage.view(&Viewer::Seat("s2".into())).mine["ladder"].is_array());
    let doc = stage.view(&Viewer::Public);
    let series: BTreeSet<&str> = doc.series.keys().map(String::as_str).collect();
    for name in ["scores", "mark", "cap", "pool", "trades"] {
        assert!(series.contains(name), "no {name} series: {series:?}");
    }
    let scores = &doc.series["scores"];
    assert_eq!(scores.last().unwrap().as_array().unwrap().len(), 2 + 8);
    // The tape is the last few trades; the series keeps every one, the tape's among them.
    let trades = &doc.series["trades"];
    assert!(trades.len() > public["tape"].as_array().unwrap().len());
    for row in public["tape"].as_array().unwrap() {
        let point = json!([
            row["at_ms"],
            row["seat_id"],
            row["side"],
            row["price"],
            row["size"]
        ]);
        assert!(trades.contains(&point), "the tape's {row} is not in trades");
    }
}

/// What the document says of the cut follows the phase: this ring's while it runs, the one just
/// made during the cut (with everyone still live a survivor), the next ring's during the swap.
#[test]
fn the_cut_the_document_speaks_of_follows_the_phase() {
    let run = field("quick_test", 12).run();
    let stage = &run.stages[0];
    let mut seen = BTreeSet::new();
    for patch in &stage.patches {
        let Some(public) = patch.public.as_ref() else {
            continue;
        };
        let phase = public["clock"]["phase"].as_str().unwrap();
        let ring = public["ring"].as_u64().unwrap() as usize;
        let live = public["seats"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["cut_ring"].is_null())
            .count();
        let count = public["cut"]["count"].as_u64().unwrap() as usize;
        let survivors = public["cut"]["survivors"].as_u64().unwrap() as usize;
        match phase {
            "warmup" => assert_eq!((count, survivors), (score::cuts(live, 1), live - count)),
            "ring" => assert_eq!((count, survivors), (score::cuts(live, ring), live - count)),
            "cut" => {
                let cut = &public["last_cut"];
                assert_eq!(cut["ring"], json!(ring));
                assert_eq!(count, cut["seat_ids"].as_array().unwrap().len());
                assert_eq!(survivors, live);
                assert_eq!(public["cut"]["line"], cut["line"]);
            }
            "swap" => {
                assert_eq!(
                    (count, survivors),
                    (score::cuts(live, ring + 1), live - count)
                );
                assert!(public["cut"]["line"].is_null());
            }
            _ => {}
        }
        if phase != "ring" {
            // Between rings nobody is in danger or on the line.
            for seat in public["seats"].as_array().unwrap() {
                assert!(
                    !matches!(seat["zone"].as_str(), Some("danger" | "line")),
                    "{phase}: {seat}"
                );
            }
        }
        seen.insert(phase.to_string());
    }
    for phase in ["warmup", "ring", "cut", "swap"] {
        assert!(seen.contains(phase), "no document in {phase}");
    }
}

/// Twenty `demo` matches of the harness's field, printed as a table: who wins, who goes
/// first, what drops did and how scores fall with the cap. Run with
/// `cargo test --release -p botshot-games --lib twenty_demo -- --ignored --nocapture`.
#[test]
#[ignore = "slow: twenty whole demo matches"]
fn twenty_demo_matches() {
    let names: Vec<String> = HOUSES
        .iter()
        .map(|(name, _)| name.to_string())
        .chain(["Uploaded full".to_string(), "Gappy trend".to_string()])
        .collect();
    let name = |id: &str| names[id[1..].parse::<usize>().unwrap() - 1].clone();
    let mut winners: BTreeMap<String, u32> = BTreeMap::new();
    let mut first_cut: BTreeMap<String, u32> = BTreeMap::new();
    let (mut paid, mut cost) = (0, 0);
    let mut by_ring = [(0i128, 0i128); RINGS];
    let mut by_seat: BTreeMap<String, [(i128, i128); RINGS]> = BTreeMap::new();
    println!("| Seed | Winner | Its rung | Cut in rings 1 to 3 | Drops (paid / cost) |");
    println!("| --- | --- | --- | --- | --- |");
    let count: u64 = std::env::var("SQ_SEEDS").map_or(20, |s| s.parse().unwrap());
    let preset = std::env::var("SQ_PRESET").unwrap_or("demo".into());
    let mut dead_openings = 0;
    for seed in 1..=count {
        let run = tuned(field(&preset, seed)).run();
        assert_sound(&run);
        let stage = &run.stages[0];
        let end = stage.end.as_ref().unwrap();
        let winner = name(&end.rows[0].seat_id);
        *winners.entry(winner.clone()).or_default() += 1;
        let cuts: Vec<String> = stage
            .records_of("sq.cut")
            .iter()
            .take(3)
            .map(|c| name(c["cut"][0].as_str().unwrap()))
            .collect();
        *first_cut.entry(cuts[0].clone()).or_default() += 1;
        let mut first: Vec<i128> = stage
            .records_of("sq.ring")
            .iter()
            .filter(|r| r["ring"] == 1)
            .map(|r| units(r, "ring_score"))
            .collect();
        first.sort();
        if first[first.len() / 2] < 0 {
            dead_openings += 1;
        }
        let (mut p, mut c) = (0, 0);
        for ring in stage.records_of("sq.ring") {
            let k = ring["ring"].as_u64().unwrap() as usize - 1;
            by_ring[k].0 += units(ring, "ring_score");
            by_ring[k].1 += 1;
            let cell = &mut by_seat
                .entry(name(ring["seat_id"].as_str().unwrap()))
                .or_insert([(0, 0); RINGS])[k];
            cell.0 += units(ring, "ring_score");
            cell.1 += 1;
            if ring["Ed"].is_string() {
                if units(ring, "post") > 0 {
                    p += 1
                } else {
                    c += 1
                }
            }
        }
        paid += p;
        cost += c;
        println!(
            "| {seed} | {winner} | {} | {} | {p} / {c} |",
            end.summary["winner"]["rung_bytes"],
            cuts.join(", ")
        );
    }
    println!(
        "\nWins: {winners:?}\nFirst cut: {first_cut:?}\nDrops paid {paid}, cost {cost}\nRing 1 lost money for most seats in {dead_openings} of {count}"
    );
    println!("\n| Ring | Cap | Mean ring score | Seat-rings |\n| --- | --- | --- | --- |");
    for (k, (sum, n)) in by_ring.iter().enumerate() {
        let mean = *sum as f64 / *n as f64 / UNITS as f64;
        println!("| {} | {} | {mean:.0} | {n} |", k + 1, cap(k + 1));
    }
    println!(
        "\n| Seat | ring 1 | 2 | 3 | 4 | 5 | 6 | 7 |\n| --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for (seat, rings) in &by_seat {
        let cells: Vec<String> = rings
            .iter()
            .map(|(sum, n)| match n {
                0 => String::new(),
                n => format!("{:.0} ({n})", *sum as f64 / *n as f64 / UNITS as f64),
            })
            .collect();
        println!("| {seat} | {} |", cells.join(" | "));
    }
    assert!(winners.len() > 1, "the winner varies");
    assert!(first_cut.len() > 1, "the first cut varies");
    assert!(
        paid > 0 && cost > 0,
        "a drop sometimes pays and sometimes costs"
    );
}

/// The harness's field on this host, for comparing a match with one the server played: the
/// match seed from the text of the `seed` setting as the server derives it, and the captain's
/// drops (`SQ_DROPS="ring:step,..."`) sent at the start of their ring.
#[test]
#[ignore = "a tool: SQ_SEED=<seed text> SQ_DROPS=1:45,2:50"]
fn harness_field_on_the_test_host() {
    use sha2::{Digest, Sha256};
    let derive = |parent: u64, label: &str| {
        let digest = Sha256::new()
            .chain_update(parent.to_le_bytes())
            .chain_update(label.as_bytes())
            .finalize();
        u64::from_le_bytes(digest[..8].try_into().unwrap())
    };
    let text = std::env::var("SQ_SEED").unwrap_or_else(|_| "harness-1".into());
    let preset = std::env::var("SQ_PRESET").unwrap_or_else(|_| "demo".into());
    let seed = derive(derive(0, &text), "stage 0");
    let rules = rules_of(&preset);
    let mut g = game(&preset, seed)
        .setting("seed", json!(text))
        .seat(
            "Captain",
            uploaded("full", &[1, 2, 3, 5, 6, 7]).option("auto_drop", json!("never")),
        )
        .seat(
            "Gambler",
            uploaded("trend", &[1, 2, 3, 4, 5, 6, 7]).option("auto_drop", json!("always")),
        );
    for (name, id) in HOUSES {
        g = g.house(name, id);
    }
    for drop in std::env::var("SQ_DROPS").unwrap_or_default().split(',') {
        let Some((ring, step)) = drop.split_once(':') else {
            continue;
        };
        let ring: usize = ring.parse().unwrap();
        g = g.act(
            0,
            ring_step_ms(&rules, ring, 1) + 1,
            Actor::Seat("s1".into()),
            json!({"type": "drop", "at_step": step.parse::<u64>().unwrap()}),
        );
    }
    let run = g.run();
    let stage = &run.stages[0];
    let names: Vec<&str> = ["Captain", "Gambler"]
        .into_iter()
        .chain(HOUSES.iter().map(|(n, _)| *n))
        .collect();
    let name = |id: &str| names[id[1..].parse::<usize>().unwrap() - 1];
    for ring in stage.records_of("sq.ring") {
        println!(
            "ring {} {:<15} score {:>8.0} ring {:>8.0} idle {:>5.0} post {:>7.0}",
            ring["ring"],
            name(ring["seat_id"].as_str().unwrap()),
            units(ring, "score") as f64 / UNITS as f64,
            units(ring, "ring_score") as f64 / UNITS as f64,
            units(ring, "idle_paid") as f64 / UNITS as f64,
            units(ring, "post") as f64 / UNITS as f64,
        );
    }
    for cut in stage.records_of("sq.cut") {
        println!("cut ring {}: {:?}", cut["ring"], cut["cut"]);
    }
    let first = super::market::SETTLE_STEPS + super::market::WARMUP_STEPS;
    for open in stage.records_of("sq.market_open") {
        for e in open["opening"]["value"].as_array().into_iter().flatten() {
            let step = e["step"].as_u64().unwrap();
            if step <= first + 2 * rules.steps_per_ring {
                println!("episode {e}");
            }
        }
    }
}

/// What a blind drop is worth: the harness field's `Uploaded full` (which never drops by rule)
/// drops at a tenth of ring `r`, and its ring score is set against the same match without the
/// drop. The rings before are identical, so the difference is the drop's alone. Prints, per ring,
/// the mean gain, how often it gained and how often its `post` was positive.
#[test]
#[ignore = "slow: 140 demo matches"]
fn what_a_blind_drop_is_worth() {
    let seeds: Vec<u64> =
        (1..=std::env::var("SQ_SEEDS").map_or(20, |s| s.parse().unwrap())).collect();
    let rules = rules_of("demo");
    let at = (rules.steps_per_ring / 10).max(1) + 1;
    let ring_score = |run: &MatchRun, ring: u64| {
        run.stages[0]
            .records_of("sq.ring")
            .iter()
            .find(|r| r["ring"] == ring && r["seat_id"] == "s7")
            .map(|r| (units(r, "ring_score"), units(r, "post")))
    };
    let base: Vec<MatchRun> = seeds
        .iter()
        .map(|&s| tuned(field("demo", s)).run())
        .collect();
    println!("| Ring | Drops | Mean gain | Gained | post > 0 |\n| --- | --- | --- | --- | --- |");
    let (mut all_n, mut all_gain, mut all_pos) = (0, 0, 0);
    for ring in 1..RINGS as u64 {
        let (mut n, mut sum, mut gained, mut positive) = (0, 0i128, 0, 0);
        for (i, &seed) in seeds.iter().enumerate() {
            let Some((plain, _)) = ring_score(&base[i], ring) else {
                continue;
            };
            let run = tuned(field("demo", seed))
                .act(
                    0,
                    ring_step_ms(&rules, ring as usize, 1) + 1,
                    Actor::Seat("s7".into()),
                    json!({"type": "drop", "at_step": at}),
                )
                .run();
            let Some((dropped, post)) = ring_score(&run, ring) else {
                continue;
            };
            n += 1;
            sum += dropped - plain;
            gained += usize::from(dropped > plain);
            positive += usize::from(post > 0);
        }
        all_n += n;
        all_gain += gained;
        all_pos += positive;
        println!(
            "| {ring} | {n} | {:.0} | {gained} | {positive} |",
            sum as f64 / n.max(1) as f64 / UNITS as f64
        );
    }
    println!("| all | {all_n} | | {all_gain} | {all_pos} |");
}
