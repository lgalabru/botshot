//! **The Squeeze** (`the_squeeze`, number 1 in `Games.md`): four to sixteen seats each enter a
//! ladder of seven small trading models, one per ring, every rung under half the size of the one
//! before. All trade one market whose structure takes more weights to read the more of it there
//! is; at each ring's end the bottom of the board is cut and the cap halves. A seat may drop to
//! its next rung early for a multiplier on what follows. The crowd bets on who is cut next. One
//! stage.
//!
//! The design page `docs/games/the-squeeze.md` is the specification.
//!
//! - `mod.rs` (this file): the [`Game`] the host calls, the rings and their caps.
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `house.rs`: the ladder,
//!   its check and fallback, and the six built-in seats with their ladders in `house/`.
//! - `market.rs`: the exchange, the three structures, observations and the action-to-order
//!   rule, shared with the `the_squeeze_market` example that trains the house ladders.
//! - `score.rs`: ring scores, cuts, the tie order, the line and zones. `crowd.rs`: the pool.
//! - `stage.rs`: the step loop, drops, the cut and the swap. `actions.rs`: what people do.
//!   `doc.rs`: the live document. `results.rs`: results and standings.

mod actions;
mod crowd;
mod doc;
mod entry;
mod house;
pub mod market;
mod results;
mod score;
mod settings;
mod stage;
#[cfg(test)]
mod tests;

use botshot_kit::settings::Read;
use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

/// Rings in a match, and rungs in a ladder.
pub const RINGS: usize = 7;

/// Ring `ring`'s cap in bytes (1 to 7): 128 KiB, halving each ring to 2 KiB.
pub const fn cap(ring: usize) -> u64 {
    131_072 >> (ring - 1)
}

pub struct TheSqueeze;

impl Game for TheSqueeze {
    fn id(&self) -> GameId {
        GameId::TheSqueeze
    }

    fn info(&self, _env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::TheSqueeze,
            name: "The Squeeze".into(),
            summary: "Every seat enters seven trading models, each under half the size of the last. They all trade one market; each ring the bottom of the board is cut and the size cap halves. Drop to your smaller model early for a multiplier, if you dare. The crowd bets on who goes next.".into(),
            stage_label: "Match".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::TheSqueeze.number(),
            tagline: "The models shrink. The market doesn't.".into(),
            seats: SeatRange { min: 4, max: 16 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "Watch every ladder shrink ring by ring and bet on who is cut next.".into(),
                start_balance: None,
            }),
            house: entry::house_options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, _env: &Env) -> Result<Settings, String> {
        settings::check(raw)
    }

    fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
        1
    }

    fn check_entry(&self, settings: &Settings, entry: &EntryDraft, env: &Env) -> EntryCheck {
        entry::check(&settings::Rules::read(settings), entry, env)
    }

    fn blockers(&self, _settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        if seats.len() < 4 {
            out.push(format!(
                "The Squeeze needs four seats; {} {} seated",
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
            out.push(format!("No ladder yet: {}", missing.join(", ")));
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
        results::standings(settings.int("start_equity") as f64, seats, results)
    }
}
