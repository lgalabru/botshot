//! One market of a Stop Hunt match: an exchange with one perpetual, the Trader it belongs to,
//! the opposing Hunter, the `opener` that fills the opening position and the `bleed` account
//! the bleed is paid to. Also the round's path of fair value, the two observations and the two
//! action-to-order rules (`docs/games/stop-hunt.md`, sections 2 and 5).
//!
//! The stage, the `stop_hunt_full_market` example (the training dump and the sweep) and the
//! tests all play this one market, so the house models are trained and judged on exactly what
//! a match plays.

use std::collections::VecDeque;

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, FairRegime, Fees, Liquidation, MakerConfig,
    MarketConfig, MarketId, MarketKind, NoiseConfig, Order, OrderId, Side, Trade,
};
use botshot_kit::Rng;
use serde_json::{Value, json};

/// Length of the Trader's observation, `trader/1`.
pub const TRADER_OBS: usize = 24;
/// Length of the Hunter's observation, `hunter/1`.
pub const HUNTER_OBS: usize = 32;
/// One-step returns an observation carries.
pub const LAGS: usize = 16;
/// Cash per credit in the exchange's units.
pub const UNITS: i128 = 100_000_000;
/// Cash per tick per lot: a tick is 0.01 and a lot one unit.
const UNITS_PER_TICK_LOT: i128 = 1_000_000;

pub const NAME: &str = "HUNT";
pub const FAIR: f64 = 100.0;
pub const TICK: f64 = 0.01;
const INITIAL_MARGIN: f64 = 0.10;
const LIQUIDATION_PENALTY: f64 = 0.01;
const MARK_WEIGHT: f64 = 0.3;
const MID_WEIGHT: f64 = 0.6;
const LEVELS: usize = 10;
const HALF_SPREAD: f64 = 0.001;
const LEVEL_SPACING: f64 = 0.002;
const NOISE_ORDERS: f64 = 2.0;
const NOISE_NOTIONAL: f64 = 300.0;
/// What the Hunter's account opens with: a bankroll its loss cap keeps it far from.
pub const HUNTER_CASH: i64 = 100_000;
const OPENER_CASH: f64 = 1e7;
/// How far from the mid the depth a Hunter sees is counted, as a share of the mid.
const DEPTH_BAND: f64 = 0.01;
/// Returns the Hunter's `vol_20` is measured over.
const VOL_RETURNS: usize = 20;
/// Calls in a row that give no action before a Hunter is spent.
pub const FAULT_LIMIT: u32 = 50;

// The path. Fractions are of fair value; drift, shakes and volatility scale with the path
// strength `s`.
const VOLATILITY: f64 = 0.0008;
const REGIME_GAP: (u64, u64) = (80, 200);
const DRIFT_LEVELS: [f64; 5] = [-6.0, -3.0, 0.0, 3.0, 6.0];
const DRIFT_UNIT: f64 = 1e-4;
const SHAKE_GAP: (u64, u64) = (100, 220);
const SHAKE_SIZE: (f64, f64) = (0.008, 0.020);
const THIN_GAP: (u64, u64) = (150, 300);
pub const THIN_STEPS: u64 = 20;
const THIN_DEPTH: f64 = 0.4;
const THIN_REFILL: f64 = 0.5;

/// What a Hunter sees of the Trader it hunts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HunterView {
    None,
    Side,
    Position,
    Margin,
}

impl HunterView {
    pub fn parse(text: &str) -> Self {
        match text {
            "none" => Self::None,
            "position" => Self::Position,
            "margin" => Self::Margin,
            _ => Self::Side,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Side => "side",
            Self::Position => "position",
            Self::Margin => "margin",
        }
    }
}

/// The market's numbers that come from the match settings.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldRules {
    pub bout_steps: u64,
    pub start_equity: i64,
    pub start_leverage: f64,
    pub maintenance_margin: f64,
    pub bleed_bps: f64,
    pub depth: f64,
    pub refill_rate: f64,
    pub path_strength: f64,
    pub hunter_notional: i64,
    pub hunter_loss: i64,
    pub hunter_max_position: i64,
    pub hunter_max_order: i64,
    pub hunter_reach_bps: i64,
    pub hunter_view: HunterView,
    pub taker_fee_bps: i64,
}

impl WorldRules {
    /// The opening position in units: `round(start_leverage × start_equity / 100)`.
    pub fn start_position(&self) -> i64 {
        (self.start_leverage * self.start_equity as f64 / FAIR).round() as i64
    }

    /// The largest position a Trader may hold: ten times its equity at 100.
    pub fn max_position(&self) -> i64 {
        10 * self.start_equity / FAIR as i64
    }

    /// The opening margin ratio, `maintenance_margin × start_position × 100 / E0`.
    pub fn margin_ratio0(&self) -> f64 {
        self.maintenance_margin * self.start_position() as f64 * FAIR / self.start_equity as f64
    }

    pub fn makers(&self, depth_share: f64, refill_share: f64) -> MakerConfig {
        MakerConfig {
            enabled: true,
            half_spread: HALF_SPREAD,
            level_spacing: LEVEL_SPACING,
            depth: (0..LEVELS)
                .map(|i| self.depth * depth_share * (1.0 + 0.5 * i as f64))
                .collect(),
            refill_rate: self.refill_rate * refill_share,
            mid_weight: MID_WEIGHT,
        }
    }

