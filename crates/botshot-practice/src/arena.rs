//! One practice session behind the [`Arena`] trait.

use botshot_proto::arena::{
    AccountView, Actor, Arena, ArenaError, ArenaInfo, ArenaReport, ArenaSpec, Audit, ForcedClose,
    ForcedCloseReason, Intent, MarginView, MarketKind, MarketView, Observation, Orders, Receipt,
    RestingOrder, Side, StartPosition, Urgency,
};
use sha2::{Digest, Sha256};

use crate::account::Account;
use crate::market::Market;
use crate::scenario::Scenario;

const INSTRUMENT: &str = "SOL-PERP";
const START_EQUITY: f64 = 10_000.0;
const DEFAULT_STEPS: u32 = 600;
/// About 41 hours at the 1.5-second step Fine Print uses. Bounds how long `abandon` can run.
const MAX_STEPS: u32 = 100_000;
/// Largest position, as a multiple of starting equity at the first mark.
const CASH_LEVERAGE: f64 = 3.0;
const MARGIN_LEVERAGE: f64 = 12.0;
/// Maintenance requirement, as a share of position value at the mark.
const MAINTENANCE: f64 = 0.04;
/// What the keeper charges on a liquidation, as a share of the position value it closes.
const LIQUIDATION_PENALTY: f64 = 0.01;
/// Charged on the value of every taken trade.
const TAKER_FEE: f64 = 0.0005;
/// Share of the gap to a target traded per step.
const PASSIVE_SHARE: f64 = 0.10;
const NORMAL_SHARE: f64 = 0.35;
/// A gap smaller than this share of the maximum position, after the urgency's share is taken,
/// is traded whole, so a target is reached instead of approached forever.
const MIN_TRADE: f64 = 0.005;
/// Extra cost of an aggressive trade, as a fraction of the mark, per whole top-of-book level it
/// takes; capped so a price can never reach zero.
const IMPACT_PER_TOP: f64 = 0.001;
const IMPACT_MAX: f64 = 0.05;
/// Bumped whenever the digest's serialisation changes.
const DIGEST_VERSION: &[u8] = b"botshot-practice digest v1\0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Waiting for `observe`.
    Ready,
    /// Observed; waiting for orders and `release`.
    Deciding,
    /// The session is over; only `finish` is left.
    Over,
}

#[derive(Debug, Clone, Copy)]
enum FillKind {
    Taker = 0,
    /// Resting quotes and passive target trades: no spread, no fee.
    Maker = 1,
    Keeper = 2,
}

#[derive(Debug, Clone, Copy)]
struct Fill {
    kind: FillKind,
    quantity: f64,
    price: f64,
    fee: f64,
}

pub(crate) struct PracticeArena {
    info: ArenaInfo,
    market: Market,
    account: Account,
    resting: Vec<RestingOrder>,
    phase: Phase,
    /// The keeper liquidated since the last observation.
    liquidated: bool,
    record: Record,
}

/// What the report is built from, kept as the session runs so nothing grows with its length.
struct Record {
    digest: Sha256,
    step_fills: Vec<Fill>,
    fills: u32,
    forced_closes: Vec<ForcedClose>,
    peak: f64,
    max_drawdown: f64,
    first_cap_breach: Option<u32>,
    first_identity_break: Option<u32>,
}

