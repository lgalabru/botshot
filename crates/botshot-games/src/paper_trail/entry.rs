//! The entry: one reader file in the `reader` slot, its check and summary line, and the house
//! readers an organizer can seat.

use std::sync::Arc;
use std::time::Duration;

use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, Env, FileSlot, HouseOption};

use super::house::{self, HOUSES};
use super::settings::Rules;
use super::tape::sha256_hex;

/// How long loading a file to check it may take.
const LOAD_DEADLINE: Duration = Duration::from_secs(5);

pub(crate) const SLOT: &str = "reader";

pub(crate) fn spec(max_bytes: u64) -> EntrySpec {
    EntrySpec {
        text: None,
        options: Vec::new(),
        files: vec![FileSlot {
            slot: SLOT.into(),
            label: "Reader model".into(),
            help: "ONNX reader/1: reads the tape, rewrites its 1 KB case file.".into(),
            max_bytes,
            required: true,
            accept: ".onnx".into(),
            live: false,
        }],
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

/// A seat's reader file, read: its bytes, digest and where it came from.
#[derive(Debug, Clone)]
pub(crate) struct ReaderFile {
    pub bytes: Arc<[u8]>,
    pub digest: String,
    pub house: Option<&'static house::House>,
}

pub(crate) fn resolve(entry: &EntryDraft) -> Option<ReaderFile> {
    if let Some(id) = &entry.house_id {
        let house = house::house(id)?;
        return Some(ReaderFile {
            bytes: Arc::from(house.bytes),
            digest: sha256_hex(house.bytes),
            house: Some(house),
        });
    }
    let file = entry.file(SLOT)?;
    let bytes = file.bytes().ok()?;
    Some(ReaderFile {
        digest: sha256_hex(&bytes),
        bytes,
        house: None,
    })
}

/// `182.4 KiB`.
pub(crate) fn kib(bytes: u64) -> String {
    format!("{:.1} KiB", bytes as f64 / 1024.0)
}

/// `Reader · 182.4 KiB` or `House: Whale watcher`.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    if let Some(id) = &entry.house_id {
        return match house::house(id) {
            Some(house) => format!("House: {}", house.label),
            None => format!("House: {id}?"),
        };
    }
    match entry.file(SLOT) {
        Some(file) => format!("Reader · {}", kib(file.size)),
        None => "No reader".into(),
    }
}

/// What a loader's refusal is, by the runner's words: `bad_contract`, `not_pure`, `slow` or
/// `not_a_model`.
pub(crate) fn refusal_name(error: &str) -> &'static str {
    if error.starts_with("does not match the") {
        "bad_contract"
    } else if error.starts_with("not pure") {
        "not_pure"
    } else if error.contains("no answer within") {
        "slow"
    } else {
        "not_a_model"
    }
}

/// Checks an entry: at most `max_model_bytes` (`over_cap`); loads as `reader/1` (`not_a_model`
/// with the runner's message, or `bad_contract` naming the tensor); 300 qualification calls,
/// each under a fifth of the deadline (`slow`), the same input twice giving the same bytes
/// (`not_pure`).
pub(crate) fn check(rules: &Rules, entry: &EntryDraft, env: &Env) -> EntryCheck {
    let summary = summary(entry);
    let Some(loader) = env.loader.as_ref() else {
        return EntryCheck::failed(
            summary,
            "no_runner: this server cannot run model files, so Paper Trail cannot be played here",
        );
    };
    let (bytes, name) = if let Some(id) = &entry.house_id {
        match house::house(id) {
            Some(house) => (Arc::<[u8]>::from(house.bytes), format!("house {id}")),
            None => {
                return EntryCheck::failed(
                    summary,
                    format!("unknown_house: there is no house reader {id:?}"),
                );
            }
        }
    } else {
        let Some(file) = entry.file(SLOT) else {
            return EntryCheck::failed(summary, "no_reader: upload a reader file");
        };
        if file.size > rules.max_model_bytes {
            return EntryCheck::failed(
                summary,
                format!(
                    "over_cap: {} is {} bytes; the cap is {}",
                    file.filename, file.size, rules.max_model_bytes
                ),
            );
        }
        match file.bytes() {
            Ok(bytes) => (bytes, file.filename.clone()),
            Err(error) => return EntryCheck::failed(summary, format!("not_a_model: {error}")),
        }
    };
    if bytes.len() as u64 > rules.max_model_bytes {
        return EntryCheck::failed(
            summary,
            format!(
                "over_cap: {name} is {} bytes; the cap is {}",
                bytes.len(),
                rules.max_model_bytes
            ),
        );
    }
    if let Err(error) = loader.load_reader(&bytes, LOAD_DEADLINE) {
        return EntryCheck::failed(summary, format!("{}: {error}", refusal_name(&error)));
    }
    let deadline = Duration::from_micros(rules.deadline_ms * 1000 / 5);
    match loader.qualify_reader(&bytes, deadline) {
        Ok(measured) => EntryCheck {
            detail: Some(format!("{} bytes · {measured}", bytes.len())),
            ..EntryCheck::passed(summary)
        },
        Err(error) => {
            let name = refusal_name(&error);
            let detail = if name == "slow" {
                format!(
                    "slow: every call must answer within {} µs, a fifth of the deadline: {error}",
                    deadline.as_micros()
                )
            } else {
                format!("{name}: {error}")
            };
            EntryCheck::failed(summary, detail)
        }
    }
}
