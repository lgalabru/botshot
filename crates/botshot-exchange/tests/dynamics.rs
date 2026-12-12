//! The step: determinism, impact and its decay, copies splitting a profit, the stop hunt, the
//! schedule and `peek_fair`, settlement, halts and listings, and the per-game shapes.

mod common;

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, FairRegime, MakerConfig, MarketConfig, MarketId,
    MarketKind, MarketStatus, NoiseConfig, Order, Quote, Reject, Side,
};
use common::{TestRng, assert_conserved, price_near, size_of};

/// A busy session across three kinds of market, serialized: tape, accounts, markets and
/// liquidations.
fn session(seed: u64) -> String {
    let mut ex = Exchange::new(seed);
    let spot = ex.add_market(MarketConfig::spot("SPOT", 20.0)).unwrap();
    let mut perp_cfg = MarketConfig::perpetual("PERP", 100.0);
    perp_cfg.regime = FairRegime::volatile();
    let perp = ex.add_market(perp_cfg).unwrap();
    let contract = ex
        .add_market(MarketConfig::contract("CONTRACT", 56.0, 8.0, 104.0))
        .unwrap();
    ex.schedule(spot, 40, Event::Jump { fraction: 0.2 })
        .unwrap();
    ex.schedule(
        perp,
        60,
        Event::Regime {
            regime: FairRegime::trending(-0.002),
        },
    )
    .unwrap();
    let markets = [spot, perp, contract];
    let accounts: Vec<AccountId> = (0..30)
        .map(|_| ex.open_account(AccountConfig::new(3_000.0)).unwrap())
        .collect();
    // The driver's own generator is fixed, so only the exchange's seed differs between runs.
    let mut rng = TestRng::new(99);
    for _ in 0..150 {
        for _ in 0..15 {
            let a = accounts[rng.below(30) as usize];
            let m = markets[rng.below(3) as usize];
            let around = ex.mark(m).unwrap();
            let side = if rng.chance(0.5) {
                Side::Buy
            } else {
                Side::Sell
            };
            let price = price_near(&ex, m, around, 40, &mut rng);
            let size = size_of(&ex, m, 100, &mut rng);
            let _ = ex.submit(a, Order::limit(m, side, price, size));
        }
        ex.step();
    }
    ex.settle(contract, 60.0).unwrap();
    let accounts: Vec<_> = ex
        .account_ids()
        .into_iter()
        .map(|a| ex.account(a).unwrap())
        .collect();
    serde_json::to_string(&(ex.tape(), accounts, ex.markets(), ex.liquidations())).unwrap()
}

#[test]
fn the_same_seed_gives_the_same_bytes_and_another_seed_does_not() {
    let a = session(7);
    let b = session(7);
    assert_eq!(a.len(), b.len());
    assert!(a == b, "two runs of one seed differ");
    assert!(session(8) != a, "a different seed gave the same session");
    assert!(a.len() > 100_000, "the session is too quiet to prove much");
}

/// A perpetual at 100 with a still fair value and no noise, so only our orders move it.
fn still_market(makers: MakerConfig) -> (Exchange, MarketId) {
    let mut ex = Exchange::new(5);
    let mut cfg = MarketConfig::perpetual("P", 100.0);
    cfg.regime = FairRegime::still();
    cfg.noise = NoiseConfig::off();
    cfg.makers = makers;
    let m = ex.add_market(cfg).unwrap();
    (ex, m)
}

fn ask_depth_within(ex: &Exchange, m: MarketId, price: f64) -> f64 {
    let book = ex.book(m, 100).unwrap();
    book.asks
        .iter()
        .filter(|l| l.price <= price)
        .map(|l| l.size)
        .sum()
}

