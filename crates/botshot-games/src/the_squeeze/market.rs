//! The Squeeze's market: one perpetual on the exchange, the three structures a model can learn
//! to read, the game's `flow` account, the observation a seat's model is given and the rule that
//! turns its action into one working order.
//!
//! The stage, the `the_squeeze_market` example (the training dump and the sweep) and the tests
//! all run this one market, so the models are trained and judged on exactly what a match plays.

use std::collections::{BTreeMap, VecDeque};

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, FairRegime, Fees, MakerConfig, MarketConfig,
    MarketId, MarketKind, Order, OrderId, OrderReport, Side, StepReport,
};
use botshot_kit::Rng;
use serde_json::{Value, json};

/// Length of the observation a model is given (`docs/games/the-squeeze.md`, section 5).
pub const OBS_LEN: usize = 24;
/// One-step returns the observation carries.
pub const LAGS: usize = 16;
/// Exchange steps before ring 1, with no seat trading, to fill the return history.
pub const WARMUP_STEPS: u64 = 20;
/// Steps the market runs unseen when it opens. On a market fresh from its first step, every
/// seat of a whole match scored about a third less in ring 1 than it did once the market had
/// run a few hundred steps, so ring 1 read as the poorest ring instead of the richest.
pub const SETTLE_STEPS: u64 = 240;
/// Cash per credit in the exchange's units.
pub const UNITS: i128 = 100_000_000;

const NAME: &str = "SQZ";
const FAIR: f64 = 100.0;
const TICK: f64 = 0.01;
/// Base volatility of fair value per step.
const VOLATILITY: f64 = 0.0012;
const HALF_SPREAD: f64 = 0.0008;
/// The mark's weight on the newest reference price per step.
const MARK_WEIGHT: f64 = 1.0;
/// How far the house's reference leans from fair value toward the mid.
const MID_WEIGHT: f64 = 0.0;
/// The house ladder's depth, as a multiple of the exchange's default. A match puts up to
/// sixteen seats on one book: at four times, eight seats took each other's liquidity and every
/// ladder that turns over quickly lost money in a whole match while profiting alone.
const DEPTH: f64 = 8.0;
/// Credits the `flow` account starts with: enough that it never runs short.
const FLOW_CASH: f64 = 1e7;

// The three structures. Fractions are of fair value; each is scaled by the signal strength.
/// Drift: a new regime every so many steps, at one of these multiples of `DRIFT_UNIT`.
const DRIFT_GAP: (u64, u64) = (60, 180);
const DRIFT_LEVELS: [f64; 5] = [-4.0, -2.0, 0.0, 2.0, 4.0];
const DRIFT_UNIT: f64 = 2e-4;
/// The levels the regime that opens ring 1 is drawn from.
const OPEN_LEVELS: [f64; 4] = [-4.0, -2.0, 2.0, 4.0];
/// Echo: a jump every so many steps; most echo, some are small decoys that never do.
const ECHO_GAP: (u64, u64) = (40, 100);
const ECHO_SIZE: (f64, f64) = (0.016, 0.026);
const ECHO_P: f64 = 0.6;
const ECHO_DECOY_P: f64 = 0.3;
const ECHO_DECOY_SIZE: (f64, f64) = (0.003, 0.006);
/// The spread widens this much for the three steps after a jump that will echo.
const ECHO_WIDEN: f64 = 3.0;
/// Whisper: `flow` rests orders for `WHISPER_REST` steps, then fair jumps at `WHISPER_JUMP`.
const WHISPER_GAP: (u64, u64) = (80, 200);
const WHISPER_SIZE: (f64, f64) = (0.020, 0.032);
const WHISPER_REST: u64 = 6;
const WHISPER_JUMP: u64 = 8;
const WHISPER_DECOY_P: f64 = 0.5;
const WHISPER_LIFT: u64 = 3;
/// `flow`'s resting size against the far side's top, so the touch's imbalance passes 0.5.
const WHISPER_WEIGHT: f64 = 4.0;

