//! What Phoenix's book holds at a step: the size at the touch, and the account's own orders.
//!
//! Hawkeye's `view_bbo`, which the kit's trader reads, gives prices only. The sizes and the
//! account's resting orders come from Phoenix's accounts themselves, read in one
//! `getMultipleAccounts` through the bot's guarded endpoint (a method MTX's guard allows) and
//! decoded with the kit's own book code (`mtx_kit::venue::perp_top_levels`) and
//! Phoenix's account layouts.

use botshot_proto::arena::{RestingOrder, Side};
use mtx_kit::Pubkey;
use mtx_kit::phoenix_rise::accounts::{global_trader_index::GlobalTraderIndex, owned::Orderbook};
use mtx_kit::phoenix_rise::types::exchange::ExchangeMarketConfig;
use mtx_kit::venue::{PerpBookAccounts, PhoenixVenue, perp_top_levels};

pub(crate) struct BookReader {
    venue: PhoenixVenue,
    symbol: String,
    /// The account whose orders are the account's own: the bot's Phoenix trader account.
    trader: Pubkey,
    /// Every account read, in this order: the perp asset map, the orderbook, the spline
    /// collection, then the trader index's accounts, then the active trader buffer's.
    addresses: Vec<Pubkey>,
    index_accounts: usize,
}

/// One reading of the book.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BookRead {
    /// Size at the best bid and the best ask, in base units; 0 for a side with no liquidity.
    pub bid_size: f64,
    pub ask_size: f64,
    /// The account's own orders still resting, best price first on each side, bids first.
    pub resting: Vec<RestingOrder>,
}

impl BookReader {
    pub(crate) fn new(venue: PhoenixVenue, symbol: &str, trader: Pubkey) -> Result<Self, String> {
        let keys = &venue.exchange().keys;
        let market = venue.market(symbol)?;
        let key = |text: &str| mtx_kit::venue::key(text);
        let mut addresses = vec![
            key(&keys.perp_asset_map)?,
            key(&market.market_pubkey)?,
            key(&market.spline_pubkey)?,
        ];
        for address in &keys.global_trader_index {
            addresses.push(key(address)?);
        }
        let index_accounts = keys.global_trader_index.len();
        for address in &keys.active_trader_buffer {
            addresses.push(key(address)?);
        }
        Ok(Self {
            venue,
            symbol: symbol.to_string(),
            trader,
            addresses,
            index_accounts,
        })
    }

    /// The book at `slot`, read through `rpc`.
    pub(crate) fn read(&self, rpc: &mtx_kit::RpcClient, slot: u64) -> Result<BookRead, String> {
        let accounts = rpc
            .get_multiple_accounts(&self.addresses)
            .map_err(|e| format!("reading the book: {e}"))?;
        let data: Vec<Vec<u8>> = accounts
            .into_iter()
            .zip(&self.addresses)
            .map(|(account, address)| {
                account
                    .map(|a| a.data)
                    .ok_or_else(|| format!("Phoenix account {address} is missing"))
            })
            .collect::<Result<_, _>>()?;
        let index: Vec<&[u8]> = data[3..3 + self.index_accounts]
            .iter()
            .map(Vec::as_slice)
            .collect();
        let buffer: Vec<&[u8]> = data[3 + self.index_accounts..]
            .iter()
            .map(Vec::as_slice)
            .collect();
        let market = self.venue.market(&self.symbol)?;
        let top = perp_top_levels(
            &self.venue,
            &self.symbol,
            &PerpBookAccounts {
                perp_asset_map: &data[0],
                orderbook: &data[1],
                spline_collection: &data[2],
                global_trader_index: &index,
                active_trader_buffer: &buffer,
            },
            slot,
        )?;
        let size = |level: Option<(u64, u64)>| {
            level.map_or(0.0, |(_, lots)| {
                mtx_kit::venue::lots_to_base_units(market, lots as i64)
            })
        };
        let own = GlobalTraderIndex::try_from_account_buffers(index.iter().copied())
            .map_err(|e| format!("the global trader index: {e}"))?
            .index(&self.trader);
        let resting = match own {
            Some(own) => own_orders(market, &data[1], own, slot)?,
            // An account that never traded has no node in the index, and so no orders.
            None => Vec::new(),
        };
        Ok(BookRead {
            bid_size: size(top.bid),
            ask_size: size(top.ask),
            resting,
        })
    }
}

/// The orders on `orderbook` that trader node `own` placed and that can still fill at `slot`.
fn own_orders(
    market: &ExchangeMarketConfig,
    orderbook: &[u8],
    own: u32,
    slot: u64,
) -> Result<Vec<RestingOrder>, String> {
    let book =
        Orderbook::try_from_account_bytes(orderbook).map_err(|e| format!("the orderbook: {e}"))?;
    let mut resting = Vec::new();
    for (side, entries) in [(Side::Bid, &book.bids), (Side::Ask, &book.asks)] {
        for entry in entries {
            let order = &entry.order;
            if order.trader_position_id.trader_id != Some(own)
                || order.num_base_lots_remaining == 0
                || order.last_valid_slot.is_some_and(|last| last < slot)
            {
                continue;
            }
            resting.push(RestingOrder {
                side,
                price: mtx_kit::venue::ticks_to_usd(
                    market,
                    entry.order_id.price_in_ticks.as_inner(),
                ),
                size: mtx_kit::venue::lots_to_base_units(
                    market,
                    order.num_base_lots_remaining as i64,
                ),
            });
        }
    }
    Ok(resting)
}