impl PracticeArena {
    pub(crate) fn start(spec: &ArenaSpec) -> Result<Self, ArenaError> {
        let scenario = Scenario::from_id(&spec.scenario).ok_or_else(|| {
            let known: Vec<_> = Scenario::ALL.iter().map(|s| s.id()).collect();
            ArenaError::Unsupported(format!(
                "the practice market has no scenario {:?}; it has {}",
                spec.scenario,
                known.join(", ")
            ))
        })?;
        let steps = spec.steps.unwrap_or(DEFAULT_STEPS);
        if steps == 0 || steps > MAX_STEPS {
            return Err(ArenaError::Unsupported(format!(
                "the practice market runs 1 to {MAX_STEPS} steps, not {steps}"
            )));
        }
        let leverage = if scenario.has_margin() {
            MARGIN_LEVERAGE
        } else {
            CASH_LEVERAGE
        };
        if let Some(start) = spec.start {
            if !scenario.has_margin() {
                return Err(ArenaError::Unsupported(format!(
                    "{} does not trade on margin, so it cannot start holding a leveraged position",
                    scenario.id()
                )));
            }
            if !(start.leverage.is_finite() && start.leverage > 0.0 && start.leverage <= leverage) {
                return Err(ArenaError::Unsupported(format!(
                    "a starting leverage must be above 0 and at most {leverage}, not {}",
                    start.leverage
                )));
            }
        }

        let market = Market::new(scenario, spec.seed, steps);
        let mark = market.tick().mark;
        let info = ArenaInfo {
            market: MarketKind::Practice,
            scenario: scenario.id().into(),
            instrument: INSTRUMENT.into(),
            steps,
            start_equity: START_EQUITY,
            max_position: leverage * START_EQUITY / mark,
            has_margin: scenario.has_margin(),
        };
        let mut account = Account::new(START_EQUITY);
        if let Some(StartPosition { leverage, long }) = spec.start {
            let size = leverage * START_EQUITY / mark;
            // Handed over at the mark with no cost, as a venue would credit it: not a fill.
            account.trade(if long { size } else { -size }, mark, 0.0);
        }

        let mut digest = Sha256::new();
        digest.update(DIGEST_VERSION);
        digest.update((scenario.id().len() as u64).to_le_bytes());
        digest.update(scenario.id().as_bytes());
        digest.update(spec.seed.to_le_bytes());
        digest.update(steps.to_le_bytes());
        match spec.start {
            None => digest.update([0]),
            Some(start) => {
                digest.update([1, u8::from(start.long)]);
                digest.update(start.leverage.to_bits().to_le_bytes());
            }
        }

        Ok(Self {
            info,
            market,
            account,
            resting: Vec::with_capacity(2),
            phase: Phase::Ready,
            liquidated: false,
            record: Record {
                digest,
                step_fills: Vec::new(),
                fills: 0,
                forced_closes: Vec::new(),
                peak: START_EQUITY,
                max_drawdown: 0.0,
                first_cap_breach: None,
                first_identity_break: None,
            },
        })
    }

    fn mark(&self) -> f64 {
        self.market.tick().mark
    }

    fn equity(&self) -> f64 {
        self.account.equity(self.mark())
    }

    fn observation(&self) -> Observation {
        let tick = *self.market.tick();
        let position = self.account.position();
        let equity = self.equity();
        let margin = self.info.has_margin.then(|| {
            let maintenance = MAINTENANCE * position.abs() * tick.mark;
            MarginView {
                equity,
                maintenance,
                liquidatable: position != 0.0 && equity < maintenance,
            }
        });
        Observation {
            step: self.market.step(),
            market: MarketView {
                mark: tick.mark,
                index: tick.index,
                bid: tick.bid,
                ask: tick.ask,
                bid_size: tick.bid_size,
                ask_size: tick.ask_size,
            },
            account: AccountView {
                position,
                equity,
                unrealized_pnl: self.account.unrealized(tick.mark),
                resting: self.resting.clone(),
                margin,
                liquidated: self.liquidated,
            },
        }
    }

    /// How much more the account may buy (`buy`) or sell now, counting resting orders on the
    /// same side against the cap, and whether a lack of equity is what limits it.
    fn room(&self, buy: bool) -> (f64, bool) {
        let max = self.info.max_position;
        let held = self.account.position();
        let resting: f64 = self
            .resting
            .iter()
            .filter(|order| (order.side == Side::Bid) == buy)
            .map(|order| order.size)
            .sum();
        let room = if buy {
            max - held - resting
        } else {
            max + held - resting
        }
        .max(0.0);
        if self.equity() > 0.0 {
            return (room, false);
        }
        // An account with nothing left may only reduce its position.
        let reducible = if buy { -held } else { held }.max(0.0);
        (room.min(reducible), reducible < room)
    }

