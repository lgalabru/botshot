//! The arithmetic of a hand: the sum range a seat's number allows, the worst-case loss the
//! position limit is checked against, the forced quote's required size and the default quote.
//! Plain functions on integers, so the design page's worked examples are tests.

/// The largest size an order or a quote may have, as the answer schema allows.
pub(crate) const MAX_SIZE: i64 = 500;

/// The sums a seat holding `number` can face with `n` seats in the hand.
pub(crate) fn sum_range(number: i64, n: i64) -> (i64, i64) {
    (number + (n - 1), number + 13 * (n - 1))
}

/// The contract's price range with `n` seats in the hand.
pub(crate) fn price_range(n: i64) -> (i64, i64) {
    (n, 13 * n)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Buy,
    Sell,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
        }
    }
}

/// What a seat holds in the hand: net lots (long positive), net chips paid (buys add, sells
/// subtract), and its resting orders as `(size, price)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Exposure {
    pub position: i64,
    pub paid: i64,
    pub bids: Vec<(i64, i64)>,
    pub asks: Vec<(i64, i64)>,
}

impl Exposure {
    /// The loss at sum `s` if every resting order fills against the seat:
    /// `W(S) = −(P·S − C) + Σ_bids q·max(0, p − S) + Σ_asks q·max(0, S − p)`.
    pub fn loss_at(&self, s: i64) -> i64 {
        let held = -(self.position * s - self.paid);
        let bids: i64 = self.bids.iter().map(|(q, p)| q * (p - s).max(0)).sum();
        let asks: i64 = self.asks.iter().map(|(q, p)| q * (s - p).max(0)).sum();
        held + bids + asks
    }

    /// The worst case over `[lo, hi]`. `W` is convex, so it is the larger endpoint.
    pub fn worst(&self, (lo, hi): (i64, i64)) -> i64 {
        self.loss_at(lo).max(self.loss_at(hi))
    }

    /// The exposure with one more order resting.
    pub fn with(&self, side: Side, price: i64, size: i64) -> Self {
        let mut out = self.clone();
        match side {
            Side::Buy => out.bids.push((size, price)),
            Side::Sell => out.asks.push((size, price)),
        }
        out
    }

    /// The largest size of an order at `price` that keeps the worst case within `budget`, or
    /// within what it already is when that is more: an order that adds no risk at the worst end
    /// always passes. Counted as resting at its own price, which bounds any fill it gets.
    pub fn max_size(&self, range: (i64, i64), side: Side, price: i64, budget: i64) -> i64 {
        let cap = budget.max(self.worst(range));
        let mut most = MAX_SIZE;
        for s in [range.0, range.1] {
            let per_lot = match side {
                Side::Buy => (price - s).max(0),
                Side::Sell => (s - price).max(0),
            };
            if per_lot > 0 {
                most = most.min(((cap - self.loss_at(s)) / per_lot).max(0));
            }
        }
        most
    }

    /// Whether an order passes the limit.
    #[cfg(test)]
    pub fn allows(
        &self,
        range: (i64, i64),
        side: Side,
        price: i64,
        size: i64,
        budget: i64,
    ) -> bool {
        size <= self.max_size(range, side, price, budget)
    }
}

/// What a seat's position is worth at settlement: `P·S − C`, the sum of `q·(S − p)` over its
/// buys less the same over its sells.
pub(crate) fn settle_value((position, paid): (i64, i64), sum: i64) -> i64 {
    position * sum - paid
}

/// The size a blind must quote: the most a seat can quote at its safest whole-chip prices from
/// its stack alone, `floor(stack / ceil((12(n−1) − max_width) / 2))`, capped at the blind. For
/// an even width that is `floor(2 × stack / (12(n−1) − max_width))`. The whole blind when the
/// divisor is not positive.
pub(crate) fn required(blind: i64, stack: i64, n: i64, max_width: i64) -> i64 {
    let divisor = 12 * (n - 1) - max_width;
    if divisor <= 0 {
        return blind.max(0);
    }
    blind.min(stack.max(0) / ((divisor + 1) / 2)).max(0)
}

/// A blind's safest quote: the widest it may post, in the middle of its own sum range, where
/// the required size always fits its stack.
pub(crate) fn safe_prices(number: i64, n: i64, max_width: i64) -> (i64, i64) {
    let (lo, _) = sum_range(number, n);
    let bid = lo + (12 * (n - 1) - max_width).max(0) / 2;
    (bid, bid + max_width)
}

/// The default quote's prices: the widest legal quote, centred on the middle of the range, so
/// it says nothing about the seat's number.
pub(crate) fn default_prices(n: i64, max_width: i64) -> (i64, i64) {
    let bid = 7 * n - max_width / 2;
    (bid, bid + max_width)
}

/// The worst case of a two-sided quote of `size` at `bid`/`ask` on top of `exposure`.
pub(crate) fn quote_worst(
    exposure: &Exposure,
    range: (i64, i64),
    bid: i64,
    ask: i64,
    size: i64,
) -> i64 {
    exposure
        .with(Side::Buy, bid, size)
        .with(Side::Sell, ask, size)
        .worst(range)
}

