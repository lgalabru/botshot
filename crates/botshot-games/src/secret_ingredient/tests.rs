//! Secret Ingredient on the kit's test host: the arithmetic, the rules of uploads and pit
//! stops, the crowd, and whole stages with the real ONNX runner behind the kit's `Loader`.

use std::sync::Arc;
use std::time::Duration;

use botshot_kit::testing::{MatchRun, StageRun, TestMatch};
use botshot_kit::{
    Actor, CheckStatus, EntryDraft, ErrorCode, FileData, Loader, Policy, PolicyError, Viewer,
};
use botshot_proto::policy::{PolicyError as TraderError, TRADER_OBSERVATION_LEN, TraderPolicy};
use serde_json::{Value, json};

use botshot_runner::{Dense, write_mlp};

use super::check;
use super::crowd::{Crowd, HOUSE};
use super::settings::Rules;
use super::{SecretIngredient, house};

// ---- A loader over the real runner --------------------------------------------------------------

/// The ONNX runner, as the server gives it. `fixed` replaces every call deadline, so a debug
/// build's slow calls never turn into faults and a run depends only on its inputs; the
/// qualification keeps its own deadline unless `fixed_qualify`. `poison` is a file that loads
/// for its check but not for service.
#[derive(Default)]
struct Runner {
    fixed: Option<Duration>,
    poison: Option<Vec<u8>>,
    service_deadline: Option<Duration>,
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
        if self.poison.as_deref() == Some(bytes) && self.service_deadline == Some(deadline) {
            return Err("not a readable ONNX model: poisoned for the test".into());
        }
        botshot_runner::load(bytes, self.fixed.unwrap_or(deadline))
            .map(|trader| Box::new(RunnerPolicy(Box::new(trader))) as Box<dyn Policy>)
            .map_err(|error| error.to_string())
    }

    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        botshot_runner::qualify(bytes, self.fixed.unwrap_or(deadline))
            .map(|q| {
                format!(
                    "{} calls answered; slowest {} µs, mean {} µs",
                    q.calls,
                    q.slowest.as_micros(),
                    q.mean.as_micros()
                )
            })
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
        Err(format!(
            "qualification call 1 of 300 gave no action: no answer within {} ms",
            deadline.as_millis()
        ))
    }
}

const HOUSES: [(&str, &str); 5] = [
    ("Line cook", "line_cook"),
    ("Forager", "forager"),
    ("Taster", "taster"),
    ("Last year", "old_recipe"),
    ("Sous-chef", "sous_chef"),
];

fn game(preset: &str, seed: u64) -> TestMatch {
    TestMatch::new(SecretIngredient)
        .preset(preset)
        .seed(seed)
        .loader(Runner::steady())
}

fn with_houses(mut m: TestMatch) -> TestMatch {
    for (name, id) in HOUSES {
        m = m.house(name, id);
    }
    m
}

fn stage(run: &MatchRun) -> &StageRun {
    run.stages.last().unwrap()
}

// ---- Timeline of quick_test ------------------------------------------------------------------
//
// Reveal 0–3 s; training 3–21 s, tastings at 6, 9, …, 21 s; the buzzer 21–23 s; service from
// 23 s, 180 steps of 100 ms; over at 41 s, the end at 43 s. The pit window is steps 36 to 134,
// a stop is 40 steps.

const SERVICE: u64 = 23_000;

/// The show clock just before service step `step` runs.
fn before_step(step: u64) -> u64 {
    SERVICE + (step - 1) * 100 + 50
}

/// A one-layer model that leans on feed `feed` (0 is `A`).
fn lean(feed: usize, weight: f32) -> Vec<u8> {
    let mut weights = vec![0.0f32; 24];
    weights[13 + feed] = weight;
    write_mlp(
        &[Dense {
            inputs: 24,
            outputs: 1,
            weights,
            bias: vec![0.0],
            tanh: true,
        }],
        0.5,
    )
}

fn model(name: &str, bytes: Vec<u8>) -> FileData {
    FileData::from_bytes("model", name, bytes)
}

fn seat(id: &str) -> Actor {
    Actor::Seat(id.into())
}

/// Five house seats and one team seat, `s6`, with an empty entry.
fn kitchen(seed: u64) -> TestMatch {
    with_houses(game("quick_test", seed)).seat("Ridge & Co", EntryDraft::text("Ridge on feeds"))
}

fn error_name(result: &botshot_kit::ActResult) -> String {
    match result {
        Ok(value) => panic!("expected a refusal, got {value}"),
        Err((_, message)) => message.split(':').next().unwrap_or("").to_string(),
    }
}

fn ok(result: &botshot_kit::ActResult) -> &Value {
    result.as_ref().unwrap_or_else(|e| panic!("refused: {e:?}"))
}

fn frames<'a>(s: &'a StageRun, kind: &str) -> Vec<&'a Value> {
    s.records_of(kind)
}

fn row<'a>(s: &'a StageRun, seat_id: &str) -> &'a botshot_kit::ResultRow {
    s.end
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| r.seat_id == seat_id)
        .unwrap()
}

// ---- The arithmetic and the parts -------------------------------------------------------------

#[test]
fn the_settings_and_presets_check() {
    for preset in ["show", "demo", "quick_test"] {
        let settings = TestMatch::new(SecretIngredient).preset(preset).settings();
        let r = Rules::read(&settings);
        assert_eq!(r.training_ms % r.tasting_ms, 0, "{preset}");
        assert!(r.service_steps >= 100, "{preset}");
    }
    let r = Rules::read(&TestMatch::new(SecretIngredient).preset("demo").settings());
    assert_eq!((r.tastings, r.service_steps, r.pit_steps), (9, 720, 180));
    assert_eq!(r.pit_window(), (144, 540));
    let r = Rules::read(&TestMatch::new(SecretIngredient).preset("show").settings());
    assert_eq!((r.tastings, r.service_steps), (40, 2100));
    // 40 credits a minute at one-second steps.
    assert_eq!(r.idle_units(), 40 * super::market::UNITS / 60);
    let refused = SecretIngredient.settings(
        &serde_json::from_value(json!({"training_s": 100, "tasting_s": 60})).unwrap(),
        &TestMatch::new(SecretIngredient).env().clone(),
    );
    assert!(refused.unwrap_err().contains("whole number of tastings"));
}

use botshot_kit::Game;

#[test]
fn the_check_names_each_failure() {
    let runner = Runner::steady();
    let good = lean(0, 0.5);
    let passed = check::check(runner.as_ref(), &good, 32768, 20);
    assert!(passed.passed(), "{passed:?}");
    assert_eq!(passed.calls, 300);
    assert_eq!(passed.shape.as_ref().unwrap()["depth"], 1);
    assert_eq!(passed.shape.as_ref().unwrap()["stateful"], false);
    assert_eq!(
        check::check(runner.as_ref(), &vec![0u8; 40_000], 32768, 20).code,
        Some("over_cap")
    );
    assert_eq!(
        check::check(runner.as_ref(), b"hello", 32768, 20).code,
        Some("not_a_model")
    );
    assert_eq!(check::check(&Slow, &good, 32768, 20).code, Some("slow"));
}