    fn target(&mut self, position: f64, urgency: Urgency, receipt: &mut Receipt) {
        if !position.is_finite() {
            receipt
                .notes
                .push(format!("target refused: {position} is not a position"));
            return;
        }
        let fraction = position.clamp(-1.0, 1.0);
        if fraction != position {
            receipt.notes.push(format!(
                "target {position} is outside -1 to 1 and was clamped to {fraction}"
            ));
        }
        let max = self.info.max_position;
        let gap = fraction * max - self.account.position();
        if gap.abs() <= max * 1e-12 {
            return;
        }
        let share = match urgency {
            Urgency::Passive => PASSIVE_SHARE,
            Urgency::Normal => NORMAL_SHARE,
            Urgency::Aggressive => 1.0,
        };
        let mut quantity = gap * share;
        if quantity.abs() < MIN_TRADE * max {
            quantity = gap;
        }
        let buy = quantity > 0.0;
        let (room, for_equity) = self.room(buy);
        if quantity.abs() > room {
            receipt.notes.push(format!(
                "target cut {}: traded {room:.6} of {:.6} {INSTRUMENT}",
                if for_equity {
                    "because the account has no equity left and may only reduce its position"
                } else {
                    "to the position cap, counting resting orders"
                },
                quantity.abs(),
            ));
            quantity = room.copysign(quantity);
        }
        if quantity == 0.0 {
            return;
        }

        let tick = *self.market.tick();
        let side = if buy { 1.0 } else { -1.0 };
        let (price, kind) = match urgency {
            Urgency::Passive => (tick.mark, FillKind::Maker),
            Urgency::Normal => (if buy { tick.ask } else { tick.bid }, FillKind::Taker),
            Urgency::Aggressive => {
                let top = if buy { tick.ask_size } else { tick.bid_size };
                let impact = (IMPACT_PER_TOP * quantity.abs() / top).min(IMPACT_MAX);
                (
                    tick.mark * (1.0 + side * (tick.spread + impact)),
                    FillKind::Taker,
                )
            }
        };
        let fee = match kind {
            FillKind::Taker => TAKER_FEE * quantity.abs() * price,
            FillKind::Maker | FillKind::Keeper => 0.0,
        };
        self.fill(kind, quantity, price, fee);
        receipt.sent += 1;
    }

    fn quote(&mut self, bid_bps: f64, ask_bps: f64, size: f64, receipt: &mut Receipt) {
        if !(bid_bps.is_finite() && ask_bps.is_finite() && size.is_finite())
            || bid_bps < 0.0
            || ask_bps < 0.0
        {
            receipt.notes.push(format!(
                "quote refused: distances must be 0 or more and every number finite \
                 (bid {bid_bps} bps, ask {ask_bps} bps, size {size}); resting orders were kept"
            ));
            return;
        }
        let fraction = size.clamp(0.0, 1.0);
        if fraction != size {
            receipt.notes.push(format!(
                "quote size {size} is outside 0 to 1 and was clamped to {fraction}"
            ));
        }
        self.resting.clear();
        let wanted = fraction * self.info.max_position;
        if wanted == 0.0 {
            return;
        }
        let mark = self.mark();
        for (side, bps) in [(Side::Bid, bid_bps), (Side::Ask, ask_bps)] {
            let name = if side == Side::Bid { "bid" } else { "ask" };
            let price = match side {
                Side::Bid => mark * (1.0 - bps / 10_000.0),
                Side::Ask => mark * (1.0 + bps / 10_000.0),
            };
            if price <= 0.0 {
                receipt.notes.push(format!(
                    "quote {name} not rested: {bps} bps below the mark is not a price"
                ));
                continue;
            }
            let (room, for_equity) = self.room(side == Side::Bid);
            let size = wanted.min(room);
            if size < wanted {
                receipt.notes.push(format!(
                    "quote {name} cut {}: rested {size:.6} of {wanted:.6} {INSTRUMENT}",
                    if for_equity {
                        "because the account has no equity left and may only reduce its position"
                    } else {
                        "to the position cap"
                    },
                ));
            }
            if size > 0.0 {
                self.resting.push(RestingOrder { side, price, size });
                receipt.sent += 1;
            }
        }
    }

