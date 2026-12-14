//! Reading a case file, the prior, a sample's points, the pool and the hold
//! (`docs/games/paper-trail.md`, section 2).

use botshot_kit::READER_FILE_LEN;

use super::{CELLS, COMPANIES, OUTCOMES};

/// The prior over one company's outcomes with `k` insiders drawn: `none` 1 − k/6, each event
/// k/36.
pub fn prior(k: usize) -> [f64; OUTCOMES] {
    let k = k.min(COMPANIES) as f64;
    let mut p = [k / 36.0; OUTCOMES];
    p[0] = 1.0 - k / 6.0;
    p
}

/// A seat's belief `q'` per cell, read from its file. A company whose answer sums to zero reads
/// as the prior exactly, so the prior's points are exactly zero.
pub fn read(
    file: &[f32; READER_FILE_LEN],
    prior: &[f64; OUTCOMES],
    floor_mix: f64,
) -> [f64; CELLS] {
    let mut q = [0.0; CELLS];
    for c in 0..COMPANIES {
        let raw: [f64; OUTCOMES] =
            std::array::from_fn(|o| f64::from(file[OUTCOMES * c + o]).max(0.0));
        let sum: f64 = raw.iter().sum();
        for o in 0..OUTCOMES {
            q[OUTCOMES * c + o] = if sum > 0.0 && sum.is_finite() {
                (1.0 - floor_mix) * (raw[o] / sum) + floor_mix * prior[o]
            } else {
                prior[o]
            };
        }
    }
    q
}

/// The prior as a belief: what a seat with no valid file reads.
pub fn prior_cells(prior: &[f64; OUTCOMES]) -> [f64; CELLS] {
    std::array::from_fn(|cell| prior[cell % OUTCOMES])
}

/// One company's points in one sample: `ln q'(o) − ln prior(o)`.
pub fn company_points(
    q: &[f64; CELLS],
    company: usize,
    outcome: usize,
    prior: &[f64; OUTCOMES],
) -> f64 {
    let p = q[OUTCOMES * company + outcome];
    if p == prior[outcome] {
        return 0.0;
    }
    p.ln() - prior[outcome].ln()
}

/// A sample's points: the sum over companies.
pub fn points(q: &[f64; CELLS], outcomes: &[usize; COMPANIES], prior: &[f64; OUTCOMES]) -> f64 {
    (0..COMPANIES)
        .map(|c| company_points(q, c, outcomes[c], prior))
        .sum()
}

/// A round's score: 100 × the mean of its samples' points; 0 with none.
pub fn round_score(samples: &[f64]) -> f64 {
    if samples.is_empty() {
        0.0
    } else {
        100.0 * samples.iter().sum::<f64>() / samples.len() as f64
    }
}

/// The pot split equally in hundredths among `n` traders: each share and what stays.
pub fn pot_shares(pot: f64, n: usize) -> (f64, f64) {
    let cents = (pot * 100.0).round() as i64;
    if n == 0 || cents <= 0 {
        return (0.0, cents.max(0) as f64 / 100.0);
    }
    let each = cents / n as i64;
    (
        each as f64 / 100.0,
        (cents - each * n as i64) as f64 / 100.0,
    )
}

/// What a busted or forfeited insider gives up: the round's profit, never less than nothing,
/// to the hundredth.
pub fn forfeit(round_start_cash: f64, cash_after: f64) -> f64 {
    ((cash_after - round_start_cash).max(0.0) * 100.0).round() / 100.0
}

/// The pooled belief: the mean `q'` per cell over the pooled seats; the prior with none.
pub fn pool(seats: &[[f64; CELLS]], prior: &[f64; OUTCOMES]) -> [f64; CELLS] {
    if seats.is_empty() {
        return prior_cells(prior);
    }
    let n = seats.len() as f64;
    std::array::from_fn(|cell| seats.iter().map(|q| q[cell]).sum::<f64>() / n)
}

/// One cell's time over the line. A tick at or over the threshold starts or extends it; a tick
/// below clears it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hold {
    pub since_ms: Option<u64>,
    /// `[at_ms, pooled]` of every tick of the current window.
    pub ticks: Vec<(u64, f64)>,
}

/// What one tick did to a cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Line {
    /// Under, and was under.
    Under,
    /// Crossed at this tick.
    Crossed,
    /// Still over, for this long.
    Over(u64),
    /// Fell back after this long over.
    Cleared(u64),
}

impl Hold {
    pub fn tick(&mut self, at_ms: u64, pooled: f64, threshold: f64) -> Line {
        if pooled >= threshold {
            self.ticks.push((at_ms, pooled));
            match self.since_ms {
                None => {
                    self.since_ms = Some(at_ms);
                    Line::Crossed
                }
                Some(since) => Line::Over(at_ms - since),
            }
        } else {
            self.ticks.clear();
            match self.since_ms.take() {
                Some(since) => Line::Cleared(at_ms - since),
                None => Line::Under,
            }
        }
    }

    /// How long it has been over as of `at_ms`.
    pub fn over_ms(&self, at_ms: u64) -> u64 {
        self.since_ms.map_or(0, |since| at_ms.saturating_sub(since))
    }
}

/// Whether a cell that is `over_ms` over busts with a hold of `hold_ms`.
pub fn busts(line: Line, hold_ms: u64) -> bool {
    match line {
        Line::Crossed => hold_ms == 0,
        Line::Over(over) => over >= hold_ms,
        Line::Under | Line::Cleared(_) => false,
    }
}
