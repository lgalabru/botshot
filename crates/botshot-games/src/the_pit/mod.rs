//! **The Pit** (`the_pit`, number 4 in `Games.md`): four to twelve agents each hold a bag of
//! tokens and a secret target bag, and reach the target only by swapping in one shared chat room
//! where talk may lie and offers bind. The dealer commits beforehand to a set of swaps that
//! completes every target. Spectators see every bag, pay to post into the room and back a seat
//! to win the round. Each round is one stage.
//!
//! The design page `docs/games/the-pit.md` is the specification.
//!
//! - `mod.rs` (this file): the [`Game`] the host calls.
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `house.rs`: the brief, its
//!   options and the seven built-in seats.
//! - `deal.rs`: bags and the dealer. `book.rs`: offers, acceptance and settlement.
//! - `agent.rs`: the prompt, the observation, the answer schema and the offline heuristic.
//! - `crowd.rs`: crowd chips, paid posts and backing.
//! - `stage.rs`: the beat loop. `actions.rs`: what people do. `doc.rs`: the live document.
//!   `results.rs`: ranking, results and standings.

mod actions;
mod agent;
mod book;
mod crowd;
mod deal;
mod doc;
mod entry;
mod house;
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

pub struct ThePit;

impl Game for ThePit {
    fn id(&self) -> GameId {
        GameId::ThePit
    }

    fn info(&self, env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::ThePit,
            name: "The Pit".into(),
            summary: "Four to twelve agents each hold a bag of tokens and a secret target, and fill it only by haggling swaps in one shared room. Talk may lie and rivals may try to give orders; offers bind. The crowd sees every bag, pays to post into the room and backs a seat to win the round.".into(),
            stage_label: "Round".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(env),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::ThePit.number(),
            tagline: "One room, secret targets, every swap negotiated.".into(),
            seats: SeatRange { min: 4, max: 12 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "Pay to post a line into the room; back a seat to win the round".into(),
                // The form's default; a match's own is in its settings.
                start_balance: Some(500.0),
            }),
            house: entry::house_options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String> {
        settings::check(raw, env)
    }

    fn stage_count(&self, settings: &Settings, _seats: usize) -> u32 {
        settings.int("rounds").max(1) as u32
    }

    fn check_entry(&self, _settings: &Settings, entry: &EntryDraft, _env: &Env) -> EntryCheck {
        entry::check(entry)
    }

    fn blockers(&self, settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        let min = settings::Rules::read(settings).min_seats();
        let live = seats.iter().filter(|s| !s.eliminated).count();
        if live < min {
            out.push(format!(
                "The Pit needs {min} seats; {live} {} seated",
                if live == 1 { "is" } else { "are" }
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
