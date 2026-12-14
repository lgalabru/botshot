//! The settings form, the three presets and the checked [`Rules`] a stage reads (section 3).

use botshot_kit::settings::{self, Read, field};
use botshot_kit::{Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::data::{Layout, Recipe};
use super::market::{MarketRules, UNITS};
use super::taste::Paper;

/// The fewest service steps a match may have.
pub(crate) const MIN_SERVICE_STEPS: u64 = 100;

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub reveal_ms: u64,
    pub lock_ms: u64,
    pub over_ms: u64,
    pub training_ms: u64,
    pub tasting_ms: u64,
    /// `K`: tastings in training, the last at the buzzer.
    pub tastings: u32,
    pub step_ms: u64,
    pub service_steps: u64,
    pub data_episodes: u32,
    pub episode_steps: u32,
    pub slice_steps: u32,
    pub structures: usize,
    pub signal: f64,
    pub twist: bool,
    pub max_model_bytes: u64,
    pub deadline_ms: u64,
    pub upload_gap_ms: u64,
    pub max_uploads: u32,
    pub start_equity: i64,
    pub max_position: i64,
    pub taker_fee_bps: i64,
    pub idle_fee: i64,
    pub min_exposure: f64,
    pub pit_stops: u32,
    pub pit_steps: u64,
    pub pit_open: f64,
    pub pit_close: f64,
    pub house_sync: bool,
    pub crowd_start: i64,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let ms = |key: &str| settings.int(key).max(0) as u64 * 1000;
        let training_ms = ms("training_s");
        let tasting_ms = ms("tasting_s").max(1000);
        let step_ms = (settings.int("step_ms") as u64).max(1);
        let service_steps = ms("service_s") / step_ms;
        Self {
            reveal_ms: ms("reveal_s"),
            lock_ms: ms("lock_s"),
            over_ms: ms("over_s"),
            training_ms,
            tasting_ms,
            tastings: (training_ms / tasting_ms) as u32,
            step_ms,
            service_steps,
            data_episodes: settings.int("data_episodes") as u32,
            episode_steps: settings.int("episode_steps") as u32,
            slice_steps: settings.int("slice_steps") as u32,
            structures: settings.int("structures") as usize,
            signal: settings.float("signal_strength"),
            twist: settings.flag("twist"),
            max_model_bytes: settings.int("max_model_bytes") as u64,
            deadline_ms: settings.int("deadline_ms") as u64,
            upload_gap_ms: ms("upload_gap_s"),
            max_uploads: settings.int("max_uploads") as u32,
            start_equity: settings.int("start_equity"),
            max_position: settings.int("max_position"),
            taker_fee_bps: settings.int("taker_fee_bps"),
            idle_fee: settings.int("idle_fee"),
            min_exposure: settings.float("min_exposure"),
            pit_stops: settings.int("pit_stops") as u32,
            pit_steps: ms("pit_s") / step_ms,
            pit_open: settings.float("pit_open"),
            pit_close: settings.float("pit_close"),
            house_sync: settings.flag("house_sync"),
            crowd_start: settings.int("crowd_start"),
        }
    }

    pub fn layout(&self) -> Layout {
        Layout {
            data_episodes: self.data_episodes,
            episode_steps: self.episode_steps,
            slices: self.tastings,
            slice_steps: self.slice_steps,
            service_steps: self.service_steps,
        }
    }

    pub fn market(&self) -> MarketRules {
        MarketRules {
            taker_fee_bps: self.taker_fee_bps,
        }
    }

    pub fn recipe(&self) -> Recipe {
        Recipe {
            layout: self.layout(),
            structures: self.structures,
            signal: self.signal,
            twist: self.twist,
            rules: self.market(),
        }
    }

    pub fn paper(&self) -> Paper {
        Paper {
            max_position: self.max_position,
            start_equity: self.start_equity as f64,
            taker_fee_bps: self.taker_fee_bps,
        }
    }

    /// The idle fee of one step, in units: `idle_fee × step_ms / 60,000` credits.
    pub fn idle_units(&self) -> i128 {
        i128::from(self.idle_fee) * UNITS * i128::from(self.step_ms as i64) / 60_000
    }

    /// A position below this many lots pays the idle fee.
    pub fn flat_below(&self) -> f64 {
        self.min_exposure * self.max_position as f64
    }

    /// The first service step a pit stop may start on, and the first it may not.
    pub fn pit_window(&self) -> (u64, u64) {
        let at = |share: f64| ((share * self.service_steps as f64) - 1e-9).ceil().max(0.0) as u64;
        (at(self.pit_open).max(1), at(self.pit_close).max(1))
    }

    /// When tasting `k` falls, from the stage's start.
    pub fn tasting_at(&self, k: u32) -> u64 {
        self.reveal_ms + u64::from(k) * self.tasting_ms
    }
}

