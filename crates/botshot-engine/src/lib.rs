//! The match engine (`docs/architecture.md`, sections 5.2 and 6).
//!
//! - [`segment`]: one segment of a stage (a heat, a leg): every arena on its own thread, all
//!   stepping on one clock, with pause and cancel.
//! - [`schedule`]: when turns open and when decisions take effect.
//! - [`fine_print`] and [`stop_hunt`]: the two games' settings, rules and scoring. They live in
//!   this crate rather than a separate `botshot-games` because both are written against the
//!   segment runner and the contract types here, and nothing else uses them.
//! - [`catalog`]: the simulators, models and Trader runner the engine is given as values.
//! - [`api`]: the HTTP and feed contract (`apps/web/src/lib/api/types.ts`) as serde types.
//!
//! The engine depends on no simulator and no model runtime: arena factories and the Trader
//! loader are passed in by the server.

pub mod api;
pub mod catalog;
pub mod fine_print;
pub mod schedule;
pub mod segment;
pub mod settings;
pub mod stop_hunt;
#[cfg(feature = "testing")]
pub mod testing;
pub mod trader;
pub mod util;