    /// The notional the house rests within 1 % of the mid on one side at full depth.
    pub fn full_band_depth(&self) -> f64 {
        (0..LEVELS)
            .filter(|&i| HALF_SPREAD + LEVEL_SPACING * i as f64 <= DEPTH_BAND + 1e-12)
            .map(|i| self.depth * (1.0 + 0.5 * i as f64))
            .sum()
    }

    fn volatility(&self) -> f64 {
        VOLATILITY * self.path_strength
    }
}

/// One scheduled change of the path. Steps are exchange steps, from 1.
#[derive(Debug, Clone, PartialEq)]
pub enum PathEvent {
    /// A new drift per step from this step on.
    Regime { step: u64, drift: f64 },
    /// Fair value jumps by `fraction`.
    Shake { step: u64, fraction: f64 },
    /// The house cuts its depth to 40 % and its refill to half for `THIN_STEPS` steps.
    Thin { step: u64 },
}

impl PathEvent {
    pub fn step(&self) -> u64 {
        match self {
            Self::Regime { step, .. } | Self::Shake { step, .. } | Self::Thin { step } => *step,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Regime { .. } => "regime",
            Self::Shake { .. } => "shake",
            Self::Thin { .. } => "thin",
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Regime { step, drift } => json!({"step": step, "kind": "regime",
                                                    "detail": {"drift": drift}}),
            Self::Shake { step, fraction } => json!({"step": step, "kind": "shake",
                                                      "detail": {"fraction": fraction}}),
            Self::Thin { step } => json!({"step": step, "kind": "thin",
                                           "detail": {"steps": THIN_STEPS, "depth": THIN_DEPTH,
                                                      "refill": THIN_REFILL}}),
        }
    }

    /// The `path` event's data and sentence, when the change happens.
    pub fn announce(&self) -> (Value, String) {
        match self {
            Self::Regime { drift, .. } => {
                let bp = drift * 10_000.0;
                let text = if bp.abs() < 0.05 {
                    "The drift goes flat.".to_string()
                } else {
                    format!(
                        "The market leans {} {:.1} bp a step.",
                        if bp > 0.0 { "up" } else { "down" },
                        bp.abs()
                    )
                };
                (
                    json!({"kind": "regime", "sign": sign_of(*drift), "size_pct": round2(bp / 100.0),
                           "steps": null}),
                    text,
                )
            }
            Self::Shake { fraction, .. } => {
                let pct = round2(fraction * 100.0);
                let text = format!(
                    "A shake: fair value {} {:.1} %.",
                    if pct >= 0.0 { "jumps" } else { "drops" },
                    pct.abs()
                );
                (
                    json!({"kind": "shake", "sign": sign_of(*fraction), "size_pct": pct,
                           "steps": null}),
                    text,
                )
            }
            Self::Thin { .. } => (
                json!({"kind": "thin", "sign": 0, "size_pct": round2((THIN_DEPTH - 1.0) * 100.0),
                       "steps": THIN_STEPS}),
                "The book thins in every market.".to_string(),
            ),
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

pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Draws the round's path for `steps` steps from `seed`. Each kind has its own stream, so a
/// change to one never moves the others.
pub fn draw_path(seed: u64, steps: u64, strength: f64) -> Vec<PathEvent> {
    let mut out = Vec::new();
    let gap = |rng: &mut Rng, (lo, hi): (u64, u64)| lo + rng.below(hi - lo + 1);

    let mut regime = Rng::new(seed, "regime");
    let mut step = gap(&mut regime, REGIME_GAP);
    while step <= steps {
        let level = *regime.pick(&DRIFT_LEVELS).expect("levels");
        out.push(PathEvent::Regime {
            step,
            drift: level * DRIFT_UNIT * strength,
        });
        step += gap(&mut regime, REGIME_GAP);
    }

    let mut shake = Rng::new(seed, "shake");
    let mut step = gap(&mut shake, SHAKE_GAP);
    while step <= steps {
        let sign = if shake.chance(0.5) { 1.0 } else { -1.0 };
        out.push(PathEvent::Shake {
            step,
            fraction: sign * shake.range(SHAKE_SIZE.0, SHAKE_SIZE.1) * strength,
        });
        step += gap(&mut shake, SHAKE_GAP);
    }

    let mut thin = Rng::new(seed, "thin");
    let mut step = gap(&mut thin, THIN_GAP);
    while step <= steps {
        out.push(PathEvent::Thin { step });
        step += gap(&mut thin, THIN_GAP);
    }
    out.sort_by_key(|event| (event.step(), event.kind()));
    out
}

/// The steps a thin window covers, for the document.
pub fn thin_at(path: &[PathEvent], step: u64) -> bool {
    path.iter()
        .any(|e| matches!(e, PathEvent::Thin { step: at } if *at <= step && step < at + THIN_STEPS))
}

/// The touch: best prices and the size resting at each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub bid_size: f64,
    pub ask_size: f64,
}

/// Why a Hunter stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spent {
    Notional,
    Loss,
    Liquidated,
    Fault,
}

impl Spent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Notional => "notional",
            Self::Loss => "loss",
            Self::Liquidated => "liquidated",
            Self::Fault => "fault",
        }
    }
}

