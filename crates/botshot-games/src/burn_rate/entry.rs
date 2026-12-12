//! The entry: a brief and seven options, the built-in house seats, and the summary line.

use botshot_kit::settings::{Read, choice, field};
use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, HouseOption, SettingField, TextSpec};
use serde_json::{Value, json};

use super::Tier;

pub(crate) const BRIEF_BYTES: usize = 1024;

/// What a seat's agent loop runs on: the options of its entry, read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Policy {
    /// Seconds between routine calls; `None` is no routine.
    pub routine_every_s: Option<u64>,
    pub routine_tier: Tier,
    /// `None`: news is ignored.
    pub news_tier: Option<Tier>,
    /// Percent in 10 s; `None` is off.
    pub move_pct: Option<f64>,
    pub move_tier: Tier,
    pub context: Context,
    pub large_floor: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Context {
    Lean,
    Standard,
    Rich,
}

impl Context {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lean => "lean",
            Self::Standard => "standard",
            Self::Rich => "rich",
        }
    }

    /// The most bytes the observation may hold.
    pub fn cap(self) -> usize {
        match self {
            Self::Lean => 3_000,
            Self::Standard => 7_000,
            Self::Rich => 16_000,
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "lean" => Self::Lean,
            "rich" => Self::Rich,
            _ => Self::Standard,
        }
    }
}

impl Policy {
    /// Reads options already checked against the entry's form.
    pub fn from_options(options: &botshot_kit::Settings) -> Self {
        let text = |key: &str, default: &str| {
            let value = options.text(key);
            if value.is_empty() {
                default.to_string()
            } else {
                value
            }
        };
        let routine = text("routine_every", "60s");
        let news = text("news_tier", "medium");
        let mv = text("move_trigger", "2");
        Self {
            routine_every_s: routine.trim_end_matches('s').parse().ok(),
            routine_tier: Tier::parse(&text("routine_tier", "small")).unwrap_or(Tier::Small),
            news_tier: Tier::parse(&news),
            move_pct: mv.parse().ok(),
            move_tier: Tier::parse(&text("move_tier", "small")).unwrap_or(Tier::Small),
            context: Context::parse(&text("context", "standard")),
            large_floor: options
                .get("large_floor")
                .and_then(Value::as_i64)
                .unwrap_or(3000),
        }
    }

    /// The options as the entry form spells them.
    pub fn options(&self) -> serde_json::Map<String, Value> {
        let mut out = serde_json::Map::new();
        out.insert(
            "routine_every".into(),
            json!(
                self.routine_every_s
                    .map_or("off".to_string(), |s| format!("{s}s"))
            ),
        );
        out.insert("routine_tier".into(), json!(self.routine_tier.as_str()));
        out.insert(
            "news_tier".into(),
            json!(self.news_tier.map_or("ignore", Tier::as_str)),
        );
        out.insert(
            "move_trigger".into(),
            json!(self.move_pct.map_or("off".to_string(), pct_text)),
        );
        out.insert("move_tier".into(), json!(self.move_tier.as_str()));
        out.insert("context".into(), json!(self.context.as_str()));
        out.insert("large_floor".into(), json!(self.large_floor));
        out
    }

    /// The policy part of the summary line:
    /// `every 60s small · news medium · move 2% small · standard · floor 3,000`.
    pub fn summary(&self) -> String {
        let routine = match self.routine_every_s {
            Some(s) => format!("every {s}s {}", self.routine_tier.as_str()),
            None => "no routine".into(),
        };
        let news = match self.news_tier {
            Some(tier) => format!("news {}", tier.as_str()),
            None => "no news".into(),
        };
        let mv = match self.move_pct {
            Some(pct) => format!("move {}% {}", pct_text(pct), self.move_tier.as_str()),
            None => "no move".into(),
        };
        format!(
            "{routine} · {news} · {mv} · {} · floor {}",
            self.context.as_str(),
            thousands(self.large_floor)
        )
    }
}

fn pct_text(pct: f64) -> String {
    if pct.fract() == 0.0 {
        format!("{}", pct as i64)
    } else {
        format!("{pct}")
    }
}

/// `3000` as `3,000`.
pub(crate) fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("−{out}") } else { out }
}

/// A built-in seat: its id, label, one-line description, policy and brief.
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub policy: fn() -> Policy,
    pub brief: &'static str,
}

fn policy(
    routine: Option<u64>,
    routine_tier: Tier,
    news: Option<Tier>,
    mv: Option<f64>,
    move_tier: Tier,
    context: Context,
    floor: i64,
) -> Policy {
    Policy {
        routine_every_s: routine,
        routine_tier,
        news_tier: news,
        move_pct: mv,
        move_tier,
        context,
        large_floor: floor,
    }
}

