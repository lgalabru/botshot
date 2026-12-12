//! Both games run end to end on the test market: the turn loop's timing, the void-turn rule,
//! late answers, failed arenas, knockouts, pause and cancel.

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use botshot_engine::api::{ArenaStatus, DecidedBy, LiveEventKind, Settings};
use botshot_engine::catalog::Registry;
use botshot_engine::fine_print::{
    self, FpSettings, HeatDriver, HeatEnd, HeatPlan, HeatSeat, ScoreInput, SeatClass, baselines,
};
use botshot_engine::segment::{Control, Env, EventDraft, SegmentStart, Sink, TickData};
use botshot_engine::stop_hunt::{self, RoundEnd, RoundPlan, ShSettings, TraderSource};
use botshot_engine::testing::TestMarket;
use botshot_engine::trader::house_trader;
use botshot_models::{
    CallFuture, CallOutcome, CallStatus, ModelKind, PromptModel, PromptRequest, TestModel,
};
use botshot_proto::arena::{ArenaFactory, Intent, MarketKind};
use botshot_record::{Kind, Record, Recorder, read_frames, verify};
use serde_json::json;

#[derive(Default)]
struct Collect {
    starts: Mutex<Vec<SegmentStart>>,
    ticks: Mutex<Vec<TickData>>,
    events: Mutex<Vec<EventDraft>>,
}

impl Sink for Collect {
    fn segment_started(&self, start: SegmentStart) {
        self.starts.lock().unwrap().push(start);
    }
    fn tick(&self, tick: TickData) {
        self.ticks.lock().unwrap().push(tick);
    }
    fn event(&self, event: EventDraft) {
        self.events.lock().unwrap().push(event);
    }
}

impl Collect {
    fn events_of(&self, kind: LiveEventKind) -> Vec<EventDraft> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.kind == kind)
            .cloned()
            .collect()
    }
}

fn registry(market: Arc<TestMarket>) -> Registry {
    Registry::new(
        vec![market as Arc<dyn ArenaFactory>],
        Err("none".into()),
        None,
    )
}

fn fp_settings(registry: &Registry, extra: serde_json::Value) -> FpSettings {
    let mut settings: Settings = serde_json::from_value(json!({
        "heats": 1, "runs": 2, "turns": 3, "steps_per_turn": 4, "think_steps": 2,
        "step_ms": 5, "stagger_steps": 1, "model_deadline_ms": 10, "model": "test",
        "market": "practice", "scenarios": ["calm"], "baselines": true,
    }))
    .unwrap();
    if let serde_json::Value::Object(extra) = extra {
        settings.extend(extra);
    }
    FpSettings::parse(registry, &settings).unwrap().0
}

struct Harness {
    _dir: tempfile::TempDir,
    record: Recorder,
    path: std::path::PathBuf,
    sink: Collect,
    runtime: tokio::runtime::Runtime,
}

impl Harness {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.jsonl");
        let record = Recorder::new(Record::create(&path).unwrap());
        Self {
            _dir: dir,
            record,
            path,
            sink: Collect::default(),
            runtime: tokio::runtime::Runtime::new().unwrap(),
        }
    }
}

fn seats_with_baselines() -> Vec<HeatSeat> {
    let mut seats = vec![
        HeatSeat {
            seat_id: "s1".into(),
            name: "Kestrel".into(),
            driver: HeatDriver::Prompt("Buy dips.".into()),
        },
        HeatSeat {
            seat_id: "s2".into(),
            name: "Osprey".into(),
            driver: HeatDriver::Prompt("Sell rips.".into()),
        },
    ];
    for (id, name, rule) in baselines() {
        seats.push(HeatSeat {
            seat_id: id.into(),
            name: name.into(),
            driver: HeatDriver::Baseline(rule),
        });
    }
    seats
}

fn heat(
    harness: &Harness,
    market: Arc<TestMarket>,
    settings: FpSettings,
    model: Arc<dyn PromptModel>,
    seats: Vec<HeatSeat>,
    control: &mpsc::Receiver<Control>,
) -> HeatEnd {
    let plan = HeatPlan {
        match_id: "m1".into(),
        stage: 0,
        scenario: settings.scenarios[0].clone(),
        settings,
        factory: market,
        seed: 7,
        seats,
        model,
        runtime: harness.runtime.handle().clone(),
    };
    fine_print::run_heat(
        plan,
        &Env {
            record: &harness.record,
            sink: &harness.sink,
            control,
        },
    )
}

