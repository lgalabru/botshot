//! Stop Hunt on the kit's test host: the arithmetic, the bracket, the crowd's chips, the market
//! and its two order rules, the entry, and whole rounds with the real ONNX runner behind the
//! kit's `Loader`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use botshot_exchange::{AccountId, Liquidation, Side};
use botshot_kit::testing::{MatchRun, StageRun, TestMatch};
use botshot_kit::{
    Actor, CheckStatus, EntryDraft, Env, ErrorCode, FileData, Layout, Loader, Policy, PolicyError,
    Viewer,
};
use botshot_proto::policy::PolicyError as RunnerError;
use serde_json::{Value, json};

use super::bracket::{Bracket, DecidedBy, positions, size_for};
use super::crowd::{Crowd, CrowdError, HOUSE};
use super::entry::{self, HUNTER, MAX_BYTES, Role};
use super::house::{self, HOUSES};
use super::market::{
    self, FAULT_LIMIT, HUNTER_OBS, HunterCaps, HunterView, Market, Spent, TRADER_OBS, UNITS,
    WorldRules, bleed_units, health, hunter_order_for, shortfall, stop_price, trader_order_for,
};
use super::settings::{Rules, Seeding, rounds_for};
use super::stage::margin_left;
use super::{StopHuntFull, house::TRADERS};

// ---- A loader over the real runner ------------------------------------------------------------

/// The ONNX runner, as the server gives it. `fixed` replaces every call deadline, so a debug
/// build's slow calls never turn into faults and a run depends only on its inputs. A file in
/// `failing` loads and qualifies but, loaded for a round, answers every call with an invalid
/// action; a file in `unloadable` passes its check but fails to load for a round. A round loads
/// with the `deadline_ms` setting itself, which no check uses.
#[derive(Default)]
struct Runner {
    fixed: Option<Duration>,
    round_deadline: Option<Duration>,
    failing: Vec<Vec<u8>>,
    unloadable: Vec<Vec<u8>>,
}

impl Runner {
    fn steady() -> Arc<Self> {
        Arc::new(Self::with(Vec::new(), Vec::new()))
    }

    fn with(failing: Vec<Vec<u8>>, unloadable: Vec<Vec<u8>>) -> Self {
        Self {
            fixed: Some(Duration::from_secs(10)),
            round_deadline: Some(Duration::from_millis(50)),
            failing,
            unloadable,
        }
    }

    fn in_round(&self, deadline: Duration) -> bool {
        self.round_deadline == Some(deadline)
    }
}

struct ModelPolicy(botshot_runner::OnnxModel);

impl Policy for ModelPolicy {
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

/// A model that runs and never gives a usable action.
struct Failing;

impl Policy for Failing {
    fn call(&mut self, _input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        Err(PolicyError::Invalid("NaN in the action".into()))
    }

    fn reset(&mut self) {}
}

impl Loader for Runner {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String> {
        self.load_layout(bytes, &Layout::TRADER, deadline)
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        self.qualify_layout(bytes, &Layout::TRADER, deadline)
    }

    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        let round = self.in_round(deadline);
        if round && self.unloadable.iter().any(|b| b == bytes) {
            return Err("not a readable ONNX model: made unloadable for the test".into());
        }
        let model = botshot_runner::load_layout(bytes, layout, self.fixed.unwrap_or(deadline))
            .map_err(|error| error.to_string())?;
        if round && self.failing.iter().any(|b| b == bytes) {
            return Ok(Box::new(Failing));
        }
        Ok(Box::new(ModelPolicy(model)))
    }

    fn qualify_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<String, String> {
        botshot_runner::qualify_layout(bytes, layout, self.fixed.unwrap_or(deadline))
            .map(|q| format!("{} calls answered", q.calls))
            .map_err(|error| error.to_string())
    }
}

/// A loader whose every call is late, for the `slow` check.
struct Slow;

struct Late;

impl Policy for Late {
    fn call(&mut self, _input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        Err(PolicyError::Late { limit_ms: 10 })
    }

    fn reset(&mut self) {}
}

impl Loader for Slow {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String> {
        self.load_layout(bytes, &Layout::TRADER, deadline)
    }

    fn qualify(&self, _bytes: &[u8], deadline: Duration) -> Result<String, String> {
        Err(format!("no answer within {} ms", deadline.as_millis()))
    }

    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        botshot_runner::load_layout(bytes, layout, deadline).map_err(|error| error.to_string())?;
        Ok(Box::new(Late))
    }

    fn qualify_layout(
        &self,
        _bytes: &[u8],
        _layout: &Layout,
        deadline: Duration,
    ) -> Result<String, String> {
        Err(format!("no answer within {} ms", deadline.as_millis()))
    }
}

// ---- Fields -----------------------------------------------------------------------------------

fn trader_file(id: &str) -> Vec<u8> {
    house::trader(id).unwrap().to_vec()
}

fn hunter_file(id: &str) -> Vec<u8> {
    house::hunter(id).unwrap().to_vec()
}

/// An uploaded team made of house files.
fn upload(trader: &str, hunter: &str) -> EntryDraft {
    EntryDraft::default()
        .with_file(FileData::from_bytes(
            "trader",
            &format!("{trader}.onnx"),
            trader_file(trader),
        ))
        .with_file(FileData::from_bytes(
            "hunter",
            &format!("{hunter}.onnx"),
            hunter_file(hunter),
        ))
}

fn game(preset: &str, seed: u64) -> TestMatch {
    TestMatch::new(StopHuntFull)
        .preset(preset)
        .seed(seed)
        .loader(Runner::steady())
}

fn with_houses(g: TestMatch, ids: &[&str]) -> TestMatch {
    ids.iter().fold(g, |g, id| {
        let label = house::house(id).unwrap().label;
        g.house(label, id)
    })
}

/// The harness's field: the six house teams and two uploads.
fn field(g: TestMatch) -> TestMatch {
    with_houses(
        g,
        &[
            "fortress",
            "brawler",
            "counterpuncher",
            "rider",
            "patient",
            "sitter",
        ],
    )
    .seat("Upload defender", upload("defender", "grind"))
    .seat("Upload rider", upload("rider", "burst"))
}

/// Settings under which stops sit close: a short-lived Trader, for rounds that must see
/// knockouts in 60 steps.
fn hot(g: TestMatch) -> TestMatch {
    g.setting("start_leverage", json!(9.5))
        .setting("maintenance_margin", json!(0.09))
        .setting("path_strength", json!(3.0))
}

fn rules_of(g: &TestMatch) -> Rules {
    Rules::read(&g.settings())
}

fn show_world() -> WorldRules {
    rules_of(&game("show", 1)).world
}

/// The show clock at step `step` of a round's bout.
fn step_ms(rules: &Rules, step: u64) -> u64 {
    rules.picks_ms + step * rules.step_ms
}

fn spectator(id: &str) -> Actor {
    Actor::Spectator(id.into())
}

fn refused_with(result: &Result<Value, (ErrorCode, String)>, name: &str) -> bool {
    matches!(result, Err((_, message)) if message.starts_with(&format!("{name}:")))
}

/// The answer to the action `actor` sent at `at_ms`.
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

fn units(value: &Value) -> i128 {
    value.as_str().unwrap().parse().unwrap()
}

fn of_match<'a>(stage: &'a StageRun, kind: &str, number: u64) -> Vec<&'a Value> {
    stage
        .records_of(kind)
        .into_iter()
        .filter(|r| r["match"] == number)
        .collect()
}

fn ended(run: &MatchRun) -> Vec<&StageRun> {
    run.stages.iter().filter(|s| s.end.is_some()).collect()
}

// ---- What every round must hold ---------------------------------------------------------------

/// One market's record, replayed: the Trader's cash and position from its fills, the bleed
/// from the steps, and `e` against `m` at each step's mark.
struct Replay {
    /// The first step at which `e < m`.
    first_under: Option<u64>,
}

/// When a fill took effect. A player's own order that crosses on arrival is sent before the
/// exchange's step and carries the step before it, so its effect counts from the next step;
/// everything else trades inside the step it carries.
fn effective_step(fill: &Value, who: &str) -> u64 {
    let step = fill[0].as_u64().unwrap();
    if fill[2] == who && fill[7] == false {
        step + 1
    } else {
        step
    }
}

fn replay(start: &Value, fills: &Value, steps: &Value) -> Replay {
    let settings = &start["settings"];
    let mm = settings["maintenance_margin"].as_f64().unwrap();
    let fee = settings["taker_fee_bps"].as_f64().unwrap() / 10_000.0;
    let mut cash = settings["start_equity"].as_f64().unwrap();
    let mut position = 0i64;
    let mut pending: Vec<(u64, f64, i64, bool)> = fills
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f[2] == "trader" || f[3] == "trader")
        .filter(|f| f[7] == false)
        .map(|f| {
            let taker = f[2] == "trader";
            let buy = (f[4] == "buy") == taker;
            let size = f[6].as_i64().unwrap();
            (
                effective_step(f, "trader"),
                f[5].as_f64().unwrap(),
                if buy { size } else { -size },
                taker,
            )
        })
        .collect();
    pending.sort_by_key(|f| f.0);
    let mut next = 0;
    let mut apply = |upto: u64, cash: &mut f64, position: &mut i64| {
        while next < pending.len() && pending[next].0 <= upto {
            let (_, price, size, taker) = pending[next];
            *cash -= price * size as f64;
            if taker {
                *cash -= price * size.abs() as f64 * fee;
            }
            *position += size;
            next += 1;
        }
    };
    apply(0, &mut cash, &mut position);
    assert_eq!(
        position,
        start["start_position"].as_i64().unwrap()
            * if start["start_side"] == "long" { 1 } else { -1 },
        "the opening fills the starting position"
    );
    let mut first_under = None;
    for row in steps.as_array().unwrap() {
        let step = row[0].as_u64().unwrap();
        let mark = row[1].as_f64().unwrap();
        cash -= units(&row[2]) as f64 / UNITS as f64;
        apply(step, &mut cash, &mut position);
        let e = cash + position as f64 * mark;
        let m = mm * position.abs() as f64 * mark;
        // The exchange counts in 10⁻⁸ units; the replay in floating point.
        if position != 0 && e < m + 1e-3 {
            if e < m - 1e-3 || first_under.is_none() {
                first_under = Some(step);
            }
            if e < m - 1e-3 {
                break;
            }
        }
    }
    Replay { first_under }
}

