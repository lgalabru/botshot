//! A long seeded random run across markets and accounts, with fees on and off: cash and
//! positions are conserved exactly after every call, the book is never crossed, and the
//! bookkeeping of open orders matches the book.

mod common;

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, Fees, MarketConfig, MarketId, MarketKind, Order,
    Quote, Side,
};
use common::{TestRng, assert_conserved, price_near, size_of};

struct Run {
    orders: u64,
    fills: u64,
    rejects: u64,
    reasons: std::collections::BTreeMap<String, u64>,
    liquidations: usize,
}

fn random_run(seed: u64, fees: Fees, steps: u64) -> Run {
    let mut ex = Exchange::new(seed);
    let mut rng = TestRng::new(seed ^ 0xABCD);
    let mut markets: Vec<MarketId> = Vec::new();
    let mut spot = MarketConfig::spot("SPOT", 100.0);
    spot.fees = fees;
    markets.push(ex.add_market(spot).unwrap());
    let mut perp = MarketConfig::perpetual("PERP", 50.0);
    perp.fees = fees;
    // High leverage, so that random traders get liquidated and the keeper is exercised.
    perp.kind = MarketKind::Perpetual {
        initial_margin: 0.05,
        maintenance_margin: 0.04,
        liquidation_penalty: 0.02,
    };
    perp.regime.volatility = 0.004;
    markets.push(ex.add_market(perp).unwrap());
    let mut contract = MarketConfig::contract("CONTRACT", 56.0, 8.0, 104.0).quiet();
    contract.fees = fees;
    markets.push(ex.add_market(contract).unwrap());
    let mut cheap = MarketConfig::spot("CHEAP", 0.05);
    cheap.fees = fees;
    cheap.listed = false;
    markets.push(ex.add_market(cheap).unwrap());
    ex.schedule(markets[3], 20, Event::List).unwrap();
    ex.schedule(markets[0], 50, Event::Halt).unwrap();
    ex.schedule(markets[0], 60, Event::Resume).unwrap();
    ex.schedule(markets[1], 80, Event::Jump { fraction: -0.15 })
        .unwrap();

    let accounts: Vec<AccountId> = (0..60)
        .map(|i| {
            let cfg = if i % 4 == 0 {
                AccountConfig::cash_only(2_000.0)
            } else {
                AccountConfig::new(1_500.0 + 500.0 * (i % 7) as f64)
            };
            ex.open_account(cfg).unwrap()
        })
        .collect();
    ex.set_position_cap(accounts[1], markets[1], Some(5.0))
        .unwrap();
    // Gamblers take near-maximum leverage on the perpetual whenever they are flat.
    let gamblers: Vec<AccountId> = (0..6)
        .map(|_| ex.open_account(AccountConfig::new(300.0)).unwrap())
        .collect();

    let mut run = Run {
        orders: 0,
        fills: 0,
        rejects: 0,
        reasons: Default::default(),
        liquidations: 0,
    };
    for _ in 0..steps {
        for _ in 0..25 {
            let a = accounts[rng.below(accounts.len() as u64) as usize];
            let m = markets[rng.below(markets.len() as u64) as usize];
            let around = ex
                .mid(m)
                .or(ex.last_price(m))
                .unwrap_or(ex.mark(m).unwrap());
            let side = if rng.chance(0.5) {
                Side::Buy
            } else {
                Side::Sell
            };
            let price = price_near(&ex, m, around, 30, &mut rng);
            let size = size_of(&ex, m, 300, &mut rng);
            let result = match rng.below(10) {
                0..=3 => ex
                    .submit(a, Order::limit(m, side, price, size))
                    .map(|r| r.fills.len()),
                4 => ex
                    .submit(a, Order::ioc(m, side, price, size))
                    .map(|r| r.fills.len()),
                5 => ex
                    .submit(a, Order::post_only(m, side, price, size))
                    .map(|r| r.fills.len()),
                6 => ex
                    .submit(a, Order::market(m, side, size))
                    .map(|r| r.fills.len()),
                7 => {
                    let tick = ex.market(m).unwrap().tick_size;
                    let bid = Quote::new(price, size);
                    let ask = Quote::new(price + tick * (1 + rng.below(5)) as f64, size);
                    ex.replace_quotes(a, m, Some(bid), Some(ask)).map(|_| 0)
                }
                8 => match ex.orders(a).first() {
                    Some(o) => ex.cancel(a, o.id).map(|_| 0),
                    None => ex.cancel_all(a).map(|_| 0),
                },
                _ => {
                    let to = accounts[rng.below(accounts.len() as u64) as usize];
                    ex.transfer(a, to, 1.0 + rng.below(200) as f64).map(|()| 0)
                }
            };
            run.orders += 1;
            match result {
                Ok(n) => run.fills += n as u64,
                Err(e) => {
                    run.rejects += 1;
                    *run.reasons.entry(format!("{e:?}")).or_default() += 1;
                }
            }
            assert_conserved(&ex);
        }
        for &g in &gamblers {
            if ex.position_lots(g, markets[1]) == Some(0) && ex.cash(g).unwrap() > 100.0 {
                let side = if rng.chance(0.5) {
                    Side::Buy
                } else {
                    Side::Sell
                };
                let size = (ex.cash(g).unwrap() * 0.3).floor();
                if ex.submit(g, Order::market(markets[1], side, size)).is_ok() {
                    run.orders += 1;
                }
            }
        }
        let report = ex.step();
        run.liquidations += report.liquidations.len();
        assert_conserved(&ex);
        // Every open order an account reports is on the book, and the book holds no more.
        let mut on_book = 0.0;
        let mut reported = 0.0;
        for &m in &markets {
            let book = ex.book(m, usize::MAX).unwrap();
            on_book += book
                .bids
                .iter()
                .chain(&book.asks)
                .map(|l| l.size)
                .sum::<f64>();
        }
        for a in ex.account_ids() {
            for o in ex.orders(a) {
                assert!(o.size > 0.0 && o.size <= o.original_size);
                reported += o.size;
            }
        }
        assert!((on_book - reported).abs() < 1e-6, "{on_book} vs {reported}");
    }
    // Settle the contract and the perpetual: payouts sum to zero and leave no position.
    for (m, value) in [(markets[2], 61.0), (markets[1], 47.3)] {
        let s = ex.settle(m, value).unwrap();
        assert!(s.payouts.iter().map(|p| p.size).sum::<f64>().abs() < 1e-9);
        assert_conserved(&ex);
        for a in ex.account_ids() {
            assert_eq!(ex.position_lots(a, m), Some(0));
        }
        assert!(ex.book(m, 10).unwrap().bids.is_empty());
    }
    run
}

