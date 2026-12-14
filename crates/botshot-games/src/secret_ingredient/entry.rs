//! The entry (section 4): a menu note and an optional model file, its check and its summary.

use botshot_kit::{EntryCheck, EntryDraft, EntrySpec, Env, FileSlot, TextSpec};

use super::check;
use super::house;
use super::settings::Rules;

/// The live slot every upload goes to.
pub(crate) const SLOT: &str = "model";
/// The most a file may be in any match; a match's own cap is `max_model_bytes`.
pub(crate) const SLOT_BYTES: u64 = 1_048_576;

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: Some(TextSpec {
            label: "Menu note".into(),
            help: "One line for the commentators. Public at once.".into(),
            max_bytes: 160,
            placeholder: "Ridge on feeds, then a pit stop".into(),
            house_text: None,
        }),
        options: Vec::new(),
        files: vec![FileSlot {
            slot: SLOT.into(),
            label: "Model".into(),
            help: "ONNX, si/1 layout. Upload as often as you like during training.".into(),
            max_bytes: SLOT_BYTES,
            required: false,
            accept: ".onnx".into(),
            live: true,
        }],
        rewrite_between_stages: false,
        public: false,
    }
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

/// `Menu note · no model`, `Upload 0 · 9.2 KiB`, or `House: Line cook`.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    if let Some(id) = &entry.house_id {
        return match house::house(id) {
            Some(h) => format!("House: {}", h.label),
            None => format!("House: {id}?"),
        };
    }
    match entry.file(SLOT) {
        Some(file) => format!("Upload 0 · {}", kib(file.size)),
        None => {
            let note = entry.text.as_deref().map(str::trim).unwrap_or("");
            if note.is_empty() {
                "No model yet".into()
            } else {
                format!("{note} · no model")
            }
        }
    }
}

/// An entry passes with no file (the seat uploads in training); a file put before the lock is
/// checked as upload 0 will be.
pub(crate) fn check(rules: &Rules, entry: &EntryDraft, env: &Env) -> EntryCheck {
    let summary = summary(entry);
    let Some(loader) = env.loader.as_ref() else {
        return EntryCheck::failed(
            summary,
            "no_runner: this server cannot run model files, so Secret Ingredient cannot be played here",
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
    let Some(file) = entry.file(SLOT) else {
        return EntryCheck::passed(summary);
    };
    let bytes = match file.bytes() {
        Ok(bytes) => bytes,
        Err(error) => return EntryCheck::failed(summary, format!("not_a_model: {error}")),
    };
    let checked = check::check(
        loader.as_ref(),
        &bytes,
        rules.max_model_bytes,
        rules.deadline_ms,
    );
    match checked.code {
        None => EntryCheck {
            detail: Some(format!("{} bytes · {}", bytes.len(), checked.detail)),
            ..EntryCheck::passed(summary)
        },
        Some(code) => EntryCheck::failed(summary, format!("{code}: {}", checked.detail)),
    }
}
