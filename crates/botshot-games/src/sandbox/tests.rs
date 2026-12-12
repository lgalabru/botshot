//! Coin Toss on the kit's test host: a whole match with no server, in milliseconds.

use botshot_kit::testing::TestMatch;
use botshot_kit::{Actor, CheckStatus, EntryDraft, ErrorCode, FileData, Viewer};
use serde_json::json;

use super::CoinToss;

fn entry(brief: &str) -> EntryDraft {
    EntryDraft::text(brief).option("style", json!("bold"))
}

fn three_seats() -> TestMatch {
    TestMatch::new(CoinToss)
        .preset("quick_test")
        .seed(42)
        .seat(
            "Kestrel",
            entry("Call heads.").with_file(FileData::from_bytes("notes", "n.txt", "be brave")),
        )
        .seat("Osprey", entry("Call tails."))
        .house("House", "cautious")
        .spectator("Fan")
}

#[test]
fn a_whole_match_runs_two_stages_and_carries_stacks_over() {
    let run = three_seats().run();
    assert_eq!(run.stages.len(), 2);
    assert_eq!(run.results.len(), 2);
    // One seat is out after stage 1 and plays no more.
    let out: Vec<_> = run.seats.iter().filter(|seat| seat.eliminated).collect();
    assert_eq!(out.len(), 1);
    assert!(
        run.results[1]
            .rows
            .iter()
            .all(|row| row.seat_id != out[0].id)
    );
    // Stage 2 starts from stage 1's stacks.
    for row in &run.results[1].rows {
        let after_one = run.results[0]
            .rows
            .iter()
            .find(|r| r.seat_id == row.seat_id)
            .unwrap();
        assert_eq!(row.detail["start"].as_f64(), Some(after_one.score));
    }
    assert_eq!(run.standings.len(), 3);
    assert!(run.standings.last().unwrap().eliminated);
    // One model call per player seat per round, recorded by the host.
    let calls = run.stages[0].model_calls();
    assert_eq!(calls.len(), 2 * 3);
    assert!(calls.iter().all(|call| call["status"] == "ok"));
    let kinds: Vec<String> = run.stages[0]
        .events(&Viewer::Public)
        .into_iter()
        .map(|e| e.kind)
        .collect();
    for kind in ["stage_started", "toss", "eliminated", "stage_ended"] {
        assert!(
            kinds.iter().any(|k| k == kind),
            "{kind} missing from {kinds:?}"
        );
    }
    assert!(run.stages[0].records_of("ledgers")[0]["stacks_ok"] == true);
    // The last stage ends with the winner, the first shows its eliminated seat `out`.
    let last = run.stages[1].events(&Viewer::Public);
    let winner = last.iter().find(|e| e.kind == "winner").unwrap();
    assert_eq!(
        winner.seat_id.as_deref(),
        Some(run.standings[0].seat_id.as_str())
    );
    let board = run.stages[0].view(&Viewer::Public).public["board"].clone();
    assert!(
        board
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["seat_id"] == json!(out[0].id) && row["status"] == "out")
    );
}

#[test]
fn the_same_seed_plays_the_same_match() {
    let coins = |run: &botshot_kit::testing::MatchRun| {
        run.stages[0].view(&Viewer::Public).series["coin"].clone()
    };
    assert_eq!(coins(&three_seats().run()), coins(&three_seats().run()));
}

#[test]
fn each_viewer_sees_only_its_part() {
    let run = three_seats().run();
    let stage = &run.stages[0];
    let public = stage.view(&Viewer::Public);
    assert_eq!(public.public["clock"]["phase"], "over");
    assert!(public.public["board"].as_array().unwrap().len() == 3);
    assert!(public.mine.is_null() && public.admin.is_null());
    let seat = stage.view(&Viewer::Seat("s1".into()));
    assert!(seat.mine["stack"].is_i64());
    let fan = stage.view(&Viewer::Spectator("c1".into()));
    assert_eq!(fan.mine["chips"], 100);
    let admin = stage.view(&Viewer::Admin);
    assert!(admin.admin["crowd"].is_object());
}

