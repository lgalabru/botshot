//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Env, Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::{CLASSES, TIERS, Tier};

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub duration_ms: u64,
    pub level_ms: u64,
    pub step_ms: u64,
    pub start_wallet: i64,
    /// Credits per second at level 1.
    pub desk_fee: f64,
    /// Model id per tier: small, medium, large.
    pub models: [String; 3],
    /// Credits per 1,000 tokens at level 1, in and out, per tier.
    pub prices: [(f64, f64); 3],
    /// The most tokens an answer may have, per tier.
    pub max_out: [u32; 3],
    pub deadline_ms: u64,
    pub max_exposure: f64,
    pub taker_fee_bps: i64,
    pub noise_bps: f64,
    pub news_min_ms: u64,
    pub news_max_ms: u64,
    pub news_delay_ms: u64,
    pub news_land_ms: u64,
    pub news_classes: Vec<String>,
    pub big_think_share: f64,
    pub verdict_ms: u64,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let ms = |key: &str| (settings.float(key) * 1000.0).round().max(0.0) as u64;
        let price = |tier: &str| {
            (
                settings.float(&format!("price_{tier}_in")),
                settings.float(&format!("price_{tier}_out")),
            )
        };
        Self {
            duration_ms: settings.int("duration_s") as u64 * 1000,
            level_ms: settings.int("level_s") as u64 * 1000,
            step_ms: settings.int("step_ms") as u64,
            start_wallet: settings.int("start_wallet"),
            desk_fee: settings.float("desk_fee"),
            models: TIERS.map(|tier| settings.text(&format!("model_{}", tier.as_str()))),
            prices: TIERS.map(|tier| price(tier.as_str())),
            max_out: TIERS.map(|tier| settings.int(&format!("max_out_{}", tier.as_str())) as u32),
            deadline_ms: ms("deadline_s"),
            max_exposure: settings.float("max_exposure"),
            taker_fee_bps: settings.int("taker_fee_bps"),
            noise_bps: settings.float("noise_bps"),
            news_min_ms: settings.int("news_min_s") as u64 * 1000,
            news_max_ms: settings.int("news_max_s") as u64 * 1000,
            news_delay_ms: ms("news_delay_s"),
            news_land_ms: ms("news_land_s"),
            news_classes: settings.list("news_classes"),
            big_think_share: settings.float("big_think_share"),
            verdict_ms: settings.int("verdict_s") as u64 * 1000,
        }
    }

    pub fn model(&self, tier: Tier) -> &str {
        &self.models[tier as usize]
    }

    pub fn price(&self, tier: Tier) -> (f64, f64) {
        self.prices[tier as usize]
    }

    pub fn max_out(&self, tier: Tier) -> u32 {
        self.max_out[tier as usize]
    }
}

/// A model id from the menu for a tier's default: the id named like the tier when the menu has
/// it, otherwise the server's default model.
fn menu_default(env: &Env, id: &str) -> String {
    let menu = env.models.menu();
    if menu.iter().any(|model| model.id == id) {
        id.into()
    } else {
        env.models.default_model()
    }
}

