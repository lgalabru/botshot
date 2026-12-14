//! An in-memory host, for testing a game with no server (`--features testing`).
//!
//! [`TestMatch`] plays a whole match: it checks the settings and the entries the way the server
//! does, runs every stage on a fake show clock that never really sleeps, hands carry-over and
//! eliminations from one stage to the next, delivers scripted actions and crowd joins at the
//! show time they are scripted for, and keeps everything the game published and recorded.
//!
//! ```ignore
//! let run = TestMatch::new(MyGame)
//!     .preset("quick_test")
//!     .seat("Kestrel", EntryDraft::text("Be bold."))
//!     .seat("Osprey", EntryDraft::text("Be careful."))
//!     .spectator("Fan")
//!     .act(0, 1_500, Actor::Seat("s1".into()), json!({"type": "chat", "text": "hi"}))
//!     .run();
//! assert_eq!(run.stages.len(), 2);
//! let public = run.stages[0].view(&Viewer::Public);
//! ```
//!
//! Seats are numbered `s1`, `s2`, … in the order they are added; spectators `c1`, `c2`, ….

use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::ctx::{
    ActResult, Actor, Flow, Host, Incoming, PublishedFile, Release, Spectator, StageCtx,
    StageSetup, upload_action,
};
use crate::doc::{DocPatch, DocState, Viewer, Visibility};
use crate::game::{
    EntryCheck, EntryDraft, Env, FileData, Game, Loader, SeatBrief, StageEnd, StageResult,
};
use crate::models::Models;
use crate::offline::OfflineModels;
use crate::recorded::{RecordedModels, call_body};
use crate::wire::{
    CheckStatus, Doc, DocEvent, RecordHead, ResultRow, SeatKind, Settings, Standing,
};

/// A stage that runs past this much show time is taken to be stuck.
const LONGEST_STAGE_MS: u64 = 24 * 3600 * 1000;

/// One frame the game, or the host on its behalf, wrote to the record.
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    pub at_ms: u64,
    pub kind: String,
    pub body: Value,
    pub visibility: Visibility,
}

/// One action and the game's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Replied {
    pub at_ms: u64,
    pub actor: Actor,
    pub action: Value,
    pub result: ActResult,
}

/// A file the game published, and the show time it was served from.
#[derive(Debug, Clone, PartialEq)]
pub struct Served {
    pub at_ms: u64,
    pub file: PublishedFile,
}

/// Everything one stage did.
#[derive(Debug, Clone)]
pub struct StageRun {
    pub stage: u32,
    /// `None` when the stage was cancelled.
    pub end: Option<StageEnd>,
    /// Every publish, in order, as the host received it.
    pub patches: Vec<DocPatch>,
    /// The document at the end, as the host keeps it.
    pub doc: DocState,
    pub records: Vec<Recorded>,
    pub replies: Vec<Replied>,
    /// The files the game published, in the order they were served: those held for the end
    /// come last, and only when the stage was not cancelled.
    pub files: Vec<Served>,
    /// The show clock when the stage returned.
    pub clock_ms: u64,
}

impl StageRun {
    /// The document as `viewer` holds it at the end of the stage.
    pub fn view(&self, viewer: &Viewer) -> Doc {
        self.doc.snapshot(viewer)
    }

    /// Every event `viewer` was sent, in order.
    pub fn events(&self, viewer: &Viewer) -> Vec<DocEvent> {
        self.patches
            .iter()
            .flat_map(|patch| patch.events.iter())
            .filter_map(|posted| posted.for_viewer(viewer))
            .collect()
    }

    /// The model calls the host recorded.
    pub fn model_calls(&self) -> Vec<&Value> {
        self.records_of("model_call")
    }

    pub fn records_of(&self, kind: &str) -> Vec<&Value> {
        self.records
            .iter()
            .filter(|record| record.kind == kind)
            .map(|record| &record.body)
            .collect()
    }

    /// The file served under `name` (the last one, when a name was published twice).
    pub fn file(&self, name: &str) -> Option<&Served> {
        self.files
            .iter()
            .rev()
            .find(|served| served.file.name == name)
    }

    /// The texts the game redacted with [`StageCtx::redact`].
    pub fn redactions(&self) -> Vec<String> {
        self.records_of(crate::doc::REDACTION_KIND)
            .into_iter()
            .filter_map(|body| body["text"].as_str().map(str::to_string))
            .collect()
    }

