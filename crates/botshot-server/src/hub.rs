//! The matches this server holds, how a change to one is made durable, and how its stages run.
//!
//! Lock order, everywhere: a match's state, then its control sender, then its feed. The record
//! has its own lock and is never held while another is taken.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self as std_mpsc, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

use botshot_engine::api::{
    ActResponse, Entry, EntryFile, GameId, MatchAdminView, MatchSummary, MatchView, MediaInfo,
    ModuleEntry, Phase, Qualification, QualificationStatus, RecordHead, SeatKind, Settings,
    StageResult,
};
use botshot_engine::catalog::Registry;
use botshot_engine::fine_print::{
    self, HeatDriver, HeatEnd, HeatPlan, HeatSeat, ScoreInput, SeatClass,
};
use botshot_engine::segment::{Control, Env, EventDraft, SegmentStart, Sink, TickData};
use botshot_engine::stop_hunt::{self, RoundEnd, RoundPlan, TraderSource};
use botshot_engine::trader::house_trader;
use botshot_engine::util::now_iso;
use botshot_kit::ctx::upload_action;
use botshot_kit::{ActResult, Actor, FileData, Incoming, StageSetup};
use botshot_record::{Draft, Kind, Record, Recorder, Visibility, sha256_hex};
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

use crate::archive::Archive;
use crate::auth::{AdminAuth, random_code, random_id, token_digest};
use crate::error::{ApiErr, ApiResult};
use crate::feed::{Feed, Outgoing, Replay, Subscription};
use crate::module_host::{HostMsg, ModulePlan, run_module_stage};
use crate::state::{MatchState, Rules, check_tags};
use crate::status::Build;
use crate::store::{Store, write_atomic};

/// What the server is started with.
pub struct Config {
    pub data_dir: PathBuf,
    /// A second copy of every match, restored into an empty data directory at start-up. See
    /// `archive.rs`.
    pub archive_dir: Option<PathBuf>,
    /// The built web app, served at `/` when set.
    pub web_dir: Option<PathBuf>,
    pub auth: AdminAuth,
    pub build: Build,
    pub registry: Registry,
}

pub struct Hub {
    pub build: Build,
    pub auth: AdminAuth,
    pub registry: Arc<Registry>,
    pub store: Store,
    pub web_dir: Option<PathBuf>,
    archive: Option<Arc<Archive>>,
    matches: RwLock<BTreeMap<String, Arc<Slot>>>,
    /// Where model calls run while a stage's threads wait on them.
    runtime: tokio::runtime::Handle,
}

/// How long the sender of an action waits for the game's answer.
pub const ACT_WAIT: Duration = Duration::from_secs(2);
/// How long an entry request waits for its check before answering with `pending`.
const CHECK_WAIT: Duration = Duration::from_secs(10);
/// The largest file stored with a match.
pub const MAX_MEDIA_BYTES: u64 = 300 * 1024 * 1024;

/// The channel to a running stage's thread.
pub enum StageLink {
    Arena(std_mpsc::Sender<Control>),
    Module(std_mpsc::Sender<HostMsg>),
}

/// One match.
pub struct Slot {
    pub id: String,
    state: Mutex<MatchState>,
    pub record: Recorder,
    pub(crate) feed: Mutex<Feed>,
    pub(crate) control: Mutex<Option<StageLink>>,
    /// The state's `generation`, readable without its lock: the stage thread's reports are
    /// dropped once it no longer matches.
    pub(crate) generation: AtomicU64,
    state_path: PathBuf,
    /// Where the match's media is stored, for files a running game publishes.
    pub(crate) media_dir: PathBuf,
    pub(crate) registry: Arc<Registry>,
    archive: Option<Arc<Archive>>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while a lock was held leaves the data as it was before the change: every change
    // is made on a copy and swapped in only once it is durable.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Slot {
    fn new(
        id: &str,
        mut state: MatchState,
        record: Record,
        store: &Store,
        registry: Arc<Registry>,
        archive: Option<Arc<Archive>>,
    ) -> Arc<Self> {
        state.files_dir = store.files_dir(id);
        let replay = Replay::open(&store.replay_path(id))
            .inspect_err(
                |error| tracing::warn!(match_id = %id, %error, "the replay cannot be written"),
            )
            .ok();
        let slot = Arc::new(Self {
            id: id.into(),
            generation: AtomicU64::new(state.generation),
            state: Mutex::new(state),
            record: Recorder::new(record),
            feed: Mutex::new(Feed::with_replay(replay)),
            control: Mutex::new(None),
            state_path: store.state_path(id),
            media_dir: store.media_dir(id),
            registry,
            archive,
        });
        // A replay starts from a snapshot, and so does what follows a restart. A finished or
        // cancelled match's replay is already complete: a snapshot appended at a later restart
        // (with no document) would stretch it to the restart and end it on an empty screen.
        {
            let state = slot.state();
            if matches!(state.phase, Phase::Finished | Phase::Cancelled) {
                drop(state);
                return slot;
            }
            let mut feed = lock(&slot.feed);
            let snapshot = Outgoing::Snapshot {
                public: Arc::new(slot.view(&state)),
                admin: Arc::new(slot.admin_view(&state)),
                live: None,
                doc: None,
            };
            feed.record_only(snapshot);
        }
        slot
    }

