//! One call: the market, the auction, the executive and referee, the analysts and the crowd, on
//! a 250 ms tick of the show clock.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, FairRegime, MakerConfig, MarketConfig, MarketId,
    MarketKind, NoiseConfig, Order, Side,
};
use botshot_kit::chat::clean;
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::ledger::Ledger;
use botshot_kit::models::{CallResult, CallSpec, CallStatus, CallTag, Message, Pending, Role};
use botshot_kit::{
    Actor, DocEventDraft, ErrorCode, Flow, Incoming, Rng, StageCtx, StageEnd, Visibility,
};
use serde_json::{Value, json};

use super::agent::{self, Heard, SlotCue, TradeCue, View};
use super::auction::{self, Asker, Bid};
use super::entry::{self, Policy, signed, thousands};
use super::market::{self, Belief};
use super::settings::Rules;
use super::situations::{self, Drawn};
use super::{REFUSAL, V_MAX, V_MIN};

/// The tick of the show clock everything runs on.
pub(crate) const TICK_MS: u64 = 250;
/// How many calls a seat's document lists.
const CALLS_SHOWN: usize = 20;
/// How many fills a spectator's document lists.
const FILLS_SHOWN: usize = 10;
/// The house makers' notional at the level nearest the mid; each level further out adds half.
const MAKER_DEPTH: f64 = 1_500.0;
/// Failures in a row that mark a seat silent.
const SILENT_AFTER: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Phase {
    Briefing,
    Call,
    Closing,
    Reveal,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Briefing => "briefing",
            Self::Call => "call",
            Self::Closing => "closing",
            Self::Reveal => "reveal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Slot,
    Trade,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slot => "slot",
            Self::Trade => "trade",
        }
    }
}

pub(crate) struct InFlight {
    pub pending: Pending,
    pub started_ms: u64,
    pub slot: Option<u32>,
    /// The stage's pause count when the call started: a call that runs late across a pause is
    /// asked again rather than counted against the seat.
    pub pauses: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BidLog {
    pub slot: u32,
    pub amount: i64,
    pub question: String,
    pub won: bool,
}

pub(crate) struct SeatState {
    pub id: String,
    pub name: String,
    pub account: AccountId,
    pub brief: String,
    pub policy: Policy,
    pub house: Option<&'static str>,
    /// Bankroll at the start of the call, in hundredths.
    pub start_cents: i64,
    /// Out of the match: earlier, or under the bust floor at this call's start.
    pub out: bool,
    pub out_now: bool,
    pub target: f64,
    pub say: String,
    pub fails_in_row: u32,
    pub silent_calls: u32,
    pub slot_call: Option<InFlight>,
    /// The last slot this seat was asked to bid on: one call per slot, answered or not.
    pub asked_slot: u32,
    pub trade_call: Option<InFlight>,
    pub trade_again: bool,
    pub next_trade_ms: u64,
    /// Answer number → when it reached this seat's analyst.
    pub heard: BTreeMap<u32, u64>,
    pub bids: Vec<BidLog>,
    pub calls: VecDeque<(Purpose, u64, &'static str)>,
    pub won: u32,
    pub spent_cents: i64,
    pub refunds_cents: i64,
    pub last_position: i64,
    /// From the seat's carry: bids over the match before this call, and earlier results.
    pub match_bids_cents: i64,
    pub results: Vec<String>,
}

impl SeatState {
    pub fn live(&self) -> bool {
        !self.out
    }

    pub fn limit(&self, rules: &Rules) -> i64 {
        rules.max_position * self.policy.position_pct / 100
    }

    pub fn status(&self) -> &'static str {
        if self.out {
            "out"
        } else if self.fails_in_row >= SILENT_AFTER {
            "silent"
        } else {
            "ok"
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CrowdBid {
    pub slot: u32,
    pub amount: i64,
    pub question: String,
    pub status: &'static str,
}

pub(crate) struct Member {
    pub id: String,
    pub name: String,
    pub account: AccountId,
    pub start_cents: i64,
    pub bids: Vec<CrowdBid>,
    pub fills: VecDeque<Value>,
}

pub(crate) struct Slot {
    pub no: u32,
    pub closes_ms: u64,
    pub sealed: Vec<Bid>,
    pub closed: bool,
    pub skipped: bool,
    /// The bids as they stood at the close, for the public `auction` frame at the end.
    pub frame: Option<Value>,
}

/// A question won (or the house's), waiting for the executive.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Queued {
    pub slot: Option<u32>,
    pub asker: Asker,
    pub paid_cents: i64,
    pub question: String,
}

pub(crate) enum Step {
    Executive(Pending),
    Referee(Pending, String),
    /// Ready to release: the text, the outcome, whether the bid is refunded.
    Ready(String, &'static str, bool),
}

pub(crate) struct Pipeline {
    pub no: u32,
    pub q: Queued,
    pub attempt: u8,
    pub step: Step,
    pub reason: Option<String>,
    /// The stage's pause count when the step's call started.
    pub pauses: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Answer {
    pub no: u32,
    pub slot: Option<u32>,
    pub asker: Asker,
    pub paid_cents: i64,
    pub question: String,
    pub answer: String,
    pub outcome: &'static str,
    pub released_ms: u64,
    pub field_ms: u64,
    pub field_done: bool,
    pub price_at_release: f64,
    pub refunded: bool,
    /// The mid's largest move within the embargo after release, signed.
    pub max_move: f64,
}

pub(crate) struct RefereeLog {
    pub no: u32,
    pub attempt: u8,
    pub verdict: String,
    pub reason: String,
    pub draft: String,
}

/// The match's books, carried from call to call.
#[derive(Debug, Clone, Default)]
pub(crate) struct Books {
    /// `seat:<id>` and `crowd:<id>` in hundredths.
    pub ledger: Ledger,
    /// The house's takings over the match (maker results and pots), in hundredths; may be below
    /// zero, which a ledger account cannot be.
    pub house: i64,
    /// Every credit put into the match: starting bankrolls and the crowd's starting balances.
    pub issued: i64,
    pub used: BTreeSet<String>,
    pub used_names: BTreeSet<String>,
}

impl Books {
    fn read(carry: &Value) -> Self {
        Self {
            ledger: serde_json::from_value(carry["ledger"].clone()).unwrap_or_default(),
            house: carry["house"].as_i64().unwrap_or(0),
            issued: carry["issued"].as_i64().unwrap_or(0),
            used: serde_json::from_value(carry["used"].clone()).unwrap_or_default(),
            used_names: serde_json::from_value(carry["used_names"].clone()).unwrap_or_default(),
        }
    }

