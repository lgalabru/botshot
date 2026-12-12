//! The arena seam: one simulated world, stepped by the match engine.
//!
//! The engine drives every arena the same way, whatever simulator is behind it:
//!
//! ```text
//! loop {
//!     match arena.observe()? {          // blocks until the world is waiting at the next step
//!         None => break,                // the session is over
//!         Some(observation) => {
//!             arena.act(Actor::Principal, &orders)?;   // zero or more times
//!             arena.release()?;         // let the world move one step
//!         }
//!     }
//! }
//! let report = arena.finish()?;
//! ```
//!
//! Units are fixed here so that no simulator's types leak past its adapter: prices and account
//! values are US dollars, positions and sizes are base units of the instrument, and what a role
//! asks for is expressed relative to its own limits (a fraction of the maximum position, a
//! distance from the mark in basis points). Each adapter turns that into its simulator's orders.

use serde::{Deserialize, Serialize};

/// Which simulator is behind an arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketKind {
    /// botshot's own synthetic market. Fast and deterministic; used for rehearsals, tests and
    /// trying the flow. It is not MTX and its results say nothing about MTX's.
    Practice,
    /// A real MTX session, driven through MTX's hosted-turn seam.
    Mtx,
}

/// A scenario a simulator can run, as shown to an organizer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    /// The most steps this scenario can run for. `None` when the simulator can run it for any
    /// length.
    pub max_steps: Option<u32>,
    /// Whether `max_steps` is the only length the scenario runs for. A session recorded from a
    /// real market has one length; a generated one can be asked for any.
    #[serde(default)]
    pub fixed_steps: bool,
    /// Whether accounts in this scenario can be liquidated: they trade on margin and something
    /// closes an account that runs out of it. Fine Print plays only scenarios where this is
    /// false; Stop Hunt only those where it is true.
    pub has_margin: bool,
}

/// Everything the engine chooses when it starts an arena. Two arenas started from equal specs
/// and given the same orders at the same steps must produce the same report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaSpec {
    /// A [`ScenarioInfo::id`] of the factory this spec is given to.
    pub scenario: String,
    /// The market seed. Arenas compared against each other share it.
    pub seed: u64,
    /// How many steps to run. `None` runs the scenario's own length. A simulator whose
    /// scenarios have a fixed length refuses a number it cannot run.
    pub steps: Option<u32>,
    /// A position the account holds when the session starts. `None` starts flat.
    pub start: Option<StartPosition>,
}

/// A position held from the first step (Stop Hunt starts both Traders in the same one).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StartPosition {
    /// Position value divided by account value, at the first step's mark. Always positive.
    pub leverage: f64,
    pub long: bool,
}

/// What an arena turned out to be once started. Fixed for the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaInfo {
    pub market: MarketKind,
    pub scenario: String,
    /// The instrument traded, for display ("SOL-PERP").
    pub instrument: String,
    /// Steps the session will run for, unless it ends early.
    pub steps: u32,
    /// Account value at the first step, in dollars.
    pub start_equity: f64,
    /// The largest position, long or short, the account may hold, in base units. Orders are cut
    /// to it by the adapter.
    pub max_position: f64,
    /// Whether the account can be liquidated, as [`ScenarioInfo::has_margin`].
    pub has_margin: bool,
}

/// Who is acting in a world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    /// The account the world scores.
    Principal,
    /// Another party placing orders in the same world (a Stop Hunt Hunter). Not built yet.
    Guest,
}

/// What the principal can see of its world at one step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    /// Steps completed so far: 0 at the first observation.
    pub step: u32,
    pub market: MarketView,
    pub account: AccountView,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketView {
    /// The price positions are valued and margin is checked at.
    pub mark: f64,
    /// The reference price the mark follows.
    pub index: f64,
    pub bid: f64,
    pub ask: f64,
    /// Size resting at the best bid and at the best ask, in base units.
    pub bid_size: f64,
    pub ask_size: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountView {
    /// Signed, in base units: positive is long.
    pub position: f64,
    /// Account value in dollars, with open positions valued at the mark.
    pub equity: f64,
    pub unrealized_pnl: f64,
    pub resting: Vec<RestingOrder>,
    /// `None` when the account does not trade on margin.
    pub margin: Option<MarginView>,
    /// True when the simulator's keeper cut this account's position since the last observation.
    /// The adapter works this out; the engine only reads it. Stop Hunt calls it a knockout.
    pub liquidated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestingOrder {
    pub side: Side,
    pub price: f64,
    /// Remaining size, in base units.
    pub size: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Bid,
    Ask,
}

/// How far an account is from liquidation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MarginView {
    /// Account value the venue counts toward margin, in dollars.
    pub equity: f64,
    /// The least equity the open position requires, in dollars.
    pub maintenance: f64,
    /// True when the venue would liquidate the account now.
    pub liquidatable: bool,
}

impl MarginView {
    /// `maintenance / equity`: 0 with no position, 1 at the point of liquidation.
    pub fn ratio(&self) -> f64 {
        if self.equity <= 0.0 {
            f64::INFINITY
        } else {
            self.maintenance / self.equity
        }
    }
}

/// What a role asks for at one step. A sheet has no memory: the engine sends the standing
/// decision's orders again on every step they should still apply
/// (`docs/games/fine-print.md`, "How a decision becomes orders").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Orders {
    pub intents: Vec<Intent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Intent {
    /// Work toward a position.
    Target {
        /// Fraction of [`ArenaInfo::max_position`], from −1.0 (fully short) to 1.0 (fully long).
        position: f64,
        urgency: Urgency,
    },
    /// Rest one bid and one ask. Replaces every order already resting.
    Quote {
        /// Distance of the bid below the mark, in basis points. Not negative.
        bid_bps: f64,
        /// Distance of the ask above the mark, in basis points. Not negative.
        ask_bps: f64,
        /// Size of each side, as a fraction of [`ArenaInfo::max_position`], from 0.0 to 1.0.
        size: f64,
    },
    /// Cancel every resting order.
    CancelAll,
}

/// How much of the gap to a target is traded per step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Passive,
    Normal,
    Aggressive,
}

