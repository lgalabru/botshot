//! One stage of The Squeeze: loading the ladders, the warm-up, seven rings of steps, the cuts
//! and the swaps.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use botshot_exchange::{AccountId, OrderId, Side, Trade};
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::{DocEventDraft, Flow, Policy, PolicyError, StageCtx, StageEnd, Visibility};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::crowd::Crowd;
use super::entry::{self, AutoDrop, Ladder, Rule, RungFile, kib};
use super::market::{self, MarketRules, OBS_LEN, SeatView, SqMarket, UNITS, WARMUP_STEPS};
use super::score::{self, CutIn, Zone};
use super::settings::Rules;
use super::{RINGS, cap};

/// Steps between two points of the `scores` series.
const SCORES_EVERY: u64 = 10;
/// Steps the board's `delta` and a seat's `edge_60` look back over.
const DELTA_STEPS: usize = 60;
/// Exchange steps between two `sq.checks` frames.
const CHECKS_EVERY: u64 = 50;
/// Seat trades kept on the tape.
const TAPE: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Warmup,
    Ring,
    Cut,
    Swap,
    Over,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Ring => "ring",
            Self::Cut => "cut",
            Self::Swap => "swap",
            Self::Over => "over",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    Seat,
    Rule,
    Organizer,
}

impl By {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Seat => "seat",
            Self::Rule => "rule",
            Self::Organizer => "organizer",
        }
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
    pub fn total(&self) -> u32 {
        self.late + self.invalid + self.failed
    }

    pub fn json(&self) -> Value {
        json!({"late": self.late, "invalid": self.invalid, "failed": self.failed})
    }

    fn add(&mut self, error: &PolicyError) {
        match error {
            PolicyError::Late { .. } => self.late += 1,
            PolicyError::Invalid(_) => self.invalid += 1,
            PolicyError::Failed(_) => self.failed += 1,
        }
    }
}

/// One rung of a seat's ladder, loaded at stage start.
pub(super) struct Rung {
    pub file: Option<RungFile>,
    pub policy: Option<Box<dyn Policy>>,
    /// What the qualification measured, or why the rung did not load.
    pub qualify: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Dropped {
    pub at_ms: u64,
    pub at_step: u64,
    pub by: By,
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cause {
    Cut,
    Disqualified,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Out {
    pub ring: usize,
    pub cause: Cause,
    pub at_ms: u64,
    /// The frozen score, in units.
    pub score: i128,
    /// Among the seats cut in the same ring, 0 is the best; for a disqualified seat the order
    /// of disqualification.
    pub order: usize,
    pub reason: Option<String>,
}

/// One finished ring of one seat, in units.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct RingRow {
    pub ring: usize,
    pub rung: Option<usize>,
    pub bytes: u64,
    pub digest: String,
    pub e0: i128,
    pub ed: Option<i128>,
    pub e1: i128,
    pub pre: i128,
    pub post: i128,
    pub mult: i64,
    pub ring_score: i128,
    pub score: i128,
    pub idle_paid: i128,
    pub fees: i128,
    pub faults: Faults,
}

/// The last call, for the seat's own view.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LastCall {
    pub observation: [f32; OBS_LEN],
    pub action: (f64, f64),
    pub status: &'static str,
    pub micros: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Calls {
    pub ok: u32,
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
}

pub(super) struct SeatState {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub entry_digest: String,
    pub house_id: Option<&'static str>,
    pub account: AccountId,
    pub rungs: Vec<Rung>,
    /// The slot that runs in each ring, after the fallback.
    pub runs: [Option<usize>; RINGS],
    pub running: Option<usize>,
    pub auto: AutoDrop,
    pub target: f64,
    pub urgency: f64,
    pub working: Option<OrderId>,
    pub pending: Option<(u64, By)>,
    pub dropped: Option<Dropped>,
    pub e0: i128,
    pub ed: Option<i128>,
    /// Ring scores of finished rings.
    pub banked: i128,
    pub faults_ring: Faults,
    pub faults_total: Faults,
    pub idle_ring: i128,
    pub idle_charged: bool,
    pub fees_base: f64,
    pub out: Option<Out>,
    pub closing: bool,
    pub close_fills: Vec<Value>,
    pub rings: Vec<RingRow>,
    pub hasher: Sha256,
    pub calls: Calls,
    pub timing: (u64, u64, u64),
    pub last: Option<LastCall>,
    /// Score and equity after each recent step, for `delta` and `edge_60`.
    pub history: VecDeque<(i128, i128)>,
    pub drops: Vec<(usize, By, i128)>,
    pub volume: i64,
    pub faulted_ring: bool,
}

impl SeatState {
    pub fn live(&self) -> bool {
        self.out.is_none()
    }

    pub fn running_file(&self) -> Option<&RungFile> {
        self.running.and_then(|slot| self.rungs[slot].file.as_ref())
    }

    pub fn running_bytes(&self) -> u64 {
        self.running_file().map_or(0, RungFile::size)
    }

    pub fn running_digest(&self) -> String {
        self.running_file()
            .map_or_else(String::new, |f| f.digest.clone())
    }
}

pub(super) struct Stage {
    pub rules: Rules,
    pub m: SqMarket,
    pub seats: Vec<SeatState>,
    pub crowd: Crowd,
    pub phase: Phase,
    pub phase_ends: Option<u64>,
    pub now_ms: u64,
    /// 1 to 7 once ring 1 starts.
    pub ring: usize,
    /// Steps run in the current ring.
    pub step: u64,
    pub rotate: usize,
    pub end_ring: bool,
    pub trade_seq: u64,
    pub ring_fills: Vec<Value>,
    pub tape: VecDeque<Value>,
    /// Seat trades read since the document was last written: `refresh` moves them into the
    /// `trades` series, which keeps every one where the tape keeps the last few.
    pub fresh_trades: Vec<Value>,
    pub last_event: Option<Value>,
    pub last_cut: Option<Value>,
    pub swap: Option<Value>,
    pub commitment: Commitment,
    pub opening: Option<Opening>,
    pub ledger_ok: bool,
    pub checks: Value,
    pub cuts_per_ring: Vec<usize>,
    pub disqualified: usize,
    pub bets_closed_sent: bool,
    pub ended: bool,
    pub winner: Option<usize>,
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    stage.start(ctx);
    let mut t = 0u64;
    let step_ms = stage.rules.step_ms;
    for _ in 0..WARMUP_STEPS {
        t += step_ms;
        if stage.wait(ctx, t) == Flow::Stop {
            return stage.cancel(ctx);
        }
        stage.warm_step(ctx);
    }
    for ring in 1..=RINGS {
        if stage.live_count() <= 1 {
            break;
        }
        stage.begin_ring(ctx, ring);
        for _ in 0..stage.rules.steps_per_ring {
            t += step_ms;
            if stage.wait(ctx, t) == Flow::Stop {
                return stage.cancel(ctx);
            }
            stage.ring_step(ctx);
            if stage.end_ring {
                break;
            }
        }
        stage.end_ring_now(ctx);
        t = stage.now_ms + stage.rules.cut_ms;
        stage.set_phase(ctx, Phase::Cut, Some(t));
        if stage.wait(ctx, t) == Flow::Stop {
            return stage.cancel(ctx);
        }
        if ring < RINGS && stage.live_count() > 1 {
            stage.swap(ctx, ring + 1);
            t = stage.now_ms + stage.rules.swap_ms;
            stage.set_phase(ctx, Phase::Swap, Some(t));
            if stage.wait(ctx, t) == Flow::Stop {
                return stage.cancel(ctx);
            }
        }
    }
    stage.finish(ctx)
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let total_steps = WARMUP_STEPS + RINGS as u64 * rules.steps_per_ring;
        let exchange_seed = ctx.rng("exchange").next_u64();
        let market_seed = ctx.rng("market").next_u64();
        let episodes = market::draw(market_seed, total_steps, rules.signal);
        let mut m = SqMarket::new(
            exchange_seed,
            MarketRules {
                taker_fee_bps: rules.taker_fee_bps,
            },
            episodes,
        );
        let schedule = m.schedule_json();
        let (commitment, opening) =
            Commitment::commit(&schedule, ctx.rng("commit").next_u64(), "sq.market");
        let loader = ctx.loader();
        let deadline = Duration::from_millis(rules.deadline_ms);
        let players: Vec<_> = ctx
            .seats()
            .iter()
            .filter(|seat| !seat.eliminated && seat.entry.is_some())
            .cloned()
            .collect();
        let mut seats = Vec::new();
        for seat in players {
            let Some(entry) = seat.entry.as_ref() else {
                continue;
            };
            let Some(Ladder { files, auto, house }) = entry::resolve(entry) else {
                continue;
            };
            let account = m.open_seat(rules.start_equity, rules.max_position);
            let rungs: Vec<Rung> = files
                .into_iter()
                .enumerate()
                .map(|(k, file)| load_rung(loader.as_deref(), file, k + 1, deadline))
                .collect();
            let loaded: [bool; RINGS] = std::array::from_fn(|k| rungs[k].policy.is_some());
            let runs = entry::fallback(loaded);
            seats.push(SeatState {
                id: seat.id.clone(),
                name: seat.name.clone(),
                summary: entry::summary(entry),
                entry_digest: entry.digest(),
                house_id: house.map(|h| h.id),
                account,
                rungs,
                runs,
                running: runs[0],
                auto,
                target: 0.0,
                urgency: 0.5,
                working: None,
                pending: None,
                dropped: None,
                e0: 0,
                ed: None,
                banked: 0,
                faults_ring: Faults::default(),
                faults_total: Faults::default(),
                idle_ring: 0,
                idle_charged: false,
                fees_base: 0.0,
                out: None,
                closing: false,
                close_fills: Vec::new(),
                rings: Vec::new(),
                hasher: Sha256::new(),
                calls: Calls::default(),
                timing: (0, 0, 0),
                last: None,
                history: VecDeque::new(),
                drops: Vec::new(),
                volume: 0,
                faulted_ring: false,
            });
        }
        let crowd = Crowd::new(rules.crowd_start);
        Self {
            m,
            seats,
            crowd,
            phase: Phase::Warmup,
            phase_ends: Some(WARMUP_STEPS * rules.step_ms),
            now_ms: 0,
            ring: 0,
            step: 0,
            rotate: 0,
            end_ring: false,
            trade_seq: 0,
            ring_fills: Vec::new(),
            tape: VecDeque::new(),
            fresh_trades: Vec::new(),
            last_event: None,
            last_cut: None,
            swap: None,
            commitment,
            opening: Some(opening),
            ledger_ok: true,
            checks: Value::Null,
            cuts_per_ring: Vec::new(),
            disqualified: 0,
            bets_closed_sent: false,
            ended: false,
            winner: None,
            rules,
        }
    }

    pub fn live_count(&self) -> usize {
        self.seats.iter().filter(|s| s.live()).count()
    }

    pub fn seat_index(&self, id: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.id == id)
    }

