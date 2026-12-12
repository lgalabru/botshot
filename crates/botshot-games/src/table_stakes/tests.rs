//! Table Stakes on the kit's test host: rules, arithmetic and whole stages, no server.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::offline::OfflineModels;
use botshot_kit::testing::{MatchRun, StageRun, TestMatch};
use botshot_kit::{Actor, CheckStatus, EntryDraft, ErrorCode, Viewer};
use serde_json::{Value, json};

use super::TableStakes;
use super::agent;
use super::entry;
use super::limit::{self, Exposure, Side};
use super::results::{RankIn, rank};

const HOUSE: [(&str, &str); 6] = [
    ("Honest", "honest_quoter"),
    ("Bluffer", "chronic_bluffer"),
    ("Calc", "silent_calculator"),
    ("Bully", "bully"),
    ("Copycat", "copycat"),
    ("Rock", "rock"),
];

/// The harness's table: the six house seats and two team briefs.
fn table(preset: &str, seed: u64) -> TestMatch {
    HOUSE
        .iter()
        .fold(
            TestMatch::new(TableStakes).preset(preset).seed(seed),
            |game, (name, id)| game.house(name, id),
        )
        .seat(
            "Patient",
            EntryDraft::text("Trade only when the tape and your card agree."),
        )
        .seat(
            "Loud",
            EntryDraft::text("Talk constantly, claim high when short.")
                .option("risk", json!("bold")),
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

// ---- Settings and entries -------------------------------------------------------------------

#[test]
fn the_presets_are_valid_and_differ_as_the_page_says() {
    for (preset, stack, bell, trading, round, answer, settle, level, width, crowd) in [
        ("show", 1000, 3600, 90, 9, 7000, 8, 540, 6, 1000),
        ("demo", 500, 480, 36, 9, 7000, 6, 80, 6, 1000),
        ("quick_test", 200, 40, 12, 6, 5000, 2, 20, 8, 200),
    ] {
        let s = TestMatch::new(TableStakes).preset(preset).settings();
        assert_eq!(s["start_stack"], stack, "{preset}");
        assert_eq!(s["bell_s"], bell, "{preset}");
        assert_eq!(s["trading_s"], trading, "{preset}");
        assert_eq!(s["round_s"], round, "{preset}");
        assert_eq!(s["answer_ms"], answer, "{preset}");
        assert_eq!(s["settle_s"], settle, "{preset}");
        assert_eq!(s["blind_level_s"], level, "{preset}");
        assert_eq!(s["max_width"], width, "{preset}");
        assert_eq!(s["crowd_start"], crowd, "{preset}");
    }
    let quick = TestMatch::new(TableStakes).preset("quick_test").settings();
    assert_eq!(quick["model"], "test");
    let defaults = TestMatch::new(TableStakes).settings();
    assert_eq!(defaults["start_stack"], 1000);
    assert_eq!(
        defaults["model"], "test",
        "the only model on the offline menu"
    );
}

#[test]
fn settings_that_cannot_work_are_refused() {
    let refused = |key: &str, value: Value| {
        let game = TestMatch::new(TableStakes)
            .preset("demo")
            .setting(key, value);
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| game.settings())).is_err()
    };
    assert!(
        refused("trading_s", json!(40)),
        "not a whole number of rounds"
    );
    assert!(
        refused("answer_ms", json!(8500)),
        "too close to the round's end"
    );
    assert!(refused("max_width", json!(1)));
    assert!(refused("model", json!("nonesuch")));
    assert!(
        refused("risk", json!("bold")),
        "an entry knob is not a setting"
    );
    assert!(!refused("trading_s", json!(45)));
    assert!(!refused("answer_ms", json!(8000)));
}

#[test]
fn entries_are_checked_and_summarised() {
    let brief = EntryDraft::text("You are a patient trader.")
        .option("risk", json!("bold"))
        .option("table_talk", json!(true))
        .option("temperature", json!(0.7));
    assert_eq!(
        entry::summary(&brief),
        "Brief, 25 bytes · bold · talks · t 0.7"
    );
    assert_eq!(
        entry::summary(&EntryDraft::house("chronic_bluffer")),
        "House: Chronic bluffer"
    );
    let checks = TestMatch::new(TableStakes)
        .preset("quick_test")
        .seat("Ok", brief)
        .seat("Empty", EntryDraft::text("   "))
        .seat("Long", EntryDraft::text(&"x".repeat(801)))
        .house("Rock", "rock")
        .house("Nobody", "oracle")
        .checks();
    let status: Vec<CheckStatus> = checks.iter().map(|(_, c)| c.status).collect();
    assert_eq!(
        status,
        [
            CheckStatus::Passed,
            CheckStatus::Failed,
            CheckStatus::Failed,
            CheckStatus::Passed,
            CheckStatus::Failed
        ]
    );
    assert!(checks[2].1.detail.as_deref().unwrap().contains("800"));
    let resolved =
        entry::resolve(&EntryDraft::text("x").option("table_talk", json!(false))).unwrap();
    assert_eq!(
        resolved.params.talk_p, 0.0,
        "a silent team never talks offline"
    );
}

