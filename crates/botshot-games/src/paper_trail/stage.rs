//! The stage: the clock and its phases, the markets, the simulated traders, the ticks at which
//! every reader reads, the pool and the bust, and the reveal (`docs/games/paper-trail.md`,
//! sections 2, 5 and 6).
//!
//! Each step, in this order: newcomers to the crowd get accounts; phases that ended give way;
//! during the warm-up and trading the exchange steps, insiders whose time has come choose, the
//! simulated traders order, and on a tick every reader reads the new tape, then (trading only)
//! each seat is sampled, the pool computed and the line checked. Actions are handled as they
//! arrive, between steps.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Instant;

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, FairRegime, Fees, MakerConfig, MarketConfig,
    MarketId, MarketKind, NoiseConfig, Order, Reject, Side,
};
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::{
    DocEventDraft, Flow, READER_FILE_LEN, Reader, Rng, StageCtx, StageEnd, Visibility,
};
use serde_json::{Value, json};

use super::backfill::{self, Character};
use super::entry::{self, kib};
use super::lottery::{self, Candidate, Record, Style};
use super::score::{self, Hold, Line};
use super::settings::Rules;
use super::tape::{self, Frame, Moves, Row, RowKind, Tick};
use super::{CELLS, COMPANIES, COMPANY_LIST, OUTCOME_LIST, OUTCOMES, jump_pct};

/// A spectator counts as trading if it acted this recently.
pub(crate) const ACTIVE_MS: u64 = 120_000;
/// How far through the touch a spectator's order goes.
pub(crate) const CROWD_REACH: f64 = 0.01;
/// Rows of the tape the live document shows.
pub(crate) const TAPE_SHOWN: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PhaseKind {
    Warmup,
    Trading,
    Reveal,
    Break,
    Over,
}

