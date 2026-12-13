//! The bracket: its size, the seeds and byes, the standard positions, how a winner moves on,
//! and how a spectator's bracket entry is checked and scored.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::settings::Seeding;

/// How a match was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DecidedBy {
    Knockout,
    DoubleKnockout,
    Equity,
    Tiebreak,
    Walkover,
    Bye,
    Disqualified,
}

impl DecidedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Knockout => "knockout",
            Self::DoubleKnockout => "double_knockout",
            Self::Equity => "equity",
            Self::Tiebreak => "tiebreak",
            Self::Walkover => "walkover",
            Self::Bye => "bye",
            Self::Disqualified => "disqualified",
        }
    }

    /// Whether the match's picks are refunded rather than paid.
    pub fn refunds_picks(self) -> bool {
        matches!(self, Self::Walkover | Self::Bye | Self::Disqualified)
    }

    pub const ALL: [DecidedBy; 7] = [
        Self::Knockout,
        Self::DoubleKnockout,
        Self::Equity,
        Self::Tiebreak,
        Self::Walkover,
        Self::Bye,
        Self::Disqualified,
    ];
}

/// One match of the bracket. Corner `a` is the better seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Slot {
    pub a: Option<String>,
    pub b: Option<String>,
    pub winner: Option<String>,
    pub by: Option<DecidedBy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Bracket {
    pub size: usize,
    pub seeding: String,
    /// The seat by seed, seed 1 first; `None` a bye.
    pub seeds: Vec<Option<String>>,
    /// Round 1 first; round `r` has `size / 2^r` matches.
    pub rounds: Vec<Vec<Slot>>,
}

/// The next power of two at or above `seats`, at least 2.
pub(crate) fn size_for(seats: usize) -> usize {
    seats.max(2).next_power_of_two()
}

/// The standard order of seeds down a bracket of `n`: 1 meets `n` first, and 1 and 2 can meet
/// only in the final.
pub(crate) fn positions(n: usize) -> Vec<usize> {
    let mut order = vec![1];
    while order.len() < n {
        let m = order.len() * 2;
        order = order.iter().flat_map(|&s| [s, m + 1 - s]).collect();
    }
    order
}

impl Bracket {
    /// A bracket for seats in seed order (seed 1 first). The top `n − seats` seeds get byes.
    pub fn draw(seats: &[String], seeding: Seeding) -> Self {
        let size = size_for(seats.len());
        let seeds: Vec<Option<String>> = (0..size).map(|i| seats.get(i).cloned()).collect();
        let order = positions(size);
        let first: Vec<Slot> = order
            .chunks(2)
            .map(|pair| {
                let (x, y) = (pair[0].min(pair[1]), pair[0].max(pair[1]));
                let a = seeds[x - 1].clone();
                let b = seeds[y - 1].clone();
                Slot {
                    a,
                    b,
                    winner: None,
                    by: None,
                }
            })
            .collect();
        let mut rounds = vec![first];
        let mut matches = size / 2;
        while matches > 1 {
            matches /= 2;
            rounds.push(
                (0..matches)
                    .map(|_| Slot {
                        a: None,
                        b: None,
                        winner: None,
                        by: None,
                    })
                    .collect(),
            );
        }
        Self {
            size,
            seeding: seeding.as_str().into(),
            seeds,
            rounds,
        }
    }

    pub fn round_count(&self) -> usize {
        self.rounds.len()
    }

    /// A seat's seed, 1 the best.
    pub fn seed_of(&self, seat: &str) -> Option<usize> {
        self.seeds
            .iter()
            .position(|s| s.as_deref() == Some(seat))
            .map(|i| i + 1)
    }

    pub fn byes(&self) -> Vec<String> {
        self.rounds[0]
            .iter()
            .filter(|slot| slot.a.is_none() || slot.b.is_none())
            .filter_map(|slot| slot.a.clone().or(slot.b.clone()))
            .collect()
    }