#[test]
fn fewer_than_four_seats_or_a_seat_without_an_entry_blocks() {
    let three = TestMatch::new(TableStakes)
        .house("A", "rock")
        .house("B", "rock")
        .house("C", "rock");
    assert!(three.blockers()[0].contains("four seats"));
    let missing = TestMatch::new(TableStakes)
        .house("A", "rock")
        .house("B", "rock")
        .house("C", "rock")
        .empty_seat("D");
    assert_eq!(missing.blockers(), vec!["No entry yet: D".to_string()]);
    assert!(table("quick_test", 1).blockers().is_empty());
}

// ---- The arithmetic -------------------------------------------------------------------------

/// Positions from fills: `(buyer, seller, price, size)`.
fn positions(fills: &[(usize, usize, i64, i64)]) -> BTreeMap<usize, (i64, i64)> {
    let mut out: BTreeMap<usize, (i64, i64)> = BTreeMap::new();
    for &(buyer, seller, price, size) in fills {
        let b = out.entry(buyer).or_insert((0, 0));
        b.0 += size;
        b.1 += size * price;
        let s = out.entry(seller).or_insert((0, 0));
        s.0 -= size;
        s.1 -= size * price;
    }
    out
}

#[test]
fn the_pages_settlement_example_sums_to_zero() {
    // Eight seats, numbers 4 2 11 7 13 6 9 3: S = 55. s5 buys 4 at 59 from s4 (the default
    // quote), s2 sells 4 at 58 into s3's bid, s7 buys 3 at 60 from s2.
    let numbers = [4, 2, 11, 7, 13, 6, 9, 3];
    let sum: i64 = numbers.iter().sum();
    assert_eq!(sum, 55);
    let held = positions(&[(5, 4, 59, 4), (3, 2, 58, 4), (7, 2, 60, 3)]);
    let delta = |seat| limit::settle_value(held[&seat], sum);
    assert_eq!(delta(5), -16);
    assert_eq!(delta(4), 16);
    assert_eq!(delta(3), -12);
    assert_eq!(delta(2), 27);
    assert_eq!(delta(7), -15);
    assert_eq!(held.keys().map(|&s| delta(s)).sum::<i64>(), 0);
    // s4 was late with blind 4 and a late fee of 3 a lot: 12 to the house, +4 in all.
    assert_eq!(delta(4) - 4 * 3, 4);
    // The default s4 got, and that s3's quote is within the width.
    assert_eq!(limit::default_prices(8, 6), (53, 59));
    // s2's limit after those trades, as the page works it.
    let s2 = Exposure {
        position: held[&2].0,
        paid: held[&2].1,
        ..Exposure::default()
    };
    assert_eq!((s2.position, s2.paid), (-7, -412));
    assert_eq!(
        s2.max_size(limit::sum_range(2, 8), Side::Sell, 60, 1000),
        23
    );
}

#[test]
fn busts_rank_by_when_then_stack_then_the_stack_before() {
    let row = |seat, stack, before, out| RankIn {
        seat,
        stack,
        before,
        defaults: 0,
        draw: seat as u64,
        out,
    };
    let rows = vec![
        row(0, 900, 800, None),
        // Out in hand 5 with 40 chips, from 300.
        row(1, 40, 300, Some((5, 40, 300, false))),
        // Out in hand 5 with 40 chips, from 200: ranks below seat 1.
        row(2, 40, 200, Some((5, 40, 200, false))),
        // Out in hand 5 with 60: ranks above both.
        row(3, 60, 100, Some((5, 60, 100, false))),
        // Out earlier, in hand 2: below every hand-5 bust.
        row(4, 90, 400, Some((2, 90, 400, false))),
        // Disqualified in hand 6 with the most chips: below every bust.
        row(5, 2000, 2000, Some((6, 2000, 2000, true))),
        row(6, 1100, 700, None),
    ];
    assert_eq!(rank(&rows), vec![6, 0, 3, 1, 2, 4, 5]);
}

#[test]
fn the_bells_ties_break_on_the_stack_before_then_defaults_then_the_draw() {
    let row = |seat, before, defaults, draw| RankIn {
        seat,
        stack: 500,
        before,
        defaults,
        draw,
        out: None,
    };
    // Larger stack before the final hand first.
    assert_eq!(rank(&[row(0, 400, 0, 1), row(1, 450, 0, 2)]), vec![1, 0]);
    // Then fewer default quotes.
    assert_eq!(rank(&[row(0, 400, 2, 1), row(1, 400, 1, 2)]), vec![1, 0]);
    // Then the seeded draw.
    assert_eq!(rank(&[row(0, 400, 1, 9), row(1, 400, 1, 3)]), vec![1, 0]);
}

