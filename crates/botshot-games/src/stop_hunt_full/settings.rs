//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::market::{HunterView, WorldRules};

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub world: WorldRules,
    pub step_ms: u64,
    pub picks_ms: u64,
    pub result_ms: u64,
    pub seeding: Seeding,
    pub crowd_start: i64,
    pub bracket_fee: i64,
    pub deadline_ms: u64,
    pub picks_close: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seeding {
    Draw,
    SeatOrder,
}

impl Seeding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draw => "draw",
            Self::SeatOrder => "seat_order",
        }
    }
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        Self {
            world: WorldRules {
                bout_steps: settings.int("bout_steps") as u64,
                start_equity: settings.int("start_equity"),
                start_leverage: settings.float("start_leverage"),
                maintenance_margin: settings.float("maintenance_margin"),
                bleed_bps: settings.float("bleed_bps"),
                depth: settings.float("depth"),
                refill_rate: settings.float("refill_rate"),
                path_strength: settings.float("path_strength"),
                hunter_notional: settings.int("hunter_notional"),
                hunter_loss: settings.int("hunter_loss"),
                hunter_max_position: settings.int("hunter_max_position"),
                hunter_max_order: settings.int("hunter_max_order"),
                hunter_reach_bps: settings.int("hunter_reach_bps"),
                hunter_view: HunterView::parse(&settings.text("hunter_view")),
                taker_fee_bps: settings.int("taker_fee_bps"),
            },
            step_ms: (settings.int("step_ms") as u64).max(1),
            picks_ms: settings.int("picks_s") as u64 * 1000,
            result_ms: settings.int("result_s") as u64 * 1000,
            seeding: if settings.text("seeding") == "seat_order" {
                Seeding::SeatOrder
            } else {
                Seeding::Draw
            },
            crowd_start: settings.int("crowd_start"),
            bracket_fee: settings.int("bracket_fee"),
            deadline_ms: settings.int("deadline_ms") as u64,
            picks_close: settings.float("picks_close"),
        }
    }

    pub fn bout_steps(&self) -> u64 {
        self.world.bout_steps
    }

    /// Steps after which a match's picks close: `ceil(picks_close × bout_steps)`.
    pub fn pick_steps(&self) -> u64 {
        ((self.picks_close * self.bout_steps() as f64) - 1e-9)
            .ceil()
            .max(0.0) as u64
    }
}

/// `ceil(log2 seats)`, at least 1.
pub(crate) fn rounds_for(seats: usize) -> u32 {
    let mut rounds = 0;
    while (1usize << rounds) < seats {
        rounds += 1;
    }
    rounds.max(1)
}

