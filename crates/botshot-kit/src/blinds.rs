//! A level that rises on the show clock (`docs/platform.md`, section 9): blinds that double,
//! antes that grow, a fee that climbs. Levels can be brought forward, as when Table Stakes lets
//! the crowd pay to speed the clock up.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindClock {
    /// The value at level 0.
    pub start: i64,
    /// Each level is the previous one times this: 2 doubles.
    pub multiplier: f64,
    /// How long a level lasts on the show clock, in milliseconds. At least 1.
    pub level_ms: u64,
    /// The highest level; the clock stays there once it arrives. `None` rises without end
    /// (values saturate at `i64::MAX`).
    pub top_level: Option<u32>,
    /// Show-clock time brought forward by [`BlindClock::advance`].
    #[serde(default)]
    pub advanced_ms: u64,
}

impl BlindClock {
    pub fn new(start: i64, multiplier: f64, level_ms: u64, top_level: Option<u32>) -> Self {
        Self {
            start,
            multiplier,
            level_ms: level_ms.max(1),
            top_level,
            advanced_ms: 0,
        }
    }

    /// The clock as the levels see it: the show clock plus whatever was brought forward.
    fn effective(&self, clock_ms: u64) -> u64 {
        clock_ms.saturating_add(self.advanced_ms)
    }

    /// The level in force at `clock_ms`, from 0.
    pub fn level_at(&self, clock_ms: u64) -> u32 {
        let level = self.effective(clock_ms) / self.level_ms.max(1);
        let level = u32::try_from(level).unwrap_or(u32::MAX);
        match self.top_level {
            Some(top) => level.min(top),
            None => level,
        }
    }

    /// The value at a level: `start × multiplier^level`, rounded to a whole number.
    pub fn value_of(&self, level: u32) -> i64 {
        let value = self.start as f64 * self.multiplier.powi(level.min(i32::MAX as u32) as i32);
        if value.is_nan() {
            self.start
        } else if value >= i64::MAX as f64 {
            i64::MAX
        } else if value <= i64::MIN as f64 {
            i64::MIN
        } else {
            value.round() as i64
        }
    }

    pub fn value_at(&self, clock_ms: u64) -> i64 {
        self.value_of(self.level_at(clock_ms))
    }

    /// Milliseconds until the next level; `None` at the top level.
    pub fn ends_in_ms(&self, clock_ms: u64) -> Option<u64> {
        let level = self.level_at(clock_ms);
        if self.top_level.is_some_and(|top| level >= top) {
            return None;
        }
        let into = self.effective(clock_ms) % self.level_ms.max(1);
        Some(self.level_ms.max(1) - into)
    }

    /// Brings later levels forward by `by_ms` from now on.
    pub fn advance(&mut self, by_ms: u64) {
        self.advanced_ms = self.advanced_ms.saturating_add(by_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_double_on_the_clock() {
        let clock = BlindClock::new(10, 2.0, 60_000, None);
        assert_eq!(clock.level_at(0), 0);
        assert_eq!(clock.value_at(0), 10);
        assert_eq!(clock.ends_in_ms(0), Some(60_000));
        assert_eq!(clock.level_at(59_999), 0);
        assert_eq!(clock.ends_in_ms(59_999), Some(1));
        assert_eq!(clock.level_at(60_000), 1);
        assert_eq!(clock.value_at(60_000), 20);
        assert_eq!(clock.value_at(4 * 60_000 + 5), 160);
        assert_eq!(
            clock.value_at(u64::MAX),
            i64::MAX,
            "saturates rather than wrapping"
        );
    }

    #[test]
    fn the_top_level_holds() {
        let clock = BlindClock::new(25, 1.5, 1000, Some(3));
        assert_eq!(clock.value_of(1), 38, "37.5 rounds to 38");
        assert_eq!(clock.level_at(10_000), 3);
        assert_eq!(clock.value_at(10_000), clock.value_of(3));
        assert_eq!(clock.ends_in_ms(2_500), Some(500));
        assert_eq!(clock.ends_in_ms(3_000), None);
    }

    #[test]
    fn advancing_brings_levels_forward() {
        let mut clock = BlindClock::new(10, 2.0, 60_000, Some(5));
        clock.advance(45_000);
        assert_eq!(clock.level_at(0), 0);
        assert_eq!(clock.ends_in_ms(0), Some(15_000));
        assert_eq!(clock.level_at(15_000), 1);
        clock.advance(60_000);
        assert_eq!(clock.level_at(15_000), 2);
        assert_eq!(clock.value_at(15_000), 40);
        let text = serde_json::to_string(&clock).unwrap();
        assert_eq!(serde_json::from_str::<BlindClock>(&text).unwrap(), clock);
    }
}
