//! Whole stages on the kit's test host with the offline model, and the rules around them.

use std::collections::HashSet;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use botshot_kit::models::{CallSpec, ModelOption, Models, Pending};
use botshot_kit::offline::OfflineModels;
use botshot_kit::testing::{MatchRun, StageRun, TestMatch};
use botshot_kit::{Actor, CheckStatus, EntryDraft, Env, Game, Rng, Settings, Viewer};
use serde_json::{Value, json};

use super::LastCall;
use super::bank::{self, Answer};
use super::deck;

fn game() -> LastCall {
    LastCall::default()
}

fn sample_len() -> usize {
    bank::sample().unwrap().hands.len()
}

/// Four house seats and a team on `quick_test`.
fn quick() -> TestMatch {
    TestMatch::new(game())
        .preset("quick_test")
        .house("Fader", "hype_fader")
        .house("Follower", "volume_follower")
        .house("Reader", "wallet_reader")
        .house("Survivor", "survivor")
        .seat(
            "Team",
            EntryDraft::text("A run-up on fading volume drains.").option("risk", json!("bold")),
        )
}

fn org(action: Value) -> (Actor, Value) {
    (Actor::Organizer, action)
}

/// Every check the harness makes on the record, on one stage.
fn audit(stage: &StageRun) {
    // Chips conserved after every hand.
    let ledgers = stage.records_of("lc.ledger");
    assert!(!ledgers.is_empty());
    for l in &ledgers {
        assert_eq!(l["ok"], true, "{l}");
        assert_eq!(
            l["stacks"].as_i64().unwrap()
                + l["pool"].as_i64().unwrap()
                + l["carry"].as_i64().unwrap(),
            l["minted"].as_i64().unwrap()
        );
    }
    // Every opened hand matches its commitment and the bank; the deck opens to its commitment.
    let sample = bank::sample().unwrap();
    let commits = stage.records_of("lc.hand_commit");
    let opens = stage.records_of("lc.hand_open");
    for open in &opens {
        let n = open["hand"].as_u64().unwrap();
        let commit = commits
            .iter()
            .find(|c| c["hand"].as_u64() == Some(n))
            .unwrap();
        let hand = sample.hand(open["id"].as_str().unwrap()).unwrap();
        let value = deck::hand_value(n as u32, hand);
        let opening = botshot_kit::commit::Opening {
            salt: open["salt"].as_str().unwrap().to_string(),
            value,
        };
        let commitment = botshot_kit::commit::Commitment {
            digest: commit["commitment"].as_str().unwrap().to_string(),
        };
        assert!(commitment.verify(&opening), "hand {n}");
        assert_eq!(open["answer"], json!(hand.outcome.answer));
    }
    let deck_commit = stage.records_of("lc.deck_commit")[0]["commitment"].clone();
    let deck_open = stage.records_of("lc.deck_open")[0].clone();
    let opening = botshot_kit::commit::Opening {
        salt: deck_open["salt"].as_str().unwrap().to_string(),
        value: json!({"bank_digest": deck_open["bank_digest"], "ids": deck_open["ids"]}),
    };
    assert!(
        botshot_kit::commit::Commitment {
            digest: deck_commit.as_str().unwrap().to_string()
        }
        .verify(&opening)
    );
    let ids: Vec<&str> = deck_open["ids"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let unique: HashSet<&&str> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "no hand repeats");
    for (i, open) in opens.iter().enumerate() {
        assert_eq!(
            open["id"].as_str(),
            ids.get(i).copied(),
            "hands follow the deck"
        );
    }
    // Every payout is the pool rule on the hand's stakes.
    for payout in stage.records_of("lc.payout") {
        if payout["pool"] == 0 && payout["returned"] == true {
            continue;
        }
        let n = payout["hand"].as_u64().unwrap();
        let stakes = stage
            .records_of("lc.stakes")
            .into_iter()
            .find(|s| s["hand"].as_u64() == Some(n))
            .unwrap();
        let answer: Answer = serde_json::from_value(
            opens
                .iter()
                .find(|o| o["hand"].as_u64() == Some(n))
                .unwrap()["answer"]
                .clone(),
        )
        .unwrap();
        let rows: Vec<(String, bank::Split)> = stakes["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !r["stakes"].is_null())
            .map(|r| {
                (
                    r["pid"].as_str().unwrap().to_string(),
                    serde_json::from_value(r["stakes"].clone()).unwrap(),
                )
            })
            .collect();
        let dead: i64 = stakes["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["dead"].as_i64().unwrap())
            .sum();
        let last = payout["returned"] == true;
        let settled = super::pool::settle(
            payout["carry_in"].as_i64().unwrap(),
            &rows,
            dead,
            answer,
            last,
        );
        assert_eq!(payout["pool"].as_i64().unwrap(), settled.pool);
        assert_eq!(payout["carry_out"].as_i64().unwrap(), settled.carry_out);
        let paid: Vec<(String, i64)> = payout["paid"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["pid"].as_str().unwrap().to_string(),
                    p["amount"].as_i64().unwrap(),
                )
            })
            .collect();
        assert_eq!(paid, settled.paid, "hand {n}");
        // Each total in [min(blind, stack), stack], or dead money of exactly that floor.
        let blind = stage
            .records_of("lc.hand_commit")
            .into_iter()
            .find(|c| c["hand"].as_u64() == Some(n))
            .unwrap()["blind"]
            .as_i64()
            .unwrap();
        for r in stakes["rows"].as_array().unwrap() {
            let stack = r["stack_before"].as_i64().unwrap();
            let floor = blind.min(stack);
            if r["stakes"].is_null() {
                assert_eq!(r["dead"].as_i64().unwrap(), floor);
            } else {
                let s: bank::Split = serde_json::from_value(r["stakes"].clone()).unwrap();
                assert!(s.total() >= floor && s.total() <= stack, "{r}");
            }
        }
    }
    // Sealed: no public document before a hand's close shows a stake, a reason or a pool.
    for patch in &stage.patches {
        let Some(public) = &patch.public else {
            continue;
        };
        let phase = public["clock"]["phase"].as_str().unwrap_or("");
        if matches!(phase, "deal" | "betting") {
            assert!(public["pool"].is_null(), "{phase}: {}", public["pool"]);
            for agent in public["agents"].as_array().unwrap() {
                assert!(
                    agent["stakes"].is_null()
                        && agent["reason"].is_null()
                        && agent["say"].is_null()
                );
            }
            assert!(public["reveal"].is_null() && public["payout"].is_null());
        }
        assert!(
            public.to_string().len() < 24_000,
            "the public document stays small: {} bytes",
            public.to_string().len()
        );
    }
    // No stake row for a player after it went out.
    let mut out: Vec<(String, u64)> = Vec::new();
    for o in stage.records_of("lc.out") {
        out.push((
            o["pid"].as_str().unwrap().to_string(),
            o["hand"].as_u64().unwrap(),
        ));
    }
    for s in stage.records_of("lc.stakes") {
        let n = s["hand"].as_u64().unwrap();
        for r in s["rows"].as_array().unwrap() {
            let pid = r["pid"].as_str().unwrap();
            assert!(
                !out.iter().any(|(p, h)| p == pid && *h < n),
                "{pid} staked after going out"
            );
        }
    }
    // A stake was accepted only before its hand closed.
    for stake in stage.records_of("lc.stake") {
        let n = stake["hand"].as_u64();
        let closed = stage
            .records_of("lc.stakes")
            .into_iter()
            .find(|s| s["hand"].as_u64() == n);
        if let Some(closed) = closed {
            assert!(stake["at_ms"].as_u64() <= closed["closed_at_ms"].as_u64());
        }
    }
}