#[test]
fn an_entry_may_be_empty_and_a_file_is_checked_before_the_match() {
    let m = TestMatch::new(SecretIngredient)
        .preset("quick_test")
        .loader(Runner::steady())
        .seat("Empty", EntryDraft::default())
        .seat("Note", EntryDraft::text("Ridge on feeds"))
        .seat(
            "File",
            EntryDraft::text("x").with_file(model("a.onnx", lean(1, 0.4))),
        )
        .seat(
            "Junk",
            EntryDraft::default().with_file(model("a.onnx", b"junk".to_vec())),
        )
        .house("Cook", "line_cook");
    let checks = m.checks();
    let status: Vec<CheckStatus> = checks.iter().map(|(_, c)| c.status).collect();
    assert_eq!(
        status,
        vec![
            CheckStatus::Passed,
            CheckStatus::Passed,
            CheckStatus::Passed,
            CheckStatus::Failed,
            CheckStatus::Passed
        ]
    );
    assert_eq!(checks[0].1.summary, "No model yet");
    assert_eq!(checks[1].1.summary, "Ridge on feeds · no model");
    assert!(checks[2].1.summary.starts_with("Upload 0 · "));
    assert!(
        checks[3]
            .1
            .detail
            .as_ref()
            .unwrap()
            .starts_with("not_a_model")
    );
    assert_eq!(checks[4].1.summary, "House: Line cook");
    // No loader: nothing can be played.
    let bare = TestMatch::new(SecretIngredient)
        .preset("quick_test")
        .seat("A", EntryDraft::default());
    assert!(
        bare.checks()[0]
            .1
            .detail
            .as_ref()
            .unwrap()
            .starts_with("no_runner")
    );
    let few = TestMatch::new(SecretIngredient)
        .preset("quick_test")
        .house("A", "forager")
        .empty_seat("B");
    let blockers = few.blockers();
    assert!(
        blockers.iter().any(|b| b.contains("three seats")),
        "{blockers:?}"
    );
    assert!(
        blockers.iter().any(|b| b.contains("No entry yet: B")),
        "{blockers:?}"
    );
}

#[test]
fn the_crowd_pays_the_winner_pro_rata_and_refunds_a_pool_nobody_won() {
    let mut crowd = Crowd::new(100);
    for c in ["a", "b", "c"] {
        crowd.fund(c);
    }
    crowd.back("a", "s1", 10).unwrap();
    crowd.back("b", "s1", 20).unwrap();
    crowd.back("c", "s2", 101).unwrap_err();
    crowd.back("c", "s2", 70).unwrap();
    assert_eq!(crowd.pool(), 100);
    let payout = crowd.settle(Some("s1"));
    // 100 × 10 / 30 = 33, 100 × 20 / 30 = 66: one chip of remainder.
    assert_eq!(payout.paid.get("a"), Some(&33));
    assert_eq!(payout.paid.get("b"), Some(&66));
    assert_eq!((payout.remainder, payout.winners), (1, 2));
    assert_eq!(crowd.ledger.balance(HOUSE), 1);
    assert_eq!(crowd.check()["ok"], true);
    assert_eq!(crowd.check()["ok"], true);
    // Nobody backed the winner: every stake goes back and the house takes nothing.
    let mut crowd = Crowd::new(100);
    crowd.fund("a");
    crowd.fund("b");
    crowd.back("a", "s1", 40).unwrap();
    crowd.back("b", "s3", 15).unwrap();
    assert_eq!(crowd.odds().get("s1"), Some(&1.38));
    let payout = crowd.settle(Some("s2"));
    assert_eq!(
        (payout.paid.len(), payout.remainder, payout.pool),
        (0, 0, 55)
    );
    assert_eq!(payout.refunded.get("a"), Some(&40));
    assert_eq!((crowd.balance("a"), crowd.balance("b")), (100, 100));
    assert_eq!(crowd.ledger.balance(HOUSE), 0);
    assert_eq!((crowd.staked, crowd.refunded), (55, 55));
    assert_eq!(crowd.check()["ok"], true);
    // A disqualified seat's backers are refunded; a cancel refunds everyone.
    let mut crowd = Crowd::new(100);
    crowd.fund("a");
    crowd.fund("b");
    crowd.back("a", "s1", 40).unwrap();
    crowd.back("b", "s2", 30).unwrap();
    assert_eq!(crowd.refund_seat("s1").get("a"), Some(&40));
    assert_eq!(crowd.void().get("b"), Some(&30));
    assert_eq!(
        (crowd.balance("a"), crowd.balance("b"), crowd.pool()),
        (100, 100, 0)
    );
    assert_eq!(
        crowd.back("a", "s1", 0),
        Err(super::crowd::CrowdError::BadStake)
    );
}

