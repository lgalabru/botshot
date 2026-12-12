//! A small deterministic market for tests, behind the `testing` feature.
//!
//! It stands in for a simulator so the engine and the server can be tested end to end without
//! one. It is not the practice market and models nothing faithfully: a seeded random walk, an
//! account that trades at the mark plus half the spread, quotes that fill when the mark crosses
//! them, and a keeper that closes an account whose equity falls under its maintenance margin.

use std::sync::{Arc, Mutex};

use botshot_proto::arena::{
    AccountView, Actor, Arena, ArenaError, ArenaFactory, ArenaInfo, ArenaReport, ArenaSpec, Audit,
    ForcedClose, ForcedCloseReason, Intent, MarginView, MarketKind, MarketView, Observation,
    Orders, Receipt, RestingOrder, ScenarioInfo, Side, Urgency,
};

use crate::util::SplitMix;

/// What every test arena received: `(seed, step, orders)` per `act` call.
pub type OrderLog = Arc<Mutex<Vec<(u64, u32, Orders)>>>;

/// The test market's factory.
pub struct TestMarket {
    kind: MarketKind,
    log: OrderLog,
}

impl TestMarket {
    pub fn new(kind: MarketKind) -> Self {
        Self {
            kind,
            log: OrderLog::default(),
        }
    }

    pub fn log(&self) -> OrderLog {
        self.log.clone()
    }
}

/// Scenario ids, with whether they trade on margin. `broken` fails at its fourth step.
const SCENARIOS: [(&str, bool, f64, f64); 5] = [
    // (id, margin, drift per step, volatility per step)
    ("calm", false, 0.0, 0.002),
    ("drift", false, 0.001, 0.003),
    ("crash", true, -0.02, 0.004),
    ("chop", true, 0.0, 0.004),
    ("broken", false, 0.0, 0.002),
];

impl ArenaFactory for TestMarket {
    fn kind(&self) -> MarketKind {
        self.kind
    }

    fn scenarios(&self) -> Vec<ScenarioInfo> {
        SCENARIOS
            .iter()
            .map(|(id, has_margin, _, _)| ScenarioInfo {
                id: (*id).into(),
                label: format!("Test {id}"),
                description: "a test scenario".into(),
                max_steps: Some(10_000),
                fixed_steps: false,
                has_margin: *has_margin,
            })
            .collect()
    }

    fn start(&self, spec: &ArenaSpec) -> Result<Box<dyn Arena>, ArenaError> {
        let (_, has_margin, drift, volatility) = SCENARIOS
            .iter()
            .find(|(id, ..)| *id == spec.scenario)
            .copied()
            .ok_or_else(|| ArenaError::Unsupported(format!("no scenario {:?}", spec.scenario)))?;
        let steps = spec.steps.unwrap_or(100);
        let mark = 100.0;
        let start_equity = 1000.0;
        let position = spec.start.map_or(0.0, |start| {
            let units = start.leverage * start_equity / mark;
            if start.long { units } else { -units }
        });
        Ok(Box::new(TestArena {
            info: ArenaInfo {
                market: self.kind,
                scenario: spec.scenario.clone(),
                instrument: "TEST-PERP".into(),
                steps,
                start_equity,
                max_position: 100.0,
                has_margin,
            },
            seed: spec.seed,
            rng: SplitMix::new(spec.seed),
            drift,
            volatility,
            broken: spec.scenario == "broken",
            step: 0,
            observed: false,
            abandoned: false,
            mark,
            cash: start_equity,
            entry_value: position * mark,
            position,
            resting: Vec::new(),
            liquidated_since: false,
            fills: 0,
            peak: start_equity,
            max_drawdown: 0.0,
            forced: Vec::new(),
            log: self.log.clone(),
        }))
    }
}

struct TestArena {
    info: ArenaInfo,
    seed: u64,
    rng: SplitMix,
    drift: f64,
    volatility: f64,
    broken: bool,
    step: u32,
    observed: bool,
    abandoned: bool,
    mark: f64,
    /// Account value excluding the open position's profit.
    cash: f64,
    /// Position × the average price it was opened at.
    entry_value: f64,
    position: f64,
    resting: Vec<RestingOrder>,
    liquidated_since: bool,
    fills: u32,
    peak: f64,
    max_drawdown: f64,
    forced: Vec<ForcedClose>,
    log: OrderLog,
}

const SPREAD: f64 = 0.0004;
const MAINTENANCE: f64 = 0.05;

impl TestArena {
    fn equity(&self) -> f64 {
        self.cash + self.position * self.mark - self.entry_value
    }

    fn trade(&mut self, size: f64, price: f64) {
        if size == 0.0 {
            return;
        }
        // Realise the profit on what is closed, then carry the rest at its average price.
        let new_position = self.position + size;
        if self.position != 0.0 && self.position.signum() != size.signum() {
            let closed = size.abs().min(self.position.abs());
            let average = self.entry_value / self.position;
            self.cash += closed * (price - average) * self.position.signum();
            self.entry_value -= average * closed * self.position.signum();
            let opened = size.abs() - closed;
            if opened > 0.0 {
                self.entry_value = price * new_position;
            }
        } else {
            self.entry_value += size * price;
        }
        self.position = new_position;
        if self.position.abs() < 1e-12 {
            self.position = 0.0;
            self.entry_value = 0.0;
        }
        self.fills += 1;
    }

