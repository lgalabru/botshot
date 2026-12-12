//! The five scenarios: what each is called, and the script its price path follows.
//!
//! A scenario's script is an *anchor*, a piecewise-linear level drawn from the seed, plus the
//! volatility of the noise around it. Every distance along the script is a share of the session's
//! length, so a 50-step session and a 5,000-step one have the same shape.

use botshot_proto::arena::ScenarioInfo;

use crate::rng::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scenario {
    Trend,
    Range,
    Shock,
    Squeeze,
    Whipsaw,
}

/// The noise around the anchor: per-step volatility, and how much of the deviation from the
/// anchor decays each step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Regime {
    pub(crate) sigma: f64,
    pub(crate) theta: f64,
}

/// A scenario's script for one seed and length.
pub(crate) struct Plan {
    /// `(step, level)` points, sorted by step. The level is relative to the start price.
    anchor: Vec<(f64, f64)>,
    calm: Regime,
    /// The regime from a step on, for the scenarios whose volatility changes.
    later: Option<(u32, Regime)>,
}

impl Plan {
    /// The anchor level at a step. Two points at the same step make a gap: the later one wins.
    pub(crate) fn anchor(&self, step: u32) -> f64 {
        let x = f64::from(step);
        let first = self.anchor[0];
        if x <= first.0 {
            return first.1;
        }
        for pair in self.anchor.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            if x <= x1 {
                if x1 <= x0 {
                    return y1;
                }
                return y0 + (x - x0) / (x1 - x0) * (y1 - y0);
            }
        }
        self.anchor[self.anchor.len() - 1].1
    }

    /// The noise regime for the move into a step.
    pub(crate) fn regime(&self, step: u32) -> Regime {
        match self.later {
            Some((from, regime)) if step >= from => regime,
            _ => self.calm,
        }
    }
}

impl Scenario {
    pub(crate) const ALL: [Self; 5] = [
        Self::Trend,
        Self::Range,
        Self::Shock,
        Self::Squeeze,
        Self::Whipsaw,
    ];

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Trend => "trend",
            Self::Range => "range",
            Self::Shock => "shock",
            Self::Squeeze => "squeeze",
            Self::Whipsaw => "whipsaw",
        }
    }

    pub(crate) fn has_margin(self) -> bool {
        matches!(self, Self::Squeeze | Self::Whipsaw)
    }

    pub(crate) fn info(self) -> ScenarioInfo {
        let (label, description) = match self {
            Self::Trend => (
                "Trend",
                "A persistent drift of 8 to 15% over the session, up or down, with pullbacks \
                 along the way. No margin.",
            ),
            Self::Range => (
                "Range",
                "Mean-reverting around the starting price, rarely more than 2% away. No margin.",
            ),
            Self::Shock => (
                "Shock",
                "Calm, then a gap of 4 to 8% between 30% and 60% of the way through, then high \
                 volatility. No margin.",
            ),
            Self::Squeeze => (
                "Squeeze",
                "A slow grind of 2.5 to 4% one way, then a violent reversal of 15 to 22% over 4% \
                 of the session. Trades on margin; accounts can be liquidated.",
            ),
            Self::Whipsaw => (
                "Whipsaw",
                "Swings of 6 to 12% from one turning point to the next, both ways, about ten \
                 times a session. Trades on margin; accounts can be liquidated.",
            ),
        };
        ScenarioInfo {
            id: self.id().into(),
            label: label.into(),
            description: description.into(),
            max_steps: None,
            fixed_steps: false,
            has_margin: self.has_margin(),
        }
    }

    /// The script for one seed and length. `steps` is at least 1.
    pub(crate) fn plan(self, seed: u64, steps: u32) -> Plan {
        let mut rng = Rng::new(seed, &format!("{}/shape", self.id()));
        let n = f64::from(steps);
        match self {
            Self::Trend => trend(&mut rng, n),
            Self::Range => Plan {
                anchor: vec![(0.0, 1.0)],
                calm: Regime {
                    sigma: 0.0012,
                    theta: 0.03,
                },
                later: None,
            },
            Self::Shock => {
                let direction = rng.sign();
                let gap_step = pick_step(&mut rng, steps, 30, 60);
                let level = 1.0 + direction * rng.range(0.04, 0.08);
                let at = f64::from(gap_step);
                Plan {
                    anchor: vec![(0.0, 1.0), (at - 1.0, 1.0), (at, level)],
                    calm: Regime {
                        sigma: 0.0004,
                        theta: 0.05,
                    },
                    // The gap step itself keeps the calm noise, so the gap is the scripted size.
                    later: Some((
                        gap_step + 1,
                        Regime {
                            sigma: 0.0030,
                            theta: 0.05,
                        },
                    )),
                }
            }
            Self::Squeeze => {
                let direction = rng.sign();
                let grind = rng.range(0.025, 0.04);
                let reversal = rng.range(0.15, 0.22);
                let start = pick_step(&mut rng, steps, 45, 75);
                let length = (u64::from(steps) * 4).div_ceil(100).max(1) as f64;
                let peak = 1.0 + direction * grind;
                let at = f64::from(start);
                Plan {
                    anchor: vec![
                        (0.0, 1.0),
                        (at, peak),
                        (at + length, peak * (1.0 - direction * reversal)),
                    ],
                    calm: Regime {
                        sigma: 0.0006,
                        theta: 0.05,
                    },
                    later: Some((
                        start + 1,
                        Regime {
                            sigma: 0.0025,
                            theta: 0.05,
                        },
                    )),
                }
            }
            Self::Whipsaw => {
                let mut direction = rng.sign();
                let mut anchor = vec![(0.0, 1.0)];
                let mut x = 0.0;
                while x < n {
                    x += (rng.range(0.06, 0.14) * n).max(1.0);
                    anchor.push((x, 1.0 + direction * rng.range(0.03, 0.06)));
                    direction = -direction;
                }
                Plan {
                    anchor,
                    calm: Regime {
                        sigma: 0.0015,
                        theta: 0.05,
                    },
                    later: None,
                }
            }
        }
    }
}

