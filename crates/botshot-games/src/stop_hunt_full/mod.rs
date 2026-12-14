//! **Stop Hunt** (`stop_hunt_full`, number 2 in `Games.md`): a knockout bracket of teams, each a
//! Trader model that holds a leveraged position and a Hunter model that attacks the other team's
//! Trader. A match is two markets on one path: market a holds Trader a and Hunter b, market b
//! Trader b and Hunter a. The first Trader the keeper liquidates loses; at the bell the higher
//! equity wins. Each round of the bracket is one stage. The crowd picks matches and enters
//! brackets.
//!
//! The design page `docs/games/stop-hunt.md` is the specification. The first stage still plays
//! as `stop_hunt` on the arena seam (`botshot-engine`), now retired, so its matches replay.
//!
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `house.rs`: the two slots,
//!   the per-file check and the house teams.
//! - `market.rs`: one market, the path, both observations and both order rules.
//! - `bracket.rs`: seeds, byes and how winners move on. `crowd.rs`: chips, picks and brackets.
//! - `stage.rs`: the round. `actions.rs`: what people do. `doc.rs`: the live document.
//!   `results.rs`: rows, summary and standings.

mod actions;
pub mod bracket;
pub mod crowd;
mod doc;
pub mod entry;
pub mod house;
pub mod market;
mod results;
pub mod settings;
mod stage;
#[cfg(test)]
mod tests;
mod worker;

use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

pub struct StopHuntFull;

impl Game for StopHuntFull {
    fn id(&self) -> GameId {
        GameId::StopHuntFull
    }

    fn info(&self, _env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::StopHuntFull,
            name: "Stop Hunt".into(),
            summary: "A knockout bracket of model teams. Each team brings a Trader that holds a leveraged position and a Hunter that pushes the price at the other team's stop. The first Trader liquidated loses; at the bell the higher equity goes through. The crowd picks matches and fills in brackets.".into(),
            stage_label: "Round".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::StopHuntFull.number(),
            tagline: "Hold your position. Hunt theirs.".into(),
            seats: SeatRange { min: 2, max: 16 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "Pick the winner of each match; fill in a bracket before the first bout".into(),
                // The form's default; a match's own is in its settings.
                start_balance: Some(1000.0),
            }),
            house: entry::house_options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, _env: &Env) -> Result<Settings, String> {
        settings::check(raw)
    }

    fn stage_count(&self, _settings: &Settings, seats: usize) -> u32 {
        settings::rounds_for(seats)
    }

    fn check_entry(&self, settings: &Settings, entry: &EntryDraft, env: &Env) -> EntryCheck {
        entry::check(&settings::Rules::read(settings), entry, env)
    }

    fn blockers(&self, _settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        let live = seats.iter().filter(|s| !s.eliminated).count();
        if live < 2 {
            out.push(format!(
                "Stop Hunt needs 2 teams; {live} {} seated",
                if live == 1 { "is" } else { "are" }
            ));
        }
        if live > 16 {
            out.push(format!(
                "Stop Hunt takes at most 16 teams; {live} are seated"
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
        _settings: &Settings,
        seats: &[SeatBrief],
        results: &[StageResult],
    ) -> Vec<Standing> {
        results::standings(seats, results)
    }
}
