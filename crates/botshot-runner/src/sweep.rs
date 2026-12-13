//! The observations a model is qualified on.
//!
//! Fixed and model-independent: every entry is asked the same questions, in the same order, on
//! every run. The values are plausible but not a simulation. They sweep each field of
//! `TRADER_OBSERVATION_LAYOUT` across its range, including the ends (a full position, a margin
//! ratio of 1, the last step of a leg) and a few large price shocks, so that a model which
//! breaks on some part of the input space breaks here rather than in a match.

use botshot_proto::policy::{TRADER_OBSERVATION_LEN, TRADER_RETURN_LAGS};

/// Steps in each qualification leg.
pub(crate) const STEPS_PER_LEG: usize = 150;

/// The qualification legs. The runner resets the model's state before each.
pub(crate) fn legs() -> Vec<Vec<[f32; TRADER_OBSERVATION_LEN]>> {
    vec![leg(0x5EED_0001, 0.0, false), leg(0x5EED_0002, 0.5, true)]
}

fn leg(seed: u64, phase: f32, starts_short: bool) -> Vec<[f32; TRADER_OBSERVATION_LEN]> {
    let mut noise = Noise(seed);
    let mut returns = [0.0f32; TRADER_RETURN_LAGS];
    let last = (STEPS_PER_LEG - 1) as f32;
    (0..STEPS_PER_LEG)
        .map(|step| {
            let progress = step as f32 / last;
            let mut observation = [0.0f32; TRADER_OBSERVATION_LEN];

            observation[0] = 1.0 - progress;

            // A one-step return in percent: mostly small, with a shock every 37 steps.
            let shock = if step % 37 == 36 {
                if noise.unit() < 0.5 { -3.0 } else { 3.0 }
            } else {
                0.0
            };
            returns.rotate_right(1);
            returns[0] = 0.4 * noise.signed() + shock;
            // Before there is history the lags are 0.0, as in a match.
            for (lag, value) in returns.iter().enumerate().take(step + 1) {
                observation[1 + lag] = *value;
            }

            observation[17] = 0.01 + 0.3 * noise.unit();
            observation[18] = noise.signed();

            // Swings through the whole range and sits at both limits for a while.
            let swing = (1.25 * triangle(progress * 2.0 + phase)).clamp(-1.0, 1.0);
            let position = if starts_short { -swing } else { swing };
            observation[19] = position;

            let equity = 1.0 + 0.3 * triangle(progress * 1.5 + phase + 0.25);
            observation[20] = equity;
            // Rises toward 1.0 across the leg, scaled by how much is held: 0.0 when flat.
            observation[21] = (position.abs() * (progress + 0.1 * noise.signed())).clamp(0.0, 1.0);
            observation[22] = equity - 1.0;
            observation[23] = if position.abs() < 0.1 { 1.0 } else { 0.0 };
            observation
        })
        .collect()
}

/// The qualification legs for a layout the runner knows nothing about: `len` numbers a call,
/// the same size as the Trader's set. Each field wanders across −1..1 on its own phase, every
/// 37th call is a shock of ±3 on every field, every 50th is all zeros, and the last call of a leg
/// is all ones.
pub(crate) fn generic_legs(len: usize) -> Vec<Vec<Vec<f32>>> {
    [0x5EED_0011u64, 0x5EED_0012]
        .into_iter()
        .map(|seed| {
            let mut noise = Noise(seed);
            let last = (STEPS_PER_LEG - 1) as f32;
            (0..STEPS_PER_LEG)
                .map(|step| {
                    if step == STEPS_PER_LEG - 1 {
                        return vec![1.0; len];
                    }
                    if step % 50 == 49 {
                        return vec![0.0; len];
                    }
                    let progress = step as f32 / last;
                    let shock = step % 37 == 36;
                    (0..len)
                        .map(|field| {
                            if shock {
                                if noise.unit() < 0.5 { -3.0 } else { 3.0 }
                            } else {
                                let phase = progress * 2.0 + field as f32 / len as f32;
                                0.7 * triangle(phase) + 0.3 * noise.signed()
                            }
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

/// A triangle wave: 1.0 at whole numbers, −1.0 halfway between. Built from arithmetic alone so
/// the sweep is the same on every platform.
fn triangle(phase: f32) -> f32 {
    4.0 * (phase.rem_euclid(1.0) - 0.5).abs() - 1.0
}

/// xorshift64*: a few lines, no dependency, the same sequence everywhere.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in 0.0..1.0.
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in −1.0..1.0.
    fn signed(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sweep_is_fixed() {
        assert_eq!(legs(), legs());
        assert_eq!(legs().iter().map(Vec::len).sum::<usize>(), 300);
    }

    #[test]
    fn the_generic_sweep_is_fixed_and_the_size_of_the_traders() {
        let legs = generic_legs(32);
        assert_eq!(legs, generic_legs(32));
        assert_eq!(legs.iter().map(Vec::len).sum::<usize>(), 300);
        let all: Vec<&Vec<f32>> = legs.iter().flatten().collect();
        let values: Vec<f32> = all.iter().flat_map(|o| o.iter().copied()).collect();
        assert!(all.iter().all(|o| o.len() == 32));
        assert!(values.iter().all(|v| v.is_finite() && v.abs() <= 3.0));
        assert!(all.iter().any(|o| o.iter().all(|v| *v == 0.0)), "zeros");
        assert!(
            all.iter().any(|o| o.iter().all(|v| v.abs() == 3.0)),
            "a shock"
        );
        assert!(values.iter().any(|v| *v < -0.9) && values.iter().any(|v| *v > 0.9));
    }

    #[test]
    fn every_field_stays_in_its_published_range() {
        for observation in legs().iter().flatten() {
            assert!(observation.iter().all(|v| v.is_finite()));
            assert!((0.0..=1.0).contains(&observation[0]));
            assert!((-1.0..=1.0).contains(&observation[18]));
            assert!((-1.0..=1.0).contains(&observation[19]));
            assert!(observation[20] > 0.0);
            assert!((0.0..=1.0).contains(&observation[21]));
            assert!(observation[23] == 0.0 || observation[23] == 1.0);
        }
    }

    #[test]
    fn the_sweep_reaches_the_ends_of_each_range() {
        let all: Vec<_> = legs().into_iter().flatten().collect();
        let reaches =
            |index: usize, value: f32| all.iter().any(|o| (o[index] - value).abs() < 0.02);
        assert!(reaches(0, 1.0) && reaches(0, 0.0), "time_left");
        assert!(
            reaches(19, 1.0) && reaches(19, -1.0) && reaches(19, 0.0),
            "position"
        );
        assert!(reaches(21, 0.0) && reaches(21, 1.0), "margin_ratio");
        assert!(all.iter().any(|o| o[1].abs() > 2.5), "a price shock");
        assert!(reaches(23, 1.0) && reaches(23, 0.0), "idle_charge");
    }
}
