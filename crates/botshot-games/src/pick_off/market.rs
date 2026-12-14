//! Pick-Off's market with no host around it: the book the makers quote on, the step in the
//! page's order, crowd and backfill orders, the jumps and their tips, pick-offs, the flow bonus
//! and the ledger checks.
//!
//! The stage wraps an [`Engine`] with the show clock, actions and the live document; the
//! `pick_off_market` example drives one directly to dump training rows and sweep the house
//! makers. Both play exactly this code, so the makers are trained and judged on what a match is.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Instant;

use botshot_exchange::{
    AccountConfig, AccountId, Exchange, FairRegime, Fees, MakerConfig, MarketConfig, MarketId,
    MarketKind, NoiseConfig, Order, Quote, Side,
};
use botshot_kit::{DocEventDraft, Layout, Policy, PolicyError, Rng, Visibility};
use serde_json::{Value, json};

use super::schedule::{self, JumpPlan, Schedule, side_word};
use super::settings::Rules;

/// Cash units per credit: the exchange keeps cash in hundred-millionths.
pub const UNITS: i128 = 100_000_000;
/// Cash units of one tick on one lot.
pub const TICK_UNITS: i128 = 1_000_000;
pub const OBS_LEN: usize = 32;
pub const STATE_LEN: usize = 16;
pub const ACTION_LEN: usize = 4;
/// The maker contract (`docs/games/pick-off.md`, section 5).
pub const LAYOUT: Layout = Layout {
    name: "maker/1",
    observation: OBS_LEN,
    state: STATE_LEN,
    action: ACTION_LEN,
};
/// How much faster noise takers order in a herd: a herd moves about as many lots a step as
/// the tipped do, so only who is trading tells them apart.
const HERD_PACE: f64 = 4.0;
pub const MARKET: &str = "PICK";
/// Steps the observation's windows look back.
const WINDOW: u64 = 20;
/// Steps a fill's markouts stay in the observation once matured.
const MARKOUT_KEEP: u64 = 60;
/// A spectator or backfill trader under this share of `crowd_start` in equity may only reduce.
const FUNDS_FLOOR: f64 = 0.05;
/// How often the backfill head count is set, in show time.
const BACKFILL_EVERY_MS: u64 = 10_000;
/// Steps between two `po.checks` frames.
const CHECKS_EVERY: u64 = 50;
/// `pulled`: a side moved out by this many ticks within two steps, at most once in this long a
/// seat. Readers widen over a step or two as flow builds, so one step alone rarely shows it.
const PULL_TICKS: i64 = 10;
const PULL_GAP_MS: u64 = 10_000;
/// `swarm`: a seat took this share of crowd gross over the last 10 s, at least this many lots
/// from this many takers, once in 20 s. Half, not more: with eight makers sharing the inside, a
/// live crowd of thirty rarely gave one maker 60 %.
const SWARM_SHARE: f64 = 0.5;
const SWARM_LOTS: i64 = 30;
const SWARM_TAKERS: usize = 5;
const SWARM_SPAN_MS: u64 = 10_000;
const SWARM_GAP_MS: u64 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Warmup,
    Trading,
    Over,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Trading => "trading",
            Self::Over => "over",
        }
    }
}

/// Calls that gave no action, by why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Faults {
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
}

impl Faults {
    pub fn json(&self) -> Value {
        json!({"late": self.late, "invalid": self.invalid, "failed": self.failed})
    }

    pub fn total(&self) -> u32 {
        self.late + self.invalid + self.failed
    }
}

/// What a maker asks for, in ticks and lots, before room and the other makers cut it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Intent {
    pub d_bid: i64,
    pub d_ask: i64,
    pub bid_size: i64,
    pub ask_size: i64,
}

impl Intent {
    /// What a maker quotes before it has given a valid action: the widest quote, the least size.
    pub fn default_for(rules: &Rules) -> Self {
        Self {
            d_bid: rules.max_offset_ticks,
            d_ask: rules.max_offset_ticks,
            bid_size: rules.min_quote_lots,
            ask_size: rules.min_quote_lots,
        }
    }

    /// Section 5's rule from an action to offsets and sizes. `None` when a value is not finite.
    pub fn from_action(rules: &Rules, action: &[f32]) -> Option<Self> {
        if action.len() != ACTION_LEN || action.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let offset = |a: f32| {
            let d = (f64::from(a) * rules.max_offset_ticks as f64).round();
            (d.clamp(
                -(rules.max_skew_ticks as f64),
                rules.max_offset_ticks as f64,
            )) as i64
        };
        let size = |a: f32| {
            let s = ((f64::from(a) + 1.0) / 2.0 * rules.max_quote_lots as f64).round();
            (s.clamp(rules.min_quote_lots as f64, rules.max_quote_lots as f64)) as i64
        };
        let d_bid = offset(action[0]);
        let mut d_ask = offset(action[1]);
        if d_bid + d_ask < rules.min_width_ticks {
            d_ask = rules.min_width_ticks - d_bid;
        }
        Some(Self {
            d_bid,
            d_ask,
            bid_size: size(action[2]),
            ask_size: size(action[3]),
        })
    }
}

/// The last call, for the seat's own view.
#[derive(Debug, Clone, PartialEq)]
pub struct LastCall {
    pub observation: Vec<f32>,
    pub action: Vec<f32>,
    pub status: &'static str,
    pub micros: u64,
}

/// A maker's posted quote this step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Posted {
    /// Price in ticks and size in lots, per side.
    pub bid: Option<(i64, i64)>,
    pub ask: Option<(i64, i64)>,
    pub d_bid: i64,
    pub d_ask: i64,
    pub clamped: bool,
    pub full: Option<Side>,
    /// Equity under the floor: only the side that reduces the position is quoted.
    pub low_cash: bool,
}

pub struct Maker {
    pub seat_id: String,
    pub name: String,
    pub account: AccountId,
    pub policy: Option<Box<dyn Policy>>,
    /// No model ran at stage start: the default action every step.
    pub dark: bool,
    pub intent: Intent,
    pub posted: Posted,
    /// Posted offsets one and two steps before, for `pulled`.
    prev_d: [Option<(i64, i64)>; 2],
    pub status: &'static str,
    pub faults: Faults,
    pub last: Option<LastCall>,
    /// Calls, slowest and total micros.
    pub timing: (u64, u64, u64),
    pub out: bool,
    pub out_step: Option<u64>,
    pub bonus: i128,
    pub counted: i64,
    pub volume: i64,
    pub picked_lots: i64,
    pub picked_loss: i128,
    /// Per jump: id, position just before it, pick-off loss.
    pub jumps: Vec<(u32, i64, i128)>,
    pub last_fill_step: Option<u64>,
    pub uptime_steps: u64,
    /// Profit after each step, newest last, for `drain_60` and the board's delta.
    pub profit_hist: VecDeque<i128>,
    pub best_off: (f32, f32),
    pub queue_first: bool,
    last_pull_ms: Option<u64>,
    last_swarm_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakerKind {
    Spectator,
    Backfill,
}

/// A tip a taker holds until its jump.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TipHold {
    pub jump: u32,
    pub up: bool,
    pub band: [i64; 2],
    pub jump_step: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LastOrder {
    pub order_id: u64,
    pub side: Side,
    pub filled: i64,
    pub avg_price: Option<f64>,
}

pub struct Taker {
    /// `spectator_id`, or `bf01`….
    pub id: String,
    pub name: String,
    pub kind: TakerKind,
    pub account: Option<AccountId>,
    pub joined_ms: u64,
    pub last_trade_ms: Option<u64>,
    pub ready_ms: u64,
    pub trades: u32,
    pub orders: u32,
    pub kicked: bool,
    /// Jumps this taker was tipped for.
    pub tips: Vec<u32>,
    pub tip: Option<TipHold>,
    /// A tipped backfill trader after its jump, flattening.
    pub unwinding: bool,
    /// Backfill: trading now.
    pub on: bool,
    pub last: Option<LastOrder>,
    pub volume: i64,
}

/// One fill of a crowd or backfill order against a maker.
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub seq: u64,
    pub step: u64,
    pub at_ms: u64,
    pub taker: usize,
    pub maker: usize,
    pub taker_buys: bool,
    /// Ticks.
    pub price: i64,
    pub size: i64,
    pub counted: i64,
}

