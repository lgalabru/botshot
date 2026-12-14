//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, field};
use botshot_kit::{Preset, SettingField, Settings};
use serde_json::{Value, json};

/// The most seats a match may have; the deadline is checked against it.
pub const MAX_SEATS: u64 = 12;

/// The settings, read once they are checked. Times are in milliseconds and steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub duration_ms: u64,
    pub warmup_ms: u64,
    pub step_ms: u64,
    pub start_ref: f64,
    pub fair_vol_bps: f64,
    pub jump_every_ms: u64,
    pub tip_lead_ms: u64,
    pub jump_min_pct: f64,
    pub jump_max_pct: f64,
    pub tip_share: f64,
    pub tip_min: usize,
    pub herd_every_ms: u64,
    pub herd_ms: u64,
    pub herd_bias: f64,
    pub maker_cash: i64,
    pub max_inventory: i64,
    pub max_offset_ticks: i64,
    pub max_skew_ticks: i64,
    pub min_width_ticks: i64,
    pub min_quote_lots: i64,
    pub max_quote_lots: i64,
    pub deadline_ms: u64,
    pub model_cap_bytes: u64,
    pub bonus_window_ms: u64,
    pub flow_pool: i64,
    pub count_cap: i64,
    pub crowd_start: i64,
    pub crowd_max_order: i64,
    pub crowd_max_position: i64,
    pub crowd_cooldown_ms: u64,
    pub active_ms: u64,
    pub backfill_target: usize,
    pub backfill_interval_ms: u64,
}

impl Rules {
    pub fn read(s: &Settings) -> Self {
        let secs = |key: &str| s.int(key).max(0) as u64 * 1000;
        Self {
            duration_ms: secs("duration_s"),
            warmup_ms: secs("warmup_s"),
            step_ms: (s.int("step_ms") as u64).max(1),
            start_ref: s.float("start_ref"),
            fair_vol_bps: s.float("fair_vol_bps"),
            jump_every_ms: secs("jump_every_s"),
            tip_lead_ms: secs("tip_lead_s"),
            jump_min_pct: s.float("jump_min_pct"),
            jump_max_pct: s.float("jump_max_pct"),
            tip_share: s.float("tip_share"),
            tip_min: s.int("tip_min").max(1) as usize,
            herd_every_ms: secs("herd_every_s"),
            herd_ms: secs("herd_s"),
            herd_bias: s.float("herd_bias"),
            maker_cash: s.int("maker_cash"),
            max_inventory: s.int("max_inventory"),
            max_offset_ticks: s.int("max_offset_ticks"),
            max_skew_ticks: s.int("max_skew_ticks"),
            min_width_ticks: s.int("min_width_ticks"),
            min_quote_lots: s.int("min_quote_lots"),
            max_quote_lots: s.int("max_quote_lots"),
            deadline_ms: s.int("deadline_ms") as u64,
            model_cap_bytes: s.int("model_cap_bytes") as u64,
            bonus_window_ms: secs("bonus_window_s"),
            flow_pool: s.int("flow_pool"),
            count_cap: s.int("count_cap"),
            crowd_start: s.int("crowd_start"),
            crowd_max_order: s.int("crowd_max_order"),
            crowd_max_position: s.int("crowd_max_position"),
            crowd_cooldown_ms: s.int("crowd_cooldown_ms") as u64,
            active_ms: secs("active_s"),
            backfill_target: s.int("backfill_target").max(0) as usize,
            backfill_interval_ms: secs("backfill_interval_s"),
        }
    }

    /// Whole steps in a span of show time.
    pub fn steps(&self, ms: u64) -> u64 {
        ms / self.step_ms
    }

    /// Every step of the stage: the last one ends at `duration_s`.
    pub fn total_steps(&self) -> u64 {
        self.steps(self.duration_ms)
    }

    /// The last step of `warmup`; `trading` starts with the step after it.
    pub fn warmup_steps(&self) -> u64 {
        self.steps(self.warmup_ms)
    }

    pub fn tip_lead_steps(&self) -> u64 {
        self.steps(self.tip_lead_ms).max(1)
    }

    pub fn window_steps(&self) -> u64 {
        self.steps(self.bonus_window_ms).max(1)
    }

    /// The minimum price increment.
    pub fn tick(&self) -> f64 {
        0.01
    }
}