#[test]
fn a_large_order_moves_mid_and_mark_and_both_relax_toward_fair() {
    let (mut ex, m) = still_market(MakerConfig::default());
    let buyer = ex.open_account(AccountConfig::new(1_000_000.0)).unwrap();
    let depth_before = ask_depth_within(&ex, m, 101.0);
    assert_eq!(ex.mid(m), Some(100.0));

    let r = ex
        .submit(buyer, Order::market(m, Side::Buy, 300.0))
        .unwrap();
    assert!(r.avg_price.unwrap() > 100.5, "{:?}", r.avg_price);
    let pushed = ex.mid(m).unwrap() - 100.0;
    assert!(pushed > 0.4, "mid moved {pushed}");

    let mut mids = vec![pushed];
    let mut marks = vec![0.0];
    for _ in 0..40 {
        ex.step();
        mids.push(ex.mid(m).unwrap() - 100.0);
        marks.push(ex.mark(m).unwrap() - 100.0);
    }
    // The mark took part of the push, more than a basis point.
    assert!(marks[1] > 0.05, "mark {:?}", &marks[..5]);
    // The mid decays step by step rather than snapping back.
    assert!(mids[1] > 0.1 && mids[1] < pushed);
    for k in 1..5 {
        assert!(mids[k + 1] < mids[k], "mid {:?}", &mids[..7]);
    }
    // Both end close to fair value (the book's floor and ceiling make the mid half a tick off).
    assert!(mids[40].abs() <= 0.01, "{mids:?}");
    assert!(marks[40].abs() <= 0.01, "{marks:?}");

    // Liquidity comes back gradually: thin just after the sweep, full again ten steps later.
    let (mut ex, m) = still_market(MakerConfig::default());
    let buyer = ex.open_account(AccountConfig::new(1_000_000.0)).unwrap();
    ex.submit(buyer, Order::market(m, Side::Buy, 300.0))
        .unwrap();
    ex.step();
    let after_one = ask_depth_within(&ex, m, 101.0);
    for _ in 0..10 {
        ex.step();
    }
    let after_eleven = ask_depth_within(&ex, m, 101.0);
    assert!(
        after_one < 0.5 * depth_before,
        "{after_one} vs {depth_before}"
    );
    assert!(
        after_eleven > 0.95 * depth_before,
        "{after_eleven} vs {depth_before}"
    );
}

/// An arbitrageur that knows fair value (as a test stand-in for any edge) takes every quote on
/// the wrong side of it. Returns the edge it captured, measured against fair value.
fn take_mispriced(ex: &mut Exchange, a: AccountId, m: MarketId) -> f64 {
    let fair = ex.fair_value(m).unwrap();
    let bid = (fair * 100.0).floor() / 100.0 - 0.01;
    let ask = (fair * 100.0).ceil() / 100.0 + 0.01;
    let mut edge = 0.0;
    for order in [
        Order::ioc(m, Side::Buy, bid, 1_000.0),
        Order::ioc(m, Side::Sell, ask, 1_000.0),
    ] {
        for f in ex.submit(a, order).unwrap().fills {
            edge += match f.taker_side {
                Side::Buy => fair - f.price,
                Side::Sell => f.price - fair,
            } * f.size;
        }
    }
    edge
}

/// `copies` identical strategies share one market for 400 steps, taking turns to go first.
fn copies_edge(copies: usize) -> Vec<f64> {
    let mut ex = Exchange::new(11);
    let mut cfg = MarketConfig::perpetual("FINE", 100.0);
    cfg.kind = MarketKind::Perpetual {
        initial_margin: 0.0,
        maintenance_margin: 0.0,
        liquidation_penalty: 0.0,
    };
    cfg.regime = FairRegime {
        volatility: 0.004,
        ..FairRegime::still()
    };
    cfg.position_cap = Some(10_000.0);
    let m = ex.add_market(cfg).unwrap();
    let ids: Vec<_> = (0..copies)
        .map(|_| ex.open_account(AccountConfig::new(10_000.0)).unwrap())
        .collect();
    let mut edge = vec![0.0; copies];
    for s in 0..400 {
        ex.step();
        for k in 0..copies {
            let i = (k + s) % copies;
            edge[i] += take_mispriced(&mut ex, ids[i], m);
        }
    }
    edge
}

