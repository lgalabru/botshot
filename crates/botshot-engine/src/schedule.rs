//! When turns open and when their decisions take effect (`docs/architecture.md`, section 6).
//!
//! Steps of a segment are numbered from 0. Run *r* (from 1) opens its turns
//! `(r − 1) × stagger` steps after run 1. A turn that opens at step *o* takes effect at step
//! *o + D*, however early its answer arrives, and stands until the next turn's decision takes
//! effect. The segment is long enough for every run to play every turn.

/// The three settings of the turn loop, plus the stagger and the number of turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnSchedule {
    /// Steps per turn, *K*.
    pub steps_per_turn: u32,
    /// Think steps, *D*: from a turn opening to its decision taking effect.
    pub think_steps: u32,
    /// Steps between one run's turn openings and the next run's.
    pub stagger: u32,
    /// Turns each run plays.
    pub turns: u32,
}

impl TurnSchedule {
    /// The turn (from 1) that run `run` (from 1) opens at `step`, if any.
    pub fn opens(&self, run: u32, step: u32) -> Option<u32> {
        let offset = self.offset(run);
        let since = step.checked_sub(offset)?;
        let k = self.steps_per_turn.max(1);
        (since % k == 0 && since / k < self.turns).then_some(since / k + 1)
    }

    /// The step at which a turn opened at `opened` takes effect.
    pub fn effect_step(&self, opened: u32) -> u32 {
        opened + self.think_steps
    }

    /// The step at which run `run` opens turn `turn` (both from 1).
    pub fn opening_step(&self, run: u32, turn: u32) -> u32 {
        self.offset(run) + (turn - 1) * self.steps_per_turn
    }

    /// Steps a segment needs so that every one of `runs` runs plays every turn in full.
    pub fn steps(&self, runs: u32) -> u32 {
        self.turns * self.steps_per_turn + runs.saturating_sub(1) * self.stagger
    }

    /// The turn run 1 is in at `step`, from 1, capped at the last: what the feed shows as the
    /// heat's turn.
    pub fn turn_at(&self, step: u32) -> u32 {
        (step / self.steps_per_turn.max(1) + 1).min(self.turns)
    }

    fn offset(&self, run: u32) -> u32 {
        run.saturating_sub(1) * self.stagger
    }

    /// Why this schedule cannot work, if it cannot. `deadline_ms` is the model deadline and
    /// `step_ms` the step period.
    pub fn check(&self, deadline_ms: u64, step_ms: u64) -> Result<(), String> {
        if self.think_steps >= self.steps_per_turn {
            return Err(format!(
                "think steps ({}) must be fewer than steps per turn ({}): a decision has to take effect before the next turn opens",
                self.think_steps, self.steps_per_turn
            ));
        }
        let think_ms = u64::from(self.think_steps) * step_ms;
        if deadline_ms > think_ms {
            return Err(format!(
                "the model deadline ({deadline_ms} ms) is longer than the think time ({} steps × {step_ms} ms = {think_ms} ms): an answer could arrive after the step it must take effect at",
                self.think_steps
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Fine Print starting values: K = 10, D = 4, stagger 2.
    fn show() -> TurnSchedule {
        TurnSchedule {
            steps_per_turn: 10,
            think_steps: 4,
            stagger: 2,
            turns: 60,
        }
    }

    #[test]
    fn run_one_opens_every_k_steps_from_zero() {
        let schedule = show();
        assert_eq!(schedule.opens(1, 0), Some(1));
        assert_eq!(schedule.opens(1, 10), Some(2));
        assert_eq!(schedule.opens(1, 590), Some(60));
        for step in [1, 4, 9, 11, 600] {
            assert_eq!(schedule.opens(1, step), None, "step {step}");
        }
    }

    #[test]
    fn later_runs_are_staggered_by_two_steps_each() {
        let schedule = show();
        assert_eq!(schedule.opens(2, 0), None);
        assert_eq!(schedule.opens(2, 2), Some(1));
        assert_eq!(schedule.opens(3, 4), Some(1));
        assert_eq!(schedule.opens(3, 14), Some(2));
        assert_eq!(schedule.opening_step(3, 2), 14);
    }

    #[test]
    fn a_decision_takes_effect_d_steps_after_its_turn_opens() {
        let schedule = show();
        assert_eq!(schedule.effect_step(0), 4);
        assert_eq!(schedule.effect_step(schedule.opening_step(2, 5)), 46);
    }

    #[test]
    fn every_run_plays_every_turn_within_the_segment() {
        let schedule = show();
        let runs = 5;
        let steps = schedule.steps(runs);
        assert_eq!(steps, 608);
        for run in 1..=runs {
            let turns = (0..steps)
                .filter(|s| schedule.opens(run, *s).is_some())
                .count();
            assert_eq!(turns, 60, "run {run}");
            let last = schedule.opening_step(run, 60);
            assert!(schedule.effect_step(last) < steps);
        }
    }

    #[test]
    fn a_deadline_past_the_think_time_is_refused() {
        let schedule = show();
        assert!(schedule.check(5000, 1500).is_ok());
        assert!(schedule.check(6000, 1500).is_ok(), "exactly the think time");
        let error = schedule.check(6001, 1500).unwrap_err();
        assert!(error.contains("longer than the think time"), "{error}");
        let mut slow = show();
        slow.think_steps = 10;
        assert!(slow.check(1000, 1500).unwrap_err().contains("fewer than"));
    }

    #[test]
    fn the_shown_turn_follows_run_one() {
        let schedule = show();
        assert_eq!(schedule.turn_at(0), 1);
        assert_eq!(schedule.turn_at(19), 2);
        assert_eq!(schedule.turn_at(605), 60);
    }
}