    pub fn json(&self) -> Value {
        json!({"ledger": self.ledger, "house": self.house, "issued": self.issued,
               "used": self.used, "used_names": self.used_names})
    }
}

pub(crate) struct Stage {
    pub rules: Rules,
    pub call_no: u32,
    pub calls: u32,
    pub house_rules: String,
    pub drawn: Drawn,
    pub commitment: Commitment,
    pub opening: Opening,
    pub ex: Exchange,
    pub market: MarketId,
    pub pot: AccountId,
    pub house_acct: AccountId,
    pub lo: f64,
    pub hi: f64,
    pub belief: Belief,
    pub flow: f64,
    pub seats: Vec<SeatState>,
    pub crowd: BTreeMap<String, Member>,
    pub books: Books,
    pub slots: Vec<Slot>,
    pub queue: VecDeque<Queued>,
    pub pipeline: Option<Pipeline>,
    pub answers: Vec<Answer>,
    pub referee: Vec<RefereeLog>,
    pub house_q: usize,
    pub phase: Phase,
    pub now_ms: u64,
    pub call_end_ms: u64,
    pub seeds: Rng,
    pub mids: VecDeque<(u64, f64)>,
    pub last_series_ms: Option<u64>,
    pub last_second_ms: Option<u64>,
    pub blocked: u32,
    pub pot_cents_paid: i64,
    pub pot_to_house: i64,
    pub last_before_reveal: Option<f64>,
    pub settled: bool,
    pub ledger_check: Option<Value>,
    pub dropped_refunds: i64,
    pub bid_seq: u64,
    pub volume: f64,
    /// Each seat's position when trading stopped, before settlement.
    pub final_positions: BTreeMap<String, i64>,
    /// The house's takings for this call are in `books.house` (set by `finish`), so the ledger no
    /// longer adds the house accounts on top.
    pub house_booked: bool,
    pub done: bool,
}

fn ms_text(ms: u64) -> String {
    format!("{} s", ms.div_ceil(1000))
}

/// `Revenue came in…` as `revenue came in…`, to run on from a colon.
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    stage.start(ctx);
    let mut next = TICK_MS;
    loop {
        if ctx.wait_until(next) == Flow::Stop {
            stage.cancelled(ctx);
            return StageEnd::stopped();
        }
        for action in ctx.actions() {
            stage.act(ctx, action);
        }
        if ctx.clock_ms() < next {
            continue;
        }
        stage.tick(ctx, next);
        next += TICK_MS;
        ctx.publish();
        if stage.done {
            break;
        }
    }
    stage.finish(ctx)
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let call_no = ctx.stage() + 1;
        let mut books = Books::read(ctx.match_carry());
        let drawn = situations::draw(
            situations::bank(),
            situations::names(),
            rules.kind_for(ctx.stage()),
            &books.used,
            &books.used_names,
            &mut ctx.rng(&format!("situation/{call_no}")),
        );
        let (commitment, opening) = situations::commit(
            &drawn,
            ctx.rng(&format!("commit/{call_no}")).next_u64(),
            call_no,
        );
        let open = drawn.open;
        let lo = (open * V_MIN * 100.0).floor() / 100.0;
        let hi = (open * V_MAX * 100.0).ceil() / 100.0;
        let mut ex = Exchange::new(ctx.rng("exchange").next_u64());
        let mut cfg = MarketConfig::spot(&drawn.situation.ticker, open);
        // The game is the only margin rule: the worst case over every true value.
        cfg.kind = MarketKind::Spot {
            initial_margin: 0.0,
        };
        cfg.tick_size = 0.01;
        cfg.lot_size = 1.0;
        cfg.regime = FairRegime::still();
        cfg.noise = NoiseConfig::off();
        cfg.makers = MakerConfig {
            depth: (0..10)
                .map(|i| MAKER_DEPTH * (1.0 + 0.5 * f64::from(i)))
                .collect(),
            ..MakerConfig::default()
        };
        let market = ex
            .add_market(cfg)
            .expect("the market configuration is valid");
        let pot = ex
            .open_account(AccountConfig::new(0.0))
            .expect("the pot opens");
        let house_acct = ex
            .open_account(AccountConfig::new(0.0))
            .expect("the house opens");
        let house_rules = agent::house_rules(rules.embargo_ms / 1000, rules.min_bid);
        let bust_floor = rules.start_bankroll * 100 * rules.bust_floor_pct / 100;
        let mut seats = Vec::new();
        for seat in ctx.seats().iter().filter(|seat| seat.entry.is_some()) {
            let Some((brief, policy, house)) = seat.entry.as_ref().and_then(entry::resolve) else {
                continue;
            };
            let key = format!("seat:{}", seat.id);
            let carried = seat.carry["bankroll"].as_i64();
            let start_cents = match carried {
                Some(cents) => cents,
                None => {
                    let cents = rules.start_bankroll * 100;
                    let _ = books.ledger.mint(&key, cents, "starting bankroll");
                    books.issued += cents;
                    cents
                }
            };
            let out_now = !seat.eliminated && start_cents < bust_floor;
            let account = ex
                .open_account(AccountConfig::new(market::credits(start_cents)))
                .expect("a seat's account opens");
            seats.push(SeatState {
                id: seat.id.clone(),
                name: seat.name.clone(),
                account,
                brief,
                policy,
                house: house.map(|h| h.id),
                start_cents,
                out: seat.eliminated || out_now,
                out_now,
                target: 0.0,
                say: String::new(),
                fails_in_row: 0,
                silent_calls: 0,
                slot_call: None,
                asked_slot: 0,
                trade_call: None,
                trade_again: false,
                next_trade_ms: rules.briefing_ms,
                heard: BTreeMap::new(),
                bids: Vec::new(),
                calls: VecDeque::new(),
                won: 0,
                spent_cents: 0,
                refunds_cents: 0,
                last_position: 0,
                match_bids_cents: seat.carry["bids"].as_i64().unwrap_or(0),
                results: serde_json::from_value(seat.carry["results"].clone()).unwrap_or_default(),
            });
        }
        let slots = (1..=rules.slots())
            .map(|k| Slot {
                no: k,
                closes_ms: rules.slot_close_ms(k),
                sealed: Vec::new(),
                closed: false,
                skipped: false,
                frame: None,
            })
            .collect();
        let belief = Belief::new(open, rules.belief_impact_bps, lo, hi, ctx.rng("belief"));
        // The makers quote once so the briefing shows a book; nobody may trade until the call.
        ex.step();
        let call_end_ms = rules.briefing_ms + rules.qa_ms();
        Self {
            call_no,
            calls: rules.calls,
            house_rules,
            drawn,
            commitment,
            opening,
            ex,
            market,
            pot,
            house_acct,
            lo,
            hi,
            belief,
            flow: 0.0,
            seats,
            crowd: BTreeMap::new(),
            books,
            slots,
            queue: VecDeque::new(),
            pipeline: None,
            answers: Vec::new(),
            referee: Vec::new(),
            house_q: 0,
            phase: Phase::Briefing,
            now_ms: 0,
            call_end_ms,
            seeds: ctx.rng("calls"),
            mids: VecDeque::from([(0, open)]),
            last_series_ms: None,
            last_second_ms: None,
            blocked: 0,
            pot_cents_paid: 0,
            pot_to_house: 0,
            last_before_reveal: None,
            settled: false,
            ledger_check: None,
            dropped_refunds: 0,
            bid_seq: 0,
            volume: 0.0,
            final_positions: BTreeMap::new(),
            house_booked: false,
            done: false,
            rules,
        }
    }

    // ---- Reads ---------------------------------------------------------------------------------

    pub fn closing_end_ms(&self) -> u64 {
        self.call_end_ms + self.rules.closing_ms
    }

    pub fn reveal_end_ms(&self) -> u64 {
        self.closing_end_ms() + self.rules.reveal_ms
    }

    pub fn trading(&self) -> bool {
        matches!(self.phase, Phase::Call | Phase::Closing)
    }

    pub fn mid(&self) -> f64 {
        if self.settled {
            return self.drawn.v;
        }
        self.ex.mid(self.market).unwrap_or(self.belief.value)
    }

    pub fn cash(&self, account: AccountId) -> f64 {
        self.ex.cash(account).unwrap_or(0.0)
    }

    pub fn position(&self, account: AccountId) -> f64 {
        self.ex.position(account, self.market).unwrap_or(0.0)
    }

    /// An account's value at the mid (at V once settled).
    pub fn value(&self, account: AccountId) -> f64 {
        market::value_at(self.cash(account), self.position(account), self.mid())
    }

    pub fn cash_cents(&self, account: AccountId) -> i64 {
        market::cents(self.ex.cash_units(account).unwrap_or(0))
    }

    /// The largest bid a seat may make now: its share of the bankroll and what it can pay.
    pub fn seat_max_bid(&self, seat: usize) -> i64 {
        let s = &self.seats[seat];
        let cap = s.start_cents * s.policy.max_bid_pct / 100 / 100;
        let payable = market::max_payment(
            self.cash(s.account),
            self.position(s.account),
            self.lo,
            self.hi,
        );
        cap.min(payable.floor() as i64).max(0)
    }

    pub fn slot_open(&self) -> Option<&Slot> {
        if self.phase != Phase::Call {
            return None;
        }
        self.slots
            .iter()
            .find(|slot| !slot.closed && !slot.skipped && slot.closes_ms > self.now_ms)
    }

    fn mid_ago(&self, back_ms: u64) -> f64 {
        let at = self.now_ms.saturating_sub(back_ms);
        self.mids
            .iter()
            .rev()
            .find(|(t, _)| *t <= at)
            .or(self.mids.front())
            .map_or(self.drawn.open, |(_, m)| *m)
    }

    fn seat_index(&self, id: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.id == id)
    }

    // ---- Start ---------------------------------------------------------------------------------

    fn start(&mut self, ctx: &mut StageCtx) {
        let call = self.call_no;
        ctx.record(
            "situation_commit",
            json!({"call": call, "digest": self.commitment.digest}),
            Visibility::Public,
        );
        let s = &self.drawn.situation;
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!(
                    "Call {call} of {}: {} ({}) opens at {:.2}",
                    self.calls, s.company, s.ticker, self.drawn.open
                ),
            )
            .data(
                json!({"call": call, "company": s.company, "ticker": s.ticker,
                         "commit": self.commitment.digest}),
            ),
        );
        for i in 0..self.seats.len() {
            if self.seats[i].out_now {
                let (id, name, bankroll) = (
                    self.seats[i].id.clone(),
                    self.seats[i].name.clone(),
                    self.seats[i].start_cents,
                );
                ctx.doc().event(
                    DocEventDraft::new(
                        "eliminated",
                        format!("{name} is out with {}", thousands(bankroll / 100)),
                    )
                    .seat(&id)
                    .data(json!({"seat_id": id, "bankroll": market::credits(bankroll)})),
                );
            }
        }
        self.join_crowd(ctx);
        self.series(ctx, true);
        self.show(ctx);
        ctx.publish();
    }