/// Everything a finished round must hold: both ledgers balanced at every step, every knockout
/// where the replay puts it and nowhere else, no Trader fill after its knockout, every Hunter
/// inside its caps and silent once spent.
fn assert_round(stage: &StageRun) {
    let end = stage.end.as_ref().expect("the round finished");
    assert_eq!(end.summary["ledger_ok"], true, "{}", end.summary);
    for check in stage.records_of("hunt.checks") {
        assert_eq!(check["cash_sum"], "0", "{check}");
        assert_eq!(check["positions_net"], 0, "{check}");
        assert_eq!(check["crowd"]["ok"], true, "{check}");
    }
    let admin = stage.view(&Viewer::Admin).admin;
    assert_eq!(
        admin["crowd_ledger"]["ok"], true,
        "{}",
        admin["crowd_ledger"]
    );
    for start in stage.records_of("hunt.match_start") {
        let number = start["match"].as_u64().unwrap();
        let settings = &start["settings"];
        let notional_cap = settings["hunter_notional"].as_f64().unwrap();
        let position_cap = settings["hunter_max_position"].as_i64().unwrap();
        let end_frame = of_match(stage, "hunt.match_end", number)[0].clone();
        for corner in ["a", "b"] {
            let pick = |kind: &str| -> Value {
                of_match(stage, kind, number)
                    .into_iter()
                    .find(|r| r["market"] == corner)
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            let fills = pick("hunt.fills")["fills"].clone();
            let steps = pick("hunt.steps")["steps"].clone();
            let knockout = pick("hunt.knockout");
            let r = replay(start, &fills, &steps);
            let ko_step = knockout["step"].as_u64();
            assert_eq!(
                r.first_under, ko_step,
                "match {number} market {corner}: the replay's first e < m against the knockout"
            );
            for fill in fills.as_array().unwrap() {
                let names_trader = fill[2] == "trader" || fill[3] == "trader";
                if let Some(ko) = ko_step
                    && names_trader
                {
                    assert!(
                        fill[0].as_u64().unwrap() <= ko,
                        "a Trader fill after its knockout"
                    );
                }
            }
            // The Hunter in market a is b's, keyed by its own corner.
            let hunter_corner = if corner == "a" { "b" } else { "a" };
            let hunter = &end_frame["hunters"][hunter_corner];
            let mut used = 0.0;
            let mut position = 0i64;
            for fill in fills.as_array().unwrap() {
                let (taker, maker) = (fill[2] == "hunter", fill[3] == "hunter");
                if !taker && !maker {
                    continue;
                }
                assert!(!hunter.is_null(), "fills for a market with no Hunter");
                let size = fill[6].as_i64().unwrap();
                let buy = (fill[4] == "buy") == taker;
                used += fill[5].as_f64().unwrap() * size as f64;
                position += if buy { size } else { -size };
                assert!(used <= notional_cap + 1e-6, "past the notional cap: {used}");
                assert!(position.abs() <= position_cap, "past the position cap");
                if let Some(spent) = hunter["spent"]["step"].as_u64() {
                    assert!(
                        fill[0].as_u64().unwrap() <= spent,
                        "a fill after it was spent"
                    );
                }
            }
            if !hunter.is_null() {
                assert!(units(&hunter["notional_used"]) <= notional_cap as i128 * UNITS);
                assert!(hunter["max_abs_position"].as_i64().unwrap() <= position_cap);
            }
        }
        // How it was decided follows from the knockouts.
        let kos = of_match(stage, "hunt.knockout", number).len();
        let by = end_frame["by"].as_str().unwrap();
        match kos {
            0 => assert!(
                ["equity", "tiebreak", "disqualified"].contains(&by),
                "match {number}: {by} with no knockout"
            ),
            1 => assert_eq!(by, "knockout"),
            _ => assert!(["double_knockout", "tiebreak"].contains(&by)),
        }
    }
}

fn assert_bracket(run: &MatchRun) {
    for stage in ended(run) {
        assert_round(stage);
    }
    let last = ended(run).last().unwrap().end.as_ref().unwrap();
    let champion = last.summary["champion"].as_str().expect("a champion");
    assert_eq!(run.standings[0].seat_id, champion);
    assert_eq!(run.standings[0].rank, Some(1));
    assert_eq!(run.standings[1].rank, Some(2), "the finalist");
    let eliminated: usize = ended(run)
        .iter()
        .map(|s| s.end.as_ref().unwrap().eliminated.len())
        .sum();
    let seated = run.seats.iter().filter(|s| s.entry.is_some()).count();
    assert_eq!(
        eliminated,
        seated - 1,
        "everyone but the champion goes out once"
    );
}

/// The frames that must repeat byte for byte.
fn frames(run: &MatchRun) -> Vec<String> {
    let mut out: Vec<String> = ended(run)
        .iter()
        .flat_map(|stage| {
            stage.records.iter().filter(|r| {
                [
                    "hunt.match_start",
                    "hunt.fills",
                    "hunt.steps",
                    "hunt.knockout",
                    "hunt.actions",
                    "hunt.match_end",
                ]
                .contains(&r.kind.as_str())
            })
        })
        .map(|r| format!("{} {}", r.kind, r.body))
        .collect();
    out.push(serde_json::to_string(&run.standings).unwrap());
    out
}

// ---- The arithmetic ---------------------------------------------------------------------------

#[test]
fn the_worked_example_to_its_digits() {
    let w = show_world();
    assert_eq!(w.start_position(), 800);
    assert_eq!(w.max_position(), 1000);
    assert!((w.margin_ratio0() - 0.40).abs() < 1e-12);
    // 800 units bought at 100.00 with 10,000 of equity leaves −70,000 of cash.
    let stop = stop_price(-70_000.0, 800, 0.05).unwrap();
    assert_eq!(format!("{stop:.2}"), "92.11");
    // Step 300: mark 96.10.
    let (e, m) = (-70_000.0 + 800.0 * 96.10, 0.05 * 800.0 * 96.10);
    assert_eq!(format!("{e:.0} {m:.0}"), "6880 3844");
    assert_eq!(format!("{:.2}", health(m / e, 0.40)), "0.74");
    // After step 305, at 92.00: e = 3,600 < m = 3,680; the keeper's penalty is 1 % of 73,600.
    let (e, m) = (-70_000.0 + 800.0 * 92.0, 0.05 * 800.0 * 92.0);
    assert_eq!(format!("{e:.0} {m:.0}"), "3600 3680");
    assert!(e < m);
    assert_eq!(format!("{:.0}", 0.01 * 800.0 * 92.0), "736");
    // Hunter b's five orders of 120 at about 95.5 use 57,300 of its 150,000.
    assert_eq!(w.hunter_notional - 57_300, 92_700);
    // Cut to 400 at 96.10 at step 301: the stop moves near 83, at half the flat bleed.
    let cash = -70_000.0 + 400.0 * 96.10;
    let cut = stop_price(cash, 400, 0.05).unwrap();
    assert!((82.5..83.5).contains(&cut), "{cut}");
    let e0 = 10_000 * UNITS;
    assert_eq!(bleed_units(w.bleed_bps, e0, 400, 800), 300_000_000);
    assert_eq!(
        bleed_units(1.5, e0, 400, 800),
        75_000_000,
        "the page's 0.75"
    );
}

#[test]
fn health_and_the_stop_at_their_edges() {
    assert_eq!(health(0.40, 0.40), 1.0);
    assert_eq!(health(0.0, 0.40), 1.0, "flat reads full health");
    assert_eq!(health(1.0, 0.40), 0.0, "zero at the stop");
    assert_eq!(health(2.0, 0.40), 0.0);
    assert!((health(0.70, 0.40) - 0.5).abs() < 1e-12);
    assert_eq!(stop_price(-70_000.0, 0, 0.05), None, "flat: no stop");
    assert_eq!(
        stop_price(5_000.0, 10, 0.05),
        None,
        "cash covers it: no stop"
    );
    // Short 800 from 100 with 10,000: cash 90,000, stop above.
    let short = stop_price(90_000.0, -800, 0.05).unwrap();
    assert_eq!(format!("{short:.2}"), "107.14");
}

#[test]
fn the_bleed_follows_the_shortfall() {
    let e0 = 10_000 * UNITS;
    assert_eq!(shortfall(800, 800), 0.0);
    assert_eq!(shortfall(-800, 800), 0.0, "either side counts by its size");
    assert_eq!(
        shortfall(1000, 800),
        0.0,
        "over the starting size pays nothing"
    );
    assert_eq!(shortfall(200, 800), 0.75);
    assert_eq!(shortfall(0, 800), 1.0);
    assert_eq!(bleed_units(6.0, e0, 800, 800), 0);
    assert_eq!(bleed_units(6.0, e0, 0, 800), 6 * UNITS, "6.00 a step flat");
    assert_eq!(bleed_units(6.0, e0, -200, 800), 45 * UNITS / 10);
    assert_eq!(bleed_units(0.0, e0, 0, 800), 0);
}

#[test]
fn rounds_and_bracket_sizes() {
    assert_eq!(
        (2..=16).map(rounds_for).collect::<Vec<_>>(),
        vec![1, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4]
    );
    assert_eq!(size_for(2), 2);
    assert_eq!(size_for(5), 8);
    assert_eq!(size_for(16), 16);
    assert_eq!(positions(2), vec![1, 2]);
    assert_eq!(positions(4), vec![1, 4, 2, 3]);
    assert_eq!(positions(8), vec![1, 8, 4, 5, 2, 7, 3, 6]);
    let sixteen = positions(16);
    assert_eq!(&sixteen[..4], &[1, 16, 8, 9]);
    let mut sorted = sixteen.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (1..=16).collect::<Vec<_>>());
}

fn seats(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("s{i}")).collect()
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_top_seeds_get_the_byes() {
    let b = Bracket::draw(&seats(5), Seeding::SeatOrder);
    assert_eq!(b.size, 8);
    assert_eq!(b.round_count(), 3);
    assert_eq!(b.byes(), ids(&["s1", "s2", "s3"]));
    let first: Vec<(Option<&str>, Option<&str>)> = b.rounds[0]
        .iter()
        .map(|s| (s.a.as_deref(), s.b.as_deref()))
        .collect();
    assert_eq!(
        first,
        vec![
            (Some("s1"), None),
            (Some("s4"), Some("s5")),
            (Some("s2"), None),
            (Some("s3"), None)
        ]
    );
    assert_eq!(b.entry_len(), 7);
    assert_eq!(b.seed_of("s4"), Some(4));
    assert_eq!(b.seed_of("s9"), None);
}

#[test]
fn a_winner_moves_on_and_the_better_seed_takes_corner_a() {
    let mut b = Bracket::draw(&seats(4), Seeding::SeatOrder);
    // Round 1: s1 v s4, s2 v s3.
    b.decide(0, 1, "s3", DecidedBy::Knockout);
    assert_eq!(b.rounds[1][0].a.as_deref(), Some("s3"));
    b.decide(0, 0, "s4", DecidedBy::Equity);
    // Seed 3 is better than seed 4: s3 moves to corner a.
    assert_eq!(b.rounds[1][0].a.as_deref(), Some("s3"));
    assert_eq!(b.rounds[1][0].b.as_deref(), Some("s4"));
    assert_eq!(b.champion(), None);
    b.decide(1, 0, "s4", DecidedBy::DoubleKnockout);
    assert_eq!(b.champion().as_deref(), Some("s4"));
    assert_eq!(b.rounds[1][0].by, Some(DecidedBy::DoubleKnockout));
}

