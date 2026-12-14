//! A module game's stage, on a thread of its own: the [`Host`] its [`StageCtx`] runs over.
//!
//! The control plane talks to the stage through one channel: organizer controls (pause, resume,
//! cancel) and the actions people send, in the order they arrived. The show clock is real time
//! less the time spent paused; while paused the stage's thread waits inside `sleep_until`, so a
//! game needs no code of its own for pauses.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use botshot_engine::api::{ErrorCode, ModuleStageResult, RecordHead};
use botshot_engine::segment::Control;
use botshot_engine::util::now_iso;
use botshot_kit::doc::DocPatch;
use botshot_kit::models::Models;
use botshot_kit::recorded::{RecordedModels, call_body};
use botshot_kit::{
    Flow, Game, Host, Incoming, PublishedFile, Release, Spectator, StageCtx, StageEnd, StageSetup,
    Visibility,
};
use botshot_record::{Draft, Kind, Visibility as RecordVisibility};
use serde_json::{Value, json};

use crate::error::ApiErr;
use crate::hub::{Slot, lock};
use crate::store::write_atomic;

/// What the control plane sends a running module stage.
pub enum HostMsg {
    Control(Control),
    Action(Incoming),
}

/// Everything a module stage needs, read from the state when it starts.
pub struct ModulePlan {
    pub game: Arc<dyn Game>,
    pub setup: StageSetup,
}

/// Real time, less the time spent paused.
struct ShowClock {
    started: Instant,
    held: Duration,
    paused_at: Option<Instant>,
    /// How many pauses have started, for [`Host::pauses`].
    pauses: u64,
}

impl ShowClock {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            held: Duration::ZERO,
            paused_at: None,
            pauses: 0,
        }
    }

    fn now_ms(&self) -> u64 {
        let end = self.paused_at.unwrap_or_else(Instant::now);
        end.saturating_duration_since(self.started)
            .saturating_sub(self.held)
            .as_millis() as u64
    }

    fn pause(&mut self) {
        if self.paused_at.is_none() {
            self.paused_at = Some(Instant::now());
            self.pauses += 1;
        }
    }

    fn resume(&mut self) {
        if let Some(at) = self.paused_at.take() {
            self.held += at.elapsed();
        }
    }
}

/// How a record frame's visibility follows a document's: the record has no spectator tier, so
/// a spectator's private frames are the referee's.
fn record_visibility(visibility: &Visibility) -> RecordVisibility {
    match visibility {
        Visibility::Public => RecordVisibility::Public,
        Visibility::Seat(id) => RecordVisibility::Seat(id.clone()),
        Visibility::Spectator(_) | Visibility::Admin => RecordVisibility::Referee,
    }
}

struct ServerHost {
    slot: Arc<Slot>,
    generation: u64,
    stage: u32,
    rx: Receiver<HostMsg>,
    clock: ShowClock,
    inbox: Vec<Incoming>,
    cancelled: bool,
    /// Files the game published for the end of the stage.
    held: Arc<std::sync::Mutex<Vec<PublishedFile>>>,
}

/// Writes a file a game published into the match's media and lists it there.
fn store_published(slot: &Slot, file: &PublishedFile) -> Result<(), String> {
    std::fs::create_dir_all(&slot.media_dir).map_err(|error| error.to_string())?;
    write_atomic(&slot.media_dir.join(&file.name), &file.bytes)
        .map_err(|error| error.to_string())?;
    let info = botshot_engine::api::MediaInfo {
        name: file.name.clone(),
        bytes: file.bytes.len() as u64,
        content_type: file.content_type.clone(),
        uploaded_at: now_iso(),
    };
    let digest = botshot_record::sha256_hex(&file.bytes);
    slot.change(|state| Ok(((), state.add_media(info, &digest))))
        .map_err(|error| error.message)
}

impl ServerHost {
    fn current(&self) -> bool {
        self.slot.generation.load(Ordering::Acquire) == self.generation
    }

    fn handle(&mut self, msg: HostMsg) {
        match msg {
            HostMsg::Control(Control::Pause) => self.clock.pause(),
            HostMsg::Control(Control::Resume) => self.clock.resume(),
            HostMsg::Control(Control::Cancel) => self.cancelled = true,
            HostMsg::Action(action) if self.clock.paused_at.is_some() => {
                action.refuse(ErrorCode::Conflict, "The stage is paused")
            }
            HostMsg::Action(action) => self.inbox.push(action),
        }
    }

    fn drain(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(msg) => self.handle(msg),
                Err(TryRecvError::Empty) => break,
                // The control plane let go of the stage: it was voided.
                Err(TryRecvError::Disconnected) => {
                    self.cancelled = true;
                    break;
                }
            }
        }
    }
}

impl Host for ServerHost {
    fn clock_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    fn wait(&mut self, until_ms: u64, wake_on_action: bool) -> Flow {
        loop {
            self.drain();
            if self.cancelled {
                return Flow::Stop;
            }
            let paused = self.clock.paused_at.is_some();
            let now = self.clock.now_ms();
            if !paused && ((wake_on_action && !self.inbox.is_empty()) || now >= until_ms) {
                return Flow::Go;
            }
            let limit = if paused {
                Duration::from_secs(1)
            } else {
                Duration::from_millis(until_ms - now)
            };
            match self.rx.recv_timeout(limit) {
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => self.cancelled = true,
            }
        }
    }

    fn actions(&mut self) -> Vec<Incoming> {
        self.drain();
        std::mem::take(&mut self.inbox)
    }