#[test]
fn house_checkpoints_follow_their_plans() {
    assert_eq!(house::boundaries("line_cook", 6), vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(house::boundaries("forager", 9), vec![0, 4, 8]);
    assert_eq!(house::boundaries("old_recipe", 40), vec![0]);
    assert_eq!(house::forager_width(0, 40), 32);
    assert_eq!(house::forager_width(36, 40), 256);
    assert_eq!(house::forager_width(8, 9), 256);
    // A checkpoint is a pure function of the rows and the plan.
    let rows = super::data::episode(
        &super::ingredient::Ingredient::draw(
            &mut botshot_kit::Rng::new(1, "i"),
            2,
            1.5,
            false,
            100,
        ),
        botshot_kit::Rng::new(2, "e"),
        1,
        400,
        super::market::MarketRules { taker_fee_bps: 5 },
    );
    let mut first = Vec::new();
    house::train("forager", &rows, 6, 32768, &mut |k, bytes, width| {
        first.push((k, bytes, width));
        true
    });
    let mut again = Vec::new();
    house::train("forager", &rows, 6, 32768, &mut |k, bytes, width| {
        again.push((k, bytes, width));
        true
    });
    assert_eq!(first, again);
    assert!(
        first
            .iter()
            .all(|(_, bytes, _)| bytes.len() * 10 <= 32768 * 9)
    );
}

// ---- Uploads ------------------------------------------------------------------------------------

#[test]
fn uploads_keep_the_gap_and_the_limit_and_failed_ones_count() {
    let run = kitchen(5)
        // Before training: not open.
        .upload_at(0, 1000, seat("s6"), model("a.onnx", lean(0, 0.5)))
        .upload_at(
            0,
            4000,
            seat("s6"),
            model("junk.onnx", b"not a model".to_vec()),
        )
        // Inside the one-second gap, after a failed upload.
        .upload_at(0, 4500, seat("s6"), model("b.onnx", lean(0, 0.5)))
        .upload_at(0, 5000, seat("s6"), model("big.onnx", vec![7u8; 40_000]))
        .upload_at(0, 6000, seat("s6"), model("c.onnx", lean(0, 0.5)))
        .upload_at(0, 7000, seat("s6"), model("d.onnx", lean(1, 0.5)))
        .upload_at(0, 8000, seat("s6"), model("e.onnx", lean(2, 0.5)))
        .upload_at(0, 9000, seat("s6"), model("f.onnx", lean(3, 0.5)))
        // The sixth counted upload was the last.
        .upload_at(0, 10_000, seat("s6"), model("g.onnx", lean(4, 0.5)))
        // A spectator cannot upload; the organizer can, for a seat.
        .upload_at(
            0,
            11_000,
            Actor::Spectator("c1".into()),
            model("h.onnx", lean(0, 0.5)),
        )
        .upload_for(0, 12_000, "s9", model("i.onnx", lean(0, 0.5)))
        .run();
    let s = stage(&run);
    let names: Vec<String> = s
        .replies
        .iter()
        .map(|r| match &r.result {
            Ok(_) => "ok".to_string(),
            Err(_) => error_name(&r.result),
        })
        .collect();
    assert_eq!(
        names,
        vec![
            "not_open",
            "ok",
            "too_soon",
            "ok",
            "ok",
            "ok",
            "ok",
            "ok",
            "upload_limit",
            "forbidden",
            "unknown_seat"
        ]
    );
    assert!(matches!(s.reply(2), Err((ErrorCode::Conflict, m)) if m.contains("retry_in_ms 500")));
    let accepted = ok(s.reply(1));
    assert_eq!(accepted["status"], "pending");
    // Refusals are recorded too.
    let seat_frames: Vec<&Value> = frames(s, "si.upload")
        .into_iter()
        .filter(|f| f["seat_id"] == "s6")
        .collect();
    assert_eq!(seat_frames.len(), 9);
    assert_eq!(seat_frames[0]["result"], "not_open");
    let checks: Vec<&Value> = frames(s, "si.check");
    let code_of =
        |id: &Value| checks.iter().find(|c| &c["upload_id"] == id).unwrap()["code"].clone();
    assert_eq!(code_of(&ok(s.reply(1))["upload_id"]), "not_a_model");
    assert_eq!(code_of(&ok(s.reply(3))["upload_id"]), "over_cap");
    assert_eq!(code_of(&ok(s.reply(4))["upload_id"]), Value::Null);
    // Failures come out as events.
    let failed: Vec<_> = s
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "upload_failed")
        .collect();
    assert_eq!(failed.len(), 2);
    assert_eq!(row(s, "s6").detail["uploads"], 6);
    assert_eq!(row(s, "s6").detail["failed"], 2);
}

#[test]
fn the_lock_takes_the_latest_passing_upload_and_later_ones_never_trade() {
    let run = kitchen(6)
        .upload_at(0, 4000, seat("s6"), model("a.onnx", lean(0, 0.5)))
        .upload_at(0, 5000, seat("s6"), model("b.onnx", lean(1, 0.5)))
        // The latest upload fails: the one before stands.
        .upload_at(0, 20_000, seat("s6"), model("junk.onnx", b"junk".to_vec()))
        // After the buzzer, outside a stop: refused.
        .upload_at(0, 21_500, seat("s6"), model("late.onnx", lean(2, 0.5)))
        .upload_at(
            0,
            before_step(10),
            seat("s6"),
            model("late2.onnx", lean(2, 0.5)),
        )
        .run();
    let s = stage(&run);
    let b = ok(s.reply(1))["upload_id"].as_u64().unwrap();
    assert_eq!(error_name(s.reply(3)), "not_open");
    assert_eq!(error_name(s.reply(4)), "not_open");
    let lock = frames(s, "si.lock")[0];
    assert_eq!(lock["layout"], "si/1");
    let mine = lock["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["seat_id"] == "s6")
        .unwrap();
    assert_eq!(mine["upload_id"].as_u64(), Some(b));
    assert_eq!(mine["received_ms"], 5000);
    // Its val is the mean of the six slices it was tasted on.
    let tastes: Vec<f64> = frames(s, "si.taste")
        .into_iter()
        .filter(|t| t["upload_id"].as_u64() == Some(b))
        .map(|t| t["profit"].as_f64().unwrap())
        .collect();
    assert_eq!(tastes.len(), 6);
    let mean = (tastes.iter().sum::<f64>() / 6.0 * 100.0).round() / 100.0;
    assert_eq!(mine["val"].as_f64(), Some(mean));
    // Every tasting's frame is the mean of what was tasted by then.
    let last = frames(s, "si.tasting")
        .into_iter()
        .find(|t| t["k"] == 6)
        .unwrap();
    let current = last["current"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["seat_id"] == "s6")
        .unwrap();
    assert_eq!(current["val"].as_f64(), Some(mean));
    // The only model that traded for the seat is the locked one.
    let actions = &frames(s, "si.actions")[0]["models"];
    let models: Vec<&Value> = actions
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["seat_id"] == "s6")
        .collect();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0]["upload_id"].as_u64(), Some(b));
    assert_eq!(models[0]["calls"], 180);
}

