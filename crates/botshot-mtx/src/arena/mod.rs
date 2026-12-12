//! Real MTX sessions behind botshot's arena seam (`botshot_proto::arena`).
//!
//! [`factory`] finds MTX's data and returns an [`ArenaFactory`] for [`MarketKind::Mtx`]. Each
//! arena it starts is one MTX session, on its own thread, played through MTX's hosted-turn seam:
//! MTX moves the world and waits for each turn; the arena reads the market and the account,
//! plans and signs the engine's orders with MTX's kit, and lets the world move when the engine
//! releases the step.
//!
//! What an arena does and does not do:
//!
//! - **Scenarios.** Only those in the catalogue (`catalog.rs`), each run through this adapter.
//!   Each runs for its own length: [`ArenaSpec::steps`] must be `None` or that length.
//! - **Starting position.** [`ArenaSpec::start`] is refused. MTX can start a session holding a
//!   position (the scenario's `start_positions`), but botshot gives it as leverage at the first
//!   mark, which is not known until the world has started.
//! - **Seed.** [`ArenaSpec::seed`] becomes MTX's session secret
//!   (`SessionKeys::from_eval_seed` with the seed's eight little-endian bytes). Every key in
//!   the session and every random draw of MTX's simulated traders come from it. The price path
//!   does not: it is the scenario's. In a scenario with no simulated traders two seeds give the
//!   same market.
//! - **Pacing.** A step may be held, between `observe` and `release`, for up to 120 seconds.
//!   Past that MTX moves the world on without the turn, records it as unanswered, and refuses
//!   orders that arrive while it moves.
//! - **Guests.** `Actor::Guest` is refused: MTX has one trader per session.
//! - **Fills.** Counted from Phoenix's fill events as each slot closes. Orders sent at the
//!   last step land in the session's last slot, which never closes while the arena can read
//!   it, so their fills are not counted.

mod book;
mod catalog;
mod data;
mod live;
mod orders;
mod report;
mod session;
#[cfg(test)]
mod tests;
mod turns;

use std::sync::Arc;

use botshot_proto::arena::{Arena, ArenaError, ArenaFactory, ArenaSpec, MarketKind, ScenarioInfo};
use mtx_grader::keys::SessionKeys;
use mtx_grader::scenario::Scenario;

pub use data::{DataError, MTX_ROOT_VAR, MtxData};

/// The variable setting how many MTX arenas may run at once.
pub const MTX_MAX_ARENAS_VAR: &str = "BOTSHOT_MTX_MAX_ARENAS";

/// Arenas at once when [`MTX_MAX_ARENAS_VAR`] is not set. A session is its own copy of the
/// world: about 1 GiB of memory and most of a core while it steps.
pub const DEFAULT_MAX_ARENAS: u32 = 4;

/// The MTX arena factory, on the data [`MtxData::locate`] finds, running at most
/// `BOTSHOT_MTX_MAX_ARENAS` arenas at once ([`DEFAULT_MAX_ARENAS`] when unset or not a number).
pub fn factory() -> Result<Arc<dyn ArenaFactory>, DataError> {
    let max_arenas = std::env::var(MTX_MAX_ARENAS_VAR)
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|max| *max > 0)
        .unwrap_or(DEFAULT_MAX_ARENAS);
    Ok(Arc::new(
        MtxFactory::new(MtxData::locate()?).with_max_arenas(max_arenas),
    ))
}

/// Starts MTX sessions on one checkout of MTX's data.
pub struct MtxFactory {
    data: MtxData,
    max_arenas: u32,
}

impl MtxFactory {
    pub fn new(data: MtxData) -> Self {
        Self {
            data,
            max_arenas: DEFAULT_MAX_ARENAS,
        }
    }

    /// Sets how many arenas the engine may ask this factory to run at once.
    pub fn with_max_arenas(mut self, max_arenas: u32) -> Self {
        self.max_arenas = max_arenas;
        self
    }

    pub fn data(&self) -> &MtxData {
        &self.data
    }
}

/// MTX's session secret for a botshot seed.
fn session_keys(seed: u64) -> SessionKeys {
    SessionKeys::from_eval_seed(&seed.to_le_bytes())
}

impl ArenaFactory for MtxFactory {
    fn kind(&self) -> MarketKind {
        MarketKind::Mtx
    }

    fn scenarios(&self) -> Vec<ScenarioInfo> {
        catalog::infos()
    }

    fn capacity(&self) -> Option<u32> {
        Some(self.max_arenas)
    }

    fn start(&self, spec: &ArenaSpec) -> Result<Box<dyn Arena>, ArenaError> {
        Ok(Box::new(self.start_session(spec)?))
    }
}

impl MtxFactory {
    fn start_session(&self, spec: &ArenaSpec) -> Result<live::MtxArena, ArenaError> {
        let entry = catalog::find(&spec.scenario).ok_or_else(|| {
            ArenaError::Unsupported(format!("no MTX scenario {:?}", spec.scenario))
        })?;
        if let Some(steps) = spec.steps
            && steps != entry.steps
        {
            return Err(ArenaError::Unsupported(format!(
                "{} runs for {} steps; MTX cannot run it for {steps}",
                entry.id, entry.steps
            )));
        }
        if spec.start.is_some() {
            return Err(ArenaError::Unsupported(
                "starting an MTX session in a position is not built".into(),
            ));
        }
        let path = self.data.scenario(entry.scenario);
        let scenario = Scenario::load(&path).map_err(|e| {
            ArenaError::Failed(format!("loading the scenario {}: {e}", path.display()))
        })?;
        let funded = scenario.funding.is_some();
        let events = session::launch(session::Launch {
            scenario,
            snapshot_dir: self.data.snapshot(entry.snapshot),
            keys: session_keys(spec.seed),
        })
        .map_err(|e| ArenaError::Failed(format!("starting the session thread: {e}")))?;
        live::start(events, entry.id, entry.steps, funded)
    }
}
