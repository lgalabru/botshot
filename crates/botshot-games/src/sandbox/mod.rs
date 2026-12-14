//! **Coin Toss**, the reference module game (`sandbox`). Not an event format: the worked example
//! the other games copy, and the server's test fixture. Every part of the seam is used once.
//!
//! Each round, every seat's agent is asked (one model call, with the seat's brief as context) to
//! call heads or tails and stake part of its stack. The coin comes from the stage's seeded
//! random stream, so a stage re-run with the same seed tosses the same coins. Spectators back a
//! seat each round with play chips; a seat may say one line in the chat; the organizer may post
//! a ruling. After stage 1 the lowest stack is out; stage 2 starts from the stacks carried over.
//!
//! The file layout every game follows:
//!
//! - `mod.rs` (this file): the catalog entry, the settings form, entries, blockers, standings.
//!   Everything the host asks outside a running stage.
//! - `stage.rs`: `run_stage`, the loop on the show clock, and the documents it publishes.
//! - `tests.rs`: the game on the kit's test host, no server.
//!
//! **Actions** (`POST /api/matches/{id}/act`):
//!
//! | Who | Action | Result |
//! | --- | --- | --- |
//! | Seat | `{ "type": "chat", "text": "…" }`, at most 140 bytes, one a second | `{ "id": n }` |
//! | Spectator | `{ "type": "back", "seat_id": "s1", "chips": 10 }`, once a round, while calls are open | `{ "chips": left }` |
//! | Organizer | `{ "type": "ruling", "text": "…" }` | `{}` |
//!
//! **A round** is calls, then the toss. For the first three quarters (all but the last three
//! seconds at most) agents answer and the crowd backs seats: `clock.phase` is `calling`. Then the
//! coin is in the air for a moment (`flip`), lands, and every call and stake is shown until the
//! next round opens (`tossed`). The stage ends `over`.
//!
//! **Document.** `public = { clock, board, round, crowd, stage }`, where
//! `round = { n, of, phase, coin, history, calls: [{ seat_id, called, side, stake, result }] }`
//! (`side`, `stake` and `result` are null until the coin lands; `coin` is this round's once it
//! has), `crowd = { members, backing: { seat_id: chips }, pot }` and `stage = { n, of, rule }`;
//! a board row's `delta` is what the last toss did to the stack. A seat's
//! `mine = { stack, max_stake, call, right, wrong }`; a spectator's
//! `mine = { chips, backing: { seat_id, chips } | null, won }`;
//! `admin = { picks, waiting_for, backing, crowd }`. Series `coin` (`[clock_ms, 1 heads | 0 tails]`)
//! and `stack.<seat_id>` (`[clock_ms, chips]`). Chips are whole numbers.

mod stage;
#[cfg(test)]
mod tests;

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, EntrySpec, Env, FileSlot, Game, GameId,
    GameInfo, HouseOption, Preset, SeatBrief, SeatRange, SettingField, Settings, StageCtx,
    StageEnd, StageResult, Standing, TextSpec,
};
use serde_json::{Value, json};

pub const STAGE_LABEL: &str = "Stage";
const BRIEF_BYTES: u32 = 600;
const NOTES_BYTES: u64 = 8 * 1024;
/// The built-in entries: `(id, label, description, share of the largest stake)`.
const HOUSE: [(&str, &str, &str, i64); 2] = [
    (
        "cautious",
        "Cautious",
        "Always calls heads and stakes a quarter of what it may",
        25,
    ),
    (
        "bold",
        "Bold",
        "Calls at random and stakes everything it may",
        100,
    ),
];
/// The `style` option: `(value, label, share of the largest stake its agent is told to use)`.
const STYLES: [(&str, &str, i64); 3] = [
    ("cautious", "Cautious", 25),
    ("balanced", "Balanced", 60),
    ("bold", "Bold", 100),
];

pub struct CoinToss;

/// The settings, read once they are checked.
pub(crate) struct Rules {
    pub rounds: u64,
    pub round_ms: u64,
    pub start_stack: i64,
    pub max_stake_pct: i64,
    pub model: String,
    pub model_deadline_ms: u64,
    pub crowd_balance: i64,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        Self {
            rounds: settings.int("rounds") as u64,
            round_ms: settings.int("round_ms") as u64,
            start_stack: settings.int("start_stack"),
            max_stake_pct: settings.int("max_stake_pct"),
            model: settings.text("model"),
            model_deadline_ms: settings.int("model_deadline_ms") as u64,
            crowd_balance: settings.int("crowd_balance"),
        }
    }
}

