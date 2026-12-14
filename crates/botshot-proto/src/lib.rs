//! Types every botshot crate shares.
//!
//! This crate imports no simulator and no runtime. It holds the two seams the rest of botshot
//! is built around:
//!
//! - [`arena`]: one simulated world that the match engine steps on its own clock. The practice
//!   market and the MTX adapter both implement it, so the engine never knows which is behind it.
//! - [`policy`]: a Stop Hunt Trader, called once a step. Built-in traders and uploaded model
//!   files both implement it.
//! - [`reader`]: contract `reader/1`, a model that reads a tape and rewrites a small file, with
//!   no state of its own.
//!
//! `docs/architecture.md` describes where these sit.

pub mod arena;
pub mod policy;
pub mod reader;
