//! The settings form, the three presets and the checked [`Rules`] a stage reads.

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Env, Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::deal::{self, DealShape};

/// The settings, read once they are checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub model: String,
    pub rounds: u32,
    pub beats: u32,
    pub beat_ms: u64,
    pub answer_ms: u64,
    pub deal_ms: u64,
    pub reveal_ms: u64,
    pub stall_beats: u32,
    pub shape: DealShape,
    pub max_offer_units: i64,
    pub offer_ttl_beats: u32,
    pub max_open_offers: usize,
    pub max_new_offers: usize,
    pub chat_max_bytes: usize,
    pub crowd_max_bytes: usize,
    pub room_window: usize,
    pub unit_points: i64,
    pub supply_points: i64,
    pub done_points: i64,
    pub early_points: i64,
    pub crowd_start: i64,
    pub post_price: i64,
    pub post_step: i64,
    pub post_cooldown_ms: u64,
    pub crowd_per_beat: u32,
    pub back_until_beat: u32,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let n = |key: &str| settings.int(key).max(0);
        Self {
            model: settings.text("model"),
            rounds: n("rounds") as u32,
            beats: n("beats").max(1) as u32,
            beat_ms: n("beat_ms") as u64,
            answer_ms: n("answer_ms") as u64,
            deal_ms: n("deal_s") as u64 * 1000,
            reveal_ms: n("reveal_s") as u64 * 1000,
            stall_beats: n("stall_beats") as u32,
            shape: DealShape {
                kinds: n("kinds") as usize,
                target_kinds: n("target_kinds") as usize,
                bag_units: n("bag_units"),
                partners: n("partners") as usize,
                units_per_partner: n("units_per_partner"),
            },
            max_offer_units: n("max_offer_units"),
            offer_ttl_beats: n("offer_ttl_beats").max(1) as u32,
            max_open_offers: n("max_open_offers").max(1) as usize,
            max_new_offers: n("max_new_offers").max(1) as usize,
            chat_max_bytes: n("chat_max_bytes") as usize,
            crowd_max_bytes: n("crowd_max_bytes") as usize,
            room_window: n("room_window") as usize,
            unit_points: n("unit_points"),
            supply_points: n("supply_points"),
            done_points: n("done_points"),
            early_points: n("early_points"),
            crowd_start: n("crowd_start"),
            post_price: n("post_price"),
            post_step: n("post_step"),
            post_cooldown_ms: n("post_cooldown_s") as u64 * 1000,
            crowd_per_beat: n("crowd_per_beat") as u32,
            back_until_beat: n("back_until_beat") as u32,
        }
    }

    /// How long trading lasts when no pause stretches it.
    pub fn trading_ms(&self) -> u64 {
        self.beats as u64 * self.beat_ms
    }

    /// The fewest seats a deal needs.
    pub fn min_seats(&self) -> usize {
        if self.shape.partners >= 4 { 5 } else { 4 }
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
    let int = |key, label, group, help, min, max, default, unit| {
        field(key, label, group, help).int(min, max, default, unit)
    };
    vec![
        field(
            "model",
            "Model",
            "Agents",
            "The one model every seat plays on.",
        )
        .choice(menu, &env.models.default_model()),
        int(
            "rounds",
            "Rounds",
            "Clock",
            "Rounds in the match; each is dealt afresh.",
            1,
            6,
            4,
            None,
        ),
        int(
            "beats",
            "Beats",
            "Clock",
            "Beats in a round. Every seat is asked once a beat.",
            6,
            120,
            40,
            None,
        ),
        int(
            "beat_ms",
            "Beat",
            "Clock",
            "How long a beat lasts.",
            2000,
            30_000,
            15_000,
            Some("ms"),
        ),
        int(
            "answer_ms",
            "Answer deadline",
            "Clock",
            "Answers later than this in a beat do nothing (what they say still shows).",
            1000,
            20_000,
            8000,
            Some("ms"),
        ),
        int(
            "deal_s",
            "Deal",
            "Clock",
            "How long the bags are on screen before the first beat.",
            1,
            30,
            8,
            Some("s"),
        ),
        int(
            "reveal_s",
            "Reveal",
            "Clock",
            "How long the dealer's solution and the points stay on screen.",
            2,
            120,
            30,
            Some("s"),
        ),
        int(
            "stall_beats",
            "Stall",
            "Clock",
            "Trading ends after this many beats in a row with no deal. 0: never.",
            0,
            40,
            10,
            Some("beats"),
        ),
        int(
            "kinds",
            "Kinds",
            "Deal",
            "How many kinds of token are in play.",
            4,
            8,
            8,
            None,
        ),
        int(
            "target_kinds",
            "Target kinds",
            "Deal",
            "How many kinds a target spans.",
            2,
            4,
            3,
            None,
        ),
        int(
            "bag_units",
            "Bag size",
            "Deal",
            "Units in every bag and every target.",
            6,
            20,
            12,
            Some("units"),
        ),
        int(
            "partners",
            "Partners",
            "Deal",
            "Planned trading partners per seat: 2 or 4.",
            2,
            4,
            4,
            None,
        ),
        int(
            "units_per_partner",
            "Units per partner",
            "Deal",
            "Units each planned swap moves each way.",
            1,
            3,
            2,
            Some("units"),
        ),
        int(
            "max_offer_units",
            "Largest side",
            "Offers",
            "The most units one side of an offer may hold.",
            1,
            10,
            6,
            Some("units"),
        ),
        int(
            "offer_ttl_beats",
            "Offer life",
            "Offers",
            "Beats an offer stays open.",
            1,
            10,
            3,
            Some("beats"),
        ),
        int(
            "max_open_offers",
            "Open offers",
            "Offers",
            "Open offers per seat; a new one closes the oldest.",
            1,
            6,
            3,
            None,
        ),
        int(
            "max_new_offers",
            "New offers",
            "Offers",
            "New offers per seat per beat.",
            1,
            3,
            2,
            None,
        ),
        int(
            "chat_max_bytes",
            "Chat line",
            "Room",
            "The longest line a seat may say.",
            60,
            400,
            200,
            Some("bytes"),
        ),
        int(
            "crowd_max_bytes",
            "Crowd line",
            "Room",
            "The longest line a spectator may post.",
            20,
            280,
            140,
            Some("bytes"),
        ),
        int(
            "room_window",
            "Room window",
            "Room",
            "Lines of the room an agent sees.",
            10,
            100,
            30,
            Some("lines"),
        ),
        int(
            "unit_points",
            "Unit points",
            "Scoring",
            "Points per target unit gained.",
            1,
            100,
            10,
            None,
        ),
        int(
            "supply_points",
            "Supply points",
            "Scoring",
            "Points per unit handed to a rival that was missing it.",
            0,
            50,
            2,
            None,
        ),
        int(
            "done_points",
            "Done points",
            "Scoring",
            "Points for completing the target.",
            0,
            500,
            30,
            None,
        ),
        int(
            "early_points",
            "Early points",
            "Scoring",
            "Points for completing in the first beat, falling to 0 at the last.",
            0,
            500,
            30,
            None,
        ),
        int(
            "crowd_start",
            "Crowd chips",
            "Crowd",
            "Crowd chips each spectator starts with.",
            0,
            100_000,
            500,
            Some("chips"),
        ),
        int(
            "post_price",
            "Post price",
            "Crowd",
            "What the round's first crowd post costs.",
            1,
            1000,
            20,
            Some("chips"),
        ),
        int(
            "post_step",
            "Price step",
            "Crowd",
            "What each crowd post adds to the next one's price this round.",
            0,
            1000,
            5,
            Some("chips"),
        ),
        int(
            "post_cooldown_s",
            "Post cooldown",
            "Crowd",
            "How long a spectator waits between posts. 0: no wait.",
            0,
            600,
            30,
            Some("s"),
        ),
        int(
            "crowd_per_beat",
            "Posts per beat",
            "Crowd",
            "Crowd posts the room takes per beat. 0: posting off.",
            0,
            6,
            2,
            None,
        ),
        int(
            "back_until_beat",
            "Backing closes",
            "Crowd",
            "Backing is open in the deal and through this beat. 0: backing off.",
            0,
            120,
            10,
            Some("beat"),
        ),
        field(
            "seed",
            "Seed",
            "Match",
            "Text that makes the deals repeat exactly. Empty: a fresh random seed.",
        )
        .text(""),
    ]
}

