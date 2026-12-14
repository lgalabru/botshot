//! The entry: a ladder of seven model files and the auto-drop rule, its check, its summary
//! line, the house seats and the fallback from a missing rung to the next smaller one.

use std::sync::Arc;
use std::time::Duration;

use botshot_kit::settings::{Read, choice, field};
use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, Env, FileSlot, HouseOption, SettingField};
use sha2::{Digest, Sha256};

use super::house::{self, HOUSES, House};
use super::settings::Rules;
use super::{RINGS, cap};

/// How long loading a file to check it may take.
const LOAD_DEADLINE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rule {
    Never,
    WhenSafe,
    Always,
}

impl Rule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::WhenSafe => "when_safe",
            Self::Always => "always",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text {
            "when_safe" => Self::WhenSafe,
            "always" => Self::Always,
            _ => Self::Never,
        }
    }
}

/// The auto-drop rule, read from an entry's options or a house seat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AutoDrop {
    pub rule: Rule,
    /// Credits clear of the line.
    pub margin: i64,
    /// Share of the ring before the rule may fire.
    pub after: f64,
}

impl AutoDrop {
    fn from_options(options: &botshot_kit::Settings) -> Self {
        Self {
            rule: Rule::parse(&options.text("auto_drop")),
            margin: options
                .get("auto_drop_margin")
                .and_then(|v| v.as_i64())
                .unwrap_or(300),
            after: options
                .get("auto_drop_after")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.1),
        }
    }

    fn of_house(house: &House) -> Self {
        Self {
            rule: Rule::parse(house.auto_drop),
            margin: house.margin,
            after: house.after,
        }
    }

    /// `drop when_safe +300`.
    pub fn summary(&self) -> String {
        match self.rule {
            Rule::WhenSafe => format!("drop when_safe +{}", self.margin),
            rule => format!("drop {}", rule.as_str()),
        }
    }
}

pub(crate) fn options() -> Vec<SettingField> {
    vec![
        field(
            "auto_drop",
            "Auto-drop",
            "Drops",
            "Drop a rung early without anyone pressing: never, when clear of the cut line, or always.",
        )
        .choice(
            vec![
                choice("never", "Never", None, true),
                choice("when_safe", "When safe", None, true),
                choice("always", "Always", None, true),
            ],
            "never",
        ),
        field(
            "auto_drop_margin",
            "Safe by",
            "Drops",
            "When safe means this many credits above the cut line.",
        )
        .int(0, 100_000, 300, Some("credits")),
        field(
            "auto_drop_after",
            "Not before",
            "Drops",
            "The rule waits until this share of the ring has run.",
        )
        .float(0.0, 0.9, 0.05, 0.1, None),
    ]
}

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: None,
        options: options(),
        files: (1..=RINGS)
            .map(|k| FileSlot {
                slot: format!("r{k}"),
                label: format!("Ring {k} model"),
                help: format!(
                    "ONNX Trader, at most {} KiB. Runs in ring {k}.",
                    cap(k) / 1024
                ),
                max_bytes: cap(k),
                required: k == RINGS,
                accept: ".onnx".into(),
                live: false,
            })
            .collect(),
        rewrite_between_stages: false,
        public: false,
    }
}

pub(crate) fn house_options() -> Vec<HouseOption> {
    HOUSES
        .iter()
        .map(|house| HouseOption {
            id: house.id.into(),
            label: house.label.into(),
            description: house.description.into(),
        })
        .collect()
}

/// One file of a ladder.
#[derive(Debug, Clone)]
pub(crate) struct RungFile {
    pub bytes: Arc<[u8]>,
    /// Lowercase hex SHA-256.
    pub digest: String,
}

impl RungFile {
    pub fn new(bytes: Arc<[u8]>) -> Self {
        let digest = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Self { bytes, digest }
    }

    pub fn size(&self) -> u64 {
        self.bytes.len() as u64
    }
}

/// A seat's entry, read: its files by ring (ring 1 first) and its rule.
#[derive(Debug, Clone)]
pub(crate) struct Ladder {
    pub files: [Option<RungFile>; RINGS],
    pub auto: AutoDrop,
    pub house: Option<&'static House>,
}

pub(crate) fn resolve(entry: &EntryDraft) -> Option<Ladder> {
    if let Some(id) = &entry.house_id {
        let house = house::house(id)?;
        let files = house::ladder(house.ladder)?;
        return Some(Ladder {
            files: std::array::from_fn(|k| Some(RungFile::new(Arc::from(files[k])))),
            auto: AutoDrop::of_house(house),
            house: Some(house),
        });
    }
    Some(Ladder {
        files: std::array::from_fn(|k| {
            let file = entry.file(&format!("r{}", k + 1))?;
            file.bytes().ok().map(RungFile::new)
        }),
        auto: AutoDrop::from_options(&entry.options),
        house: None,
    })
}