#[test]
fn a_seat_with_no_passing_model_is_dark_and_pays_the_idle_fee() {
    let run = kitchen(7).run();
    let s = stage(&run);
    let lock = frames(s, "si.lock")[0];
    let mine = lock["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["seat_id"] == "s6")
        .unwrap();
    assert_eq!(mine["upload_id"], Value::Null);
    // 40 credits a minute over 18 s of service.
    let r = row(s, "s6");
    assert_eq!(r.detail["idle_paid"], 12.0);
    assert_eq!(r.score, -12.0);
    // A seat that never trades ranks below one that traded and made money.
    let rank = r.rank.unwrap();
    for other in &s.end.as_ref().unwrap().rows {
        if other.score > 0.0 {
            assert!(other.rank.unwrap() < rank);
        }
    }
}

#[test]
fn a_locked_model_that_fails_to_load_falls_back_to_the_one_before() {
    let a = lean(0, 0.5);
    let b = lean(1, 0.5);
    let runner = Arc::new(Runner {
        fixed: Some(Duration::from_secs(10)),
        poison: Some(b.clone()),
        service_deadline: Some(Duration::from_millis(20)),
    });
    let run = kitchen(8)
        .loader(runner)
        .upload_at(0, 4000, seat("s6"), model("a.onnx", a))
        .upload_at(0, 5000, seat("s6"), model("b.onnx", b))
        .run();
    let s = stage(&run);
    let first = ok(s.reply(0))["upload_id"].as_u64();
    let lock = frames(s, "si.lock")[0];
    let mine = lock["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["seat_id"] == "s6")
        .unwrap();
    assert_eq!(mine["upload_id"].as_u64(), first);
    let faults: Vec<_> = s
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "model_fault")
        .collect();
    assert_eq!(faults.len(), 1);
    assert!(faults[0].text.contains("running #"), "{}", faults[0].text);
}

// ---- Service and the pit stop ---------------------------------------------------------------

fn pit_match(seed: u64) -> TestMatch {
    kitchen(seed)
        .upload_at(0, 4000, seat("s6"), model("a.onnx", lean(0, 0.6)))
        .act(0, before_step(50), seat("s6"), json!({"type": "pit_stop"}))
        .upload_at(
            0,
            before_step(60),
            seat("s6"),
            model("stop.onnx", lean(3, 0.6)),
        )
        .act(
            0,
            before_step(70),
            seat("s6"),
            json!({"type": "pit_return"}),
        )
}

#[test]
fn a_pit_stop_flattens_publishes_the_tape_and_a_stop_upload_takes_over() {
    let run = pit_match(9)
        // Errors: a second stop, a stop with a step outside the window, a return with no stop.
        .act(0, before_step(55), seat("s6"), json!({"type": "pit_stop"}))
        .act(
            0,
            before_step(56),
            seat("s1"),
            json!({"type": "pit_stop", "at_step": 170}),
        )
        .act(
            0,
            before_step(57),
            seat("s2"),
            json!({"type": "pit_return"}),
        )
        .act(0, 10_000, seat("s6"), json!({"type": "pit_stop"}))
        .run();
    let s = stage(&run);
    // Replies in show-time order: the training-time stop first.
    let by_time: Vec<String> = s
        .replies
        .iter()
        .map(|r| match &r.result {
            Ok(_) => "ok".into(),
            Err(_) => error_name(&r.result),
        })
        .collect();
    assert_eq!(
        by_time,
        vec![
            "ok",
            "not_service",
            "ok",
            "in_pit",
            "bad_step",
            "not_in_pit",
            "ok",
            "ok"
        ]
    );
    let called = ok(s.reply(2));
    assert_eq!(
        (called["start_step"].as_u64(), called["end_step"].as_u64()),
        (Some(50), Some(90))
    );
    assert_eq!(called["tape"], "si-tape-49.csv");
    let tape = s
        .file("si-tape-49.csv")
        .expect("the tape is published at once");
    let text = String::from_utf8(tape.file.bytes.clone()).unwrap();
    assert_eq!(text.lines().count(), 1 + 20 + 49);
    assert!(text.starts_with("episode,step,ret,spread,imbalance,vol16,A,"));
    let stop_upload = ok(s.reply(6))["upload_id"].as_u64();
    let ret = ok(s.reply(7));
    assert_eq!(ret["upload_id"].as_u64(), stop_upload);
    assert_eq!(ret["at_step"], 70);
    let pit = frames(s, "si.pit")[0];
    assert_eq!(pit["start_step"], 50);
    assert_eq!(pit["end_step"], 70);
    assert_eq!(pit["resumed_with"].as_u64(), stop_upload);
    assert!(pit["flat_step"].as_u64().is_some());
    // In the stop, every fill of the seat is a flatten, and no model was called.
    for chunk in frames(s, "si.fills") {
        for fill in chunk["fills"].as_array().unwrap() {
            let step = fill[0].as_u64().unwrap();
            let ours = fill[1] == "s6" || fill[2] == "s6";
            if ours && (50..70).contains(&step) {
                assert_eq!(fill[6], true, "{fill}");
            }
        }
    }
    let models: Vec<Value> = frames(s, "si.actions")[0]["models"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["seat_id"] == "s6")
        .cloned()
        .collect();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0]["to_step"], 69);
    assert_eq!(models[0]["calls"], 49);
    assert_eq!(models[1]["upload_id"].as_u64(), stop_upload);
    assert_eq!(models[1]["from_step"], 70);
    assert_eq!(models[1]["calls"], 111);
    // The stop's upload is in the record as in the pit.
    let up = frames(s, "si.upload")
        .into_iter()
        .find(|u| u["upload_id"].as_u64() == stop_upload)
        .unwrap();
    assert_eq!(up["in_pit"], true);
    assert_eq!(
        row(s, "s6").detail["pit"]["upload_id"].as_u64(),
        stop_upload
    );
}

#[test]
fn a_pit_stop_is_refused_outside_its_window_when_used_up_or_dark() {
    let run = kitchen(9)
        .seat("Burnt Toast", EntryDraft::text("nothing yet"))
        .upload_at(0, 4000, seat("s6"), model("a.onnx", lean(0, 0.6)))
        // Before the window opens at step 36.
        .act(0, before_step(20), seat("s6"), json!({"type": "pit_stop"}))
        // A seat with no model has nothing to stop.
        .act(0, before_step(40), seat("s7"), json!({"type": "pit_stop"}))
        .act(0, before_step(40), seat("s6"), json!({"type": "pit_stop"}))
        // In the stop, with nothing uploaded, there is nothing to return with.
        .act(
            0,
            before_step(45),
            seat("s6"),
            json!({"type": "pit_return"}),
        )
        // After it, the one stop is used.
        .act(0, before_step(100), seat("s6"), json!({"type": "pit_stop"}))
        // After the window closes at step 134.
        .act(0, before_step(150), seat("s1"), json!({"type": "pit_stop"}))
        .run();
    let s = stage(&run);
    let names: Vec<String> = s
        .replies
        .iter()
        .map(|r| match &r.result {
            Ok(_) => "ok".into(),
            Err(_) => error_name(&r.result),
        })
        .collect();
    assert_eq!(
        names,
        vec![
            "ok",
            "pit_closed",
            "dark",
            "ok",
            "no_upload",
            "no_stops_left",
            "pit_closed"
        ]
    );
    // With no stop upload the locked model resumes.
    let pit = frames(s, "si.pit")[0];
    assert_eq!(pit["seat_id"], "s6");
    assert_eq!(pit["uploads"], json!([]));
    assert_eq!(
        pit["resumed_with"].as_u64(),
        ok(s.reply(0))["upload_id"].as_u64()
    );
}

#[test]
fn the_sous_chef_retrains_in_its_stop_and_the_ledgers_balance_every_step() {
    // A seed where the sous-chef's rule fires in quick_test.
    let mut found = false;
    for seed in 1..=12 {
        let run = with_houses(game("quick_test", seed)).run();
        let s = stage(&run);
        for check in frames(s, "si.checks") {
            assert_eq!(check["cash_sum"], "0", "{check}");
            assert_eq!(check["positions_net"], 0);
            assert_eq!(check["ok"], true);
        }
        assert_eq!(s.end.as_ref().unwrap().summary["ledger_ok"], true);
        if let Some(pit) = frames(s, "si.pit").first() {
            assert_eq!(pit["seat_id"], "s5");
            assert_eq!(pit["by"], "house");
            let uploads = pit["uploads"].as_array().unwrap();
            assert_eq!(uploads.len(), 1);
            assert_eq!(pit["resumed_with"], uploads[0]);
            found = true;
            break;
        }
    }
    assert!(found, "the sous-chef never stopped in twelve seeds");
}

// ---- The crowd and the organizer --------------------------------------------------------------

