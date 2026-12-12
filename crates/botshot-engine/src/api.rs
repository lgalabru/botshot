//! The HTTP and feed contract as serde types: a mirror of `apps/web/src/lib/api/types.ts`.
//!
//! Field names, nulls and enum strings follow that file exactly. `Option<T>` fields are always
//! written, as `null` when empty; the only fields ever left out are `DecisionData.memo` and
//! `DecisionData.raw`, which only some tiers receive, and the unchanged parts of a `doc` message.
//!
//! The shapes module games share (game ids, the catalog's forms, module entries and results, the
//! live document) are defined in `botshot_kit::wire`, so a game needs only the kit; they are
//! re-exported here, so this module is still the whole contract.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use botshot_kit::doc::DocUpdate;
pub use botshot_kit::wire::{
    CheckStatus, Choice, CrowdSpec, Digest, Doc, DocEvent, Engine, EntryCheckView, EntryFile,
    EntryKind, EntrySpec, ErrorCode, FileSlot, GameId, GameInfo, HouseOption, Iso, Json, MediaInfo,
    ModuleEntry, ModuleStageResult, Preset, RecordHead, ResultRow, SeatId, SeatKind, SeatRange,
    SettingField, SettingKind, Settings, Standing, TextSpec,
};
pub use botshot_models::answer::Action;
pub use botshot_proto::arena::{MarketKind, ScenarioInfo};

pub type MatchId = String;
pub type ArenaId = String;
pub type SpectatorId = String;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiError {
    pub error: ApiErrorBody,
}

// --- Status and catalog ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdminVia {
    Open,
    Key,
    Identity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdminSession {
    pub via: AdminVia,
    pub identity: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub games: Vec<GameInfo>,
    pub markets: Vec<MarketInfo>,
    /// Fine Print's two models.
    pub models: Vec<ModelInfo>,
    /// The model gateway's menu for module games, the default first. Each game's settings form
    /// offers it as a `model` choice where the game takes one.
    pub gateway_models: Vec<GatewayModel>,
    pub house_traders: Vec<HouseTraderInfo>,
    pub fine_print: FinePrintCatalog,
    pub stop_hunt: StopHuntCatalog,
}

/// One model on the model gateway's menu: what a module game's `model` setting names. In the
/// catalog and in `GET /api/status`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GatewayModel {
    pub id: String,
    pub label: String,
    pub available: bool,
    /// Why it is not available, in words.
    pub note: Option<String>,
    /// Whether games use it when their settings name none.
    pub default: bool,
    /// US dollars per million tokens, when the endpoint publishes prices.
    pub input_price: Option<f64>,
    pub output_price: Option<f64>,
}