#[test]
fn the_answer_schemas_hold_the_hands_bounds_and_the_talk_knob() {
    use botshot_kit::schema::{check_schema, validate};
    let round = agent::round_schema(8, 4, 200, true);
    check_schema(&round).unwrap();
    let ok = json!({"reasoning": "r", "cancel": [3], "orders": [
        {"side": "buy", "price": 8, "size": 1, "tif": "gtc"}], "say": "hi", "claimed_number": 12});
    validate(&round, &ok).unwrap();
    let mut low = ok.clone();
    low["orders"][0]["price"] = json!(7);
    assert!(validate(&round, &low).is_err(), "below n");
    let mut high = ok.clone();
    high["orders"][0]["price"] = json!(105);
    assert!(validate(&round, &high).is_err(), "above 13n");
    let silent = agent::round_schema(8, 4, 200, false);
    assert!(validate(&silent, &ok).is_err(), "a silent seat cannot talk");
    let mut quiet = ok.clone();
    quiet["say"] = json!(null);
    quiet["claimed_number"] = json!(null);
    validate(&silent, &quiet).unwrap();
    let quote = agent::quote_schema(4, 120, true);
    check_schema(&quote).unwrap();
    validate(
        &quote,
        &json!({"reasoning": "r", "bid": 24, "ask": 30, "size": 2, "say": null,
                "claimed_number": null}),
    )
    .unwrap();
    // A claim without a line is dropped.
    let read = agent::read_round(&json!({"reasoning": "r", "cancel": [], "orders": [],
                                         "say": null, "claimed_number": 5}))
    .unwrap();
    assert_eq!(read.talk.claimed, None);
}

// ---- Whole stages ---------------------------------------------------------------------------

/// The checks the harness runs, on one stage's record.
fn audit(stage: &StageRun) {
    // Chips are conserved after every hand, in the game's own check.
    let checks = stage.records_of("ts.checks");
    assert!(!checks.is_empty());
    for check in &checks {
        assert_eq!(check["ledger"]["ok"], true, "{check}");
        assert_eq!(check["crowd"]["ok"], true, "{check}");
        assert_eq!(check["limit"]["over_limit_accepted"], 0, "{check}");
        assert!(check["limit"]["min_stack"].as_i64().unwrap() >= 0);
        let ledger = &check["ledger"];
        assert_eq!(
            ledger["stacks"].as_i64().unwrap() + ledger["house"].as_i64().unwrap(),
            ledger["total"].as_i64().unwrap()
        );
    }
    // Every opening hashes to its commitment.
    let commits: BTreeMap<u64, String> = stage
        .records_of("ts.deal_commit")
        .iter()
        .map(|c| {
            (
                c["hand"].as_u64().unwrap(),
                c["commitment"].as_str().unwrap().into(),
            )
        })
        .collect();
    let opens = stage.records_of("ts.deal_open");
    assert_eq!(opens.len(), commits.len());
    for open in &opens {
        let hand = open["hand"].as_u64().unwrap();
        let opening = Opening {
            salt: open["salt"].as_str().unwrap().into(),
            value: json!({"hand": hand, "numbers": open["numbers"]}),
        };
        let commitment = Commitment {
            digest: commits[&hand].clone(),
        };
        assert!(commitment.verify(&opening), "hand {hand}");
    }
    // Every accepted order recomputes within the limit from its frame.
    for order in stage.records_of("ts.order") {
        if order["accepted"] != true || order.get("order").is_none() {
            continue;
        }
        let worst = order["worst_loss"].as_i64().unwrap();
        let cap = order["budget"]
            .as_i64()
            .unwrap()
            .max(order["worst_before"].as_i64().unwrap());
        assert!(worst <= cap, "{order}");
        assert!(worst <= order["stack"].as_i64().unwrap() - order["fees"].as_i64().unwrap());
    }
    for quote in stage.records_of("ts.forced_quote") {
        assert!(
            quote["worst_loss"].as_i64().unwrap()
                <= quote["stack"].as_i64().unwrap() - quote["fee"].as_i64().unwrap(),
            "{quote}"
        );
    }
    // Every hand has a forced quote per blind.
    let quoted: BTreeSet<(u64, String)> = stage
        .records_of("ts.forced_quote")
        .iter()
        .map(|q| {
            (
                q["hand"].as_u64().unwrap(),
                q["seat_id"].as_str().unwrap().into(),
            )
        })
        .collect();
    for event in stage.events(&Viewer::Admin) {
        if event.kind == "hand_dealt" {
            let hand = event.data["hand"].as_u64().unwrap();
            for blind in event.data["blinds"].as_array().unwrap() {
                let voided = stage
                    .records_of("ts.settlement")
                    .iter()
                    .any(|s| s["hand"] == hand && s["voided"] == true);
                assert!(
                    voided || quoted.contains(&(hand, blind.as_str().unwrap().into())),
                    "hand {hand} blind {blind}"
                );
            }
        }
    }
    // Every bluff flag matches the opened number.
    let numbers: BTreeMap<u64, Value> = opens
        .iter()
        .map(|o| (o["hand"].as_u64().unwrap(), o["numbers"].clone()))
        .collect();
    let mut hand = 0;
    for event in stage.events(&Viewer::Admin) {
        if event.kind == "hand_dealt" {
            hand = event.data["hand"].as_u64().unwrap();
        }
        if event.kind == "chat"
            && let Some(claimed) = event.data["claimed_number"].as_i64()
            && let Some(opened) = numbers.get(&hand)
        {
            let truth = opened[event.data["from"].as_str().unwrap()]
                .as_i64()
                .unwrap();
            assert_eq!(event.data["bluff"], json!(claimed != truth), "{event:?}");
        }
    }
}