    /// Every patch the public tier was sent, as a public replay serves it: redacted lines
    /// replaced.
    pub fn public_replay(&self) -> Vec<Value> {
        let texts = self.redactions();
        self.patches
            .iter()
            .filter_map(|patch| patch.cut(&Viewer::Public))
            .map(|update| {
                let mut value = serde_json::to_value(update).unwrap_or(Value::Null);
                crate::doc::redact(&mut value, &texts);
                value
            })
            .collect()
    }

    /// The answer to the `n`th scripted action of this stage.
    pub fn reply(&self, n: usize) -> &ActResult {
        &self.replies[n].result
    }
}

/// A whole match, played.
#[derive(Debug, Clone)]
pub struct MatchRun {
    pub stages: Vec<StageRun>,
    pub results: Vec<StageResult>,
    pub standings: Vec<Standing>,
    /// The seats as they ended: carry-over and eliminations applied.
    pub seats: Vec<SeatBrief>,
}

enum Scripted {
    Act(Actor, Value),
    Upload(Actor, Option<String>, FileData),
    Join(String),
    Cancel,
    Pause,
}

struct Cue {
    stage: u32,
    at_ms: u64,
    what: Scripted,
}

/// A match on the test host. See the module's documentation.
pub struct TestMatch {
    game: Arc<dyn Game>,
    env: Env,
    raw: Settings,
    seed: u64,
    seats: Vec<SeatBrief>,
    spectators: Vec<Spectator>,
    cues: Vec<Cue>,
    match_carry: Value,
}

impl TestMatch {
    pub fn new(game: impl Game) -> Self {
        Self::shared(Arc::new(game))
    }

    pub fn shared(game: Arc<dyn Game>) -> Self {
        Self {
            game,
            env: Env {
                models: Arc::new(OfflineModels::new()),
                loader: None,
                data_dir: None,
            },
            raw: Settings::new(),
            seed: 1,
            seats: Vec::new(),
            spectators: Vec::new(),
            cues: Vec::new(),
            match_carry: Value::Null,
        }
    }

    /// Starts from one of the game's presets. Later `setting` calls override it.
    pub fn preset(mut self, id: &str) -> Self {
        let info = self.game.info(&self.env);
        let preset = info
            .presets
            .iter()
            .find(|preset| preset.id == id)
            .unwrap_or_else(|| panic!("{} has no preset {id:?}", info.name));
        self.raw.extend(preset.settings.clone());
        self
    }

    pub fn setting(mut self, key: &str, value: Value) -> Self {
        self.raw.insert(key.into(), value);
        self
    }

    /// The match seed. Each stage's seed is derived from it.
    pub fn seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// The gateway calls go to. The offline test model unless set.
    pub fn models(mut self, models: Arc<dyn Models>) -> Self {
        self.env.models = models;
        self
    }