    pub fn equity(&self, seat: usize) -> i128 {
        self.m.equity_units(self.seats[seat].account)
    }

    /// This ring's score so far for a live seat in a ring; 0 outside one.
    pub fn ring_score_now(&self, seat: usize) -> (i128, i128, i128) {
        let s = &self.seats[seat];
        if self.phase != Phase::Ring || !s.live() {
            return (0, 0, 0);
        }
        score::ring_score(s.e0, s.ed, self.equity(seat), self.mult_for(seat))
    }

    fn mult_for(&self, seat: usize) -> i64 {
        if self.seats[seat].ed.is_some() {
            self.rules.drop_mult
        } else {
            10
        }
    }

    pub fn score(&self, seat: usize) -> i128 {
        let s = &self.seats[seat];
        match &s.out {
            Some(out) => out.score,
            None => s.banked + self.ring_score_now(seat).2,
        }
    }

    /// The live seats as the cut would see them now: worst first.
    pub fn worst_first(&self) -> Vec<CutIn> {
        let rows: Vec<CutIn> = (0..self.seats.len())
            .filter(|&i| self.seats[i].live())
            .map(|i| CutIn {
                seat: i,
                score: self.score(i),
                equity: self.equity(i),
                faults: self.seats[i].faults_ring.total(),
                draw: i as u64,
            })
            .collect();
        score::worst_first(&rows)
    }

    /// How many the current ring cuts, from the seats live now.
    pub fn k_now(&self) -> usize {
        if self.ring == 0 {
            return 0;
        }
        score::cuts(self.live_count(), self.ring)
    }

    pub fn line_now(&self) -> Option<i128> {
        score::line(&self.worst_first(), self.k_now())
    }

    /// The cut the document speaks of in this phase, as how many go and how many stay: the first
    /// ring's during the warm-up, this ring's while it runs, the one just made during the cut,
    /// the next ring's during the swap. `k_now` alone would count this ring a second time once
    /// its cut has thinned the seats.
    pub fn cut_shown(&self) -> (usize, usize) {
        let live = self.live_count();
        let count = match self.phase {
            Phase::Warmup => score::cuts(live, 1),
            Phase::Ring => self.k_now(),
            Phase::Cut => self
                .last_cut
                .as_ref()
                .filter(|cut| cut["ring"] == json!(self.ring))
                .and_then(|cut| cut["seat_ids"].as_array().map(Vec::len))
                .unwrap_or(0),
            Phase::Swap if self.ring < RINGS => score::cuts(live, self.ring + 1),
            Phase::Swap | Phase::Over => 0,
        };
        // During the cut the seats cut are already out, so everyone still live has survived.
        let survivors = if self.phase == Phase::Cut {
            live
        } else {
            live.saturating_sub(count)
        };
        (count, survivors)
    }