/// One structure, as the schedule holds it. Steps are exchange steps, from 1.
#[derive(Debug, Clone, PartialEq)]
pub enum Episode {
    Drift {
        step: u64,
        /// Drift per step.
        drift: f64,
    },
    Echo {
        step: u64,
        fraction: f64,
        echo: bool,
        decoy: bool,
    },
    Whisper {
        step: u64,
        /// +1 someone buying, −1 selling.
        sign: i8,
        /// The jump at `step + 8`; for a decoy, the size it would have had.
        fraction: f64,
        decoy: bool,
    },
}

impl Episode {
    pub fn step(&self) -> u64 {
        match self {
            Self::Drift { step, .. } | Self::Echo { step, .. } | Self::Whisper { step, .. } => {
                *step
            }
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Drift { .. } => "drift",
            Self::Echo { .. } => "echo",
            Self::Whisper { .. } => "whisper",
        }
    }

    /// The step at which the episode shows itself on the tape: a drift when it turns, an echo
    /// at its jump, a whisper at its jump or when its decoy has finished buying.
    pub fn shows_at(&self) -> u64 {
        match self {
            Self::Drift { step, .. } | Self::Echo { step, .. } => *step,
            Self::Whisper { step, decoy, .. } => {
                if *decoy {
                    step + WHISPER_LIFT - 1
                } else {
                    step + WHISPER_JUMP
                }
            }
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Drift { step, drift } => json!({"step": step, "kind": "drift", "drift": drift}),
            Self::Echo {
                step,
                fraction,
                echo,
                decoy,
            } => json!({"step": step, "kind": "echo", "fraction": fraction, "echo": echo,
                        "decoy": decoy}),
            Self::Whisper {
                step,
                sign,
                fraction,
                decoy,
            } => json!({"step": step, "kind": "whisper", "sign": sign, "fraction": fraction,
                        "decoy": decoy}),
        }
    }

    /// The `market` event's data and sentence, when the episode shows.
    pub fn announce(&self) -> (Value, String) {
        match self {
            Self::Drift { drift, .. } => {
                let bp = drift * 10_000.0;
                let text = if bp.abs() < 0.05 {
                    "Drift: the market goes flat.".to_string()
                } else {
                    format!(
                        "Drift: the market leans {} {:.1} bp a step.",
                        if bp > 0.0 { "up" } else { "down" },
                        bp.abs()
                    )
                };
                (
                    json!({"kind": "drift", "sign": sign_of(*drift), "size_pct": round2(bp / 100.0),
                           "decoy": false}),
                    text,
                )
            }
            Self::Echo {
                fraction,
                echo,
                decoy,
                ..
            } => {
                let pct = round2(fraction * 100.0);
                let text = if *decoy {
                    format!("A small jump: {}.", signed_pct(pct))
                } else if *echo {
                    format!("Echo: a {} jump, and the spread widens.", signed_pct(pct))
                } else {
                    format!("A jump of {}, and it holds.", signed_pct(pct))
                };
                (
                    json!({"kind": "echo", "sign": sign_of(*fraction), "size_pct": pct,
                           "decoy": decoy}),
                    text,
                )
            }
            Self::Whisper {
                sign,
                fraction,
                decoy,
                ..
            } => {
                let who = if *sign > 0 { "buying" } else { "selling" };
                let (pct, text) = if *decoy {
                    (
                        0.0,
                        format!("Whisper decoy: someone was {who} loudly, and nothing followed."),
                    )
                } else {
                    let pct = round2(f64::from(*sign) * fraction * 100.0);
                    (
                        pct,
                        format!("Whisper: someone was {who} quietly. {}.", signed_pct(pct)),
                    )
                };
                (
                    json!({"kind": "whisper", "sign": sign, "size_pct": pct, "decoy": decoy}),
                    text,
                )
            }
        }
    }
}

fn sign_of(x: f64) -> i8 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn signed_pct(pct: f64) -> String {
    if pct >= 0.0 {
        format!("+{pct:.1} %")
    } else {
        format!("−{:.1} %", pct.abs())
    }
}