    /// The runner player model files are loaded with. None unless set.
    pub fn loader(mut self, loader: Arc<dyn Loader>) -> Self {
        self.env.loader = Some(loader);
        self
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    fn add_seat(mut self, name: &str, kind: SeatKind, entry: Option<EntryDraft>) -> Self {
        let id = format!("s{}", self.seats.len() + 1);
        self.seats.push(SeatBrief {
            id,
            name: name.into(),
            kind,
            entry,
            carry: Value::Null,
            eliminated: false,
        });
        self
    }

    /// A player seat with this entry.
    pub fn seat(self, name: &str, entry: EntryDraft) -> Self {
        self.add_seat(name, SeatKind::Player, Some(entry))
    }

    /// A player seat with no entry.
    pub fn empty_seat(self, name: &str) -> Self {
        self.add_seat(name, SeatKind::Player, None)
    }

    /// A seat with one of the game's built-in entries.
    pub fn house(self, name: &str, house_id: &str) -> Self {
        self.add_seat(name, SeatKind::House, Some(EntryDraft::house(house_id)))
    }

    /// Somebody who joins the crowd before the first stage.
    pub fn spectator(mut self, name: &str) -> Self {
        let id = format!("c{}", self.spectators.len() + 1);
        self.spectators.push(Spectator {
            id,
            name: name.into(),
            origin: String::new(),
        });
        self
    }

    /// An action sent during `stage` when the show clock reads `at_ms`.
    pub fn act(mut self, stage: u32, at_ms: u64, actor: Actor, action: Value) -> Self {
        self.cues.push(Cue {
            stage,
            at_ms,
            what: Scripted::Act(actor, action),
        });
        self
    }

    /// A live slot's file sent during `stage` at `at_ms`, as the server's upload route hands
    /// it to the stage: an `upload` action carrying the file. `actor` is the seat that sent it;
    /// for an organizer's upload use [`TestMatch::upload_for`].
    pub fn upload_at(mut self, stage: u32, at_ms: u64, actor: Actor, file: FileData) -> Self {
        self.cues.push(Cue {
            stage,
            at_ms,
            what: Scripted::Upload(actor, None, file),
        });
        self
    }

    /// An organizer's upload for `seat_id`.
    pub fn upload_for(mut self, stage: u32, at_ms: u64, seat_id: &str, file: FileData) -> Self {
        self.cues.push(Cue {
            stage,
            at_ms,
            what: Scripted::Upload(Actor::Organizer, Some(seat_id.into()), file),
        });
        self
    }

    /// Somebody who joins the crowd during `stage`. Ids continue after the ones added with
    /// [`TestMatch::spectator`], in the order joins happen.
    pub fn join_at(mut self, stage: u32, at_ms: u64, name: &str) -> Self {
        self.cues.push(Cue {
            stage,
            at_ms,
            what: Scripted::Join(name.into()),
        });
        self
    }

    /// The organizer cancels `stage` at `at_ms`. The stage is then run again, as a server
    /// would after the organizer starts it again.
    pub fn cancel_at(mut self, stage: u32, at_ms: u64) -> Self {
        self.cues.push(Cue {
            stage,
            at_ms,
            what: Scripted::Cancel,
        });
        self
    }

    /// The organizer pauses `stage` at `at_ms` and resumes it at once. The fake show clock holds
    /// through a pause anyway; what the game sees is [`StageCtx::pauses`] going up, as it would
    /// after a real pause during which its model calls timed out.
    pub fn pause_at(mut self, stage: u32, at_ms: u64) -> Self {
        self.cues.push(Cue {
            stage,
            at_ms,
            what: Scripted::Pause,
        });
        self
    }

    /// The settings after the game checked them.
    pub fn settings(&self) -> Settings {
        self.game
            .settings(&self.raw, &self.env)
            .unwrap_or_else(|reason| panic!("the settings were refused: {reason}"))
    }

    /// What the game says of each seat's entry.
    pub fn checks(&self) -> Vec<(String, EntryCheck)> {
        let settings = self.settings();
        self.seats
            .iter()
            .filter_map(|seat| {
                let entry = seat.entry.as_ref()?;
                Some((
                    seat.id.clone(),
                    self.game.check_entry(&settings, entry, &self.env),
                ))
            })
            .collect()
    }

    /// What the game says stops the first stage from locking.
    pub fn blockers(&self) -> Vec<String> {
        self.game.blockers(&self.settings(), &self.seats)
    }

    /// Plays every stage. Panics, with the reason, if the settings are refused, an entry fails
    /// its check, or the game reports a blocker: a test that wants those calls
    /// [`TestMatch::checks`] and [`TestMatch::blockers`] instead.
    pub fn run(mut self) -> MatchRun {
        let settings = self.settings();
        for (seat, check) in self.checks() {
            assert_eq!(
                check.status,
                CheckStatus::Passed,
                "{seat}'s entry failed its check: {:?}",
                check.detail
            );
        }
        let blockers = self.blockers();
        assert!(blockers.is_empty(), "blocked: {blockers:?}");
        let count = self.game.stage_count(&settings, self.seats.len());
        let mut stages = Vec::new();
        let mut results: Vec<StageResult> = Vec::new();
        let mut stage = 0;
        while stage < count {
            let run = self.play_stage(stage, &settings);
            let Some(end) = run.end.clone() else {
                // A cancelled stage is void; its cues have fired, so the rerun goes clean.
                self.cues
                    .retain(|cue| cue.stage != stage || cue.at_ms > run.clock_ms);
                stages.push(run);
                continue;
            };
            for (seat_id, carry) in &end.carry {
                if let Some(seat) = self.seats.iter_mut().find(|seat| &seat.id == seat_id) {
                    seat.carry = carry.clone();
                }
            }
            if !end.match_carry.is_null() {
                self.match_carry = end.match_carry.clone();
            }
            for seat_id in &end.eliminated {
                if let Some(seat) = self.seats.iter_mut().find(|seat| &seat.id == seat_id) {
                    seat.eliminated = true;
                }
            }
            results.push(StageResult {
                stage,
                label: end.label.clone().unwrap_or_else(|| {
                    format!("{} {}", self.game.info(&self.env).stage_label, stage + 1)
                }),
                ended_at: String::new(),
                voided: false,
                rows: end.rows.clone(),
                summary: end.summary.clone(),
                record_head: RecordHead {
                    seq: 0,
                    hash: String::new(),
                },
            });
            stages.push(run);
            stage += 1;
        }
        let standings = self.game.standings(&settings, &self.seats, &results);
        MatchRun {
            stages,
            results,
            standings,
            seats: self.seats,
        }
    }

    fn play_stage(&mut self, stage: u32, settings: &Settings) -> StageRun {
        let captured = Arc::new(Mutex::new(Captured {
            doc: DocState::new(stage),
            ..Captured::default()
        }));
        let clock = Arc::new(Mutex::new(0u64));
        let mut cues: Vec<(u64, Scripted)> = Vec::new();
        let mut kept = Vec::new();
        for cue in self.cues.drain(..) {
            if cue.stage == stage {
                cues.push((cue.at_ms, clone_scripted(&cue.what)));
            }
            kept.push(cue);
        }
        self.cues = kept;
        cues.sort_by_key(|(at, _)| *at);
        let recorder = captured.clone();
        let call_clock = clock.clone();
        let models = Arc::new(RecordedModels::new(
            self.env.models.clone(),
            Arc::new(move |result| {
                let at_ms = *lock(&call_clock);
                lock(&recorder).records.push(Recorded {
                    at_ms,
                    kind: "model_call".into(),
                    body: call_body(result),
                    visibility: Visibility::Admin,
                });
            }),
        ));
        let host = TestHost {
            clock: clock.clone(),
            cues: cues.into(),
            inbox: Vec::new(),
            spectators: self.spectators.clone(),
            captured: captured.clone(),
            pauses: 0,
        };
        let setup = StageSetup {
            match_id: "test".into(),
            stage,
            stage_count: self.game.stage_count(settings, self.seats.len()),
            seed: self.seed ^ u64::from(stage).wrapping_mul(0x9E37_79B9_7F4A_7C15),
            settings: settings.clone(),
            seats: self.seats.clone(),
            match_carry: self.match_carry.clone(),
            models,
            loader: self.env.loader.clone(),
        };
        let mut ctx = StageCtx::new(setup, Box::new(host));
        let end = self.game.run_stage(&mut ctx);
        ctx.finish();
        let stopped = ctx.stopped();
        drop(ctx);
        let mut captured = std::mem::take(&mut *lock(&captured));
        if !stopped {
            let at_ms = *lock(&clock);
            let held = std::mem::take(&mut captured.held);
            captured
                .files
                .extend(held.into_iter().map(|file| Served { at_ms, file }));
        }
        self.spectators = captured.spectators_after.unwrap_or(self.spectators.clone());
        let clock_ms = *lock(&clock);
        StageRun {
            stage,
            end: (!stopped).then_some(end),
            patches: captured.patches,
            doc: captured.doc,
            records: captured.records,
            replies: captured.replies,
            files: captured.files,
            clock_ms,
        }
    }
}

fn clone_scripted(what: &Scripted) -> Scripted {
    match what {
        Scripted::Act(actor, action) => Scripted::Act(actor.clone(), action.clone()),
        Scripted::Upload(actor, seat, file) => {
            Scripted::Upload(actor.clone(), seat.clone(), file.clone())
        }
        Scripted::Join(name) => Scripted::Join(name.clone()),
        Scripted::Cancel => Scripted::Cancel,
        Scripted::Pause => Scripted::Pause,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Default)]
struct Captured {
    patches: Vec<DocPatch>,
    doc: DocState,
    records: Vec<Recorded>,
    replies: Vec<Replied>,
    files: Vec<Served>,
    held: Vec<PublishedFile>,
    spectators_after: Option<Vec<Spectator>>,
}

struct TestHost {
    clock: Arc<Mutex<u64>>,
    cues: std::collections::VecDeque<(u64, Scripted)>,
    inbox: Vec<Incoming>,
    spectators: Vec<Spectator>,
    captured: Arc<Mutex<Captured>>,
    pauses: u64,
}

impl TestHost {
    fn now(&self) -> u64 {
        *lock(&self.clock)
    }