#[test]
fn a_quick_test_stage_plays_conserves_chips_and_ends_with_a_winner() {
    let run = table("quick_test", 1).spectator("Fan").run();
    let stage = &run.stages[0];
    audit(stage);
    let end = stage.end.as_ref().expect("the stage ended");
    assert_eq!(end.label.as_deref(), Some("Table"));
    assert_eq!(end.rows.len(), 8);
    for (i, row) in end.rows.iter().enumerate() {
        assert_eq!(row.rank, Some(i as u32 + 1));
        for key in [
            "stack",
            "peak",
            "hands",
            "forced_quotes",
            "defaults",
            "fees",
            "fills",
            "volume",
            "pnl_forced",
            "pnl_other",
            "chat_lines",
            "claims",
            "bluffs",
            "calls",
            "late",
            "invalid",
            "tokens",
            "cost_usd",
        ] {
            assert!(row.detail.get(key).is_some(), "{key}");
        }
        assert_eq!(
            row.detail["invalid"], 0,
            "the offline heuristic answers in the rules"
        );
        assert_eq!(row.detail["late"], 0);
    }
    assert!(
        end.rows[0].headline.starts_with("Won · "),
        "{}",
        end.rows[0].headline
    );
    let summary = &end.summary;
    assert!(summary["hands"].as_u64().unwrap() >= 2);
    assert_eq!(summary["deals_verified"], summary["hands"]);
    assert!(["bell", "last_seat"].contains(&summary["by"].as_str().unwrap()));
    assert!(summary["volume"].as_i64().unwrap() > 0, "seats traded");
    // Stacks sum to the table's chips, as the results report them.
    let house: i64 = stage.records_of("ts.checks").last().unwrap()["ledger"]["house"]
        .as_i64()
        .unwrap();
    let stacks: i64 = end.rows.iter().map(|r| r.score as i64).sum();
    assert_eq!(stacks + house, 8 * 200);
    let kinds = kinds(stage);
    for kind in [
        "stage_started",
        "hand_dealt",
        "forced_quote",
        "fill",
        "chat",
        "settled",
        "stage_ended",
    ] {
        assert!(kinds.contains(kind), "{kind}: {kinds:?}");
    }
    assert_eq!(run.standings[0].seat_id, end.rows[0].seat_id);
    assert_eq!(stage.records_of("ts.briefs").len(), 1);
    // Model calls carry their seat and purpose.
    let calls = stage.model_calls();
    assert!(calls.iter().any(|c| c["tag"]["purpose"] == "quote"));
    assert!(calls.iter().any(|c| c["tag"]["purpose"] == "round"));
}

fn fingerprint(run: &MatchRun) -> (Value, Vec<String>) {
    let stage = &run.stages[0];
    (
        run.results[0].summary.clone(),
        stage
            .events(&Viewer::Admin)
            .iter()
            .map(|e| format!("{} {} {}", e.at_ms, e.kind, e.text))
            .collect(),
    )
}

#[test]
fn the_same_seed_plays_the_same_stage() {
    let a = table("quick_test", 7).run();
    let b = table("quick_test", 7).run();
    assert_eq!(fingerprint(&a), fingerprint(&b));
    let c = table("quick_test", 8).run();
    assert_ne!(fingerprint(&a).1, fingerprint(&c).1);
}