    /// Opens an account for everyone in the crowd who has none yet: the balance they carried, or
    /// a starting balance the first time.
    fn join_crowd(&mut self, ctx: &mut StageCtx) {
        for spectator in ctx.spectators() {
            if self.crowd.contains_key(&spectator.id) {
                continue;
            }
            let key = format!("crowd:{}", spectator.id);
            let funded = self.books.ledger.balances().contains_key(&key);
            if !funded {
                let cents = self.rules.crowd_balance * 100;
                if cents > 0 {
                    let _ = self.books.ledger.mint(&key, cents, "crowd balance");
                    self.books.issued += cents;
                } else {
                    // Seen, with nothing to give: a zero entry so it is never funded later.
                    let _ = self.books.ledger.mint(&key, 1, "crowd seen");
                    let _ = self.books.ledger.burn(&key, 1, "crowd seen");
                }
            }
            let start_cents = self.books.ledger.balance(&key);
            let account = self
                .ex
                .open_account(AccountConfig::new(market::credits(start_cents)))
                .expect("a spectator's account opens");
            self.crowd.insert(
                spectator.id.clone(),
                Member {
                    id: spectator.id.clone(),
                    name: spectator.name.clone(),
                    account,
                    start_cents,
                    bids: Vec::new(),
                    fills: VecDeque::new(),
                },
            );
        }
    }

    // ---- The tick ------------------------------------------------------------------------------

    fn tick(&mut self, ctx: &mut StageCtx, now: u64) {
        self.now_ms = now;
        if self.phase == Phase::Briefing && now >= self.rules.briefing_ms {
            self.phase = Phase::Call;
            for seat in &mut self.seats {
                seat.next_trade_ms = now;
            }
            self.open_slot_calls(ctx);
        }
        if self.phase == Phase::Call && now >= self.call_end_ms {
            self.close_due_slots(ctx);
            self.phase = Phase::Closing;
        }
        if self.phase == Phase::Closing && now >= self.closing_end_ms() {
            self.reveal(ctx);
        }
        if self.phase == Phase::Reveal {
            if now >= self.reveal_end_ms() {
                self.done = true;
            }
            self.series(ctx, false);
            self.show(ctx);
            return;
        }
        if now.is_multiple_of(1000) {
            self.join_crowd(ctx);
        }
        // 2. Finished model calls.
        self.collect_analysts(ctx);
        self.collect_pipeline(ctx);
        if self.trading() {
            // 3. Seats step toward their targets; 4. the market moves.
            self.work_targets(ctx);
            let flow = std::mem::take(&mut self.flow);
            let belief = self.belief.step(flow, TICK_MS);
            let next = self.ex.current_step() + 1;
            let _ = self
                .ex
                .schedule(self.market, next, Event::SetFair { value: belief });
            self.ex.step();
            let mid = self.mid();
            self.mids.push_back((now, mid));
            while self.mids.len() > 2 && self.mids[1].0 + 70_000 <= now {
                self.mids.pop_front();
            }
            for answer in &mut self.answers {
                if now <= answer.released_ms + self.rules.embargo_ms
                    && answer.price_at_release > 0.0
                {
                    let moved = mid / answer.price_at_release - 1.0;
                    if moved.abs() > answer.max_move.abs() {
                        answer.max_move = moved;
                    }
                }
            }
        }
        // 5. A slot closes; its question joins the queue.
        if self.phase == Phase::Call {
            self.close_due_slots(ctx);
        }
        // 6. Answers released and embargoes lifted.
        self.release(ctx);
        // 7. Scheduled calls.
        self.start_executive(ctx);
        if self.trading() {
            self.start_trade_calls(ctx);
        }
        // 8. The document.
        self.series(ctx, false);
        self.show(ctx);
    }

    // ---- The auction ---------------------------------------------------------------------------

    /// Starts every seat's slot call for the slot that just opened.
    fn open_slot_calls(&mut self, ctx: &mut StageCtx) {
        let Some(slot) = self.slot_open().map(|s| s.no) else {
            return;
        };
        for seat in 0..self.seats.len() {
            let s = &self.seats[seat];
            if !s.live()
                || s.policy.max_bid_pct == 0
                || s.slot_call.is_some()
                || s.asked_slot >= slot
            {
                continue;
            }
            self.seats[seat].asked_slot = slot;
            self.start_analyst(ctx, seat, Purpose::Slot, Some(slot));
        }
    }

    fn close_due_slots(&mut self, ctx: &mut StageCtx) {
        loop {
            let due = self.slots.iter().position(|slot| {
                !slot.closed
                    && !slot.skipped
                    && (slot.closes_ms <= self.now_ms || self.now_ms >= self.call_end_ms)
            });
            let Some(index) = due else { break };
            if self.slots[index].closes_ms > self.now_ms && self.now_ms >= self.call_end_ms {
                // `end_call` cut the call short: the open slot closes now, later ones never open.
                let opened = self.slots[index].closes_ms <= self.now_ms + self.rules.slot_every_ms;
                if !opened {
                    self.slots[index].skipped = true;
                    continue;
                }
            }
            self.close_slot(ctx, index);
        }
        if self.phase == Phase::Call && self.now_ms < self.call_end_ms {
            self.open_slot_calls(ctx);
        }
    }

    fn close_slot(&mut self, ctx: &mut StageCtx, index: usize) {
        let no = self.slots[index].no;
        self.slots[index].closed = true;
        // A seat's slot call that has not answered by the close is no bid.
        for seat in 0..self.seats.len() {
            if self.seats[seat]
                .slot_call
                .as_ref()
                .is_some_and(|c| c.slot == Some(no))
            {
                let call = self.seats[seat].slot_call.take().expect("a slot call");
                self.log_call(seat, Purpose::Slot, call.started_ms, "late");
            }
        }
        // Bids that can no longer be paid are refused at the close.
        let mut bids = std::mem::take(&mut self.slots[index].sealed);
        bids.retain(|bid| {
            let account = match &bid.who {
                Asker::Seat { id, .. } => self.seat_index(id).map(|i| self.seats[i].account),
                Asker::Spectator { id, .. } => self.crowd.get(id).map(|m| m.account),
                Asker::House => None,
            };
            account.is_some_and(|a| {
                market::max_payment(self.cash(a), self.position(a), self.lo, self.hi) + 1e-9
                    >= bid.amount as f64
            })
        });
        bids.sort_by_key(|bid| bid.seq);
        let mut rng = ctx.rng(&format!("tie/{}/{no}", self.call_no));
        let outcome = auction::decide(&bids, &mut rng);
        let frame = json!({
            "slot": no,
            "bids": bids.iter().map(Bid::json).collect::<Vec<_>>(),
            "winner": outcome.winner.map(|w| bids[w].who.json()),
            "tie_draw": outcome.tie.as_ref().map(|(tied, pick)| json!({
                "tied": tied.iter().map(|&i| bids[i].who.json()).collect::<Vec<_>>(),
                "chosen": bids[*pick].who.json(),
            })),
        });
        ctx.record("auction", frame.clone(), Visibility::Admin);
        self.slots[index].frame = Some(frame);
        self.slots[index].sealed = bids.clone();
        let now = self.now_ms;
        match outcome.winner {
            Some(w) => {
                let bid = bids[w].clone();
                let account = match &bid.who {
                    Asker::Seat { id, .. } => {
                        self.seats[self.seat_index(id).expect("a seat")].account
                    }
                    Asker::Spectator { id, .. } => self.crowd[id].account,
                    Asker::House => self.house_acct,
                };
                let cents = bid.amount * 100;
                let _ = self.ex.charge(account, self.pot, market::credits(cents));
                self.pot_cents_paid += cents;
                for b in &bids {
                    let won = b.seq == bid.seq;
                    match &b.who {
                        Asker::Seat { id, .. } => {
                            let i = self.seat_index(id).expect("a seat");
                            if let Some(log) = self.seats[i].bids.iter_mut().find(|l| l.slot == no)
                            {
                                log.won = won;
                            }
                            if won {
                                self.seats[i].won += 1;
                                self.seats[i].spent_cents += cents;
                            }
                        }
                        Asker::Spectator { id, .. } => {
                            if let Some(m) = self.crowd.get_mut(id)
                                && let Some(log) = m.bids.iter_mut().find(|l| l.slot == no)
                            {
                                log.status = if won { "won" } else { "lost" };
                            }
                        }
                        Asker::House => {}
                    }
                }
                ctx.doc().event(
                    DocEventDraft::new(
                        "slot_won",
                        format!(
                            "{} wins slot {no} for {}{}",
                            bid.who.name(),
                            thousands(bid.amount),
                            match outcome.second {
                                Some(second) => format!(
                                    " (2nd: {}, {} bidders)",
                                    thousands(second),
                                    bids.len()
                                ),
                                None => " (the only bidder)".into(),
                            }
                        ),
                    )
                    .data(json!({"slot": no, "asker": bid.who.json(), "amount": bid.amount,
                                 "bidders": bids.len(), "second": outcome.second})),
                );
                ctx.doc().append(
                    "auction",
                    json!([now, no, bid.amount, bids.len(), bid.who.kind()]),
                );
                self.queue.push_back(Queued {
                    slot: Some(no),
                    asker: bid.who.clone(),
                    paid_cents: cents,
                    question: bid.question.clone(),
                });
            }
            None => {
                ctx.doc().event(
                    DocEventDraft::new(
                        "slot_house",
                        format!("No bids for slot {no}; the house asks"),
                    )
                    .data(json!({"slot": no})),
                );
                ctx.doc().append("auction", json!([now, no, 0, 0, "house"]));
                let question = self.house_question();
                self.queue.push_back(Queued {
                    slot: Some(no),
                    asker: Asker::House,
                    paid_cents: 0,
                    question,
                });
            }
        }
        // Crowd bids on a slot that closed without them winning are lost; nothing was charged.
        for member in self.crowd.values_mut() {
            for log in &mut member.bids {
                if log.slot == no && log.status == "sealed" {
                    log.status = "lost";
                }
            }
        }
    }

