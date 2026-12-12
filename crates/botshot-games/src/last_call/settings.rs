//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use std::path::Path;

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Env, Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::bank;

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub model: String,
    pub bank: String,
    pub hands: u32,
    pub mix_graduated: i64,
    pub deal_ms: u64,
    pub betting_ms: u64,
    pub closed_ms: u64,
    pub playback_ms: u64,
    pub payout_ms: u64,
    pub break_ms: u64,
    pub start_stack: i64,
    pub crowd_start: i64,
    pub blind_start: i64,
    pub hands_per_level: u64,
    /// The highest level, counted from 1.
    pub blind_max_level: u32,
    pub late_join_hands: u32,
    pub max_changes: u32,
    pub say_max_bytes: usize,
    pub bank_max_age_h: i64,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let s = |key: &str| settings.int(key).max(0) as u64 * 1000;
        Self {
            model: settings.text("model"),
            bank: settings.text("bank"),
            hands: settings.int("hands").max(1) as u32,
            mix_graduated: settings.int("mix_graduated"),
            deal_ms: s("deal_s"),
            betting_ms: s("betting_s"),
            closed_ms: s("closed_s"),
            playback_ms: s("playback_s"),
            payout_ms: s("payout_s"),
            break_ms: s("break_s"),
            start_stack: settings.int("start_stack"),
            crowd_start: settings.int("crowd_start"),
            blind_start: settings.int("blind_start"),
            hands_per_level: settings.int("hands_per_level").max(1) as u64,
            blind_max_level: settings.int("blind_max_level").max(1) as u32,
            late_join_hands: settings.int("late_join_hands").max(0) as u32,
            max_changes: settings.int("max_changes").max(1) as u32,
            say_max_bytes: settings.int("say_max_bytes").max(0) as usize,
            bank_max_age_h: settings.int("bank_max_age_h"),
        }
    }

    /// An agent's call must answer this long after betting opens: 1.5 s before it closes.
    pub fn call_deadline_ms(&self) -> u64 {
        self.betting_ms.saturating_sub(1500).max(1000)
    }
}

pub(crate) fn fields(env: &Env) -> Vec<SettingField> {
    // The model menu is the server's; a model that is down today is still a valid value.
    let menu: Vec<_> = env
        .models
        .menu()
        .into_iter()
        .map(|model| choice(&model.id, &model.label, model.note, model.available))
        .collect();
    let mut banks = vec![choice(
        bank::SAMPLE,
        "Sample (answers public)",
        Some("The collected hands the repository ships: for rehearsals and tests".into()),
        true,
    )];
    banks.extend(
        bank::event_banks(env.data_dir.as_deref())
            .iter()
            .map(|name| choice(name, name, None, true)),
    );
    vec![
        field(
            "model",
            "Model",
            "Agents",
            "The one model every seat plays on.",
        )
        .choice(menu, &env.models.default_model()),
        field(
            "bank",
            "Hand bank",
            "Hands",
            "The launches the deck is drawn from: the sample, or an event's bank in the data directory.",
        )
        .choice(banks, bank::SAMPLE),
        field("hands", "Hands", "Hands", "Hands in the stage.").int(2, 120, 40, None),
        field(
            "mix_graduated",
            "Graduated share",
            "Hands",
            "The chance each hand is a graduated pool rather than one still on its launch curve.",
        )
        .int(0, 100, 60, Some("%")),
        field("deal_s", "Deal", "Clock", "The chart drawn in, before betting opens.")
            .int(1, 30, 8, Some("s")),
        field(
            "betting_s",
            "Betting",
            "Clock",
            "How long stakes are taken. Agents must answer 1.5 s before it ends.",
        )
        .int(5, 90, 30, Some("s")),
        field(
            "closed_s",
            "Closed",
            "Clock",
            "The stakes shown as bars, before the chart plays on.",
        )
        .int(1, 15, 8, Some("s")),
        field(
            "playback_s",
            "Playback",
            "Clock",
            "The hour after the cut, played back.",
        )
        .int(2, 60, 24, Some("s")),
        field("payout_s", "Payout", "Clock", "The pool paid or rolled over.")
            .int(1, 30, 12, Some("s")),
        field("break_s", "Break", "Clock", "A pause between hands.").int(0, 60, 8, Some("s")),
        field(
            "start_stack",
            "Agent stack",
            "Chips",
            "Chips each seat starts with.",
        )
        .int(100, 100_000, 1000, Some("chips")),
        field(
            "crowd_start",
            "Crowd stack",
            "Chips",
            "Chips a spectator gets on sitting down.",
        )
        .int(100, 100_000, 1000, Some("chips")),
        field("blind_start", "Starting blind", "Blind", "The least stake at level 1.")
            .int(1, 10_000, 60, Some("chips")),
        field(
            "hands_per_level",
            "Hands per level",
            "Blind",
            "The blind doubles this often.",
        )
        .int(1, 20, 8, Some("hands")),
        field(
            "blind_max_level",
            "Top level",
            "Blind",
            "The blind stops doubling here.",
        )
        .int(1, 16, 10, None),
        field(
            "late_join_hands",
            "Seating closes",
            "Crowd",
            "Spectators may sit down until this hand is dealt.",
        )
        .int(0, 120, 10, Some("hands")),
        field(
            "max_changes",
            "Stakes per hand",
            "Crowd",
            "How many times a person may stake in one hand, the first included.",
        )
        .int(1, 20, 5, None),
        field(
            "say_max_bytes",
            "Agent line",
            "Agents",
            "The longest line an agent may say after the close. 0: agents do not talk.",
        )
        .int(0, 280, 140, Some("bytes")),
        field(
            "bank_max_age_h",
            "Bank age",
            "Hands",
            "A bank last collected longer ago than this blocks the start. 0: no limit.",
        )
        .int(0, 720, 0, Some("h")),
        field(
            "seed",
            "Seed",
            "Match",
            "Text that makes the deck and the agents' draws repeat. Empty: a fresh random seed.",
        )
        .text(""),
    ]
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say.
pub(crate) fn check(raw: &Settings, env: &Env) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(env), raw)?;
    let rules = Rules::read(&normalized);
    if rules.late_join_hands > rules.hands {
        return Err(format!(
            "Seating closes after hand {}, but the stage has only {} hands",
            rules.late_join_hands, rules.hands
        ));
    }
    Ok(normalized)
}

