//! What a running stage is handed: [`StageCtx`], over a [`Host`] the server (or the test host)
//! implements.
//!
//! A game's stage is a plain loop on the show clock:
//!
//! ```ignore
//! while ctx.wait_until(next_tick) == Flow::Go {
//!     for action in ctx.actions() { /* answer it */ }
//!     if ctx.clock_ms() >= next_tick { /* advance the game */ next_tick += 500; }
//!     ctx.publish();
//! }
//! ```

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::doc::{DocPatch, DocWriter, Visibility};
use crate::game::{FileData, Loader, SeatBrief};
use crate::models::Models;
use crate::rng::Rng;
use crate::wire::{ErrorCode, Settings};

/// The least time between two publishes: a game publishes at most ten times a second.
pub const PUBLISH_GAP_MS: u64 = 100;

/// Whether a stage goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Go,
    /// The stage was cancelled: return from `run_stage` at once.
    Stop,
}

/// Who sent an action.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Actor {
    Seat(String),
    Spectator(String),
    Organizer,
}

/// A game's answer to an action: the result's JSON, or an error code and a sentence.
pub type ActResult = Result<Value, (ErrorCode, String)>;

type ReplyFn = Box<dyn FnOnce(ActResult) + Send>;

/// One action, waiting for the game's answer.
pub struct Incoming {
    pub actor: Actor,
    /// The action as sent: `{ "type": "<name>", … }`.
    pub action: Value,
    /// The file of an `upload`: a live slot's file sent while the stage runs.
    file: Option<FileData>,
    reply: Option<ReplyFn>,
}

impl Incoming {
    pub fn new(
        actor: Actor,
        action: Value,
        reply: impl FnOnce(ActResult) + Send + 'static,
    ) -> Self {
        Self {
            actor,
            action,
            file: None,
            reply: Some(Box::new(reply)),
        }
    }

    /// A live slot's file, sent while the stage runs: an action of type `upload`,
    /// `{ type: "upload", slot, filename, bytes, digest }`, with the file at
    /// [`Incoming::file`]. An organizer's upload names the seat it is for in `seat_id`.
    pub fn upload(
        actor: Actor,
        seat_id: Option<&str>,
        file: FileData,
        reply: impl FnOnce(ActResult) + Send + 'static,
    ) -> Self {
        Self {
            actor,
            action: upload_action(seat_id, &file),
            file: Some(file),
            reply: Some(Box::new(reply)),
        }
    }

    /// The file an `upload` carries; `None` for every other action.
    pub fn file(&self) -> Option<&FileData> {
        self.file.as_ref()
    }

    /// The action's `type`.
    pub fn kind(&self) -> &str {
        self.action
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    pub fn reply(mut self, result: ActResult) {
        if let Some(reply) = self.reply.take() {
            reply(result);
        }
    }

    pub fn ok(self, result: Value) {
        self.reply(Ok(result));
    }

    pub fn refuse(self, code: ErrorCode, message: impl Into<String>) {
        self.reply(Err((code, message.into())));
    }
}

impl Drop for Incoming {
    /// An action a game drops unanswered is refused, so its sender is not left waiting.
    fn drop(&mut self) {
        if let Some(reply) = self.reply.take() {
            reply(Err((
                ErrorCode::Conflict,
                "the game did not take this action".into(),
            )));
        }
    }
}

impl std::fmt::Debug for Incoming {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Incoming")
            .field("actor", &self.actor)
            .field("action", &self.action)
            .finish()
    }
}

/// The JSON an `upload` action carries: everything about the file but its bytes.
pub fn upload_action(seat_id: Option<&str>, file: &FileData) -> Value {
    let mut action = serde_json::json!({
        "type": "upload", "slot": file.slot, "filename": file.filename,
        "bytes": file.size, "digest": file.digest,
    });
    if let Some(seat_id) = seat_id {
        action["seat_id"] = Value::from(seat_id);
    }
    action
}

/// Somebody in the crowd.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spectator {
    pub id: String,
    pub name: String,
    /// A salted digest of the network address the host saw at join, so a game can tell that
    /// several spectators came from one place without anyone learning the place. The salt is
    /// the match's own, so digests from two matches cannot be compared. Empty when the host saw
    /// no address, and always on the test host. The address itself is never kept.
    #[serde(default)]
    pub origin: String,
}

/// When a published file is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Release {
    /// At once.
    Now,
    /// When the stage ends. A cancelled stage's held files are dropped with it.
    AtEnd,
}

/// A file a game stores with the match, served with its media.
#[derive(Debug, Clone, PartialEq)]
pub struct PublishedFile {
    pub name: String,
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub release: Release,
}