fn stage0(run: &MatchRun) -> &StageRun {
    run.stages.iter().rev().find(|s| s.end.is_some()).unwrap()
}

fn kinds(stage: &StageRun) -> Vec<String> {
    stage
        .events(&Viewer::Public)
        .into_iter()
        .map(|e| e.kind)
        .collect()
}

// ---- The game's face ---------------------------------------------------------------------

#[test]
fn info_settings_and_presets() {
    let env = TestMatch::new(game()).env().clone();
    let info = game().info(&env);
    assert_eq!(info.number, 12);
    assert_eq!(info.stage_label, "Pool");
    assert_eq!((info.seats.min, info.seats.max), (2, 12));
    assert_eq!(info.house.len(), 5);
    let ids: Vec<&str> = info.presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["show", "demo", "quick_test"]);
    for preset in &info.presets {
        game().settings(&preset.settings, &env).unwrap();
    }
    let mut raw = Settings::new();
    raw.insert("hands".into(), json!(4));
    raw.insert("late_join_hands".into(), json!(5));
    let error = game().settings(&raw, &env).unwrap_err();
    assert!(error.contains("only 4 hands"), "{error}");
}

#[test]
fn entries_are_checked_and_summed_up() {
    let checks = TestMatch::new(game())
        .preset("quick_test")
        .house("A", "long_shot")
        .seat(
            "B",
            EntryDraft::text("Fade every pump.")
                .option("risk", json!("bold"))
                .option("temperature", json!(0.5)),
        )
        .seat("C", EntryDraft::text("   "))
        .seat("D", EntryDraft::text(&"x".repeat(801)))
        .house("E", "nobody")
        .checks();
    assert_eq!(checks[0].1.summary, "House: Long shot");
    assert_eq!(checks[1].1.summary, "Brief, 16 bytes · bold · t 0.5");
    assert_eq!(checks[1].1.status, CheckStatus::Passed);
    assert_eq!(checks[2].1.status, CheckStatus::Failed);
    assert_eq!(checks[3].1.status, CheckStatus::Failed);
    assert_eq!(checks[4].1.status, CheckStatus::Failed);
}

#[test]
fn blockers_name_the_seats_and_the_bank() {
    let blockers = TestMatch::new(game())
        .preset("quick_test")
        .house("A", "survivor")
        .blockers();
    assert!(
        blockers.iter().any(|b| b.contains("needs two seats")),
        "{blockers:?}"
    );
    let blockers = TestMatch::new(game())
        .preset("quick_test")
        .setting("hands", json!(sample_len() + 1))
        .setting("late_join_hands", json!(0))
        .house("A", "survivor")
        .empty_seat("B")
        .blockers();
    assert!(
        blockers.iter().any(|b| b.contains("No entry yet: B")),
        "{blockers:?}"
    );
    assert!(
        blockers
            .iter()
            .any(|b| b.contains("hands; the stage deals")),
        "{blockers:?}"
    );
    // The age is measured against the sample's last collection hour, not today's clock.
    let mut rules = super::settings::Rules::read(
        &TestMatch::new(game())
            .preset("quick_test")
            .setting("bank_max_age_h", json!(1))
            .settings(),
    );
    let collected = bank::iso_to_unix(&bank::sample().unwrap().header.collected[1]).unwrap();
    let late = super::settings::bank_blockers_at(&rules, None, collected + 7200);
    assert!(
        late.iter().any(|b| b.contains("last collected 2 h ago")),
        "{late:?}"
    );
    assert!(super::settings::bank_blockers_at(&rules, None, collected + 1800).is_empty());
    rules.bank_max_age_h = 0;
    assert!(super::settings::bank_blockers_at(&rules, None, collected + 7200).is_empty());
}

