//! The market's arithmetic: the public belief the house makers quote around, the worst-case rule
//! that keeps every account at or above zero, and credits in hundredths.

use botshot_exchange::Side;
use botshot_kit::Rng;

/// Noise on the public belief, in basis points per second.
pub(crate) const BELIEF_NOISE_BPS_PER_S: f64 = 2.0;
/// A seat's order goes at most this far through the mid.
pub(crate) const SEAT_REACH: f64 = 0.02;
/// A seat's order is at most this many tokens.
pub(crate) const SEAT_STEP: i64 = 20;
/// A spectator's order goes at most this far through the mid.
pub(crate) const CROWD_REACH: f64 = 0.02;

/// The house makers' belief about the token: it starts at the open and moves only with net taker
/// flow and a little seeded noise. The game sets the exchange's fair value to it every step.
#[derive(Debug, Clone)]
pub(crate) struct Belief {
    pub value: f64,
    pub impact_bps: f64,
    pub lo: f64,
    pub hi: f64,
    rng: Rng,
}

/// A number near a standard normal: the sum of twelve uniforms less six.
pub(crate) fn normal(rng: &mut Rng) -> f64 {
    (0..12).map(|_| rng.uniform()).sum::<f64>() - 6.0
}

impl Belief {
    pub fn new(open: f64, impact_bps: f64, lo: f64, hi: f64, rng: Rng) -> Self {
        Self {
            value: open,
            impact_bps,
            lo,
            hi,
            rng,
        }
    }

    /// One step of `dt_ms`: `flow` is the net tokens bought by takers (seats and the crowd)
    /// since the last step, negative for net selling.
    pub fn step(&mut self, flow: f64, dt_ms: u64) -> f64 {
        let dt_s = dt_ms as f64 / 1000.0;
        let noise = BELIEF_NOISE_BPS_PER_S / 10_000.0 * dt_s.sqrt() * normal(&mut self.rng);
        let impact = self.impact_bps / 10_000.0 * flow;
        // The bands keep quotes where the contract can settle.
        self.value = (self.value * (1.0 + impact + noise)).clamp(self.lo, self.hi);
        self.value
    }
}

/// Whether an account with `cash` and `pos` is worth at least zero at every true value in
/// `[lo, hi]`. Value is linear in the true value, so the two ends decide it.
pub(crate) fn worst_ok(cash: f64, pos: f64, lo: f64, hi: f64) -> bool {
    worst_value(cash, pos, lo, hi) >= -1e-6
}

/// The account's least value over every true value the bank allows.
pub(crate) fn worst_value(cash: f64, pos: f64, lo: f64, hi: f64) -> f64 {
    (cash + pos * lo).min(cash + pos * hi)
}

/// The most tokens, up to `want`, an account may trade on `side` at up to `price` a token and
/// keep both the worst-case rule and `|position| ≤ limit`. An order that only reduces risk is
/// never refused by the rule.
#[allow(clippy::too_many_arguments)] // Every input is a plain number; a struct would only rename them.
pub(crate) fn max_qty(
    cash: f64,
    pos: f64,
    side: Side,
    price: f64,
    want: i64,
    limit: i64,
    lo: f64,
    hi: f64,
) -> i64 {
    let sign = match side {
        Side::Buy => 1.0,
        Side::Sell => -1.0,
    };
    let mut q = want.max(0);
    while q > 0 {
        let new_pos = pos + sign * q as f64;
        let new_cash = cash - sign * q as f64 * price;
        let within = new_pos.abs() <= limit as f64 + 1e-9 || new_pos.abs() < pos.abs();
        let safe = worst_ok(new_cash, new_pos, lo, hi)
            || worst_value(new_cash, new_pos, lo, hi) >= worst_value(cash, pos, lo, hi);
        if within && safe {
            return q;
        }
        q -= 1;
    }
    0
}

/// The largest amount an account can pay now and still be worth at least zero at every true
/// value: what a bid is cut to.
pub(crate) fn max_payment(cash: f64, pos: f64, lo: f64, hi: f64) -> f64 {
    worst_value(cash, pos, lo, hi).max(0.0)
}

/// The exchange's cash in hundred-millionths as hundredths of a credit. Prices are on a 0.01 tick
/// and sizes whole tokens, so every amount is a whole number of hundredths.
pub(crate) fn cents(units: i128) -> i64 {
    ((units as f64) / 1_000_000.0).round() as i64
}

/// Hundredths as credits.
pub(crate) fn credits(cents: i64) -> f64 {
    cents as f64 / 100.0
}

/// A limit price `reach` through `mid` on `side`, on the 0.01 tick and inside `[lo, hi]`.
pub(crate) fn limit_price(mid: f64, side: Side, reach: f64, lo: f64, hi: f64) -> f64 {
    let raw = match side {
        Side::Buy => (mid * (1.0 + reach) * 100.0).floor() / 100.0,
        Side::Sell => (mid * (1.0 - reach) * 100.0).ceil() / 100.0,
    };
    raw.clamp(lo, hi)
}

/// The value of an account at `v`: `cash + position × v`.
pub(crate) fn value_at(cash: f64, pos: f64, v: f64) -> f64 {
    cash + pos * v
}