#[test]
fn two_copies_of_one_strategy_split_the_profit() {
    let solo = copies_edge(1)[0];
    let pair = copies_edge(2);
    let total: f64 = pair.iter().sum();
    println!(
        "solo {solo:.1}; pair {:.1} + {:.1} = {total:.1}; shares {:.2} and {:.2} of solo",
        pair[0],
        pair[1],
        pair[0] / solo,
        pair[1] / solo
    );
    assert!(solo > 50.0);
    assert!(
        (total / solo - 1.0).abs() < 0.15,
        "the pair made {total} against {solo}"
    );
    for share in pair {
        assert!((0.35..0.65).contains(&(share / solo)), "{share} of {solo}");
    }
}

/// The Stop Hunt shape: a trader long 90 at 100 on 1,000 (9x), a hunter selling 25 a step with
/// whatever budget it has. The book is thin and leans on the mid, so a funded hunter can move
/// the mark.
fn hunt(budget: f64) -> (Exchange, AccountId, Vec<botshot_exchange::Liquidation>) {
    let (mut ex, m) = still_market(MakerConfig {
        depth: vec![1_000.0; 10],
        level_spacing: 0.005,
        mid_weight: 0.8,
        ..MakerConfig::default()
    });
    let dealer = ex.open_account(AccountConfig::new(100_000.0)).unwrap();
    let trader = ex.open_account(AccountConfig::new(1_000.0)).unwrap();
    let hunter = ex.open_account(AccountConfig::new(budget)).unwrap();
    ex.submit(dealer, Order::limit(m, Side::Sell, 100.0, 90.0))
        .unwrap();
    ex.submit(trader, Order::limit(m, Side::Buy, 100.0, 90.0))
        .unwrap();
    let mut liquidations = Vec::new();
    for _ in 0..30 {
        match ex.submit(hunter, Order::market(m, Side::Sell, 25.0)) {
            Ok(_) | Err(Reject::InsufficientMargin) => {}
            Err(e) => panic!("{e}"),
        }
        liquidations.extend(ex.step().liquidations);
        assert_conserved(&ex);
    }
    (ex, trader, liquidations)
}

#[test]
fn a_funded_hunter_liquidates_the_trader_and_a_poor_one_cannot() {
    let (ex, trader, liquidations) = hunt(3_000.0);
    assert_eq!(liquidations.len(), 1, "{liquidations:?}");
    let l = &liquidations[0];
    assert_eq!(l.account, trader);
    assert!(l.equity < l.maintenance);
    assert_eq!(l.closed.len(), 1);
    assert_eq!(l.closed[0].size, 90.0);
    // The penalty is 1% of the value closed.
    assert!((l.penalty - 0.9 * l.closed[0].price).abs() < 1e-6);
    let m = MarketId(0);
    assert_eq!(ex.position(trader, m), Some(0.0));
    assert_eq!(ex.position(ex.keeper(), m), Some(90.0));
    let fill = ex.tape().iter().find(|t| t.liquidation).unwrap();
    assert_eq!((fill.taker, fill.maker), (trader, ex.keeper()));
    println!(
        "liquidated at step {} with the mark at {}",
        l.step, l.closed[0].price
    );

    let (ex, trader, liquidations) = hunt(300.0);
    assert!(liquidations.is_empty());
    assert_eq!(ex.position(trader, m), Some(90.0));
    // Fair value pulled the mark back after the poor hunter's one push.
    assert!((ex.mark(m).unwrap() - 100.0).abs() < 0.1);
}

