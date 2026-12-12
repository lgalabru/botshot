//! Fair value: a seeded process that order flow never touches.
//!
//! Each market draws exactly one normal per step from its own stream, whatever the regime, so a
//! regime change shifts no later draw. With the seed, the state now and the schedule, any future
//! value can be re-derived by running a copy forward, which is what `peek_fair` does.

use crate::config::{Event, FairRegime};
use crate::rng::Rng;

/// The largest one-step move the multiplicative factor may make, either way.
const FACTOR_MIN: f64 = 0.5;
const FACTOR_MAX: f64 = 2.0;

#[derive(Clone, Debug)]
pub(crate) struct FairState {
    pub(crate) value: f64,
    regime: FairRegime,
    anchor: f64,
    rng: Rng,
}

impl FairState {
    pub(crate) fn new(value: f64, regime: FairRegime, rng: Rng) -> Self {
        Self {
            value,
            regime,
            anchor: regime.anchor.unwrap_or(value),
            rng,
        }
    }

    /// Moves one step, then applies that step's events in order. `floor` keeps the value at or
    /// above one tick.
    pub(crate) fn advance(&mut self, events: &[Event], floor: f64) {
        let z = self.rng.normal();
        let r = self.regime;
        let factor = (1.0 + r.drift + r.volatility * z).clamp(FACTOR_MIN, FACTOR_MAX);
        let mut v = self.value * factor;
        v += r.reversion * (self.anchor - v);
        for event in events {
            match event {
                Event::Jump { fraction } => v *= 1.0 + fraction,
                Event::SetFair { value } => v = *value,
                Event::Regime { regime } => {
                    self.regime = *regime;
                    self.anchor = regime.anchor.unwrap_or(v);
                }
                _ => {}
            }
        }
        self.value = v.max(floor);
    }

    /// Fixes the value, as settlement does; the process stops moving it.
    pub(crate) fn pin(&mut self, value: f64) {
        self.value = value;
    }
}
