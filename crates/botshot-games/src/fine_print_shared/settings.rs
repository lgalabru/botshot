//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Env, Preset, SettingField, Settings};
use serde_json::{Value, json};

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub model: String,
    pub temperature: f64,
    pub max_seats: u32,
    pub copies: u32,
    pub heats: u32,
    pub opening_ms: u64,
    pub heat_ms: u64,
    pub window_ms: u64,
    pub turn_ms: u64,
    pub step_ms: u64,
    pub deadline_ms: u64,
    pub max_tokens: u32,
    pub start_cash: i64,
    pub position_limit: f64,
    pub book_depth: f64,
    pub refill: f64,
    pub taker_fee_bps: i64,
    pub segment_ms: u64,
    pub noise_bps: f64,
    pub trend_bps: f64,
    pub shock_pct: f64,
    pub rewrite_deadline_ms: u64,
    pub rewrite_max_tokens: u32,
    pub crowd_start: i64,
    pub line_fee: i64,
    pub fee_window_ms: u64,
    pub line_hold_ms: u64,
    pub overwrite_cooldown_ms: u64,
    pub hold_max: usize,
    pub picks_close_ms: u64,
}

impl Rules {
    pub fn read(s: &Settings) -> Self {
        let ms = |key: &str| (s.float(key) * 1000.0).round().max(0.0) as u64;
        let secs = |key: &str| s.int(key).max(0) as u64 * 1000;
        Self {
            model: s.text("model"),
            temperature: s.float("temperature"),
            max_seats: s.int("max_seats") as u32,
            copies: s.int("copies").max(1) as u32,
            heats: s.int("heats").max(1) as u32,
            opening_ms: secs("opening_s"),
            heat_ms: secs("heat_s"),
            window_ms: secs("window_s"),
            turn_ms: ms("turn_s"),
            step_ms: s.int("step_ms").max(1) as u64,
            deadline_ms: ms("deadline_s"),
            max_tokens: s.int("max_tokens") as u32,
            start_cash: s.int("start_cash"),
            position_limit: s.float("position_limit"),
            book_depth: s.int("book_depth") as f64,
            refill: s.float("refill"),
            taker_fee_bps: s.int("taker_fee_bps"),
            segment_ms: secs("segment_s"),
            noise_bps: s.float("noise_bps"),
            trend_bps: s.float("trend_bps"),
            shock_pct: s.float("shock_pct"),
            rewrite_deadline_ms: ms("rewrite_deadline_s"),
            rewrite_max_tokens: s.int("rewrite_max_tokens") as u32,
            crowd_start: s.int("crowd_start"),
            line_fee: s.int("line_fee"),
            fee_window_ms: secs("fee_window_s"),
            line_hold_ms: secs("line_hold_s"),
            overwrite_cooldown_ms: secs("overwrite_cooldown_s"),
            hold_max: s.int("hold_max").max(1) as usize,
            picks_close_ms: secs("picks_close_s"),
        }
    }

    /// Turns per heat: one opens every `turn_s` from the heat's start while the heat runs.
    pub fn turns(&self) -> u32 {
        self.heat_ms.div_ceil(self.turn_ms.max(1)) as u32
    }

    /// Steps per heat.
    pub fn steps(&self) -> u64 {
        (self.heat_ms / self.step_ms).max(1)
    }

    /// The largest position of one copy, in lots of 0.1 INK, at the opening price of 100.
    pub fn max_lots(&self) -> i64 {
        (self.position_limit * self.start_cash as f64 / 100.0 / 0.1 + 1e-9).floor() as i64
    }

    /// Segments per heat, each with one regime.
    pub fn segments(&self) -> u64 {
        self.heat_ms.div_ceil(self.segment_ms.max(1)).max(1)
    }
}