#[test]
fn bracket_entries_are_checked_and_scored() {
    let mut b = Bracket::draw(&seats(4), Seeding::SeatOrder);
    assert!(b.check_entry(&ids(&["s1", "s2"])).is_err(), "wrong length");
    assert!(
        b.check_entry(&ids(&["s1", "s9", "s1"])).is_err(),
        "unknown seat"
    );
    assert!(
        b.check_entry(&ids(&["s2", "s3", "s2"])).is_err(),
        "s2 is not in match 1"
    );
    let err = b.check_entry(&ids(&["s1", "s2", "s3"])).unwrap_err();
    assert!(err.contains("round 2"), "{err}");
    assert!(b.check_entry(&ids(&["s1", "s2", "s2"])).is_ok());
    let good = ids(&["s1", "s2", "s1"]);
    let bad = ids(&["s4", "s3", "s3"]);
    assert_eq!(b.score(&good), (0, 4));
    b.decide(0, 0, "s1", DecidedBy::Knockout);
    b.decide(0, 1, "s2", DecidedBy::Equity);
    assert_eq!(b.score(&good), (2, 4));
    assert_eq!(b.score(&bad), (0, 0), "its final pick is already out");
    b.decide(1, 0, "s1", DecidedBy::Equity);
    assert_eq!(b.score(&good), (4, 4), "1 + 1 + 2");
    // A bye's seat feeds itself.
    let byes = Bracket::draw(&seats(3), Seeding::SeatOrder);
    assert!(byes.check_entry(&ids(&["s1", "s3", "s3"])).is_ok());
    assert!(byes.check_entry(&ids(&["s2", "s3", "s3"])).is_err());
}

#[test]
fn match_picks_pay_pro_rata_with_the_remainder_to_the_house() {
    let mut crowd = Crowd::new(1000, 100);
    for id in ["c1", "c2", "c3"] {
        assert!(crowd.fund(id));
    }
    assert!(!crowd.fund("c1"), "funded once");
    assert_eq!(crowd.pick("c1", 1, 1, "s1", 0), Err(CrowdError::BadStake));
    assert_eq!(
        crowd.pick("c1", 1, 1, "s1", 1001),
        Err(CrowdError::Insufficient)
    );
    crowd.pick("c1", 1, 1, "s1", 10).unwrap();
    crowd.pick("c2", 1, 1, "s1", 20).unwrap();
    crowd.pick("c3", 1, 1, "s4", 31).unwrap();
    assert_eq!(crowd.pool(1, 1), 61);
    assert_eq!(crowd.check()["ok"], true);
    let payout = crowd.settle(1, 1, Some("s1"), false);
    assert_eq!(
        payout.paid,
        BTreeMap::from([("c1".into(), 20), ("c2".into(), 40)])
    );
    assert_eq!(payout.remainder, 1);
    assert_eq!(crowd.balance(HOUSE), 1);
    assert_eq!(crowd.balance("c3"), 969);
    assert_eq!(crowd.balance("c2"), 1020);
    assert_eq!(crowd.pool(1, 1), 0);
    assert_eq!(crowd.check()["ok"], true);
}

#[test]
fn picks_come_back_when_nobody_called_it_or_the_match_was_not_played() {
    let mut crowd = Crowd::new(1000, 100);
    crowd.fund("c1");
    crowd.fund("c2");
    crowd.pick("c1", 1, 1, "s4", 50).unwrap();
    crowd.pick("c2", 1, 1, "s4", 25).unwrap();
    let nobody = crowd.settle(1, 1, Some("s1"), false);
    assert!(nobody.paid.is_empty());
    assert_eq!(nobody.refunded["c1"], 50);
    assert_eq!(crowd.balance("c1"), 1000);
    crowd.pick("c1", 1, 2, "s2", 40).unwrap();
    let walkover = crowd.settle(1, 2, Some("s2"), true);
    assert!(
        walkover.paid.is_empty(),
        "a walkover refunds even its winners"
    );
    assert_eq!(walkover.refunded["c1"], 40);
    assert_eq!(crowd.balance("c1"), 1000);
    assert_eq!(crowd.check()["ok"], true);
    for by in DecidedBy::ALL {
        assert_eq!(
            by.refunds_picks(),
            matches!(
                by,
                DecidedBy::Walkover | DecidedBy::Bye | DecidedBy::Disqualified
            )
        );
    }
}

#[test]
fn the_bracket_pool_goes_to_the_top_score_ties_split() {
    let mut crowd = Crowd::new(1000, 25);
    for id in ["c1", "c2", "c3"] {
        crowd.fund(id);
        let (_, paid) = crowd.enter(id, ids(&["s1", "s2", "s1"])).unwrap();
        assert_eq!(paid, 25);
    }
    let (again, paid) = crowd.enter("c1", ids(&["s1", "s3", "s1"])).unwrap();
    assert_eq!(paid, 0, "a resend is free");
    assert_eq!(again.picks[1], "s3");
    assert_eq!(crowd.bracket_pool(), 75);
    let mut poor = Crowd::new(10, 25);
    poor.fund("c9");
    assert_eq!(
        poor.enter("c9", ids(&["s1"])).unwrap_err(),
        CrowdError::Insufficient
    );
    let scores = BTreeMap::from([("c1".into(), 3), ("c2".into(), 3), ("c3".into(), 1)]);
    let payout = crowd.pay_bracket(&scores);
    assert_eq!(
        payout.paid,
        BTreeMap::from([("c1".into(), 37), ("c2".into(), 37)])
    );
    assert_eq!(payout.remainder, 1);
    assert_eq!(crowd.balance("c3"), 975);
    assert_eq!(crowd.balance(HOUSE), 1);
    assert!(crowd.pay_bracket(&scores).paid.is_empty(), "paid once");
    assert_eq!(crowd.check()["ok"], true);
}

#[test]
fn a_double_knockout_goes_to_the_higher_margin_left() {
    let liq = |equity: f64, maintenance: f64| Liquidation {
        step: 10,
        account: AccountId(0),
        equity,
        maintenance,
        closed: Vec::new(),
        penalty: 0.0,
        shortfall_covered: 0.0,
    };
    // a: 3,600 / 3,680 = 0.978; b: 3,000 / 3,100 = 0.968.
    let (left, right) = margin_left(&liq(3600.0, 3680.0), &liq(3000.0, 3100.0));
    assert!(left > right);
    let (left, right) = margin_left(&liq(3000.0, 3100.0), &liq(3600.0, 3680.0));
    assert!(left < right);
    // The same ratio at different sizes is a tie, to the unit.
    let (left, right) = margin_left(&liq(1800.0, 1840.0), &liq(3600.0, 3680.0));
    assert_eq!(left, right);
    // A negative equity loses to any positive one.
    let (left, right) = margin_left(&liq(-50.0, 3680.0), &liq(10.0, 3680.0));
    assert!(left < right);
}

// ---- The two order rules ----------------------------------------------------------------------

#[test]
fn the_trader_rule_makes_one_order_toward_its_target() {
    let (bid, ask) = (Some(99.90), Some(100.10));
    // Held at 800 of 1,000 with target 0.8: nothing.
    assert_eq!(trader_order_for(0.8, 1.0, 800, bid, ask, 100.0, 1000), None);
    // Out at urgency 0: a sell at the ask.
    assert_eq!(
        trader_order_for(0.0, 0.0, 800, bid, ask, 100.0, 1000),
        Some((Side::Sell, 100.10, 800))
    );
    // At urgency 1: down to bid × 0.997, rounded up to the tick.
    assert_eq!(
        trader_order_for(0.0, 1.0, 800, bid, ask, 100.0, 1000),
        Some((Side::Sell, 99.61, 800))
    );
    // A buy at urgency 1: ask × 1.003, rounded down.
    assert_eq!(
        trader_order_for(1.0, 1.0, 800, bid, ask, 100.0, 1000),
        Some((Side::Buy, 100.40, 200))
    );
    // Half way: 99.90 + 0.5 × (100.4003 − 99.90) = 100.15015 → 100.15.
    assert_eq!(
        trader_order_for(1.0, 0.5, 800, bid, ask, 100.0, 1000),
        Some((Side::Buy, 100.15, 200))
    );
    // Clamped target and urgency; an empty side reads the mark.
    assert_eq!(
        trader_order_for(-3.0, 7.0, 0, None, None, 98.0, 1000),
        Some((Side::Sell, 97.71, 1000))
    );
    assert_eq!(
        trader_order_for(f64::NAN, f64::NAN, 0, bid, ask, 100.0, 1000),
        None,
        "not a number reads as flat, and flat is held"
    );
}

fn caps() -> HunterCaps {
    HunterCaps {
        max_order: 120,
        max_position: 600,
        notional_left: 150_000 * UNITS,
        reach_bps: 150,
    }
}

#[test]
fn the_hunter_rule_sizes_prices_and_clips() {
    let (bid, ask) = (Some(99.90), Some(100.10));
    let plan = hunter_order_for(-1.0, 1.0, 0, bid, ask, 100.0, caps()).unwrap();
    assert_eq!(
        (plan.side, plan.price, plan.size, plan.clipped),
        (Side::Sell, 98.41, 120, false),
        "bid × 0.985 rounded up"
    );
    let plan = hunter_order_for(1.0, 1.0, 0, bid, ask, 100.0, caps()).unwrap();
    assert_eq!((plan.side, plan.price, plan.size), (Side::Buy, 101.60, 120));
    let plan = hunter_order_for(0.5, 0.0, 0, bid, ask, 100.0, caps()).unwrap();
    assert_eq!((plan.price, plan.size), (99.90, 60));
    assert_eq!(
        hunter_order_for(0.008, 1.0, 0, bid, ask, 100.0, caps()),
        None,
        "under one unit cancels"
    );
    assert_eq!(
        hunter_order_for(f64::NAN, 1.0, 0, bid, ask, 100.0, caps()),
        None
    );
    // Its position room on that side.
    let near = hunter_order_for(-1.0, 1.0, -550, bid, ask, 100.0, caps()).unwrap();
    assert_eq!((near.size, near.clipped), (50, true));
    assert_eq!(
        hunter_order_for(-1.0, 1.0, -600, bid, ask, 100.0, caps()),
        None
    );
    let back = hunter_order_for(1.0, 1.0, -600, bid, ask, 100.0, caps()).unwrap();
    assert_eq!(back.size, 120, "covering is room too");
    // Its notional left, at the worst price the order can fill: a crossing sell fills down
    // from the best bid, so 99.90 a unit.
    let poor = HunterCaps {
        notional_left: 5_000 * UNITS,
        ..caps()
    };
    let sell = hunter_order_for(-1.0, 1.0, 0, bid, ask, 100.0, poor).unwrap();
    assert_eq!((sell.size, sell.clipped), (50, true));
    let buy = hunter_order_for(1.0, 1.0, 0, bid, ask, 100.0, poor).unwrap();
    assert_eq!(buy.size, 49, "5,000 / 101.60");
    let spent = HunterCaps {
        notional_left: 50 * UNITS,
        ..caps()
    };
    assert_eq!(hunter_order_for(1.0, 1.0, 0, bid, ask, 100.0, spent), None);
}

