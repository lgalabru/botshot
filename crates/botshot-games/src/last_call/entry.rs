//! The entry: a brief and two knobs, the built-in seats, and the summary line.

use botshot_kit::settings::{Read, choice, field};
use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, HouseOption, SettingField, TextSpec};

use super::house::{self, Character, HOUSE, House, TEAM_FRAC};

pub(crate) const BRIEF_BYTES: usize = 800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Risk {
    Cautious,
    Normal,
    Bold,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cautious => "cautious",
            Self::Normal => "normal",
            Self::Bold => "bold",
        }
    }

    /// The most of its stack one stake may be, in percent.
    pub fn percent(self) -> i64 {
        match self {
            Self::Cautious => 25,
            Self::Normal => 50,
            Self::Bold => 100,
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "cautious" => Self::Cautious,
            "bold" => Self::Bold,
            _ => Self::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Knobs {
    pub risk: Risk,
    pub temperature: f64,
}

impl Knobs {
    pub fn from_options(options: &botshot_kit::Settings) -> Self {
        Self {
            risk: Risk::parse(&options.text("risk")),
            temperature: options
                .get("temperature")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5),
        }
    }

    /// `bold · t 0.5`.
    pub fn summary(&self) -> String {
        format!("{} · t {}", self.risk.as_str(), trim(self.temperature))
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
    pub knobs: Knobs,
    pub character: Character,
    pub frac: Option<f64>,
    pub house: Option<&'static House>,
}

pub(crate) fn resolve(entry: &EntryDraft) -> Option<Resolved> {
    match &entry.house_id {
        Some(id) => house::house(id).map(|house| Resolved {
            brief: house.brief.to_string(),
            knobs: Knobs {
                risk: Risk::Normal,
                temperature: 0.5,
            },
            character: house.character,
            frac: house.frac,
            house: Some(house),
        }),
        None => Some(Resolved {
            brief: entry.text.clone().unwrap_or_default(),
            knobs: Knobs::from_options(&entry.options),
            character: Character::Team,
            frac: Some(TEAM_FRAC),
            house: None,
        }),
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
            "risk",
            "Risk",
            "Agent",
            "The most of its stack your agent may stake on one hand: 25, 50 or 100 % (never below the blind).",
        )
        .choice(
            vec![
                choice("cautious", "Cautious (25 %)", None, true),
                choice("normal", "Normal (50 %)", None, true),
                choice("bold", "Bold (100 %)", None, true),
            ],
            "normal",
        ),
        field(
            "temperature",
            "Temperature",
            "Agent",
            "Sampling temperature for your agent's calls.",
        )
        .float(0.0, 1.2, 0.1, 0.5, None),
    ]
}

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: Some(TextSpec {
            label: "Brief".into(),
            help: "How your agent reads a launch and sizes its stake. The same model plays every seat."
                .into(),
            max_bytes: BRIEF_BYTES as u32,
            placeholder: "You distrust any chart that…".into(),
            house_text: None,
        }),
        options: options_form(),
        files: Vec::new(),
        rewrite_between_stages: false,
        public: false,
    }
}

/// `Brief, 412 bytes · bold · t 0.5`, or `House: Hype fader`.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    match resolve(entry) {
        Some(Resolved {
            house: Some(house), ..
        }) => format!("House: {}", house.label),
        Some(resolved) => format!(
            "Brief, {} bytes · {}",
            resolved.brief.len(),
            resolved.knobs.summary()
        ),
        None => "Unknown built-in".into(),
    }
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