/// Draws every structure for the settling steps and `steps` more from `seed`. Each structure has its own
/// stream, so a change to one never moves the others.
pub fn draw(seed: u64, steps: u64, signal: f64) -> Vec<Episode> {
    let steps = SETTLE_STEPS + steps;
    let mut out = Vec::new();
    let gap = |rng: &mut Rng, (lo, hi): (u64, u64)| lo + rng.below(hi - lo + 1);

    // A fresh regime starts with ring 1, never a flat one: one market in five used to open in a
    // flat regime, where every model sat still paying idle fees.
    let open = SETTLE_STEPS + WARMUP_STEPS + 1;
    let mut drift = Rng::new(seed, "drift");
    let mut step = 1;
    while step <= steps {
        let levels: &[f64] = if step == open {
            &OPEN_LEVELS
        } else {
            &DRIFT_LEVELS
        };
        let level = *drift.pick(levels).expect("levels");
        out.push(Episode::Drift {
            step,
            drift: level * DRIFT_UNIT * signal,
        });
        let next = step + gap(&mut drift, DRIFT_GAP);
        step = if step < open && next > open {
            open
        } else {
            next
        };
    }

    let mut echo = Rng::new(seed, "echo");
    let mut step = gap(&mut echo, ECHO_GAP);
    while step <= steps {
        let sign = if echo.chance(0.5) { 1.0 } else { -1.0 };
        let decoy = echo.chance(ECHO_DECOY_P);
        let (lo, hi) = if decoy { ECHO_DECOY_SIZE } else { ECHO_SIZE };
        let fraction = sign * echo.range(lo, hi) * signal;
        let echoes = !decoy && echo.chance(ECHO_P);
        out.push(Episode::Echo {
            step,
            fraction,
            echo: echoes,
            decoy,
        });
        step += gap(&mut echo, ECHO_GAP);
    }

    let mut whisper = Rng::new(seed, "whisper");
    let mut step = gap(&mut whisper, WHISPER_GAP);
    while step + WHISPER_JUMP <= steps {
        let sign = if whisper.chance(0.5) { 1 } else { -1 };
        let fraction = whisper.range(WHISPER_SIZE.0, WHISPER_SIZE.1) * signal;
        let decoy = whisper.chance(WHISPER_DECOY_P);
        out.push(Episode::Whisper {
            step,
            sign,
            fraction,
            decoy,
        });
        step += gap(&mut whisper, WHISPER_GAP);
    }
    out.sort_by_key(|episode| (episode.step(), episode.kind()));
    out
}

/// What `flow` does before a step.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FlowMove {
    /// Rest post-only orders inside the touch on this side.
    Rest(i8),
    /// Take the far side's top two levels.
    Lift(i8),
}

/// The market's numbers that come from the match settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarketRules {
    pub taker_fee_bps: i64,
}

/// The touch: best prices and the size resting at each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub bid_size: f64,
    pub ask_size: f64,
}

/// The market of one match.
pub struct SqMarket {
    pub ex: Exchange,
    pub market: MarketId,
    pub flow: AccountId,
    /// Where idle fees go.
    pub idle: AccountId,
    pub episodes: Vec<Episode>,
    plan: BTreeMap<u64, FlowMove>,
    returns: VecDeque<f32>,
    last_mark: f64,
    spread: f64,
    imbalance: f64,
}

impl SqMarket {
    pub fn new(exchange_seed: u64, rules: MarketRules, episodes: Vec<Episode>) -> Self {
        let mut ex = Exchange::new(exchange_seed);
        let mut cfg = MarketConfig::perpetual(NAME, FAIR);
        // No margin and no keeper: the game cuts, not the exchange.
        cfg.kind = MarketKind::Perpetual {
            initial_margin: 0.0,
            maintenance_margin: 0.0,
            liquidation_penalty: 0.0,
        };
        cfg.tick_size = TICK;
        cfg.lot_size = 1.0;
        cfg.regime = FairRegime {
            volatility: VOLATILITY,
            ..FairRegime::still()
        };
        cfg.fees = Fees {
            maker: 0.0,
            taker: rules.taker_fee_bps as f64 / 10_000.0,
        };
        cfg.makers = makers(1.0);
        cfg.mark_weight = MARK_WEIGHT;
        let market = ex
            .add_market(cfg)
            .expect("the market configuration is valid");
        let flow = ex
            .open_account(AccountConfig::new(FLOW_CASH))
            .expect("flow's account opens");
        let idle = ex
            .open_account(AccountConfig::new(0.0))
            .expect("the idle account opens");
        let mut plan = BTreeMap::new();
        for episode in &episodes {
            schedule(&mut ex, market, &mut plan, episode);
        }
        let last_mark = ex.mark(market).unwrap_or(FAIR);
        let mut out = Self {
            ex,
            market,
            flow,
            idle,
            episodes,
            plan,
            returns: VecDeque::from(vec![0.0; LAGS]),
            last_mark,
            spread: 0.0,
            imbalance: 0.0,
        };
        out.read_book();
        for _ in 0..SETTLE_STEPS {
            out.place_flow();
            out.step();
        }
        out
    }

