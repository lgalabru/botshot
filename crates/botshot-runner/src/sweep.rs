//! The observations a model is qualified on.
//!
//! Fixed and model-independent: every entry is asked the same questions, in the same order, on
//! every run. The values are plausible but not a simulation. They sweep each field of
//! `TRADER_OBSERVATION_LAYOUT` across its range, including the ends (a full position, a margin
//! ratio of 1, the last step of a leg) and a few large price shocks, so that a model which
//! breaks on some part of the input space breaks here rather than in a match.

use botshot_proto::policy::{TRADER_OBSERVATION_LEN, TRADER_RETURN_LAGS};
use botshot_proto::reader::{
    READER_CONTEXT_LEN, READER_ROW_LEN, READER_TAPE_LEN, READER_TAPE_ROWS,
};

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

/// One reader call's inputs: the tape, the context. The file is whatever the call before gave.
pub(crate) struct ReaderInput {
    pub tape: Vec<f32>,
    pub context: [f32; READER_CONTEXT_LEN],
}

/// Calls in each reader qualification leg.
pub(crate) const READER_CALLS_PER_LEG: usize = 100;

/// The reader's qualification: three legs of 100 calls, the file starting from zeros in each.
/// Every field of `READER_ROW_LAYOUT` and `READER_CONTEXT_LAYOUT` is swept across its range:
/// empty tapes and full ones, every market and side, large and negative prices, the first and
/// last call of a phase, and a shock of ±3 times the usual range every 37th call.
pub(crate) fn reader_legs() -> Vec<Vec<ReaderInput>> {
    [0x5EED_0021u64, 0x5EED_0022, 0x5EED_0023]
        .into_iter()
        .enumerate()
        .map(|(leg, seed)| {
            let mut noise = Noise(seed);
            (0..READER_CALLS_PER_LEG)
                .map(|call| reader_input(&mut noise, leg, call))
                .collect()
        })
        .collect()
}

fn reader_input(noise: &mut Noise, leg: usize, call: usize) -> ReaderInput {
    let shock = if call % 37 == 36 { 3.0 } else { 1.0 };
    let rows = match call % 10 {
        0 => 0,
        9 => READER_TAPE_ROWS,
        _ => (noise.unit() * READER_TAPE_ROWS as f32) as usize,
    };
    let progress = call as f32 / (READER_CALLS_PER_LEG - 1) as f32;
    let mut tape = vec![0.0f32; READER_TAPE_LEN];
    for row in 0..rows {
        let r = &mut tape[row * READER_ROW_LEN..(row + 1) * READER_ROW_LEN];
        let fill = noise.unit() < 0.5;
        r[0] = 1.0;
        r[1] = if fill { 1.0 } else { 0.0 };
        r[2] = (noise.unit() * 6.0).floor().min(5.0);
        r[3] = if noise.unit() < 0.5 { 1.0 } else { -1.0 };
        r[4] = 20.0 * shock * noise.signed();
        r[5] = 3.0 * shock * noise.unit();
        r[6] = 10.0 * noise.unit();
        r[7] = (noise.unit() * 10_000.0).floor().min(9_999.0);
        r[8] = if fill { 0.0 } else { -1.0 };
        r[9] = if fill { 1.0 } else { noise.unit() };
        r[10] = progress;
    }
    let mut context = [0.0f32; READER_CONTEXT_LEN];
    context[0] = leg as f32;
    context[1] = 6.0;
    context[2] = 1.0 - progress;
    context[3] = if call == 0 { 0.0 } else { 3.0 * noise.unit() };
    context[4] = rows as f32;
    context[5] = if call % 10 == 9 { 300.0 * shock } else { 0.0 };
    context[6] = 0.0;
    context[7] = 1.0;
    context[8] = if leg == 0 { 0.0 } else { (call % 4) as f32 };
    context[9] = if call == 0 { 1.0 } else { 0.0 };
    for value in &mut context[10..16] {
        *value = 25.0 * shock * noise.signed();
    }
    ReaderInput { tape, context }
}

/// A triangle wave: 1.0 at whole numbers, −1.0 halfway between. Built from arithmetic alone so
/// the sweep is the same on every platform.
fn triangle(phase: f32) -> f32 {
    4.0 * (phase.rem_euclid(1.0) - 0.5).abs() - 1.0
}

/// xorshift64*: a few lines, no dependency, the same sequence everywhere.
pub(crate) struct Noise(pub u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in 0.0..1.0.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in −1.0..1.0.
    pub fn signed(&mut self) -> f32 {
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
