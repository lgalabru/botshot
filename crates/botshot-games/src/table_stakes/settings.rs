//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Env, Preset, SettingField, Settings};
use serde_json::{Value, json};

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub model: String,
    pub start_stack: i64,
    pub bell_ms: u64,
    pub trading_ms: u64,
    pub round_ms: u64,
    pub answer_ms: u64,
    pub settle_ms: u64,
    pub deal_ms: u64,
    pub break_ms: u64,
    pub blind_start: i64,
    pub blind_level_ms: u64,
    pub blind_max_level: u32,
    pub max_width: i64,
    pub late_fee: i64,
    pub max_open_orders: usize,
    pub chat_max_bytes: usize,
    pub crowd_start: i64,
    pub advance_price: i64,
    pub advance_max_s: i64,
    pub advance_cooldown_ms: u64,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let s = |key: &str| settings.int(key).max(0) as u64 * 1000;
        Self {
            model: settings.text("model"),
            start_stack: settings.int("start_stack"),
            bell_ms: s("bell_s"),
            trading_ms: s("trading_s"),
            round_ms: s("round_s"),
            answer_ms: settings.int("answer_ms").max(0) as u64,
            settle_ms: s("settle_s"),
            deal_ms: s("deal_s"),
            break_ms: s("break_s"),
            blind_start: settings.int("blind_start"),
            blind_level_ms: s("blind_level_s"),
            blind_max_level: settings.int("blind_max_level").max(1) as u32,
            max_width: settings.int("max_width"),
            late_fee: settings.int("late_fee"),
            max_open_orders: settings.int("max_open_orders").max(1) as usize,
            chat_max_bytes: settings.int("chat_max_bytes").max(1) as usize,
            crowd_start: settings.int("crowd_start"),
            advance_price: settings.int("advance_price"),
            advance_max_s: settings.int("advance_max_s"),
            advance_cooldown_ms: s("advance_cooldown_s"),
        }
    }

    /// Decision rounds in a hand.
    pub fn rounds(&self) -> u32 {
        (self.trading_ms / self.round_ms.max(1)).max(1) as u32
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
    vec![
        field(
            "model",
            "Model",
            "Agents",
            "The one model every seat plays on.",
        )
        .choice(menu, &env.models.default_model()),
        field(
            "start_stack",
            "Starting stack",
            "Chips",
            "Play chips each seat sits down with.",
        )
        .int(100, 100_000, 1000, Some("chips")),
        field(
            "bell_s",
            "Bell",
            "Clock",
            "No hand is dealt after this much show time; the hand in progress plays out.",
        )
        .int(30, 14_400, 3600, Some("s")),
        field(
            "trading_s",
            "Trading",
            "Clock",
            "How long each hand trades. A whole number of decision rounds.",
        )
        .int(10, 300, 90, Some("s")),
        field(
            "round_s",
            "Decision round",
            "Clock",
            "Every seat is asked once per round.",
        )
        .int(5, 30, 9, Some("s")),
        field(
            "answer_ms",
            "Answer deadline",
            "Clock",
            "Answers that arrive later in a round do nothing; a blind's late quote gets the default.",
        )
        .int(2000, 20_000, 7000, Some("ms")),
        field(
            "settle_s",
            "Settlement",
            "Clock",
            "How long the opened numbers and the settlement stay on screen.",
        )
        .int(2, 30, 8, Some("s")),
        field(
            "deal_s",
            "Deal",
            "Clock",
            "How long the new numbers are on screen before the blinds are asked to quote.",
        )
        .int(1, 10, 2, Some("s")),
        field(
            "break_s",
            "Break",
            "Clock",
            "A pause between hands, when the crowd can bet.",
        )
        .int(0, 30, 2, Some("s")),
        field(
            "blind_start",
            "Starting blind",
            "Blinds",
            "The forced quote's size at level 1.",
        )
        .int(1, 100, 2, Some("lots")),
        field(
            "blind_level_s",
            "Level length",
            "Blinds",
            "The blind doubles this often on the show clock.",
        )
        .int(20, 3600, 600, Some("s")),
        field(
            "blind_max_level",
            "Top level",
            "Blinds",
            "The blind stops doubling here.",
        )
        .int(1, 16, 10, None),
        field(
            "max_width",
            "Widest quote",
            "Blinds",
            "The most a forced quote's ask may sit above its bid. A stack below blind × this is out.",
        )
        .int(2, 20, 6, Some("chips")),
        field(
            "late_fee",
            "Late fee",
            "Blinds",
            "Chips per blind lot a blind pays when its quote is late or invalid.",
        )
        .int(0, 20, 3, Some("chips")),
        field(
            "max_open_orders",
            "Resting orders",
            "Trading",
            "The most orders one seat may have resting.",
        )
        .int(1, 8, 4, None),
        field(
            "chat_max_bytes",
            "Chat line",
            "Trading",
            "The longest line a seat may say.",
        )
        .int(40, 500, 200, Some("bytes")),
        field(
            "crowd_start",
            "Crowd chips",
            "Crowd",
            "Crowd chips each spectator starts with.",
        )
        .int(0, 100_000, 1000, Some("chips")),
        field(
            "advance_price",
            "Clock price",
            "Crowd",
            "Crowd chips per second to bring the next blind level closer.",
        )
        .int(1, 1000, 5, Some("chips/s")),
        field(
            "advance_max_s",
            "Most per pull",
            "Crowd",
            "The most seconds one pull may buy.",
        )
        .int(5, 600, 120, Some("s")),
        field(
            "advance_cooldown_s",
            "Pull cooldown",
            "Crowd",
            "How long a spectator waits between pulls.",
        )
        .int(0, 600, 30, Some("s")),
        field(
            "seed",
            "Seed",
            "Match",
            "Text that makes the deals repeat exactly. Empty: a fresh random seed.",
        )
        .text(""),
    ]
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say.
pub(crate) fn check(raw: &Settings, env: &Env) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(env), raw)?;
    let rules = Rules::read(&normalized);
    if !rules.trading_ms.is_multiple_of(rules.round_ms) {
        return Err(format!(
            "Trading ({} s) must be a whole number of decision rounds ({} s)",
            rules.trading_ms / 1000,
            rules.round_ms / 1000
        ));
    }
    if rules.answer_ms + 1000 > rules.round_ms {
        return Err(format!(
            "The answer deadline ({} ms) must end at least a second before the round ({} s)",
            rules.answer_ms,
            rules.round_ms / 1000
        ));
    }
    Ok(normalized)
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
            "An hour at one table: 90-second hands of ten decision rounds, the blind doubling every nine minutes.",
            json!({"start_stack": 1000, "bell_s": 3600, "trading_s": 90, "round_s": 9,
                   "answer_ms": 7000, "settle_s": 8, "deal_s": 2, "break_s": 2,
                   "blind_start": 2, "blind_level_s": 540, "blind_max_level": 10,
                   "max_width": 6, "late_fee": 3, "max_open_orders": 4, "chat_max_bytes": 200,
                   "crowd_start": 1000, "advance_price": 5, "advance_max_s": 60,
                   "advance_cooldown_s": 120}),
        ),
        preset(
            "demo",
            "Demo",
            "Eight minutes: 36-second hands of four rounds, the blind doubling every 80 seconds up to 64.",
            json!({"start_stack": 500, "bell_s": 480, "trading_s": 36, "round_s": 9,
                   "answer_ms": 7000, "settle_s": 6, "deal_s": 2, "break_s": 2,
                   "blind_start": 2, "blind_level_s": 80, "blind_max_level": 6,
                   "max_width": 6, "late_fee": 3, "max_open_orders": 4, "chat_max_bytes": 200,
                   "crowd_start": 1000, "advance_price": 10, "advance_max_s": 15,
                   "advance_cooldown_s": 60}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Forty seconds on the test model: 12-second hands of two rounds.",
            json!({"model": "test", "start_stack": 200, "bell_s": 40, "trading_s": 12,
                   "round_s": 6, "answer_ms": 5000, "settle_s": 2, "deal_s": 1, "break_s": 0,
                   "blind_start": 2, "blind_level_s": 20, "blind_max_level": 10,
                   "max_width": 8, "late_fee": 3, "max_open_orders": 4, "chat_max_bytes": 120,
                   "crowd_start": 200, "advance_price": 1, "advance_max_s": 10,
                   "advance_cooldown_s": 5}),
        ),
    ]
}