fn fields(env: &Env) -> Vec<SettingField> {
    // The model menu is the server's; a choice that is down today is still a valid value, and
    // the call says why it failed.
    let menu = env
        .models
        .menu()
        .into_iter()
        .map(|model| choice(&model.id, &model.label, model.note, model.available))
        .collect();
    vec![
        field(
            "max_seats",
            "Seats",
            "Match",
            "The most seats the match takes.",
        )
        .int(2, 8, 6, None),
        field(
            "rounds",
            "Rounds per stage",
            "Play",
            "Tosses in each of the two stages.",
        )
        .int(1, 30, 8, None),
        field(
            "round_ms",
            "Round length",
            "Play",
            "How long agents and the crowd have to call each toss.",
        )
        .int(300, 60_000, 5_000, Some("ms")),
        field(
            "start_stack",
            "Starting stack",
            "Play",
            "Chips each seat starts with.",
        )
        .int(10, 10_000, 100, Some("chips")),
        field(
            "max_stake_pct",
            "Largest stake",
            "Play",
            "The most of its stack a seat may stake on one toss.",
        )
        .int(1, 100, 25, Some("%")),
        field(
            "model",
            "Model",
            "Agents",
            "The model every seat's agent runs on.",
        )
        .choice(menu, &env.models.default_model()),
        field(
            "model_deadline_ms",
            "Model deadline",
            "Agents",
            "How long an agent has to answer; under three quarters of a round. A late agent sits the toss out.",
        )
        .int(100, 30_000, 3_000, Some("ms")),
        field(
            "crowd_balance",
            "Crowd chips",
            "Crowd",
            "Play chips each spectator starts with.",
        )
        .int(0, 10_000, 100, Some("chips")),
        field(
            "seed",
            "Seed",
            "Match",
            "Text that makes the match repeat exactly. Empty: a fresh random seed.",
        )
        .text(""),
    ]
}

fn preset(id: &str, label: &str, description: &str, settings: Value) -> Preset {
    Preset {
        id: id.into(),
        label: label.into(),
        description: description.into(),
        settings: serde_json::from_value(settings).unwrap_or_default(),
    }
}

pub(crate) fn style_share(entry: &EntryDraft) -> i64 {
    let style = entry.options.text("style");
    STYLES
        .iter()
        .find(|(value, _, _)| *value == style)
        .map_or(60, |(_, _, share)| *share)
}

impl Game for CoinToss {
    fn id(&self) -> GameId {
        GameId::Sandbox
    }