/// The largest two-sided quote at `bid`/`ask` up to `want` lots that keeps the worst case
/// within `budget`.
pub(crate) fn quote_size(
    exposure: &Exposure,
    range: (i64, i64),
    bid: i64,
    ask: i64,
    want: i64,
    budget: i64,
) -> i64 {
    // The worst case grows with the size; a bisection finds the largest that fits.
    let (mut lo, mut hi) = (0, want.max(0));
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if quote_worst(exposure, range, bid, ask, mid) <= budget {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_limit_example_rejects_25_and_allows_23() {
        // Eight seats; s2 holds 2, has sold 4 at 58 and 3 at 60, and has 1,000 chips.
        let range = sum_range(2, 8);
        assert_eq!(range, (9, 93));
        let s2 = Exposure {
            position: -7,
            paid: -(4 * 58 + 3 * 60),
            ..Exposure::default()
        };
        assert_eq!(s2.paid, -412);
        assert_eq!(s2.loss_at(93), 239);
        assert_eq!(s2.worst(range), 239);
        let after = s2.with(Side::Sell, 60, 25);
        assert_eq!(after.loss_at(93), 239 + 25 * 33);
        assert_eq!(after.worst(range), 1064);
        assert!(!s2.allows(range, Side::Sell, 60, 25, 1000));
        assert_eq!(s2.max_size(range, Side::Sell, 60, 1000), 23);
        assert!(s2.allows(range, Side::Sell, 60, 23, 1000));
        // A bid at the bottom of the range can never lose: no cap but the schema's.
        assert_eq!(s2.max_size(range, Side::Buy, 9, 1000), MAX_SIZE);
    }

    #[test]
    fn an_order_that_adds_no_risk_at_the_worst_end_passes_over_budget() {
        // Short 20 at 40 with the range 10..100: the worst case is at 100.
        let range = (10, 100);
        let short = Exposure {
            position: -20,
            paid: -800,
            ..Exposure::default()
        };
        assert_eq!(short.worst(range), 1200);
        // Over a budget of 500 already. Buying back at 100 adds nothing at 100, but at 10 it
        // risks 90 a lot: the cap there is the current worst case.
        assert_eq!(short.loss_at(10), -600);
        assert_eq!(
            short.max_size(range, Side::Buy, 100, 500),
            (1200 + 600) / 90
        );
        // Selling more is refused outright.
        assert_eq!(short.max_size(range, Side::Sell, 50, 500), 0);
    }

    #[test]
    fn the_worst_case_is_at_an_end_of_the_range() {
        let e = Exposure {
            position: 3,
            paid: 150,
            bids: vec![(2, 60), (1, 30)],
            asks: vec![(4, 70)],
        };
        let range = (20, 110);
        let worst_inside = (range.0..=range.1).map(|s| e.loss_at(s)).max().unwrap();
        assert_eq!(e.worst(range), worst_inside);
    }

    #[test]
    fn the_required_size_and_the_default_quote() {
        // The page's example: eight seats, blind 4, width 6, a 1,000 stack: 2000 / 78 = 25.
        assert_eq!(required(4, 1000, 8, 6), 4);
        assert_eq!(required(64, 1000, 8, 6), 25);
        assert_eq!(required(64, 30, 8, 6), 0, "a short stack cannot post");
        assert_eq!(required(4, 1000, 1, 6), 4, "no divisor: the whole blind");
        assert_eq!(default_prices(8, 6), (53, 59));
        assert_eq!(default_prices(4, 8), (24, 32));
        // The default ignores the number: the same quote whatever the seat holds, and its worst
        // case is the same at both ends for a seat in the middle.
        let range = sum_range(7, 8);
        let (bid, ask) = default_prices(8, 6);
        let flat = Exposure::default();
        assert_eq!(quote_worst(&flat, range, bid, ask, 4), 4 * (53 - 14));
        assert_eq!(quote_size(&flat, range, bid, ask, 4, 1000 - 12), 4);
        assert_eq!(quote_size(&flat, range, bid, ask, 40, 1000), 25);
        assert_eq!(quote_size(&flat, range, bid, ask, 40, 0), 0);
    }

    #[test]
    fn the_required_size_always_fits_at_the_safest_prices() {
        for n in 4..=8 {
            for w in 2..=20 {
                for stack in [0, 7, 50, 333, 1000, 25_000] {
                    let q = required(1000, stack, n, w);
                    let span = 12 * (n - 1);
                    // The safest quote sits in the middle of the seat's own range.
                    for c in 1..=13 {
                        let (lo, hi) = sum_range(c, n);
                        let (bid, ask) = safe_prices(c, n, w);
                        assert_eq!(bid, lo + (span - w) / 2);
                        let worst = quote_worst(&Exposure::default(), (lo, hi), bid, ask, q);
                        assert!(worst <= stack, "n {n} w {w} stack {stack} c {c}");
                    }
                }
            }
        }
    }
}