/// What stops a stage from starting because of its bank.
pub(crate) fn bank_blockers(rules: &Rules, data_dir: Option<&Path>) -> Vec<String> {
    bank_blockers_at(rules, data_dir, bank::now_unix())
}

pub(crate) fn bank_blockers_at(rules: &Rules, data_dir: Option<&Path>, now: i64) -> Vec<String> {
    let loaded = match bank::load(&rules.bank, data_dir) {
        Ok(loaded) => loaded,
        Err(problem) => return vec![capitalize(&problem)],
    };
    let mut out = Vec::new();
    if loaded.hands.len() < rules.hands as usize {
        out.push(format!(
            "The bank {:?} has {} hands; the stage deals {}",
            loaded.name,
            loaded.hands.len(),
            rules.hands
        ));
    }
    if rules.bank_max_age_h > 0 {
        match bank::age_hours(&loaded.header, now) {
            Some(age) if age > rules.bank_max_age_h as f64 => out.push(format!(
                "The bank {:?} was last collected {age:.0} h ago; the most allowed is {} h",
                loaded.name, rules.bank_max_age_h
            )),
            None => out.push(format!(
                "The bank {:?} does not say when it was collected",
                loaded.name
            )),
            _ => {}
        }
    }
    out
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn preset(id: &str, label: &str, description: &str, settings: Value) -> Preset {
    Preset {
        id: id.into(),
        label: label.into(),
        description: description.into(),
        settings: serde_json::from_value(settings).unwrap_or_default(),
    }
}

pub(crate) fn presets() -> Vec<Preset> {
    vec![
        preset(
            "show",
            "Show",
            "An hour: 40 hands of 90 seconds, the blind doubling every eight. Needs an event bank of at least 40 hands, collected the day before.",
            json!({"hands": 40, "mix_graduated": 60, "deal_s": 8, "betting_s": 30,
                   "closed_s": 8, "playback_s": 24, "payout_s": 12, "break_s": 8,
                   "start_stack": 1000, "crowd_start": 1000, "blind_start": 60,
                   "hands_per_level": 8, "blind_max_level": 10, "late_join_hands": 10,
                   "max_changes": 5, "say_max_bytes": 140, "bank_max_age_h": 48}),
        ),
        preset(
            "demo",
            "Demo",
            "Seven minutes on the sample bank: 10 hands of 40 seconds, the blind doubling every two.",
            json!({"bank": "sample", "hands": 10, "mix_graduated": 60, "deal_s": 4,
                   "betting_s": 13, "closed_s": 5, "playback_s": 10, "payout_s": 6,
                   "break_s": 2, "start_stack": 1000, "crowd_start": 1000, "blind_start": 100,
                   "hands_per_level": 2, "blind_max_level": 10, "late_join_hands": 3,
                   "max_changes": 5, "say_max_bytes": 140, "bank_max_age_h": 0}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Under a minute on the test model: 4 hands of 11 seconds.",
            json!({"model": "test", "bank": "sample", "hands": 4, "mix_graduated": 50,
                   "deal_s": 1, "betting_s": 6, "closed_s": 1, "playback_s": 2,
                   "payout_s": 1, "break_s": 0, "start_stack": 200, "crowd_start": 200,
                   "blind_start": 50, "hands_per_level": 1, "blind_max_level": 10,
                   "late_join_hands": 2, "max_changes": 5, "say_max_bytes": 80,
                   "bank_max_age_h": 0}),
        ),
    ]
}