#[test]
fn event_banks_come_from_the_data_directory() {
    let dir = std::env::temp_dir().join(format!("lc-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("last_call")).unwrap();
    std::fs::write(dir.join("last_call/friday.jsonl"), bank::SAMPLE_TEXT).unwrap();
    std::fs::write(dir.join("last_call/broken.jsonl"), "{}").unwrap();
    std::fs::write(dir.join("last_call/Not A Name.jsonl"), "{}").unwrap();
    let env = Env {
        models: Arc::new(OfflineModels::new()),
        loader: None,
        data_dir: Some(dir.clone()),
    };
    assert_eq!(bank::event_banks(Some(&dir)), vec!["broken", "friday"]);
    let g = game();
    let info = g.info(&env);
    let field = info.settings.iter().find(|f| f.key == "bank").unwrap();
    let values: Vec<&str> = field
        .choices
        .as_ref()
        .unwrap()
        .iter()
        .map(|c| c.value.as_str())
        .collect();
    assert_eq!(values, ["sample", "broken", "friday"]);
    let mut raw = Settings::new();
    raw.insert("bank".into(), json!("friday"));
    raw.insert("hands".into(), json!(2));
    raw.insert("late_join_hands".into(), json!(1));
    let settings = g.settings(&raw, &env).unwrap();
    let friday = bank::load("friday", Some(&dir)).unwrap();
    assert_eq!(friday.digest, bank::sample().unwrap().digest);
    let seats = vec![];
    let blockers = g.blockers(&settings, &seats);
    assert!(!blockers.iter().any(|b| b.contains("bank")), "{blockers:?}");
    raw.insert("bank".into(), json!("broken"));
    let settings = g.settings(&raw, &env).unwrap();
    let blockers = g.blockers(&settings, &seats);
    assert!(
        blockers.iter().any(|b| b.contains("is invalid")),
        "{blockers:?}"
    );
    std::fs::remove_file(dir.join("last_call/broken.jsonl")).unwrap();
    let blockers = g.blockers(&settings, &seats);
    assert!(
        blockers.iter().any(|b| b.contains("is missing")),
        "{blockers:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Whole stages ------------------------------------------------------------------------

#[test]
fn a_quick_test_stage_plays_to_the_end_and_its_record_checks_out() {
    let run = quick()
        .spectator("Ana")
        .spectator("Bo")
        .act(
            0,
            500,
            Actor::Spectator("c1".into()),
            json!({"type": "sit"}),
        )
        .act(
            0,
            600,
            Actor::Spectator("c2".into()),
            json!({"type": "sit"}),
        )
        .act(
            0,
            5000,
            Actor::Spectator("c1".into()),
            json!({"type": "stake", "between": 60}),
        )
        .act(
            0,
            5100,
            Actor::Spectator("c2".into()),
            json!({"type": "stake", "down": 30, "up": 30}),
        )
        .run();
    let stage = stage0(&run);
    audit(stage);
    let end = stage.end.as_ref().unwrap();
    assert_eq!(end.rows.len(), 5);
    for (i, row) in end.rows.iter().enumerate() {
        assert_eq!(row.rank, Some(i as u32 + 1));
        assert!(row.detail["calls"].as_u64().unwrap() >= 1);
    }
    let summary = &end.summary;
    assert!(summary["hands"].as_u64().unwrap() >= 1);
    assert_eq!(summary["deck_verified"], true);
    assert_eq!(summary["hands_verified"], summary["dealt"]);
    assert_eq!(summary["ledger_ok"], true);
    let k = kinds(stage);
    for kind in [
        "stage_started",
        "hand_dealt",
        "betting_closed",
        "stakes_revealed",
        "revealed",
        "late_join_closed",
        "stage_ended",
    ] {
        assert!(k.iter().any(|x| x == kind), "{kind} in {k:?}");
    }
    assert!(k.iter().any(|x| x == "paid" || x == "rollover"));
    // The spectators' stakes went into hand 1.
    let stakes = &stage.records_of("lc.stakes")[0];
    let rows = stakes["rows"].as_array().unwrap();
    let ana = rows.iter().find(|r| r["pid"] == "spec:c1").unwrap();
    assert_eq!(ana["stakes"], json!({"down": 0, "between": 60, "up": 0}));
    // Results and standings agree.
    assert_eq!(run.standings[0].seat_id, end.rows[0].seat_id);
    // The stacks series has one stack per agent.
    let doc = stage.view(&Viewer::Public);
    assert!(
        doc.series["stacks"]
            .iter()
            .all(|p| p.as_array().unwrap().len() == 6)
    );
    assert!(!doc.series["reveal"].is_empty());
}

#[test]
fn agent_prompts_hold_nothing_that_gives_the_hand_away() {
    let run = quick().run();
    let stage = stage0(&run);
    let calls = stage.model_calls();
    assert!(!calls.is_empty());
    let sample = bank::sample().unwrap();
    for call in calls {
        let request = call["request"].as_str().unwrap_or_default();
        for word in [
            "pool_kind",
            "graduated",
            "\"id\"",
            "reveal",
            "outcome",
            "drained_at",
            "ratio\":",
        ] {
            assert!(!request.contains(word), "{word} in a prompt");
        }
        for hand in &sample.hands {
            assert!(!request.contains(&format!("\"{}\"", hand.id)));
        }
    }
}

#[test]
fn agent_text_is_cleaned_and_shown_only_after_the_close() {
    let models = OfflineModels::with_answers(|spec: &CallSpec| {
        let obs: Value = serde_json::from_str(&spec.messages[0].content).ok()?;
        let min = obs["you"]["min_stake"].as_i64()?;
        Some(
            json!({"reason": "Fading \u{202E}it\n\n  now\u{0007}.", "say": "Hi\u{200B} there",
                    "down": min, "between": 0, "up": 0}),
        )
    });
    let run = quick().models(Arc::new(models)).run();
    let stage = stage0(&run);
    let mut seen = false;
    for patch in &stage.patches {
        let Some(public) = &patch.public else {
            continue;
        };
        for agent in public["agents"].as_array().unwrap() {
            if let Some(reason) = agent["reason"].as_str() {
                assert_eq!(reason, "Fading it now.");
                assert_eq!(agent["say"], "Hi there");
                seen = true;
            }
        }
    }
    assert!(seen);
}

#[test]
fn a_crowd_of_three_hundred_stakes_in_every_window_without_slowing_the_clock() {
    let hands = sample_len().min(10);
    let mut m = TestMatch::new(game())
        .preset("demo")
        .setting("model", json!("test"))
        .setting("hands", json!(hands))
        .setting("late_join_hands", json!(hands.min(3)));
    for (name, house) in [
        ("Fader", "hype_fader"),
        ("Follower", "volume_follower"),
        ("Reader", "wallet_reader"),
        ("Survivor", "survivor"),
        ("Long shot", "long_shot"),
    ] {
        m = m.house(name, house);
    }
    for brief in [
        "Back what the crowd neglects.",
        "A run-up on fading volume drains.",
        "Stay small.",
    ] {
        m = m.seat(brief, EntryDraft::text(brief));
    }
    // The demo clock: an opening break, then 40-second hands.
    let opening = 3000u64;
    let hand_ms = 4000 + 13_000 + 5000 + 10_000 + 6000 + 2000;
    for i in 0..300u64 {
        let id = format!("c{}", i + 1);
        m = m.spectator(&format!("P{i}")).act(
            0,
            100 + i * 5,
            Actor::Spectator(id.clone()),
            json!({"type": "sit"}),
        );
        for k in 0..hands as u64 {
            let at = opening + k * hand_ms + 4000 + 1000 + (i % 100) * 100;
            let pick = ["down", "between", "up"][(i % 3) as usize];
            let amount = 200 + (i % 4) * 100;
            m = m.act(
                0,
                at,
                Actor::Spectator(id.clone()),
                json!({"type": "stake", pick: amount}),
            );
        }
    }
    let started = std::time::Instant::now();
    let run = m.run();
    let wall = started.elapsed();
    let stage = stage0(&run);
    audit(stage);
    assert!(wall.as_secs() < 60, "took {wall:?}");
    // Each hand was dealt exactly on its clock.
    let dealt: Vec<u64> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "hand_dealt")
        .map(|e| e.at_ms)
        .collect();
    for (k, at) in dealt.iter().enumerate() {
        assert_eq!(*at, opening + k as u64 * hand_ms, "hand {}", k + 1);
    }
    let seated = stage.records_of("lc.seat").len();
    assert_eq!(seated, 8 + 300);
    let accepted = stage
        .replies
        .iter()
        .filter(|r| r.action["type"] == "stake" && r.result.is_ok())
        .count();
    assert!(accepted >= 300, "{accepted} stakes accepted");
    // Spectators never see another's stake: each mine holds its own.
    for patch in &stage.patches {
        for (id, mine) in &patch.spectators {
            assert_eq!(mine["spectator_id"].as_str(), Some(id.as_str()));
        }
    }
    let summary = &stage.end.as_ref().unwrap().summary;
    assert_eq!(summary["crowd"]["seated"], 300);
    let k = kinds(stage);
    assert!(k.iter().any(|x| x == "crowd_out"), "{k:?}");
}

// ---- The crowd's actions -----------------------------------------------------------------

fn spec(n: u32) -> Actor {
    Actor::Spectator(format!("c{n}"))
}

fn error_name(result: &botshot_kit::ActResult) -> String {
    match result {
        Ok(v) => format!("ok {v}"),
        Err((_, message)) => message.split(':').next().unwrap_or("").to_string(),
    }
}

#[test]
fn every_crowd_action_error() {
    // quick_test: opening 0–3000, hand 1 deal 3000, betting 4000–10000, blind 50, stack 200.
    let run = quick()
        .spectator("Ana")
        .spectator("Bo")
        .spectator("Cy")
        .act(0, 100, spec(3), json!({"type": "stake", "down": 50}))
        .act(0, 200, spec(1), json!({"type": "sit"}))
        .act(0, 300, spec(1), json!({"type": "sit"}))
        .act(0, 400, spec(1), json!({"type": "stake", "down": 50}))
        .act(0, 4100, spec(1), json!({"type": "stake", "down": -1}))
        .act(0, 4200, spec(1), json!({"type": "stake", "down": 0}))
        .act(0, 4300, spec(1), json!({"type": "stake", "down": 49}))
        .act(
            0,
            4400,
            spec(1),
            json!({"type": "stake", "down": 150, "up": 51}),
        )
        .act(0, 4500, spec(1), json!({"type": "stake", "up": 200}))
        .act(0, 4600, spec(1), json!({"type": "stake", "up": 100}))
        .act(0, 4700, spec(1), json!({"type": "stake", "between": 100}))
        .act(0, 4800, spec(1), json!({"type": "stake", "down": 100}))
        .act(
            0,
            4900,
            spec(1),
            json!({"type": "stake", "down": 100, "up": 100}),
        )
        .act(0, 5000, spec(1), json!({"type": "stake", "down": 50}))
        .act(0, 5100, spec(2), json!({"type": "sit"}))
        .act(0, 5200, spec(2), json!({"type": "stake", "down": 50}))
        .act(
            0,
            5300,
            Actor::Seat("s1".into()),
            json!({"type": "stake", "down": 50}),
        )
        .act(0, 5400, spec(2), json!({"type": "dance"}))
        .act(0, 16_000, spec(3), json!({"type": "sit"}))
        .act(0, 30_000, spec(3), json!({"type": "sit"}))
        .run();
    let stage = &run.stages[0];
    let names: Vec<String> = stage
        .replies
        .iter()
        .map(|r| error_name(&r.result))
        .collect();
    assert_eq!(names[0], "not_seated");
    assert!(names[1].starts_with("ok"), "{}", names[1]);
    assert_eq!(names[2], "already_seated");
    assert_eq!(names[3], "betting_closed");
    assert_eq!(names[4], "bad_stake");
    assert_eq!(names[5], "bad_stake");
    assert_eq!(names[6], "below_blind");
    assert!(
        stage.replies[6]
            .result
            .as_ref()
            .unwrap_err()
            .1
            .contains("min_stake 50")
    );
    assert_eq!(names[7], "over_stack");
    assert!(
        stage.replies[7]
            .result
            .as_ref()
            .unwrap_err()
            .1
            .contains("stack 200")
    );
    for n in &names[8..13] {
        assert!(n.starts_with("ok"), "{names:?}");
    }
    let last_ok = stage.replies[12].result.as_ref().unwrap();
    assert_eq!(last_ok["changes_left"], 0);
    assert_eq!(names[13], "too_many_changes");
    // Seated in hand 1's betting: plays from hand 2.
    assert_eq!(stage.replies[14].result.as_ref().unwrap()["from_hand"], 2);
    assert_eq!(names[15], "betting_closed");
    assert_eq!(names[16], "forbidden");
    assert_eq!(names[17], "unknown_action");
    // Seating closes when hand 2 is dealt (14000).
    assert_eq!(names[18], "late_join_closed");
    assert!(names[19] == "late_join_closed" || names[19] == "stage_over");
    // Hand 1 took the fifth stake.
    let rows = &stage.records_of("lc.stakes")[0]["rows"];
    let ana = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["pid"] == "spec:c1")
        .unwrap();
    assert_eq!(ana["stakes"], json!({"down": 100, "between": 0, "up": 100}));
}

#[test]
fn a_player_who_went_out_cannot_stake() {
    // Ana goes all in on up every hand; when she is out, the next stake is refused.
    let mut m = quick()
        .spectator("Ana")
        .act(0, 100, spec(1), json!({"type": "sit"}));
    for k in 0..4u64 {
        m = m.act(
            0,
            3000 + k * 11_000 + 1500,
            spec(1),
            json!({"type": "stake", "up": 200}),
        );
    }
    let run = m.run();
    let stage = &run.stages[0];
    let names: Vec<String> = stage
        .replies
        .iter()
        .map(|r| error_name(&r.result))
        .collect();
    let outs = stage.records_of("lc.out");
    if outs.iter().any(|o| o["pid"] == "spec:c1") {
        assert!(
            names
                .iter()
                .any(|n| n == "out" || n == "stage_over" || n == "betting_closed"),
            "{names:?}"
        );
    }
    audit(stage0(&run));
}

/// The answer of each hand of the quick stage's deck (seed 1, four hands, mix 50).
fn quick_answers() -> Vec<Answer> {
    let sample = bank::sample().unwrap();
    deck::draw(sample, 4, 50, &mut Rng::for_stage(1, 0, "deck"))
        .iter()
        .map(|&i| sample.hands[i].outcome.answer)
        .collect()
}

#[test]
fn a_player_all_in_is_in_until_the_payout_and_out_only_when_it_lost() {
    // Ana stakes her whole stack on a wrong answer in hand 1: from the close to the payout her
    // stack is zero but her chips are in the pool, so she is in; after the payout she is out.
    let wrong = match quick_answers()[0] {
        Answer::Up => "down",
        _ => "up",
    };
    let run = quick()
        .spectator("Ana")
        .act(0, 100, spec(1), json!({"type": "sit"}))
        .act(0, 4500, spec(1), json!({"type": "stake", wrong: 200}))
        .run();
    let stage = stage0(&run);
    audit(stage);
    let mut public_phase = String::new();
    let (mut seen_in, mut seen_out) = (0, 0);
    for patch in &stage.patches {
        if let Some(public) = &patch.public {
            public_phase = format!(
                "{} {}",
                public["clock"]["phase"].as_str().unwrap(),
                public["hand"]["number"]
            );
            if public_phase == "closed 1" || public_phase == "playback 1" {
                let row = public["crowd_board"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| r["spectator_id"] == "c1")
                    .unwrap();
                assert_eq!(row["status"], "in", "{public_phase}: {row}");
                assert_eq!(public["counts"]["humans_in"], 1, "{public_phase}");
            }
        }
        if let Some(mine) = patch.spectators.get("c1") {
            match public_phase.as_str() {
                "closed 1" | "playback 1" => {
                    assert_eq!(mine["status"], "in", "{public_phase}: {mine}");
                    assert_eq!(mine["stack"], 0);
                    seen_in += 1;
                }
                "payout 1" => {
                    assert_eq!(mine["status"], "out", "{mine}");
                    seen_out += 1;
                }
                _ => {}
            }
        }
    }
    assert!(seen_in > 0 && seen_out > 0, "{seen_in} {seen_out}");
    let outs = stage.records_of("lc.out");
    assert!(
        outs.iter().any(|o| o["pid"] == "spec:c1" && o["hand"] == 1),
        "{outs:?}"
    );
}

#[test]
fn a_player_all_in_on_the_answer_stays_in() {
    let right = quick_answers()[0].as_str();
    let run = quick()
        .spectator("Ana")
        .act(0, 100, spec(1), json!({"type": "sit"}))
        .act(0, 4500, spec(1), json!({"type": "stake", right: 200}))
        .run();
    let stage = stage0(&run);
    audit(stage);
    assert!(
        stage
            .records_of("lc.out")
            .iter()
            .all(|o| o["pid"] != "spec:c1" || o["hand"].as_u64() > Some(1))
    );
    let payout = &stage.records_of("lc.payout")[0];
    let paid: i64 = payout["paid"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["pid"] == "spec:c1")
        .map(|p| p["amount"].as_i64().unwrap())
        .sum();
    assert!(paid >= 200, "{payout}");
}

#[test]
fn the_answer_is_withheld_until_the_hour_has_played() {
    let run = quick().run();
    let stage = stage0(&run);
    let mut revealed = 0;
    for patch in &stage.patches {
        let phase = patch
            .public
            .as_ref()
            .map(|p| p["clock"]["phase"].as_str().unwrap_or("").to_string());
        if let Some(public) = &patch.public
            && matches!(
                public["clock"]["phase"].as_str(),
                Some("deal" | "betting" | "closed" | "playback")
            )
        {
            assert!(public["reveal"].is_null(), "{}", public["clock"]);
        }
        let kinds: Vec<&str> = patch.events.iter().map(|e| e.event.kind.as_str()).collect();
        if kinds.contains(&"revealed") {
            revealed += 1;
            // The reveal comes with the payout, after the playback's last minute.
            assert_eq!(phase.as_deref(), Some("payout"), "{kinds:?}");
            assert!(
                kinds.contains(&"paid") || kinds.contains(&"rollover"),
                "{kinds:?}"
            );
        }
    }
    assert_eq!(revealed, stage.records_of("lc.hand_commit").len());
    // The commitment is opened in the record at the same moment, after the last reveal point.
    for open in stage.records_of("lc.hand_open") {
        assert!(open["answer"].is_string());
    }
}

#[test]
fn a_line_that_calls_another_answer_than_the_stake_is_not_shown() {
    let models = OfflineModels::with_answers(|spec: &CallSpec| {
        let obs: Value = serde_json::from_str(&spec.messages[0].content).ok()?;
        let min = obs["you"]["min_stake"].as_i64()?;
        let n = obs["hand"]["number"].as_u64()?;
        // Odd hands say up and stake down; even hands say down and stake down.
        let say = if n % 2 == 1 {
            "Up only from here."
        } else {
            "Down it goes."
        };
        Some(json!({"reason": "Fading it.", "say": say, "down": min, "between": 0, "up": 0}))
    });
    let run = quick().models(Arc::new(models)).run();
    let stage = stage0(&run);
    let (mut shown, mut hidden) = (0, 0);
    for patch in &stage.patches {
        let Some(public) = &patch.public else {
            continue;
        };
        if public["clock"]["phase"] != "closed" {
            continue;
        }
        let n = public["hand"]["number"].as_u64().unwrap();
        for agent in public["agents"].as_array().unwrap() {
            if agent["stakes"].is_null() {
                continue;
            }
            if n % 2 == 1 {
                assert!(agent["say"].is_null(), "{agent}");
                hidden += 1;
            } else {
                assert_eq!(agent["say"], "Down it goes.");
                shown += 1;
            }
        }
    }
    assert!(shown > 0 && hidden > 0);
}

// ---- The organizer's actions -------------------------------------------------------------

#[test]
fn every_organizer_action_and_its_errors() {
    let (o, _) = org(json!({}));
    let run = quick()
        .spectator("Ana")
        .spectator("Bo")
        .act(0, 100, spec(1), json!({"type": "sit"}))
        .act(0, 200, o.clone(), json!({"type": "ruling", "text": "  "}))
        .act(
            0,
            300,
            o.clone(),
            json!({"type": "ruling", "text": "Keep it civil.", "seat_id": "s1"}),
        )
        .act(0, 400, o.clone(), json!({"type": "void_hand"}))
        .act(
            0,
            500,
            o.clone(),
            json!({"type": "disqualify", "seat_id": "s9", "reason": "x"}),
        )
        .act(
            0,
            600,
            o.clone(),
            json!({"type": "remove_player", "spectator_id": "c9", "reason": "x"}),
        )
        .act(
            0,
            700,
            o.clone(),
            json!({"type": "remove_player", "spectator_id": "c2", "reason": "x"}),
        )
        .act(0, 800, o.clone(), json!({"type": "set_level", "level": 0}))
        .act(0, 900, o.clone(), json!({"type": "set_level", "level": 11}))
        .act(0, 1000, o.clone(), json!({"type": "set_level", "level": 3}))
        .act(
            0,
            5000,
            o.clone(),
            json!({"type": "disqualify", "seat_id": "s2", "reason": "spam"}),
        )
        .act(
            0,
            5100,
            o.clone(),
            json!({"type": "disqualify", "seat_id": "s2", "reason": "spam"}),
        )
        .act(
            0,
            5200,
            o.clone(),
            json!({"type": "remove_player", "spectator_id": "c1", "reason": "abuse"}),
        )
        .act(0, 5300, spec(1), json!({"type": "stake", "down": 50}))
        .act(
            0,
            5400,
            Actor::Spectator("c1".into()),
            json!({"type": "ruling", "text": "I rule"}),
        )
        .run();
    let stage = &run.stages[0];
    let names: Vec<String> = stage
        .replies
        .iter()
        .map(|r| error_name(&r.result))
        .collect();
    assert_eq!(names[1], "bad_text");
    assert!(names[2].starts_with("ok"));
    assert_eq!(names[3], "no_hand");
    assert_eq!(names[4], "unknown_seat");
    assert_eq!(names[5], "unknown_spectator");
    assert_eq!(names[6], "not_seated");
    assert_eq!(names[7], "bad_level");
    assert_eq!(names[8], "bad_level");
    assert_eq!(stage.replies[9].result.as_ref().unwrap()["blind"], 200);
    assert_eq!(
        stage.replies[10].result.as_ref().unwrap()["effective_hand"],
        1
    );
    assert_eq!(names[11], "seat_out");
    assert_eq!(
        stage.replies[12].result.as_ref().unwrap()["effective_hand"],
        1
    );
    assert_eq!(names[13], "out");
    assert_eq!(names[14], "forbidden");
    // The level set before hand 1 acts from hand 1: blind 200 (level 3 of 50 doubling).
    let commit = &stage.records_of("lc.hand_commit")[0];
    assert_eq!(commit["blind"], 200);
    // The disqualified seat is out after hand 1, ranked last; the removed player too.
    let outs = stage.records_of("lc.out");
    assert!(outs.iter().any(|o| o["pid"] == "seat:s2" && o["hand"] == 1));
    assert!(outs.iter().any(|o| o["pid"] == "spec:c1" && o["hand"] == 1));
    let end = stage0(&run).end.as_ref().unwrap();
    assert_eq!(end.rows.last().unwrap().seat_id, "s2");
    assert!(
        end.rows
            .last()
            .unwrap()
            .headline
            .starts_with("Disqualified")
    );
    audit(stage0(&run));
}

#[test]
fn a_voided_hand_gives_every_stake_back_and_does_not_count() {
    // Hand 2 is voided during playback (22000–24000), after its stakes were taken.
    let run = quick()
        .spectator("Ana")
        .act(0, 100, spec(1), json!({"type": "sit"}))
        .act(0, 16_000, spec(1), json!({"type": "stake", "between": 120}))
        .act(0, 23_000, Actor::Organizer, json!({"type": "void_hand"}))
        .run();
    let stage = stage0(&run);
    audit(stage);
    let voids = stage.records_of("lc.void");
    assert_eq!(voids.len(), 1);
    assert_eq!(voids[0]["hand"], 2);
    let refunds = voids[0]["refunds"].as_array().unwrap();
    let ana = refunds.iter().find(|r| r["pid"] == "spec:c1").unwrap();
    assert_eq!(ana["amount"], 120);
    assert!(stage.records_of("lc.payout").iter().all(|p| p["hand"] != 2));
    assert!(
        stage
            .records_of("lc.hand_open")
            .iter()
            .any(|o| o["hand"] == 2)
    );
    let summary = &stage.end.as_ref().unwrap().summary;
    assert_eq!(summary["voided"], 1);
    assert_eq!(
        summary["hands"].as_u64().unwrap() + 1,
        summary["dealt"].as_u64().unwrap()
    );
    assert!(kinds(stage).iter().any(|k| k == "ruling"));
}

#[test]
fn a_hand_voided_before_the_close_takes_nothing() {
    let run = quick()
        .act(0, 5000, Actor::Organizer, json!({"type": "void_hand"}))
        .run();
    let stage = stage0(&run);
    audit(stage);
    let voids = stage.records_of("lc.void");
    assert_eq!(voids[0]["hand"], 1);
    assert!(voids[0]["refunds"].as_array().unwrap().is_empty());
    assert!(stage.records_of("lc.stakes").iter().all(|s| s["hand"] != 1));
}

/// Stakes every agent on an answer the hand does not have, so the pool rolls over.
fn wrong_on_every_hand(seed: u64, hands: u32, mix: i64) -> OfflineModels {
    let sample = bank::sample().unwrap();
    let deck = deck::draw(sample, hands, mix, &mut Rng::for_stage(seed, 0, "deck"));
    let answers: Vec<Answer> = deck
        .iter()
        .map(|&i| sample.hands[i].outcome.answer)
        .collect();
    OfflineModels::with_answers(move |spec: &CallSpec| {
        let obs: Value = serde_json::from_str(&spec.messages[0].content).ok()?;
        let n = obs["hand"]["number"].as_u64()? as usize;
        let min = obs["you"]["min_stake"].as_i64()?;
        let wrong = match answers.get(n - 1)? {
            Answer::Up => "down",
            _ => "up",
        };
        let mut answer = json!({"reason": "Wrong on purpose.", "say": null,
                                "down": 0, "between": 0, "up": 0});
        answer[wrong] = json!(min);
        Some(answer)
    })
}

#[test]
fn a_pool_nobody_called_rolls_over_and_the_last_hand_gives_it_back() {
    let models = wrong_on_every_hand(1, 4, 50);
    let run = quick().models(Arc::new(models)).run();
    let stage = stage0(&run);
    audit(stage);
    let payouts = stage.records_of("lc.payout");
    assert!(
        payouts[0]["carry_out"].as_i64().unwrap() > 0,
        "{}",
        payouts[0]
    );
    assert_eq!(payouts[1]["carry_in"], payouts[0]["carry_out"]);
    let last = payouts.last().unwrap();
    assert_eq!(last["returned"], true, "{last}");
    assert_eq!(last["carry_out"], 0);
    let k = kinds(stage);
    assert!(k.iter().any(|x| x == "rollover"));
    // The screen is told: the payout says it rolled, and the carry shows until the next pool.
    let rolled = stage
        .patches
        .iter()
        .find(|p| p.events.iter().any(|e| e.event.kind == "rollover"))
        .and_then(|p| p.public.as_ref())
        .expect("a document with the rollover");
    assert_eq!(rolled["payout"]["rolled"], true, "{}", rolled["payout"]);
    assert_eq!(rolled["payout"]["winners"], 0);
    assert_eq!(rolled["carry"], payouts[0]["carry_out"]);
    let next_deal = stage
        .patches
        .iter()
        .filter_map(|p| p.public.as_ref())
        .find(|p| p["clock"]["phase"] == "betting" && p["hand"]["number"] == 2)
        .expect("hand 2 betting");
    assert_eq!(next_deal["carry"], payouts[0]["carry_out"]);
    // Nobody won or lost anything over the stage but dead money moving: chips are all back.
    let summary = &stage.end.as_ref().unwrap().summary;
    assert!(summary["rollovers"].as_u64().unwrap() >= 1);
}

#[test]
fn a_cancelled_stage_gives_back_the_open_hand_and_the_carry() {
    // Hand 1 rolls over; the stage is cancelled in hand 2's playback.
    let models = wrong_on_every_hand(1, 4, 50);
    let run = quick().models(Arc::new(models)).cancel_at(0, 23_000).run();
    let cancelled = &run.stages[0];
    assert!(cancelled.end.is_none());
    let voids = cancelled.records_of("lc.void");
    assert_eq!(voids.len(), 1);
    assert_eq!(voids[0]["reason"], "cancelled");
    let refunds = voids[0]["refunds"].as_array().unwrap();
    let total: i64 = refunds.iter().map(|r| r["amount"].as_i64().unwrap()).sum();
    // Hand 2's stakes and the carry from hand 1 all go back.
    let carry = cancelled.records_of("lc.payout")[0]["carry_out"]
        .as_i64()
        .unwrap();
    let staked: i64 = cancelled.records_of("lc.stakes")[1]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            r["dead"].as_i64().unwrap()
                + r["stakes"]
                    .as_object()
                    .map_or(0, |s| s.values().filter_map(Value::as_i64).sum())
        })
        .sum();
    assert_eq!(total, carry + staked);
    assert_eq!(cancelled.records_of("lc.deck_open").len(), 1);
    // The stage is run again and finishes.
    assert!(run.stages[1].end.is_some());
}