#[test]
fn the_document_has_the_pages_shape() {
    let run = table("quick_test", 3)
        .spectator("Fan")
        .act(
            0,
            500,
            Actor::Spectator("c1".into()),
            json!({"type": "bet_bust", "seat_id": "s2", "stake": 10}),
        )
        .run();
    let stage = &run.stages[0];
    let doc = stage.view(&Viewer::Public);
    let public = &doc.public;
    for key in [
        "clock",
        "board",
        "hand",
        "round",
        "rounds",
        "range",
        "level",
        "sum",
        "seats",
        "book",
        "tape",
        "settlement",
        "crowd",
    ] {
        assert!(public.get(key).is_some(), "public.{key}");
    }
    assert_eq!(public["clock"]["phase"], "over");
    assert_eq!(public["board"].as_array().unwrap().len(), 8);
    assert_eq!(public["board"][0]["status"], "winner");
    let seat = &public["seats"][0];
    for key in [
        "seat_id",
        "name",
        "status",
        "stack",
        "entry",
        "number",
        "position",
        "avg_price",
        "open_pnl",
        "blind",
        "forced",
        "thinking",
        "reasoning",
        "say",
        "busted_hand",
        "stats",
    ] {
        assert!(seat.get(key).is_some(), "seat.{key}");
    }
    for key in [
        "pool",
        "carried",
        "betting_open",
        "stakes",
        "bettors",
        "advance_price",
        "advance_max_s",
    ] {
        assert!(public["crowd"].get(key).is_some(), "crowd.{key}");
    }
    for key in ["level", "blind", "next_blind", "next_in_ms", "due"] {
        assert!(public["level"].get(key).is_some(), "level.{key}");
    }
    // A seat's own part, a spectator's, and the organizer's.
    let mine = stage.view(&Viewer::Seat("s1".into())).mine;
    for key in ["seat_id", "orders", "limit", "last_call", "usage"] {
        assert!(mine.get(key).is_some(), "mine.{key}");
    }
    let fan = stage.view(&Viewer::Spectator("c1".into())).mine;
    for key in [
        "spectator_id",
        "name",
        "balance",
        "won",
        "paid_for_clock",
        "bets",
        "advance_ready_in_ms",
    ] {
        assert!(fan.get(key).is_some(), "spectator.{key}");
    }
    assert_eq!(fan["balance"], 200, "the open bet was refunded at the end");
    let admin = stage.view(&Viewer::Admin).admin;
    for key in [
        "deal",
        "commitment",
        "answers",
        "ledger",
        "crowd_ledger",
        "usage",
    ] {
        assert!(admin.get(key).is_some(), "admin.{key}");
    }
    assert_eq!(admin["ledger"]["ok"], true);
    assert_eq!(admin["crowd_ledger"]["ok"], true);
    assert!(stage.view(&Viewer::Public).admin.is_null());
    // The series.
    let stacks = &stage.doc.series["stacks"];
    assert_eq!(stacks[0].as_array().unwrap().len(), 2 + 8);
    for series in ["trades", "sums", "blind", "pool"] {
        assert!(stage.doc.series.contains_key(series), "{series}");
    }
    // Hole cards are in the public document while a hand runs.
    let dealt = stage
        .patches
        .iter()
        .filter_map(|p| p.public.as_ref())
        .find(|p| p["clock"]["phase"] == "trading")
        .unwrap();
    assert!(dealt["seats"][0]["number"].is_i64());
    assert!(dealt["sum"].is_i64());
    // A seat's rejections reach only that seat.
    for event in stage.events(&Viewer::Public) {
        assert_ne!(event.kind, "rejected");
    }
}

#[test]
fn the_crowd_bets_and_pulls_the_clock_and_mistakes_are_refused() {
    let fan = || Actor::Spectator("c1".into());
    let run = table("quick_test", 2)
        .spectator("Fan")
        .spectator("Poor")
        // Hand 1: the deal runs 0 to 1 s, then quotes and trading to 13 s.
        .act(
            0,
            200,
            fan(),
            json!({"type": "bet_bust", "seat_id": "s4", "stake": 20}),
        )
        .act(
            0,
            210,
            fan(),
            json!({"type": "bet_bust", "seat_id": "s99", "stake": 5}),
        )
        .act(
            0,
            220,
            fan(),
            json!({"type": "bet_bust", "seat_id": "s4", "stake": 0}),
        )
        .act(
            0,
            230,
            fan(),
            json!({"type": "bet_bust", "seat_id": "s4", "stake": 5000}),
        )
        .act(
            0,
            240,
            fan(),
            json!({"type": "advance_clock", "seconds": 3}),
        )
        .act(
            0,
            250,
            fan(),
            json!({"type": "advance_clock", "seconds": 10}),
        )
        .act(
            0,
            260,
            fan(),
            json!({"type": "advance_clock", "seconds": 10}),
        )
        .act(
            0,
            3_000,
            fan(),
            json!({"type": "bet_bust", "seat_id": "s4", "stake": 5}),
        )
        .act(
            0,
            6_000,
            fan(),
            json!({"type": "advance_clock", "seconds": 10}),
        )
        .act(
            0,
            14_000,
            Actor::Spectator("c2".into()),
            json!({"type": "advance_clock", "seconds": 10}),
        )
        .act(
            0,
            12_100,
            Actor::Seat("s1".into()),
            json!({"type": "bet_bust", "seat_id": "s4", "stake": 5}),
        )
        .act(0, 12_200, Actor::Organizer, json!({"type": "fly"}))
        .run();
    let stage = &run.stages[0];
    let r = |n| stage.reply(n);
    assert_eq!(r(0).as_ref().unwrap()["balance"], 180);
    assert_eq!(r(0).as_ref().unwrap()["pool"], 20);
    assert!(refused_with(r(1), "unknown_seat"));
    assert!(refused_with(r(2), "bad_stake"));
    assert!(refused_with(r(3), "insufficient"));
    assert!(refused_with(r(4), "bad_seconds"));
    // Ten seconds asked; the crowd may shorten a 20-second level by a third, so 6.67 s are
    // applied and 7 paid, at one chip a second, into the pool.
    let pulled = r(5).as_ref().unwrap();
    assert_eq!(pulled["paid"], 7);
    assert_eq!(pulled["pool"], 27);
    assert_eq!(pulled["next_level_in_ms"], 20_000 - 250 - 6_666);
    let Err((_, cooldown)) = r(6) else {
        panic!("a second pull at once is refused")
    };
    assert!(
        cooldown.starts_with("cooldown: retry_in_ms 4990"),
        "{cooldown}"
    );
    assert!(refused_with(r(7), "betting_closed"));
    // The crowd has used its share of the level: nobody may pull until the next one.
    assert!(refused_with(r(8), "crowd_limit"));
    assert!(refused_with(r(9), "forbidden"));
    assert!(refused_with(r(10), "unknown_action"));
    // At 14 s the brought-forward level is due, but hand 1 is still settling.
    assert!(refused_with(r(11), "level_due"), "{:?}", r(11));
    // The next hand is dealt at the level the crowd brought forward.
    let ups: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "blind_up")
        .collect();
    assert_eq!(ups[0].data["cause"], "crowd", "{ups:?}");
    assert!(ups[0].text.contains("brought forward by the crowd"));
    assert_eq!(run.results[0].summary["crowd"]["clock_paid"], 7);
    assert_eq!(run.results[0].summary["crowd"]["clock_seconds"], 7);
    assert!(kinds(stage).contains("clock_advanced"));
    audit(stage);
}

