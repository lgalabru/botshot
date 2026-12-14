//! The JSON shapes a module game shares with the host and the web app (`docs/platform.md`,
//! sections 2 to 8), as serde types.
//!
//! They live here, not in `botshot-engine`, because a game depends on the kit and nothing else
//! of the server's; the engine's `api` module re-exports every one of them, so the HTTP contract
//! is still read from one place. Field names, nulls and enum strings follow
//! `apps/web/src/lib/api/types.ts`. `Option<T>` fields are always written, as `null` when empty.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Any JSON value. A game's documents and actions are plain JSON.
pub type Json = Value;
/// `Record<string, SettingValue>`. Values are checked against a form, never trusted as they
/// arrive.
pub type Settings = BTreeMap<String, Value>;
pub type SeatId = String;
pub type Iso = String;
pub type Digest = String;

/// Every format in `Games.md`, plus `sandbox`, the worked example. A closed set: the web app
/// knows all of them, and the catalog lists the ones this server has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameId {
    TheSqueeze,
    StopHunt,
    PickOff,
    ThePit,
    SecretIngredient,
    PaperTrail,
    FinePrint,
    TheDesk,
    BurnRate,
    EarningsCall,
    TableStakes,
    LastCall,
    /// Fine Print's full version, a module game beside the first one's arena game.
    FinePrintShared,
    /// Stop Hunt's full version, a module game beside the first stage's arena game.
    StopHuntFull,
    /// The reference module game. Compiled into the server only with its `sandbox` feature.
    Sandbox,
}

impl GameId {
    pub const ALL: [GameId; 15] = [
        Self::TheSqueeze,
        Self::StopHunt,
        Self::PickOff,
        Self::ThePit,
        Self::SecretIngredient,
        Self::PaperTrail,
        Self::FinePrint,
        Self::TheDesk,
        Self::BurnRate,
        Self::EarningsCall,
        Self::TableStakes,
        Self::LastCall,
        Self::FinePrintShared,
        Self::StopHuntFull,
        Self::Sandbox,
    ];

    /// The id as the contract writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TheSqueeze => "the_squeeze",
            Self::StopHunt => "stop_hunt",
            Self::PickOff => "pick_off",
            Self::ThePit => "the_pit",
            Self::SecretIngredient => "secret_ingredient",
            Self::PaperTrail => "paper_trail",
            Self::FinePrint => "fine_print",
            Self::TheDesk => "the_desk",
            Self::BurnRate => "burn_rate",
            Self::EarningsCall => "earnings_call",
            Self::TableStakes => "table_stakes",
            Self::LastCall => "last_call",
            Self::FinePrintShared => "fine_print_shared",
            Self::StopHuntFull => "stop_hunt_full",
            Self::Sandbox => "sandbox",
        }
    }

    /// Its number in `Games.md`; 0 for `sandbox`, which is not one of the twelve. Written out
    /// per id because a format can have two ids: a later version beside a first one that keeps
    /// its recorded matches (`fine_print` and `fine_print_shared` are both 7, `stop_hunt` and
    /// `stop_hunt_full` both 2).
    pub fn number(self) -> u32 {
        match self {
            Self::TheSqueeze => 1,
            Self::StopHunt | Self::StopHuntFull => 2,
            Self::PickOff => 3,
            Self::ThePit => 4,
            Self::SecretIngredient => 5,
            Self::PaperTrail => 6,
            Self::FinePrint | Self::FinePrintShared => 7,
            Self::TheDesk => 8,
            Self::BurnRate => 9,
            Self::EarningsCall => 10,
            Self::TableStakes => 11,
            Self::LastCall => 12,
            Self::Sandbox => 0,
        }
    }
}

impl std::fmt::Display for GameId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// --- Errors ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    TooLarge,
    Unavailable,
    Internal,
}

impl ErrorCode {
    pub fn http_status(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::Unauthorized => 401,
            Self::Forbidden => 403,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::TooLarge => 413,
            Self::Unavailable => 503,
            Self::Internal => 500,
        }
    }
}