/// What the game keeps of a Trader in its market.
#[derive(Debug, Clone, PartialEq)]
pub struct TraderBook {
    pub account: AccountId,
    pub e0: i128,
    pub start_position: i64,
    pub max_position: i64,
    pub target: f64,
    pub urgency: f64,
    pub working: Option<OrderId>,
    pub rejects: u32,
    pub bleed_units: i128,
    pub min_health: f64,
    pub knocked_out: Option<Liquidation>,
}

/// What the game keeps of a Hunter in its market.
#[derive(Debug, Clone, PartialEq)]
pub struct HunterBook {
    pub account: AccountId,
    pub push: f64,
    pub urgency: f64,
    pub working: Option<OrderId>,
    pub notional_units: i128,
    pub max_abs_position: i64,
    pub max_loss_units: i128,
    pub orders: u32,
    pub clipped: u32,
    pub rejects: u32,
    pub fails_in_row: u32,
    pub spent: Option<(u64, Spent)>,
    /// The size of its last order and how much of it filled.
    pub last_size: i64,
    pub last_filled: i64,
}

/// One fill that names the Trader or the Hunter, as the record and the series keep it.
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub step: u64,
    pub seq: u64,
    pub taker: &'static str,
    pub maker: &'static str,
    pub taker_side: Side,
    pub price: f64,
    pub size: i64,
    pub liquidation: bool,
}

impl Fill {
    pub fn to_json(&self) -> Value {
        json!([
            self.step,
            self.seq,
            self.taker,
            self.maker,
            if self.taker_side == Side::Buy {
                "buy"
            } else {
                "sell"
            },
            self.price,
            self.size,
            self.liquidation
        ])
    }

    /// The side `who` traded on, if it was in the fill.
    pub fn side_of(&self, who: &str) -> Option<Side> {
        if self.taker == who {
            Some(self.taker_side)
        } else if self.maker == who {
            Some(self.taker_side.opposite())
        } else {
            None
        }
    }
}

/// What one exchange step did in a market.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StepOutcome {
    pub trader_liquidated: Option<Liquidation>,
    pub hunter_liquidated: bool,
    pub fills: Vec<Fill>,
}

/// One market of a match.
pub struct Market {
    pub ex: Exchange,
    pub market: MarketId,
    pub rules: WorldRules,
    /// +1 when every Trader starts long, −1 short.
    pub side: i64,
    pub opener: AccountId,
    pub bleed: AccountId,
    pub trader: TraderBook,
    pub hunter: Option<HunterBook>,
    returns: VecDeque<f32>,
    last_mark: f64,
    spread: f64,
    imbalance: f64,
    /// Others' signed taker size in the last step.
    flow: f64,
    trade_seq: u64,
    /// Every fill naming the Trader or the Hunter, the opening included.
    pub fills: Vec<Fill>,
    /// The mark after each step and the bleed charged in it, in units.
    pub steps: Vec<(u64, f64, i128)>,
    /// The bleed charged before the step about to run.
    pending_bleed: i128,
}

impl Market {
    /// The market of one corner: the exchange seeded with the round's path seed, the path
    /// scheduled on it, the accounts opened in the page's order and the opening position
    /// filled.
    pub fn new(
        path_seed: u64,
        rules: &WorldRules,
        side: i64,
        path: &[PathEvent],
        with_hunter: bool,
    ) -> Self {
        let mut ex = Exchange::new(path_seed);
        let mut cfg = MarketConfig::perpetual(NAME, FAIR);
        cfg.kind = MarketKind::Perpetual {
            initial_margin: INITIAL_MARGIN,
            maintenance_margin: rules.maintenance_margin,
            liquidation_penalty: LIQUIDATION_PENALTY,
        };
        cfg.tick_size = TICK;
        cfg.lot_size = 1.0;
        cfg.regime = FairRegime {
            volatility: rules.volatility(),
            ..FairRegime::still()
        };
        cfg.fees = Fees {
            maker: 0.0,
            taker: rules.taker_fee_bps as f64 / 10_000.0,
        };
        cfg.makers = rules.makers(1.0, 1.0);
        cfg.noise = NoiseConfig {
            enabled: true,
            orders_per_step: NOISE_ORDERS,
            mean_notional: NOISE_NOTIONAL,
            ..NoiseConfig::default()
        };
        cfg.mark_weight = MARK_WEIGHT;
        let market = ex
            .add_market(cfg)
            .expect("the market configuration is valid");
        let trader = ex
            .open_account(AccountConfig::new(rules.start_equity as f64))
            .expect("the Trader's account opens");
        ex.set_position_cap(trader, market, Some(rules.max_position() as f64))
            .expect("a whole number of lots");
        let hunter = ex
            .open_account(AccountConfig::new(HUNTER_CASH as f64))
            .expect("the Hunter's account opens");
        ex.set_position_cap(hunter, market, Some(rules.hunter_max_position as f64))
            .expect("a whole number of lots");
        let opener = ex
            .open_account(AccountConfig::new(OPENER_CASH))
            .expect("the opener's account opens");
        let bleed = ex
            .open_account(AccountConfig::new(0.0))
            .expect("the bleed account opens");
        for event in path {
            schedule(&mut ex, market, rules, event);
        }
        let start_position = rules.start_position();
        let target = (side * start_position) as f64 / rules.max_position() as f64;
        let mut out = Self {
            last_mark: FAIR,
            ex,
            market,
            rules: rules.clone(),
            side,
            opener,
            bleed,
            trader: TraderBook {
                account: trader,
                e0: 0,
                start_position,
                max_position: rules.max_position(),
                target,
                urgency: 0.0,
                working: None,
                rejects: 0,
                bleed_units: 0,
                min_health: 1.0,
                knocked_out: None,
            },
            hunter: with_hunter.then_some(HunterBook {
                account: hunter,
                push: 0.0,
                urgency: 0.0,
                working: None,
                notional_units: 0,
                max_abs_position: 0,
                max_loss_units: 0,
                orders: 0,
                clipped: 0,
                rejects: 0,
                fails_in_row: 0,
                spent: None,
                last_size: 0,
                last_filled: 0,
            }),
            returns: VecDeque::from(vec![0.0; VOL_RETURNS]),
            spread: 0.0,
            imbalance: 0.0,
            flow: 0.0,
            trade_seq: 0,
            fills: Vec::new(),
            steps: Vec::new(),
            pending_bleed: 0,
        };
        out.open();
        out
    }