#[test]
fn a_heat_on_the_test_model_runs_every_seat_and_run_and_records_it_all() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let registry = registry(market.clone());
    let settings = fp_settings(&registry, json!({}));
    let harness = Harness::new();
    let (_tx, rx) = mpsc::channel();
    let started = Instant::now();
    let HeatEnd::Completed(seats) = heat(
        &harness,
        market,
        settings.clone(),
        Arc::new(TestModel),
        seats_with_baselines(),
        &rx,
    ) else {
        panic!("the heat was not cancelled");
    };
    // 3 turns × 4 steps + 1 stagger step = 13 steps of at least 5 ms.
    assert!(started.elapsed() >= Duration::from_millis(13 * 5));
    assert_eq!(seats.len(), 5);
    for seat in &seats {
        assert_eq!(seat.runs.len(), 2);
        for run in &seat.runs {
            assert_eq!(run.status, ArenaStatus::Done, "{}", run.arena_id);
            assert_eq!(run.start_equity, 1000.0);
        }
    }
    let kestrel = &seats[0];
    assert_eq!(kestrel.runs[0].decisions.accepted, 3, "every turn answered");
    assert_eq!(
        kestrel.runs[0].decisions.rejected + kestrel.runs[0].decisions.late,
        0
    );
    let idle = seats.iter().find(|s| s.seat_id == "b1").unwrap();
    assert_eq!(idle.runs[0].return_, 0.0, "the idle baseline never trades");
    assert_eq!(idle.runs[0].fills, 0);

    let ticks = harness.sink.ticks.lock().unwrap();
    assert_eq!(ticks.len(), 13);
    assert_eq!(ticks[0].ticks.len(), 10, "5 seats × 2 runs");
    assert_eq!(ticks.last().unwrap().turn, Some(3));
    let board = &ticks.last().unwrap().leaderboard;
    assert_eq!(board.len(), 5);
    assert!(
        board
            .iter()
            .filter(|row| row.ranked)
            .all(|row| row.rank.is_some())
    );
    drop(ticks);

    // Two players × two runs × three turns of decisions reach the feed; baselines do not.
    let decisions = harness.sink.events_of(LiveEventKind::Decision);
    assert_eq!(decisions.len(), 12);
    let first = decisions[0].decision.as_ref().unwrap();
    assert!(
        first
            .memo
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .starts_with("test model")
    );
    assert!(first.raw.as_ref().unwrap().is_some());
    // What the model said is its own field, for a client to show as a quotation; the event's
    // line says what was decided and does not repeat it.
    assert!(first.say.as_deref().unwrap().contains("Test model"));
    assert!(!decisions[0].text.contains("Test model"));
    assert!(decisions[0].text.contains(" run "));

    let verified = verify(&harness.path).unwrap();
    let frames = read_frames(&harness.path).unwrap();
    assert_eq!(verified.frames as usize, frames.len());
    let count = |kind: Kind| frames.iter().filter(|f| f.kind == kind).count();
    assert_eq!(count(Kind::SegmentStarted), 1);
    assert_eq!(count(Kind::SegmentEnded), 1);
    assert_eq!(count(Kind::TurnOpened), 6, "3 turns × 2 run groups");
    assert_eq!(count(Kind::ModelCall), 12);
    assert_eq!(
        count(Kind::Decision),
        12 + 18,
        "players' and baselines' decisions"
    );
    assert_eq!(count(Kind::StepApplied), 13 * 10);
    let call = frames.iter().find(|f| f.kind == Kind::ModelCall).unwrap();
    assert!(matches!(
        call.visibility,
        botshot_record::Visibility::Seat(_)
    ));
}

#[test]
fn a_decision_takes_effect_d_steps_after_its_turn_opens_and_runs_are_staggered() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let log = market.log();
    let registry = registry(market.clone());
    let settings = fp_settings(&registry, json!({"baselines": false, "stagger_steps": 2}));
    let harness = Harness::new();
    let (_tx, rx) = mpsc::channel();
    let seats = seats_with_baselines().into_iter().take(1).collect();
    let HeatEnd::Completed(_) = heat(&harness, market, settings, Arc::new(TestModel), seats, &rx)
    else {
        panic!("cancelled");
    };
    let log = log.lock().unwrap();
    let first_target = |seed: u64| {
        log.iter()
            .filter(|(s, _, _)| *s == seed)
            .find(|(_, _, orders)| {
                orders
                    .intents
                    .iter()
                    .any(|intent| matches!(intent, Intent::Target { .. }))
            })
            .map(|(_, step, _)| *step)
    };
    // Run 1 opens at step 0 and its answer is used from step 0 + D = 2; run 2 opens at step 2
    // (the stagger) and acts from step 4. The test model always answers with a target.
    assert_eq!(first_target(fine_print::run_seed(7, 1)), Some(2));
    assert_eq!(first_target(fine_print::run_seed(7, 2)), Some(4));
    // The target is re-sent on every later step.
    let run1 = fine_print::run_seed(7, 1);
    let targets = log
        .iter()
        .filter(|(seed, step, orders)| {
            *seed == run1
                && *step >= 2
                && orders
                    .intents
                    .iter()
                    .any(|intent| matches!(intent, Intent::Target { .. }))
        })
        .count();
    let steps_from_two = log
        .iter()
        .filter(|(s, step, _)| *s == run1 && *step >= 2)
        .count();
    assert_eq!(targets, steps_from_two);
}

