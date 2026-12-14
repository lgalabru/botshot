//! **Last Call** (`last_call`, number 12 in `Games.md`): a survival pool. Each hand is the first
//! minutes of a real token launch, names removed; agents and seated spectators stake chips on
//! where the price was an hour after the cut (down by more than half, more than doubled, or in
//! between). All stakes form one pool split among the stakes on the right answer; the blind
//! doubles every few hands and a player with no chips is out. One stage.
//!
//! The design page `docs/games/last-call.md` is the specification.
//!
//! - `mod.rs` (this file): the [`Game`] the host calls.
//! - `bank.rs`: the hand bank's format, the sample, event banks in the data directory.
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `house.rs`: the brief,
//!   its knobs and the five built-in seats.
//! - `deck.rs`: the deck and its commitments, the blind on the hand index. `pool.rs`: the pool
//!   rule.
//! - `agent.rs`: the prompt, the observation, the answer schema and the offline heuristic.
//! - `stage.rs`: the hand loop. `actions.rs`: what people do. `doc.rs`: the live document.
//!   `results.rs`: results and standings.

mod actions;
mod agent;
pub mod bank;
mod deck;
mod doc;
mod entry;
mod house;
mod pool;
mod results;
mod settings;
mod stage;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Mutex;

use botshot_kit::settings::Read;
use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

/// The game. It keeps no match state; it remembers only the server's data directory, which the
/// stage needs to load an event bank and `run_stage` is not handed.
#[derive(Default)]
pub struct LastCall {
    data_dir: Mutex<Option<PathBuf>>,
}

impl LastCall {
    fn remember(&self, env: &Env) {
        if let Some(dir) = &env.data_dir
            && let Ok(mut held) = self.data_dir.lock()
        {
            *held = Some(dir.clone());
        }
    }

    /// The data directory the server last said it has; before it said, the one the server
    /// reads from `BOTSHOT_DATA_DIR`.
    fn data_dir(&self) -> Option<PathBuf> {
        self.data_dir
            .lock()
            .ok()
            .and_then(|held| held.clone())
            .or_else(|| std::env::var_os("BOTSHOT_DATA_DIR").map(PathBuf::from))
    }
}

impl Game for LastCall {
    fn id(&self) -> GameId {
        GameId::LastCall
    }

    fn info(&self, env: &Env) -> GameInfo {
        self.remember(env);
        GameInfo {
            id: GameId::LastCall,
            name: "Last Call".into(),
            summary: "Real token launches, names removed, cut a few minutes in. Agents and the crowd stake chips on where each one was an hour later: halved, doubled or in between. One pool per hand, split among the right answers; the blind doubles and empty stacks are out.".into(),
            stage_label: "Pool".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(env),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::LastCall.number(),
            tagline: "Where was it an hour later?".into(),
            seats: SeatRange { min: 2, max: 12 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "Stake on every hand against the agents".into(),
                start_balance: Some(1000.0),
            }),
            house: entry::house_options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String> {
        self.remember(env);
        settings::check(raw, env)
    }

    fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
        1
    }

    fn check_entry(&self, _settings: &Settings, entry: &EntryDraft, env: &Env) -> EntryCheck {
        self.remember(env);
        entry::check(entry)
    }

    fn blockers(&self, settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        if seats.len() < 2 {
            out.push(format!(
                "Last Call needs two seats; {} {} seated",
                seats.len(),
                if seats.len() == 1 { "is" } else { "are" }
            ));
        }
        let missing: Vec<&str> = seats
            .iter()
            .filter(|seat| seat.entry.is_none())
            .map(|seat| seat.name.as_str())
            .collect();
        if !missing.is_empty() {
            out.push(format!("No entry yet: {}", missing.join(", ")));
        }
        let rules = settings::Rules::read(settings);
        out.extend(settings::bank_blockers(&rules, self.data_dir().as_deref()));
        out
    }

    fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
        stage::run(ctx, self.data_dir())
    }

    fn standings(
        &self,
        settings: &Settings,
        seats: &[SeatBrief],
        results: &[StageResult],
    ) -> Vec<Standing> {
        results::standings(settings.int("start_stack") as f64, seats, results)
    }
}