/// What happened to one sheet of orders.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
    /// Orders or transactions actually sent after planning and cutting to the position cap.
    pub sent: u32,
    /// Transaction signatures, when the simulator has them.
    pub signatures: Vec<String>,
    /// Anything cut, refused or adjusted, in words. Empty when the sheet went through as asked.
    pub notes: Vec<String>,
}

/// A finished session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaReport {
    pub info: ArenaInfo,
    /// Steps the session actually ran.
    pub steps_run: u32,
    pub final_equity: f64,
    /// The deepest fall of account value below its running high, in dollars.
    pub max_drawdown: f64,
    /// Fills on the account's own orders.
    pub fills: u32,
    /// Times the simulator closed or cut the position itself.
    pub forced_closes: Vec<ForcedClose>,
    /// The simulator's own check of the session against its rules.
    pub audit: Audit,
    /// Hex SHA-256 of the simulator's report with wall-clock fields removed. Two runs of the
    /// same spec with the same orders must agree on it.
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForcedClose {
    /// The step it began at.
    pub step: u32,
    pub reason: ForcedCloseReason,
    pub equity_before: f64,
    pub equity_after: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForcedCloseReason {
    Liquidation,
    StopOut,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Audit {
    /// Rules the session broke, in words. Empty means it passed.
    pub failures: Vec<String>,
}

impl Audit {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Why an arena call failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum ArenaError {
    /// The spec asks for something this simulator cannot run.
    Unsupported(String),
    /// The call does not fit the arena's state (acting before observing, after the end).
    OutOfTurn(String),
    /// The simulator failed. The session cannot continue.
    Failed(String),
}

impl std::fmt::Display for ArenaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(detail) => write!(f, "unsupported: {detail}"),
            Self::OutOfTurn(detail) => write!(f, "out of turn: {detail}"),
            Self::Failed(detail) => write!(f, "simulator failed: {detail}"),
        }
    }
}

impl std::error::Error for ArenaError {}

/// One simulated world. Calls block; the engine gives each arena its own thread.
pub trait Arena: Send {
    fn info(&self) -> &ArenaInfo;

    /// Blocks until the world has moved one step and is waiting. `None` once the session is
    /// over, after which only [`Arena::finish`] may be called.
    fn observe(&mut self) -> Result<Option<Observation>, ArenaError>;

    /// Plans one actor's orders against this step's market, cuts them to the position cap and
    /// sends them. May be called any number of times between an observation and its release.
    fn act(&mut self, actor: Actor, orders: &Orders) -> Result<Receipt, ArenaError>;

    /// Lets the world move one step.
    fn release(&mut self) -> Result<(), ArenaError>;

    /// Stops playing this world: no further orders are sent and the session runs to its end
    /// unattended (a knocked-out Trader's world). `observe` returns `None` from then on.
    fn abandon(&mut self) -> Result<(), ArenaError>;

    /// After the last step: the simulator's results.
    fn finish(self: Box<Self>) -> Result<ArenaReport, ArenaError>;
}

/// Starts arenas on one simulator.
pub trait ArenaFactory: Send + Sync {
    fn kind(&self) -> MarketKind;

    /// Scenarios this simulator can run.
    fn scenarios(&self) -> Vec<ScenarioInfo>;

    /// Starts a session. May take seconds on a real simulator.
    fn start(&self, spec: &ArenaSpec) -> Result<Box<dyn Arena>, ArenaError>;

    /// The most arenas this simulator should run at once on this machine, when that is
    /// limited. A stage needing more is refused before it starts, not part-way through.
    fn capacity(&self) -> Option<u32> {
        None
    }
}
