//! One stage of Table Stakes: hands dealt, quoted, traded in decision rounds and settled, on
//! the show clock, until one seat is left or the bell.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use botshot_exchange::{
    AccountConfig, AccountId, Exchange, MarketConfig, MarketId, Order, OrderReport, Side as ExSide,
};
use botshot_kit::blinds::BlindClock;
use botshot_kit::chat::clean;
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::ledger::Ledger;
use botshot_kit::models::{CallResult, CallSpec, CallStatus, CallTag, Message, Pending, Role};
use botshot_kit::{DocEventDraft, Flow, Rng, StageCtx, StageEnd, Visibility};
use serde_json::{Value, json};

use super::agent::{self, Obs, OrderIn, QuoteAnswer, RoundAnswer, Talk};
use super::crowd::Crowd;
use super::entry::{self, Knobs, signed, thousands};
use super::house::Params;
use super::limit::{self, Exposure, Side};
use super::results::{RankIn, rank};
use super::settings::Rules;

/// The house's account in the table ledger: late fees.
pub(crate) const HOUSE: &str = "house";
/// Settlement passes losers' chips through here to the winners.
const CLEARING: &str = "clearing";
/// How often the loop wakes to collect answers and refresh the document.
const TICK_MS: u64 = 200;
/// Exchange accounts never run short: the game keeps chips in its own ledger and sizes every
/// order with its own limit.
const EXCHANGE_CASH: f64 = 1e9;
/// Trades kept in `public.tape`.
pub(crate) const TAPE_SHOWN: usize = 40;
/// Chat lines an agent sees.
const CHAT_SHOWN: usize = 30;
/// Trades an agent sees.
const TAPE_TOLD: usize = 20;
/// Hands of history an agent sees.
const HISTORY_TOLD: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Deal,
    Quotes,
    Trading,
    Settle,
    Break,
    Over,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deal => "deal",
            Self::Quotes => "quotes",
            Self::Trading => "trading",
            Self::Settle => "settle",
            Self::Break => "break",
            Self::Over => "over",
        }
    }
}

/// How a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Go,
    Stop,
    /// The organizer voided the hand.
    Void,
}

