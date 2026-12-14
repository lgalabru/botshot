//! The four roles as strategies: what a stock agent does each step, fully determined by its
//! market and the match's settings. The pure parts (quotes, the trend's target, the arb's state)
//! take plain numbers so they can be tested on scripted prices; [`act`] runs them on the world.

use botshot_exchange::{AccountId, Order, Side};
use serde::Serialize;

use super::settings::Rules;
use super::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Role {
    Maker,
    Trend,
    Arb,
    Scout,
}

pub(crate) const ROLES: [Role; 4] = [Role::Maker, Role::Trend, Role::Arb, Role::Scout];

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Maker => "maker",
            Self::Trend => "trend",
            Self::Arb => "arb",
            Self::Scout => "scout",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        ROLES.into_iter().find(|r| r.as_str() == text)
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Where an agent works: a market, a pair or a sector, by index into the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Market(usize),
    Pair(usize),
    Sector(&'static str),
}

/// The strategies' settings, read once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tune {
    pub leverage: f64,
    pub spread_frac: f64,
    pub size_frac: f64,
    pub max_inv: f64,
    /// The trend's band as a fraction.
    pub band: f64,
    /// The arb's window in steps.
    pub window: usize,
    pub entry: f64,
    pub exit: f64,
    pub stop: f64,
    /// How far through the mark a closing order may fill, as a fraction.
    pub close_slip: f64,
}

/// How far beyond the house's half-spread a trend or arb order may fill: 0.3% through the
/// mark on a thick book, 0.6% on a thin one.
pub(crate) const TAKE_SLIP: f64 = 0.002;
/// The share of its margin an agent works with. A full-cap order at a price through the mark
/// asks for more margin than the account has and is refused, every step, so an agent whose
/// signal saturates would never trade.
pub(crate) const MARGIN_USE: f64 = 0.9;
/// How many of the book's half-spreads past the mark a trend agent's order may fill.
pub(crate) const TREND_REACH: f64 = 3.0;
/// A trend agent trades when its target is this share of its cap away.
pub(crate) const TREND_STEP: f64 = 0.05;

impl Tune {
    pub fn read(rules: &Rules) -> Self {
        Self {
            leverage: rules.leverage,
            spread_frac: rules.maker_spread_frac,
            size_frac: rules.maker_size_frac,
            max_inv: rules.maker_max_inv,
            band: rules.trend_band_bps / 10_000.0,
            window: rules.steps(rules.arb_window_ms) as usize,
            entry: rules.arb_entry_z,
            exit: rules.arb_exit_z,
            stop: rules.arb_stop_z,
            close_slip: rules.close_slip_bps as f64 / 10_000.0,
        }
    }
}

/// The arb's state between steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ArbState {
    Flat,
    /// +1: long the follower, short the leader (the follower is cheap). −1: the reverse.
    Open(i8),
    /// Stopped out: waits for the pair to come back inside the exit band.
    Stopped,
}

pub(crate) fn floor_tick(x: f64) -> f64 {
    ((x * 100.0) + 1e-9).floor() / 100.0
}

pub(crate) fn ceil_tick(x: f64) -> f64 {
    ((x * 100.0) - 1e-9).ceil() / 100.0
}

/// Whole lots of 0.01, rounded toward zero.
pub(crate) fn lots(x: f64) -> f64 {
    let n = (x.abs() * 100.0 + 1e-9).floor() / 100.0;
    n.copysign(x)
}

/// One side of a maker's quote, `(price, size)`, if it posts that side.
pub(crate) type Quote = Option<(f64, f64)>;