impl PhaseKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Trading => "trading",
            Self::Reveal => "reveal",
            Self::Break => "break",
            Self::Over => "over",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Phase {
    pub kind: PhaseKind,
    pub round: u32,
    pub start_ms: u64,
    /// When it ends; brought forward by `end_round`.
    pub end_ms: u64,
    /// Its scheduled length, which readers are told.
    pub length_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Who {
    Person { spectator_id: String },
    Backfill { character: Character },
}

/// Anyone with an account the game opened: a spectator or a simulated trader.
#[derive(Debug, Clone)]
pub(crate) struct Trader {
    pub code: u32,
    pub account: AccountId,
    pub who: Who,
    pub name: String,
    pub origin: String,
    /// Cash when the current round began.
    pub round_start_cash: f64,
    /// Fills as taker in the current phase, and in the phase before it.
    pub taker_fills: usize,
    pub last_taker_fills: usize,
    pub opted_out: bool,
    pub insider_rounds: Vec<u32>,
    /// Rounds it sent an order in.
    pub rounds_traded: BTreeSet<u32>,
    /// An order of its own filled this round: in line for the pot.
    pub traded_this_round: bool,
    pub last_action_ms: Option<u64>,
    /// When each recent tap was taken.
    pub taps: VecDeque<u64>,
    /// An organizer's `forfeit` this round.
    pub forfeited: bool,
    /// Simulated: active this round.
    pub active: bool,
    pub busted_rounds: Vec<u32>,
}

impl Trader {
    pub fn person(&self) -> bool {
        matches!(self.who, Who::Person { .. })
    }

    pub fn spectator_id(&self) -> Option<&str> {
        match &self.who {
            Who::Person { spectator_id } => Some(spectator_id),
            Who::Backfill { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum By {
    Person,
    Auto,
    Backfill,
}

impl By {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Auto => "auto",
            Self::Backfill => "backfill",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Choice {
    pub company: usize,
    pub event: usize,
    pub by: By,
    pub at_ms: u64,
    pub commitment: Commitment,
    pub opening: Opening,
}

#[derive(Debug, Clone)]
pub(crate) struct Bust {
    pub at_ms: u64,
    pub ticks: Vec<(u64, f64)>,
}

/// One drawn insider.
#[derive(Debug, Clone)]
pub(crate) struct Slot {
    pub slot: usize,
    pub trader: usize,
    pub person: bool,
    pub shortlist: [usize; 2],
    pub style: Option<Style>,
    pub choice: Option<Choice>,
    /// A simulated insider chooses at this show time.
    pub choose_at_ms: Option<u64>,
    /// A simulated insider still building its position.
    pub working: bool,
    pub bust: Option<Bust>,
    pub profit: f64,
    pub forfeit: f64,
}

/// A company whose story broke at a bust.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Story {
    pub event: usize,
    pub at_ms: u64,
    /// The exchange step the jump is applied at.
    pub jump_step: u64,
}

/// What was revealed at a round's end.
#[derive(Debug, Clone)]
pub(crate) struct Revealed {
    pub outcomes: [usize; COMPANIES],
    pub fair_end: [f64; COMPANIES],
    pub closes: [f64; COMPANIES],
    pub pot_each: f64,
    pub pot_to: usize,
}

/// The phase now running: the warm-up (round 0) or a round.
pub(crate) struct RoundState {
    pub round: u32,
    pub markets: [MarketId; COMPANIES],
    pub opens: [f64; COMPANIES],
    pub caps: [i64; COMPANIES],
    pub k: usize,
    pub prior: [f64; OUTCOMES],
    pub seed: u64,
    pub eligible: Vec<Candidate>,
    pub real_eligible: usize,
    pub slots: Vec<Slot>,
    pub commitment: Option<Commitment>,
    pub opening: Option<Opening>,
    pub holds: Vec<Hold>,
    pub stories: [Option<Story>; COMPANIES],
    /// Show time of each sample.
    pub sample_ms: Vec<u64>,
    pub revealed: Option<Revealed>,
    pub bf: Rng,
    /// Per trail trader: its decoy company, side and target share of its cap.
    pub decoys: BTreeMap<usize, (usize, i8, f64)>,
    pub backfill_active: usize,
    pub false_alarms: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Faults {
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct LastCall {
    pub tick: u64,
    pub chunks: usize,
    pub rows: usize,
    pub dropped: usize,
    pub status: &'static str,
    pub micros: u64,
}

pub(crate) struct Seat {
    pub id: String,
    pub name: String,
    pub entry: String,
    pub digest: String,
    pub bytes: usize,
    pub house: Option<&'static str>,
    pub reader: Option<Box<dyn Reader>>,
    pub file: [f32; READER_FILE_LEN],
    pub q: [f64; CELLS],
    /// `ok`, `late`, `invalid`, `failed`, `dark` or `out`.
    pub status: &'static str,
    pub faults: Faults,
    pub calls: u64,
    pub max_micros: u64,
    pub total_micros: u64,
    pub last: LastCall,
    pub dark: bool,
    pub out: bool,
    pub score: f64,
    pub round_scores: Vec<f64>,
    /// The current round's samples of `q'`.
    pub samples: Vec<[f64; CELLS]>,
    /// Per company whose story broke: this seat's `q'` at the bust.
    pub frozen: [Option<[f64; OUTCOMES]>; COMPANIES],
    pub busts_joined: u32,
    /// Per round, per insider slot: seconds this seat's lead over the median (audit).
    pub leads: Vec<Lead>,
    /// Per round: times its own `q'` crossed the line on a cell that was not true.
    pub false_alarms: u32,
    /// Event cells where its `q'` is over the line now (for counting false alarms).
    pub over: BTreeSet<usize>,
}

impl Seat {
    pub fn pooled(&self) -> bool {
        !self.dark && !self.out
    }
}

/// When a seat's `q'` on an insider's true cell first reached 0.5, against the median seat.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lead {
    pub round: u32,
    pub slot: usize,
    pub at_ms: Option<u64>,
    pub lead_s: Option<f64>,
}

/// One finished round, kept for results and the audit.
#[derive(Debug, Clone)]
pub(crate) struct RoundLog {
    pub round: u32,
    pub start_ms: u64,
    pub k: usize,
    pub commit_value: Value,
    pub slots: Vec<SlotLog>,
    pub outcomes: [usize; COMPANIES],
    pub pot_forfeited: f64,
    pub pot_paid: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct SlotLog {
    pub slot: usize,
    pub code: u32,
    pub person: bool,
    pub style: Option<Style>,
    pub by: By,
    pub busted: bool,
    pub company: usize,
    pub event: usize,
    /// Show time of the choice, for the audit's lead.
    pub chosen_ms: u64,
}

pub(crate) struct Stage {
    pub rules: Rules,
    pub ex: Exchange,
    pub pot: AccountId,
    pub traders: Vec<Trader>,
    pub by_code: BTreeMap<u32, usize>,
    pub by_spectator: BTreeMap<String, usize>,
    codes: Rng,
    used_codes: BTreeSet<u32>,
    salts: Rng,
    pub seats: Vec<Seat>,
    pub phase: Phase,
    pub round: RoundState,
    pub logs: Vec<RoundLog>,
    /// Every row of the stage, oldest first.
    pub tape: Vec<Row>,
    /// Rows already read at a tick.
    read_upto: usize,
    pub moves: Moves,
    pub ticks: u64,
    previous_tick_ms: Option<u64>,
    /// `(show time, marks)`, the last 30 s, for momentum.
    marks: VecDeque<(u64, [f64; COMPANIES])>,
    /// The last closes: the next round's opens.
    pub closes: [f64; COMPANIES],
    pub pooled: [f64; CELLS],
    rotation: usize,
    pub now: u64,
    pub ledger_ok: bool,
    pub pot_forfeited: f64,
    pub pot_paid: f64,
    pub dirty: bool,
    /// Spectators who opted out at some point, by code.
    pub opts: Vec<(u32, bool, u64)>,
    pub tiebreak: Rng,
    /// Organizer rulings made.
    pub rulings: u32,
    /// The final ranking, once the stage has ended.
    pub final_order: Vec<usize>,
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    stage.start(ctx);
    let step = stage.rules.step_ms;
    let mut t = 0u64;
    loop {
        loop {
            if ctx.wait_until(t) == Flow::Stop {
                return stage.cancelled(ctx);
            }
            for action in ctx.actions() {
                stage.act(ctx, action);
            }
            if ctx.clock_ms() >= t {
                break;
            }
        }
        stage.step(ctx, t);
        if stage.phase.kind == PhaseKind::Over {
            break;
        }
        t += step;
    }
    stage.finish(ctx)
}

/// A price on the cent grid, half away from zero.
pub(crate) fn to_tick(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub(crate) fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn side_of(sign: i8) -> Side {
    if sign >= 0 { Side::Buy } else { Side::Sell }
}

fn sign_of(side: Side) -> i8 {
    match side {
        Side::Buy => 1,
        Side::Sell => -1,
    }
}

fn market_config(name: &str, open: f64, cap: i64, fee_bps: i64) -> MarketConfig {
    let defaults = MakerConfig::default();
    MarketConfig {
        name: name.into(),
        kind: MarketKind::Perpetual {
            initial_margin: 0.5,
            maintenance_margin: 0.0,
            liquidation_penalty: 0.0,
        },
        tick_size: 0.01,
        lot_size: 1.0,
        initial_fair: open,
        regime: FairRegime::calm(),
        makers: MakerConfig {
            depth: defaults.depth.iter().map(|d| d / 2.0).collect(),
            ..defaults
        },
        noise: NoiseConfig::off(),
        fees: Fees {
            maker: 0.0,
            taker: fee_bps as f64 / 10_000.0,
        },
        mark_weight: 0.3,
        listed: true,
        position_cap: Some(cap as f64),
    }
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let mut ex = Exchange::new(ctx.rng("exchange").next_u64());
        let pot = ex
            .open_account(AccountConfig::new(0.0))
            .expect("an empty account opens");
        let opens: [f64; COMPANIES] = std::array::from_fn(|c| COMPANY_LIST[c].open);
        let seats = ctx
            .live_seats()
            .map(|seat| Seat {
                id: seat.id.clone(),
                name: seat.name.clone(),
                entry: seat
                    .entry
                    .as_ref()
                    .map(entry::summary)
                    .unwrap_or_else(|| "No reader".into()),
                digest: String::new(),
                bytes: 0,
                house: None,
                reader: None,
                file: [0.0; READER_FILE_LEN],
                q: score::prior_cells(&score::prior(0)),
                status: "dark",
                faults: Faults::default(),
                calls: 0,
                max_micros: 0,
                total_micros: 0,
                last: LastCall::default(),
                dark: true,
                out: false,
                score: 0.0,
                round_scores: Vec::new(),
                samples: Vec::new(),
                frozen: [None; COMPANIES],
                busts_joined: 0,
                leads: Vec::new(),
                false_alarms: 0,
                over: BTreeSet::new(),
            })
            .collect();
        let mut stage = Self {
            ex,
            pot,
            traders: Vec::new(),
            by_code: BTreeMap::new(),
            by_spectator: BTreeMap::new(),
            codes: ctx.rng("codes"),
            used_codes: BTreeSet::new(),
            salts: ctx.rng("salts"),
            seats,
            phase: Phase {
                kind: PhaseKind::Warmup,
                round: 0,
                start_ms: 0,
                end_ms: rules.warmup_ms,
                length_ms: rules.warmup_ms,
            },
            round: RoundState {
                round: 0,
                markets: [MarketId(0); COMPANIES],
                opens,
                caps: [0; COMPANIES],
                k: 0,
                prior: score::prior(0),
                seed: 0,
                eligible: Vec::new(),
                real_eligible: 0,
                slots: Vec::new(),
                commitment: None,
                opening: None,
                holds: vec![Hold::default(); CELLS],
                stories: [None; COMPANIES],
                sample_ms: Vec::new(),
                revealed: None,
                bf: ctx.rng("bf/0"),
                decoys: BTreeMap::new(),
                backfill_active: 0,
                false_alarms: 0,
            },
            logs: Vec::new(),
            tape: Vec::new(),
            read_upto: 0,
            moves: Moves::default(),
            ticks: 0,
            previous_tick_ms: None,
            marks: VecDeque::new(),
            closes: opens,
            pooled: score::prior_cells(&score::prior(0)),
            rotation: 0,
            now: 0,
            ledger_ok: true,
            pot_forfeited: 0.0,
            pot_paid: 0.0,
            dirty: true,
            opts: Vec::new(),
            tiebreak: ctx.rng("tiebreak"),
            rulings: 0,
            final_order: Vec::new(),
            rules,
        };
        let mut characters = ctx.rng("backfill");
        let characters = backfill::characters(&mut characters, stage.rules.crowd_target);
        for (i, character) in characters.into_iter().enumerate() {
            stage.open_trader(
                Who::Backfill { character },
                format!("Sim {}", i + 1),
                String::new(),
            );
        }
        stage
    }

    fn next_code(&mut self) -> u32 {
        loop {
            let code = 1 + self.codes.below(9999) as u32;
            if self.used_codes.insert(code) {
                return code;
            }
        }
    }

    fn open_trader(&mut self, who: Who, name: String, origin: String) -> usize {
        let code = self.next_code();
        let cash = self.rules.start_balance as f64;
        let account = self
            .ex
            .open_account(AccountConfig::new(cash))
            .expect("a positive balance opens");
        let index = self.traders.len();
        if let Who::Person { spectator_id } = &who {
            self.by_spectator.insert(spectator_id.clone(), index);
        }
        self.by_code.insert(code, index);
        self.traders.push(Trader {
            code,
            account,
            who,
            name,
            origin,
            round_start_cash: cash,
            taker_fills: 0,
            last_taker_fills: 0,
            opted_out: false,
            insider_rounds: Vec::new(),
            rounds_traded: BTreeSet::new(),
            traded_this_round: false,
            last_action_ms: None,
            taps: VecDeque::new(),
            forfeited: false,
            active: false,
            busted_rounds: Vec::new(),
        });
        index
    }

    /// Opens an account for every spectator the game has not seen yet.
    pub(crate) fn join_crowd(&mut self, ctx: &mut StageCtx) {
        for spectator in ctx.spectators() {
            if self.by_spectator.contains_key(&spectator.id) {
                continue;
            }
            let index = self.open_trader(
                Who::Person {
                    spectator_id: spectator.id.clone(),
                },
                spectator.name.clone(),
                spectator.origin.clone(),
            );
            let code = self.traders[index].code;
            ctx.record(
                "pt.origins",
                json!({"spectator_id": spectator.id, "trader": code, "origin": spectator.origin}),
                Visibility::Admin,
            );
            self.dirty = true;
        }
    }

    // ---- Start ----------------------------------------------------------------------------

    fn start(&mut self, ctx: &mut StageCtx) {
        self.join_crowd(ctx);
        let loader = ctx.loader();
        let deadline = std::time::Duration::from_millis(self.rules.deadline_ms);
        let mut entries = Vec::new();
        for i in 0..self.seats.len() {
            let id = self.seats[i].id.clone();
            let resolved = ctx
                .seat(&id)
                .and_then(|seat| seat.entry.as_ref())
                .and_then(entry::resolve);
            let mut qualification = Value::Null;
            let mut fault = None;
            match (&resolved, &loader) {
                (None, _) => fault = Some("its entry has no reader file".to_string()),
                (Some(_), None) => fault = Some("this server cannot run readers".to_string()),
                (Some(file), Some(loader)) => {
                    let seat = &mut self.seats[i];
                    seat.digest = file.digest.clone();
                    seat.bytes = file.bytes.len();
                    seat.house = file.house.map(|h| h.id);
                    if file.bytes.len() as u64 > self.rules.max_model_bytes {
                        fault = Some(format!(
                            "it is {} bytes; the cap is {}",
                            file.bytes.len(),
                            self.rules.max_model_bytes
                        ));
                    } else {
                        match loader.qualify_reader(&file.bytes, deadline) {
                            Err(error) => fault = Some(error),
                            Ok(measured) => {
                                qualification = json!(measured);
                                match loader.load_reader(&file.bytes, deadline) {
                                    Ok(reader) => {
                                        seat.reader = Some(reader);
                                        seat.dark = false;
                                        seat.status = "ok";
                                    }
                                    Err(error) => fault = Some(error),
                                }
                            }
                        }
                    }
                }
            }
            let seat = &self.seats[i];
            entries.push(json!({
                "seat_id": seat.id, "digest": seat.digest, "house_id": seat.house,
                "bytes": seat.bytes, "layout": botshot_kit::READER_CONTRACT,
                "qualification": qualification, "dark": seat.dark,
            }));
            if let Some(detail) = fault {
                let name = seat.name.clone();
                ctx.doc().event(
                    DocEventDraft::new(
                        "model_fault",
                        format!("{name}'s reader failed to load: it reads the prior."),
                    )
                    .seat(&id)
                    .data(json!({"seat_id": id, "detail": detail})),
                );
            }
        }
        let settings = json!(ctx.settings());
        ctx.record(
            "pt.entries",
            json!({ "seats": entries, "settings": settings }),
            Visibility::Public,
        );
        let n = self.seats.len();
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!(
                    "{} readers, six companies, {} round{}.",
                    words(n),
                    words(self.rules.rounds as usize).to_lowercase(),
                    if self.rules.rounds == 1 { "" } else { "s" }
                ),
            )
            .data(json!({"seats": n, "rounds": self.rules.rounds, "companies": COMPANIES})),
        );
        self.begin_phase(ctx, 0, 0);
        self.show(ctx);
        ctx.publish();
    }

    // ---- The clock ------------------------------------------------------------------------

    fn step(&mut self, ctx: &mut StageCtx, t: u64) {
        self.now = t;
        self.join_crowd(ctx);
        while t >= self.phase.end_ms && self.phase.kind != PhaseKind::Over {
            self.advance(ctx, t);
        }
        if matches!(self.phase.kind, PhaseKind::Warmup | PhaseKind::Trading) {
            self.ex.step();
            self.remember_marks(t);
            if self.phase.kind == PhaseKind::Trading {
                self.due_choices(ctx, t);
            }
            self.backfill_orders(t);
            self.check_ledger(ctx, false);
            if (t - self.phase.start_ms).is_multiple_of(self.rules.call_ms) {
                self.tick(ctx, t);
            }
        }
        if self.dirty {
            self.show(ctx);
            self.dirty = false;
        }
        ctx.publish();
    }

    /// Ends the phase that is running and begins the next.
    fn advance(&mut self, ctx: &mut StageCtx, t: u64) {
        let rules = self.rules.clone();
        match self.phase.kind {
            PhaseKind::Warmup => {
                self.close_warmup(ctx);
                self.begin_phase(ctx, 1, t);
            }
            PhaseKind::Trading => {
                self.reveal(ctx, t);
                self.phase = Phase {
                    kind: PhaseKind::Reveal,
                    round: self.phase.round,
                    start_ms: t,
                    end_ms: t + rules.reveal_ms,
                    length_ms: rules.reveal_ms,
                };
            }
            PhaseKind::Reveal => {
                self.phase = Phase {
                    kind: PhaseKind::Break,
                    round: self.phase.round,
                    start_ms: t,
                    end_ms: t + rules.break_ms,
                    length_ms: rules.break_ms,
                };
            }
            PhaseKind::Break => {
                if self.phase.round < rules.rounds {
                    self.begin_phase(ctx, self.phase.round + 1, t);
                } else {
                    self.phase = Phase {
                        kind: PhaseKind::Over,
                        round: self.phase.round,
                        start_ms: t,
                        end_ms: u64::MAX,
                        length_ms: 0,
                    };
                }
            }
            PhaseKind::Over => {}
        }
        self.dirty = true;
    }

    fn remember_marks(&mut self, t: u64) {
        let marks: [f64; COMPANIES] =
            std::array::from_fn(|c| self.ex.mark(self.round.markets[c]).unwrap_or(0.0));
        self.marks.push_back((t, marks));
        while self
            .marks
            .get(1)
            .is_some_and(|(at, _)| *at + backfill::MOMENTUM_MS <= t)
        {
            self.marks.pop_front();
        }
    }

    // ---- Phases ---------------------------------------------------------------------------

    /// The warm-up (`round` 0) or a round's trading begins at `t`.
    fn begin_phase(&mut self, ctx: &mut StageCtx, round: u32, t: u64) {
        let rules = self.rules.clone();
        let real_active = self.real_active(t);
        let backfill_active = rules.backfill_active(real_active);
        // Eligibility looks at the phase that just ended.
        let records: Vec<Record> = self
            .traders
            .iter()
            .map(|tr| Record {
                code: tr.code,
                person: tr.person(),
                taker_fills: tr.taker_fills,
                opted_out: tr.opted_out,
                insider_last: round > 0 && tr.insider_rounds.contains(&(round - 1)),
            })
            .collect();
        let eligible = if round == 0 {
            Vec::new()
        } else {
            lottery::eligible(&records, rules.eligible_trades)
        };
        let seed = if round == 0 {
            0
        } else {
            ctx.rng(&format!("lottery/{round}")).next_u64()
        };
        let drawn = if round == 0 {
            Vec::new()
        } else {
            lottery::draw(seed, &eligible, rules.insiders, rules.real_first)
        };
        let k = drawn.len();
        let prior = score::prior(k);

        // Markets.
        let opens = self.closes;
        let caps: [i64; COMPANIES] =
            std::array::from_fn(|c| (rules.max_notional as f64 / opens[c]).floor() as i64);
        let markets: [MarketId; COMPANIES] = std::array::from_fn(|c| {
            let name = format!("{}.{round}", COMPANY_LIST[c].ticker);
            self.ex
                .add_market(market_config(&name, opens[c], caps[c], rules.taker_fee_bps))
                .expect("a round's markets are well formed")
        });

        // Accounts: the active simulated traders start the round at the starting balance.
        let start = rules.start_balance as f64;
        let bank = self.ex.bank();
        let mut seen = 0;
        for tr in &mut self.traders {
            tr.last_taker_fills = tr.taker_fills;
            tr.taker_fills = 0;
            tr.traded_this_round = false;
            tr.forfeited = false;
            if let Who::Backfill { .. } = tr.who {
                tr.active = seen < backfill_active;
                seen += 1;
                if tr.active {
                    let cash = self.ex.cash(tr.account).unwrap_or(0.0);
                    let diff = round2(start - cash);
                    if diff > 0.0 {
                        let _ = self.ex.transfer(bank, tr.account, diff);
                    } else if diff < 0.0 {
                        let _ = self.ex.charge(tr.account, bank, -diff);
                    }
                }
            }
            tr.round_start_cash = self.ex.cash(tr.account).unwrap_or(0.0);
        }

        // The draw, committed before anyone is told.
        let commit_value = lottery::commit_value(round, seed, &eligible, &drawn);
        let (commitment, opening) = if round == 0 {
            (None, None)
        } else {
            let (c, o) = Commitment::commit(
                &commit_value,
                self.salts.next_u64(),
                &format!("lottery/{round}"),
            );
            ctx.record(
                "pt.lottery_commit",
                json!({"round": round, "commitment": c.digest}),
                Visibility::Public,
            );
            (Some(c), Some(o))
        };
        let mut slots = Vec::new();
        for d in &drawn {
            let trader = self.by_code[&d.code];
            self.traders[trader].insider_rounds.push(round);
            // Every slot's automatic stream; a simulated insider draws its time from it first.
            let mut auto = ctx.rng(&format!("auto/{round}/{}", d.slot));
            let choose_at_ms = (!d.person).then(|| {
                let secs = auto.range(5.0, (rules.choose_ms as f64 / 1000.0).max(5.0));
                let at = t + (secs * 1000.0) as u64;
                // On a step, so the choice is made at a step's time.
                at.div_ceil(rules.step_ms) * rules.step_ms
            });
            slots.push(Slot {
                slot: d.slot,
                trader,
                person: d.person,
                shortlist: d.shortlist,
                style: d.style,
                choice: None,
                choose_at_ms,
                working: false,
                bust: None,
                profit: 0.0,
                forfeit: 0.0,
            });
        }
        let mut bf = ctx.rng(&format!("bf/{round}"));
        let mut decoys = BTreeMap::new();
        for (i, tr) in self.traders.iter().enumerate() {
            if tr.active
                && matches!(
                    tr.who,
                    Who::Backfill {
                        character: Character::Trail
                    }
                )
            {
                let company = bf.below(COMPANIES as u64) as usize;
                let side = if bf.chance(0.5) { 1 } else { -1 };
                // A decoy sized like a careful insider's bet on a random event of its side.
                let events: Vec<usize> = (1..OUTCOMES)
                    .filter(|&o| backfill::direction(o) == side)
                    .collect();
                let event = events[bf.below(events.len() as u64) as usize];
                let share = backfill::bet_share(event) * backfill::CAREFUL_SHARE;
                decoys.insert(i, (company, side, share));
            }
        }
        let real_eligible = eligible.iter().filter(|c| c.person).count();
        self.round = RoundState {
            round,
            markets,
            opens,
            caps,
            k,
            prior,
            seed,
            eligible,
            real_eligible,
            slots,
            commitment,
            opening,
            holds: vec![Hold::default(); CELLS],
            stories: [None; COMPANIES],
            sample_ms: Vec::new(),
            revealed: None,
            bf,
            decoys,
            backfill_active,
            false_alarms: 0,
        };
        self.logs.push(RoundLog {
            round,
            start_ms: t,
            k,
            commit_value,
            slots: Vec::new(),
            outcomes: [0; COMPANIES],
            pot_forfeited: 0.0,
            pot_paid: 0.0,
        });
        let length = if round == 0 {
            rules.warmup_ms
        } else {
            rules.trading_ms
        };
        self.phase = Phase {
            kind: if round == 0 {
                PhaseKind::Warmup
            } else {
                PhaseKind::Trading
            },
            round,
            start_ms: t,
            end_ms: t + length,
            length_ms: length,
        };
        self.moves = Moves::default();
        self.previous_tick_ms = None;
        self.marks.clear();
        self.flush_tape(ctx, t);
        self.pooled = score::prior_cells(&prior);
        for seat in &mut self.seats {
            seat.samples.clear();
            seat.frozen = [None; COMPANIES];
            seat.over.clear();
        }
        ctx.record(
            "pt.round",
            json!({
                "round": round, "at_ms": t,
                "markets": markets.iter().enumerate()
                    .map(|(c, _)| format!("{}.{round}", COMPANY_LIST[c].ticker)).collect::<Vec<_>>(),
                "opens": opens, "prior": [prior[0], prior[1]], "k": k,
                "real_active": real_active, "backfill_active": backfill_active,
            }),
            Visibility::Public,
        );
        if round == 0 {
            return;
        }
        let commitment = self.round.commitment.as_ref().map(|c| c.digest.clone());
        let real = self.traders.iter().filter(|tr| tr.person()).count();
        ctx.doc().event(
            DocEventDraft::new(
                "round_started",
                format!(
                    "Round {round}: {} insider{} drawn.",
                    words(k).to_lowercase(),
                    if k == 1 { "" } else { "s" }
                ),
            )
            .data(json!({
                "round": round, "insiders": k, "prior": [prior[0], prior[1]], "real": real,
                "backfill": backfill_active, "commitment": commitment,
            })),
        );
        for s in 0..self.round.slots.len() {
            let slot = &self.round.slots[s];
            let tr = &self.traders[slot.trader];
            if let Some(spectator_id) = tr.spectator_id() {
                let [a, b] = slot.shortlist;
                ctx.doc().event(
                    DocEventDraft::new(
                        "you_are_insider",
                        format!(
                            "You are an insider. Pick {} or {}.",
                            COMPANY_LIST[a].ticker, COMPANY_LIST[b].ticker
                        ),
                    )
                    .to(Visibility::Spectator(spectator_id.into()))
                    .data(json!({
                        "round": round, "slot": slot.slot, "shortlist": slot.shortlist,
                        "choose_ends_in_ms": rules.choose_ms,
                    })),
                );
            }
        }
    }

    /// The warm-up's markets halt and settle at fair value; they open round 1.
    fn close_warmup(&mut self, ctx: &mut StageCtx) {
        let mut closes = [0.0; COMPANIES];
        for (c, close) in closes.iter_mut().enumerate() {
            let market = self.round.markets[c];
            let _ = self.ex.halt(market);
            *close = to_tick(self.ex.fair_value(market).unwrap_or(self.round.opens[c]));
            let _ = self.ex.settle(market, *close);
        }
        self.closes = closes;
        self.check_ledger(ctx, true);
    }

    pub(crate) fn real_active(&self, t: u64) -> usize {
        self.traders
            .iter()
            .filter(|tr| tr.person() && tr.last_action_ms.is_some_and(|at| at + ACTIVE_MS > t))
            .count()
    }

    // ---- Choices --------------------------------------------------------------------------

    /// Simulated insiders whose time has come choose; at `choose_s` any person who has not is
    /// chosen for.
    fn due_choices(&mut self, ctx: &mut StageCtx, t: u64) {
        let round = self.round.round;
        let deadline = self.phase.start_ms + self.rules.choose_ms;
        for s in 0..self.round.slots.len() {
            let slot = &self.round.slots[s];
            if slot.choice.is_some() {
                continue;
            }
            let due_backfill = slot.choose_at_ms.is_some_and(|at| t >= at);
            let due_person = slot.person && t >= deadline;
            if !(due_backfill || due_person) {
                continue;
            }
            let mut auto = ctx.rng(&format!("auto/{round}/{}", slot.slot));
            if !slot.person {
                // The time was the stream's first draw.
                let _ = auto.range(5.0, (self.rules.choose_ms as f64 / 1000.0).max(5.0));
            }
            let (company, event) = lottery::auto_choice(&mut auto, slot.shortlist);
            let by = if slot.person { By::Auto } else { By::Backfill };
            self.make_choice(ctx, s, company, event, by);
        }
    }

    /// Commits slot `s` to its choice.
    pub(crate) fn make_choice(
        &mut self,
        ctx: &mut StageCtx,
        s: usize,
        company: usize,
        event: usize,
        by: By,
    ) -> Commitment {
        let round = self.round.round;
        let slot_no = self.round.slots[s].slot;
        let value = json!({"round": round, "slot": slot_no, "company": company, "event": OUTCOME_LIST[event].key});
        let (commitment, opening) = Commitment::commit(
            &value,
            self.salts.next_u64(),
            &format!("choice/{round}/{slot_no}"),
        );
        let now = self.now.max(ctx.clock_ms());
        ctx.record(
            "pt.choice_commit",
            json!({"round": round, "slot": slot_no, "at_ms": now, "by": by.as_str(),
                   "commitment": commitment.digest}),
            Visibility::Public,
        );
        let slot = &mut self.round.slots[s];
        slot.choice = Some(Choice {
            company,
            event,
            by,
            at_ms: now,
            commitment: commitment.clone(),
            opening,
        });
        slot.working = !slot.person;
        let chosen = self
            .round
            .slots
            .iter()
            .filter(|s| s.choice.is_some())
            .count();
        let k = self.round.slots.len();
        ctx.doc().event(
            DocEventDraft::new(
                "insider_chosen",
                format!("An insider has chosen: {chosen} of {k}."),
            )
            .data(
                json!({"round": round, "slot": slot_no, "commitment": commitment.digest,
                         "by": by.as_str()}),
            ),
        );
        self.dirty = true;
        commitment
    }

    // ---- Orders ---------------------------------------------------------------------------

    /// Submits an immediate-or-cancel order for trader `i` and writes its rows to the tape.
    pub(crate) fn submit(
        &mut self,
        i: usize,
        company: usize,
        side: Side,
        size: f64,
        price: f64,
        at_ms: u64,
    ) -> Result<botshot_exchange::OrderReport, Reject> {
        let market = self.round.markets[company];
        let account = self.traders[i].account;
        let report = self
            .ex
            .submit(account, Order::ioc(market, side, price, size))?;
        let code = self.traders[i].code;
        let id = self.tape.len() as u64 + 1;
        self.tape.push(Row {
            id,
            at_ms,
            kind: RowKind::Order,
            company,
            side: sign_of(side),
            price,
            size,
            trader: code,
            counter: None,
            filled: report.filled / size,
        });
        for fill in &report.fills {
            let maker = self
                .traders
                .iter()
                .find(|tr| tr.account == fill.maker)
                .map_or(0, |tr| tr.code);
            let row = Row {
                id: self.tape.len() as u64 + 1,
                at_ms,
                kind: RowKind::Fill,
                company,
                side: sign_of(fill.taker_side),
                price: fill.price,
                size: fill.size,
                trader: code,
                counter: Some(maker),
                filled: 1.0,
            };
            self.moves.see(&row, &self.round.opens);
            self.tape.push(row);
        }
        let tr = &mut self.traders[i];
        tr.taker_fills += report.fills.len();
        tr.rounds_traded.insert(self.round.round);
        Ok(report)
    }

    /// An order's limit, `reach` through the touch; `None` with no touch on that side.
    pub(crate) fn limit(&self, company: usize, side: Side, reach: f64) -> Option<f64> {
        let market = self.round.markets[company];
        match side {
            Side::Buy => self
                .ex
                .best_ask(market)
                .map(|ask| (ask * (1.0 + reach) * 100.0).ceil() / 100.0),
            Side::Sell => self
                .ex
                .best_bid(market)
                .map(|bid| ((bid * (1.0 - reach) * 100.0).floor() / 100.0).max(0.01)),
        }
    }

    pub(crate) fn position(&self, i: usize, company: usize) -> i64 {
        self.ex
            .position_lots(self.traders[i].account, self.round.markets[company])
            .unwrap_or(0)
    }

    /// Room under the cap for an order of `sign`, in lots.
    fn headroom(&self, i: usize, company: usize, sign: i8) -> i64 {
        let pos = self.position(i, company) * i64::from(sign);
        (self.round.caps[company] - pos).max(0)
    }

    /// A simulated trader's order: clipped to its cap, dropped when nothing fits or the market
    /// refuses it.
    fn backfill_order(&mut self, i: usize, company: usize, sign: i8, size: f64, t: u64) {
        let size = size.min(self.headroom(i, company, sign) as f64);
        if size < 1.0 {
            return;
        }
        let side = side_of(sign);
        if let Some(price) = self.limit(company, side, backfill::REACH) {
            let _ = self.submit(i, company, side, size, price, t);
        }
    }

    fn moved_since(&self, company: usize) -> f64 {
        let now = self.marks.back().map(|(_, m)| m[company]).unwrap_or(0.0);
        let then = self.marks.front().map(|(_, m)| m[company]).unwrap_or(0.0);
        if then > 0.0 { now / then - 1.0 } else { 0.0 }
    }

    /// Every active simulated trader's chance to order this step.
    fn backfill_orders(&mut self, t: u64) {
        let p = backfill::per_step(self.rules.step_ms, self.rules.backfill_gap_s);
        let follow = backfill::per_step(self.rules.step_ms, backfill::FOLLOW_GAP_S);
        let hot = self.hottest();
        let insiders: BTreeMap<usize, usize> = self
            .round
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.person)
            .map(|(n, s)| (s.trader, n))
            .collect();
        for i in 0..self.traders.len() {
            let tr = &self.traders[i];
            let Who::Backfill { character } = tr.who else {
                continue;
            };
            let insider = insiders.get(&i).copied();
            if !tr.active && insider.is_none() {
                continue;
            }
            if let Some(n) = insider
                && let Some(choice) = &self.round.slots[n].choice
            {
                let (company, event) = (choice.company, choice.event);
                self.insider_order(n, i, company, event, t);
                continue;
            }
            if character == Character::Trail
                && let Some(&decoy) = self.round.decoys.get(&i)
            {
                self.trail_order(i, decoy, t);
                continue;
            }
            if character == Character::Follower
                && let Some(cell) = hot
            {
                if self.round.bf.chance(follow) {
                    let size = backfill::size(&mut self.round.bf);
                    let sign = backfill::direction(cell % OUTCOMES);
                    self.backfill_order(i, cell / OUTCOMES, sign, size, t);
                }
                continue;
            }
            if !self.round.bf.chance(p) {
                continue;
            }
            match character {
                Character::Noise => self.noise_order(i, t),
                Character::Momentum => {
                    let best = (0..COMPANIES)
                        .map(|c| (c, self.moved_since(c)))
                        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
                    match best {
                        Some((c, moved)) if moved != 0.0 => {
                            let size = backfill::size(&mut self.round.bf);
                            self.backfill_order(i, c, if moved > 0.0 { 1 } else { -1 }, size, t);
                        }
                        _ => self.noise_order(i, t),
                    }
                }
                // A follower with no cell over the line to follow trades as noise.
                Character::Follower => self.noise_order(i, t),
                // A trail trader without a decoy (the warm-up) trades as noise.
                Character::Trail => self.noise_order(i, t),
            }
        }
    }

    /// A trail trader with its decoy: as a careful insider, at its rate, sizes 5 and 20, some
    /// orders elsewhere as cover, up to a target, then holds.
    fn trail_order(&mut self, i: usize, (company, sign, share): (usize, i8, f64), t: u64) {
        let p = backfill::per_step(self.rules.step_ms, backfill::CAREFUL_GAP_S);
        if !self.round.bf.chance(p) {
            return;
        }
        if self.round.bf.chance(backfill::CAREFUL_COVER) {
            self.noise_order(i, t);
            return;
        }
        let target = (self.round.caps[company] as f64 * share).floor() as i64;
        let held = self.position(i, company) * i64::from(sign);
        if held < target {
            let size = backfill::careful_size(&mut self.round.bf).min((target - held) as f64);
            self.backfill_order(i, company, sign, size, t);
        }
    }

    /// The event cell the followers chase: the highest pooled belief over
    /// [`backfill::FOLLOW_ABOVE`] whose story has not broken.
    fn hottest(&self) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for cell in 0..CELLS {
            let (c, o) = (cell / OUTCOMES, cell % OUTCOMES);
            if o == 0 || self.round.stories[c].is_some() {
                continue;
            }
            let v = self.pooled[cell];
            if v > backfill::FOLLOW_ABOVE && best.is_none_or(|(_, b)| v > b) {
                best = Some((cell, v));
            }
        }
        best.map(|(cell, _)| cell)
    }

    fn noise_order(&mut self, i: usize, t: u64) {
        let company = self.round.bf.below(COMPANIES as u64) as usize;
        let sign = if self.round.bf.chance(0.5) { 1 } else { -1 };
        let size = backfill::size(&mut self.round.bf);
        self.backfill_order(i, company, sign, size, t);
    }

    /// A simulated insider after its choice: builds toward its target at its style's rate,
    /// then holds to the reveal.
    fn insider_order(&mut self, n: usize, i: usize, company: usize, event: usize, t: u64) {
        let slot = &self.round.slots[n];
        if !slot.working || slot.bust.is_some() {
            return;
        }
        let style = slot.style.unwrap_or(Style::Careful);
        let gap = match style {
            Style::Careful => backfill::CAREFUL_GAP_S,
            Style::Obvious => backfill::OBVIOUS_GAP_S,
        };
        if !self
            .round
            .bf
            .chance(backfill::per_step(self.rules.step_ms, gap))
        {
            return;
        }
        if style == Style::Careful && self.round.bf.chance(backfill::CAREFUL_COVER) {
            let mut other = self.round.bf.below(COMPANIES as u64 - 1) as usize;
            if other >= company {
                other += 1;
            }
            let sign = if self.round.bf.chance(0.5) { 1 } else { -1 };
            let size = backfill::careful_size(&mut self.round.bf);
            self.backfill_order(i, other, sign, size, t);
            return;
        }
        let sign = backfill::direction(event);
        let target = backfill::target_lots(self.round.caps[company], event, style);
        let held = self.position(i, company) * i64::from(sign);
        let mark = self.ex.mark(self.round.markets[company]).unwrap_or(0.0);
        let moved = (mark / self.round.opens[company] - 1.0) * f64::from(sign);
        if held >= target || moved >= OUTCOME_LIST[event].jump.abs() / 2.0 {
            self.round.slots[n].working = false;
            return;
        }
        let size = match style {
            Style::Careful => backfill::careful_size(&mut self.round.bf),
            Style::Obvious => 50.0,
        }
        .min((target - held) as f64);
        self.backfill_order(i, company, sign, size, t);
    }

    // ---- Ticks ----------------------------------------------------------------------------

    pub(crate) fn frame(&self) -> Frame {
        Frame {
            round: self.round.round,
            rounds: self.rules.rounds,
            k: self.round.k,
            start_ms: self.phase.start_ms,
            length_ms: self.phase.length_ms,
            opens: self.round.opens,
        }
    }

    fn tick(&mut self, ctx: &mut StageCtx, t: u64) {
        self.ticks += 1;
        let tick_no = self.ticks;
        let slice: Vec<Row> = self.tape[self.read_upto..].to_vec();
        self.read_upto = self.tape.len();
        let moves = self.moves.0;
        let frame = self.frame();
        let tick = Tick {
            at_ms: t,
            previous_ms: self.previous_tick_ms,
            rows: &slice,
            moves: &moves,
        };
        let chunks = tape::chunks(&frame, &tick);
        let (dropped, _) = tape::plan(slice.len());
        self.previous_tick_ms = Some(t);

        let n = self.seats.len();
        let mut calls = serde_json::Map::new();
        for k in 0..n {
            let s = (k + self.rotation) % n.max(1);
            let seat = &mut self.seats[s];
            let mut log = Vec::new();
            let mut tick_status = if seat.dark { "dark" } else { "ok" };
            let mut tick_micros = 0u64;
            if let Some(reader) = &seat.reader {
                for (index, chunk) in chunks.iter().enumerate() {
                    let input = tape::input_bytes(&chunk.tape[..], &chunk.context, &seat.file);
                    let started = Instant::now();
                    let result = reader.read(&chunk.tape, &chunk.context, &seat.file);
                    let micros = started.elapsed().as_micros() as u64;
                    tick_micros += micros;
                    seat.calls += 1;
                    seat.total_micros += micros;
                    seat.max_micros = seat.max_micros.max(micros);
                    let (status, output) = match result {
                        Ok(file) => {
                            seat.file = file;
                            ("ok", Some(tape::sha256_hex(&tape::file_bytes(&file))))
                        }
                        Err(error) => {
                            let status = error.status();
                            match status {
                                "late" => seat.faults.late += 1,
                                "invalid" => seat.faults.invalid += 1,
                                _ => seat.faults.failed += 1,
                            }
                            (status, None)
                        }
                    };
                    if status != "ok" {
                        tick_status = status;
                    }
                    log.push(json!({
                        "chunk": index, "input_sha256": tape::sha256_hex(&input),
                        "output_sha256": output, "status": status, "micros": micros,
                    }));
                }
            }
            seat.status = if seat.out { "out" } else { tick_status };
            seat.last = LastCall {
                tick: tick_no,
                chunks: chunks.len(),
                rows: slice.len() - dropped,
                dropped,
                status: tick_status,
                micros: tick_micros,
            };
            seat.q = score::read(&seat.file, &self.round.prior, self.rules.floor_mix);
            calls.insert(seat.id.clone(), Value::Array(log));
        }
        self.rotation = (self.rotation + 1) % n.max(1);

        ctx.record(
            "pt.tape",
            json!({"tick": tick_no, "at_ms": t, "rows": slice.iter().map(Row::to_json).collect::<Vec<_>>()}),
            Visibility::Public,
        );
        ctx.record(
            "pt.call",
            json!({"tick": tick_no, "at_ms": t, "calls": calls}),
            Visibility::Public,
        );
        let files: serde_json::Map<String, Value> = self
            .seats
            .iter()
            .map(|seat| {
                (
                    seat.id.clone(),
                    json!(tape::base64(&tape::file_bytes(&seat.file))),
                )
            })
            .collect();
        ctx.record(
            "pt.case",
            json!({"tick": tick_no, "at_ms": t, "files": files}),
            Visibility::Public,
        );

        let orders = slice.iter().filter(|r| r.kind == RowKind::Order).count();
        let fills = slice.len() - orders;
        let real_orders = slice
            .iter()
            .filter(|r| {
                r.kind == RowKind::Order
                    && self
                        .by_code
                        .get(&r.trader)
                        .is_some_and(|&i| self.traders[i].person())
            })
            .count();
        let prices: Vec<f64> = (0..COMPANIES)
            .map(|c| round2(self.ex.mark(self.round.markets[c]).unwrap_or(0.0)))
            .collect();
        let mut point = vec![json!(t)];
        point.extend(prices.iter().map(|p| json!(p)));
        ctx.doc().append("prices", Value::Array(point));
        ctx.doc()
            .append("flow", json!([t, orders, fills, real_orders]));

        if self.phase.kind == PhaseKind::Trading {
            self.sample_and_pool(ctx, t);
        }
        self.check_ledger(ctx, true);
        self.dirty = true;
    }

    /// Records the rows sent after the phase's last tick, which no reader will see (the next
    /// phase starts a fresh tape), so the record still holds every order and fill.
    fn flush_tape(&mut self, ctx: &mut StageCtx, t: u64) {
        if self.read_upto < self.tape.len() {
            let rows: Vec<Value> = self.tape[self.read_upto..]
                .iter()
                .map(Row::to_json)
                .collect();
            ctx.record(
                "pt.tape",
                json!({"tick": self.ticks, "at_ms": t, "rows": rows, "tail": true}),
                Visibility::Public,
            );
        }
        self.read_upto = self.tape.len();
    }

    /// After a trading tick's calls: every seat sampled, the pool, the line and the bust.
    fn sample_and_pool(&mut self, ctx: &mut StageCtx, t: u64) {
        self.round.sample_ms.push(t);
        for seat in &mut self.seats {
            let mut q = seat.q;
            for (c, frozen) in seat.frozen.iter().enumerate() {
                if let Some(f) = frozen {
                    q[OUTCOMES * c..OUTCOMES * (c + 1)].copy_from_slice(f);
                }
            }
            seat.samples.push(q);
        }
        let pooled: Vec<[f64; CELLS]> = self
            .seats
            .iter()
            .filter(|s| s.pooled())
            .map(|s| s.q)
            .collect();
        self.pooled = score::pool(&pooled, &self.round.prior);
        let threshold = self.rules.bust_threshold;

        // Each seat's own false alarms: crossing the line on a cell that is not an insider's.
        let truth: BTreeSet<usize> = self
            .round
            .slots
            .iter()
            .filter_map(|s| s.choice.as_ref())
            .map(|c| OUTCOMES * c.company + c.event)
            .collect();
        for seat in &mut self.seats {
            for cell in 0..CELLS {
                if cell % OUTCOMES == 0 || self.round.stories[cell / OUTCOMES].is_some() {
                    continue;
                }
                let over = seat.q[cell] >= threshold;
                if over && seat.over.insert(cell) && !truth.contains(&cell) {
                    seat.false_alarms += 1;
                } else if !over {
                    seat.over.remove(&cell);
                }
            }
        }

        for cell in 0..CELLS {
            let (c, o) = (cell / OUTCOMES, cell % OUTCOMES);
            if o == 0 || self.round.stories[c].is_some() {
                continue;
            }
            let pooled = self.pooled[cell];
            let line = self.round.holds[cell].tick(t, pooled, threshold);
            let label = format!("{} · {}", COMPANY_LIST[c].ticker, OUTCOME_LIST[o].short);
            match line {
                Line::Crossed => {
                    if !truth.contains(&cell) {
                        self.round.false_alarms += 1;
                    }
                    ctx.doc().event(
                        DocEventDraft::new(
                            "line_crossed",
                            format!("The room is over the line on {label}."),
                        )
                        .data(json!({"company": c, "outcome": OUTCOME_LIST[o].key,
                                     "pooled": round3(pooled)})),
                    );
                }
                Line::Cleared(over_ms) => {
                    ctx.doc().event(
                        DocEventDraft::new(
                            "line_cleared",
                            format!(
                                "The room falls back from {label} after {:.1} s.",
                                over_ms as f64 / 1000.0
                            ),
                        )
                        .data(json!({"company": c, "outcome": OUTCOME_LIST[o].key,
                                     "pooled": round3(pooled), "over_ms": over_ms})),
                    );
                }
                Line::Under | Line::Over(_) => {}
            }
            if score::busts(line, self.rules.bust_hold_ms)
                && let Some(s) = self.round.slots.iter().position(|slot| {
                    slot.bust.is_none()
                        && slot
                            .choice
                            .as_ref()
                            .is_some_and(|ch| ch.company == c && ch.event == o)
                })
            {
                self.bust(ctx, s, t, pooled);
            }
        }
    }

    /// Slot `s` is busted: its choice opens, the story breaks and the jump comes next step.
    pub(crate) fn bust(&mut self, ctx: &mut StageCtx, s: usize, t: u64, pooled: f64) {
        let round = self.round.round;
        let (company, event, opening, slot_no) = {
            let slot = &self.round.slots[s];
            let choice = slot.choice.as_ref().expect("a busted slot has chosen");
            (
                choice.company,
                choice.event,
                choice.opening.clone(),
                slot.slot,
            )
        };
        let cell = OUTCOMES * company + event;
        let ticks = self.round.holds[cell].ticks.clone();
        self.round.slots[s].bust = Some(Bust { at_ms: t, ticks });
        self.round.slots[s].working = false;
        let trader = self.round.slots[s].trader;
        self.traders[trader].busted_rounds.push(round);
        ctx.record(
            "pt.choice_open",
            json!({"round": round, "slot": slot_no, "company": company,
                   "event": OUTCOME_LIST[event].key, "salt": opening.salt}),
            Visibility::Public,
        );
        let market = self.round.markets[company];
        let jump_step = self.ex.current_step() + 1;
        let _ = self.ex.schedule(
            market,
            jump_step,
            Event::Jump {
                fraction: OUTCOME_LIST[event].jump,
            },
        );
        self.round.stories[company] = Some(Story {
            event,
            at_ms: t,
            jump_step,
        });
        for seat in &mut self.seats {
            let mut f = [0.0; OUTCOMES];
            f.copy_from_slice(&seat.q[OUTCOMES * company..OUTCOMES * (company + 1)]);
            seat.frozen[company] = Some(f);
            if seat.pooled() && seat.q[cell] >= self.rules.bust_threshold {
                seat.busts_joined += 1;
            }
        }
        let pct = jump_pct(event);
        ctx.doc().event(
            DocEventDraft::new(
                "busted",
                format!(
                    "BUSTED: {} · {}. The story breaks: {}{} %.",
                    COMPANY_LIST[company].ticker,
                    OUTCOME_LIST[event].short,
                    if pct > 0 { "+" } else { "−" },
                    pct.abs()
                ),
            )
            .data(json!({"round": round, "slot": slot_no, "company": company,
                         "event": OUTCOME_LIST[event].key, "jump_pct": pct,
                         "pooled": round3(pooled)})),
        );
        self.dirty = true;
    }

    // ---- The reveal -----------------------------------------------------------------------

    fn reveal(&mut self, ctx: &mut StageCtx, t: u64) {
        self.flush_tape(ctx, t);
        let round = self.round.round;
        let rules = self.rules.clone();
        let mut fair_end = [0.0; COMPANIES];
        for (c, fair) in fair_end.iter_mut().enumerate() {
            let market = self.round.markets[c];
            *fair = self.ex.fair_value(market).unwrap_or(self.round.opens[c]);
            let _ = self.ex.halt(market);
        }
        let mut outcomes = [0usize; COMPANIES];
        for slot in &self.round.slots {
            if let Some(choice) = &slot.choice {
                outcomes[choice.company] = choice.event;
            }
        }
        let step_now = self.ex.current_step();
        // A broken story's jump is in fair value already, unless trading ended before its step.
        let applied: [f64; COMPANIES] = std::array::from_fn(|c| match self.round.stories[c] {
            Some(story) if story.jump_step <= step_now => 0.0,
            _ => OUTCOME_LIST[outcomes[c]].jump,
        });
        let closes: [f64; COMPANIES] =
            std::array::from_fn(|c| to_tick(fair_end[c] * (1.0 + applied[c])));
        let mut settlements = Vec::new();
        for (c, &close) in closes.iter().enumerate() {
            if let Ok(settlement) = self.ex.settle(self.round.markets[c], close) {
                settlements.push(json!({
                    "company": c, "value": settlement.value,
                    "payouts": settlement.payouts.len(),
                }));
            }
        }
        self.closes = closes;

        // Commitments open.
        if let (Some(_), Some(opening)) = (&self.round.commitment, &self.round.opening) {
            ctx.record(
                "pt.lottery_open",
                json!({"round": round, "salt": opening.salt, "value": opening.value}),
                Visibility::Public,
            );
        }
        for slot in &self.round.slots {
            if slot.bust.is_none()
                && let Some(choice) = &slot.choice
            {
                ctx.record(
                    "pt.choice_open",
                    json!({"round": round, "slot": slot.slot,
                           "company": choice.company, "event": OUTCOME_LIST[choice.event].key, "salt": choice.opening.salt}),
                    Visibility::Public,
                );
            }
        }

        // Scores.
        let prior = self.round.prior;
        let mut scores = serde_json::Map::new();
        let mut seat_scores = serde_json::Map::new();
        for seat in &mut self.seats {
            let points: Vec<f64> = seat
                .samples
                .iter()
                .map(|q| score::points(q, &outcomes, &prior))
                .collect();
            let per_company: Vec<f64> = (0..COMPANIES)
                .map(|c| {
                    let pts: Vec<f64> = seat
                        .samples
                        .iter()
                        .map(|q| score::company_points(q, c, outcomes[c], &prior))
                        .collect();
                    score::round_score(&pts)
                })
                .collect();
            let rs = score::round_score(&points);
            seat.round_scores.push(rs);
            seat.score += rs;
            scores.insert(seat.id.clone(), json!(rs));
            seat_scores.insert(
                seat.id.clone(),
                json!({"score": rs, "per_company": per_company}),
            );
        }
        ctx.record(
            "pt.score",
            json!({"round": round, "samples": self.round.sample_ms.len(), "seats": seat_scores}),
            Visibility::Public,
        );

        // Leads for the audit: when each seat's q' on a true cell first reached 0.5.
        for slot in &self.round.slots {
            let Some(choice) = &slot.choice else { continue };
            let cell = OUTCOMES * choice.company + choice.event;
            let firsts: Vec<Option<u64>> = self
                .seats
                .iter()
                .map(|seat| {
                    seat.samples
                        .iter()
                        .zip(&self.round.sample_ms)
                        .find(|(q, _)| q[cell] >= 0.5)
                        .map(|(_, at)| *at)
                })
                .collect();
            let mut reached: Vec<u64> = firsts.iter().flatten().copied().collect();
            reached.sort_unstable();
            let median = (!reached.is_empty()).then(|| {
                let m = reached.len();
                if m % 2 == 1 {
                    reached[m / 2] as f64
                } else {
                    (reached[m / 2 - 1] + reached[m / 2]) as f64 / 2.0
                }
            });
            for (seat, first) in self.seats.iter_mut().zip(firsts) {
                let lead = first
                    .zip(median)
                    .map(|(at, median)| (median - at as f64) / 1000.0);
                seat.leads.push(Lead {
                    round,
                    slot: slot.slot,
                    at_ms: first,
                    lead_s: lead,
                });
            }
        }

        // Profits, forfeits and the pot.
        let mut forfeits = Vec::new();
        let mut forfeited_total = 0.0;
        let insider_traders: BTreeSet<usize> = self.round.slots.iter().map(|s| s.trader).collect();
        for s in 0..self.round.slots.len() {
            let trader = self.round.slots[s].trader;
            let tr = &self.traders[trader];
            let profit = round2(self.ex.cash(tr.account).unwrap_or(0.0) - tr.round_start_cash);
            self.round.slots[s].profit = profit;
        }
        for i in 0..self.traders.len() {
            let busted = self
                .round
                .slots
                .iter()
                .any(|s| s.trader == i && s.bust.is_some());
            if !(busted || self.traders[i].forfeited) {
                continue;
            }
            let tr = &self.traders[i];
            let forfeit =
                score::forfeit(tr.round_start_cash, self.ex.cash(tr.account).unwrap_or(0.0));
            if forfeit > 0.0 {
                let _ = self.ex.charge(tr.account, self.pot, forfeit);
                forfeited_total += forfeit;
            }
            if let Some(slot) = self.round.slots.iter_mut().find(|s| s.trader == i) {
                slot.forfeit = forfeit;
            }
            forfeits.push(json!({"trader": tr.code, "forfeit": forfeit,
                                 "by": if busted { "bust" } else { "organizer" }}));
        }
        self.pot_forfeited += forfeited_total;
        let recipients: Vec<usize> = (0..self.traders.len())
            .filter(|&i| {
                let tr = &self.traders[i];
                tr.person() && tr.traded_this_round && !insider_traders.contains(&i)
            })
            .collect();
        let pot_before = round2(self.ex.cash(self.pot).unwrap_or(0.0));
        let (each, _) = score::pot_shares(pot_before, recipients.len());
        let to = if each > 0.0 { recipients.len() } else { 0 };
        if each > 0.0 {
            for &i in &recipients {
                let _ = self.ex.transfer(self.pot, self.traders[i].account, each);
            }
        }
        let paid = round2(each * to as f64);
        self.pot_paid += paid;
        let left = round2(self.ex.cash(self.pot).unwrap_or(0.0));

        for slot in &self.round.slots {
            if let (Some(bust), Some(choice)) = (&slot.bust, &slot.choice) {
                ctx.record(
                    "pt.bust",
                    json!({"round": round, "slot": slot.slot, "at_ms": bust.at_ms,
                           "company": choice.company, "event": OUTCOME_LIST[choice.event].key,
                           "ticks": bust.ticks.iter().map(|(at, p)| json!([at, p])).collect::<Vec<_>>(),
                           "forfeit": slot.forfeit}),
                    Visibility::Public,
                );
            }
        }
        ctx.record(
            "pt.reveal",
            json!({"round": round, "fair_end": fair_end, "jumps": outcomes.iter().map(|&o| OUTCOME_LIST[o].jump).collect::<Vec<_>>(),
                   "outcomes": outcomes.iter().map(|&o| OUTCOME_LIST[o].key).collect::<Vec<_>>(),
                   "applied": applied, "closes": closes, "settlements": settlements,
                   "forfeits": forfeits,
                   "insiders": self.round.slots.iter().map(|s| json!({
                       "slot": s.slot, "trader": self.traders[s.trader].code,
                       "profit": s.profit, "busted": s.bust.is_some(), "forfeit": s.forfeit,
                   })).collect::<Vec<_>>(),
                   "pot": {"paid": paid, "each": each, "to": to, "left": left}}),
            Visibility::Public,
        );

        let summary: Vec<String> = (0..COMPANIES)
            .filter(|&c| outcomes[c] != 0)
            .map(|c| {
                let pct = jump_pct(outcomes[c]);
                format!(
                    "{} {} {}{} %",
                    COMPANY_LIST[c].ticker,
                    OUTCOME_LIST[outcomes[c]].short.to_lowercase(),
                    if pct > 0 { "+" } else { "−" },
                    pct.abs()
                )
            })
            .collect();
        ctx.doc().event(
            DocEventDraft::new(
                "reveal",
                if summary.is_empty() {
                    format!("Round {round}: no insiders, no news.")
                } else {
                    format!("Round {round}: {}.", summary.join(", "))
                },
            )
            .data(json!({"round": round,
                         "outcomes": outcomes.iter().map(|&o| OUTCOME_LIST[o].key).collect::<Vec<_>>(),
                         "closes": closes})),
        );
        let best = self
            .seats
            .iter()
            .max_by(|a, b| {
                a.round_scores
                    .last()
                    .unwrap_or(&0.0)
                    .total_cmp(b.round_scores.last().unwrap_or(&0.0))
            })
            .map(|s| {
                (
                    s.id.clone(),
                    s.name.clone(),
                    *s.round_scores.last().unwrap_or(&0.0),
                )
            });
        if let Some((best_id, best_name, best_score)) = best {
            ctx.doc().event(
                DocEventDraft::new(
                    "round_scored",
                    format!(
                        "{best_name} reads round {round} best: {}{:.0}.",
                        if best_score >= 0.0 { "+" } else { "" },
                        best_score
                    ),
                )
                .seat(&best_id)
                .data(json!({"round": round, "scores": scores, "best": best_id})),
            );
        }
        if forfeited_total > 0.0 || paid > 0.0 {
            ctx.doc().event(
                DocEventDraft::new(
                    "pot_paid",
                    format!(
                        "{} forfeited: {} to each of {to} traders.",
                        money(forfeited_total),
                        money(each)
                    ),
                )
                .data(
                    json!({"round": round, "pot": round2(forfeited_total), "each": each, "to": to}),
                ),
            );
        }
        let mut point = vec![json!(t), json!(round)];
        point.extend(self.seats.iter().map(|s| json!(round2(s.score))));
        ctx.doc().append("scores", Value::Array(point));
        ctx.doc().append("pot", json!([t, left]));

        // The log the results and the audit read.
        let log = self.logs.last_mut().expect("a round was logged");
        log.outcomes = outcomes;
        log.pot_forfeited = forfeited_total;
        log.pot_paid = paid;
        log.slots = self
            .round
            .slots
            .iter()
            .filter_map(|s| {
                let choice = s.choice.as_ref()?;
                Some(SlotLog {
                    slot: s.slot,
                    code: self.traders[s.trader].code,
                    person: s.person,
                    style: s.style,
                    by: choice.by,
                    busted: s.bust.is_some(),
                    company: choice.company,
                    event: choice.event,
                    chosen_ms: choice.at_ms,
                })
            })
            .collect();
        self.round.revealed = Some(Revealed {
            outcomes,
            fair_end,
            closes,
            pot_each: each,
            pot_to: to,
        });
        let _ = rules;
        self.check_ledger(ctx, true);
    }

    // ---- The ledger -----------------------------------------------------------------------

    /// Cash sums to zero and the round's positions net to zero; with `record`, writes
    /// `pt.checks`.
    pub(crate) fn check_ledger(&mut self, ctx: &mut StageCtx, record: bool) {
        let cash: i128 = self
            .ex
            .account_ids()
            .iter()
            .map(|&a| self.ex.cash_units(a).unwrap_or(0))
            .sum();
        let nets: Vec<i64> = self
            .round
            .markets
            .iter()
            .map(|&m| {
                self.ex
                    .account_ids()
                    .iter()
                    .map(|&a| self.ex.position_lots(a, m).unwrap_or(0))
                    .sum()
            })
            .collect();
        let ok = cash == 0 && nets.iter().all(|&n| n == 0);
        self.ledger_ok &= ok;
        if record {
            let fees = self.ex.cash(self.ex.fee_account()).unwrap_or(0.0);
            ctx.record(
                "pt.checks",
                json!({"tick": self.ticks, "at_ms": self.now, "cash_sum": cash.to_string(),
                       "positions": nets, "pot": round2(self.ex.cash(self.pot).unwrap_or(0.0)),
                       "fees": round2(fees), "ok": ok}),
                Visibility::Admin,
            );
        }
    }

    // ---- The end --------------------------------------------------------------------------

    fn cancelled(&mut self, _ctx: &mut StageCtx) -> StageEnd {
        StageEnd::stopped()
    }

    fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        super::results::finish(self, ctx)
    }

    pub(crate) fn summary_kib(&self, seat: &Seat) -> String {
        kib(seat.bytes as u64)
    }
}

pub(crate) fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// `2,948.36`.
pub(crate) fn money(x: f64) -> String {
    let cents = (x * 100.0).round() as i64;
    let (sign, cents) = if cents < 0 {
        ("−", -cents)
    } else {
        ("", cents)
    };
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{sign}{grouped}.{:02}", cents % 100)
}

pub(crate) fn words(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven", "Twelve",
    ];
    WORDS
        .get(n)
        .map(|w| w.to_string())
        .unwrap_or_else(|| n.to_string())
}

/// Whether trader `code` is known; for the organizer's `forfeit`.
pub(crate) fn parse_code(value: &Value) -> Option<u32> {
    match value {
        Value::Number(n) => n.as_u64().map(|c| c as u32),
        Value::String(s) => s.trim_start_matches('#').parse().ok(),
        _ => None,
    }
}