    pub fn state(&self) -> MutexGuard<'_, MatchState> {
        lock(&self.state)
    }

    pub fn head(&self) -> Option<RecordHead> {
        self.record.head().map(|head| RecordHead {
            seq: head.seq,
            hash: head.hash,
        })
    }

    pub fn view(&self, state: &MatchState) -> MatchView {
        state.view(&self.registry, self.head())
    }

    pub fn admin_view(&self, state: &MatchState) -> MatchAdminView {
        state.admin_view(&self.registry, self.head())
    }

    pub fn seat_view(&self, state: &MatchState, seat_id: &str) -> MatchView {
        state.seat_view(&self.registry, self.head(), seat_id)
    }

    pub fn summary(&self, state: &MatchState) -> MatchSummary {
        state.summary(&self.registry)
    }

    fn save(&self, state: &MatchState) -> ApiResult<()> {
        let bytes = serde_json::to_vec_pretty(state).map_err(ApiErr::internal)?;
        write_atomic(&self.state_path, &bytes).map_err(ApiErr::internal)?;
        // Every durable change is a save, so this is where the archive hears of one.
        if let Some(archive) = &self.archive {
            archive.changed(&self.id);
        }
        Ok(())
    }

    /// Makes a change: `change` edits a copy and returns the frames that record it; the frames
    /// are appended and synced, the copy is saved, and only then does it replace the state and
    /// go out on the feed.
    pub fn change<T>(
        &self,
        change: impl FnOnce(&mut MatchState) -> ApiResult<(T, Vec<Draft>)>,
    ) -> ApiResult<T> {
        let mut state = self.state();
        let mut next = state.clone();
        let (out, frames) = change(&mut next)?;
        self.record.append_all(&frames).map_err(ApiErr::internal)?;
        self.save(&next)?;
        *state = next;
        self.generation.store(state.generation, Ordering::Release);
        let outgoing = Outgoing::Match {
            public: Arc::new(self.view(&state)),
            admin: Arc::new(self.admin_view(&state)),
        };
        lock(&self.feed).broadcast(outgoing);
        Ok(out)
    }

    fn send_control(&self, control: Control) {
        match lock(&self.control).as_ref() {
            Some(StageLink::Arena(tx)) => {
                let _ = tx.send(control);
            }
            Some(StageLink::Module(tx)) => {
                let _ = tx.send(HostMsg::Control(control));
            }
            None => {}
        }
    }

    /// Sends a fresh snapshot to every connection. The caller holds the state.
    pub(crate) fn snapshot_all(&self, state: &MatchState, feed: &mut Feed) {
        let live = feed.live();
        let doc = feed.doc();
        feed.broadcast(Outgoing::Snapshot {
            public: Arc::new(self.view(state)),
            admin: Arc::new(self.admin_view(state)),
            live,
            doc,
        });
    }

    /// Adds a feed connection and queues its snapshot ahead of anything else.
    pub fn subscribe(&self) -> Subscription {
        let state = self.state();
        let public = Arc::new(self.view(&state));
        // Built for every viewer; only an organizer's connection ever serializes it.
        let admin = Arc::new(self.admin_view(&state));
        let mut feed = lock(&self.feed);
        let subscription = feed.subscribe();
        let live = feed.live();
        let doc = feed.doc();
        feed.send_to_last(Outgoing::Snapshot {
            public,
            admin,
            live,
            doc,
        });
        subscription
    }

    /// The seat whose token this is, compared in constant time.
    pub fn seat_for_token(&self, token: &str) -> Option<String> {
        let digest = token_digest(token);
        let state = self.state();
        let mut found = None;
        for seat in &state.seats {
            if let Some(seat_token) = &seat.token
                && bool::from(token_digest(seat_token).ct_eq(&digest))
            {
                found = Some(seat.id.clone());
            }
        }
        found
    }

    /// The spectator whose token this is, compared in constant time.
    pub fn spectator_for_token(&self, token: &str) -> Option<String> {
        let digest = token_digest(token);
        let state = self.state();
        let mut found = None;
        for spectator in &state.spectators {
            if bool::from(token_digest(&spectator.token).ct_eq(&digest)) {
                found = Some(spectator.id.clone());
            }
        }
        found
    }

    /// Tells a live stage's thread to stop, if there is one. Called while the state is held, so
    /// a stage started right after cannot have its sender taken by mistake.
    fn cancel_thread(&self) {
        match lock(&self.control).take() {
            Some(StageLink::Arena(tx)) => {
                let _ = tx.send(Control::Cancel);
            }
            Some(StageLink::Module(tx)) => {
                let _ = tx.send(HostMsg::Control(Control::Cancel));
            }
            None => {}
        }
    }

    /// The stage is over: every connection gets a snapshot without an arena stage. A module
    /// game's last document stays, for the results screen, until the next stage starts.
    pub(crate) fn clear_live(&self) {
        let state = self.state();
        let mut feed = lock(&self.feed);
        feed.clear();
        self.snapshot_all(&state, &mut feed);
    }

    /// The stage was voided: nothing of it stays live.
    fn void_live(&self) {
        let state = self.state();
        let mut feed = lock(&self.feed);
        feed.clear();
        feed.clear_doc();
        self.snapshot_all(&state, &mut feed);
    }
}

impl Hub {
    pub fn status(&self) -> crate::status::Status {
        let models = botshot_engine::api::GatewayModel::menu(self.registry.env().models.as_ref());
        self.build.status(self.auth.is_open(), models)
    }