#[test]
fn the_crowd_backs_seats_until_the_buzzer_and_is_paid_at_the_end() {
    let run = kitchen(10)
        .spectator("Ann")
        .spectator("Bo")
        .act(
            0,
            1000,
            Actor::Spectator("c1".into()),
            json!({"type": "back", "seat_id": "s3", "stake": 50}),
        )
        .act(
            0,
            2000,
            Actor::Spectator("c2".into()),
            json!({"type": "back", "seat_id": "s2", "stake": 30}),
        )
        .act(
            0,
            2100,
            Actor::Spectator("c2".into()),
            json!({"type": "back", "seat_id": "s2", "stake": 500}),
        )
        .act(
            0,
            2200,
            Actor::Spectator("c2".into()),
            json!({"type": "back", "seat_id": "s9", "stake": 5}),
        )
        .act(
            0,
            2300,
            Actor::Spectator("c2".into()),
            json!({"type": "back", "seat_id": "s2", "stake": 0}),
        )
        .act(
            0,
            2400,
            seat("s1"),
            json!({"type": "back", "seat_id": "s2", "stake": 5}),
        )
        .act(
            0,
            22_000,
            Actor::Spectator("c2".into()),
            json!({"type": "back", "seat_id": "s2", "stake": 5}),
        )
        .run();
    let s = stage(&run);
    let names: Vec<String> = s
        .replies
        .iter()
        .map(|r| match &r.result {
            Ok(_) => "ok".into(),
            Err(_) => error_name(&r.result),
        })
        .collect();
    assert_eq!(
        names,
        vec![
            "ok",
            "ok",
            "insufficient",
            "unknown_seat",
            "bad_stake",
            "forbidden",
            "betting_closed"
        ]
    );
    assert_eq!(ok(s.reply(1))["pool"], 80);
    let payout = frames(s, "si.crowd")
        .into_iter()
        .find(|c| c["kind"] == "payout")
        .unwrap();
    let winner = s.end.as_ref().unwrap().rows[0].seat_id.clone();
    assert_eq!(payout["winner"], winner.as_str());
    assert_eq!(payout["pool"], 80);
    let (ann, bo) = (
        s.view(&Viewer::Spectator("c1".into())).mine,
        s.view(&Viewer::Spectator("c2".into())).mine,
    );
    match winner.as_str() {
        "s3" => assert_eq!(
            (ann["balance"].as_i64(), bo["balance"].as_i64()),
            (Some(230), Some(170))
        ),
        "s2" => assert_eq!(
            (ann["balance"].as_i64(), bo["balance"].as_i64()),
            (Some(150), Some(250))
        ),
        _ => {
            assert_eq!(payout["remainder"], 0);
            assert_eq!(payout["refunded"]["c1"], 50);
            assert_eq!(
                (ann["balance"].as_i64(), bo["balance"].as_i64()),
                (Some(200), Some(200))
            );
        }
    }
    let admin = s.view(&Viewer::Admin).admin;
    assert_eq!(admin["crowd_ledger"]["ok"], true);
    assert_eq!(admin["crowd_ledger"]["total"], 400);
}

#[test]
fn end_training_rings_the_buzzer_at_once_with_one_last_slice() {
    let run = kitchen(11)
        .act(0, 10_000, Actor::Organizer, json!({"type": "end_training"}))
        .act(0, 10_500, Actor::Organizer, json!({"type": "end_training"}))
        .act(0, 10_600, seat("s1"), json!({"type": "end_training"}))
        .run();
    let s = stage(&run);
    assert_eq!(ok(s.reply(0))["at_ms"], 10_000);
    assert_eq!(error_name(s.reply(1)), "not_training");
    assert_eq!(error_name(s.reply(2)), "forbidden");
    // Tastings at 6 and 9 s, then the third at once as the last.
    let ks: Vec<u64> = frames(s, "si.tasting")
        .iter()
        .map(|t| t["k"].as_u64().unwrap())
        .collect();
    assert_eq!(ks, vec![1, 2, 3]);
    let lock_at = s
        .records
        .iter()
        .find(|r| r.kind == "si.lock")
        .unwrap()
        .at_ms;
    assert_eq!(lock_at, 10_000);
    assert!(s.end.is_some());
}

#[test]
fn rulings_and_a_disqualification() {
    let run = kitchen(12)
        .spectator("Ann")
        .act(0, 1000, Actor::Spectator("c1".into()), json!({"type": "back", "seat_id": "s4", "stake": 60}))
        .act(0, 2000, Actor::Organizer, json!({"type": "ruling", "text": "Upload #31 came after the buzzer; refused.", "seat_id": "s6"}))
        .act(0, 2100, Actor::Organizer, json!({"type": "ruling", "text": "  "}))
        .act(0, before_step(30), Actor::Organizer, json!({"type": "disqualify", "seat_id": "s4", "reason": "help off camera"}))
        .act(0, before_step(31), Actor::Organizer, json!({"type": "disqualify", "seat_id": "s4", "reason": "again"}))
        .act(0, before_step(32), Actor::Organizer, json!({"type": "disqualify", "seat_id": "s99", "reason": "who"}))
        .act(0, before_step(33), seat("s4"), json!({"type": "pit_stop"}))
        .act(0, before_step(34), seat("s1"), json!({"type": "disqualify", "seat_id": "s2", "reason": "x"}))
        .run();
    let s = stage(&run);
    assert!(ok(s.reply(1))["event_id"].as_u64().is_some());
    assert_eq!(error_name(s.reply(2)), "bad_text");
    assert_eq!(ok(s.reply(3))["seat_id"], "s4");
    assert_eq!(error_name(s.reply(4)), "seat_out");
    assert_eq!(error_name(s.reply(5)), "unknown_seat");
    assert_eq!(error_name(s.reply(6)), "seat_out");
    assert_eq!(error_name(s.reply(7)), "forbidden");
    let end = s.end.as_ref().unwrap();
    let last = end.rows.last().unwrap();
    assert_eq!(last.seat_id, "s4");
    assert!(last.eliminated);
    assert_eq!(last.headline, "Disqualified: help off camera");
    // The host flattened it, and its backer was refunded.
    let account_flat = frames(s, "si.checks").last().unwrap()["positions_net"] == 0;
    assert!(account_flat);
    assert_eq!(s.view(&Viewer::Spectator("c1".into())).mine["balance"], 200);
}

#[test]
fn a_cancelled_stage_refunds_the_crowd_and_opens_the_commitment() {
    let run = kitchen(13)
        .spectator("Ann")
        .act(
            0,
            1000,
            Actor::Spectator("c1".into()),
            json!({"type": "back", "seat_id": "s2", "stake": 70}),
        )
        .cancel_at(0, 12_000)
        .run();
    let cancelled = &run.stages[0];
    assert!(cancelled.end.is_none());
    let void = frames(cancelled, "si.crowd")
        .into_iter()
        .find(|c| c["kind"] == "void")
        .unwrap();
    assert_eq!(void["refunds"]["c1"], 70);
    let open = frames(cancelled, "si.open")[0];
    assert_eq!(open["verified"], true);
    // What opens at the end is not served for a cancelled stage.
    assert!(cancelled.file("si-validation.csv").is_none());
    assert!(cancelled.file("si-card.json").is_some());
    // The rerun plays to the end.
    assert!(run.stages[1].end.is_some());
}

