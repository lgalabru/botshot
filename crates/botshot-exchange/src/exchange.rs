//! The exchange: markets, accounts, matching, the step and the reads.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::config::{
    AccountConfig, Event, FairRegime, Fees, MakerConfig, MarketConfig, MarketKind, NoiseConfig,
};
use crate::fair::FairState;
use crate::grid::{self, Grid};
use crate::rng::Rng;
use crate::types::{
    AccountId, AccountKind, AccountView, AppliedEvent, BookLevel, BookSnapshot, ClosedPosition,
    ConfigError, FairView, Liquidation, MarketId, MarketStats, MarketStatus, MarketView, Order,
    OrderId, OrderReport, OrderStatus, OrderType, OrderView, Payout, PositionView, Quote,
    QuoteReport, Reject, Settlement, Side, StepReport, TimeInForce, Trade,
};

/// The system accounts every exchange opens first, in this order.
const BANK: usize = 0;
const KEEPER: usize = 1;
const FEES: usize = 2;

/// Fee rates are held in millionths.
const PPM: i128 = 1_000_000;

#[derive(Clone, Debug, Default)]
struct Level {
    queue: VecDeque<u64>,
    lots: i64,
}

#[derive(Clone, Debug)]
struct Resting {
    account: usize,
    market: usize,
    side: Side,
    price: i64,
    remaining: i64,
    original: i64,
    step: u64,
    /// For a house order: its ladder level and the full size of that level when posted, so a
    /// fill can be charged against the level's available share.
    house_level: Option<(usize, i64)>,
}

#[derive(Clone, Debug, Default)]
struct Holding {
    pos: i64,
    /// Cash paid for the open position (negative for a short). Unrealized PnL is the position at
    /// the mark less this.
    cost_basis: i128,
    /// Every cash movement from trading and settling this market, fees included. Realized PnL
    /// is this plus the cost basis.
    cash_flow: i128,
    fees: i128,
    cap: Option<i64>,
    traded: bool,
}

#[derive(Clone, Debug)]
struct Account {
    kind: AccountKind,
    cash: i128,
    cash_only: bool,
    holdings: Vec<Holding>,
    orders: BTreeSet<u64>,
    liquidations: u32,
}

impl Account {
    fn new(kind: AccountKind) -> Self {
        Self {
            kind,
            cash: 0,
            cash_only: false,
            holdings: Vec::new(),
            orders: BTreeSet::new(),
            liquidations: 0,
        }
    }

    fn pos(&self, m: usize) -> i64 {
        self.holdings.get(m).map_or(0, |h| h.pos)
    }

    fn holding_mut(&mut self, m: usize) -> &mut Holding {
        if self.holdings.len() <= m {
            self.holdings.resize_with(m + 1, Holding::default);
        }
        &mut self.holdings[m]
    }

    fn is_player(&self) -> bool {
        self.kind == AccountKind::Player
    }
}

#[derive(Clone, Debug, Default)]
struct Stats {
    trades: u64,
    volume: i64,
    notional: i128,
    liquidations: u64,
}

#[derive(Clone, Debug)]
struct Market {
    id: MarketId,
    name: String,
    kind: MarketKind,
    prices: Grid,
    sizes: Grid,
    cash_per_tick_lot: i128,
    fees: Fees,
    maker_ppm: i128,
    taker_ppm: i128,
    min_tick: i64,
    max_tick: i64,
    status: MarketStatus,
    fair: FairState,
    schedule: BTreeMap<u64, Vec<Event>>,
    bids: BTreeMap<i64, Level>,
    asks: BTreeMap<i64, Level>,
    mark: f64,
    mark_weight: f64,
    last_tick: Option<i64>,
    makers: MakerConfig,
    noise: NoiseConfig,
    /// The available share of each house ladder level, bids then asks.
    available: [Vec<f64>; 2],
    noise_rng: Rng,
    house: usize,
    noise_account: usize,
    position_cap: Option<i64>,
    stats: Stats,
    settled_value: Option<f64>,
}

impl Market {
    fn best_bid(&self) -> Option<i64> {
        self.bids.last_key_value().map(|(p, _)| *p)
    }

    fn best_ask(&self) -> Option<i64> {
        self.asks.first_key_value().map(|(p, _)| *p)
    }

    fn price(&self, ticks: i64) -> f64 {
        self.prices.value(ticks)
    }

    fn size(&self, lots: i64) -> f64 {
        self.sizes.value(lots)
    }

    fn mid(&self) -> Option<f64> {
        Some((self.price(self.best_bid()?) + self.price(self.best_ask()?)) / 2.0)
    }

    /// What the mark and the house reference follow: the mid, or with a one-sided or empty
    /// book the last trade.
    fn reference_price(&self) -> Option<f64> {
        self.mid().or(self.last_tick.map(|t| self.price(t)))
    }

    fn is_spot(&self) -> bool {
        matches!(self.kind, MarketKind::Spot { .. })
    }

    /// The keeper's maintenance fraction, when this market has a keeper.
    fn maintenance(&self) -> Option<(f64, f64)> {
        match self.kind {
            MarketKind::Perpetual {
                maintenance_margin,
                liquidation_penalty,
                ..
            } if maintenance_margin > 0.0 => Some((maintenance_margin, liquidation_penalty)),
            _ => None,
        }
    }

    fn status_reject(&self) -> Result<(), Reject> {
        match self.status {
            MarketStatus::Trading => Ok(()),
            MarketStatus::Halted => Err(Reject::Halted),
            MarketStatus::Settled => Err(Reject::Settled),
            MarketStatus::NotListed => Err(Reject::NotListed),
        }
    }

    fn fee(&self, notional: i128, ppm: i128) -> i128 {
        notional * ppm / PPM
    }
}

struct Execution {
    id: u64,
    fills: Vec<Trade>,
    remaining: i64,
    rested: bool,
    self_trade: Vec<OrderId>,
}

/// The exchange. Every call is synchronous and the caller owns time through [`Exchange::step`].
///
/// Internally prices are whole ticks, sizes whole lots and cash whole hundred-millionths, so
/// cash and positions are conserved exactly: the bank funds every account, so the cash of all
/// accounts always sums to zero, and every market's positions sum to zero.
#[derive(Clone, Debug)]
pub struct Exchange {
    seed: u64,
    step: u64,
    markets: Vec<Market>,
    accounts: Vec<Account>,
    orders: BTreeMap<u64, Resting>,
    tape: Vec<Trade>,
    next_order: u64,
    liquidations: Vec<Liquidation>,
}