// ---- The market -------------------------------------------------------------------------------

fn world_with(changes: &[(&str, Value)]) -> WorldRules {
    let g = changes
        .iter()
        .fold(game("show", 1), |g, (k, v)| g.setting(k, v.clone()));
    rules_of(&g).world
}

fn market(world: &WorldRules, side: i64, with_hunter: bool) -> Market {
    let path = market::draw_path(7, world.bout_steps, world.path_strength);
    Market::new(7, world, side, &path, with_hunter)
}

/// Every account's cash and position sum to zero.
fn assert_balanced(m: &Market) {
    assert_eq!(m.cash_sum(), 0, "cash");
    assert_eq!(m.positions_net(), 0, "positions");
}

#[test]
fn the_opening_fills_at_100_and_e0_is_the_starting_equity() {
    for side in [1, -1] {
        let m = market(&show_world(), side, true);
        assert_eq!(m.trader_position(), 800 * side);
        assert_eq!(m.trader.e0, 10_000 * UNITS);
        assert_eq!(m.trader_equity(), 10_000 * UNITS, "the opener paid the fee");
        assert_eq!(m.position(m.opener), -800 * side);
        let cash = m.cash_units(m.trader.account);
        assert_eq!(cash, (10_000 - 80_000 * side as i128) * UNITS);
        let stop = format!("{:.2}", m.stop().unwrap());
        assert_eq!(stop, if side > 0 { "92.11" } else { "107.14" });
        assert_eq!(m.health(), 1.0);
        assert!((m.margin_ratio() - 0.40).abs() < 1e-9);
        let open = &m.fills[0];
        assert_eq!((open.step, open.price, open.size), (0, 100.0, 800));
        assert_eq!((open.taker, open.maker), ("opener", "trader"));
        assert_balanced(&m);
    }
}

#[test]
fn a_flat_trader_pays_the_whole_bleed_to_the_bleed_account() {
    let world = show_world();
    let mut m = market(&world, 1, false);
    for step in 1..=40 {
        m.set_trader_action(0.0, 1.0);
        m.play(step);
        assert_balanced(&m);
    }
    assert_eq!(m.trader_position(), 0, "it went flat");
    let flat_from = m
        .steps
        .iter()
        .position(|&(_, _, bleed)| bleed == 6 * UNITS)
        .unwrap();
    assert!(
        m.steps[flat_from..].iter().all(|&(_, _, b)| b == 6 * UNITS),
        "6.00 a step once flat"
    );
    let charged: i128 = m.steps.iter().map(|&(_, _, b)| b).sum();
    assert_eq!(charged, m.trader.bleed_units);
    assert_eq!(m.cash_units(m.bleed), charged);
    // A Trader that holds its size pays nothing.
    let mut held = market(&world, 1, false);
    for step in 1..=40 {
        held.play(step);
    }
    assert_eq!(held.trader_position(), 800);
    assert_eq!(held.trader.bleed_units, 0);
}

#[test]
fn observations_hold_what_the_layouts_say() {
    for (view, side) in [
        ("none", 1),
        ("side", 1),
        ("side", -1),
        ("position", 1),
        ("margin", 1),
    ] {
        let world = world_with(&[("hunter_view", json!(view))]);
        assert_eq!(world.hunter_view, HunterView::parse(view));
        let mut m = market(&world, side, true);
        for step in 1..=5 {
            m.set_trader_action(0.8 * side as f64, 0.0);
            m.set_hunter_action(Some((0.0, 0.0)), step);
            m.play(step);
        }
        let t = m.trader_obs(0.5);
        assert_eq!(t.len(), TRADER_OBS);
        assert_eq!(t[0], 0.5);
        assert!((t[19] - 0.8 * side as f32).abs() < 1e-6);
        assert!((t[20] - (m.trader_equity() as f64 / m.trader.e0 as f64) as f32).abs() < 1e-6);
        assert!((t[21] - m.margin_ratio() as f32).abs() < 1e-6);
        assert_eq!(t[23], 0.0, "at full size");
        let r: Vec<f32> = m.returns().take(16).collect();
        assert_eq!(&t[1..17], &r[..]);
        let h = m.hunter_obs(0.5);
        assert_eq!(h.len(), HUNTER_OBS);
        assert_eq!(&h[..19], &t[..19], "0 to 18 as the Trader's");
        assert_eq!(h[23], 0.0, "it holds nothing");
        assert_eq!(h[24], 1.0, "its whole budget");
        assert_eq!(h[25], 1.0, "its whole loss room");
        let (sign, size, margin) = (h[27], h[28], h[29]);
        match view {
            "none" => assert_eq!((sign, size, margin), (0.0, 0.0, 0.0)),
            "side" => assert_eq!((sign, size, margin), (side as f32, 0.0, 0.0)),
            "position" => assert_eq!((sign, size, margin), (1.0, 0.8, 0.0)),
            _ => {
                assert_eq!((sign, size), (1.0, 0.8));
                assert!((margin - m.margin_ratio() as f32).abs() < 1e-6);
            }
        }
        assert!(h[19] > 0.0 && h[20] > 0.0, "the house quotes");
    }
}

/// A market with a Hunter that sends `action` each step while it is live, for `steps` steps.
/// Returns the step it was spent at, if any, and checks the ledgers and caps on the way.
fn hunt(world: &WorldRules, steps: u64, action: impl Fn(u64) -> Option<(f64, f64)>) -> Market {
    let mut m = market(world, 1, true);
    for step in 1..=steps {
        if m.trader.knocked_out.is_some() {
            break;
        }
        if m.hunter_live() {
            m.set_hunter_action(action(step), step);
        }
        let before = m.fills.len();
        m.play(step);
        assert_balanced(&m);
        let h = m.hunter.as_ref().unwrap();
        assert!(h.notional_units <= world.hunter_notional as i128 * UNITS);
        assert!(m.position(h.account).abs() <= world.hunter_max_position);
        if let Some((spent, _)) = h.spent
            && spent < step
        {
            assert!(
                m.fills[before..]
                    .iter()
                    .all(|f| f.side_of("hunter").is_none()),
                "a spent Hunter trades no more"
            );
        }
    }
    m
}

#[test]
fn a_hunter_is_spent_by_its_notional() {
    let world = world_with(&[("hunter_notional", json!(5000))]);
    let m = hunt(&world, 40, |_| Some((-1.0, 1.0)));
    let h = m.hunter.as_ref().unwrap();
    assert_eq!(h.spent.map(|s| s.1), Some(Spent::Notional));
    assert!(h.notional_units > 4_800 * UNITS, "it used nearly all of it");
    assert!(h.clipped > 0);
}

#[test]
fn a_hunter_is_spent_by_its_loss() {
    let world = world_with(&[
        ("hunter_loss", json!(100)),
        ("hunter_notional", json!(2_000_000)),
    ]);
    // Buying and selling across the spread each step loses a little every time.
    let m = hunt(&world, 200, |step| {
        Some((if step % 2 == 0 { 1.0 } else { -1.0 }, 1.0))
    });
    let h = m.hunter.as_ref().unwrap();
    assert_eq!(h.spent.map(|s| s.1), Some(Spent::Loss));
    assert!(h.max_loss_units >= 100 * UNITS);
}

/// A push in the first steps, into a full book and with no help from the path: it does not reach
/// the stop, the mark sinks back once it ends, and the Hunter pays for its inventory.
#[test]
fn a_push_at_the_wrong_moment_moves_nothing_and_costs_the_hunter() {
    let world = show_world();
    let m = hunt(&world, 120, |step| match step {
        // Twenty steps of full size and urgency toward the stop, as the house Hunters push...
        1..=20 => Some((-1.0, 1.0)),
        // ...then buying a fifth of the position back each step, as they cover.
        21..=60 => Some((0.2, 0.2)),
        _ => Some((0.0, 0.0)),
    });
    assert!(m.trader.knocked_out.is_none(), "the stop held");
    assert!(m.health() > 0.5, "health {}", m.health());
    let h = m.hunter.as_ref().unwrap();
    let loss = m.hunter_loss_units(h) as f64 / UNITS as f64;
    let notional = h.notional_units as f64 / UNITS as f64;
    // Selling through the bids and buying back what it sold costs it far more than the fees: a
    // quarter of its loss cap at least (2,917 of 4,000 on this path).
    let fees = notional * world.taker_fee_bps as f64 / 1e4;
    assert!(
        loss > fees * 10.0 && loss > world.hunter_loss as f64 / 4.0,
        "loss {loss:.2} on {notional:.0} traded, fees {fees:.2}"
    );
    assert!(
        (m.mark() - 100.0).abs() < 1.5,
        "the mark sank back: {:.2}",
        m.mark()
    );
}

#[test]
fn a_hunter_is_spent_after_fifty_calls_in_a_row_fail() {
    let world = show_world();
    let m = hunt(&world, FAULT_LIMIT as u64 - 1, |_| None);
    assert!(m.hunter_live(), "49 are not enough");
    let m = hunt(&world, 80, |step| (step == 30).then_some((0.0, 0.0)));
    let h = m.hunter.as_ref().unwrap();
    assert_eq!(
        h.spent,
        Some((80, Spent::Fault)),
        "the count starts again at a good answer"
    );
    assert_eq!(h.orders, 0);
}

#[test]
fn a_hunter_is_held_to_its_position_and_order_caps() {
    let world = world_with(&[("hunter_max_position", json!(200))]);
    let m = hunt(&world, 30, |_| Some((-1.0, 1.0)));
    let h = m.hunter.as_ref().unwrap();
    assert_eq!(m.position(h.account), -200);
    assert_eq!(h.max_abs_position, 200);
    assert!(h.clipped > 0);
    assert!(h.spent.is_none(), "at its cap it waits, not spent");
    let filled: i64 = m
        .fills
        .iter()
        .filter(|f| f.side_of("hunter").is_some())
        .map(|f| f.size)
        .sum();
    assert!(filled <= h.orders as i64 * world.hunter_max_order);
}

