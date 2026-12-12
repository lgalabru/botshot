//! A deterministic, in-process central limit order book with many markets and many accounts,
//! for the botshot games that need several traders in one market.
//!
//! The exchange owns no clock and starts no thread: the game submits orders, which match at
//! once, and calls [`Exchange::step`] to move time. Each step every market's fair value follows a
//! seeded process with scheduled events, a house maker requotes around a blend of fair value and
//! the recent mid and refills taken size only gradually, noise traders send small orders, the
//! mark follows the mid, and a keeper liquidates perpetual accounts below maintenance margin.
//!
//! # Units
//!
//! Prices are whole ticks, sizes whole lots and cash whole hundred-millionths, all integers
//! inside; the public API speaks `f64` and rejects a price or size off the grid. A market's tick
//! size times its lot size must be a whole number of hundred-millionths. Fee rates resolve to
//! millionths and fees round down.
//!
//! # Conservation
//!
//! Every account is funded by the bank account, so the cash of all accounts (bank, keeper, fee
//! account and every house account included) always sums to exactly zero, with or without fees,
//! and every market's positions sum to exactly zero. Settlement pays each position at the value,
//! so its payouts sum to zero as well.
//!
//! # Determinism
//!
//! The same seed, configuration and calls give the same tape and the same views, byte for byte
//! when serialized. Random draws come from named streams per market, ordered containers keep
//! every iteration order fixed, and the floating-point steps use only correctly rounded
//! operations.
//!
//! See the crate's README for the model's numbers and a sketch per game.

mod config;
mod exchange;
mod fair;
mod grid;
mod rng;
mod types;

pub use config::{
    AccountConfig, Event, FairRegime, Fees, MakerConfig, MarketConfig, MarketKind, NoiseConfig,
};
pub use exchange::Exchange;
pub use types::{
    AccountId, AccountKind, AccountView, AppliedEvent, BookLevel, BookSnapshot, ClosedPosition,
    ConfigError, FairView, Liquidation, MarketId, MarketStats, MarketStatus, MarketView, Order,
    OrderId, OrderReport, OrderStatus, OrderType, OrderView, Payout, PositionView, Quote,
    QuoteReport, Reject, Settlement, Side, StepReport, TimeInForce, Trade,
};
