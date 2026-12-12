//! `Exchange::equity_units`: equity as an exact integer, for games that keep scores in it.

use botshot_exchange::{AccountConfig, Exchange, MarketConfig, Order, Side};

#[test]
fn equity_in_units_is_exact_and_agrees_with_equity() {
    let mut ex = Exchange::new(7);
    let mut cfg = MarketConfig::perpetual("SQZ", 100.0);
    cfg.tick_size = 0.01;
    cfg.lot_size = 1.0;
    let m = ex.add_market(cfg).unwrap();
    let a = ex.open_account(AccountConfig::new(10_000.0)).unwrap();
    let b = ex.open_account(AccountConfig::new(10_000.0)).unwrap();
    assert_eq!(ex.equity_units(a), Some(1_000_000_000_000));

    ex.submit(a, Order::market(m, Side::Buy, 30.0)).unwrap();
    ex.submit(b, Order::market(m, Side::Sell, 12.0)).unwrap();
    for _ in 0..50 {
        ex.step();
        let mark = ex.mark(m).unwrap();
        for account in [a, b] {
            let units = ex.equity_units(account).unwrap();
            let lots = i128::from(ex.position_lots(account, m).unwrap());
            let per_lot = (mark * 1e8).round() as i128;
            assert_eq!(units, ex.cash_units(account).unwrap() + lots * per_lot);
            let close = (units as f64 / 1e8 - ex.equity(account).unwrap()).abs();
            assert!(close < 1e-6, "{close}");
        }
    }
    assert_eq!(ex.equity_units(botshot_exchange::AccountId(999)), None);
}