    /// Opens a seat's account with its starting credits and position cap.
    pub fn open_seat(&mut self, start_equity: i64, max_position: i64) -> AccountId {
        let account = self
            .ex
            .open_account(AccountConfig::new(start_equity as f64))
            .expect("a seat's account opens");
        self.ex
            .set_position_cap(account, self.market, Some(max_position as f64))
            .expect("the cap is a whole number of lots");
        account
    }

    pub fn step_count(&self) -> u64 {
        self.ex.current_step()
    }

    pub fn mark(&self) -> f64 {
        self.ex.mark(self.market).unwrap_or(FAIR)
    }

    pub fn fair(&self) -> f64 {
        self.ex.fair_value(self.market).unwrap_or(FAIR)
    }

    pub fn touch(&self) -> Touch {
        let book = self.ex.book(self.market, 1);
        let (bid, bid_size) = book
            .as_ref()
            .and_then(|b| b.bids.first())
            .map_or((None, 0.0), |l| (Some(l.price), l.size));
        let (ask, ask_size) = book
            .as_ref()
            .and_then(|b| b.asks.first())
            .map_or((None, 0.0), |l| (Some(l.price), l.size));
        Touch {
            bid,
            ask,
            bid_size,
            ask_size,
        }
    }

    /// Places `flow`'s orders for the step about to run.
    pub fn place_flow(&mut self) {
        let _ = self.ex.cancel_market(self.flow, self.market);
        let next = self.ex.current_step() + 1;
        let Some(&flow_move) = self.plan.get(&next) else {
            return;
        };
        let touch = self.touch();
        let (Some(bid), Some(ask)) = (touch.bid, touch.ask) else {
            return;
        };
        match flow_move {
            FlowMove::Rest(sign) => {
                // One tick inside the touch, so the order is the touch whatever the house
                // requotes to, unless fair moves more than the half-spread in one step.
                let (side, price, far) = if sign > 0 {
                    (Side::Buy, on_tick(bid + TICK), touch.ask_size)
                } else {
                    (Side::Sell, on_tick(ask - TICK), touch.bid_size)
                };
                if price <= bid || price >= ask {
                    return;
                }
                let size = (far * WHISPER_WEIGHT).round().max(1.0);
                let _ = self
                    .ex
                    .submit(self.flow, Order::post_only(self.market, side, price, size));
            }
            FlowMove::Lift(sign) => {
                let Some(book) = self.ex.book(self.market, 2) else {
                    return;
                };
                let levels = if sign > 0 { &book.asks } else { &book.bids };
                let Some(last) = levels.last() else {
                    return;
                };
                let size: f64 = levels.iter().map(|l| l.size).sum();
                let side = if sign > 0 { Side::Buy } else { Side::Sell };
                let _ = self
                    .ex
                    .submit(self.flow, Order::ioc(self.market, side, last.price, size));
            }
        }
    }

    /// Moves the exchange one step and reads the returns, the spread and the imbalance.
    pub fn step(&mut self) -> StepReport {
        let report = self.ex.step();
        let mark = self.mark();
        let r = if self.last_mark > 0.0 && mark > 0.0 {
            ((mark / self.last_mark).ln() * 100.0) as f32
        } else {
            0.0
        };
        self.last_mark = mark;
        self.returns.pop_back();
        self.returns.push_front(r);
        self.read_book();
        report
    }

    fn read_book(&mut self) {
        let touch = self.touch();
        let mark = self.mark();
        if let (Some(bid), Some(ask)) = (touch.bid, touch.ask) {
            self.spread = (ask - bid) / mark * 100.0;
        }
        let total = touch.bid_size + touch.ask_size;
        self.imbalance = if total > 0.0 {
            (touch.bid_size - touch.ask_size) / total
        } else {
            0.0
        };
    }