/// For each ring, the slot that runs in it: its own when it loaded, else the nearest smaller
/// one that did, never a larger one. `None` leaves the seat dark in that ring.
pub(crate) fn fallback(loaded: [bool; RINGS]) -> [Option<usize>; RINGS] {
    std::array::from_fn(|ring| (ring..RINGS).find(|&slot| loaded[slot]))
}

pub(crate) fn kib(bytes: u64) -> String {
    let kib = bytes as f64 / 1024.0;
    if kib >= 10.0 {
        format!("{kib:.0} KiB")
    } else {
        let text = format!("{kib:.1}");
        format!("{} KiB", text.trim_end_matches(".0"))
    }
}

/// `Ladder 7/7 · 227 KiB · drop when_safe +300`, or `House: Full stack`.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    if let Some(id) = &entry.house_id {
        return match house::house(id) {
            Some(house) => format!("House: {}", house.label),
            None => format!("House: {id}?"),
        };
    }
    let files: Vec<u64> = (1..=RINGS)
        .filter_map(|k| entry.file(&format!("r{k}")).map(|f| f.size))
        .collect();
    format!(
        "Ladder {}/{RINGS} · {} · {}",
        files.len(),
        kib(files.iter().sum()),
        AutoDrop::from_options(&entry.options).summary()
    )
}

/// Checks every file of an entry: within its slot's cap (`over_cap`), loads (`not_a_model`),
/// and passes the runner's qualification with every call under a fifth of the deadline
/// (`slow`); `r7` must be there (`missing_r7`). The detail lists each slot.
pub(crate) fn check(rules: &Rules, entry: &EntryDraft, env: &Env) -> EntryCheck {
    let summary = summary(entry);
    let Some(loader) = env.loader.as_ref() else {
        return EntryCheck::failed(
            summary,
            "no_runner: this server cannot run model files, so The Squeeze cannot be played here",
        );
    };
    if let Some(id) = &entry.house_id {
        return if house::house(id).is_some() {
            EntryCheck::passed(summary)
        } else {
            EntryCheck::failed(
                summary,
                format!("unknown_house: there is no house seat {id:?}"),
            )
        };
    }
    let qualify_deadline = Duration::from_micros(rules.deadline_ms * 1000 / 5);
    let mut lines = Vec::new();
    let mut errors = 0;
    let mut loaded = [false; RINGS];
    for k in 1..=RINGS {
        let slot = format!("r{k}");
        let Some(file) = entry.file(&slot) else {
            if k == RINGS {
                errors += 1;
                lines.push(format!(
                    "{slot}: missing_r7: the ring 7 model is required; it runs in the last ring and is every other rung's last fallback"
                ));
            } else {
                lines.push(format!("{slot}: empty"));
            }
            continue;
        };
        let limit = cap(k);
        if file.size > limit {
            errors += 1;
            lines.push(format!(
                "{slot}: over_cap: {} is {} bytes; ring {k}'s cap is {limit}",
                file.filename, file.size
            ));
            continue;
        }
        let bytes = match file.bytes() {
            Ok(bytes) => bytes,
            Err(error) => {
                errors += 1;
                lines.push(format!("{slot}: not_a_model: {error}"));
                continue;
            }
        };
        if let Err(error) = loader.load(&bytes, LOAD_DEADLINE) {
            errors += 1;
            lines.push(format!("{slot}: not_a_model: {error}"));
            continue;
        }
        match loader.qualify(&bytes, qualify_deadline) {
            Ok(measured) => {
                loaded[k - 1] = true;
                lines.push(format!("{slot}: {} bytes · {measured}", file.size));
            }
            Err(error) if error.contains("no answer within") => {
                errors += 1;
                lines.push(format!(
                    "{slot}: slow: every call must answer within {} µs, a fifth of the deadline: {error}",
                    qualify_deadline.as_micros()
                ));
            }
            Err(error) => {
                errors += 1;
                lines.push(format!("{slot}: not_a_model: {error}"));
            }
        }
    }
    if errors == 0 {
        // Say which rung each empty slot falls back to.
        let runs = fallback(loaded);
        for (k, line) in lines.iter_mut().enumerate() {
            if line.ends_with(": empty")
                && let Some(slot) = runs[k]
            {
                line.push_str(&format!(" (ring {} runs r{})", k + 1, slot + 1));
            }
        }
    }
    let detail = lines.join("\n");
    if errors == 0 {
        EntryCheck {
            detail: Some(detail),
            ..EntryCheck::passed(summary)
        }
    } else {
        EntryCheck::failed(summary, detail)
    }
}
