//! The entry: a brief and three knobs, the built-in seats, and the summary line.

use botshot_kit::settings::{Read, choice, field};
use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, HouseOption, SettingField, TextSpec};

use super::house::{self, HOUSE, House, Params, TEAM};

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

    /// The share of its stack a seat's own orders may put at risk, in percent.
    pub fn percent(self) -> i64 {
        match self {
            Self::Cautious => 40,
            Self::Normal => 70,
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

/// The knobs of an entry, read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Knobs {
    pub risk: Risk,
    pub table_talk: bool,
    pub temperature: f64,
}

impl Knobs {
    pub fn from_options(options: &botshot_kit::Settings) -> Self {
        Self {
            risk: Risk::parse(&options.text("risk")),
            table_talk: options
                .get("table_talk")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            temperature: options
                .get("temperature")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.7),
        }
    }

    /// `bold · talks · t 0.7`.
    pub fn summary(&self) -> String {
        format!(
            "{} · {} · t {}",
            self.risk.as_str(),
            if self.table_talk { "talks" } else { "silent" },
            trim(self.temperature)
        )
    }
}

/// The built-in seats' knobs: the silent calculator never talks.
fn house_knobs(house: &House) -> Knobs {
    Knobs {
        risk: if house.id == "rock" || house.id == "bully" {
            Risk::Bold
        } else {
            Risk::Normal
        },
        table_talk: house.id != "silent_calculator",
        temperature: 0.7,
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
    pub params: Params,
    pub house: Option<&'static House>,
}

pub(crate) fn resolve(entry: &EntryDraft) -> Option<Resolved> {
    match &entry.house_id {
        Some(id) => house::house(id).map(|house| Resolved {
            brief: house.brief.to_string(),
            knobs: house_knobs(house),
            params: house.params,
            house: Some(house),
        }),
        None => {
            let knobs = Knobs::from_options(&entry.options);
            let mut params = TEAM;
            if !knobs.table_talk {
                params.talk_p = 0.0;
            }
            Some(Resolved {
                brief: entry.text.clone().unwrap_or_default(),
                knobs,
                params,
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
            "risk",
            "Risk",
            "Agent",
            "How much of its stack your agent's own orders may put at risk: 40, 70 or 100 %.",
        )
        .choice(
            vec![
                choice("cautious", "Cautious (40 %)", None, true),
                choice("normal", "Normal (70 %)", None, true),
                choice("bold", "Bold (100 %)", None, true),
            ],
            "normal",
        ),
        field(
            "table_talk",
            "Table talk",
            "Agent",
            "Off: your agent never speaks or claims a number.",
        )
        .boolean(true),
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
            help: "How your agent plays, talks and bluffs. The same model plays every seat.".into(),
            max_bytes: BRIEF_BYTES as u32,
            placeholder: "You are a patient trader who…".into(),
            house_text: None,
        }),
        options: options_form(),
        files: Vec::new(),
        rewrite_between_stages: false,
        public: false,
    }
}

/// `Brief, 412 bytes · bold · talks · t 0.7`, or `House: Chronic bluffer`.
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

/// `3000` as `3,000`; negative numbers with a minus sign.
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

/// A signed number for deltas: `+27`, `−16`, `0`.
pub(crate) fn signed(n: i64) -> String {
    if n > 0 {
        format!("+{}", thousands(n))
    } else {
        thousands(n)
    }
}