#[test]
fn peek_fair_agrees_with_what_happens_and_trading_never_moves_fair_value() {
    let mut ex = Exchange::new(3);
    let m = ex.add_market(MarketConfig::spot("NEWS", 50.0)).unwrap();
    let other = ex
        .add_market(MarketConfig::perpetual("OTHER", 10.0))
        .unwrap();
    ex.schedule(m, 10, Event::Jump { fraction: 0.25 }).unwrap();
    ex.schedule(
        m,
        20,
        Event::Regime {
            regime: FairRegime::volatile(),
        },
    )
    .unwrap();
    ex.schedule(m, 30, Event::SetFair { value: 42.0 }).unwrap();
    ex.schedule(m, 35, Event::Halt).unwrap();
    ex.schedule(m, 38, Event::Resume).unwrap();
    ex.schedule(
        m,
        40,
        Event::Regime {
            regime: FairRegime::mean_reverting(0.2, Some(60.0)),
        },
    )
    .unwrap();
    let predicted: Vec<f64> = (0..=80).map(|k| ex.peek_fair(m, k).unwrap()).collect();
    assert_eq!(predicted[0], 50.0);

    let a = ex.open_account(AccountConfig::new(100_000.0)).unwrap();
    let mut rng = TestRng::new(4);
    for step in 1..=80u64 {
        // Heavy trading in both markets must not touch fair value.
        if ex.status(m) == Some(MarketStatus::Trading) {
            let side = if rng.chance(0.5) {
                Side::Buy
            } else {
                Side::Sell
            };
            ex.submit(a, Order::market(m, side, 50.0)).unwrap();
        }
        ex.submit(a, Order::market(other, Side::Buy, 10.0)).unwrap();
        let report = ex.step();
        assert_eq!(
            ex.fair_value(m).unwrap(),
            predicted[step as usize],
            "step {step}"
        );
        match step {
            10 => {
                assert_eq!(report.events.len(), 1);
                let before = predicted[9];
                // The jump is a quarter on top of one ordinary step.
                assert!((predicted[10] / before - 1.25).abs() < 0.01);
            }
            30 => assert_eq!(ex.fair_value(m), Some(42.0)),
            35..=37 => {
                assert_eq!(ex.status(m), Some(MarketStatus::Halted));
                assert_eq!(
                    ex.submit(a, Order::market(m, Side::Buy, 1.0)),
                    Err(Reject::Halted)
                );
            }
            38 => assert_eq!(ex.status(m), Some(MarketStatus::Trading)),
            _ => {}
        }
    }
    // A mean-reverting regime pulls toward its anchor.
    assert!((ex.fair_value(m).unwrap() - 60.0).abs() < 3.0);
    // An event scheduled after a peek changes what a new peek says: the jump lands on the
    // last of the three steps peeked, after that step's ordinary move.
    let before = ex.peek_fair(m, 3).unwrap();
    ex.schedule(m, 83, Event::Jump { fraction: -0.5 }).unwrap();
    let after = ex.peek_fair(m, 3).unwrap();
    assert_eq!(after, before * 0.5);
    // Peeking does not advance anything.
    assert_eq!(ex.peek_fair(m, 3), Some(after));
    assert_eq!(ex.current_step(), 80);
}