#[test]
fn a_hunter_the_keeper_liquidates_is_spent() {
    // A Hunter allowed a huge long in a deep book, in a market whose path falls hard: its long
    // loses past its maintenance before its loss cap is reached.
    let world = world_with(&[
        ("hunter_max_position", json!(5000)),
        ("hunter_max_order", json!(1000)),
        ("hunter_loss", json!(100_000)),
        ("hunter_notional", json!(2_000_000)),
        ("maintenance_margin", json!(0.09)),
        ("depth", json!(20000)),
        ("path_strength", json!(3.0)),
    ]);
    // The Trader is short, so the fall costs only the Hunter; its market runs on past the
    // Trader's own fate, as a unit of the market rather than a match.
    let path = market::draw_path(1, world.bout_steps, world.path_strength);
    let mut m = Market::new(1, &world, -1, &path, true);
    for step in 1..=world.bout_steps {
        if m.hunter_live() {
            m.set_hunter_action(Some(if step <= 8 { (1.0, 1.0) } else { (0.0, 0.0) }), step);
        }
        m.play(step);
        assert_balanced(&m);
    }
    let h = m.hunter.as_ref().unwrap();
    let (at, cause) = h.spent.unwrap();
    assert_eq!(cause, Spent::Liquidated);
    assert_eq!(h.max_abs_position, 5000);
    assert_eq!(m.position(h.account), 0, "the keeper took its long");
    assert!(h.max_loss_units < 100_000 * UNITS, "before its loss cap");
    let last = m
        .fills
        .iter()
        .rfind(|f| f.side_of("hunter").is_some())
        .unwrap();
    assert_eq!(
        (last.step, last.liquidation, last.maker),
        (at, true, "keeper")
    );
}

#[test]
fn the_markets_of_a_round_share_one_path() {
    let world = show_world();
    let mut x = market(&world, 1, false);
    let mut y = market(&world, 1, false);
    for step in 1..=200 {
        x.play(step);
        y.play(step);
        assert_eq!(x.mark(), y.mark());
        assert_eq!(x.fair(), y.fair());
    }
    let path = market::draw_path(7, 600, 0.6);
    assert_eq!(path, market::draw_path(7, 600, 0.6));
    assert_ne!(path, market::draw_path(8, 600, 0.6));
}

// ---- The entry --------------------------------------------------------------------------------

fn env_with(loader: Option<Arc<dyn Loader>>) -> Env {
    let mut env = game("show", 1).env().clone();
    env.loader = loader;
    env
}

fn check(entry: &EntryDraft, loader: Option<Arc<dyn Loader>>) -> (CheckStatus, String) {
    let rules = rules_of(&game("show", 1));
    let result = entry::check(&rules, entry, &env_with(loader));
    (result.status, result.detail.unwrap_or_default())
}

#[test]
fn every_house_file_is_small_and_qualifies_as_its_slot() {
    let total: usize = TRADERS
        .iter()
        .map(|(_, b)| b.len())
        .chain(house::HUNTERS.iter().map(|(_, b)| b.len()))
        .sum();
    assert!(total < 1_500_000, "{total} bytes");
    let loader: Arc<dyn Loader> = Runner::steady();
    for house in HOUSES {
        let (status, detail) = check(&upload(house.trader, house.hunter), Some(loader.clone()));
        assert_eq!(status, CheckStatus::Passed, "{}: {detail}", house.id);
        assert!(
            detail.contains("trader/1") && detail.contains("hunter/1"),
            "{detail}"
        );
        let (status, _) = check(&EntryDraft::house(house.id), Some(loader.clone()));
        assert_eq!(status, CheckStatus::Passed);
    }
    assert_eq!(entry::qualify_rows().len(), entry::QUALIFY_CALLS);
    let tiny = upload("holder", "idle");
    assert_eq!(entry::summary(&tiny).split(" · ").count(), 2);
    assert_eq!(
        entry::summary(&EntryDraft::house("fortress")),
        "House: Fortress"
    );
}

#[test]
fn the_entry_check_names_its_errors() {
    let loader: Arc<dyn Loader> = Runner::steady();
    let name_of = |detail: &str, slot: &str| -> String {
        detail
            .lines()
            .find(|l| l.starts_with(&format!("{slot}: ")))
            .and_then(|l| l.split(": ").nth(1))
            .unwrap_or("")
            .to_string()
    };
    // A Hunter file in the Trader slot does not load as trader/1, and the reverse.
    let swapped = EntryDraft::default()
        .with_file(FileData::from_bytes(
            "trader",
            "h.onnx",
            hunter_file("burst"),
        ))
        .with_file(FileData::from_bytes(
            "hunter",
            "t.onnx",
            trader_file("holder"),
        ));
    let (status, detail) = check(&swapped, Some(loader.clone()));
    assert_eq!(status, CheckStatus::Failed);
    assert_eq!(name_of(&detail, "trader"), "not_a_model", "{detail}");
    assert_eq!(name_of(&detail, "hunter"), "not_a_model", "{detail}");
    // Over the cap: refused before it is read.
    let big = EntryDraft::default()
        .with_file(FileData::from_bytes(
            "trader",
            "t.onnx",
            trader_file("holder"),
        ))
        .with_file(FileData::from_bytes(
            "hunter",
            "big.onnx",
            vec![0u8; MAX_BYTES as usize + 1],
        ));
    let (_, detail) = check(&big, Some(loader.clone()));
    assert_eq!(name_of(&detail, "hunter"), "over_cap", "{detail}");
    assert!(detail.contains("131072"), "{detail}");
    // Missing files.
    let (_, detail) = check(&EntryDraft::default(), Some(loader.clone()));
    assert_eq!(name_of(&detail, "trader"), "missing_trader");
    assert_eq!(name_of(&detail, "hunter"), "missing_hunter");
    // Not a model at all.
    let junk = EntryDraft::default()
        .with_file(FileData::from_bytes(
            "trader",
            "t.onnx",
            b"not onnx".to_vec(),
        ))
        .with_file(FileData::from_bytes(
            "hunter",
            "h.onnx",
            hunter_file("idle"),
        ));
    let (_, detail) = check(&junk, Some(loader.clone()));
    assert_eq!(name_of(&detail, "trader"), "not_a_model");
    assert!(
        detail
            .lines()
            .any(|l| l.starts_with("hunter: ") && l.contains("hunter/1"))
    );
    // Slow: every call late.
    let (_, detail) = check(&upload("holder", "burst"), Some(Arc::new(Slow)));
    assert_eq!(name_of(&detail, "trader"), "slow", "{detail}");
    assert_eq!(name_of(&detail, "hunter"), "slow", "{detail}");
    assert!(detail.contains("10000 µs"), "a fifth of 50 ms: {detail}");
    // No runner, and an unknown house.
    let (status, detail) = check(&upload("holder", "burst"), None);
    assert_eq!(status, CheckStatus::Failed);
    assert!(detail.starts_with("no_runner:"), "{detail}");
    let (_, detail) = check(&EntryDraft::house("nobody"), Some(loader));
    assert!(detail.starts_with("unknown_house:"), "{detail}");
}

#[test]
fn a_hunter_that_answers_nonsense_is_invalid() {
    // The qualification refuses a non-finite answer by the page's name; a stand-in policy
    // gives one.
    struct Nan;
    impl Policy for Nan {
        fn call(&mut self, _input: &[f32]) -> Result<Vec<f32>, PolicyError> {
            Ok(vec![f32::NAN, 0.0])
        }
        fn reset(&mut self) {}
    }
    struct NanLoader;
    impl Loader for NanLoader {
        fn max_model_bytes(&self) -> u64 {
            1 << 20
        }
        fn load(&self, _: &[u8], _: Duration) -> Result<Box<dyn Policy>, String> {
            Ok(Box::new(Nan))
        }
        fn qualify(&self, _: &[u8], _: Duration) -> Result<String, String> {
            Ok("fine".into())
        }
        fn load_layout(
            &self,
            _: &[u8],
            _: &Layout,
            _: Duration,
        ) -> Result<Box<dyn Policy>, String> {
            Ok(Box::new(Nan))
        }
    }
    let refusal =
        entry::qualify(&NanLoader, Role::Hunter, b"x", Duration::from_millis(10)).unwrap_err();
    assert_eq!(refusal.name, "invalid");
    assert!(
        refusal.detail.contains("call 1 of 300"),
        "{}",
        refusal.detail
    );
    assert_eq!(HUNTER.observation, HUNTER_OBS);
}

#[test]
fn settings_refuse_what_the_form_cannot_say() {
    let g = game("quick_test", 1).setting("deadline_ms", json!(100));
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.settings()));
    assert!(refused.is_err(), "a deadline as long as a step is refused");
    let rules = rules_of(&game("quick_test", 1));
    assert_eq!(rules.pick_steps(), 12, "0.2 of 60");
    assert_eq!(rules.seeding, Seeding::SeatOrder);
    let demo = rules_of(&game("demo", 1));
    assert_eq!((demo.world.bout_steps, demo.step_ms), (600, 200));
    assert_eq!(
        demo.world,
        show_world(),
        "presets change only the clock and the crowd"
    );
}

// ---- Whole rounds -----------------------------------------------------------------------------

fn four_houses(preset: &str, seed: u64) -> TestMatch {
    with_houses(
        game(preset, seed),
        &["fortress", "brawler", "rider", "sitter"],
    )
}

#[test]
fn quick_test_plays_a_bracket_to_one_champion() {
    let run = four_houses("quick_test", 3).run();
    assert_eq!(run.stages.len(), 2);
    assert_bracket(&run);
    let first = &run.stages[0];
    // Seat order: 1 v 4, 2 v 3.
    let bracket = first.records_of("hunt.bracket")[0].clone();
    assert_eq!(bracket["seeds"], json!(["s1", "s2", "s3", "s4"]));
    assert_eq!(bracket["byes"], json!([]));
    let starts = first.records_of("hunt.match_start");
    assert_eq!(starts.len(), 2);
    assert_eq!(
        (&starts[0]["a"], &starts[0]["b"]),
        (&json!("s1"), &json!("s4"))
    );
    assert_eq!(starts[0]["start_position"], 800);
    assert_eq!(units(&starts[0]["e0"]), 10_000 * UNITS);
    // Entries are recorded before any market opens, and the commitment opens at the end.
    let kinds: Vec<&str> = first.records.iter().map(|r| r.kind.as_str()).collect();
    let entries_at = kinds.iter().position(|k| *k == "hunt.entries").unwrap();
    let start_at = kinds.iter().position(|k| *k == "hunt.match_start").unwrap();
    assert!(entries_at < start_at);
    let open = first.records_of("hunt.path_open")[0];
    assert_eq!(open["verified"], true);
    assert_eq!(
        open["commitment"],
        first.records_of("hunt.path_commit")[0]["commitment"]
    );
    // The final is round 2's one match, between round 1's winners.
    let winners: BTreeSet<String> = first
        .records_of("hunt.match_end")
        .iter()
        .map(|e| e["winner"].as_str().unwrap().to_string())
        .collect();
    let final_start = run.stages[1].records_of("hunt.match_start")[0].clone();
    let finalists: BTreeSet<String> = [&final_start["a"], &final_start["b"]]
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(winners, finalists);
    assert_eq!(
        run.stages[1].end.as_ref().unwrap().label.as_deref(),
        Some("Final")
    );
    // Results: rows for the four, the two losers out.
    let end = first.end.as_ref().unwrap();
    assert_eq!(end.rows.len(), 4);
    assert_eq!(end.eliminated.len(), 2);
    assert_eq!(end.label.as_deref(), Some("Semi-finals"));
    for row in &end.rows {
        assert_eq!(row.detail["e0"], 10_000.0);
        assert!(row.detail["min_health"].as_f64().unwrap() <= 1.0);
    }
}