// ---- Whole stages ---------------------------------------------------------------------------

fn determined(run: &MatchRun) -> Vec<String> {
    let s = stage(run);
    let mut out: Vec<String> = [
        "si.upload",
        "si.taste",
        "si.lock",
        "si.pit",
        "si.fills",
        "si.actions",
    ]
    .iter()
    .flat_map(|kind| {
        frames(s, kind)
            .into_iter()
            .map(move |f| format!("{kind} {f}"))
    })
    .collect();
    out.push(format!("{:?}", run.standings));
    out
}

#[test]
fn with_house_sync_a_seed_fixes_the_match_even_through_pauses() {
    let a = with_houses(game("quick_test", 21)).run();
    let b = with_houses(game("quick_test", 21))
        .pause_at(0, 7_500)
        .pause_at(0, before_step(100))
        .run();
    assert_eq!(determined(&a), determined(&b));
    let c = with_houses(game("quick_test", 22)).run();
    assert_ne!(determined(&a), determined(&c));
}

#[test]
fn a_pause_in_a_pit_stop_changes_nothing() {
    let a = pit_match(23).run();
    let b = pit_match(23).pause_at(0, before_step(60) + 10).run();
    assert_eq!(determined(&a), determined(&b));
}

#[test]
fn nothing_hidden_is_shown_before_the_end() {
    let run = pit_match(24).spectator("Ann").run();
    let s = stage(&run);
    let over_at = s
        .patches
        .iter()
        .find(|p| {
            p.public
                .as_ref()
                .is_some_and(|v| v["clock"]["phase"] == "over")
        })
        .map(|p| p.clock_ms)
        .unwrap();
    let hidden = [
        "\"kind\":\"lead\"",
        "\"kind\":\"pair\"",
        "\"kind\":\"regime\"",
        "\"kind\":\"fade\"",
        "\"kind\":\"storm\"",
        "\"decoys\"",
        "\"phi\"",
        "\"lag\"",
    ];
    for patch in s.patches.iter().filter(|p| p.clock_ms < over_at) {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(patch.public.iter().map(Value::to_string));
        parts.extend(patch.seats.values().map(Value::to_string));
        parts.extend(patch.spectators.values().map(Value::to_string));
        parts.extend(patch.append.values().map(|v| format!("{v:?}")));
        for event in &patch.events {
            if event.event.kind != "ingredient_opened" {
                parts.push(format!("{} {}", event.event.text, event.event.data));
            }
        }
        for part in parts {
            for word in hidden {
                assert!(
                    !part.contains(word),
                    "{word} shown at {} ms: {part:.300}",
                    patch.clock_ms
                );
            }
        }
    }
    for record in &s.records {
        if record.visibility == botshot_kit::Visibility::Public
            && record.kind != "si.open"
            && record.kind != "si.result"
        {
            let text = record.body.to_string();
            assert!(
                !text.contains("\"phi\"") && !text.contains("\"decoys\""),
                "{}",
                record.kind
            );
        }
    }
    // Files: the card and dataset at once, the rest only at the end.
    let served: Vec<(&str, u64)> = s
        .files
        .iter()
        .map(|f| (f.file.name.as_str(), f.at_ms))
        .collect();
    assert!(served.contains(&("si-card.json", 0)) && served.contains(&("si-dataset.csv", 0)));
    for (name, at) in &served {
        if name.starts_with("si-validation")
            || name.starts_with("si-service")
            || name.starts_with("upload-")
        {
            assert!(*at >= over_at, "{name} served at {at}");
        }
    }
}

#[test]
fn the_record_rescores_from_the_published_files() {
    let run = pit_match(25).run();
    let s = stage(&run);
    // Every upload's file is published under its digest and its tastes recompute from the
    // validation file.
    let validation =
        String::from_utf8(s.file("si-validation.csv").unwrap().file.bytes.clone()).unwrap();
    let rows = super::market::parse_csv(&validation).unwrap();
    let paper = Rules::read(&run_settings()).paper();
    for frame in frames(s, "si.taste").into_iter().take(20) {
        let digest = frame["digest"].as_str().unwrap();
        let bytes = s
            .file(&format!("upload-{digest}.onnx"))
            .unwrap()
            .file
            .bytes
            .clone();
        let k = frame["slice"].as_u64().unwrap() as u32;
        let slice: Vec<_> = rows.iter().filter(|r| r.episode == k).copied().collect();
        let mut policy = Runner::steady()
            .load(&bytes, Duration::from_secs(10))
            .unwrap();
        let tasted = super::taste::taste(
            &mut |obs| policy.call(obs).ok().map(|a| f64::from(a[0])),
            &slice,
            super::market::HISTORY,
            paper,
        );
        assert_eq!(tasted.profit, frame["profit"].as_f64().unwrap(), "{frame}");
    }
    // The commitment opens and the service path hashes to its digest.
    let commit = frames(s, "si.commit")[0];
    let service = &s.file("si-service.csv").unwrap().file.bytes;
    assert_eq!(
        super::data::digest(service),
        commit["service"].as_str().unwrap()
    );
    assert_eq!(
        super::data::digest(validation.as_bytes()),
        commit["validation"].as_str().unwrap()
    );
    assert_eq!(frames(s, "si.open")[0]["verified"], true);
}

fn run_settings() -> botshot_kit::Settings {
    TestMatch::new(SecretIngredient)
        .preset("quick_test")
        .settings()
}

#[test]
fn the_document_has_every_part() {
    let run = pit_match(26).spectator("Ann").run();
    let s = stage(&run);
    let public = s.view(&Viewer::Public).public;
    assert_eq!(public["clock"]["phase"], "over");
    assert_eq!(public["card"]["feeds"].as_array().unwrap().len(), 10);
    assert_eq!(public["tasting"]["k"], 6);
    assert!(public["opened"]["kinds"].as_array().is_some());
    assert_eq!(public["seats"].as_array().unwrap().len(), 6);
    assert_eq!(public["board"][0]["status"], "winner");
    let me = s.view(&Viewer::Seat("s6".into())).mine;
    assert_eq!(me["uploads"].as_array().unwrap().len(), 2);
    assert!(me["last"]["observation"].as_array().unwrap().len() == 24);
    let admin = s.view(&Viewer::Admin).admin;
    assert_eq!(admin["ledger"]["ok"], true);
    assert!(admin["ingredient"]["structures"].is_array());
    let series = &s.view(&Viewer::Public).series;
    for name in ["val_board", "mark", "profit", "val:s6"] {
        assert!(series.get(name).is_some_and(|v| !v.is_empty()), "{name}");
    }
    let kinds: Vec<String> = s
        .events(&Viewer::Public)
        .into_iter()
        .map(|e| e.kind)
        .collect();
    for kind in [
        "stage_started",
        "reveal",
        "upload_received",
        "upload_scored",
        "tasting",
        "buzzer",
        "pit_called",
        "pit_ended",
        "ingredient_opened",
        "stage_ended",
    ] {
        assert!(kinds.iter().any(|k| k == kind), "{kind}");
    }
}

