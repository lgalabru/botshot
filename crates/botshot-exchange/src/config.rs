//! Market, account and schedule configuration.

use serde::{Deserialize, Serialize};

/// What a market trades, and how much an account must hold to trade it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MarketKind {
    /// A token. `initial_margin` is the fraction of position value an account must hold as
    /// equity (1.0 means no leverage). Accounts opened with `cash_only` instead pay for every
    /// buy in cash and can sell only what they hold.
    Spot { initial_margin: f64 },
    /// A perpetual-like instrument held on margin. An order that adds risk needs equity of at
    /// least `initial_margin` times the worst-case position value; at each step the keeper
    /// liquidates an account whose equity is below `maintenance_margin` times its perpetual
    /// position value, charging `liquidation_penalty` times the value closed. A maintenance
    /// margin of 0 turns the keeper off for this market.
    Perpetual {
        initial_margin: f64,
        maintenance_margin: f64,
        liquidation_penalty: f64,
    },
    /// A contract that settles at a value revealed later, known to lie in `[min, max]`. Prices
    /// outside the bounds are rejected, and the margin is the worst-case loss at the bounds.
    Contract { min: f64, max: f64 },
}

/// How fair value moves each step. Per step, with `z` approximately standard normal:
///
/// ```text
/// fair = fair × clamp(1 + drift + volatility × z, 0.5, 2) + reversion × (anchor − fair)
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FairRegime {
    /// Expected relative change per step.
    pub drift: f64,
    /// Standard deviation of the relative change per step.
    pub volatility: f64,
    /// The share of the gap to `anchor` closed each step, from 0 to 1.
    pub reversion: f64,
    /// The level fair value reverts to. `None` means the fair value when the regime starts.
    pub anchor: Option<f64>,
}

impl FairRegime {
    /// No movement at all: fair value changes only through scheduled events.
    pub const fn still() -> Self {
        Self {
            drift: 0.0,
            volatility: 0.0,
            reversion: 0.0,
            anchor: None,
        }
    }

    /// The default: a driftless walk with 0.1% volatility per step.
    pub const fn calm() -> Self {
        Self {
            volatility: 0.001,
            ..Self::still()
        }
    }

    pub const fn trending(drift: f64) -> Self {
        Self {
            drift,
            volatility: 0.001,
            ..Self::still()
        }
    }

    pub const fn mean_reverting(reversion: f64, anchor: Option<f64>) -> Self {
        Self {
            volatility: 0.002,
            reversion,
            anchor,
            ..Self::still()
        }
    }

    /// 0.6% volatility per step.
    pub const fn volatile() -> Self {
        Self {
            volatility: 0.006,
            ..Self::still()
        }
    }
}

impl Default for FairRegime {
    fn default() -> Self {
        Self::calm()
    }
}

/// The house market maker of one market.
///
/// Each step it cancels its quotes and posts a ladder around a reference price,
/// `fair + mid_weight × (mid − fair)`. Level `i` (from 0) sits `half_spread + i × level_spacing`
/// away from the reference, as a fraction of it, and offers `depth[i]` in notional. Size taken
/// from a level is not put back at once: each level's available share falls by what was taken
/// and recovers by `refill_rate` per step, so a sweep leaves the book thin for several steps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MakerConfig {
    pub enabled: bool,
    pub half_spread: f64,
    pub level_spacing: f64,
    /// Notional per level, nearest level first.
    pub depth: Vec<f64>,
    pub refill_rate: f64,
    pub mid_weight: f64,
}

impl MakerConfig {
    pub fn off() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }

    /// Wide, shallow and slow to refill.
    pub fn illiquid() -> Self {
        Self {
            enabled: true,
            half_spread: 0.004,
            level_spacing: 0.006,
            depth: (0..6).map(|i| 300.0 * (1.0 + 0.5 * f64::from(i))).collect(),
            refill_rate: 0.04,
            mid_weight: 0.5,
        }
    }
}

impl Default for MakerConfig {
    /// Ten levels each side from 0.1% to 1.9% away, 2,000 to 11,000 in notional (65,000 a side),
    /// refilling 10% per step, with the reference halfway between fair value and the mid.
    fn default() -> Self {
        Self {
            enabled: true,
            half_spread: 0.001,
            level_spacing: 0.002,
            depth: (0..10)
                .map(|i| 2_000.0 * (1.0 + 0.5 * f64::from(i)))
                .collect(),
            refill_rate: 0.1,
            mid_weight: 0.5,
        }
    }
}

/// Noise traders: small immediate-or-cancel orders of random side.
///
/// Each step sends `orders_per_step` orders on average (the whole part always, the fraction by
/// chance), each of `mean_notional × U(0.5, 1.5)` in notional at the mark, priced to cross at
/// most `max_slippage` away from the mark.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoiseConfig {
    pub enabled: bool,
    pub orders_per_step: f64,
    pub mean_notional: f64,
    pub max_slippage: f64,
}

impl NoiseConfig {
    pub fn off() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }
}

impl Default for NoiseConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            orders_per_step: 2.0,
            mean_notional: 400.0,
            max_slippage: 0.02,
        }
    }
}