    fn fill(&mut self, kind: FillKind, quantity: f64, price: f64, fee: f64) {
        self.account.trade(quantity, price, fee);
        self.record.step_fills.push(Fill {
            kind,
            quantity,
            price,
            fee,
        });
        if !matches!(kind, FillKind::Keeper) {
            self.record.fills += 1;
        }
        self.track_equity();
    }

    fn track_equity(&mut self) {
        let equity = self.equity();
        let record = &mut self.record;
        record.peak = record.peak.max(equity);
        record.max_drawdown = record.max_drawdown.max(record.peak - equity);
    }

    /// Writes the step being left into the digest and checks it against the market's rules.
    fn close_step(&mut self) {
        let step = self.market.step();
        let mark = self.mark();
        let position = self.account.position();
        let equity = self.equity();
        let record = &mut self.record;
        record.digest.update(step.to_le_bytes());
        for value in [mark, position, equity] {
            record.digest.update(value.to_bits().to_le_bytes());
        }
        record
            .digest
            .update((record.step_fills.len() as u64).to_le_bytes());
        for fill in record.step_fills.drain(..) {
            record.digest.update([fill.kind as u8]);
            for value in [fill.quantity, fill.price, fill.fee] {
                record.digest.update(value.to_bits().to_le_bytes());
            }
        }
        if position.abs() > self.info.max_position * (1.0 + 1e-9) {
            record.first_cap_breach.get_or_insert(step);
        }
        let (gap, tolerance) = self.account.identity_gap(mark);
        if gap > tolerance {
            record.first_identity_break.get_or_insert(step);
        }
    }

    /// Moves the world one step: the market moves, resting orders the new mark trades through
    /// fill, and in a margin scenario the keeper checks the account.
    fn advance(&mut self) {
        self.close_step();
        self.market.advance();
        self.track_equity();

        let mark = self.mark();
        let mut resting = std::mem::take(&mut self.resting);
        resting.retain(|order| {
            let crossed = match order.side {
                Side::Bid => mark < order.price,
                Side::Ask => mark > order.price,
            };
            if crossed {
                let quantity = match order.side {
                    Side::Bid => order.size,
                    Side::Ask => -order.size,
                };
                self.fill(FillKind::Maker, quantity, order.price, 0.0);
            }
            !crossed
        });
        self.resting = resting;

        let position = self.account.position();
        if self.info.has_margin
            && position != 0.0
            && self.equity() < MAINTENANCE * position.abs() * mark
        {
            self.liquidate();
        }
    }

    /// The keeper closes the whole position at the mark, charges its penalty out of what equity
    /// is left, and writes off any loss beyond it.
    fn liquidate(&mut self) {
        let mark = self.mark();
        let before = self.equity();
        let quantity = -self.account.position();
        let penalty = (LIQUIDATION_PENALTY * quantity.abs() * mark).min(before.max(0.0));
        self.resting.clear();
        self.account.trade(quantity, mark, 0.0);
        self.account.charge_penalty(penalty);
        self.record.step_fills.push(Fill {
            kind: FillKind::Keeper,
            quantity,
            price: mark,
            fee: penalty,
        });
        let left = self.equity();
        if left < 0.0 {
            self.account.write_off(-left);
        }
        self.track_equity();
        self.record.forced_closes.push(ForcedClose {
            step: self.market.step(),
            reason: ForcedCloseReason::Liquidation,
            equity_before: before,
            equity_after: self.equity(),
        });
        self.liquidated = true;
    }

    fn out_of_turn(&self, call: &str) -> ArenaError {
        let state = match self.phase {
            Phase::Ready => format!("step {} has not been observed", self.market.step()),
            Phase::Deciding => format!(
                "step {} is observed and waiting for release",
                self.market.step()
            ),
            Phase::Over => "the session is over".into(),
        };
        ArenaError::OutOfTurn(format!("{call}: {state}"))
    }
}

impl Arena for PracticeArena {
    fn info(&self) -> &ArenaInfo {
        &self.info
    }

