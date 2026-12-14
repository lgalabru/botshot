//! A tasting (section 2): paper trading on a slice, urgency ignored, no lateness.

use super::market::{Account, Row, observe};

/// The paper account's rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper {
    pub max_position: i64,
    pub start_equity: f64,
    pub taker_fee_bps: i64,
}

/// What one model made on one slice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tasted {
    /// The paper equity's change, in credits, to the cent.
    pub profit: f64,
    /// Rows where the position changed.
    pub trades: u32,
    /// Lots bought and sold.
    pub turnover: i64,
}

/// The position a target asks for: `round(target × max_position)`, halves away from zero.
pub fn desired(target: f64, max_position: i64) -> i64 {
    (target.clamp(-1.0, 1.0) * max_position as f64).round() as i64
}

/// Tastes a model on `rows`, the first `history` of which only feed the observation. `call`
/// gives the model's target for an observation, or `None` when the call erred, which keeps the
/// last target. The model is reset before the slice by the caller.
///
/// Per row `t` but the last: the model's target becomes `desired`; the change is paid at
/// `mark_t × (spread_t / 200 + taker_fee_bps / 10⁴)` a lot; the new position earns
/// `mark_{t+1} − mark_t`.
pub fn taste(
    call: &mut dyn FnMut(&[f32]) -> Option<f64>,
    rows: &[Row],
    history: usize,
    paper: Paper,
) -> Tasted {
    let n = rows.len();
    let tasted = n.saturating_sub(history);
    let fee = paper.taker_fee_bps as f64 / 10_000.0;
    let (mut pos, mut target, mut equity) = (0i64, 0.0f64, paper.start_equity);
    let (mut trades, mut turnover) = (0u32, 0i64);
    for t in history..n.saturating_sub(1) {
        let account = Account {
            time_left: 1.0 - (t - history) as f64 / tasted as f64,
            position: pos as f64 / paper.max_position as f64,
            equity: equity / paper.start_equity,
        };
        let obs = observe(rows, t, account);
        if let Some(next) = call(&obs) {
            target = next;
        }
        let want = desired(target, paper.max_position);
        let change = (want - pos).abs();
        if change > 0 {
            let row = &rows[t];
            equity -= change as f64 * row.mark * (row.spread / 200.0 + fee);
            trades += 1;
            turnover += change;
        }
        pos = want;
        equity += pos as f64 * (rows[t + 1].mark - rows[t].mark);
    }
    Tasted {
        profit: ((equity - paper.start_equity) * 100.0).round() / 100.0,
        trades,
        turnover,
    }
}

/// Val: the mean profit over the open slices, `None` before any is tasted.
pub fn val(profits: &[f64]) -> Option<f64> {
    if profits.is_empty() {
        None
    } else {
        Some((profits.iter().sum::<f64>() / profits.len() as f64 * 100.0).round() / 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret_ingredient::ingredient::FEEDS;

    fn row(mark: f64, spread: f64) -> Row {
        Row::new(1, 1, 0.0, spread, 0.0, 0.0, [0.0; FEEDS], 0.0, mark)
    }

    #[test]
    fn the_worked_paper_row() {
        // pos 0, target 0.5, desired 200, mark 100.00, spread 0.04 %: cost 14.00; the next
        // mark 100.12 earns 24.00; the row makes 10.00.
        let rows = [row(100.0, 0.04), row(100.12, 0.04)];
        let paper = Paper {
            max_position: 400,
            start_equity: 10_000.0,
            taker_fee_bps: 5,
        };
        let tasted = taste(&mut |_| Some(0.5), &rows, 0, paper);
        assert_eq!(tasted.profit, 10.0);
        assert_eq!((tasted.trades, tasted.turnover), (1, 200));
    }

    #[test]
    fn an_erring_call_keeps_the_last_target_and_history_is_not_traded() {
        let rows: Vec<Row> = (0..6).map(|i| row(100.0 + i as f64 * 0.1, 0.0)).collect();
        let paper = Paper {
            max_position: 100,
            start_equity: 1000.0,
            taker_fee_bps: 0,
        };
        let mut calls = 0;
        let mut model = |obs: &[f32]| {
            calls += 1;
            assert!((0.0..=1.0).contains(&obs[0]));
            (calls == 1).then_some(1.0)
        };
        // Rows 2..5 are traded: long 100 from row 2, each step earning 10.
        let tasted = taste(&mut model, &rows, 2, paper);
        assert_eq!(calls, 3);
        assert_eq!(tasted.profit, 30.0);
        assert_eq!(tasted.trades, 1);
    }

    #[test]
    fn val_is_the_mean_of_the_open_slices() {
        assert_eq!(val(&[]), None);
        assert_eq!(val(&[12.4, -3.0, 20.1, 8.8, 1.5, 14.2]), Some(9.0));
        assert_eq!(val(&[12.4, -3.0, 20.1, 8.8, 1.5, 14.2, 30.0]), Some(12.0));
    }
}
