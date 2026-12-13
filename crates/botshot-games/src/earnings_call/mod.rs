//! **Earnings Call** (`earnings_call`, number 10 in `Games.md`): each call is an invented
//! company with a hidden situation that sets its token's true value. A model plays the chief
//! executive, who knows the truth, may dodge and may not lie; a referee model checks every
//! answer before it is released. A sealed auction sells one question at a time; the winner's
//! analyst hears the answer first and the other seats after an embargo. The token trades on one
//! shared exchange and settles at its true value at the reveal. Each call is one stage; bankrolls
//! and the crowd's balances carry from call to call.
//!
//! The design page `docs/games/earnings-call.md` is the specification.
//!
//! - `mod.rs` (this file): the shared vocabulary and the [`Game`] the host calls.
//! - `settings.rs`: the form, presets and the checked rules.
//! - `entry.rs`: the brief, its options, the house analysts and the summary line.
//! - `situations.rs`: the bank, filling an entry in, the commitment.
//! - `market.rs`: the public belief, the worst-case rule, credits in cents.
//! - `auction.rs`: sealed bids, question cleaning, the winner.
//! - `agent.rs`: the analyst's, executive's and referee's prompts, schemas and offline answers.
//! - `stage.rs`: the tick loop. `doc.rs`: the live document. `results.rs`: rows and standings.

mod agent;
mod auction;
mod doc;
mod entry;
mod market;
mod results;
mod settings;
mod situations;
mod stage;
#[cfg(test)]
mod tests;

use botshot_kit::{
    CrowdSpec, Engine, EntryCheck, EntryDraft, EntryKind, Env, Game, GameId, GameInfo, SeatBrief,
    SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};

/// What a situation is, in the bank's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    MissedQuarter,
    BeatQuarter,
    DelayedProduct,
    EarlyProduct,
    RegulatorInquiry,
    RegulatorCleared,
    MergerCollapse,
    PendingMerger,
    Quiet,
}

pub(crate) const KINDS: [Kind; 9] = [
    Kind::MissedQuarter,
    Kind::BeatQuarter,
    Kind::DelayedProduct,
    Kind::EarlyProduct,
    Kind::RegulatorInquiry,
    Kind::RegulatorCleared,
    Kind::MergerCollapse,
    Kind::PendingMerger,
    Kind::Quiet,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Good,
    Bad,
    Neutral,
}

impl Tone {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Bad => "bad",
            Self::Neutral => "neutral",
        }
    }
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissedQuarter => "missed_quarter",
            Self::BeatQuarter => "beat_quarter",
            Self::DelayedProduct => "delayed_product",
            Self::EarlyProduct => "early_product",
            Self::RegulatorInquiry => "regulator_inquiry",
            Self::RegulatorCleared => "regulator_cleared",
            Self::MergerCollapse => "merger_collapse",
            Self::PendingMerger => "pending_merger",
            Self::Quiet => "quiet",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        KINDS.iter().copied().find(|kind| kind.as_str() == text)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MissedQuarter => "Missed quarter",
            Self::BeatQuarter => "Beat quarter",
            Self::DelayedProduct => "Delayed product",
            Self::EarlyProduct => "Early product",
            Self::RegulatorInquiry => "Regulator's inquiry",
            Self::RegulatorCleared => "Regulator cleared",
            Self::MergerCollapse => "Merger collapsed",
            Self::PendingMerger => "Pending takeover",
            Self::Quiet => "Nothing material",
        }
    }

    pub fn tone(self) -> Tone {
        match self {
            Self::MissedQuarter
            | Self::DelayedProduct
            | Self::RegulatorInquiry
            | Self::MergerCollapse => Tone::Bad,
            Self::BeatQuarter
            | Self::EarlyProduct
            | Self::RegulatorCleared
            | Self::PendingMerger => Tone::Good,
            Self::Quiet => Tone::Neutral,
        }
    }

    /// The band a filled-in multiplier is clamped to.
    pub fn band(self) -> (f64, f64) {
        match self.tone() {
            Tone::Bad => (0.40, 0.85),
            Tone::Good => (1.15, 1.80),
            Tone::Neutral => (0.92, 1.08),
        }
    }
}

/// The lowest and highest multiplier any situation can have: the worst-case rule values every
/// account at both.
pub(crate) const V_MIN: f64 = 0.40;
pub(crate) const V_MAX: f64 = 1.80;

/// The executive's fixed refusal, released when the referee stops an answer twice.
pub(crate) const REFUSAL: &str = "I'm not going to comment on that. Next question.";

pub struct EarningsCall;

impl Game for EarningsCall {
    fn id(&self) -> GameId {
        GameId::EarningsCall
    }

    fn info(&self, env: &Env) -> GameInfo {
        GameInfo {
            id: GameId::EarningsCall,
            name: "Earnings Call".into(),
            summary: "Each call is a company with a secret. A model plays its chief executive, who may dodge but may not lie; a referee checks every answer. Seats bid in sealed auctions for one question at a time, hear the answer before the field, and trade the token until the truth settles it.".into(),
            stage_label: "Call".into(),
            entry_kind: EntryKind::Module,
            settings: settings::fields(env),
            presets: settings::presets(env),
            engine: Engine::Module,
            number: GameId::EarningsCall.number(),
            tagline: "Buy the question. Read the dodge.".into(),
            seats: SeatRange { min: 4, max: 10 },
            entry: Some(entry::spec()),
            crowd: Some(CrowdSpec {
                summary: "Trade the token and bid for a question".into(),
                start_balance: Some(settings::CROWD_BALANCE_DEFAULT as f64),
            }),
            house: entry::house_options(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String> {
        settings::check(raw, env)
    }

    fn stage_count(&self, settings: &Settings, _seats: usize) -> u32 {
        settings::Rules::read(settings).calls
    }

    fn check_entry(&self, _settings: &Settings, entry: &EntryDraft, _env: &Env) -> EntryCheck {
        entry::check(entry)
    }

    fn blockers(&self, _settings: &Settings, seats: &[SeatBrief]) -> Vec<String> {
        let playing = seats
            .iter()
            .filter(|seat| seat.entry.is_some() && !seat.eliminated)
            .count();
        if playing < 4 {
            vec![format!(
                "Earnings Call needs four analysts with entries; {playing} {} one",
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
        results::standings(settings, seats, results)
    }
}