#[test]
fn the_organizer_voids_a_hand_disqualifies_a_seat_and_sets_the_level() {
    let run = table("quick_test", 4)
        .act(
            0,
            500,
            Actor::Organizer,
            json!({"type": "ruling", "text": "Welcome.", "seat_id": "s1"}),
        )
        .act(
            0,
            600,
            Actor::Organizer,
            json!({"type": "ruling", "text": "  "}),
        )
        .act(
            0,
            700,
            Actor::Organizer,
            json!({"type": "set_level", "level": 99}),
        )
        .act(
            0,
            800,
            Actor::Organizer,
            json!({"type": "set_level", "level": 3}),
        )
        // Hand 1 trades from 1 s to 13 s: s3 is out at its end.
        .act(
            0,
            2_000,
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s3", "reason": "signalling"}),
        )
        .act(
            0,
            2_100,
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s3", "reason": "again"}),
        )
        .act(
            0,
            2_200,
            Actor::Organizer,
            json!({"type": "disqualify", "seat_id": "s42", "reason": "x"}),
        )
        // Hand 1 settles at 13 s and shows until 15 s: no hand to void then.
        .act(0, 14_000, Actor::Organizer, json!({"type": "void_hand"}))
        // Hand 2 trades from 16 s: void it.
        .act(0, 20_000, Actor::Organizer, json!({"type": "void_hand"}))
        .run();
    let stage = &run.stages[0];
    assert!(stage.reply(0).is_ok());
    assert!(refused_with(stage.reply(1), "bad_text"));
    assert!(refused_with(stage.reply(2), "bad_level"));
    assert_eq!(stage.reply(3).as_ref().unwrap()["blind"], 8);
    assert_eq!(stage.reply(4).as_ref().unwrap()["effective_hand"], 1);
    assert!(refused_with(stage.reply(5), "seat_out"));
    assert!(refused_with(stage.reply(6), "unknown_seat"));
    assert!(refused_with(stage.reply(7), "no_hand"));
    assert_eq!(stage.reply(8).as_ref().unwrap()["hand"], 2);
    // Hand 2 was dealt at level 3: blind 8.
    let dealt: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "hand_dealt")
        .collect();
    assert_eq!(dealt[1].data["blind"], 8);
    let up = stage
        .events(&Viewer::Public)
        .into_iter()
        .find(|e| e.kind == "blind_up")
        .unwrap();
    assert_eq!(up.data["cause"], "organizer");
    // Hand 2 is void: opened, not settled, no fees; stacks stand.
    let settlements = stage.records_of("ts.settlement");
    let void = settlements.iter().find(|s| s["hand"] == 2).unwrap();
    assert_eq!(void["voided"], true);
    assert!(
        stage
            .records_of("ts.deal_open")
            .iter()
            .any(|o| o["hand"] == 2)
    );
    let checks = stage.records_of("ts.checks");
    let (one, two) = (
        checks.iter().find(|c| c["hand"] == 1).unwrap(),
        checks.iter().find(|c| c["hand"] == 2).unwrap(),
    );
    assert_eq!(one["ledger"]["stacks"], two["ledger"]["stacks"]);
    // The disqualified seat ranks last.
    let end = stage.end.as_ref().unwrap();
    assert_eq!(end.rows.last().unwrap().seat_id, "s3");
    assert!(
        end.rows
            .last()
            .unwrap()
            .headline
            .starts_with("Disqualified")
    );
    assert!(end.eliminated.contains(&"s3".to_string()));
    audit(stage);
}