pub(crate) fn fields() -> Vec<SettingField> {
    vec![
        field(
            "bout_steps",
            "Bout length",
            "Clock",
            "Steps in a bout. A match ends sooner on a knockout.",
        )
        .int(40, 3000, 600, Some("steps")),
        field(
            "step_ms",
            "Step",
            "Clock",
            "How often the markets move and every model is called. Sets only the pace.",
        )
        .int(50, 2000, 700, Some("ms")),
        field(
            "picks_s",
            "Picks",
            "Clock",
            "How long the crowd picks before each bout, with no market moving.",
        )
        .int(0, 300, 45, Some("s")),
        field(
            "result_s",
            "Result",
            "Clock",
            "How long the round's results hold after the bell.",
        )
        .int(0, 300, 20, Some("s")),
        field(
            "seeding",
            "Seeding",
            "Bracket",
            "Draw the seeds at random, or seed in seat order.",
        )
        .choice(
            vec![
                choice("draw", "Draw", None, true),
                choice("seat_order", "Seat order", None, true),
            ],
            "draw",
        ),
        field(
            "crowd_start",
            "Crowd chips",
            "Crowd",
            "Play chips each spectator starts with.",
        )
        .int(0, 100_000, 1000, Some("chips")),
        field(
            "bracket_fee",
            "Bracket fee",
            "Crowd",
            "Chips a spectator pays to enter a bracket.",
        )
        .int(0, 100_000, 100, Some("chips")),
        field(
            "start_equity",
            "Starting equity",
            "Money",
            "Credits each Trader's account opens with.",
        )
        .int(1000, 1_000_000, 10_000, Some("credits")),
        field(
            "start_leverage",
            "Starting leverage",
            "Money",
            "The opening position, as a multiple of starting equity at 100.",
        )
        .float(1.0, 9.5, 0.5, 8.0, Some("×")),
        field(
            "maintenance_margin",
            "Maintenance margin",
            "Money",
            "The keeper liquidates a Trader whose equity falls below this share of its position's value.",
        )
        .float(0.01, 0.09, 0.005, 0.05, None),
        field(
            "bleed_bps",
            "Bleed",
            "Money",
            "Paid each step by a flat Trader, in basis points of starting equity; less in proportion when only reduced.",
        )
        .float(0.0, 20.0, 0.5, 1.5, Some("bps")),
        field(
            "depth",
            "Book depth",
            "Market",
            "Notional the house rests at the nearest level; deeper levels rest more.",
        )
        .float(200.0, 20_000.0, 50.0, 1500.0, Some("credits")),
        field(
            "refill_rate",
            "Refill rate",
            "Market",
            "Share of a taken level the house puts back each step.",
        )
        .float(0.01, 1.0, 0.01, 0.08, None),
        field(
            "path_strength",
            "Path strength",
            "Market",
            "Scales the path's volatility, drifts and shakes. The house models were trained at the default.",
        )
        .float(0.0, 3.0, 0.05, 1.0, None),
        field(
            "hunter_notional",
            "Hunter budget",
            "Hunter",
            "Notional a Hunter may trade over a bout, both sides counted. Never refilled.",
        )
        .int(0, 2_000_000, 150_000, Some("credits")),
        field(
            "hunter_loss",
            "Hunter loss cap",
            "Hunter",
            "A Hunter down this much is spent.",
        )
        .int(100, 100_000, 4000, Some("credits")),
        field(
            "hunter_max_position",
            "Hunter position cap",
            "Hunter",
            "The most units a Hunter may hold, long or short.",
        )
        .int(1, 5000, 600, Some("units")),
        field(
            "hunter_max_order",
            "Hunter order cap",
            "Hunter",
            "The most units in a Hunter's one working order a step.",
        )
        .int(1, 1000, 120, Some("units")),
        field(
            "hunter_reach_bps",
            "Hunter reach",
            "Hunter",
            "How far past the touch a Hunter's order may reach at full urgency.",
        )
        .int(10, 500, 150, Some("bps")),
        field(
            "hunter_view",
            "Hunter view",
            "Hunter",
            "What a Hunter sees of the Trader it hunts.",
        )
        .choice(
            vec![
                choice("none", "Nothing", None, true),
                choice("side", "Its side", None, true),
                choice("position", "Its side and size", None, true),
                choice("margin", "Its side, size and margin", None, true),
            ],
            "side",
        ),
        field(
            "taker_fee_bps",
            "Taker fee",
            "Market",
            "Paid on every fill that takes liquidity.",
        )
        .int(0, 50, 2, Some("bps")),
        field(
            "deadline_ms",
            "Model deadline",
            "Models",
            "A call that takes longer is late: a Trader's last action stands, a Hunter sends nothing.",
        )
        .int(5, 500, 50, Some("ms")),
        field(
            "picks_close",
            "Picks close",
            "Crowd",
            "Share of the bout after which a match's picks close.",
        )
        .float(0.0, 0.9, 0.05, 0.2, None),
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
    if rules.deadline_ms >= rules.step_ms {
        return Err(format!(
            "The model deadline ({} ms) must be shorter than a step ({} ms)",
            rules.deadline_ms, rules.step_ms
        ));
    }
    let world = &rules.world;
    if world.start_position() < 1 {
        return Err("The opening position rounds to no units: raise the starting equity".into());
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
            "Sixteen teams, four rounds of 45 s of picks, a 7-minute bout and 20 s of results: 32 minutes of play.",
            json!({"bout_steps": 600, "step_ms": 700, "picks_s": 45, "result_s": 20,
                   "seeding": "draw", "crowd_start": 1000, "bracket_fee": 100}),
        ),
        preset(
            "demo",
            "Demo",
            "Eight teams, three rounds of 15 s of picks, a 2-minute bout and 8 s of results: under 7.5 minutes.",
            json!({"bout_steps": 600, "step_ms": 200, "picks_s": 15, "result_s": 8,
                   "seeding": "draw", "crowd_start": 1000, "bracket_fee": 100}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Four teams, two rounds of 60-step bouts at 100 ms: under 20 seconds, for tests.",
            json!({"bout_steps": 60, "step_ms": 100, "picks_s": 2, "result_s": 1,
                   "seeding": "seat_order", "crowd_start": 200, "bracket_fee": 20}),
        ),
    ]
}