// ---- Pause ---------------------------------------------------------------------------------

/// A gateway whose first call for each seat never answers, as a call cut off by a pause.
struct Stall {
    inner: OfflineModels,
    stalled: Mutex<HashSet<String>>,
    held: Mutex<Vec<Sender<botshot_kit::models::CallResult>>>,
}

impl Models for Stall {
    fn menu(&self) -> Vec<ModelOption> {
        self.inner.menu()
    }

    fn default_model(&self) -> String {
        self.inner.default_model()
    }

    fn start(&self, spec: CallSpec) -> Pending {
        let seat = spec.tag.seat_id.clone().unwrap_or_default();
        if self.stalled.lock().unwrap().insert(seat) {
            let (tx, rx) = channel();
            self.held.lock().unwrap().push(tx);
            return Pending::new(rx);
        }
        self.inner.start(spec)
    }
}

#[test]
fn a_pause_in_betting_asks_the_seats_with_no_answer_again() {
    let stall = Stall {
        inner: OfflineModels::new(),
        stalled: Mutex::new(HashSet::new()),
        held: Mutex::new(Vec::new()),
    };
    // Hand 1's betting runs 4000–10000: a pause at 4500 leaves 5.5 s, enough to ask again.
    let run = quick().models(Arc::new(stall)).pause_at(0, 4500).run();
    let stage = stage0(&run);
    audit(stage);
    let rows = &stage.records_of("lc.stakes")[0]["rows"];
    for row in rows.as_array().unwrap() {
        assert!(
            !row["stakes"].is_null(),
            "every seat answered the second call: {row}"
        );
    }
    let events = stage.events(&Viewer::Public);
    assert!(
        events
            .iter()
            .any(|e| e.kind == "ruling" && e.text.contains("asked again"))
    );
    let end = stage.end.as_ref().unwrap();
    for row in &end.rows {
        assert_eq!(row.detail["late"], 1, "{}", row.detail);
    }
}

