//! The pool rule (the design page, section 2): one pari-mutuel pool per hand, split among the
//! stakes on the right answer by size, the odd chips by largest remainder; a pool nobody called
//! rolls over.

use super::bank::{Answer, Split};

/// Splits `amount` in proportion to `weights` (`(pid, weight)`, weights ≥ 0): each gets the floor
/// of its share, and the chips left go one each by largest remainder, then larger weight, then
/// pid. Returns each pid's amount (zero weights get nothing and are left out) and the pids that
/// got a remainder chip.
pub(crate) fn pro_rata(
    amount: i64,
    weights: &[(String, i64)],
) -> (Vec<(String, i64)>, Vec<String>) {
    let total: i128 = weights.iter().map(|(_, w)| i128::from(*w.max(&0))).sum();
    if total == 0 || amount <= 0 {
        return (Vec::new(), Vec::new());
    }
    let p = i128::from(amount);
    let mut rows: Vec<(String, i64, i64, i128)> = weights
        .iter()
        .filter(|(_, w)| *w > 0)
        .map(|(pid, w)| {
            let share = p * i128::from(*w);
            (pid.clone(), *w, (share / total) as i64, share % total)
        })
        .collect();
    let given: i64 = rows.iter().map(|r| r.2).sum();
    let left = (amount - given) as usize;
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| {
        rows[b]
            .3
            .cmp(&rows[a].3)
            .then(rows[b].1.cmp(&rows[a].1))
            .then(rows[a].0.cmp(&rows[b].0))
    });
    let mut extra = Vec::new();
    for &i in order.iter().take(left) {
        rows[i].2 += 1;
        extra.push(rows[i].0.clone());
    }
    (rows.into_iter().map(|r| (r.0, r.2)).collect(), extra)
}

/// One hand's pool, settled.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settled {
    pub answer: Answer,
    /// `carry + Σ stakes + Σ dead`.
    pub pool: i64,
    pub carry_in: i64,
    pub dead: i64,
    /// The stake parts on the answer.
    pub winning: i64,
    /// Chips each player gets back from the pool, winners or (on a return) stakers.
    pub paid: Vec<(String, i64)>,
    pub remainder_to: Vec<String>,
    pub carry_out: i64,
    pub rolled: bool,
    /// Nobody called it and the pool went back to the stakers instead of rolling over.
    pub returned: bool,
}

impl Settled {
    /// The multiple a winning chip paid, `P / W`.
    pub fn multiple(&self) -> Option<f64> {
        (self.winning > 0).then(|| self.pool as f64 / self.winning as f64)
    }

    pub fn paid_to(&self, pid: &str) -> i64 {
        self.paid
            .iter()
            .find(|(p, _)| p == pid)
            .map_or(0, |(_, amount)| *amount)
    }
}