/// A model whose endpoint fails for run 2 and answers for run 1.
struct FailsForRunTwo;

impl PromptModel for FailsForRunTwo {
    fn kind(&self) -> ModelKind {
        ModelKind::Configured
    }
    fn describe(&self) -> serde_json::Value {
        json!({"model": "fails for run 2"})
    }
    fn call(&self, request: PromptRequest) -> CallFuture {
        if request.run == 2 {
            Box::pin(async {
                CallOutcome {
                    model: ModelKind::Configured,
                    status: CallStatus::EndpointFailed,
                    http_status: Some(503),
                    request: "{}".into(),
                    response: None,
                    content: None,
                    usage: None,
                    latency_ms: 1,
                    detail: Some("the model endpoint failed with HTTP 503".into()),
                }
            })
        } else {
            TestModel.call(request)
        }
    }
}

#[test]
fn an_endpoint_failure_voids_the_turn_for_its_whole_run_group() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let log = market.log();
    let registry = registry(market.clone());
    let settings = fp_settings(&registry, json!({}));
    let harness = Harness::new();
    let (_tx, rx) = mpsc::channel();
    let HeatEnd::Completed(seats) = heat(
        &harness,
        market,
        settings,
        Arc::new(FailsForRunTwo),
        seats_with_baselines(),
        &rx,
    ) else {
        panic!("cancelled");
    };
    let rulings = harness.sink.events_of(LiveEventKind::Ruling);
    assert_eq!(rulings.len(), 3, "one void ruling per turn of run 2");
    assert!(rulings[0].text.contains("void"));
    for seat in &seats {
        let run2 = seat.runs.iter().find(|run| run.run == 2).unwrap();
        assert_eq!(
            run2.decisions.accepted, 0,
            "{}: nothing took effect",
            seat.seat_id
        );
        if seat.seat_id.starts_with('s') {
            let run1 = seat.runs.iter().find(|run| run.run == 1).unwrap();
            assert_eq!(run1.decisions.accepted, 3, "run 1 is unaffected");
        }
    }
    // Run 2's arenas, baselines included, never received a target.
    let run2 = fine_print::run_seed(7, 2);
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .filter(|(seed, _, _)| *seed == run2)
            .all(|(_, _, orders)| orders.intents.is_empty())
    );
    let frames = read_frames(&harness.path).unwrap();
    assert_eq!(
        frames
            .iter()
            .filter(|f| f.kind == Kind::Ruling && f.body_value()["ruling"] == "void_turn")
            .count(),
        3
    );
}

/// Answers after the deadline.
struct Slow;

impl PromptModel for Slow {
    fn kind(&self) -> ModelKind {
        ModelKind::Configured
    }
    fn describe(&self) -> serde_json::Value {
        json!({"model": "slow"})
    }
    fn call(&self, request: PromptRequest) -> CallFuture {
        let answer = TestModel.call(request);
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            answer.await
        })
    }
}

#[test]
fn a_late_answer_is_no_new_decision_and_counts_against_the_seat() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let registry = registry(market.clone());
    let settings = fp_settings(&registry, json!({"baselines": false}));
    let harness = Harness::new();
    let (_tx, rx) = mpsc::channel();
    let seats = seats_with_baselines().into_iter().take(2).collect();
    let HeatEnd::Completed(seats) = heat(&harness, market, settings, Arc::new(Slow), seats, &rx)
    else {
        panic!("cancelled");
    };
    for seat in &seats {
        for run in &seat.runs {
            assert_eq!(run.decisions.late, 3);
            assert_eq!(run.decisions.accepted, 0);
            assert_eq!(run.final_equity, 1000.0, "never traded");
        }
    }
    assert_eq!(harness.sink.events_of(LiveEventKind::Late).len(), 12);
    assert!(
        harness.sink.events_of(LiveEventKind::Ruling).is_empty(),
        "lateness voids nothing"
    );
}