#[test]
fn a_pause_too_late_in_betting_leaves_the_seats_dead() {
    let stall = Stall {
        inner: OfflineModels::new(),
        stalled: Mutex::new(HashSet::new()),
        held: Mutex::new(Vec::new()),
    };
    let run = quick().models(Arc::new(stall)).pause_at(0, 6000).run();
    let stage = stage0(&run);
    audit(stage);
    let rows = &stage.records_of("lc.stakes")[0]["rows"];
    for row in rows.as_array().unwrap() {
        assert!(row["stakes"].is_null(), "{row}");
        assert_eq!(row["dead"], 50);
    }
}

// ---- Late seating --------------------------------------------------------------------------

#[test]
fn in_the_opening_third_no_agent_stakes_more_than_a_quarter() {
    // Every agent stakes its whole limit on the same answer, so stacks barely move.
    let models = OfflineModels::with_answers(|spec: &CallSpec| {
        let obs: Value = serde_json::from_str(&spec.messages[0].content).ok()?;
        let max = obs["you"]["max_stake"].as_i64()?;
        Some(json!({"reason": "All of it.", "say": null, "down": 0, "between": max, "up": 0}))
    });
    let run = TestMatch::new(game())
        .preset("quick_test")
        .setting("hands", json!(6))
        .setting("start_stack", json!(1000))
        .setting("blind_start", json!(10))
        .setting("hands_per_level", json!(10))
        .seat(
            "Bold",
            EntryDraft::text("All in.").option("risk", json!("bold")),
        )
        .seat(
            "Normal",
            EntryDraft::text("Half.").option("risk", json!("normal")),
        )
        .models(Arc::new(models))
        .run();
    let stage = stage0(&run);
    audit(stage);
    let mut seen = 0;
    for close in stage.records_of("lc.stakes") {
        let hand = close["hand"].as_u64().unwrap();
        for row in close["rows"].as_array().unwrap() {
            let total: i64 = ["down", "between", "up"]
                .iter()
                .map(|a| row["stakes"][a].as_i64().unwrap_or(0))
                .sum();
            let before = row["stack_before"].as_i64().unwrap();
            let bold = run
                .seats
                .iter()
                .any(|s| s.name == "Bold" && row["pid"] == json!(format!("seat:{}", s.id)));
            // Six hands: the opening is the first two.
            let percent = match (hand <= 2, bold) {
                (true, _) => 25,
                (false, true) => 100,
                (false, false) => 50,
            };
            assert_eq!(total, before * percent / 100, "hand {hand}: {row}");
            seen += 1;
        }
    }
    assert_eq!(seen, 12);
    let prompt = &stage.model_calls()[0]["request"];
    assert!(
        prompt
            .to_string()
            .contains("In the first 2 hands no agent may stake more than a quarter"),
        "{prompt}"
    );
}