impl Exchange {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            step: 0,
            markets: Vec::new(),
            accounts: vec![
                Account::new(AccountKind::Bank),
                Account::new(AccountKind::Keeper),
                Account::new(AccountKind::Fees),
            ],
            orders: BTreeMap::new(),
            tape: Vec::new(),
            next_order: 1,
            liquidations: Vec::new(),
        }
    }

    // ----- setup -------------------------------------------------------------------------------

    /// Adds a market, with its own house maker and noise accounts. A listed market's makers quote
    /// at once, so the book is not empty before the first step.
    pub fn add_market(&mut self, cfg: MarketConfig) -> Result<MarketId, ConfigError> {
        if self.markets.iter().any(|m| m.name == cfg.name) {
            return Err(ConfigError::DuplicateName);
        }
        let prices = Grid::new(cfg.tick_size).ok_or(ConfigError::BadTickSize)?;
        let sizes = Grid::new(cfg.lot_size).ok_or(ConfigError::BadLotSize)?;
        let cash_per_tick_lot =
            grid::cash_per_tick_lot(prices, sizes).ok_or(ConfigError::IncompatibleGrids)?;
        if !(cfg.initial_fair.is_finite() && cfg.initial_fair > 0.0) {
            return Err(ConfigError::BadFairValue);
        }
        let fraction = |x: f64| x.is_finite() && x >= 0.0;
        let (min_tick, max_tick) = match cfg.kind {
            MarketKind::Spot { initial_margin } => {
                if !fraction(initial_margin) {
                    return Err(ConfigError::BadMargin);
                }
                (1, i64::MAX / 4)
            }
            MarketKind::Perpetual {
                initial_margin,
                maintenance_margin,
                liquidation_penalty,
            } => {
                if ![initial_margin, maintenance_margin, liquidation_penalty]
                    .into_iter()
                    .all(fraction)
                {
                    return Err(ConfigError::BadMargin);
                }
                (1, i64::MAX / 4)
            }
            MarketKind::Contract { min, max } => {
                if !(fraction(min) && max.is_finite() && min < max) {
                    return Err(ConfigError::BadBounds);
                }
                if !(min..=max).contains(&cfg.initial_fair) {
                    return Err(ConfigError::BadFairValue);
                }
                (prices.ceil(min).max(1), prices.floor(max))
            }
        };
        if min_tick > max_tick {
            return Err(ConfigError::BadBounds);
        }
        if ![cfg.fees.maker, cfg.fees.taker]
            .into_iter()
            .all(|f| fraction(f) && f < 1.0)
        {
            return Err(ConfigError::BadFee);
        }
        validate_makers(&cfg.makers).map_err(|()| ConfigError::BadMakers)?;
        validate_noise(&cfg.noise).map_err(|()| ConfigError::BadNoise)?;
        validate_regime(&cfg.regime).map_err(|()| ConfigError::BadRegime)?;
        if !(0.0..=1.0).contains(&cfg.mark_weight) {
            return Err(ConfigError::BadRegime);
        }
        let position_cap = match cfg.position_cap {
            Some(c) if !fraction(c) => return Err(ConfigError::BadLotSize),
            Some(c) => Some(sizes.floor(c)),
            None => None,
        };

        let index = self.markets.len();
        let id = MarketId(index as u32);
        let house = self.accounts.len();
        self.accounts
            .push(Account::new(AccountKind::House { market: id }));
        let noise_account = self.accounts.len();
        self.accounts
            .push(Account::new(AccountKind::Noise { market: id }));
        let levels = cfg.makers.depth.len();
        let status = if cfg.listed {
            MarketStatus::Trading
        } else {
            MarketStatus::NotListed
        };
        self.markets.push(Market {
            id,
            fair: FairState::new(
                cfg.initial_fair,
                cfg.regime,
                Rng::new(self.seed, &format!("fair/{}", cfg.name)),
            ),
            noise_rng: Rng::new(self.seed, &format!("noise/{}", cfg.name)),
            name: cfg.name,
            kind: cfg.kind,
            prices,
            sizes,
            cash_per_tick_lot,
            fees: cfg.fees,
            maker_ppm: (cfg.fees.maker * PPM as f64).round() as i128,
            taker_ppm: (cfg.fees.taker * PPM as f64).round() as i128,
            min_tick,
            max_tick,
            status,
            schedule: BTreeMap::new(),
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            mark: cfg.initial_fair,
            mark_weight: cfg.mark_weight,
            last_tick: None,
            makers: cfg.makers,
            noise: cfg.noise,
            available: [vec![1.0; levels], vec![1.0; levels]],
            house,
            noise_account,
            position_cap,
            stats: Stats::default(),
            settled_value: None,
        });
        if status == MarketStatus::Trading {
            self.requote(index);
        }
        Ok(id)
    }

    /// Opens a player account funded from the bank.
    pub fn open_account(&mut self, cfg: AccountConfig) -> Result<AccountId, Reject> {
        if !(cfg.cash.is_finite() && cfg.cash >= 0.0) {
            return Err(Reject::BadAmount);
        }
        let id = self.accounts.len();
        let mut account = Account::new(AccountKind::Player);
        account.cash_only = cfg.cash_only;
        self.accounts.push(account);
        let units = grid::cash_from_f64(cfg.cash);
        self.accounts[BANK].cash -= units;
        self.accounts[id].cash += units;
        Ok(AccountId(id as u32))
    }

    /// Sets or clears an account's own position cap in a market, which overrides the market's.
    pub fn set_position_cap(
        &mut self,
        account: AccountId,
        market: MarketId,
        cap: Option<f64>,
    ) -> Result<(), Reject> {
        let a = self.account_index(account)?;
        let m = self.market_index(market)?;
        let lots = match cap {
            Some(c) if !(c.is_finite() && c >= 0.0) => return Err(Reject::BadSize),
            Some(c) => Some(self.markets[m].sizes.floor(c)),
            None => None,
        };
        self.accounts[a].holding_mut(m).cap = lots;
        Ok(())
    }

    /// Moves cash between accounts. A player can send only cash it has and does not need as
    /// margin; system accounts (bank, keeper, fees, house) are not checked, so the bank can pay
    /// prizes or wages and receive fees for thinking.
    pub fn transfer(&mut self, from: AccountId, to: AccountId, amount: f64) -> Result<(), Reject> {
        let f = self.account_index(from)?;
        let t = self.account_index(to)?;
        if !(amount.is_finite() && amount > 0.0) {
            return Err(Reject::BadAmount);
        }
        let units = grid::cash_from_f64(amount);
        if self.accounts[f].is_player() {
            if self.accounts[f].cash < units {
                return Err(Reject::InsufficientCash);
            }
            let (opens, reserved) = self.open_exposure(f);
            let free = self.equity_of(f) - grid::cash_to_f64(reserved + units);
            if free < self.requirement(f, &opens) - 1e-9 {
                return Err(Reject::InsufficientMargin);
            }
        }
        self.accounts[f].cash -= units;
        self.accounts[t].cash += units;
        Ok(())
    }

    /// Moves cash between accounts without the checks `transfer` makes of a player: a charge
    /// the account owes whether or not it has the cash or the margin (Burn Rate's desk fee and
    /// model calls). The payer's cash may go below zero, and its equity too; cash is conserved
    /// exactly as by `transfer`. With a maintenance margin above zero the keeper may then
    /// liquidate the payer at the next step.
    pub fn charge(&mut self, from: AccountId, to: AccountId, amount: f64) -> Result<(), Reject> {
        let f = self.account_index(from)?;
        let t = self.account_index(to)?;
        if !(amount.is_finite() && amount > 0.0) {
            return Err(Reject::BadAmount);
        }
        if f == t {
            return Err(Reject::BadAmount);
        }
        let units = grid::cash_from_f64(amount);
        self.accounts[f].cash -= units;
        self.accounts[t].cash += units;
        Ok(())
    }

    /// Schedules an event for a market at a later step.
    pub fn schedule(&mut self, market: MarketId, step: u64, event: Event) -> Result<(), Reject> {
        let m = self.market_index(market)?;
        if step <= self.step {
            return Err(Reject::EventInPast);
        }
        let ok = match &event {
            Event::Jump { fraction } => fraction.is_finite() && *fraction > -1.0,
            Event::SetFair { value } => value.is_finite() && *value > 0.0,
            Event::Regime { regime } => validate_regime(regime).is_ok(),
            Event::Makers { makers } => validate_makers(makers).is_ok(),
            Event::Noise { noise } => validate_noise(noise).is_ok(),
            Event::Halt | Event::Resume | Event::List => true,
        };
        if !ok {
            return Err(Reject::BadEvent);
        }
        self.markets[m]
            .schedule
            .entry(step)
            .or_default()
            .push(event);
        Ok(())
    }

    /// Lists a market now. Its mark starts at fair value and its makers quote at once.
    pub fn list(&mut self, market: MarketId) -> Result<(), Reject> {
        let m = self.market_index(market)?;
        self.apply_status_event(m, &Event::List);
        Ok(())
    }

    /// Halts a market now. Orders are refused but resting orders stay and can be cancelled.
    pub fn halt(&mut self, market: MarketId) -> Result<(), Reject> {
        let m = self.market_index(market)?;
        self.apply_status_event(m, &Event::Halt);
        Ok(())
    }

    pub fn resume(&mut self, market: MarketId) -> Result<(), Reject> {
        let m = self.market_index(market)?;
        self.apply_status_event(m, &Event::Resume);
        Ok(())
    }

    // ----- orders ------------------------------------------------------------------------------

    /// Submits an order. It matches at once against the book in price-time priority; the
    /// report carries every fill.
    pub fn submit(&mut self, account: AccountId, order: Order) -> Result<OrderReport, Reject> {
        let a = self.account_index(account)?;
        let m = self.market_index(order.market)?;
        let mk = &self.markets[m];
        mk.status_reject()?;
        let lots = mk.sizes.exact(order.size).ok_or(Reject::BadSize)?;
        if lots <= 0 {
            return Err(Reject::BadSize);
        }
        let (limit, tif) = match order.kind {
            OrderType::Market => (None, TimeInForce::Ioc),
            OrderType::Limit { price, tif } => {
                let ticks = mk.prices.exact(price).ok_or(Reject::BadTick)?;
                if ticks < mk.min_tick || ticks > mk.max_tick {
                    return Err(Reject::BadPrice);
                }
                (Some(ticks), tif)
            }
        };
        if tif == TimeInForce::PostOnly && self.crosses(m, order.side, limit) {
            return Err(Reject::PostOnlyWouldCross);
        }
        self.check_order(a, m, order.side, limit, lots)?;
        let exec = self.execute(a, m, order.side, limit, lots, tif, None);
        Ok(self.report(m, lots, exec))
    }

    /// Cancels one resting order and returns the size that was still open.
    pub fn cancel(&mut self, account: AccountId, order: OrderId) -> Result<f64, Reject> {
        let a = self.account_index(account)?;
        let resting = self.orders.get(&order.0).ok_or(Reject::UnknownOrder)?;
        if resting.account != a {
            return Err(Reject::NotYourOrder);
        }
        let removed = self
            .remove_order(order.0)
            .expect("the order was just found");
        Ok(self.markets[removed.market].size(removed.remaining))
    }

    /// Cancels every resting order of an account, in every market.
    pub fn cancel_all(&mut self, account: AccountId) -> Result<Vec<OrderId>, Reject> {
        let a = self.account_index(account)?;
        Ok(self.cancel_where(a, |_| true))
    }

    /// Cancels every resting order of an account in one market.
    pub fn cancel_market(
        &mut self,
        account: AccountId,
        market: MarketId,
    ) -> Result<Vec<OrderId>, Reject> {
        let a = self.account_index(account)?;
        let m = self.market_index(market)?;
        Ok(self.cancel_where(a, |o| o.market == m))
    }

    /// Replaces the account's orders in a market with at most one bid and one ask, both
    /// post-only. Its earlier orders in the market are cancelled first, also when the call is
    /// refused; then no new quote is left resting either.
    pub fn replace_quotes(
        &mut self,
        account: AccountId,
        market: MarketId,
        bid: Option<Quote>,
        ask: Option<Quote>,
    ) -> Result<QuoteReport, Reject> {
        let a = self.account_index(account)?;
        let m = self.market_index(market)?;
        self.markets[m].status_reject()?;
        if let (Some(b), Some(s)) = (bid, ask)
            && b.price >= s.price
        {
            return Err(Reject::CrossedQuote);
        }
        let cancelled = self.cancel_where(a, |o| o.market == m);
        let mut report = QuoteReport {
            bid: None,
            ask: None,
            cancelled,
        };
        for (side, quote) in [(Side::Buy, bid), (Side::Sell, ask)] {
            let Some(q) = quote else { continue };
            let order = Order::post_only(market, side, q.price, q.size);
            match self.submit(account, order) {
                Ok(r) if side == Side::Buy => report.bid = Some(r.order_id),
                Ok(r) => report.ask = Some(r.order_id),
                Err(e) => {
                    if let Some(id) = report.bid {
                        self.remove_order(id.0);
                    }
                    return Err(e);
                }
            }
        }
        Ok(report)
    }

    /// Whether the account has a bid and an ask resting in the market, each at least `min_size`
    /// at its best price and no more than `max_width` apart: a forced quote's obligation.
    pub fn quote_obligation_met(
        &self,
        account: AccountId,
        market: MarketId,
        min_size: f64,
        max_width: f64,
    ) -> bool {
        let (Ok(a), Ok(m)) = (self.account_index(account), self.market_index(market)) else {
            return false;
        };
        let mut bid: Option<(i64, i64)> = None;
        let mut ask: Option<(i64, i64)> = None;
        for id in &self.accounts[a].orders {
            let o = &self.orders[id];
            if o.market != m {
                continue;
            }
            let best = if o.side == Side::Buy {
                &mut bid
            } else {
                &mut ask
            };
            let better = |p: i64| match o.side {
                Side::Buy => o.price > p,
                Side::Sell => o.price < p,
            };
            match best {
                Some((p, lots)) if *p == o.price => *lots += o.remaining,
                Some((p, _)) if !better(*p) => {}
                _ => *best = Some((o.price, o.remaining)),
            }
        }
        let mk = &self.markets[m];
        match (bid, ask) {
            (Some((bp, bl)), Some((ap, al))) => {
                let eps = 1e-9;
                mk.size(bl) + eps >= min_size
                    && mk.size(al) + eps >= min_size
                    && mk.price(ap) - mk.price(bp) <= max_width + eps
            }
            _ => false,
        }
    }

    // ----- time --------------------------------------------------------------------------------

    /// Advances every market one step: (a) fair value moves and that step's events apply,
    /// (b) house makers requote, (c) noise traders trade, (d) the mark moves toward the mid; then
    /// (e) the keeper liquidates under-margined accounts.
    pub fn step(&mut self) -> StepReport {
        self.step += 1;
        let t = self.step;
        let mut applied = Vec::new();
        for m in 0..self.markets.len() {
            let events = self.markets[m].schedule.remove(&t).unwrap_or_default();
            let mk = &mut self.markets[m];
            if mk.status != MarketStatus::Settled {
                let floor = mk.price(mk.min_tick);
                mk.fair.advance(&events, floor);
            }
            for event in events {
                self.apply_status_event(m, &event);
                applied.push(AppliedEvent {
                    market: self.markets[m].id,
                    event,
                });
            }
            if self.markets[m].status == MarketStatus::Trading {
                self.requote(m);
                self.trade_noise(m);
                self.update_mark(m);
            }
        }
        let liquidations = self.run_keeper();
        self.liquidations.extend(liquidations.iter().cloned());
        StepReport {
            step: t,
            events: applied,
            liquidations,
            last_seq: self.tape.len() as u64,
        }
    }

    /// Settles a market at `value`: every resting order in it is cancelled and every position
    /// becomes cash at `value`. Positions net to zero, so the payouts do too.
    pub fn settle(&mut self, market: MarketId, value: f64) -> Result<Settlement, Reject> {
        let m = self.market_index(market)?;
        let mk = &self.markets[m];
        if mk.status == MarketStatus::Settled {
            return Err(Reject::Settled);
        }
        if !(value.is_finite() && value >= 0.0) {
            return Err(Reject::BadPrice);
        }
        if let MarketKind::Contract { min, max } = mk.kind
            && !(min..=max).contains(&value)
        {
            return Err(Reject::BadPrice);
        }
        let per_lot = grid::cash_from_f64(value * mk.sizes.step());
        let ids: Vec<u64> = self
            .orders
            .iter()
            .filter(|(_, o)| o.market == m)
            .map(|(id, _)| *id)
            .collect();
        for id in &ids {
            self.remove_order(*id);
        }
        let sizes = self.markets[m].sizes;
        let mut payouts = Vec::new();
        for (i, account) in self.accounts.iter_mut().enumerate() {
            let pos = account.pos(m);
            if pos == 0 {
                continue;
            }
            let cash = i128::from(pos) * per_lot;
            account.cash += cash;
            let h = account.holding_mut(m);
            h.cash_flow += cash;
            h.cost_basis = 0;
            h.pos = 0;
            payouts.push(Payout {
                account: AccountId(i as u32),
                size: sizes.value(pos),
                cash: grid::cash_to_f64(cash),
            });
        }
        let mk = &mut self.markets[m];
        mk.status = MarketStatus::Settled;
        mk.settled_value = Some(value);
        mk.fair.pin(value);
        mk.mark = value;
        Ok(Settlement {
            market,
            step: self.step,
            value,
            cancelled_orders: ids.into_iter().map(OrderId).collect(),
            payouts,
        })
    }

    // ----- reads -------------------------------------------------------------------------------

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The current step: 0 until the first `step()`.
    pub fn current_step(&self) -> u64 {
        self.step
    }

    pub fn bank(&self) -> AccountId {
        AccountId(BANK as u32)
    }

    pub fn keeper(&self) -> AccountId {
        AccountId(KEEPER as u32)
    }

    pub fn fee_account(&self) -> AccountId {
        AccountId(FEES as u32)
    }

    pub fn house_account(&self, market: MarketId) -> Option<AccountId> {
        let m = self.market_index(market).ok()?;
        Some(AccountId(self.markets[m].house as u32))
    }

    pub fn noise_account(&self, market: MarketId) -> Option<AccountId> {
        let m = self.market_index(market).ok()?;
        Some(AccountId(self.markets[m].noise_account as u32))
    }

    /// Every account id, system accounts included, in id order.
    pub fn account_ids(&self) -> Vec<AccountId> {
        (0..self.accounts.len())
            .map(|i| AccountId(i as u32))
            .collect()
    }

    pub fn market_ids(&self) -> Vec<MarketId> {
        self.markets.iter().map(|m| m.id).collect()
    }

    pub fn market_by_name(&self, name: &str) -> Option<MarketId> {
        self.markets.iter().find(|m| m.name == name).map(|m| m.id)
    }

    pub fn book(&self, market: MarketId, depth: usize) -> Option<BookSnapshot> {
        let mk = &self.markets[self.market_index(market).ok()?];
        let level = |(p, l): (&i64, &Level)| BookLevel {
            price: mk.price(*p),
            size: mk.size(l.lots),
            orders: l.queue.len() as u32,
        };
        Some(BookSnapshot {
            market,
            step: self.step,
            status: mk.status,
            bids: mk.bids.iter().rev().take(depth).map(level).collect(),
            asks: mk.asks.iter().take(depth).map(level).collect(),
        })
    }

    pub fn best_bid(&self, market: MarketId) -> Option<f64> {
        let mk = &self.markets[self.market_index(market).ok()?];
        mk.best_bid().map(|t| mk.price(t))
    }

    pub fn best_ask(&self, market: MarketId) -> Option<f64> {
        let mk = &self.markets[self.market_index(market).ok()?];
        mk.best_ask().map(|t| mk.price(t))
    }

    /// Halfway between the best bid and ask, when both exist.
    pub fn mid(&self, market: MarketId) -> Option<f64> {
        self.markets[self.market_index(market).ok()?].mid()
    }

    /// The price margin and equity are measured at: an exponential average of the mid (or of
    /// the last trade when the book is one-sided), updated once per step.
    pub fn mark(&self, market: MarketId) -> Option<f64> {
        Some(self.markets[self.market_index(market).ok()?].mark)
    }

    pub fn last_price(&self, market: MarketId) -> Option<f64> {
        let mk = &self.markets[self.market_index(market).ok()?];
        mk.last_tick.map(|t| mk.price(t))
    }

    /// **Privileged.** The current fair value, for the game and never for players.
    pub fn fair_value(&self, market: MarketId) -> Option<f64> {
        Some(self.markets[self.market_index(market).ok()?].fair.value)
    }

    /// **Privileged.** Fair value in a serializable form whose field name marks it as such.
    pub fn fair_view(&self, market: MarketId) -> Option<FairView> {
        Some(FairView {
            market,
            step: self.step,
            privileged_fair_value: self.fair_value(market)?,
        })
    }

    /// **Privileged.** What fair value will be after `steps_ahead` more steps, from the seed,
    /// the state now and the events scheduled now. Nothing advances. Order flow never moves
    /// fair value, so only events scheduled later can make this differ from what happens.
    pub fn peek_fair(&self, market: MarketId, steps_ahead: u64) -> Option<f64> {
        let mk = &self.markets[self.market_index(market).ok()?];
        if mk.status == MarketStatus::Settled {
            return Some(mk.fair.value);
        }
        let mut fair = mk.fair.clone();
        let floor = mk.price(mk.min_tick);
        for s in 1..=steps_ahead {
            let events = mk
                .schedule
                .get(&(self.step + s))
                .map_or(&[][..], Vec::as_slice);
            fair.advance(events, floor);
        }
        Some(fair.value)
    }

    /// Events scheduled for the market and not yet applied, by step.
    pub fn scheduled(&self, market: MarketId) -> Vec<(u64, Event)> {
        let Ok(m) = self.market_index(market) else {
            return Vec::new();
        };
        self.markets[m]
            .schedule
            .iter()
            .flat_map(|(s, es)| es.iter().map(move |e| (*s, e.clone())))
            .collect()
    }

    /// Every trade with a sequence number above `seq`, oldest first. `trades_since(0)` is the
    /// whole tape.
    pub fn trades_since(&self, seq: u64) -> &[Trade] {
        let start = usize::try_from(seq)
            .unwrap_or(usize::MAX)
            .min(self.tape.len());
        &self.tape[start..]
    }

    pub fn tape(&self) -> &[Trade] {
        &self.tape
    }

    /// Every liquidation so far, oldest first.
    pub fn liquidations(&self) -> &[Liquidation] {
        &self.liquidations
    }

    pub fn stats(&self, market: MarketId) -> Option<MarketStats> {
        let mk = &self.markets[self.market_index(market).ok()?];
        Some(MarketStats {
            trades: mk.stats.trades,
            volume: mk.size(mk.stats.volume),
            notional: grid::cash_to_f64(mk.stats.notional),
            liquidations: mk.stats.liquidations,
        })
    }

    pub fn status(&self, market: MarketId) -> Option<MarketStatus> {
        Some(self.markets[self.market_index(market).ok()?].status)
    }

    pub fn market(&self, market: MarketId) -> Option<MarketView> {
        let mk = &self.markets[self.market_index(market).ok()?];
        Some(MarketView {
            id: mk.id,
            name: mk.name.clone(),
            kind: mk.kind,
            status: mk.status,
            step: self.step,
            tick_size: mk.prices.step(),
            lot_size: mk.sizes.step(),
            fees: mk.fees,
            best_bid: mk.best_bid().map(|t| mk.price(t)),
            best_ask: mk.best_ask().map(|t| mk.price(t)),
            mid: mk.mid(),
            mark: mk.mark,
            last_price: mk.last_tick.map(|t| mk.price(t)),
            settled_value: mk.settled_value,
            stats: self.stats(market)?,
        })
    }

    pub fn markets(&self) -> Vec<MarketView> {
        self.markets
            .iter()
            .filter_map(|m| self.market(m.id))
            .collect()
    }

    pub fn cash(&self, account: AccountId) -> Option<f64> {
        let a = self.account_index(account).ok()?;
        Some(grid::cash_to_f64(self.accounts[a].cash))
    }

    /// The account's cash in hundred-millionths, exactly.
    pub fn cash_units(&self, account: AccountId) -> Option<i128> {
        let a = self.account_index(account).ok()?;
        Some(self.accounts[a].cash)
    }

    /// The signed position in lots, exactly.
    pub fn position_lots(&self, account: AccountId, market: MarketId) -> Option<i64> {
        let a = self.account_index(account).ok()?;
        let m = self.market_index(market).ok()?;
        Some(self.accounts[a].pos(m))
    }

    pub fn position(&self, account: AccountId, market: MarketId) -> Option<f64> {
        let lots = self.position_lots(account, market)?;
        Some(self.markets[market.0 as usize].size(lots))
    }

    /// Cash plus every position at its mark.
    pub fn equity(&self, account: AccountId) -> Option<f64> {
        Some(self.equity_of(self.account_index(account).ok()?))
    }

    /// [`Exchange::equity`] in hundred-millionths, exactly: cash plus every position valued
    /// at its mark, the mark first rounded to a whole number of cash units per lot. The same
    /// book always gives the same integer, so a game can keep scores that never drift.
    pub fn equity_units(&self, account: AccountId) -> Option<i128> {
        let a = self.account_index(account).ok()?;
        let acct = &self.accounts[a];
        let mut equity = acct.cash;
        for (m, h) in acct.holdings.iter().enumerate() {
            if h.pos != 0 {
                let mk = &self.markets[m];
                let per_lot = grid::cash_from_f64(mk.mark * mk.sizes.step());
                equity += i128::from(h.pos) * per_lot;
            }
        }
        Some(equity)
    }

    pub fn orders(&self, account: AccountId) -> Vec<OrderView> {
        let Ok(a) = self.account_index(account) else {
            return Vec::new();
        };
        self.accounts[a]
            .orders
            .iter()
            .map(|id| {
                let o = &self.orders[id];
                let mk = &self.markets[o.market];
                OrderView {
                    id: OrderId(*id),
                    market: mk.id,
                    side: o.side,
                    price: mk.price(o.price),
                    size: mk.size(o.remaining),
                    original_size: mk.size(o.original),
                    step: o.step,
                }
            })
            .collect()
    }

    pub fn account(&self, account: AccountId) -> Option<AccountView> {
        let a = self.account_index(account).ok()?;
        let acct = &self.accounts[a];
        let mut positions = Vec::new();
        let (mut realized, mut unrealized) = (0.0, 0.0);
        for (m, h) in acct.holdings.iter().enumerate() {
            if h.pos == 0 && !h.traded && h.cap.is_none() {
                continue;
            }
            let mk = &self.markets[m];
            let value = mk.size(h.pos) * mk.mark;
            let u = value - grid::cash_to_f64(h.cost_basis);
            let r = grid::cash_to_f64(h.cash_flow + h.cost_basis);
            realized += r;
            unrealized += u;
            positions.push(PositionView {
                market: mk.id,
                size: mk.size(h.pos),
                avg_entry: (h.pos != 0).then(|| grid::cash_to_f64(h.cost_basis) / mk.size(h.pos)),
                mark: mk.mark,
                unrealized_pnl: u,
                realized_pnl: r,
                fees_paid: grid::cash_to_f64(h.fees),
                cap: h.cap.or(mk.position_cap).map(|c| mk.size(c)),
            });
        }
        Some(AccountView {
            id: account,
            kind: acct.kind,
            cash_only: acct.cash_only,
            cash: grid::cash_to_f64(acct.cash),
            equity: self.equity_of(a),
            maintenance: self.maintenance_of(a),
            realized_pnl: realized,
            unrealized_pnl: unrealized,
            positions,
            orders: self.orders(account),
            liquidations: acct.liquidations,
        })
    }

    // ----- internals: lookup and checks --------------------------------------------------------

    fn account_index(&self, id: AccountId) -> Result<usize, Reject> {
        let i = id.0 as usize;
        (i < self.accounts.len())
            .then_some(i)
            .ok_or(Reject::UnknownAccount)
    }

    fn market_index(&self, id: MarketId) -> Result<usize, Reject> {
        let i = id.0 as usize;
        (i < self.markets.len())
            .then_some(i)
            .ok_or(Reject::UnknownMarket)
    }

    fn crosses(&self, m: usize, side: Side, limit: Option<i64>) -> bool {
        let mk = &self.markets[m];
        match (side, limit) {
            (_, None) => true,
            (Side::Buy, Some(p)) => mk.best_ask().is_some_and(|a| a <= p),
            (Side::Sell, Some(p)) => mk.best_bid().is_some_and(|b| b >= p),
        }
    }

    fn equity_of(&self, a: usize) -> f64 {
        let acct = &self.accounts[a];
        let mut equity = grid::cash_to_f64(acct.cash);
        for (m, h) in acct.holdings.iter().enumerate() {
            if h.pos != 0 {
                let mk = &self.markets[m];
                equity += mk.size(h.pos) * mk.mark;
            }
        }
        equity
    }

    fn maintenance_of(&self, a: usize) -> f64 {
        let acct = &self.accounts[a];
        let mut total = 0.0;
        for (m, h) in acct.holdings.iter().enumerate() {
            let mk = &self.markets[m];
            if let (true, Some((mm, _))) = (h.pos != 0, mk.maintenance()) {
                total += mk.size(h.pos.abs()) * mk.mark * mm;
            }
        }
        total
    }

    /// Lots on open buy and sell orders per market, and the cash reserved for a cash-only
    /// account's resting spot bids (price, size and the larger fee).
    fn open_exposure(&self, a: usize) -> (Vec<[i64; 2]>, i128) {
        let acct = &self.accounts[a];
        let mut opens = vec![[0i64; 2]; self.markets.len()];
        let mut reserved = 0i128;
        for id in &acct.orders {
            let o = &self.orders[id];
            match o.side {
                Side::Buy => {
                    opens[o.market][0] += o.remaining;
                    let mk = &self.markets[o.market];
                    if acct.cash_only && mk.is_spot() {
                        reserved += self.buy_cost(o.market, o.price, o.remaining);
                    }
                }
                Side::Sell => opens[o.market][1] += o.remaining,
            }
        }
        (opens, reserved)
    }

    /// The most a buy of `lots` at `ticks` can cost, fee included.
    fn buy_cost(&self, m: usize, ticks: i64, lots: i64) -> i128 {
        let mk = &self.markets[m];
        let notional = i128::from(ticks) * i128::from(lots) * mk.cash_per_tick_lot;
        notional + mk.fee(notional, mk.maker_ppm.max(mk.taker_ppm))
    }

    /// The equity an account needs for its positions and open orders, each market's position
    /// taken at its worst case: every open buy filled, or every open sell filled.
    fn requirement(&self, a: usize, opens: &[[i64; 2]]) -> f64 {
        let acct = &self.accounts[a];
        let mut total = 0.0;
        for (m, mk) in self.markets.iter().enumerate() {
            let pos = acct.pos(m);
            let [buys, sells] = opens[m];
            if pos == 0 && buys == 0 && sells == 0 {
                continue;
            }
            let long = mk.size((pos + buys).max(0));
            let short = mk.size((sells - pos).max(0));
            total += match mk.kind {
                MarketKind::Spot { .. } if acct.cash_only => 0.0,
                MarketKind::Spot { initial_margin }
                | MarketKind::Perpetual { initial_margin, .. } => {
                    long.max(short) * mk.mark * initial_margin
                }
                MarketKind::Contract { min, max } => {
                    let mark = mk.mark.clamp(min, max);
                    (long * (mark - min)).max(short * (max - mark))
                }
            };
        }
        total
    }

    fn check_order(
        &self,
        a: usize,
        m: usize,
        side: Side,
        limit: Option<i64>,
        lots: i64,
    ) -> Result<(), Reject> {
        let acct = &self.accounts[a];
        if !acct.is_player() {
            return Ok(());
        }
        let mk = &self.markets[m];
        let (mut opens, mut reserved) = self.open_exposure(a);
        let before = self.requirement(a, &opens);
        let pos = acct.pos(m);
        match side {
            Side::Buy => opens[m][0] += lots,
            Side::Sell => opens[m][1] += lots,
        }
        let cap = acct.holdings.get(m).and_then(|h| h.cap).or(mk.position_cap);
        if let Some(cap) = cap {
            let worst = match side {
                Side::Buy => pos + opens[m][0],
                Side::Sell => opens[m][1] - pos,
            };
            if worst > cap {
                return Err(Reject::PositionCap);
            }
        }
        if acct.cash_only && mk.is_spot() {
            match side {
                Side::Sell if pos - opens[m][1] < 0 => return Err(Reject::InsufficientPosition),
                Side::Sell => {}
                Side::Buy => {
                    // A market buy reserves nothing: it is capped at fill time by what the
                    // account can pay. A limit buy reserves its whole cost.
                    if let Some(ticks) = limit {
                        reserved += self.buy_cost(m, ticks, lots);
                    }
                    if acct.cash - reserved < 0 || (limit.is_none() && acct.cash - reserved == 0) {
                        return Err(Reject::InsufficientCash);
                    }
                }
            }
        }
        let after = self.requirement(a, &opens);
        if after > before + 1e-9 {
            let free = self.equity_of(a) - grid::cash_to_f64(reserved);
            if free < after {
                return Err(Reject::InsufficientMargin);
            }
        }
        Ok(())
    }

    // ----- internals: matching -----------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn execute(
        &mut self,
        a: usize,
        m: usize,
        side: Side,
        limit: Option<i64>,
        lots: i64,
        tif: TimeInForce,
        house_level: Option<(usize, i64)>,
    ) -> Execution {
        let id = self.next_order;
        self.next_order += 1;
        let mut remaining = lots;
        let mut fills = Vec::new();
        let mut self_trade = Vec::new();
        // A cash-only spot buyer can spend only its free cash; each fill is cut to what is left.
        let mut budget = {
            let acct = &self.accounts[a];
            (side == Side::Buy && acct.is_player() && acct.cash_only && self.markets[m].is_spot())
                .then(|| acct.cash - self.open_exposure(a).1)
        };
        while remaining > 0 {
            let mk = &self.markets[m];
            let best = match side {
                Side::Buy => mk.asks.first_key_value(),
                Side::Sell => mk.bids.last_key_value(),
            };
            let Some((&price, level)) = best else { break };
            let crosses = match (side, limit) {
                (_, None) => true,
                (Side::Buy, Some(l)) => price <= l,
                (Side::Sell, Some(l)) => price >= l,
            };
            if !crosses {
                break;
            }
            let maker_id = *level.queue.front().expect("levels are never empty");
            let maker = &self.orders[&maker_id];
            let (maker_account, maker_left) = (maker.account, maker.remaining);
            if maker_account == a {
                self.remove_order(maker_id);
                self_trade.push(OrderId(maker_id));
                continue;
            }
            let mut fill = remaining.min(maker_left);
            if let Some(b) = budget {
                let per_lot = i128::from(price) * mk.cash_per_tick_lot;
                let affordable = (b * PPM / (per_lot * (PPM + mk.taker_ppm))).max(0);
                fill = fill.min(i64::try_from(affordable).unwrap_or(i64::MAX));
                if fill == 0 {
                    break;
                }
            }
            let (trade, taker_cost) = self.trade(
                m,
                a,
                maker_account,
                side,
                price,
                fill,
                Some(id),
                Some(maker_id),
            );
            if let Some(b) = budget.as_mut() {
                *b -= taker_cost;
            }
            self.consume(maker_id, fill);
            remaining -= fill;
            fills.push(trade);
        }
        let rested = remaining > 0 && limit.is_some() && tif != TimeInForce::Ioc;
        if rested {
            let price = limit.expect("checked above");
            self.orders.insert(
                id,
                Resting {
                    account: a,
                    market: m,
                    side,
                    price,
                    remaining,
                    original: lots,
                    step: self.step,
                    house_level,
                },
            );
            let mk = &mut self.markets[m];
            let book = match side {
                Side::Buy => &mut mk.bids,
                Side::Sell => &mut mk.asks,
            };
            let level = book.entry(price).or_default();
            level.queue.push_back(id);
            level.lots += remaining;
            self.accounts[a].orders.insert(id);
        }
        Execution {
            id,
            fills,
            remaining,
            rested,
            self_trade,
        }
    }

    /// Books one trade between a taker and a maker and puts it on the tape. Returns the trade and
    /// what it cost the taker as a buyer (notional plus fee), for a cash-only budget.
    #[allow(clippy::too_many_arguments)]
    fn trade(
        &mut self,
        m: usize,
        taker: usize,
        maker: usize,
        taker_side: Side,
        price: i64,
        lots: i64,
        taker_order: Option<u64>,
        maker_order: Option<u64>,
    ) -> (Trade, i128) {
        let liquidation = taker_order.is_none();
        let mk = &self.markets[m];
        let notional = i128::from(price) * i128::from(lots) * mk.cash_per_tick_lot;
        let (taker_fee, maker_fee) = if liquidation {
            (0, 0)
        } else {
            (
                mk.fee(notional, mk.taker_ppm),
                mk.fee(notional, mk.maker_ppm),
            )
        };
        let (buyer, seller) = match taker_side {
            Side::Buy => (taker, maker),
            Side::Sell => (maker, taker),
        };
        self.book_fill(buyer, m, lots, -notional);
        self.book_fill(seller, m, -lots, notional);
        for (who, fee) in [(taker, taker_fee), (maker, maker_fee)] {
            if fee != 0 {
                let acct = &mut self.accounts[who];
                acct.cash -= fee;
                let h = acct.holding_mut(m);
                h.cash_flow -= fee;
                h.fees += fee;
                self.accounts[FEES].cash += fee;
            }
        }
        let mk = &mut self.markets[m];
        mk.stats.trades += 1;
        mk.stats.volume += lots;
        mk.stats.notional += notional;
        if liquidation {
            mk.stats.liquidations += 1;
        } else {
            mk.last_tick = Some(price);
        }
        let trade = Trade {
            seq: self.tape.len() as u64 + 1,
            step: self.step,
            market: mk.id,
            price: mk.price(price),
            size: mk.size(lots),
            taker: AccountId(taker as u32),
            maker: AccountId(maker as u32),
            taker_side,
            taker_order: taker_order.map(OrderId),
            maker_order: maker_order.map(OrderId),
            liquidation,
        };
        self.tape.push(trade.clone());
        (trade, notional + taker_fee)
    }

    /// Moves `lots` (signed) into an account's position for `cash` (signed, received) and keeps
    /// the cost basis of what stays open.
    fn book_fill(&mut self, a: usize, m: usize, lots: i64, cash: i128) {
        let acct = &mut self.accounts[a];
        acct.cash += cash;
        let h = acct.holding_mut(m);
        h.cash_flow += cash;
        h.traded = true;
        let before = h.pos;
        let after = before + lots;
        if before == 0 || before.signum() == lots.signum() {
            h.cost_basis -= cash;
        } else if after == 0 || after.signum() == before.signum() {
            h.cost_basis -= h.cost_basis * i128::from(lots.abs()) / i128::from(before.abs());
        } else {
            // A flip: the old position closes in full and the rest of the trade opens the new one.
            h.cost_basis = -cash * i128::from(after.abs()) / i128::from(lots.abs());
        }
        if after == 0 {
            h.cost_basis = 0;
        }
        h.pos = after;
    }

    /// Takes `lots` off a resting order after a fill, and off the house level it came from.
    fn consume(&mut self, id: u64, lots: i64) {
        let o = self.orders.get_mut(&id).expect("the maker order exists");
        o.remaining -= lots;
        let (m, side, price, done) = (o.market, o.side, o.price, o.remaining == 0);
        let mk = &mut self.markets[m];
        if let Some((level, full)) = o.house_level {
            let share = &mut mk.available[side_index(side)][level];
            *share = (*share - lots as f64 / full as f64).max(0.0);
        }
        let book = match side {
            Side::Buy => &mut mk.bids,
            Side::Sell => &mut mk.asks,
        };
        book.get_mut(&price).expect("the level exists").lots -= lots;
        if done {
            self.remove_order(id);
        }
    }

    fn remove_order(&mut self, id: u64) -> Option<Resting> {
        let o = self.orders.remove(&id)?;
        let mk = &mut self.markets[o.market];
        let book = match o.side {
            Side::Buy => &mut mk.bids,
            Side::Sell => &mut mk.asks,
        };
        if let Some(level) = book.get_mut(&o.price) {
            if let Some(i) = level.queue.iter().position(|x| *x == id) {
                level.queue.remove(i);
            }
            level.lots -= o.remaining;
            if level.queue.is_empty() {
                book.remove(&o.price);
            }
        }
        self.accounts[o.account].orders.remove(&id);
        Some(o)
    }

    fn cancel_where(&mut self, a: usize, keep: impl Fn(&Resting) -> bool) -> Vec<OrderId> {
        let ids: Vec<u64> = self.accounts[a]
            .orders
            .iter()
            .filter(|id| keep(&self.orders[id]))
            .copied()
            .collect();
        for id in &ids {
            self.remove_order(*id);
        }
        ids.into_iter().map(OrderId).collect()
    }

    fn report(&self, m: usize, lots: i64, exec: Execution) -> OrderReport {
        let mk = &self.markets[m];
        let filled_lots = lots - exec.remaining;
        let (mut size, mut notional) = (0.0, 0.0);
        for f in &exec.fills {
            size += f.size;
            notional += f.size * f.price;
        }
        OrderReport {
            order_id: OrderId(exec.id),
            status: if exec.remaining == 0 {
                OrderStatus::Filled
            } else if exec.rested {
                OrderStatus::Resting
            } else {
                OrderStatus::Expired
            },
            fills: exec.fills,
            filled: mk.size(filled_lots),
            avg_price: (size > 0.0).then(|| notional / size),
            resting: if exec.rested {
                mk.size(exec.remaining)
            } else {
                0.0
            },
            self_trade_cancelled: exec.self_trade,
        }
    }

    // ----- internals: the step -----------------------------------------------------------------

    fn apply_status_event(&mut self, m: usize, event: &Event) {
        let mk = &mut self.markets[m];
        match (event, mk.status) {
            (Event::Halt, MarketStatus::Trading) => mk.status = MarketStatus::Halted,
            (Event::Resume, MarketStatus::Halted) => {
                mk.status = MarketStatus::Trading;
                self.requote(m);
            }
            (Event::List, MarketStatus::NotListed) => {
                mk.status = MarketStatus::Trading;
                mk.mark = mk.fair.value;
                self.requote(m);
            }
            (Event::Makers { makers }, _) => {
                let n = makers.depth.len();
                mk.makers = makers.clone();
                for side in &mut mk.available {
                    side.resize(n, 1.0);
                }
            }
            (Event::Noise { noise }, _) => mk.noise = *noise,
            _ => {}
        }
    }

    /// The house maker cancels its ladder and posts a new one around
    /// `fair + mid_weight × (mid − fair)`, each level at its available share.
    fn requote(&mut self, m: usize) {
        // The reference is read from the book as it stands, house quotes included, so a sweep
        // that thinned one side shifts it.
        let mk = &self.markets[m];
        let fair = mk.fair.value;
        let reference = match mk.reference_price() {
            Some(mid) => fair + mk.makers.mid_weight * (mid - fair),
            None => fair,
        };
        let house = mk.house;
        self.cancel_where(house, |_| true);
        let mk = &mut self.markets[m];
        if !mk.makers.enabled || mk.status != MarketStatus::Trading {
            return;
        }
        let refill = mk.makers.refill_rate;
        for side in &mut mk.available {
            for share in side.iter_mut() {
                *share = (*share + refill).min(1.0);
            }
        }
        let makers = mk.makers.clone();
        let (prices, sizes, min_tick, max_tick) = (mk.prices, mk.sizes, mk.min_tick, mk.max_tick);
        for side in [Side::Buy, Side::Sell] {
            let mut previous: Option<i64> = None;
            for (i, notional) in makers.depth.iter().enumerate() {
                let offset = makers.half_spread + makers.level_spacing * i as f64;
                let mut ticks = match side {
                    Side::Buy => prices.floor(reference * (1.0 - offset)),
                    Side::Sell => prices.ceil(reference * (1.0 + offset)),
                };
                // Levels are at least a tick apart even when the spacing rounds to nothing.
                if let Some(p) = previous {
                    ticks = match side {
                        Side::Buy => ticks.min(p - 1),
                        Side::Sell => ticks.max(p + 1),
                    };
                }
                previous = Some(ticks);
                if ticks < min_tick || ticks > max_tick {
                    continue;
                }
                let full = sizes.round(notional / reference);
                let share = self.markets[m].available[side_index(side)][i];
                let lots = (full as f64 * share).floor() as i64;
                if full <= 0 || lots <= 0 {
                    continue;
                }
                self.execute(
                    house,
                    m,
                    side,
                    Some(ticks),
                    lots,
                    TimeInForce::Gtc,
                    Some((i, full)),
                );
            }
        }
    }

    fn trade_noise(&mut self, m: usize) {
        let mk = &mut self.markets[m];
        if !mk.noise.enabled {
            return;
        }
        let noise = mk.noise;
        let whole = noise.orders_per_step.floor();
        let count =
            whole as u64 + u64::from(mk.noise_rng.uniform() < noise.orders_per_step - whole);
        let account = mk.noise_account;
        for _ in 0..count {
            let mk = &mut self.markets[m];
            let side = if mk.noise_rng.next_u64() >> 63 == 0 {
                Side::Buy
            } else {
                Side::Sell
            };
            let notional = noise.mean_notional * mk.noise_rng.range(0.5, 1.5);
            let lots = mk.sizes.round(notional / mk.mark).max(1);
            let limit = match side {
                Side::Buy => mk.prices.floor(mk.mark * (1.0 + noise.max_slippage)),
                Side::Sell => mk.prices.ceil(mk.mark * (1.0 - noise.max_slippage)),
            };
            let limit = limit.clamp(mk.min_tick, mk.max_tick);
            self.execute(account, m, side, Some(limit), lots, TimeInForce::Ioc, None);
        }
    }

    fn update_mark(&mut self, m: usize) {
        let mk = &mut self.markets[m];
        if let Some(price) = mk.reference_price() {
            mk.mark += mk.mark_weight * (price - mk.mark);
        }
        if let MarketKind::Contract { min, max } = mk.kind {
            mk.mark = mk.mark.clamp(min, max);
        }
    }

    /// Liquidates, in account order, every player whose equity is below the maintenance of its
    /// perpetual positions. The keeper takes each such position over at the mark (rounded to a
    /// tick), charges the penalty out of what equity is left, and pays any shortfall so the
    /// account ends at zero rather than below.
    fn run_keeper(&mut self) -> Vec<Liquidation> {
        let mut out = Vec::new();
        for a in 0..self.accounts.len() {
            if !self.accounts[a].is_player() {
                continue;
            }
            let maintenance = self.maintenance_of(a);
            if maintenance <= 0.0 {
                continue;
            }
            let equity = self.equity_of(a);
            if equity >= maintenance {
                continue;
            }
            self.cancel_where(a, |_| true);
            let mut closed = Vec::new();
            let mut penalty = 0i128;
            for m in 0..self.markets.len() {
                let pos = self.accounts[a].pos(m);
                let mk = &self.markets[m];
                let Some((_, rate)) = mk.maintenance() else {
                    continue;
                };
                if pos == 0 || mk.status == MarketStatus::Settled {
                    continue;
                }
                let ticks = mk.prices.round(mk.mark).max(mk.min_tick);
                let side = if pos > 0 { Side::Sell } else { Side::Buy };
                let price = mk.price(ticks);
                let (trade, _) = self.trade(m, a, KEEPER, side, ticks, pos.abs(), None, None);
                penalty += grid::cash_from_f64(trade.size * trade.price * rate);
                closed.push(ClosedPosition {
                    market: self.markets[m].id,
                    size: self.markets[m].size(pos),
                    price,
                });
            }
            let left = grid::cash_from_f64(self.equity_of(a)).max(0);
            let penalty = penalty.min(left);
            self.accounts[a].cash -= penalty;
            self.accounts[KEEPER].cash += penalty;
            let flat = self.accounts[a].holdings.iter().all(|h| h.pos == 0);
            let shortfall = if flat && self.accounts[a].cash < 0 {
                -self.accounts[a].cash
            } else {
                0
            };
            self.accounts[a].cash += shortfall;
            self.accounts[KEEPER].cash -= shortfall;
            self.accounts[a].liquidations += 1;
            out.push(Liquidation {
                step: self.step,
                account: AccountId(a as u32),
                equity,
                maintenance,
                closed,
                penalty: grid::cash_to_f64(penalty),
                shortfall_covered: grid::cash_to_f64(shortfall),
            });
        }
        out
    }
}

