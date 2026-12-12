//! Matching, priority, every order type, self-trade prevention, rejections, quotes, transfers,
//! cash-only accounts, fees and the account view.

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, Fees, MarketConfig, MarketId, MarketKind,
    MarketStatus, Order, OrderStatus, Quote, Reject, Side,
};

/// A spot market at 100 with tick 0.01 and lot 0.01, no makers and no noise.
fn quiet_exchange() -> (Exchange, MarketId) {
    let mut ex = Exchange::new(1);
    let m = ex
        .add_market(MarketConfig::spot("TOK", 100.0).quiet())
        .unwrap();
    (ex, m)
}

fn player(ex: &mut Exchange, cash: f64) -> AccountId {
    ex.open_account(AccountConfig::new(cash)).unwrap()
}

#[test]
fn price_then_time_priority() {
    let (mut ex, m) = quiet_exchange();
    let [a, b, c, d] = [(); 4].map(|()| player(&mut ex, 10_000.0));
    let oa = ex.submit(a, Order::limit(m, Side::Buy, 99.0, 1.0)).unwrap();
    let ob = ex.submit(b, Order::limit(m, Side::Buy, 99.0, 1.0)).unwrap();
    let oc = ex.submit(c, Order::limit(m, Side::Buy, 99.5, 1.0)).unwrap();
    assert_eq!(oa.status, OrderStatus::Resting);
    let book = ex.book(m, 5).unwrap();
    assert_eq!(book.bids.len(), 2);
    assert_eq!((book.bids[0].price, book.bids[0].size), (99.5, 1.0));
    assert_eq!(
        (book.bids[1].price, book.bids[1].size, book.bids[1].orders),
        (99.0, 2.0, 2)
    );

    let r = ex.submit(d, Order::market(m, Side::Sell, 2.5)).unwrap();
    assert_eq!(r.status, OrderStatus::Filled);
    let makers: Vec<_> = r.fills.iter().map(|f| (f.maker, f.price, f.size)).collect();
    assert_eq!(makers, vec![(c, 99.5, 1.0), (a, 99.0, 1.0), (b, 99.0, 0.5)]);
    assert_eq!(r.fills[0].maker_order, Some(oc.order_id));
    assert_eq!(r.fills[2].maker_order, Some(ob.order_id));
    assert!((r.avg_price.unwrap() - (99.5 + 99.0 + 49.5) / 2.5).abs() < 1e-12);
    assert_eq!(ex.orders(b)[0].size, 0.5);
    assert_eq!(ex.position(d, m), Some(-2.5));
    assert_eq!(ex.position(b, m), Some(0.5));
    // The tape has seq, both accounts and the taker's side.
    let tape = ex.trades_since(0);
    assert_eq!(tape.len(), 3);
    assert_eq!(
        tape.iter().map(|t| t.seq).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(
        tape.iter()
            .all(|t| t.taker == d && t.taker_side == Side::Sell)
    );
    assert_eq!(ex.trades_since(2).len(), 1);
    assert_eq!(ex.trades_since(99).len(), 0);
}

#[test]
fn every_time_in_force() {
    let (mut ex, m) = quiet_exchange();
    let [a, b] = [(); 2].map(|()| player(&mut ex, 10_000.0));
    ex.submit(a, Order::limit(m, Side::Sell, 101.0, 1.0))
        .unwrap();

    // Good till cancelled: the unfilled part rests.
    let r = ex
        .submit(b, Order::limit(m, Side::Buy, 101.0, 3.0))
        .unwrap();
    assert_eq!(
        (r.status, r.filled, r.resting),
        (OrderStatus::Resting, 1.0, 2.0)
    );
    assert_eq!(ex.best_bid(m), Some(101.0));
    ex.cancel_all(b).unwrap();

    // Immediate or cancel: the rest is dropped.
    ex.submit(a, Order::limit(m, Side::Sell, 101.0, 1.0))
        .unwrap();
    let r = ex.submit(b, Order::ioc(m, Side::Buy, 101.0, 3.0)).unwrap();
    assert_eq!(
        (r.status, r.filled, r.resting),
        (OrderStatus::Expired, 1.0, 0.0)
    );
    assert_eq!(ex.best_bid(m), None);
    let r = ex.submit(b, Order::ioc(m, Side::Buy, 101.0, 1.0)).unwrap();
    assert_eq!((r.status, r.fills.len()), (OrderStatus::Expired, 0));

    // Post-only rests or is refused.
    ex.submit(a, Order::limit(m, Side::Sell, 102.0, 1.0))
        .unwrap();
    assert_eq!(
        ex.submit(b, Order::post_only(m, Side::Buy, 102.0, 1.0)),
        Err(Reject::PostOnlyWouldCross)
    );
    let r = ex
        .submit(b, Order::post_only(m, Side::Buy, 101.99, 1.0))
        .unwrap();
    assert_eq!(r.status, OrderStatus::Resting);

    // Market orders sweep levels and drop what the book cannot fill.
    ex.submit(a, Order::limit(m, Side::Sell, 103.0, 2.0))
        .unwrap();
    let r = ex.submit(b, Order::market(m, Side::Buy, 5.0)).unwrap();
    assert_eq!(r.status, OrderStatus::Expired);
    assert_eq!(
        r.fills.iter().map(|f| f.price).collect::<Vec<_>>(),
        vec![102.0, 103.0]
    );
    assert_eq!(r.filled, 3.0);
    let r = ex.submit(b, Order::market(m, Side::Buy, 1.0)).unwrap();
    assert_eq!((r.status, r.filled), (OrderStatus::Expired, 0.0));
}

#[test]
fn self_trade_prevention_cancels_the_resting_order() {
    let (mut ex, m) = quiet_exchange();
    let [a, b] = [(); 2].map(|()| player(&mut ex, 10_000.0));
    let own = ex
        .submit(a, Order::limit(m, Side::Sell, 100.0, 1.0))
        .unwrap();
    ex.submit(b, Order::limit(m, Side::Sell, 100.5, 1.0))
        .unwrap();
    let r = ex
        .submit(a, Order::limit(m, Side::Buy, 101.0, 1.0))
        .unwrap();
    assert_eq!(r.self_trade_cancelled, vec![own.order_id]);
    assert_eq!(r.fills.len(), 1);
    assert_eq!((r.fills[0].maker, r.fills[0].price), (b, 100.5));
    assert!(ex.tape().iter().all(|t| t.taker != t.maker));
    assert!(ex.orders(a).is_empty());
}

#[test]
fn cancels() {
    let mut ex = Exchange::new(1);
    let m1 = ex
        .add_market(MarketConfig::spot("A", 100.0).quiet())
        .unwrap();
    let m2 = ex
        .add_market(MarketConfig::spot("B", 100.0).quiet())
        .unwrap();
    let [a, b] = [(); 2].map(|()| player(&mut ex, 100_000.0));
    let o1 = ex
        .submit(a, Order::limit(m1, Side::Buy, 99.0, 1.0))
        .unwrap()
        .order_id;
    ex.submit(a, Order::limit(m1, Side::Buy, 98.0, 1.0))
        .unwrap();
    ex.submit(a, Order::limit(m2, Side::Buy, 98.0, 1.0))
        .unwrap();
    ex.submit(a, Order::limit(m2, Side::Sell, 102.0, 1.0))
        .unwrap();
    assert_eq!(ex.cancel(b, o1), Err(Reject::NotYourOrder));
    assert_eq!(ex.cancel(a, o1), Ok(1.0));
    assert_eq!(ex.cancel(a, o1), Err(Reject::UnknownOrder));
    assert_eq!(ex.cancel_market(a, m2).unwrap().len(), 2);
    assert_eq!(ex.orders(a).len(), 1);
    assert_eq!(ex.cancel_all(a).unwrap().len(), 1);
    assert!(ex.book(m1, 10).unwrap().bids.is_empty());
    assert_eq!(ex.cancel_all(AccountId(999)), Err(Reject::UnknownAccount));
}

#[test]
fn every_rejection() {
    let mut ex = Exchange::new(1);
    let spot = ex
        .add_market(MarketConfig::spot("S", 100.0).quiet())
        .unwrap();
    let perp = ex
        .add_market(MarketConfig::perpetual("P", 100.0).quiet())
        .unwrap();
    let contract = ex
        .add_market(MarketConfig::contract("C", 50.0, 8.0, 104.0).quiet())
        .unwrap();
    let mut unlisted_cfg = MarketConfig::spot("U", 100.0).quiet();
    unlisted_cfg.listed = false;
    let unlisted = ex.add_market(unlisted_cfg).unwrap();
    let a = player(&mut ex, 1_000.0);
    let cash = ex.open_account(AccountConfig::cash_only(1_000.0)).unwrap();
    let b = player(&mut ex, 1_000.0);
    let buy = |m, price, size| Order::limit(m, Side::Buy, price, size);

    assert_eq!(
        ex.submit(AccountId(999), buy(spot, 1.0, 1.0)),
        Err(Reject::UnknownAccount)
    );
    assert_eq!(
        ex.submit(a, buy(MarketId(99), 1.0, 1.0)),
        Err(Reject::UnknownMarket)
    );
    assert_eq!(ex.submit(a, buy(spot, 99.005, 1.0)), Err(Reject::BadTick));
    assert_eq!(ex.submit(a, buy(spot, -1.0, 1.0)), Err(Reject::BadPrice));
    assert_eq!(ex.submit(a, buy(spot, 0.0, 1.0)), Err(Reject::BadPrice));
    assert_eq!(ex.submit(a, buy(spot, 99.0, 0.0)), Err(Reject::BadSize));
    assert_eq!(ex.submit(a, buy(spot, 99.0, 0.005)), Err(Reject::BadSize));
    assert_eq!(
        ex.submit(a, buy(spot, 99.0, f64::NAN)),
        Err(Reject::BadSize)
    );
    assert_eq!(
        ex.submit(a, buy(contract, 105.0, 1.0)),
        Err(Reject::BadPrice)
    );
    assert_eq!(ex.submit(a, buy(contract, 7.0, 1.0)), Err(Reject::BadPrice));
    assert_eq!(
        ex.submit(a, buy(unlisted, 99.0, 1.0)),
        Err(Reject::NotListed)
    );

    // Spot with initial margin 1: equity 1,000 supports 10 at 100, long or short.
    assert_eq!(
        ex.submit(a, buy(spot, 100.0, 10.01)),
        Err(Reject::InsufficientMargin)
    );
    assert!(ex.submit(a, buy(spot, 100.0, 10.0)).is_ok());
    ex.cancel_all(a).unwrap();
    // Perpetual with 10% initial margin: 100 at 100.
    assert!(ex.submit(a, buy(perp, 100.0, 100.0)).is_ok());
    assert_eq!(
        ex.submit(a, buy(perp, 100.0, 0.01)),
        Err(Reject::InsufficientMargin)
    );
    ex.cancel_all(a).unwrap();
    // Contract margin is the worst loss at the bounds: a long at mark 50 can lose 42 a unit, and lots here are 0.1.
    assert!(ex.submit(a, buy(contract, 50.0, 23.8)).is_ok());
    assert_eq!(
        ex.submit(a, buy(contract, 50.0, 0.1)),
        Err(Reject::InsufficientMargin)
    );
    ex.cancel_all(a).unwrap();
    // Reducing orders never fail margin: a sell against an open buy is a different side, but
    // the worst case is the larger of the two, so it adds nothing.
    ex.submit(a, buy(perp, 100.0, 100.0)).unwrap();
    assert!(
        ex.submit(a, Order::limit(perp, Side::Sell, 101.0, 50.0))
            .is_ok()
    );
    ex.cancel_all(a).unwrap();

    // Cash-only spot.
    assert_eq!(
        ex.submit(cash, buy(spot, 100.0, 10.01)),
        Err(Reject::InsufficientCash)
    );
    assert_eq!(
        ex.submit(cash, Order::limit(spot, Side::Sell, 100.0, 0.01)),
        Err(Reject::InsufficientPosition)
    );
    assert!(ex.submit(cash, buy(spot, 100.0, 10.0)).is_ok());
    assert_eq!(
        ex.submit(cash, buy(spot, 1.0, 0.01)),
        Err(Reject::InsufficientCash)
    );
    assert_eq!(
        ex.submit(cash, Order::market(spot, Side::Buy, 1.0)),
        Err(Reject::InsufficientCash)
    );
    ex.cancel_all(cash).unwrap();

    // Position caps, per account and per market.
    ex.set_position_cap(a, perp, Some(2.0)).unwrap();
    assert!(ex.submit(a, buy(perp, 90.0, 2.0)).is_ok());
    assert_eq!(
        ex.submit(a, buy(perp, 90.0, 0.01)),
        Err(Reject::PositionCap)
    );
    assert_eq!(
        ex.submit(a, Order::limit(perp, Side::Sell, 110.0, 2.01)),
        Err(Reject::PositionCap)
    );
    ex.set_position_cap(a, perp, None).unwrap();
    assert!(ex.submit(a, buy(perp, 90.0, 0.01)).is_ok());
    ex.cancel_all(a).unwrap();

    // Quotes.
    assert_eq!(
        ex.replace_quotes(
            a,
            perp,
            Some(Quote::new(101.0, 1.0)),
            Some(Quote::new(101.0, 1.0))
        ),
        Err(Reject::CrossedQuote)
    );

    // Status.
    ex.halt(perp).unwrap();
    assert_eq!(ex.submit(a, buy(perp, 90.0, 1.0)), Err(Reject::Halted));
    ex.resume(perp).unwrap();
    assert!(ex.submit(a, buy(perp, 90.0, 1.0)).is_ok());
    ex.settle(perp, 100.0).unwrap();
    assert_eq!(ex.submit(a, buy(perp, 90.0, 1.0)), Err(Reject::Settled));
    assert_eq!(ex.settle(perp, 100.0), Err(Reject::Settled));
    assert_eq!(ex.settle(contract, 105.0), Err(Reject::BadPrice));

    // Transfers and the schedule.
    assert_eq!(ex.transfer(a, b, 0.0), Err(Reject::BadAmount));
    assert_eq!(ex.transfer(a, b, 5_000.0), Err(Reject::InsufficientCash));
    assert_eq!(ex.schedule(spot, 0, Event::Halt), Err(Reject::EventInPast));
    assert_eq!(
        ex.schedule(spot, 5, Event::Jump { fraction: -1.5 }),
        Err(Reject::BadEvent)
    );
    assert_eq!(ex.status(unlisted), Some(MarketStatus::NotListed));
}

#[test]
fn transfers_respect_margin() {
    let (mut ex, m) = quiet_exchange();
    let [a, b, c] = [(); 3].map(|()| player(&mut ex, 1_000.0));
    ex.submit(b, Order::limit(m, Side::Sell, 100.0, 8.0))
        .unwrap();
    ex.submit(a, Order::limit(m, Side::Buy, 100.0, 8.0))
        .unwrap();
    // `a` now holds 800 of token and 200 of cash, needing 800 of equity at margin 1.
    assert_eq!(ex.transfer(a, c, 200.01), Err(Reject::InsufficientCash));
    assert!(ex.transfer(a, c, 200.0).is_ok());
    assert_eq!(ex.cash(c), Some(1_200.0));
    // Equity 800 needs 800: nothing more may leave even though cash is not negative.
    assert_eq!(ex.transfer(a, c, 0.01), Err(Reject::InsufficientCash));
    // The bank pays what it likes.
    let bank = ex.bank();
    ex.transfer(bank, a, 50.0).unwrap();
    assert_eq!(ex.cash(a), Some(50.0));
    // A resting bid for 0.5 more raises the requirement to 850, all of its equity.
    ex.submit(a, Order::limit(m, Side::Buy, 99.0, 0.5)).unwrap();
    assert_eq!(ex.transfer(a, c, 0.01), Err(Reject::InsufficientMargin));
}

#[test]
fn cash_only_market_buys_stop_at_the_cash() {
    let (mut ex, m) = quiet_exchange();
    let seller = player(&mut ex, 100_000.0);
    let buyer = ex.open_account(AccountConfig::cash_only(250.0)).unwrap();
    ex.submit(seller, Order::limit(m, Side::Sell, 100.0, 1.0))
        .unwrap();
    ex.submit(seller, Order::limit(m, Side::Sell, 120.0, 5.0))
        .unwrap();
    let r = ex.submit(buyer, Order::market(m, Side::Buy, 10.0)).unwrap();
    // 100 for the first unit, then 150 buys 1.25 at 120.
    assert_eq!(r.filled, 2.25);
    assert_eq!(ex.cash(buyer), Some(0.0));
    assert_eq!(ex.position(buyer, m), Some(2.25));
    // It can sell what it holds and no more.
    assert!(
        ex.submit(buyer, Order::limit(m, Side::Sell, 130.0, 2.25))
            .is_ok()
    );
    assert_eq!(
        ex.submit(buyer, Order::limit(m, Side::Sell, 130.0, 0.01)),
        Err(Reject::InsufficientPosition)
    );
}

#[test]
fn fees_go_to_the_fee_account() {
    let mut ex = Exchange::new(1);
    let mut cfg = MarketConfig::perpetual("P", 100.0).quiet();
    cfg.fees = Fees {
        maker: 0.0002,
        taker: 0.0005,
    };
    let m = ex.add_market(cfg).unwrap();
    let [a, b] = [(); 2].map(|()| player(&mut ex, 10_000.0));
    ex.submit(a, Order::limit(m, Side::Sell, 100.0, 10.0))
        .unwrap();
    ex.submit(b, Order::market(m, Side::Buy, 10.0)).unwrap();
    // Notional 1,000: the taker pays 0.50 and the maker 0.20.
    assert_eq!(ex.cash(b), Some(10_000.0 - 1_000.0 - 0.5));
    assert_eq!(ex.cash(a), Some(10_000.0 + 1_000.0 - 0.2));
    assert_eq!(ex.cash(ex.fee_account()), Some(0.7));
    let view = ex.account(b).unwrap();
    assert_eq!(view.positions[0].fees_paid, 0.5);
    assert_eq!(view.realized_pnl, -0.5);
}

#[test]
fn account_view_tracks_entry_and_pnl() {
    let (mut ex, m) = quiet_exchange();
    let [a, b] = [(); 2].map(|()| player(&mut ex, 100_000.0));
    let fill = |ex: &mut Exchange, side: Side, price: f64, size: f64| {
        ex.submit(b, Order::limit(m, side.opposite(), price, size))
            .unwrap();
        ex.submit(a, Order::limit(m, side, price, size)).unwrap();
    };
    fill(&mut ex, Side::Buy, 100.0, 2.0);
    fill(&mut ex, Side::Buy, 110.0, 2.0);
    let p = ex.account(a).unwrap().positions[0];
    assert_eq!((p.size, p.avg_entry), (4.0, Some(105.0)));
    fill(&mut ex, Side::Sell, 120.0, 1.0);
    let p = ex.account(a).unwrap().positions[0];
    assert_eq!(
        (p.size, p.avg_entry, p.realized_pnl),
        (3.0, Some(105.0), 15.0)
    );
    // A flip closes the long and opens a short at the trade price.
    fill(&mut ex, Side::Sell, 90.0, 5.0);
    let p = ex.account(a).unwrap().positions[0];
    assert_eq!((p.size, p.avg_entry), (-2.0, Some(90.0)));
    assert_eq!(p.realized_pnl, 15.0 - 45.0);
    // The mark is still 100 (no step yet): a short from 90 is 20 down.
    assert_eq!(p.unrealized_pnl, -20.0);
    let view = ex.account(a).unwrap();
    assert_eq!(view.equity, view.cash + -2.0 * 100.0);
}

#[test]
fn replace_quotes_swaps_both_sides_in_one_call() {
    let (mut ex, m) = quiet_exchange();
    let [mm, other] = [(); 2].map(|()| player(&mut ex, 100_000.0));
    let first = ex
        .replace_quotes(
            mm,
            m,
            Some(Quote::new(99.0, 5.0)),
            Some(Quote::new(101.0, 5.0)),
        )
        .unwrap();
    assert!(first.bid.is_some() && first.ask.is_some() && first.cancelled.is_empty());
    assert!(ex.quote_obligation_met(mm, m, 5.0, 2.0));
    assert!(!ex.quote_obligation_met(mm, m, 5.01, 2.0));
    assert!(!ex.quote_obligation_met(mm, m, 5.0, 1.99));
    let second = ex
        .replace_quotes(
            mm,
            m,
            Some(Quote::new(99.5, 3.0)),
            Some(Quote::new(100.5, 3.0)),
        )
        .unwrap();
    assert_eq!(
        second.cancelled,
        vec![first.bid.unwrap(), first.ask.unwrap()]
    );
    assert_eq!(ex.orders(mm).len(), 2);
    assert_eq!((ex.best_bid(m), ex.best_ask(m)), (Some(99.5), Some(100.5)));

    // A crowd order fills at once against the quote.
    let r = ex.submit(other, Order::market(m, Side::Buy, 1.0)).unwrap();
    assert_eq!((r.fills[0].maker, r.fills[0].price), (mm, 100.5));
    assert!(!ex.quote_obligation_met(mm, m, 3.0, 1.0));

    // An ask that would cross is refused and leaves no quote behind.
    ex.submit(other, Order::limit(m, Side::Buy, 100.0, 1.0))
        .unwrap();
    assert_eq!(
        ex.replace_quotes(
            mm,
            m,
            Some(Quote::new(98.0, 1.0)),
            Some(Quote::new(99.9, 1.0))
        ),
        Err(Reject::PostOnlyWouldCross)
    );
    assert!(ex.orders(mm).is_empty());
    // One side only is fine.
    let r = ex
        .replace_quotes(mm, m, None, Some(Quote::new(101.0, 1.0)))
        .unwrap();
    assert!(r.bid.is_none() && r.ask.is_some());
}

#[test]
fn bad_market_configs_are_refused() {
    use botshot_exchange::ConfigError;
    let mut ex = Exchange::new(1);
    ex.add_market(MarketConfig::spot("A", 100.0)).unwrap();
    assert_eq!(
        ex.add_market(MarketConfig::spot("A", 100.0)),
        Err(ConfigError::DuplicateName)
    );
    let mut c = MarketConfig::spot("B", 100.0);
    c.tick_size = 0.0;
    assert_eq!(ex.add_market(c), Err(ConfigError::BadTickSize));
    let mut c = MarketConfig::spot("B", 100.0);
    c.tick_size = 1e-9;
    c.lot_size = 1e-9;
    assert_eq!(ex.add_market(c), Err(ConfigError::IncompatibleGrids));
    let mut c = MarketConfig::contract("B", 100.0, 8.0, 104.0);
    c.kind = MarketKind::Contract {
        min: 10.0,
        max: 5.0,
    };
    assert_eq!(ex.add_market(c), Err(ConfigError::BadBounds));
    let mut c = MarketConfig::spot("B", 100.0);
    c.fees.taker = -0.1;
    assert_eq!(ex.add_market(c), Err(ConfigError::BadFee));
}
