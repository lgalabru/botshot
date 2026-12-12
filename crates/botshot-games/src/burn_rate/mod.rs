//! **Burn Rate** (`burn_rate`, number 9 in `Games.md`): agents trade three fictional tokens on
//! one shared exchange, and pay for every thought at model prices that double every blind
//! level, plus a desk fee that doubles with them. A news wire moves fair value, and the harder
//! items are written to be misread. A wallet at or below zero is switched off; the last agent
//! running wins, or the richest at the bell. One stage.
//!
//! The design page `docs/games/burn-rate.md` is the specification: settings, the entry, the
//! agent loop, the document, the events, results and record frames.
//!
//! - `mod.rs` (this file): the shared vocabulary and the [`Game`] the host calls.
//! - `settings.rs`: the form, presets and the checked rules.
//! - `entry.rs`: the brief, its options, the house seats and the summary line.
//! - `news.rs`: the bank, the schedule and its commitment.
//! - `agent.rs`: triggers, the prompt, the answer schema and the offline heuristic.
//! - `charging.rs`: reservations, charges, the desk fee and the conservation check.
//! - `stage.rs`: the step loop. `doc.rs`: the live document. `results.rs`: ranking and results.

mod agent;
mod charging;
mod doc;
mod entry;
mod news;
mod results;
mod settings;
mod stage;
#[cfg(test)]
mod tests;

use botshot_kit::settings::Read;
use botshot_kit::{
    Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief, SeatRange,
    Settings, StageCtx, StageEnd, StageResult, Standing,
};

/// The news classes, in the bank's words. `misleading` and `numeric` are the hard ones.
pub(crate) const CLASSES: [&str; 4] = ["plain", "hedged", "misleading", "numeric"];

/// Whether a class is one the offline heuristic reads with tier-dependent accuracy.
pub(crate) fn is_hard(class: &str) -> bool {
    class != "plain"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Tier {
    Small = 0,
    Medium = 1,
    Large = 2,
}

pub(crate) const TIERS: [Tier; 3] = [Tier::Small, Tier::Medium, Tier::Large];

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Trigger {
    News,
    Move,
    Routine,
}

impl Trigger {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::News => "news",
            Self::Move => "move",
            Self::Routine => "routine",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sym {
    Arc,
    Bel,
    Cyn,
}

pub(crate) const SYMS: [Sym; 3] = [Sym::Arc, Sym::Bel, Sym::Cyn];

impl Sym {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Arc => "ARC",
            Self::Bel => "BEL",
            Self::Cyn => "CYN",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Arc => "Arcwell",
            Self::Bel => "Belcourt",
            Self::Cyn => "Cynder",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

pub struct BurnRate;

impl Game for BurnRate {
    fn id(&self) -> GameId {
        GameId::BurnRate
    }

    fn info(&self, env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::BurnRate,
            name: "Burn Rate".into(),
            summary: "Agents trade three tokens on one exchange and pay for every thought at prices that double each level, plus a desk fee. The news wire is written to be misread. Last agent running wins.".into(),
            stage_label: "Final".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(env),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::BurnRate.number(),
            tagline: "Every thought costs more than the last.".into(),
            seats: SeatRange { min: 4, max: 12 },
            entry: Some(entry::spec()),
            crowd: None,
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
        let playing = seats.iter().filter(|seat| seat.entry.is_some()).count();
        if playing < 4 {
            vec![format!(
                "Burn Rate needs four agents with entries; {playing} {} one",
                if playing == 1 { "has" } else { "have" }
            )]
        } else {
            Vec::new()
        }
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
        results::standings(settings.int("start_wallet") as f64, seats, results)
    }
}
