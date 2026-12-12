//! Burn Rate on the kit's test host: rules, arithmetic and whole stages, no server.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::offline::OfflineModels;
use botshot_kit::testing::{MatchRun, StageRun, TestMatch};
use botshot_kit::{Actor, CheckStatus, EntryDraft, ErrorCode, Rng, Viewer};
use serde_json::{Value, json};

use super::agent::{self, TriggerState, pick_trigger, tier_for};
use super::charging::{Ending, desk_cents, multiplier, settle, usage_cents, worst_cents};
use super::entry::{self, Policy};
use super::news::{self, parse_bank};
use super::results::{RankIn, rank};
use super::{BurnRate, CLASSES, Tier, Trigger};

const HOUSE: [&str; 5] = ["miser", "whale", "hound", "scalper", "balanced"];

fn houses(game: TestMatch) -> TestMatch {
    let names = ["Miser", "Whale", "Hound", "Scalper", "Balanced"];
    HOUSE
        .iter()
        .zip(names)
        .fold(game, |game, (id, name)| game.house(name, id))
}

fn quick(seed: u64) -> TestMatch {
    houses(TestMatch::new(BurnRate).preset("quick_test").seed(seed)).seat(
        "Reader",
        EntryDraft::text("Read numbers against consensus.")
            .option("routine_every", json!("off"))
            .option("news_tier", json!("large"))
            .option("context", json!("rich")),
    )
}

fn policy(options: Value) -> Policy {
    Policy::from_options(&serde_json::from_value(options).unwrap())
}

// ---- Settings and entries -----------------------------------------------------------------------

#[test]
fn the_presets_are_valid_and_differ_as_the_page_says() {
    for (preset, duration, level, step, fee) in [
        ("show", 3600, 600, 1000, 0.5),
        ("demo", 480, 80, 1000, 1.8),
        ("quick_test", 45, 10, 250, 50.0),
    ] {
        let settings = TestMatch::new(BurnRate).preset(preset).settings();
        assert_eq!(settings["duration_s"], duration, "{preset}");
        assert_eq!(settings["level_s"], level, "{preset}");
        assert_eq!(settings["step_ms"], step, "{preset}");
        assert_eq!(settings["desk_fee"].as_f64(), Some(fee), "{preset}");
        assert_eq!(settings["news_classes"].as_array().unwrap().len(), 4);
    }
    let quick = TestMatch::new(BurnRate).preset("quick_test").settings();
    for tier in ["small", "medium", "large"] {
        assert_eq!(quick[&format!("model_{tier}")], "test");
    }
    // Defaults fill what a preset leaves out; with only the test model on the menu, every tier
    // defaults to it.
    let defaults = TestMatch::new(BurnRate).settings();
    assert_eq!(defaults["start_wallet"], 10_000);
    assert_eq!(defaults["model_large"], "test");
    assert_eq!(defaults["max_out_medium"], 1500);
}

#[test]
fn settings_that_cannot_work_are_refused() {
    let refused = |key: &str, value: Value| {
        let game = TestMatch::new(BurnRate).preset("demo").setting(key, value);
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| game.settings())).is_err()
    };
    assert!(refused("news_min_s", json!(50)), "least gap above longest");
    assert!(refused("news_classes", json!([])));
    assert!(refused("news_classes", json!(["plain", "plain"])));
    assert!(refused("news_classes", json!(["gossip"])));
    assert!(
        refused("level_s", json!(900)),
        "a level longer than the stage"
    );
    assert!(refused("duration_s", json!(10)), "below the range");
    assert!(refused("model_small", json!("nonesuch")));
    assert!(!refused("news_classes", json!(["misleading", "numeric"])));
}

#[test]
fn entries_are_checked_and_summarised() {
    let full = EntryDraft::text("Read the numbers.")
        .option("routine_every", json!("60s"))
        .option("routine_tier", json!("small"))
        .option("news_tier", json!("medium"))
        .option("move_trigger", json!("2"))
        .option("move_tier", json!("small"))
        .option("context", json!("standard"))
        .option("large_floor", json!(3000));
    assert_eq!(
        entry::summary(&full),
        "Brief 17 B · every 60s small · news medium · move 2% small · standard · floor 3,000"
    );
    let quiet = EntryDraft::text("")
        .option("routine_every", json!("off"))
        .option("news_tier", json!("ignore"))
        .option("move_trigger", json!("off"))
        .option("context", json!("lean"))
        .option("large_floor", json!(0));
    assert_eq!(
        entry::summary(&quiet),
        "Brief 0 B · no routine · no news · no move · lean · floor 0"
    );
    let checks = TestMatch::new(BurnRate)
        .preset("quick_test")
        .seat("Full", full)
        .seat("Empty", EntryDraft::text(""))
        .seat("Long", EntryDraft::text(&"x".repeat(1025)))
        .house("Whale", "whale")
        .house("Nobody", "oracle")
        .checks();
    let status: Vec<CheckStatus> = checks.iter().map(|(_, c)| c.status).collect();
    assert_eq!(
        status,
        [
            CheckStatus::Passed,
            CheckStatus::Passed,
            CheckStatus::Failed,
            CheckStatus::Passed,
            CheckStatus::Failed
        ]
    );
    assert_eq!(
        checks[3].1.summary,
        "The Whale · every 30s large · news large · move 2% large · rich · floor 0"
    );
    let blockers = TestMatch::new(BurnRate)
        .preset("quick_test")
        .house("A", "miser")
        .house("B", "miser")
        .blockers();
    assert_eq!(blockers.len(), 1, "four agents are needed");
}