/// A maker's two quotes as `(price, size)`: around the mark by `s = spread_frac × half_spread`,
/// shifted against its inventory by `k = s × mark × inv / cap`; only the reducing side past
/// `max_inv × cap`.
pub(crate) fn maker_quotes(
    mark: f64,
    half_spread: f64,
    inv: f64,
    cap: f64,
    tune: &Tune,
) -> (Quote, Quote) {
    if cap <= 0.0 || mark <= 0.0 {
        return (None, None);
    }
    let s = tune.spread_frac * half_spread;
    let k = s * mark * inv / cap;
    let size = lots(tune.size_frac * cap);
    let full = inv.abs() >= tune.max_inv * cap;
    let bid_price = floor_tick(mark * (1.0 - s) - k);
    let ask_price = ceil_tick(mark * (1.0 + s) - k).max(bid_price + 0.01);
    let bid = (!(full && inv > 0.0) && size > 0.0 && bid_price > 0.0).then_some((bid_price, size));
    let ask = (!(full && inv < 0.0) && size > 0.0).then_some((ask_price, size));
    (bid, ask)
}

/// The trend agent's target position: the signal over its band, clamped, nothing inside a
/// quarter band.
pub(crate) fn trend_target(fast: f64, slow: f64, cap: f64, tune: &Tune) -> f64 {
    if slow <= 0.0 || cap <= 0.0 {
        return 0.0;
    }
    let sig = (fast - slow) / slow;
    if sig.abs() < tune.band / 4.0 {
        return 0.0;
    }
    (sig / tune.band).clamp(-1.0, 1.0) * cap
}

/// The arb's next state and the direction it wants to hold (0 flat).
pub(crate) fn arb_next(state: ArbState, z: Option<f64>, tune: &Tune) -> ArbState {
    let Some(z) = z else {
        return state;
    };
    match state {
        ArbState::Flat if z >= tune.stop || z <= -tune.stop => ArbState::Stopped,
        ArbState::Flat if z >= tune.entry => ArbState::Open(-1),
        ArbState::Flat if z <= -tune.entry => ArbState::Open(1),
        ArbState::Open(_) if z.abs() >= tune.stop => ArbState::Stopped,
        ArbState::Open(_) if z.abs() <= tune.exit => ArbState::Flat,
        ArbState::Stopped if z.abs() <= tune.exit => ArbState::Flat,
        other => other,
    }
}

/// What an agent is doing this step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Duty {
    Work,
    /// Closing everything: a recall or a move.
    Close,
}

/// One agent as the strategies see it.
#[derive(Debug, Clone)]
pub(crate) struct Bot {
    pub account: AccountId,
    pub role: Role,
    pub place: Place,
    pub arb: ArbState,
}

/// The agent's equity, cap and mark in market `m`.
fn sizing(world: &World, bot: &Bot, m: usize, tune: &Tune) -> (f64, f64) {
    let equity = world.ex.equity(bot.account).unwrap_or(0.0);
    let mark = world.mark(m);
    let cap = if equity > 0.0 && mark > 0.0 {
        MARGIN_USE * tune.leverage * equity / mark
    } else {
        0.0
    };
    (mark, cap)
}

fn position(world: &World, bot: &Bot, m: usize) -> f64 {
    world
        .ex
        .position(bot.account, world.mkts[m].id)
        .unwrap_or(0.0)
}

/// An immediate-or-cancel order for `size` (signed) through the mark by `slip`.
fn take(world: &mut World, bot: &Bot, m: usize, size: f64, slip: f64) {
    let size = lots(size);
    if size == 0.0 || !world.trading(m) {
        return;
    }
    let mark = world.mark(m);
    let (side, price) = if size > 0.0 {
        (Side::Buy, ceil_tick(mark * (1.0 + slip)))
    } else {
        (Side::Sell, floor_tick(mark * (1.0 - slip)).max(0.01))
    };
    let order = Order::ioc(world.mkts[m].id, side, price, size.abs());
    // A refusal (margin, a halt that landed this step) is retried next step.
    let _ = world.ex.submit(bot.account, order);
}

fn take_slip(world: &World, m: usize) -> f64 {
    TAKE_SLIP + world.mkts[m].spec.book.half_spread()
}