    /// Opens the data directory and loads every match in it. A stage that was live when the
    /// server stopped is void: its match comes back `locked`, with a ruling in the record.
    pub fn load(config: Config, runtime: tokio::runtime::Handle) -> std::io::Result<Self> {
        let store = Store::new(&config.data_dir)?;
        let archive = match &config.archive_dir {
            Some(dir) => {
                let (archive, restored) = Archive::open(dir, &store)?;
                tracing::info!(archive_dir = %dir.display(), restored, "match archive opened");
                Some(Arc::new(archive))
            }
            None => None,
        };
        let registry = Arc::new(config.registry);
        let hub = Self {
            build: config.build,
            auth: config.auth,
            registry,
            store,
            web_dir: config.web_dir,
            archive,
            matches: RwLock::new(BTreeMap::new()),
            runtime,
        };
        for id in hub.store.match_ids()? {
            match hub.load_match(&id) {
                Ok(slot) => {
                    hub.matches_mut().insert(id, slot);
                }
                Err(error) => tracing::error!(match_id = %id, %error, "match not loaded"),
            }
        }
        Ok(hub)
    }

    fn load_match(&self, id: &str) -> Result<Arc<Slot>, String> {
        let state_path = self.store.state_path(id);
        let bytes = std::fs::read(&state_path).map_err(|e| format!("state file: {e}"))?;
        let state: MatchState =
            serde_json::from_slice(&bytes).map_err(|e| format!("state file: {e}"))?;
        if state.id != id {
            return Err(format!("the state file is for match {:?}", state.id));
        }
        let (record, torn) =
            Record::open(self.store.record_path(id)).map_err(|e| format!("record: {e}"))?;
        if torn {
            tracing::warn!(match_id = %id, "the record's last line was cut off and was dropped");
        }
        let slot = Slot::new(
            id,
            state,
            record,
            &self.store,
            self.registry.clone(),
            self.archive.clone(),
        );
        if slot.state().is_live() {
            let head = slot.head();
            slot.change(|state| {
                let frames = state.void_stage(
                    &self.registry,
                    "restart",
                    "The server restarted while the stage was live; the stage is void",
                    head,
                )?;
                Ok(((), frames))
            })
            .map_err(|e| e.message)?;
            tracing::warn!(match_id = %id, "a live stage was voided by the restart");
        }
        Ok(slot)
    }

    fn matches(&self) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, Arc<Slot>>> {
        self.matches.read().unwrap_or_else(|p| p.into_inner())
    }

    fn matches_mut(&self) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, Arc<Slot>>> {
        self.matches.write().unwrap_or_else(|p| p.into_inner())
    }

    pub fn slots(&self) -> Vec<Arc<Slot>> {
        self.matches().values().cloned().collect()
    }

    pub fn slot(&self, id: &str) -> ApiResult<Arc<Slot>> {
        self.matches()
            .get(id)
            .cloned()
            .ok_or_else(|| ApiErr::not_found(format!("There is no match {id:?}")))
    }

    /// The match and seat a seat token names.
    pub fn seat_for_token(&self, token: &str) -> Option<(Arc<Slot>, String)> {
        self.slots()
            .into_iter()
            .find_map(|slot| slot.seat_for_token(token).map(|seat| (slot, seat)))
    }

    pub fn slot_for_code(&self, code: &str) -> Option<Arc<Slot>> {
        let code = code.trim().to_ascii_uppercase();
        self.slots().into_iter().find(|slot| {
            let state = slot.state();
            state.phase != botshot_engine::api::Phase::Draft
                && bool::from(state.join_code.as_bytes().ct_eq(code.as_bytes()))
        })
    }

    pub fn create_match(
        &self,
        name: &str,
        game: GameId,
        settings: &Settings,
        tags: &[String],
    ) -> ApiResult<Arc<Slot>> {
        let tags = check_tags(tags)?;
        if !self.registry.has_game(game) {
            return Err(ApiErr::bad_request(format!(
                "This server does not run {game}"
            )));
        }
        let id = loop {
            let id = random_id();
            if !self.matches().contains_key(&id) {
                break id;
            }
        };
        let join_code = loop {
            let code = random_code();
            if self
                .slots()
                .iter()
                .all(|slot| slot.state().join_code != code)
            {
                break code;
            }
        };
        let (mut state, frames) =
            MatchState::new(&self.registry, id.clone(), name, game, settings, join_code)?;
        state.tags = tags;
        self.store.create_match_dir(&id).map_err(ApiErr::internal)?;
        let record = Record::create(self.store.record_path(&id)).map_err(ApiErr::internal)?;
        let slot = Slot::new(
            &id,
            state,
            record,
            &self.store,
            self.registry.clone(),
            self.archive.clone(),
        );
        slot.record.append_all(&frames).map_err(ApiErr::internal)?;
        slot.save(&slot.state())?;
        self.matches_mut().insert(id, slot.clone());
        Ok(slot)
    }

    pub fn delete_match(&self, id: &str) -> ApiResult<()> {
        let slot = self.slot(id)?;
        {
            let state = slot.state();
            if state.is_live() {
                return Err(ApiErr::conflict(
                    "A match cannot be deleted while a stage is live; cancel the stage first",
                ));
            }
            self.matches_mut().remove(id);
            lock(&slot.feed).close("The match was deleted");
        }
        self.store.remove_match(id).map_err(ApiErr::internal)?;
        if let Some(archive) = &self.archive {
            archive.removed(id);
        }
        Ok(())
    }

    /// The file to serve for media `name` of match `id`: the data directory's when it is
    /// there, else the archive's. A match restored from the archive has its media only there.
    pub fn media_path(&self, id: &str, name: &str) -> PathBuf {
        let local = self.store.media_dir(id).join(name);
        match &self.archive {
            Some(archive) if !local.is_file() => archive.media_path(id, name),
            _ => local,
        }
    }

