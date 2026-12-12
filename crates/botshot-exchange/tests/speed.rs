//! Twelve markets, 300 accounts and 2,000 incoming orders a step, with makers and noise on
//! everywhere. Run with `cargo test --release -p botshot-exchange --test speed -- --nocapture`
//! for the number that matters; the bound is loose in a debug build.

mod common;

use std::time::{Duration, Instant};

use botshot_exchange::{
    AccountConfig, Exchange, FairRegime, MakerConfig, MarketConfig, MarketId, Order, Side,
};
use common::{TestRng, price_near, size_of};

#[test]
fn a_busy_step_is_fast() {
    let mut ex = Exchange::new(1);
    let markets: Vec<MarketId> = (0..12)
        .map(|i| {
            let price = [0.5, 3.0, 20.0, 100.0, 750.0, 4_000.0][i % 6];
            let mut cfg = if i % 2 == 0 {
                MarketConfig::spot(&format!("M{i}"), price)
            } else {
                MarketConfig::perpetual(&format!("M{i}"), price)
            };
            cfg.regime = [
                FairRegime::calm(),
                FairRegime::volatile(),
                FairRegime::trending(0.001),
            ][i % 3];
            if i % 4 == 3 {
                cfg.makers = MakerConfig::illiquid();
            }
            ex.add_market(cfg).unwrap()
        })
        .collect();
    let accounts: Vec<_> = (0..300)
        .map(|_| ex.open_account(AccountConfig::new(50_000.0)).unwrap())
        .collect();
    let mut rng = TestRng::new(3);
    let mut times = Vec::new();
    let mut fills = 0;
    for _ in 0..30 {
        let start = Instant::now();
        for k in 0..2_000 {
            let a = accounts[rng.below(300) as usize];
            let m = markets[k % 12];
            let side = if rng.chance(0.5) {
                Side::Buy
            } else {
                Side::Sell
            };
            let mark = ex.mark(m).unwrap();
            let price = price_near(&ex, m, mark, 400, &mut rng);
            let size = size_of(&ex, m, 50, &mut rng);
            let order = match rng.below(4) {
                0 => Order::market(m, side, size),
                1 => Order::ioc(m, side, price, size),
                _ => Order::limit(m, side, price, size),
            };
            if let Ok(r) = ex.submit(a, order) {
                fills += r.fills.len();
            }
            // Traders cancel rarely, so the books grow deep over the run.
            if rng.below(64) == 0 {
                ex.cancel_all(a).unwrap();
            }
        }
        ex.step();
        times.push(start.elapsed());
    }
    times.sort();
    let median = times[times.len() / 2];
    let worst = *times.last().unwrap();
    let resting: usize = accounts.iter().map(|a| ex.orders(*a).len()).sum();
    println!(
        "2,000 orders + step over 12 markets / 300 accounts: median {median:?}, worst {worst:?}, \
         {fills} fills, {resting} player orders resting, tape {}",
        ex.tape().len()
    );
    let bound = if cfg!(debug_assertions) {
        Duration::from_millis(1_000)
    } else {
        Duration::from_millis(50)
    };
    assert!(worst < bound, "worst step {worst:?}");
}
