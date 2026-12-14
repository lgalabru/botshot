//! One stage of Secret Ingredient (section 2): the reveal, training with its tastings and
//! uploads, the buzzer and the lock. Service and the pit stop are in `service.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use botshot_exchange::{AccountId, OrderId};
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::{
    DocEventDraft, Flow, Policy, PolicyError, Release, StageCtx, StageEnd, Visibility,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::check::Checked;
use super::crowd::Crowd;
use super::data::{Pantry, digest, service_csv, validation_csv};
use super::entry::{self, SLOT, kib};
use super::house::{self, House};
use super::market::{OBS_LEN, Row, SiMarket, UNITS, to_csv};
use super::scorer::{Cooked, Done, Scorer, Taster};
use super::settings::Rules;
use super::{card, taste};

/// How often the stage looks for finished background work while it waits.
const POLL_MS: u64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Phase {
    Reveal,
    Training,
    Buzzer,
    Service,
    Over,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reveal => "reveal",
            Self::Training => "training",
            Self::Buzzer => "buzzer",
            Self::Service => "service",
            Self::Over => "over",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    Seat,
    House,
    Organizer,
}

impl By {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Seat => "seat",
            Self::House => "house",
            Self::Organizer => "organizer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Pending,
    Passed,
    Failed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Passed => "passed",
            Self::Failed => "failed",
        }
    }
}

/// One upload, refusals aside: those are only recorded.
pub(super) struct Upload {
    pub id: u32,
    pub seat: usize,
    pub at_ms: u64,
    pub filename: String,
    pub bytes: Arc<[u8]>,
    pub digest: String,
    pub by: By,
    pub in_pit: bool,
    pub status: Status,
    pub checked: Option<Checked>,
    pub taster: Option<Taster>,
    /// Profit by slice, for the slices tasted so far.
    pub profits: BTreeMap<u32, f64>,
    /// Tastings asked for and not yet back.
    pub tasting: BTreeSet<u32>,
    pub scored: bool,
    /// A house network's width, for the sous-chef's retrain.
    pub width: usize,
}

impl Upload {
    pub fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    pub fn val(&self) -> Option<f64> {
        let profits: Vec<f64> = self.profits.values().copied().collect();
        taste::val(&profits)
    }

    pub fn shape(&self) -> Value {
        self.checked
            .as_ref()
            .and_then(|c| c.shape.clone())
            .unwrap_or(Value::Null)
    }

    pub fn code(&self) -> Option<&'static str> {
        self.checked.as_ref().and_then(|c| c.code)
    }
}

/// Calls that gave no action, by why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Faults {
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
}

impl Faults {
    pub fn json(&self) -> Value {
        json!({"late": self.late, "invalid": self.invalid, "failed": self.failed})
    }

    pub fn add(&mut self, error: &PolicyError) {
        match error {
            PolicyError::Late { .. } => self.late += 1,
            PolicyError::Invalid(_) => self.invalid += 1,
            PolicyError::Failed(_) => self.failed += 1,
        }
    }
}

/// One stretch of service a model ran for, for `si.actions`.
pub(super) struct Running {
    pub upload: u32,
    pub policy: Box<dyn Policy>,
    pub from_step: u64,
    pub hasher: Sha256,
    pub ok: u32,
    pub faults: Faults,
}

/// The last call, for the seat's own view.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LastCall {
    pub observation: [f32; OBS_LEN],
    pub action: (f64, f64),
    pub status: &'static str,
}

/// A pit stop, called or under way.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pit {
    pub by: By,
    pub called_step: u64,
    pub start_step: u64,
    pub end_step: u64,
    pub tape: String,
    pub tape_digest: String,
    pub uploads: Vec<u32>,
    pub profit_at_call: i128,
    pub flat_step: Option<u64>,
    /// `pit_return` asked for the stop to end before the next step.
    pub returning: bool,
    /// The sous-chef's stop upload: due on this step.
    pub house_due: Option<u64>,
}

/// A finished pit stop, for results.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PitDone {
    pub start_step: u64,
    pub end_step: u64,
    pub upload: Option<u32>,
    pub profit_start: i128,
    pub profit_end: i128,
}

pub(super) struct SeatState {
    pub id: String,
    pub name: String,
    pub note: String,
    pub summary: String,
    pub house: Option<&'static House>,
    pub account: AccountId,
    /// Uploads made in the stage, entry file aside: what the gap and the limit count.
    pub counted: u32,
    pub last_upload_ms: Option<u64>,
    pub uploads: Vec<u32>,
    pub current: Option<u32>,
    pub locked: Option<u32>,
    pub running: Option<Running>,
    pub target: f64,
    pub urgency: f64,
    pub working: Option<OrderId>,
    pub out: Option<String>,
    pub out_order: usize,
    pub pit: Option<Pit>,
    pub stops: u32,
    pub pits: Vec<PitDone>,
    pub faults: Faults,
    pub last: Option<LastCall>,
    pub idle_paid: i128,
    pub fees: f64,
    pub volume: i64,
    pub slowest_call_us: u64,
    /// The service step of the slowest call, for the commentary on what made it slow.
    pub slowest_call_step: u64,
    /// Profit after each service step, in units.
    pub profits: Vec<i128>,
    /// `si.actions` bodies of the models that have stopped running.
    pub actions: Vec<Value>,
    /// Checkpoints a house seat has made and not yet submitted, by boundary.
    pub cooked: BTreeMap<u32, (Vec<u8>, usize)>,
    pub stop_upload: Option<(Vec<u8>, usize)>,
}