fn side_index(side: Side) -> usize {
    match side {
        Side::Buy => 0,
        Side::Sell => 1,
    }
}

fn validate_makers(m: &MakerConfig) -> Result<(), ()> {
    let ok = m.half_spread.is_finite()
        && m.half_spread >= 0.0
        && m.level_spacing.is_finite()
        && m.level_spacing >= 0.0
        && m.depth.iter().all(|d| d.is_finite() && *d >= 0.0)
        && (0.0..=1.0).contains(&m.refill_rate)
        && (0.0..=1.0).contains(&m.mid_weight)
        && m.half_spread + m.level_spacing * (m.depth.len() as f64) < 1.0;
    ok.then_some(()).ok_or(())
}

fn validate_noise(n: &NoiseConfig) -> Result<(), ()> {
    let ok = n.orders_per_step.is_finite()
        && (0.0..=10_000.0).contains(&n.orders_per_step)
        && n.mean_notional.is_finite()
        && n.mean_notional >= 0.0
        && (0.0..1.0).contains(&n.max_slippage);
    ok.then_some(()).ok_or(())
}

fn validate_regime(r: &FairRegime) -> Result<(), ()> {
    let ok = r.drift.is_finite()
        && r.volatility.is_finite()
        && r.volatility >= 0.0
        && (0.0..=1.0).contains(&r.reversion)
        && r.anchor.is_none_or(|a| a.is_finite() && a > 0.0);
    ok.then_some(()).ok_or(())
}