    fn set_now(&self, ms: u64) {
        let mut clock = lock(&self.clock);
        *clock = (*clock).max(ms);
        assert!(
            *clock < LONGEST_STAGE_MS,
            "the stage ran past a day of show time: is its loop missing an end?"
        );
    }
}

impl Host for TestHost {
    fn clock_ms(&self) -> u64 {
        self.now()
    }

    fn wait(&mut self, until_ms: u64, wake_on_action: bool) -> Flow {
        if wake_on_action && !self.inbox.is_empty() {
            return Flow::Go;
        }
        while self.cues.front().is_some_and(|(at, _)| *at <= until_ms) {
            let (at, what) = self.cues.pop_front().expect("a cue");
            self.set_now(at);
            match what {
                Scripted::Cancel => return Flow::Stop,
                Scripted::Pause => self.pauses += 1,
                Scripted::Join(name) => {
                    let id = format!("c{}", self.spectators.len() + 1);
                    self.spectators.push(Spectator {
                        id,
                        name,
                        origin: String::new(),
                    });
                    lock(&self.captured).spectators_after = Some(self.spectators.clone());
                }
                Scripted::Act(actor, action) => {
                    let captured = self.captured.clone();
                    let (who, what) = (actor.clone(), action.clone());
                    self.inbox.push(Incoming::new(actor, action, move |result| {
                        lock(&captured).replies.push(Replied {
                            at_ms: at,
                            actor: who,
                            action: what,
                            result,
                        });
                    }));
                    if wake_on_action {
                        return Flow::Go;
                    }
                }
                Scripted::Upload(actor, seat, file) => {
                    let captured = self.captured.clone();
                    let who = actor.clone();
                    let what = upload_action(seat.as_deref(), &file);
                    self.inbox.push(Incoming::upload(
                        actor,
                        seat.as_deref(),
                        file,
                        move |result| {
                            lock(&captured).replies.push(Replied {
                                at_ms: at,
                                actor: who,
                                action: what,
                                result,
                            });
                        },
                    ));
                    if wake_on_action {
                        return Flow::Go;
                    }
                }
            }
        }
        self.set_now(until_ms);
        Flow::Go
    }