pub(crate) fn fields(env: &Env) -> Vec<SettingField> {
    let menu: Vec<_> = env
        .models
        .menu()
        .into_iter()
        .map(|model| choice(&model.id, &model.label, model.note, model.available))
        .collect();
    let mut classes = field(
        "news_classes",
        "News classes",
        "News",
        "Which kinds of item the wire draws from. Misleading and numeric items are written to be misread.",
    )
    .choice_list(
        CLASSES
            .iter()
            .map(|class| choice(class, class, None, true))
            .collect(),
        "",
        CLASSES.iter().map(|class| class.to_string()).collect(),
    );
    // The list is free in length: one to four classes.
    classes.length_from = None;
    let mut out = vec![
        field(
            "max_seats",
            "Seats",
            "Match",
            "The most agents in the match, house seats included.",
        )
        .int(4, 12, 12, None),
        field(
            "duration_s",
            "Length",
            "Clock",
            "How long the stage runs, on the show clock.",
        )
        .int(30, 7200, 3600, Some("s")),
        field(
            "level_s",
            "Level length",
            "Clock",
            "Every level doubles model prices and the desk fee.",
        )
        .int(5, 1800, 600, Some("s")),
        field(
            "step_ms",
            "Step",
            "Clock",
            "How often the market moves and fees are charged.",
        )
        .int(100, 2000, 1000, Some("ms")),
        field(
            "start_wallet",
            "Starting wallet",
            "Money",
            "Credits each agent starts with.",
        )
        .int(1000, 100_000, 10_000, Some("credits")),
        field(
            "desk_fee",
            "Desk fee",
            "Money",
            "Credits per second every live agent pays at level 1, doubling with the level.",
        )
        .float(0.0, 200.0, 0.1, 0.5, Some("credits/s")),
    ];
    for (tier, help) in [
        ("small", "The model behind the small tier."),
        ("medium", "The model behind the medium tier."),
        ("large", "The model behind the large tier."),
    ] {
        let key: &'static str = match tier {
            "small" => "model_small",
            "medium" => "model_medium",
            _ => "model_large",
        };
        let label: &'static str = match tier {
            "small" => "Small model",
            "medium" => "Medium model",
            _ => "Large model",
        };
        out.push(field(key, label, "Models", help).choice(menu.clone(), &menu_default(env, tier)));
    }
    for (key, label, default) in [
        ("price_small_in", "Small, in", 2.0),
        ("price_small_out", "Small, out", 6.0),
        ("price_medium_in", "Medium, in", 8.0),
        ("price_medium_out", "Medium, out", 24.0),
        ("price_large_in", "Large, in", 25.0),
        ("price_large_out", "Large, out", 75.0),
    ] {
        out.push(
            field(key, label, "Prices", "Credits per 1,000 tokens at level 1.").float(
                0.0,
                1000.0,
                0.5,
                default,
                Some("credits"),
            ),
        );
    }
    for (key, label, default) in [
        ("max_out_small", "Small answer cap", 300),
        ("max_out_medium", "Medium answer cap", 1500),
        ("max_out_large", "Large answer cap", 3000),
    ] {
        out.push(
            field(key, label, "Models", "The most tokens an answer may use, reasoning included; reserved in full when a call starts.")
                .int(100, 8000, default, Some("tokens")),
        );
    }
    out.extend([
        field(
            "deadline_s",
            "Model deadline",
            "Models",
            "A call that has not answered by then is late.",
        )
        .float(2.0, 20.0, 0.5, 8.0, Some("s")),
        field(
            "max_exposure",
            "Largest position",
            "Market",
            "Per token, as a multiple of the wallet.",
        )
        .float(0.25, 3.0, 0.05, 1.0, Some("× wallet")),
        field(
            "taker_fee_bps",
            "Taker fee",
            "Market",
            "Paid to the house on every fill.",
        )
        .int(0, 50, 5, Some("bps")),
        field(
            "noise_bps",
            "Noise",
            "Market",
            "How much fair value wanders each second.",
        )
        .float(0.0, 50.0, 0.5, 6.0, Some("bps/s")),
        field(
            "news_min_s",
            "News, least gap",
            "News",
            "The shortest wait between two items.",
        )
        .int(3, 600, 45, Some("s")),
        field(
            "news_max_s",
            "News, longest gap",
            "News",
            "The longest wait between two items.",
        )
        .int(3, 600, 90, Some("s")),
        field(
            "news_delay_s",
            "News delay",
            "News",
            "Seconds before an item starts to move fair value.",
        )
        .float(0.0, 30.0, 0.5, 3.0, Some("s")),
        field(
            "news_land_s",
            "News landing",
            "News",
            "Seconds an item takes to move fair value all the way.",
        )
        .float(1.0, 60.0, 0.5, 8.0, Some("s")),
        classes,
        field(
            "big_think_share",
            "Big think",
            "Show",
            "A call reserving at least this share of the wallet is a big think.",
        )
        .float(0.02, 0.5, 0.01, 0.10, None),
        field(
            "verdict_s",
            "Verdict after",
            "Show",
            "How long after a big think's answer its verdict is given.",
        )
        .int(5, 300, 60, Some("s")),
        field(
            "seed",
            "Seed",
            "Match",
            "Text that makes the match repeat exactly. Empty: a fresh random seed.",
        )
        .text(""),
    ]);
    out
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say.
pub(crate) fn check(raw: &Settings, env: &Env) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(env), raw)?;
    let rules = Rules::read(&normalized);
    if rules.news_min_ms > rules.news_max_ms {
        return Err(format!(
            "The least news gap ({} s) is longer than the longest ({} s)",
            rules.news_min_ms / 1000,
            rules.news_max_ms / 1000
        ));
    }
    if rules.news_classes.is_empty() {
        return Err("Choose at least one news class".into());
    }
    let mut seen = Vec::new();
    for class in &rules.news_classes {
        if seen.contains(class) {
            return Err(format!("The news class {class:?} is listed twice"));
        }
        seen.push(class.clone());
    }
    if rules.deadline_ms >= rules.duration_ms {
        return Err("The model deadline must be shorter than the stage".into());
    }
    if rules.level_ms > rules.duration_ms {
        return Err(format!(
            "A level ({} s) is longer than the stage ({} s)",
            rules.level_ms / 1000,
            rules.duration_ms / 1000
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
            "An hour in six ten-minute levels: prices double every ten minutes, up to ×32.",
            json!({"duration_s": 3600, "level_s": 600, "step_ms": 1000, "desk_fee": 0.5,
                   "deadline_s": 8, "noise_bps": 6, "news_min_s": 45, "news_max_s": 90,
                   "news_delay_s": 3, "news_land_s": 8, "big_think_share": 0.10, "verdict_s": 60}),
        ),
        preset(
            "demo",
            "Demo",
            "Eight minutes in six 80-second levels, up to ×32: the whole format, compressed.",
            json!({"duration_s": 480, "level_s": 80, "step_ms": 1000, "desk_fee": 1.8,
                   "deadline_s": 20, "max_exposure": 2.0, "noise_bps": 8, "news_min_s": 15,
                   "news_max_s": 30, "news_delay_s": 3, "news_land_s": 8,
                   "price_large_in": 50.0, "price_large_out": 150.0,
                   "big_think_share": 0.25, "verdict_s": 30}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Forty-five seconds in five ten-second levels, on the test model.",
            json!({"duration_s": 45, "level_s": 10, "step_ms": 250, "desk_fee": 50.0,
                   "model_small": "test", "model_medium": "test", "model_large": "test",
                   "deadline_s": 3, "noise_bps": 10, "news_min_s": 5, "news_max_s": 8,
                   "news_delay_s": 1, "news_land_s": 2, "big_think_share": 0.10, "verdict_s": 5}),
        ),
    ]
}