    fn margin(&self) -> Option<MarginView> {
        self.info.has_margin.then(|| {
            let equity = self.equity();
            let maintenance = MAINTENANCE * self.position.abs() * self.mark;
            MarginView {
                equity,
                maintenance,
                liquidatable: self.position != 0.0 && equity < maintenance,
            }
        })
    }
}

impl Arena for TestArena {
    fn info(&self) -> &ArenaInfo {
        &self.info
    }

    fn observe(&mut self) -> Result<Option<Observation>, ArenaError> {
        if self.abandoned || self.step >= self.info.steps {
            return Ok(None);
        }
        if self.broken && self.step == 3 {
            return Err(ArenaError::Failed("the test scenario breaks here".into()));
        }
        self.observed = true;
        let liquidated = std::mem::take(&mut self.liquidated_since);
        Ok(Some(Observation {
            step: self.step,
            market: MarketView {
                mark: self.mark,
                index: self.mark,
                bid: self.mark * (1.0 - SPREAD / 2.0),
                ask: self.mark * (1.0 + SPREAD / 2.0),
                bid_size: 5.0,
                ask_size: 4.0,
            },
            account: AccountView {
                position: self.position,
                equity: self.equity(),
                unrealized_pnl: self.position * self.mark - self.entry_value,
                resting: self.resting.clone(),
                margin: self.margin(),
                liquidated,
            },
        }))
    }

    fn act(&mut self, actor: Actor, orders: &Orders) -> Result<Receipt, ArenaError> {
        if !self.observed || actor != Actor::Principal {
            return Err(ArenaError::OutOfTurn("act before observe".into()));
        }
        self.log
            .lock()
            .expect("the order log")
            .push((self.seed, self.step, orders.clone()));
        let mut receipt = Receipt::default();
        for intent in &orders.intents {
            match *intent {
                Intent::Target { position, urgency } => {
                    let wanted = position.clamp(-1.0, 1.0) * self.info.max_position;
                    let share = match urgency {
                        Urgency::Passive => 0.25,
                        Urgency::Normal => 0.5,
                        Urgency::Aggressive => 1.0,
                    };
                    let size = (wanted - self.position) * share;
                    if size.abs() > 1e-9 {
                        let price = self.mark * (1.0 + SPREAD / 2.0 * size.signum());
                        self.trade(size, price);
                        receipt.sent += 1;
                    }
                }
                Intent::Quote {
                    bid_bps,
                    ask_bps,
                    size,
                } => {
                    let units = size * self.info.max_position;
                    self.resting = vec![
                        RestingOrder {
                            side: Side::Bid,
                            price: self.mark * (1.0 - bid_bps / 10_000.0),
                            size: units,
                        },
                        RestingOrder {
                            side: Side::Ask,
                            price: self.mark * (1.0 + ask_bps / 10_000.0),
                            size: units,
                        },
                    ];
                    receipt.sent += 2;
                }
                Intent::CancelAll => self.resting.clear(),
            }
        }
        Ok(receipt)
    }

    fn release(&mut self) -> Result<(), ArenaError> {
        if !self.observed {
            return Err(ArenaError::OutOfTurn("release before observe".into()));
        }
        self.observed = false;
        let noise = (self.rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
        self.mark *= 1.0 + self.drift + self.volatility * noise;
        let mark = self.mark;
        let resting = std::mem::take(&mut self.resting);
        for order in resting {
            let crossed = match order.side {
                Side::Bid => mark <= order.price,
                Side::Ask => mark >= order.price,
            };
            if crossed && order.size > 0.0 {
                let size = match order.side {
                    Side::Bid => order.size,
                    Side::Ask => -order.size,
                };
                self.trade(size, order.price);
            } else {
                self.resting.push(order);
            }
        }
        if let Some(margin) = self.margin()
            && margin.liquidatable
        {
            let before = self.equity();
            let position = self.position;
            self.trade(-position, mark);
            self.resting.clear();
            self.liquidated_since = true;
            self.forced.push(ForcedClose {
                step: self.step,
                reason: ForcedCloseReason::Liquidation,
                equity_before: before,
                equity_after: self.equity(),
            });
        }
        let equity = self.equity();
        self.peak = self.peak.max(equity);
        self.max_drawdown = self.max_drawdown.max(self.peak - equity);
        self.step += 1;
        Ok(())
    }

    fn abandon(&mut self) -> Result<(), ArenaError> {
        self.abandoned = true;
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<ArenaReport, ArenaError> {
        let final_equity = self.equity();
        Ok(ArenaReport {
            info: self.info.clone(),
            steps_run: self.step,
            final_equity,
            max_drawdown: self.max_drawdown,
            fills: self.fills,
            forced_closes: self.forced,
            audit: Audit::default(),
            digest: format!("{:016x}", self.seed),
        })
    }
}