/// Fee rates as fractions of notional, resolved to millionths. The maker of a trade pays
/// `maker`, the taker `taker`; both go to the fee account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fees {
    pub maker: f64,
    pub taker: f64,
}

/// Everything needed to add a market.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarketConfig {
    /// Unique. It also names the market's random streams, so a market keeps its path when
    /// others are added or reordered.
    pub name: String,
    pub kind: MarketKind,
    pub tick_size: f64,
    pub lot_size: f64,
    pub initial_fair: f64,
    pub regime: FairRegime,
    pub makers: MakerConfig,
    pub noise: NoiseConfig,
    pub fees: Fees,
    /// The weight of the newest mid in the mark, an exponential average, per step.
    pub mark_weight: f64,
    /// `false` adds the market as not yet listed; list it later with an event or `list`.
    pub listed: bool,
    /// The default largest position, long or short, for every account. Accounts can be given
    /// their own cap.
    pub position_cap: Option<f64>,
}

impl MarketConfig {
    /// A spot token around `price` with default tick and lot, house makers and noise on, no fees
    /// and no leverage.
    pub fn spot(name: &str, price: f64) -> Self {
        Self {
            name: name.to_owned(),
            kind: MarketKind::Spot {
                initial_margin: 1.0,
            },
            tick_size: default_tick(price),
            lot_size: default_lot(price),
            initial_fair: price,
            regime: FairRegime::default(),
            makers: MakerConfig::default(),
            noise: NoiseConfig::default(),
            fees: Fees::default(),
            mark_weight: 0.3,
            listed: true,
            position_cap: None,
        }
    }

    /// A perpetual with 10% initial margin, 5% maintenance and a 1% liquidation penalty.
    pub fn perpetual(name: &str, price: f64) -> Self {
        Self {
            kind: MarketKind::Perpetual {
                initial_margin: 0.1,
                maintenance_margin: 0.05,
                liquidation_penalty: 0.01,
            },
            ..Self::spot(name, price)
        }
    }

    /// A contract settling within `[min, max]`, with fair value starting at `price`.
    pub fn contract(name: &str, price: f64, min: f64, max: f64) -> Self {
        Self {
            kind: MarketKind::Contract { min, max },
            ..Self::spot(name, price)
        }
    }

    /// No house makers, no noise and a still fair value: only the accounts trade.
    #[must_use]
    pub fn quiet(mut self) -> Self {
        self.makers = MakerConfig::off();
        self.noise = NoiseConfig::off();
        self.regime = FairRegime::still();
        self
    }
}

/// A power of ten near 1/10,000 of the price: 0.01 at 100, 0.0001 at 1.
fn default_tick(price: f64) -> f64 {
    pow10(decade(price) - 4)
}

/// A power of ten that makes one lot worth between 1 and 10 at the price: 0.01 at 100.
fn default_lot(price: f64) -> f64 {
    pow10(-decade(price))
}

/// `floor(log10(price))`, found by comparison so it needs no logarithm.
fn decade(price: f64) -> i32 {
    if !(price.is_finite() && price > 0.0) {
        return 0;
    }
    let mut e = 0;
    while e < 30 && pow10(e + 1) <= price {
        e += 1;
    }
    while e > -30 && pow10(e) > price {
        e -= 1;
    }
    e
}

fn pow10(e: i32) -> f64 {
    // Powers of ten up to 10^22 are exact in f64, and dividing one by an exact value rounds
    // correctly, so 10^-2 comes out as the same double as the literal 0.01.
    if e >= 0 {
        10f64.powi(e)
    } else {
        1.0 / 10f64.powi(-e)
    }
}

/// An account's starting cash, drawn from the bank, and whether it trades spot with cash only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccountConfig {
    pub cash: f64,
    /// Spot buys must be paid in full from free cash and spot sells need the tokens in hand.
    pub cash_only: bool,
}

impl AccountConfig {
    pub fn new(cash: f64) -> Self {
        Self {
            cash,
            cash_only: false,
        }
    }

    pub fn cash_only(cash: f64) -> Self {
        Self {
            cash,
            cash_only: true,
        }
    }
}

/// Something scheduled to happen to a market at a step.
///
/// At step `t` fair value first moves under the regime in force, then the events of `t` apply in
/// the order they were scheduled. A regime set at `t` therefore drives the move into `t + 1`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// Fair value is multiplied by `1 + fraction`.
    Jump {
        fraction: f64,
    },
    /// Fair value becomes `value`: news, or the truth at a reveal.
    SetFair {
        value: f64,
    },
    Regime {
        regime: FairRegime,
    },
    Makers {
        makers: MakerConfig,
    },
    Noise {
        noise: NoiseConfig,
    },
    Halt,
    Resume,
    List,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_grids_follow_the_price() {
        assert_eq!(default_tick(100.0), 0.01);
        assert_eq!(default_lot(100.0), 0.01);
        assert_eq!(default_tick(1.5), 0.0001);
        assert_eq!(default_lot(1.5), 1.0);
        assert_eq!(default_tick(25_000.0), 1.0);
        assert_eq!(default_lot(0.002), 1000.0);
    }
}