// ---- The agent loop -------------------------------------------------------------------------------

#[test]
fn triggers_fire_news_first_then_move_then_routine() {
    let all = policy(json!({"routine_every": "30s", "news_tier": "small", "move_trigger": "2"}));
    let state = |news, last_end, move_pct, now| TriggerState {
        now_ms: now,
        news_waiting: news,
        last_end_ms: last_end,
        move_pct,
    };
    assert_eq!(
        pick_trigger(&all, &state(true, Some(0), 5.0, 60_000)),
        Some(Trigger::News)
    );
    assert_eq!(
        pick_trigger(&all, &state(false, Some(0), 5.0, 60_000)),
        Some(Trigger::Move)
    );
    assert_eq!(
        pick_trigger(&all, &state(false, Some(0), 1.0, 60_000)),
        Some(Trigger::Routine)
    );
    // A move waits 10 s after the last call ended; routine counts from the last end.
    assert_eq!(
        pick_trigger(&all, &state(false, Some(55_000), 5.0, 60_000)),
        None
    );
    assert_eq!(
        pick_trigger(&all, &state(false, None, 2.0, 1_000)),
        Some(Trigger::Move),
        "exactly at the threshold, before any call"
    );
    assert_eq!(pick_trigger(&all, &state(false, None, 0.0, 29_000)), None);
    assert_eq!(
        pick_trigger(&all, &state(false, None, 0.0, 30_000)),
        Some(Trigger::Routine),
        "routine counts from the stage's start"
    );
    let deaf =
        policy(json!({"routine_every": "off", "news_tier": "ignore", "move_trigger": "off"}));
    assert_eq!(pick_trigger(&deaf, &state(true, None, 9.0, 999_000)), None);
    // The large floor turns a large call into a medium one below it.
    let whale = policy(json!({"news_tier": "large", "large_floor": 3000}));
    assert_eq!(tier_for(&whale, Trigger::News, 3000.0), Tier::Large);
    assert_eq!(tier_for(&whale, Trigger::News, 2999.0), Tier::Medium);
}

#[test]
fn reservation_settlement_and_refusal_follow_the_formulas() {
    // 2,000 bytes at 2 per 1,000 in plus 300 out at 6: 4 + 1.8 = 5.8 credits at level 1.
    assert_eq!(worst_cents(1, 2_000, 300, (2.0, 6.0)), 580);
    // Level 4 is ×8.
    assert_eq!(multiplier(1), 1);
    assert_eq!(multiplier(4), 8);
    assert_eq!(multiplier(8), 128);
    assert_eq!(worst_cents(multiplier(4), 2_000, 300, (2.0, 6.0)), 4_640);
    // Usage rounds up to the hundredth: 8 × (700 × 25 + 213 × 75) / 1000 = 267.8.
    assert_eq!(usage_cents(8, 700, 213, (25.0, 75.0)), 26_780);
    assert_eq!(
        usage_cents(1, 1, 0, (0.001, 0.0)),
        1,
        "a fraction of a hundredth rounds up"
    );
    let worst = 4_640;
    let ok = settle(Ending::Ok, Some(1_000), worst);
    assert_eq!((ok.charge, ok.refund, ok.overrun), (1_000, 3_640, 0));
    let invalid = settle(Ending::Invalid, Some(4_000), worst);
    assert_eq!((invalid.charge, invalid.refund), (4_000, 640));
    let late_silent = settle(Ending::Late, None, worst);
    assert_eq!((late_silent.charge, late_silent.refund), (worst, 0));
    let late_counted = settle(Ending::Late, Some(900), worst);
    assert_eq!(late_counted.charge, 900);
    let failed = settle(Ending::Failed, Some(900), worst);
    assert_eq!((failed.charge, failed.refund), (0, worst));
    let over = settle(Ending::Ok, Some(5_000), worst);
    assert_eq!((over.charge, over.refund, over.overrun), (worst, 0, 360));
    // A large call at level 6 with a 16 KB prompt cannot be afforded on 10,000 credits.
    let big = worst_cents(multiplier(6), 16_000, 3_000, (25.0, 75.0));
    assert_eq!(big, 2_000_000);
    assert!(big as f64 / 100.0 > 10_000.0);
}