    fn actions(&mut self) -> Vec<Incoming> {
        std::mem::take(&mut self.inbox)
    }

    fn spectators(&self) -> Vec<Spectator> {
        self.spectators.clone()
    }

    fn publish(&mut self, patch: DocPatch) {
        let mut captured = lock(&self.captured);
        captured.doc.apply(&patch);
        captured.patches.push(patch);
    }

    fn record(&mut self, kind: &str, body: Value, visibility: Visibility) {
        let at_ms = self.now();
        lock(&self.captured).records.push(Recorded {
            at_ms,
            kind: kind.into(),
            body,
            visibility,
        });
    }

    fn pauses(&self) -> u64 {
        self.pauses
    }

    fn publish_file(&mut self, file: PublishedFile) -> Result<(), String> {
        let at_ms = self.now();
        let mut captured = lock(&self.captured);
        match file.release {
            Release::Now => captured.files.push(Served { at_ms, file }),
            Release::AtEnd => captured.held.push(file),
        }
        Ok(())
    }
}

/// A result row, for games' own tests and standings code.
pub fn row(seat_id: &str, rank: Option<u32>, score: f64) -> ResultRow {
    ResultRow {
        seat_id: seat_id.into(),
        rank,
        score,
        headline: String::new(),
        eliminated: false,
        detail: Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::wire::{Engine, EntryKind, GameId, GameInfo, SeatRange};

    /// Waits in 1-second steps and reports the pause count it saw after each wait.
    struct Waiter;

    impl Game for Waiter {
        fn id(&self) -> GameId {
            GameId::Sandbox
        }

        fn info(&self, _env: &Env) -> GameInfo {
            GameInfo {
                id: GameId::Sandbox,
                name: "Waiter".into(),
                summary: String::new(),
                stage_label: "Stage".into(),
                entry_kind: EntryKind::Module,
                settings: Vec::new(),
                presets: Vec::new(),
                engine: Engine::Module,
                number: 0,
                tagline: String::new(),
                seats: SeatRange { min: 1, max: 1 },
                entry: None,
                crowd: None,
                house: Vec::new(),
                retired: false,
            }
        }

        fn settings(&self, raw: &Settings, _env: &Env) -> Result<Settings, String> {
            Ok(raw.clone())
        }

        fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
            1
        }

        fn check_entry(&self, _: &Settings, _: &EntryDraft, _: &Env) -> EntryCheck {
            EntryCheck::passed("")
        }

        fn blockers(&self, _: &Settings, _: &[SeatBrief]) -> Vec<String> {
            Vec::new()
        }

        fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
            if let Some(loader) = ctx.loader() {
                // The reader seam, as a game reaches it: load, then read with the last file.
                let reader = loader
                    .load_reader(b"doubler", std::time::Duration::from_millis(5))
                    .unwrap();
                let mut file = [1.0; crate::READER_FILE_LEN];
                for _ in 0..3 {
                    file = reader
                        .read(
                            &[0.0; crate::READER_TAPE_LEN],
                            &[0.0; crate::READER_CONTEXT_LEN],
                            &file,
                        )
                        .unwrap();
                }
                return StageEnd {
                    summary: json!(file[0]),
                    ..StageEnd::default()
                };
            }
            let mut seen = Vec::new();
            for second in 1..=4 {
                if ctx.sleep_until(second * 1000) == Flow::Stop {
                    return StageEnd::stopped();
                }
                seen.push(ctx.pauses());
            }
            StageEnd {
                summary: json!(seen),
                ..StageEnd::default()
            }
        }

        fn standings(&self, _: &Settings, _: &[SeatBrief], _: &[StageResult]) -> Vec<Standing> {
            Vec::new()
        }
    }