#[test]
fn cash_and_positions_are_conserved_without_fees() {
    let run = random_run(42, Fees::default(), 300);
    println!(
        "no fees: {} calls, {} fills, {} rejected {:?}, {} liquidations",
        run.orders, run.fills, run.rejects, run.reasons, run.liquidations
    );
    assert!(run.orders >= 7_000 && run.fills > 2_000);
    assert!(run.liquidations > 0, "the keeper was never exercised");
}

#[test]
fn cash_and_positions_are_conserved_with_fees() {
    let fees = Fees {
        maker: 0.0002,
        taker: 0.0007,
    };
    for seed in [1, 2, 3] {
        let run = random_run(seed, fees, 150);
        assert!(run.fills > 300);
    }
}

#[test]
fn a_charge_may_take_a_player_below_zero_cash_and_conserves_cash() {
    let mut ex = Exchange::new(9);
    let mut cfg = MarketConfig::perpetual("BURN", 100.0);
    cfg.kind = MarketKind::Perpetual {
        initial_margin: 0.0,
        maintenance_margin: 0.0,
        liquidation_penalty: 0.0,
    };
    let m = ex.add_market(cfg).unwrap();
    let seat = ex.open_account(AccountConfig::new(1_000.0)).unwrap();
    let house = ex.open_account(AccountConfig::new(0.0)).unwrap();
    // A long position paid in cash leaves the seat with less cash than it has equity.
    ex.submit(seat, Order::market(m, Side::Buy, 15.0)).unwrap();
    let cash = ex.cash(seat).unwrap();
    assert!(cash < 0.0, "cash {cash}");
    // `transfer` refuses what the seat owes; `charge` takes it.
    assert!(ex.transfer(seat, house, 10.0).is_err());
    ex.charge(seat, house, 10.0).unwrap();
    assert!((ex.cash(seat).unwrap() - (cash - 10.0)).abs() < 1e-9);
    assert_eq!(ex.cash_units(house), Some(1_000_000_000));
    ex.charge(seat, house, 5_000.0).unwrap();
    assert!(ex.equity(seat).unwrap() < 0.0);
    assert!(ex.charge(seat, seat, 1.0).is_err());
    assert!(ex.charge(seat, house, 0.0).is_err());
    assert!(ex.charge(seat, AccountId(999), 1.0).is_err());
    // With the keeper off, a step leaves the account alone.
    assert!(ex.step().liquidations.is_empty());
    assert_conserved(&ex);
}