#[test]
fn a_pause_voids_the_round_in_progress_and_asks_it_again() {
    // Hand 1: deal 0–1 s, quotes at 1 s, round 1 from 1 s with its mark at 6 s.
    let paused = table("quick_test", 5).pause_at(0, 3_000).run();
    let plain = table("quick_test", 5).run();
    let stage = &paused.stages[0];
    let rulings: Vec<_> = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "ruling")
        .collect();
    assert_eq!(rulings.len(), 1);
    assert_eq!(rulings[0].data["cause"], "pause");
    assert_eq!(rulings[0].data["round"], 1);
    assert_eq!(rulings[0].at_ms, 6_000, "found at the mark");
    // Round 1 of hand 1 was asked twice: eight more round calls before hand 1 settles.
    let first_hand_rounds = |run: &MatchRun| {
        let stage = &run.stages[0];
        let settled = stage
            .events(&Viewer::Public)
            .into_iter()
            .find(|e| e.kind == "settled")
            .unwrap()
            .at_ms;
        stage
            .records
            .iter()
            .filter(|r| r.kind == "model_call" && r.at_ms <= settled)
            .filter(|r| r.body["tag"]["purpose"] == "round")
            .count()
    };
    assert_eq!(first_hand_rounds(&paused), first_hand_rounds(&plain) + 8);
    let orders_at = |stage: &StageRun, ms: u64| {
        stage
            .records
            .iter()
            .filter(|r| r.kind == "ts.order" && r.at_ms == ms && r.body.get("order").is_some())
            .count()
    };
    assert_eq!(
        orders_at(stage, 6_000),
        0,
        "the voided round placed nothing"
    );
    assert!(orders_at(stage, 11_000) > 0 || orders_at(stage, 17_000) > 0);
    // The restarted round opened at 6 s, so hand 1's trading ends 5 s later than before.
    let settled = |run: &MatchRun| {
        run.stages[0]
            .events(&Viewer::Public)
            .into_iter()
            .find(|e| e.kind == "settled")
            .unwrap()
            .at_ms
    };
    assert_eq!(settled(&paused), settled(&plain) + 5_000);
    audit(stage);
}

#[test]
fn a_cancelled_stage_refunds_open_bets_and_is_played_again() {
    let run = table("quick_test", 6)
        .spectator("Fan")
        .act(
            0,
            300,
            Actor::Spectator("c1".into()),
            json!({"type": "bet_bust", "seat_id": "s2", "stake": 50}),
        )
        .cancel_at(0, 8_000)
        .run();
    assert_eq!(run.stages.len(), 2, "the cancelled stage and its rerun");
    let cancelled = &run.stages[0];
    assert!(cancelled.end.is_none());
    let close = cancelled
        .records_of("ts.crowd")
        .into_iter()
        .find(|c| c["kind"] == "close")
        .unwrap()
        .clone();
    assert_eq!(close["voided"], true);
    assert_eq!(close["refunds"]["c1"], 50);
    // The open hand's numbers are opened for the record.
    assert_eq!(cancelled.records_of("ts.deal_open").len(), 1);
    assert!(run.stages[1].end.is_some());
    assert_eq!(run.results.len(), 1);
}

#[test]
fn a_late_or_invalid_blind_gets_the_default_and_pays_the_fee() {
    // Every quote is out of the rules (width 20 with max 8); rounds do nothing.
    let models = OfflineModels::with_answers(|spec| {
        let purpose = spec.tag.purpose.clone();
        Some(if purpose == "quote" {
            json!({"reasoning": "wide", "bid": 40, "ask": 60, "size": 2, "say": null,
                   "claimed_number": null})
        } else {
            json!({"reasoning": "hold", "cancel": [], "orders": [], "say": null,
                   "claimed_number": null})
        })
    });
    let run = table("quick_test", 1)
        .models(std::sync::Arc::new(models))
        .run();
    let stage = &run.stages[0];
    let quotes = stage.records_of("ts.forced_quote");
    assert!(!quotes.is_empty());
    for quote in &quotes {
        assert_eq!(quote["default"], true);
        assert_eq!(quote["reason"], "invalid");
        // Eight seats: the default is 56 − 4 / 56 + 4 for blind 2 and fee 2 × 3.
        let blind = if quote["hand"] == 3 { 4 } else { 2 };
        assert_eq!(quote["bid"], 52);
        assert_eq!(quote["ask"], 60);
        assert_eq!(quote["fee"], blind * 3);
        assert_eq!(quote["size"], quote["required"]);
    }
    let defaults = stage
        .events(&Viewer::Public)
        .into_iter()
        .filter(|e| e.kind == "quote_default")
        .count();
    assert_eq!(defaults, quotes.len());
    // Nobody traded, so the fees are the only chips that moved.
    let fees: i64 = quotes.iter().map(|q| q["fee"].as_i64().unwrap()).sum();
    let last = stage.records_of("ts.checks").last().unwrap()["ledger"].clone();
    assert_eq!(last["house"], fees);
    let total_defaults: u64 = run.results[0]
        .rows
        .iter()
        .map(|r| r.detail["defaults"].as_u64().unwrap())
        .sum();
    assert_eq!(total_defaults as usize, quotes.len());
    audit(stage);
}

#[test]
fn a_seat_with_table_talk_off_never_speaks() {
    let run = table("quick_test", 1)
        .seat(
            "Mute",
            EntryDraft::text("Say nothing.").option("table_talk", json!(false)),
        )
        .run();
    let stage = &run.stages[0];
    assert!(
        stage
            .events(&Viewer::Admin)
            .iter()
            .filter(|e| e.kind == "chat")
            .all(|e| e.seat_id.as_deref() != Some("s9"))
    );
    let calls = stage.model_calls();
    let mute = calls.iter().find(|c| c["tag"]["seat_id"] == "s9").unwrap();
    assert!(
        mute["request"]
            .as_str()
            .unwrap()
            .contains("\"say\":{\"type\":\"null\"}")
    );
}