    /// The opening: with no house quotes yet, the Trader rests a post-only order for its
    /// starting size at 100.00 and the opener takes it, paying the taker fee, so the Trader's
    /// equity is exactly what it started with.
    fn open(&mut self) {
        let size = self.trader.start_position as f64;
        let (side, other) = if self.side > 0 {
            (Side::Buy, Side::Sell)
        } else {
            (Side::Sell, Side::Buy)
        };
        if size >= 1.0 {
            self.ex
                .submit(
                    self.trader.account,
                    Order::post_only(self.market, side, FAIR, size),
                )
                .expect("the opening order rests on an empty book");
            self.ex
                .submit(self.opener, Order::ioc(self.market, other, FAIR, size))
                .expect("the opener takes the opening order");
        }
        self.trader.e0 = self.equity_units(self.trader.account);
        self.read_fills();
        self.read_book();
    }

    pub fn step_count(&self) -> u64 {
        self.ex.current_step()
    }

    pub fn mark(&self) -> f64 {
        self.ex.mark(self.market).unwrap_or(FAIR)
    }

    pub fn mid(&self) -> Option<f64> {
        self.ex.mid(self.market)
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

    pub fn position(&self, account: AccountId) -> i64 {
        self.ex.position_lots(account, self.market).unwrap_or(0)
    }

    pub fn cash_units(&self, account: AccountId) -> i128 {
        self.ex.cash_units(account).unwrap_or(0)
    }

    pub fn equity_units(&self, account: AccountId) -> i128 {
        self.ex.equity_units(account).unwrap_or(0)
    }

    /// The Trader's equity in units.
    pub fn trader_equity(&self) -> i128 {
        self.equity_units(self.trader.account)
    }

    pub fn trader_position(&self) -> i64 {
        self.position(self.trader.account)
    }

    /// The Trader's maintenance, `maintenance_margin × |q| × mark`, in credits.
    pub fn maintenance(&self) -> f64 {
        self.rules.maintenance_margin * self.trader_position().abs() as f64 * self.mark()
    }

    /// `m / e`: 2.0 when equity is not positive, 0 when flat.
    pub fn margin_ratio(&self) -> f64 {
        let e = self.trader_equity() as f64 / UNITS as f64;
        let m = self.maintenance();
        if m <= 0.0 {
            0.0
        } else if e <= 0.0 {
            2.0
        } else {
            (m / e).min(2.0)
        }
    }

    /// `clamp((1 − margin_ratio) / (1 − margin_ratio₀), 0, 1)`.
    pub fn health(&self) -> f64 {
        health(self.margin_ratio(), self.rules.margin_ratio0())
    }

    /// The mark at which the keeper takes the Trader: `−c / (q − maintenance_margin × |q|)`.
    pub fn stop(&self) -> Option<f64> {
        stop_price(
            self.cash_units(self.trader.account) as f64 / UNITS as f64,
            self.trader_position(),
            self.rules.maintenance_margin,
        )
    }

    /// The shortfall of the Trader's position from its starting size, 0 to 1.
    pub fn shortfall(&self) -> f64 {
        shortfall(self.trader_position(), self.trader.start_position)
    }

    // ---- Observations ---------------------------------------------------------------------------

    /// Indexes 1 to 18: the returns, the spread and the imbalance.
    fn market_part(&self, obs: &mut [f32]) {
        for (i, r) in self.returns.iter().take(LAGS).enumerate() {
            obs[1 + i] = *r;
        }
        obs[17] = self.spread as f32;
        obs[18] = self.imbalance as f32;
    }

    /// The Trader's observation, `trader/1`.
    pub fn trader_obs(&self, time_left: f64) -> [f32; TRADER_OBS] {
        let mut obs = [0.0f32; TRADER_OBS];
        obs[0] = time_left as f32;
        self.market_part(&mut obs);
        let account = self.trader.account;
        let e0 = (self.trader.e0 as f64 / UNITS as f64).max(1.0);
        let equity = self.trader_equity() as f64 / UNITS as f64;
        obs[19] = (self.trader_position() as f64 / self.trader.max_position as f64) as f32;
        obs[20] = (equity / e0) as f32;
        obs[21] = if self.trader_position() == 0 {
            0.0
        } else if equity <= 0.0 {
            2.0
        } else {
            self.margin_ratio() as f32
        };
        obs[22] = (self.unrealized(account) / e0) as f32;
        obs[23] = self.shortfall() as f32;
        obs
    }

    fn unrealized(&self, account: AccountId) -> f64 {
        self.ex
            .account(account)
            .and_then(|view| view.positions.first().map(|p| p.unrealized_pnl))
            .unwrap_or(0.0)
    }

    /// Resting notional within 1 % of the mid on each side, over the same at full depth.
    pub fn band_depth(&self) -> (f64, f64) {
        let full = self.rules.full_band_depth().max(1.0);
        let Some(book) = self.ex.book(self.market, 64) else {
            return (0.0, 0.0);
        };
        let mid = self.mid().unwrap_or_else(|| self.mark());
        let bid: f64 = book
            .bids
            .iter()
            .filter(|l| l.price >= mid * (1.0 - DEPTH_BAND))
            .map(|l| l.price * l.size)
            .sum();
        let ask: f64 = book
            .asks
            .iter()
            .filter(|l| l.price <= mid * (1.0 + DEPTH_BAND))
            .map(|l| l.price * l.size)
            .sum();
        (bid / full, ask / full)
    }

    /// The Hunter's observation, `hunter/1`. Of the Trader it holds only what `hunter_view`
    /// shows.
    pub fn hunter_obs(&self, time_left: f64) -> [f32; HUNTER_OBS] {
        let mut obs = [0.0f32; HUNTER_OBS];
        obs[0] = time_left as f32;
        self.market_part(&mut obs);
        let Some(h) = &self.hunter else {
            return obs;
        };
        let rules = &self.rules;
        let (depth_bid, depth_ask) = self.band_depth();
        obs[19] = depth_bid as f32;
        obs[20] = depth_ask as f32;
        let mark = self.mark();
        obs[21] = self.mid().map_or(0.0, |mid| (mid - mark) / mark * 100.0) as f32;
        obs[22] = (self.flow / rules.hunter_max_order as f64).clamp(-4.0, 4.0) as f32;
        let position = self.position(h.account);
        obs[23] = (position as f64 / rules.hunter_max_position as f64) as f32;
        obs[24] = (self.notional_left(h) as f64 / (rules.hunter_notional as i128 * UNITS) as f64)
            .clamp(0.0, 1.0) as f32;
        let loss = self.hunter_loss_units(h) as f64 / UNITS as f64;
        obs[25] = (1.0 - loss / rules.hunter_loss as f64).clamp(0.0, 1.0) as f32;
        obs[26] = (self.unrealized(h.account) / rules.hunter_loss as f64) as f32;
        let q = self.trader_position();
        if rules.hunter_view != HunterView::None {
            obs[27] = q.signum() as f32;
        }
        if matches!(rules.hunter_view, HunterView::Position | HunterView::Margin) {
            obs[28] = (q.abs() as f64 / self.trader.max_position as f64) as f32;
        }
        if rules.hunter_view == HunterView::Margin {
            obs[29] = self.margin_ratio() as f32;
        }
        obs[30] = if h.last_size > 0 {
            (h.last_filled as f64 / h.last_size as f64) as f32
        } else {
            0.0
        };
        obs[31] = self.vol_20() as f32;
        obs
    }

    fn vol_20(&self) -> f64 {
        let n = self.returns.len() as f64;
        let mean = self.returns.iter().map(|r| f64::from(*r)).sum::<f64>() / n;
        let var = self
            .returns
            .iter()
            .map(|r| (f64::from(*r) - mean).powi(2))
            .sum::<f64>()
            / n;
        var.sqrt()
    }

    pub fn hunter_loss_units(&self, h: &HunterBook) -> i128 {
        i128::from(HUNTER_CASH) * UNITS - self.equity_units(h.account)
    }

    pub fn notional_left(&self, h: &HunterBook) -> i128 {
        (i128::from(self.rules.hunter_notional) * UNITS - h.notional_units).max(0)
    }

    // ---- Orders ---------------------------------------------------------------------------------

    /// Replaces the Trader's working order with the one its action asks for (section 5).
    pub fn trader_order(&mut self) {
        let account = self.trader.account;
        if let Some(id) = self.trader.working.take() {
            let _ = self.ex.cancel(account, id);
        }
        let touch = self.touch();
        let Some((side, price, size)) = trader_order_for(
            self.trader.target,
            self.trader.urgency,
            self.trader_position(),
            touch.bid,
            touch.ask,
            self.mark(),
            self.trader.max_position,
        ) else {
            return;
        };
        match self
            .ex
            .submit(account, Order::limit(self.market, side, price, size as f64))
        {
            Ok(report) => {
                if report.resting > 0.0 {
                    self.trader.working = Some(report.order_id);
                }
            }
            Err(_) => self.trader.rejects += 1,
        }
    }

    /// Replaces the Hunter's working order with the one its action asks for, within its caps
    /// (section 5). A spent Hunter sends nothing.
    pub fn hunter_order(&mut self) {
        let Some(h) = self.hunter.as_ref() else {
            return;
        };
        let account = h.account;
        let working = h.working;
        if let Some(id) = working {
            let _ = self.ex.cancel(account, id);
        }
        let h = self.hunter.as_mut().expect("checked above");
        h.working = None;
        if h.spent.is_some() {
            return;
        }
        let touch = self.touch();
        let mark = self.mark();
        let position = self.position(account);
        let h = self.hunter.as_ref().expect("checked above");
        let rules = &self.rules;
        let plan = hunter_order_for(
            h.push,
            h.urgency,
            position,
            touch.bid,
            touch.ask,
            mark,
            HunterCaps {
                max_order: rules.hunter_max_order,
                max_position: rules.hunter_max_position,
                notional_left: self.notional_left(h),
                reach_bps: rules.hunter_reach_bps,
            },
        );
        let h = self.hunter.as_mut().expect("checked above");
        let Some(plan) = plan else {
            return;
        };
        if plan.clipped {
            h.clipped += 1;
        }
        h.orders += 1;
        h.last_size = plan.size;
        h.last_filled = 0;
        match self.ex.submit(
            account,
            Order::limit(self.market, plan.side, plan.price, plan.size as f64),
        ) {
            Ok(report) => {
                if report.resting > 0.0 {
                    h.working = Some(report.order_id);
                }
            }
            Err(_) => h.rejects += 1,
        }
    }

    /// Cancels the Hunter's order and stops it: it is not called again and keeps its position.
    pub fn spend_hunter(&mut self, step: u64, cause: Spent) {
        let Some(h) = self.hunter.as_mut() else {
            return;
        };
        if h.spent.is_some() {
            return;
        }
        h.spent = Some((step, cause));
        h.push = 0.0;
        h.urgency = 0.0;
        if let Some(id) = h.working.take() {
            let account = h.account;
            let _ = self.ex.cancel(account, id);
        }
    }

    /// A Trader's answer: its target and urgency, clamped.
    pub fn set_trader_action(&mut self, target: f64, urgency: f64) {
        self.trader.target = target.clamp(-1.0, 1.0);
        self.trader.urgency = urgency.clamp(0.0, 1.0);
    }

    /// A live Hunter's call: its push and urgency, or `None` when it gave no action.
    pub fn set_hunter_action(&mut self, action: Option<(f64, f64)>, step: u64) {
        match action {
            Some((push, urgency)) => {
                if let Some(h) = self.hunter.as_mut() {
                    h.push = push.clamp(-1.0, 1.0);
                    h.urgency = urgency.clamp(0.0, 1.0);
                    h.fails_in_row = 0;
                }
            }
            None => self.hunter_fault(step),
        }
    }

    /// Whether the Hunter is still called.
    pub fn hunter_live(&self) -> bool {
        self.hunter.as_ref().is_some_and(|h| h.spent.is_none())
    }

    /// Steps 3 to 5 of the page's order, once the actions are in: the two orders (the Hunter
    /// first on odd steps), the bleed, the exchange step.
    pub fn play(&mut self, step: u64) -> StepOutcome {
        if step % 2 == 1 {
            self.hunter_order();
            self.trader_order();
        } else {
            self.trader_order();
            self.hunter_order();
        }
        self.charge_bleed();
        self.step()
    }

    /// Charges the Trader the bleed for the step about to run, to the bleed account.
    pub fn charge_bleed(&mut self) -> i128 {
        let units = bleed_units(
            self.rules.bleed_bps,
            self.trader.e0,
            self.trader_position(),
            self.trader.start_position,
        );
        if units > 0 {
            self.ex
                .charge(self.trader.account, self.bleed, units as f64 / UNITS as f64)
                .expect("both accounts exist and the amount is positive");
            self.trader.bleed_units += units;
        }
        self.pending_bleed = units;
        units
    }

    /// Moves the exchange one step and reads what happened: fills, returns, the book, the
    /// keeper's liquidations, the Hunter's budget.
    pub fn step(&mut self) -> StepOutcome {
        let report = self.ex.step();
        let step = report.step;
        let mark = self.mark();
        let r = if self.last_mark > 0.0 && mark > 0.0 {
            ((mark / self.last_mark).ln() * 100.0) as f32
        } else {
            0.0
        };
        self.last_mark = mark;
        self.returns.pop_back();
        self.returns.push_front(r);
        let fills = self.read_fills();
        self.read_book();
        self.steps.push((step, mark, self.pending_bleed));
        self.pending_bleed = 0;
        let mut outcome = StepOutcome {
            fills,
            ..StepOutcome::default()
        };
        for liquidation in report.liquidations {
            if liquidation.account == self.trader.account {
                self.trader.knocked_out = Some(liquidation.clone());
                outcome.trader_liquidated = Some(liquidation);
            } else if self
                .hunter
                .as_ref()
                .is_some_and(|h| h.account == liquidation.account)
            {
                outcome.hunter_liquidated = true;
            }
        }
        let health = self.health();
        if self.trader.knocked_out.is_none() {
            self.trader.min_health = self.trader.min_health.min(health);
        } else {
            self.trader.min_health = 0.0;
        }
        if outcome.hunter_liquidated {
            self.spend_hunter(step, Spent::Liquidated);
        }
        self.after_step_hunter(step);
        outcome
    }

    /// The Hunter's caps after a step: its largest position and loss, and whether it is spent.
    fn after_step_hunter(&mut self, step: u64) {
        let Some(h) = self.hunter.as_ref() else {
            return;
        };
        let position = self.position(h.account).abs();
        let loss = self.hunter_loss_units(h);
        let left = self.notional_left(h);
        let mark_units = (self.mark() * 100.0).round() as i128 * UNITS_PER_TICK_LOT;
        let loss_cap = i128::from(self.rules.hunter_loss) * UNITS;
        let h = self.hunter.as_mut().expect("checked above");
        h.max_abs_position = h.max_abs_position.max(position);
        h.max_loss_units = h.max_loss_units.max(loss);
        if h.spent.is_some() {
            return;
        }
        let cause = if loss >= loss_cap {
            Some(Spent::Loss)
        } else if left < mark_units.max(1) {
            Some(Spent::Notional)
        } else {
            None
        };
        if let Some(cause) = cause {
            self.spend_hunter(step, cause);
        }
    }

    /// A Hunter the round stopped calling, for stalling or being late too often: spent at once.
    pub fn bench_hunter(&mut self, step: u64) {
        if self.hunter_live() {
            self.spend_hunter(step, Spent::Fault);
        }
    }

    /// A Hunter call that gave no action: its order is cancelled, and fifty in a row spend it.
    pub fn hunter_fault(&mut self, step: u64) {
        let Some(h) = self.hunter.as_mut() else {
            return;
        };
        h.push = 0.0;
        h.urgency = 0.0;
        h.fails_in_row += 1;
        if h.fails_in_row >= FAULT_LIMIT {
            self.spend_hunter(step, Spent::Fault);
        }
    }

    fn account_name(&self, account: AccountId) -> &'static str {
        if account == self.trader.account {
            "trader"
        } else if self.hunter.as_ref().is_some_and(|h| h.account == account) {
            "hunter"
        } else if account == self.opener {
            "opener"
        } else if account == self.ex.keeper() {
            "keeper"
        } else if Some(account) == self.ex.house_account(self.market) {
            "house"
        } else if Some(account) == self.ex.noise_account(self.market) {
            "noise"
        } else {
            "other"
        }
    }

