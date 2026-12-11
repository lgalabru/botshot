//! The only botshot crate that imports MTX.
//!
//! MTX (<https://github.com/lgalabru/machine-trading>) simulates Solana markets and runs
//! trading strategies under a mandate. It changes daily and is not published to crates.io, so
//! botshot consumes it at one pinned git revision and keeps every use of it behind this crate.
//! A pin bump is then reviewed in one place. See `docs/mtx.md`.
//!
//! Today this crate only proves the pin: the MTX entry points and seams botshot is designed
//! around resolve and compile from outside the MTX workspace (`tests/pin.rs`, `tests/seams.rs`).
//! It runs no session yet. The arena adapter described in `docs/architecture.md` is built on
//! top of these.

/// The MTX revision this workspace is pinned to. `tests/pin.rs` checks it against `Cargo.lock`.
pub const MTX_REV: &str = "0bb8bda52a73009b8454e3e61f66677672a8d116";

/// Running one simulated market session: scenario in, report out.
pub mod session {
    pub use mtx_grader::keys::SessionKeys;
    pub use mtx_grader::scenario::Scenario;
    pub use mtx_grader::session::{SessionOptions, SessionReport, run};
}

/// Hosting a strategy and watching it step.
pub mod host {
    pub use mtx_runtime::desk::{StepObserver, WasmBot};
    pub use mtx_runtime::host::WasmStrategy;
}

/// What a strategy sees each step and what it may ask for.
pub mod strategy {
    pub use mtx_kit::{Intent, Market, Strategy};
}

/// Playing a session's turns from our own process, instead of loading a Wasm component or
/// spawning a bot process. This is how a hosted model trades without ever holding a key:
/// see `docs/mtx.md#the-hosted-turn-seam`.
pub mod hosted {
    pub use mtx_core::Turns;
    pub use mtx_grader::session::TurnHost;
    pub use mtx_kit::{BotEnv, Orders, Planned, Step, Trader, plan_sheet_with};
}

/// Acting inside a session as something other than the bot (a crank runs once per step on the
/// unguarded endpoint), and reading what the session recorded step by step.
pub mod referee {
    pub use mtx_grader::crank::{CrankFactory, CrankOutcome, CrankStep, VenueCrank};
    pub use mtx_grader::keys::SessionKeyring;
    pub use mtx_grader::risk::ForcedClose;
    pub use mtx_grader::session::{StepRecord, Timeline};
}