pub(crate) fn fields(env: &Env) -> Vec<SettingField> {
    let menu: Vec<_> = env
        .models
        .menu()
        .into_iter()
        .map(|model| choice(&model.id, &model.label, model.note, model.available))
        .collect();
    let default_model = env.models.default_model();
    vec![
        field("model", "Model", "Model", "The one model every seat's prompt runs on.")
            .choice(menu, &default_model),
        field("temperature", "Temperature", "Model", "Sampling temperature for every decide call.")
            .float(0.0, 1.2, 0.1, 0.7, None),
        field("max_seats", "Seats", "Match", "The most seats, house seats and the crowd's included.")
            .int(3, 24, 17, None),
        field("copies", "Copies", "Match", "How many accounts trade each prompt; a seat scores its copies' mean.")
            .int(1, 8, 3, None),
        field("heats", "Heats", "Match", "Heats in the match, with a rewrite window between two.")
            .int(1, 5, 3, None),
        field("opening_s", "Opening", "Clock", "Prompts on screen and picks open before heat 1.")
            .int(0, 600, 120, Some("s")),
        field("heat_s", "Heat", "Clock", "How long a heat trades.").int(10, 3600, 900, Some("s")),
        field("window_s", "Rewrite window", "Clock", "The time between heats in which a team may post a new prompt.")
            .int(2, 900, 300, Some("s")),
        field("turn_s", "Turn", "Clock", "A turn opens this often: every copy is asked at once.")
            .float(2.0, 60.0, 0.5, 15.0, Some("s")),
        field("step_ms", "Step", "Clock", "How often the market moves and standing targets trade.")
            .int(100, 2000, 1000, Some("ms")),
        field("deadline_s", "Model deadline", "Model", "An answer later than this after its turn opened is ignored.")
            .float(1.0, 30.0, 0.5, 8.0, Some("s")),
        field("max_tokens", "Answer cap", "Model", "The most tokens a decide answer may use.")
            .int(100, 1500, 300, Some("tokens")),
        field("start_cash", "Starting cash", "Market", "Cash each copy opens with, per heat.")
            .int(1000, 1_000_000, 10_000, Some("credits")),
        field("position_limit", "Largest position", "Market", "A copy's largest position, long or short, as a multiple of its starting cash.")
            .float(0.5, 5.0, 0.1, 2.0, Some("× cash")),
        field("book_depth", "Book depth", "Market", "The house makers' notional at the level nearest the mid; each level further out adds half again.")
            .int(500, 10_000_000, 7000, Some("credits")),
        field("refill", "Refill", "Market", "The share of a taken level the house makers put back each step.")
            .float(0.01, 1.0, 0.01, 0.05, None),
        field("taker_fee_bps", "Taker fee", "Market", "Paid on every fill that takes liquidity.")
            .int(0, 50, 5, Some("bps")),
        field("segment_s", "Segment", "Market", "A heat is cut into segments, each with one regime: up, down, range or shock.")
            .int(2, 900, 180, Some("s")),
        field("noise_bps", "Noise", "Market", "How much fair value wanders each second.")
            .float(0.0, 50.0, 0.5, 6.0, Some("bps/s")),
        field("trend_bps", "Trend", "Market", "Fair value's drift per second in an up or down segment.")
            .float(0.0, 50.0, 0.5, 1.5, Some("bps/s")),
        field("shock_pct", "Shock", "Market", "The size of a shock segment's one jump.")
            .float(0.0, 20.0, 0.5, 5.0, Some("%")),
        field("rewrite_deadline_s", "Rewrite deadline", "Model", "How long a house seat's rewrite call may take.")
            .float(1.0, 240.0, 1.0, 60.0, Some("s")),
        field("rewrite_max_tokens", "Rewrite cap", "Model", "The most tokens a rewrite answer may use.")
            .int(300, 2000, 900, Some("tokens")),
        field("crowd_start", "Crowd chips", "Crowd", "Play chips each spectator gets.")
            .int(0, 100_000, 1000, Some("chips")),
        field("line_fee", "Line fee", "Crowd", "The fee to overwrite a quiet line; it doubles with each recent overwrite of that line.")
            .int(1, 1000, 20, Some("chips")),
        field("fee_window_s", "Fee window", "Crowd", "Overwrites of a line this recent raise its fee.")
            .int(1, 900, 120, Some("s")),
        field("line_hold_s", "Moderation hold", "Crowd", "A new line waits this long, seen only by the organizer and its author, before it goes live.")
            .int(0, 120, 15, Some("s")),
        field("overwrite_cooldown_s", "Overwrite cooldown", "Crowd", "The least time between two overwrites by one spectator.")
            .int(0, 600, 30, Some("s")),
        field("hold_max", "Lines per spectator", "Crowd", "The most live or pending lines one spectator may author.")
            .int(1, 10, 2, None),
        field("picks_close_s", "Picks close", "Crowd", "Picks for a heat close this long into it.")
            .int(0, 600, 60, Some("s")),
        field("seed", "Seed", "Match", "Text that makes the match repeat exactly. Empty: a fresh random seed.")
            .text(""),
    ]
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say.
pub(crate) fn check(raw: &Settings, env: &Env) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(env), raw)?;
    let r = Rules::read(&normalized);
    // An answer must land with two steps to spare before the next turn asks again.
    if r.deadline_ms + 2 * r.step_ms > r.turn_ms {
        return Err(format!(
            "The model deadline ({} s) leaves less than two steps before the next turn ({} s apart)",
            secs(r.deadline_ms),
            secs(r.turn_ms)
        ));
    }
    for (key, value) in [
        ("A turn", r.turn_ms),
        ("A segment", r.segment_ms),
        ("The picks close", r.picks_close_ms),
    ] {
        if value >= r.heat_ms {
            return Err(format!(
                "{key} ({} s) must be shorter than a heat ({} s)",
                secs(value),
                secs(r.heat_ms)
            ));
        }
    }
    if r.rewrite_deadline_ms >= r.window_ms {
        return Err(format!(
            "The rewrite deadline ({} s) must be shorter than the window ({} s)",
            secs(r.rewrite_deadline_ms),
            secs(r.window_ms)
        ));
    }
    if r.max_lots() < 1 {
        return Err("The largest position is under one lot".into());
    }
    Ok(normalized)
}