    fn house_question(&mut self) -> String {
        let listed = &self.drawn.situation.house;
        let i = self.house_q;
        self.house_q += 1;
        if i < listed.len() {
            listed[i].clone()
        } else {
            let generic = &agent::HOUSE_QUESTIONS;
            generic[(i - listed.len()) % generic.len()].to_string()
        }
    }

    // ---- The executive and the referee ---------------------------------------------------------

    fn start_executive(&mut self, ctx: &mut StageCtx) {
        if self.pipeline.is_some() || !self.trading() {
            return;
        }
        let Some(q) = self.queue.pop_front() else {
            return;
        };
        let no = self.answers.len() as u32 + 1;
        ctx.doc().event(
            DocEventDraft::new(
                "question",
                format!("{} asks: \"{}\"", q.asker.name(), q.question),
            )
            .data(json!({"no": no, "asker": q.asker.json(), "text": q.question})),
        );
        let pending = self.call_executive(ctx, &q, None);
        self.pipeline = Some(Pipeline {
            no,
            q,
            attempt: 1,
            step: Step::Executive(pending),
            reason: None,
            pauses: ctx.pauses(),
        });
    }

    fn transcript(&self) -> Vec<(String, String, String)> {
        self.answers
            .iter()
            .map(|a| {
                (
                    a.asker.name().to_string(),
                    a.question.clone(),
                    a.answer.clone(),
                )
            })
            .collect()
    }

    fn call_executive(&mut self, ctx: &mut StageCtx, q: &Queued, reason: Option<&str>) -> Pending {
        let s = &self.drawn.situation;
        let spec = CallSpec {
            model: self.rules.executive_model.clone(),
            system: agent::executive_system(s),
            messages: vec![Message {
                role: Role::User,
                content: agent::executive_user(
                    &self.transcript(),
                    q.asker.name(),
                    &q.question,
                    reason,
                ),
            }],
            schema: Some(agent::executive_schema()),
            schema_name: "earnings_call_answer".into(),
            max_tokens: agent::MAX_TOKENS,
            temperature: agent::TEMPERATURE,
            seed: self.seeds.next_u64(),
            deadline: Duration::from_millis(self.rules.executive_deadline_ms),
            offline: Some(agent::executive_offline(
                s.kind(),
                s.hints.clone(),
                q.question.clone(),
            )),
            tag: CallTag {
                seat_id: None,
                purpose: "executive".into(),
            },
        };
        ctx.models().start(spec)
    }

    fn call_referee(&mut self, ctx: &mut StageCtx, question: &str, draft: &str) -> Pending {
        let spec = CallSpec {
            model: self.rules.referee_model.clone(),
            system: agent::referee_system(),
            messages: vec![Message {
                role: Role::User,
                content: agent::referee_user(&self.drawn.situation, question, draft),
            }],
            schema: Some(agent::referee_schema()),
            schema_name: "earnings_call_verdict".into(),
            max_tokens: agent::MAX_TOKENS,
            temperature: agent::TEMPERATURE,
            seed: self.seeds.next_u64(),
            deadline: Duration::from_millis(self.rules.executive_deadline_ms),
            offline: Some(agent::referee_offline()),
            tag: CallTag {
                seat_id: None,
                purpose: "referee".into(),
            },
        };
        ctx.models().start(spec)
    }

    /// Moves the answer in progress on as far as its finished calls allow.
    fn collect_pipeline(&mut self, ctx: &mut StageCtx) {
        loop {
            let Some(mut p) = self.pipeline.take() else {
                return;
            };
            let advanced = match &mut p.step {
                Step::Ready(..) => {
                    self.pipeline = Some(p);
                    return;
                }
                Step::Executive(pending) => match pending.try_take() {
                    None => false,
                    // Late only because the stage was held: asked again, not a failed attempt.
                    Some(result)
                        if result.status == CallStatus::Late && ctx.pauses() > p.pauses =>
                    {
                        let q = p.q.clone();
                        let reason = p.reason.clone();
                        p.step = Step::Executive(self.call_executive(ctx, &q, reason.as_deref()));
                        p.pauses = ctx.pauses();
                        true
                    }
                    Some(result) => {
                        let draft = (result.status == CallStatus::Ok)
                            .then(|| {
                                result
                                    .json
                                    .as_ref()
                                    .and_then(|j| j["answer"].as_str())
                                    .map(|a| clean(a, agent::ANSWER_MAX))
                            })
                            .flatten()
                            .filter(|a| !a.is_empty());
                        match draft {
                            // The executive chose the fixed refusal itself: it is where a
                            // blocked answer ends anyway, and referees were seen calling it a
                            // leak. The bid is kept, as for any refusal.
                            Some(draft) if draft == REFUSAL => {
                                ctx.record(
                                    "referee",
                                    json!({"no": p.no, "attempt": p.attempt, "verdict": "pass",
                                           "reason": "the draft is the fixed refusal; not checked",
                                           "draft": draft}),
                                    Visibility::Admin,
                                );
                                p.step = Step::Ready(draft, "refusal", false);
                            }
                            Some(draft) => {
                                let pending = self.call_referee(ctx, &p.q.question, &draft);
                                p.step = Step::Referee(pending, draft);
                                p.pauses = ctx.pauses();
                            }
                            None => {
                                let why = match result.status {
                                    CallStatus::Late => "no answer arrived in time",
                                    CallStatus::Failed => "the answer could not be fetched",
                                    _ => "the answer could not be read",
                                };
                                self.failed_attempt(ctx, &mut p, why.to_string(), true);
                            }
                        }
                        true
                    }
                },
                Step::Referee(pending, draft) => match pending.try_take() {
                    None => false,
                    Some(result)
                        if result.status == CallStatus::Late && ctx.pauses() > p.pauses =>
                    {
                        let draft = draft.clone();
                        let question = p.q.question.clone();
                        p.step = Step::Referee(self.call_referee(ctx, &question, &draft), draft);
                        p.pauses = ctx.pauses();
                        true
                    }
                    Some(result) => {
                        let draft = draft.clone();
                        let verdict = (result.status == CallStatus::Ok)
                            .then(|| result.json.clone())
                            .flatten();
                        let judged = verdict.is_some();
                        let (verdict, reason) = match &verdict {
                            Some(v) => (
                                v["verdict"].as_str().unwrap_or("false").to_string(),
                                clean(v["reason"].as_str().unwrap_or(""), agent::REASON_MAX),
                            ),
                            None => (
                                "false".to_string(),
                                format!("the referee's call was {}", status_word(&result)),
                            ),
                        };
                        ctx.record(
                            "referee",
                            json!({"no": p.no, "attempt": p.attempt, "verdict": verdict,
                                   "reason": reason, "draft": draft}),
                            Visibility::Admin,
                        );
                        self.referee.push(RefereeLog {
                            no: p.no,
                            attempt: p.attempt,
                            verdict: verdict.clone(),
                            reason: reason.clone(),
                            draft: draft.clone(),
                        });
                        if verdict == "pass" {
                            let outcome = if p.attempt == 1 { "pass" } else { "retry_pass" };
                            p.step = Step::Ready(draft, outcome, false);
                        } else {
                            self.blocked += 1;
                            // A draft the referee never ruled on is held back all the same, but the
                            // room is not told it was judged false.
                            let text = match (judged, p.attempt == 1) {
                                (true, true) => {
                                    "The referee stopped an answer; the executive tries again"
                                }
                                (true, false) => {
                                    "The referee stopped an answer again; the executive declines"
                                }
                                (false, true) => {
                                    "The referee gave no ruling on an answer; the executive tries again"
                                }
                                (false, false) => {
                                    "The referee gave no ruling again; the executive declines"
                                }
                            };
                            ctx.doc().event(
                                DocEventDraft::new("blocked", text).data(
                                    json!({"no": p.no, "attempt": p.attempt, "judged": judged}),
                                ),
                            );
                            let why = if reason.is_empty() {
                                verdict.clone()
                            } else {
                                reason
                            };
                            self.failed_attempt(ctx, &mut p, why, false);
                        }
                        true
                    }
                },
            };
            self.pipeline = Some(p);
            if !advanced {
                return;
            }
        }
    }

    /// One attempt failed: the executive tries once more, or the refusal is released.
    fn failed_attempt(
        &mut self,
        ctx: &mut StageCtx,
        p: &mut Pipeline,
        reason: String,
        executive: bool,
    ) {
        if p.attempt == 1 {
            p.attempt = 2;
            p.reason = Some(reason.clone());
            let q = p.q.clone();
            let pending = self.call_executive(ctx, &q, Some(&reason));
            p.step = Step::Executive(pending);
            p.pauses = ctx.pauses();
        } else {
            p.step = Step::Ready(REFUSAL.to_string(), "refusal", executive);
        }
    }