#[test]
fn a_failed_arena_has_no_result_and_the_rest_carry_on() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let registry = registry(market.clone());
    // The `broken` scenario fails at its fourth step, in every arena of the heat.
    let settings = fp_settings(&registry, json!({"scenarios": ["broken"]}));
    let harness = Harness::new();
    let (_tx, rx) = mpsc::channel();
    let HeatEnd::Completed(seats) = heat(
        &harness,
        market,
        settings,
        Arc::new(TestModel),
        seats_with_baselines(),
        &rx,
    ) else {
        panic!("cancelled");
    };
    for seat in &seats {
        for run in &seat.runs {
            assert_eq!(run.status, ArenaStatus::Failed);
        }
    }
    assert_eq!(harness.sink.events_of(LiveEventKind::ArenaFailed).len(), 10);
    let rows = fine_print::score_heat(
        seats
            .into_iter()
            .map(|seat| ScoreInput {
                class: if seat.seat_id.starts_with('b') {
                    SeatClass::Baseline
                } else {
                    SeatClass::Ranked
                },
                seat_id: seat.seat_id,
                runs: seat.runs,
            })
            .collect(),
    );
    assert!(rows.iter().all(|row| row.points == 0.0 && !row.ranked));
    verify(&harness.path).unwrap();
}

#[test]
fn pause_holds_the_clock_and_cancel_stops_the_heat() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let registry = registry(market.clone());
    let settings = fp_settings(&registry, json!({"turns": 50, "step_ms": 10}));
    let harness = Harness::new();
    let (tx, rx) = mpsc::channel();
    let controller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        tx.send(Control::Pause).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        tx.send(Control::Resume).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        tx.send(Control::Cancel).unwrap();
    });
    let started = Instant::now();
    let end = heat(
        &harness,
        market,
        settings,
        Arc::new(TestModel),
        seats_with_baselines(),
        &rx,
    );
    controller.join().unwrap();
    assert!(matches!(end, HeatEnd::Cancelled));
    let elapsed = started.elapsed();
    let ticks = harness.sink.ticks.lock().unwrap().len() as u128;
    // The clock was held for about 150 ms: the ticks that ran cover the rest.
    assert!(
        ticks * 10 + 140 <= elapsed.as_millis() + 20,
        "{ticks} ticks in {elapsed:?}"
    );
    assert!(ticks < 200, "cancel stopped the heat early");
    let rulings: Vec<String> = harness
        .sink
        .events_of(LiveEventKind::Ruling)
        .into_iter()
        .map(|e| e.text)
        .collect();
    assert_eq!(rulings.len(), 2, "{rulings:?}");
    assert!(rulings[0].contains("paused") && rulings[1].contains("resumed"));
}

fn sh_settings(registry: &Registry, scenario: &str) -> ShSettings {
    let settings: Settings = serde_json::from_value(json!({
        "market": "practice", "scenario": scenario, "steps_per_leg": 20, "step_ms": 5,
        "break_ms": 30, "decision_deadline_ms": 5, "leverage": 5.0, "start_side": "long",
        "min_exposure": 0.25, "exposure_charge_bps": 10.0,
    }))
    .unwrap();
    ShSettings::parse(registry, &settings).unwrap().0
}

fn house(id: &'static str) -> TraderSource {
    Arc::new(move || house_trader(id).ok_or_else(|| "unknown".to_string()))
}