#[test]
fn a_late_seat_plays_from_the_next_hand_with_a_full_stack() {
    let run = quick()
        .join_at(0, 5000, "Late")
        .act(0, 5500, spec(1), json!({"type": "sit"}))
        .act(0, 6000, spec(1), json!({"type": "stake", "down": 50}))
        .act(0, 15_500, spec(1), json!({"type": "stake", "down": 100}))
        .run();
    let stage = stage0(&run);
    let replies: Vec<String> = stage
        .replies
        .iter()
        .map(|r| error_name(&r.result))
        .collect();
    assert_eq!(stage.replies[0].result.as_ref().unwrap()["stack"], 200);
    assert_eq!(stage.replies[0].result.as_ref().unwrap()["from_hand"], 2);
    assert_eq!(replies[1], "betting_closed");
    assert!(replies[2].starts_with("ok"), "{replies:?}");
    let first = &stage.records_of("lc.stakes")[0]["rows"];
    assert!(
        first
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["pid"] != "spec:c1")
    );
    let second = &stage.records_of("lc.stakes")[1]["rows"];
    assert!(
        second
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["pid"] == "spec:c1")
    );
    // The spectator's own part shows its stack and when it plays.
    let mine = stage.view(&Viewer::Spectator("c1".into())).mine;
    assert_eq!(mine["from_hand"], 2);
    audit(stage);
}