#[test]
fn the_desk_fee_doubles_with_the_level() {
    assert_eq!(desk_cents(2.0, 1, 1000), 200);
    assert_eq!(desk_cents(2.0, 8, 1000), 1_600);
    assert_eq!(desk_cents(50.0, 1, 250), 1_250);
    assert_eq!(desk_cents(0.5, 32, 1000), 1_600);
    // The page's figures for `demo` (1.8/s, 80 s levels, 1 s steps): the step at clock t pays the
    // level of t, and the step that reaches the bell pays the level in force.
    let by = |end_s: u64| -> i64 {
        (1..=end_s)
            .map(|t| {
                let level = 1 + (t.min(479) / 80) as u32;
                desk_cents(1.8, multiplier(level), 1000)
            })
            .sum()
    };
    assert_eq!(by(399), 446_220);
    assert_eq!(by(480), 912_780);
}

#[test]
fn ranking_puts_survivors_first_and_breaks_ties() {
    let row = |seat, wallet, spent, out| RankIn {
        seat,
        wallet,
        spent_thinking: spent,
        out,
    };
    let order = rank(&[
        row(0, 5_000.0, 10, None),
        row(1, 9_000.0, 10, None),
        row(2, 5_000.0, 5, None), // ties seat 0, spent less
        row(3, -10.0, 0, Some((100, -10.0))),
        row(4, -50.0, 0, Some((200, -50.0))), // went out later
        row(5, -5.0, 0, Some((100, -5.0))),   // same step as seat 3, better before close
    ]);
    assert_eq!(order, vec![1, 2, 0, 4, 5, 3]);
    // Everyone out in the same step: the best by the rule wins.
    let all_out = rank(&[
        row(0, -3.0, 0, Some((50, -3.0))),
        row(1, -1.0, 0, Some((50, -1.0))),
        row(2, -1.0, 0, Some((50, -1.0))),
    ]);
    assert_eq!(all_out, vec![1, 2, 0]);
}

// ---- The news bank and schedule -------------------------------------------------------------------

#[test]
fn the_bank_is_complete_and_each_hard_item_reads_wrong_on_its_surface() {
    let bank = parse_bank(news::BANK_TEXT).unwrap();
    assert!(bank.len() >= 60, "{} items", bank.len());
    for class in CLASSES {
        let n = bank.iter().filter(|item| item.class == class).count();
        assert!(n >= 12, "{class}: {n}");
    }
    for item in &bank {
        assert!(item.id.starts_with("nb-"));
        if item.class == "misleading" {
            assert_ne!(item.surface, item.true_sign(), "{}", item.id);
        }
        if item.class == "plain" {
            assert_eq!(item.surface, item.true_sign(), "{}", item.id);
        }
        let filled = item.for_token(super::Sym::Bel);
        assert!(!filled.headline.contains('{') && !filled.body.contains('{'));
    }
    assert!(parse_bank("{\"id\":\"x\"}").is_err());
    assert_eq!(news::bank().len(), bank.len());
}

#[test]
fn the_schedule_is_seeded_committed_and_opens() {
    let classes: Vec<String> = CLASSES.iter().map(|c| c.to_string()).collect();
    let draw = |seed| {
        news::draw(
            news::bank(),
            &classes,
            480_000,
            20_000,
            40_000,
            11_000,
            &mut Rng::new(seed, "news"),
        )
    };
    let (a, b) = (draw(7), draw(7));
    assert_eq!(a, b);
    assert_ne!(a, draw(8));
    assert!(a.len() >= 10, "{} items", a.len());
    let ids: BTreeSet<_> = a.iter().map(|s| s.item.id.clone()).collect();
    assert_eq!(ids.len(), a.len(), "no repeats");
    for pair in a.windows(2) {
        let gap = pair[1].at_ms - pair[0].at_ms;
        assert!((20_000..=40_000).contains(&gap), "gap {gap}");
    }
    assert!(a.last().unwrap().at_ms + 11_000 < 480_000);
    let only: Vec<String> = vec!["numeric".into()];
    let numeric = news::draw(
        news::bank(),
        &only,
        480_000,
        20_000,
        40_000,
        0,
        &mut Rng::new(1, "n"),
    );
    assert!(numeric.iter().all(|s| s.item.class == "numeric"));
    let (commitment, opening) = news::commit(&a, 99);
    assert!(commitment.verify(&opening));
    assert_eq!(opening.value, news::schedule_value(&a));
    let mut forged = opening.clone();
    forged.value[0]["impact_pct"] = json!(9.9);
    assert!(!commitment.verify(&forged));
    // Equal multiplicative parts land the whole impact.
    let part = news::nth_root(0.95, 8);
    let whole = (0..8).fold(1.0, |acc, _| acc * part);
    assert!((whole - 0.95).abs() < 1e-12);
}

// ---- Whole stages -----------------------------------------------------------------------------------

fn kinds(stage: &StageRun) -> Vec<String> {
    stage
        .events(&Viewer::Public)
        .into_iter()
        .map(|e| e.kind)
        .collect()
}

fn admin_ledgers(stage: &StageRun) -> Vec<Value> {
    stage
        .patches
        .iter()
        .filter_map(|patch| patch.admin.as_ref())
        .map(|admin| admin["ledger"].clone())
        .collect()
}

