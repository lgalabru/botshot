//! The entry: a brief and two knobs, the built-in desk heads, and the summary line.

use botshot_kit::settings::{Read, choice, field};
use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, HouseOption, SettingField, TextSpec};

use super::house::{self, BALANCED, BALANCED_BRIEF, HOUSE, House, Params};

pub(crate) const BRIEF_BYTES: usize = 800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pace {
    Slow,
    Normal,
    Fast,
}

impl Pace {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Normal => "normal",
            Self::Fast => "fast",
        }
    }

    /// The time between calls: 2×, 1× or 0.5× the think time.
    pub fn interval(self, think_ms: u64) -> u64 {
        match self {
            Self::Slow => think_ms * 2,
            Self::Normal => think_ms,
            Self::Fast => think_ms / 2,
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "slow" => Self::Slow,
            "fast" => Self::Fast,
            _ => Self::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Knobs {
    pub pace: Pace,
    pub temperature: f64,
}

impl Knobs {
    pub fn from_options(options: &botshot_kit::Settings) -> Self {
        Self {
            pace: Pace::parse(&options.text("pace")),
            temperature: options
                .get("temperature")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5),
        }
    }

    /// `fast · t 0.5`.
    pub fn summary(&self) -> String {
        format!("{} · t {}", self.pace.as_str(), trim(self.temperature))
    }
}

pub(crate) const HOUSE_KNOBS: Knobs = Knobs {
    pace: Pace::Normal,
    temperature: 0.5,
};

fn trim(x: f64) -> String {
    let text = format!("{x:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A desk head, read from an entry or a house option.
#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub brief: String,
    pub knobs: Knobs,
    pub params: Params,
    pub house: Option<&'static House>,
}

impl Resolved {
    pub fn of_house(house: &'static House) -> Self {
        Self {
            brief: house.brief.to_string(),
            knobs: HOUSE_KNOBS,
            params: house.params,
            house: Some(house),
        }
    }

    /// The id the record shows: the house option's, or `team`.
    pub fn id(&self) -> &'static str {
        self.house.map_or("team", |h| h.id)
    }
}

pub(crate) fn resolve(entry: &EntryDraft) -> Option<Resolved> {
    match &entry.house_id {
        Some(id) => house::house(id).map(Resolved::of_house),
        None => {
            let text = entry.text.clone().unwrap_or_default();
            Some(Resolved {
                brief: if text.trim().is_empty() {
                    BALANCED_BRIEF.to_string()
                } else {
                    text
                },
                knobs: Knobs::from_options(&entry.options),
                params: BALANCED,
                house: None,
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
            "pace",
            "Pace",
            "Desk head",
            "How often your house desk head is asked: every 2×, 1× or 0.5× the think time.",
        )
        .choice(
            vec![
                choice("slow", "Slow", None, true),
                choice("normal", "Normal", None, true),
                choice("fast", "Fast", None, true),
            ],
            "normal",
        ),
        field(
            "temperature",
            "Temperature",
            "Desk head",
            "Sampling temperature for your desk head's calls.",
        )
        .float(0.0, 1.2, 0.1, 0.5, None),
    ]
}

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: Some(TextSpec {
            label: "Brief".into(),
            help: "How your house desk head runs the desk when nobody is at the console.".into(),
            max_bytes: BRIEF_BYTES as u32,
            placeholder: "Run few agents with big capital…".into(),
            house_text: None,
        }),
        options: options_form(),
        files: Vec::new(),
        rewrite_between_stages: true,
        public: false,
    }
}

/// `Brief, 412 bytes · fast · t 0.5`, or `House: Spymaster`.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    match resolve(entry) {
        Some(Resolved {
            house: Some(house), ..
        }) => format!("House: {}", house.label),
        Some(resolved) => format!(
            "Brief, {} bytes · {}",
            entry.text.as_deref().unwrap_or("").len(),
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
                format!("There is no built-in desk head {id:?}"),
            ),
        };
    }
    let brief = entry.text.as_deref().unwrap_or("");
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