/// Four impulses in the trend's direction separated by three pullbacks, scaled so the net move
/// is the drawn total.
fn trend(rng: &mut Rng, n: f64) -> Plan {
    let direction = rng.sign();
    let total = rng.range(0.08, 0.15);
    // (duration weight, signed move in units of the scale below)
    let mut legs = Vec::with_capacity(7);
    let mut last_impulse = 0.0;
    for leg in 0..7 {
        if leg % 2 == 0 {
            last_impulse = rng.range(0.7, 1.3);
            legs.push((rng.range(1.0, 1.6), last_impulse));
        } else {
            legs.push((rng.range(0.35, 0.6), -last_impulse * rng.range(0.35, 0.6)));
        }
    }
    let net: f64 = legs.iter().map(|leg| leg.1).sum();
    let duration: f64 = legs.iter().map(|leg| leg.0).sum();
    let mut anchor = vec![(0.0, 1.0)];
    let (mut x, mut level) = (0.0, 1.0);
    for (weight, moved) in legs {
        x += weight / duration * n;
        level += direction * moved / net * total;
        anchor.push((x, level));
    }
    Plan {
        anchor,
        calm: Regime {
            sigma: 0.0008,
            theta: 0.05,
        },
        later: None,
    }
}

/// A step between `lo_pct` and `hi_pct` percent of the way through, never step 0.
fn pick_step(rng: &mut Rng, steps: u32, lo_pct: u64, hi_pct: u64) -> u32 {
    let steps = u64::from(steps);
    let lo = (steps * lo_pct).div_ceil(100).max(1);
    let hi = (steps * hi_pct / 100).max(lo);
    (lo + rng.below(hi - lo + 1)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_unknown_ids_are_refused() {
        for scenario in Scenario::ALL {
            assert_eq!(Scenario::from_id(scenario.id()), Some(scenario));
        }
        assert_eq!(Scenario::from_id("TREND"), None);
        assert_eq!(Scenario::from_id(""), None);
    }

    #[test]
    fn anchor_interpolates_and_a_repeated_step_is_a_gap() {
        let plan = Plan {
            anchor: vec![(0.0, 1.0), (4.0, 1.0), (5.0, 1.1), (5.0, 1.2), (10.0, 1.0)],
            calm: Regime {
                sigma: 0.0,
                theta: 0.0,
            },
            later: None,
        };
        assert_eq!(plan.anchor(0), 1.0);
        assert_eq!(plan.anchor(4), 1.0);
        assert_eq!(plan.anchor(5), 1.1);
        assert!((plan.anchor(6) - 1.16).abs() < 1e-12);
        assert_eq!(plan.anchor(10), 1.0);
        assert_eq!(plan.anchor(99), 1.0);
    }

    #[test]
    fn picked_steps_stay_inside_the_window_at_every_length() {
        let mut rng = Rng::new(3, "test");
        for steps in [1, 2, 3, 7, 600, 100_000] {
            for _ in 0..200 {
                let step = pick_step(&mut rng, steps, 30, 60);
                assert!(step >= 1 && step <= steps.max(1), "{step} of {steps}");
                if steps >= 10 {
                    assert!(u64::from(step) * 100 >= u64::from(steps) * 30);
                    assert!(u64::from(step) * 100 <= u64::from(steps) * 60);
                }
            }
        }
    }

    #[test]
    fn a_trend_plan_ends_at_its_drawn_total() {
        for seed in 0..100 {
            let plan = Scenario::Trend.plan(seed, 600);
            let end = plan.anchor(600) - 1.0;
            assert!((0.08..0.15).contains(&end.abs()), "seed {seed}: {end}");
        }
    }
}
