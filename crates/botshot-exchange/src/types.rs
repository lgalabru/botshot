//! Identifiers, orders, rejections, the tape and the serializable views.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::config::{Event, Fees, MarketKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MarketId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OrderId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Buy,
    Sell,
}

impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Self::Buy => Self::Sell,
            Self::Sell => Self::Buy,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeInForce {
    /// Good till cancelled: what does not match rests.
    Gtc,
    /// Immediate or cancel: what does not match is dropped.
    Ioc,
    /// Rests in full or is rejected; it never takes liquidity.
    PostOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OrderType {
    Limit {
        price: f64,
        tif: TimeInForce,
    },
    /// Takes whatever the book offers, at any price, and drops the rest.
    Market,
}

/// An incoming order. Prices and sizes must sit on the market's tick and lot grids.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub market: MarketId,
    pub side: Side,
    pub size: f64,
    #[serde(flatten)]
    pub kind: OrderType,
}

impl Order {
    pub fn limit(market: MarketId, side: Side, price: f64, size: f64) -> Self {
        Self::with_tif(market, side, price, size, TimeInForce::Gtc)
    }

    pub fn ioc(market: MarketId, side: Side, price: f64, size: f64) -> Self {
        Self::with_tif(market, side, price, size, TimeInForce::Ioc)
    }

    pub fn post_only(market: MarketId, side: Side, price: f64, size: f64) -> Self {
        Self::with_tif(market, side, price, size, TimeInForce::PostOnly)
    }

    pub fn market(market: MarketId, side: Side, size: f64) -> Self {
        Self {
            market,
            side,
            size,
            kind: OrderType::Market,
        }
    }

    fn with_tif(market: MarketId, side: Side, price: f64, size: f64, tif: TimeInForce) -> Self {
        Self {
            market,
            side,
            size,
            kind: OrderType::Limit { price, tif },
        }
    }
}

/// One side of a two-sided quote.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub price: f64,
    pub size: f64,
}

impl Quote {
    pub fn new(price: f64, size: f64) -> Self {
        Self { price, size }
    }
}

/// Why a call was refused. A refused call changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reject {
    UnknownAccount,
    UnknownMarket,
    UnknownOrder,
    NotYourOrder,
    NotListed,
    Halted,
    Settled,
    /// The price is not a whole number of ticks.
    BadTick,
    /// The price is zero, negative, or outside a contract's bounds.
    BadPrice,
    /// The size is zero, negative, or not a whole number of lots.
    BadSize,
    BadAmount,
    PostOnlyWouldCross,
    /// A bid at or above the ask in one quote.
    CrossedQuote,
    InsufficientCash,
    InsufficientMargin,
    /// A cash-only account selling more of a token than it holds.
    InsufficientPosition,
    PositionCap,
    EventInPast,
    BadEvent,
}

impl fmt::Display for Reject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::UnknownAccount => "unknown account",
            Self::UnknownMarket => "unknown market",
            Self::UnknownOrder => "unknown order",
            Self::NotYourOrder => "the order belongs to another account",
            Self::NotListed => "the market is not listed yet",
            Self::Halted => "the market is halted",
            Self::Settled => "the market has settled",
            Self::BadTick => "the price is not a whole number of ticks",
            Self::BadPrice => "the price is out of range",
            Self::BadSize => "the size is not a positive whole number of lots",
            Self::BadAmount => "the amount must be positive",
            Self::PostOnlyWouldCross => "a post-only order would take liquidity",
            Self::CrossedQuote => "the bid is not below the ask",
            Self::InsufficientCash => "insufficient cash",
            Self::InsufficientMargin => "insufficient margin",
            Self::InsufficientPosition => "insufficient position to sell",
            Self::PositionCap => "the order could take the position past its cap",
            Self::EventInPast => "events can only be scheduled after the current step",
            Self::BadEvent => "the event's values are out of range",
        };
        f.write_str(text)
    }
}

impl std::error::Error for Reject {}

