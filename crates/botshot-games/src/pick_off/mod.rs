//! **Pick-Off** (`pick_off`, number 3 in `Games.md`): four to twelve teams each enter a
//! market-making model that quotes both sides of one market every step, and the crowd is the
//! order flow. Before each hidden jump in fair value a committed lottery tips a few traders;
//! a maker that reads informed flow widens or leans before the jump, one that does not is
//! picked off. Makers score on profit plus a capped bonus for the flow they served. One stage.
//!
//! The design page `docs/games/pick-off.md` is the specification.
//!
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`, `house.rs`: the model
//!   slot, its check, and the five house makers built in from `house/`.
//! - `schedule.rs`: jumps, decoy herds, the committed salt and the tip lottery.
//! - `market.rs`: the engine with no host around it, shared with the `pick_off_market`
//!   example that dumps training rows and sweeps the house makers.
//! - `stage.rs`: the stage on the show clock. `actions.rs`: what people do. `doc.rs`: the live
//!   document. `results.rs`: results and standings.

mod actions;
mod doc;
pub mod entry;
pub mod house;
pub mod market;
mod results;
pub mod schedule;
pub mod settings;
mod stage;
#[cfg(test)]
mod tests;

use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

pub struct PickOff;

impl Game for PickOff {
    fn id(&self) -> GameId {
        GameId::PickOff
    }

    fn info(&self, env: &Env) -> GameInfo {
        let settings = settings::check(&Settings::new()).unwrap_or_default();
        let rules = settings::Rules::read(&settings);
        let _ = env;
        GameInfo {
            id: GameId::PickOff,
            name: "Pick-Off".into(),
            summary: "Every team enters a market-making model that quotes one market every step, and the crowd trades against them from their phones. Before each hidden jump a few traders are tipped; a maker that reads informed flow pulls back in time, one that does not is picked off.".into(),
            stage_label: "Market".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::PickOff.number(),
            tagline: "The crowd is the order flow. Some of it knows.".into(),
            seats: SeatRange { min: 4, max: 12 },
            entry: Some(entry::spec(rules.model_cap_bytes)),
            crowd: Some(CrowdSpec {
                summary: "Trade against the bots. Some of you will be tipped.".into(),
                start_balance: Some(rules.crowd_start as f64),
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
                "Pick-Off needs four seats; {} {} seated",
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
            out.push(format!("No maker yet: {}", missing.join(", ")));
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
        let maker_cash = settings::Rules::read(settings).maker_cash as f64;
        results::standings(maker_cash, seats, results)
    }
}
