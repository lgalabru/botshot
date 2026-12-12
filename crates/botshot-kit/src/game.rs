//! The `Game` trait and the values that cross it (`docs/platform.md`, section 9).

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ctx::StageCtx;
use crate::models::Models;
use crate::wire::{CheckStatus, GameId, GameInfo, ResultRow, SeatKind, Settings, Standing};

pub use crate::wire::ModuleStageResult as StageResult;

/// A module game. The host keeps one value per game for the life of the server and calls it
/// from many threads, so a game keeps no match state in `self`: a stage's state lives in
/// `run_stage`, and what must outlive a stage goes into [`StageEnd`].
pub trait Game: Send + Sync + 'static {
    fn id(&self) -> GameId;
    fn info(&self, env: &Env) -> GameInfo;
    /// Checks the organizer's settings and fills in defaults. `Err` is shown to the organizer.
    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String>;
    fn stage_count(&self, settings: &Settings, seats: usize) -> u32;
    /// Checks one seat's entry. Called on every change, off the stage thread. The host has
    /// already checked the text's size, the options against the entry's form and each file
    /// against its slot.
    fn check_entry(&self, settings: &Settings, entry: &EntryDraft, env: &Env) -> EntryCheck;
    /// What stops the next stage from locking, in words. The host adds its own: too few seats,
    /// entries that have not passed their check.
    fn blockers(&self, settings: &Settings, seats: &[SeatBrief]) -> Vec<String>;
    /// Runs one stage to its end.
    fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd;
    fn standings(
        &self,
        settings: &Settings,
        seats: &[SeatBrief],
        results: &[StageResult],
    ) -> Vec<Standing>;
}

/// What the server has, for every game.
#[derive(Clone)]
pub struct Env {
    /// The model gateway: its menu and its calls.
    pub models: Arc<dyn Models>,
    /// Runs player-trained models, when the build has the runner.
    pub loader: Option<Arc<dyn Loader>>,
    /// The server's data directory, for games that keep fixed data of their own.
    pub data_dir: Option<PathBuf>,
}

impl fmt::Debug for Env {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Env")
            .field("models", &self.models.menu().len())
            .field("loader", &self.loader.is_some())
            .field("data_dir", &self.data_dir)
            .finish()
    }
}

pub use botshot_proto::policy::Layout;
pub use botshot_proto::reader::{
    READER_CONTEXT_LEN, READER_CONTRACT, READER_FILE_LEN, READER_ROW_LEN, READER_TAPE_LEN,
    READER_TAPE_ROWS,
};

/// Loads a player's model file as a pure function. The server implements it with the ONNX
/// runner Stop Hunt uses, whose models take one observation vector and give one action vector.
/// `load` and `qualify` hold a file to the Trader's shapes, [`Layout::TRADER`]; a game whose
/// models read something else names its own [`Layout`] and calls the `_layout` forms. A reader
/// (contract `reader/1`: a tape, a context and its own file in, the next file out, no state) is
/// loaded with `load_reader` and qualified with `qualify_reader`.
pub trait Loader: Send + Sync {
    fn max_model_bytes(&self) -> u64;
    fn load(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Policy>, String>;
    /// Loads a model and runs it over the runner's fixed set of observations, every call held
    /// to `deadline`. `Ok` says what was measured; `Err` says why the file does not qualify.
    fn qualify(&self, bytes: &[u8], deadline: Duration) -> Result<String, String>;

    /// [`Loader::load`] for a model of `layout`. A loader that runs only Traders refuses every
    /// other layout.
    fn load_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<Box<dyn Policy>, String> {
        if *layout == Layout::TRADER {
            self.load(bytes, deadline)
        } else {
            Err(only_traders(layout))
        }
    }

    /// [`Loader::qualify`] for a model of `layout`: the runner's fixed 300 calls, each of
    /// `layout.observation` numbers.
    fn qualify_layout(
        &self,
        bytes: &[u8],
        layout: &Layout,
        deadline: Duration,
    ) -> Result<String, String> {
        if *layout == Layout::TRADER {
            self.qualify(bytes, deadline)
        } else {
            Err(only_traders(layout))
        }
    }

    /// Loads a reader, contract `reader/1`. A loader without readers refuses every file.
    fn load_reader(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Reader>, String> {
        Err(no_readers())
    }

    /// Loads a reader and runs the runner's fixed 300 calls, each held to `deadline`, every
    /// tenth asked twice. `Ok` says what was measured; `Err` says why the file does not qualify,
    /// starting with the runner's words: `not a readable ONNX model`, `does not match the
    /// reader/1 contract`, `not pure`, or a call that gave `no answer within` the deadline.
    fn qualify_reader(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err(no_readers())
    }
}

fn no_readers() -> String {
    format!("this server does not run {READER_CONTRACT} models")
}

fn only_traders(layout: &Layout) -> String {
    format!(
        "this server runs only {} models, not {}",
        Layout::TRADER.name,
        layout.name
    )
}

/// Why a call to a loaded model gave no action. A game tells them apart because they cost
/// differently: a late call's state is thrown away, an invalid one's kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyError {
    /// The answer came at or after the deadline; the state it produced is discarded.
    Late { limit_ms: u64 },
    /// The model answered with something that is not an action (not a finite number, the
    /// wrong shape); the state is kept as it was.
    Invalid(String),
    /// The model could not be run at all.
    Failed(String),
}

impl PolicyError {
    /// `late`, `invalid` or `failed`: the status a game shows.
    pub fn status(&self) -> &'static str {
        match self {
            Self::Late { .. } => "late",
            Self::Invalid(_) => "invalid",
            Self::Failed(_) => "failed",
        }
    }
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Late { limit_ms } => write!(f, "no answer within {limit_ms} ms"),
            Self::Invalid(detail) => write!(f, "invalid action: {detail}"),
            Self::Failed(detail) => write!(f, "model failed: {detail}"),
        }
    }
}