/// A jump that has happened.
#[derive(Debug, Clone, PartialEq)]
pub struct JumpDone {
    pub id: u32,
    pub step: u64,
    pub at_ms: u64,
    pub from: i64,
    pub to: i64,
    pub pct: f64,
    pub tipped: Vec<String>,
    /// Per maker: lots, loss in units, worst first.
    pub picked: Vec<(usize, i64, i128)>,
    pub tipped_take: i128,
}

/// A tip that is out.
#[derive(Debug, Clone, PartialEq)]
pub struct TipOut {
    pub jump: JumpPlan,
    pub step: u64,
    pub pool: Vec<String>,
    pub drawn: Vec<String>,
}

impl TipOut {
    pub fn record(&self, rules: &Rules) -> Value {
        json!({
            "id": self.jump.id, "jump_id": self.jump.id, "step": self.step,
            "pool": self.pool, "k": self.drawn.len(), "drawn": self.drawn,
            "direction": if self.jump.up() { "up" } else { "down" },
            "size_band": schedule::size_band(self.jump.pct()),
            "lead_steps": rules.tip_lead_steps(),
        })
    }
}

/// What the stage turns into record frames and document events.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Record(String, Value, Visibility),
    Event(DocEventDraft),
}

/// A crowd order the market refused: the page's error name and a sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub name: &'static str,
    pub message: String,
}

impl Refusal {
    fn new(name: &'static str, message: impl Into<String>) -> Self {
        Self {
            name,
            message: message.into(),
        }
    }
}

/// A crowd order the market took.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    pub order_id: u64,
    pub filled: i64,
    pub avg_price: Option<f64>,
    /// Per fill: maker index, price in ticks, lots.
    pub fills: Vec<(usize, i64, i64)>,
}

/// A maker as the stage hands it over.
pub struct MakerSeed {
    pub seat_id: String,
    pub name: String,
    pub policy: Option<Box<dyn Policy>>,
}

/// One point of the `flow` series: crowd buys and sells, backfill buys and sells, since the
/// last point. The stage takes it when it publishes a step, so people's orders, which arrive
/// between steps, are in the next point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepFlow {
    pub crowd: (i64, i64),
    pub backfill: (i64, i64),
}

pub struct Engine {
    pub rules: Rules,
    pub ex: Exchange,
    pub market: MarketId,
    pub makers: Vec<Maker>,
    pub takers: Vec<Taker>,
    index: BTreeMap<String, usize>,
    by_account: BTreeMap<AccountId, usize>,
    pub schedule: Schedule,
    base: u64,
    /// The step that ran last; 0 before the first.
    pub step: u64,
    /// `ref` in ticks after each step; `refs[0]` is the start.
    pub refs: Vec<i64>,
    pub fills: Vec<Fill>,
    seq: u64,
    next_order: u64,
    /// Bonus windows: 0 while warming up, then 1, 2, ….
    pub window: u32,
    pub window_first: u64,
    pub carry: i128,
    win_lots: BTreeMap<(usize, usize), i64>,
    pub counted_lots: i64,
    pub volume: i64,
    rows_quotes: Vec<Value>,
    rows_orders: Vec<Value>,
    rows_fills: Vec<Value>,
    bf_log: Vec<Value>,
    pub outbox: Vec<Out>,
    pub tip_now: Option<TipOut>,
    pub tips: Vec<TipOut>,
    pub jumps_done: Vec<JumpDone>,
    pub backfill_on: usize,
    pub backfill_peak: usize,
    pub step_flow: StepFlow,
    pub ledger: Ledger,
    pub orders_total: u32,
    pub bonus_paid: Vec<Value>,
    /// When set, the first seat's observation of every step, for the kit's training dump.
    pub seat0_seen: Option<Vec<[f32; OBS_LEN]>>,
}

/// The last ledger check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ledger {
    pub cash_sum: i128,
    pub positions_net: i64,
    pub zero_sum: i128,
    pub ok: bool,
}

/// Fair value as `ref`: rounded half up to the tick.
pub fn ref_ticks(fair: f64) -> i64 {
    (fair * 100.0 + 0.5 + 1e-9).floor() as i64
}

pub fn price(ticks: i64) -> f64 {
    ticks as f64 / 100.0
}

fn price_ticks(p: f64) -> i64 {
    (p * 100.0).round() as i64
}

/// Units as credits, to the cent.
pub fn credits(units: i128) -> f64 {
    (units as f64 / (UNITS as f64 / 100.0)).round() / 100.0
}

impl Engine {
    pub fn new(rules: Rules, base: u64, seeds: Vec<MakerSeed>) -> Self {
        let mut ex = Exchange::new(Rng::new(base, "exchange").next_u64());
        let cfg = MarketConfig {
            kind: MarketKind::Perpetual {
                initial_margin: 0.0,
                maintenance_margin: 0.0,
                liquidation_penalty: 0.0,
            },
            tick_size: rules.tick(),
            lot_size: 1.0,
            regime: FairRegime {
                volatility: rules.fair_vol_bps / 10_000.0,
                ..FairRegime::still()
            },
            makers: MakerConfig::off(),
            noise: NoiseConfig::off(),
            fees: Fees::default(),
            ..MarketConfig::perpetual(MARKET, rules.start_ref)
        };
        let market = ex.add_market(cfg).expect("the market's config is fixed");
        let mut makers = Vec::new();
        let mut by_account = BTreeMap::new();
        for (i, seed) in seeds.into_iter().enumerate() {
            let account = ex
                .open_account(AccountConfig {
                    cash: rules.maker_cash as f64,
                    cash_only: false,
                })
                .expect("a positive balance");
            ex.set_position_cap(account, market, Some(rules.max_inventory as f64))
                .expect("a market that exists");
            by_account.insert(account, i);
            makers.push(Maker {
                seat_id: seed.seat_id,
                name: seed.name,
                account,
                dark: seed.policy.is_none(),
                policy: seed.policy,
                intent: Intent::default_for(&rules),
                posted: Posted::default(),
                prev_d: [None; 2],
                status: "default",
                faults: Faults::default(),
                last: None,
                timing: (0, 0, 0),
                out: false,
                out_step: None,
                bonus: 0,
                counted: 0,
                volume: 0,
                picked_lots: 0,
                picked_loss: 0,
                jumps: Vec::new(),
                last_fill_step: None,
                uptime_steps: 0,
                profit_hist: VecDeque::new(),
                best_off: (1.0, 1.0),
                queue_first: false,
                last_pull_ms: None,
                last_swarm_ms: None,
            });
        }
        let mut scheduled = 0usize;
        let schedule = Schedule::draw(&rules, &mut Rng::new(base, "schedule"), |jumps, step| {
            for jump in &jumps[scheduled..] {
                ex.schedule(
                    market,
                    jump.step,
                    botshot_exchange::Event::Jump {
                        fraction: jump.fraction,
                    },
                )
                .expect("a jump after step 0");
            }
            scheduled = jumps.len();
            ex.peek_fair(market, step.saturating_sub(1))
                .unwrap_or(rules.start_ref)
        });
        for jump in &schedule.jumps[scheduled..] {
            ex.schedule(
                market,
                jump.step,
                botshot_exchange::Event::Jump {
                    fraction: jump.fraction,
                },
            )
            .expect("a jump after step 0");
        }
        let start = ref_ticks(rules.start_ref);
        let mut engine = Self {
            ex,
            market,
            makers,
            takers: Vec::new(),
            index: BTreeMap::new(),
            by_account,
            schedule,
            base,
            step: 0,
            refs: vec![start],
            fills: Vec::new(),
            seq: 0,
            next_order: 1,
            window: 0,
            window_first: 1,
            carry: 0,
            win_lots: BTreeMap::new(),
            counted_lots: 0,
            volume: 0,
            rows_quotes: Vec::new(),
            rows_orders: Vec::new(),
            rows_fills: Vec::new(),
            bf_log: Vec::new(),
            outbox: Vec::new(),
            tip_now: None,
            tips: Vec::new(),
            jumps_done: Vec::new(),
            backfill_on: 0,
            backfill_peak: 0,
            step_flow: StepFlow::default(),
            ledger: Ledger {
                cash_sum: 0,
                positions_net: 0,
                zero_sum: 0,
                ok: true,
            },
            orders_total: 0,
            bonus_paid: Vec::new(),
            seat0_seen: None,
            rules,
        };
        for n in 1..=engine.rules.backfill_target {
            let id = format!("bf{n:02}");
            let t = engine.add_taker(&id, &id, TakerKind::Backfill, 0);
            engine.open_account(t);
        }
        engine
    }