    /// Waits, up to `limit`, for the archive to hold every change made so far. True when
    /// there is no archive or it caught up.
    pub fn flush_archive(&self, limit: Duration) -> bool {
        self.archive
            .as_ref()
            .is_none_or(|archive| archive.flush(limit))
    }

    /// Stores and checks an uploaded Stop Hunt model, then makes it the seat's entry.
    pub async fn upload_model(
        &self,
        slot: &Arc<Slot>,
        seat_id: &str,
        filename: &str,
        bytes: Vec<u8>,
        by_organizer: bool,
    ) -> ApiResult<()> {
        let settings = slot
            .state()
            .model_upload_allowed(&self.registry, seat_id, by_organizer)?;
        let loader = self.registry.traders().cloned().ok_or_else(|| {
            ApiErr::unavailable(
                "Uploaded models cannot be checked: the Trader runner is not in this build",
            )
        })?;
        let digest = sha256_hex(&bytes);
        let path = self.store.model_path(&slot.id, &digest);
        let size = bytes.len() as u64;
        let deadline = Duration::from_millis(settings.decision_deadline_ms);
        let qualification = tokio::task::spawn_blocking(move || {
            if !path.exists() {
                write_atomic(&path, &bytes).map_err(ApiErr::internal)?;
            }
            Ok::<_, ApiErr>(qualify(loader.as_ref(), &bytes, deadline))
        })
        .await
        .map_err(ApiErr::internal)??;
        slot.change(|state| {
            let frames = state.submit_model(
                seat_id,
                filename,
                size,
                &digest,
                qualification,
                by_organizer,
            )?;
            Ok(((), frames))
        })
    }

    /// `lock`. Stop Hunt's first lock checks every uploaded model again, off the state's lock.
    pub async fn lock_stage(&self, slot: &Arc<Slot>) -> ApiResult<()> {
        let to_check: Vec<(String, String, u64)> = {
            let state = slot.state();
            match state.rules(&self.registry) {
                Ok(Rules::StopHunt(sh)) if state.bracket.is_none() => state
                    .entries
                    .iter()
                    .filter_map(|entry| match entry {
                        Entry::Model(model) => Some((
                            model.seat_id.clone(),
                            model.digest.clone(),
                            sh.decision_deadline_ms,
                        )),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };
        let mut checked = HashMap::new();
        if let Some(loader) = self.registry.traders().cloned() {
            let paths: Vec<(String, PathBuf, u64)> = to_check
                .into_iter()
                .map(|(seat, digest, deadline)| {
                    (seat, self.store.model_path(&slot.id, &digest), deadline)
                })
                .collect();
            checked = tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|(seat, path, deadline)| {
                        let qualification = match std::fs::read(&path) {
                            Ok(bytes) => {
                                qualify(loader.as_ref(), &bytes, Duration::from_millis(deadline))
                            }
                            Err(error) => Qualification {
                                status: QualificationStatus::Failed,
                                detail: Some(format!("the stored file could not be read: {error}")),
                            },
                        };
                        (seat, qualification)
                    })
                    .collect::<HashMap<_, _>>()
            })
            .await
            .map_err(ApiErr::internal)?;
        }
        slot.change(|state| {
            let frames = state.lock(&self.registry, &checked)?;
            Ok(((), frames))
        })
    }

    /// `start`: moves to `running` and starts the stage's thread.
    pub fn start_stage(&self, slot: &Arc<Slot>) -> ApiResult<()> {
        if slot.state().is_module() {
            return self.start_module_stage(slot);
        }
        let (plan, rx, generation) = slot
            .change(|state| {
                let frames = state.begin_stage(&self.registry)?;
                let plan = self.plan_stage(state)?;
                let (tx, rx) = std_mpsc::channel();
                *lock(&slot.control) = Some(StageLink::Arena(tx));
                Ok(((plan, rx, state.generation), frames))
            })
            .inspect_err(|_| {
                lock(&slot.control).take();
            })?;
        let slot = slot.clone();
        std::thread::Builder::new()
            .name(format!("stage-{}", slot.id))
            .spawn(move || run_stage(slot, plan, rx, generation))
            .map_err(ApiErr::internal)?;
        Ok(())
    }

    fn start_module_stage(&self, slot: &Arc<Slot>) -> ApiResult<()> {
        let (plan, rx, generation) = slot
            .change(|state| {
                let frames = state.begin_stage(&self.registry)?;
                let game = state.module_game(&self.registry)?;
                let stage = state.stage;
                let seed = *state
                    .seeds
                    .get(&stage)
                    .ok_or_else(|| ApiErr::internal("a locked stage has no seed"))?;
                let env = self.registry.env();
                let plan = ModulePlan {
                    setup: StageSetup {
                        match_id: state.id.clone(),
                        stage,
                        stage_count: state.stage_count(&self.registry),
                        seed,
                        settings: state.settings.clone(),
                        seats: state.briefs(),
                        match_carry: state.match_carry.clone(),
                        models: env.models.clone(),
                        loader: env.loader.clone(),
                    },
                    game,
                };
                let (tx, rx) = std_mpsc::channel();
                *lock(&slot.control) = Some(StageLink::Module(tx));
                Ok(((plan, rx, state.generation), frames))
            })
            .inspect_err(|_| {
                lock(&slot.control).take();
            })?;
        let slot = slot.clone();
        std::thread::Builder::new()
            .name(format!("stage-{}", slot.id))
            .spawn(move || run_module_stage(slot, plan, rx, generation))
            .map_err(ApiErr::internal)?;
        Ok(())
    }