    /// Every seat best first: live seats by score (the tie order reversed), then cut seats,
    /// later rings first and in the order of their cut, then disqualified seats, later first.
    pub fn ranking(&self) -> Vec<usize> {
        let mut live: Vec<usize> = self.worst_first().iter().rev().map(|c| c.seat).collect();
        if let Some(w) = self.winner
            && let Some(at) = live.iter().position(|&s| s == w)
        {
            live.remove(at);
            live.insert(0, w);
        }
        let mut out: Vec<usize> = (0..self.seats.len())
            .filter(|&i| !self.seats[i].live())
            .collect();
        out.sort_by(|&a, &b| {
            let (oa, ob) = (
                self.seats[a].out.as_ref().unwrap(),
                self.seats[b].out.as_ref().unwrap(),
            );
            let group = |o: &Out| u8::from(o.cause == Cause::Disqualified);
            group(oa).cmp(&group(ob)).then_with(|| match oa.cause {
                Cause::Cut => ob.ring.cmp(&oa.ring).then(oa.order.cmp(&ob.order)),
                Cause::Disqualified => ob.order.cmp(&oa.order),
            })
        });
        live.extend(out);
        live
    }

    pub fn zone(&self, seat: usize, worst: &[CutIn], k: usize, line: Option<i128>) -> Zone {
        let s = &self.seats[seat];
        if self.winner == Some(seat) {
            return Zone::Winner;
        }
        if !s.live() {
            return Zone::Out;
        }
        let index = worst.iter().position(|c| c.seat == seat).unwrap_or(0);
        let margin = line.map(|l| self.score(seat) - l);
        score::zone(index, k, margin, self.rules.line_band_units())
    }

    // ---- Waiting -------------------------------------------------------------------------------