/// Whether `name` can be a media file's name: 1 to 100 letters, digits, `.`, `_` or `-`, not
/// starting with `.`.
pub fn valid_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// What the host does for a running stage. The server implements it over a match; the test
/// host in `botshot_kit::testing` over a script and a fake clock.
pub trait Host: Send {
    /// The show clock: milliseconds of stage time, pauses excluded.
    fn clock_ms(&self) -> u64;
    /// Blocks until the show clock reaches `until_ms`, holding while the stage is paused. With
    /// `wake_on_action`, returns as soon as an action is waiting. `Flow::Stop` when the stage is
    /// cancelled.
    fn wait(&mut self, until_ms: u64, wake_on_action: bool) -> Flow;
    /// The actions that arrived since the last call, oldest first.
    fn actions(&mut self) -> Vec<Incoming>;
    /// Everyone who has joined the crowd, including during the stage.
    fn spectators(&self) -> Vec<Spectator>;
    /// Sends what changed to every viewer it concerns.
    fn publish(&mut self, patch: DocPatch);
    /// Writes a frame to the match record.
    fn record(&mut self, kind: &str, body: Value, visibility: Visibility);
    /// How many times the stage has been paused so far. The show clock holds through a pause
    /// but wall time does not, so a game whose model calls run on wall-time deadlines compares
    /// this before and after a wait to learn that one happened.
    fn pauses(&self) -> u64 {
        0
    }
    /// Stores a file with the match, served by the media routes now or when the stage ends.
    fn publish_file(&mut self, file: PublishedFile) -> Result<(), String> {
        Err(format!(
            "this host keeps no files ({} was not stored)",
            file.name
        ))
    }
}

/// What the host knows of a stage when it starts it.
pub struct StageSetup {
    pub match_id: String,
    pub stage: u32,
    pub stage_count: u32,
    /// The stage's seed, sealed in the record until the stage ends.
    pub seed: u64,
    pub settings: Settings,
    pub seats: Vec<SeatBrief>,
    /// What the previous stage left in [`crate::StageEnd::match_carry`]; `null` before any.
    pub match_carry: Value,
    /// The gateway, already wrapped so that every finished call is recorded.
    pub models: Arc<dyn Models>,
    pub loader: Option<Arc<dyn Loader>>,
}

/// A running stage, as its game sees it.
pub struct StageCtx {
    setup: StageSetup,
    host: Box<dyn Host>,
    doc: DocWriter,
    last_publish: Option<u64>,
    stopped: bool,
}

impl StageCtx {
    pub fn new(setup: StageSetup, host: Box<dyn Host>) -> Self {
        Self {
            setup,
            host,
            doc: DocWriter::default(),
            last_publish: None,
            stopped: false,
        }
    }

    pub fn match_id(&self) -> &str {
        &self.setup.match_id
    }

    /// The stage, from 0.
    pub fn stage(&self) -> u32 {
        self.setup.stage
    }

    pub fn stage_count(&self) -> u32 {
        self.setup.stage_count
    }

    /// The match's settings, as the game's `settings` returned them.
    pub fn settings(&self) -> &Settings {
        &self.setup.settings
    }

    /// Every seat, eliminated ones included (see [`SeatBrief::eliminated`]).
    pub fn seats(&self) -> &[SeatBrief] {
        &self.setup.seats
    }

    /// The seats still in.
    pub fn live_seats(&self) -> impl Iterator<Item = &SeatBrief> {
        self.setup.seats.iter().filter(|seat| !seat.eliminated)
    }

    pub fn seat(&self, id: &str) -> Option<&SeatBrief> {
        self.setup.seats.iter().find(|seat| seat.id == id)
    }

    /// What the previous stage left for the match as a whole; `null` in the first stage.
    pub fn match_carry(&self) -> &Value {
        &self.setup.match_carry
    }

    /// The show clock: milliseconds of stage time, pauses excluded.
    pub fn clock_ms(&self) -> u64 {
        self.host.clock_ms()
    }

    /// How many times the stage has been paused so far. The show clock holds during a pause,
    /// but a model call's deadline is wall time: a call that was in flight across a pause has
    /// usually timed out by the resume. Compare this before and after a wait to find out.
    pub fn pauses(&self) -> u64 {
        self.host.pauses()
    }

    /// True once the stage was cancelled.
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// Sleeps until the show clock reaches `ms`. A pause holds the clock inside the call. A
    /// publish held back by the rate limit goes out while sleeping.
    pub fn sleep_until(&mut self, ms: u64) -> Flow {
        self.wait(ms, false)
    }

    /// As [`StageCtx::sleep_until`], but returns as soon as an action arrives, so an answer
    /// never waits for the next tick. Check `clock_ms()` to tell which happened.
    pub fn wait_until(&mut self, ms: u64) -> Flow {
        self.wait(ms, true)
    }