    // ---- Reads ---------------------------------------------------------------------------------

    pub fn phase_of(&self, step: u64) -> Phase {
        if step <= self.rules.warmup_steps() {
            Phase::Warmup
        } else if step <= self.rules.total_steps() {
            Phase::Trading
        } else {
            Phase::Over
        }
    }

    /// The phase between this step and the next: the next step's.
    pub fn phase(&self) -> Phase {
        self.phase_of(self.step + 1)
    }

    pub fn now_ref(&self) -> i64 {
        *self.refs.last().expect("refs start with the start")
    }

    pub fn step_ms(&self, step: u64) -> u64 {
        step * self.rules.step_ms
    }

    pub fn position(&self, account: AccountId) -> i64 {
        self.ex.position_lots(account, self.market).unwrap_or(0)
    }

    /// Cash plus position at `ref`, less what the account started with, in units.
    pub fn pnl(&self, account: AccountId, start: i64) -> i128 {
        let cash = self.ex.cash_units(account).unwrap_or(0);
        cash - i128::from(start) * UNITS
            + i128::from(self.position(account)) * i128::from(self.now_ref()) * TICK_UNITS
    }

    pub fn profit(&self, i: usize) -> i128 {
        self.pnl(self.makers[i].account, self.rules.maker_cash)
    }

    /// A maker's cash plus its position at `ref`, in units.
    pub fn maker_equity(&self, i: usize) -> i128 {
        self.profit(i) + i128::from(self.rules.maker_cash) * UNITS
    }

    /// The equity under which an account may only reduce: `FUNDS_FLOOR` of what it started with.
    pub fn floor(&self, start: i64) -> i128 {
        (FUNDS_FLOOR * start as f64 * UNITS as f64) as i128
    }

    pub fn score(&self, i: usize) -> i128 {
        self.profit(i) + self.makers[i].bonus
    }

    pub fn extracted(&self, t: usize) -> i128 {
        match self.takers[t].account {
            Some(a) => self.pnl(a, self.rules.crowd_start),
            None => 0,
        }
    }