pub(crate) const HOUSE: [House; 5] = [
    House {
        id: "miser",
        label: "The Miser",
        description: "Never thinks: waits for everyone else to burn out",
        policy: || {
            policy(
                None,
                Tier::Small,
                None,
                None,
                Tier::Small,
                Context::Lean,
                3000,
            )
        },
        brief: "Stay flat. You are never called, so this brief is never read.",
    },
    House {
        id: "whale",
        label: "The Whale",
        description: "Always the biggest model with everything in view",
        policy: || {
            policy(
                Some(30),
                Tier::Large,
                Some(Tier::Large),
                Some(2.0),
                Tier::Large,
                Context::Rich,
                0,
            )
        },
        brief: "You can afford to think hard. Take big positions when the evidence is clear: \
                trade the news in the direction its substance implies, ride strong trends, and \
                cut a position as soon as the reason for it is gone.",
    },
    House {
        id: "hound",
        label: "The News Hound",
        description: "Trades only news, full size, flat otherwise",
        policy: || {
            policy(
                None,
                Tier::Small,
                Some(Tier::Medium),
                None,
                Tier::Small,
                Context::Standard,
                3000,
            )
        },
        brief: "Trade only the news item that triggered this call. Decide whether it is really \
                good or bad for its token and go nearly full size that way (about ±0.9). Every \
                other token goes to 0.",
    },
    House {
        id: "scalper",
        label: "The Scalper",
        description: "Follows momentum in small, frequent steps",
        policy: || {
            policy(
                Some(15),
                Tier::Small,
                Some(Tier::Small),
                Some(1.0),
                Tier::Small,
                Context::Lean,
                3000,
            )
        },
        brief: "Follow momentum: lean long tokens that rose over the last minute and short the \
                ones that fell, sized by how strong the move is, never beyond ±0.5. Fade nothing.",
    },
    House {
        id: "balanced",
        label: "The Balanced",
        description: "Moderate size, cuts losers, reads news with care",
        policy: || {
            policy(
                Some(60),
                Tier::Small,
                Some(Tier::Medium),
                Some(2.0),
                Tier::Small,
                Context::Standard,
                3000,
            )
        },
        brief: "Keep positions moderate (at most ±0.6). Read news carefully: what was promised \
                against what was delivered, numbers against expectations, spin against \
                substance. Cut a position that is losing and has no reason left. Spend little \
                when nothing is happening.",
    },
];

pub(crate) fn house(id: &str) -> Option<&'static House> {
    HOUSE.iter().find(|house| house.id == id)
}

pub(crate) fn house_options() -> Vec<HouseOption> {
    HOUSE
        .iter()
        .map(|house| HouseOption {
            id: house.id.into(),
            label: house.label.into(),
            description: house.description.into(),
        })
        .collect()
}

fn tiers() -> Vec<botshot_kit::Choice> {
    ["small", "medium", "large"]
        .iter()
        .map(|t| choice(t, t, None, true))
        .collect()
}

fn options_form() -> Vec<SettingField> {
    let pick = |values: &[&str]| -> Vec<botshot_kit::Choice> {
        values.iter().map(|v| choice(v, v, None, true)).collect()
    };
    let mut floor = field(
        "large_floor",
        "Large floor",
        "Thinking",
        "Below this wallet, large calls are made as medium.",
    )
    .int(0, 20_000, 3000, Some("credits"));
    floor.step = Some(500.0);
    vec![
        field(
            "routine_every",
            "Routine",
            "Thinking",
            "Think this long after the last call ended.",
        )
        .choice(pick(&["off", "15s", "30s", "60s", "120s"]), "60s"),
        field(
            "routine_tier",
            "Routine tier",
            "Thinking",
            "Tier for routine calls.",
        )
        .choice(tiers(), "small"),
        field(
            "news_tier",
            "News tier",
            "Thinking",
            "Tier when a news item is published.",
        )
        .choice(pick(&["ignore", "small", "medium", "large"]), "medium"),
        field(
            "move_trigger",
            "Move trigger",
            "Thinking",
            "Think when any token's mark moves this many percent in 10 s.",
        )
        .choice(pick(&["off", "1", "2", "4"]), "2"),
        field("move_tier", "Move tier", "Thinking", "Tier for move calls.")
            .choice(tiers(), "small"),
        field(
            "context",
            "Context",
            "Thinking",
            "How much is sent on each call: lean 3 KB, standard 7 KB, rich 16 KB.",
        )
        .choice(pick(&["lean", "standard", "rich"]), "standard"),
        floor,
    ]
}

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: Some(TextSpec {
            label: "Brief".into(),
            help: "Given to your agent on every call, after the house rules".into(),
            max_bytes: BRIEF_BYTES as u32,
            placeholder: "Read numbers against what was expected, not against the adjectives. Size up only when the news is clear.".into(),
            house_text: None,
        }),
        options: options_form(),
        files: Vec::new(),
        rewrite_between_stages: false,
        public: false,
    }
}

/// A seat's brief and policy, from its entry.
pub(crate) fn resolve(entry: &EntryDraft) -> Option<(String, Policy, Option<&'static House>)> {
    match &entry.house_id {
        Some(id) => house(id).map(|house| (house.brief.to_string(), (house.policy)(), Some(house))),
        None => Some((
            entry.text.clone().unwrap_or_default(),
            Policy::from_options(&entry.options),
            None,
        )),
    }
}

/// The summary line a seat shows: `Brief 612 B · every 60s small · …`, or for a house seat its
/// label and policy.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    match resolve(entry) {
        Some((_, policy, Some(house))) => format!("{} · {}", house.label, policy.summary()),
        Some((brief, policy, None)) => format!("Brief {} B · {}", brief.len(), policy.summary()),
        None => "Unknown built-in".into(),
    }
}

pub(crate) fn check(entry: &EntryDraft) -> EntryCheck {
    if let Some(id) = &entry.house_id {
        return match house(id) {
            Some(_) => EntryCheck::passed(summary(entry)),
            None => EntryCheck::failed(
                "Unknown built-in",
                format!("There is no built-in entry {id:?}"),
            ),
        };
    }
    let brief = entry.text.as_deref().unwrap_or("");
    if brief.len() > BRIEF_BYTES {
        return EntryCheck::failed(
            format!("Brief {} B · too long", brief.len()),
            format!(
                "The brief is {} bytes; the most allowed is {BRIEF_BYTES}",
                brief.len()
            ),
        );
    }
    EntryCheck::passed(summary(entry))
}