/// Settles a pool. `stakes` are each staking player's parts; `dead` the dead money; `give_back`
/// is set on the last hand (and when a rollover would end the stage), when a pool nobody called
/// goes back pro rata to the stake totals instead of rolling over.
pub(crate) fn settle(
    carry: i64,
    stakes: &[(String, Split)],
    dead: i64,
    answer: Answer,
    give_back: bool,
) -> Settled {
    let staked: i64 = stakes.iter().map(|(_, s)| s.total()).sum();
    let pool = carry + staked + dead;
    let weights: Vec<(String, i64)> = stakes
        .iter()
        .map(|(pid, s)| (pid.clone(), s.get(answer)))
        .collect();
    let winning: i64 = weights.iter().map(|(_, w)| *w).sum();
    let mut out = Settled {
        answer,
        pool,
        carry_in: carry,
        dead,
        winning,
        paid: Vec::new(),
        remainder_to: Vec::new(),
        carry_out: 0,
        rolled: false,
        returned: false,
    };
    if winning > 0 {
        (out.paid, out.remainder_to) = pro_rata(pool, &weights);
    } else if give_back && staked > 0 {
        let totals: Vec<(String, i64)> = stakes
            .iter()
            .map(|(pid, s)| (pid.clone(), s.total()))
            .collect();
        (out.paid, out.remainder_to) = pro_rata(pool, &totals);
        out.returned = true;
    } else {
        out.carry_out = pool;
        out.rolled = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(down: i64, between: i64, up: i64) -> Split {
        Split::new(down, between, up)
    }

    fn stakes(rows: &[(&str, Split)]) -> Vec<(String, Split)> {
        rows.iter().map(|(p, s)| (p.to_string(), *s)).collect()
    }

    /// The design page's worked example: hand 12, blind 80.
    fn example() -> Vec<(String, Split)> {
        stakes(&[
            ("seat:fader", s(300, 0, 0)),
            ("seat:survivor", s(0, 80, 0)),
            ("spec:ana", s(500, 0, 0)),
            ("spec:bo", s(0, 0, 120)),
            ("spec:cy", s(0, 200, 50)),
        ])
    }

    #[test]
    fn the_worked_example_pays_529_and_881() {
        // Long shot late and Di idle: 80 dead each.
        let out = settle(0, &example(), 160, Answer::Down, false);
        assert_eq!(out.pool, 1410);
        assert_eq!(out.winning, 800);
        assert_eq!(out.paid_to("seat:fader"), 529);
        assert_eq!(out.paid_to("spec:ana"), 881);
        assert_eq!(out.remainder_to, vec!["seat:fader".to_string()]);
        assert_eq!(out.paid.iter().map(|p| p.1).sum::<i64>(), 1410);
        assert!((out.multiple().unwrap() - 1.7625).abs() < 1e-9);
        assert_eq!(out.carry_out, 0);
    }

    #[test]
    fn nobody_on_the_answer_rolls_the_pool_over() {
        let mut rows = example();
        rows.retain(|(p, _)| p != "spec:bo" && p != "spec:cy");
        let out = settle(0, &rows, 160, Answer::Up, false);
        assert!(out.rolled);
        assert_eq!(out.carry_out, out.pool);
        assert!(out.paid.is_empty());
        assert_eq!(out.multiple(), None);
        // The next hand's pool starts from the carry.
        let next = settle(out.carry_out, &rows, 0, Answer::Down, false);
        assert_eq!(next.carry_in, out.pool);
        assert_eq!(next.pool, out.pool + 880);
        assert_eq!(next.paid.iter().map(|p| p.1).sum::<i64>(), next.pool);
    }

    #[test]
    fn the_last_hand_gives_a_pool_nobody_called_back_to_the_stakes() {
        let rows = stakes(&[("a", s(300, 0, 0)), ("b", s(0, 100, 0))]);
        let out = settle(500, &rows, 80, Answer::Up, true);
        assert!(out.returned && !out.rolled);
        assert_eq!(out.pool, 980);
        // 980 × 300 / 400 = 735, 980 × 100 / 400 = 245; dead money and carry go with them.
        assert_eq!(out.paid_to("a"), 735);
        assert_eq!(out.paid_to("b"), 245);
        assert_eq!(out.carry_out, 0);
    }

    #[test]
    fn dead_money_is_pooled_and_never_paid() {
        let rows = stakes(&[("a", s(100, 0, 0)), ("b", s(0, 100, 0))]);
        let out = settle(0, &rows, 300, Answer::Down, false);
        assert_eq!(out.pool, 500);
        assert_eq!(out.paid, vec![("a".to_string(), 500)]);
        // Only dead money and nobody staked: it rolls, even on the last hand.
        let out = settle(0, &[], 300, Answer::Down, true);
        assert!(out.rolled);
    }

    #[test]
    fn remainders_go_by_largest_fraction_then_larger_stake_then_id() {
        // P = 10, three winners of 1: 3.33 each, one chip left: equal remainders and stakes,
        // so the smallest id.
        let rows = stakes(&[("c", s(1, 0, 0)), ("b", s(1, 0, 0)), ("a", s(1, 0, 0))]);
        let out = settle(7, &rows, 0, Answer::Down, false);
        assert_eq!(out.pool, 10);
        assert_eq!(out.remainder_to, vec!["a".to_string()]);
        assert_eq!(out.paid_to("a"), 4);
        assert_eq!(out.paid_to("b"), 3);
        // Equal remainders, different stakes: the larger stake first.
        let (paid, extra) = pro_rata(5, &[("x".into(), 2), ("y".into(), 4), ("z".into(), 4)]);
        // 5 × 2/10 = 1.0, 5 × 4/10 = 2.0: no remainder at all.
        assert!(extra.is_empty());
        assert_eq!(paid.iter().map(|p| p.1).sum::<i64>(), 5);
        let (paid, extra) = pro_rata(3, &[("x".into(), 1), ("y".into(), 1), ("z".into(), 2)]);
        // 0.75, 0.75, 1.5: remainders 3, 3, 2 (in quarters): x and y get the two chips left.
        assert_eq!(extra, vec!["x".to_string(), "y".to_string()]);
        assert_eq!(
            paid,
            vec![("x".into(), 1), ("y".into(), 1), ("z".into(), 1)]
        );
    }

    #[test]
    fn a_short_stack_all_in_is_paid_on_its_size() {
        // A stack of 30 under a blind of 80 goes all in for 30.
        let rows = stakes(&[
            ("short", s(30, 0, 0)),
            ("big", s(270, 0, 0)),
            ("x", s(0, 300, 0)),
        ]);
        let out = settle(0, &rows, 0, Answer::Down, false);
        assert_eq!(out.paid_to("short"), 60);
        assert_eq!(out.paid_to("big"), 540);
    }

    #[test]
    fn a_split_stake_wins_only_on_its_right_part() {
        let rows = stakes(&[("cy", s(0, 200, 50)), ("bo", s(0, 0, 120))]);
        let out = settle(0, &rows, 0, Answer::Between, false);
        assert_eq!(out.paid, vec![("cy".to_string(), 370)]);
    }
}