    pub fn taker_index(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    pub fn live_makers(&self) -> usize {
        self.makers.iter().filter(|m| !m.out).count()
    }

    /// People who traded in the last `active_s` and are not kicked.
    pub fn active_people(&self, now_ms: u64) -> usize {
        self.takers
            .iter()
            .filter(|t| t.kind == TakerKind::Spectator && !t.kicked)
            .filter(|t| {
                t.last_trade_ms
                    .is_some_and(|at| at + self.rules.active_ms >= now_ms)
            })
            .count()
    }

    /// Best bid and ask in ticks.
    pub fn touch(&self) -> (Option<i64>, Option<i64>) {
        (
            self.ex.best_bid(self.market).map(price_ticks),
            self.ex.best_ask(self.market).map(price_ticks),
        )
    }

    /// The flow bonus counted so far this window, per maker.
    pub fn window_counted(&self) -> Vec<i64> {
        let mut out = vec![0; self.makers.len()];
        for (&(t, m), &lots) in &self.win_lots {
            if !self.takers[t].kicked {
                out[m] += lots.min(self.rules.count_cap);
            }
        }
        out
    }

    /// Fills stamped with steps in `from..=to`.
    pub fn fills_in(&self, from: u64, to: u64) -> &[Fill] {
        let a = self.fills.partition_point(|f| f.step < from);
        let b = self.fills.partition_point(|f| f.step <= to);
        &self.fills[a..b]
    }

    /// The bonus window's last step.
    pub fn window_end(&self) -> u64 {
        if self.window == 0 {
            self.rules.warmup_steps()
        } else {
            (self.window_first + self.rules.window_steps() - 1).min(self.rules.total_steps())
        }
    }

    // ---- Takers --------------------------------------------------------------------------------

    fn add_taker(&mut self, id: &str, name: &str, kind: TakerKind, now_ms: u64) -> usize {
        let t = self.takers.len();
        self.takers.push(Taker {
            id: id.into(),
            name: name.into(),
            kind,
            account: None,
            joined_ms: now_ms,
            last_trade_ms: None,
            ready_ms: 0,
            trades: 0,
            orders: 0,
            kicked: false,
            tips: Vec::new(),
            tip: None,
            unwinding: false,
            on: false,
            last: None,
            volume: 0,
        });
        self.index.insert(id.into(), t);
        t
    }

    fn open_account(&mut self, t: usize) -> AccountId {
        if let Some(a) = self.takers[t].account {
            return a;
        }
        let account = self
            .ex
            .open_account(AccountConfig {
                cash: self.rules.crowd_start as f64,
                cash_only: false,
            })
            .expect("a positive balance");
        self.ex
            .set_position_cap(
                account,
                self.market,
                Some(self.rules.crowd_max_position as f64),
            )
            .expect("a market that exists");
        self.takers[t].account = Some(account);
        account
    }

    /// A spectator, known from now on; the account opens at the first `trade`.
    pub fn spectator(&mut self, id: &str, name: &str, now_ms: u64) -> usize {
        match self.taker_index(id) {
            Some(t) => t,
            None => self.add_taker(id, name, TakerKind::Spectator, now_ms),
        }
    }

    pub fn kick(&mut self, t: usize) {
        self.takers[t].kicked = true;
        self.takers[t].tip = None;
    }

    /// Sends one crowd order: every rule of section 6, then an immediate-or-cancel order at the
    /// best opposite price on arrival. Stamped with the step that ran last.
    pub fn take(&mut self, t: usize, side: Side, qty: i64, now_ms: u64) -> Result<Taken, Refusal> {
        let result = self.take_checked(t, side, qty, now_ms);
        let best = match side {
            Side::Buy => self.touch().1,
            Side::Sell => self.touch().0,
        };
        let (filled, avg, error) = match &result {
            Ok(taken) => (taken.filled, taken.avg_price, Value::Null),
            Err(refusal) => (0, None, json!(refusal.name)),
        };
        // `best_at_arrival` is the price the order met: for a fill, the price it filled at.
        let met = match &result {
            Ok(taken) => taken.fills.first().map(|f| price(f.1)),
            Err(_) => best.map(price),
        };
        self.rows_orders.push(json!([
            now_ms,
            self.step,
            self.takers[t].id,
            side_word(side),
            qty,
            met,
            filled,
            avg,
            error
        ]));
        self.orders_total += 1;
        result
    }

    fn take_checked(
        &mut self,
        t: usize,
        side: Side,
        qty: i64,
        now_ms: u64,
    ) -> Result<Taken, Refusal> {
        if self.takers[t].kicked {
            return Err(Refusal::new("kicked", "You were removed from trading"));
        }
        // Backfill orders go in during a step, so only people are held to the phase.
        if self.takers[t].kind == TakerKind::Spectator && self.phase() != Phase::Trading {
            return Err(Refusal::new(
                "closed",
                "The market takes the crowd only while trading",
            ));
        }
        if now_ms < self.takers[t].ready_ms {
            let wait = self.takers[t].ready_ms - now_ms;
            return Err(Refusal::new(
                "cooldown",
                format!(
                    "retry_in_ms {wait}: one order a person every {} ms",
                    self.rules.crowd_cooldown_ms
                ),
            ));
        }
        if !(1..=self.rules.crowd_max_order).contains(&qty) {
            return Err(Refusal::new(
                "bad_qty",
                format!("An order is 1 to {} lots", self.rules.crowd_max_order),
            ));
        }
        let account = self.open_account(t);
        let pos = self.position(account);
        let signed = if side == Side::Buy { qty } else { -qty };
        let cap = self.rules.crowd_max_position;
        if (pos + signed).abs() > cap {
            let room = if side == Side::Buy {
                cap - pos
            } else {
                cap + pos
            };
            return Err(Refusal::new(
                "position_limit",
                format!(
                    "max_qty {}: you may hold at most {cap} lots either way",
                    room.max(0)
                ),
            ));
        }
        let floor = self.floor(self.rules.crowd_start);
        let equity =
            self.pnl(account, self.rules.crowd_start) + i128::from(self.rules.crowd_start) * UNITS;
        if equity < floor && (pos + signed).abs() > pos.abs() {
            return Err(Refusal::new(
                "funds",
                "Your equity is under 5 % of your start: you may only reduce your position",
            ));
        }
        let (bid, ask) = self.touch();
        let best = match side {
            Side::Buy => ask,
            Side::Sell => bid,
        };
        let Some(best) = best else {
            return Err(Refusal::new(
                "no_quote",
                format!(
                    "Nobody is quoting a {}",
                    if side == Side::Buy { "sell" } else { "buy" }
                ),
            ));
        };
        let report = self
            .ex
            .submit(
                account,
                Order::ioc(self.market, side, price(best), qty as f64),
            )
            .map_err(|reject| Refusal::new("no_quote", format!("The book refused it: {reject}")))?;
        let order_id = self.next_order;
        self.next_order += 1;
        // Fills count for the bonus once warm-up's window has closed.
        let trading = self.window > 0;
        let mut fills = Vec::new();
        for trade in &report.fills {
            let Some(&m) = self.by_account.get(&trade.maker) else {
                continue;
            };
            let size = trade.size.round() as i64;
            let ticks = price_ticks(trade.price);
            let counted = if trading && !self.takers[t].kicked {
                let so_far = self.win_lots.entry((t, m)).or_insert(0);
                let counted = size.min((self.rules.count_cap - *so_far).max(0));
                *so_far += size;
                counted
            } else {
                0
            };
            self.seq += 1;
            let fill = Fill {
                seq: self.seq,
                step: self.step,
                at_ms: now_ms,
                taker: t,
                maker: m,
                taker_buys: side == Side::Buy,
                price: ticks,
                size,
                counted,
            };
            self.rows_fills.push(json!([
                fill.seq,
                fill.step,
                self.takers[t].id,
                self.makers[m].seat_id,
                side_word(side),
                price(ticks),
                size,
                counted
            ]));
            let maker = &mut self.makers[m];
            maker.volume += size;
            maker.counted += counted;
            maker.last_fill_step = Some(self.step);
            self.counted_lots += counted;
            self.volume += size;
            let flow = match (self.takers[t].kind, side) {
                (TakerKind::Spectator, Side::Buy) => &mut self.step_flow.crowd.0,
                (TakerKind::Spectator, Side::Sell) => &mut self.step_flow.crowd.1,
                (TakerKind::Backfill, Side::Buy) => &mut self.step_flow.backfill.0,
                (TakerKind::Backfill, Side::Sell) => &mut self.step_flow.backfill.1,
            };
            *flow += size;
            fills.push((m, ticks, size));
            self.fills.push(fill);
        }
        let filled: i64 = fills.iter().map(|f| f.2).sum();
        let notional: i64 = fills.iter().map(|f| f.1 * f.2).sum();
        let avg_price = (filled > 0).then(|| price(notional) / filled as f64);
        let taker = &mut self.takers[t];
        taker.orders += 1;
        taker.ready_ms = now_ms + self.rules.crowd_cooldown_ms;
        if filled > 0 {
            taker.trades += 1;
            taker.last_trade_ms = Some(now_ms);
            taker.volume += filled;
        }
        taker.last = Some(LastOrder {
            order_id,
            side,
            filled,
            avg_price,
        });
        Ok(Taken {
            order_id,
            filled,
            avg_price,
            fills,
        })
    }

    // ---- The step ------------------------------------------------------------------------------

    /// Runs one step in the page's order: fair value moves and a jump applies; its pick-offs
    /// are settled; every live maker is called and requoted in this step's rotation; backfill
    /// orders go in; a tip is drawn and a bonus window closed if due; the ledger is checked.
    pub fn step(&mut self) {
        self.step += 1;
        let k = self.step;
        self.ex.step();
        let fair = self
            .ex
            .fair_value(self.market)
            .unwrap_or(self.rules.start_ref);
        self.refs.push(ref_ticks(fair));
        if let Some(jump) = self.schedule.jumps.iter().find(|j| j.step == k).copied() {
            self.settle_jump(jump);
        }
        let observations: Vec<[f32; OBS_LEN]> =
            (0..self.makers.len()).map(|i| self.observe(i)).collect();
        if let (Some(seen), Some(first)) = (self.seat0_seen.as_mut(), observations.first()) {
            seen.push(*first);
        }
        // Called in the rotation too: the first call after the stage thread wakes pays for the
        // runtime's cold caches (ten times a warm call), so no seat is always first.
        let rotation = self.rotation(k);
        for &i in &rotation {
            if !self.makers[i].out {
                self.call(i, &observations[i]);
            }
        }
        // Every quote comes down first, so each maker is clamped only against quotes posted this
        // step, never against another's from before the move.
        for i in 0..self.makers.len() {
            if !self.makers[i].out {
                let _ = self.ex.cancel_market(self.makers[i].account, self.market);
            }
        }
        for &i in &rotation {
            if !self.makers[i].out {
                self.requote(i);
            }
        }
        self.after_requote();
        if k == 1 || (k - 1).is_multiple_of(self.rules.steps(BACKFILL_EVERY_MS).max(1)) {
            self.set_backfill(self.step_ms(k));
        }
        self.backfill_orders(k);
        if let Some(jump) = self
            .schedule
            .jumps
            .iter()
            .find(|j| j.tip_step(&self.rules) == k)
            .copied()
            && self.phase_of(k) == Phase::Trading
        {
            self.draw_tip(jump);
        }
        if k == self.window_end() {
            self.close_window();
        }
        self.after_step();
    }

    fn settle_jump(&mut self, jump: JumpPlan) {
        let k = self.step;
        let to = self.now_ref();
        let from = self.refs[self.refs.len() - 2];
        let tip_step = jump.tip_step(&self.rules);
        let tipped: BTreeSet<usize> = self
            .tip_now
            .as_ref()
            .filter(|t| t.jump.id == jump.id)
            .map(|t| t.drawn.iter().filter_map(|a| self.taker_index(a)).collect())
            .unwrap_or_default();
        let up = jump.up();
        let mut per = vec![(0i64, 0i128); self.makers.len()];
        let mut tipped_take = 0i128;
        let mut tipped_lots = 0i64;
        for fill in self.fills_in(tip_step, k - 1) {
            if fill.taker_buys != up {
                continue;
            }
            let gain = if up { to - fill.price } else { fill.price - to };
            let units = i128::from(gain) * i128::from(fill.size) * TICK_UNITS;
            per[fill.maker].0 += fill.size;
            per[fill.maker].1 += units;
            if tipped.contains(&fill.taker) {
                tipped_take += units;
                tipped_lots += fill.size;
            }
        }
        let mut picked: Vec<(usize, i64, i128)> = per
            .iter()
            .enumerate()
            .filter(|(_, (lots, _))| *lots > 0)
            .map(|(i, (lots, loss))| (i, *lots, *loss))
            .collect();
        picked.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        for (i, (lots, loss)) in per.iter().enumerate() {
            let before = self.position(self.makers[i].account);
            let maker = &mut self.makers[i];
            maker.picked_lots += lots;
            maker.picked_loss += loss;
            maker.jumps.push((jump.id, before, *loss));
        }
        let at_ms = self.step_ms(k);
        let tip = self.tip_now.take().filter(|t| t.jump.id == jump.id);
        let drawn = tip.as_ref().map(|t| t.drawn.clone()).unwrap_or_default();
        let names: Vec<String> = drawn
            .iter()
            .filter_map(|a| self.taker_index(a))
            .filter(|&t| self.takers[t].kind == TakerKind::Spectator)
            .map(|t| self.takers[t].name.clone())
            .collect();
        for account in &drawn {
            if let Some(t) = self.taker_index(account) {
                let taker = &mut self.takers[t];
                if taker.tip.is_some_and(|h| h.jump == jump.id) {
                    taker.tip = None;
                    if taker.kind == TakerKind::Backfill {
                        taker.unwinding = true;
                    }
                }
            }
        }
        let pct = jump.pct();
        let text = format!(
            "{MARKET} jumps {} to {:.2}. Tipped traders took {:.2}.",
            signed_pct(pct),
            price(to),
            credits(tipped_take)
        );
        self.outbox
            .push(Out::Event(DocEventDraft::new("jump", text).data(json!({
                "id": jump.id, "pct": round2(pct), "from": price(from), "to": price(to),
                "tipped_names": names, "tipped_take": credits(tipped_take),
            }))));
        for &(i, lots, loss) in &picked {
            let maker = &self.makers[i];
            let verb = if up { "sold" } else { "bought" };
            let text = format!(
                "{} {verb} {lots} into the jump: {}.",
                maker.name,
                signed_credits(-credits(loss))
            );
            self.outbox.push(Out::Event(
                DocEventDraft::new("picked_off", text)
                    .seat(&maker.seat_id)
                    .data(
                        json!({"jump": jump.id, "seat_id": maker.seat_id, "lots": lots,
                                 "loss": credits(loss)}),
                    ),
            ));
        }
        if let Some(tip) = &tip {
            self.outbox.push(Out::Record(
                "po.tip_open".into(),
                tip.record(&self.rules),
                Visibility::Public,
            ));
        }
        let picked_json: Value = self
            .makers
            .iter()
            .zip(&per)
            .map(|(m, (lots, loss))| {
                (
                    m.seat_id.clone(),
                    json!({"lots": lots, "loss": credits(*loss)}),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
        self.outbox.push(Out::Record(
            "po.jump".into(),
            json!({"id": jump.id, "step": k, "from": price(from), "to": price(to),
                   "fraction": jump.fraction, "picked_off": picked_json,
                   "tipped_lots": tipped_lots, "tipped_take": credits(tipped_take)}),
            Visibility::Public,
        ));
        self.jumps_done.push(JumpDone {
            id: jump.id,
            step: k,
            at_ms,
            from,
            to,
            pct,
            tipped: drawn,
            picked,
            tipped_take,
        });
    }

    /// The order the makers are called and requoted in at step `k`, a shuffle drawn from the
    /// match seed: at one price the maker earlier in it fills first. Seat order shifted by `k`
    /// would put every seat first equally often but not every pair in each order: the seat just
    /// before a deep inside quote would be ahead of it in all but one step in n.
    pub fn rotation(&self, k: u64) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.makers.len()).collect();
        Rng::new(self.base, &format!("rotation/{k}")).shuffle(&mut order);
        order
    }

    /// Calls one maker's model. A late, invalid or failed call keeps its last intent.
    fn call(&mut self, i: usize, observation: &[f32; OBS_LEN]) {
        let rules = &self.rules;
        let maker = &mut self.makers[i];
        let Some(policy) = maker.policy.as_mut() else {
            maker.status = "dark";
            return;
        };
        let started = Instant::now();
        let result = policy.call(observation);
        let micros = started.elapsed().as_micros() as u64;
        maker.timing.0 += 1;
        maker.timing.1 = maker.timing.1.max(micros);
        maker.timing.2 += micros;
        let (status, action, error) = match result {
            Ok(action) => match Intent::from_action(rules, &action) {
                Some(intent) => {
                    maker.intent = intent;
                    ("ok", action, None)
                }
                None => {
                    let detail = if action.len() == ACTION_LEN {
                        "an action value is not a finite number".to_string()
                    } else {
                        format!("{} numbers came back instead of {ACTION_LEN}", action.len())
                    };
                    ("invalid", action, Some(PolicyError::Invalid(detail)))
                }
            },
            Err(error) => (error.status(), Vec::new(), Some(error)),
        };
        if let Some(error) = &error {
            let first = match error {
                PolicyError::Late { .. } => {
                    maker.faults.late += 1;
                    maker.faults.late == 1
                }
                PolicyError::Invalid(_) => {
                    maker.faults.invalid += 1;
                    maker.faults.invalid == 1
                }
                PolicyError::Failed(_) => {
                    maker.faults.failed += 1;
                    maker.faults.failed == 1
                }
            };
            if first {
                let text = format!(
                    "{}'s model gave no answer ({status}): its last quote stands.",
                    maker.name
                );
                self.outbox.push(Out::Event(
                    DocEventDraft::new("model_fault", text)
                        .seat(&maker.seat_id)
                        .data(json!({"seat_id": maker.seat_id, "status": status,
                                     "detail": error.to_string()})),
                ));
            }
        }
        maker.status = status;
        maker.last = Some(LastCall {
            observation: observation.to_vec(),
            action,
            status,
            micros,
        });
    }

    /// Posts one maker's quote: its intent at the current `ref`, cut to its room, clamped a
    /// tick inside the other makers' quotes so no two makers can ever trade.
    fn requote(&mut self, i: usize) {
        let r = self.now_ref();
        let account = self.makers[i].account;
        let pos = self.position(account);
        let intent = self.makers[i].intent;
        let max_inv = self.rules.max_inventory;
        let mut bid_size = intent.bid_size.min(max_inv - pos).max(0);
        let mut ask_size = intent.ask_size.min(max_inv + pos).max(0);
        // A maker whose equity is under the floor may only work its position down, as a person
        // may only reduce under `funds`; flat, it quotes nothing.
        let low_cash = self.maker_equity(i) < self.floor(self.rules.maker_cash);
        if low_cash {
            if pos >= 0 {
                bid_size = 0;
            }
            if pos <= 0 {
                ask_size = 0;
            }
        }
        let _ = self.ex.cancel_market(account, self.market);
        let (other_bid, other_ask) = self.touch();
        let (bid, ask, clamped) = clamp_quote(
            r,
            intent.d_bid,
            intent.d_ask,
            bid_size > 0,
            ask_size > 0,
            other_bid,
            other_ask,
        );
        let bid = bid.filter(|_| bid_size > 0);
        let ask = ask.filter(|_| ask_size > 0);
        let posted = self.ex.replace_quotes(
            account,
            self.market,
            bid.map(|p| Quote::new(price(p), bid_size as f64)),
            ask.map(|p| Quote::new(price(p), ask_size as f64)),
        );
        let ok = posted.is_ok();
        let full = if bid_size == 0 {
            Some(Side::Buy)
        } else if ask_size == 0 {
            Some(Side::Sell)
        } else {
            None
        };
        let maker = &mut self.makers[i];
        maker.posted = Posted {
            bid: bid.filter(|_| ok).map(|p| (p, bid_size)),
            ask: ask.filter(|_| ok).map(|p| (p, ask_size)),
            d_bid: bid.map_or(intent.d_bid, |p| r - p),
            d_ask: ask.map_or(intent.d_ask, |p| p - r),
            clamped,
            full,
            low_cash,
        };
        let status = if maker.dark { "dark" } else { maker.status };
        self.rows_quotes.push(json!([
            self.step,
            maker.seat_id,
            maker.posted.bid.map(|b| price(b.0)),
            maker.posted.bid.map_or(0, |b| b.1),
            maker.posted.ask.map(|a| price(a.0)),
            maker.posted.ask.map_or(0, |a| a.1),
            clamped,
            status
        ]));
    }

    /// What each maker sees of the book once every maker has requoted, and `pulled`.
    fn after_requote(&mut self) {
        let r = self.now_ref();
        let (bid, ask) = self.touch();
        let max_off = self.rules.max_offset_ticks as f32;
        let best_off = (
            bid.map_or(1.0, |b| (r - b) as f32 / max_off),
            ask.map_or(1.0, |a| (a - r) as f32 / max_off),
        );
        // Who was first at each price: order ids rise with time, and only makers rest orders.
        let mut first: BTreeMap<(bool, i64), (u64, AccountId)> = BTreeMap::new();
        for maker in self.makers.iter().filter(|m| !m.out) {
            for order in self.ex.orders(maker.account) {
                let key = (order.side == Side::Buy, price_ticks(order.price));
                let entry = first.entry(key).or_insert((order.id.0, maker.account));
                if order.id.0 < entry.0 {
                    *entry = (order.id.0, maker.account);
                }
            }
        }
        let now_ms = self.step_ms(self.step);
        for i in 0..self.makers.len() {
            let maker = &self.makers[i];
            if maker.out {
                continue;
            }
            let account = maker.account;
            let first_at = |buy: bool, p: Option<(i64, i64)>| {
                p.is_some_and(|(p, _)| first.get(&(buy, p)).is_some_and(|f| f.1 == account))
            };
            let queue_first = first_at(true, maker.posted.bid) || first_at(false, maker.posted.ask);
            let within = |d: i64| d <= 5;
            let up = maker.posted.bid.is_some()
                && maker.posted.ask.is_some()
                && within(maker.posted.d_bid)
                && within(maker.posted.d_ask);
            // The tightest each side stood over the two steps before.
            let earlier = maker
                .prev_d
                .iter()
                .flatten()
                .copied()
                .reduce(|(b0, a0), (b1, a1)| (b0.min(b1), a0.min(a1)));
            let pulled = earlier.and_then(|(pb, pa)| {
                let ready = maker
                    .last_pull_ms
                    .is_none_or(|at| at + PULL_GAP_MS <= now_ms);
                if !ready {
                    None
                } else if maker.posted.ask.is_some() && maker.posted.d_ask - pa >= PULL_TICKS {
                    Some(("ask", pa, maker.posted.d_ask, maker.posted.ask.map(|a| a.0)))
                } else if maker.posted.bid.is_some() && maker.posted.d_bid - pb >= PULL_TICKS {
                    Some(("bid", pb, maker.posted.d_bid, maker.posted.bid.map(|b| b.0)))
                } else {
                    None
                }
            });
            let d_now = (maker.posted.d_bid, maker.posted.d_ask);
            if let Some((side, from, to, at)) = pulled {
                let text = format!(
                    "{} pulls its {side} to {:.2}.",
                    maker.name,
                    price(at.unwrap_or(r))
                );
                let event = DocEventDraft::new("pulled", text)
                    .seat(&maker.seat_id)
                    .data(
                        json!({"seat_id": maker.seat_id, "side": side, "d_from": from,
                                 "d_to": to}),
                    );
                self.outbox.push(Out::Event(event));
                self.makers[i].last_pull_ms = Some(now_ms);
            }
            let maker = &mut self.makers[i];
            maker.queue_first = queue_first;
            maker.best_off = best_off;
            maker.prev_d = [Some(d_now), maker.prev_d[0]];
            if up {
                maker.uptime_steps += 1;
            }
        }
    }

    // ---- Backfill ------------------------------------------------------------------------------

    fn set_backfill(&mut self, now_ms: u64) {
        let people = self.active_people(now_ms);
        let on = self.rules.backfill_target.saturating_sub(people);
        let mut count = 0;
        for (n, t) in self
            .takers
            .iter_mut()
            .filter(|t| t.kind == TakerKind::Backfill)
            .enumerate()
        {
            t.on = n < on || t.tip.is_some() || t.unwinding;
            count += usize::from(t.on);
        }
        self.backfill_on = count;
        self.backfill_peak = self.backfill_peak.max(count);
        self.bf_log.push(json!([self.step, count]));
    }

    fn backfill_orders(&mut self, k: u64) {
        let mut rng = Rng::new(self.base, &format!("bf/{k}"));
        let rules = &self.rules;
        let noise_p = rules.step_ms as f64 / rules.backfill_interval_ms.max(1) as f64;
        let tipped_p = rules.step_ms as f64 / 1000.0;
        let herd = self.schedule.herd_at(k).copied();
        let cap = rules.crowd_max_position;
        let mut orders: Vec<(usize, Side, i64)> = Vec::new();
        for t in 0..self.takers.len() {
            let taker = &self.takers[t];
            if taker.kind != TakerKind::Backfill || !taker.on || taker.kicked {
                continue;
            }
            let pos = taker.account.map_or(0, |a| self.position(a));
            if let Some(tip) = taker.tip {
                let side = if tip.up { Side::Buy } else { Side::Sell };
                let room = if tip.up { cap - pos } else { cap + pos };
                if rng.chance(tipped_p) && room > 0 {
                    orders.push((t, side, room.min(rules.crowd_max_order)));
                }
                continue;
            }
            if taker.unwinding {
                if pos == 0 {
                    continue;
                }
                if rng.chance(tipped_p) {
                    let side = if pos > 0 { Side::Sell } else { Side::Buy };
                    orders.push((t, side, pos.abs().min(rules.crowd_max_order)));
                }
                continue;
            }
            let pace = if herd.is_some() { HERD_PACE } else { 1.0 };
            if !rng.chance((noise_p * pace).min(1.0)) {
                continue;
            }
            let qty = 1 + rng.below(rules.crowd_max_order as u64) as i64;
            let side = match herd {
                Some(h) => {
                    if rng.chance(rules.herd_bias) {
                        h.side
                    } else {
                        h.side.opposite()
                    }
                }
                None => {
                    let toward_flat = 0.5 + 0.3 * pos.abs() as f64 / cap as f64;
                    let flat_side = if pos > 0 { Side::Sell } else { Side::Buy };
                    if pos == 0 {
                        if rng.chance(0.5) {
                            Side::Buy
                        } else {
                            Side::Sell
                        }
                    } else if rng.chance(toward_flat) {
                        flat_side
                    } else {
                        flat_side.opposite()
                    }
                }
            };
            let room = if side == Side::Buy {
                cap - pos
            } else {
                cap + pos
            };
            if room > 0 {
                orders.push((t, side, qty.min(room)));
            }
        }
        rng.shuffle(&mut orders);
        let now_ms = self.step_ms(k);
        for (t, side, qty) in orders {
            let _ = self.take(t, side, qty, now_ms);
        }
        for t in 0..self.takers.len() {
            let taker = &self.takers[t];
            if taker.unwinding && taker.account.is_some_and(|a| self.position(a) == 0) {
                self.takers[t].unwinding = false;
            }
        }
    }

    // ---- Tips ----------------------------------------------------------------------------------

    /// Who a tip for `jump` may go to now.
    pub fn tip_pool(&self, jump: u32, now_ms: u64) -> Vec<String> {
        let floor = self.floor(self.rules.crowd_start);
        let mut pool = Vec::new();
        for (t, taker) in self.takers.iter().enumerate() {
            let eligible = match taker.kind {
                TakerKind::Spectator => {
                    !taker.kicked
                        && taker
                            .last_trade_ms
                            .is_some_and(|at| at + self.rules.active_ms >= now_ms)
                        && self.extracted(t) + i128::from(self.rules.crowd_start) * UNITS >= floor
                        && !taker.tips.contains(&(jump.saturating_sub(1)))
                }
                TakerKind::Backfill => taker.on && !taker.unwinding && taker.tip.is_none(),
            };
            if eligible {
                pool.push(taker.id.clone());
            }
        }
        pool
    }

    fn draw_tip(&mut self, jump: JumpPlan) {
        let k = self.step;
        let now_ms = self.step_ms(k);
        let pool = self.tip_pool(jump.id, now_ms);
        let n = schedule::tip_count(&self.rules, pool.len());
        let drawn = schedule::draw(&self.schedule.salt, jump.id, &pool, n);
        let band = schedule::size_band(jump.pct());
        let jump_in_ms = self.step_ms(jump.step).saturating_sub(now_ms);
        for account in &drawn {
            let Some(t) = self.taker_index(account) else {
                continue;
            };
            let taker = &mut self.takers[t];
            taker.tips.push(jump.id);
            taker.tip = Some(TipHold {
                jump: jump.id,
                up: jump.up(),
                band,
                jump_step: jump.step,
            });
            if taker.kind == TakerKind::Spectator {
                let direction = if jump.up() { "up" } else { "down" };
                let text = format!(
                    "TIP: {MARKET} goes {} {}–{} % in {} s.",
                    direction.to_uppercase(),
                    band[0],
                    band[1],
                    jump_in_ms.div_ceil(1000)
                );
                let id = taker.id.clone();
                self.outbox.push(Out::Event(
                    DocEventDraft::new("tip", text)
                        .data(
                            json!({"id": jump.id, "direction": direction, "size_band": band,
                                     "jump_in_ms": jump_in_ms}),
                        )
                        .to(Visibility::Spectator(id)),
                ));
            }
        }
        let tip = TipOut {
            jump,
            step: k,
            pool,
            drawn,
        };
        let text = format!(
            "{} {} where {MARKET} goes next. {} s.",
            count_word(tip.drawn.len()),
            if tip.drawn.len() == 1 {
                "trader knows"
            } else {
                "traders know"
            },
            jump_in_ms.div_ceil(1000)
        );
        self.outbox
            .push(Out::Event(DocEventDraft::new("tip_out", text).data(
                json!({
                    "id": jump.id, "tipped": tip.drawn.len(), "pool": tip.pool.len(),
                    "jump_in_ms": jump_in_ms,
                }),
            )));
        self.outbox.push(Out::Record(
            "po.tip".into(),
            tip.record(&self.rules),
            Visibility::Admin,
        ));
        self.tips.push(tip.clone());
        self.tip_now = Some(tip);
    }

    // ---- The flow bonus ------------------------------------------------------------------------

    fn close_window(&mut self) {
        let k = self.step;
        let window = self.window;
        let mut body_extra = json!({});
        if window > 0 {
            let steps = k + 1 - self.window_first;
            let full = self.rules.window_steps();
            let pool = i128::from(self.rules.flow_pool) * UNITS * i128::from(steps as i64)
                / i128::from(full as i64)
                + self.carry;
            let counted = self.window_counted();
            let mut gross = vec![0i64; self.makers.len()];
            for (&(t, m), &lots) in &self.win_lots {
                if !self.takers[t].kicked {
                    gross[m] += lots;
                }
            }
            let total: i64 = counted.iter().sum();
            let mut paid = vec![0i128; self.makers.len()];
            let carry_in = self.carry;
            if total == 0 {
                self.carry = pool;
            } else {
                for (i, c) in counted.iter().enumerate() {
                    paid[i] = pool * i128::from(*c) / i128::from(total);
                    self.makers[i].bonus += paid[i];
                }
                self.carry = 0;
            }
            let per_seat = |values: Vec<Value>| -> Value {
                self.makers
                    .iter()
                    .zip(values)
                    .map(|(m, v)| (m.seat_id.clone(), v))
                    .collect::<serde_json::Map<_, _>>()
                    .into()
            };
            let paid_json = per_seat(paid.iter().map(|p| json!(credits(*p))).collect());
            body_extra = json!({
                "pool": credits(pool), "carry": credits(carry_in),
                "counted": per_seat(counted.iter().map(|c| json!(c)).collect()),
                "capped": per_seat(gross.iter().zip(&counted).map(|(g, c)| json!(g - c)).collect()),
                "paid": paid_json,
                "carried": credits(self.carry),
            });
            let mut order: Vec<usize> = (0..self.makers.len()).filter(|&i| paid[i] > 0).collect();
            order.sort_by(|a, b| paid[*b].cmp(&paid[*a]).then(a.cmp(b)));
            let text = if total == 0 {
                format!(
                    "No counted flow this window: {:.2} carries to the next.",
                    credits(pool)
                )
            } else {
                let parts: Vec<String> = order
                    .iter()
                    .take(4)
                    .map(|&i| format!("{} {:.2}", self.makers[i].name, credits(paid[i])))
                    .collect();
                let more = if order.len() > 4 { " …" } else { "" };
                format!(
                    "Flow bonus {:.2}: {}{more}",
                    credits(pool),
                    parts.join(", ")
                )
            };
            self.outbox
                .push(Out::Event(DocEventDraft::new("bonus_paid", text).data(
                    json!({
                        "window": window, "pool": credits(pool),
                        "paid": order.iter().map(|&i| json!({"seat_id": self.makers[i].seat_id,
                                                              "amount": credits(paid[i])}))
                            .collect::<Vec<_>>(),
                    }),
                )));
            self.bonus_paid
                .push(json!({"window": window, "pool": credits(pool)}));
        }
        let mut body = json!({"window": window, "first_step": self.window_first, "last_step": k,
                              "backfill_on": std::mem::take(&mut self.bf_log)});
        if let (Some(a), Value::Object(b)) = (body.as_object_mut(), body_extra) {
            a.extend(b);
        }
        self.outbox
            .push(Out::Record("po.bonus".into(), body, Visibility::Public));
        for (kind, rows) in [
            ("po.quotes", std::mem::take(&mut self.rows_quotes)),
            ("po.orders", std::mem::take(&mut self.rows_orders)),
            ("po.fills", std::mem::take(&mut self.rows_fills)),
        ] {
            self.outbox.push(Out::Record(
                kind.into(),
                json!({"window": window, "rows": rows}),
                Visibility::Public,
            ));
        }
        self.win_lots.clear();
        self.window += 1;
        self.window_first = k + 1;
    }

    /// The rows not yet written: at a cancel or the end, the stage flushes them.
    pub fn flush_rows(&mut self) {
        if self.rows_quotes.is_empty() && self.rows_orders.is_empty() && self.rows_fills.is_empty()
        {
            return;
        }
        let window = self.window;
        for (kind, rows) in [
            ("po.quotes", std::mem::take(&mut self.rows_quotes)),
            ("po.orders", std::mem::take(&mut self.rows_orders)),
            ("po.fills", std::mem::take(&mut self.rows_fills)),
        ] {
            self.outbox.push(Out::Record(
                kind.into(),
                json!({"window": window, "rows": rows}),
                Visibility::Public,
            ));
        }
    }

    // ---- After the step ------------------------------------------------------------------------

    fn after_step(&mut self) {
        let k = self.step;
        for i in 0..self.makers.len() {
            let profit = self.profit(i);
            let hist = &mut self.makers[i].profit_hist;
            hist.push_back(profit);
            let keep = self.rules.steps(60_000).max(1) as usize + 1;
            while hist.len() > keep {
                hist.pop_front();
            }
        }
        self.check_ledger();
        if k.is_multiple_of(CHECKS_EVERY) || k == self.rules.total_steps() {
            self.outbox.push(Out::Record(
                "po.checks".into(),
                json!({"step": k, "cash_sum": self.ledger.cash_sum.to_string(),
                       "positions_net": self.ledger.positions_net,
                       "zero_sum": self.ledger.zero_sum.to_string(), "ok": self.ledger.ok}),
                Visibility::Admin,
            ));
        }
        self.swarms();
    }

    /// Cash sums to zero over every account, the bank included; positions net to zero; and
    /// makers' profit plus everyone else's comes to exactly zero. A failure sticks.
    pub fn check_ledger(&mut self) {
        let mut cash_sum = 0i128;
        let mut positions_net = 0i64;
        for account in self.ex.account_ids() {
            cash_sum += self.ex.cash_units(account).unwrap_or(0);
            positions_net += self.position(account);
        }
        let mut zero_sum: i128 = (0..self.makers.len()).map(|i| self.profit(i)).sum();
        zero_sum += (0..self.takers.len())
            .map(|t| self.extracted(t))
            .sum::<i128>();
        let ok = self.ledger.ok && cash_sum == 0 && positions_net == 0 && zero_sum == 0;
        self.ledger = Ledger {
            cash_sum,
            positions_net,
            zero_sum,
            ok,
        };
    }

    fn swarms(&mut self) {
        let k = self.step;
        let now_ms = self.step_ms(k);
        let span = self.rules.steps(SWARM_SPAN_MS).max(1);
        let from = k.saturating_sub(span - 1);
        let mut lots = vec![0i64; self.makers.len()];
        let mut takers: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.makers.len()];
        let mut total = 0i64;
        for fill in self.fills_in(from, k) {
            lots[fill.maker] += fill.size;
            takers[fill.maker].insert(fill.taker);
            total += fill.size;
        }
        for i in 0..self.makers.len() {
            let share = if total > 0 {
                lots[i] as f64 / total as f64
            } else {
                0.0
            };
            let maker = &self.makers[i];
            let ready = maker
                .last_swarm_ms
                .is_none_or(|at| at + SWARM_GAP_MS <= now_ms);
            if ready
                && share >= SWARM_SHARE
                && lots[i] >= SWARM_LOTS
                && takers[i].len() >= SWARM_TAKERS
            {
                let text = format!(
                    "The crowd swarms {}: {:.0} % of the flow.",
                    maker.name,
                    share * 100.0
                );
                let event = DocEventDraft::new("swarm", text)
                    .seat(&maker.seat_id)
                    .data(json!({"seat_id": maker.seat_id, "lots": lots[i],
                                 "takers": takers[i].len(), "share": round2(share)}));
                self.outbox.push(Out::Event(event));
                self.makers[i].last_swarm_ms = Some(now_ms);
            }
        }
    }

    /// Takes a maker out: its quotes go, its position stays where it is.
    pub fn disqualify(&mut self, i: usize) {
        let maker = &mut self.makers[i];
        maker.out = true;
        maker.out_step = Some(self.step);
        maker.posted = Posted::default();
        let account = maker.account;
        let _ = self.ex.cancel_market(account, self.market);
    }

    // ---- The observation -----------------------------------------------------------------------

    /// The `maker/1` observation of maker `i` before this step's call.
    pub fn observe(&self, i: usize) -> [f32; OBS_LEN] {
        let rules = &self.rules;
        let maker = &self.makers[i];
        let k = self.step;
        let mut o = [0f32; OBS_LEN];
        let total = rules.total_steps();
        let warm = rules.warmup_steps();
        o[0] = if k <= warm {
            1.0
        } else {
            (total.saturating_sub(k)) as f32 / (total - warm).max(1) as f32
        };
        let r = self.now_ref();
        let ret = |back: usize| {
            let n = self.refs.len();
            let then = self.refs[n.saturating_sub(1 + back)];
            ((r - then) as f64 / then.max(1) as f64 * 100.0) as f32
        };
        o[1] = ret(1);
        o[2] = ret(20);
        let pos = self.position(maker.account);
        o[3] = pos as f32 / rules.max_inventory as f32;
        o[4] = (credits(self.profit(i)) / rules.maker_cash as f64 * 100.0) as f32;
        let max_off = rules.max_offset_ticks as f32;
        let max_q = rules.max_quote_lots as f32;
        o[5] = maker.posted.d_bid as f32 / max_off;
        o[6] = maker.posted.d_ask as f32 / max_off;
        o[7] = maker.posted.bid.map_or(0.0, |b| b.1 as f32 / max_q);
        o[8] = maker.posted.ask.map_or(0.0, |a| a.1 as f32 / max_q);
        if maker.posted.bid.is_none() && maker.posted.ask.is_none() {
            o[5] = 0.0;
            o[6] = 0.0;
        }
        o[9] = maker.best_off.0;
        o[10] = maker.best_off.1;
        o[11] = f32::from(u8::from(maker.queue_first));

        // At the call in step k, the last step whose orders are all in is k − 1.
        let last = k.saturating_sub(1);
        let first = k.saturating_sub(WINDOW);
        let recent = self.fills_in(first, last);
        let seats = self.live_makers().max(1) as f32;
        let mut my = FlowStats::default();
        let mut mkt = FlowStats::default();
        let mut my_1 = 0i64;
        let mut mkt_1 = 0i64;
        for fill in recent {
            let signed = if fill.taker_buys {
                fill.size
            } else {
                -fill.size
            };
            mkt.add(fill);
            if fill.step == last {
                mkt_1 += signed;
            }
            if fill.maker == i {
                my.add(fill);
                if fill.step == last {
                    my_1 += signed;
                }
            }
        }
        o[12] = my_1 as f32 / max_q;
        o[13] = my.signed as f32 / rules.max_inventory as f32;
        o[14] = my.gross as f32 / rules.max_inventory as f32;
        o[15] = my.onesided();
        o[16] = my.concentration();
        o[17] = (my.by_taker.len() as f32 / 20.0).min(1.0);
        o[18] = my.repeat();
        o[19] = mkt_1 as f32 / (max_q * seats);
        o[20] = mkt.signed as f32 / (max_q * seats);
        o[21] = mkt.onesided();
        o[22] = mkt.concentration();
        o[23] = if mkt.gross > 0 {
            my.gross as f32 / mkt.gross as f32
        } else {
            0.0
        };
        o[24] = self.markout(i, 10) / max_off;
        o[25] = self.markout(i, 40) / max_off;
        match self.jumps_done.last() {
            Some(j) => {
                o[26] = ((k - j.step) as f32 / 400.0).min(1.0);
                o[27] = (j.pct / 5.0) as f32;
            }
            None => {
                o[26] = 1.0;
                o[27] = 0.0;
            }
        }
        if self.window == 0 {
            o[28] = 1.0;
            o[29] = 0.0;
        } else {
            let span = (self.window_end() + 1 - self.window_first) as f32;
            o[28] = (self.window_end() - k) as f32 / span.max(1.0);
            let counted = self.window_counted();
            let all: i64 = counted.iter().sum();
            o[29] = if all > 0 {
                counted[i] as f32 / all as f32
            } else {
                0.0
            };
        }
        o[30] = maker
            .last_fill_step
            .map_or(1.0, |s| ((k - s) as f32 / 100.0).min(1.0));
        o[31] = self.live_makers() as f32 / 12.0;
        o
    }

    /// Mean markout per lot, in ticks, over this maker's fills whose `h`-step markout matured
    /// in the last 60 steps: `ref` `h` steps after the fill against its price, from the
    /// maker's side.
    fn markout(&self, i: usize, h: u64) -> f32 {
        let k = self.step;
        if k < h + 1 {
            return 0.0;
        }
        let to = k - h;
        let from = (k + 1).saturating_sub(MARKOUT_KEEP + h).max(1);
        let (mut sum, mut lots) = (0i64, 0i64);
        for fill in self.fills_in(from, to) {
            if fill.maker != i {
                continue;
            }
            let later = self.refs[(fill.step + h) as usize];
            let edge = if fill.taker_buys {
                fill.price - later
            } else {
                later - fill.price
            };
            sum += edge * fill.size;
            lots += fill.size;
        }
        if lots == 0 {
            0.0
        } else {
            sum as f32 / lots as f32
        }
    }
}

/// Section 5's prices from offsets: `bid = ref − d_bid`, `ask = ref + d_ask`, each side moved a
/// tick inside the other makers' best opposite quote, so no maker's order can ever meet
/// another's. Returns the prices and whether either was moved.
pub fn clamp_quote(
    r: i64,
    d_bid: i64,
    d_ask: i64,
    has_bid: bool,
    has_ask: bool,
    other_bid: Option<i64>,
    other_ask: Option<i64>,
) -> (Option<i64>, Option<i64>, bool) {
    let mut clamped = false;
    let mut bid = r - d_bid;
    let mut ask = r + d_ask;
    if has_bid
        && let Some(oa) = other_ask
        && bid >= oa
    {
        bid = oa - 1;
        clamped = true;
    }
    if has_ask
        && let Some(ob) = other_bid
        && ask <= ob
    {
        ask = ob + 1;
        clamped = true;
    }
    let bid = (bid >= 1).then_some(bid);
    (bid, Some(ask), clamped)
}

#[derive(Default)]
struct FlowStats {
    signed: i64,
    gross: i64,
    /// Per taker: gross lots, and fills on the buy and the sell side.
    by_taker: BTreeMap<usize, (i64, u32, u32)>,
}

impl FlowStats {
    fn add(&mut self, fill: &Fill) {
        self.signed += if fill.taker_buys {
            fill.size
        } else {
            -fill.size
        };
        self.gross += fill.size;
        let entry = self.by_taker.entry(fill.taker).or_insert((0, 0, 0));
        entry.0 += fill.size;
        if fill.taker_buys {
            entry.1 += 1;
        } else {
            entry.2 += 1;
        }
    }