#[test]
fn an_idle_player_blinds_off_as_dead_money() {
    let run = quick()
        .spectator("Idle")
        .act(0, 100, spec(1), json!({"type": "sit"}))
        .run();
    let stage = stage0(&run);
    for stakes in stage.records_of("lc.stakes") {
        let row = stakes["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["pid"] == "spec:c1");
        if let Some(row) = row {
            assert!(row["stakes"].is_null());
            assert!(row["dead"].as_i64().unwrap() > 0);
        }
    }
    audit(stage);
}

#[test]
fn every_house_character_plays_offline() {
    let run = TestMatch::new(game())
        .preset("quick_test")
        .house("A", "hype_fader")
        .house("B", "volume_follower")
        .house("C", "wallet_reader")
        .house("D", "survivor")
        .house("E", "long_shot")
        .run();
    let stage = stage0(&run);
    audit(stage);
    let calls = stage.model_calls();
    assert!(calls.iter().all(|c| c["status"] == "ok"), "{calls:?}");
}

/// The show preset as an hour of play: eight seats on the offline model and 300 spectators
/// who sit before hand 1 and stake every hand in a few fixed styles. A short stack's larger
/// stake is refused and its smaller one stands; one under the blind goes out as dead money.
fn show_run(hands: usize, seed: u64) -> StageRun {
    let mut m = TestMatch::new(game())
        .preset("show")
        .seed(seed)
        .setting("model", json!("test"))
        .setting("bank", json!("sample"))
        .setting("bank_max_age_h", json!(0))
        .setting("hands", json!(hands));
    for (name, house) in [
        ("Fader", "hype_fader"),
        ("Follower", "volume_follower"),
        ("Reader", "wallet_reader"),
        ("Survivor", "survivor"),
        ("Long shot", "long_shot"),
    ] {
        m = m.house(name, house);
    }
    for (name, risk) in [
        ("Small", "cautious"),
        ("Lonely", "bold"),
        ("Tape", "normal"),
    ] {
        m = m.seat(
            name,
            EntryDraft::text("Read the chart.").option("risk", json!(risk)),
        );
    }
    let s = m.settings();
    let secs = |k: &str| s[k].as_u64().unwrap() * 1000;
    let opening = secs("break_s").max(3000);
    let hand_ms: u64 = [
        "deal_s",
        "betting_s",
        "closed_s",
        "playback_s",
        "payout_s",
        "break_s",
    ]
    .iter()
    .map(|k| secs(k))
    .sum();
    let (start, per_level) = (
        s["blind_start"].as_i64().unwrap(),
        s["hands_per_level"].as_u64().unwrap(),
    );
    // Each spectator picks by the sample's prior (28 / 57 / 15) and stakes one to four blinds,
    // seeded; one in ten never stakes and blinds off.
    let mut rng = Rng::new(seed, "show crowd");
    for i in 0..300u64 {
        let who = Actor::Spectator(format!("c{}", i + 1));
        m = m
            .spectator(&format!("P{i}"))
            .act(0, 100 + i * 5, who.clone(), json!({"type": "sit"}));
        if i % 10 == 9 {
            continue;
        }
        for k in 0..hands as u64 {
            let blind = start << (k / per_level).min(s["blind_max_level"].as_u64().unwrap() - 1);
            let at = opening + k * hand_ms + secs("deal_s") + 1000 + (i % 100) * 100;
            let roll = rng.below(100);
            let pick = if roll < 28 {
                "down"
            } else if roll < 85 {
                "between"
            } else {
                "up"
            };
            let mult = 1 + rng.below(4) as i64;
            // The blind first, then the larger stake: if the stack cannot cover the larger one,
            // the blind stands.
            m = m.act(0, at, who.clone(), json!({"type": "stake", pick: blind}));
            if mult > 1 {
                m = m.act(
                    0,
                    at + 50,
                    who.clone(),
                    json!({"type": "stake", pick: blind * mult}),
                );
            }
        }
    }
    let mut run = m.run();
    run.stages.remove(0)
}

/// Players in (agents, people) after each hand, from the `counts` series.
fn field_by_hand(stage: &StageRun) -> Vec<(u64, i64, i64)> {
    let mut out: Vec<(u64, i64, i64)> = Vec::new();
    for p in stage
        .view(&Viewer::Public)
        .series
        .get("counts")
        .cloned()
        .unwrap_or_default()
    {
        let p: Vec<i64> = p
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_i64().unwrap())
            .collect();
        // The last point of a hand wins: sitting down appends points too.
        match out.last_mut() {
            Some(last) if last.0 == p[0] as u64 => *last = (p[0] as u64, p[1], p[2]),
            _ => out.push((p[0] as u64, p[1], p[2])),
        }
    }
    out
}

