//! The deck (drawn and committed at stage start, opened at the end), each hand's commitment, and
//! the blind on the hand index.

use botshot_kit::Rng;
use botshot_kit::blinds::BlindClock;
use botshot_kit::commit::{Commitment, Opening};
use serde_json::{Value, json};

use super::bank::{Bank, BankHand, PoolKind};

/// Draws `hands` hands without repeats: per slot a graduated pool with probability
/// `mix_graduated` %, then a uniform unused hand of that kind (the other kind when it is used
/// up). Returns indexes into `bank.hands`; shorter than `hands` only if the bank is.
pub(crate) fn draw(bank: &Bank, hands: u32, mix_graduated: i64, rng: &mut Rng) -> Vec<usize> {
    let mut unused: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    for (i, hand) in bank.hands.iter().enumerate() {
        unused[kind_index(hand.pool_kind)].push(i);
    }
    let p = mix_graduated.clamp(0, 100) as f64 / 100.0;
    let mut out = Vec::new();
    for _ in 0..hands {
        let want = if rng.chance(p) { 0 } else { 1 };
        let kind = if unused[want].is_empty() {
            1 - want
        } else {
            want
        };
        if unused[kind].is_empty() {
            break;
        }
        let pick = rng.below(unused[kind].len() as u64) as usize;
        out.push(unused[kind].remove(pick));
    }
    out
}

fn kind_index(kind: PoolKind) -> usize {
    match kind {
        PoolKind::Graduated => 0,
        PoolKind::Curve => 1,
    }
}

/// The deck's commitment: `{ bank_digest, ids }`, label `deck`.
pub(crate) fn commit_deck(bank_digest: &str, ids: &[String], seed: u64) -> (Commitment, Opening) {
    Commitment::commit(
        &json!({"bank_digest": bank_digest, "ids": ids}),
        seed,
        "deck",
    )
}

/// What a hand's commitment holds.
pub(crate) fn hand_value(number: u32, hand: &BankHand) -> Value {
    json!({
        "hand": number, "id": hand.id, "answer": hand.outcome.answer,
        "ratio": hand.outcome.ratio, "drained_at_min": hand.outcome.drained_at_min,
    })
}

/// A hand's commitment, label `hand/<n>`.
pub(crate) fn commit_hand(number: u32, hand: &BankHand, seed: u64) -> (Commitment, Opening) {
    Commitment::commit(&hand_value(number, hand), seed, &format!("hand/{number}"))
}

/// The blind: the kit's clock read with the hand index (from 0) as its time, so a level lasts
/// `hands_per_level` hands. The organizer may set a level, which acts from the next deal.
#[derive(Debug, Clone)]
pub(crate) struct Blind {
    clock: BlindClock,
    /// The hand index the clock counts from, after an organizer set a lower level.
    origin: u64,
    per_level: u64,
}

impl Blind {
    /// `top_level` counts from 1.
    pub fn new(start: i64, hands_per_level: u64, top_level: u32) -> Self {
        Self {
            clock: BlindClock::new(
                start,
                2.0,
                hands_per_level.max(1),
                Some(top_level.saturating_sub(1)),
            ),
            origin: 0,
            per_level: hands_per_level.max(1),
        }
    }

    fn input(&self, index: u64) -> u64 {
        index.saturating_sub(self.origin)
    }

    /// The level of the hand at `index`, from 0.
    pub fn level(&self, index: u64) -> u32 {
        self.clock.level_at(self.input(index))
    }

    pub fn value(&self, level: u32) -> i64 {
        self.clock.value_of(level)
    }

    pub fn top(&self) -> u32 {
        self.clock.top_level.unwrap_or(u32::MAX)
    }

    /// Hands from the hand at `index` until the blind rises; `None` at the top level.
    pub fn hands_to_next(&self, index: u64) -> Option<u64> {
        self.clock.ends_in_ms(self.input(index))
    }

    /// Makes `level` (from 0) the level of the hand at `next_index` and counts on from there.
    pub fn set(&mut self, next_index: u64, level: u32) {
        let at = u64::from(level) * self.per_level;
        if next_index >= at {
            self.origin = next_index - at;
            self.clock.advanced_ms = 0;
        } else {
            self.origin = 0;
            self.clock.advanced_ms = at - next_index;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bank;
    use super::*;

    #[test]
    fn the_blind_doubles_on_the_hand_index_and_stops_at_the_top() {
        let blind = Blind::new(20, 5, 3);
        let values: Vec<i64> = (0..16).map(|i| blind.value(blind.level(i))).collect();
        assert_eq!(&values[..5], &[20; 5]);
        assert_eq!(&values[5..10], &[40; 5]);
        assert_eq!(&values[10..], &[80; 6], "level 3 is the top");
        assert_eq!(blind.hands_to_next(0), Some(5));
        assert_eq!(blind.hands_to_next(7), Some(3));
        assert_eq!(blind.hands_to_next(10), None);
    }

    #[test]
    fn an_organizer_level_acts_from_the_next_deal_and_counts_on() {
        let mut blind = Blind::new(200, 2, 10);
        assert_eq!(blind.level(3), 1);
        // Set level 1 (index 0) for hand index 4: back to 200, rising again two hands later.
        blind.set(4, 0);
        assert_eq!(blind.level(4), 0);
        assert_eq!(blind.level(5), 0);
        assert_eq!(blind.level(6), 1);
        // Jump to level 5 (index 4) at hand index 1.
        blind.set(1, 4);
        assert_eq!(blind.value(blind.level(1)), 200 * 16);
        assert_eq!(blind.level(3), 5);
    }

    #[test]
    fn the_deck_draws_without_repeats_and_follows_the_mix() {
        let sample = bank::sample().unwrap();
        let hands = sample.hands.len() as u32;
        let mut rng = Rng::new(9, "deck");
        let deck = draw(sample, hands, 60, &mut rng);
        assert_eq!(deck.len(), hands as usize, "the whole bank when asked");
        let mut sorted = deck.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), deck.len());
        // All graduated while there are any.
        let graduated = sample.count(PoolKind::Graduated);
        let deck = draw(sample, graduated as u32, 100, &mut Rng::new(1, "deck"));
        assert!(
            deck.iter()
                .all(|&i| sample.hands[i].pool_kind == PoolKind::Graduated)
        );
        // Past the end of a kind, the other.
        let deck = draw(sample, graduated as u32 + 1, 100, &mut Rng::new(1, "deck"));
        assert_eq!(sample.hands[deck[graduated]].pool_kind, PoolKind::Curve);
        // The same seed, the same deck.
        let a = draw(sample, 3, 60, &mut Rng::new(5, "deck"));
        let b = draw(sample, 3, 60, &mut Rng::new(5, "deck"));
        assert_eq!(a, b);
    }

    #[test]
    fn commitments_open_to_what_was_dealt() {
        let sample = bank::sample().unwrap();
        let ids: Vec<String> = sample.hands.iter().map(|h| h.id.clone()).collect();
        let (commitment, opening) = commit_deck(&sample.digest, &ids, 77);
        assert!(commitment.verify(&opening));
        assert_eq!(opening.value["ids"][0], ids[0]);
        let hand = &sample.hands[0];
        let (commitment, opening) = commit_hand(3, hand, 78);
        let value = opening.clone().open(&commitment).unwrap();
        assert_eq!(value["answer"], hand.outcome.answer.as_str());
        assert_eq!(value["id"], hand.id);
        let mut forged = opening;
        forged.value["answer"] = json!("up");
        assert!(!commitment.verify(&forged) || hand.outcome.answer.as_str() == "up");
    }
}