    /// Returns, newest first, in percent.
    pub fn returns(&self) -> impl Iterator<Item = f32> + '_ {
        self.returns.iter().copied()
    }

    /// Indexes 1 to 18 of the observation: the returns, the spread and the imbalance.
    pub fn market_part(&self, obs: &mut [f32; OBS_LEN]) {
        for (i, r) in self.returns.iter().enumerate() {
            obs[1 + i] = *r;
        }
        obs[17] = self.spread as f32;
        obs[18] = self.imbalance as f32;
    }

    /// The whole observation for one seat (`docs/games/the-squeeze.md`, section 5).
    pub fn observe(&self, account: AccountId, seat: &SeatView) -> [f32; OBS_LEN] {
        let mut obs = [0.0f32; OBS_LEN];
        obs[0] = seat.time_left as f32;
        self.market_part(&mut obs);
        let position = self.position(account);
        let mark = self.mark();
        let equity = self.equity_units(account) as f64 / UNITS as f64;
        let e0 = (seat.e0 as f64 / UNITS as f64).max(1.0);
        obs[19] = (position as f64 / seat.max_position as f64) as f32;
        obs[20] = (equity / e0) as f32;
        obs[21] = if equity <= 0.0 {
            2.0
        } else {
            (0.10 * (position as f64 * mark).abs() / equity).clamp(0.0, 2.0) as f32
        };
        let unrealized = self
            .ex
            .account(account)
            .and_then(|view| view.positions.first().map(|p| p.unrealized_pnl))
            .unwrap_or(0.0);
        obs[22] = (unrealized / e0) as f32;
        obs[23] = if seat.idle_charged { 1.0 } else { 0.0 };
        obs
    }

    pub fn position(&self, account: AccountId) -> i64 {
        self.ex.position_lots(account, self.market).unwrap_or(0)
    }

    pub fn equity_units(&self, account: AccountId) -> i128 {
        self.ex.equity_units(account).unwrap_or(0)
    }

    /// Replaces a seat's working order with the one its action asks for (section 5). Returns
    /// what was sent, if anything.
    pub fn work(
        &mut self,
        account: AccountId,
        working: &mut Option<OrderId>,
        target: f64,
        urgency: f64,
        max_position: i64,
    ) -> Option<(OrderReport, Side, f64, i64)> {
        if let Some(id) = working.take() {
            let _ = self.ex.cancel(account, id);
        }
        let touch = self.touch();
        let (side, price, size) = order_for(
            target,
            urgency,
            self.position(account),
            touch.bid,
            touch.ask,
            self.mark(),
            max_position,
        )?;
        let report = self
            .ex
            .submit(account, Order::limit(self.market, side, price, size as f64))
            .ok()?;
        if report.resting > 0.0 {
            *working = Some(report.order_id);
        }
        Some((report, side, price, size))
    }

    /// Sends an immediate-or-cancel order at the touch toward flat: how a cut seat's position
    /// is closed.
    pub fn close_at_touch(&mut self, account: AccountId) -> Option<OrderReport> {
        let _ = self.ex.cancel_market(account, self.market);
        let position = self.position(account);
        if position == 0 {
            return None;
        }
        let touch = self.touch();
        let (side, price) = if position > 0 {
            (Side::Sell, touch.bid?)
        } else {
            (Side::Buy, touch.ask?)
        };
        self.ex
            .submit(
                account,
                Order::ioc(self.market, side, price, position.unsigned_abs() as f64),
            )
            .ok()
    }

    /// Charges a seat `units` of idle fee, to the idle account. A charge, not a transfer: the
    /// fee is owed whatever the seat holds.
    pub fn charge_idle(&mut self, account: AccountId, units: i128) {
        if units > 0 {
            self.ex
                .charge(account, self.idle, units as f64 / UNITS as f64)
                .expect("both accounts exist and the amount is positive");
        }
    }

    /// Exchange cash, the bank's included, summed: zero while cash is conserved.
    pub fn cash_sum(&self) -> i128 {
        self.ex
            .account_ids()
            .into_iter()
            .map(|id| self.ex.cash_units(id).unwrap_or(0))
            .sum()
    }

    /// Positions summed over every account: zero while positions are conserved.
    pub fn positions_net(&self) -> i64 {
        self.ex
            .account_ids()
            .into_iter()
            .map(|id| self.position(id))
            .sum()
    }

    /// The episodes that show on the tape at `step`.
    pub fn showing_at(&self, step: u64) -> impl Iterator<Item = &Episode> {
        self.episodes.iter().filter(move |e| e.shows_at() == step)
    }

    /// The schedule as the commitment and the admin document hold it.
    pub fn schedule_json(&self) -> Value {
        Value::Array(self.episodes.iter().map(Episode::to_json).collect())
    }
}