#[test]
fn a_time_compressed_demo_plays_to_the_end() {
    // The demo's sizes and service, with the clock shortened and the house in step.
    let run = with_houses(game("demo", 31))
        .setting("training_s", json!(36))
        .setting("tasting_s", json!(4))
        .setting("reveal_s", json!(2))
        .setting("house_sync", json!(true))
        .run();
    let s = stage(&run);
    let end = s.end.as_ref().unwrap();
    assert_eq!(end.rows.len(), 5);
    assert_eq!(end.summary["ledger_ok"], true);
    assert_eq!(frames(s, "si.tasting").len(), 9);
    assert!(end.summary["val_vs_profit"].is_number() || end.summary["val_vs_profit"].is_null());
}

/// The show preset as it stands, four seeds on the in-memory host with the house in step: a full training
/// window of forty tastings, a service of 2,100 steps whose twist falls inside the pit window
/// with room after it for a stop to pay, and one winner. Run with
/// `cargo test --release -p botshot-games the_show_preset_plays -- --ignored --nocapture`.
#[test]
#[ignore = "a whole show, about a minute in release"]
fn the_show_preset_plays_a_full_training_and_service() {
    for seed in 1..=4 {
        let run = with_houses(game("show", seed))
            .setting("house_sync", json!(true))
            .run();
        let s = stage(&run);
        let end = s.end.as_ref().unwrap();
        assert_eq!(end.summary["ledger_ok"], true);
        assert_eq!(
            frames(s, "si.tasting").len(),
            40,
            "a tasting a minute for forty minutes"
        );
        let events = s.events(&Viewer::Public);
        let leaders: Vec<&str> = events
            .iter()
            .filter(|e| e.kind == "tasting")
            .map(|e| e.data["leader"].as_str().unwrap_or(""))
            .collect();
        let opened = events
            .iter()
            .find(|e| e.kind == "ingredient_opened")
            .unwrap();
        let twist = opened.data["twist"]["step"].as_u64().unwrap();
        // The pit window is 20 % to 75 % of 2,100 steps: 420 to 1,574.
        assert!((420..1575).contains(&twist), "twist at {twist}");
        assert!(
            1575 - twist >= 300,
            "room after the twist for a stop: {twist}"
        );
        let checks = frames(s, "si.check");
        assert!(checks.iter().all(|c| c["status"] == "passed"));
        let winners = end.rows.iter().filter(|r| r.rank == Some(1)).count();
        assert_eq!(winners, 1);
        println!(
            "show, seed {seed}: twist {} at {twist}; {} uploads; lead changes in training {}; sous-chef stops {}; winner {} {:+.0}",
            opened.data["twist"]["kind"],
            checks.len(),
            leaders.windows(2).filter(|w| w[0] != w[1]).count(),
            frames(s, "si.pit").len(),
            end.rows[0].seat_id,
            end.rows[0].score
        );
    }
}

/// The most seats the game allows, twelve house kitchens, in a `demo` on the in-memory host:
/// the match plays through, and it prints the wall time, the slowest upload check and the
/// slowest model call with its step. Run with
/// `cargo test --release -p botshot-games twelve_seats -- --ignored --nocapture`.
#[test]
#[ignore = "a study: a twelve-seat demo, half a minute in release"]
fn twelve_seats_play_a_demo() {
    let mut m = game("demo", 12).setting("house_sync", json!(true));
    for i in 0..12 {
        let (name, id) = HOUSES[i % HOUSES.len()];
        m = m.house(&format!("{name} {}", i + 1), id);
    }
    let started = std::time::Instant::now();
    let run = m.run();
    let wall = started.elapsed();
    let s = stage(&run);
    let end = s.end.as_ref().unwrap();
    assert_eq!(end.rows.len(), 12);
    assert_eq!(end.summary["ledger_ok"], true);
    let checks = frames(s, "si.check");
    let slowest_check = checks
        .iter()
        .filter_map(|c| c["ms"].as_u64())
        .max()
        .unwrap_or(0);
    let slowest_qualify = checks
        .iter()
        .filter_map(|c| c["qualify"]["slowest_us"].as_u64())
        .max()
        .unwrap_or(0);
    let slowest_call = end
        .rows
        .iter()
        .max_by_key(|r| r.detail["slowest_call_us"].as_u64().unwrap_or(0))
        .unwrap();
    println!(
        "twelve seats: {:.1} s of wall time; {} checks, the slowest {} ms (qualify call {} µs); slowest model call {} µs by {} at step {}",
        wall.as_secs_f64(),
        checks.len(),
        slowest_check,
        slowest_qualify,
        slowest_call.detail["slowest_call_us"],
        slowest_call.seat_id,
        slowest_call.detail["slowest_call_step"],
    );
}

// ---- Twenty whole matches -----------------------------------------------------------------------

/// Spearman's rank correlation, ties averaged.
fn spearman(a: &[f64], b: &[f64]) -> Option<f64> {
    fn ranks(x: &[f64]) -> Vec<f64> {
        let mut idx: Vec<usize> = (0..x.len()).collect();
        idx.sort_by(|&i, &j| x[i].total_cmp(&x[j]));
        let mut r = vec![0.0; x.len()];
        let mut i = 0;
        while i < idx.len() {
            let mut j = i;
            while j + 1 < idx.len() && x[idx[j + 1]] == x[idx[i]] {
                j += 1;
            }
            for k in i..=j {
                r[idx[k]] = (i + j) as f64 / 2.0;
            }
            i = j + 1;
        }
        r
    }
    let (ra, rb) = (ranks(a), ranks(b));
    let n = a.len() as f64;
    let (ma, mb) = (ra.iter().sum::<f64>() / n, rb.iter().sum::<f64>() / n);
    let cov: f64 = ra.iter().zip(&rb).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = ra.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = rb.iter().map(|y| (y - mb).powi(2)).sum();
    (va > 0.0 && vb > 0.0).then(|| cov / (va * vb).sqrt())
}