    /// Hands an action to the running stage and waits up to [`ACT_WAIT`] for the game's answer.
    pub async fn act(
        &self,
        slot: &Arc<Slot>,
        actor: Actor,
        action: Value,
    ) -> ApiResult<ActResponse> {
        if !action.get("type").is_some_and(Value::is_string) {
            return Err(ApiErr::bad_request(
                "An action is an object with a \"type\": { \"action\": { \"type\": \"…\" } }",
            ));
        }
        let (who, what) = (actor.clone(), action.clone());
        self.deliver(slot, actor, action, move |reply| {
            Incoming::new(who, what, reply)
        })
        .await
    }

    /// Checks that a live upload to `slot_name` can go to the running stage now, before its
    /// body is read: the slot's limit, for reading it.
    pub fn live_slot(
        &self,
        slot: &Arc<Slot>,
        seat_id: &str,
        slot_name: &str,
    ) -> ApiResult<botshot_engine::api::FileSlot> {
        let state = slot.state();
        if !state.is_module() {
            return Err(ApiErr::conflict("This game takes no uploads"));
        }
        if state.seat(seat_id).is_none() {
            return Err(ApiErr::not_found(format!("There is no seat {seat_id:?}")));
        }
        let spec = state.entry_spec(&self.registry)?;
        let file_slot = spec
            .files
            .into_iter()
            .find(|file| file.slot == slot_name)
            .ok_or_else(|| {
                ApiErr::not_found(format!("This game's entry has no file slot {slot_name:?}"))
            })?;
        if !file_slot.live {
            return Err(ApiErr::bad_request(format!(
                "The slot {slot_name:?} takes its file with the entry, not while a stage runs"
            )));
        }
        match state.phase {
            Phase::Running => Ok(file_slot),
            Phase::Paused => Err(ApiErr::conflict("The stage is paused")),
            _ => Err(ApiErr::conflict("No stage is running")),
        }
    }

    /// A live slot's file: stored by its digest beside the match, then handed to the running
    /// stage as an `upload` action. Waits up to [`ACT_WAIT`] for the game's answer.
    pub async fn upload(
        &self,
        slot: &Arc<Slot>,
        actor: Actor,
        seat_id: &str,
        file: EntryFile,
    ) -> ApiResult<ActResponse> {
        let path = self.store.files_dir(&slot.id).join(&file.digest);
        let data = FileData::from_path(&file.slot, &file.filename, file.bytes, &file.digest, path);
        let for_seat = matches!(actor, Actor::Organizer).then(|| seat_id.to_string());
        let action = upload_action(for_seat.as_deref(), &data);
        let who = actor.clone();
        self.deliver(slot, actor, action, move |reply| {
            Incoming::upload(who, for_seat.as_deref(), data, reply)
        })
        .await
    }

    /// Sends one action to the running stage, waits for the answer and records both.
    async fn deliver(
        &self,
        slot: &Arc<Slot>,
        actor: Actor,
        action: Value,
        make: impl FnOnce(Box<dyn FnOnce(ActResult) + Send>) -> Incoming,
    ) -> ApiResult<ActResponse> {
        let (tx, rx) = std_mpsc::sync_channel::<ActResult>(1);
        {
            let state = slot.state();
            if !state.is_module() {
                return Err(ApiErr::conflict("This game takes no actions"));
            }
            match state.phase {
                Phase::Running => {}
                Phase::Paused => return Err(ApiErr::conflict("The stage is paused")),
                _ => return Err(ApiErr::conflict("No stage is running")),
            }
            let incoming = make(Box::new(move |result| {
                let _ = tx.send(result);
            }));
            match lock(&slot.control).as_ref() {
                Some(StageLink::Module(link)) => {
                    if link.send(HostMsg::Action(incoming)).is_err() {
                        return Err(ApiErr::conflict("No stage is running"));
                    }
                }
                _ => return Err(ApiErr::conflict("No stage is running")),
            }
        }
        let answer = tokio::task::spawn_blocking(move || rx.recv_timeout(ACT_WAIT))
            .await
            .map_err(ApiErr::internal)?;
        let result = match answer {
            Ok(result) => result,
            Err(std_mpsc::RecvTimeoutError::Timeout) => {
                return Err(ApiErr::unavailable(
                    "The game did not answer within two seconds",
                ));
            }
            Err(std_mpsc::RecvTimeoutError::Disconnected) => {
                return Err(ApiErr::conflict("The stage ended before the game answered"));
            }
        };
        // Every action and its answer is in the record, for the referee: an action may be a
        // sealed bid.
        let stage = slot.state().stage;
        let body = match &result {
            Ok(value) => json!({"actor": actor, "action": action, "result": value}),
            Err((code, message)) => {
                json!({"actor": actor, "action": action, "refused": {"code": code, "message": message}})
            }
        };
        let draft = Draft::new(Kind::Action, &body)
            .visibility(Visibility::Referee)
            .stage(stage);
        slot.record.append(&draft).map_err(ApiErr::internal)?;
        match result {
            Ok(result) => Ok(ActResponse { result }),
            Err((code, message)) => Err(ApiErr::new(code, message)),
        }
    }

    /// Somebody joins a match's crowd.
    /// Adds a spectator. `address` is only digested into its origin, never kept.
    pub fn join_crowd(
        &self,
        slot: &Arc<Slot>,
        name: &str,
        address: Option<std::net::IpAddr>,
    ) -> ApiResult<(String, String, String)> {
        slot.change(|state| {
            let (id, token, frames) = state.join_crowd(&self.registry, name, address)?;
            let name = state
                .spectator(&id)
                .map(|s| s.name.clone())
                .unwrap_or_default();
            Ok(((id, token, name), frames))
        })
    }