    // ---- Release and the embargo ---------------------------------------------------------------

    fn release(&mut self, ctx: &mut StageCtx) {
        let ready = matches!(
            self.pipeline.as_ref().map(|p| &p.step),
            Some(Step::Ready(..))
        );
        if ready && self.trading() {
            let p = self.pipeline.take().expect("a pipeline");
            let Step::Ready(text, outcome, refund) = p.step else {
                unreachable!("checked above")
            };
            self.publish_answer(ctx, p.no, p.q, text, outcome, refund);
        }
        // Embargoes that run out now.
        let now = self.now_ms;
        let due: Vec<usize> = (0..self.answers.len())
            .filter(|&i| !self.answers[i].field_done && self.answers[i].field_ms <= now)
            .collect();
        for i in due {
            self.lift_embargo(ctx, i);
        }
    }

    fn publish_answer(
        &mut self,
        ctx: &mut StageCtx,
        no: u32,
        q: Queued,
        text: String,
        outcome: &'static str,
        refund: bool,
    ) {
        let now = self.now_ms;
        let mut refunded = false;
        if refund && q.paid_cents > 0 {
            refunded = self.refund(&q);
        }
        let field_ms = match q.asker {
            Asker::House => now,
            _ => now + self.rules.embargo_ms,
        };
        let price = self.mid();
        let answer = Answer {
            no,
            slot: q.slot,
            asker: q.asker.clone(),
            paid_cents: if refunded { 0 } else { q.paid_cents },
            question: q.question.clone(),
            answer: text,
            outcome,
            released_ms: now,
            field_ms,
            field_done: false,
            price_at_release: price,
            refunded,
            max_move: 0.0,
        };
        let name = q.asker.name().to_string();
        let event_text = match &q.asker {
            Asker::Seat { .. } => format!(
                "Answer {no} to {name} now; to the field in {}",
                ms_text(self.rules.embargo_ms)
            ),
            Asker::Spectator { .. } => format!(
                "Answer {no} to the crowd now; to the seats in {}",
                ms_text(self.rules.embargo_ms)
            ),
            Asker::House => format!("Answer {no} to everyone"),
        };
        ctx.doc()
            .event(DocEventDraft::new("answer", event_text).data(json!({
                "no": no, "outcome": outcome, "field_ms": field_ms, "refunded": refunded,
            })));
        ctx.doc().append("marks", json!([now, no, q.asker.kind()]));
        if let Some(seat_id) = q.asker.seat_id() {
            ctx.record(
                "release",
                json!({"no": no, "to": seat_id, "at_ms": now}),
                Visibility::Public,
            );
        }
        ctx.record(
            "release",
            json!({"no": no, "to": "public", "at_ms": now}),
            Visibility::Public,
        );
        self.answers.push(answer);
        if let Some(seat_id) = q.asker.seat_id().map(str::to_string)
            && let Some(i) = self.seat_index(&seat_id)
        {
            self.deliver(ctx, i, no);
        }
        if field_ms <= now {
            let i = self.answers.len() - 1;
            self.lift_embargo(ctx, i);
        }
    }

    fn refund(&mut self, q: &Queued) -> bool {
        let account = match &q.asker {
            Asker::Seat { id, .. } => self.seat_index(id).map(|i| self.seats[i].account),
            Asker::Spectator { id, .. } => self.crowd.get(id).map(|m| m.account),
            Asker::House => None,
        };
        let Some(account) = account else { return false };
        if self
            .ex
            .charge(self.pot, account, market::credits(q.paid_cents))
            .is_err()
        {
            return false;
        }
        self.pot_cents_paid -= q.paid_cents;
        if let Asker::Seat { id, .. } = &q.asker
            && let Some(i) = self.seat_index(id)
        {
            self.seats[i].refunds_cents += q.paid_cents;
        }
        true
    }

    fn lift_embargo(&mut self, ctx: &mut StageCtx, i: usize) {
        let (no, house, at) = {
            let a = &mut self.answers[i];
            a.field_done = true;
            (a.no, a.asker == Asker::House, a.field_ms)
        };
        ctx.record(
            "release",
            json!({"no": no, "to": "field", "at_ms": at}),
            Visibility::Public,
        );
        if !house {
            ctx.doc().event(
                DocEventDraft::new("embargo_lifted", format!("Answer {no} reaches the field"))
                    .data(json!({"no": no})),
            );
        }
        for seat in 0..self.seats.len() {
            if !self.seats[seat].heard.contains_key(&no) {
                self.deliver(ctx, seat, no);
            }
        }
    }

    /// The answer reaches a seat's analyst, which reacts with a trade call if its entry says so.
    fn deliver(&mut self, ctx: &mut StageCtx, seat: usize, no: u32) {
        let now = self.now_ms;
        self.seats[seat].heard.insert(no, now);
        if !self.seats[seat].live() || !self.seats[seat].policy.react || !self.trading() {
            return;
        }
        if self.seats[seat].trade_call.is_some() {
            self.seats[seat].trade_again = true;
        } else {
            self.start_analyst(ctx, seat, Purpose::Trade, None);
        }
    }

    // ---- Analysts ------------------------------------------------------------------------------

    /// What `seat` may be told now: only answers already released to it.
    pub fn view(&self, seat: usize) -> View {
        let s = &self.seats[seat];
        let mid = self.mid();
        let heard = self
            .answers
            .iter()
            .filter(|a| s.heard.get(&a.no).is_some_and(|&at| at <= self.now_ms))
            .map(|a| Heard {
                no: a.no,
                asker: a.asker.name().to_string(),
                mine: a.asker.seat_id() == Some(s.id.as_str()),
                question: a.question.clone(),
                answer: a.answer.clone(),
                price_at_release: a.price_at_release,
                price_now_move: if a.price_at_release > 0.0 {
                    mid / a.price_at_release - 1.0
                } else {
                    0.0
                },
            })
            .collect();
        // Questions already on their way, so a seat does not pay to ask one again: answered but
        // still embargoed from it, the one with the executive, and its own won or sealed ones.
        // The pending question is public; another seat's queued question is not.
        let mut waiting: Vec<String> = self
            .answers
            .iter()
            .filter(|a| s.heard.get(&a.no).is_none_or(|&at| at > self.now_ms))
            .map(|a| a.question.clone())
            .collect();
        waiting.extend(self.pipeline.as_ref().map(|p| p.q.question.clone()));
        waiting.extend(
            self.queue
                .iter()
                .filter(|q| q.asker.seat_id() == Some(s.id.as_str()))
                .map(|q| q.question.clone()),
        );
        for slot in self.slots.iter().filter(|o| !o.closed && !o.skipped) {
            waiting.extend(
                slot.sealed
                    .iter()
                    .filter(|b| b.who.seat_id() == Some(s.id.as_str()))
                    .map(|b| {
                        format!(
                            "{} (your sealed bid for slot {}, not yet decided)",
                            b.question, slot.no
                        )
                    }),
            );
        }
        let prices = (0..12).rev().map(|k| self.mid_ago(k * 5_000)).collect();
        let (phase_left, slot) = match self.phase {
            Phase::Briefing => (self.rules.briefing_ms.saturating_sub(self.now_ms), None),
            Phase::Call => (
                self.call_end_ms.saturating_sub(self.now_ms),
                self.slot_open().map(|slot| {
                    let left = self
                        .slots
                        .iter()
                        .filter(|o| o.no > slot.no && !o.skipped)
                        .count() as u32;
                    (slot.no, left)
                }),
            ),
            Phase::Closing => (self.closing_end_ms().saturating_sub(self.now_ms), None),
            Phase::Reveal => (0, None),
        };
        let sit = &self.drawn.situation;
        View {
            call_no: self.call_no,
            calls: self.calls,
            company: sit.company.clone(),
            ticker: sit.ticker.clone(),
            sector: sit.sector.clone(),
            profile: sit.profile.clone(),
            public: sit.public.clone(),
            open: self.drawn.open,
            phase: self.phase.as_str().into(),
            phase_left_ms: phase_left,
            heard,
            waiting,
            bankroll: self.value(s.account),
            cash: self.cash(s.account),
            position: self.position(s.account),
            limit: s.limit(&self.rules),
            target: s.target,
            mid,
            prices,
            slot,
            results: s.results.iter().rev().take(3).rev().cloned().collect(),
            min_bid: self.rules.min_bid,
            max_bid: self.seat_max_bid(seat),
            question_bytes: self.rules.question_bytes,
            embargo_s: self.rules.embargo_ms / 1000,
        }
    }