#[test]
fn a_round_plays_two_legs_with_swapped_seeds_and_a_liquidation_is_a_knockout() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let registry = registry(market.clone());
    // `crash` falls 2% a step: a 5× long is liquidated unless it gets out.
    let settings = sh_settings(&registry, "crash");
    let harness = Harness::new();
    let (_tx, rx) = mpsc::channel();
    let bracket = stop_hunt::draw(
        &["hold".into(), "flat".into(), "trend".into(), "dl".into()],
        5,
    );
    let traders: HashMap<String, TraderSource> = [
        ("hold".to_string(), house("hold")),
        ("flat".to_string(), house("flat")),
        ("trend".to_string(), house("trend")),
        ("dl".to_string(), house("deleverage")),
    ]
    .into_iter()
    .collect();
    let plan = RoundPlan {
        stage: 0,
        label: "Semi-finals".into(),
        settings,
        factory: market,
        seed: 11,
        pairings: bracket.rounds[0].pairings.clone(),
        traders,
        names: HashMap::new(),
        entry_order: HashMap::new(),
    };
    let RoundEnd::Completed(pairings) = stop_hunt::run_round(
        plan,
        &Env {
            record: &harness.record,
            sink: &harness.sink,
            control: &rx,
        },
    ) else {
        panic!("cancelled");
    };
    assert_eq!(pairings.len(), 2);
    for pairing in &pairings {
        assert!(pairing.winner.is_some());
        assert!(pairing.legs.len() >= 2);
        assert_eq!(pairing.legs[0].leg, 1);
        assert_eq!(pairing.legs[1].leg, 2);
        for leg in &pairing.legs {
            assert_eq!(leg.results.len(), 2);
            for result in &leg.results {
                assert!((result.score - (result.final_equity - result.charge)).abs() < 1e-9);
            }
        }
    }
    let leg_of = |seat: &str, leg: u32| {
        pairings
            .iter()
            .flat_map(|p| &p.legs)
            .filter(|l| l.leg == leg)
            .flat_map(|l| &l.results)
            .find(|r| r.seat_id == seat)
            .cloned()
            .unwrap()
    };
    let hold = leg_of("hold", 1);
    assert!(
        hold.knocked_out,
        "holding a 5× long through a crash is liquidated"
    );
    assert!(hold.knocked_out_step.is_some());
    let flat = leg_of("flat", 1);
    assert!(!flat.knocked_out);
    assert!(flat.charge > 0.0, "sitting flat pays the exposure charge");
    let winner_over = |a: &str| {
        pairings
            .iter()
            .find(|p| p.seats.iter().flatten().any(|s| s == a))
            .unwrap()
            .clone()
    };
    let hold_pairing = winner_over("hold");
    assert_ne!(hold_pairing.winner.as_deref(), Some("hold"));
    // Each seat played seed A in one leg and seed B in the other.
    let groups: Vec<(String, String)> = harness
        .sink
        .starts
        .lock()
        .unwrap()
        .iter()
        .flat_map(|start| {
            start
                .arenas
                .iter()
                .map(|a| (a.seat_id.clone(), a.group.clone()))
        })
        .collect();
    for seat in ["hold", "flat"] {
        let mine: Vec<&String> = groups
            .iter()
            .filter(|(s, _)| s == seat)
            .map(|(_, g)| g)
            .collect();
        assert!(mine.iter().any(|g| g.ends_with("seed A")));
        assert!(mine.iter().any(|g| g.ends_with("seed B")));
    }
    let segments: Vec<String> = harness
        .sink
        .starts
        .lock()
        .unwrap()
        .iter()
        .map(|s| s.segment.clone())
        .collect();
    assert_eq!(&segments[..3], &["leg1", "break", "leg2"]);
    assert!(!harness.sink.events_of(LiveEventKind::Knockout).is_empty());
    verify(&harness.path).unwrap();
}

#[test]
fn identical_traders_go_to_sudden_death_and_then_the_earliest_entry() {
    let market = Arc::new(TestMarket::new(MarketKind::Practice));
    let registry = registry(market.clone());
    let settings = sh_settings(&registry, "chop");
    let harness = Harness::new();
    let (_tx, rx) = mpsc::channel();
    let bracket = stop_hunt::draw(&["a".into(), "b".into()], 1);
    // Two Sitters close at once and stay flat: every leg is level to the cent.
    let traders: HashMap<String, TraderSource> = [
        ("a".to_string(), house("flat")),
        ("b".to_string(), house("flat")),
    ]
    .into_iter()
    .collect();
    let entry_order = [("a".to_string(), 9), ("b".to_string(), 4)]
        .into_iter()
        .collect();
    let plan = RoundPlan {
        stage: 0,
        label: "Final".into(),
        settings,
        factory: market,
        seed: 3,
        pairings: bracket.rounds[0].pairings.clone(),
        traders,
        names: HashMap::new(),
        entry_order,
    };
    let RoundEnd::Completed(pairings) = stop_hunt::run_round(
        plan,
        &Env {
            record: &harness.record,
            sink: &harness.sink,
            control: &rx,
        },
    ) else {
        panic!("cancelled");
    };
    let pairing = &pairings[0];
    assert_eq!(pairing.legs.len(), 3, "a sudden-death leg was played");
    assert_eq!(pairing.legs[2].leg, 3);
    assert_eq!(pairing.decided_by, Some(DecidedBy::EarliestEntry));
    assert_eq!(pairing.winner.as_deref(), Some("b"));
}