    fn observe(&mut self) -> Result<Option<Observation>, ArenaError> {
        match self.phase {
            Phase::Deciding => Err(self.out_of_turn("observe")),
            Phase::Over => Ok(None),
            Phase::Ready if self.market.step() >= self.info.steps => {
                self.phase = Phase::Over;
                Ok(None)
            }
            Phase::Ready => {
                let observation = self.observation();
                self.liquidated = false;
                self.phase = Phase::Deciding;
                Ok(Some(observation))
            }
        }
    }

    fn act(&mut self, actor: Actor, orders: &Orders) -> Result<Receipt, ArenaError> {
        if self.phase != Phase::Deciding {
            return Err(self.out_of_turn("act"));
        }
        if actor != Actor::Principal {
            return Err(ArenaError::Unsupported(
                "the practice market has no guest: only the principal can place orders".into(),
            ));
        }
        let mut receipt = Receipt::default();
        for intent in &orders.intents {
            match *intent {
                Intent::Target { position, urgency } => {
                    self.target(position, urgency, &mut receipt);
                }
                Intent::Quote {
                    bid_bps,
                    ask_bps,
                    size,
                } => self.quote(bid_bps, ask_bps, size, &mut receipt),
                Intent::CancelAll => {
                    self.resting.clear();
                    receipt.sent += 1;
                }
            }
        }
        Ok(receipt)
    }

    fn release(&mut self) -> Result<(), ArenaError> {
        if self.phase != Phase::Deciding {
            return Err(self.out_of_turn("release"));
        }
        self.advance();
        self.phase = Phase::Ready;
        Ok(())
    }