    fn start_analyst(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        purpose: Purpose,
        slot: Option<u32>,
    ) {
        let view = self.view(seat);
        let s = &self.seats[seat];
        let system = agent::system_prompt(&self.house_rules, &s.brief);
        let user = agent::render(&view, purpose.as_str());
        let (schema, offline, name) = match purpose {
            Purpose::Slot => (
                agent::slot_schema(self.rules.question_bytes),
                agent::slot_offline(SlotCue {
                    house: s.house,
                    min_bid: self.rules.min_bid,
                    max_bid: view.max_bid,
                }),
                "earnings_call_slot",
            ),
            Purpose::Trade => (
                agent::trade_schema(),
                agent::trade_offline(TradeCue {
                    house: s.house,
                    heard: view
                        .heard
                        .iter()
                        .map(|h| (h.question.clone(), h.answer.clone()))
                        .collect(),
                    since_last: view.heard.last().map(|h| h.price_now_move),
                }),
                "earnings_call_trade",
            ),
        };
        let spec = CallSpec {
            model: self.rules.analyst_model.clone(),
            system,
            messages: vec![Message {
                role: Role::User,
                content: user,
            }],
            schema: Some(schema),
            schema_name: name.into(),
            max_tokens: agent::MAX_TOKENS,
            temperature: agent::TEMPERATURE,
            seed: self.seeds.next_u64(),
            deadline: Duration::from_millis(self.rules.agent_deadline_ms),
            offline: Some(offline),
            tag: CallTag {
                seat_id: Some(s.id.clone()),
                purpose: purpose.as_str().into(),
            },
        };
        let pending = ctx.models().start(spec);
        let flight = InFlight {
            pending,
            started_ms: self.now_ms,
            slot,
            pauses: ctx.pauses(),
        };
        let s = &mut self.seats[seat];
        match purpose {
            Purpose::Slot => s.slot_call = Some(flight),
            Purpose::Trade => {
                s.trade_call = Some(flight);
                s.trade_again = false;
                s.next_trade_ms = self.now_ms + self.rules.trade_every_ms;
            }
        }
    }

    fn start_trade_calls(&mut self, ctx: &mut StageCtx) {
        for seat in 0..self.seats.len() {
            let s = &self.seats[seat];
            if !s.live() {
                continue;
            }
            if s.trade_call.is_some() {
                if self.now_ms >= s.next_trade_ms {
                    self.seats[seat].trade_again = true;
                }
                continue;
            }
            if s.trade_again || self.now_ms >= s.next_trade_ms {
                self.start_analyst(ctx, seat, Purpose::Trade, None);
            }
        }
    }

    fn log_call(&mut self, seat: usize, purpose: Purpose, at_ms: u64, status: &'static str) {
        let s = &mut self.seats[seat];
        s.calls.push_back((purpose, at_ms, status));
        while s.calls.len() > CALLS_SHOWN {
            s.calls.pop_front();
        }
        if status == "ok" {
            s.fails_in_row = 0;
        } else {
            s.fails_in_row += 1;
            s.silent_calls += 1;
        }
    }

    fn collect_analysts(&mut self, ctx: &mut StageCtx) {
        for seat in 0..self.seats.len() {
            let result = self.seats[seat]
                .slot_call
                .as_mut()
                .and_then(|c| c.pending.try_take());
            if let Some(result) = result {
                let call = self.seats[seat].slot_call.take().expect("a slot call");
                if result.status == CallStatus::Late && ctx.pauses() > call.pauses {
                    // Late only because the stage was held: asked again while the slot is open.
                    let open = self
                        .slots
                        .iter()
                        .any(|s| Some(s.no) == call.slot && !s.closed && !s.skipped);
                    if open && self.trading() {
                        self.start_analyst(ctx, seat, Purpose::Slot, call.slot);
                    }
                } else {
                    self.slot_answer(seat, call, result);
                }
            }
            let result = self.seats[seat]
                .trade_call
                .as_mut()
                .and_then(|c| c.pending.try_take());
            if let Some(result) = result {
                let call = self.seats[seat].trade_call.take().expect("a trade call");
                if result.status == CallStatus::Late && ctx.pauses() > call.pauses {
                    self.seats[seat].trade_again = true;
                } else {
                    self.trade_answer(ctx, seat, call, result);
                }
            }
        }
    }

    fn slot_answer(&mut self, seat: usize, call: InFlight, result: CallResult) {
        let status = status_word(&result);
        self.log_call(seat, Purpose::Slot, call.started_ms, status);
        let Some(no) = call.slot else { return };
        let open = self
            .slots
            .iter()
            .any(|s| s.no == no && !s.closed && !s.skipped);
        if status != "ok" || !open {
            return;
        }
        let json = result.json.unwrap_or(Value::Null);
        let asked = json["bid"].as_i64().unwrap_or(0);
        let question = auction::clean_question(
            json["question"].as_str().unwrap_or(""),
            self.rules.question_bytes,
        );
        let s = &self.seats[seat];
        let payable = market::max_payment(
            self.cash(s.account),
            self.position(s.account),
            self.lo,
            self.hi,
        );
        let Some(amount) = auction::seat_bid(
            asked,
            s.start_cents,
            s.policy.max_bid_pct,
            payable,
            self.rules.min_bid,
        ) else {
            return;
        };
        // A question empty after cleaning voids the bid.
        if question.is_empty() {
            return;
        }
        self.bid_seq += 1;
        let bid = Bid {
            who: Asker::Seat {
                id: s.id.clone(),
                name: s.name.clone(),
            },
            amount,
            question: question.clone(),
            seq: self.bid_seq,
        };
        if let Some(slot) = self.slots.iter_mut().find(|s| s.no == no) {
            slot.sealed.retain(|b| b.who != bid.who);
            slot.sealed.push(bid);
        }
        self.seats[seat].bids.push(BidLog {
            slot: no,
            amount,
            question,
            won: false,
        });
    }

    fn trade_answer(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        call: InFlight,
        result: CallResult,
    ) {
        let status = status_word(&result);
        self.log_call(seat, Purpose::Trade, call.started_ms, status);
        if status != "ok" || !self.trading() {
            return;
        }
        let json = result.json.unwrap_or(Value::Null);
        let Some(target) = json["target"].as_f64() else {
            return;
        };
        let say = clean(json["say"].as_str().unwrap_or(""), agent::SAY_MAX);
        let s = &mut self.seats[seat];
        s.target = target.clamp(-1.0, 1.0);
        // A line repeated word for word is not news on the timeline.
        if !say.is_empty() && say != s.say {
            s.say = say.clone();
            let (id, name) = (s.id.clone(), s.name.clone());
            ctx.doc().event(
                DocEventDraft::new("say", format!("{name}: \"{say}\""))
                    .seat(&id)
                    .data(json!({"seat_id": id, "text": say})),
            );
        }
    }

    // ---- Trading -------------------------------------------------------------------------------

    fn work_targets(&mut self, ctx: &mut StageCtx) {
        let mid = self.mid();
        for seat in 0..self.seats.len() {
            let s = &self.seats[seat];
            if !s.live() {
                continue;
            }
            let limit = s.limit(&self.rules);
            let want = (s.target * limit as f64).round() as i64;
            let pos = self.position(s.account).round() as i64;
            let gap = want - pos;
            if gap == 0 {
                continue;
            }
            let side = if gap > 0 { Side::Buy } else { Side::Sell };
            let price = market::limit_price(mid, side, market::SEAT_REACH, self.lo, self.hi);
            let q = market::max_qty(
                self.cash(s.account),
                self.position(s.account),
                side,
                price,
                gap.abs().min(market::SEAT_STEP),
                limit,
                self.lo,
                self.hi,
            );
            if q == 0 {
                continue;
            }
            let account = s.account;
            if let Ok(report) = self
                .ex
                .submit(account, Order::ioc(self.market, side, price, q as f64))
            {
                self.taker_flow(side, report.filled);
                if report.filled > 0.0 {
                    let id = self.seats[seat].id.clone();
                    ctx.record(
                        "fill",
                        json!({"seat_id": id, "side": side_word(side), "qty": report.filled,
                               "avg_price": report.avg_price}),
                        Visibility::Public,
                    );
                }
            }
        }
    }

    fn taker_flow(&mut self, side: Side, filled: f64) {
        self.volume += filled;
        self.flow += match side {
            Side::Buy => filled,
            Side::Sell => -filled,
        };
    }

    // ---- The reveal ----------------------------------------------------------------------------

