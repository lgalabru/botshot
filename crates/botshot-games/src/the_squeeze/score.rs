//! The arithmetic of the board: ring scores with a drop, how many a ring cuts, the tie order,
//! the cut line and zones. Scores are exact integers in the exchange's units (10⁻⁸ credits).

use std::cmp::Ordering;

use super::RINGS;

/// How many of `live` seats ring `ring` (1 to 7) cuts: back-loaded so exactly one is left
/// after ring 7, whatever the field.
pub(crate) fn cuts(live: usize, ring: usize) -> usize {
    if live == 0 {
        return 0;
    }
    if ring >= RINGS {
        return live - 1;
    }
    (live - 1) / (RINGS + 1 - ring)
}

/// One ring's score: `pre + floor(post × mult / 10)`, where `pre` runs to the drop and `post`
/// from it; with no drop, all of it is `pre`. `(pre, post, ring_score)`.
pub(crate) fn ring_score(
    e0: i128,
    ed: Option<i128>,
    e1: i128,
    mult_tenths: i64,
) -> (i128, i128, i128) {
    match ed {
        None => (e1 - e0, 0, e1 - e0),
        Some(ed) => {
            let pre = ed - e0;
            let post = e1 - ed;
            let scaled = (post * i128::from(mult_tenths)).div_euclid(10);
            (pre, post, pre + scaled)
        }
    }
}

/// One live seat at a cut.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CutIn {
    pub seat: usize,
    pub score: i128,
    pub equity: i128,
    pub faults: u32,
    /// The seeded draw, the last tie-break.
    pub draw: u64,
}

/// What separated two neighbours in the tie order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Broke {
    Score,
    Equity,
    Faults,
    Draw,
}

fn worse(a: &CutIn, b: &CutIn) -> Ordering {
    a.score
        .cmp(&b.score)
        .then(a.equity.cmp(&b.equity))
        .then(b.faults.cmp(&a.faults))
        .then(a.draw.cmp(&b.draw))
}

/// Live seats worst first: lower score, then lower equity, then more faults this ring, then
/// the lower draw.
pub(crate) fn worst_first(rows: &[CutIn]) -> Vec<CutIn> {
    let mut sorted = rows.to_vec();
    sorted.sort_by(worse);
    sorted
}

pub(crate) fn broke(a: &CutIn, b: &CutIn) -> Broke {
    if a.score != b.score {
        Broke::Score
    } else if a.equity != b.equity {
        Broke::Equity
    } else if a.faults != b.faults {
        Broke::Faults
    } else {
        Broke::Draw
    }
}

/// The cut line: the midpoint of the last safe score and the first cut one, rounded down.
/// `None` when nobody is cut. `worst` is worst first.
pub(crate) fn line(worst: &[CutIn], k: usize) -> Option<i128> {
    if k == 0 || k > worst.len() || worst.len() < 2 {
        return None;
    }
    let cut = worst.get(k - 1)?.score;
    let safe = worst.get(k)?.score;
    Some((cut + safe).div_euclid(2))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Zone {
    Safe,
    Line,
    Danger,
    Out,
    Winner,
}

impl Zone {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "safe",
            Self::Line => "line",
            Self::Danger => "danger",
            Self::Out => "out",
            Self::Winner => "winner",
        }
    }
}

/// A live seat's zone from its place worst first (0 is the worst): `danger` among the `k` that
/// would be cut now, `line` for a safe seat within `band` of the line, else `safe`.
pub(crate) fn zone(worst_index: usize, k: usize, margin: Option<i128>, band: i128) -> Zone {
    if k == 0 {
        Zone::Safe
    } else if worst_index < k {
        Zone::Danger
    } else if margin.is_some_and(|m| m < band) {
        Zone::Line
    } else {
        Zone::Safe
    }
}