impl GatewayModel {
    /// The menu of `models`, the default first.
    pub fn menu(models: &dyn botshot_kit::models::Models) -> Vec<Self> {
        let default = models.default_model();
        let mut menu: Vec<Self> = models
            .menu()
            .into_iter()
            .map(|option| Self {
                default: option.id == default,
                id: option.id,
                label: option.label,
                available: option.available,
                note: option.note,
                input_price: option.input_price,
                output_price: option.output_price,
            })
            .collect();
        menu.sort_by_key(|model| !model.default);
        menu
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinePrintCatalog {
    pub fixed_instructions: String,
    pub answer_schema: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StopHuntCatalog {
    pub layout_version: u32,
    pub max_model_bytes: u64,
    pub tensors: Vec<TensorInfo>,
    pub observation: Vec<ObservationField>,
    pub samples: Vec<SampleInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TensorDirection {
    Input,
    Output,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TensorInfo {
    pub name: String,
    pub direction: TensorDirection,
    pub shape: Vec<u32>,
    pub dtype: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObservationField {
    pub index: u32,
    pub name: String,
    pub meaning: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SampleInfo {
    pub name: String,
    pub description: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketInfo {
    pub id: MarketKind,
    pub label: String,
    pub description: String,
    pub available: bool,
    pub note: Option<String>,
    pub scenarios: Vec<ScenarioInfo>,
}

pub use botshot_models::ModelKind as ModelId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: ModelId,
    pub label: String,
    pub description: String,
    pub available: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HouseTraderInfo {
    pub id: String,
    pub label: String,
    pub description: String,
}

// --- Matches --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Draft,
    Registration,
    Locked,
    Running,
    Paused,
    Intermission,
    Finished,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdminAction {
    OpenRegistration,
    Lock,
    Unlock,
    Start,
    Pause,
    Resume,
    CancelStage,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchSummary {
    pub id: MatchId,
    pub name: String,
    pub game: GameId,
    pub phase: Phase,
    pub stage: u32,
    pub stage_count: u32,
    pub seats: u32,
    pub created_at: Iso,
    pub updated_at: Iso,
    pub has_replay: bool,
    pub media: Vec<MediaInfo>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchView {
    pub id: MatchId,
    pub name: String,
    pub game: GameId,
    pub phase: Phase,
    pub settings: Settings,
    pub stage: u32,
    pub stage_count: u32,
    pub stage_label: String,
    pub join_open: bool,
    pub seats: Vec<Seat>,
    pub entries: Vec<Entry>,
    pub results: Vec<StageResult>,
    pub standings: Vec<Standing>,
    pub bracket: Option<Bracket>,
    pub record_head: Option<RecordHead>,
    pub created_at: Iso,
    pub updated_at: Iso,
    /// Module games' stage results; empty for arena games.
    pub module_results: Vec<ModuleStageResult>,
    pub has_replay: bool,
    pub media: Vec<MediaInfo>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchAdminView {
    #[serde(flatten)]
    pub view: MatchView,
    pub join_code: Option<String>,
    pub seat_tokens: BTreeMap<SeatId, String>,
    pub allowed_actions: Vec<AdminAction>,
    pub blockers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seat {
    pub id: SeatId,
    pub name: String,
    pub kind: SeatKind,
    pub has_entry: bool,
    pub eliminated: bool,
    pub joined_at: Iso,
}

// --- Entries --------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    Prompt(PromptEntry),
    Model(ModelEntry),
    House(HouseEntry),
    /// A module game's entry, built-in ones included (`house_id` set).
    Module(ModuleEntry),
}

impl Entry {
    pub fn seat_id(&self) -> &str {
        match self {
            Self::Prompt(entry) => &entry.seat_id,
            Self::Model(entry) => &entry.seat_id,
            Self::House(entry) => &entry.seat_id,
            Self::Module(entry) => &entry.seat_id,
        }
    }

    pub fn stage(&self) -> u32 {
        match self {
            Self::Prompt(entry) => entry.stage,
            Self::Model(entry) => entry.stage,
            Self::House(entry) => entry.stage,
            Self::Module(entry) => entry.stage,
        }
    }

    pub fn set_locked(&mut self, locked: bool) {
        match self {
            Self::Prompt(entry) => entry.locked = locked,
            Self::Model(entry) => entry.locked = locked,
            Self::House(entry) => entry.locked = locked,
            Self::Module(entry) => entry.locked = locked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PromptEntry {
    pub seat_id: SeatId,
    pub stage: u32,
    pub submitted_at: Iso,
    pub locked: bool,
    pub text: String,
    pub bytes: u32,
    pub digest: Digest,
    pub carried: bool,
    pub duplicate_of: Option<SeatId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelEntry {
    pub seat_id: SeatId,
    pub stage: u32,
    pub submitted_at: Iso,
    pub locked: bool,
    pub filename: String,
    pub bytes: u64,
    pub digest: Digest,
    pub qualification: Qualification,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HouseEntry {
    pub seat_id: SeatId,
    pub stage: u32,
    pub submitted_at: Iso,
    pub locked: bool,
    pub house_id: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualificationStatus {
    Pending,
    Passed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Qualification {
    pub status: QualificationStatus,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EntryRequest {
    Prompt {
        text: String,
    },
    House {
        house_id: String,
    },
    /// A module game's text and options. Files go to their own route.
    Module {
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        options: Option<Settings>,
    },
}

// --- Requests -------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateMatchRequest {
    pub name: String,
    pub game: GameId,
    #[serde(default)]
    pub settings: Settings,
    /// Labels for finding a match later: the harness sets `["harness"]`.
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateMatchRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub settings: Option<Settings>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddSeatKind {
    Player,
    House,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddSeatRequest {
    pub name: String,
    pub kind: AddSeatKind,
    #[serde(default)]
    pub house_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionRequest {
    pub action: AdminAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoinRequest {
    pub code: String,
    pub team_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JoinResponse {
    pub match_id: MatchId,
    pub seat_id: SeatId,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Me {
    pub seat_id: SeatId,
    #[serde(rename = "match")]
    pub match_view: MatchView,
}

// --- The crowd and actions ------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrowdJoinRequest {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrowdJoinResponse {
    pub match_id: MatchId,
    pub spectator_id: SpectatorId,
    pub token: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrowdMe {
    pub spectator_id: SpectatorId,
    pub name: String,
    #[serde(rename = "match")]
    pub match_view: MatchView,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActRequest {
    /// `{ "type": "<name>", … }`: the game's own vocabulary.
    pub action: Json,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActResponse {
    pub result: Json,
}

// --- Replay ---------------------------------------------------------------------------------

/// The first line of a replay download.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayHeader {
    pub match_id: MatchId,
    pub game: GameId,
    pub tier: FeedTier,
    pub duration_ms: u64,
    pub messages: u64,
}

/// Every later line: a feed message as the tier received it, `t` milliseconds after the first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayLine {
    pub t: u64,
    pub msg: FeedMessage,
}

// --- Results --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArenaStatus {
    Starting,
    Running,
    KnockedOut,
    StoppedOut,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageResult {
    pub stage: u32,
    pub label: String,
    pub scenario: String,
    pub seed: String,
    pub rows: Vec<StageRow>,
    pub pairings: Vec<Pairing>,
    pub record_head: RecordHead,
    pub ended_at: Iso,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageRow {
    pub seat_id: SeatId,
    pub rank: Option<u32>,
    pub ranked: bool,
    pub points: f64,
    pub mean_return: f64,
    pub spread: f64,
    pub runs: Vec<RunResult>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionCounts {
    pub accepted: u32,
    pub rejected: u32,
    pub late: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunResult {
    pub arena_id: ArenaId,
    pub run: u32,
    pub status: ArenaStatus,
    pub start_equity: f64,
    pub final_equity: f64,
    #[serde(rename = "return")]
    pub return_: f64,
    pub max_drawdown: f64,
    pub fills: u32,
    pub decisions: DecisionCounts,
    pub audit_failures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bracket {
    pub rounds: Vec<BracketRound>,
    pub champion: Option<SeatId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BracketRound {
    pub stage: u32,
    pub label: String,
    pub pairings: Vec<Pairing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecidedBy {
    Knockouts,
    Value,
    SuddenDeath,
    EarliestEntry,
    Bye,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pairing {
    pub index: u32,
    pub seats: [Option<SeatId>; 2],
    pub winner: Option<SeatId>,
    pub decided_by: Option<DecidedBy>,
    pub legs: Vec<Leg>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub leg: u32,
    pub results: Vec<LegResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegResult {
    pub seat_id: SeatId,
    pub arena_id: ArenaId,
    pub knocked_out: bool,
    pub knocked_out_step: Option<u32>,
    pub final_equity: f64,
    pub charge: f64,
    pub score: f64,
}

// --- Live state and the feed ----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Live {
    pub stage: u32,
    pub segment: String,
    pub segment_label: String,
    pub step: u32,
    pub steps: u32,
    pub turn: Option<u32>,
    pub turns: Option<u32>,
    pub step_ms: u64,
    pub resumes_at: Option<Iso>,
    pub arenas: Vec<ArenaLive>,
    pub leaderboard: Vec<LeaderRow>,
    pub events: Vec<LiveEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaLive {
    pub id: ArenaId,
    pub seat_id: SeatId,
    pub run: u32,
    pub group: String,
    pub pairing: Option<u32>,
    pub status: ArenaStatus,
    pub start_equity: f64,
    pub max_position: f64,
    pub series: Series,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub step: Vec<u32>,
    pub mark: Vec<f64>,
    pub equity: Vec<f64>,
    pub position: Vec<f64>,
    pub margin_ratio: Vec<Option<f64>>,
}

impl Series {
    pub fn push(&mut self, tick: &ArenaTick) {
        self.step.push(tick.step);
        self.mark.push(tick.mark);
        self.equity.push(tick.equity);
        self.position.push(tick.position);
        self.margin_ratio.push(tick.margin_ratio);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArenaTick {
    pub arena_id: ArenaId,
    pub step: u32,
    pub status: ArenaStatus,
    pub mark: f64,
    pub bid: f64,
    pub ask: f64,
    pub equity: f64,
    pub position: f64,
    pub margin_ratio: Option<f64>,
    pub resting: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeaderRow {
    pub seat_id: SeatId,
    pub rank: Option<u32>,
    pub ranked: bool,
    pub value: f64,
    pub spread: Option<f64>,
    pub knockouts: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveEventKind {
    SegmentStarted,
    SegmentEnded,
    Decision,
    Rejected,
    Late,
    Knockout,
    StopOut,
    ArenaFailed,
    Ruling,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveEvent {
    pub id: u64,
    pub at: Iso,
    pub stage: u32,
    pub segment: String,
    pub step: u32,
    pub kind: LiveEventKind,
    pub seat_id: Option<SeatId>,
    pub arena_id: Option<ArenaId>,
    pub text: String,
    pub decision: Option<DecisionData>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionData {
    pub turn: u32,
    pub run: u32,
    pub actions: Vec<Action>,
    pub say: Option<String>,
    pub effective_step: Option<u32>,
    pub latency_ms: Option<u64>,
    pub reason: Option<String>,
    /// Outer `None`: this tier does not receive the field, so it is left out. `Some(None)` is
    /// sent as `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<Option<String>>,
}

impl DecisionData {
    /// The same decision without the fields only its seat and organizers may see.
    pub fn public(&self) -> Self {
        Self {
            memo: None,
            raw: None,
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelloType {
    Hello,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelloAs {
    Admin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedHello {
    #[serde(rename = "type")]
    pub type_: HelloType,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default, rename = "as")]
    pub as_: Option<HelloAs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedTier {
    Public,
    Seat,
    Spectator,
    Admin,
}

/// A match as a feed message carries it: the plain view, or the organizer's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AnyMatchView {
    Admin(Box<MatchAdminView>),
    Public(Box<MatchView>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FeedMessage {
    Snapshot {
        seq: u64,
        tier: FeedTier,
        seat_id: Option<SeatId>,
        spectator_id: Option<SpectatorId>,
        #[serde(rename = "match")]
        match_view: AnyMatchView,
        /// Arena games' live state; `null` for module games.
        live: Option<Box<Live>>,
        /// Module games' live document; `null` for arena games and between stages.
        doc: Option<Box<Doc>>,
    },
    /// A change to a module game's document: each field present replaces (`public`, `mine`,
    /// `admin`) or appends (`append`, `events`).
    Doc {
        seq: u64,
        #[serde(flatten)]
        update: DocUpdate,
    },
    Match {
        seq: u64,
        #[serde(rename = "match")]
        match_view: AnyMatchView,
    },
    Tick {
        seq: u64,
        stage: u32,
        segment: String,
        step: u32,
        turn: Option<u32>,
        ticks: Vec<ArenaTick>,
        leaderboard: Vec<LeaderRow>,
    },
    Event {
        seq: u64,
        event: Box<LiveEvent>,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

impl FeedMessage {
    /// The message's number on its connection; `None` for an error.
    pub fn seq(&self) -> Option<u64> {
        match self {
            Self::Snapshot { seq, .. }
            | Self::Doc { seq, .. }
            | Self::Match { seq, .. }
            | Self::Tick { seq, .. }
            | Self::Event { seq, .. } => Some(*seq),
            Self::Error { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn decision_data_leaves_private_fields_out_only_when_withheld() {
        let mut decision = DecisionData {
            turn: 1,
            run: 2,
            actions: vec![Action::CancelAll],
            say: None,
            effective_step: Some(4),
            latency_ms: Some(12),
            reason: None,
            memo: Some(None),
            raw: Some(Some("{}".into())),
        };
        let full = serde_json::to_value(&decision).unwrap();
        assert_eq!(full["memo"], Value::Null);
        assert_eq!(full["raw"], "{}");
        decision = decision.public();
        let public = serde_json::to_value(&decision).unwrap();
        assert!(public.get("memo").is_none() && public.get("raw").is_none());
        assert_eq!(public["say"], Value::Null, "other nulls are still written");
    }

    #[test]
    fn enums_and_renamed_fields_use_the_contract_strings() {
        assert_eq!(
            serde_json::to_value(AdminAction::OpenRegistration).unwrap(),
            "open_registration"
        );
        assert_eq!(
            serde_json::to_value(ArenaStatus::KnockedOut).unwrap(),
            "knocked_out"
        );
        assert_eq!(
            serde_json::to_value(DecidedBy::EarliestEntry).unwrap(),
            "earliest_entry"
        );
        let entry = Entry::House(HouseEntry {
            seat_id: "s1".into(),
            stage: 0,
            submitted_at: "t".into(),
            locked: false,
            house_id: "hold".into(),
            label: "Holder".into(),
        });
        assert_eq!(serde_json::to_value(&entry).unwrap()["kind"], "house");
        let run = RunResult {
            arena_id: "a".into(),
            run: 1,
            status: ArenaStatus::Done,
            start_equity: 1.0,
            final_equity: 1.0,
            return_: 0.5,
            max_drawdown: 0.0,
            fills: 0,
            decisions: DecisionCounts::default(),
            audit_failures: vec![],
        };
        assert_eq!(serde_json::to_value(&run).unwrap()["return"], 0.5);
        let message = FeedMessage::Error {
            code: ErrorCode::Unauthorized,
            message: "x".into(),
        };
        assert_eq!(
            serde_json::to_value(&message).unwrap(),
            json!({"type": "error", "code": "unauthorized", "message": "x"})
        );
    }

    #[test]
    fn requests_refuse_unknown_fields() {
        assert!(
            serde_json::from_value::<EntryRequest>(json!({"kind": "prompt", "text": "x"})).is_ok()
        );
        assert!(
            serde_json::from_value::<EntryRequest>(json!({"kind": "prompt", "text": "x", "y": 1}))
                .is_err()
        );
        assert!(serde_json::from_value::<ActionRequest>(json!({"action": "explode"})).is_err());
        let hello: FeedHello = serde_json::from_value(json!({"type": "hello"})).unwrap();
        assert_eq!(hello.token, None);
        let hello: FeedHello =
            serde_json::from_value(json!({"type": "hello", "token": null, "as": "admin"})).unwrap();
        assert_eq!(hello.as_, Some(HelloAs::Admin));
    }
}