/// Why a market could not be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigError {
    DuplicateName,
    BadTickSize,
    BadLotSize,
    /// Tick size times lot size must be a whole number of hundred-millionths of cash.
    IncompatibleGrids,
    BadFairValue,
    BadMargin,
    BadFee,
    BadBounds,
    BadMakers,
    BadNoise,
    BadRegime,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketStatus {
    Trading,
    Halted,
    Settled,
    NotListed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AccountKind {
    Player,
    /// Funds every opened account; its cash is minus everything it handed out.
    Bank,
    /// Takes over liquidated positions and receives penalties.
    Keeper,
    /// Receives every fee.
    Fees,
    House {
        market: MarketId,
    },
    Noise {
        market: MarketId,
    },
}

/// One trade on the tape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    /// Starts at 1 and increases by one per trade across all markets.
    pub seq: u64,
    pub step: u64,
    pub market: MarketId,
    pub price: f64,
    pub size: f64,
    pub taker: AccountId,
    pub maker: AccountId,
    pub taker_side: Side,
    /// `None` for a liquidation, which is not an order.
    pub taker_order: Option<OrderId>,
    pub maker_order: Option<OrderId>,
    pub liquidation: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    /// Filled in full.
    Filled,
    /// The unfilled part rests in the book.
    Resting,
    /// The unfilled part was dropped (immediate-or-cancel, market, or a cash-only buyer ran out
    /// of cash).
    Expired,
}

/// What happened to an order when it arrived.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrderReport {
    pub order_id: OrderId,
    pub status: OrderStatus,
    pub fills: Vec<Trade>,
    pub filled: f64,
    pub avg_price: Option<f64>,
    pub resting: f64,
    /// The account's own resting orders cancelled because this order would have traded with
    /// them (self-trade prevention cancels the resting order and matching continues).
    pub self_trade_cancelled: Vec<OrderId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuoteReport {
    pub bid: Option<OrderId>,
    pub ask: Option<OrderId>,
    /// The account's orders in the market cancelled before quoting.
    pub cancelled: Vec<OrderId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClosedPosition {
    pub market: MarketId,
    /// The position closed, signed: positive was long.
    pub size: f64,
    pub price: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Liquidation {
    pub step: u64,
    pub account: AccountId,
    pub equity: f64,
    pub maintenance: f64,
    pub closed: Vec<ClosedPosition>,
    pub penalty: f64,
    /// Cash the keeper paid to bring a bankrupt account back to zero.
    pub shortfall_covered: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Payout {
    pub account: AccountId,
    pub size: f64,
    pub cash: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settlement {
    pub market: MarketId,
    pub step: u64,
    pub value: f64,
    pub cancelled_orders: Vec<OrderId>,
    pub payouts: Vec<Payout>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppliedEvent {
    pub market: MarketId,
    pub event: Event,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepReport {
    pub step: u64,
    pub events: Vec<AppliedEvent>,
    pub liquidations: Vec<Liquidation>,
    /// The sequence number of the last trade on the tape after the step (0 if none).
    pub last_seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookLevel {
    pub price: f64,
    pub size: f64,
    pub orders: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookSnapshot {
    pub market: MarketId,
    pub step: u64,
    pub status: MarketStatus,
    /// Best first.
    pub bids: Vec<BookLevel>,
    /// Best first.
    pub asks: Vec<BookLevel>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarketStats {
    pub trades: u64,
    pub volume: f64,
    pub notional: f64,
    pub liquidations: u64,
}

/// Public facts about a market. Fair value is deliberately not here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarketView {
    pub id: MarketId,
    pub name: String,
    pub kind: MarketKind,
    pub status: MarketStatus,
    pub step: u64,
    pub tick_size: f64,
    pub lot_size: f64,
    pub fees: Fees,
    pub best_bid: Option<f64>,
    pub best_ask: Option<f64>,
    pub mid: Option<f64>,
    pub mark: f64,
    pub last_price: Option<f64>,
    pub settled_value: Option<f64>,
    pub stats: MarketStats,
}

/// Fair value, for the game and never for players: the field name says so in every payload.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FairView {
    pub market: MarketId,
    pub step: u64,
    pub privileged_fair_value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrderView {
    pub id: OrderId,
    pub market: MarketId,
    pub side: Side,
    pub price: f64,
    pub size: f64,
    pub original_size: f64,
    pub step: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PositionView {
    pub market: MarketId,
    pub size: f64,
    pub avg_entry: Option<f64>,
    pub mark: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub fees_paid: f64,
    pub cap: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccountView {
    pub id: AccountId,
    pub kind: AccountKind,
    pub cash_only: bool,
    pub cash: f64,
    /// Cash plus every position valued at its market's mark.
    pub equity: f64,
    /// What the keeper checks equity against; 0 without perpetual positions.
    pub maintenance: f64,
    pub realized_pnl: f64,
    pub unrealized_pnl: f64,
    /// Markets the account holds or has traded, in market order.
    pub positions: Vec<PositionView>,
    pub orders: Vec<OrderView>,
    pub liquidations: u32,
}
