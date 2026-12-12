//! One running MTX session behind the [`Arena`] seam.
//!
//! MTX runs the session on its own thread ([`super::session`]) and, before each turn, sends a
//! step over the turn socket and waits for `done`. This arena turns that into the engine's
//! pull: [`Arena::observe`] reads the next step and the account, [`Arena::act`] plans and sends
//! orders with the kit's planner and trader, and [`Arena::release`] answers `done`. In hosted
//! mode MTX neither plans, cuts nor signs the bot's orders; the arena does all three, as the
//! kit's own process loop does (`mtx_kit::run`), with the key MTX writes for the session.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use botshot_proto::arena::{
    AccountView, Actor, Arena, ArenaError, ArenaInfo, ArenaReport, MarginView, MarketKind,
    MarketView, Observation, Orders, Receipt, Side,
};
use mtx_core::meter::AccountMeter;
use mtx_core::turns::{Hello, Step};
use mtx_grader::session::SessionReport;
use mtx_kit::protocols::phoenix::eternal::PhoenixEternalMeter;
use mtx_kit::{Action, BookAction, Market, SendState, Trader, VenueInfo};

use super::book::{BookRead, BookReader};
use super::orders::{Terms, sheet};
use super::session::Event;
use super::turns::{Next, TurnStream};

/// How long `start` waits for MTX to set the world up and ask for a turn player.
const SETUP_WAIT: Duration = Duration::from_secs(300);
/// How long MTX may take over its hello once it has the socket.
const HELLO_WAIT: Duration = Duration::from_secs(60);
/// How long MTX may take to move the world one step. Far above any step measured; a world
/// that takes longer has failed.
const STEP_WAIT: Duration = Duration::from_secs(300);
/// Timeout on each request the trader and the meter make to the session's endpoint.
const RPC_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) struct MtxArena {
    info: ArenaInfo,
    /// Runs the kit's trader and the meter, which are async. Multi-threaded because the
    /// trader's blocking RPC client only runs on that kind of runtime.
    runtime: tokio::runtime::Runtime,
    events: Receiver<Event>,
    /// `None` once the session is over or abandoned.
    turns: Option<TurnStream>,
    trader: Trader,
    meter: PhoenixEternalMeter,
    universe: Vec<mtx_core::InstrumentId>,
    book: BookReader,
    venues: Vec<VenueInfo>,
    hello: Hello,
    /// The market's smallest size, in base units.
    lot: f64,
    quote_lot_decimals: u32,
    /// The step being played, between `observe` and `release`.
    open: Option<Open>,
    /// The account at the last observation.
    last: Option<Seen>,
    /// Whether the account's own orders could have shrunk its position since the last
    /// observation: a market order on the side that reduces it, or an order resting there.
    could_reduce: bool,
    /// Fills on the account's own orders, counted from Phoenix's fill events as each slot
    /// closes, and the slot counted up to.
    fills: u32,
    fills_counted_to: u64,
}

struct Open {
    step: Step,
    market: Market,
    /// Whether `act` has sent anything this step, after which the market is read again.
    acted: bool,
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    position: f64,
}