    /// The match and spectator a spectator token names.
    pub fn spectator_for_token(&self, token: &str) -> Option<(Arc<Slot>, String)> {
        self.slots()
            .into_iter()
            .find_map(|slot| slot.spectator_for_token(token).map(|id| (slot, id)))
    }

    /// Makes a change to a module entry, then checks the entry off the request's thread. Waits
    /// up to [`CHECK_WAIT`] for the check, so the answer usually carries its result; a check
    /// that takes longer finishes on its own and arrives on the feed.
    pub async fn change_module_entry(
        &self,
        slot: &Arc<Slot>,
        seat_id: &str,
        change: impl FnOnce(&mut MatchState) -> ApiResult<Vec<Draft>>,
    ) -> ApiResult<Entry> {
        slot.change(|state| Ok(((), change(state)?)))?;
        self.check_module_entry(slot, seat_id).await
    }

    /// Runs the game's check on a seat's module entry and applies the result.
    pub async fn check_module_entry(&self, slot: &Arc<Slot>, seat_id: &str) -> ApiResult<Entry> {
        let (game, settings, draft, digest) = {
            let state = slot.state();
            let entry = state
                .module_entry(seat_id)
                .ok_or_else(|| ApiErr::not_found("The seat has no entry"))?;
            (
                state.module_game(&self.registry)?,
                state.settings.clone(),
                state.entry_draft(entry),
                entry.digest.clone(),
            )
        };
        let env = self.registry.env().clone();
        let task_slot = slot.clone();
        let seat = seat_id.to_string();
        let task = tokio::spawn(async move {
            let check =
                tokio::task::spawn_blocking(move || game.check_entry(&settings, &draft, &env))
                    .await;
            match check {
                Ok(check) => {
                    // An entry changed again meanwhile keeps its newer check.
                    let _ = task_slot
                        .change(|state| Ok(((), state.set_module_check(&seat, &digest, &check)?)));
                }
                Err(error) => tracing::error!(%error, "an entry check stopped on an error"),
            }
        });
        let _ = tokio::time::timeout(CHECK_WAIT, task).await;
        let state = slot.state();
        state
            .module_entry(seat_id)
            .cloned()
            .map(Entry::Module)
            .ok_or_else(|| ApiErr::not_found("The seat has no entry"))
    }

    /// Stores an entry's file by its digest, beside the match.
    pub async fn store_entry_file(
        &self,
        slot: &Arc<Slot>,
        bytes: Vec<u8>,
        slot_name: &str,
        filename: &str,
    ) -> ApiResult<EntryFile> {
        let digest = sha256_hex(&bytes);
        let path = self.store.files_dir(&slot.id).join(&digest);
        let size = bytes.len() as u64;
        tokio::task::spawn_blocking(move || {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            if path.exists() {
                return Ok(());
            }
            write_atomic(&path, &bytes)
        })
        .await
        .map_err(ApiErr::internal)?
        .map_err(ApiErr::internal)?;
        Ok(EntryFile {
            slot: slot_name.into(),
            filename: filename.into(),
            bytes: size,
            digest,
        })
    }

    /// Notes a file the caller has written to the match's media directory.
    pub fn media_stored(&self, slot: &Arc<Slot>, info: MediaInfo, digest: &str) -> ApiResult<()> {
        slot.change(|state| Ok(((), state.add_media(info, digest))))
    }

    pub fn module_entry_of(&self, slot: &Slot, seat_id: &str) -> Option<ModuleEntry> {
        slot.state().module_entry(seat_id).cloned()
    }

    pub fn pause(&self, slot: &Arc<Slot>) -> ApiResult<()> {
        slot.change(|state| {
            let frames = state.pause(&self.registry)?;
            slot.send_control(Control::Pause);
            Ok(((), frames))
        })
    }

    pub fn resume(&self, slot: &Arc<Slot>) -> ApiResult<()> {
        slot.change(|state| {
            let frames = state.resume()?;
            slot.send_control(Control::Resume);
            Ok(((), frames))
        })
    }

    /// `cancel_stage` and `cancel`: the stage in progress, if any, is void.
    pub fn cancel(&self, slot: &Arc<Slot>, whole_match: bool) -> ApiResult<()> {
        let head = slot.head();
        let was_live = slot.change(|state| {
            let was_live = state.is_live();
            let mut frames = Vec::new();
            if was_live {
                let cause = if whole_match {
                    "The organizer cancelled the match"
                } else {
                    "The organizer cancelled the stage; its results are discarded"
                };
                let action = if whole_match {
                    "cancel"
                } else {
                    "cancel_stage"
                };
                frames.extend(state.void_stage(&self.registry, action, cause, head)?);
                slot.cancel_thread();
            } else if !whole_match {
                return Err(ApiErr::conflict(
                    "cancel_stage is allowed only while a stage is live",
                ));
            }
            if whole_match {
                frames.extend(state.cancel()?);
            }
            Ok((was_live, frames))
        })?;
        if was_live {
            slot.void_live();
        }
        Ok(())
    }