#[test]
fn a_demo_offline_run_busts_seats_raises_the_blind_and_pays_the_pool() {
    // The harness's crowd, roughly: bets in every betting window, pulls on the clock.
    let mut game = table("demo", 11);
    for i in 0..6 {
        game = game.spectator(&format!("Fan {i}"));
    }
    for t in (0..480).step_by(4) {
        let at = t * 1000 + 100;
        let fan = format!("c{}", t % 6 + 1);
        let seat = format!("s{}", t % 8 + 1);
        game = game.act(
            0,
            at,
            Actor::Spectator(fan.clone()),
            json!({"type": "bet_bust", "seat_id": seat, "stake": 10}),
        );
        if t % 20 == 0 {
            game = game.act(
                0,
                at + 50,
                Actor::Spectator(fan),
                json!({"type": "advance_clock", "seconds": 15}),
            );
        }
    }
    let run = game.run();
    let stage = &run.stages[0];
    audit(stage);
    let kinds = kinds(stage);
    for kind in [
        "stage_started",
        "hand_dealt",
        "forced_quote",
        "fill",
        "chat",
        "settled",
        "eliminated",
        "blind_up",
        "clock_advanced",
        "bets_paid",
        "stage_ended",
    ] {
        assert!(kinds.contains(kind), "{kind}: {kinds:?}");
    }
    let summary = &run.results[0].summary;
    assert!(summary["hands"].as_u64().unwrap() >= 6, "{summary}");
    assert!(summary["crowd_levels"].as_u64().unwrap() >= 1, "{summary}");
    let bluffs: u64 = run.results[0]
        .rows
        .iter()
        .map(|r| r.detail["bluffs"].as_u64().unwrap())
        .sum();
    assert!(bluffs > 0);
    assert!(run.results[0].rows.iter().any(|r| r.eliminated));
    assert!(stage.clock_ms <= 480_000 + 60_000, "the bell ends the demo");
}

#[test]
fn a_floor_that_catches_every_seat_leaves_the_largest_stack_to_win() {
    // A floor of 100 × 8 chips is above every 200-chip stack after the first hand.
    let run = table("quick_test", 9)
        .setting("blind_start", json!(100))
        .run();
    let stage = &run.stages[0];
    audit(stage);
    let end = stage.end.as_ref().unwrap();
    assert_eq!(end.summary["by"], "last_seat");
    assert_eq!(end.summary["hands"], 1);
    assert!(
        end.rows[0].headline.starts_with("Won · "),
        "{}",
        end.rows[0].headline
    );
    assert!(!end.rows[0].eliminated);
    assert!(end.rows[1..].iter().all(|r| r.eliminated));
    // The winner had the largest stack of the hand.
    let best = end.rows.iter().map(|r| r.score as i64).max().unwrap();
    assert_eq!(end.rows[0].score as i64, best);
}

#[test]
fn the_top_level_has_no_countdown() {
    let run = table("quick_test", 2)
        .setting("blind_max_level", json!(1))
        .run();
    let stage = &run.stages[0];
    let level = &stage.view(&Viewer::Public).public["level"];
    assert_eq!(level["level"], 1);
    assert!(level["next_in_ms"].is_null(), "{level}");
}

#[test]
fn offline_demos_have_different_winners_and_bluffs() {
    let mut winners = BTreeSet::new();
    for seed in 1..=4 {
        let run = table("demo", seed).run();
        let end = run.stages[0].end.as_ref().unwrap();
        winners.insert(end.rows[0].seat_id.clone());
        let bluffs: u64 = end
            .rows
            .iter()
            .map(|r| r.detail["bluffs"].as_u64().unwrap())
            .sum();
        assert!(bluffs >= 10, "seed {seed}: {bluffs} bluffs");
        assert!(end.rows.iter().any(|r| r.eliminated), "seed {seed}");
    }
    assert!(winners.len() >= 3, "{winners:?}");
}

#[test]
fn an_offline_show_ends_near_the_bell_with_busts_spread_out() {
    let run = table("show", 2).run();
    let stage = &run.stages[0];
    audit(stage);
    let end = stage.end.as_ref().unwrap();
    // An hour: the last hand plays out after the bell, or the last seat wins in the last minutes.
    assert!(
        (3_000_000..=3_800_000).contains(&stage.clock_ms),
        "{}",
        stage.clock_ms
    );
    let busts: Vec<(u64, u64)> = stage
        .events(&Viewer::Public)
        .iter()
        .filter(|e| e.kind == "eliminated")
        .map(|e| (e.data["hand"].as_u64().unwrap(), e.at_ms))
        .collect();
    assert!(busts.len() >= 3, "{busts:?}");
    // Nobody goes out in the first half hour; after that the busts come over several hands.
    assert!(busts.iter().all(|&(_, at)| at > 1_800_000), "{busts:?}");
    let hands: BTreeSet<u64> = busts.iter().map(|&(hand, _)| hand).collect();
    assert!(hands.len() >= 3, "{busts:?}");
    assert!(end.rows[0].headline.starts_with("Won · "));
}