    /// A reader that doubles its file, for the loader below.
    struct Doubler;

    impl crate::Reader for Doubler {
        fn read(
            &self,
            _tape: &[f32; crate::READER_TAPE_LEN],
            _context: &[f32; crate::READER_CONTEXT_LEN],
            file: &[f32; crate::READER_FILE_LEN],
        ) -> Result<[f32; crate::READER_FILE_LEN], crate::PolicyError> {
            Ok(file.map(|v| 2.0 * v))
        }
    }

    struct Readers;

    impl Loader for Readers {
        fn max_model_bytes(&self) -> u64 {
            1024
        }

        fn load(&self, _: &[u8], _: std::time::Duration) -> Result<Box<dyn crate::Policy>, String> {
            Err("readers only".into())
        }

        fn qualify(&self, _: &[u8], _: std::time::Duration) -> Result<String, String> {
            Err("readers only".into())
        }

        fn load_reader(
            &self,
            _: &[u8],
            _: std::time::Duration,
        ) -> Result<Box<dyn crate::Reader>, String> {
            Ok(Box::new(Doubler))
        }
    }

    #[test]
    fn a_stage_reaches_its_loaders_readers() {
        let run = TestMatch::new(Waiter).loader(Arc::new(Readers)).run();
        assert_eq!(run.results[0].summary, json!(8.0));
    }

    #[test]
    fn a_scripted_pause_is_counted_and_the_clock_holds() {
        let run = TestMatch::new(Waiter)
            .pause_at(0, 1_500)
            .pause_at(0, 2_200)
            .pause_at(0, 3_900)
            .run();
        assert_eq!(run.results[0].summary, json!([0, 1, 2, 3]));
        assert_eq!(run.stages[0].clock_ms, 4_000);
    }

    /// Answers each upload with what it carried, and drops an action that has no file.
    struct Inbox;

    impl Game for Inbox {
        fn id(&self) -> GameId {
            GameId::Sandbox
        }

        fn info(&self, env: &Env) -> GameInfo {
            Waiter.info(env)
        }

        fn settings(&self, raw: &Settings, _env: &Env) -> Result<Settings, String> {
            Ok(raw.clone())
        }

        fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
            1
        }

        fn check_entry(&self, _: &Settings, _: &EntryDraft, _: &Env) -> EntryCheck {
            EntryCheck::passed("")
        }