#[test]
fn actions_are_answered_and_refused_by_who_sent_them() {
    let run = three_seats()
        .act(
            0,
            50,
            Actor::Seat("s1".into()),
            json!({"type": "chat", "text": "good luck"}),
        )
        .act(
            0,
            60,
            Actor::Seat("s1".into()),
            json!({"type": "chat", "text": "again"}),
        )
        .act(
            0,
            70,
            Actor::Spectator("c1".into()),
            json!({"type": "back", "seat_id": "s2", "chips": 30}),
        )
        .act(
            0,
            80,
            Actor::Spectator("c1".into()),
            json!({"type": "back", "seat_id": "s2", "chips": 30}),
        )
        .act(
            0,
            90,
            Actor::Seat("s2".into()),
            json!({"type": "back", "seat_id": "s2", "chips": 1}),
        )
        .act(
            0,
            95,
            Actor::Organizer,
            json!({"type": "ruling", "text": "Play on"}),
        )
        .act(0, 99, Actor::Organizer, json!({"type": "dance"}))
        .join_at(0, 500, "Late fan")
        .run();
    let stage = &run.stages[0];
    assert!(stage.reply(0).is_ok());
    assert_eq!(
        stage.reply(1).as_ref().unwrap_err().0,
        ErrorCode::Conflict,
        "one line a second"
    );
    assert_eq!(stage.reply(2).as_ref().unwrap()["chips"], 70);
    assert_eq!(
        stage.reply(3).as_ref().unwrap_err().0,
        ErrorCode::Conflict,
        "once a round"
    );
    assert_eq!(stage.reply(4).as_ref().unwrap_err().0, ErrorCode::Forbidden);
    assert!(stage.reply(5).is_ok());
    assert_eq!(
        stage.reply(6).as_ref().unwrap_err().0,
        ErrorCode::BadRequest
    );
    let events = stage.events(&Viewer::Public);
    let chat = events.iter().find(|event| event.kind == "chat").unwrap();
    assert_eq!(chat.data, json!({"from": "Kestrel", "text": "good luck"}));
    assert!(events.iter().any(|event| event.kind == "ruling"));
    // The late spectator was given chips, and the crowd's chips carry into stage 2.
    assert_eq!(
        stage.view(&Viewer::Spectator("c2".into())).mine["chips"],
        100
    );
    let fan_after_one = stage.view(&Viewer::Spectator("c1".into())).mine["chips"].clone();
    assert_eq!(
        run.stages[1].view(&Viewer::Spectator("c1".into())).mine["chips"],
        fan_after_one
    );
}

#[test]
fn a_cancelled_stage_is_run_again() {
    let run = three_seats().cancel_at(0, 500).run();
    assert_eq!(run.stages.len(), 3);
    assert!(run.stages[0].end.is_none());
    assert_eq!(run.results.len(), 2);
}

#[test]
fn entries_are_checked() {
    let checks = TestMatch::new(CoinToss)
        .preset("quick_test")
        .seat("Blank", EntryDraft::text("  "))
        .seat(
            "Bad notes",
            entry("x").with_file(FileData::from_bytes("notes", "n.bin", vec![0xff, 0xfe])),
        )
        .seat("Good", entry("Call heads."))
        .house("Nobody", "oracle")
        .checks();
    let status: Vec<CheckStatus> = checks.iter().map(|(_, check)| check.status).collect();
    assert_eq!(
        status,
        [
            CheckStatus::Failed,
            CheckStatus::Failed,
            CheckStatus::Passed,
            CheckStatus::Failed
        ]
    );
    assert!(checks[2].1.summary.contains("bold"));
}

#[test]
fn settings_that_cannot_work_are_refused() {
    let game = TestMatch::new(CoinToss)
        .setting("round_ms", json!(500))
        .setting("model_deadline_ms", json!(900));
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| game.settings()));
    assert!(refused.is_err());
}

#[test]
fn the_round_shows_calls_only_once_the_coin_lands() {
    // quick_test: 1000 ms rounds, the last 250 ms of each is the toss.
    let run = three_seats()
        .act(
            0,
            900,
            Actor::Spectator("c1".into()),
            json!({"type": "back", "seat_id": "s2", "chips": 5}),
        )
        .run();
    let stage = &run.stages[0];
    assert_eq!(
        stage.reply(0).as_ref().unwrap_err().0,
        ErrorCode::Conflict,
        "backing is closed while the coin is tossed"
    );
    let public = stage.view(&Viewer::Public).public;
    let round = &public["round"];
    assert_eq!(
        (round["n"].as_u64(), round["of"].as_u64()),
        (Some(3), Some(3))
    );
    assert_eq!(round["history"].as_array().unwrap().len(), 3);
    assert_eq!(round["calls"].as_array().unwrap().len(), 3);
    assert!(
        round["calls"]
            .as_array()
            .unwrap()
            .iter()
            .all(|call| call["side"].is_string())
    );
    assert_eq!(public["crowd"]["members"], 1);
    assert_eq!(public["stage"]["of"], 2);
    assert!(
        stage
            .view(&Viewer::Public)
            .series
            .keys()
            .any(|key| key.starts_with("stack."))
    );
}