impl std::error::Error for PolicyError {}

/// A loaded reader, contract `reader/1`: a pure function of its three inputs. The host keeps
/// nothing for it but the file it last returned, which the game hands back on the next call.
pub trait Reader: Send {
    /// One call: up to 128 tape rows of 16 numbers, the context, the file the last call
    /// returned; the next file out. `Late`, `Invalid` and `Failed` leave the caller's file as it
    /// was.
    fn read(
        &self,
        tape: &[f32; READER_TAPE_LEN],
        context: &[f32; READER_CONTEXT_LEN],
        file: &[f32; READER_FILE_LEN],
    ) -> Result<[f32; READER_FILE_LEN], PolicyError>;
}

/// A loaded model.
pub trait Policy: Send {
    /// One call: an observation in, an action out.
    fn call(&mut self, input: &[f32]) -> Result<Vec<f32>, PolicyError>;
    /// Forgets whatever the model carries between calls.
    fn reset(&mut self);
}

/// One uploaded file of an entry. Its bytes are read when first asked for.
#[derive(Clone)]
pub struct FileData {
    pub slot: String,
    pub filename: String,
    pub size: u64,
    /// Lowercase hex SHA-256 of the bytes.
    pub digest: String,
    source: Arc<Source>,
}

struct Source {
    path: Option<PathBuf>,
    bytes: OnceLock<Result<Arc<[u8]>, String>>,
}

impl FileData {
    /// A file held in memory, as tests make them.
    pub fn from_bytes(slot: &str, filename: &str, bytes: impl Into<Vec<u8>>) -> Self {
        let bytes: Vec<u8> = bytes.into();
        let cell = OnceLock::new();
        let digest = sha256_hex(&bytes);
        let size = bytes.len() as u64;
        let _ = cell.set(Ok(Arc::from(bytes)));
        Self {
            slot: slot.into(),
            filename: filename.into(),
            size,
            digest,
            source: Arc::new(Source {
                path: None,
                bytes: cell,
            }),
        }
    }

    /// A file stored on disk, as the host keeps them.
    pub fn from_path(slot: &str, filename: &str, size: u64, digest: &str, path: PathBuf) -> Self {
        Self {
            slot: slot.into(),
            filename: filename.into(),
            size,
            digest: digest.into(),
            source: Arc::new(Source {
                path: Some(path),
                bytes: OnceLock::new(),
            }),
        }
    }

    /// The file's bytes.
    pub fn bytes(&self) -> Result<Arc<[u8]>, String> {
        self.source
            .bytes
            .get_or_init(|| match &self.source.path {
                Some(path) => std::fs::read(path)
                    .map(Arc::from)
                    .map_err(|error| format!("the stored file could not be read: {error}")),
                None => Err("the file has no contents".into()),
            })
            .clone()
    }

    /// The bytes as UTF-8 text, for slots that hold text or JSON.
    pub fn text(&self) -> Result<String, String> {
        String::from_utf8(self.bytes()?.to_vec())
            .map_err(|_| format!("{} is not UTF-8 text", self.filename))
    }
}

impl fmt::Debug for FileData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileData")
            .field("slot", &self.slot)
            .field("filename", &self.filename)
            .field("size", &self.size)
            .field("digest", &self.digest)
            .finish()
    }
}

impl PartialEq for FileData {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot && self.filename == other.filename && self.digest == other.digest
    }
}

/// A seat's entry as a game reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntryDraft {
    pub text: Option<String>,
    /// Already checked against the entry's form, defaults filled in.
    pub options: Settings,
    pub files: Vec<FileData>,
    /// The built-in entry an organizer seated, instead of the above.
    pub house_id: Option<String>,
}

impl EntryDraft {
    pub fn text(text: &str) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    pub fn house(house_id: &str) -> Self {
        Self {
            house_id: Some(house_id.into()),
            ..Self::default()
        }
    }