    fn wait(&mut self, until: u64, wake: bool) -> Flow {
        loop {
            if self.stopped {
                return Flow::Stop;
            }
            let now = self.host.clock_ms();
            if self.doc.is_dirty() && self.publish_due() <= now {
                self.send();
            }
            if now >= until {
                return Flow::Go;
            }
            let target = if self.doc.is_dirty() {
                until.min(self.publish_due())
            } else {
                until
            };
            if self.host.wait(target, wake) == Flow::Stop {
                self.stopped = true;
                return Flow::Stop;
            }
            if wake && self.host.clock_ms() < target {
                return Flow::Go;
            }
        }
    }

    /// The actions that arrived since the last call. Each must be answered, with
    /// [`Incoming::ok`] or [`Incoming::refuse`]; one dropped unanswered is refused for you. The
    /// sender waits at most two seconds.
    pub fn actions(&mut self) -> Vec<Incoming> {
        self.host.actions()
    }

    /// Everyone in the crowd, including those who joined during the stage.
    pub fn spectators(&self) -> Vec<Spectator> {
        self.host.spectators()
    }

    /// The live document. Changes go out with the next [`StageCtx::publish`].
    pub fn doc(&mut self) -> &mut DocWriter {
        self.doc.now_ms = self.host.clock_ms();
        &mut self.doc
    }

    /// Sends what changed, now if the last publish was at least 100 ms of show time ago, or else
    /// as soon as it may: during the next sleep, or when the stage ends.
    pub fn publish(&mut self) {
        if self.doc.is_dirty() && !self.stopped && self.publish_due() <= self.host.clock_ms() {
            self.send();
        }
    }

    fn publish_due(&self) -> u64 {
        self.last_publish.map_or(0, |last| last + PUBLISH_GAP_MS)
    }

    fn send(&mut self) {
        let mut patch = self.doc.take();
        patch.stage = self.setup.stage;
        patch.clock_ms = self.host.clock_ms();
        for posted in &patch.events {
            let body =
                serde_json::json!({ "event": posted.event, "visibility": posted.visibility });
            self.host
                .record("doc_event", body, posted.visibility.clone());
        }
        self.host.publish(patch);
        self.last_publish = Some(self.host.clock_ms());
    }

    /// Called by the host when `run_stage` returns: whatever is still held goes out.
    pub fn finish(&mut self) {
        if self.stopped || !self.doc.is_dirty() {
            return;
        }
        let due = self.publish_due();
        if self.host.clock_ms() < due && self.host.wait(due, false) == Flow::Stop {
            self.stopped = true;
            return;
        }
        self.send();
    }

    /// Writes a frame of the game's own to the match record. Doc events and model calls are
    /// recorded for you.
    pub fn record(&mut self, kind: &str, body: Value, visibility: Visibility) {
        self.host.record(kind, body, visibility);
    }

    /// Stores a file with the match, served by the media routes (`GET
    /// /api/matches/{id}/media/{name}`): at once with [`Release::Now`], when the stage ends with
    /// [`Release::AtEnd`]. A file with the name of one already stored replaces it.
    pub fn publish_file(
        &mut self,
        name: &str,
        bytes: Vec<u8>,
        content_type: &str,
        release: Release,
    ) -> Result<(), String> {
        if !valid_file_name(name) {
            return Err(format!(
                "{name:?} is not a file name: 1 to 100 letters, digits, '.', '_' or '-'"
            ));
        }
        self.host.publish_file(PublishedFile {
            name: name.into(),
            bytes,
            content_type: content_type.into(),
            release,
        })
    }

    /// Takes `text` out of the public replay for good: a spectator's line an organizer removed.
    /// Writes a `redaction` frame for organizers; a host serves the public replay with every
    /// whole line equal to `text` in any string replaced by `[removed]` (see
    /// [`crate::doc::redact`]). The organizers' replay and the record keep it. The live
    /// document is the game's to keep clean: once redacted, the text must not be sent again.
    pub fn redact(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.host.record(
            crate::doc::REDACTION_KIND,
            serde_json::json!({ "text": text }),
            Visibility::Admin,
        );
    }

    /// The model gateway. Every call that finishes is recorded with its request, answer, usage,
    /// cost and latency, at organizer visibility.
    pub fn models(&self) -> Arc<dyn Models> {
        self.setup.models.clone()
    }

    /// Loads player-trained model files, when the build has the runner.
    pub fn loader(&self) -> Option<Arc<dyn Loader>> {
        self.setup.loader.clone()
    }

    /// A random stream seeded from the match seed, the stage and `label`, so a stage can be
    /// re-run with the same draws.
    pub fn rng(&self, label: &str) -> Rng {
        Rng::for_stage(self.setup.seed, self.setup.stage, label)
    }
}
