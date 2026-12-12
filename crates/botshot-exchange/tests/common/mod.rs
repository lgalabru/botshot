//! Helpers shared by the integration tests.

#![allow(dead_code)]

use botshot_exchange::{Exchange, MarketId};

/// SplitMix64: a small seeded generator for driving tests, separate from the exchange's own.
pub struct TestRng(u64);

impl TestRng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    pub fn chance(&mut self, p: f64) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }
}

/// A price on the market's tick grid near `around`, `spread_ticks` either way at most.
pub fn price_near(
    ex: &Exchange,
    m: MarketId,
    around: f64,
    spread_ticks: i64,
    rng: &mut TestRng,
) -> f64 {
    let tick = ex.market(m).unwrap().tick_size;
    let base = (around / tick).round() as i64;
    let offset = rng.below(2 * spread_ticks as u64 + 1) as i64 - spread_ticks;
    let ticks = (base + offset).max(1);
    ticks as f64 / (1.0 / tick).round()
}

/// A size of 1 to `max_lots` lots.
pub fn size_of(ex: &Exchange, m: MarketId, max_lots: u64, rng: &mut TestRng) -> f64 {
    let lot = ex.market(m).unwrap().lot_size;
    let lots = 1 + rng.below(max_lots);
    if lot >= 1.0 {
        lots as f64 * lot
    } else {
        lots as f64 / (1.0 / lot).round()
    }
}

/// Every account's cash sums to zero and every market's positions net to zero, exactly; the
/// book is never crossed.
pub fn assert_conserved(ex: &Exchange) {
    let total: i128 = ex
        .account_ids()
        .into_iter()
        .map(|a| ex.cash_units(a).unwrap())
        .sum();
    assert_eq!(total, 0, "cash leaked at step {}", ex.current_step());
    for m in ex.market_ids() {
        let net: i64 = ex
            .account_ids()
            .into_iter()
            .map(|a| ex.position_lots(a, m).unwrap())
            .sum();
        assert_eq!(
            net,
            0,
            "positions in {m:?} do not net at step {}",
            ex.current_step()
        );
        if let (Some(b), Some(a)) = (ex.best_bid(m), ex.best_ask(m)) {
            assert!(b < a, "crossed book in {m:?}: {b} >= {a}");
        }
    }
}
