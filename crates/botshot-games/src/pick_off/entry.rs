//! The entry: one model file in the `maker` slot, its check and summary line, and the house
//! makers.

use std::sync::Arc;
use std::time::Duration;

use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, Env, FileSlot, HouseOption, Loader};
use sha2::{Digest, Sha256};

use super::house::{self, HOUSES, House};
use super::market::LAYOUT;
use super::settings::Rules;

pub const SLOT: &str = "maker";
/// How long loading a file to check it may take.
const LOAD_DEADLINE: Duration = Duration::from_secs(5);

pub fn spec(cap: u64) -> EntrySpec {
    EntrySpec {
        text: None,
        options: Vec::new(),
        files: vec![FileSlot {
            slot: SLOT.into(),
            label: "Maker model".into(),
            help: format!(
                "ONNX maker, layout maker/1, at most {}. Quotes every step.",
                kib(cap)
            ),
            max_bytes: cap,
            required: true,
            accept: ".onnx".into(),
            live: false,
        }],
        rewrite_between_stages: false,
        public: false,
    }
}

pub fn house_options() -> Vec<HouseOption> {
    HOUSES
        .iter()
        .map(|house| HouseOption {
            id: house.id.into(),
            label: house.label.into(),
            description: house.description.into(),
        })
        .collect()
}

/// A seat's model, read.
#[derive(Debug, Clone)]
pub struct ModelFile {
    pub bytes: Arc<[u8]>,
    /// Lowercase hex SHA-256.
    pub digest: String,
    pub house: Option<&'static House>,
}

impl ModelFile {
    pub fn new(bytes: Arc<[u8]>, house: Option<&'static House>) -> Self {
        let digest = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Self {
            bytes,
            digest,
            house,
        }
    }

    pub fn size(&self) -> u64 {
        self.bytes.len() as u64
    }
}

/// The file a seat plays: a house maker's, or the one in its `maker` slot.
pub fn resolve(entry: &EntryDraft) -> Result<ModelFile, String> {
    if let Some(id) = &entry.house_id {
        let house = house::house(id).ok_or_else(|| format!("there is no house maker {id:?}"))?;
        return Ok(ModelFile::new(Arc::from(house.bytes), Some(house)));
    }
    let file = entry
        .file(SLOT)
        .ok_or_else(|| "no model in the maker slot".to_string())?;
    file.bytes().map(|bytes| ModelFile::new(bytes, None))
}

pub fn kib(bytes: u64) -> String {
    let kib = bytes as f64 / 1024.0;
    if kib >= 10.0 {
        format!("{kib:.0} KiB")
    } else {
        let text = format!("{kib:.1}");
        format!("{} KiB", text.trim_end_matches(".0"))
    }
}

/// `Maker · 14.2 KiB`, or `House: Flow reader`.
pub fn summary(entry: &EntryDraft) -> String {
    if let Some(id) = &entry.house_id {
        return match house::house(id) {
            Some(house) => format!("House: {}", house.label),
            None => format!("House: {id}?"),
        };
    }
    match entry.file(SLOT) {
        Some(file) => format!("Maker · {}", kib(file.size)),
        None => "Maker · no file".into(),
    }
}

/// Checks an entry: within `model_cap_bytes` (`over_cap`); loads as `maker/1` (`not_a_model`);
/// the runner's fixed 300 calls, each under a fifth of the deadline (`slow`), each action
/// finite (`invalid`).
pub fn check(rules: &Rules, entry: &EntryDraft, env: &Env) -> EntryCheck {
    let summary = summary(entry);
    let Some(loader) = env.loader.as_ref() else {
        return EntryCheck::failed(
            summary,
            "no_runner: this server cannot run model files, so Pick-Off cannot be played here",
        );
    };
    if let Some(id) = &entry.house_id {
        return if house::house(id).is_some() {
            EntryCheck::passed(summary)
        } else {
            EntryCheck::failed(
                summary,
                format!("unknown_house: there is no house maker {id:?}"),
            )
        };
    }
    let Some(file) = entry.file(SLOT) else {
        return EntryCheck::failed(summary, "missing: upload a maker model");
    };
    if file.size > rules.model_cap_bytes {
        return EntryCheck::failed(
            summary,
            format!(
                "over_cap: {} is {} bytes; the cap is {}",
                file.filename, file.size, rules.model_cap_bytes
            ),
        );
    }
    let bytes = match file.bytes() {
        Ok(bytes) => bytes,
        Err(error) => return EntryCheck::failed(summary, format!("not_a_model: {error}")),
    };
    if let Err(error) = loader.load_layout(&bytes, &LAYOUT, LOAD_DEADLINE) {
        return EntryCheck::failed(summary, format!("not_a_model: {error}"));
    }
    let deadline = qualify_deadline(rules);
    match qualify(loader.as_ref(), &bytes, deadline) {
        Ok(measured) => EntryCheck {
            detail: Some(format!("{} bytes · {measured}", file.size)),
            ..EntryCheck::passed(summary)
        },
        Err(error) => EntryCheck::failed(summary, qualify_error(&error, deadline)),
    }
}

/// Runs of the qualification at most: one that fails only on time is run again.
const QUALIFY_RUNS: usize = 3;

/// Qualifies a file. A run that fails because one call came late is repeated, up to
/// `QUALIFY_RUNS` in all: on a busy machine one call in 300 can wait out a stall of the host
/// that has nothing to do with the model, while a slow model is late in every run.
pub fn qualify(loader: &dyn Loader, bytes: &[u8], deadline: Duration) -> Result<String, String> {
    let mut result = loader.qualify_layout(bytes, &LAYOUT, deadline);
    for _ in 1..QUALIFY_RUNS {
        match &result {
            Err(error) if error.contains("no answer within") => {
                result = loader.qualify_layout(bytes, &LAYOUT, deadline);
            }
            _ => break,
        }
    }
    result
}

/// Every qualification call must answer within a fifth of the deadline.
pub fn qualify_deadline(rules: &Rules) -> Duration {
    Duration::from_micros(rules.deadline_ms * 1000 / 5)
}

/// The runner's refusal, named: `slow`, `invalid` or `not_a_model`.
pub fn qualify_error(error: &str, deadline: Duration) -> String {
    if error.contains("no answer within") {
        format!(
            "slow: every call must answer within {} µs, a fifth of the deadline: {error}",
            deadline.as_micros()
        )
    } else if error.contains("invalid action") {
        format!("invalid: every action must be four finite numbers: {error}")
    } else {
        format!("not_a_model: {error}")
    }
}
