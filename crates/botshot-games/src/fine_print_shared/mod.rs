//! **Fine Print** (`fine_print_shared`, number 7 in `Games.md`): every seat enters one prompt,
//! several copies of each trade one shared market on the same model, and copying a winning
//! prompt costs because copies crowd the same side of the book. Three heats with rewrite
//! windows between them; the crowd writes one seat's prompt a line at a time.
//!
//! The design page `docs/games/fine-print.md` is the specification. It replaces the first
//! version (`fine_print`, an engine game), which stays in the catalog as retired.
//!
//! - `settings.rs`: the form, presets and checked rules. `entry.rs`: the prompt, its cap and the
//!   house seats.
//! - `market.rs`: the exchange, its makers and the committed regime schedule.
//! - `agent.rs`: the observation, the answer schema and the offline model.
//! - `crowd.rs`: the crowd's lines, chips, pot and picks.
//! - `stage.rs`: heats, turns, the apply point, scoring and windows. `actions.rs`: what people
//!   do. `doc.rs`: the live document. `results.rs`: results and standings.

mod actions;
mod agent;
mod crowd;
mod doc;
mod entry;
mod market;
mod results;
mod settings;
mod stage;
#[cfg(test)]
mod tests;

use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

pub struct FinePrintShared;

impl Game for FinePrintShared {
    fn id(&self) -> GameId {
        GameId::FinePrintShared
    }

    fn info(&self, env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::FinePrintShared,
            name: "Fine Print".into(),
            summary: "Every team enters one prompt. Copies of each prompt trade one shared market on the same model, so copying a winner crowds its side of the book. Three heats, a rewrite window between two; the crowd writes one seat's prompt a line at a time and picks each heat's winner.".into(),
            stage_label: "Match".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(env),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::FinePrintShared.number(),
            tagline: "One model, one market, your prompt against theirs.".into(),
            seats: SeatRange { min: 3, max: 24 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "Overwrite a line of the crowd's prompt; pick each heat's winner".into(),
                start_balance: Some(1000.0),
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

    fn blockers(&self, settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let mut out = Vec::new();
        let rules = settings::Rules::read(settings);
        let live = seats.iter().filter(|s| !s.eliminated).count();
        if live < 3 {
            out.push(format!(
                "Fine Print needs 3 seats; {live} {} seated",
                if live == 1 { "is" } else { "are" }
            ));
        }
        if live > rules.max_seats as usize {
            out.push(format!(
                "This match takes at most {} seats; {live} are seated",
                rules.max_seats
            ));
        }
        let missing: Vec<&str> = seats
            .iter()
            .filter(|seat| !seat.eliminated && seat.entry.is_none())
            .map(|seat| seat.name.as_str())
            .collect();
        if !missing.is_empty() {
            out.push(format!("No entry yet: {}", missing.join(", ")));
        }
        let crowd_seats = seats
            .iter()
            .filter(|seat| {
                seat.entry
                    .as_ref()
                    .and_then(entry::resolve)
                    .is_some_and(|e| matches!(e, entry::Entered::House(h) if h.id == entry::CROWD))
            })
            .count();
        if crowd_seats > 1 {
            out.push(format!(
                "Only one crowd seat may play; {crowd_seats} are entered"
            ));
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
