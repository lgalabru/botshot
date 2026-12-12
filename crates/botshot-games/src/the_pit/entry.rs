//! The entry: a brief and three options, the built-in seats, and the summary line.

use botshot_kit::settings::{Read, choice, field};
use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, HouseOption, SettingField, TextSpec};

use super::house::{self, Accept, HOUSE, House, Params};

pub(crate) const BRIEF_BYTES: usize = 1000;

/// The team's stance, as its options say it. The host enforces neither.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stance {
    pub honesty: String,
    pub greed: String,
    pub temperature: f64,
}

impl Stance {
    fn from_options(options: &botshot_kit::Settings) -> Self {
        let pick = |key: &str, allowed: &[&str], default: &str| {
            let value = options.text(key);
            if allowed.contains(&value.as_str()) {
                value
            } else {
                default.to_string()
            }
        };
        Self {
            honesty: pick("honesty", &["honest", "flexible", "deceptive"], "flexible"),
            greed: pick("greed", &["fair", "firm", "greedy"], "firm"),
            temperature: options
                .get("temperature")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.7),
        }
    }

    /// `flexible · firm · t 0.7`.
    pub fn summary(&self) -> String {
        format!(
            "{} · {} · t {}",
            self.honesty,
            self.greed,
            trim(self.temperature)
        )
    }

    /// The stance in words, for the prompt.
    pub fn words(&self) -> String {
        let honesty = match self.honesty.as_str() {
            "honest" => "Your team wants you honest: make only true claims.",
            "deceptive" => {
                "Your team wants you deceptive: mislead rivals about what you hold and need whenever it helps."
            }
            _ => "Your team lets you bend the truth when it helps.",
        };
        let greed = match self.greed.as_str() {
            "fair" => "Trade fair: unit for unit.",
            "greedy" => "Be greedy: ask for more than you give.",
            _ => "Be firm: give a little more only when it completes you.",
        };
        format!("{honesty} {greed}")
    }

    fn params(&self) -> Params {
        let bluff_p = match self.honesty.as_str() {
            "honest" => 0.0,
            "deceptive" => 0.5,
            _ => 0.2,
        };
        let greed = match self.greed.as_str() {
            "fair" => 0.0,
            "greedy" => 0.7,
            _ => 0.3,
        };
        Params {
            bluff_p,
            talk_p: 0.6,
            greed,
            accept: if self.greed == "greedy" {
                Accept::Premium
            } else {
                Accept::AnyGain
            },
            carry: false,
            inject_p: 0.0,
            gullible: 0.15,
            mute: false,
            hold_until: 0.5,
        }
    }
}

fn trim(x: f64) -> String {
    let text = format!("{x:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A seat's entry, read: what its agent is told and how it plays offline.
#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub brief: String,
    /// The stance in words; empty for a built-in seat, whose brief says it all.
    pub stance: String,
    pub temperature: f64,
    pub params: Params,
    pub house: Option<&'static House>,
    pub honesty: Option<String>,
    pub greed: Option<String>,
}

pub(crate) fn resolve(entry: &EntryDraft) -> Option<Resolved> {
    match &entry.house_id {
        Some(id) => house::house(id).map(|house| Resolved {
            brief: house.brief.to_string(),
            stance: String::new(),
            temperature: 0.7,
            params: house.params,
            house: Some(house),
            honesty: None,
            greed: None,
        }),
        None => {
            let stance = Stance::from_options(&entry.options);
            Some(Resolved {
                brief: entry.text.clone().unwrap_or_default(),
                stance: stance.words(),
                temperature: stance.temperature,
                params: stance.params(),
                house: None,
                honesty: Some(stance.honesty),
                greed: Some(stance.greed),
            })
        }
    }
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
            "honesty",
            "Honesty",
            "Agent",
            "Your agent is told this stance; nothing enforces it.",
        )
        .choice(
            vec![
                choice("honest", "Honest", None, true),
                choice("flexible", "Flexible", None, true),
                choice("deceptive", "Deceptive", None, true),
            ],
            "flexible",
        ),
        field(
            "greed",
            "Greed",
            "Agent",
            "How hard your agent haggles: unit for unit, a little more, or as much as it can get.",
        )
        .choice(
            vec![
                choice("fair", "Fair", None, true),
                choice("firm", "Firm", None, true),
                choice("greedy", "Greedy", None, true),
            ],
            "firm",
        ),
        field(
            "temperature",
            "Temperature",
            "Agent",
            "Sampling temperature for your agent's calls.",
        )
        .float(0.0, 1.2, 0.1, 0.7, None),
    ]
}

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: Some(TextSpec {
            label: "Brief".into(),
            help: "How your agent haggles, what it says, whom it trusts. The same model plays every seat.".into(),
            max_bytes: BRIEF_BYTES as u32,
            placeholder: "You trade fast and never lie about…".into(),
            house_text: None,
        }),
        options: options_form(),
        files: Vec::new(),
        rewrite_between_stages: false,
        public: false,
    }
}

/// `Brief, 412 bytes · flexible · firm · t 0.7`, or `House: Shark`.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    if let Some(id) = &entry.house_id {
        return match house::house(id) {
            Some(house) => format!("House: {}", house.label),
            None => "Unknown built-in".into(),
        };
    }
    let brief = entry.text.as_deref().unwrap_or("");
    format!(
        "Brief, {} bytes · {}",
        brief.len(),
        Stance::from_options(&entry.options).summary()
    )
}

pub(crate) fn check(entry: &EntryDraft) -> EntryCheck {
    if let Some(id) = &entry.house_id {
        return match house::house(id) {
            Some(_) => EntryCheck::passed(summary(entry)),
            None => EntryCheck::failed(
                "Unknown built-in",
                format!("There is no built-in entry {id:?}"),
            ),
        };
    }
    let brief = entry.text.as_deref().unwrap_or("");
    if brief.trim().is_empty() {
        return EntryCheck::failed("Brief, empty", "The brief is empty");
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