    /// Everything a stage needs, read from the state as it is when the stage starts.
    fn plan_stage(&self, state: &MatchState) -> ApiResult<StagePlan> {
        let rules = state.rules(&self.registry).map_err(ApiErr::conflict)?;
        if let Rules::Module { .. } = rules {
            return Err(ApiErr::internal(
                "a module game's stage is planned on its own",
            ));
        }
        let stage = state.stage;
        let seed = *state
            .seeds
            .get(&stage)
            .ok_or_else(|| ApiErr::internal("a locked stage has no seed"))?;
        match rules {
            Rules::FinePrint(fp) => {
                let scenario = fp
                    .scenarios
                    .get(stage as usize)
                    .cloned()
                    .unwrap_or_default();
                let factory = self.registry.factory(fp.market).map_err(ApiErr::conflict)?;
                let model = self.registry.model(fp.model).map_err(ApiErr::conflict)?;
                let mut seats = Vec::new();
                let mut classes = Vec::new();
                for seat in &state.seats {
                    match seat.kind {
                        SeatKind::Baseline => {
                            let rule = fine_print::baseline_rule(&seat.id)
                                .ok_or_else(|| ApiErr::internal("an unknown baseline seat"))?;
                            seats.push(HeatSeat {
                                seat_id: seat.id.clone(),
                                name: seat.name.clone(),
                                driver: HeatDriver::Baseline(rule),
                            });
                            classes.push((seat.id.clone(), SeatClass::Baseline));
                        }
                        SeatKind::Player | SeatKind::House => {
                            let prompt = state.entries.iter().find_map(|entry| match entry {
                                Entry::Prompt(p) if p.seat_id == seat.id && p.stage == stage => {
                                    Some(p)
                                }
                                _ => None,
                            });
                            match prompt {
                                Some(prompt) => {
                                    seats.push(HeatSeat {
                                        seat_id: seat.id.clone(),
                                        name: seat.name.clone(),
                                        driver: HeatDriver::Prompt(prompt.text.clone()),
                                    });
                                    let class = match &prompt.duplicate_of {
                                        Some(of) => SeatClass::Duplicate { of: of.clone() },
                                        None => SeatClass::Ranked,
                                    };
                                    classes.push((seat.id.clone(), class));
                                }
                                None => classes.push((seat.id.clone(), SeatClass::SatOut)),
                            }
                        }
                    }
                }
                Ok(StagePlan::Heat {
                    plan: HeatPlan {
                        match_id: state.id.clone(),
                        stage,
                        settings: fp,
                        scenario: scenario.clone(),
                        factory,
                        seed,
                        seats,
                        model,
                        runtime: self.runtime.clone(),
                    },
                    classes,
                    scenario,
                    label: format!("{} {}", fine_print::STAGE_LABEL, stage + 1),
                })
            }
            Rules::StopHunt(sh) => {
                let bracket = state
                    .bracket
                    .clone()
                    .ok_or_else(|| ApiErr::internal("a locked Stop Hunt match has no bracket"))?;
                let round = bracket
                    .rounds
                    .get(stage as usize)
                    .cloned()
                    .ok_or_else(|| ApiErr::conflict("The bracket has no round left to play"))?;
                let factory = self.registry.factory(sh.market).map_err(ApiErr::conflict)?;
                let deadline = Duration::from_millis(sh.decision_deadline_ms);
                let mut traders: HashMap<String, TraderSource> = HashMap::new();
                for entry in &state.entries {
                    let source: TraderSource = match entry {
                        Entry::House(house) => {
                            let id = house.house_id.clone();
                            Arc::new(move || {
                                house_trader(&id)
                                    .ok_or_else(|| format!("no built-in trader {id:?}"))
                            })
                        }
                        Entry::Model(model) => {
                            let loader = self.registry.traders().cloned();
                            let bytes =
                                std::fs::read(self.store.model_path(&state.id, &model.digest))
                                    .map(Arc::new)
                                    .map_err(|e| e.to_string());
                            Arc::new(move || {
                                let loader = loader
                                    .as_ref()
                                    .ok_or("the Trader runner is not in this build")?;
                                let bytes = bytes.as_ref().map_err(|e| {
                                    format!("the stored model could not be read: {e}")
                                })?;
                                loader.load(bytes, deadline)
                            })
                        }
                        Entry::Prompt(_) | Entry::Module(_) => continue,
                    };
                    traders.insert(entry.seat_id().to_string(), source);
                }
                Ok(StagePlan::Round {
                    plan: RoundPlan {
                        stage,
                        label: round.label.clone(),
                        settings: sh.clone(),
                        factory,
                        seed,
                        pairings: round.pairings.clone(),
                        traders,
                        names: state
                            .seats
                            .iter()
                            .map(|seat| (seat.id.clone(), seat.name.clone()))
                            .collect(),
                        entry_order: state
                            .entry_order
                            .iter()
                            .map(|(seat, order)| (seat.clone(), *order))
                            .collect(),
                    },
                    bracket,
                    scenario: sh.scenario,
                    label: round.label,
                })
            }
            Rules::Module { .. } => Err(ApiErr::internal("unreachable")),
        }
    }
}

fn qualify(
    loader: &dyn botshot_engine::catalog::TraderLoader,
    bytes: &[u8],
    deadline: Duration,
) -> Qualification {
    match loader.qualify(bytes, deadline) {
        Ok(detail) => Qualification {
            status: QualificationStatus::Passed,
            detail: Some(detail),
        },
        Err(detail) => Qualification {
            status: QualificationStatus::Failed,
            detail: Some(detail),
        },
    }
}

enum StagePlan {
    Heat {
        plan: HeatPlan,
        classes: Vec<(String, SeatClass)>,
        scenario: String,
        label: String,
    },
    Round {
        plan: RoundPlan,
        bracket: botshot_engine::api::Bracket,
        scenario: String,
        label: String,
    },
}