/// What a seat's observation needs that the market does not hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeatView {
    pub time_left: f64,
    /// Equity at the start of the ring, in units.
    pub e0: i128,
    pub max_position: i64,
    pub idle_charged: bool,
}

fn makers(widen: f64) -> MakerConfig {
    let default = MakerConfig::default();
    MakerConfig {
        half_spread: HALF_SPREAD * widen,
        mid_weight: MID_WEIGHT,
        depth: default.depth.iter().map(|d| d * DEPTH).collect(),
        ..default
    }
}

fn on_tick(price: f64) -> f64 {
    price_of((price / TICK).round())
}

/// A whole number of ticks as a price. Dividing by the exact inverse rounds correctly, so 10037
/// ticks read back as exactly 100.37.
fn price_of(ticks: f64) -> f64 {
    ticks / (1.0 / TICK).round()
}

/// Schedules one episode's exchange events and `flow`'s moves.
fn schedule(
    ex: &mut Exchange,
    market: MarketId,
    plan: &mut BTreeMap<u64, FlowMove>,
    episode: &Episode,
) {
    let mut at = |step: u64, event: Event| {
        ex.schedule(market, step, event)
            .expect("episodes are scheduled ahead, with valid values");
    };
    match *episode {
        Episode::Drift { step, drift } => at(
            step,
            Event::Regime {
                regime: FairRegime {
                    drift,
                    volatility: VOLATILITY,
                    ..FairRegime::still()
                },
            },
        ),
        Episode::Echo {
            step,
            fraction,
            echo,
            ..
        } => {
            at(step, Event::Jump { fraction });
            if echo {
                at(
                    step + 1,
                    Event::Makers {
                        makers: makers(ECHO_WIDEN),
                    },
                );
                at(
                    step + 4,
                    Event::Makers {
                        makers: makers(1.0),
                    },
                );
                at(
                    step + 4,
                    Event::Jump {
                        fraction: -0.5 * fraction,
                    },
                );
                at(
                    step + 8,
                    Event::Jump {
                        fraction: 0.25 * fraction,
                    },
                );
            }
        }
        Episode::Whisper {
            step,
            sign,
            fraction,
            decoy,
        } => {
            if decoy {
                for k in 0..WHISPER_LIFT {
                    plan.insert(step + k, FlowMove::Lift(sign));
                }
            } else {
                for k in 0..WHISPER_REST {
                    plan.insert(step + k, FlowMove::Rest(sign));
                }
                at(
                    step + WHISPER_JUMP,
                    Event::Jump {
                        fraction: f64::from(sign) * fraction,
                    },
                );
            }
        }
    }
}

/// The action-to-order rule (section 5): one good-till-cancelled limit toward the target, or
/// nothing when the gap is under one lot. `(side, price, lots)`.
pub fn order_for(
    target: f64,
    urgency: f64,
    position: i64,
    bid: Option<f64>,
    ask: Option<f64>,
    mark: f64,
    max_position: i64,
) -> Option<(Side, f64, i64)> {
    let target = if target.is_finite() {
        target.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let urgency = if urgency.is_finite() {
        urgency.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let desired = (target * max_position as f64).round() as i64;
    let gap = desired - position;
    if gap == 0 {
        return None;
    }
    let bid = bid.unwrap_or(mark);
    let ask = ask.unwrap_or(mark);
    let ticks = |x: f64| x / TICK;
    if gap > 0 {
        let price = bid + urgency * (ask * 1.003 - bid);
        let t = (ticks(price) + 1e-6).floor().max(1.0);
        Some((Side::Buy, price_of(t), gap))
    } else {
        let price = ask - urgency * (ask - bid * 0.997);
        let t = (ticks(price) - 1e-6).ceil().max(1.0);
        Some((Side::Sell, price_of(t), -gap))
    }
}
