//! The settings form, the three presets and the checked [`Rules`] the stage reads.

use botshot_kit::settings::{self, Read, field};
use botshot_kit::{Preset, SettingField, Settings};
use serde_json::{Value, json};

pub const DEFAULT_MAX_MODEL_BYTES: u64 = 262_144;
pub const DEFAULT_START_BALANCE: i64 = 10_000;

/// The settings, read once they are checked. Times in milliseconds of show clock.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub rounds: u32,
    pub taker_fee_bps: i64,
    pub warmup_ms: u64,
    pub trading_ms: u64,
    pub choose_ms: u64,
    pub reveal_ms: u64,
    pub break_ms: u64,
    pub step_ms: u64,
    pub call_ms: u64,
    pub deadline_ms: u64,
    pub max_model_bytes: u64,
    pub insiders: usize,
    pub real_first: bool,
    pub bust_threshold: f64,
    pub floor_mix: f64,
    pub crowd_target: usize,
    pub backfill_min: usize,
    pub bust_hold_ms: u64,
    pub backfill_gap_s: f64,
    pub start_balance: i64,
    pub max_notional: i64,
    pub taps_per_10s: usize,
    pub eligible_trades: usize,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let ms = |key: &str| settings.int(key).max(0) as u64 * 1000;
        let count = |key: &str| settings.int(key).max(0) as usize;
        Self {
            rounds: settings.int("rounds").max(1) as u32,
            taker_fee_bps: settings.int("taker_fee_bps"),
            warmup_ms: ms("warmup_s"),
            trading_ms: ms("trading_s"),
            choose_ms: ms("choose_s"),
            reveal_ms: ms("reveal_s"),
            break_ms: ms("break_s"),
            step_ms: settings.int("step_ms").max(1) as u64,
            call_ms: settings.int("call_ms").max(1) as u64,
            deadline_ms: settings.int("deadline_ms").max(1) as u64,
            max_model_bytes: settings.int("max_model_bytes").max(1) as u64,
            insiders: count("insiders"),
            real_first: settings.flag("real_first"),
            bust_threshold: settings.float("bust_threshold"),
            floor_mix: settings.float("floor_mix"),
            crowd_target: count("crowd_target"),
            backfill_min: count("backfill_min"),
            bust_hold_ms: ms("bust_hold_s"),
            backfill_gap_s: settings.float("backfill_gap_s"),
            start_balance: settings.int("start_balance"),
            max_notional: settings.int("max_notional"),
            taps_per_10s: count("taps_per_10s"),
            eligible_trades: count("eligible_trades"),
        }
    }

    /// The show's length with no `end_round`: the warm-up, then each round's three phases.
    pub fn show_ms(&self) -> u64 {
        self.warmup_ms + u64::from(self.rounds) * (self.trading_ms + self.reveal_ms + self.break_ms)
    }

    /// Simulated traders active in a round with `real_active` people trading.
    pub fn backfill_active(&self, real_active: usize) -> usize {
        self.backfill_min
            .max(self.crowd_target.saturating_sub(real_active))
            .min(self.crowd_target)
    }
}