/// A trend agent reaches further: a thin book's touch is often well outside the house's
/// half-spread once the noise has taken the inner levels, and an order that cannot reach it
/// never fills, so the trend agent on a thin market would sit flat through its trend.
fn trend_slip(world: &World, m: usize) -> f64 {
    TAKE_SLIP + TREND_REACH * world.mkts[m].spec.book.half_spread()
}

/// Every market an agent can hold a position in.
fn legs(world: &World, place: Place) -> Vec<usize> {
    match place {
        Place::Market(m) => vec![m],
        Place::Pair(p) => vec![world.pairs[p].leader, world.pairs[p].follower],
        Place::Sector(_) => Vec::new(),
    }
}

/// Whether the agent holds no position and has no order resting anywhere.
pub(crate) fn is_flat(world: &World, bot: &Bot) -> bool {
    world.ex.orders(bot.account).is_empty()
        && world
            .mkts
            .iter()
            .all(|m| world.ex.position_lots(bot.account, m.id).unwrap_or(0) == 0)
}

/// Step (5) for one agent.
pub(crate) fn act(world: &mut World, bot: &mut Bot, duty: Duty, tune: &Tune) {
    if duty == Duty::Close {
        close(world, bot, tune);
        return;
    }
    match (bot.role, bot.place) {
        (Role::Maker, Place::Market(m)) => {
            if !world.trading(m) {
                return;
            }
            let id = world.mkts[m].id;
            let (mark, cap) = sizing(world, bot, m, tune);
            let inv = position(world, bot, m);
            let half = world.mkts[m].spec.book.half_spread();
            let (bid, ask) = maker_quotes(mark, half, inv, cap, tune);
            let _ = world.ex.cancel_market(bot.account, id);
            // Each side on its own: a quote that would cross the book is skipped, not both.
            if let Some((price, size)) = bid {
                let _ = world
                    .ex
                    .submit(bot.account, Order::post_only(id, Side::Buy, price, size));
            }
            if let Some((price, size)) = ask {
                let _ = world
                    .ex
                    .submit(bot.account, Order::post_only(id, Side::Sell, price, size));
            }
        }
        (Role::Trend, Place::Market(m)) => {
            if !world.trading(m) {
                return;
            }
            let (_, cap) = sizing(world, bot, m, tune);
            let inv = position(world, bot, m);
            let mk = &world.mkts[m];
            let target = trend_target(mk.ema_fast, mk.ema_slow, cap, tune);
            if (target - inv).abs() >= TREND_STEP * cap && cap > 0.0 {
                let slip = trend_slip(world, m);
                take(world, bot, m, target - inv, slip);
            }
        }
        (Role::Arb, Place::Pair(p)) => {
            let (l, f) = (world.pairs[p].leader, world.pairs[p].follower);
            if !(world.trading(l) && world.trading(f)) {
                return;
            }
            bot.arb = arb_next(bot.arb, world.z(p, tune.window), tune);
            let dir = match bot.arb {
                ArbState::Open(d) => f64::from(d),
                _ => 0.0,
            };
            let equity = world.ex.equity(bot.account).unwrap_or(0.0).max(0.0);
            let notional = MARGIN_USE * tune.leverage * equity / 2.0;
            for (m, sign) in [(f, dir), (l, -dir)] {
                let mark = world.mark(m);
                let target = if mark > 0.0 {
                    sign * notional / mark
                } else {
                    0.0
                };
                let inv = position(world, bot, m);
                // Small differences are left alone, so a held pair does not churn.
                if (target - inv).abs() * mark >= TREND_STEP * notional.max(1.0) || target == 0.0 {
                    let slip = take_slip(world, m);
                    take(world, bot, m, target - inv, slip);
                }
            }
        }
        _ => {}
    }
}