/// What a finished stage changes.
struct Outcome {
    rows: Vec<botshot_engine::api::StageRow>,
    pairings: Vec<botshot_engine::api::Pairing>,
    bracket: Option<botshot_engine::api::Bracket>,
    scenario: String,
    label: String,
}

/// Reports a stage's progress to its match's feed, unless the stage has since been voided.
struct MatchSink {
    slot: Arc<Slot>,
    generation: u64,
}

impl MatchSink {
    fn current(&self) -> bool {
        self.slot.generation.load(Ordering::Acquire) == self.generation
    }
}

impl Sink for MatchSink {
    fn segment_started(&self, start: SegmentStart) {
        let state = self.slot.state();
        if !self.current() {
            return;
        }
        let mut feed = lock(&self.slot.feed);
        feed.segment_started(start);
        self.slot.snapshot_all(&state, &mut feed);
    }

    fn tick(&self, tick: TickData) {
        if self.current() {
            lock(&self.slot.feed).tick(tick);
        }
    }

    fn event(&self, event: EventDraft) {
        if self.current() {
            lock(&self.slot.feed).event(event);
        }
    }
}

fn run_stage(slot: Arc<Slot>, plan: StagePlan, rx: Receiver<Control>, generation: u64) {
    let sink = MatchSink {
        slot: slot.clone(),
        generation,
    };
    let env = Env {
        record: &slot.record,
        sink: &sink,
        control: &rx,
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| play(plan, &env)));
    match outcome {
        Ok(Some(outcome)) => finish_stage(&slot, generation, outcome),
        Ok(None) => {}
        Err(panic) => stage_panicked(&slot, generation, panic),
    }
}

/// A stage's thread panicked: the stage is void.
pub(crate) fn stage_panicked(
    slot: &Arc<Slot>,
    generation: u64,
    panic: Box<dyn std::any::Any + Send>,
) {
    let detail = panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown".into());
    tracing::error!(match_id = %slot.id, %detail, "a stage stopped on an internal error");
    let head = slot.head();
    let registry = slot.registry.clone();
    let voided = slot.change(|state| {
        if state.generation != generation || !state.is_live() {
            return Ok(((), Vec::new()));
        }
        let frames = state.void_stage(
            &registry,
            "internal_error",
            "The stage stopped on an internal error in the server; the stage is void",
            head,
        )?;
        slot.cancel_thread();
        Ok(((), frames))
    });
    if voided.is_ok() {
        slot.void_live();
    }
}

fn play(plan: StagePlan, env: &Env<'_>) -> Option<Outcome> {
    match plan {
        StagePlan::Heat {
            plan,
            classes,
            scenario,
            label,
        } => {
            let HeatEnd::Completed(seat_runs) = fine_print::run_heat(plan, env) else {
                return None;
            };
            let mut runs: HashMap<String, Vec<botshot_engine::api::RunResult>> = seat_runs
                .into_iter()
                .map(|seat| (seat.seat_id, seat.runs))
                .collect();
            let rows = fine_print::score_heat(
                classes
                    .into_iter()
                    .map(|(seat_id, class)| ScoreInput {
                        runs: runs.remove(&seat_id).unwrap_or_default(),
                        seat_id,
                        class,
                    })
                    .collect(),
            );
            Some(Outcome {
                rows,
                pairings: Vec::new(),
                bracket: None,
                scenario,
                label,
            })
        }
        StagePlan::Round {
            plan,
            mut bracket,
            scenario,
            label,
        } => {
            let stage = plan.stage as usize;
            let RoundEnd::Completed(pairings) = stop_hunt::run_round(plan, env) else {
                return None;
            };
            bracket.rounds[stage].pairings = pairings.clone();
            stop_hunt::advance(&mut bracket);
            Some(Outcome {
                rows: Vec::new(),
                pairings,
                bracket: Some(bracket),
                scenario,
                label,
            })
        }
    }
}

fn finish_stage(slot: &Arc<Slot>, generation: u64, outcome: Outcome) {
    let closed = slot.change(|state| {
        if state.generation != generation || !state.is_live() {
            return Err(ApiErr::conflict("the stage was voided before it ended"));
        }
        let stage = state.stage;
        let scored = [
            Draft::new(
                Kind::Score,
                &json!({"stage": stage, "rows": outcome.rows, "pairings": outcome.pairings, "bracket": outcome.bracket}),
            )
            .stage(stage),
            Draft::new(Kind::HeatClosed, &json!({"stage": stage, "label": outcome.label})).stage(stage),
        ];
        let head = slot
            .record
            .append_all(&scored)
            .map_err(ApiErr::internal)?
            .ok_or_else(|| ApiErr::internal("the record is empty"))?;
        let result = StageResult {
            stage,
            label: outcome.label.clone(),
            scenario: outcome.scenario.clone(),
            seed: state.seeds.get(&stage).map(u64::to_string).unwrap_or_default(),
            rows: outcome.rows.clone(),
            pairings: outcome.pairings.clone(),
            record_head: RecordHead {
                seq: head.seq,
                hash: head.hash,
            },
            ended_at: now_iso(),
        };
        let frames = state.close_stage(result, outcome.bracket.clone());
        lock(&slot.control).take();
        Ok(((), frames))
    });
    match closed {
        Ok(()) => slot.clear_live(),
        Err(error) => {
            tracing::info!(match_id = %slot.id, reason = %error.message, "stage result not applied")
        }
    }
}
