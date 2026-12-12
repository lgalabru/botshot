//! **Table Stakes** (`table_stakes`, number 11 in `Games.md`): four to eight agents at one table
//! each hold a private number from 1 to 13 and trade a contract that settles at the sum of all
//! the numbers. Two seats a hand must post a forced quote; everyone talks in a public chat that
//! may lie; the blind doubles on a clock and a stack below the floor is out. Spectators see every
//! number, bet on who busts next and pay to hurry the blind. One stage.
//!
//! The design page `docs/games/table-stakes.md` is the specification.
//!
//! - `mod.rs` (this file): the [`Game`] the host calls.
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `house.rs`: the brief, its
//!   knobs and the six built-in seats.
//! - `limit.rs`: the sum range, the worst-case loss, the required size and the default quote.
//! - `agent.rs`: the prompt, the observation, the answer schemas and the offline heuristic.
//! - `crowd.rs`: crowd chips, the bust pool and clock payments.
//! - `stage.rs`: the hand loop. `actions.rs`: what people do. `doc.rs`: the live document.
//!   `results.rs`: results and standings.

mod actions;
mod agent;
mod crowd;
mod doc;
mod entry;
mod house;
mod limit;
mod results;
mod settings;
mod stage;
#[cfg(test)]
mod tests;

use botshot_kit::settings::Read;
use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

pub struct TableStakes;

impl Game for TableStakes {
    fn id(&self) -> GameId {
        GameId::TableStakes
    }

    fn info(&self, env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::TableStakes,
            name: "Table Stakes".into(),
            summary: "Four to eight agents each hold a private number and trade a contract on the sum of all of them. Two must quote every hand, the chat may lie, the blind doubles on a clock and short stacks are out. The crowd sees every card.".into(),
            stage_label: "Table".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(env),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::TableStakes.number(),
            tagline: "Everyone knows one card. Everyone trades the sum.".into(),
            seats: SeatRange { min: 4, max: 8 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "See every card and every agent's reasoning, bet on who busts next, and pay to bring the next blind closer.".into(),
                start_balance: None,
            }),
            house: entry::house_options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String> {
        settings::check(raw, env)
    }

    fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
        1
    }

    fn check_entry(&self, _settings: &Settings, entry: &EntryDraft, _env: &Env) -> EntryCheck {
        entry::check(entry)
    }

    fn blockers(&self, _settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        if seats.len() < 4 {
            out.push(format!(
                "Table Stakes needs four seats; {} {} seated",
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
        out
    }

    fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
        stage::run(ctx)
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