    pub fn option(mut self, key: &str, value: Value) -> Self {
        self.options.insert(key.into(), value);
        self
    }

    pub fn with_file(mut self, file: FileData) -> Self {
        self.files.retain(|f| f.slot != file.slot);
        self.files.push(file);
        self
    }

    /// The file in `slot`, if one was uploaded.
    pub fn file(&self, slot: &str) -> Option<&FileData> {
        self.files.iter().find(|file| file.slot == slot)
    }

    /// SHA-256 over the text, the options, each file's slot and digest, and the house id.
    pub fn digest(&self) -> String {
        let files: Vec<(&str, &str)> = self
            .files
            .iter()
            .map(|file| (file.slot.as_str(), file.digest.as_str()))
            .collect();
        entry_digest(
            self.text.as_deref(),
            &self.options,
            &files,
            self.house_id.as_deref(),
        )
    }
}

/// What a game says of an entry.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryCheck {
    pub status: CheckStatus,
    /// One line: "Brief, 412 bytes · thinks every 3rd step".
    pub summary: String,
    /// Why it failed, or what was measured.
    pub detail: Option<String>,
}

impl EntryCheck {
    pub fn passed(summary: impl Into<String>) -> Self {
        Self {
            status: CheckStatus::Passed,
            summary: summary.into(),
            detail: None,
        }
    }

    pub fn failed(summary: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            status: CheckStatus::Failed,
            summary: summary.into(),
            detail: Some(detail.into()),
        }
    }
}

/// One seat as a game sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatBrief {
    pub id: String,
    pub name: String,
    pub kind: SeatKind,
    /// The entry the seat plays with, if it has one.
    pub entry: Option<EntryDraft>,
    /// What the game carried over for this seat from earlier stages; `null` before any.
    pub carry: Value,
    /// Knocked out at the end of an earlier stage.
    pub eliminated: bool,
}

/// How a stage ended, as the game reports it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageEnd {
    /// The stage's name in results, "Round 1". The host uses `<stage_label> <n>` when `None`.
    pub label: Option<String>,
    pub rows: Vec<ResultRow>,
    pub summary: Value,
    /// Per seat: handed back in the next stage's `ctx.seats()` as `carry`. A seat left out
    /// keeps what it carried before.
    pub carry: BTreeMap<String, Value>,
    /// Seats out from now on.
    pub eliminated: Vec<String>,
    /// What the game carries over that belongs to no seat: the crowd's balances, a market's
    /// state. Handed back in the next stage's `ctx.match_carry()`. `null` keeps what was
    /// carried before.
    pub match_carry: Value,
}

impl StageEnd {
    /// What a stage returns after [`crate::Flow::Stop`]: the host discards it.
    pub fn stopped() -> Self {
        Self::default()
    }
}

/// An entry's digest, as `ModuleEntry.digest` shows it: SHA-256 over the text, the options,
/// each file's slot and digest, and the house id.
pub fn entry_digest(
    text: Option<&str>,
    options: &Settings,
    files: &[(&str, &str)],
    house_id: Option<&str>,
) -> String {
    let mut files = files.to_vec();
    files.sort();
    let body = serde_json::json!({
        "text": text, "options": options, "files": files, "house_id": house_id,
    });
    sha256_hex(body.to_string().as_bytes())
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loader that knows only the Trader, as every loader did before layouts.
    struct TraderOnly;

    impl Loader for TraderOnly {
        fn max_model_bytes(&self) -> u64 {
            1
        }

        fn load(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
            Err("loaded as a Trader".into())
        }

        fn qualify(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
            Ok("qualified as a Trader".into())
        }
    }

    #[test]
    fn a_trader_only_loader_takes_the_trader_layout_and_refuses_the_rest() {
        let deadline = Duration::from_millis(5);
        let loader = TraderOnly;
        assert_eq!(
            loader.qualify_layout(b"", &Layout::TRADER, deadline),
            Ok("qualified as a Trader".into())
        );
        assert_eq!(
            loader.load_layout(b"", &Layout::default(), deadline).err(),
            Some("loaded as a Trader".into())
        );
        let other = Layout {
            name: "other/1",
            observation: 8,
            state: 1,
            action: 1,
        };
        let refused = loader.qualify_layout(b"", &other, deadline).unwrap_err();
        assert_eq!(
            refused,
            "this server runs only trader/1 models, not other/1"
        );
        assert!(loader.load_layout(b"", &other, deadline).is_err());
    }

    #[test]
    fn a_loader_without_readers_refuses_them() {
        let deadline = Duration::from_millis(5);
        let refused = TraderOnly.qualify_reader(b"", deadline).unwrap_err();
        assert_eq!(refused, "this server does not run reader/1 models");
        assert!(TraderOnly.load_reader(b"", deadline).is_err());
    }
}