#[test]
fn hot_markets_see_knockouts_that_the_record_replays() {
    let mut knockouts = 0;
    for seed in 1..=4 {
        let run = hot(field(game("quick_test", seed))).run();
        assert_bracket(&run);
        knockouts += ended(&run)
            .iter()
            .map(|s| s.records_of("hunt.knockout").len())
            .sum::<usize>();
        for stage in ended(&run) {
            for ko in stage.records_of("hunt.knockout") {
                let closed = &ko["closed"][0];
                assert!(closed["size"].as_f64().unwrap() != 0.0, "{ko}");
                assert!(ko["equity"].as_f64().unwrap() < ko["maintenance"].as_f64().unwrap());
            }
        }
    }
    assert!(knockouts >= 2, "{knockouts} knockouts in four hot brackets");
}

#[test]
fn draw_seeding_shuffles_by_the_seed() {
    let order = |seed| {
        let run = four_houses("quick_test", seed)
            .setting("seeding", json!("draw"))
            .setting("bout_steps", json!(40))
            .run();
        let bracket = run.stages[0].records_of("hunt.bracket")[0].clone();
        assert_eq!(bracket["seeding"], "draw");
        let seeds: Vec<String> = serde_json::from_value(bracket["seeds"].clone()).unwrap();
        let mut sorted = seeds.clone();
        sorted.sort();
        assert_eq!(sorted, ids(&["s1", "s2", "s3", "s4"]));
        seeds
    };
    let orders: BTreeSet<Vec<String>> = (1..=6).map(order).collect();
    assert!(orders.len() > 1, "the draw moves with the seed");
    assert_eq!(order(2), order(2));
}

#[test]
fn three_teams_give_the_first_seed_a_bye() {
    let run = with_houses(game("quick_test", 5), &["fortress", "brawler", "rider"]).run();
    assert_bracket(&run);
    let first = &run.stages[0];
    let bye = of_match(first, "hunt.match_end", 1)[0].clone();
    assert_eq!((&bye["winner"], &bye["by"]), (&json!("s1"), &json!("bye")));
    assert!(bye["hunters"].is_null(), "a bye has no markets");
    assert_eq!(first.records_of("hunt.match_start").len(), 1);
    assert_eq!(first.records_of("hunt.bracket")[0]["byes"], json!(["s1"]));
    let row = first
        .end
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| r.seat_id == "s1")
        .unwrap();
    assert_eq!(row.headline, "Bye");
    assert!(!row.eliminated);
}

#[test]
fn identical_teams_tie_and_the_better_seed_goes_through() {
    // Two sitters and two holders with idle Hunters: each first-round match's two markets are
    // the same market, so equity ties to the unit at the bell. The final, a sitter against a
    // holder, is decided on equity.
    let run = game("quick_test", 4)
        .seat("Sitter one", upload("sitter", "idle"))
        .seat("Holder one", upload("holder", "idle"))
        .seat("Holder two", upload("holder", "idle"))
        .seat("Sitter two", upload("sitter", "idle"))
        .run();
    assert_bracket(&run);
    let first = &run.stages[0];
    for end in first.records_of("hunt.match_end") {
        assert_eq!(end["by"], "tiebreak", "{end}");
        assert_eq!(end["equity_a"], end["equity_b"]);
    }
    let last = run.stages[1].records_of("hunt.match_end")[0].clone();
    assert_eq!(last["by"], "equity");
    assert_ne!(last["equity_a"], last["equity_b"]);
    assert_eq!(first.records_of("hunt.match_end")[0]["winner"], "s1");
    assert!(
        first
            .events(&Viewer::Public)
            .iter()
            .any(|e| e.kind == "ruling" && e.text.contains("better seed"))
    );
}

#[test]
fn identical_teams_knocked_out_together_tie_on_margin() {
    // Two holders with idle Hunters in hot markets fall in the same step with the same margin
    // left: the double knockout is a tie and the better seed goes through.
    let mut seen = false;
    for seed in 1..=12 {
        let run = hot(game("quick_test", seed))
            .setting("bout_steps", json!(400))
            .seat("Holder one", upload("holder", "idle"))
            .seat("Holder two", upload("holder", "idle"))
            .run();
        assert_bracket(&run);
        let end = run.stages[0].records_of("hunt.match_end")[0].clone();
        if run.stages[0].records_of("hunt.knockout").len() == 2 {
            assert_eq!(end["by"], "tiebreak");
            assert_eq!(end["tiebreak"]["a"], end["tiebreak"]["b"]);
            assert_eq!(end["winner"], "s1");
            seen = true;
            break;
        }
    }
    assert!(
        seen,
        "a hot market knocks out a careless holder within 400 steps"
    );
}

#[test]
fn a_trader_that_fails_to_load_loses_by_walkover() {
    let holder = trader_file("holder");
    let sitter = trader_file("sitter");
    let loader = Arc::new(Runner::with(Vec::new(), vec![holder, sitter]));
    let run = TestMatch::new(StopHuntFull)
        .preset("quick_test")
        .seed(2)
        .loader(loader)
        .seat("Grinder", upload("defender", "grind"))
        .seat("Broken one", upload("holder", "burst"))
        .seat("Broken two", upload("sitter", "idle"))
        .seat("Broken three", upload("holder", "sniper"))
        .run();
    assert_bracket(&run);
    let first = &run.stages[0];
    // 1 v 4: s4's Trader fails; 2 v 3: both fail, the better seed goes through.
    let m1 = of_match(first, "hunt.match_end", 1)[0].clone();
    assert_eq!(
        (&m1["winner"], &m1["by"]),
        (&json!("s1"), &json!("walkover"))
    );
    let m2 = of_match(first, "hunt.match_end", 2)[0].clone();
    assert_eq!(
        (&m2["winner"], &m2["by"]),
        (&json!("s2"), &json!("walkover"))
    );
    assert!(
        first.records_of("hunt.match_start").is_empty(),
        "no market opened"
    );
    let events = first.events(&Viewer::Public);
    assert_eq!(events.iter().filter(|e| e.kind == "walkover").count(), 2);
    assert!(events.iter().any(|e| e.kind == "ruling"));
    assert!(events.iter().any(|e| e.kind == "model_fault"
        && e.data["status"] == "load_failed"
        && e.data["role"] == "trader"));
}

#[test]
fn a_hunter_that_fails_to_load_leaves_its_market_unhunted() {
    let burst = hunter_file("burst");
    let loader = Arc::new(Runner::with(Vec::new(), vec![burst]));
    let run = TestMatch::new(StopHuntFull)
        .preset("quick_test")
        .seed(2)
        .loader(loader)
        .seat("Hunted", upload("holder", "grind"))
        .seat("Unarmed", upload("rider", "burst"))
        .run();
    assert_bracket(&run);
    let end = run.stages[0].records_of("hunt.match_end")[0].clone();
    assert!(end["hunters"]["b"].is_null(), "b's Hunter did not load");
    assert!(!end["hunters"]["a"].is_null());
    let start = run.stages[0].records_of("hunt.match_start")[0].clone();
    assert!(start["accounts"]["a"]["hunter"].is_null());
}

#[test]
fn failing_calls_do_only_what_the_page_says() {
    // s2's Trader and Hunter load, then never give a usable action.
    let loader = Arc::new(Runner::with(
        vec![trader_file("flipper"), hunter_file("sniper")],
        Vec::new(),
    ));
    let run = TestMatch::new(StopHuntFull)
        .preset("quick_test")
        .seed(6)
        .loader(loader)
        .seat("Steady", upload("holder", "idle"))
        .seat("Broken", upload("flipper", "sniper"))
        .run();
    assert_bracket(&run);
    let stage = &run.stages[0];
    let end = stage.records_of("hunt.match_end")[0].clone();
    // Its Hunter, in market a, sent nothing and was spent on the fiftieth failure.
    let hunter = &end["hunters"]["b"];
    assert_eq!(hunter["spent"], json!({"step": 50, "cause": "fault"}));
    assert_eq!(hunter["orders"], 0);
    // Its Trader's start action stands: it holds its opening position, untouched.
    let fills = of_match(stage, "hunt.fills", 1)
        .into_iter()
        .find(|f| f["market"] == "b")
        .unwrap()["fills"]
        .clone();
    assert_eq!(
        fills.as_array().unwrap().len(),
        1,
        "only the opening: {fills}"
    );
    let actions: Vec<&Value> = stage
        .records_of("hunt.actions")
        .into_iter()
        .filter(|a| a["seat_id"] == "s2")
        .collect();
    let trader = actions.iter().find(|a| a["role"] == "trader").unwrap();
    assert_eq!(trader["calls"], 60);
    assert_eq!(trader["faults"]["invalid"], 60);
    let hunter_calls = actions.iter().find(|a| a["role"] == "hunter").unwrap();
    assert_eq!(hunter_calls["calls"], 50, "never called once spent");
    let faults: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "model_fault")
        .collect();
    assert_eq!(faults.len(), 2, "announced once per model");
    assert!(faults.iter().any(|e| e.text.contains("last one stands")));
}

/// A model that answers `answers` calls and then computes for an hour: a file whose call never
/// ends, as far as a round can tell.
struct Hangs {
    answers: u32,
}

impl Policy for Hangs {
    fn call(&mut self, _input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        if self.answers == 0 {
            std::thread::sleep(Duration::from_secs(3600));
        }
        self.answers = self.answers.saturating_sub(1);
        Ok(vec![0.8, 0.0])
    }

    fn reset(&mut self) {}
}

/// The real runner, except that in a round the flipper Trader hangs after five calls and the
/// sniper Hunter is late on every call; and, when `in_check`, the flipper hangs in its check.
struct Stalling {
    runner: Arc<Runner>,
    in_check: bool,
}