pub(crate) fn fields() -> Vec<SettingField> {
    vec![
        field(
            "duration_s",
            "Length",
            "Clock",
            "The whole stage, warm-up included.",
        )
        .int(30, 7200, 3600, Some("s")),
        field(
            "warmup_s",
            "Warm-up",
            "Clock",
            "Makers quote and backfill trades; no crowd, tips or bonus yet.",
        )
        .int(2, 120, 20, Some("s")),
        field(
            "step_ms",
            "Step",
            "Clock",
            "How often fair value moves and every maker is called.",
        )
        .int(100, 2000, 500, Some("ms")),
        field(
            "start_ref",
            "Starting price",
            "Market",
            "Fair value at the start.",
        )
        .float(1.0, 1000.0, 0.01, 25.0, None),
        field(
            "fair_vol_bps",
            "Drift",
            "Market",
            "How much fair value wanders each step between jumps.",
        )
        .float(0.0, 20.0, 0.1, 2.0, Some("bps")),
        field(
            "jump_every_s",
            "Jump spacing",
            "Jumps",
            "The mean time between two hidden jumps in fair value.",
        )
        .int(8, 900, 150, Some("s")),
        field(
            "tip_lead_s",
            "Tip lead",
            "Jumps",
            "How long before a jump its tip goes out. Under half the spacing.",
        )
        .int(2, 60, 20, Some("s")),
        field(
            "jump_min_pct",
            "Smallest jump",
            "Jumps",
            "Jumps are drawn between the smallest and the largest.",
        )
        .float(0.5, 20.0, 0.1, 2.0, Some("%")),
        field(
            "jump_max_pct",
            "Largest jump",
            "Jumps",
            "See the smallest jump.",
        )
        .float(0.5, 20.0, 0.1, 5.0, Some("%")),
        field(
            "tip_share",
            "Tipped share",
            "Tips",
            "Share of the eligible traders drawn for each tip.",
        )
        .float(0.02, 0.5, 0.01, 0.1, None),
        field(
            "tip_min",
            "Fewest tipped",
            "Tips",
            "Each tip goes to at least this many.",
        )
        .int(1, 20, 3, None),
        field(
            "herd_every_s",
            "Herd spacing",
            "Decoys",
            "The mean time between two decoy herds of one-sided flow with no jump. 0: none.",
        )
        .int(0, 900, 120, Some("s")),
        field("herd_s", "Herd length", "Decoys", "How long a herd lasts.").int(2, 30, 8, Some("s")),
        field(
            "herd_bias",
            "Herd bias",
            "Decoys",
            "The chance a backfill order in a herd goes the herd's way.",
        )
        .float(0.5, 1.0, 0.05, 0.8, None),
        field(
            "maker_cash",
            "Maker cash",
            "Makers",
            "Credits each maker starts with.",
        )
        .int(1000, 1_000_000, 10_000, Some("credits")),
        field(
            "max_inventory",
            "Largest inventory",
            "Makers",
            "The most lots a maker may hold, long or short.",
        )
        .int(10, 10_000, 200, Some("lots")),
        field(
            "max_offset_ticks",
            "Widest quote",
            "Makers",
            "The farthest a quote may sit from the reference.",
        )
        .int(5, 200, 40, Some("ticks")),
        field(
            "max_skew_ticks",
            "Largest lean",
            "Makers",
            "How far past the reference a quote may lean.",
        )
        .int(0, 50, 10, Some("ticks")),
        field(
            "min_width_ticks",
            "Narrowest spread",
            "Makers",
            "The least a maker's bid and ask may be apart.",
        )
        .int(1, 20, 2, Some("ticks")),
        field(
            "min_quote_lots",
            "Smallest quote",
            "Makers",
            "The least size a side may show.",
        )
        .int(1, 100, 5, Some("lots")),
        field(
            "max_quote_lots",
            "Largest quote",
            "Makers",
            "The most size a side may show.",
        )
        .int(5, 1000, 50, Some("lots")),
        field(
            "deadline_ms",
            "Model deadline",
            "Models",
            "A call that takes longer is late and the maker keeps its last quote.",
        )
        .int(2, 200, 20, Some("ms")),
        field(
            "model_cap_bytes",
            "Model cap",
            "Models",
            "The largest model file a team may enter.",
        )
        .int(2048, 1_048_576, 65_536, Some("bytes")),
        field(
            "bonus_window_s",
            "Bonus window",
            "Score",
            "The flow bonus is paid out at the end of each window.",
        )
        .int(5, 600, 60, Some("s")),
        field(
            "flow_pool",
            "Bonus pool",
            "Score",
            "Credits a window's flow bonus shares out by counted lots.",
        )
        .int(0, 100_000, 30, Some("credits")),
        field(
            "count_cap",
            "Count cap",
            "Score",
            "The most lots one taker counts for one maker in a window.",
        )
        .int(1, 1000, 30, Some("lots")),
        field(
            "crowd_start",
            "Crowd cash",
            "Crowd",
            "Play credits each spectator and backfill trader starts with.",
        )
        .int(100, 100_000, 1000, Some("credits")),
        field(
            "crowd_max_order",
            "Largest order",
            "Crowd",
            "The most lots one tap trades.",
        )
        .int(1, 50, 5, Some("lots")),
        field(
            "crowd_max_position",
            "Largest position",
            "Crowd",
            "The most lots a spectator may hold, long or short.",
        )
        .int(1, 500, 20, Some("lots")),
        field(
            "crowd_cooldown_ms",
            "Cooldown",
            "Crowd",
            "The least time between two of one spectator's orders.",
        )
        .int(0, 10_000, 1000, Some("ms")),
        field(
            "active_s",
            "Active for",
            "Crowd",
            "A spectator who traded this recently can be tipped and counts as active.",
        )
        .int(10, 600, 120, Some("s")),
        field(
            "backfill_target",
            "Backfill",
            "Crowd",
            "Backfill traders keep this many trading, people included.",
        )
        .int(0, 200, 50, None),
        field(
            "backfill_interval_s",
            "Backfill pace",
            "Crowd",
            "A backfill trader orders about once in this long.",
        )
        .int(1, 60, 10, Some("s")),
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
    let r = Rules::read(&normalized);
    if r.warmup_ms + 10 * r.step_ms >= r.duration_ms {
        return Err(format!(
            "The warm-up ({} s) leaves too little of the {} s stage to trade",
            r.warmup_ms / 1000,
            r.duration_ms / 1000
        ));
    }
    if 2 * r.tip_lead_ms >= r.jump_every_ms {
        return Err(format!(
            "The tip lead ({} s) must be under half the jump spacing ({} s)",
            r.tip_lead_ms / 1000,
            r.jump_every_ms / 1000
        ));
    }
    if r.tip_lead_ms < r.step_ms {
        return Err("The tip lead must be at least one step".into());
    }
    if r.jump_min_pct >= r.jump_max_pct {
        return Err(format!(
            "The smallest jump ({} %) must be under the largest ({} %)",
            r.jump_min_pct, r.jump_max_pct
        ));
    }
    if r.deadline_ms * MAX_SEATS * 2 >= r.step_ms {
        return Err(format!(
            "The model deadline ({} ms) times twelve seats must be under half a step ({} ms)",
            r.deadline_ms, r.step_ms
        ));
    }
    if r.min_quote_lots > r.max_quote_lots {
        return Err("The smallest quote must not be over the largest".into());
    }
    if r.max_skew_ticks >= r.max_offset_ticks {
        return Err("The largest lean must be under the widest quote".into());
    }
    if r.min_width_ticks > 2 * r.max_offset_ticks {
        return Err("The narrowest spread must fit inside the widest quotes".into());
    }
    if r.start_ref * 0.5 < r.max_offset_ticks as f64 * r.tick() {
        return Err(format!(
            "The widest quote ({} ticks) must be under half the starting price",
            r.max_offset_ticks
        ));
    }
    Ok(normalized)
}

/// A preset's rules, checked, as the offline example plays them.
pub fn preset_rules(id: &str) -> Option<Rules> {
    preset_rules_with(id, &[]).ok()
}

/// A preset's rules with some settings changed, checked as the organizer's form would be.
pub fn preset_rules_with(id: &str, changes: &[(String, Value)]) -> Result<Rules, String> {
    let preset = presets()
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no preset {id:?}"))?;
    let mut settings = preset.settings;
    for (key, value) in changes {
        settings.insert(key.clone(), value.clone());
    }
    check(&settings).map(|s| Rules::read(&s))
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
            "An hour of quoting: about 23 tipped jumps and a bonus every minute.",
            json!({}),
        ),
        preset(
            "demo",
            "Demo",
            "Eight minutes: eight tipped jumps, decoy herds and a bonus every 30 seconds.",
            json!({"duration_s": 480, "warmup_s": 10, "jump_every_s": 50, "tip_lead_s": 12,
                   "tip_share": 0.06, "tip_min": 2, "herd_every_s": 45, "herd_s": 6,
                   "bonus_window_s": 30, "flow_pool": 45, "active_s": 60}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "45 seconds at four steps a second: two or three jumps, for tests.",
            json!({"duration_s": 45, "warmup_s": 3, "step_ms": 250, "jump_every_s": 12,
                   "tip_lead_s": 4, "tip_share": 0.2, "tip_min": 2, "herd_every_s": 0,
                   "herd_s": 2, "deadline_ms": 10, "bonus_window_s": 10, "flow_pool": 10,
                   "count_cap": 15, "crowd_cooldown_ms": 250, "active_s": 15,
                   "backfill_target": 20, "backfill_interval_s": 3}),
        ),
    ]
}