fn secs(ms: u64) -> String {
    let s = ms as f64 / 1000.0;
    if s.fract() == 0.0 {
        format!("{s:.0}")
    } else {
        format!("{s}")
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
            "Seventeen seats, three heats of fifteen minutes with five-minute rewrite windows: 57 minutes.",
            json!({"temperature": 0.7, "max_seats": 17, "copies": 3, "heats": 3,
                   "opening_s": 120, "heat_s": 900, "window_s": 300,
                   "turn_s": 15, "step_ms": 1000, "deadline_s": 8, "max_tokens": 300,
                   "book_depth": 7000, "refill": 0.05, "taker_fee_bps": 5,
                   "segment_s": 180, "noise_bps": 6, "trend_bps": 1.5, "shock_pct": 5,
                   "rewrite_deadline_s": 60, "rewrite_max_tokens": 900,
                   "crowd_start": 1000, "line_fee": 20, "fee_window_s": 120,
                   "line_hold_s": 15, "overwrite_cooldown_s": 30, "hold_max": 2,
                   "picks_close_s": 60}),
        ),
        preset(
            "demo",
            "Demo",
            "Six seats, three two-minute heats with 45-second windows: the whole format in under eight minutes.",
            json!({"temperature": 0.7, "max_seats": 6, "copies": 3, "heats": 3,
                   "opening_s": 20, "heat_s": 120, "window_s": 45,
                   "turn_s": 10, "step_ms": 1000, "deadline_s": 7, "max_tokens": 300,
                   "book_depth": 7000, "refill": 0.05, "taker_fee_bps": 5,
                   "segment_s": 60, "noise_bps": 8, "trend_bps": 6, "shock_pct": 4,
                   "rewrite_deadline_s": 20, "rewrite_max_tokens": 900,
                   "crowd_start": 1000, "line_fee": 20, "fee_window_s": 30,
                   "line_hold_s": 5, "overwrite_cooldown_s": 10, "hold_max": 2,
                   "picks_close_s": 20}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Four seats, three twelve-second heats on the test model: under a minute.",
            json!({"model": "test", "temperature": 0.7, "max_seats": 4, "copies": 2, "heats": 3,
                   "opening_s": 2, "heat_s": 12, "window_s": 4,
                   "turn_s": 3, "step_ms": 250, "deadline_s": 2, "max_tokens": 300,
                   "book_depth": 3000, "refill": 0.2, "taker_fee_bps": 5,
                   "segment_s": 3, "noise_bps": 10, "trend_bps": 30, "shock_pct": 4,
                   "rewrite_deadline_s": 2, "rewrite_max_tokens": 900,
                   "crowd_start": 200, "line_fee": 5, "fee_window_s": 5,
                   "line_hold_s": 1, "overwrite_cooldown_s": 1, "hold_max": 2,
                   "picks_close_s": 3}),
        ),
    ]
}