/// Starts a session and connects to it as its turn player.
pub(crate) fn start(
    events: Receiver<Event>,
    scenario_id: &str,
    expected_steps: u32,
    funded: bool,
) -> Result<MtxArena, ArenaError> {
    let (stream, env) = match events.recv_timeout(SETUP_WAIT) {
        Ok(Event::Connected(stream, env)) => (stream, *env),
        Ok(Event::Finished(result)) => {
            return Err(ArenaError::Failed(match *result {
                Err(error) => format!("MTX could not start the session: {error}"),
                Ok(_) => "MTX ended the session without asking for a turn player".into(),
            }));
        }
        Err(RecvTimeoutError::Timeout) => {
            return Err(ArenaError::Failed(format!(
                "MTX did not set the session up within {} s",
                SETUP_WAIT.as_secs()
            )));
        }
        Err(RecvTimeoutError::Disconnected) => {
            return Err(ArenaError::Failed("the session thread is gone".into()));
        }
    };
    let failed = ArenaError::Failed;
    let (mut turns, hello) = TurnStream::open(stream, HELLO_WAIT).map_err(failed)?;
    turns.set_wait(Some(STEP_WAIT)).map_err(failed)?;
    if hello.steps != u64::from(expected_steps) {
        turns.close();
        return Err(ArenaError::Failed(format!(
            "the catalogue says {scenario_id} runs {expected_steps} steps; MTX runs {}",
            hello.steps
        )));
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("mtx-arena")
        .enable_all()
        .build()
        .map_err(|e| ArenaError::Failed(format!("the arena runtime: {e}")))?;
    let wire = || -> Result<_, String> {
        // MTX deletes the keypair file when the session ends: the trader reads it now.
        let trader = Trader::connect(&env)
            .map_err(|e| e.to_string())?
            .with_timeout(RPC_TIMEOUT);
        let mandate = env.mandate().map_err(|e| e.to_string())?;
        let exchange = std::fs::read_to_string(&env.exchange_path).map_err(|e| format!("{e}"))?;
        let venues = VenueInfo::of_perp_session(
            &mandate,
            &env.symbol,
            mtx_kit::phoenix_market_address(&exchange, &env.symbol),
        );
        // The meter MTX itself measures a Phoenix account with, over the bot's endpoint, so
        // the equity shown each step is MTX's own figure.
        let meter = PhoenixEternalMeter::new(
            trader.phoenix.exchange().clone(),
            env.rpc_url.clone(),
            Arc::new(mtx_kit::chain::RpcChainClient::with_timeout(
                &env.rpc_url,
                RPC_TIMEOUT,
            )),
            trader.authority(),
            &env.symbol,
        )
        .map_err(|e| e.to_string())?
        .with_unsettled_funding(funded);
        let universe = mandate
            .universe
            .iter()
            .map(|allowance| allowance.instrument.id())
            .collect::<Vec<_>>();
        let book = BookReader::new(
            mtx_kit::venue::PhoenixVenue::from_json(&exchange)?,
            &env.symbol,
            trader.account,
        )?;
        Ok((trader, venues, meter, universe, book))
    };
    let (trader, venues, meter, universe, book) = match wire() {
        Ok(wired) => wired,
        Err(error) => {
            turns.close();
            return Err(ArenaError::Failed(format!(
                "connecting to the session: {error}"
            )));
        }
    };
    let market = trader.inner.market();
    let lot = 10f64.powi(-i32::from(market.base_lots_decimals));
    let quote_lot_decimals = u32::from(market.quote_lot_decimals);
    let start_equity = match runtime.block_on(meter.measure(&universe)) {
        Ok(measurement) => mtx_runtime::reads::decimal_f64(measurement.value_usd),
        Err(error) => {
            turns.close();
            return Err(ArenaError::Failed(format!(
                "measuring the account: {error}"
            )));
        }
    };
    let info = ArenaInfo {
        market: MarketKind::Mtx,
        scenario: scenario_id.to_string(),
        instrument: format!("{}-PERP", env.symbol),
        steps: expected_steps,
        start_equity,
        max_position: env.max_position,
        // Margined, but nothing liquidates it: see the catalogue.
        has_margin: false,
    };
    Ok(MtxArena {
        info,
        runtime,
        events,
        turns: Some(turns),
        trader,
        meter,
        universe,
        book,
        venues,
        fills_counted_to: hello.start_slot,
        hello,
        lot,
        quote_lot_decimals,
        open: None,
        last: None,
        could_reduce: false,
        fills: 0,
    })
}

/// Everything read about the market and the account at one step.
struct Reading {
    top: mtx_kit::Top,
    oracle: f64,
    position: mtx_kit::Position,
    equity: f64,
    margin: MarginView,
    unrealized: f64,
    book: BookRead,
}

impl MtxArena {
    fn read(&self, slot: u64) -> Result<Reading, String> {
        let trader = &self.trader;
        let hawkeye = trader.phoenix.hawkeye(trader.authority());
        let (top, oracle, position, margin, measured) = self.runtime.block_on(async {
            tokio::join!(
                trader.top(),
                trader.oracle_usd(),
                trader.position(),
                hawkeye.view_margin_for_trader(trader.account),
                self.meter.measure(&self.universe),
            )
        });
        let margin = margin
            .map_err(|e| format!("Phoenix's margin view: {e}"))?
            .value;
        let usd = |quote_lots: i64| quote_lots as f64 / 10f64.powi(self.quote_lot_decimals as i32);
        Ok(Reading {
            top: top.map_err(|e| e.to_string())?,
            oracle: oracle.map_err(|e| e.to_string())?,
            position: position.map_err(|e| e.to_string())?,
            equity: mtx_runtime::reads::decimal_f64(measured.map_err(|e| e.to_string())?.value_usd),
            margin: MarginView {
                equity: usd(margin.effective_collateral_quote_lots),
                maintenance: usd(margin.maintenance_margin_quote_lots as i64),
                liquidatable: margin.is_liquidatable != 0,
            },
            unrealized: usd(margin.unrealized_pnl_quote_lots),
            book: self.book.read(&self.trader.rpc, slot)?,
        })
    }

    /// Fills on the account's own orders in slots that have closed since the last count, up
    /// to and including `slot`.
    fn count_fills(&mut self, through: u64) -> Result<(), String> {
        if through <= self.fills_counted_to {
            return Ok(());
        }
        let fills = self
            .runtime
            .block_on(self.meter.fills(self.fills_counted_to))
            .map_err(|e| format!("reading fills: {e}"))?;
        self.fills += fills.iter().filter(|f| f.slot <= through).count() as u32;
        self.fills_counted_to = through;
        Ok(())
    }

    /// The kit's market view for this step, as the kit's own process loop builds it
    /// (`mtx_kit::run`): the planner reads the cap, the position and the resting totals.
    fn market(&self, step: &Step, reading: &Reading) -> Market {
        // The kit's loop keeps a ledger of what it sent; the book is read here instead, so the
        // totals are what actually rests.
        let resting = |side: Side| -> f64 {
            reading
                .book
                .resting
                .iter()
                .filter(|order| order.side == side)
                .map(|order| order.size)
                .sum()
        };
        let reports = self.hello.reports.into();
        let (venues, fills) = mtx_kit::venue_views(
            &self.venues,
            reports,
            reading.top.best_bid,
            reading.top.best_ask,
            reading.position,
            &step.tape,
            &step.depth,
        );
        Market {
            k: step.k,
            slot: step.slot,
            last: step.last,
            steps_left: self.hello.steps.saturating_sub(step.k + 1),
            slots_left: self.hello.end_slot.saturating_sub(step.slot),
            mark: reading.top.mark,
            oracle: reading.oracle,
            index: reading.top.index,
            best_bid: reading.top.best_bid,
            best_ask: reading.top.best_ask,
            position: reading.position,
            cap: self.info.max_position,
            max_drawdown: self.trader.env.max_drawdown_usd,
            resting_bids: resting(Side::Bid),
            resting_asks: resting(Side::Ask),
            // The planner does not read these; botshot keeps its own account of them.
            pnl: 0.0,
            peak_pnl: 0.0,
            drawdown: 0.0,
            tape: step.tape.clone(),
            depth: step.depth.clone(),
            unix_timestamp: step.unix_timestamp,
            venues,
            sends: Vec::new(),
            fills,
            rfqs: Vec::new(),
            notes: Vec::new(),
            fees: None,
            trigger: step.trigger.clone(),
            pending: Vec::new(),
        }
    }

    fn close(&mut self) {
        self.open = None;
        if let Some(turns) = self.turns.take() {
            turns.close();
        }
    }
}

/// Whether the position shrank by more than rounding, toward or to zero, without flipping.
fn shrank(before: f64, after: f64, lot: f64) -> bool {
    before != 0.0 && after * before >= 0.0 && after.abs() < before.abs() - lot / 2.0
}

/// The side whose fills shrink `position`, if it is not flat.
fn reducing_side(position: f64) -> Option<Side> {
    if position > 0.0 {
        Some(Side::Ask)
    } else if position < 0.0 {
        Some(Side::Bid)
    } else {
        None
    }
}

fn kit_side(side: mtx_kit::Side) -> Side {
    match side {
        mtx_kit::Side::Bid => Side::Bid,
        mtx_kit::Side::Ask => Side::Ask,
    }
}

impl Arena for MtxArena {
    fn info(&self) -> &ArenaInfo {
        &self.info
    }

    fn observe(&mut self) -> Result<Option<Observation>, ArenaError> {
        if self.open.is_some() {
            return Err(ArenaError::OutOfTurn(
                "the step is still open: release it before observing the next".into(),
            ));
        }
        let Some(turns) = self.turns.as_mut() else {
            return Ok(None);
        };
        let step = match turns.next().map_err(ArenaError::Failed)? {
            Next::Step(step) => step,
            Next::End => {
                self.close();
                return Ok(None);
            }
        };
        // Every slot before this step's has closed, so its transactions are listed.
        self.count_fills(step.slot.saturating_sub(1))
            .map_err(ArenaError::Failed)?;
        let reading = self.read(step.slot).map_err(ArenaError::Failed)?;
        let position = reading.position.size;
        // MTX's keeper is the only thing besides the account's own orders that cuts a
        // position in a perp session (a stop-out ends the turns instead). Phoenix's
        // liquidatable flag is not required as well: the keeper can cross and cut within one
        // step, between two observations.
        let liquidated = self
            .last
            .is_some_and(|last| !self.could_reduce && shrank(last.position, position, self.lot));
        let reduce = reducing_side(position);
        self.could_reduce = reading
            .book
            .resting
            .iter()
            .any(|order| Some(order.side) == reduce);
        self.last = Some(Seen { position });
        let observation = Observation {
            step: step.k as u32,
            market: MarketView {
                mark: reading.top.mark,
                index: reading.top.index,
                // An empty side is shown at the mark with nothing resting.
                bid: reading.top.best_bid.unwrap_or(reading.top.mark),
                ask: reading.top.best_ask.unwrap_or(reading.top.mark),
                bid_size: reading.book.bid_size,
                ask_size: reading.book.ask_size,
            },
            account: AccountView {
                position,
                equity: reading.equity,
                unrealized_pnl: reading.unrealized,
                resting: reading.book.resting.clone(),
                margin: Some(reading.margin),
                liquidated,
            },
        };
        let market = self.market(&step, &reading);
        self.open = Some(Open {
            step,
            market,
            acted: false,
        });
        Ok(Some(observation))
    }

    fn act(&mut self, actor: Actor, orders: &Orders) -> Result<Receipt, ArenaError> {
        if actor == Actor::Guest {
            return Err(ArenaError::Unsupported(
                "a guest in an MTX world is not built: MTX has one trader per session".into(),
            ));
        }
        if self.open.is_none() {
            return Err(ArenaError::OutOfTurn(
                "no step is open: observe before acting".into(),
            ));
        }
        if self.open.as_ref().is_some_and(|open| open.acted) {
            // Earlier orders this step have moved the position and the book.
            let slot = self.open.as_ref().map_or(0, |open| open.step.slot);
            let reading = self.read(slot).map_err(ArenaError::Failed)?;
            let open = self.open.as_ref().expect("checked above");
            let market = self.market(&open.step, &reading);
            self.open.as_mut().expect("checked above").market = market;
        }
        let open = self.open.as_mut().expect("checked above");
        let market = &open.market;
        let (kit_orders, mut notes) = sheet(
            orders,
            Terms {
                cap: self.info.max_position,
                mark: market.mark,
                position: market.position.size,
                lot: self.lot,
            },
        );
        let (planned, planner_notes) =
            mtx_kit::plan_sheet_with(&kit_orders, market, |venue, action| {
                venue.is_none() && Trader::executes(action)
            });
        notes.extend(planner_notes);
        let reduce = reducing_side(market.position.size);
        let mut receipt = Receipt::default();
        for planned in &planned {
            let sent = self.runtime.block_on(self.trader.send_planned(planned));
            if sent.sent {
                receipt.sent += 1;
                if let Action::Book(
                    BookAction::Market { side, .. }
                    | BookAction::Limit { side, .. }
                    | BookAction::PostOnly { side, .. },
                ) = &planned.action
                    && Some(kit_side(*side)) == reduce
                {
                    self.could_reduce = true;
                }
            }
            match sent.state {
                SendState::Landed(signature) => receipt.signatures.push(signature),
                SendState::NotSent(why) => {
                    notes.push(format!("{:?}: not sent: {why}", planned.action))
                }
                other => notes.push(format!("{:?}: {other:?}", planned.action)),
            }
        }
        open.acted |= !planned.is_empty();
        receipt.notes = notes;
        Ok(receipt)
    }

    fn release(&mut self) -> Result<(), ArenaError> {
        let Some(open) = self.open.take() else {
            return Err(ArenaError::OutOfTurn(
                "no step is open: observe before releasing".into(),
            ));
        };
        let Some(turns) = self.turns.as_mut() else {
            return Err(ArenaError::OutOfTurn("the session is over".into()));
        };
        turns.done(open.step.k).map_err(ArenaError::Failed)
    }

    fn abandon(&mut self) -> Result<(), ArenaError> {
        self.close();
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<ArenaReport, ArenaError> {
        self.finish_session().map(|(report, _)| report)
    }
}

impl MtxArena {
    /// [`Arena::finish`], with MTX's own report beside botshot's.
    pub(crate) fn finish_session(mut self) -> Result<(ArenaReport, SessionReport), ArenaError> {
        // Finishing early is abandoning: MTX runs the rest of the session unattended.
        self.close();
        let report = loop {
            match self.events.recv() {
                Ok(Event::Finished(result)) => break (*result).map_err(ArenaError::Failed)?,
                Ok(Event::Connected(..)) => continue,
                Err(_) => {
                    return Err(ArenaError::Failed(
                        "the session thread ended without a report".into(),
                    ));
                }
            }
        };
        // MTX falls back to its old mode when the hello goes unanswered for 120 seconds: no
        // turns, and the world moves on its own. Nobody played that session.
        if report.turns.legacy {
            return Err(ArenaError::Failed(
                "MTX ran the session without turns: its hello went unanswered".into(),
            ));
        }
        Ok((
            super::report::build(self.info.clone(), &report, self.fills),
            report,
        ))
    }
}

impl Drop for MtxArena {
    fn drop(&mut self) {
        // MTX runs the session to its end once nobody is playing it, and its thread exits.
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_shrinks_toward_zero_without_flipping() {
        assert!(shrank(10.0, 4.0, 0.001));
        assert!(shrank(-10.0, 0.0, 0.001));
        assert!(!shrank(10.0, 10.0, 0.001));
        assert!(!shrank(10.0, 12.0, 0.001));
        assert!(!shrank(10.0, -4.0, 0.001));
        assert!(!shrank(0.0, 0.0, 0.001));
        // Less than half a lot is rounding, not a cut.
        assert!(!shrank(10.0, 9.9996, 0.001));
    }

    #[test]
    fn the_reducing_side_is_against_the_position() {
        assert_eq!(reducing_side(3.0), Some(Side::Ask));
        assert_eq!(reducing_side(-3.0), Some(Side::Bid));
        assert_eq!(reducing_side(0.0), None);
    }

    #[test]
    fn the_kit_sides_map_onto_botshot_sides() {
        assert_eq!(kit_side(mtx_kit::Side::Bid), Side::Bid);
        assert_eq!(kit_side(mtx_kit::Side::Ask), Side::Ask);
    }
}