    /// Waits until the show clock reaches `until`, answering actions as they come.
    pub(super) fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Flow {
        loop {
            self.now_ms = ctx.clock_ms();
            self.fund_crowd(ctx);
            if self.now_ms >= until {
                return Flow::Go;
            }
            if ctx.wait_until(until) == Flow::Stop {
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
        self.append_scores(ctx);
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- The start -----------------------------------------------------------------------------

    fn start(&mut self, ctx: &mut StageCtx) {
        let ladders: Vec<Value> = self
            .seats
            .iter()
            .map(|s| {
                let rungs: Vec<Value> = (0..RINGS)
                    .map(|k| {
                        let rung = &s.rungs[k];
                        let resolved = s.runs[k];
                        let file = resolved.and_then(|slot| s.rungs[slot].file.as_ref());
                        json!({
                            "ring": k + 1, "slot": format!("r{}", k + 1),
                            "uploaded": rung.file.as_ref().map(|f| json!({"bytes": f.size(), "digest": f.digest})),
                            "resolved": resolved.map(|slot| format!("r{}", slot + 1)),
                            "bytes": file.map(RungFile::size),
                            "cap": cap(k + 1),
                            "digest": file.map(|f| f.digest.clone()),
                            "qualify": rung.qualify,
                        })
                    })
                    .collect();
                json!({
                    "seat_id": s.id, "entry_digest": s.entry_digest, "house_id": s.house_id,
                    "options": {"auto_drop": s.auto.rule.as_str(), "auto_drop_margin": s.auto.margin,
                                "auto_drop_after": s.auto.after},
                    "rungs": rungs,
                })
            })
            .collect();
        ctx.record(
            "sq.ladders",
            json!({"layout": "trader/1", "seats": ladders}),
            Visibility::Public,
        );
        ctx.record(
            "sq.market_commit",
            json!({"commitment": self.commitment.digest}),
            Visibility::Public,
        );
        // A rung that did not load is announced before the first step.
        for seat in 0..self.seats.len() {
            for k in 0..RINGS {
                let s = &self.seats[seat];
                if s.rungs[k].file.is_some() && s.rungs[k].policy.is_none() {
                    let text = match s.runs[k] {
                        Some(slot) => format!(
                            "{}'s ring {} model failed to load: running ring {}'s.",
                            s.name,
                            k + 1,
                            slot + 1
                        ),
                        None => format!(
                            "{}'s ring {} model failed to load, and no smaller one did: dark.",
                            s.name,
                            k + 1
                        ),
                    };
                    let data = json!({"seat_id": s.id, "rung": k + 1, "status": "load_failed",
                                      "detail": s.rungs[k].qualify});
                    let id = s.id.clone();
                    ctx.doc()
                        .event(DocEventDraft::new("model_fault", text).seat(&id).data(data));
                }
            }
        }
        let n = self.seats.len();
        let caps: Vec<u64> = (1..=RINGS).map(cap).collect();
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!(
                    "{} ladders, {} credits each. Cap {}.",
                    count_word(n),
                    thousands(self.rules.start_equity as i128 * UNITS),
                    kib(cap(1))
                ),
            )
            .data(json!({"seats": n, "start_equity": self.rules.start_equity, "caps": caps})),
        );
        self.append_scores(ctx);
        self.refresh(ctx);
        ctx.publish();
    }

    /// A warm-up step: the market moves and nobody trades.
    fn warm_step(&mut self, ctx: &mut StageCtx) {
        self.m.place_flow();
        self.exchange_step(ctx);
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- A ring --------------------------------------------------------------------------------

    fn begin_ring(&mut self, ctx: &mut StageCtx, ring: usize) {
        self.ring = ring;
        self.step = 0;
        self.end_ring = false;
        self.bets_closed_sent = false;
        // Fills since the last ring's frame (a cut seat's first close, at the cut) stay: they
        // go in this ring's frame, so every fill with a seat's account is on the record.
        for seat in 0..self.seats.len() {
            let e0 = self.equity(seat);
            let fees = self.fees_paid(seat);
            let s = &mut self.seats[seat];
            s.e0 = e0;
            s.ed = None;
            s.dropped = None;
            s.pending = None;
            s.faults_ring = Faults::default();
            s.idle_ring = 0;
            s.fees_base = fees;
            s.hasher = Sha256::new();
            s.calls = Calls::default();
            s.faulted_ring = false;
        }
        if ring == 1 {
            let seats = self.swap_seats(1);
            ctx.record(
                "sq.swap",
                json!({"ring": 1, "cap": cap(1), "seats": seats}),
                Visibility::Public,
            );
            series(ctx, "cap", json!([1, cap(1)]));
        }
        let k = self.k_now();
        let goes = match k {
            0 => "Nobody is cut this ring.".to_string(),
            1 => "One will be cut.".to_string(),
            k => format!("{} will be cut.", count_word(k)),
        };
        ctx.doc().event(
            DocEventDraft::new(
                "ring_started",
                format!("Ring {ring}: cap {}. {goes}", kib(cap(ring))),
            )
            .data(json!({"ring": ring, "cap": cap(ring), "cuts": k})),
        );
        let ends = ctx.clock_ms() + self.rules.steps_per_ring * self.rules.step_ms;
        self.append_pool(ctx);
        self.set_phase(ctx, Phase::Ring, Some(ends));
    }

    /// One step of a ring, in the page's order.
    fn ring_step(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let step = self.step + 1;
        // (1) Drops due now.
        for seat in 0..self.seats.len() {
            if self.seats[seat].live()
                && let Some((at, by)) = self.seats[seat].pending
                && at <= step
            {
                self.apply_drop(ctx, seat, step, by);
            }
        }
        // (2) Every live seat's model, on what it sees after the last step.
        let time_left =
            (self.rules.steps_per_ring - self.step) as f64 / self.rules.steps_per_ring as f64;
        for seat in 0..self.seats.len() {
            if self.seats[seat].live() {
                self.call(ctx, seat, time_left);
            }
        }
        // (3) Working orders, in an order that rotates by one a step.
        let n = self.seats.len();
        for i in 0..n {
            let seat = (i + self.rotate) % n;
            let s = &self.seats[seat];
            if s.live() {
                let (account, target, urgency) = (s.account, s.target, s.urgency);
                let mut working = self.seats[seat].working.take();
                self.m.work(
                    account,
                    &mut working,
                    target,
                    urgency,
                    self.rules.max_position,
                );
                self.seats[seat].working = working;
            } else if s.closing {
                let account = s.account;
                self.m.close_at_touch(account);
            }
        }
        self.rotate = (self.rotate + 1) % n.max(1);
        // (4) and (5): flow's orders, then the exchange.
        self.m.place_flow();
        self.step = step;
        self.exchange_step(ctx);
        // (6) The idle fee.
        let (each, last) = self.rules.idle_units();
        let fee = if step == self.rules.steps_per_ring {
            last
        } else {
            each
        };
        let flat_below = self.rules.flat_below();
        for seat in 0..n {
            if !self.seats[seat].live() {
                continue;
            }
            let account = self.seats[seat].account;
            let idle = (self.m.position(account).abs() as f64) < flat_below;
            self.seats[seat].idle_charged = idle;
            if idle {
                self.m.charge_idle(account, fee);
                self.seats[seat].idle_ring += fee;
            }
        }
        // (7) Scores, the rules, the series and the document.
        for seat in 0..n {
            let (score, equity) = (self.score(seat), self.equity(seat));
            let h = &mut self.seats[seat].history;
            h.push_back((score, equity));
            if h.len() > DELTA_STEPS + 1 {
                h.pop_front();
            }
        }
        self.closing_progress(ctx);
        self.auto_drops(ctx);
        self.bets_window(ctx);
        if step.is_multiple_of(SCORES_EVERY) {
            self.append_scores(ctx);
        }
        self.refresh(ctx);
        ctx.publish();
    }

    /// Steps the exchange, reads the fills and the market's structures, checks conservation.
    fn exchange_step(&mut self, ctx: &mut StageCtx) {
        self.m.step();
        let step = self.m.step_count();
        self.read_fills();
        let mark = self.m.mark();
        let fair = self.m.fair();
        series(ctx, "mark", json!([round2(mark), round2(fair)]));
        let showing: Vec<_> = self.m.showing_at(step).cloned().collect();
        for episode in showing {
            let (data, text) = episode.announce();
            self.last_event = Some(json!({"kind": episode.kind(), "at_ms": ctx.clock_ms(),
                                          "text": text}));
            ctx.doc()
                .event(DocEventDraft::new("market", text).data(data));
        }
        let cash = self.m.cash_sum();
        let net = self.m.positions_net();
        let crowd = self.crowd.check();
        if cash != 0 || net != 0 || crowd["ok"] != true {
            self.ledger_ok = false;
        }
        self.checks = json!({"cash_sum": cash as f64 / UNITS as f64, "positions_net": net,
                             "crowd": crowd});
        if step.is_multiple_of(CHECKS_EVERY) {
            ctx.record(
                "sq.checks",
                json!({"step": step, "cash_sum": cash.to_string(), "positions_net": net,
                       "crowd": crowd, "ok": self.ledger_ok}),
                Visibility::Admin,
            );
        }
    }

    pub fn account_name(&self, account: AccountId) -> String {
        if account == self.m.flow {
            return "flow".into();
        }
        if let Some(s) = self.seats.iter().find(|s| s.account == account) {
            return s.id.clone();
        }
        if Some(account) == self.m.ex.house_account(self.m.market) {
            return "house".into();
        }
        if Some(account) == self.m.ex.noise_account(self.m.market) {
            return "noise".into();
        }
        format!("account {}", account.0)
    }

    /// Takes the trades since the last read: the ring's fill frame, the tape, volumes and a
    /// closing seat's fills.
    pub(super) fn read_fills(&mut self) {
        let trades: Vec<Trade> = self.m.ex.trades_since(self.trade_seq).to_vec();
        for trade in trades {
            self.trade_seq = trade.seq;
            let taker = self.account_name(trade.taker);
            let maker = self.account_name(trade.maker);
            let ours = |name: &str| name == "flow" || self.seat_index(name).is_some();
            if !(ours(&taker) || ours(&maker)) {
                continue;
            }
            let side = match trade.taker_side {
                Side::Buy => "buy",
                Side::Sell => "sell",
            };
            let fill = json!([trade.step, taker, maker, side, trade.price, trade.size]);
            self.ring_fills.push(fill.clone());
            for (name, seat_side) in [
                (&taker, trade.taker_side),
                (&maker, trade.taker_side.opposite()),
            ] {
                let Some(seat) = self.seat_index(name) else {
                    continue;
                };
                self.seats[seat].volume += trade.size.round() as i64;
                if self.seats[seat].closing {
                    self.seats[seat].close_fills.push(fill.clone());
                }
                let side = if seat_side == Side::Buy {
                    "buy"
                } else {
                    "sell"
                };
                self.tape.push_back(json!({
                    "at_ms": self.now_ms, "seat_id": name, "side": side,
                    "price": trade.price, "size": trade.size,
                }));
                self.fresh_trades
                    .push(json!([self.now_ms, name, side, trade.price, trade.size]));
                if self.tape.len() > TAPE {
                    self.tape.pop_front();
                }
            }
        }
    }

    fn call(&mut self, ctx: &mut StageCtx, seat: usize, time_left: f64) {
        let view = SeatView {
            time_left,
            e0: self.seats[seat].e0,
            max_position: self.rules.max_position,
            idle_charged: self.seats[seat].idle_charged,
        };
        let account = self.seats[seat].account;
        let observation = self.m.observe(account, &view);
        let s = &mut self.seats[seat];
        let Some(slot) = s.running else {
            // Dark: no model to call.
            s.target = 0.0;
            s.urgency = 0.5;
            return;
        };
        let Some(policy) = s.rungs[slot].policy.as_mut() else {
            return;
        };
        let started = Instant::now();
        let result = policy.call(&observation);
        let micros = started.elapsed().as_micros() as u64;
        s.timing.0 += 1;
        s.timing.1 = s.timing.1.max(micros);
        s.timing.2 += micros;
        let status = match result {
            Ok(action) if action.len() == 2 && action.iter().all(|v| v.is_finite()) => {
                for v in &action {
                    s.hasher.update(v.to_le_bytes());
                }
                s.target = f64::from(action[0]).clamp(-1.0, 1.0);
                s.urgency = f64::from(action[1]).clamp(0.0, 1.0);
                s.calls.ok += 1;
                "ok"
            }
            Ok(action) => {
                let error = PolicyError::Invalid(format!("{} numbers came back", action.len()));
                self.fault(ctx, seat, slot, &error);
                "invalid"
            }
            Err(error) => {
                let status = error.status();
                self.fault(ctx, seat, slot, &error);
                status
            }
        };
        let s = &mut self.seats[seat];
        s.last = Some(LastCall {
            observation,
            action: (s.target, s.urgency),
            status,
            micros,
        });
    }

    fn fault(&mut self, ctx: &mut StageCtx, seat: usize, slot: usize, error: &PolicyError) {
        let s = &mut self.seats[seat];
        s.faults_ring.add(error);
        s.faults_total.add(error);
        match error {
            PolicyError::Late { .. } => s.calls.late += 1,
            PolicyError::Invalid(_) => s.calls.invalid += 1,
            PolicyError::Failed(_) => s.calls.failed += 1,
        }
        // The first fault of a ring is announced; the rest are counted.
        if !s.faulted_ring {
            s.faulted_ring = true;
            let text = format!(
                "{}'s ring {} model gave no action ({}): its last one stands.",
                s.name,
                slot + 1,
                error.status()
            );
            let data = json!({"seat_id": s.id, "rung": slot + 1, "status": error.status(),
                              "detail": error.to_string()});
            let id = s.id.clone();
            ctx.doc()
                .event(DocEventDraft::new("model_fault", text).seat(&id).data(data));
        }
    }

    // ---- Drops ---------------------------------------------------------------------------------

    /// The slot a drop in the current ring would switch to, unless it is the one running.
    pub fn drop_target(&self, seat: usize) -> Option<usize> {
        let s = &self.seats[seat];
        if self.ring == 0 || self.ring >= RINGS {
            return None;
        }
        let next = s.runs[self.ring];
        (next.is_some() && next != s.running).then_some(next?)
    }

    pub fn drop_open(&self) -> bool {
        self.phase == Phase::Ring && self.ring < RINGS && self.step < self.rules.drop_steps()
    }

    fn apply_drop(&mut self, ctx: &mut StageCtx, seat: usize, step: u64, by: By) {
        let Some(to) = self.drop_target(seat) else {
            self.seats[seat].pending = None;
            return;
        };
        let equity = self.equity(seat);
        let score = self.score(seat);
        let line = self.line_now();
        let ring = self.ring;
        let account = self.seats[seat].account;
        let s = &mut self.seats[seat];
        let from = s.running.unwrap_or(to);
        if let Some(id) = s.working.take() {
            let _ = self.m.ex.cancel(account, id);
        }
        s.pending = None;
        s.ed = Some(equity);
        s.running = Some(to);
        if let Some(policy) = s.rungs[to].policy.as_mut() {
            policy.reset();
        }
        s.dropped = Some(Dropped {
            at_ms: self.now_ms,
            at_step: step,
            by,
            from,
            to,
        });
        s.drops.push((ring, by, 0));
        let from_bytes = s.rungs[from].file.as_ref().map_or(0, RungFile::size);
        let bytes = s.running_bytes();
        let digest = s.running_digest();
        let margin = line.map(|l| score - l);
        let mult = self.rules.mult();
        let text = format!(
            "{} drops to {}: ×{} from here.",
            s.name,
            kib(bytes),
            trim(mult)
        );
        let id = s.id.clone();
        ctx.record(
            "sq.drop",
            json!({"seat_id": id, "ring": ring, "step": step, "by": by.as_str(),
                   "from_rung": from + 1, "to_rung": to + 1, "digest": digest,
                   "equity_at_drop": equity.to_string(), "score": score.to_string()}),
            Visibility::Public,
        );
        ctx.doc()
            .event(DocEventDraft::new("dropped", text).seat(&id).data(json!({
                "seat_id": id, "ring": ring, "from_rung": from + 1, "to_rung": to + 1,
                "from_bytes": from_bytes, "bytes": bytes,
                "at_step": step, "by": by.as_str(), "score": credits(score),
                "margin": margin.map(credits),
            })));
    }

    /// Asks for a drop at `at_step` (the next step when `None`). The caller has checked who.
    pub fn request_drop(
        &mut self,
        seat: usize,
        at_step: Option<u64>,
        by: By,
    ) -> Result<Value, (&'static str, String)> {
        let s = &self.seats[seat];
        if !s.live() {
            return Err(("seat_out", format!("{} is out", s.name)));
        }
        if !self.drop_open() {
            let why = if self.phase != Phase::Ring {
                "No ring is being played".to_string()
            } else if self.ring >= RINGS {
                "Nobody drops in ring 7: there is no smaller rung".to_string()
            } else {
                format!(
                    "Drops close after {} of the ring's {} steps",
                    self.rules.drop_steps(),
                    self.rules.steps_per_ring
                )
            };
            return Err(("drop_closed", why));
        }
        if s.dropped.is_some() || s.pending.is_some() {
            return Err((
                "already_dropped",
                format!("{} has already dropped in ring {}", s.name, self.ring),
            ));
        }
        let Some(to) = self.drop_target(seat) else {
            return Err((
                "no_smaller_rung",
                format!(
                    "Ring {}'s rung for {} is the file already running",
                    self.ring + 1,
                    s.name
                ),
            ));
        };
        let next = self.step + 1;
        let at = at_step.unwrap_or(next);
        if at < next || at > self.rules.drop_steps() {
            return Err((
                "bad_step",
                format!(
                    "at_step must be a step of this ring from {next} to {}, inside the drop window",
                    self.rules.drop_steps()
                ),
            ));
        }
        let from = s.running.unwrap_or(to);
        self.seats[seat].pending = Some((at, by));
        Ok(
            json!({"ring": self.ring, "from_rung": from + 1, "to_rung": to + 1, "at_step": at,
                  "mult": self.rules.mult()}),
        )
    }

    fn auto_drops(&mut self, _ctx: &mut StageCtx) {
        if !self.drop_open() {
            return;
        }
        let line = self.line_now();
        let after = |share: f64, steps: u64| ((share * steps as f64) - 1e-9).ceil().max(0.0) as u64;
        for seat in 0..self.seats.len() {
            let s = &self.seats[seat];
            if !s.live() || s.dropped.is_some() || s.pending.is_some() {
                continue;
            }
            if s.auto.rule == Rule::Never
                || self.step < after(s.auto.after, self.rules.steps_per_ring)
                || self.drop_target(seat).is_none()
            {
                continue;
            }
            let fire = match s.auto.rule {
                Rule::Always => true,
                Rule::WhenSafe => match line {
                    None => true,
                    Some(line) => self.score(seat) - line >= i128::from(s.auto.margin) * UNITS,
                },
                Rule::Never => false,
            };
            if fire {
                self.seats[seat].pending = Some((self.step + 1, By::Rule));
            }
        }
    }

    // ---- The crowd's window --------------------------------------------------------------------

    pub fn bets_open(&self) -> bool {
        self.phase == Phase::Ring && self.step < self.rules.bet_steps()
    }

    fn bets_window(&mut self, ctx: &mut StageCtx) {
        if self.phase != Phase::Ring || self.bets_closed_sent || self.bets_open() {
            return;
        }
        self.bets_closed_sent = true;
        if self.k_now() == 0 {
            return;
        }
        let pool = self.crowd.pool();
        let stakes = self.crowd.stakes();
        ctx.doc().event(
            DocEventDraft::new(
                "bets_closed",
                format!(
                    "Bets closed: {} on who goes in ring {}.",
                    thousands_int(pool),
                    self.ring
                ),
            )
            .data(json!({"ring": self.ring, "pool": pool, "stakes": stakes})),
        );
    }

    pub(super) fn append_pool(&mut self, ctx: &mut StageCtx) {
        let pool = self.crowd.pool();
        series(ctx, "pool", json!([self.ring, pool]));
    }

    // ---- Closing cut seats ---------------------------------------------------------------------

    /// A seat that was cut is closed at the touch until flat; then `sq.close` says so.
    pub(super) fn closing_progress(&mut self, ctx: &mut StageCtx) {
        let step = self.m.step_count();
        for seat in 0..self.seats.len() {
            let s = &self.seats[seat];
            if !s.closing || self.m.position(s.account) != 0 {
                continue;
            }
            let s = &mut self.seats[seat];
            s.closing = false;
            let fills = std::mem::take(&mut s.close_fills);
            ctx.record(
                "sq.close",
                json!({"seat_id": s.id, "ring": s.out.as_ref().map(|o| o.ring),
                       "fills": fills, "flat_step": step}),
                Visibility::Public,
            );
        }
    }

    /// Takes a seat out of play: its order cancelled, its position closing at the touch.
    pub(super) fn take_out(&mut self, seat: usize, out: Out) {
        let account = self.seats[seat].account;
        let _ = self.m.ex.cancel_market(account, self.m.market);
        self.seats[seat].working = None;
        self.seats[seat].pending = None;
        self.seats[seat].out = Some(out);
        self.seats[seat].closing = true;
        self.seats[seat].close_fills.clear();
        self.m.close_at_touch(account);
        self.read_fills();
    }

    // ---- The end of a ring: scores, the cut, the pool ------------------------------------------

    fn end_ring_now(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let ring = self.ring;
        for seat in 0..self.seats.len() {
            if !self.seats[seat].live() {
                continue;
            }
            let e1 = self.equity(seat);
            let mult = self.mult_for(seat);
            let fees = self.fees_paid(seat);
            let s = &mut self.seats[seat];
            let (pre, post, ring_score) = score::ring_score(s.e0, s.ed, e1, mult);
            s.banked += ring_score;
            if let Some(d) = s.dropped.as_ref()
                && let Some(entry) = s.drops.iter_mut().rev().find(|(r, _, _)| *r == ring)
            {
                entry.2 = post;
                let _ = d;
            }
            let digest = s.running_digest();
            let row = RingRow {
                ring,
                rung: s.running.map(|slot| slot + 1),
                bytes: s.running_bytes(),
                digest,
                e0: s.e0,
                ed: s.ed,
                e1,
                pre,
                post,
                mult,
                ring_score,
                score: s.banked,
                idle_paid: s.idle_ring,
                fees: ((fees - s.fees_base) * UNITS as f64).round() as i128,
                faults: s.faults_ring,
            };
            ctx.record(
                "sq.ring",
                json!({"ring": ring, "seat_id": s.id, "E0": row.e0.to_string(),
                       "Ed": row.ed.map(|e| e.to_string()), "E1": e1.to_string(),
                       "pre": pre.to_string(), "post": post.to_string(), "mult": mult,
                       "ring_score": ring_score.to_string(), "score": s.banked.to_string(),
                       "idle_paid": row.idle_paid.to_string(), "fees": row.fees.to_string(),
                       "faults": row.faults.json()}),
                Visibility::Public,
            );
            let calls = s.calls;
            let hash: String = std::mem::take(&mut s.hasher)
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            ctx.record(
                "sq.actions",
                json!({"ring": ring, "seat_id": s.id, "sha256": hash,
                       "calls": {"ok": calls.ok, "late": calls.late, "invalid": calls.invalid,
                                 "failed": calls.failed}}),
                Visibility::Public,
            );
            s.rings.push(row);
        }
        let fills = std::mem::take(&mut self.ring_fills);
        ctx.record(
            "sq.fills",
            json!({"ring": ring, "fills": fills}),
            Visibility::Public,
        );
        self.cut(ctx, ring);
    }

    fn cut(&mut self, ctx: &mut StageCtx, ring: usize) {
        let live: Vec<usize> = (0..self.seats.len())
            .filter(|&i| self.seats[i].live())
            .collect();
        let s_live = live.len();
        let k = score::cuts(s_live, ring);
        let mut draw = ctx.rng(&format!("cut/{ring}"));
        let draws: Vec<u64> = (0..self.seats.len()).map(|_| draw.next_u64()).collect();
        let rows: Vec<CutIn> = live
            .iter()
            .map(|&i| CutIn {
                seat: i,
                score: self.seats[i].banked,
                equity: self.equity(i),
                faults: self.seats[i].faults_ring.total(),
                draw: draws[i],
            })
            .collect();
        let worst = score::worst_first(&rows);
        let line = score::line(&worst, k);
        let cut: Vec<usize> = worst.iter().take(k).map(|c| c.seat).collect();
        let tiebreak = (k > 0 && k < worst.len())
            .then(|| score::broke(&worst[k - 1], &worst[k]))
            .filter(|b| *b != score::Broke::Score);
        let tiebreak_name = tiebreak.map(|b| match b {
            score::Broke::Equity => "equity",
            score::Broke::Faults => "faults",
            score::Broke::Draw => "draw",
            score::Broke::Score => "score",
        });
        if let (Some(rule), Some(_)) = (tiebreak, tiebreak_name) {
            let tied = credits(worst[k - 1].score);
            let goes = &self.seats[worst[k - 1].seat].name;
            let how = match rule {
                score::Broke::Equity => "lower equity goes".to_string(),
                score::Broke::Faults => "more faults this ring goes".to_string(),
                _ => "the draw sends".to_string(),
            };
            let text = if rule == score::Broke::Draw {
                format!("Tie at {}: {how} {goes}.", signed_credits(tied))
            } else {
                format!("Tie at {}: {how}.", signed_credits(tied))
            };
            let id = self.seats[worst[k - 1].seat].id.clone();
            ctx.doc().event(
                DocEventDraft::new("ruling", text.clone())
                    .seat(&id)
                    .data(json!({"seat_id": id, "text": text})),
            );
        }
        // Cut seats, best of them first, take the ranks just below the survivors.
        let survivors = s_live - k;
        let mut scores = serde_json::Map::new();
        for c in &worst {
            scores.insert(self.seats[c.seat].id.clone(), json!(credits(c.score)));
        }
        let cut_ids: Vec<String> = cut.iter().map(|&i| self.seats[i].id.clone()).collect();
        for (order, &seat) in cut.iter().rev().enumerate() {
            let rank = survivors + order + 1;
            let frozen = self.seats[seat].banked;
            self.take_out(
                seat,
                Out {
                    ring,
                    cause: Cause::Cut,
                    at_ms: self.now_ms,
                    score: frozen,
                    order,
                    reason: None,
                },
            );
            let s = &self.seats[seat];
            let text = format!("{} is cut in ring {ring}, {}.", s.name, ordinal(rank));
            let id = s.id.clone();
            ctx.doc().event(
                DocEventDraft::new("eliminated", text)
                    .seat(&id)
                    .data(json!({
                        "seat_id": id, "ring": ring, "score": credits(frozen), "rank": rank,
                        "cause": "cut",
                    })),
            );
        }
        // An IOC at the touch usually flattens a cut seat at once; say so before the next step.
        self.closing_progress(ctx);
        self.cuts_per_ring.push(k);
        let ranked: Vec<Value> = worst
            .iter()
            .rev()
            .map(|c| {
                json!([
                    self.seats[c.seat].id,
                    c.score.to_string(),
                    c.equity.to_string(),
                    c.faults
                ])
            })
            .collect();
        ctx.record(
            "sq.cut",
            json!({"ring": ring, "survivors": survivors, "k": k,
                   "line": line.map(|l| l.to_string()), "ranked": ranked, "cut": cut_ids,
                   "tiebreak": tiebreak_name}),
            Visibility::Public,
        );
        let text = match k {
            0 => format!("Ring {ring} ends: nobody is cut."),
            _ => format!(
                "Ring {ring} ends: {} cut. Line at {}.",
                count_word(k),
                signed_credits(credits(line.unwrap_or(0)))
            ),
        };
        ctx.doc().event(DocEventDraft::new("cut", text).data(json!({
            "ring": ring, "seat_ids": cut_ids, "line": line.map(credits), "scores": scores,
            "tiebreak": tiebreak_name,
        })));
        self.last_cut = Some(
            json!({"ring": ring, "seat_ids": cut_ids, "line": line.map(credits),
                                     "scores": scores}),
        );
        if k > 0 || ring == RINGS {
            self.settle_pool(ctx, ring, &cut_ids);
        }
        if ring == RINGS || self.live_count() == 1 {
            self.winner = (0..self.seats.len()).find(|&i| self.seats[i].live());
        }
    }

    fn settle_pool(&mut self, ctx: &mut StageCtx, ring: usize, cut_ids: &[String]) {
        let pool = self.crowd.pool();
        let payout = self.crowd.settle(ring, cut_ids, ring == RINGS);
        ctx.record(
            "sq.crowd",
            json!({"kind": "cut", "ring": ring, "pool": payout.pool, "paid": payout.paid,
                   "remainder": payout.remainder, "winners": payout.winners,
                   "carried": payout.carried}),
            Visibility::Public,
        );
        if pool > 0 {
            let paid: i64 = payout.paid.values().sum();
            let names: Vec<String> = cut_ids
                .iter()
                .filter_map(|id| self.seat_index(id).map(|i| self.seats[i].name.clone()))
                .collect();
            let text = if payout.winners > 0 {
                format!(
                    "{} paid to {} who called {}.",
                    thousands_int(paid),
                    payout.paid.len(),
                    names.join(" and ")
                )
            } else if payout.carried > 0 {
                format!(
                    "Nobody called it: {} carries to ring {}.",
                    thousands_int(payout.carried),
                    ring + 1
                )
            } else {
                format!(
                    "Nobody called it: {} goes to the house.",
                    thousands_int(pool)
                )
            };
            ctx.doc()
                .event(DocEventDraft::new("bets_paid", text).data(json!({
                    "ring": ring, "pool": pool, "winners": payout.winners, "paid": payout.paid,
                })));
        }
        for (spectator, _) in payout.paid.clone() {
            self.refresh_spectator(ctx, &spectator, "");
        }
        self.append_pool(ctx);
    }

    // ---- The swap ------------------------------------------------------------------------------

    fn swap_seats(&self, ring: usize) -> Vec<Value> {
        (0..self.seats.len())
            .filter(|&i| self.seats[i].live())
            .map(|i| {
                let s = &self.seats[i];
                let fallback = s.running.is_some_and(|slot| slot != ring - 1);
                json!({"seat_id": s.id, "rung": s.running.map(|slot| slot + 1),
                       "digest": s.running_digest(), "bytes": s.running_bytes(),
                       "fallback": fallback})
            })
            .collect()
    }

    fn swap(&mut self, ctx: &mut StageCtx, next_ring: usize) {
        self.now_ms = ctx.clock_ms();
        let from_bytes = cap(next_ring - 1);
        let to_bytes = cap(next_ring);
        let mut rows = Vec::new();
        for seat in 0..self.seats.len() {
            if !self.seats[seat].live() {
                continue;
            }
            let account = self.seats[seat].account;
            let s = &mut self.seats[seat];
            if let Some(id) = s.working.take() {
                let _ = self.m.ex.cancel(account, id);
            }
            let from = s.running;
            if s.dropped.is_none() {
                s.running = s.runs[next_ring - 1];
                if let Some(slot) = s.running
                    && let Some(policy) = s.rungs[slot].policy.as_mut()
                {
                    policy.reset();
                }
            }
            let fallback = s.running.is_some_and(|slot| slot != next_ring - 1);
            let bytes = s.running_bytes();
            let digest = s.running_digest();
            let text = match s.running {
                Some(_) => format!("{} now runs {}.", s.name, kib(bytes)),
                None => format!("{} has no model for ring {next_ring}: dark.", s.name),
            };
            let id = s.id.clone();
            ctx.doc().event(
                DocEventDraft::new("rung_swapped", text)
                    .seat(&id)
                    .data(json!({
                        "ring": next_ring, "seat_id": id, "from_rung": from.map(|f| f + 1),
                        "to_rung": s.running.map(|t| t + 1), "bytes": bytes, "digest": digest,
                        "fallback": fallback,
                    })),
            );
            rows.push(json!({"seat_id": id, "from_rung": from.map(|f| f + 1),
                             "to_rung": s.running.map(|t| t + 1), "bytes": bytes}));
        }
        let seats = self.swap_seats(next_ring);
        ctx.record(
            "sq.swap",
            json!({"ring": next_ring, "cap": to_bytes, "seats": seats}),
            Visibility::Public,
        );
        series(ctx, "cap", json!([next_ring, to_bytes]));
        self.swap = Some(
            json!({"ring": next_ring, "from_bytes": from_bytes, "to_bytes": to_bytes,
                                "seats": rows}),
        );
    }

    // ---- Cancel and finish ---------------------------------------------------------------------

    fn cancel(&mut self, ctx: &mut StageCtx) -> StageEnd {
        let (refunds, kept) = self.crowd.void();
        ctx.record(
            "sq.crowd",
            json!({"kind": "void", "refunds": refunds, "kept": kept}),
            Visibility::Public,
        );
        StageEnd::stopped()
    }

    fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        self.now_ms = ctx.clock_ms();
        self.ended = true;
        if self.winner.is_none() {
            self.winner = (0..self.seats.len()).find(|&i| self.seats[i].live());
        }
        // Whatever is left in the pool (a carry nobody won) goes to the crowd house.
        if self.crowd.pool() > 0 {
            let (refunds, kept) = self.crowd.void();
            ctx.record(
                "sq.crowd",
                json!({"kind": "close", "refunds": refunds, "kept": kept}),
                Visibility::Public,
            );
        }
        // A seat cut in the last ring whose close did not fill has no later step to retry in.
        for s in self.seats.iter_mut().filter(|s| s.closing) {
            s.closing = false;
            let fills = std::mem::take(&mut s.close_fills);
            ctx.record(
                "sq.close",
                json!({"seat_id": s.id, "ring": s.out.as_ref().map(|o| o.ring),
                       "fills": fills, "flat_step": null}),
                Visibility::Public,
            );
        }
        if let Some(opening) = self.opening.take() {
            let verified = self.commitment.verify(&opening);
            ctx.record(
                "sq.market_open",
                json!({"commitment": self.commitment.digest, "opening": opening,
                       "verified": verified}),
                Visibility::Public,
            );
        }
        let ranking = self.ranking();
        let text = match self.winner {
            Some(w) => {
                let s = &self.seats[w];
                format!("{} wins on a {} model.", s.name, kib(s.running_bytes()))
            }
            None => "Nobody is left standing.".into(),
        };
        let data = match self.winner {
            Some(w) => {
                json!({"winner": self.seats[w].id, "score": credits(self.score(w)),
                       "rung_bytes": self.seats[w].running_bytes()})
            }
            None => json!({"winner": null, "score": null, "rung_bytes": null}),
        };
        ctx.doc()
            .event(DocEventDraft::new("stage_ended", text).data(data));
        self.phase = Phase::Over;
        self.phase_ends = None;
        self.append_scores(ctx);
        self.append_pool(ctx);
        self.refresh(ctx);
        ctx.publish();
        super::results::end(self, &ranking)
    }

    pub fn fees_paid(&self, seat: usize) -> f64 {
        self.m
            .ex
            .account(self.seats[seat].account)
            .map(|view| view.positions.iter().map(|p| p.fees_paid).sum())
            .unwrap_or(0.0)
    }

    pub(super) fn append_scores(&mut self, ctx: &mut StageCtx) {
        let mut point = vec![json!(ctx.clock_ms()), json!(self.ring)];
        for seat in 0..self.seats.len() {
            point.push(if self.seats[seat].live() {
                json!(credits(self.score(seat)))
            } else {
                Value::Null
            });
        }
        ctx.doc().append("scores", Value::Array(point));
    }
}

/// Loads one rung through the kit's loader: the file must qualify against the deadline, then
/// load. A file that does not is left out and the fallback covers its ring.
fn load_rung(
    loader: Option<&dyn botshot_kit::Loader>,
    file: Option<RungFile>,
    ring: usize,
    deadline: Duration,
) -> Rung {
    let Some(file) = file else {
        return Rung {
            file: None,
            policy: None,
            qualify: "empty".into(),
        };
    };
    let Some(loader) = loader else {
        return Rung {
            file: Some(file),
            policy: None,
            qualify: "this server cannot run model files".into(),
        };
    };
    if file.size() > cap(ring) {
        return Rung {
            qualify: format!("over_cap: {} bytes; the cap is {}", file.size(), cap(ring)),
            file: Some(file),
            policy: None,
        };
    }
    let qualify = match loader.qualify(&file.bytes, deadline) {
        Ok(measured) => measured,
        Err(error) => {
            return Rung {
                file: Some(file),
                policy: None,
                qualify: error,
            };
        }
    };
    match loader.load(&file.bytes, deadline) {
        Ok(policy) => Rung {
            file: Some(file),
            policy: Some(policy),
            qualify,
        },
        Err(error) => Rung {
            file: Some(file),
            policy: None,
            qualify: error,
        },
    }
}

/// Units as credits, to the cent.
pub(super) fn credits(units: i128) -> f64 {
    (units as f64 / (UNITS as f64 / 100.0)).round() / 100.0
}

pub(super) fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn trim(x: f64) -> String {
    let text = format!("{x:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Whole credits with thousands separators: `10,000`.
pub(super) fn thousands(units: i128) -> String {
    thousands_int((units as f64 / UNITS as f64).round() as i64)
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

/// `+1,840` or `−210`.
pub(super) fn signed_credits(x: f64) -> String {
    let n = x.round() as i64;
    if n >= 0 {
        format!("+{}", thousands_int(n))
    } else {
        thousands_int(n)
    }
}

pub(super) fn count_word(n: usize) -> String {
    const WORDS: [&str; 17] = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven", "Twelve", "Thirteen", "Fourteen", "Fifteen", "Sixteen",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| w.to_string())
}

pub(super) fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// Appends a point to a series, stamped with the show clock.
pub(super) fn series(ctx: &mut StageCtx, name: &str, rest: Value) {
    let mut point = vec![json!(ctx.clock_ms())];
    if let Value::Array(values) = rest {
        point.extend(values);
    }
    ctx.doc().append(name, Value::Array(point));
}