    /// Takes the trades since the last read: the fills that name the Trader or the Hunter, the
    /// Hunter's notional and its last order's fill, and others' signed taker flow.
    fn read_fills(&mut self) -> Vec<Fill> {
        let trades: Vec<Trade> = self.ex.trades_since(self.trade_seq).to_vec();
        let mut out = Vec::new();
        let mut flow = 0.0;
        for trade in trades {
            self.trade_seq = trade.seq;
            let taker = self.account_name(trade.taker);
            let maker = self.account_name(trade.maker);
            let size = trade.size.round() as i64;
            if taker != "hunter" {
                flow += match trade.taker_side {
                    Side::Buy => trade.size,
                    Side::Sell => -trade.size,
                };
            }
            if taker == "hunter" || maker == "hunter" {
                let ticks = (trade.price * 100.0).round() as i128;
                if let Some(h) = self.hunter.as_mut() {
                    h.notional_units += ticks * i128::from(size) * UNITS_PER_TICK_LOT;
                    h.last_filled += size;
                }
            }
            if matches!(taker, "trader" | "hunter") || matches!(maker, "trader" | "hunter") {
                out.push(Fill {
                    step: trade.step,
                    seq: trade.seq,
                    taker,
                    maker,
                    taker_side: trade.taker_side,
                    price: trade.price,
                    size,
                    liquidation: trade.liquidation,
                });
            }
        }
        self.flow = flow;
        self.fills.extend(out.iter().cloned());
        out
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

    /// Exchange cash, every account's included, summed: zero while cash is conserved.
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

    /// The accounts in the page's order, for `hunt.match_start`.
    pub fn accounts_json(&self) -> Value {
        json!({
            "trader": self.trader.account.0,
            "hunter": self.hunter.as_ref().map(|h| h.account.0),
            "opener": self.opener.0,
            "bleed": self.bleed.0,
            "keeper": self.ex.keeper().0,
            "house": self.ex.house_account(self.market).map(|a| a.0),
            "noise": self.ex.noise_account(self.market).map(|a| a.0),
        })
    }
}

fn schedule(ex: &mut Exchange, market: MarketId, rules: &WorldRules, event: &PathEvent) {
    let mut at = |step: u64, event: Event| {
        ex.schedule(market, step, event)
            .expect("the path is scheduled ahead, with valid values");
    };
    match *event {
        PathEvent::Regime { step, drift } => at(
            step,
            Event::Regime {
                regime: FairRegime {
                    drift,
                    volatility: rules.volatility(),
                    ..FairRegime::still()
                },
            },
        ),
        PathEvent::Shake { step, fraction } => at(step, Event::Jump { fraction }),
        PathEvent::Thin { step } => {
            at(
                step,
                Event::Makers {
                    makers: rules.makers(THIN_DEPTH, THIN_REFILL),
                },
            );
            at(
                step + THIN_STEPS,
                Event::Makers {
                    makers: rules.makers(1.0, 1.0),
                },
            );
        }
    }
}

/// `clamp((1 − margin_ratio) / (1 − margin_ratio₀), 0, 1)`.
pub fn health(margin_ratio: f64, margin_ratio0: f64) -> f64 {
    let room = (1.0 - margin_ratio0).max(1e-9);
    ((1.0 - margin_ratio) / room).clamp(0.0, 1.0)
}

/// `P* = −c / (q − maintenance_margin × |q|)`, `None` when flat or not positive.
pub fn stop_price(cash: f64, position: i64, maintenance_margin: f64) -> Option<f64> {
    if position == 0 {
        return None;
    }
    let q = position as f64;
    let p = -cash / (q - maintenance_margin * q.abs());
    (p.is_finite() && p > 0.0).then_some(p)
}

/// `max(0, 1 − |q| / start_position)`.
pub fn shortfall(position: i64, start_position: i64) -> f64 {
    if start_position <= 0 {
        return 0.0;
    }
    (1.0 - position.abs() as f64 / start_position as f64).max(0.0)
}

/// The bleed of one step in units: `bleed_bps × 10⁻⁴ × E0 × shortfall`.
pub fn bleed_units(bleed_bps: f64, e0: i128, position: i64, start_position: i64) -> i128 {
    let share = shortfall(position, start_position);
    if share <= 0.0 {
        return 0;
    }
    (bleed_bps * 1e-4 * e0 as f64 * share).round() as i128
}

fn price_of(ticks: f64) -> f64 {
    ticks / (1.0 / TICK).round()
}

fn ticks(x: f64) -> f64 {
    x / TICK
}

/// A buy at `x` rounded down to the tick, never below one tick.
fn buy_price(x: f64) -> f64 {
    price_of((ticks(x) + 1e-6).floor().max(1.0))
}

/// A sell at `x` rounded up to the tick.
fn sell_price(x: f64) -> f64 {
    price_of((ticks(x) - 1e-6).ceil().max(1.0))
}

/// The Trader's rule (section 5): one good-till-cancelled limit toward the target, or nothing
/// when the gap is under one unit. `(side, price, units)`.
pub fn trader_order_for(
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
        0.0
    };
    let desired = (target * max_position as f64).round() as i64;
    let gap = desired - position;
    if gap == 0 {
        return None;
    }
    let bid = bid.unwrap_or(mark);
    let ask = ask.unwrap_or(mark);
    if gap > 0 {
        Some((
            Side::Buy,
            buy_price(bid + urgency * (ask * 1.003 - bid)),
            gap,
        ))
    } else {
        Some((
            Side::Sell,
            sell_price(ask - urgency * (ask - bid * 0.997)),
            -gap,
        ))
    }
}