// --- The catalog ----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// Fine Print.
    Prompt,
    /// Stop Hunt.
    Model,
    /// A module game's text, options and files, per its [`EntrySpec`].
    Module,
    /// A seat brings nothing.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Arena,
    Module,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatRange {
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameInfo {
    pub id: GameId,
    pub name: String,
    pub summary: String,
    pub stage_label: String,
    pub entry_kind: EntryKind,
    pub settings: Vec<SettingField>,
    pub presets: Vec<Preset>,
    pub engine: Engine,
    /// Its number in `Games.md`, 1 to 12.
    pub number: u32,
    /// One line, for cards.
    pub tagline: String,
    pub seats: SeatRange,
    /// Module games; `None` when a seat brings nothing.
    pub entry: Option<EntrySpec>,
    /// `None` when spectators only watch.
    pub crowd: Option<CrowdSpec>,
    /// Built-in entries an organizer can seat.
    pub house: Vec<HouseOption>,
    /// A version kept so its recorded matches still load and replay, and so tests and old
    /// scenarios can still create matches of it, but no longer offered when an organizer
    /// creates a match: a later version under another id with the same number replaces it.
    /// Missing means false.
    #[serde(default)]
    pub retired: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingKind {
    Int,
    Float,
    Bool,
    Choice,
    ChoiceList,
    Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingField {
    pub key: String,
    pub label: String,
    pub help: String,
    pub group: String,
    pub kind: SettingKind,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub unit: Option<String>,
    pub choices: Option<Vec<Choice>>,
    pub length_from: Option<String>,
    pub default: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub note: Option<String>,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextSpec {
    pub label: String,
    pub help: String,
    pub max_bytes: u32,
    pub placeholder: String,
    /// The fixed text the game wraps around every entry (the instructions every seat's model
    /// gets before the entry), shown in the catalog, above the entry box and in the lobby.
    /// `None` when the game publishes none. Missing means `None`.
    #[serde(default)]
    pub house_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntrySpec {
    pub text: Option<TextSpec>,
    /// Knobs sent with the entry; the same field type as match settings.
    pub options: Vec<SettingField>,
    pub files: Vec<FileSlot>,
    pub rewrite_between_stages: bool,
    /// True: every posted entry is public at once. False: public when the match ends.
    pub public: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileSlot {
    pub slot: String,
    pub label: String,
    pub help: String,
    pub max_bytes: u64,
    pub required: bool,
    /// What a browser's file picker offers: `.onnx`, `application/json`, ….
    pub accept: String,
    /// True: a seat may also send this slot's file while a stage runs, as an `upload`
    /// [`crate::Incoming`] the game answers, as often as the game allows.
    #[serde(default)]
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrowdSpec {
    pub summary: String,
    /// Play money each spectator starts with, when the crowd plays for chips.
    pub start_balance: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HouseOption {
    pub id: String,
    pub label: String,
    pub description: String,
}

// --- Seats, entries and results -------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatKind {
    Player,
    Baseline,
    House,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordHead {
    pub seq: u64,
    pub hash: Digest,
}

/// One seat's place in the match. Arena games and module games share the shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    pub seat_id: SeatId,
    pub rank: Option<u32>,
    pub ranked: bool,
    pub points: f64,
    pub total_return: f64,
    pub eliminated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Pending,
    Passed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntryCheckView {
    pub status: CheckStatus,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntryFile {
    pub slot: String,
    pub filename: String,
    pub bytes: u64,
    pub digest: Digest,
}

/// A module game's entry as the API shows it. Inside the engine's `Entry` it carries
/// `kind: "module"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleEntry {
    pub seat_id: SeatId,
    pub stage: u32,
    pub submitted_at: Iso,
    pub locked: bool,
    /// SHA-256 over text, options, file digests and the house id.
    pub digest: Digest,
    /// One line the game writes.
    pub summary: String,
    pub text: Option<String>,
    pub options: Settings,
    pub files: Vec<EntryFile>,
    pub house_id: Option<String>,
    pub check: EntryCheckView,
}

impl ModuleEntry {
    /// The entry as people other than its seat and organizers see it before it is public.
    pub fn redacted(&self) -> Self {
        Self {
            text: None,
            options: Settings::new(),
            files: self
                .files
                .iter()
                .map(|file| EntryFile {
                    filename: String::new(),
                    ..file.clone()
                })
                .collect(),
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultRow {
    pub seat_id: SeatId,
    pub rank: Option<u32>,
    pub score: f64,
    pub headline: String,
    pub eliminated: bool,
    pub detail: Json,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleStageResult {
    pub stage: u32,
    pub label: String,
    pub ended_at: Iso,
    /// True for a stage that was cancelled or cut off by a restart: no rows count.
    pub voided: bool,
    pub rows: Vec<ResultRow>,
    pub summary: Json,
    pub record_head: RecordHead,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    pub name: String,
    pub bytes: u64,
    pub content_type: String,
    pub uploaded_at: Iso,
}

// --- The live document ----------------------------------------------------------------------

/// A module game's live document as one viewer holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub stage: u32,
    /// Show clock: milliseconds of stage time, pauses excluded.
    pub clock_ms: u64,
    pub public: Json,
    /// This seat's or spectator's private part.
    pub mine: Json,
    /// Organizers only.
    pub admin: Json,
    pub series: BTreeMap<String, Vec<Json>>,
    /// The timeline, oldest first. A snapshot carries the last 500.
    pub events: Vec<DocEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocEvent {
    pub id: u64,
    /// Show clock.
    pub at_ms: u64,
    pub kind: String,
    pub text: String,
    pub seat_id: Option<SeatId>,
    pub data: Json,
    /// True: only this viewer's tier received it.
    pub private: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn game_ids_are_the_contract_strings_and_numbers() {
        for id in GameId::ALL {
            assert_eq!(serde_json::to_value(id).unwrap(), id.as_str());
        }
        assert_eq!(GameId::TheSqueeze.number(), 1);
        assert_eq!(GameId::StopHunt.number(), 2);
        assert_eq!(GameId::StopHuntFull.number(), 2);
        assert_eq!(GameId::StopHuntFull.as_str(), "stop_hunt_full");
        assert_eq!(GameId::FinePrint.number(), 7);
        assert_eq!(GameId::FinePrintShared.number(), 7);
        assert_eq!(GameId::TheDesk.number(), 8);
        assert_eq!(GameId::LastCall.number(), 12);
        assert_eq!(GameId::Sandbox.number(), 0);
        assert_eq!(
            serde_json::to_value(EntryKind::None).unwrap(),
            json!("none")
        );
    }

    #[test]
    fn every_format_has_an_id_and_two_ids_may_share_a_number() {
        for number in 1..=12 {
            assert!(
                GameId::ALL.iter().any(|id| id.number() == number),
                "{number}"
            );
        }
        let sevens: Vec<_> = GameId::ALL.iter().filter(|id| id.number() == 7).collect();
        assert_eq!(sevens, [&GameId::FinePrint, &GameId::FinePrintShared]);
        let twos: Vec<_> = GameId::ALL.iter().filter(|id| id.number() == 2).collect();
        assert_eq!(twos, [&GameId::StopHunt, &GameId::StopHuntFull]);
    }

    #[test]
    fn a_catalog_entry_without_retired_is_not_retired() {
        let info = GameInfo {
            id: GameId::FinePrint,
            name: "n".into(),
            summary: String::new(),
            stage_label: "Heat".into(),
            entry_kind: EntryKind::Prompt,
            settings: Vec::new(),
            presets: Vec::new(),
            engine: Engine::Arena,
            number: 7,
            tagline: String::new(),
            seats: SeatRange { min: 2, max: 4 },
            entry: None,
            crowd: None,
            house: Vec::new(),
            retired: true,
        };
        let mut value = serde_json::to_value(&info).unwrap();
        assert_eq!(value["retired"], json!(true));
        value.as_object_mut().unwrap().remove("retired");
        let read: GameInfo = serde_json::from_value(value).unwrap();
        assert!(!read.retired);
    }

    #[test]
    fn house_text_is_published_and_missing_means_none() {
        let spec = TextSpec {
            label: "Prompt".into(),
            help: String::new(),
            max_bytes: 1024,
            placeholder: String::new(),
            house_text: Some("You trade one account.".into()),
        };
        let mut value = serde_json::to_value(&spec).unwrap();
        assert_eq!(value["house_text"], json!("You trade one account."));
        value.as_object_mut().unwrap().remove("house_text");
        let read: TextSpec = serde_json::from_value(value).unwrap();
        assert_eq!(read.house_text, None);
    }

    #[test]
    fn a_redacted_entry_keeps_sizes_and_digests_only() {
        let entry = ModuleEntry {
            seat_id: "s1".into(),
            stage: 0,
            submitted_at: "t".into(),
            locked: false,
            digest: "d".into(),
            summary: "Brief".into(),
            text: Some("secret".into()),
            options: [("k".to_string(), json!(1))].into(),
            files: vec![EntryFile {
                slot: "notes".into(),
                filename: "plan.txt".into(),
                bytes: 4,
                digest: "f".into(),
            }],
            house_id: None,
            check: EntryCheckView {
                status: CheckStatus::Passed,
                detail: None,
            },
        };
        let shown = serde_json::to_string(&entry.redacted()).unwrap();
        assert!(!shown.contains("secret") && !shown.contains("plan.txt"));
        assert!(shown.contains("\"bytes\":4") && shown.contains("\"summary\":\"Brief\""));
    }
}