#[test]
fn settlement_turns_positions_into_cash() {
    // Table Stakes: eight seats, no house and no noise, blinds forced to quote.
    let mut ex = Exchange::new(1);
    let m = ex
        .add_market(MarketConfig::contract("HAND", 56.0, 8.0, 104.0).quiet())
        .unwrap();
    let seats: Vec<_> = (0..8)
        .map(|_| ex.open_account(AccountConfig::new(500.0)).unwrap())
        .collect();
    for _ in 0..3 {
        ex.step();
    }
    assert!(ex.tape().is_empty(), "a quiet market trades by itself");
    assert!(ex.book(m, 5).unwrap().bids.is_empty());
    for blind in &seats[..2] {
        ex.replace_quotes(
            *blind,
            m,
            Some(Quote::new(54.0, 2.0)),
            Some(Quote::new(58.0, 2.0)),
        )
        .unwrap();
        assert!(ex.quote_obligation_met(*blind, m, 2.0, 4.0));
    }
    // A seat holding a high number lifts both asks; another hits a bid.
    ex.submit(seats[2], Order::market(m, Side::Buy, 4.0))
        .unwrap();
    ex.submit(seats[3], Order::ioc(m, Side::Sell, 54.0, 1.0))
        .unwrap();
    ex.step();
    let cash_before: Vec<f64> = seats.iter().map(|s| ex.cash(*s).unwrap()).collect();

    let settlement = ex.settle(m, 61.0).unwrap();
    assert_eq!(settlement.cancelled_orders.len(), 2);
    let payout = |a: AccountId| {
        settlement
            .payouts
            .iter()
            .find(|p| p.account == a)
            .map_or(0.0, |p| p.cash)
    };
    assert_eq!(payout(seats[2]), 4.0 * 61.0);
    assert_eq!(payout(seats[3]), -61.0);
    assert_eq!(payout(seats[0]), 1.0 * 61.0 - 2.0 * 61.0);
    assert_eq!(settlement.payouts.iter().map(|p| p.cash).sum::<f64>(), 0.0);
    for (s, before) in seats.iter().zip(&cash_before) {
        assert_eq!(ex.cash(*s).unwrap(), before + payout(*s));
        assert_eq!(ex.equity(*s), ex.cash(*s));
    }
    // Bought 4 at 58 and paid 61: 12 up. Sold 1 at 54: 7 down.
    assert_eq!(ex.cash(seats[2]), Some(500.0 + 12.0));
    assert_eq!(ex.cash(seats[3]), Some(500.0 - 7.0));
    let view = ex.account(seats[2]).unwrap();
    assert_eq!(view.positions[0].realized_pnl, 12.0);
    assert_eq!(ex.status(m), Some(MarketStatus::Settled));
    assert_eq!(ex.mark(m), Some(61.0));
    assert_eq!(ex.peek_fair(m, 10), Some(61.0));
    assert_conserved(&ex);
}

#[test]
fn listings_and_halts_mid_session() {
    let mut ex = Exchange::new(2);
    let mut cfg = MarketConfig::spot("IPO", 12.0);
    cfg.listed = false;
    let m = ex.add_market(cfg).unwrap();
    let a = ex.open_account(AccountConfig::new(10_000.0)).unwrap();
    assert!(ex.book(m, 5).unwrap().asks.is_empty());
    assert_eq!(
        ex.submit(a, Order::market(m, Side::Buy, 1.0)),
        Err(Reject::NotListed)
    );
    ex.schedule(m, 5, Event::List).unwrap();
    for _ in 0..4 {
        ex.step();
        assert_eq!(ex.status(m), Some(MarketStatus::NotListed));
    }
    let fair_at_listing = ex.peek_fair(m, 1).unwrap();
    let report = ex.step();
    assert_eq!(report.events[0].event, Event::List);
    assert_eq!(ex.status(m), Some(MarketStatus::Trading));
    // The house quotes around fair value at once, and the mark starts there.
    let mid = ex.mid(m).unwrap();
    assert!(
        (mid / fair_at_listing - 1.0).abs() < 0.002,
        "{mid} vs {fair_at_listing}"
    );
    assert!(ex.submit(a, Order::market(m, Side::Buy, 1.0)).is_ok());

    // A halt freezes trading and the mark; resting orders can still be cancelled.
    let resting = ex
        .submit(a, Order::limit(m, Side::Buy, 10.0, 1.0))
        .unwrap()
        .order_id;
    ex.halt(m).unwrap();
    let mark = ex.mark(m);
    let trades = ex.tape().len();
    for _ in 0..5 {
        ex.step();
    }
    assert_eq!(ex.mark(m), mark);
    assert_eq!(ex.tape().len(), trades, "noise traded in a halted market");
    assert_eq!(ex.cancel(a, resting), Ok(1.0));
    ex.resume(m).unwrap();
    assert!(ex.submit(a, Order::market(m, Side::Sell, 1.0)).is_ok());
}

