//! The market tape: index, mark and top of book, produced one step at a time.
//!
//! The tape is generated lazily. It holds only the current step, so nothing past it exists to
//! leak, and an arena's memory does not grow with the length of its session.

use crate::rng::Rng;
use crate::scenario::{Plan, Scenario};

/// The index price at step 0, in dollars.
pub(crate) const START_PRICE: f64 = 150.0;
/// The furthest the noise may take the index from the scenario's anchor, as a fraction.
const MAX_DEVIATION: f64 = 0.04;
/// Mark-to-index basis: share kept each step, volatility of its noise, and its bound.
const BASIS_KEEP: f64 = 0.7;
const BASIS_SIGMA: f64 = 0.000_15;
const BASIS_MAX: f64 = 0.001;
/// Weight kept by the volatility estimate each step (an exponentially weighted average of
/// squared mark returns).
const VOL_DECAY: f64 = 0.94;
/// Spread, as a fraction of the mark: a floor plus a multiple of the volatility estimate, capped.
const SPREAD_BASE: f64 = 0.0002;
const SPREAD_PER_VOL: f64 = 1.0;
const SPREAD_MAX: f64 = 0.015;
/// Dollars resting at each side of the top of the book in a still market. Depth falls as
/// volatility rises: it is divided by `1 + vol / DEPTH_VOL_SCALE`.
const TOP_NOTIONAL: f64 = 150_000.0;
const DEPTH_VOL_SCALE: f64 = 0.002;

/// One step of the market.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tick {
    pub(crate) index: f64,
    pub(crate) mark: f64,
    pub(crate) bid: f64,
    pub(crate) ask: f64,
    pub(crate) bid_size: f64,
    pub(crate) ask_size: f64,
    /// `(ask - bid) / mark`.
    pub(crate) spread: f64,
}

pub(crate) struct Market {
    plan: Plan,
    noise: Rng,
    book: Rng,
    step: u32,
    deviation: f64,
    basis: f64,
    variance: f64,
    tick: Tick,
}

impl Market {
    pub(crate) fn new(scenario: Scenario, seed: u64, steps: u32) -> Self {
        let plan = scenario.plan(seed, steps);
        let noise = Rng::new(seed, &format!("{}/noise", scenario.id()));
        let mut book = Rng::new(seed, &format!("{}/book", scenario.id()));
        // Start the volatility estimate at the scenario's opening calm, so the first spread is
        // already the scenario's own.
        let sigma = plan.regime(0).sigma;
        let variance = sigma * sigma;
        let index = START_PRICE * plan.anchor(0);
        let tick = Tick::build(index, index, variance, &mut book);
        Self {
            plan,
            noise,
            book,
            step: 0,
            deviation: 0.0,
            basis: 0.0,
            variance,
            tick,
        }
    }

    pub(crate) fn step(&self) -> u32 {
        self.step
    }

    pub(crate) fn tick(&self) -> &Tick {
        &self.tick
    }

    /// Moves the market to the next step.
    pub(crate) fn advance(&mut self) {
        self.step += 1;
        let regime = self.plan.regime(self.step);
        self.deviation = ((1.0 - regime.theta) * self.deviation
            + regime.sigma * self.noise.normal())
        .clamp(-MAX_DEVIATION, MAX_DEVIATION);
        self.basis = (BASIS_KEEP * self.basis + BASIS_SIGMA * self.noise.normal())
            .clamp(-BASIS_MAX, BASIS_MAX);
        let index = START_PRICE * self.plan.anchor(self.step) * (1.0 + self.deviation);
        let mark = index * (1.0 + self.basis);
        let moved = mark / self.tick.mark - 1.0;
        self.variance = VOL_DECAY * self.variance + (1.0 - VOL_DECAY) * moved * moved;
        self.tick = Tick::build(index, mark, self.variance, &mut self.book);
    }
}

impl Tick {
    fn build(index: f64, mark: f64, variance: f64, book: &mut Rng) -> Self {
        let vol = variance.sqrt();
        let spread = (SPREAD_BASE + SPREAD_PER_VOL * vol).min(SPREAD_MAX);
        let depth = TOP_NOTIONAL / (1.0 + vol / DEPTH_VOL_SCALE);
        Self {
            index,
            mark,
            bid: mark * (1.0 - spread / 2.0),
            ask: mark * (1.0 + spread / 2.0),
            bid_size: depth * book.range(0.5, 1.5) / mark,
            ask_size: depth * book.range(0.5, 1.5) / mark,
            spread,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_is_ordered_and_the_spread_widens_with_volatility() {
        let mut calm_spreads = Vec::new();
        let mut wild_spreads = Vec::new();
        for seed in 0..20 {
            let steps = 600;
            let mut market = Market::new(Scenario::Shock, seed, steps);
            let gap = (1..=steps)
                .find(|&step| {
                    let before = market.tick().mark;
                    market.advance();
                    let t = market.tick();
                    assert!(t.bid < t.mark && t.mark < t.ask);
                    assert!(t.bid_size > 0.0 && t.ask_size > 0.0);
                    assert!(((t.ask - t.bid) / t.mark - t.spread).abs() < 1e-12);
                    (t.mark / before - 1.0).abs() > 0.03 || step == steps
                })
                .unwrap();
            assert!(gap < steps, "seed {seed}: no gap");
            calm_spreads.push(Market::new(Scenario::Shock, seed, steps).tick().spread);
            wild_spreads.push(market.tick().spread);
        }
        for (calm, wild) in calm_spreads.iter().zip(&wild_spreads) {
            assert!(wild > &(calm * 5.0), "calm {calm}, after the gap {wild}");
        }
    }
}