#[test]
fn the_show_preset_plays_an_hour_and_cuts_the_field_steadily() {
    // The show deals 40 hands; the sample has fewer, so it plays all of the sample's. An event
    // bank must hold at least 40 (the blocker says so).
    let hands = sample_len().min(40);
    for seed in [1, 2] {
        let stage = show_run(hands, seed);
        audit(&stage);
        let summary = &stage.end.as_ref().unwrap().summary;
        assert_eq!(summary["by"], "hands", "seed {seed}: {summary}");
        assert_eq!(summary["hands"], hands, "seed {seed}");
        let ended = stage
            .events(&Viewer::Public)
            .into_iter()
            .find(|e| e.kind == "stage_ended")
            .unwrap();
        assert!(ended.data["winner"].is_string(), "{:?}", ended.data);
        let field = field_by_hand(&stage);
        let total = |h: u64| {
            field
                .iter()
                .rev()
                .find(|f| f.0 <= h)
                .map_or(0, |f| f.1 + f.2)
        };
        let all = total(0);
        assert_eq!(all, 308);
        // Someone is out within the first quarter of the hour.
        assert!(total(10) < all, "seed {seed}: nobody out by hand 10");
        // No five hands take more than half of those still in.
        for h in (5..=hands as u64).step_by(5) {
            let (before, after) = (total(h - 5), total(h));
            assert!(
                after * 2 >= before,
                "seed {seed}: {before} in after hand {} but {after} after hand {h}",
                h - 5
            );
        }
        // An agent is still in at three quarters, and the field ends well cut.
        let three_quarters = (hands as u64 * 3).div_ceil(4);
        let agents_then = field
            .iter()
            .rev()
            .find(|f| f.0 <= three_quarters)
            .unwrap()
            .1;
        assert!(
            agents_then >= 1,
            "seed {seed}: no agent in after hand {three_quarters}"
        );
        assert!(
            total(hands as u64) * 3 <= all,
            "seed {seed}: {} of {all} still in",
            total(hands as u64)
        );
    }
}