impl From<Flow> for Next {
    fn from(flow: Flow) -> Self {
        match flow {
            Flow::Go => Self::Go,
            Flow::Stop => Self::Stop,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Stats {
    pub hands: u32,
    pub forced_quotes: u32,
    pub defaults: u32,
    pub fees: i64,
    pub fills: u32,
    pub volume: i64,
    pub pnl_forced: i64,
    pub pnl_other: i64,
    pub chat_lines: u32,
    pub claims: u32,
    pub bluffs: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Usage {
    pub calls: u32,
    pub tokens: u64,
    pub cost_usd: Option<f64>,
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
}

/// Why and when a seat is out.
#[derive(Debug, Clone)]
pub(crate) struct Out {
    pub hand: u32,
    pub stack: i64,
    /// Its stack before the hand it went out in.
    pub before: i64,
    pub disqualified: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct SayShown {
    pub text: String,
    pub claimed: Option<i64>,
    pub bluff: Option<bool>,
    pub at_ms: u64,
}

pub(crate) struct SeatState {
    pub id: String,
    pub name: String,
    pub account: AccountId,
    pub knobs: Knobs,
    pub params: Params,
    pub house_id: Option<&'static str>,
    pub summary: String,
    pub system: String,
    pub out: Option<Out>,
    /// Disqualified by the organizer: out at the end of the hand in progress.
    pub disqualified: Option<String>,
    pub stats: Stats,
    pub usage: Usage,
    pub peak: i64,
    /// The stack before the hand in progress, or the last hand played.
    pub before: i64,
    pub thinking: bool,
    pub reasoning: Option<String>,
    pub say: Option<SayShown>,
    pub last_call: Option<Value>,
    pub last_answer: Value,
    /// The change at the last settlement.
    pub delta: Option<i64>,
}

impl SeatState {
    pub fn is_in(&self) -> bool {
        self.out.is_none()
    }
}

/// A blind's forced quote.
#[derive(Debug, Clone)]
pub(crate) struct Forced {
    pub bid: i64,
    pub ask: i64,
    pub size: i64,
    pub default: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct TradeRow {
    pub id: u64,
    pub at_ms: u64,
    pub price: i64,
    pub size: i64,
    pub buyer: usize,
    pub seller: usize,
    pub aggressor: Side,
}

#[derive(Debug, Clone)]
pub(crate) struct ChatRow {
    pub from: usize,
    pub text: String,
    pub claimed: Option<i64>,
    pub at_ms: u64,
}

pub(crate) struct Hand {
    pub number: u32,
    pub market: MarketId,
    pub n: i64,
    /// The seats dealt in, in seat order.
    pub seats: Vec<usize>,
    pub numbers: BTreeMap<usize, i64>,
    pub sum: i64,
    pub commitment: Commitment,
    pub opening: Opening,
    /// The level in force for the whole hand, from 0.
    pub level: u32,
    pub blind: i64,
    /// Blind A, then blind B.
    pub blinds: Vec<usize>,
    pub required: BTreeMap<usize, i64>,
    pub forced: BTreeMap<usize, Forced>,
    pub fees: BTreeMap<usize, i64>,
    /// Per seat: net lots and net chips paid.
    pub pos: BTreeMap<usize, (i64, i64)>,
    /// The same, counting only fills against the seat's own forced quote.
    pub forced_pos: BTreeMap<usize, (i64, i64)>,
    /// Every order that rested: its seat and whether it is a forced quote. The exchange has no
    /// tags, so forced quotes are known by their ids.
    pub tags: BTreeMap<u64, (usize, bool)>,
    pub tape: Vec<TradeRow>,
    pub chat: Vec<ChatRow>,
    pub round: Option<u32>,
    pub volume: i64,
    pub voided: bool,
}

impl Hand {
    pub fn pos(&self, seat: usize) -> (i64, i64) {
        self.pos.get(&seat).copied().unwrap_or((0, 0))
    }

    pub fn fee(&self, seat: usize) -> i64 {
        self.fees.get(&seat).copied().unwrap_or(0)
    }

    pub fn number(&self, seat: usize) -> Option<i64> {
        self.numbers.get(&seat).copied()
    }

    /// Forced quotes may not be cancelled until round 2 opens.
    pub fn locked(&self) -> bool {
        self.round.is_none_or(|round| round < 2)
    }
}

/// A finished hand, as agents are told about it later.
#[derive(Debug, Clone)]
pub(crate) struct Past {
    pub hand: u32,
    pub numbers: BTreeMap<usize, i64>,
    pub sum: i64,
    pub deltas: BTreeMap<usize, i64>,
    /// `(seat, claimed)`, every claim made in the hand.
    pub claims: Vec<(usize, i64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Quote,
    Round,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quote => "quote",
            Self::Round => "round",
        }
    }
}

struct InFlight {
    purpose: Purpose,
    pending: Pending,
    /// The host's pause count when the call went out.
    pauses: u64,
}

/// An answer that arrived, waiting for the mark.
enum Arrived {
    Quote(QuoteAnswer),
    Round(RoundAnswer),
}

/// The share of a level the crowd may buy: a level is never shorter than two thirds of its
/// length, so however large the crowd, the blind climbs across the whole match.
pub(crate) const CROWD_SHARE: u64 = 3;

/// The blind clock: the kit's clock, plus an origin and a record of what the crowd bought, so
/// the organizer can set a level and a level brought forward can be told apart.
#[derive(Debug, Clone)]
pub(crate) struct Blinds {
    pub clock: BlindClock,
    origin_ms: u64,
    crowd_ms: u64,
    level_ms: u64,
    /// What the crowd bought toward the end of each level, by level.
    crowd_by_level: BTreeMap<u32, u64>,
}

impl Blinds {
    pub fn new(rules: &Rules) -> Self {
        let top = rules.blind_max_level.saturating_sub(1);
        Self {
            clock: BlindClock::new(rules.blind_start, 2.0, rules.blind_level_ms, Some(top)),
            origin_ms: 0,
            crowd_ms: 0,
            level_ms: rules.blind_level_ms.max(1),
            crowd_by_level: BTreeMap::new(),
        }
    }

    fn input(&self, now: u64) -> u64 {
        now.saturating_sub(self.origin_ms)
    }

    /// The level that a hand dealt now would play at, from 0.
    pub fn level(&self, now: u64) -> u32 {
        self.clock.level_at(self.input(now))
    }

    pub fn blind(&self, level: u32) -> i64 {
        self.clock.value_of(level)
    }

    pub fn top(&self) -> u32 {
        self.clock.top_level.unwrap_or(u32::MAX)
    }

    /// Time until the next level; `None` at the top.
    pub fn ends_in_ms(&self, now: u64) -> Option<u64> {
        self.clock.ends_in_ms(self.input(now))
    }

    /// The level without what the crowd bought.
    pub fn natural(&self, now: u64) -> u32 {
        let mut clock = self.clock.clone();
        clock.advanced_ms = clock.advanced_ms.saturating_sub(self.crowd_ms);
        clock.level_at(self.input(now))
    }

    /// What the crowd may still buy toward the end of `level`.
    pub fn crowd_room_ms(&self, level: u32) -> u64 {
        let bought = self.crowd_by_level.get(&level).copied().unwrap_or(0);
        (self.level_ms / CROWD_SHARE).saturating_sub(bought)
    }

    /// The crowd buys `ms` toward the end of `level`.
    pub fn advance_crowd(&mut self, level: u32, ms: u64) {
        self.clock.advance(ms);
        self.crowd_ms += ms;
        *self.crowd_by_level.entry(level).or_insert(0) += ms;
    }

    /// Starts `level` (from 0) now.
    pub fn set(&mut self, now: u64, level: u32) {
        let at = u64::from(level) * self.level_ms;
        self.crowd_ms = 0;
        if now >= at {
            self.origin_ms = now - at;
            self.clock.advanced_ms = 0;
        } else {
            self.origin_ms = 0;
            self.clock.advanced_ms = at - now;
        }
    }
}

pub(crate) struct Stage {
    pub rules: Rules,
    pub house_rules: String,
    pub ex: Exchange,
    pub seats: Vec<SeatState>,
    by_account: BTreeMap<u32, usize>,
    pub table: Ledger,
    pub crowd: Crowd,
    pub blinds: Blinds,
    pub hand: Option<Hand>,
    pub hands: u32,
    button: usize,
    pub phase: Phase,
    pub phase_ends: Option<u64>,
    pub now_ms: u64,
    pub history: VecDeque<Past>,
    pub settlement: Option<Value>,
    /// The level the last hand was dealt at, from 0.
    pub level: u32,
    organizer_set: bool,
    calls: BTreeMap<usize, InFlight>,
    arrived: BTreeMap<usize, Arrived>,
    seeds: Rng,
    trade_seq: u64,
    pub ended: Option<&'static str>,
    pub crowd_levels: u32,
    pub biggest_swing: Option<(u32, String, i64)>,
    pub deals_verified: u32,
    pub volume: i64,
    tiebreak: Vec<u64>,
    /// Limit checks that let an order through over the limit: always zero, audited.
    limit_breaches: u32,
    orders_checked: u32,
    pub checks: Value,
}

fn exchange_side(side: Side) -> ExSide {
    match side {
        Side::Buy => ExSide::Buy,
        Side::Sell => ExSide::Sell,
    }
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    stage.start(ctx);
    loop {
        let live = stage.seats.iter().filter(|s| s.is_in()).count();
        if live < 2 {
            stage.ended = Some("last_seat");
            break;
        }
        if ctx.clock_ms() >= stage.rules.bell_ms {
            stage.ended = Some("bell");
            break;
        }
        if stage.play_hand(ctx) == Flow::Stop {
            stage.cancel(ctx);
            return StageEnd::stopped();
        }
    }
    stage.finish(ctx)
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let mut ex = Exchange::new(ctx.rng("exchange").next_u64());
        let house_rules = agent::house_rules(&rules);
        let mut table = Ledger::new();
        let mut seats = Vec::new();
        let mut by_account = BTreeMap::new();
        let players: Vec<_> = ctx
            .seats()
            .iter()
            .filter(|seat| !seat.eliminated && seat.entry.is_some())
            .cloned()
            .collect();
        for seat in players {
            let Some(entry) = seat.entry.as_ref() else {
                continue;
            };
            let Some(resolved) = entry::resolve(entry) else {
                continue;
            };
            let account = ex
                .open_account(AccountConfig::new(EXCHANGE_CASH))
                .expect("a seat's exchange account opens");
            by_account.insert(account.0, seats.len());
            table
                .mint(&seat.id, rules.start_stack, "starting stack")
                .expect("the starting stack is positive");
            let system = agent::system_prompt(&house_rules, &resolved.brief, &resolved.knobs);
            seats.push(SeatState {
                id: seat.id.clone(),
                name: seat.name.clone(),
                account,
                knobs: resolved.knobs,
                params: resolved.params,
                house_id: resolved.house.map(|h| h.id),
                summary: entry::summary(entry),
                system,
                out: None,
                disqualified: None,
                stats: Stats::default(),
                usage: Usage::default(),
                peak: rules.start_stack,
                before: rules.start_stack,
                thinking: false,
                reasoning: None,
                say: None,
                last_call: None,
                last_answer: Value::Null,
                delta: None,
            });
        }
        let mut draw = ctx.rng("tiebreak");
        let tiebreak = seats.iter().map(|_| draw.next_u64()).collect();
        let blinds = Blinds::new(&rules);
        let crowd = Crowd::new(rules.crowd_start);
        Self {
            house_rules,
            ex,
            seats,
            by_account,
            table,
            crowd,
            blinds,
            hand: None,
            hands: 0,
            button: 0,
            phase: Phase::Break,
            phase_ends: None,
            now_ms: 0,
            history: VecDeque::new(),
            settlement: None,
            level: 0,
            organizer_set: false,
            calls: BTreeMap::new(),
            arrived: BTreeMap::new(),
            seeds: ctx.rng("calls"),
            trade_seq: 0,
            ended: None,
            crowd_levels: 0,
            biggest_swing: None,
            deals_verified: 0,
            volume: 0,
            tiebreak,
            limit_breaches: 0,
            orders_checked: 0,
            checks: Value::Null,
            rules,
        }
    }

    pub fn stack(&self, seat: usize) -> i64 {
        self.table.balance(&self.seats[seat].id)
    }

    fn name(&self, seat: usize) -> String {
        self.seats[seat].name.clone()
    }

    fn start(&mut self, ctx: &mut StageCtx) {
        let briefs: Vec<Value> = self
            .seats
            .iter()
            .zip(
                ctx.seats()
                    .iter()
                    .filter(|s| !s.eliminated && s.entry.is_some()),
            )
            .map(|(s, brief)| {
                json!({
                    "seat_id": s.id, "house_id": s.house_id,
                    "entry_digest": brief.entry.as_ref().map(|e| e.digest()),
                    "risk": s.knobs.risk.as_str(), "table_talk": s.knobs.table_talk,
                    "temperature": s.knobs.temperature,
                    "system_digest": sha(&s.system),
                })
            })
            .collect();
        ctx.record(
            "ts.briefs",
            json!({"seats": briefs, "rules_digest": sha(&self.house_rules)}),
            Visibility::Public,
        );
        let n = self.seats.len();
        let blind = self.blinds.blind(0);
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!(
                    "{} seats, {} chips each. Blind {blind}.",
                    count_word(n),
                    thousands(self.rules.start_stack)
                ),
            )
            .data(json!({"seats": n, "start_stack": self.rules.start_stack, "blind": blind})),
        );
        ctx.doc().append("blind", json!([0, 1, blind]));
        ctx.record(
            "ts.level",
            json!({"level": 1, "blind": blind, "cause": "start"}),
            Visibility::Public,
        );
        self.append_stacks(ctx);
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- Waiting ---------------------------------------------------------------------------------

    /// Waits until the show clock reaches `until`, answering actions, collecting answers and
    /// keeping the document fresh.
    fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Next {
        self.wait_for(ctx, until, false)
    }

    /// As [`Stage::wait`]; with `calls_done`, also returns once no call is in flight.
    fn wait_for(&mut self, ctx: &mut StageCtx, until: u64, calls_done: bool) -> Next {
        loop {
            self.collect(ctx);
            if self.hand.as_ref().is_some_and(|h| h.voided) {
                return Next::Void;
            }
            if calls_done && self.calls.is_empty() {
                return Next::Go;
            }
            self.now_ms = ctx.clock_ms();
            self.refresh(ctx);
            ctx.publish();
            if self.now_ms >= until {
                return Next::Go;
            }
            let wake = until.min(self.now_ms + TICK_MS);
            if ctx.wait_until(wake) == Flow::Stop {
                return Next::Stop;
            }
            self.now_ms = ctx.clock_ms();
            for action in ctx.actions() {
                self.act(ctx, action);
            }
        }
    }

    fn set_phase(&mut self, ctx: &mut StageCtx, phase: Phase, ends: Option<u64>) {
        self.now_ms = ctx.clock_ms();
        self.phase = phase;
        self.phase_ends = ends;
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- A hand ----------------------------------------------------------------------------------

    fn play_hand(&mut self, ctx: &mut StageCtx) -> Flow {
        self.deal(ctx);
        let until = ctx.clock_ms() + self.rules.deal_ms;
        let mut next = self.wait(ctx, until);
        if next == Next::Go {
            next = self.quotes(ctx);
        }
        if next == Next::Go {
            next = self.trading(ctx);
        }
        match next {
            Next::Stop => return Flow::Stop,
            Next::Void => self.void(ctx),
            Next::Go => self.settle(ctx),
        }
        let until = ctx.clock_ms() + self.rules.settle_ms;
        self.set_phase(ctx, Phase::Settle, Some(until));
        if self.wait(ctx, until) == Next::Stop {
            return Flow::Stop;
        }
        self.hand = None;
        for seat in &mut self.seats {
            seat.reasoning = None;
            seat.say = None;
        }
        let live = self.seats.iter().filter(|s| s.is_in()).count();
        if live >= 2 && ctx.clock_ms() < self.rules.bell_ms && self.rules.break_ms > 0 {
            let until = ctx.clock_ms() + self.rules.break_ms;
            self.set_phase(ctx, Phase::Break, Some(until));
            if self.wait(ctx, until) == Next::Stop {
                return Flow::Stop;
            }
        }
        Flow::Go
    }

    fn deal(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        self.hands += 1;
        let number = self.hands;
        // The level in force for the whole hand.
        let level = self.blinds.level(self.now_ms);
        if level != self.level {
            let cause = if self.organizer_set {
                "organizer"
            } else if self.blinds.natural(self.now_ms) < level {
                "crowd"
            } else {
                "clock"
            };
            self.level_changed(ctx, level, cause);
        }
        self.organizer_set = false;
        self.level = level;
        let blind = self.blinds.blind(level);
        let seats: Vec<usize> = (0..self.seats.len())
            .filter(|&i| self.seats[i].is_in())
            .collect();
        let n = seats.len() as i64;
        let mut rng = ctx.rng(&format!("deal/{number}"));
        let numbers: BTreeMap<usize, i64> = seats
            .iter()
            .map(|&seat| (seat, rng.below(13) as i64 + 1))
            .collect();
        let sum = numbers.values().sum();
        let by_id: BTreeMap<String, i64> = numbers
            .iter()
            .map(|(&seat, &c)| (self.seats[seat].id.clone(), c))
            .collect();
        let salt_seed = ctx.rng(&format!("deal salt/{number}")).next_u64();
        let (commitment, opening) = Commitment::commit(
            &json!({"hand": number, "numbers": by_id}),
            salt_seed,
            &format!("deal/{number}"),
        );
        ctx.record(
            "ts.deal_commit",
            json!({"hand": number, "commitment": commitment.digest}),
            Visibility::Public,
        );
        let (lo, hi) = limit::price_range(n);
        let mut cfg = MarketConfig::contract(
            &format!("HAND-{number}"),
            (7 * n) as f64,
            lo as f64,
            hi as f64,
        )
        .quiet();
        cfg.tick_size = 1.0;
        cfg.lot_size = 1.0;
        let market = self
            .ex
            .add_market(cfg)
            .expect("a hand's market configuration is valid");
        // The blinds: from the button clockwise, the first two seats that can post.
        let mut blinds = Vec::new();
        let mut required = BTreeMap::new();
        let total = self.seats.len();
        for step in 0..total {
            let seat = (self.button + step) % total;
            if !self.seats[seat].is_in() {
                continue;
            }
            let q = limit::required(blind, self.stack(seat), n, self.rules.max_width);
            if q > 0 {
                blinds.push(seat);
                required.insert(seat, q);
                if blinds.len() == 2 {
                    break;
                }
            }
        }
        // The pair moves one seat clockwise each hand.
        let first = (0..total)
            .map(|step| (self.button + step) % total)
            .find(|&seat| self.seats[seat].is_in())
            .unwrap_or(0);
        self.button = (first + 1) % total;
        for &seat in &seats {
            let stack = self.stack(seat);
            let s = &mut self.seats[seat];
            s.before = stack;
            s.stats.hands += 1;
            s.reasoning = None;
            s.say = None;
            s.last_answer = Value::Null;
        }
        let names: Vec<String> = blinds.iter().map(|&b| self.name(b)).collect();
        let text = match names.len() {
            0 => format!("Hand {number} dealt. Nobody can afford to quote."),
            1 => format!("Hand {number} dealt. {} must quote.", names[0]),
            _ => format!(
                "Hand {number} dealt. {} and {} must quote.",
                names[0], names[1]
            ),
        };
        let blind_ids: Vec<String> = blinds.iter().map(|&b| self.seats[b].id.clone()).collect();
        ctx.doc()
            .event(DocEventDraft::new("hand_dealt", text).data(json!({
            "hand": number, "blinds": blind_ids, "blind": blind, "commitment": commitment.digest,
        })));
        self.hand = Some(Hand {
            number,
            market,
            n,
            seats,
            numbers,
            sum,
            commitment,
            opening,
            level,
            blind,
            blinds,
            required,
            forced: BTreeMap::new(),
            fees: BTreeMap::new(),
            pos: BTreeMap::new(),
            forced_pos: BTreeMap::new(),
            tags: BTreeMap::new(),
            tape: Vec::new(),
            chat: Vec::new(),
            round: None,
            volume: 0,
            voided: false,
        });
        let until = self.now_ms + self.rules.deal_ms;
        self.set_phase(ctx, Phase::Deal, Some(until));
    }

    fn level_changed(&mut self, ctx: &mut StageCtx, level: u32, cause: &'static str) {
        let blind = self.blinds.blind(level);
        let now = self.now_ms;
        ctx.doc().append("blind", json!([now, level + 1, blind]));
        ctx.record(
            "ts.level",
            json!({"level": level + 1, "blind": blind, "cause": cause}),
            Visibility::Public,
        );
        if level > self.level {
            if cause == "crowd" {
                self.crowd_levels += 1;
            }
            let text = match cause {
                "crowd" => format!("Blind up: {blind} lots, brought forward by the crowd."),
                "organizer" => format!("Blind up: {blind} lots, set by the organizer."),
                _ => format!("Blind up: {blind} lots."),
            };
            ctx.doc().event(
                DocEventDraft::new("blind_up", text)
                    .data(json!({"level": level + 1, "blind": blind, "cause": cause})),
            );
        }
    }

    // ---- Forced quotes ---------------------------------------------------------------------------

    fn quotes(&mut self, ctx: &mut StageCtx) -> Next {
        let blinds = self
            .hand
            .as_ref()
            .map(|h| h.blinds.clone())
            .unwrap_or_default();
        if blinds.is_empty() {
            return Next::Go;
        }
        loop {
            let pauses = ctx.pauses();
            let deadline = ctx.clock_ms() + self.rules.answer_ms;
            self.set_phase(ctx, Phase::Quotes, Some(deadline));
            for &seat in &blinds {
                self.ask(ctx, seat, Purpose::Quote);
            }
            let next = self.wait_for(ctx, deadline, true);
            if next != Next::Go {
                return next;
            }
            if ctx.pauses() != pauses {
                self.restart(ctx, Phase::Quotes);
                continue;
            }
            self.late_calls();
            for &seat in &blinds {
                let answer = match self.arrived.remove(&seat) {
                    Some(Arrived::Quote(answer)) => Some(answer),
                    _ => None,
                };
                let reason = self.seats[seat]
                    .last_call
                    .as_ref()
                    .and_then(|c| c["status"].as_str())
                    .unwrap_or("late")
                    .to_string();
                self.post_quote(ctx, seat, answer, &reason);
            }
            return Next::Go;
        }
    }

    /// Calls still out at the mark are late; their answers, if they come, are discarded.
    fn late_calls(&mut self) {
        let late: Vec<usize> = self.calls.keys().copied().collect();
        for seat in late {
            if let Some(call) = self.calls.remove(&seat) {
                let s = &mut self.seats[seat];
                s.usage.late += 1;
                s.thinking = false;
                s.last_call = Some(json!({
                    "purpose": call.purpose.as_str(), "status": "late",
                    "latency_ms": self.rules.answer_ms, "error": "no answer by the deadline",
                }));
            }
        }
    }

    /// A pause voided the phase in progress: nothing in it is applied and it is asked again.
    fn restart(&mut self, ctx: &mut StageCtx, phase: Phase) {
        self.calls.clear();
        self.arrived.clear();
        for seat in &mut self.seats {
            seat.thinking = false;
        }
        let (hand, round) = self
            .hand
            .as_ref()
            .map_or((0, None), |h| (h.number, h.round));
        let what = match (phase, round) {
            (Phase::Quotes, _) => "the forced quotes are".to_string(),
            (_, Some(round)) => format!("round {round} is"),
            _ => "the round is".to_string(),
        };
        ctx.doc().event(
            DocEventDraft::new(
                "ruling",
                format!("Play resumed after a pause: {what} asked again."),
            )
            .data(json!({"hand": hand, "phase": phase.as_str(), "round": round, "cause": "pause"})),
        );
        ctx.record(
            "ts.order",
            json!({"hand": hand, "round": round, "voided": phase.as_str(), "cause": "pause"}),
            Visibility::Admin,
        );
    }

    /// Posts a blind's quote: its own when it is valid, otherwise the default and a fee.
    fn post_quote(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        answer: Option<QuoteAnswer>,
        status: &str,
    ) {
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let n = hand.n;
        let required = hand.required.get(&seat).copied().unwrap_or(0);
        let number = hand.number(seat).unwrap_or(7);
        let range = limit::sum_range(number, n);
        let (lo, hi) = limit::price_range(n);
        let stack = self.stack(seat);
        let fees = hand.fee(seat);
        let exposure = self.exposure(seat);
        let width = self.rules.max_width;
        let own = answer.and_then(|a| {
            let ok = a.bid >= lo
                && a.ask <= hi
                && a.bid < a.ask
                && a.ask - a.bid <= width
                && a.size >= required
                && a.size <= limit::MAX_SIZE
                && limit::quote_worst(&exposure, range, a.bid, a.ask, a.size) <= stack - fees;
            ok.then_some(a)
        });
        let invalid_reason = if status == "ok" { "invalid" } else { status };
        let (bid, ask, size, default, fee, reason) = match own {
            Some(a) => (a.bid, a.ask, a.size, false, 0, None),
            None => {
                // A failed call is the endpoint's fault, not the seat's: no fee.
                let fee = if status == "failed" {
                    0
                } else {
                    hand.blind * self.rules.late_fee
                };
                let (bid, ask) = limit::default_prices(n, width);
                let size =
                    limit::quote_size(&exposure, range, bid, ask, required, stack - fees - fee);
                if status == "ok" {
                    self.seats[seat].usage.invalid += 1;
                    if let Some(call) = self.seats[seat].last_call.as_mut() {
                        call["status"] = json!("invalid");
                        call["error"] =
                            json!("the quote broke the rules: width, bounds, size or limit");
                    }
                }
                (bid, ask, size, true, fee, Some(invalid_reason.to_string()))
            }
        };
        let hand = self.hand.as_mut().expect("a hand is in progress");
        if fee > 0 {
            *hand.fees.entry(seat).or_insert(0) += fee;
        }
        hand.forced.insert(
            seat,
            Forced {
                bid,
                ask,
                size,
                default,
            },
        );
        let number_hand = hand.number;
        let s = &mut self.seats[seat];
        s.stats.forced_quotes += 1;
        if default {
            s.stats.defaults += 1;
        }
        let name = s.name.clone();
        let id = s.id.clone();
        if size > 0 {
            for (side, price) in [(Side::Buy, bid), (Side::Sell, ask)] {
                self.submit(ctx, seat, side, price, size, false, true);
            }
        }
        let worst = self.exposure(seat).worst(range);
        ctx.record(
            "ts.forced_quote",
            json!({"hand": number_hand, "seat_id": id, "bid": bid, "ask": ask, "size": size,
                   "required": required, "default": default, "fee": fee,
                   "worst_loss": worst, "stack": stack, "reason": reason}),
            Visibility::Public,
        );
        if let Some(reason) = reason {
            let why = match reason.as_str() {
                "late" => "was late",
                "failed" => "got no answer from the model",
                _ => "quoted outside the rules",
            };
            let fee_text = if fee > 0 {
                format!(", fee {fee}")
            } else {
                String::new()
            };
            ctx.doc().event(
                DocEventDraft::new(
                    "quote_default",
                    format!("{name} {why}: default {bid} / {ask} posted{fee_text}."),
                )
                .seat(&id)
                .data(json!({"seat_id": id, "reason": reason, "fee": fee})),
            );
        }
        ctx.doc().event(
            DocEventDraft::new(
                "forced_quote",
                format!("{name} quotes {bid} / {ask} for {size}."),
            )
            .seat(&id)
            .data(json!({"seat_id": id, "bid": bid, "ask": ask, "size": size, "default": default})),
        );
    }

    // ---- Trading ---------------------------------------------------------------------------------

    fn trading(&mut self, ctx: &mut StageCtx) -> Next {
        let rounds = self.rules.rounds();
        for round in 1..=rounds {
            loop {
                let pauses = ctx.pauses();
                let open = ctx.clock_ms();
                if let Some(hand) = self.hand.as_mut() {
                    hand.round = Some(round);
                }
                let close = open + self.rules.round_ms;
                self.set_phase(ctx, Phase::Trading, Some(close));
                let seats = self
                    .hand
                    .as_ref()
                    .map(|h| h.seats.clone())
                    .unwrap_or_default();
                for seat in seats {
                    self.ask(ctx, seat, Purpose::Round);
                }
                let next = self.wait(ctx, open + self.rules.answer_ms);
                if next != Next::Go {
                    return next;
                }
                if ctx.pauses() != pauses {
                    self.restart(ctx, Phase::Trading);
                    continue;
                }
                self.late_calls();
                self.apply_round(ctx, round);
                let next = self.wait(ctx, close);
                if next != Next::Go {
                    return next;
                }
                break;
            }
        }
        // Trading is over: every resting order goes.
        let seats = self
            .hand
            .as_ref()
            .map(|h| h.seats.clone())
            .unwrap_or_default();
        let market = self.hand.as_ref().map(|h| h.market);
        if let Some(market) = market {
            for seat in seats {
                let _ = self.ex.cancel_market(self.seats[seat].account, market);
            }
        }
        Next::Go
    }

    /// Applies the round's answers in a seeded shuffled order: per seat, its cancels, then its
    /// orders in the order given, each checked against the limit as things stand.
    fn apply_round(&mut self, ctx: &mut StageCtx, round: u32) {
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let mut order: Vec<usize> = hand.seats.clone();
        ctx.rng(&format!("round/{}/{round}", hand.number))
            .shuffle(&mut order);
        for seat in order {
            let Some(Arrived::Round(answer)) = self.arrived.remove(&seat) else {
                continue;
            };
            for id in &answer.cancel {
                self.cancel_order(ctx, seat, *id, round);
            }
            for order in &answer.orders {
                self.place(ctx, seat, order, round);
            }
        }
        self.arrived.clear();
    }

    fn reject(&mut self, ctx: &mut StageCtx, seat: usize, text: String, data: Value) {
        let id = self.seats[seat].id.clone();
        ctx.doc().event(
            DocEventDraft::new("rejected", text)
                .seat(&id)
                .data(data)
                .to(Visibility::Seat(id.clone())),
        );
    }

    fn cancel_order(&mut self, ctx: &mut StageCtx, seat: usize, id: u64, round: u32) {
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let (number, locked) = (hand.number, hand.locked());
        let tag = hand.tags.get(&id).copied();
        let resting = self
            .ex
            .orders(self.seats[seat].account)
            .iter()
            .any(|o| o.id.0 == id && o.market == hand.market);
        let reason = match tag {
            Some((owner, _)) if owner != seat => Some("unknown_order"),
            None => Some("unknown_order"),
            _ if !resting => Some("unknown_order"),
            Some((_, true)) if locked => Some("forced_locked"),
            _ => None,
        };
        let seat_id = self.seats[seat].id.clone();
        if let Some(reason) = reason {
            let text = match reason {
                "forced_locked" => {
                    format!("Your forced quote (order {id}) cannot be cancelled before round 2.")
                }
                _ => format!("You have no resting order {id} to cancel."),
            };
            self.reject(ctx, seat, text, json!({"reason": reason, "order_id": id}));
        } else {
            let _ = self
                .ex
                .cancel(self.seats[seat].account, botshot_exchange::OrderId(id));
        }
        ctx.record(
            "ts.order",
            json!({"hand": number, "round": round, "seat_id": seat_id,
                   "cancel": id, "accepted": reason.is_none(), "reason": reason}),
            Visibility::Admin,
        );
    }

    /// The seat's limit for its own orders: its risk share of the stack, less fees owed.
    fn budget(&self, seat: usize) -> i64 {
        let stack = self.stack(seat);
        let fees = self.hand.as_ref().map_or(0, |h| h.fee(seat));
        stack * self.seats[seat].knobs.risk.percent() / 100 - fees
    }

    /// What the seat holds in the hand: its position and resting orders.
    pub fn exposure(&self, seat: usize) -> Exposure {
        let Some(hand) = self.hand.as_ref() else {
            return Exposure::default();
        };
        let (position, paid) = hand.pos(seat);
        let mut exposure = Exposure {
            position,
            paid,
            ..Exposure::default()
        };
        for order in self.ex.orders(self.seats[seat].account) {
            if order.market != hand.market {
                continue;
            }
            let entry = (order.size.round() as i64, order.price.round() as i64);
            match order.side {
                ExSide::Buy => exposure.bids.push(entry),
                ExSide::Sell => exposure.asks.push(entry),
            }
        }
        exposure
    }

    fn place(&mut self, ctx: &mut StageCtx, seat: usize, order: &OrderIn, round: u32) {
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let (number, n, market, locked) = (hand.number, hand.n, hand.market, hand.locked());
        let range = limit::sum_range(hand.number(seat).unwrap_or(7), n);
        let account = self.seats[seat].account;
        let resting: Vec<_> = self
            .ex
            .orders(account)
            .into_iter()
            .filter(|o| o.market == market)
            .collect();
        // An order that would cross the seat's own resting order cancels that order first.
        let crossing: Vec<u64> = resting
            .iter()
            .filter(|o| match order.side {
                Side::Buy => o.side == ExSide::Sell && o.price.round() as i64 <= order.price,
                Side::Sell => o.side == ExSide::Buy && o.price.round() as i64 >= order.price,
            })
            .map(|o| o.id.0)
            .collect();
        let crosses_locked = crossing
            .iter()
            .any(|id| hand.tags.get(id).is_some_and(|(_, forced)| *forced) && locked);
        let mut exposure = self.exposure(seat);
        for o in resting.iter().filter(|o| crossing.contains(&o.id.0)) {
            let entry = (o.size.round() as i64, o.price.round() as i64);
            match o.side {
                ExSide::Buy => exposure.bids.retain(|e| *e != entry),
                ExSide::Sell => exposure.asks.retain(|e| *e != entry),
            }
        }
        let still_resting = resting.len() - crossing.len();
        let budget = self.budget(seat);
        let before = exposure.worst(range);
        let most = exposure.max_size(range, order.side, order.price, budget);
        let stack = self.stack(seat);
        let what = format!("{} {} @ {}", order.side.as_str(), order.size, order.price);
        let reason = if crosses_locked {
            Some("forced_locked")
        } else if !order.ioc && still_resting >= self.rules.max_open_orders {
            Some("too_many_orders")
        } else if order.size > most {
            Some("over_limit")
        } else {
            None
        };
        self.orders_checked += 1;
        let after = exposure
            .with(order.side, order.price, order.size)
            .worst(range);
        let seat_id = self.seats[seat].id.clone();
        let body = json!({
            "hand": number, "round": round, "seat_id": seat_id,
            "order": {"side": order.side.as_str(), "price": order.price, "size": order.size,
                      "tif": if order.ioc { "ioc" } else { "gtc" }},
            "accepted": reason.is_none(), "reason": reason, "max_size": most,
            "worst_loss": if reason.is_none() { after } else { before },
            "worst_before": before, "budget": budget, "stack": stack,
            "fees": self.hand.as_ref().map_or(0, |h| h.fee(seat)),
            "sum_range": [range.0, range.1],
        });
        if let Some(reason) = reason {
            ctx.record("ts.order", body, Visibility::Admin);
            let (text, data) = match reason {
                "over_limit" => (
                    format!("Your {what} was over the limit: at most {most}."),
                    json!({"reason": reason, "max_size": most}),
                ),
                "too_many_orders" => (
                    format!(
                        "Your {what} was refused: {} orders already rest.",
                        self.rules.max_open_orders
                    ),
                    json!({"reason": reason}),
                ),
                _ => (
                    format!("Your {what} would cross your own forced quote before round 2."),
                    json!({"reason": reason}),
                ),
            };
            self.reject(ctx, seat, text, data);
            return;
        }
        if after > budget.max(before) {
            self.limit_breaches += 1;
        }
        ctx.record("ts.order", body, Visibility::Admin);
        for id in crossing {
            let _ = self.ex.cancel(account, botshot_exchange::OrderId(id));
        }
        self.submit(
            ctx,
            seat,
            order.side,
            order.price,
            order.size,
            order.ioc,
            false,
        );
    }

    /// Sends an order to the exchange and books its fills.
    #[allow(clippy::too_many_arguments)]
    fn submit(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        side: Side,
        price: i64,
        size: i64,
        ioc: bool,
        forced: bool,
    ) {
        let Some(market) = self.hand.as_ref().map(|h| h.market) else {
            return;
        };
        let account = self.seats[seat].account;
        let exchange_order = if ioc {
            Order::ioc(market, exchange_side(side), price as f64, size as f64)
        } else {
            Order::limit(market, exchange_side(side), price as f64, size as f64)
        };
        let report = match self.ex.submit(account, exchange_order) {
            Ok(report) => report,
            Err(reject) => {
                let id = self.seats[seat].id.clone();
                ctx.record(
                    "ts.order",
                    json!({"seat_id": id, "exchange_refused": format!("{reject:?}")}),
                    Visibility::Admin,
                );
                return;
            }
        };
        if report.resting > 0.0
            && let Some(hand) = self.hand.as_mut()
        {
            hand.tags.insert(report.order_id.0, (seat, forced));
        }
        self.book_fills(ctx, seat, side, &report);
    }

    fn book_fills(&mut self, ctx: &mut StageCtx, taker: usize, side: Side, report: &OrderReport) {
        for trade in &report.fills {
            let Some(&maker) = self.by_account.get(&trade.maker.0) else {
                continue;
            };
            let price = trade.price.round() as i64;
            let size = trade.size.round() as i64;
            let (buyer, seller) = match side {
                Side::Buy => (taker, maker),
                Side::Sell => (maker, taker),
            };
            let now = ctx.clock_ms();
            self.trade_seq += 1;
            let id = self.trade_seq;
            let hand = self.hand.as_mut().expect("a hand is in progress");
            let maker_forced = trade
                .maker_order
                .and_then(|o| hand.tags.get(&o.0))
                .is_some_and(|(_, forced)| *forced);
            let entry = hand.pos.entry(buyer).or_insert((0, 0));
            entry.0 += size;
            entry.1 += size * price;
            let entry = hand.pos.entry(seller).or_insert((0, 0));
            entry.0 -= size;
            entry.1 -= size * price;
            if maker_forced {
                let entry = hand.forced_pos.entry(maker).or_insert((0, 0));
                let sign = if maker == buyer { 1 } else { -1 };
                entry.0 += sign * size;
                entry.1 += sign * size * price;
            }
            hand.volume += size;
            let number = hand.number;
            hand.tape.push(TradeRow {
                id,
                at_ms: now,
                price,
                size,
                buyer,
                seller,
                aggressor: side,
            });
            self.volume += size;
            for who in [buyer, seller] {
                self.seats[who].stats.fills += 1;
                self.seats[who].stats.volume += size;
            }
            let (b, s) = (self.seats[buyer].id.clone(), self.seats[seller].id.clone());
            ctx.doc()
                .append("trades", json!([now, number, price, size]));
            ctx.doc().event(
                DocEventDraft::new(
                    "fill",
                    format!(
                        "{} buys {size} from {} at {price}.",
                        self.seats[buyer].name, self.seats[seller].name
                    ),
                )
                .seat(&self.seats[taker].id.clone())
                .data(
                    json!({"trade_id": id, "buyer": b, "seller": s, "price": price, "size": size}),
                ),
            );
        }
    }

    // ---- Calls -----------------------------------------------------------------------------------

    fn ask(&mut self, ctx: &mut StageCtx, seat: usize, purpose: Purpose) {
        let Some(obs) = self.observe(seat, purpose) else {
            return;
        };
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let s = &self.seats[seat];
        let talk = s.knobs.table_talk;
        let (schema, name, offline) = match purpose {
            Purpose::Quote => (
                agent::quote_schema(hand.n, self.rules.chat_max_bytes, talk),
                agent::QUOTE_SCHEMA,
                agent::offline_quote(obs.clone(), s.params),
            ),
            Purpose::Round => (
                agent::round_schema(
                    hand.n,
                    self.rules.max_open_orders,
                    self.rules.chat_max_bytes,
                    talk,
                ),
                agent::ROUND_SCHEMA,
                agent::offline_round(obs.clone(), s.params),
            ),
        };
        let spec = CallSpec {
            model: self.rules.model.clone(),
            system: s.system.clone(),
            messages: vec![Message {
                role: Role::User,
                content: obs.render(),
            }],
            schema: Some(schema),
            schema_name: name.into(),
            max_tokens: agent::MAX_TOKENS,
            temperature: s.knobs.temperature,
            seed: self.seeds.next_u64(),
            deadline: Duration::from_millis(self.rules.answer_ms),
            offline: Some(offline),
            tag: CallTag {
                seat_id: Some(s.id.clone()),
                purpose: purpose.as_str().into(),
            },
        };
        let pending = ctx.models().start(spec);
        let s = &mut self.seats[seat];
        s.usage.calls += 1;
        s.thinking = true;
        let pauses = ctx.pauses();
        self.calls.insert(
            seat,
            InFlight {
                purpose,
                pending,
                pauses,
            },
        );
    }

    /// Takes every answer that has arrived: reasoning and chat reach the document at once; the
    /// rest waits for the mark.
    fn collect(&mut self, ctx: &mut StageCtx) {
        let seats: Vec<usize> = self.calls.keys().copied().collect();
        for seat in seats {
            let Some(result) = self
                .calls
                .get_mut(&seat)
                .and_then(|call| call.pending.try_take())
            else {
                continue;
            };
            let call = self.calls.remove(&seat).expect("a call in flight");
            if call.pauses != ctx.pauses() {
                // Asked before a pause: the phase is voided and asked again, so the answer and
                // its chat line are discarded rather than said after the resume.
                let s = &mut self.seats[seat];
                s.thinking = false;
                s.usage.tokens += result.usage.prompt_tokens + result.usage.completion_tokens;
                if let Some(cost) = result.usage.cost_usd {
                    *s.usage.cost_usd.get_or_insert(0.0) += cost;
                }
                continue;
            }
            self.arrive(ctx, seat, call.purpose, result);
        }
    }

    fn arrive(&mut self, ctx: &mut StageCtx, seat: usize, purpose: Purpose, result: CallResult) {
        let parsed = match (&result.status, &result.json) {
            (CallStatus::Ok, Some(json)) => match purpose {
                Purpose::Quote => agent::read_quote(json).map(Arrived::Quote),
                Purpose::Round => agent::read_round(json).map(Arrived::Round),
            },
            _ => None,
        };
        let status = match (result.status, parsed.is_some()) {
            (CallStatus::Ok, true) => "ok",
            (CallStatus::Ok, false) | (CallStatus::Invalid, _) => "invalid",
            (CallStatus::Late, _) => "late",
            (CallStatus::Failed, _) => "failed",
        };
        {
            let s = &mut self.seats[seat];
            s.thinking = false;
            s.usage.tokens += result.usage.prompt_tokens + result.usage.completion_tokens;
            if let Some(cost) = result.usage.cost_usd {
                *s.usage.cost_usd.get_or_insert(0.0) += cost;
            }
            match status {
                "late" => s.usage.late += 1,
                "failed" => s.usage.failed += 1,
                // An invalid quote is counted when its default is posted.
                "invalid" if purpose == Purpose::Round => s.usage.invalid += 1,
                _ => {}
            }
            s.last_answer = result
                .json
                .clone()
                .unwrap_or_else(|| Value::String(result.text.clone()));
            s.last_call = Some(json!({
                "purpose": purpose.as_str(), "status": status, "latency_ms": result.latency_ms,
                "error": result.error,
            }));
        }
        if status == "invalid" && purpose == Purpose::Quote {
            // Counted, with the fee, when the default goes up.
            self.seats[seat].usage.invalid += 1;
            if let Some(call) = self.seats[seat].last_call.as_mut() {
                call["status"] = json!("invalid");
            }
            return;
        }
        let Some(parsed) = parsed else {
            return;
        };
        let (reasoning, talk) = match &parsed {
            Arrived::Quote(a) => (&a.reasoning, &a.talk),
            Arrived::Round(a) => (&a.reasoning, &a.talk),
        };
        let reasoning = clean(reasoning, agent::REASONING_MAX);
        self.seats[seat].reasoning = (!reasoning.is_empty()).then_some(reasoning);
        let talk = talk.clone();
        self.speak(ctx, seat, &talk);
        self.arrived.insert(seat, parsed);
    }

    /// A line said at the table, shown as it arrives.
    fn speak(&mut self, ctx: &mut StageCtx, seat: usize, talk: &Talk) {
        if !self.seats[seat].knobs.table_talk {
            return;
        }
        let Some(say) = &talk.say else {
            return;
        };
        let text = clean(say, self.rules.chat_max_bytes);
        if text.is_empty() {
            return;
        }
        let now = ctx.clock_ms();
        let Some(hand) = self.hand.as_mut() else {
            return;
        };
        let number = hand.number(seat);
        hand.chat.push(ChatRow {
            from: seat,
            text: text.clone(),
            claimed: talk.claimed,
            at_ms: now,
        });
        let bluff = talk.claimed.map(|c| Some(c) != number);
        let s = &mut self.seats[seat];
        s.stats.chat_lines += 1;
        if talk.claimed.is_some() {
            s.stats.claims += 1;
        }
        if bluff == Some(true) {
            s.stats.bluffs += 1;
        }
        s.say = Some(SayShown {
            text: text.clone(),
            claimed: talk.claimed,
            bluff,
            at_ms: now,
        });
        let (name, id) = (s.name.clone(), s.id.clone());
        let tag = match (talk.claimed, bluff) {
            (Some(_), Some(true)) => " BLUFF",
            (Some(_), Some(false)) => " TRUE",
            _ => "",
        };
        ctx.doc().event(
            DocEventDraft::new("chat", format!("{name}: \"{text}\"{tag}"))
                .seat(&id)
                .data(
                    json!({"from": id, "text": text, "claimed_number": talk.claimed,
                             "bluff": bluff}),
                ),
        );
    }

    /// What a seat is told: the observation of the design page, section 5.
    fn observe(&self, seat: usize, purpose: Purpose) -> Option<Obs> {
        let hand = self.hand.as_ref()?;
        let now = self.now_ms;
        let n = hand.n;
        let number = hand.number(seat)?;
        let range = limit::sum_range(number, n);
        let (position, paid) = hand.pos(seat);
        let exposure = self.exposure(seat);
        let worst = exposure.worst(range);
        let budget = match purpose {
            // A blind's quote is checked against its whole stack.
            Purpose::Quote => self.stack(seat) - hand.fee(seat),
            Purpose::Round => self.budget(seat),
        };
        let orders = self
            .ex
            .orders(self.seats[seat].account)
            .into_iter()
            .filter(|o| o.market == hand.market)
            .map(|o| agent::OrderObs {
                id: o.id.0,
                side: if o.side == ExSide::Buy { "buy" } else { "sell" },
                price: o.price.round() as i64,
                size: o.size.round() as i64,
                forced: hand.tags.get(&o.id.0).is_some_and(|(_, f)| *f),
            })
            .collect();
        let you = agent::You {
            seat_id: self.seats[seat].id.clone(),
            name: self.name(seat),
            number,
            stack: self.stack(seat),
            position,
            avg_price: (position != 0).then(|| round1(paid as f64 / position as f64)),
            orders,
            limit: agent::LimitObs {
                sum_range: [range.0, range.1],
                worst_loss: worst,
                room: (budget - worst).max(0),
            },
        };
        let (lo, hi) = limit::price_range(n);
        let blinds = hand
            .blinds
            .iter()
            .filter_map(|&b| {
                let f = hand.forced.get(&b)?;
                Some(agent::BlindObs {
                    seat_id: self.seats[b].id.clone(),
                    name: self.name(b),
                    bid: f.bid,
                    ask: f.ask,
                    size: f.size,
                    default: f.default,
                })
            })
            .collect();
        let table = agent::TableObs {
            seats_in_hand: n,
            price_range: [lo, hi],
            blind: hand.blind,
            max_width: self.rules.max_width,
            max_open_orders: self.rules.max_open_orders,
            blinds,
            level_ends_in_s: self.blinds.ends_in_ms(now).map(|ms| ms.div_ceil(1000)),
        };
        let seats = hand
            .seats
            .iter()
            .filter(|&&other| other != seat)
            .map(|&other| agent::SeatObs {
                seat_id: self.seats[other].id.clone(),
                name: self.name(other),
                stack: self.stack(other),
                position: hand.pos(other).0,
                open_orders: self
                    .ex
                    .orders(self.seats[other].account)
                    .iter()
                    .filter(|o| o.market == hand.market)
                    .count(),
            })
            .collect();
        let book = self
            .ex
            .book(hand.market, 10)
            .map(|b| agent::BookObs {
                bids: b
                    .bids
                    .iter()
                    .map(|l| [l.price.round() as i64, l.size.round() as i64])
                    .collect(),
                asks: b
                    .asks
                    .iter()
                    .map(|l| [l.price.round() as i64, l.size.round() as i64])
                    .collect(),
            })
            .unwrap_or_default();
        let skip = hand.tape.len().saturating_sub(TAPE_TOLD);
        let tape = hand.tape[skip..]
            .iter()
            .map(|t| agent::TapeObs {
                price: t.price,
                size: t.size,
                buyer: self.name(t.buyer),
                seller: self.name(t.seller),
                ago_s: now.saturating_sub(t.at_ms) / 1000,
            })
            .collect();
        let skip = hand.chat.len().saturating_sub(CHAT_SHOWN);
        let chat = hand.chat[skip..]
            .iter()
            .map(|c| agent::ChatObs {
                from: self.name(c.from),
                text: c.text.clone(),
                claimed: c.claimed,
                ago_s: now.saturating_sub(c.at_ms) / 1000,
            })
            .collect();
        let history = self
            .history
            .iter()
            .rev()
            .take(HISTORY_TOLD)
            .map(|past| agent::HistoryObs {
                hand: past.hand,
                numbers: past
                    .numbers
                    .iter()
                    .map(|(&s, &c)| (self.name(s), c))
                    .collect(),
                sum: past.sum,
                your_pnl: past.deltas.get(&seat).copied().unwrap_or(0),
                claims: past
                    .claims
                    .iter()
                    .map(|&(s, claimed)| agent::ClaimObs {
                        from: self.name(s),
                        claimed,
                        truth: past.numbers.get(&s).copied().unwrap_or(0),
                    })
                    .collect(),
            })
            .collect();
        let rounds = self.rules.rounds();
        let round = match purpose {
            Purpose::Quote => None,
            Purpose::Round => hand.round,
        };
        let quote = (purpose == Purpose::Quote).then(|| {
            let (bid, ask) = limit::default_prices(n, self.rules.max_width);
            let safe = limit::safe_prices(number, n, self.rules.max_width);
            let required = hand.required.get(&seat).copied().unwrap_or(0);
            let fee = hand.blind * self.rules.late_fee;
            agent::QuoteDuty {
                rule: format!(
                    "You are a blind: post bid and ask at most {w} apart with size at least \
                     {required}. A smaller size, a wider quote or one over your limit is \
                     replaced by the default {bid} / {ask} and costs you {fee} chips. \
                     {sb} / {sa} always fits.",
                    w = self.rules.max_width,
                    sb = safe.0,
                    sa = safe.1,
                ),
                required,
                max_width: self.rules.max_width,
                default_bid: bid,
                default_ask: ask,
                late_fee: fee,
                safe_bid: safe.0,
                safe_ask: safe.1,
            }
        });
        Some(Obs {
            hand: hand.number,
            round,
            rounds_left: rounds - round.unwrap_or(0),
            you,
            table,
            seats,
            book,
            tape,
            chat,
            history,
            quote,
        })
    }

    // ---- Settlement ------------------------------------------------------------------------------

    fn open_deal(&mut self, ctx: &mut StageCtx, hand: &Hand) {
        let verified = hand.opening.clone().open(&hand.commitment).is_ok();
        if verified {
            self.deals_verified += 1;
        }
        ctx.record(
            "ts.deal_open",
            json!({"hand": hand.number, "numbers": hand.opening.value["numbers"],
                   "salt": hand.opening.salt, "commitment": hand.commitment.digest}),
            Visibility::Public,
        );
    }

    fn settle(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let Some(hand) = self.hand.take() else {
            return;
        };
        self.calls.clear();
        self.arrived.clear();
        self.open_deal(ctx, &hand);
        let sum = hand.sum;
        let _ = self.ex.settle(hand.market, sum as f64);
        let mut deltas: BTreeMap<usize, i64> = BTreeMap::new();
        for &seat in &hand.seats {
            deltas.insert(seat, limit::settle_value(hand.pos(seat), sum));
        }
        // Losers pay into the clearing account, then winners are paid from it.
        for (&seat, &delta) in &deltas {
            if delta < 0 {
                let id = self.seats[seat].id.clone();
                let amount = (-delta).min(self.table.balance(&id));
                if amount > 0 {
                    let _ = self.table.transfer(&id, CLEARING, amount, "settlement");
                }
            }
        }
        for (&seat, &delta) in &deltas {
            if delta > 0 {
                let id = self.seats[seat].id.clone();
                let _ = self.table.transfer(CLEARING, &id, delta, "settlement");
            }
        }
        let mut fees: BTreeMap<usize, i64> = BTreeMap::new();
        for (&seat, &fee) in &hand.fees {
            let id = self.seats[seat].id.clone();
            let paid = fee.min(self.table.balance(&id));
            if paid > 0 {
                let _ = self.table.transfer(&id, HOUSE, paid, "late fee");
            }
            fees.insert(seat, paid);
        }
        let mut per_seat = serde_json::Map::new();
        for &seat in &hand.seats {
            let delta = deltas[&seat];
            let fee = fees.get(&seat).copied().unwrap_or(0);
            let (p, c) = hand.pos(seat);
            let (fp, fc) = hand.forced_pos.get(&seat).copied().unwrap_or((0, 0));
            let forced_pnl = limit::settle_value((fp, fc), sum);
            let stack = self.stack(seat);
            let s = &mut self.seats[seat];
            s.stats.pnl_forced += forced_pnl;
            s.stats.pnl_other += delta - forced_pnl;
            s.stats.fees += fee;
            s.peak = s.peak.max(stack);
            s.delta = Some(delta - fee);
            per_seat.insert(
                s.id.clone(),
                json!({"position": p, "paid": c, "delta": delta, "fee": fee, "stack": stack}),
            );
            let swing = (delta - fee).abs();
            if self
                .biggest_swing
                .as_ref()
                .is_none_or(|(_, _, best)| swing > best.abs())
            {
                self.biggest_swing = Some((hand.number, s.id.clone(), delta - fee));
            }
        }
        ctx.record(
            "ts.settlement",
            json!({"hand": hand.number, "sum": sum, "seats": per_seat}),
            Visibility::Public,
        );
        let best = deltas
            .iter()
            .map(|(&s, &d)| (s, d - fees.get(&s).copied().unwrap_or(0)))
            .max_by_key(|&(s, d)| (d, std::cmp::Reverse(s)));
        let text = match best {
            Some((seat, delta)) if delta > 0 => format!(
                "Hand {} settles at {sum}. {} {}.",
                hand.number,
                self.name(seat),
                signed(delta)
            ),
            _ => format!("Hand {} settles at {sum}. Nobody traded.", hand.number),
        };
        let id_map = |m: &BTreeMap<usize, i64>| -> BTreeMap<String, i64> {
            m.iter()
                .map(|(&s, &v)| (self.seats[s].id.clone(), v))
                .collect()
        };
        let deltas_by_id = id_map(&deltas);
        let fees_by_id = id_map(&fees);
        let numbers_by_id = id_map(&hand.numbers);
        ctx.doc()
            .event(DocEventDraft::new("settled", text).data(json!({
                "hand": hand.number, "sum": sum, "deltas": deltas_by_id, "fees": fees_by_id,
            })));
        let last = hand.tape.last().map(|t| t.price);
        ctx.doc().append("sums", json!([hand.number, sum, last]));
        // Busts, against the blind the next hand would be dealt at.
        let busted = self.busts(ctx, &hand, true);
        self.settlement = Some(json!({
            "hand": hand.number, "sum": sum, "numbers": numbers_by_id, "deltas": deltas_by_id,
            "fees": fees_by_id, "busts": busted,
        }));
        // The crowd's bets on who busts next.
        if let Some(payout) = self.crowd.settle_busts(&busted) {
            let names: Vec<String> = busted.iter().map(|id| self.name_of(id)).collect();
            let called = names.join(" and ");
            let text = if payout.winners == 0 {
                format!(
                    "Nobody called {called}: the pool of {} carries.",
                    thousands(payout.pool)
                )
            } else {
                format!(
                    "Pool of {} paid to {} who called {called}.",
                    thousands(payout.pool),
                    payout.paid.len()
                )
            };
            ctx.doc()
                .event(DocEventDraft::new("bets_paid", text).data(json!({
                    "seats": busted, "pool": payout.pool, "winners": payout.paid.len(),
                })));
            ctx.record(
                "ts.crowd",
                json!({"kind": "payout", "hand": hand.number, "seats": busted,
                       "pool": payout.pool, "paid": payout.paid, "remainder": payout.remainder,
                       "carried": self.crowd.carried}),
                Visibility::Public,
            );
            self.append_pool(ctx);
        }
        let claims = hand
            .chat
            .iter()
            .filter_map(|c| Some((c.from, c.claimed?)))
            .collect();
        self.history.push_back(Past {
            hand: hand.number,
            numbers: hand.numbers.clone(),
            sum,
            deltas: deltas
                .iter()
                .map(|(&s, &d)| (s, d - fees.get(&s).copied().unwrap_or(0)))
                .collect(),
            claims,
        });
        while self.history.len() > HISTORY_TOLD {
            self.history.pop_front();
        }
        self.append_stacks(ctx);
        self.check(ctx, hand.number);
        // The hand stays on screen through the settlement phase.
        self.hand = Some(hand);
    }

    /// Seats out after a settlement: stacks below the floor, and disqualified seats. Returns
    /// the seats that bust (not the disqualified).
    fn busts(&mut self, ctx: &mut StageCtx, hand: &Hand, floor_applies: bool) -> Vec<String> {
        let next_level = self.blinds.level(self.now_ms);
        let floor = self.blinds.blind(next_level) * self.rules.max_width;
        let mut busted: Vec<usize> = hand
            .seats
            .iter()
            .copied()
            .filter(|&s| {
                floor_applies && self.seats[s].disqualified.is_none() && self.stack(s) < floor
            })
            .collect();
        busted.sort_by_key(|&s| {
            (
                std::cmp::Reverse(self.stack(s)),
                std::cmp::Reverse(self.seats[s].before),
                s,
            )
        });
        let disqualified: Vec<usize> = hand
            .seats
            .iter()
            .copied()
            .filter(|&s| self.seats[s].disqualified.is_some())
            .collect();
        // A rising floor can catch every seat left in one settlement; the table then keeps its
        // largest stack, who wins as the last seat, rather than ending with nobody in.
        if !busted.is_empty()
            && busted.len() + disqualified.len() == self.seats.iter().filter(|s| s.is_in()).count()
        {
            busted.remove(0);
        }
        for &seat in busted.iter().chain(disqualified.iter()) {
            let stack = self.stack(seat);
            let before = self.seats[seat].before;
            self.seats[seat].out = Some(Out {
                hand: hand.number,
                stack,
                before,
                disqualified: self.seats[seat].disqualified.is_some(),
            });
        }
        let ranking = self.ranking();
        for &seat in busted.iter().chain(disqualified.iter()) {
            let rank = ranking.iter().position(|&s| s == seat).unwrap_or(0) as u32 + 1;
            let stack = self.stack(seat);
            let id = self.seats[seat].id.clone();
            let name = self.name(seat);
            let dq = self.seats[seat].disqualified.clone();
            ctx.record(
                "ts.bust",
                json!({"seat_id": id, "hand": hand.number, "stack": stack, "floor": floor,
                       "rank": rank, "disqualified": dq}),
                Visibility::Public,
            );
            let text = match &dq {
                Some(reason) => format!(
                    "{name} is disqualified ({reason}), out in {} with {} chips.",
                    ordinal(rank),
                    thousands(stack)
                ),
                None => format!(
                    "{name} is out in {} with {} chips.",
                    ordinal(rank),
                    thousands(stack)
                ),
            };
            ctx.doc().event(
                DocEventDraft::new("eliminated", text)
                    .seat(&id)
                    .data(json!({"seat_id": id, "hand": hand.number, "stack": stack,
                                 "rank": rank})),
            );
        }
        busted.iter().map(|&s| self.seats[s].id.clone()).collect()
    }

    /// The organizer voided the hand: orders cancelled, numbers opened for the record, no
    /// settlement, fees waived.
    fn void(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        self.calls.clear();
        self.arrived.clear();
        for seat in &mut self.seats {
            seat.thinking = false;
        }
        let Some(hand) = self.hand.take() else {
            return;
        };
        for &seat in &hand.seats {
            let _ = self.ex.cancel_market(self.seats[seat].account, hand.market);
        }
        self.open_deal(ctx, &hand);
        ctx.record(
            "ts.settlement",
            json!({"hand": hand.number, "voided": true, "sum": hand.sum}),
            Visibility::Public,
        );
        // A disqualified seat still goes out at the end of the hand, void or not; nobody busts.
        self.busts(ctx, &hand, false);
        self.settlement = Some(json!({
            "hand": hand.number, "sum": hand.sum, "voided": true,
            "numbers": hand.numbers.iter().map(|(&s, &c)| (self.seats[s].id.clone(), json!(c))).collect::<serde_json::Map<_, _>>(),
            "deltas": {}, "fees": {}, "busts": [],
        }));
        self.append_stacks(ctx);
        self.check(ctx, hand.number);
        self.hand = Some(hand);
    }

    /// The conservation checks, after every hand: in the admin document and the record.
    fn check(&mut self, ctx: &mut StageCtx, hand: u32) {
        let stacks: i64 = self.seats.iter().map(|s| self.table.balance(&s.id)).sum();
        let house = self.table.balance(HOUSE);
        let clearing = self.table.balance(CLEARING);
        let total = self.seats.len() as i64 * self.rules.start_stack;
        let min_stack = self
            .seats
            .iter()
            .map(|s| self.table.balance(&s.id))
            .min()
            .unwrap_or(0);
        let ok = stacks + house == total
            && clearing == 0
            && self.table.check().is_ok()
            && min_stack >= 0;
        let ledger = json!({"stacks": stacks, "house": house, "total": total, "ok": ok});
        let crowd = self.crowd.check();
        let limit = json!({"orders_checked": self.orders_checked,
                           "over_limit_accepted": self.limit_breaches, "min_stack": min_stack});
        ctx.record(
            "ts.checks",
            json!({"hand": hand, "ledger": ledger, "crowd": crowd, "limit": limit}),
            Visibility::Admin,
        );
        self.checks = json!({"ledger": ledger, "crowd_ledger": crowd});
    }

    // ---- Ranking and the end ---------------------------------------------------------------------

    /// Seats best first (see [`super::results::rank`]).
    pub fn ranking(&self) -> Vec<usize> {
        let rows: Vec<RankIn> = (0..self.seats.len())
            .map(|seat| {
                let s = &self.seats[seat];
                RankIn {
                    seat,
                    stack: self.stack(seat),
                    before: s.before,
                    defaults: s.stats.defaults,
                    draw: self.tiebreak[seat],
                    out: s
                        .out
                        .as_ref()
                        .map(|o| (o.hand, o.stack, o.before, o.disqualified)),
                }
            })
            .collect();
        rank(&rows)
    }

    /// The winner once the stage is over: the top of the ranking.
    pub fn winner(&self) -> Option<usize> {
        self.ended.and(self.ranking().first().copied())
    }

    fn cancel(&mut self, ctx: &mut StageCtx) {
        if let Some(hand) = self.hand.take() {
            self.open_deal(ctx, &hand);
        }
        let (refunds, kept) = self.crowd.close();
        ctx.record(
            "ts.crowd",
            json!({"kind": "close", "voided": true, "refunds": refunds, "kept": kept}),
            Visibility::Public,
        );
    }

    fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        self.now_ms = ctx.clock_ms();
        self.phase = Phase::Over;
        self.phase_ends = None;
        let (refunds, kept) = self.crowd.close();
        ctx.record(
            "ts.crowd",
            json!({"kind": "close", "refunds": refunds, "kept": kept}),
            Visibility::Public,
        );
        self.append_pool(ctx);
        let by = self.ended.unwrap_or("bell");
        let ranking = self.ranking();
        // A tie for first at the bell that only the draw settled is announced.
        if by == "bell" && ranking.len() >= 2 {
            let (a, b) = (ranking[0], ranking[1]);
            let (sa, sb) = (&self.seats[a], &self.seats[b]);
            if sa.is_in()
                && sb.is_in()
                && self.stack(a) == self.stack(b)
                && sa.before == sb.before
                && sa.stats.defaults == sb.stats.defaults
            {
                let text = format!("Tie at the bell: {} wins the draw.", sa.name);
                let id = sa.id.clone();
                ctx.doc().event(
                    DocEventDraft::new("ruling", text.clone())
                        .seat(&id)
                        .data(json!({"seat_id": id, "text": text})),
                );
            }
        }
        let winner = ranking.first().copied();
        let hands = self.hands;
        let text = match (winner, by) {
            (Some(w), "bell") => format!("{} wins at the bell after {hands} hands.", self.name(w)),
            (Some(w), _) => format!(
                "{} wins, the last seat at the table, after {hands} hands.",
                self.name(w)
            ),
            (None, _) => "The table is empty.".into(),
        };
        let winner_id = winner.map(|w| self.seats[w].id.clone());
        ctx.doc().event(
            DocEventDraft::new("stage_ended", text)
                .data(json!({"winner": winner_id, "by": by, "hands": hands})),
        );
        self.refresh(ctx);
        ctx.publish();
        super::results::end(self, by, &ranking)
    }

    pub fn name_of(&self, id: &str) -> String {
        self.seats
            .iter()
            .find(|s| s.id == id)
            .map_or_else(|| id.to_string(), |s| s.name.clone())
    }

    fn append_stacks(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        let mut point = vec![json!(now), json!(self.hands)];
        point.extend(self.seats.iter().map(|s| json!(self.table.balance(&s.id))));
        ctx.doc().append("stacks", Value::Array(point));
    }

    pub(super) fn append_pool(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        let pool = self.crowd.pool();
        ctx.doc().append("pool", json!([now, pool]));
    }

    pub(super) fn hand_level(&self) -> u32 {
        self.hand.as_ref().map_or(self.level, |h| h.level)
    }

    pub(super) fn seat_index(&self, id: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.id == id)
    }

    pub(super) fn mark_void(&mut self) -> Option<u32> {
        let hand = self.hand.as_mut()?;
        if matches!(self.phase, Phase::Settle | Phase::Break | Phase::Over) {
            return None;
        }
        hand.voided = true;
        Some(hand.number)
    }

    pub(super) fn set_level(&mut self, level: u32) {
        self.blinds.set(self.now_ms, level);
        self.organizer_set = true;
    }
}

fn sha(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn count_word(n: usize) -> String {
    match n {
        2 => "Two".into(),
        3 => "Three".into(),
        4 => "Four".into(),
        5 => "Five".into(),
        6 => "Six".into(),
        7 => "Seven".into(),
        8 => "Eight".into(),
        other => other.to_string(),
    }
}

pub(crate) fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}