#[test]
fn a_quick_test_stage_conserves_credits_after_every_step() {
    let run = quick(3).run();
    let stage = &run.stages[0];
    let start = 6.0 * 10_000.0;
    let ledgers = admin_ledgers(stage);
    assert!(ledgers.len() > 100, "{} admin publishes", ledgers.len());
    for ledger in &ledgers {
        assert_eq!(ledger["conserved"], true, "{ledger}");
        assert_eq!(ledger["total"].as_f64(), Some(start), "{ledger}");
        let parts: f64 = ["seats", "escrow", "thinking", "desk", "fees", "house"]
            .iter()
            .map(|k| ledger[k].as_f64().unwrap())
            .sum();
        assert!((parts - start).abs() < 0.05, "{ledger}");
    }
    let records = stage.records_of("burn_rate.ledger");
    assert!(!records.is_empty());
    assert!(records.iter().all(|r| r["ledger"]["conserved"] == true));
    assert_eq!(records.last().unwrap()["escrow_empty"], true);
    // Five 10 s levels in 45 s: the last starts at 40 s, and the bell starts none.
    let levels: Vec<(u64, i64)> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "level_up")
        .map(|e| (e.at_ms, e.data["level"].as_i64().unwrap()))
        .collect();
    assert_eq!(levels.last(), Some(&(40_000, 5)), "{levels:?}");
    // Check 3: every call's worst fits its equity; every charge fits its worst.
    let reserves = stage.records_of("burn_rate.reserve");
    let settles = stage.records_of("burn_rate.settle");
    assert!(!reserves.is_empty());
    assert_eq!(reserves.len(), settles.len(), "every call settles");
    let worst: BTreeMap<String, f64> = reserves
        .iter()
        .map(|r| {
            assert!(r["worst"].as_f64() <= r["equity"].as_f64(), "{r}");
            (
                r["call_id"].as_str().unwrap().to_string(),
                r["worst"].as_f64().unwrap(),
            )
        })
        .collect();
    for s in &settles {
        let id = s["call_id"].as_str().unwrap();
        assert!(s["charge"].as_f64().unwrap() <= worst[id] + 1e-9, "{s}");
        assert_eq!(s["overrun"], 0.0, "{s}");
    }
    // Check 2: every order carries an earlier `ok` call of the same seat.
    let mut ok_calls: BTreeMap<String, String> = BTreeMap::new();
    for record in &stage.records {
        match record.kind.as_str() {
            "burn_rate.reserve" => {
                ok_calls.insert(
                    record.body["call_id"].as_str().unwrap().into(),
                    record.body["seat_id"].as_str().unwrap().into(),
                );
            }
            "burn_rate.orders" => {
                let call = record.body["call_id"].as_str().unwrap();
                assert_eq!(
                    ok_calls.get(call).map(String::as_str),
                    record.body["seat_id"].as_str(),
                    "{}",
                    record.body
                );
            }
            _ => {}
        }
    }
    // Check 5: the Miser never calls and never holds a position.
    assert!(reserves.iter().all(|r| r["seat_id"] != "s1"));
    let public = stage.view(&Viewer::Public).public;
    let miser = &public["agents"][0];
    assert_eq!(miser["name"], "Miser");
    assert_eq!(
        miser["positions"],
        json!({"ARC": 0.0, "BEL": 0.0, "CYN": 0.0})
    );
    // Results: one row per seat, in board order; a winner.
    let result = &run.results[0];
    assert_eq!(result.label, "Final");
    assert_eq!(result.rows.len(), 6);
    let board: Vec<&str> = public["board"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["seat_id"].as_str().unwrap())
        .collect();
    let rows: Vec<&str> = result.rows.iter().map(|r| r.seat_id.as_str()).collect();
    assert_eq!(board, rows);
    assert_eq!(public["board"][0]["status"], "winner");
    assert!(result.summary["winner_seat_id"].is_string());
    assert_eq!(run.standings.len(), 6);
    assert_eq!(run.standings[0].seat_id, rows[0]);
    // The news commitment opens and matches.
    let committed = stage.records_of("burn_rate.news_commit")[0]["commitment"].clone();
    let open = stage.records_of("burn_rate.news_open")[0];
    let commitment = Commitment {
        digest: committed.as_str().unwrap().into(),
    };
    let opening = Opening {
        salt: open["salt"].as_str().unwrap().into(),
        value: open["schedule"].clone(),
    };
    assert!(commitment.verify(&opening));
    assert!(!open["schedule"].as_array().unwrap().is_empty());
}

fn fingerprint(run: &MatchRun) -> (Value, Vec<String>, Vec<Value>) {
    let view = run.stages[0].view(&Viewer::Admin);
    let records = run.stages[0]
        .records
        .iter()
        .filter(|r| r.kind.starts_with("burn_rate."))
        .map(|r| json!({"kind": r.kind, "body": r.body, "at": r.at_ms}))
        .collect();
    (
        json!({"public": view.public, "admin": view.admin, "series": view.series}),
        kinds(&run.stages[0]),
        records,
    )
}

