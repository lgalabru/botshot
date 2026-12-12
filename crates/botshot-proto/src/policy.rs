//! The trader-policy seam: a Stop Hunt Trader, called once a step.
//!
//! A Trader is a pure function, `(observation, state) -> (action, state')`. The runner keeps
//! the state between calls and clears it between legs, so a model cannot hide memory
//! (`docs/games/stop-hunt.md`, "The models").
//!
//! The observation is a fixed-size array whose layout is part of the published rules. This is
//! layout version 1. A model file is an ONNX graph with:
//!
//! | Tensor | Direction | Shape | Type |
//! | --- | --- | --- | --- |
//! | `observation` | input | `[1, 24]` | float32 |
//! | `state` | input | `[1, 16]` | float32 |
//! | `action` | output | `[1, 2]` | float32 |
//! | `state_out` | output | `[1, 16]` | float32 |

/// The version of the layout below. Published with the rules and recorded with every match.
pub const TRADER_LAYOUT_VERSION: u32 = 1;

/// Length of the observation array.
pub const TRADER_OBSERVATION_LEN: usize = 24;

/// Length of the state array a Trader may carry from one step to the next.
pub const TRADER_STATE_LEN: usize = 16;

/// How many past one-step returns the observation carries.
pub const TRADER_RETURN_LAGS: usize = 16;

/// What each observation index holds. `(index, name, meaning)`.
pub const TRADER_OBSERVATION_LAYOUT: [(usize, &str, &str); 9] = [
    (
        0,
        "time_left",
        "Share of the leg still to run: 1.0 at the first step, falling to 0.0",
    ),
    (
        1,
        "returns[16]",
        "Indexes 1 to 16: one-step log returns of the mark in percent, most recent first; 0.0 before there is history",
    ),
    (
        17,
        "spread",
        "Best ask minus best bid, in percent of the mark",
    ),
    (
        18,
        "imbalance",
        "(bid size − ask size) / (bid size + ask size) at the top of the book, from −1.0 to 1.0",
    ),
    (
        19,
        "position",
        "Position as a fraction of the maximum position, from −1.0 to 1.0",
    ),
    (
        20,
        "equity",
        "Account value divided by its value at the start of the leg",
    ),
    (
        21,
        "margin_ratio",
        "Maintenance requirement divided by equity: 0.0 with no position, 1.0 at liquidation",
    ),
    (
        22,
        "unrealized",
        "Unrealized profit divided by starting account value",
    ),
    (
        23,
        "idle_charge",
        "1.0 while the minimum-exposure charge is being applied, otherwise 0.0",
    ),
];

/// The tensor shapes a model file is held to: one observation and a state in, one action and
/// the next state out, each `[1, n]` float32. A game that calls models of its own publishes a
/// layout beside its rules; the Trader's is [`Layout::TRADER`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Layout {
    /// The name recorded with every match and shown in errors, such as `"trader/1"`.
    pub name: &'static str,
    pub observation: usize,
    pub state: usize,
    pub action: usize,
}

impl Layout {
    /// The Stop Hunt Trader: 24 numbers in, `[target, urgency]` out.
    pub const TRADER: Layout = Layout {
        name: "trader/1",
        observation: TRADER_OBSERVATION_LEN,
        state: TRADER_STATE_LEN,
        action: 2,
    };

    /// Whether every length is at least one and small enough to be a contract rather than a
    /// way to make the runner allocate.
    pub fn is_valid(&self) -> bool {
        let fits = |n: usize| (1..=MAX_LAYOUT_LEN).contains(&n);
        !self.name.is_empty() && fits(self.observation) && fits(self.state) && fits(self.action)
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self::TRADER
    }
}

/// The longest observation, state or action a layout may declare.
pub const MAX_LAYOUT_LEN: usize = 4096;

/// What a Trader decides each step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraderAction {
    /// The position to work toward, as a fraction of the maximum position. The runner clamps it
    /// to −1.0..=1.0.
    pub target: f64,
    /// How fast to get there: 0.0 is passive, 1.0 aggressive. The runner clamps it to 0.0..=1.0.
    pub urgency: f64,
}

/// Why a Trader gave no action for a step. The Trader's previous target then stands.
#[derive(Debug, Clone, PartialEq)]
pub enum PolicyError {
    /// The call ran past its deadline. The state it produced is discarded.
    Late { limit_ms: u64 },
    /// The model produced something that is not an action (wrong shape, not a number).
    Invalid(String),
    /// The model could not be run at all.
    Failed(String),
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Late { limit_ms } => write!(f, "no answer within {limit_ms} ms"),
            Self::Invalid(detail) => write!(f, "invalid action: {detail}"),
            Self::Failed(detail) => write!(f, "model failed: {detail}"),
        }
    }
}

impl std::error::Error for PolicyError {}

/// A Stop Hunt Trader. One instance plays one world.
pub trait TraderPolicy: Send {
    /// Decides one step. `observation` follows [`TRADER_OBSERVATION_LAYOUT`].
    fn decide(
        &mut self,
        observation: &[f32; TRADER_OBSERVATION_LEN],
    ) -> Result<TraderAction, PolicyError>;

    /// Clears whatever the Trader carries between steps. Called before each leg.
    fn reset(&mut self);
}