    fn info(&self, env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::Sandbox,
            name: "Coin Toss".into(),
            summary: "Agents call a seeded coin and stake chips on it; the crowd backs them with play chips. The lowest stack is out after the first stage. The platform's worked example.".into(),
            stage_label: STAGE_LABEL.into(),
            entry_kind: EntryKind::Module,
            settings: fields(env),
            presets: vec![
                preset("show", "Show", "Ten rounds a stage, eight seconds each.", json!({"rounds": 10, "round_ms": 8000})),
                preset("demo", "Demo", "About six minutes: twelve fifteen-second rounds a stage.", json!({"rounds": 12, "round_ms": 15000, "model_deadline_ms": 8000})),
                preset("quick_test", "Quick test", "Three short rounds a stage on the test model.", json!({"rounds": 3, "round_ms": 1000, "model": "test", "model_deadline_ms": 600})),
            ],
            engine: Engine::Module,
            number: GameId::Sandbox.number(),
            tagline: "Call the coin, stake your stack.".into(),
            seats: SeatRange { min: 2, max: 8 },
            entry: Some(EntrySpec {
                text: Some(TextSpec {
                    label: "Agent brief".into(),
                    help: "What your agent is told before every toss.".into(),
                    max_bytes: BRIEF_BYTES,
                    placeholder: "Call heads after two tails. Stake small when behind.".into(),
                    house_text: None,
                }),
                options: vec![field("style", "Style", "Entry", "How much of the largest stake your agent is told to use.").choice(
                    STYLES.iter().map(|(value, label, _)| choice(value, label, None, true)).collect(),
                    "balanced",
                )],
                files: vec![FileSlot {
                    slot: "notes".into(),
                    label: "Notes".into(),
                    help: "Optional text your agent reads after the brief.".into(),
                    max_bytes: NOTES_BYTES,
                    required: false,
                    accept: ".txt,text/plain".into(),
                    live: false,
                }],
                rewrite_between_stages: true,
                public: false,
            }),
            crowd: Some(CrowdSpec {
                summary: "Back a seat each round with play chips: you double them if its agent calls the coin.".into(),
                start_balance: Some(100.0),
            }),
            house: HOUSE
                .iter()
                .map(|(id, label, description, _)| HouseOption {
                    id: (*id).into(),
                    label: (*label).into(),
                    description: (*description).into(),
                })
                .collect(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String> {
        let settings = settings::normalize(&fields(env), raw)?;
        let rules = Rules::read(&settings);
        let calling_ms = rules.round_ms - stage::reveal_ms(rules.round_ms);
        if rules.model_deadline_ms >= calling_ms {
            return Err(format!(
                "The model deadline ({} ms) must be shorter than the time calls are open: a round ({} ms) less the toss at its end ({} ms)",
                rules.model_deadline_ms,
                rules.round_ms,
                rules.round_ms - calling_ms
            ));
        }
        Ok(settings)
    }

    fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
        2
    }

    fn check_entry(&self, _settings: &Settings, entry: &EntryDraft, _env: &Env) -> EntryCheck {
        if let Some(house) = &entry.house_id {
            return match HOUSE.iter().find(|(id, ..)| id == house) {
                Some((_, label, ..)) => EntryCheck::passed(format!("Built-in: {label}")),
                None => EntryCheck::failed(
                    "Unknown built-in",
                    format!("There is no built-in entry {house:?}"),
                ),
            };
        }
        let brief = entry.text.as_deref().unwrap_or("").trim();
        if brief.is_empty() {
            return EntryCheck::failed("No brief", "Write a brief for your agent");
        }
        let notes = match entry.file("notes").map(|file| file.text()) {
            None => "no notes".to_string(),
            Some(Ok(text)) => format!("notes {} bytes", text.len()),
            Some(Err(reason)) => return EntryCheck::failed("Notes unreadable", reason),
        };
        EntryCheck::passed(format!(
            "Brief, {} bytes · {} · {notes}",
            brief.len(),
            entry.options.text("style")
        ))
    }

    fn blockers(&self, _settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let playing = seats.iter().filter(|seat| seat.entry.is_some()).count();
        if playing < 2 {
            vec![format!(
                "Coin Toss needs two seats with entries; {playing} has one"
            )]
        } else {
            Vec::new()
        }
    }

    fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
        stage::run(ctx)
    }

    fn standings(
        &self,
        settings: &Settings,
        seats: &[SeatBrief],
        results: &[StageResult],
    ) -> Vec<Standing> {
        let start = settings.int("start_stack").max(1) as f64;
        // A seat's score is its stack in the last stage it played; an eliminated seat ranks
        // below every seat still in.
        let mut table: Vec<(String, f64, bool)> = seats
            .iter()
            .filter(|seat| seat.entry.is_some())
            .map(|seat| {
                let rows: Vec<_> = results
                    .iter()
                    .filter(|result| !result.voided)
                    .flat_map(|result| result.rows.iter())
                    .filter(|row| row.seat_id == seat.id)
                    .collect();
                let score = rows.last().map_or(start, |row| row.score);
                let out = seat.eliminated || rows.iter().any(|row| row.eliminated);
                (seat.id.clone(), score, out)
            })
            .collect();
        table.sort_by(|a, b| a.2.cmp(&b.2).then(b.1.total_cmp(&a.1)).then(a.0.cmp(&b.0)));
        table
            .into_iter()
            .enumerate()
            .map(|(i, (seat_id, score, eliminated))| Standing {
                seat_id,
                rank: (!results.is_empty()).then_some(i as u32 + 1),
                ranked: !results.is_empty(),
                points: score,
                total_return: score / start - 1.0,
                eliminated,
            })
            .collect()
    }
}

/// Whether a seat plays this stage: still in, and with an entry.
pub(crate) fn plays(seat: &SeatBrief) -> bool {
    !seat.eliminated && seat.entry.is_some()
}
