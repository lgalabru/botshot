//! The settings form, the three presets and the checked [`Rules`] a call reads.

use botshot_kit::settings::{self, Read, choice, field};
use botshot_kit::{Env, Preset, SettingField, Settings};
use serde_json::{Value, json};

use super::KINDS;

pub(crate) const CROWD_BALANCE_DEFAULT: i64 = 1000;

/// The settings, read once they are checked. Times in milliseconds of show clock.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rules {
    pub calls: u32,
    pub call_ms: u64,
    pub briefing_ms: u64,
    pub closing_ms: u64,
    pub reveal_ms: u64,
    pub slot_every_ms: u64,
    pub embargo_ms: u64,
    pub trade_every_ms: u64,
    pub start_bankroll: i64,
    pub min_bid: i64,
    pub max_position: i64,
    pub bust_floor_pct: i64,
    pub belief_impact_bps: f64,
    pub question_bytes: usize,
    pub crowd_balance: i64,
    pub crowd_max_order: i64,
    pub crowd_max_position: i64,
    pub crowd_bids: bool,
    pub analyst_model: String,
    pub executive_model: String,
    pub referee_model: String,
    pub agent_deadline_ms: u64,
    pub executive_deadline_ms: u64,
    pub call_kinds: Vec<String>,
}

impl Rules {
    pub fn read(settings: &Settings) -> Self {
        let ms = |key: &str| settings.int(key).max(0) as u64 * 1000;
        Self {
            calls: settings.int("calls").max(1) as u32,
            call_ms: ms("call_s"),
            briefing_ms: ms("briefing_s"),
            closing_ms: ms("closing_s"),
            reveal_ms: ms("reveal_s"),
            slot_every_ms: ms("slot_every_s"),
            embargo_ms: ms("embargo_s"),
            trade_every_ms: ms("trade_every_s"),
            start_bankroll: settings.int("start_bankroll"),
            min_bid: settings.int("min_bid"),
            max_position: settings.int("max_position"),
            bust_floor_pct: settings.int("bust_floor_pct"),
            belief_impact_bps: settings.float("belief_impact_bps"),
            question_bytes: settings.int("question_bytes").max(1) as usize,
            crowd_balance: settings.int("crowd_balance"),
            crowd_max_order: settings.int("crowd_max_order"),
            crowd_max_position: settings.int("crowd_max_position"),
            crowd_bids: settings.flag("crowd_bids"),
            analyst_model: settings.text("analyst_model"),
            executive_model: settings.text("executive_model"),
            referee_model: settings.text("referee_model"),
            agent_deadline_ms: settings.int("agent_deadline_ms").max(1) as u64,
            executive_deadline_ms: settings.int("executive_deadline_ms").max(1) as u64,
            call_kinds: settings.list("call_kinds"),
        }
    }

    /// How long trading runs before `closing`: the `call` phase.
    pub fn qa_ms(&self) -> u64 {
        self.call_ms
            .saturating_sub(self.briefing_ms + self.closing_ms + self.reveal_ms)
    }

    /// The number of slots: every close that falls inside the `call` phase.
    pub fn slots(&self) -> u32 {
        (self.qa_ms() / self.slot_every_ms.max(1)) as u32
    }

    /// When slot `k` (from 1) closes, before any `end_call`.
    pub fn slot_close_ms(&self, k: u32) -> u64 {
        self.briefing_ms + u64::from(k) * self.slot_every_ms
    }

    /// The kind call `call` (from 0) must draw, or `None` for any.
    pub fn kind_for(&self, call: u32) -> Option<super::Kind> {
        self.call_kinds
            .get(call as usize)
            .and_then(|kind| super::Kind::parse(kind))
    }
}

/// `id` when the menu has it, otherwise the server's default model. "Largest" in the page means
/// the id `large`, since the menu carries no notion of size.
pub(crate) fn menu_pick(env: &Env, id: &str) -> String {
    if env.models.menu().iter().any(|model| model.id == id) {
        id.into()
    } else {
        env.models.default_model()
    }
}

