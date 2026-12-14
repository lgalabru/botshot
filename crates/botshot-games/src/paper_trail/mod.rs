//! **Paper Trail** (`paper_trail`, number 6 in `Games.md`): six fictional companies trade as
//! tokens; spectators trade them with play money beside about a hundred simulated traders. Each
//! round a committed lottery secretly makes a few traders insiders; each picks a company from a
//! shortlist and an event, which fixes the jump at the reveal, and trades on it. Teams enter a
//! reader, an ONNX file that sees only the tape and its own 1 KB case file, which holds its
//! probability for every company and outcome; it scores on the probability it put on the truth.
//! When the readers' pooled belief in an insider's event stays over the line, the insider is
//! busted and the round's profit goes to the pot. One stage; no language model is called.
//!
//! The design page `docs/games/paper-trail.md` is the specification.
//!
//! - `mod.rs` (this file): companies, outcomes and the [`Game`] the host calls.
//! - `settings.rs`: the form, presets and checked [`settings::Rules`].
//! - `entry.rs`, `house.rs`: the reader slot, its check and the five house readers in `house/`.
//! - `tape.rs`: tape rows, the context, chunks and how a reader's inputs are built, shared with
//!   the `paper_trail_sim` example that dumps training data and verifies records.
//! - `score.rs`: reading a case file, the prior, sample points, the pool and the hold.
//! - `lottery.rs`: eligibility, the draw, shortlists and the automatic choice.
//! - `backfill.rs`: the simulated traders' characters and orders.
//! - `stage.rs`: the clock, markets, ticks, busts and the reveal. `actions.rs`: what people do.
//!   `doc.rs`: the live document. `results.rs`: rows, standings and the audit.

mod actions;
pub mod backfill;
mod doc;
mod entry;
pub mod house;
pub mod lottery;
mod results;
pub mod score;
pub mod settings;
mod stage;
pub mod tape;
#[cfg(test)]
mod tests;

use botshot_kit::settings::Read;
use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

/// Companies in a match.
pub const COMPANIES: usize = 6;
/// Outcomes per company: `none` and the six events of the menu.
pub const OUTCOMES: usize = 7;
/// Cells of a case file's answer and of a heat map: `7c + o`.
pub const CELLS: usize = COMPANIES * OUTCOMES;

/// One company: its ticker, name and warm-up opening price.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Company {
    pub ticker: &'static str,
    pub name: &'static str,
    pub open: f64,
}

pub const COMPANY_LIST: [Company; COMPANIES] = [
    Company {
        ticker: "HALO",
        name: "Halden Optics",
        open: 48.0,
    },
    Company {
        ticker: "MRSH",
        name: "Marsh Freight",
        open: 72.0,
    },
    Company {
        ticker: "KITE",
        name: "Kitewing Air",
        open: 100.0,
    },
    Company {
        ticker: "PLUM",
        name: "Plumtree Foods",
        open: 125.0,
    },
    Company {
        ticker: "VOLT",
        name: "Voltaic Grid",
        open: 160.0,
    },
    Company {
        ticker: "ORCA",
        name: "Orca Biosystems",
        open: 240.0,
    },
];

/// One outcome: its key, the label shown and the jump it fixes at the reveal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    pub key: &'static str,
    pub label: &'static str,
    pub short: &'static str,
    pub jump: f64,
}

pub const OUTCOME_LIST: [Outcome; OUTCOMES] = [
    Outcome {
        key: "none",
        label: "No event",
        short: "none",
        jump: 0.0,
    },
    Outcome {
        key: "ipo_filing",
        label: "IPO filing",
        short: "IPO",
        jump: 0.15,
    },
    Outcome {
        key: "product_launch",
        label: "Product launch",
        short: "Launch",
        jump: 0.10,
    },
    Outcome {
        key: "earnings_beat",
        label: "Leaked earnings: beat",
        short: "Beat",
        jump: 0.08,
    },
    Outcome {
        key: "earnings_miss",
        label: "Leaked earnings: miss",
        short: "Miss",
        jump: -0.12,
    },
    Outcome {
        key: "merger",
        label: "Merger (it is the target)",
        short: "Merger",
        jump: 0.20,
    },
    Outcome {
        key: "recall",
        label: "Product recall",
        short: "Recall",
        jump: -0.15,
    },
];

pub fn company_index(ticker: &str) -> Option<usize> {
    COMPANY_LIST
        .iter()
        .position(|c| c.ticker.eq_ignore_ascii_case(ticker))
}

pub fn outcome_index(key: &str) -> Option<usize> {
    OUTCOME_LIST.iter().position(|o| o.key == key)
}

/// A jump as whole percent, as the page shows it: `+20`, `−12`.
pub fn jump_pct(outcome: usize) -> i64 {
    (OUTCOME_LIST[outcome].jump * 100.0).round() as i64
}

/// `#0412`; the house is `house`.
pub fn code_text(code: u32) -> String {
    if code == 0 {
        "house".into()
    } else {
        format!("#{code:04}")
    }
}

pub struct PaperTrail;

impl Game for PaperTrail {
    fn id(&self) -> GameId {
        GameId::PaperTrail
    }

    fn info(&self, _env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::PaperTrail,
            name: "Paper Trail".into(),
            summary: "Six companies trade beside a hundred simulated traders and the crowd. Each round a committed lottery secretly makes a few traders insiders who know the news before it breaks. Teams enter readers, small models that see only the tape, and score on how early they read the truth. When the room's belief in an insider's event holds over the line, the insider is busted and the profit goes to the pot.".into(),
            stage_label: "Match".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(),
            presets: settings::presets(),
            engine: Engine::Module,
            number: GameId::PaperTrail.number(),
            tagline: "Somebody knows. The tape says who.".into(),
            seats: SeatRange { min: 2, max: 8 },
            entry: Some(entry::spec(settings::DEFAULT_MAX_MODEL_BYTES)),
            crowd: Some(CrowdSpec {
                summary: "Trade six companies with play money. You may be drawn as an insider: trade on the secret without getting caught.".into(),
                start_balance: Some(settings::DEFAULT_START_BALANCE as f64),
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
        if seats.len() < 2 {
            out.push(format!(
                "Paper Trail needs two readers; {} {} seated",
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
            out.push(format!("No reader yet: {}", missing.join(", ")));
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
        results::standings(settings.int("rounds"), seats, results)
    }
}