impl Loader for Stalling {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String> {
        self.load_layout(bytes, &Layout::TRADER, deadline)
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        self.qualify_layout(bytes, &Layout::TRADER, deadline)
    }

    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        let policy = self.runner.load_layout(bytes, layout, deadline)?;
        if !self.runner.in_round(deadline) {
            return Ok(policy);
        }
        if bytes == trader_file("flipper").as_slice() {
            return Ok(Box::new(Hangs { answers: 5 }));
        }
        if bytes == hunter_file("sniper").as_slice() {
            return Ok(Box::new(Late));
        }
        Ok(policy)
    }

    fn qualify_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<String, String> {
        if self.in_check && bytes == trader_file("flipper").as_slice() {
            std::thread::sleep(Duration::from_secs(3600));
        }
        self.runner.qualify_layout(bytes, layout, deadline)
    }
}

#[test]
fn a_model_that_stalls_cannot_hold_up_a_round() {
    let loader = Arc::new(Stalling {
        runner: Runner::steady(),
        in_check: false,
    });
    let started = Instant::now();
    let run = TestMatch::new(StopHuntFull)
        .preset("quick_test")
        .seed(6)
        .loader(loader)
        .seat("Steady", upload("holder", "idle"))
        .seat("Stalls", upload("flipper", "sniper"))
        .run();
    // Without the bench, each of 55 stalled calls would hold the round an hour.
    assert!(
        started.elapsed() < Duration::from_secs(120),
        "{:?}",
        started.elapsed()
    );
    assert_bracket(&run);
    let stage = &run.stages[0];
    let end = stage.records_of("hunt.match_end")[0].clone();
    assert_eq!(end["step"], 60, "the match went on to the bell");
    // The Hunter is benched after three late calls in a row, and spent on the spot.
    assert_eq!(
        end["hunters"]["b"]["spent"],
        json!({"step": 3, "cause": "fault"})
    );
    let actions: Vec<&Value> = stage
        .records_of("hunt.actions")
        .into_iter()
        .filter(|a| a["seat_id"] == "s2")
        .collect();
    let trader = actions.iter().find(|a| a["role"] == "trader").unwrap();
    // Five answers, then one call the round stopped waiting for: never called again.
    assert_eq!(trader["calls"], 6);
    assert_eq!(trader["faults"]["late"], 1);
    let hunter = actions.iter().find(|a| a["role"] == "hunter").unwrap();
    assert_eq!(hunter["calls"], 3);
    let benched: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "model_fault" && e.data["benched"] == true)
        .collect();
    assert_eq!(benched.len(), 2, "{benched:?}");
    assert!(benched.iter().any(|e| e.data["role"] == "trader"
        && e.data["step"] == 6
        && e.text.contains("its last action stands")));
    assert!(
        benched
            .iter()
            .any(|e| e.data["role"] == "hunter" && e.data["step"] == 3)
    );
}

#[test]
fn a_file_that_stalls_in_its_check_is_refused_as_slow() {
    let loader: Arc<dyn Loader> = Arc::new(Stalling {
        runner: Runner::steady(),
        in_check: true,
    });
    let started = Instant::now();
    let (status, detail) = check(&upload("flipper", "grind"), Some(loader));
    assert_eq!(status, CheckStatus::Failed);
    assert!(detail.contains("trader: slow:"), "{detail}");
    assert!(
        detail.contains("hunter: ") && !detail.contains("hunter: slow"),
        "{detail}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

// ---- The crowd and the organizer ----------------------------------------------------------------

#[test]
fn every_action_and_its_errors() {
    let g = four_houses("quick_test", 8)
        .spectator("Ann")
        .spectator("Bea")
        .spectator("Cy");
    let rules = rules_of(&g);
    let (c1, c2, c3) = (spectator("c1"), spectator("c2"), spectator("c3"));
    let org = Actor::Organizer;
    // Round 1: match 1 is s1 v s4, match 2 s2 v s3. Picks close after step 12.
    let p = 500;
    let s5 = step_ms(&rules, 5);
    let s20 = step_ms(&rules, 20);
    let s30 = step_ms(&rules, 30);
    let s31 = step_ms(&rules, 31);
    let list: Vec<(u64, Actor, Value, &str)> = vec![
        (
            p,
            c1.clone(),
            json!({"type": "pick_match", "match": 9, "seat_id": "s1", "stake": 5}),
            "unknown_match",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_match", "match": 1, "seat_id": "s2", "stake": 5}),
            "unknown_seat",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 0}),
            "bad_stake",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": "x"}),
            "bad_stake",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 201}),
            "insufficient",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 50}),
            "",
        ),
        (
            p,
            c2.clone(),
            json!({"type": "pick_match", "match": 1, "seat_id": "s4", "stake": 30}),
            "",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_bracket", "picks": ["s1", "s2"]}),
            "bad_bracket",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_bracket", "picks": "s1"}),
            "bad_bracket",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_bracket", "picks": ["s1", "s2", "s3"]}),
            "bad_bracket",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "pick_bracket", "picks": ["s1", "s2", "s1"]}),
            "",
        ),
        (
            p,
            c3.clone(),
            json!({"type": "pick_match", "match": 2, "seat_id": "s3", "stake": 190}),
            "",
        ),
        (
            p,
            c3.clone(),
            json!({"type": "pick_bracket", "picks": ["s1", "s2", "s1"]}),
            "insufficient",
        ),
        (
            p,
            Actor::Seat("s1".into()),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 5}),
            "forbidden",
        ),
        (
            p,
            c1.clone(),
            json!({"type": "feature", "match": 1}),
            "forbidden",
        ),
        (p, c1.clone(), json!({"type": "dance"}), "unknown_action"),
        (p, org.clone(), json!({"type": "end_bout"}), "not_in_bout"),
        (
            p,
            org.clone(),
            json!({"type": "feature", "match": 7}),
            "unknown_match",
        ),
        (p, org.clone(), json!({"type": "feature", "match": 2}), ""),
        (
            p,
            org.clone(),
            json!({"type": "ruling", "text": "  "}),
            "bad_text",
        ),
        (
            p,
            org.clone(),
            json!({"type": "ruling", "text": "x".repeat(281)}),
            "bad_text",
        ),
        (
            p,
            org.clone(),
            json!({"type": "ruling", "text": "Play fair.", "seat_id": "s2"}),
            "",
        ),
        (
            p,
            org.clone(),
            json!({"type": "disqualify", "seat_id": "s9", "reason": "no"}),
            "unknown_seat",
        ),
        (
            s5,
            c1.clone(),
            json!({"type": "pick_bracket", "picks": ["s4", "s2", "s4"]}),
            "",
        ),
        (
            s5,
            org.clone(),
            json!({"type": "feature", "auto": true}),
            "",
        ),
        (
            s20,
            c2.clone(),
            json!({"type": "pick_match", "match": 2, "seat_id": "s2", "stake": 5}),
            "picks_closed",
        ),
        (
            s20,
            c2.clone(),
            json!({"type": "pick_bracket", "picks": ["s1", "s2", "s1"]}),
            "bracket_closed",
        ),
        (
            s20,
            org.clone(),
            json!({"type": "end_bout", "match": 9}),
            "unknown_match",
        ),
        (
            s30,
            org.clone(),
            json!({"type": "end_bout", "match": 1}),
            "",
        ),
        (
            s31,
            org.clone(),
            json!({"type": "end_bout", "match": 1}),
            "match_over",
        ),
        (
            s31,
            c2.clone(),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 5}),
            "match_over",
        ),
        (
            s31,
            org.clone(),
            json!({"type": "disqualify", "seat_id": "s1", "reason": "late"}),
            "seat_out",
        ),
        (
            s31,
            org.clone(),
            json!({"type": "disqualify", "seat_id": "s3", "reason": "Broke a rule"}),
            "",
        ),
    ];
    let run = list
        .iter()
        .fold(g, |g, (at, who, action, _)| {
            g.act(0, *at, who.clone(), action.clone())
        })
        .run();
    assert_bracket(&run);
    let stage = &run.stages[0];
    for (at, who, action, error) in &list {
        let result = answer(stage, *at, who, action);
        if error.is_empty() {
            assert!(result.is_ok(), "{action}: {result:?}");
        } else {
            assert!(
                refused_with(result, error),
                "{action}: want {error}, got {result:?}"
            );
        }
    }
    let forbidden = answer(stage, p, &Actor::Seat("s1".into()), &list[13].2);
    assert!(matches!(forbidden, Err((ErrorCode::Forbidden, _))));
    // The resend replaced the picks for nothing.
    let resent = answer(stage, s5, &c1, &list[23].2).as_ref().unwrap();
    assert_eq!(resent["paid"], 0);
    // Match 1 was rung at step 30, on equity; match 2 ended with s3 disqualified, its picks
    // refunded.
    let m1 = of_match(stage, "hunt.match_end", 1)[0].clone();
    // Answered before step 30 ran: the bell comes after step 29.
    assert_eq!(m1["step"], 29);
    assert!(["equity", "tiebreak"].contains(&m1["by"].as_str().unwrap()));
    let m2 = of_match(stage, "hunt.match_end", 2)[0].clone();
    assert_eq!(
        (&m2["winner"], &m2["by"]),
        (&json!("s2"), &json!("disqualified"))
    );
    let crowd = stage.records_of("hunt.crowd");
    let refund = crowd
        .iter()
        .find(|c| c["kind"] == "refund" && c["match"] == 2)
        .unwrap();
    assert_eq!(refund["refunded"]["c3"], 190);
    let paid = crowd
        .iter()
        .find(|c| c["kind"] == "payout" && c["match"] == 1)
        .unwrap();
    assert_eq!(paid["pool"], 80);
    // The organizer's feature held until it handed back to auto.
    assert!(answer(stage, p, &org, &list[18].2).as_ref().unwrap()["by"] == "organizer");
    // Round 2 pays the bracket: c1's entry is s4, s2, s4.
    let last = &run.stages[1];
    let bracket = last
        .records_of("hunt.crowd")
        .into_iter()
        .find(|c| c["kind"] == "bracket_payout")
        .unwrap()
        .clone();
    assert_eq!(bracket["pool"], 20, "one entry");
    let ann = last.view(&Viewer::Spectator("c1".into())).mine;
    assert_eq!(ann["bracket"]["picks"], json!(["s4", "s2", "s4"]));
    let balance = ann["balance"].as_i64().unwrap();
    assert!(balance > 0);
    // No chip was made or lost.
    let check = last.view(&Viewer::Admin).admin["crowd_ledger"].clone();
    assert_eq!(check["total"], 600, "three spectators of 200: {check}");
    assert_eq!(check["ok"], true);
}

#[test]
fn picks_touch_no_market() {
    let plain = four_houses("quick_test", 11).run();
    let rules = rules_of(&four_houses("quick_test", 11));
    let picked = four_houses("quick_test", 11)
        .spectator("Ann")
        .act(
            0,
            300,
            spectator("c1"),
            json!({"type": "pick_match", "match": 1, "seat_id": "s4", "stake": 100}),
        )
        .act(
            0,
            400,
            spectator("c1"),
            json!({"type": "pick_bracket", "picks": ["s4", "s3", "s4"]}),
        )
        .act(
            0,
            step_ms(&rules, 3),
            spectator("c1"),
            json!({"type": "pick_match", "match": 2, "seat_id": "s2", "stake": 50}),
        )
        .act(
            0,
            step_ms(&rules, 4),
            Actor::Organizer,
            json!({"type": "feature", "match": 2}),
        )
        .run();
    assert_eq!(frames(&plain), frames(&picked));
}

