//! **The Desk** (`the_desk`, number 8 in `Games.md`): four desks share one simulated exchange of
//! twelve markets. Each hires fixed-strategy stock agents (makers, trend followers, pair arbs and
//! scouts), funds them from its treasury and pays them wages, while the exchange changes on a
//! committed schedule. The house desk head runs each desk from its seat's brief; a person at the
//! console can take over. The richest desk at the bell wins. Eight seats play two semis and a
//! final.
//!
//! The design page `docs/games/the-desk.md` is the specification.
//!
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `house.rs`: the brief, its
//!   knobs and the six built-in desk heads.
//! - `world.rs`: the twelve markets, their characters and the linked pairs. `schedule.rs`: the
//!   committed changes. `bots.rs`: the four stock strategies.
//! - `desk.rs`: treasuries, agents, orders, wages, arrears and the books. `money.rs`: hundredths.
//! - `stage.rs`: one table's steps. `agent.rs`: the house desk head. `doc.rs`: the live document.
//!   `results.rs`: the bracket, results and standings.
//! - `sweep.rs`: every role in every market condition, for tuning (`examples/desk_sweep.rs`).

mod agent;
mod bots;
mod desk;
mod doc;
mod entry;
mod house;
mod money;
mod results;
mod schedule;
mod settings;
mod stage;
pub mod sweep;
#[cfg(test)]
mod tests;
mod world;

use botshot_kit::{
    Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief, SeatRange,
    Settings, StageCtx, StageEnd, StageResult, Standing,
};

pub struct TheDesk;

impl Game for TheDesk {
    fn id(&self) -> GameId {
        GameId::TheDesk
    }

    fn info(&self, env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::TheDesk,
            name: "The Desk".into(),
            summary: "Four desks share one simulated exchange. Each hires stock trading agents, funds them and pays their wages while the market changes on a committed schedule. A house desk head runs each desk from its brief; a person can take the console. The richest desk at the bell wins.".into(),
            stage_label: "Table".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(env),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::TheDesk.number(),
            tagline: "Hire the swarm. Pay the wages. Beat the other desks.".into(),
            seats: SeatRange { min: 2, max: 8 },
            entry: Some(entry::spec()),
            crowd: None,
            house: entry::house_options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String> {
        settings::check(raw, env)
    }

    fn stage_count(&self, _settings: &Settings, seats: usize) -> u32 {
        results::stage_count(seats)
    }

    fn check_entry(&self, _settings: &Settings, entry: &EntryDraft, _env: &Env) -> EntryCheck {
        entry::check(entry)
    }

    fn blockers(&self, _settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        if seats.len() < 2 {
            out.push(format!(
                "The Desk needs two seats; {} {} seated",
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
        let rules = settings::Rules::read(settings);
        results::standings(money::credits(rules.start_treasury), seats, results)
    }
}