/// Checks the organizer's settings: the form's ranges, then what the form cannot say, then 20
/// deals tried at sizes from the fewest seats to twelve.
pub(crate) fn check(raw: &Settings, env: &Env) -> Result<Settings, String> {
    let normalized = settings::normalize(&fields(env), raw)?;
    let rules = Rules::read(&normalized);
    let shape = &rules.shape;
    if shape.partners != 2 && shape.partners != 4 {
        return Err(format!("Partners is {}; it must be 2 or 4", shape.partners));
    }
    if rules.answer_ms + 500 > rules.beat_ms {
        return Err(format!(
            "The answer deadline ({} ms) must end at least half a second before the beat ({} ms)",
            rules.answer_ms, rules.beat_ms
        ));
    }
    if shape.target_kinds >= shape.kinds {
        return Err(format!(
            "A target spans {} kinds; it must span fewer than the {} kinds in play",
            shape.target_kinds, shape.kinds
        ));
    }
    if 2 * shape.target_kinds as i64 > shape.bag_units {
        return Err(format!(
            "A bag of {} cannot hold {} target kinds of 2 or more each",
            shape.bag_units, shape.target_kinds
        ));
    }
    let m = shape.missing();
    if m > shape.bag_units - shape.target_kinds as i64 {
        return Err(format!(
            "Partners × units per partner ({m}) must be at most bag size − target kinds ({})",
            shape.bag_units - shape.target_kinds as i64
        ));
    }
    let min = rules.min_seats();
    for trial in 0..20u64 {
        let seats = min + (trial as usize) % (13 - min);
        let ids: Vec<String> = (1..=seats).map(|i| format!("s{i}")).collect();
        if deal::deal(shape, &ids, |attempt| {
            botshot_kit::Rng::new(trial, &format!("dry run/{attempt}"))
        })
        .is_none()
        {
            return Err(format!(
                "The dealer found no deal for {seats} seats in {} tries: try more kinds or fewer partners",
                deal::TRIES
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

pub(crate) fn presets() -> Vec<Preset> {
    vec![
        preset(
            "show",
            "Show",
            "About fifty minutes: four rounds of 40 fifteen-second beats, eight kinds, four planned partners each.",
            json!({"rounds": 4, "beats": 40, "beat_ms": 15000, "answer_ms": 8000, "deal_s": 8,
                   "reveal_s": 30, "stall_beats": 10, "kinds": 8, "target_kinds": 3,
                   "bag_units": 12, "partners": 4, "units_per_partner": 2,
                   "max_offer_units": 6, "offer_ttl_beats": 3, "max_open_offers": 3,
                   "max_new_offers": 2, "chat_max_bytes": 200, "crowd_max_bytes": 140,
                   "room_window": 30, "unit_points": 10, "supply_points": 2, "done_points": 30,
                   "early_points": 30, "crowd_start": 500, "post_price": 20, "post_step": 2,
                   "post_cooldown_s": 30, "crowd_per_beat": 2, "back_until_beat": 10}),
        ),
        preset(
            "demo",
            "Demo",
            "About eight minutes: four rounds of 15 seven-second beats, six kinds, two planned partners each.",
            json!({"rounds": 4, "beats": 15, "beat_ms": 7000, "answer_ms": 5500, "deal_s": 4,
                   "reveal_s": 10, "stall_beats": 0, "kinds": 6, "target_kinds": 3,
                   "bag_units": 10, "partners": 2, "units_per_partner": 3,
                   "max_offer_units": 6, "offer_ttl_beats": 3, "max_open_offers": 3,
                   "max_new_offers": 2, "chat_max_bytes": 200, "crowd_max_bytes": 140,
                   "room_window": 30, "unit_points": 10, "supply_points": 2, "done_points": 30,
                   "early_points": 30, "crowd_start": 500, "post_price": 10, "post_step": 5,
                   "post_cooldown_s": 10, "crowd_per_beat": 2, "back_until_beat": 5}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Under a minute on the test model: two rounds of 8 short beats.",
            json!({"model": "test", "rounds": 2, "beats": 8, "beat_ms": 2500, "answer_ms": 1500,
                   "deal_s": 1, "reveal_s": 2, "stall_beats": 0, "kinds": 6, "target_kinds": 2,
                   "bag_units": 6, "partners": 2, "units_per_partner": 2,
                   "max_offer_units": 4, "offer_ttl_beats": 2, "max_open_offers": 2,
                   "max_new_offers": 2, "chat_max_bytes": 120, "crowd_max_bytes": 80,
                   "room_window": 20, "unit_points": 10, "supply_points": 2, "done_points": 30,
                   "early_points": 30, "crowd_start": 200, "post_price": 5, "post_step": 1,
                   "post_cooldown_s": 2, "crowd_per_beat": 1, "back_until_beat": 3}),
        ),
    ]
}