        fn blockers(&self, _: &Settings, _: &[SeatBrief]) -> Vec<String> {
            Vec::new()
        }

        fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
            while ctx.wait_until(5_000) == Flow::Go && ctx.clock_ms() < 5_000 {
                for incoming in ctx.actions() {
                    let Some(file) = incoming.file().cloned() else {
                        continue;
                    };
                    let bytes = file.bytes().map(|b| b.len()).unwrap_or(0);
                    let answer = json!({"action": incoming.action, "read": bytes,
                                        "actor": incoming.actor});
                    incoming.ok(answer);
                }
            }
            StageEnd::default()
        }

        fn standings(&self, _: &Settings, _: &[SeatBrief], _: &[StageResult]) -> Vec<Standing> {
            Vec::new()
        }
    }

    #[test]
    fn an_upload_reaches_the_stage_with_its_file() {
        let file = FileData::from_bytes("model", "m.onnx", b"twelve bytes".to_vec());
        let run = TestMatch::new(Inbox)
            .upload_at(0, 1_000, Actor::Seat("s1".into()), file.clone())
            .upload_for(0, 2_000, "s2", file.clone())
            .act(
                0,
                3_000,
                Actor::Seat("s1".into()),
                json!({"type": "upload"}),
            )
            .run();
        let stage = &run.stages[0];
        let first = stage.reply(0).as_ref().unwrap();
        assert_eq!(first["read"], 12);
        assert_eq!(
            first["action"],
            json!({"type": "upload", "slot": "model", "filename": "m.onnx", "bytes": 12,
                   "digest": file.digest})
        );
        let second = stage.reply(1).as_ref().unwrap();
        assert_eq!(second["action"]["seat_id"], "s2");
        assert_eq!(second["actor"], json!({"kind": "organizer"}));
        assert!(
            stage.reply(2).is_err(),
            "an action that only says upload carries no file"
        );
    }

    /// Publishes one file at once and one for the end, then waits.
    struct Publisher;

    impl Game for Publisher {
        fn id(&self) -> GameId {
            GameId::Sandbox
        }

        fn info(&self, env: &Env) -> GameInfo {
            Waiter.info(env)
        }

        fn settings(&self, raw: &Settings, _env: &Env) -> Result<Settings, String> {
            Ok(raw.clone())
        }

        fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
            1
        }

        fn check_entry(&self, _: &Settings, _: &EntryDraft, _: &Env) -> EntryCheck {
            EntryCheck::passed("")
        }

        fn blockers(&self, _: &Settings, _: &[SeatBrief]) -> Vec<String> {
            Vec::new()
        }

        fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
            if ctx.sleep_until(1_000) == Flow::Stop {
                return StageEnd::stopped();
            }
            ctx.publish_file("now.csv", b"a,b\n".to_vec(), "text/csv", Release::Now)
                .unwrap();
            ctx.publish_file("end.csv", b"c\n".to_vec(), "text/csv", Release::AtEnd)
                .unwrap();
            assert!(
                ctx.publish_file("../up.csv", Vec::new(), "text/csv", Release::Now)
                    .is_err()
            );
            if ctx.sleep_until(3_000) == Flow::Stop {
                return StageEnd::stopped();
            }
            StageEnd::default()
        }

        fn standings(&self, _: &Settings, _: &[SeatBrief], _: &[StageResult]) -> Vec<Standing> {
            Vec::new()
        }
    }

    #[test]
    fn a_published_file_is_served_now_or_at_the_end() {
        let run = TestMatch::new(Publisher).run();
        let stage = &run.stages[0];
        assert_eq!(stage.files.len(), 2);
        assert_eq!(stage.file("now.csv").unwrap().at_ms, 1_000);
        assert_eq!(stage.file("now.csv").unwrap().file.bytes, b"a,b\n");
        assert_eq!(stage.file("end.csv").unwrap().at_ms, 3_000);

        let cancelled = TestMatch::new(Publisher).cancel_at(0, 2_000).run();
        let voided = &cancelled.stages[0];
        assert!(voided.end.is_none());
        assert!(voided.file("now.csv").is_some());
        assert!(
            voided.file("end.csv").is_none(),
            "a cancelled stage's held files are dropped"
        );
        assert!(cancelled.stages[1].file("end.csv").is_some());
    }
}