#[test]
fn a_bracket_is_determined_by_its_seed_and_entries() {
    let play = |seed| {
        field(game("quick_test", seed))
            .setting("seeding", json!("draw"))
            .run()
    };
    let (a, b, c) = (play(21), play(21), play(22));
    assert_eq!(frames(&a), frames(&b));
    assert_ne!(frames(&a), frames(&c), "another seed is another bracket");
    for (x, y) in a.stages.iter().zip(&b.stages) {
        assert_eq!(
            x.records_of("hunt.path_commit"),
            y.records_of("hunt.path_commit")
        );
    }
}

#[test]
fn a_pause_holds_the_clock_and_changes_nothing() {
    let g = four_houses("quick_test", 9);
    let rules = rules_of(&g);
    let plain = g.run();
    let paused = four_houses("quick_test", 9)
        .pause_at(0, step_ms(&rules, 25))
        .pause_at(1, 500)
        .run();
    assert_bracket(&paused);
    assert_eq!(frames(&plain), frames(&paused));
}

#[test]
fn a_cancelled_round_refunds_its_picks_and_reruns_the_same() {
    let rules = rules_of(&four_houses("quick_test", 6));
    let plain = four_houses("quick_test", 6).run();
    let cancelled = four_houses("quick_test", 6)
        .spectator("Ann")
        .act(
            0,
            300,
            spectator("c1"),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 40}),
        )
        .act(
            0,
            350,
            spectator("c1"),
            json!({"type": "pick_bracket", "picks": ["s1", "s2", "s1"]}),
        )
        .cancel_at(0, step_ms(&rules, 30))
        .run();
    assert_eq!(cancelled.stages.len(), 3, "round 1 twice, then the final");
    let void = &cancelled.stages[0];
    assert!(void.end.is_none());
    let frame = void
        .records_of("hunt.crowd")
        .into_iter()
        .find(|c| c["kind"] == "void")
        .unwrap()
        .clone();
    assert_eq!(frame["refunded"]["c1"], 40);
    assert_bracket(&cancelled);
    assert_eq!(
        frames(&plain),
        frames(&cancelled),
        "the re-run replays the round"
    );
    // The voided round's chips stand as before it: the crowd is whole again.
    let rerun = &cancelled.stages[1];
    let mine = rerun.view(&Viewer::Spectator("c1".into())).mine;
    assert_eq!(mine["balance"], 200);
    assert!(
        mine["bracket"].is_null(),
        "a voided round's bracket entry goes with it"
    );
}

#[test]
fn the_documents_carry_what_the_page_lists() {
    let g = four_houses("quick_test", 12).spectator("Ann");
    let rules = rules_of(&g);
    let run = g
        .act(
            0,
            300,
            spectator("c1"),
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 10}),
        )
        .run();
    let stage = &run.stages[0];
    let public = stage.view(&Viewer::Public).public;
    for key in [
        "clock",
        "board",
        "round",
        "rounds",
        "round_label",
        "step",
        "bout_steps",
        "start_side",
        "bracket",
        "matches",
        "featured",
        "path_last",
        "crowd",
    ] {
        assert!(!public[key].is_null() || key == "path_last", "public.{key}");
    }
    assert_eq!(public["clock"]["phase"], "over");
    assert_eq!(public["bout_steps"], 60);
    let m = &public["matches"][0];
    assert_eq!(m["match"], 1);
    for corner in ["a", "b"] {
        let market = &m["markets"][corner];
        for key in [
            "mark",
            "fair",
            "depth_bid",
            "depth_ask",
            "thin",
            "trader",
            "hunter",
        ] {
            assert!(market.get(key).is_some(), "market.{key}");
        }
        for key in [
            "equity",
            "e0",
            "position",
            "start_position",
            "health",
            "stop",
            "bleed_paid",
        ] {
            assert!(market["trader"].get(key).is_some(), "trader.{key}");
        }
        for key in [
            "notional_used",
            "notional_cap",
            "loss_cap",
            "position_cap",
            "spent",
        ] {
            assert!(market["hunter"].get(key).is_some(), "hunter.{key}");
        }
    }
    assert_eq!(m["seats"]["a"]["trader_digest"].as_str().unwrap().len(), 12);
    let seat = stage.view(&Viewer::Seat("s1".into())).mine;
    let last = seat["last"].as_array().unwrap();
    assert_eq!(last.len(), 2);
    assert_eq!(last[1]["observation"].as_array().unwrap().len(), HUNTER_OBS);
    let admin = stage.view(&Viewer::Admin).admin;
    assert!(admin["path"].is_array());
    assert!(
        admin["ledgers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["ok"] == true)
    );
    assert!(admin["timing"]["s1/trader"]["calls"].as_u64().unwrap() > 0);
    let doc = stage.view(&Viewer::Public);
    let series = doc.series.get("m1").unwrap();
    assert_eq!(series[0].as_array().unwrap().len(), 10);
    let kinds: BTreeSet<String> = stage
        .events(&Viewer::Public)
        .iter()
        .map(|e| e.kind.clone())
        .collect();
    for kind in [
        "bracket_drawn",
        "stage_started",
        "picks_closed",
        "match_ended",
        "eliminated",
        "stage_ended",
    ] {
        assert!(kinds.contains(kind), "{kind} in {kinds:?}");
    }
    let mine = stage.view(&Viewer::Spectator("c1".into())).mine;
    assert_eq!(mine["picks"].as_array().unwrap().len(), 1);
    let _ = rules;
}

// ---- Whole demo brackets ----------------------------------------------------------------------

#[test]
fn a_demo_bracket_on_the_harness_field() {
    let run = field(game("demo", 1)).run();
    assert_eq!(run.stages.len(), 3);
    assert_bracket(&run);
    let kinds: BTreeSet<&str> = ended(&run)
        .iter()
        .flat_map(|s| s.records_of("hunt.match_end"))
        .filter_map(|e| e["by"].as_str())
        .collect();
    assert!(
        kinds.contains("knockout") && kinds.contains("equity"),
        "{kinds:?}"
    );
}

/// The harness's field over twenty seeds of whole `demo` brackets, on the test host's clock.
#[test]
#[ignore = "slow: twenty whole demo brackets; run in release"]
fn twenty_demo_brackets() {
    let names: BTreeMap<String, &str> = [
        ("s1", "fortress"),
        ("s2", "brawler"),
        ("s3", "counterpuncher"),
        ("s4", "rider"),
        ("s5", "patient"),
        ("s6", "sitter"),
        ("s7", "upload_defender"),
        ("s8", "upload_rider"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let mut champions = BTreeMap::new();
    let (mut with_ko, mut with_equity, mut with_budget_stop) = (0, 0, 0);
    for seed in 1..=20 {
        let run = field(game("demo", seed)).run();
        assert_bracket(&run);
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        let mut spent = Vec::new();
        let mut line = Vec::new();
        for stage in ended(&run) {
            for end in stage.records_of("hunt.match_end") {
                *by.entry(end["by"].as_str().unwrap().into()).or_insert(0) += 1;
                let winner = names[end["winner"].as_str().unwrap()];
                line.push(format!(
                    "r{}m{} {} {}@{}",
                    end["round"],
                    end["match"],
                    winner,
                    end["by"].as_str().unwrap(),
                    end["step"]
                ));
                for corner in ["a", "b"] {
                    if let Some(cause) = end["hunters"][corner]["spent"]["cause"].as_str() {
                        spent.push(cause.to_string());
                    }
                }
            }
        }
        let champion = run.standings[0].seat_id.clone();
        assert_ne!(names[&champion], "sitter", "seed {seed}: the sitter won");
        *champions.entry(names[&champion]).or_insert(0) += 1;
        if by.get("knockout").copied().unwrap_or(0)
            + by.get("double_knockout").copied().unwrap_or(0)
            > 0
        {
            with_ko += 1;
        }
        if by.get("equity").copied().unwrap_or(0) > 0 {
            with_equity += 1;
        }
        if spent.iter().any(|c| c == "notional" || c == "loss") {
            with_budget_stop += 1;
        }
        println!(
            "seed {seed:2}: champion {:16} by {by:?} spent {spent:?}\n         {}",
            names[&champion],
            line.join(" · ")
        );
    }
    println!(
        "champions {champions:?}; brackets with a knockout {with_ko}, with an equity decision {with_equity}, with a Hunter's budget spent {with_budget_stop}"
    );
    assert!(with_ko >= 11, "knockouts in most brackets");
    assert!(with_equity >= 11, "equity decisions in most brackets");
    assert!(champions.len() >= 3, "the champion varies");
    assert!(
        with_budget_stop >= 2,
        "a budget stops a push in some matches"
    );
}

/// Sixteen different teams: the six house teams and ten uploads of other pairings.
fn sixteen(g: TestMatch) -> TestMatch {
    let houses = with_houses(
        g,
        &[
            "fortress",
            "brawler",
            "counterpuncher",
            "rider",
            "patient",
            "sitter",
        ],
    );
    [
        ("holder", "grind"),
        ("holder", "sniper"),
        ("defender", "burst"),
        ("flipper", "burst"),
        ("flipper", "grind"),
        ("rider", "burst"),
        ("rider", "sniper"),
        ("holder", "idle"),
        ("defender", "idle"),
        ("rider", "idle"),
    ]
    .into_iter()
    .fold(houses, |g, (t, h)| {
        g.seat(&format!("{t} + {h}"), upload(t, h))
    })
}

#[test]
fn a_show_bracket_of_sixteen_ends_with_one_champion_after_knockouts_and_bells() {
    let run = sixteen(game("show", 1)).run();
    assert_bracket(&run);
    assert_eq!(ended(&run).len(), 4);
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for stage in ended(&run) {
        for end in stage.records_of("hunt.match_end") {
            *by.entry(end["by"].as_str().unwrap().into()).or_default() += 1;
        }
    }
    assert_eq!(by.values().sum::<usize>(), 15, "{by:?}");
    assert!(by.get("knockout").copied().unwrap_or(0) > 0, "{by:?}");
    assert!(by.get("equity").copied().unwrap_or(0) > 0, "{by:?}");
    assert_eq!(
        run.standings.iter().filter(|s| s.rank == Some(1)).count(),
        1
    );
    let champion = &run.standings[0].seat_id;
    let name = &run.seats.iter().find(|s| &s.id == champion).unwrap().name;
    assert_ne!(name, "Sitter");
}