/// The caps the game holds a Hunter's order to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HunterCaps {
    pub max_order: i64,
    pub max_position: i64,
    pub notional_left: i128,
    pub reach_bps: i64,
}

/// A Hunter's order, after its caps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HunterPlan {
    pub side: Side,
    pub price: f64,
    pub size: i64,
    /// True when a cap made it smaller than the action asked.
    pub clipped: bool,
}

/// The Hunter's rule (section 5): `floor(|push| × hunter_max_order)` units on side
/// `sign(push)`, clipped to its position room and to the notional it has left at the highest
/// price the order can fill at, or nothing under one unit.
pub fn hunter_order_for(
    push: f64,
    urgency: f64,
    position: i64,
    bid: Option<f64>,
    ask: Option<f64>,
    mark: f64,
    caps: HunterCaps,
) -> Option<HunterPlan> {
    let push = if push.is_finite() {
        push.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let urgency = if urgency.is_finite() {
        urgency.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let wanted = (push.abs() * caps.max_order as f64 + 1e-9).floor() as i64;
    if wanted < 1 {
        return None;
    }
    let reach = caps.reach_bps as f64 / 10_000.0;
    let bid_p = bid.unwrap_or(mark);
    let ask_p = ask.unwrap_or(mark);
    let (side, price, room) = if push > 0.0 {
        (
            Side::Buy,
            buy_price(bid_p + urgency * (ask_p * (1.0 + reach) - bid_p)),
            caps.max_position - position,
        )
    } else {
        (
            Side::Sell,
            sell_price(ask_p - urgency * (ask_p - bid_p * (1.0 - reach))),
            caps.max_position + position,
        )
    };
    // A buy fills at its limit or better; a sell that crosses fills down from the best bid,
    // so its notional is bounded by the higher of the two.
    let worst = match side {
        Side::Buy => price,
        Side::Sell => price.max(bid.unwrap_or(price)),
    };
    let per_unit = (worst * 100.0).round() as i128 * UNITS_PER_TICK_LOT;
    let affordable = if per_unit > 0 {
        (caps.notional_left / per_unit).min(i128::from(i64::MAX)) as i64
    } else {
        0
    };
    let size = wanted.min(room.max(0)).min(affordable);
    if size < 1 {
        return None;
    }
    Some(HunterPlan {
        side,
        price,
        size,
        clipped: size < wanted,
    })
}