    fn abandon(&mut self) -> Result<(), ArenaError> {
        if self.phase == Phase::Over {
            return Ok(());
        }
        // Nobody is left to manage resting orders, so they go; the position is held.
        self.resting.clear();
        while self.market.step() < self.info.steps {
            self.advance();
        }
        self.phase = Phase::Over;
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> Result<ArenaReport, ArenaError> {
        if self.market.step() < self.info.steps {
            return Err(self.out_of_turn("finish"));
        }
        self.close_step();
        let final_equity = self.equity();
        let steps_run = self.market.step();
        let Self { info, record, .. } = *self;
        let mut failures = Vec::new();
        if let Some(step) = record.first_cap_breach {
            failures.push(format!(
                "the position passed the cap of {} {INSTRUMENT}, first at step {step}",
                info.max_position
            ));
        }
        if let Some(step) = record.first_identity_break {
            failures.push(format!(
                "equity stopped matching starting equity plus profit less costs, first at step {step}"
            ));
        }
        if !info.has_margin && !record.forced_closes.is_empty() {
            failures.push("an account without margin was liquidated".into());
        }
        let digest = record.digest.finalize();
        Ok(ArenaReport {
            info,
            steps_run,
            final_equity,
            max_drawdown: record.max_drawdown,
            fills: record.fills,
            forced_closes: record.forced_closes,
            audit: Audit { failures },
            digest: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(scenario: &str, seed: u64, start: Option<StartPosition>) -> ArenaSpec {
        ArenaSpec {
            scenario: scenario.into(),
            seed,
            steps: None,
            start,
        }
    }

    fn assert_ledgers_agree(arena: &PracticeArena, when: &str) {
        let (gap, tolerance) = arena.account.identity_gap(arena.mark());
        assert!(
            gap <= tolerance,
            "{when}, step {}: equity is {gap} away from starting equity plus profit less costs",
            arena.market.step()
        );
    }

    /// A small generator for the test's own orders, separate from the market's.
    fn next(state: &mut u64) -> f64 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*state >> 11) as f64 / (1u64 << 53) as f64
    }

    fn random_orders(state: &mut u64) -> Orders {
        let mut intents = Vec::new();
        if next(state) < 0.6 {
            let urgency = [Urgency::Passive, Urgency::Normal, Urgency::Aggressive]
                [(next(state) * 3.0) as usize];
            intents.push(Intent::Target {
                position: next(state) * 2.4 - 1.2,
                urgency,
            });
        }
        if next(state) < 0.1 {
            intents.push(Intent::Quote {
                bid_bps: next(state) * 30.0,
                ask_bps: next(state) * 30.0,
                size: next(state),
            });
        }
        if next(state) < 0.03 {
            intents.push(Intent::CancelAll);
        }
        Orders { intents }
    }

    #[test]
    fn the_equity_identity_holds_at_every_step() {
        let mut liquidations = 0;
        for scenario in Scenario::ALL {
            for seed in 0..6 {
                let start = scenario.has_margin().then_some(StartPosition {
                    leverage: 12.0,
                    long: seed % 2 == 0,
                });
                let mut arena = PracticeArena::start(&spec(scenario.id(), seed, start)).unwrap();
                let mut state = seed;
                assert_ledgers_agree(&arena, "at the start");
                while let Some(observation) = arena.observe().unwrap() {
                    // What the engine sees must be the same ledger.
                    assert_eq!(observation.account.equity, arena.equity());
                    let pnl = observation.account.unrealized_pnl;
                    assert_eq!(pnl, arena.account.unrealized(arena.mark()));
                    arena
                        .act(Actor::Principal, &random_orders(&mut state))
                        .unwrap();
                    assert_ledgers_agree(&arena, "after orders");
                    arena.release().unwrap();
                    assert_ledgers_agree(&arena, "after the step moved");
                }
                let report = Box::new(arena).finish().unwrap();
                assert!(report.audit.passed(), "{:?}", report.audit);
                liquidations += report.forced_closes.len();
            }
        }
        assert!(
            liquidations > 0,
            "the margin runs should include liquidations"
        );
    }

    #[test]
    fn the_audit_reports_a_broken_ledger_and_a_breached_cap() {
        let mut arena = PracticeArena::start(&spec("range", 1, None)).unwrap();
        arena.observe().unwrap().unwrap();
        arena.account.skew_cash(1.0);
        let over = arena.info.max_position * 1.5;
        arena.account.trade(over, arena.mark(), 0.0);
        arena.abandon().unwrap();
        let failures = Box::new(arena).finish().unwrap().audit.failures;
        assert_eq!(failures.len(), 2, "{failures:?}");
        assert!(failures[0].contains("passed the cap") && failures[0].contains("step 0"));
        assert!(failures[1].contains("stopped matching") && failures[1].contains("step 0"));
    }

    #[test]
    fn a_liquidation_below_zero_is_written_off_to_zero() {
        let mut arena = PracticeArena::start(&spec("squeeze", 1, None)).unwrap();
        arena.observe().unwrap().unwrap();
        // Bought at twice the mark: the account is far below zero at the mark.
        let mark = arena.mark();
        arena.account.trade(100.0, 2.0 * mark, 0.0);
        let before = arena.equity();
        assert!(before < 0.0);
        arena.liquidate();
        assert_eq!(arena.account.position(), 0.0);
        assert_eq!(arena.equity(), 0.0);
        let close = &arena.record.forced_closes[0];
        assert_eq!(close.equity_before, before);
        assert_eq!(close.equity_after, 0.0);
        assert!(arena.liquidated);
        assert_ledgers_agree(&arena, "after the write-off");
    }

    #[test]
    fn a_fixed_session_has_a_fixed_digest() {
        // Pins the whole model: the generator, every scenario script and constant, the order
        // handling and the digest layout. If a change to any of them is deliberate, update the
        // value here and say so in the change, because earlier digests stop being reproducible.
        let mut arena = PracticeArena::start(&spec(
            "squeeze",
            2024,
            Some(StartPosition {
                leverage: 3.0,
                long: true,
            }),
        ))
        .unwrap();
        let mut state = 99;
        while arena.observe().unwrap().is_some() {
            arena
                .act(Actor::Principal, &random_orders(&mut state))
                .unwrap();
            arena.release().unwrap();
        }
        let report = Box::new(arena).finish().unwrap();
        assert_eq!(
            report.digest,
            "cb1121f82c50759d9784aa3246e0b5ee1d617964f47c1f91a127e0821e634483"
        );
    }
}