impl SeatState {
    pub fn live(&self) -> bool {
        self.out.is_none()
    }

    pub fn in_pit(&self, step: u64) -> bool {
        self.pit.as_ref().is_some_and(|p| step >= p.start_step)
    }
}

/// A tasting's uploads still out, and each seat's current upload when it fell.
pub(super) type TastingWait = (BTreeSet<u32>, Vec<(usize, u32)>);

pub(super) struct Stage {
    pub rules: Rules,
    pub pantry: Pantry,
    pub slices: Vec<Arc<Vec<Row>>>,
    pub dataset: Arc<Vec<Row>>,
    pub card: Value,
    pub files: Vec<(String, usize, String)>,
    pub commitment: Commitment,
    pub opening: Option<Opening>,
    pub m: SiMarket,
    /// The service tape: the warm-up rows, then a row a step.
    pub rows: Vec<Row>,
    pub seats: Vec<SeatState>,
    pub uploads: Vec<Upload>,
    pub crowd: Crowd,
    pub scorer: Scorer,
    /// Results held for the next point where `house_sync` applies them.
    pub held: Vec<Done>,
    pub phase: Phase,
    pub phase_ends: Option<u64>,
    pub now_ms: u64,
    /// Slices opened.
    pub opened: u32,
    /// The tastings training will have: `K`, less after `end_training`.
    pub tastings: u32,
    pub end_training: bool,
    /// Tastings whose frame waits for its slice's results: the uploads still out.
    pub tasting_wait: BTreeMap<u32, TastingWait>,
    pub step: u64,
    pub rotate: usize,
    pub trade_seq: u64,
    pub fills: Vec<Value>,
    pub flatten_orders: BTreeSet<u64>,
    pub tapes: Vec<(String, u64)>,
    pub ledger_ok: bool,
    pub checks: Value,
    pub disqualified: usize,
    pub winner: Option<usize>,
    pub leader: Option<usize>,
    pub sync: bool,
    /// The show clock at service's step 0, which steps are counted from.
    pub service_ms: u64,
    pub loader: Option<Arc<dyn botshot_kit::Loader>>,
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    stage.start(ctx);
    let r = stage.rules.clone();
    // Reveal: the card is out, uploads wait.
    if stage.wait(ctx, r.reveal_ms) == Flow::Stop {
        return stage.cancel(ctx);
    }
    stage.set_phase(ctx, Phase::Training, Some(r.tasting_at(r.tastings)));
    stage.house_boundary(ctx, 0);
    let mut k = 1;
    loop {
        if stage.wait(ctx, r.tasting_at(k)) == Flow::Stop {
            return stage.cancel(ctx);
        }
        let last = k >= stage.tastings || stage.end_training;
        if last {
            stage.tastings = k;
        }
        stage.tasting(ctx, k);
        if last {
            break;
        }
        stage.house_boundary(ctx, k);
        k += 1;
    }
    // With `house_sync` the buzzer is the last tasting's time, not when the stage got to it, so
    // that every time after it (a stop upload's arrival) repeats with the seed.
    let buzzer = if stage.sync && !stage.end_training {
        r.tasting_at(k).max(r.reveal_ms)
    } else {
        ctx.clock_ms()
    };
    stage.set_phase(ctx, Phase::Buzzer, Some(buzzer + r.lock_ms));
    if stage.settle_checks(ctx, buzzer + r.lock_ms / 2) == Flow::Stop {
        return stage.cancel(ctx);
    }
    stage.lock(ctx);
    stage.warm_up(ctx);
    let service = buzzer + r.lock_ms;
    stage.service_ms = service;
    if stage.wait(ctx, service) == Flow::Stop {
        return stage.cancel(ctx);
    }
    stage.set_phase(
        ctx,
        Phase::Service,
        Some(service + r.service_steps * r.step_ms),
    );
    for s in 1..=r.service_steps {
        if stage.wait(ctx, service + s * r.step_ms) == Flow::Stop {
            return stage.cancel(ctx);
        }
        stage.service_step(ctx, s);
    }
    let over = ctx.clock_ms();
    let end = stage.finish(ctx);
    stage.set_phase(ctx, Phase::Over, Some(over + r.over_ms));
    if stage.wait(ctx, over + r.over_ms) == Flow::Stop {
        return stage.cancel(ctx);
    }
    end
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let recipe = rules.recipe();
        let pantry = Pantry::make(&|label| ctx.rng(label), &recipe);
        let commit_value = json!({
            "ingredient": pantry.ingredient.to_json(),
            "twist": pantry.ingredient.twist.as_ref().map(|t| t.to_json()),
            "service_seed": pantry.service_seed.to_string(),
        });
        let (commitment, opening) =
            Commitment::commit(&commit_value, ctx.rng("commit").next_u64(), "si.ingredient");
        let dataset_csv = to_csv(&pantry.dataset);
        let files = vec![(
            "si-dataset.csv".to_string(),
            dataset_csv.len(),
            digest(&dataset_csv),
        )];
        let card = card(&pantry.ingredient, &recipe, &commitment.digest, &files);
        let mut m = SiMarket::new(pantry.service_seed, rules.market());
        let mut seats = Vec::new();
        for seat in ctx.seats().iter().filter(|s| !s.eliminated) {
            let Some(entry) = seat.entry.as_ref() else {
                continue;
            };
            let account = m.open_seat(rules.start_equity, rules.max_position);
            seats.push(SeatState {
                id: seat.id.clone(),
                name: seat.name.clone(),
                note: entry.text.clone().unwrap_or_default().trim().to_string(),
                summary: entry::summary(entry),
                house: entry.house_id.as_deref().and_then(house::house),
                account,
                counted: 0,
                last_upload_ms: None,
                uploads: Vec::new(),
                current: None,
                locked: None,
                running: None,
                target: 0.0,
                urgency: 0.5,
                working: None,
                out: None,
                out_order: 0,
                pit: None,
                stops: 0,
                pits: Vec::new(),
                faults: Faults::default(),
                last: None,
                idle_paid: 0,
                fees: 0.0,
                volume: 0,
                slowest_call_us: 0,
                slowest_call_step: 0,
                profits: Vec::new(),
                actions: Vec::new(),
                cooked: BTreeMap::new(),
                stop_upload: None,
            });
        }
        let slices = pantry.slices.iter().cloned().map(Arc::new).collect();
        let dataset = Arc::new(pantry.dataset.clone());
        Self {
            sync: rules.house_sync,
            service_ms: 0,
            tastings: rules.tastings,
            crowd: Crowd::new(rules.crowd_start),
            scorer: Scorer::new(ctx.loader()),
            loader: ctx.loader(),
            rules,
            slices,
            dataset,
            card,
            files,
            commitment,
            opening: Some(opening),
            m,
            rows: Vec::new(),
            seats,
            uploads: Vec::new(),
            held: Vec::new(),
            phase: Phase::Reveal,
            phase_ends: None,
            now_ms: 0,
            opened: 0,
            end_training: false,
            tasting_wait: BTreeMap::new(),
            step: 0,
            rotate: 0,
            trade_seq: 0,
            fills: Vec::new(),
            flatten_orders: BTreeSet::new(),
            tapes: Vec::new(),
            ledger_ok: true,
            checks: Value::Null,
            disqualified: 0,
            winner: None,
            leader: None,
            pantry,
        }
    }

    pub fn seat_index(&self, id: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.id == id)
    }

    pub fn equity(&self, seat: usize) -> i128 {
        self.m.equity_units(self.seats[seat].account)
    }

    pub fn profit(&self, seat: usize) -> i128 {
        self.equity(seat) - i128::from(self.rules.start_equity) * UNITS
    }

    pub fn upload(&self, id: u32) -> &Upload {
        &self.uploads[id as usize]
    }

    pub fn current_val(&self, seat: usize) -> Option<f64> {
        self.seats[seat].current.and_then(|u| self.upload(u).val())
    }

    // ---- Waiting -------------------------------------------------------------------------------

    /// Waits until the show clock reaches `until`, answering actions and taking in finished
    /// background work as it comes. Returns early, with `Go`, when `end_training` is asked for
    /// in training.
    pub(super) fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Flow {
        loop {
            self.now_ms = ctx.clock_ms();
            self.fund_crowd(ctx);
            if self.take_in(ctx) {
                self.refresh(ctx);
                ctx.publish();
            }
            if self.now_ms >= until || (self.end_training && self.phase == Phase::Training) {
                return Flow::Go;
            }
            let background = !self.sync && (self.scorer.busy > 0 || self.cooking());
            let next = if background {
                until.min(self.now_ms + POLL_MS)
            } else {
                until
            };
            if ctx.wait_until(next) == Flow::Stop {
                return Flow::Stop;
            }
            self.now_ms = ctx.clock_ms();
            let actions = ctx.actions();
            if !actions.is_empty() {
                for action in actions {
                    self.act(ctx, action);
                }
                self.refresh(ctx);
                ctx.publish();
            }
        }
    }

    /// Whether a house seat may still hand in work.
    fn cooking(&self) -> bool {
        self.phase <= Phase::Training
            || self
                .seats
                .iter()
                .any(|s| s.pit.as_ref().is_some_and(|p| p.house_due.is_some()))
    }

    /// Takes in what the background has finished. Without `house_sync`, results are applied at
    /// once; with it they wait for [`Stage::sync`]. Returns whether anything changed.
    fn take_in(&mut self, ctx: &mut StageCtx) -> bool {
        let mut changed = false;
        while let Ok(cooked) = self.scorer.cooked_rx.try_recv() {
            self.store_cooked(cooked);
        }
        if !self.sync {
            if self.phase == Phase::Training {
                changed |= self.submit_ready(ctx, None);
            }
            while let Ok(done) = self.scorer.rx.try_recv() {
                self.scorer.finished(&done);
                self.apply(ctx, done);
                changed = true;
            }
        }
        changed
    }

    fn store_cooked(&mut self, cooked: Cooked) {
        let s = &mut self.seats[cooked.seat];
        match cooked.boundary {
            Some(k) => {
                s.cooked.insert(k, (cooked.bytes, cooked.width));
            }
            None => s.stop_upload = Some((cooked.bytes, cooked.width)),
        }
    }

    /// With `house_sync`: waits for every job out, then applies the results in a fixed order,
    /// again until nothing is left. Without it, applies what is ready.
    pub(super) fn sync(&mut self, ctx: &mut StageCtx) {
        if !self.sync {
            self.take_in(ctx);
            return;
        }
        loop {
            while self.scorer.busy > 0 {
                match self.scorer.rx.recv() {
                    Ok(done) => {
                        self.scorer.finished(&done);
                        self.held.push(done);
                    }
                    Err(_) => break,
                }
            }
            if self.held.is_empty() {
                break;
            }
            let mut held = std::mem::take(&mut self.held);
            held.sort_by_key(Done::key);
            for done in held {
                self.apply(ctx, done);
            }
        }
    }

    /// Waits, within `deadline` (with `house_sync`, as long as it takes), for every check and
    /// tasting out: the lock fixes what they found.
    fn settle_checks(&mut self, ctx: &mut StageCtx, deadline: u64) -> Flow {
        if self.sync {
            self.sync(ctx);
            return Flow::Go;
        }
        while self.scorer.busy > 0 && ctx.clock_ms() < deadline {
            let next = (ctx.clock_ms() + POLL_MS).min(deadline);
            if self.wait(ctx, next) == Flow::Stop {
                return Flow::Stop;
            }
        }
        Flow::Go
    }

    fn fund_crowd(&mut self, ctx: &mut StageCtx) {
        for spectator in ctx.spectators() {
            if self.crowd.fund(&spectator.id) {
                self.refresh_spectator(ctx, &spectator.id, &spectator.name);
            }
        }
    }

    pub(super) fn set_phase(&mut self, ctx: &mut StageCtx, phase: Phase, ends: Option<u64>) {
        self.now_ms = ctx.clock_ms();
        self.phase = phase;
        self.phase_ends = ends;
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- The start and the reveal --------------------------------------------------------------

    fn start(&mut self, ctx: &mut StageCtx) {
        let slices: Vec<String> = self
            .slices
            .iter()
            .map(|rows| digest(&to_csv(rows)))
            .collect();
        let service = service_csv(&self.pantry.path);
        let validation = validation_csv(&self.pantry.slices);
        ctx.record(
            "si.commit",
            json!({
                "commitment": self.commitment.digest,
                "files": self.files.iter().map(|(name, bytes, digest)| json!({"name": name, "bytes": bytes, "digest": digest})).collect::<Vec<_>>(),
                "slices": slices,
                "validation": digest(&validation),
                "service": digest(&service),
            }),
            Visibility::Public,
        );
        // What opens at the end is held by the host until then.
        let _ = ctx.publish_file("si-validation.csv", validation, "text/csv", Release::AtEnd);
        let _ = ctx.publish_file("si-service.csv", service, "text/csv", Release::AtEnd);
        let card_bytes = serde_json::to_vec_pretty(&self.card).unwrap_or_default();
        let dataset = to_csv(&self.pantry.dataset);
        let _ = ctx.publish_file(
            "si-card.json",
            card_bytes.clone(),
            "application/json",
            Release::Now,
        );
        let _ = ctx.publish_file("si-dataset.csv", dataset, "text/csv", Release::Now);
        let mut files = vec![
            json!({"name": "si-card.json", "bytes": card_bytes.len(), "digest": digest(&card_bytes)}),
        ];
        files.extend(
            self.files.iter().map(
                |(name, bytes, digest)| json!({"name": name, "bytes": bytes, "digest": digest}),
            ),
        );
        ctx.record(
            "si.reveal",
            json!({"card": self.card, "files": files}),
            Visibility::Public,
        );
        let n = self.seats.len();
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!(
                    "{} kitchens. The ingredient is sealed: {}….",
                    count_word(n),
                    &self.commitment.digest[..4]
                ),
            )
            .data(json!({"seats": n, "commit": self.commitment.digest})),
        );
        let structures = self.pantry.ingredient.structures.len();
        ctx.doc().event(
            DocEventDraft::new(
                "reveal",
                format!(
                    "Ten feeds, {} {}{}.",
                    count_word(structures).to_lowercase(),
                    if structures == 1 {
                        "structure"
                    } else {
                        "structures"
                    },
                    if self.rules.twist {
                        ", a twist in service"
                    } else {
                        ", no twist"
                    }
                ),
            )
            .data(json!({
                "feeds": self.card["feeds"], "structures": structures, "twist": self.rules.twist,
                "files": files,
            })),
        );
        // Entry files are the first uploads, received at 0 ms.
        for seat in 0..self.seats.len() {
            let file = ctx
                .seats()
                .iter()
                .find(|s| s.id == self.seats[seat].id)
                .and_then(|s| s.entry.as_ref().and_then(|e| e.file(SLOT)).cloned());
            if let Some(file) = file {
                match file.bytes() {
                    Ok(bytes) => {
                        self.accept_upload(ctx, seat, &file.filename, bytes, By::Seat, false, 0, 0);
                    }
                    Err(error) => {
                        ctx.record(
                            "si.upload",
                            json!({"upload_id": null, "seat_id": self.seats[seat].id, "at_ms": 0,
                                   "phase": "reveal", "in_pit": false, "by": "seat",
                                   "digest": file.digest, "bytes": file.size,
                                   "result": format!("not_a_model: {error}")}),
                            Visibility::Public,
                        );
                    }
                }
            }
        }
        // The house seats start cooking.
        for seat in 0..self.seats.len() {
            let Some(h) = self.seats[seat].house else {
                continue;
            };
            let tx = self.scorer.cooked_tx.clone();
            let rows = self.dataset.clone();
            let (tastings, cap) = (self.rules.tastings, self.rules.max_model_bytes);
            let id = h.id;
            std::thread::spawn(move || {
                house::train(id, &rows, tastings, cap, &mut |k, bytes, width| {
                    tx.send(Cooked {
                        seat,
                        boundary: Some(k),
                        bytes,
                        width,
                    })
                    .is_ok()
                });
            });
        }
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- Uploads -------------------------------------------------------------------------------

    /// Takes an upload that passed the rules: records it, publishes its file for the end and
    /// sends it to be checked. `counted`: whether it counts toward the gap and the limit.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn accept_upload(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        filename: &str,
        bytes: Arc<[u8]>,
        by: By,
        in_pit: bool,
        at_ms: u64,
        width: usize,
    ) -> u32 {
        let id = self.uploads.len() as u32;
        let digest = digest(&bytes);
        let s = &mut self.seats[seat];
        // An entry file, received at 0 ms, is not counted.
        if at_ms > 0 {
            s.counted += 1;
            s.last_upload_ms = Some(at_ms);
        }
        s.uploads.push(id);
        if let Some(pit) = s.pit.as_mut().filter(|_| in_pit) {
            pit.uploads.push(id);
        }
        let seat_id = s.id.clone();
        let name = s.name.clone();
        ctx.record(
            "si.upload",
            json!({"upload_id": id, "seat_id": seat_id, "at_ms": at_ms,
                   "phase": self.phase.as_str(), "in_pit": in_pit, "by": by.as_str(),
                   "digest": digest, "bytes": bytes.len(), "result": "pending"}),
            Visibility::Public,
        );
        let _ = ctx.publish_file(
            &format!("upload-{digest}.onnx"),
            bytes.to_vec(),
            "application/octet-stream",
            Release::AtEnd,
        );
        ctx.doc().event(
            DocEventDraft::new(
                "upload_received",
                format!("{name} uploads #{id}, {}.", kib(bytes.len() as u64)),
            )
            .seat(&seat_id)
            .data(json!({"seat_id": seat_id, "upload_id": id, "bytes": bytes.len(), "in_pit": in_pit})),
        );
        self.scorer.check(
            id,
            bytes.clone(),
            self.rules.max_model_bytes,
            self.rules.deadline_ms,
        );
        self.uploads.push(Upload {
            id,
            seat,
            at_ms,
            filename: filename.to_string(),
            bytes,
            digest,
            by,
            in_pit,
            status: Status::Pending,
            checked: None,
            taster: None,
            profits: BTreeMap::new(),
            tasting: BTreeSet::new(),
            scored: false,
            width,
        });
        id
    }

    /// Applies one finished job.
    fn apply(&mut self, ctx: &mut StageCtx, done: Done) {
        match done {
            Done::Checked {
                upload,
                checked,
                taster,
            } => self.apply_check(ctx, upload, checked, taster),
            Done::Tasted {
                upload,
                slice,
                tasted,
            } => self.apply_taste(ctx, upload, slice, tasted),
        }
    }

    fn apply_check(
        &mut self,
        ctx: &mut StageCtx,
        id: u32,
        checked: Checked,
        taster: Option<Taster>,
    ) {
        let passed = checked.passed() && taster.is_some();
        ctx.record(
            "si.check",
            json!({"upload_id": id, "status": if passed { "passed" } else { "failed" },
                   "code": checked.code, "detail": checked.detail,
                   "shape": checked.shape,
                   "qualify": {"calls": checked.calls, "slowest_us": checked.slowest_us},
                   // Wall time: for the commentary, never for a score.
                   "ms": checked.ms}),
            Visibility::Public,
        );
        let u = &mut self.uploads[id as usize];
        u.status = if passed {
            Status::Passed
        } else {
            Status::Failed
        };
        u.taster = taster;
        let seat = u.seat;
        let (code, detail) = (checked.code, checked.detail.clone());
        u.checked = Some(checked);
        let name = self.seats[seat].name.clone();
        let seat_id = self.seats[seat].id.clone();
        if !passed {
            let code = code.unwrap_or("not_a_model");
            let what = match code {
                "over_cap" => "is over the cap",
                "slow" => "is too slow",
                _ => "is not a model",
            };
            ctx.doc().event(
                DocEventDraft::new("upload_failed", format!("{name}'s upload #{id} {what}."))
                    .seat(&seat_id)
                    .data(json!({"seat_id": seat_id, "upload_id": id, "code": code, "detail": detail})),
            );
            return;
        }
        // The latest received upload that passed is the seat's current model; a stop upload
        // only counts inside its stop, and never as the current training model.
        let u = &self.uploads[id as usize];
        if !u.in_pit && self.phase <= Phase::Buzzer && self.seats[seat].locked.is_none() {
            let newer = self.seats[seat].current.is_none_or(|c| c < id);
            if newer {
                self.seats[seat].current = Some(id);
            }
        }
        if !u.in_pit {
            for k in 1..=self.opened {
                self.ask_taste(id, k);
            }
        }
        self.maybe_scored(ctx, id);
    }

    fn ask_taste(&mut self, id: u32, k: u32) {
        let u = &mut self.uploads[id as usize];
        let Some(taster) = u.taster.clone() else {
            return;
        };
        if u.profits.contains_key(&k) || !u.tasting.insert(k) {
            return;
        }
        let rows = self.slices[(k - 1) as usize].clone();
        self.scorer.taste(id, k, taster, rows, self.rules.paper());
    }

    fn apply_taste(&mut self, ctx: &mut StageCtx, id: u32, k: u32, tasted: taste::Tasted) {
        let seat = {
            let u = &mut self.uploads[id as usize];
            u.tasting.remove(&k);
            u.profits.insert(k, tasted.profit);
            u.seat
        };
        let digest = self.uploads[id as usize].digest.clone();
        ctx.record(
            "si.taste",
            json!({"upload_id": id, "digest": digest, "slice": k, "profit": tasted.profit,
                   "trades": tasted.trades, "turnover": tasted.turnover}),
            Visibility::Public,
        );
        if self.seats[seat].current == Some(id) {
            let val = self.uploads[id as usize].val();
            let seat_id = self.seats[seat].id.clone();
            series(ctx, &format!("val:{seat_id}"), json!([id, val]));
        }
        self.maybe_scored(ctx, id);
        // A tasting's frame waits for every model it tasted.
        let ready = self
            .tasting_wait
            .get_mut(&k)
            .is_some_and(|(pending, _)| pending.remove(&id) && pending.is_empty());
        if ready {
            self.tasting_frame(ctx, k);
        }
    }

    /// An upload's first score, once every tasting it was sent for is back.
    fn maybe_scored(&mut self, ctx: &mut StageCtx, id: u32) {
        let u = &self.uploads[id as usize];
        if u.scored || !u.tasting.is_empty() || u.profits.is_empty() || u.status != Status::Passed {
            return;
        }
        let val = u.val();
        let seat = u.seat;
        let shape = u.shape();
        self.uploads[id as usize].scored = true;
        let prev = self.seats[seat]
            .uploads
            .iter()
            .rev()
            .filter(|&&p| p < id)
            .map(|&p| self.upload(p))
            .find(|p| p.status == Status::Passed && p.scored)
            .and_then(Upload::val);
        let s = &self.seats[seat];
        let (name, seat_id) = (s.name.clone(), s.id.clone());
        let mut text = format!("{name}: {} a slice", signed1(val.unwrap_or(0.0)));
        if let Some(p) = prev {
            let word = if val.unwrap_or(0.0) >= p {
                "up"
            } else {
                "down"
            };
            text.push_str(&format!(", {word} from {}", signed1(p)));
        }
        text.push('.');
        if let Some(depth) = shape["depth"].as_u64() {
            let params = shape["params"].as_u64().unwrap_or(0);
            text.push_str(&format!(
                " {depth} {}, {} weights.",
                if depth == 1 { "layer" } else { "layers" },
                thousands_int(params as i64)
            ));
        }
        ctx.doc().event(
            DocEventDraft::new("upload_scored", text)
                .seat(&seat_id)
                .data(
                    json!({"seat_id": seat_id, "upload_id": id, "val": val, "prev_val": prev,
                             "shape": shape}),
                ),
        );
    }

    // ---- Tastings and the house ----------------------------------------------------------------

    /// Tasting `k`: one more slice opens and every current model is tasted on it.
    fn tasting(&mut self, ctx: &mut StageCtx, k: u32) {
        self.now_ms = ctx.clock_ms();
        self.sync(ctx);
        self.opened = k;
        let mut pending = BTreeSet::new();
        let mut current = Vec::new();
        for seat in 0..self.seats.len() {
            if !self.seats[seat].live() {
                continue;
            }
            if let Some(id) = self.seats[seat].current {
                current.push((seat, id));
                self.ask_taste(id, k);
                if self.uploads[id as usize].tasting.contains(&k) {
                    pending.insert(id);
                }
            }
        }
        // Uploads still being checked are tasted on this slice once they pass.
        let empty = pending.is_empty();
        self.tasting_wait.insert(k, (pending, current));
        if empty {
            self.tasting_frame(ctx, k);
        }
        self.sync(ctx);
        self.refresh(ctx);
        ctx.publish();
    }

    /// `si.tasting` and the `tasting` event, once tasting `k`'s results are in.
    fn tasting_frame(&mut self, ctx: &mut StageCtx, k: u32) {
        let Some((_, current)) = self.tasting_wait.remove(&k) else {
            return;
        };
        let rows: Vec<Value> = current
            .iter()
            .map(|&(seat, id)| {
                json!({"seat_id": self.seats[seat].id, "upload_id": id,
                       "val": self.upload(id).val()})
            })
            .collect();
        let slice_digest = digest(&to_csv(&self.slices[(k - 1) as usize]));
        ctx.record(
            "si.tasting",
            json!({"k": k, "slice_digest": slice_digest, "current": rows}),
            Visibility::Public,
        );
        let mut board: Vec<Value> = vec![json!(k)];
        board.extend((0..self.seats.len()).map(|s| json!(self.current_val(s))));
        series(ctx, "val_board", Value::Array(board));
        let leader = self.val_leader();
        let of = self.tastings;
        let text = match leader {
            Some(l) if self.leader != Some(l) => format!(
                "Tasting {k} of {of}: {} takes the lead.",
                self.seats[l].name
            ),
            Some(l) => format!("Tasting {k} of {of}: {} still leads.", self.seats[l].name),
            None => format!("Tasting {k} of {of}: nobody has a passing model yet."),
        };
        let moves = leader.is_some() && self.leader != leader;
        ctx.doc()
            .event(DocEventDraft::new("tasting", text).data(json!({
            "k": k, "of": of, "leader": leader.map(|l| self.seats[l].id.clone()), "moves": moves,
        })));
        self.leader = leader;
    }

    pub fn val_leader(&self) -> Option<usize> {
        (0..self.seats.len())
            .filter(|&s| self.seats[s].live())
            .filter_map(|s| self.current_val(s).map(|v| (s, v)))
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(s, _)| s)
    }

    /// The house seats' checkpoints for boundary `k` (0 is training's start). With
    /// `house_sync` the stage waits for each one due; without, a seat submits its newest ready
    /// checkpoint, if any.
    fn house_boundary(&mut self, ctx: &mut StageCtx, k: u32) {
        if self.sync {
            for seat in 0..self.seats.len() {
                let Some(h) = self.seats[seat].house else {
                    continue;
                };
                if !self.seats[seat].live()
                    || !house::boundaries(h.id, self.rules.tastings).contains(&k)
                {
                    continue;
                }
                while !self.seats[seat].cooked.contains_key(&k) {
                    match self.scorer.cooked_rx.recv() {
                        Ok(cooked) => self.store_cooked(cooked),
                        Err(_) => break,
                    }
                }
            }
        }
        self.submit_ready(ctx, Some(k));
        self.refresh(ctx);
        ctx.publish();
    }

    /// Submits each house seat's newest checkpoint made for a boundary up to `upto` (the last
    /// boundary passed when `None`). Returns whether one was submitted.
    fn submit_ready(&mut self, ctx: &mut StageCtx, upto: Option<u32>) -> bool {
        // With `house_sync` a checkpoint arrives at its boundary's time, whatever the tick.
        let now = match upto {
            Some(k) if self.sync => ctx.clock_ms().min(self.rules.tasting_at(k)),
            _ => ctx.clock_ms(),
        };
        let upto = upto.unwrap_or(self.opened);
        let mut any = false;
        for seat in 0..self.seats.len() {
            if self.seats[seat].house.is_none() || !self.seats[seat].live() {
                continue;
            }
            let ready: Vec<u32> = self.seats[seat]
                .cooked
                .range(..=upto)
                .map(|(k, _)| *k)
                .collect();
            let Some(&newest) = ready.last() else {
                continue;
            };
            let mut taken = None;
            for k in ready {
                let file = self.seats[seat].cooked.remove(&k);
                if k == newest {
                    taken = file;
                }
            }
            if let Some((bytes, width)) = taken {
                let name = format!(
                    "{}-{newest}.onnx",
                    self.seats[seat].house.map_or("house", |h| h.id)
                );
                if self.seats[seat].counted < self.rules.max_uploads {
                    self.accept_upload(
                        ctx,
                        seat,
                        &name,
                        Arc::from(bytes),
                        By::House,
                        false,
                        now,
                        width,
                    );
                    any = true;
                }
            }
        }
        any
    }

    // ---- The buzzer ----------------------------------------------------------------------------

    /// Fixes each seat's current model and loads it for service; a seat with none is dark.
    fn lock(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let mut locks = Vec::new();
        let mut frame = Vec::new();
        for seat in 0..self.seats.len() {
            if !self.seats[seat].live() {
                frame.push(Value::Null);
                continue;
            }
            // Every passing upload received in training, newest first: the lock takes the first
            // that loads.
            let candidates: Vec<u32> = self.seats[seat]
                .uploads
                .iter()
                .rev()
                .copied()
                .filter(|&id| {
                    let u = self.upload(id);
                    u.status == Status::Passed && !u.in_pit
                })
                .collect();
            let mut locked = None;
            for &id in &candidates {
                match self.load_for_service(id) {
                    Ok(policy) => {
                        locked = Some((id, policy));
                        break;
                    }
                    Err(error) => {
                        let s = &self.seats[seat];
                        let next = candidates.iter().find(|&&c| c < id);
                        let text = match next {
                            Some(n) => {
                                format!("{}'s locked model failed to load: running #{n}.", s.name)
                            }
                            None => format!("{}'s locked model failed to load: dark.", s.name),
                        };
                        let seat_id = s.id.clone();
                        ctx.doc().event(
                            DocEventDraft::new("model_fault", text)
                                .seat(&seat_id)
                                .data(json!({
                                    "seat_id": seat_id, "upload_id": id, "status": "load_failed",
                                    "detail": error,
                                })),
                        );
                    }
                }
            }
            let s = &mut self.seats[seat];
            match locked {
                Some((id, policy)) => {
                    s.locked = Some(id);
                    s.current = Some(id);
                    s.running = Some(Running {
                        upload: id,
                        policy,
                        from_step: 1,
                        hasher: Sha256::new(),
                        ok: 0,
                        faults: Faults::default(),
                    });
                    let u = &self.uploads[id as usize];
                    let lock = json!({"seat_id": s.id, "upload_id": id, "digest": u.digest,
                                      "bytes": u.size(), "val": u.val()});
                    frame.push(json!({"seat_id": s.id, "upload_id": id, "digest": u.digest,
                                      "bytes": u.size(), "val": u.val(), "received_ms": u.at_ms}));
                    locks.push(lock);
                }
                None => {
                    s.locked = None;
                    s.current = None;
                    frame.push(json!({"seat_id": s.id, "upload_id": null}));
                }
            }
        }
        ctx.record(
            "si.lock",
            json!({"layout": "si/1", "seats": frame}),
            Visibility::Public,
        );
        let live = self.seats.iter().filter(|s| s.live()).count();
        let dark = live - locks.len();
        let text = match dark {
            0 => format!("Buzzer. {} models locked.", count_word(locks.len())),
            1 => format!(
                "Buzzer. {} models locked; one kitchen is dark.",
                count_word(locks.len())
            ),
            d => format!(
                "Buzzer. {} models locked; {} kitchens are dark.",
                count_word(locks.len()),
                count_word(d).to_lowercase()
            ),
        };
        ctx.doc()
            .event(DocEventDraft::new("buzzer", text).data(json!({"locks": locks})));
    }

    pub(super) fn load_for_service(&self, id: u32) -> Result<Box<dyn Policy>, String> {
        let loader = self
            .loader
            .as_ref()
            .ok_or_else(|| "this server cannot run model files".to_string())?;
        loader.load(
            &self.upload(id).bytes,
            std::time::Duration::from_millis(self.rules.deadline_ms),
        )
    }

    /// The exchange steps with no seats trading, to fill the return history.
    fn warm_up(&mut self, ctx: &mut StageCtx) {
        for i in 0..super::market::WARMUP_STEPS as usize {
            let tick = self.pantry.path[i];
            self.m.step(&tick);
            self.rows.push(self.m.row(0, i as u32 + 1));
            self.read_fills();
        }
        self.check_ledgers(ctx, 0);
    }

    // ---- Cancel --------------------------------------------------------------------------------

    pub(super) fn cancel(&mut self, ctx: &mut StageCtx) -> StageEnd {
        let refunds = self.crowd.void();
        ctx.record(
            "si.crowd",
            json!({"kind": "void", "refunds": refunds}),
            Visibility::Public,
        );
        self.open(ctx);
        StageEnd::stopped()
    }

    /// The commitment opens: `si.open` and the `ingredient_opened` event.
    pub(super) fn open(&mut self, ctx: &mut StageCtx) {
        let Some(opening) = self.opening.take() else {
            return;
        };
        let verified = self.commitment.verify(&opening);
        let kinds: Vec<Value> = self
            .pantry
            .ingredient
            .structures
            .iter()
            .map(|s| s.to_json())
            .collect();
        let twist = self.pantry.ingredient.twist.as_ref().map(|t| t.to_json());
        ctx.record(
            "si.open",
            json!({"commitment": self.commitment.digest, "opening": opening, "verified": verified}),
            Visibility::Public,
        );
        ctx.doc().event(
            DocEventDraft::new("ingredient_opened", self.pantry.ingredient.sentence())
                .data(json!({"kinds": kinds, "twist": twist})),
        );
    }
}

pub(super) fn credits(units: i128) -> f64 {
    (units as f64 / UNITS as f64 * 100.0).round() / 100.0
}

pub(super) fn thousands_int(n: i64) -> String {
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

/// `+1,120`, `−610`.
pub(super) fn signed_credits(x: f64) -> String {
    let n = x.round() as i64;
    if n >= 0 {
        format!("+{}", thousands_int(n))
    } else {
        thousands_int(n)
    }
}

/// `+12.0`, `−3.0`.
pub(super) fn signed1(x: f64) -> String {
    if x >= 0.0 {
        format!("+{x:.1}")
    } else {
        format!("−{:.1}", -x)
    }
}

pub(super) fn count_word(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven", "Twelve",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| w.to_string())
}

/// Appends a point to a series, the show clock first.
pub(super) fn series(ctx: &mut StageCtx, name: &str, rest: Value) {
    let mut point = vec![json!(ctx.clock_ms())];
    match rest {
        Value::Array(items) => point.extend(items),
        other => point.push(other),
    }
    ctx.doc().append(name, Value::Array(point));
}