    fn reveal(&mut self, ctx: &mut StageCtx) {
        self.phase = Phase::Reveal;
        self.last_before_reveal = Some(self.mid());
        // Anything still embargoed reaches the field now.
        for i in 0..self.answers.len() {
            if !self.answers[i].field_done {
                self.answers[i].field_ms = self.now_ms;
                self.lift_embargo(ctx, i);
            }
        }
        // A question still waiting for its answer is dropped and its bid returned.
        let mut dropped: Vec<Queued> = self.queue.drain(..).collect();
        if let Some(p) = self.pipeline.take() {
            dropped.insert(0, p.q);
        }
        for q in dropped {
            if q.paid_cents > 0 && self.refund(&q) {
                self.dropped_refunds += q.paid_cents;
            }
        }
        for seat in &mut self.seats {
            seat.slot_call = None;
            seat.trade_call = None;
        }
        self.final_positions = self
            .seats
            .iter()
            .map(|s| (s.id.clone(), self.position(s.account).round() as i64))
            .collect();
        let v = self.drawn.v;
        let accounts: Vec<Value> = self
            .seats
            .iter()
            .map(|s| (s.id.clone(), s.account))
            .chain(self.crowd.values().map(|m| (m.id.clone(), m.account)))
            .map(|(id, a)| {
                let (cash, pos) = (self.cash(a), self.position(a));
                json!({"id": id, "cash": round2(cash), "position": pos,
                       "value": round2(market::value_at(cash, pos, v))})
            })
            .collect();
        let _ = self.ex.halt(self.market);
        let settlement = self.ex.settle(self.market, v);
        self.settled = true;
        // The pot goes to the house (open question 1 of the page).
        let pot = self.cash_cents(self.pot);
        if pot > 0 {
            let _ = self
                .ex
                .charge(self.pot, self.house_acct, market::credits(pot));
        }
        self.pot_to_house = pot;
        ctx.record(
            "situation_open",
            json!({"call": self.call_no, "salt": self.opening.salt, "body": self.opening.value}),
            Visibility::Public,
        );
        ctx.record(
            "settlement",
            json!({"v": v, "accounts": accounts, "pot_to_house": market::credits(pot),
                   "payouts": settlement.map(|s| s.payouts.len()).unwrap_or(0)}),
            Visibility::Public,
        );
        let sit = &self.drawn.situation;
        let kind = sit.kind();
        ctx.doc().event(
            DocEventDraft::new(
                "truth",
                format!(
                    "The truth: {} {} settles at {v:.2}",
                    lower_first(&sit.hidden),
                    sit.ticker
                ),
            )
            .data(json!({"kind": kind.as_str(), "hidden": sit.hidden, "v": v})),
        );
    }

    /// The conservation check: seats, crowd, house and pot against every credit issued.
    pub fn ledger(&self) -> Value {
        let mid = self.mid();
        let value = |a: AccountId| market::value_at(self.cash(a), self.position(a), mid);
        let seats: f64 = self.seats.iter().map(|s| value(s.account)).sum();
        let crowd: f64 = self.crowd.values().map(|m| value(m.account)).sum();
        let pot = value(self.pot);
        let players: BTreeSet<AccountId> = self
            .seats
            .iter()
            .map(|s| s.account)
            .chain(self.crowd.values().map(|m| m.account))
            .chain([self.pot, self.ex.bank()])
            .collect();
        let house_now: f64 = self
            .ex
            .account_ids()
            .into_iter()
            .filter(|a| !players.contains(a))
            .map(value)
            .sum();
        let house =
            market::credits(self.books.house) + if self.house_booked { 0.0 } else { house_now };
        let total = seats + crowd + house + pot;
        let expected = market::credits(self.books.issued);
        json!({"seats": round2(seats), "crowd": round2(crowd), "house": round2(house),
               "pot": round2(pot), "total": round2(total), "expected": expected,
               "conserved": (total - expected).abs() < 0.005})
    }

    // ---- The end -------------------------------------------------------------------------------

    fn finish(mut self, ctx: &mut StageCtx) -> StageEnd {
        // Bankrolls and balances into the match's books, call by call.
        let reason = format!("call {}", self.call_no);
        let mut seat_cents = BTreeMap::new();
        for s in &self.seats {
            let now = self.cash_cents(s.account);
            let key = format!("seat:{}", s.id);
            set_balance(&mut self.books.ledger, &key, now, &reason);
            seat_cents.insert(s.id.clone(), now);
        }
        for m in self.crowd.values() {
            let now = self.cash_cents(m.account);
            let key = format!("crowd:{}", m.id);
            set_balance(&mut self.books.ledger, &key, now, &reason);
        }
        let players: BTreeSet<AccountId> = self
            .seats
            .iter()
            .map(|s| s.account)
            .chain(self.crowd.values().map(|m| m.account))
            .chain([self.pot, self.ex.bank()])
            .collect();
        let house_call: i64 = self
            .ex
            .account_ids()
            .into_iter()
            .filter(|a| !players.contains(a))
            .map(|a| self.cash_cents(a))
            .sum();
        self.books.house += house_call;
        self.house_booked = true;
        let pot = self.cash_cents(self.pot);
        let seats: i64 = self.seats.iter().map(|s| self.cash_cents(s.account)).sum();
        let crowd: i64 = self
            .crowd
            .values()
            .map(|m| self.cash_cents(m.account))
            .sum();
        let total = seats + crowd + self.books.house + pot;
        let conserved = total == self.books.issued
            && self.books.ledger.check().is_ok()
            && self.books.ledger.total() == seats + crowd;
        let check = json!({
            "seats": market::credits(seats), "crowd": market::credits(crowd),
            "house": market::credits(self.books.house), "pot": market::credits(pot),
            "total": market::credits(total), "expected": market::credits(self.books.issued),
            "conserved": conserved,
        });
        ctx.record("ledger_check", check.clone(), Visibility::Public);
        self.ledger_check = Some(check);
        // The sealed bids become public once the call is over.
        for slot in &self.slots {
            if let Some(frame) = &slot.frame {
                ctx.record("auction", frame.clone(), Visibility::Public);
            }
        }
        self.books.used.insert(self.drawn.situation.id.clone());
        self.books
            .used_names
            .insert(self.drawn.situation.company.clone());
        let end = super::results::end(&self, &seat_cents);
        let (best, worst) = super::results::best_worst(&end.rows, &self);
        ctx.doc().event(
            DocEventDraft::new(
                "stage_ended",
                format!(
                    "Call {} over: {}",
                    self.call_no,
                    match (&best, &worst) {
                        (Some((bn, bs)), Some((wn, ws))) if bn != wn =>
                            format!("{bn} {}, {wn} {}", signed(*bs), signed(*ws)),
                        (Some((bn, bs)), _) => format!("{bn} {}", signed(*bs)),
                        _ => "no seats played".into(),
                    }
                ),
            )
            .data(json!({"call": self.call_no,
                         "best": best.map(|(n, s)| json!({"name": n, "change": s})),
                         "worst": worst.map(|(n, s)| json!({"name": n, "change": s}))})),
        );
        self.show(ctx);
        ctx.publish();
        end
    }

    /// The stage was cancelled: the call is void, but its situation is still opened.
    fn cancelled(&mut self, ctx: &mut StageCtx) {
        ctx.record(
            "situation_open",
            json!({"call": self.call_no, "salt": self.opening.salt, "body": self.opening.value,
                   "voided": true}),
            Visibility::Public,
        );
    }

    // ---- Actions -------------------------------------------------------------------------------

    fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        self.now_ms = ctx.clock_ms().max(self.now_ms);
        let kind = action.kind().to_string();
        match (&action.actor.clone(), kind.as_str()) {
            (Actor::Seat(_), _) => action.refuse(
                ErrorCode::Forbidden,
                "not_allowed: seats act only through their analyst",
            ),
            (Actor::Spectator(id), "trade") => {
                self.join_crowd(ctx);
                let result = self.crowd_trade(ctx, id, &action.action);
                action.reply(result);
            }
            (Actor::Spectator(id), "bid") => {
                self.join_crowd(ctx);
                let result = self.crowd_bid(id, &action.action);
                action.reply(result);
            }
            (Actor::Organizer, "skip_slot") => {
                let result = self.skip_slot(ctx, &action.action);
                action.reply(result);
            }
            (Actor::Organizer, "end_call") => {
                let result = self.end_call(ctx);
                action.reply(result);
            }
            _ => action.refuse(ErrorCode::BadRequest, format!("unknown action {kind:?}")),
        }
        self.show(ctx);
        ctx.publish();
    }

    fn crowd_trade(
        &mut self,
        ctx: &mut StageCtx,
        id: &str,
        body: &Value,
    ) -> botshot_kit::ActResult {
        if !self.trading() {
            return Err((
                ErrorCode::Conflict,
                "closed: trading is open only during the call and closing".into(),
            ));
        }
        let side = match body["side"].as_str() {
            Some("buy") => Side::Buy,
            Some("sell") => Side::Sell,
            _ => return Err((ErrorCode::BadRequest, "side: buy or sell".into())),
        };
        let qty = body["qty"].as_i64().unwrap_or(0);
        if qty < 1 || qty > self.rules.crowd_max_order {
            return Err((
                ErrorCode::BadRequest,
                format!("qty: 1 to {} tokens", self.rules.crowd_max_order),
            ));
        }
        let Some(member) = self.crowd.get(id) else {
            return Err((
                ErrorCode::Forbidden,
                "not_allowed: join the crowd first".into(),
            ));
        };
        let account = member.account;
        let mid = self.mid();
        let price = market::limit_price(mid, side, market::CROWD_REACH, self.lo, self.hi);
        let q = market::max_qty(
            self.cash(account),
            self.position(account),
            side,
            price,
            qty,
            self.rules.crowd_max_position,
            self.lo,
            self.hi,
        );
        if q == 0 {
            return Err((
                ErrorCode::BadRequest,
                "limit: that order would pass your position limit or could leave you below zero"
                    .into(),
            ));
        }
        let report = self
            .ex
            .submit(account, Order::ioc(self.market, side, price, q as f64))
            .map_err(|e| (ErrorCode::Conflict, format!("closed: {e:?}")))?;
        self.taker_flow(side, report.filled);
        let now = self.now_ms;
        if report.filled > 0.0 {
            let fill = json!({"at_ms": now, "side": side_word(side), "qty": report.filled,
                              "price": report.avg_price});
            let m = self.crowd.get_mut(id).expect("a member");
            m.fills.push_back(fill);
            while m.fills.len() > FILLS_SHOWN {
                m.fills.pop_front();
            }
            ctx.record(
                "fill",
                json!({"spectator_id": id, "side": side_word(side), "qty": report.filled,
                       "avg_price": report.avg_price}),
                Visibility::Public,
            );
        }
        Ok(json!({
            "filled": report.filled, "avg_price": report.avg_price,
            "position": self.position(account), "balance": round2(self.value(account)),
        }))
    }

    fn crowd_bid(&mut self, id: &str, body: &Value) -> botshot_kit::ActResult {
        if !self.rules.crowd_bids {
            return Err((
                ErrorCode::Forbidden,
                "crowd_bids_off: spectators may not bid in this match".into(),
            ));
        }
        let no = body["slot"].as_u64().unwrap_or(0) as u32;
        let open = self.phase == Phase::Call
            && self.now_ms < self.call_end_ms
            && self
                .slots
                .iter()
                .any(|s| s.no == no && !s.closed && !s.skipped && s.closes_ms > self.now_ms);
        if !open {
            return Err((
                ErrorCode::Conflict,
                format!("slot_closed: slot {no} is not open for bids"),
            ));
        }
        let amount = body["amount"].as_i64().unwrap_or(-1);
        let Some(member) = self.crowd.get(id) else {
            return Err((
                ErrorCode::Forbidden,
                "not_allowed: join the crowd first".into(),
            ));
        };
        let who = Asker::Spectator {
            id: member.id.clone(),
            name: member.name.clone(),
        };
        let account = member.account;
        if amount == 0 {
            if let Some(slot) = self.slots.iter_mut().find(|s| s.no == no) {
                slot.sealed.retain(|b| b.who != who);
            }
            let m = self.crowd.get_mut(id).expect("a member");
            m.bids.retain(|b| b.slot != no || b.status != "sealed");
            return Ok(json!({"slot": no, "amount": 0, "accepted": true}));
        }
        if amount < self.rules.min_bid {
            return Err((
                ErrorCode::BadRequest,
                format!("min_bid: the least bid is {}", self.rules.min_bid),
            ));
        }
        let question = auction::clean_question(
            body["question"].as_str().unwrap_or(""),
            self.rules.question_bytes,
        );
        if question.is_empty() {
            return Err((
                ErrorCode::BadRequest,
                "question: the question is empty after cleaning".into(),
            ));
        }
        // Sealed bids on other slots count against what the spectator can pay.
        let elsewhere: i64 = self
            .slots
            .iter()
            .filter(|s| s.no != no && !s.closed)
            .flat_map(|s| s.sealed.iter())
            .filter(|b| b.who == who)
            .map(|b| b.amount)
            .sum();
        let payable =
            market::max_payment(self.cash(account), self.position(account), self.lo, self.hi);
        if (amount + elsewhere) as f64 > payable + 1e-9 {
            return Err((
                ErrorCode::BadRequest,
                "funds: you could not pay that bid at every possible true value".into(),
            ));
        }
        self.bid_seq += 1;
        let seq = self.bid_seq;
        if let Some(slot) = self.slots.iter_mut().find(|s| s.no == no) {
            slot.sealed.retain(|b| b.who != who);
            slot.sealed.push(Bid {
                who,
                amount,
                question: question.clone(),
                seq,
            });
        }
        let m = self.crowd.get_mut(id).expect("a member");
        m.bids.retain(|b| b.slot != no || b.status != "sealed");
        m.bids.push(CrowdBid {
            slot: no,
            amount,
            question,
            status: "sealed",
        });
        Ok(json!({"slot": no, "amount": amount, "accepted": true}))
    }

    fn skip_slot(&mut self, ctx: &mut StageCtx, body: &Value) -> botshot_kit::ActResult {
        let no = body["slot"].as_u64().unwrap_or(0) as u32;
        let Some(index) = self.slots.iter().position(|s| s.no == no) else {
            return Err((
                ErrorCode::Conflict,
                format!("not_open: there is no slot {no}"),
            ));
        };
        let mut refunded = 0.0;
        if !self.slots[index].closed && !self.slots[index].skipped && self.phase <= Phase::Call {
            self.slots[index].skipped = true;
            self.slots[index].sealed.clear();
            for member in self.crowd.values_mut() {
                member.bids.retain(|b| b.slot != no || b.status != "sealed");
            }
            for seat in &mut self.seats {
                seat.bids.retain(|b| b.slot != no);
            }
        } else if let Some(at) = self.queue.iter().position(|q| q.slot == Some(no)) {
            let q = self.queue.remove(at).expect("a queued question");
            if q.paid_cents > 0 && self.refund(&q) {
                refunded = market::credits(q.paid_cents);
                if let Asker::Seat { id, .. } = &q.asker
                    && let Some(i) = self.seat_index(id)
                {
                    self.seats[i].won = self.seats[i].won.saturating_sub(1);
                    self.seats[i].spent_cents -= q.paid_cents;
                    self.seats[i].refunds_cents -= q.paid_cents;
                }
            }
        } else {
            return Err((
                ErrorCode::Conflict,
                format!("not_open: slot {no} can no longer be skipped"),
            ));
        }
        ctx.doc().event(
            DocEventDraft::new(
                "ruling",
                format!("The organizer skipped slot {no}; bids returned"),
            )
            .data(json!({"action": "skip_slot", "by": "organizer", "slot": no})),
        );
        let after = self
            .slots
            .iter()
            .find(|s| !s.closed && !s.skipped)
            .map(|s| s.no);
        if self.phase == Phase::Call && after.is_some() && self.slot_open().is_some() {
            self.open_slot_calls(ctx);
        }
        Ok(json!({"slot": no, "refunded": refunded}))
    }

    fn end_call(&mut self, ctx: &mut StageCtx) -> botshot_kit::ActResult {
        if self.phase != Phase::Call {
            return Err((
                ErrorCode::Conflict,
                "phase: end_call works only during the call".into(),
            ));
        }
        // The cut lands on the next tick, where the open slot closes and closing begins.
        let at = self.now_ms.div_ceil(TICK_MS) * TICK_MS;
        self.call_end_ms = at.max(self.rules.briefing_ms);
        ctx.doc().event(
            DocEventDraft::new(
                "ruling",
                "The organizer ended the questions; closing begins",
            )
            .data(json!({"action": "end_call", "by": "organizer"})),
        );
        Ok(json!({"closing_at_ms": self.call_end_ms}))
    }

    fn series(&mut self, ctx: &mut StageCtx, first: bool) {
        let now = self.now_ms;
        let half = self.last_series_ms.is_none_or(|t| now >= t + 500);
        if (self.trading() || first) && half {
            self.last_series_ms = Some(now);
            let last = self.ex.last_price(self.market).unwrap_or(self.drawn.open);
            ctx.doc().append(
                "price",
                json!([
                    now,
                    round2(self.mid()),
                    round2(last),
                    round2(self.belief.value)
                ]),
            );
        }
        let second = self.last_second_ms.is_none_or(|t| now >= t + 1000);
        if second {
            self.last_second_ms = Some(now);
            for i in 0..self.seats.len() {
                let id = self.seats[i].id.clone();
                let value = round2(self.value(self.seats[i].account));
                ctx.doc()
                    .append(&format!("equity:{id}"), json!([now, value]));
            }
            let net: f64 = self.crowd.values().map(|m| self.position(m.account)).sum();
            ctx.doc()
                .append("crowd", json!([now, net, self.crowd.len()]));
        }
        for i in 0..self.seats.len() {
            let pos = self.position(self.seats[i].account).round() as i64;
            if pos != self.seats[i].last_position || first {
                self.seats[i].last_position = pos;
                let id = self.seats[i].id.clone();
                ctx.doc()
                    .append(&format!("position:{id}"), json!([now, pos]));
            }
        }
    }
}

/// Brings a ledger account to `target` with a mint or a burn named for the call.
fn set_balance(ledger: &mut Ledger, key: &str, target: i64, reason: &str) {
    let delta = target - ledger.balance(key);
    if delta > 0 {
        let _ = ledger.mint(key, delta, reason);
    } else if delta < 0 {
        let _ = ledger.burn(key, -delta, reason);
    }
}

pub(crate) fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn side_word(side: Side) -> &'static str {
    match side {
        Side::Buy => "buy",
        Side::Sell => "sell",
    }
}

pub(crate) fn status_word(result: &CallResult) -> &'static str {
    match result.status {
        CallStatus::Ok => "ok",
        CallStatus::Invalid => "invalid",
        CallStatus::Late => "late",
        CallStatus::Failed => "failed",
    }
}
