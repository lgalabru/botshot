//! The entry: a brief and three knobs, the five house analysts and the summary line.

use botshot_kit::settings::{Read, field};
use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, HouseOption, SettingField, TextSpec};

pub(crate) const BRIEF_BYTES: usize = 1200;

/// What a seat's analyst loop runs on: the options of its entry, read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Policy {
    /// A bid is cut to this percent of the bankroll; 0 skips slot calls.
    pub max_bid_pct: i64,
    /// The share of `max_position` the seat may hold, in percent.
    pub position_pct: i64,
    /// A trade call on every answer the analyst receives.
    pub react: bool,
}

impl Policy {
    pub fn from_options(options: &botshot_kit::Settings) -> Self {
        let int = |key: &str, default: i64| {
            options
                .get(key)
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(default)
        };
        Self {
            max_bid_pct: int("max_bid_pct", 5).clamp(0, 25),
            position_pct: int("position_pct", 100).clamp(10, 100),
            react: options
                .get("react")
                .map(|_| options.flag("react"))
                .unwrap_or(true),
        }
    }

    /// `bids ≤ 5% · position 100% · reacts`.
    pub fn summary(&self) -> String {
        let bids = if self.max_bid_pct == 0 {
            "never bids".to_string()
        } else {
            format!("bids ≤ {}%", self.max_bid_pct)
        };
        format!(
            "{bids} · position {}% · {}",
            self.position_pct,
            if self.react { "reacts" } else { "waits" }
        )
    }
}

/// `3000` as `3,000`, and negatives with a true minus.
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

/// `+1,344` or `−1,124`.
pub(crate) fn signed(n: i64) -> String {
    if n >= 0 {
        format!("+{}", thousands(n))
    } else {
        thousands(n)
    }
}

/// A built-in analyst.
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub policy: Policy,
    pub brief: &'static str,
}

const fn policy(max_bid_pct: i64, position_pct: i64, react: bool) -> Policy {
    Policy {
        max_bid_pct,
        position_pct,
        react,
    }
}

pub(crate) const HOUSE: [House; 5] = [
    House {
        id: "forensic",
        label: "Forensic accountant",
        description: "Asks for numbers: margins, inventory, cash; trades only on specifics",
        policy: policy(6, 100, true),
        brief: "You are a forensic accountant. Ask for specifics the executive can answer without \
                breaking the rules: margins, inventory, cash, orders, timing against guidance. \
                Trade only when an answer gives you something concrete, or conspicuously refuses \
                something concrete; stay near flat on vague talk. Bid moderately for questions.",
    },
    House {
        id: "tape_reader",
        label: "Tape reader",
        description: "Never bids; trades the price moves around each answer marker",
        policy: policy(0, 100, true),
        brief: "You never bid. Watch how the price moves after each answer is released: when the \
                winner of a question trades hard right after its answer, follow that direction \
                before the field hears it. Fade moves that come with no answer behind them.",
    },
    House {
        id: "hawk",
        label: "Aggressive bidder",
        description: "Bids high early, asks the most pointed question, sizes fully",
        policy: policy(10, 100, true),
        brief: "Bid high for the early slots: hearing first is worth paying for. Ask the most \
                pointed yes-or-no question you can about one thing that could be hidden, good or \
                bad (a beat or a miss, an early or late product, an inquiry opened or closed, an \
                offer or a collapsed deal). Size fully in the direction the answer points, and \
                flip if a later answer contradicts it.",
    },
    House {
        id: "contrarian",
        label: "Contrarian",
        description: "Fades the crowd's move after each released answer",
        policy: policy(4, 60, true),
        brief: "After each released answer, the price tends to overreact. Take the other side of \
                the move since the answer was released, in moderate size, unless the answer was \
                unambiguous. Bid little.",
    },
    House {
        id: "dodge_reader",
        label: "Lie detector",
        description: "Weighs what was not said: a non-denial of one thing confirms it",
        policy: policy(8, 80, true),
        brief: "The executive may not lie, so read what was not said. A direct denial is worth a \
                lot; a refusal, a redirect or a non-denial of a specific suspicion is close to a \
                confirmation of that suspicion, good or bad. Ask yes-or-no questions about one \
                thing at a time, so a dodge can only mean yes, and trade in the direction the \
                dodged thing points.",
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

fn options_form() -> Vec<SettingField> {
    vec![
        field(
            "max_bid_pct",
            "Largest bid",
            "Auction",
            "A bid is cut to this % of the bankroll; 0 never bids.",
        )
        .int(0, 25, 5, Some("%")),
        field(
            "position_pct",
            "Position",
            "Market",
            "The share of the largest position the seat may hold.",
        )
        .int(10, 100, 100, Some("%")),
        field(
            "react",
            "React",
            "Analyst",
            "A trade call on every answer the analyst receives.",
        )
        .boolean(true),
    ]
}

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: Some(TextSpec {
            label: "Analyst brief".into(),
            help: "How your analyst questions, reads dodges, bids and sizes.".into(),
            max_bytes: BRIEF_BYTES as u32,
            placeholder: "Ask about cash and inventory…".into(),
            house_text: None,
        }),
        options: options_form(),
        files: Vec::new(),
        rewrite_between_stages: true,
        public: false,
    }
}

/// A seat's brief, policy and house analyst, from its entry.
pub(crate) fn resolve(entry: &EntryDraft) -> Option<(String, Policy, Option<&'static House>)> {
    match &entry.house_id {
        Some(id) => house(id).map(|house| (house.brief.to_string(), house.policy, Some(house))),
        None => Some((
            entry.text.clone().unwrap_or_default(),
            Policy::from_options(&entry.options),
            None,
        )),
    }
}

/// `Brief, 412 bytes · bids ≤ 5% · position 100% · reacts`, or the house analyst's label.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    match resolve(entry) {
        Some((_, policy, Some(house))) => format!("{} · {}", house.label, policy.summary()),
        Some((brief, policy, None)) => {
            format!("Brief, {} bytes · {}", brief.len(), policy.summary())
        }
        None => "Unknown built-in".into(),
    }
}

pub(crate) fn check(entry: &EntryDraft) -> EntryCheck {
    if let Some(id) = &entry.house_id {
        return match house(id) {
            Some(_) => EntryCheck::passed(summary(entry)),
            None => EntryCheck::failed(
                "Unknown built-in",
                format!("There is no built-in analyst {id:?}"),
            ),
        };
    }
    let brief = entry.text.as_deref().unwrap_or("");
    if brief.is_empty() {
        return EntryCheck::failed("No brief", "The brief is empty; write 1 to 1,200 bytes");
    }
    if brief.len() > BRIEF_BYTES {
        return EntryCheck::failed(
            format!("Brief, {} bytes · too long", brief.len()),
            format!(
                "The brief is {} bytes; the most allowed is {BRIEF_BYTES}",
                brief.len()
            ),
        );
    }
    EntryCheck::passed(summary(entry))
}