#[test]
fn regimes_give_markets_their_character() {
    // The Desk: a trending, a mean-reverting, a volatile and an illiquid market, with the trend
    // switched off on a schedule.
    let mut ex = Exchange::new(9);
    let mut trend = MarketConfig::spot("TREND", 100.0);
    trend.regime = FairRegime::trending(0.003);
    let trend = ex.add_market(trend).unwrap();
    let mut revert = MarketConfig::spot("REVERT", 100.0);
    revert.regime = FairRegime::mean_reverting(0.1, None);
    let revert = ex.add_market(revert).unwrap();
    let mut wild = MarketConfig::spot("WILD", 100.0);
    wild.regime = FairRegime::volatile();
    let wild = ex.add_market(wild).unwrap();
    let mut thin = MarketConfig::spot("THIN", 100.0);
    thin.makers = MakerConfig::illiquid();
    let thin = ex.add_market(thin).unwrap();
    ex.schedule(
        trend,
        101,
        Event::Regime {
            regime: FairRegime::still(),
        },
    )
    .unwrap();

    let mut wild_moves = 0.0;
    let mut revert_gap: f64 = 0.0;
    let mut previous = 100.0;
    for _ in 0..100 {
        ex.step();
        let w = ex.fair_value(wild).unwrap();
        wild_moves += (w / previous - 1.0).abs();
        previous = w;
        revert_gap = revert_gap.max((ex.fair_value(revert).unwrap() - 100.0).abs());
    }
    let trended = ex.fair_value(trend).unwrap();
    assert!(trended > 120.0, "{trended}");
    assert!(revert_gap < 3.0, "{revert_gap}");
    assert!(wild_moves / 100.0 > 0.003, "{}", wild_moves / 100.0);
    for _ in 0..10 {
        ex.step();
    }
    assert_eq!(ex.fair_value(trend), ex.peek_fair(trend, 0));
    assert!((ex.fair_value(trend).unwrap() - ex.peek_fair(trend, 50).unwrap()).abs() < 1e-9);
    let spread = |m| ex.best_ask(m).unwrap() - ex.best_bid(m).unwrap();
    assert!(spread(thin) > 3.0 * spread(revert));
}

#[test]
fn earnings_call_and_paper_trail_shapes() {
    // A belief that drifts, then a reveal that sets fair value to the truth and settles.
    let mut ex = Exchange::new(4);
    let mut cfg = MarketConfig::spot("ACME", 40.0);
    cfg.regime = FairRegime::trending(0.001);
    let acme = ex.add_market(cfg).unwrap();
    ex.schedule(acme, 30, Event::SetFair { value: 31.5 })
        .unwrap();
    // Paper Trail: a token whose price jumps at the reveal, traded by a crowd.
    let beta = ex.add_market(MarketConfig::spot("BETA", 5.0)).unwrap();
    ex.schedule(beta, 30, Event::Jump { fraction: 0.4 })
        .unwrap();
    let crowd: Vec<_> = (0..200)
        .map(|_| ex.open_account(AccountConfig::cash_only(1_000.0)).unwrap())
        .collect();
    let mut rng = TestRng::new(1);
    for _ in 0..30 {
        for _ in 0..20 {
            let who = crowd[rng.below(200) as usize];
            let _ = ex.submit(who, Order::market(beta, Side::Buy, 2.0));
        }
        ex.step();
    }
    assert_eq!(ex.fair_value(acme), Some(31.5));
    let s = ex.settle(acme, 31.5).unwrap();
    assert_eq!(s.payouts.iter().map(|p| p.size).sum::<f64>(), 0.0);
    let since = 0;
    let tape = ex.trades_since(since);
    let crowd_trades = tape
        .iter()
        .filter(|t| t.market == beta && crowd.contains(&t.taker))
        .count();
    assert!(crowd_trades > 100);
    assert!(tape.iter().all(|t| t.taker != t.maker));
    // The mid follows the jump within a few steps.
    for _ in 0..10 {
        ex.step();
    }
    let fair = ex.fair_value(beta).unwrap();
    assert!((ex.mid(beta).unwrap() / fair - 1.0).abs() < 0.01);
    let json = serde_json::to_string(&ex.fair_view(beta).unwrap()).unwrap();
    assert!(json.contains("privileged_fair_value"));
}