fn kinds_choices() -> Vec<botshot_kit::Choice> {
    let mut out = vec![choice("any", "Any", None, true)];
    out.extend(
        KINDS
            .iter()
            .map(|kind| choice(kind.as_str(), kind.label(), None, true)),
    );
    out
}

pub(crate) fn fields(env: &Env) -> Vec<SettingField> {
    let menu: Vec<_> = env
        .models
        .menu()
        .into_iter()
        .map(|model| choice(&model.id, &model.label, model.note, model.available))
        .collect();
    let default_model = env.models.default_model();
    let mut belief = field(
        "belief_impact_bps",
        "Belief impact",
        "Market",
        "How far the house makers' belief moves per token of net taker flow.",
    )
    .float(0.0, 50.0, 0.5, 5.0, Some("bps"));
    belief.step = Some(0.5);
    vec![
        field(
            "calls",
            "Calls",
            "Match",
            "Companies in the match, one per stage.",
        )
        .int(1, 8, 6, None),
        field(
            "call_s",
            "Call length",
            "Clock",
            "One call, briefing to reveal, on the show clock.",
        )
        .int(50, 1200, 600, Some("s")),
        field(
            "briefing_s",
            "Briefing",
            "Clock",
            "The profile is shown; no trading, no bids.",
        )
        .int(0, 60, 30, Some("s")),
        field(
            "closing_s",
            "Closing",
            "Clock",
            "Trading open, no new slots; embargoes run out.",
        )
        .int(15, 90, 45, Some("s")),
        field(
            "reveal_s",
            "Reveal",
            "Clock",
            "Trading halted while the truth is shown.",
        )
        .int(5, 60, 30, Some("s")),
        field(
            "slot_every_s",
            "Slot every",
            "Auction",
            "One question is sold per slot.",
        )
        .int(10, 60, 30, Some("s")),
        field(
            "embargo_s",
            "Embargo",
            "Auction",
            "How long the other seats wait for an answer the winner hears at once.",
        )
        .int(0, 60, 30, Some("s")),
        field(
            "trade_every_s",
            "Trade cadence",
            "Analysts",
            "How often each analyst is asked for a target.",
        )
        .int(5, 60, 20, Some("s")),
        field(
            "start_bankroll",
            "Starting bankroll",
            "Money",
            "Credits each seat starts the match with.",
        )
        .int(1000, 100_000, 10_000, Some("credits")),
        field(
            "min_bid",
            "Least bid",
            "Auction",
            "The smallest bid that counts.",
        )
        .int(1, 1000, 50, Some("credits")),
        field(
            "max_position",
            "Largest position",
            "Market",
            "Tokens a seat may hold either way, before its own share.",
        )
        .int(10, 1000, 100, Some("tokens")),
        field(
            "bust_floor_pct",
            "Bust floor",
            "Money",
            "A seat starting a call under this share of the starting bankroll is out.",
        )
        .int(0, 50, 5, Some("%")),
        belief,
        field(
            "question_bytes",
            "Question length",
            "Auction",
            "The longest question, in bytes, after cleaning.",
        )
        .int(80, 400, 280, Some("bytes")),
        field(
            "crowd_balance",
            "Crowd balance",
            "Crowd",
            "Play credits each spectator starts with.",
        )
        .int(0, 10_000, CROWD_BALANCE_DEFAULT, Some("credits")),
        field(
            "crowd_max_order",
            "Crowd order",
            "Crowd",
            "The most tokens in one spectator order.",
        )
        .int(1, 20, 5, Some("tokens")),
        field(
            "crowd_max_position",
            "Crowd position",
            "Crowd",
            "The most tokens a spectator may hold either way.",
        )
        .int(1, 100, 10, Some("tokens")),
        field(
            "crowd_bids",
            "Crowd bids",
            "Crowd",
            "Spectators may bid for a question.",
        )
        .boolean(true),
        field(
            "analyst_model",
            "Analyst model",
            "Models",
            "The one model every seat's analyst runs on.",
        )
        .choice(menu.clone(), &default_model),
        field(
            "executive_model",
            "Executive model",
            "Models",
            "The model that plays the chief executive.",
        )
        .choice(menu.clone(), &default_model),
        field(
            "referee_model",
            "Referee model",
            "Models",
            "The model that checks every answer before release.",
        )
        .choice(menu, &default_model),
        field(
            "agent_deadline_ms",
            "Analyst deadline",
            "Models",
            "An analyst's call that has not answered by then is late.",
        )
        .int(1000, 10_000, 6000, Some("ms")),
        field(
            "executive_deadline_ms",
            "Executive deadline",
            "Models",
            "The executive's and the referee's deadline.",
        )
        .int(1000, 15_000, 8000, Some("ms")),
        field(
            "call_kinds",
            "Situations",
            "Match",
            "For each call, the kind of hidden situation drawn, or any.",
        )
        .choice_list(kinds_choices(), "calls", vec!["any".to_string(); 6]),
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
pub(crate) fn check(raw: &Settings, env: &Env) -> Result<Settings, String> {
    let mut raw = raw.clone();
    // A list as long as `calls` is required; one left out means `any` for every call, so changing
    // the number of calls does not also demand a new list.
    if !raw.contains_key("call_kinds") {
        let calls = raw
            .get("calls")
            .and_then(Value::as_u64)
            .unwrap_or(6)
            .clamp(1, 8);
        raw.insert("call_kinds".into(), json!(vec!["any"; calls as usize]));
    }
    let normalized = settings::normalize(&fields(env), &raw)?;
    let rules = Rules::read(&normalized);
    if rules.closing_ms < rules.embargo_ms + 10_000 {
        return Err(format!(
            "Closing ({} s) must be at least the embargo plus 10 s ({} s)",
            rules.closing_ms / 1000,
            rules.embargo_ms / 1000 + 10
        ));
    }
    if rules.briefing_ms + rules.closing_ms + rules.reveal_ms >= rules.call_ms {
        return Err("Briefing, closing and reveal leave no time for questions".into());
    }
    if rules.slots() == 0 {
        return Err(format!(
            "The question phase ({} s) is shorter than one slot ({} s)",
            rules.qa_ms() / 1000,
            rules.slot_every_ms / 1000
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

pub(crate) fn presets(env: &Env) -> Vec<Preset> {
    let large = menu_pick(env, "large");
    let default = env.models.default_model();
    vec![
        preset(
            "show",
            "Show",
            "Six ten-minute calls, sixteen questions each, a 30-second embargo.",
            json!({"calls": 6, "call_s": 600, "briefing_s": 30, "closing_s": 45, "reveal_s": 30,
                   "slot_every_s": 30, "embargo_s": 30, "trade_every_s": 20, "min_bid": 50,
                   "belief_impact_bps": 5.0, "analyst_model": default,
                   "executive_model": large, "referee_model": large,
                   "agent_deadline_ms": 6000, "executive_deadline_ms": 8000,
                   "call_kinds": vec!["any"; 6]}),
        ),
        preset(
            "demo",
            "Demo",
            "Three calls of two and a half minutes, five questions each, a 12-second embargo.",
            json!({"calls": 3, "call_s": 150, "briefing_s": 10, "closing_s": 30, "reveal_s": 15,
                   "slot_every_s": 18, "embargo_s": 12, "trade_every_s": 10, "min_bid": 50,
                   "belief_impact_bps": 5.0, "analyst_model": default,
                   "executive_model": default, "referee_model": default,
                   "agent_deadline_ms": 6000, "executive_deadline_ms": 6000,
                   "call_kinds": vec!["any"; 3]}),
        ),
        preset(
            "quick_test",
            "Quick test",
            "One 55-second call with three questions, on the test model.",
            json!({"calls": 1, "call_s": 55, "briefing_s": 5, "closing_s": 15, "reveal_s": 5,
                   "slot_every_s": 10, "embargo_s": 5, "trade_every_s": 5, "min_bid": 10,
                   "belief_impact_bps": 8.0, "analyst_model": "test",
                   "executive_model": "test", "referee_model": "test",
                   "agent_deadline_ms": 2000, "executive_deadline_ms": 2000,
                   "call_kinds": ["any"]}),
        ),
    ]
}