pub fn fields() -> Vec<SettingField> {
    let mut gap = field(
        "backfill_gap_s",
        "Backfill gap",
        "Crowd",
        "Seconds between a simulated trader's orders, on average.",
    )
    .float(2.0, 120.0, 0.5, 60.0, Some("s"));
    gap.step = Some(0.5);
    vec![
        field("rounds", "Rounds", "Match", "Rounds after the warm-up.").int(1, 12, 6, None),
        field(
            "taker_fee_bps",
            "Taker fee",
            "Market",
            "The fee on every order that takes liquidity.",
        )
        .int(0, 50, 10, Some("bps")),
        field(
            "warmup_s",
            "Warm-up",
            "Clock",
            "Trading before the first draw, so everyone can become eligible.",
        )
        .int(5, 600, 60, Some("s")),
        field(
            "trading_s",
            "Trading",
            "Clock",
            "Each round's trading phase.",
        )
        .int(10, 1800, 540, Some("s")),
        field(
            "choose_s",
            "Choosing",
            "Clock",
            "How long a drawn insider has to pick; then the choice is made for it.",
        )
        .int(2, 120, 45, Some("s")),
        field(
            "reveal_s",
            "Reveal",
            "Clock",
            "Trading halted while the truth is shown.",
        )
        .int(2, 60, 20, Some("s")),
        field(
            "break_s",
            "Break",
            "Clock",
            "The pause before the next round.",
        )
        .int(0, 300, 40, Some("s")),
        field(
            "step_ms",
            "Market step",
            "Clock",
            "How often the exchange moves and the simulated traders act.",
        )
        .int(100, 2000, 500, Some("ms")),
        field(
            "call_ms",
            "Reader tick",
            "Readers",
            "How often every reader reads the new tape. A multiple of the market step.",
        )
        .int(500, 10_000, 3000, Some("ms")),
        field(
            "deadline_ms",
            "Reader deadline",
            "Readers",
            "A reader's call that has not answered by then is late; its file stands.",
        )
        .int(10, 1000, 100, Some("ms")),
        field(
            "max_model_bytes",
            "Reader size cap",
            "Readers",
            "The largest reader file, in bytes: the weight class.",
        )
        .int(
            16_384,
            4_194_304,
            DEFAULT_MAX_MODEL_BYTES as i64,
            Some("bytes"),
        ),
        field(
            "insiders",
            "Insiders",
            "Lottery",
            "Insiders drawn each round.",
        )
        .int(1, 3, 3, None),
        field(
            "real_first",
            "People first",
            "Lottery",
            "The first insider is drawn from people when any are eligible.",
        )
        .boolean(true),
        field(
            "bust_threshold",
            "Bust line",
            "Readers",
            "The pooled belief in an insider's event that, held, busts it.",
        )
        .float(0.1, 0.95, 0.01, 0.14, None),
        field(
            "floor_mix",
            "Floor",
            "Readers",
            "The share of the prior mixed into every reading, so nothing is ever impossible.",
        )
        .float(0.001, 0.2, 0.001, 0.02, None),
        field(
            "crowd_target",
            "Crowd size",
            "Crowd",
            "Simulated traders fill the crowd up to this many.",
        )
        .int(0, 300, 100, None),
        field(
            "backfill_min",
            "Least backfill",
            "Crowd",
            "Simulated traders active in a round however many people trade.",
        )
        .int(0, 300, 10, None),
        field(
            "bust_hold_s",
            "Bust hold",
            "Readers",
            "How long the pooled belief must stay over the line to bust.",
        )
        .int(0, 60, 5, Some("s")),
        gap,
        field(
            "start_balance",
            "Starting balance",
            "Crowd",
            "Play credits each trader starts with.",
        )
        .int(1000, 1_000_000, DEFAULT_START_BALANCE, Some("credits")),
        field(
            "max_notional",
            "Position cap",
            "Market",
            "The most each account may hold in one company, in credits at the round's open.",
        )
        .int(1000, 1_000_000, 20_000, Some("credits")),
        field(
            "taps_per_10s",
            "Taps",
            "Crowd",
            "Trades and closes a spectator may send in any ten seconds.",
        )
        .int(1, 50, 6, None),
        field(
            "eligible_trades",
            "Eligible after",
            "Lottery",
            "Fills as taker in the previous round that make a trader eligible to be drawn.",
        )
        .int(0, 50, 3, None),
        field(
            "seed",
            "Seed",
            "Match",
            "Text that makes the match repeat exactly. Empty: a fresh random seed.",
        )
        .text(""),
    ]
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say.
pub fn check(raw: &Settings) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(), raw)?;
    let rules = Rules::read(&normalized);
    if rules.choose_ms * 2 >= rules.trading_ms {
        return Err(format!(
            "Choosing ({} s) must be under half of trading ({} s)",
            rules.choose_ms / 1000,
            rules.trading_ms / 1000
        ));
    }
    if !rules.call_ms.is_multiple_of(rules.step_ms) {
        return Err(format!(
            "The reader tick ({} ms) must be a multiple of the market step ({} ms)",
            rules.call_ms, rules.step_ms
        ));
    }
    for (key, value) in [
        ("warmup_s", rules.warmup_ms),
        ("trading_s", rules.trading_ms),
    ] {
        if value < rules.call_ms {
            return Err(format!(
                "{key} ({} s) is shorter than one reader tick",
                value / 1000
            ));
        }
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

pub fn presets() -> Vec<Preset> {
    vec![
        preset(
            "show",
            "Show",
            "A minute's warm-up, then six nine-minute rounds with three insiders: 61 minutes.",
            json!({"rounds": 6, "taker_fee_bps": 10, "warmup_s": 60, "trading_s": 540,
                   "choose_s": 45, "reveal_s": 20, "break_s": 40, "step_ms": 500, "call_ms": 3000,
                   "deadline_ms": 100, "max_model_bytes": 262_144, "insiders": 3,
                   "real_first": true, "bust_threshold": 0.14, "floor_mix": 0.02,
                   "crowd_target": 100, "backfill_min": 10, "bust_hold_s": 5,
                   "backfill_gap_s": 60.0, "start_balance": 10_000, "max_notional": 20_000,
                   "taps_per_10s": 6, "eligible_trades": 3}),
        ),
        preset(
            "demo",
            "Demo",
            "A 30-second warm-up and three two-minute rounds with two insiders: 7.5 minutes.",
            json!({"rounds": 3, "taker_fee_bps": 10, "warmup_s": 30, "trading_s": 120,
                   "choose_s": 20, "reveal_s": 10, "break_s": 10, "step_ms": 500, "call_ms": 2000,
                   "deadline_ms": 100, "max_model_bytes": 262_144, "insiders": 2,
                   "real_first": true, "bust_threshold": 0.14, "floor_mix": 0.02,
                   "crowd_target": 100, "backfill_min": 10, "bust_hold_s": 4,
                   "backfill_gap_s": 60.0, "start_balance": 10_000, "max_notional": 20_000,
                   "taps_per_10s": 6, "eligible_trades": 2}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Two 20-second rounds with one insider and a small crowd: under a minute.",
            json!({"rounds": 2, "taker_fee_bps": 10, "warmup_s": 5, "trading_s": 20,
                   "choose_s": 4, "reveal_s": 3, "break_s": 2, "step_ms": 250, "call_ms": 1000,
                   "deadline_ms": 100, "max_model_bytes": 262_144, "insiders": 1,
                   "real_first": true, "bust_threshold": 0.14, "floor_mix": 0.02,
                   "crowd_target": 30, "backfill_min": 10, "bust_hold_s": 1,
                   "backfill_gap_s": 4.0, "start_balance": 10_000, "max_notional": 20_000,
                   "taps_per_10s": 10, "eligible_trades": 0}),
        ),
    ]
}