/// Section 2's checks where they count: twenty seeds of a time-compressed `demo` with the five
/// house seats and one empty kitchen, which is dark. Run with
/// `cargo test --release -p botshot-games twenty_demo_matches -- --ignored --nocapture`.
#[test]
#[ignore = "a study: twenty whole matches, a few minutes in release"]
fn twenty_demo_matches() {
    let ids = ["s1", "s2", "s3", "s4", "s5", "s6"];
    let mut winners = std::collections::BTreeMap::<String, u32>::new();
    let mut rhos = Vec::new();
    let (mut after_stops, mut after_paid, mut before_stops, mut before_cost) = (0, 0, 0, 0);
    let (mut idle_wins, mut dark_ok, mut dark_cases) = (0, 0, 0);
    let (mut winner_up, mut lead_moved, mut old_last) = (0, 0, 0);
    let mut spreads = Vec::new();
    println!(
        "| seed | drawn | twist | val at the buzzer | profit at the twist | profit at the end | sous-chef stop | winner | lead changes in training |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for seed in 1..=20u64 {
        let run = with_houses(game("demo", seed))
            .seat("Empty kitchen", EntryDraft::text("nothing to serve"))
            .setting("training_s", json!(36))
            .setting("tasting_s", json!(4))
            .setting("reveal_s", json!(2))
            .setting("house_sync", json!(true))
            .run();
        let s = stage(&run);
        let end = s.end.as_ref().unwrap();
        assert_eq!(end.summary["ledger_ok"], true, "seed {seed}");
        let opened = s
            .events(&Viewer::Public)
            .into_iter()
            .find(|e| e.kind == "ingredient_opened")
            .unwrap();
        let kinds: Vec<String> = opened.data["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k["kind"].as_str().unwrap_or("?").to_string())
            .collect();
        let twist = opened.data["twist"]["step"].as_u64().unwrap_or(720);
        let twist_kind = opened.data["twist"]["kind"]
            .as_str()
            .unwrap_or("none")
            .to_string();
        let lock = &frames(s, "si.lock")[0]["seats"];
        let val = |id: &str| -> Option<f64> {
            lock.as_array()?
                .iter()
                .find(|l| l["seat_id"] == id)
                .and_then(|l| l["val"].as_f64())
        };
        let profit_points = &s.view(&Viewer::Public).series["profit"];
        // A point every 10 steps: the point for step n is number n / 10 - 1.
        let profit_at = |seat: usize, step: u64| -> f64 {
            let i = ((step / 10).max(1) - 1) as usize;
            profit_points[i.min(profit_points.len() - 1)][1 + seat]
                .as_f64()
                .unwrap()
        };
        let final_profit: Vec<f64> = (0..6).map(|i| row(s, ids[i]).score).collect();
        let at_twist: Vec<f64> = (0..6).map(|i| profit_at(i, twist)).collect();
        // Val at the buzzer against service profit before the twist, over the seats with a val.
        let (mut vs, mut ps) = (Vec::new(), Vec::new());
        for (i, id) in ids.iter().enumerate() {
            if let Some(v) = val(id) {
                vs.push(v);
                ps.push(at_twist[i]);
            }
        }
        let rho = spearman(&vs, &ps);
        if let Some(r) = rho {
            rhos.push(r);
        }
        // The sous-chef against the forager, the same recipe without the stop, from the call on.
        let stop = frames(s, "si.pit")
            .into_iter()
            .find(|p| p["seat_id"] == "s5")
            .map(|p| {
                let called = p["called_step"].as_u64().unwrap();
                let gain = (final_profit[4] - profit_at(4, called))
                    - (final_profit[1] - profit_at(1, called));
                (called, gain)
            });
        let stop_text = match stop {
            Some((called, gain)) => {
                if called > twist {
                    after_stops += 1;
                    if gain > 0.0 {
                        after_paid += 1;
                    }
                } else {
                    before_stops += 1;
                    if gain < 0.0 {
                        before_cost += 1;
                    }
                }
                format!("step {called}, {gain:+.0} vs forager")
            }
            None => "none".into(),
        };
        let winner = run.standings.iter().find(|st| st.rank == Some(1)).unwrap();
        let wrow = row(s, &winner.seat_id);
        if wrow.score > 0.0 {
            winner_up += 1;
        }
        let trading: Vec<f64> = final_profit[..5].to_vec();
        spreads.push(
            trading.iter().cloned().fold(f64::MIN, f64::max)
                - trading.iter().cloned().fold(f64::MAX, f64::min),
        );
        // The board in training: who led after each tasting, and last year's recipe at the buzzer.
        let leaders: Vec<String> = s
            .events(&Viewer::Public)
            .into_iter()
            .filter(|e| e.kind == "tasting")
            .map(|e| e.data["leader"].as_str().unwrap_or("").to_string())
            .collect();
        let changes = leaders.windows(2).filter(|w| w[0] != w[1]).count();
        if changes > 0 {
            lead_moved += 1;
        }
        let old = val("s4");
        if ["s1", "s2", "s3", "s5"]
            .iter()
            .all(|id| matches!((val(id), old), (Some(v), Some(o)) if v > o))
        {
            old_last += 1;
        }
        if wrow.detail["volume"].as_i64().unwrap_or(0) == 0 {
            idle_wins += 1;
        }
        *winners.entry(winner.seat_id.clone()).or_default() += 1;
        let dark_rank = run
            .standings
            .iter()
            .find(|st| st.seat_id == "s6")
            .unwrap()
            .rank;
        for (i, id) in ids.iter().enumerate().take(5) {
            if final_profit[i] > 0.0 {
                dark_cases += 1;
                let r = run
                    .standings
                    .iter()
                    .find(|st| st.seat_id == *id)
                    .unwrap()
                    .rank;
                if r < dark_rank {
                    dark_ok += 1;
                }
            }
        }
        let fmt = |xs: &[f64]| {
            xs.iter()
                .map(|x| format!("{x:+.0}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let vals: Vec<String> = ids
            .iter()
            .map(|id| val(id).map_or("—".into(), |v| format!("{v:+.0}")))
            .collect();
        println!(
            "| {seed} | {} | {twist_kind}@{twist} | {} | {} | {} | {stop_text} | {} {:+.0} | {changes} |",
            kinds.join("+"),
            vals.join(" "),
            fmt(&at_twist),
            fmt(&final_profit),
            winner.seat_id,
            wrow.score,
        );
        let _ = rho;
    }
    let mean_rho = rhos.iter().sum::<f64>() / rhos.len().max(1) as f64;
    println!(
        "seats: s1 line_cook, s2 forager, s3 taster, s4 old_recipe, s5 sous_chef, s6 empty (dark)"
    );
    println!("winners: {winners:?}");
    println!(
        "val at the buzzer vs profit before the twist: mean Spearman {mean_rho:+.2} over {} seeds",
        rhos.len()
    );
    println!(
        "sous-chef stops after the twist that paid: {after_paid} of {after_stops}; before the twist that cost it: {before_cost} of {before_stops}"
    );
    println!(
        "winners that never traded: {idle_wins}; trading seats in profit ranked above the dark seat: {dark_ok} of {dark_cases}"
    );
    spreads.sort_by(f64::total_cmp);
    println!(
        "winners in profit: {winner_up} of 20; spread between the first and last kitchen: median {:.0}, least {:.0}",
        spreads[spreads.len() / 2],
        spreads[0]
    );
    println!(
        "the lead changed hands in training in {lead_moved} of 20; last year's recipe below every trained seat at the buzzer in {old_last} of 20"
    );
    assert!(winners.len() > 1, "the winner varies");
    // Sitting out can win only a match every kitchen lost money in; the
    // check above is what forbids it beating a cook that made money.
    assert!(idle_wins <= 2, "never trading wins rarely");
    assert_eq!(dark_ok, dark_cases);
}