    fn onesided(&self) -> f32 {
        if self.gross == 0 {
            0.0
        } else {
            self.signed.abs() as f32 / self.gross as f32
        }
    }

    fn concentration(&self) -> f32 {
        if self.gross == 0 {
            return 0.0;
        }
        let g = self.gross as f32;
        self.by_taker
            .values()
            .map(|(lots, _, _)| (*lots as f32 / g).powi(2))
            .sum()
    }

    fn repeat(&self) -> f32 {
        if self.gross == 0 {
            return 0.0;
        }
        let repeat: i64 = self
            .by_taker
            .values()
            .filter(|(_, buys, sells)| *buys >= 3 || *sells >= 3)
            .map(|(lots, _, _)| *lots)
            .sum();
        repeat as f32 / self.gross as f32
    }
}

pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub fn signed_pct(pct: f64) -> String {
    if pct >= 0.0 {
        format!("+{pct:.1} %")
    } else {
        format!("−{:.1} %", pct.abs())
    }
}

/// `+62.30` or `−62.30`.
pub fn signed_credits(x: f64) -> String {
    if x >= 0.0 {
        format!("+{x:.2}")
    } else {
        format!("−{:.2}", x.abs())
    }
}

pub fn count_word(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven", "Twelve",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| w.to_string())
}
