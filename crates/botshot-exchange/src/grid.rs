//! Integer grids for prices, sizes and cash.
//!
//! Inside the exchange a price is a whole number of ticks, a size a whole number of lots and
//! cash a whole number of cash units (one hundred-millionth of a currency unit). Conversion to
//! `f64` happens only at the boundary, so matching, positions and cash are exact.

/// Cash units per currency unit. Cash is held as `i128` units of `1 / CASH_SCALE`.
pub(crate) const CASH_SCALE: f64 = 1e8;

/// How far from a whole number of grid steps a boundary value may be and still count as on the
/// grid. It absorbs the rounding of decimal fractions such as `0.07 / 0.01`.
const ON_GRID: f64 = 1e-6;

/// The largest number of steps the exchange accepts, so products of prices and sizes stay far
/// inside `i128`.
const MAX_STEPS: f64 = 1e15;

/// A grid of equally spaced values starting at zero.
///
/// A step whose inverse is a whole number (0.01, 0.001) is kept as that whole number and values
/// are divided by it, which IEEE 754 rounds correctly: 7 ticks of 0.01 then read back as exactly
/// `0.07`, not `0.07000000000000001`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grid {
    PerUnit(f64),
    Step(f64),
}

impl Grid {
    pub(crate) fn new(step: f64) -> Option<Self> {
        if !(step.is_finite() && step > 0.0) {
            return None;
        }
        let inverse = 1.0 / step;
        if inverse >= 1.0 && (inverse - inverse.round()).abs() <= 1e-9 * inverse {
            Some(Self::PerUnit(inverse.round()))
        } else {
            Some(Self::Step(step))
        }
    }

    pub(crate) fn step(self) -> f64 {
        match self {
            Self::PerUnit(k) => 1.0 / k,
            Self::Step(s) => s,
        }
    }

    fn steps(self, x: f64) -> f64 {
        match self {
            Self::PerUnit(k) => x * k,
            Self::Step(s) => x / s,
        }
    }

    pub(crate) fn value(self, n: i64) -> f64 {
        match self {
            Self::PerUnit(k) => n as f64 / k,
            Self::Step(s) => n as f64 * s,
        }
    }

    /// The exact number of steps in `x`, or `None` when `x` is off the grid or out of range.
    pub(crate) fn exact(self, x: f64) -> Option<i64> {
        let n = self.steps(x);
        let r = n.round();
        (r.is_finite() && r.abs() <= MAX_STEPS && (n - r).abs() <= ON_GRID).then_some(r as i64)
    }

    pub(crate) fn round(self, x: f64) -> i64 {
        clamp_steps(self.steps(x).round())
    }

    /// Rounds down, treating a value within `ON_GRID` of a step as on it.
    pub(crate) fn floor(self, x: f64) -> i64 {
        clamp_steps((self.steps(x) + ON_GRID).floor())
    }

    pub(crate) fn ceil(self, x: f64) -> i64 {
        clamp_steps((self.steps(x) - ON_GRID).ceil())
    }
}

fn clamp_steps(x: f64) -> i64 {
    if x.is_nan() {
        0
    } else {
        x.clamp(-MAX_STEPS, MAX_STEPS) as i64
    }
}

pub(crate) fn cash_to_f64(units: i128) -> f64 {
    units as f64 / CASH_SCALE
}

pub(crate) fn cash_from_f64(x: f64) -> i128 {
    (x * CASH_SCALE).round() as i128
}

/// The cash units in one tick times one lot, when that is a whole number of at least one.
pub(crate) fn cash_per_tick_lot(price: Grid, size: Grid) -> Option<i128> {
    let x = price.step() * size.step() * CASH_SCALE;
    let r = x.round();
    (r >= 1.0 && (x - r).abs() <= 1e-6 * r.max(1.0)).then_some(r as i128)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_steps_read_back_exactly() {
        let g = Grid::new(0.01).unwrap();
        assert_eq!(g, Grid::PerUnit(100.0));
        assert_eq!(g.value(7), 0.07);
        assert_eq!(g.exact(0.07), Some(7));
        assert_eq!(g.exact(0.075), None);
        assert_eq!(g.floor(99.99), 9999);
        assert_eq!(g.ceil(99.99), 9999);
        let five = Grid::new(5.0).unwrap();
        assert_eq!(five, Grid::Step(5.0));
        assert_eq!(five.exact(35.0), Some(7));
        assert_eq!(five.value(7), 35.0);
    }

    #[test]
    fn tick_times_lot_must_be_whole_cash_units() {
        let p = Grid::new(0.01).unwrap();
        assert_eq!(cash_per_tick_lot(p, Grid::new(0.01).unwrap()), Some(10_000));
        assert_eq!(cash_per_tick_lot(p, Grid::new(1e-7).unwrap()), None);
    }
}
