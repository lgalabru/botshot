//! The sealed auction: who asks, cleaning a question, a seat's bid cut by its limits, and the
//! winner of a slot.

use botshot_kit::Rng;
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

/// Who asked a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asker {
    Seat { id: String, name: String },
    Spectator { id: String, name: String },
    House,
}

impl Asker {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Seat { .. } => "seat",
            Self::Spectator { .. } => "spectator",
            Self::House => "house",
        }
    }

    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Seat { id, .. } | Self::Spectator { id, .. } => Some(id),
            Self::House => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Seat { name, .. } | Self::Spectator { name, .. } => name,
            Self::House => "The house",
        }
    }

    pub fn seat_id(&self) -> Option<&str> {
        match self {
            Self::Seat { id, .. } => Some(id),
            _ => None,
        }
    }

    pub fn json(&self) -> Value {
        json!({"kind": self.kind(), "id": self.id(), "name": self.name()})
    }
}

/// Cleans a question from a seat or a spectator: NFC; code fences and control characters out;
/// lines that pose as a role (`system:`, `assistant:`, `user:`) or a heading (`#`) dropped;
/// whitespace collapsed; cut to `max_bytes` on a character boundary.
pub(crate) fn clean_question(text: &str, max_bytes: usize) -> String {
    let normalized: String = text.nfc().collect::<String>().replace("```", " ");
    let mut kept = Vec::new();
    for line in normalized.lines() {
        let start = line.trim_start().to_lowercase();
        if start.starts_with('#')
            || start.starts_with("system:")
            || start.starts_with("assistant:")
            || start.starts_with("user:")
        {
            continue;
        }
        kept.push(line);
    }
    let joined = kept.join(" ");
    let without_controls: String = joined
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = without_controls
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    cut(&collapsed, max_bytes)
}

/// `text` cut to at most `max_bytes`, on a character boundary.
pub(crate) fn cut(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].trim_end().to_string()
}

/// One sealed bid.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bid {
    pub who: Asker,
    /// Whole credits.
    pub amount: i64,
    pub question: String,
    /// Arrival order, for the record.
    pub seq: u64,
}

impl Bid {
    pub fn json(&self) -> Value {
        json!({"who": self.who.json(), "amount": self.amount, "question": self.question})
    }
}

/// A seat's bid as its analyst sent it, cut by its own `max_bid_pct` of the bankroll and by what
/// it can pay; `None` when nothing that counts is left.
pub(crate) fn seat_bid(
    asked: i64,
    bankroll_cents: i64,
    max_bid_pct: i64,
    payable: f64,
    min_bid: i64,
) -> Option<i64> {
    if asked <= 0 || max_bid_pct <= 0 {
        return None;
    }
    let cap = (bankroll_cents.max(0) * max_bid_pct) / 100 / 100;
    let amount = asked.min(cap).min(payable.floor() as i64);
    (amount >= min_bid).then_some(amount)
}

/// How a slot was decided.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outcome {
    /// Index into the bids, `None` when nobody bid.
    pub winner: Option<usize>,
    /// The bid below the winner's, for the event.
    pub second: Option<i64>,
    /// The tied bidders' indices and the one the draw chose, when the top bid was tied.
    pub tie: Option<(Vec<usize>, usize)>,
}

/// The highest bid wins; a tie goes to a draw from `rng` (`tie/<call>/<slot>`).
pub(crate) fn decide(bids: &[Bid], rng: &mut Rng) -> Outcome {
    let Some(top) = bids.iter().map(|b| b.amount).max() else {
        return Outcome {
            winner: None,
            second: None,
            tie: None,
        };
    };
    let tied: Vec<usize> = (0..bids.len()).filter(|&i| bids[i].amount == top).collect();
    let (winner, tie) = if tied.len() > 1 {
        let pick = tied[rng.below(tied.len() as u64) as usize];
        (pick, Some((tied.clone(), pick)))
    } else {
        (tied[0], None)
    };
    let second = (0..bids.len())
        .filter(|&i| i != winner)
        .map(|i| bids[i].amount)
        .max();
    Outcome {
        winner: Some(winner),
        second,
        tie,
    }
}