    /// Records a match's winner and moves it into the next round, where the better seed takes
    /// corner `a`.
    pub fn decide(&mut self, round: usize, index: usize, winner: &str, by: DecidedBy) {
        let slot = &mut self.rounds[round][index];
        slot.winner = Some(winner.to_string());
        slot.by = Some(by);
        if round + 1 >= self.rounds.len() {
            return;
        }
        let next = &self.rounds[round + 1][index / 2];
        let other = next.a.clone().or(next.b.clone());
        let better = other
            .as_deref()
            .is_none_or(|o| self.seed_of(winner) < self.seed_of(o));
        let next = &mut self.rounds[round + 1][index / 2];
        if better {
            next.a = Some(winner.to_string());
            next.b = other;
        } else {
            next.a = other;
            next.b = Some(winner.to_string());
        }
    }

    pub fn champion(&self) -> Option<String> {
        self.rounds.last()?.first()?.winner.clone()
    }

    /// The number of picks a full bracket entry holds: one per match.
    pub fn entry_len(&self) -> usize {
        self.size - 1
    }

    /// Where round `r`'s (from 0) picks start in an entry.
    fn offset(&self, round: usize) -> usize {
        (0..round).map(|r| self.rounds[r].len()).sum()
    }

    /// Checks an entry: its length, every seat known, and each pick one of its match's two
    /// feeders (a bye's seat feeds itself).
    pub fn check_entry(&self, picks: &[String]) -> Result<(), String> {
        if picks.len() != self.entry_len() {
            return Err(format!(
                "A bracket of {} needs {} picks, match order, round by round; {} came",
                self.size,
                self.entry_len(),
                picks.len()
            ));
        }
        for pick in picks {
            if self.seed_of(pick).is_none() {
                return Err(format!("{pick:?} is not a seat in the bracket"));
            }
        }
        for (round, slots) in self.rounds.iter().enumerate() {
            for (k, slot) in slots.iter().enumerate() {
                let pick = &picks[self.offset(round) + k];
                let feeders: Vec<&str> = if round == 0 {
                    [slot.a.as_deref(), slot.b.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect()
                } else {
                    let before = self.offset(round - 1);
                    vec![
                        picks[before + 2 * k].as_str(),
                        picks[before + 2 * k + 1].as_str(),
                    ]
                };
                if !feeders.contains(&pick.as_str()) {
                    return Err(format!(
                        "round {} match {}: {pick:?} is not one of {}",
                        round + 1,
                        k + 1,
                        feeders.join(" and ")
                    ));
                }
            }
        }
        Ok(())
    }

    /// An entry's points so far and the most it can still reach: a right round-`r` pick scores
    /// `2^(r−1)`.
    pub fn score(&self, picks: &[String]) -> (i64, i64) {
        let mut points = 0;
        let mut max = 0;
        let lost: Vec<&str> = self
            .rounds
            .iter()
            .flatten()
            .filter_map(|slot| {
                let winner = slot.winner.as_deref()?;
                [slot.a.as_deref(), slot.b.as_deref()]
                    .into_iter()
                    .flatten()
                    .find(|s| *s != winner)
            })
            .collect();
        for (round, slots) in self.rounds.iter().enumerate() {
            let worth = 1i64 << round;
            for (k, slot) in slots.iter().enumerate() {
                let Some(pick) = picks.get(self.offset(round) + k) else {
                    continue;
                };
                match &slot.winner {
                    Some(winner) if winner == pick => {
                        points += worth;
                        max += worth;
                    }
                    Some(_) => {}
                    None if !lost.contains(&pick.as_str()) => max += worth,
                    None => {}
                }
            }
        }
        (points, max)
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// The bracket as the live document shows it.
    pub fn public(&self) -> Value {
        let rounds: Vec<Value> = self
            .rounds
            .iter()
            .enumerate()
            .map(|(r, slots)| {
                let matches: Vec<Value> = slots
                    .iter()
                    .enumerate()
                    .map(|(k, s)| {
                        json!({"match": k + 1, "a": s.a, "b": s.b, "winner": s.winner,
                               "by": s.by.map(DecidedBy::as_str)})
                    })
                    .collect();
                json!({"round": r + 1, "matches": matches})
            })
            .collect();
        json!({"size": self.size, "seeds": self.seeds, "rounds": rounds})
    }
}

/// The name of round `round` (from 1) of `rounds`.
pub(crate) fn round_label(round: usize, rounds: usize) -> String {
    match rounds.saturating_sub(round) {
        0 => "Final".into(),
        1 => "Semi-finals".into(),
        2 => "Quarter-finals".into(),
        3 => "Round of 16".into(),
        _ => format!("Round {round}"),
    }
}