    fn spectators(&self) -> Vec<Spectator> {
        self.slot
            .state()
            .spectators
            .iter()
            .map(|spectator| Spectator {
                id: spectator.id.clone(),
                name: spectator.name.clone(),
                origin: spectator.origin.clone(),
            })
            .collect()
    }

    fn publish(&mut self, patch: DocPatch) {
        if self.current() {
            lock(&self.slot.feed).doc_patch(patch);
        }
    }

    fn record(&mut self, kind: &str, body: Value, visibility: Visibility) {
        if !self.current() {
            return;
        }
        let draft = Draft::new(Kind::Game, &json!({"kind": kind, "body": body}))
            .visibility(record_visibility(&visibility))
            .stage(self.stage);
        if let Err(error) = self.slot.record.append(&draft) {
            tracing::error!(match_id = %self.slot.id, %error, "a game's frame was not recorded");
        }
    }

    fn pauses(&self) -> u64 {
        self.clock.pauses
    }

    fn publish_file(&mut self, file: PublishedFile) -> Result<(), String> {
        if !self.current() {
            return Err("the stage was voided".into());
        }
        match file.release {
            Release::Now => store_published(&self.slot, &file),
            Release::AtEnd => {
                lock(&self.held).push(file);
                Ok(())
            }
        }
    }
}

/// Runs one module stage to its end on the calling thread, then applies its result.
pub fn run_module_stage(slot: Arc<Slot>, plan: ModulePlan, rx: Receiver<HostMsg>, generation: u64) {
    let ModulePlan { game, mut setup } = plan;
    let stage = setup.stage;
    // Every finished model call goes to the record, whatever the game does with it.
    let record = slot.record.clone();
    setup.models = Arc::new(RecordedModels::new(
        setup.models.clone(),
        Arc::new(move |result| {
            let draft = Draft::new(Kind::ModelCall, &call_body(result))
                .visibility(RecordVisibility::Referee)
                .stage(stage);
            if let Err(error) = record.append(&draft) {
                tracing::error!(%error, "a model call was not recorded");
            }
        }),
    )) as Arc<dyn Models>;
    {
        let state = slot.state();
        if state.generation != generation {
            return;
        }
        let mut feed = lock(&slot.feed);
        feed.doc_started(stage);
        slot.snapshot_all(&state, &mut feed);
    }
    let held = Arc::new(std::sync::Mutex::new(Vec::new()));
    let host = ServerHost {
        slot: slot.clone(),
        generation,
        stage,
        rx,
        clock: ShowClock::new(),
        inbox: Vec::new(),
        cancelled: false,
        held: held.clone(),
    };
    let mut ctx = StageCtx::new(setup, Box::new(host));
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let end = game.run_stage(&mut ctx);
        ctx.finish();
        (end, ctx.stopped())
    }));
    drop(ctx);
    match outcome {
        Ok((end, false)) => {
            // Held files are served with the stage's result, not after it.
            if slot.generation.load(Ordering::Acquire) == generation {
                for file in lock(&held).drain(..) {
                    if let Err(error) = store_published(&slot, &file) {
                        tracing::error!(match_id = %slot.id, name = %file.name, %error,
                            "a published file was not stored");
                    }
                }
            }
            finish_module_stage(&slot, generation, end)
        }
        // Cancelled: the control plane has already voided the stage.
        Ok((_, true)) => {}
        Err(panic) => crate::hub::stage_panicked(&slot, generation, panic),
    }
}

fn finish_module_stage(slot: &Arc<Slot>, generation: u64, end: StageEnd) {
    let registry = slot.registry.clone();
    let closed = slot.change(|state| {
        if state.generation != generation || !state.is_live() {
            return Err(ApiErr::conflict("the stage was voided before it ended"));
        }
        let stage = state.stage;
        let label = end
            .label
            .clone()
            .unwrap_or_else(|| format!("{} {}", state.stage_label(&registry), stage + 1));
        let scored = [
            Draft::new(
                Kind::Score,
                &json!({"stage": stage, "rows": end.rows, "summary": end.summary, "eliminated": end.eliminated}),
            )
            .stage(stage),
            // What the game carries forward may hold what players must not see yet.
            Draft::new(
                Kind::Game,
                &json!({"kind": "carry", "body": {"seats": end.carry, "match": end.match_carry}}),
            )
            .visibility(RecordVisibility::Referee)
            .stage(stage),
            Draft::new(Kind::HeatClosed, &json!({"stage": stage, "label": label})).stage(stage),
        ];
        let head = slot
            .record
            .append_all(&scored)
            .map_err(ApiErr::internal)?
            .ok_or_else(|| ApiErr::internal("the record is empty"))?;
        let result = ModuleStageResult {
            stage,
            label,
            ended_at: now_iso(),
            voided: false,
            rows: end.rows.clone(),
            summary: end.summary.clone(),
            record_head: RecordHead {
                seq: head.seq,
                hash: head.hash,
            },
        };
        let frames = state.close_module_stage(&registry, result, &end);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_show_clock_counts_pauses_and_holds_through_them() {
        let mut clock = ShowClock::new();
        assert_eq!(clock.pauses, 0);
        clock.pause();
        let held = clock.now_ms();
        clock.pause();
        assert_eq!(clock.pauses, 1, "pausing a paused clock is not a new pause");
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(clock.now_ms(), held);
        clock.resume();
        clock.pause();
        assert_eq!(clock.pauses, 2);
    }
}