/// Cancels everything and sends one order per open position, whole size, through the mark by
/// the closing slip; a halted market waits for its resume.
fn close(world: &mut World, bot: &mut Bot, tune: &Tune) {
    let _ = world.ex.cancel_all(bot.account);
    bot.arb = ArbState::Flat;
    let mut held = legs(world, bot.place);
    for m in 0..world.mkts.len() {
        if !held.contains(&m) && position(world, bot, m) != 0.0 {
            held.push(m);
        }
    }
    for m in held {
        let inv = position(world, bot, m);
        if inv != 0.0 && world.trading(m) {
            take(world, bot, m, -inv, tune.close_slip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tune() -> Tune {
        Tune {
            leverage: 3.0,
            spread_frac: 0.6,
            size_frac: 0.1,
            max_inv: 0.8,
            band: 0.004,
            window: 120,
            entry: 2.0,
            exit: 0.5,
            stop: 4.0,
            close_slip: 0.01,
        }
    }

    #[test]
    fn a_maker_quotes_inside_the_house_and_leans_against_its_inventory() {
        let t = tune();
        let (bid, ask) = maker_quotes(100.0, 0.001, 0.0, 600.0, &t);
        assert_eq!(bid, Some((99.94, 60.0)));
        assert_eq!(ask, Some((100.06, 60.0)));
        // Long half its cap: both quotes shift down by s × mark × 0.5 = 0.03.
        let (bid, ask) = maker_quotes(100.0, 0.001, 300.0, 600.0, &t);
        assert_eq!(bid.unwrap().0, 99.91);
        assert_eq!(ask.unwrap().0, 100.03);
        // Past 80% of its cap long, only the ask.
        let (bid, ask) = maker_quotes(100.0, 0.001, 500.0, 600.0, &t);
        assert!(bid.is_none() && ask.is_some());
        let (bid, ask) = maker_quotes(100.0, 0.001, -500.0, 600.0, &t);
        assert!(bid.is_some() && ask.is_none());
        assert_eq!(maker_quotes(100.0, 0.001, 0.0, 0.0, &t), (None, None));
    }

    #[test]
    fn a_trend_agent_follows_its_averages_and_sits_out_a_flat_market() {
        let t = tune();
        assert_eq!(trend_target(100.0, 100.0, 600.0, &t), 0.0);
        // A signal of 5 bps is under a quarter of the 40 bps band.
        assert_eq!(trend_target(100.05, 100.0, 600.0, &t), 0.0);
        let half = trend_target(100.2, 100.0, 600.0, &t);
        assert!((half - 300.0).abs() < 1e-6, "{half}");
        assert_eq!(trend_target(101.0, 100.0, 600.0, &t), 600.0);
        assert_eq!(trend_target(99.0, 100.0, 600.0, &t), -600.0);
    }

    #[test]
    fn an_arb_enters_exits_and_stops_on_the_z_score() {
        let t = tune();
        let mut s = ArbState::Flat;
        for (z, want) in [
            (1.0, ArbState::Flat),
            (2.1, ArbState::Open(-1)),
            (3.0, ArbState::Open(-1)),
            (0.4, ArbState::Flat),
            (-2.5, ArbState::Open(1)),
            (-4.2, ArbState::Stopped),
            (-2.5, ArbState::Stopped),
            (0.3, ArbState::Flat),
            (5.0, ArbState::Stopped),
        ] {
            s = arb_next(s, Some(z), &t);
            assert_eq!(s, want, "at z {z}");
        }
        assert_eq!(arb_next(ArbState::Open(1), None, &t), ArbState::Open(1));
    }

    #[test]
    fn prices_and_sizes_land_on_the_grid() {
        assert_eq!(floor_tick(99.999), 99.99);
        assert_eq!(ceil_tick(100.001), 100.01);
        assert_eq!(ceil_tick(100.0), 100.0);
        assert_eq!(lots(-12.345), -12.34);
        assert_eq!(lots(0.004), 0.0);
    }
}