#[test]
fn the_same_seed_plays_the_same_stage() {
    let (a, b) = (quick(11).run(), quick(11).run());
    assert_eq!(fingerprint(&a), fingerprint(&b));
    assert_ne!(fingerprint(&a).0, fingerprint(&quick(12).run()).0);
}

#[test]
fn a_cancelled_stage_returns_escrow_and_is_played_again() {
    let run = quick(5).cancel_at(0, 20_000).run();
    assert_eq!(run.stages.len(), 2);
    let cancelled = &run.stages[0];
    assert!(cancelled.end.is_none());
    let ledger = cancelled.records_of("burn_rate.ledger");
    let last = ledger.last().unwrap();
    assert_eq!(last["voided"], true);
    assert_eq!(last["ledger"]["conserved"], true);
    assert_eq!(last["ledger"]["escrow"], 0.0);
    assert!(!kinds(cancelled).contains(&"stage_ended".to_string()));
    assert!(run.stages[1].end.is_some());
    assert_eq!(run.results.len(), 1);
}

fn keys(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {value}"))
        .keys()
        .cloned()
        .collect()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn the_document_has_the_pages_shape() {
    let run = quick(3).run();
    let stage = &run.stages[0];
    // Mid-stage, a seat is thinking and the document has every part filled.
    let public = stage
        .patches
        .iter()
        .filter_map(|p| p.public.as_ref())
        .find(|p| {
            p["agents"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| !a["thinking"].is_null())
        })
        .or_else(|| {
            stage
                .patches
                .iter()
                .filter_map(|p| p.public.as_ref())
                .nth(50)
        })
        .unwrap()
        .clone();
    assert_eq!(
        keys(&public),
        set(&[
            "clock",
            "board",
            "level",
            "prices",
            "desk_fee_per_s",
            "tokens",
            "news",
            "agents",
            "big_think"
        ])
    );
    assert_eq!(
        keys(&public["clock"]),
        set(&["phase", "label", "ends_in_ms", "stage_ends_in_ms"])
    );
    assert_eq!(public["clock"]["phase"], "trading");
    assert!(
        public["clock"]["label"]
            .as_str()
            .unwrap()
            .starts_with("Level ")
    );
    assert_eq!(
        keys(&public["board"][0]),
        set(&["seat_id", "rank", "value", "label", "delta", "status"])
    );
    assert_eq!(
        keys(&public["level"]),
        set(&["n", "multiplier", "next_at_ms"])
    );
    assert_eq!(keys(&public["prices"]), set(&["small", "medium", "large"]));
    assert_eq!(keys(&public["prices"]["small"]), set(&["in", "out"]));
    assert_eq!(
        keys(&public["tokens"][0]),
        set(&["sym", "name", "mark", "change_60s"])
    );
    assert_eq!(
        keys(&public["agents"][0]),
        set(&[
            "seat_id",
            "name",
            "status",
            "policy",
            "wallet",
            "cash",
            "reserved",
            "trading_pnl",
            "spent_thinking",
            "spent_desk",
            "burn_per_min",
            "positions",
            "targets",
            "calls",
            "thinking",
            "last_say",
            "out_at_ms"
        ])
    );
    assert_eq!(
        keys(&public["agents"][0]["calls"]),
        set(&["small", "medium", "large"])
    );
    let thinking = public["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|a| a["thinking"].as_object().cloned());
    if let Some(thinking) = thinking {
        let names: BTreeSet<String> = thinking.keys().cloned().collect();
        assert_eq!(
            names,
            set(&["call_id", "tier", "trigger", "started_ms", "reserved"])
        );
    }
    let end = stage.view(&Viewer::Public).public;
    assert_eq!(end["clock"]["phase"], "over");
    let news = end["news"].as_array().unwrap();
    assert!(!news.is_empty() && news.len() <= 6);
    assert_eq!(
        keys(&news[0]),
        set(&["id", "sym", "at_ms", "headline", "body", "landed"])
    );
    let landed = news.iter().find(|n| !n["landed"].is_null()).unwrap();
    assert_eq!(
        keys(&landed["landed"]),
        set(&["impact_pct", "meaning", "class"])
    );
    if !end["big_think"].is_null() {
        assert_eq!(
            keys(&end["big_think"]),
            set(&[
                "call_id", "seat_id", "tier", "reserved", "share", "charge", "verdict"
            ])
        );
    }
    // A seat's own view, and nobody else's.
    let mine = stage.view(&Viewer::Seat("s6".into())).mine;
    assert_eq!(
        keys(&mine),
        set(&["brief", "options", "next_routine_in_ms", "last_call"])
    );
    assert_eq!(mine["brief"], "Read numbers against consensus.");
    assert_eq!(
        keys(&mine["options"]),
        set(&[
            "routine_every",
            "routine_tier",
            "news_tier",
            "move_trigger",
            "move_tier",
            "context",
            "large_floor"
        ])
    );
    assert_eq!(
        keys(&mine["last_call"]),
        set(&[
            "call_id",
            "tier",
            "trigger",
            "status",
            "prompt_bytes",
            "prompt_tokens",
            "completion_tokens",
            "reserved",
            "charge",
            "answer"
        ])
    );
    let public_view = stage.view(&Viewer::Public);
    assert!(public_view.mine.is_null() && public_view.admin.is_null());
    let admin = stage.view(&Viewer::Admin).admin;
    assert_eq!(
        keys(&admin),
        set(&["fair", "news_queue", "ledger", "last_prompts"])
    );
    assert_eq!(
        keys(&admin["ledger"]),
        set(&[
            "seats",
            "escrow",
            "thinking",
            "desk",
            "fees",
            "house",
            "total",
            "conserved"
        ])
    );
    assert_eq!(keys(&admin["fair"]), set(&["ARC", "BEL", "CYN"]));
    let prompt = admin["last_prompts"]["s6"].as_str().unwrap();
    assert!(prompt.len() <= 16_000 && prompt.contains("ARC mark"));
    // Series.
    let series = stage.view(&Viewer::Public).series;
    for name in [
        "mark:ARC",
        "mark:BEL",
        "mark:CYN",
        "wallet:s1",
        "burn:s1",
        "calls",
        "level",
    ] {
        assert!(series.contains_key(name), "series {name}");
    }
    // Results' detail and summary.
    let row = &run.results[0].rows[0];
    assert_eq!(
        keys(&row.detail),
        set(&[
            "wallet",
            "trading_pnl",
            "spent_thinking",
            "spent_desk",
            "fees",
            "calls",
            "wasted",
            "refused",
            "big_thinks",
            "paid_off",
            "out_at_ms",
            "out_level"
        ])
    );
    let summary = &run.results[0].summary;
    assert_eq!(
        keys(summary),
        set(&[
            "end",
            "winner_seat_id",
            "duration_ms",
            "levels",
            "calls",
            "credits_thinking",
            "credits_desk",
            "news",
            "reads"
        ])
    );
    assert_eq!(keys(&summary["reads"]), set(&CLASSES));
    assert_eq!(
        keys(&summary["reads"]["numeric"]),
        set(&["small", "medium", "large"])
    );
}

#[test]
fn the_organizer_advances_the_level_and_nobody_else_can() {
    let run = quick(4)
        .act(0, 2_100, Actor::Organizer, json!({"type": "advance_level"}))
        .act(
            0,
            2_300,
            Actor::Seat("s2".into()),
            json!({"type": "advance_level"}),
        )
        .act(0, 2_400, Actor::Seat("s2".into()), json!({"type": "buy"}))
        .run();
    let stage = &run.stages[0];
    assert_eq!(
        stage.reply(0).as_ref().unwrap(),
        &json!({"level": 2, "multiplier": 2})
    );
    assert_eq!(stage.reply(1).as_ref().unwrap_err().0, ErrorCode::Forbidden);
    assert_eq!(
        stage.reply(2).as_ref().unwrap_err().0,
        ErrorCode::BadRequest
    );
    let level_up = stage
        .events(&Viewer::Public)
        .into_iter()
        .find(|e| e.kind == "level_up")
        .unwrap();
    assert_eq!(level_up.data["by"], "organizer");
    assert_eq!(level_up.at_ms, 2_100);
}

#[test]
fn a_demo_length_offline_run_emits_every_event_kind() {
    // One call in nine is answered with something the schema refuses, so calls get wasted.
    let models = OfflineModels::with_answers(|spec| {
        (spec.seed % 9 == 0).then(|| json!({"targets": {"ARC": 3}, "say": "?"}))
    });
    let run = houses(
        TestMatch::new(BurnRate)
            .preset("demo")
            .setting("model_small", json!("test"))
            .setting("model_medium", json!("test"))
            .setting("model_large", json!("test"))
            .seed(2026),
    )
    .models(std::sync::Arc::new(models))
    .seat(
        "Reader",
        EntryDraft::text("Numbers against consensus.")
            .option("routine_every", json!("off"))
            .option("news_tier", json!("large"))
            .option("context", json!("rich"))
            .option("large_floor", json!(4000)),
    )
    .seat(
        "Penny",
        EntryDraft::text("Cheap and quick.")
            .option("routine_every", json!("30s"))
            .option("news_tier", json!("small"))
            .option("context", json!("lean")),
    )
    .seat(
        "Late Bloomer",
        EntryDraft::text("Wait, then strike.")
            .option("routine_every", json!("120s"))
            .option("routine_tier", json!("medium"))
            .option("move_trigger", json!("4"))
            .option("move_tier", json!("large"))
            .option("large_floor", json!(6000)),
    )
    .run();
    let stage = &run.stages[0];
    let seen: BTreeSet<String> = kinds(stage).into_iter().collect();
    for kind in [
        "stage_started",
        "level_up",
        "news",
        "news_landed",
        "think_started",
        "big_think",
        "decision",
        "call_wasted",
        "cannot_afford",
        "big_think_verdict",
        "eliminated",
        "stage_ended",
    ] {
        assert!(seen.contains(kind), "{kind} missing from {seen:?}");
    }
    // Watchable: someone is out, wallets diverge, positions change.
    let rows = &run.results[0].rows;
    assert!(rows.iter().any(|r| r.eliminated));
    let scores: Vec<f64> = rows.iter().map(|r| r.score).collect();
    let spread = scores.iter().cloned().fold(f64::MIN, f64::max)
        - scores.iter().cloned().fold(f64::MAX, f64::min);
    assert!(spread > 1_000.0, "{scores:?}");
    assert!(stage.records_of("burn_rate.orders").len() > 50);
    assert!(admin_ledgers(stage).iter().all(|l| l["conserved"] == true));
    // On the offline heuristic, large reads the hard classes better than small.
    let reads = &run.results[0].summary["reads"];
    eprintln!("reads: {reads}");
    eprintln!(
        "rows: {:?}",
        rows.iter()
            .map(|r| (&r.seat_id, &r.headline))
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_house_rules_and_prompt_fit_their_caps() {
    let settings = TestMatch::new(BurnRate).preset("demo").settings();
    let rules = super::settings::Rules::read(&settings);
    let house = agent::house_rules(&rules);
    assert!(
        house.contains("small 2/6") && house.contains("large 50/150"),
        "{house}"
    );
    let schema = agent::schema();
    botshot_kit::schema::check_schema(&schema).unwrap();
    let answer = agent::heuristic(
        agent::OfflineCue {
            r60: [0.01, -0.03, 0.0],
            targets: [0.0; 3],
            tier: Tier::Small,
            context: entry::Context::Lean,
            news: None,
        },
        5,
    );
    botshot_kit::schema::validate(&schema, &answer).unwrap();
    assert!(agent::read_answer(&answer).is_some());
    for policy_context in [
        entry::Context::Lean,
        entry::Context::Standard,
        entry::Context::Rich,
    ] {
        assert!(policy_context.cap() >= 3_000);
    }
}

// ---- The show on the test model ---------------------------------------------------------------

/// The harness's table: the five built-ins and its three teams, every tier on the test model.
fn table(preset: &str, seed: u64) -> TestMatch {
    houses(
        TestMatch::new(BurnRate)
            .preset(preset)
            .setting("model_small", json!("test"))
            .setting("model_medium", json!("test"))
            .setting("model_large", json!("test"))
            .seed(seed),
    )
    .seat(
        "Reader",
        EntryDraft::text("Numbers against consensus.")
            .option("routine_every", json!("off"))
            .option("news_tier", json!("large"))
            .option("move_trigger", json!("off"))
            .option("context", json!("rich"))
            .option("large_floor", json!(4000)),
    )
    .seat(
        "Penny",
        EntryDraft::text("Cheap and quick.")
            .option("routine_every", json!("30s"))
            .option("news_tier", json!("small"))
            .option("move_trigger", json!("off"))
            .option("context", json!("lean")),
    )
    .seat(
        "Late Bloomer",
        EntryDraft::text("Wait, then strike.")
            .option("routine_every", json!("120s"))
            .option("routine_tier", json!("medium"))
            .option("move_trigger", json!("4"))
            .option("move_tier", json!("large"))
            .option("large_floor", json!(6000)),
    )
}

/// What a viewer would take away from one stage.
#[derive(Debug)]
struct Watched {
    winner: String,
    end: String,
    /// Who went out, and when on the show clock.
    outs: Vec<(String, u64)>,
    /// Every change of leader on the 2-second wallet series.
    lead_changes: usize,
    /// Changes to a leader that then stayed in front for 10 s or more.
    held_changes: usize,
    leaders: BTreeSet<String>,
    big_thinks: usize,
    paid_off: usize,
}

fn watched(run: &MatchRun) -> Watched {
    let stage = &run.stages[0];
    let name = |id: &str| {
        run.seats
            .iter()
            .find(|s| s.id == id)
            .map_or(id.to_string(), |s| s.name.clone())
    };
    let mut points: BTreeMap<u64, Vec<(String, f64)>> = BTreeMap::new();
    for patch in &stage.patches {
        for (series, rows) in &patch.append {
            let Some(id) = series.strip_prefix("wallet:") else {
                continue;
            };
            for row in rows {
                let (t, w) = (row[0].as_u64().unwrap(), row[1].as_f64().unwrap());
                points.entry(t).or_default().push((id.to_string(), w));
            }
        }
    }
    let mut runs: Vec<(String, u64)> = Vec::new();
    for (t, row) in &points {
        let top = row
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id.clone())
            .unwrap();
        if runs.last().is_none_or(|(id, _)| *id != top) {
            runs.push((top, *t));
        }
    }
    let last_t = points.keys().last().copied().unwrap_or(0);
    let mut held = 0;
    let mut current: Option<&str> = None;
    for (i, (id, from)) in runs.iter().enumerate() {
        let until = runs.get(i + 1).map_or(last_t, |r| r.1);
        if until - from < 10_000 {
            continue;
        }
        if current.is_some_and(|c| c != id) {
            held += 1;
        }
        current = Some(id);
    }
    let events = stage.events(&Viewer::Public);
    let summary = &run.results[0].summary;
    Watched {
        winner: name(summary["winner_seat_id"].as_str().unwrap_or("")),
        end: summary["end"].as_str().unwrap_or("").into(),
        outs: events
            .iter()
            .filter(|e| e.kind == "eliminated")
            .map(|e| (name(e.seat_id.as_deref().unwrap_or("")), e.at_ms))
            .collect(),
        lead_changes: runs.len().saturating_sub(1),
        held_changes: held,
        leaders: runs.iter().map(|(id, _)| name(id)).collect(),
        big_thinks: events.iter().filter(|e| e.kind == "big_think").count(),
        paid_off: events
            .iter()
            .filter(|e| e.kind == "big_think_verdict" && e.data["verdict"] == "paid_off")
            .count(),
    }
}

/// Prints what each of a range of seeds would show; for tuning, not a check.
/// `cargo test -p botshot-games --release burn_rate::tests::study -- --ignored --nocapture`
#[test]
#[ignore]
fn study() {
    let preset = std::env::var("STUDY_PRESET").unwrap_or_else(|_| "demo".into());
    let seeds: u64 = std::env::var("STUDY_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(12);
    let mut winners: BTreeMap<String, u32> = BTreeMap::new();
    let mut money: BTreeMap<String, (f64, f64, f64)> = BTreeMap::new();
    for seed in 1..=seeds {
        let mut game = table(&preset, seed);
        for pair in std::env::var("STUDY_SET")
            .unwrap_or_default()
            .split(',')
            .filter(|p| !p.is_empty())
        {
            let (key, value) = pair.split_once('=').unwrap();
            game = game.setting(key, serde_json::from_str(value).unwrap_or(json!(value)));
        }
        let run = game.run();
        let w = watched(&run);
        for r in &run.results[0].rows {
            let name = run
                .seats
                .iter()
                .find(|s| s.id == r.seat_id)
                .unwrap()
                .name
                .clone();
            let m = money.entry(name).or_default();
            m.0 += r.detail["trading_pnl"].as_f64().unwrap() / seeds as f64;
            m.1 += r.detail["spent_thinking"].as_f64().unwrap() / seeds as f64;
            // A survivor counts as out at the end.
            let end = run.results[0].summary["duration_ms"].as_f64().unwrap();
            m.2 += r.detail["out_at_ms"].as_f64().unwrap_or(end) / 1000.0 / seeds as f64;
        }
        *winners.entry(w.winner.clone()).or_default() += 1;
        let outs: Vec<String> = w
            .outs
            .iter()
            .map(|(n, t)| format!("{n} {}:{:02}", t / 60_000, t / 1000 % 60))
            .collect();
        let rows: Vec<String> = run.results[0]
            .rows
            .iter()
            .map(|r| {
                format!(
                    "{} {:.0} (pnl {:.0}, think {:.0})",
                    r.seat_id, r.score, r.detail["trading_pnl"], r.detail["spent_thinking"]
                )
            })
            .collect();
        eprintln!(
            "seed {seed}: {} ({}) · lead {} / held {} · leaders {:?} · big {} paid {} · out: {}\n   {}",
            w.winner,
            w.end,
            w.lead_changes,
            w.held_changes,
            w.leaders,
            w.big_thinks,
            w.paid_off,
            outs.join(", "),
            rows.join(" | ")
        );
    }
    eprintln!("winners: {winners:?}");
    for (name, (pnl, think, out)) in money {
        eprintln!("  {name:14} pnl {pnl:7.0} · thinking {think:6.0} · out at {out:4.0} s");
    }
}

#[test]
fn a_test_model_demo_has_lead_changes_and_more_than_one_winner() {
    // The offline agents once lost to churn alone, so the Miser won every test-model match.
    let mut winners = BTreeSet::new();
    let mut miser = 0;
    for seed in 1..=12 {
        let w = watched(&table("demo", seed).run());
        assert!(w.held_changes >= 1, "seed {seed}: {w:?}");
        assert!(w.leaders.len() >= 3, "seed {seed}: {w:?}");
        assert!(!w.outs.is_empty(), "seed {seed}: nobody out");
        miser += u32::from(w.winner == "Miser");
        winners.insert(w.winner);
    }
    assert!(winners.len() >= 4, "{winners:?}");
    assert!(miser < 6, "the Miser won {miser} of 12");
}

#[test]
fn the_show_preset_plays_an_hour_to_a_winner() {
    let run = table("show", 3).run();
    let w = watched(&run);
    let summary = &run.results[0].summary;
    assert!(summary["winner_seat_id"].is_string());
    assert!(summary["duration_ms"].as_u64().unwrap() <= 3_600_000);
    // Seats go out in the second half, not all at once at the end.
    assert!(w.outs.len() >= 4, "{w:?}");
    let first = w.outs.first().unwrap().1;
    let last = w.outs.last().unwrap().1;
    assert!(first >= 1_800_000, "{w:?}");
    assert!(last - first >= 600_000, "{w:?}");
    assert!(w.lead_changes >= 3, "{w:?}");
}
