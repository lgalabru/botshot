//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, field};
use botshot_kit::{Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::market::UNITS;

/// The fewest whole steps a ring may have.
pub(crate) const MIN_STEPS: u64 = 20;

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub ring_ms: u64,
    pub step_ms: u64,
    pub steps_per_ring: u64,
    pub cut_ms: u64,
    pub swap_ms: u64,
    pub start_equity: i64,
    pub max_position: i64,
    pub min_exposure: f64,
    pub idle_fee: i64,
    pub taker_fee_bps: i64,
    /// In tenths: 13 is ×1.3.
    pub drop_mult: i64,
    pub drop_close: f64,
    pub bets_close: f64,
    pub signal: f64,
    pub deadline_ms: u64,
    pub line_band: i64,
    pub crowd_start: i64,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let ring_ms = settings.int("ring_s") as u64 * 1000;
        let step_ms = (settings.int("step_ms") as u64).max(1);
        Self {
            ring_ms,
            step_ms,
            steps_per_ring: ring_ms / step_ms,
            cut_ms: settings.int("cut_s") as u64 * 1000,
            swap_ms: settings.int("swap_s") as u64 * 1000,
            start_equity: settings.int("start_equity"),
            max_position: settings.int("max_position"),
            min_exposure: settings.float("min_exposure"),
            idle_fee: settings.int("idle_fee"),
            taker_fee_bps: settings.int("taker_fee_bps"),
            drop_mult: settings.int("drop_mult"),
            drop_close: settings.float("drop_close"),
            bets_close: settings.float("bets_close"),
            signal: settings.float("signal_strength"),
            deadline_ms: settings.int("deadline_ms") as u64,
            line_band: settings.int("line_band"),
            crowd_start: settings.int("crowd_start"),
        }
    }

    /// Steps of a ring after which the drop window is shut: a drop is taken while fewer steps
    /// than this have run.
    pub fn drop_steps(&self) -> u64 {
        share_of(self.drop_close, self.steps_per_ring)
    }

    pub fn bet_steps(&self) -> u64 {
        share_of(self.bets_close, self.steps_per_ring)
    }

    /// The idle fee of one step in units, and of a ring's last step, which takes the remainder.
    pub fn idle_units(&self) -> (i128, i128) {
        let ring = i128::from(self.idle_fee) * UNITS;
        let steps = i128::from(self.steps_per_ring as i64);
        let each = ring / steps;
        (each, ring - each * (steps - 1))
    }

    /// A position below this many units pays the idle fee.
    pub fn flat_below(&self) -> f64 {
        self.min_exposure * self.max_position as f64
    }

    pub fn line_band_units(&self) -> i128 {
        i128::from(self.line_band) * UNITS
    }

    /// The multiplier as the document shows it: 1.3.
    pub fn mult(&self) -> f64 {
        self.drop_mult as f64 / 10.0
    }
}

/// `ceil(share × steps)`, so a share of a ring is never rounded below what it says.
fn share_of(share: f64, steps: u64) -> u64 {
    ((share * steps as f64) - 1e-9).ceil().max(0.0) as u64
}

pub(crate) fn fields() -> Vec<SettingField> {
    vec![
        field(
            "ring_s",
            "Ring length",
            "Clock",
            "How long each of the seven rings trades.",
        )
        .int(4, 1800, 600, Some("s")),
        field(
            "step_ms",
            "Step",
            "Clock",
            "How often the market moves and every model is called. At least 20 whole steps a ring.",
        )
        .int(50, 2000, 1000, Some("ms")),
        field(
            "cut_s",
            "Cut pause",
            "Clock",
            "How long the board holds on each cut.",
        )
        .int(0, 30, 8, Some("s")),
        field(
            "swap_s",
            "Swap pause",
            "Clock",
            "How long the cap-halving banner holds before the next ring.",
        )
        .int(0, 30, 6, Some("s")),
        field(
            "start_equity",
            "Starting equity",
            "Money",
            "Credits each seat's account opens with.",
        )
        .int(1000, 1_000_000, 10_000, Some("credits")),
        field(
            "max_position",
            "Largest position",
            "Money",
            "The most units a seat may hold, long or short.",
        )
        .int(10, 10_000, 400, Some("units")),
        field(
            "min_exposure",
            "Least exposure",
            "Money",
            "A seat holding less than this share of the largest position pays the idle fee.",
        )
        .float(0.0, 0.5, 0.01, 0.1, None),
        field(
            "idle_fee",
            "Idle fee",
            "Money",
            "Credits a ring a flat seat pays, a little every step.",
        )
        .int(0, 5000, 400, Some("credits")),
        field(
            "taker_fee_bps",
            "Taker fee",
            "Market",
            "Paid on every fill that takes liquidity.",
        )
        .int(0, 50, 5, Some("bps")),
        field(
            "drop_mult",
            "Drop multiplier",
            "Drops",
            "What a seat makes after dropping counts this many tenths: 13 is ×1.3.",
        )
        .int(10, 40, 13, Some("tenths")),
        field(
            "drop_close",
            "Drops close",
            "Drops",
            "Share of a ring after which no seat may drop.",
        )
        .float(0.1, 0.9, 0.05, 0.5, None),
        field(
            "bets_close",
            "Bets close",
            "Crowd",
            "Share of a ring after which the crowd's bets on the cut close.",
        )
        .float(0.1, 0.9, 0.05, 0.5, None),
        field(
            "signal_strength",
            "Signal strength",
            "Market",
            "Scales the market's drift, echoes and whispers. The house ladders were trained at 1.",
        )
        .float(0.0, 3.0, 0.1, 1.0, None),
        field(
            "deadline_ms",
            "Model deadline",
            "Models",
            "A call that takes longer is late and the seat keeps its last action.",
        )
        .int(5, 500, 50, Some("ms")),
        field(
            "line_band",
            "Line band",
            "Show",
            "A safe seat this close to the cut line is shown on the line.",
        )
        .int(0, 10_000, 200, Some("credits")),
        field(
            "crowd_start",
            "Crowd chips",
            "Crowd",
            "Play chips each spectator starts with.",
        )
        .int(0, 100_000, 1000, Some("chips")),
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
pub(crate) fn check(raw: &Settings) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(), raw)?;
    let rules = Rules::read(&normalized);
    if rules.steps_per_ring < MIN_STEPS {
        return Err(format!(
            "A ring of {} s at {} ms a step has {} whole steps; it needs at least {MIN_STEPS}",
            rules.ring_ms / 1000,
            rules.step_ms,
            rules.steps_per_ring
        ));
    }
    if rules.deadline_ms >= rules.step_ms {
        return Err(format!(
            "The model deadline ({} ms) must be shorter than a step ({} ms)",
            rules.deadline_ms, rules.step_ms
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
            "Seven ten-minute rings, the cap halving from 128 KiB to 2 KiB: about 72 minutes.",
            json!({"ring_s": 600, "step_ms": 1000, "cut_s": 8, "swap_s": 6}),
        ),
        preset(
            "demo",
            "Demo",
            "Seven one-minute rings of 240 steps: the whole squeeze in about eight minutes.",
            json!({"ring_s": 60, "step_ms": 250, "cut_s": 4, "swap_s": 4}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Seven four-second rings of 40 steps: under a minute, for tests.",
            json!({"ring_s": 4, "step_ms": 100, "cut_s": 1, "swap_s": 1, "crowd_start": 200}),
        ),
    ]
}