pub(crate) fn fields() -> Vec<SettingField> {
    vec![
        field("reveal_s", "Reveal", "Clock", "How long the card shows before training starts. Uploads wait for training.")
            .int(2, 300, 60, Some("s")),
        field("training_s", "Training", "Clock", "How long teams train and upload. A whole number of tastings.")
            .int(3, 7200, 2400, Some("s")),
        field("tasting_s", "Tasting every", "Clock", "Each tasting opens one more slice of the hidden validation stream.")
            .int(3, 60, 60, Some("s")),
        field("lock_s", "Buzzer", "Clock", "The pause at the buzzer while the last checks finish and the models lock.")
            .int(2, 60, 20, Some("s")),
        field("service_s", "Service", "Clock", "How long the locked models trade.")
            .int(15, 3600, 2100, Some("s")),
        field("step_ms", "Step", "Clock", "How often the market moves and every model is called. At least 100 steps of service.")
            .int(50, 2000, 1000, Some("ms")),
        field("over_s", "Opening", "Clock", "How long the opened ingredient shows before the stage ends.")
            .int(2, 120, 30, Some("s")),
        field("data_episodes", "Dataset episodes", "Ingredient", "Episodes in the published dataset.")
            .int(1, 64, 24, None),
        field("episode_steps", "Episode length", "Ingredient", "Rows in each dataset episode.")
            .int(200, 5000, 2000, Some("steps")),
        field("slice_steps", "Slice length", "Ingredient", "Rows tasted in each validation slice.")
            .int(100, 2000, 400, Some("steps")),
        field("structures", "Structures", "Ingredient", "How many hidden structures move the price: one lead and the rest.")
            .int(1, 4, 3, None),
        field("signal_strength", "Signal strength", "Ingredient", "Scales every structure. The house recipes were tuned at 1.")
            .float(0.0, 3.0, 0.1, 1.0, None),
        field("twist", "Twist", "Ingredient", "One structure changes partway through service, unannounced.")
            .boolean(true),
        field("max_model_bytes", "Size cap", "Models", "The largest model file a seat may upload.")
            .int(4096, 1_048_576, 131_072, Some("bytes")),
        field("deadline_ms", "Model deadline", "Models", "A call that takes longer keeps the last action. The check asks a fifth of it.")
            .int(5, 200, 20, Some("ms")),
        field("upload_gap_s", "Upload gap", "Models", "The least time between two uploads of a seat. Failed uploads count.")
            .int(1, 300, 30, Some("s")),
        field("max_uploads", "Uploads", "Models", "The most uploads a seat may make. Failed uploads count.")
            .int(1, 100, 40, None),
        field("start_equity", "Starting equity", "Money", "Credits each seat's account opens with.")
            .int(1000, 1_000_000, 10_000, Some("credits")),
        field("max_position", "Largest position", "Money", "The most lots a seat may hold, long or short.")
            .int(10, 10_000, 400, Some("lots")),
        field("taker_fee_bps", "Taker fee", "Money", "Paid on every fill that takes liquidity, and in every tasting.")
            .int(0, 50, 3, Some("bps")),
        field("idle_fee", "Idle fee", "Money", "Credits a minute a seat pays while nearly flat, dark or in a pit stop.")
            .int(0, 1000, 40, Some("credits")),
        field("min_exposure", "Least exposure", "Money", "A seat holding less than this share of the largest position pays the idle fee.")
            .float(0.0, 0.5, 0.01, 0.1, None),
        field("pit_stops", "Pit stops", "Pit", "Pit stops each seat may call in service.")
            .int(0, 3, 1, None),
        field("pit_s", "Pit stop length", "Pit", "How long a pit stop keeps a seat out. Under half of service.")
            .int(2, 600, 240, Some("s")),
        field("pit_open", "Pit window opens", "Pit", "Share of service after which a pit stop may start.")
            .float(0.0, 1.0, 0.05, 0.2, None),
        field("pit_close", "Pit window closes", "Pit", "Share of service from which no pit stop may start.")
            .float(0.0, 1.0, 0.05, 0.75, None),
        field("house_sync", "House in step", "Show", "The stage waits for every house checkpoint and every check, so a seed fixes the match. For tests.")
            .boolean(false),
        field("crowd_start", "Crowd chips", "Crowd", "Play chips each spectator starts with.")
            .int(0, 100_000, 1000, Some("chips")),
        field("seed", "Seed", "Match", "Text that makes the match repeat exactly. Empty: a fresh random seed.")
            .text(""),
    ]
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say.
pub(crate) fn check(raw: &Settings) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(), raw)?;
    let r = Rules::read(&normalized);
    if !r.training_ms.is_multiple_of(r.tasting_ms) {
        return Err(format!(
            "Training ({} s) must be a whole number of tastings ({} s each)",
            r.training_ms / 1000,
            r.tasting_ms / 1000
        ));
    }
    if r.service_steps < MIN_SERVICE_STEPS {
        return Err(format!(
            "Service of {} s at {} ms a step has {} steps; it needs at least {MIN_SERVICE_STEPS}",
            r.service_steps * r.step_ms / 1000,
            r.step_ms,
            r.service_steps
        ));
    }
    if r.deadline_ms >= r.step_ms {
        return Err(format!(
            "The model deadline ({} ms) must be shorter than a step ({} ms)",
            r.deadline_ms, r.step_ms
        ));
    }
    if r.pit_steps * 2 >= r.service_steps {
        return Err("A pit stop must be under half of service".into());
    }
    if r.pit_open >= r.pit_close {
        return Err("The pit window must open before it closes".into());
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
            "Forty minutes of training with a tasting a minute, then 35 minutes of service: about 77 minutes.",
            json!({}),
        ),
        preset(
            "demo",
            "Demo",
            "Three minutes of training, nine tastings, three minutes of service at four steps a second: under seven minutes.",
            json!({
                "reveal_s": 20, "lock_s": 10, "over_s": 10, "training_s": 180, "tasting_s": 20,
                "service_s": 180, "step_ms": 250, "data_episodes": 8, "episode_steps": 1000,
                "slice_steps": 300, "signal_strength": 1.2, "upload_gap_s": 10, "max_uploads": 15,
                "pit_s": 45, "idle_fee": 160, "taker_fee_bps": 1,
            }),
        ),
        preset(
            "quick_test",
            "Quick test",
            "A small market, six tastings in 18 seconds and 180 steps of service, the house in step: 43 seconds, for tests.",
            json!({
                "reveal_s": 3, "lock_s": 2, "over_s": 2, "training_s": 18, "tasting_s": 3,
                "service_s": 18, "step_ms": 100, "data_episodes": 2, "episode_steps": 400,
                "slice_steps": 150, "structures": 2, "signal_strength": 1.5,
                "max_model_bytes": 32768, "upload_gap_s": 1, "max_uploads": 6, "pit_s": 4,
                "house_sync": true, "crowd_start": 200,
            }),
        ),
    ]
}
