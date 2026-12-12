//! A match's state, the rules for changing it phase by phase (`docs/api.md`, "A match, phase by
//! phase"), and the views the API serves.
//!
//! Every change is made on a copy: the caller appends the frames a change returns to the record,
//! saves the copy, and only then replaces the live state, so the record, the file on disk and
//! what clients see never disagree.

use std::collections::{BTreeMap, HashMap};

use botshot_engine::api::{
    AdminAction, AnyMatchView, Bracket, Entry, GameId, HouseEntry, MatchAdminView, MatchSummary,
    MatchView, ModelEntry, Phase, PromptEntry, Qualification, QualificationStatus, RecordHead,
    Seat, SeatKind, Settings, StageResult, Standing,
};
use botshot_engine::catalog::Registry;
use botshot_engine::fine_print::{self, FpSettings};
use botshot_engine::stop_hunt::{self, ShSettings};
use botshot_engine::trader::house_label;
use botshot_engine::util::{derive_seed, now_iso, random_seed, seed_from_text};
use botshot_proto::arena::MarketKind;
use botshot_record::{Draft, Kind, Visibility, sha256_hex};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::random_token;
use crate::error::{ApiErr, ApiResult};

/// Longest name for a match or a team, in bytes.
pub const MAX_NAME_BYTES: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatState {
    pub id: String,
    pub name: String,
    pub kind: SeatKind,
    pub joined_at: String,
    /// The seat's only credential. Players only.
    pub token: Option<String>,
}

/// One prompt as posted, for spotting copies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Posted {
    pub seat_id: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchState {
    pub id: String,
    pub name: String,
    pub game: GameId,
    pub phase: Phase,
    /// Normalized against the game's form when last changed.
    pub settings: Settings,
    /// The current stage, or the next to run.
    pub stage: u32,
    pub join_code: String,
    pub seats: Vec<SeatState>,
    pub next_seat: u32,
    pub entries: Vec<Entry>,
    /// The order each seat's current entry arrived in: smaller is earlier.
    pub entry_order: BTreeMap<String, u64>,
    pub entry_counter: u64,
    /// Every prompt version posted, in order.
    pub posted: Vec<Posted>,
    pub results: Vec<StageResult>,
    pub bracket: Option<Bracket>,
    /// Stop Hunt: seats left out of the bracket at the draw for want of a playable entry.
    pub dropped: Vec<String>,
    /// The seed drawn when a stage was locked, kept sealed in the record until it ends.
    pub seeds: BTreeMap<u32, u64>,
    pub created_at: String,
    pub updated_at: String,
    /// Bumped whenever a running stage is started, cancelled or voided, so a stage thread that
    /// finishes after it was cancelled knows its results no longer count.
    pub generation: u64,
}

/// A match's settings, read for its game.
pub enum Rules {
    FinePrint(FpSettings),
    StopHunt(ShSettings),
}

impl Rules {
    pub fn market(&self) -> MarketKind {
        match self {
            Self::FinePrint(fp) => fp.market,
            Self::StopHunt(sh) => sh.market,
        }
    }

    pub fn max_seats(&self) -> u32 {
        match self {
            Self::FinePrint(fp) => fp.max_seats,
            Self::StopHunt(sh) => sh.max_seats,
        }
    }
}

pub fn parse_rules(
    registry: &Registry,
    game: GameId,
    settings: &Settings,
) -> Result<(Rules, Settings), String> {
    match game {
        GameId::FinePrint => FpSettings::parse(registry, settings)
            .map(|(fp, normalized)| (Rules::FinePrint(fp), normalized)),
        GameId::StopHunt => ShSettings::parse(registry, settings)
            .map(|(sh, normalized)| (Rules::StopHunt(sh), normalized)),
    }
}

fn check_name(name: &str, what: &str) -> ApiResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ApiErr::bad_request(format!("{what} cannot be empty")));
    }
    if name.len() > MAX_NAME_BYTES {
        return Err(ApiErr::bad_request(format!(
            "{what} is {} bytes; the most allowed is {MAX_NAME_BYTES}",
            name.len()
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(ApiErr::bad_request(format!(
            "{what} cannot contain control characters"
        )));
    }
    Ok(name.to_string())
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Draft => "draft",
        Phase::Registration => "registration",
        Phase::Locked => "locked",
        Phase::Running => "running",
        Phase::Paused => "paused",
        Phase::Intermission => "intermission",
        Phase::Finished => "finished",
        Phase::Cancelled => "cancelled",
    }
}

impl MatchState {
    pub fn new(
        registry: &Registry,
        id: String,
        name: &str,
        game: GameId,
        settings: &Settings,
        join_code: String,
    ) -> ApiResult<(Self, Vec<Draft>)> {
        let name = check_name(name, "The match name")?;
        let (rules, settings) =
            parse_rules(registry, game, settings).map_err(ApiErr::bad_request)?;
        let now = now_iso();
        let mut state = Self {
            id,
            name,
            game,
            phase: Phase::Draft,
            settings,
            stage: 0,
            join_code,
            seats: Vec::new(),
            next_seat: 1,
            entries: Vec::new(),
            entry_order: BTreeMap::new(),
            entry_counter: 0,
            posted: Vec::new(),
            results: Vec::new(),
            bracket: None,
            dropped: Vec::new(),
            seeds: BTreeMap::new(),
            created_at: now.clone(),
            updated_at: now,
            generation: 0,
        };
        let mut frames = vec![Draft::new(
            Kind::MatchConfigured,
            &configuration(registry, &state, &rules),
        )];
        frames.extend(state.sync_baselines(&rules));
        Ok((state, frames))
    }

    pub fn rules(&self, registry: &Registry) -> Result<Rules, String> {
        parse_rules(registry, self.game, &self.settings).map(|(rules, _)| rules)
    }

    fn touch(&mut self) {
        self.updated_at = now_iso();
    }

    fn set_phase(&mut self, to: Phase, action: &str) -> Draft {
        let from = self.phase;
        self.phase = to;
        Draft::new(
            Kind::PhaseChanged,
            &json!({"from": phase_name(from), "to": phase_name(to), "by": action, "stage": self.stage}),
        )
        .stage(self.stage)
    }

    pub fn seat(&self, id: &str) -> Option<&SeatState> {
        self.seats.iter().find(|seat| seat.id == id)
    }

    fn players(&self) -> impl Iterator<Item = &SeatState> {
        self.seats
            .iter()
            .filter(|seat| seat.kind == SeatKind::Player)
    }

    /// Whether the first stage has been locked: seats and settings are fixed from then on.
    fn past_first_lock(&self) -> bool {
        !matches!(self.phase, Phase::Draft | Phase::Registration)
    }

    /// Adds or removes the baseline seats to match the setting.
    fn sync_baselines(&mut self, rules: &Rules) -> Vec<Draft> {
        let wanted = matches!(rules, Rules::FinePrint(fp) if fp.baselines);
        let mut frames = Vec::new();
        let has = self
            .seats
            .iter()
            .any(|seat| seat.kind == SeatKind::Baseline);
        if wanted && !has {
            for (id, name, _) in fine_print::baselines() {
                self.seats.push(SeatState {
                    id: id.into(),
                    name: name.into(),
                    kind: SeatKind::Baseline,
                    joined_at: now_iso(),
                    token: None,
                });
                frames.push(Draft::new(
                    Kind::SeatAdded,
                    &json!({"seat": id, "name": name, "kind": "baseline"}),
                ));
            }
        } else if !wanted && has {
            for seat in self.seats.iter().filter(|s| s.kind == SeatKind::Baseline) {
                frames.push(Draft::new(Kind::SeatRemoved, &json!({"seat": seat.id})));
            }
            self.seats.retain(|seat| seat.kind != SeatKind::Baseline);
        }
        frames
    }

    /// How many seats count toward the cap: baselines do not.
    fn counted_seats(&self) -> u32 {
        self.seats
            .iter()
            .filter(|seat| seat.kind != SeatKind::Baseline)
            .count() as u32
    }

    pub fn has_free_seat(&self, registry: &Registry) -> bool {
        self.rules(registry)
            .map(|rules| self.counted_seats() < rules.max_seats())
            .unwrap_or(false)
    }

    pub fn update(
        &mut self,
        registry: &Registry,
        name: Option<&str>,
        settings: Option<&Settings>,
    ) -> ApiResult<Vec<Draft>> {
        if !matches!(self.phase, Phase::Draft | Phase::Registration) {
            return Err(ApiErr::conflict(
                "Settings can be changed only in draft and registration",
            ));
        }
        let mut frames = Vec::new();
        if let Some(name) = name {
            self.name = check_name(name, "The match name")?;
        }
        if let Some(settings) = settings {
            let (rules, normalized) =
                parse_rules(registry, self.game, settings).map_err(ApiErr::bad_request)?;
            if self.counted_seats() > rules.max_seats() {
                return Err(ApiErr::bad_request(format!(
                    "The match already has {} seats; the seat limit cannot go below that",
                    self.counted_seats()
                )));
            }
            self.settings = normalized;
            frames.extend(self.sync_baselines(&rules));
            // A prompt over a lowered cap is not valid any more; its seat must write again.
            if let Rules::FinePrint(fp) = &rules {
                let cap = fp.prompt_cap_bytes;
                self.entries.retain(|entry| match entry {
                    Entry::Prompt(prompt) => (prompt.bytes as usize) <= cap,
                    _ => true,
                });
            }
        }
        frames.insert(
            0,
            Draft::new(
                Kind::SettingsChanged,
                &json!({"name": self.name, "settings": self.settings}),
            ),
        );
        self.touch();
        Ok(frames)
    }

    pub fn add_seat(
        &mut self,
        registry: &Registry,
        name: &str,
        house_id: Option<&str>,
    ) -> ApiResult<(String, Vec<Draft>)> {
        if self.past_first_lock() || matches!(self.phase, Phase::Cancelled | Phase::Finished) {
            return Err(ApiErr::conflict(
                "Seats can be added only before the first lock",
            ));
        }
        let name = check_name(name, "The seat name")?;
        if self
            .seats
            .iter()
            .any(|seat| seat.name.eq_ignore_ascii_case(&name))
        {
            return Err(ApiErr::bad_request(format!(
                "A seat is already called {name:?}"
            )));
        }
        if !self.has_free_seat(registry) {
            return Err(ApiErr::conflict("The match has no free seat"));
        }
        let id = format!("s{}", self.next_seat);
        self.next_seat += 1;
        let now = now_iso();
        let mut frames = Vec::new();
        match house_id {
            None => {
                self.seats.push(SeatState {
                    id: id.clone(),
                    name: name.clone(),
                    kind: SeatKind::Player,
                    joined_at: now,
                    token: Some(random_token()),
                });
                frames.push(Draft::new(
                    Kind::SeatAdded,
                    &json!({"seat": id, "name": name, "kind": "player"}),
                ));
            }
            Some(house_id) => {
                if self.game != GameId::StopHunt {
                    return Err(ApiErr::bad_request(
                        "Built-in traders fill seats in Stop Hunt only",
                    ));
                }
                let label = house_label(house_id).ok_or_else(|| {
                    ApiErr::bad_request(format!("There is no built-in trader {house_id:?}"))
                })?;
                self.seats.push(SeatState {
                    id: id.clone(),
                    name: name.clone(),
                    kind: SeatKind::House,
                    joined_at: now.clone(),
                    token: None,
                });
                frames.push(Draft::new(
                    Kind::SeatAdded,
                    &json!({"seat": id, "name": name, "kind": "house", "house_id": house_id}),
                ));
                frames.push(self.put_house_entry(&id, house_id, label));
            }
        }
        self.touch();
        Ok((id, frames))
    }

    pub fn remove_seat(&mut self, seat_id: &str) -> ApiResult<Vec<Draft>> {
        if self.past_first_lock() || matches!(self.phase, Phase::Cancelled | Phase::Finished) {
            return Err(ApiErr::conflict(
                "Seats can be removed only before the first lock",
            ));
        }
        let seat = self
            .seat(seat_id)
            .ok_or_else(|| ApiErr::not_found(format!("There is no seat {seat_id:?}")))?;
        if seat.kind == SeatKind::Baseline {
            return Err(ApiErr::bad_request(
                "Baseline seats follow the baselines setting; turn it off to remove them",
            ));
        }
        self.seats.retain(|seat| seat.id != seat_id);
        self.entries.retain(|entry| entry.seat_id() != seat_id);
        self.entry_order.remove(seat_id);
        self.touch();
        Ok(vec![Draft::new(
            Kind::SeatRemoved,
            &json!({"seat": seat_id}),
        )])
    }

    pub fn join(
        &mut self,
        registry: &Registry,
        team_name: &str,
    ) -> ApiResult<(String, String, Vec<Draft>)> {
        if self.phase != Phase::Registration {
            return Err(ApiErr::conflict("This match is not taking new seats"));
        }
        let (seat_id, frames) = self.add_seat(registry, team_name, None)?;
        let token = self
            .seat(&seat_id)
            .and_then(|seat| seat.token.clone())
            .expect("a player seat has a token");
        Ok((seat_id, token, frames))
    }

    /// Players write entries in registration and, for Fine Print, intermission. An organizer may
    /// also prepare them in draft.
    fn entries_open(&self, by_organizer: bool) -> ApiResult<()> {
        match (self.game, self.phase) {
            (_, Phase::Draft) if by_organizer => Ok(()),
            (_, Phase::Registration) => Ok(()),
            (GameId::FinePrint, Phase::Intermission) => Ok(()),
            (GameId::StopHunt, Phase::Intermission) => Err(ApiErr::conflict(
                "Stop Hunt entries are fixed once the bracket is drawn",
            )),
            _ => Err(ApiErr::conflict("Entries are not open in this phase")),
        }
    }

    fn entry_seat(&self, seat_id: &str) -> ApiResult<&SeatState> {
        let seat = self
            .seat(seat_id)
            .ok_or_else(|| ApiErr::not_found(format!("There is no seat {seat_id:?}")))?;
        if seat.kind != SeatKind::Player {
            return Err(ApiErr::bad_request("Only player seats take entries"));
        }
        Ok(seat)
    }

    fn next_order(&mut self, seat_id: &str) -> u64 {
        self.entry_counter += 1;
        self.entry_order
            .insert(seat_id.to_string(), self.entry_counter);
        self.entry_counter
    }

    /// A Fine Print prompt for the current stage. It replaces the seat's earlier version for this
    /// stage; every version is in the record.
    pub fn submit_prompt(
        &mut self,
        registry: &Registry,
        seat_id: &str,
        text: &str,
        by_organizer: bool,
    ) -> ApiResult<Vec<Draft>> {
        let Ok(Rules::FinePrint(fp)) = self.rules(registry) else {
            return Err(ApiErr::bad_request(
                "Stop Hunt entries are model files or built-in traders",
            ));
        };
        self.entries_open(by_organizer)?;
        self.entry_seat(seat_id)?;
        if text.trim().is_empty() {
            return Err(ApiErr::bad_request("The prompt is empty"));
        }
        if text.len() > fp.prompt_cap_bytes {
            return Err(ApiErr::too_large(format!(
                "The prompt is {} bytes; the cap is {} bytes of UTF-8",
                text.len(),
                fp.prompt_cap_bytes
            )));
        }
        let digest = sha256_hex(text.as_bytes());
        // Whoever posted these bytes first owns them, even if a copy was posted since.
        let duplicate_of = self
            .posted
            .iter()
            .find(|posted| posted.digest == digest)
            .filter(|first| first.seat_id != seat_id)
            .map(|first| first.seat_id.clone());
        self.posted.push(Posted {
            seat_id: seat_id.into(),
            digest: digest.clone(),
        });
        self.next_order(seat_id);
        let stage = self.stage;
        let entry = PromptEntry {
            seat_id: seat_id.into(),
            stage,
            submitted_at: now_iso(),
            locked: false,
            text: text.into(),
            bytes: text.len() as u32,
            digest: digest.clone(),
            carried: false,
            duplicate_of: duplicate_of.clone(),
        };
        self.entries
            .retain(|e| !(e.seat_id() == seat_id && e.stage() == stage));
        self.entries.push(Entry::Prompt(entry));
        self.touch();
        Ok(vec![
            Draft::new(
                Kind::EntrySubmitted,
                &json!({
                    "seat": seat_id, "kind": "prompt", "text": text, "bytes": text.len(),
                    "digest": digest, "duplicate_of": duplicate_of,
                }),
            )
            .stage(stage),
        ])
    }

    fn put_house_entry(&mut self, seat_id: &str, house_id: &str, label: &str) -> Draft {
        self.next_order(seat_id);
        self.entries.retain(|entry| entry.seat_id() != seat_id);
        self.entries.push(Entry::House(HouseEntry {
            seat_id: seat_id.into(),
            stage: 0,
            submitted_at: now_iso(),
            locked: false,
            house_id: house_id.into(),
            label: label.into(),
        }));
        Draft::new(
            Kind::EntrySubmitted,
            &json!({"seat": seat_id, "kind": "house", "house_id": house_id}),
        )
        .stage(0)
    }

    /// A player choosing a built-in trader. `by_organizer` lifts the match's setting.
    pub fn submit_house(
        &mut self,
        registry: &Registry,
        seat_id: &str,
        house_id: &str,
        by_organizer: bool,
    ) -> ApiResult<Vec<Draft>> {
        let Ok(Rules::StopHunt(sh)) = self.rules(registry) else {
            return Err(ApiErr::bad_request("Fine Print entries are prompts"));
        };
        self.entries_open(by_organizer)?;
        self.entry_seat(seat_id)?;
        if !sh.house_choice && !by_organizer {
            return Err(ApiErr::forbidden(
                "This match does not let players pick a built-in trader",
            ));
        }
        let label = house_label(house_id).ok_or_else(|| {
            ApiErr::bad_request(format!("There is no built-in trader {house_id:?}"))
        })?;
        let frame = self.put_house_entry(seat_id, house_id, label);
        self.touch();
        Ok(vec![frame])
    }

    /// Checks that a model upload is allowed before the file is read and checked.
    pub fn model_upload_allowed(
        &self,
        registry: &Registry,
        seat_id: &str,
        by_organizer: bool,
    ) -> ApiResult<ShSettings> {
        let Ok(Rules::StopHunt(sh)) = self.rules(registry) else {
            return Err(ApiErr::bad_request("Fine Print entries are prompts"));
        };
        self.entries_open(by_organizer)?;
        self.entry_seat(seat_id)?;
        Ok(sh)
    }

    pub fn submit_model(
        &mut self,
        seat_id: &str,
        filename: &str,
        bytes: u64,
        digest: &str,
        qualification: Qualification,
        by_organizer: bool,
    ) -> ApiResult<Vec<Draft>> {
        self.entries_open(by_organizer)?;
        self.entry_seat(seat_id)?;
        self.next_order(seat_id);
        self.entries.retain(|entry| entry.seat_id() != seat_id);
        self.entries.push(Entry::Model(ModelEntry {
            seat_id: seat_id.into(),
            stage: 0,
            submitted_at: now_iso(),
            locked: false,
            filename: filename.into(),
            bytes,
            digest: digest.into(),
            qualification: qualification.clone(),
        }));
        self.touch();
        Ok(vec![
            Draft::new(
                Kind::EntrySubmitted,
                &json!({"seat": seat_id, "kind": "model", "filename": filename, "bytes": bytes, "digest": digest}),
            )
            .stage(0),
            Draft::new(
                Kind::EntryChecked,
                &json!({"seat": seat_id, "digest": digest, "qualification": qualification}),
            )
            .stage(0),
        ])
    }

    /// The prompt a Fine Print seat plays `stage` with: its own for that stage, or its latest
    /// earlier one carried over.
    fn prompt_for(&self, seat_id: &str, stage: u32) -> Option<&PromptEntry> {
        self.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Prompt(prompt) if prompt.seat_id == seat_id && prompt.stage <= stage => {
                    Some(prompt)
                }
                _ => None,
            })
            .max_by_key(|prompt| prompt.stage)
    }

    /// Whether a Stop Hunt seat's entry can play: a built-in trader, or a model that has not
    /// failed its check.
    fn sh_playable(&self, seat_id: &str) -> bool {
        self.entries.iter().any(|entry| match entry {
            Entry::House(house) => house.seat_id == seat_id,
            Entry::Model(model) => {
                model.seat_id == seat_id
                    && model.qualification.status != QualificationStatus::Failed
            }
            Entry::Prompt(_) => false,
        })
    }

    fn sh_entrants(&self) -> Vec<String> {
        self.seats
            .iter()
            .filter(|seat| seat.kind != SeatKind::Baseline && self.sh_playable(&seat.id))
            .map(|seat| seat.id.clone())
            .collect()
    }

    /// Why `lock` (in registration or intermission) or `start` (when locked) would be refused.
    pub fn blockers(&self, registry: &Registry) -> Vec<String> {
        let rules = match self.rules(registry) {
            Ok(rules) => rules,
            Err(reason) => return vec![format!("The settings are no longer valid: {reason}")],
        };
        let locking = matches!(self.phase, Phase::Registration | Phase::Intermission);
        if !locking && self.phase != Phase::Locked {
            return Vec::new();
        }
        let mut blockers = Vec::new();
        match &rules {
            Rules::FinePrint(fp) => {
                blockers.extend(fp.blockers(registry, self.stage));
                // One arena per run of every seat that plays, baselines included.
                if let Some(capacity) = registry.capacity(fp.market) {
                    let seats = self
                        .seats
                        .iter()
                        .filter(|seat| {
                            seat.kind == SeatKind::Baseline
                                || self.prompt_for(&seat.id, self.stage).is_some()
                        })
                        .count();
                    let arenas = seats as u64 * u64::from(fp.runs);
                    if arenas > u64::from(capacity) {
                        blockers.push(format!(
                            "This heat needs {arenas} arenas ({seats} seats × {} runs) but this server runs at most {capacity} on the {} market: use fewer runs, seats or baselines",
                            fp.runs,
                            botshot_engine::catalog::market_label(fp.market)
                        ));
                    }
                }
                if locking {
                    let playing = self
                        .players()
                        .filter(|seat| self.prompt_for(&seat.id, self.stage).is_some())
                        .count();
                    if playing < 2 {
                        blockers.push(format!(
                            "Fewer than two seats can play: {playing} {} a prompt",
                            if playing == 1 { "has" } else { "have" }
                        ));
                    }
                }
            }
            Rules::StopHunt(sh) => {
                blockers.extend(sh.blockers(registry));
                if locking && self.bracket.is_none() {
                    let has_models = self
                        .entries
                        .iter()
                        .any(|entry| matches!(entry, Entry::Model(_)));
                    if has_models && registry.traders().is_none() {
                        blockers.push(
                            "Uploaded models cannot be run: the Trader runner is not available in this build"
                                .into(),
                        );
                    }
                    let playing = self.sh_entrants().len();
                    if playing < 2 {
                        blockers.push(format!(
                            "Fewer than two seats can play: {playing} {} a built-in trader or a model that has not failed its check",
                            if playing == 1 { "has" } else { "have" }
                        ));
                    }
                }
            }
        }
        blockers
    }

    fn stage_seed(&self, seed_text: &str, label: &str) -> u64 {
        if seed_text.is_empty() {
            random_seed()
        } else {
            derive_seed(seed_from_text(seed_text), label)
        }
    }

    /// Locks the entries for the next stage. For Stop Hunt's first lock, `checked` holds each
    /// uploaded model's fresh qualification and the bracket is drawn.
    pub fn lock(
        &mut self,
        registry: &Registry,
        checked: &HashMap<String, Qualification>,
    ) -> ApiResult<Vec<Draft>> {
        if !matches!(self.phase, Phase::Registration | Phase::Intermission) {
            return Err(ApiErr::conflict(
                "lock is allowed in registration and intermission",
            ));
        }
        let rules = self.rules(registry).map_err(ApiErr::conflict)?;
        let mut frames = Vec::new();
        if let Rules::StopHunt(_) = rules
            && self.bracket.is_none()
        {
            for entry in &mut self.entries {
                if let Entry::Model(model) = entry
                    && let Some(qualification) = checked.get(&model.seat_id)
                {
                    model.qualification = qualification.clone();
                    frames.push(
                        Draft::new(
                            Kind::EntryChecked,
                            &json!({"seat": model.seat_id, "digest": model.digest, "qualification": qualification, "at": "lock"}),
                        )
                        .stage(0),
                    );
                }
            }
        }
        let blockers = self.blockers(registry);
        if !blockers.is_empty() {
            return Err(ApiErr::conflict(format!(
                "The match cannot be locked: {}",
                blockers.join("; ")
            )));
        }
        let stage = self.stage;
        match &rules {
            Rules::FinePrint(fp) => {
                let players: Vec<String> = self.players().map(|seat| seat.id.clone()).collect();
                for seat_id in players {
                    let own = self
                        .entries
                        .iter()
                        .any(|entry| entry.seat_id() == seat_id && entry.stage() == stage);
                    if !own && let Some(earlier) = self.prompt_for(&seat_id, stage).cloned() {
                        self.entries.push(Entry::Prompt(PromptEntry {
                            stage,
                            carried: true,
                            ..earlier
                        }));
                    }
                    let body = match self.prompt_for(&seat_id, stage) {
                        Some(prompt) => json!({
                            "seat": seat_id, "role": "prompt", "digest": prompt.digest,
                            "carried": prompt.carried, "duplicate_of": prompt.duplicate_of,
                        }),
                        None => json!({"seat": seat_id, "role": "prompt", "sits_out": true}),
                    };
                    frames.push(Draft::new(Kind::EntryLocked, &body).stage(stage));
                }
                let seed = self.stage_seed(&fp.seed, &format!("heat {stage}"));
                self.seeds.insert(stage, seed);
            }
            Rules::StopHunt(sh) => {
                if self.bracket.is_none() {
                    let entrants = self.sh_entrants();
                    self.dropped = self
                        .seats
                        .iter()
                        .filter(|seat| {
                            seat.kind == SeatKind::Player && !entrants.contains(&seat.id)
                        })
                        .map(|seat| seat.id.clone())
                        .collect();
                    let draw_seed = self.stage_seed(&sh.seed, "bracket");
                    let bracket = stop_hunt::draw(&entrants, draw_seed);
                    frames.push(
                        Draft::new(
                            Kind::BracketDrawn,
                            &json!({"bracket": bracket, "dropped": self.dropped, "seed": draw_seed.to_string()}),
                        )
                        .stage(0),
                    );
                    for seat_id in &entrants {
                        let digest = self.entries.iter().find_map(|entry| match entry {
                            Entry::Model(model) if &model.seat_id == seat_id => {
                                Some(json!({"model": model.digest}))
                            }
                            Entry::House(house) if &house.seat_id == seat_id => {
                                Some(json!({"house": house.house_id}))
                            }
                            _ => None,
                        });
                        frames.push(
                            Draft::new(
                                Kind::EntryLocked,
                                &json!({"seat": seat_id, "role": "trader", "entry": digest}),
                            )
                            .stage(0),
                        );
                    }
                    self.bracket = Some(bracket);
                }
                let seed = self.stage_seed(&sh.seed, &format!("round {stage}"));
                self.seeds.insert(stage, seed);
            }
        }
        for entry in &mut self.entries {
            if entry.stage() == stage || self.game == GameId::StopHunt {
                entry.set_locked(true);
            }
        }
        let seed = self.seeds[&stage];
        frames.push(
            Draft::new(
                Kind::SeedCommitted,
                &json!({"stage": stage, "seed": seed.to_string()}),
            )
            .visibility(Visibility::Referee)
            .stage(stage),
        );
        frames.push(self.set_phase(Phase::Locked, "lock"));
        self.touch();
        Ok(frames)
    }

    pub fn unlock(&mut self) -> ApiResult<Vec<Draft>> {
        if self.phase != Phase::Locked {
            return Err(ApiErr::conflict("unlock is allowed only when locked"));
        }
        let stage = self.stage;
        let first = stage == 0 && self.results.is_empty();
        self.entries.retain(|entry| {
            !matches!(entry, Entry::Prompt(prompt) if prompt.stage == stage && prompt.carried)
        });
        for entry in &mut self.entries {
            if entry.stage() == stage && (self.game == GameId::FinePrint || first) {
                entry.set_locked(false);
            }
        }
        self.seeds.remove(&stage);
        if self.game == GameId::StopHunt && first {
            self.bracket = None;
            self.dropped.clear();
        }
        let to = if first {
            Phase::Registration
        } else {
            Phase::Intermission
        };
        let frame = self.set_phase(to, "unlock");
        self.touch();
        Ok(vec![
            Draft::new(Kind::Ruling, &json!({"ruling": "unlock", "stage": stage, "text": "The organizer unlocked the entries; the sealed seed is discarded"}))
                .stage(stage),
            frame,
        ])
    }

    pub fn open_registration(&mut self) -> ApiResult<Vec<Draft>> {
        if self.phase != Phase::Draft {
            return Err(ApiErr::conflict(
                "open_registration is allowed only in draft",
            ));
        }
        let frame = self.set_phase(Phase::Registration, "open_registration");
        self.touch();
        Ok(vec![frame])
    }

    /// Moves to `running`. The caller starts the stage.
    pub fn begin_stage(&mut self, registry: &Registry) -> ApiResult<Vec<Draft>> {
        if self.phase != Phase::Locked {
            return Err(ApiErr::conflict("start is allowed only when locked"));
        }
        let blockers = self.blockers(registry);
        if !blockers.is_empty() {
            return Err(ApiErr::conflict(format!(
                "The stage cannot start: {}",
                blockers.join("; ")
            )));
        }
        self.generation += 1;
        let frame = self.set_phase(Phase::Running, "start");
        self.touch();
        Ok(vec![frame])
    }

    pub fn pause(&mut self, registry: &Registry) -> ApiResult<Vec<Draft>> {
        if self.phase != Phase::Running {
            return Err(ApiErr::conflict("pause is allowed only while running"));
        }
        if !self.can_pause(registry) {
            return Err(ApiErr::conflict(
                "Only the practice market can hold its clock; pausing an MTX stage is not built",
            ));
        }
        let frame = self.set_phase(Phase::Paused, "pause");
        self.touch();
        Ok(vec![frame])
    }

    pub fn resume(&mut self) -> ApiResult<Vec<Draft>> {
        if self.phase != Phase::Paused {
            return Err(ApiErr::conflict("resume is allowed only while paused"));
        }
        let frame = self.set_phase(Phase::Running, "resume");
        self.touch();
        Ok(vec![frame])
    }

    /// Voids the stage in progress and returns to `locked`. `cause` is the ruling's text.
    pub fn void_stage(&mut self, action: &str, cause: &str) -> ApiResult<Vec<Draft>> {
        if !matches!(self.phase, Phase::Running | Phase::Paused) {
            return Err(ApiErr::conflict(
                "cancel_stage is allowed only while a stage is live",
            ));
        }
        self.generation += 1;
        let ruling = Draft::new(
            Kind::Ruling,
            &json!({"ruling": "stage_void", "stage": self.stage, "cause": action, "text": cause}),
        )
        .stage(self.stage);
        let frame = self.set_phase(Phase::Locked, action);
        self.touch();
        Ok(vec![ruling, frame])
    }

    pub fn cancel(&mut self) -> ApiResult<Vec<Draft>> {
        if matches!(self.phase, Phase::Finished | Phase::Cancelled) {
            return Err(ApiErr::conflict(
                "A finished or cancelled match cannot be cancelled",
            ));
        }
        self.generation += 1;
        let frame = self.set_phase(Phase::Cancelled, "cancel");
        self.touch();
        Ok(vec![frame])
    }

    pub fn can_pause(&self, registry: &Registry) -> bool {
        self.rules(registry)
            .map(|rules| rules.market() == MarketKind::Practice)
            .unwrap_or(false)
    }

    pub fn is_live(&self) -> bool {
        matches!(self.phase, Phase::Running | Phase::Paused)
    }

    /// Applies a finished stage's result and moves to `intermission` or `finished`.
    pub fn close_stage(&mut self, result: StageResult, bracket: Option<Bracket>) -> Vec<Draft> {
        let stage = self.stage;
        let seed = self.seeds.get(&stage).copied();
        let mut frames = vec![
            Draft::new(
                Kind::SeedRevealed,
                &json!({"stage": stage, "seed": seed.map(|s| s.to_string())}),
            )
            .stage(stage),
        ];
        if let Some(bracket) = bracket {
            self.bracket = Some(bracket);
        }
        self.results.push(result);
        let finished = match self.game {
            GameId::FinePrint => {
                let heats = self
                    .settings
                    .get("heats")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                stage + 1 >= heats
            }
            GameId::StopHunt => self.bracket.as_ref().is_none_or(|bracket| {
                bracket.champion.is_some() || stage + 1 >= bracket.rounds.len() as u32
            }),
        };
        if finished {
            frames.push(self.set_phase(Phase::Finished, "stage ended"));
        } else {
            self.stage += 1;
            frames.push(self.set_phase(Phase::Intermission, "stage ended"));
        }
        self.touch();
        frames
    }

    pub fn allowed_actions(&self, registry: &Registry) -> Vec<AdminAction> {
        use AdminAction::*;
        match self.phase {
            Phase::Draft => vec![OpenRegistration, Cancel],
            Phase::Registration | Phase::Intermission => vec![Lock, Cancel],
            Phase::Locked => vec![Unlock, Start, Cancel],
            Phase::Running if self.can_pause(registry) => vec![Pause, CancelStage, Cancel],
            Phase::Running => vec![CancelStage, Cancel],
            Phase::Paused => vec![Resume, CancelStage, Cancel],
            Phase::Finished | Phase::Cancelled => Vec::new(),
        }
    }

    pub fn stage_count(&self, registry: &Registry) -> u32 {
        match self.game {
            GameId::FinePrint => match self.rules(registry) {
                Ok(Rules::FinePrint(fp)) => fp.heats,
                _ => self
                    .settings
                    .get("heats")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32,
            },
            GameId::StopHunt => match &self.bracket {
                Some(bracket) => bracket.rounds.len() as u32,
                None => {
                    let entrants = self
                        .seats
                        .iter()
                        .filter(|seat| seat.kind != SeatKind::Baseline)
                        .count();
                    stop_hunt::rounds_for(entrants)
                }
            },
        }
    }

    fn stage_label(&self) -> &'static str {
        match self.game {
            GameId::FinePrint => fine_print::STAGE_LABEL,
            GameId::StopHunt => stop_hunt::STAGE_LABEL,
        }
    }

    pub fn standings(&self) -> Vec<Standing> {
        match self.game {
            GameId::FinePrint => {
                let players: Vec<String> = self.players().map(|seat| seat.id.clone()).collect();
                let others: Vec<String> = self
                    .seats
                    .iter()
                    .filter(|seat| seat.kind == SeatKind::Baseline)
                    .map(|seat| seat.id.clone())
                    .collect();
                fine_print::standings(&players, &others, &self.results)
            }
            GameId::StopHunt => {
                let in_bracket: Vec<String> = self
                    .seats
                    .iter()
                    .filter(|seat| {
                        seat.kind != SeatKind::Baseline && !self.dropped.contains(&seat.id)
                    })
                    .map(|seat| seat.id.clone())
                    .collect();
                stop_hunt::standings(self.bracket.as_ref(), &in_bracket, &self.dropped)
            }
        }
    }

    fn has_entry(&self, seat: &SeatState) -> bool {
        match (self.game, seat.kind) {
            (_, SeatKind::Baseline) | (_, SeatKind::House) => true,
            (GameId::FinePrint, _) => self.prompt_for(&seat.id, self.stage).is_some(),
            (GameId::StopHunt, _) => self.sh_playable(&seat.id),
        }
    }

    pub fn view(&self, registry: &Registry, record_head: Option<RecordHead>) -> MatchView {
        let standings = self.standings();
        MatchView {
            id: self.id.clone(),
            name: self.name.clone(),
            game: self.game,
            phase: self.phase,
            settings: self.settings.clone(),
            stage: self.stage,
            stage_count: self.stage_count(registry),
            stage_label: self.stage_label().into(),
            join_open: self.phase == Phase::Registration && self.has_free_seat(registry),
            seats: self
                .seats
                .iter()
                .map(|seat| Seat {
                    id: seat.id.clone(),
                    name: seat.name.clone(),
                    kind: seat.kind,
                    has_entry: self.has_entry(seat),
                    eliminated: standings
                        .iter()
                        .any(|standing| standing.seat_id == seat.id && standing.eliminated),
                    joined_at: seat.joined_at.clone(),
                })
                .collect(),
            entries: {
                let mut entries: Vec<Entry> = self
                    .entries
                    .iter()
                    .filter(|entry| entry.stage() <= self.stage)
                    .cloned()
                    .collect();
                entries
                    .sort_by(|a, b| a.stage().cmp(&b.stage()).then(a.seat_id().cmp(b.seat_id())));
                entries
            },
            results: self.results.clone(),
            standings,
            bracket: self.bracket.clone(),
            record_head,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
        }
    }

    pub fn admin_view(
        &self,
        registry: &Registry,
        record_head: Option<RecordHead>,
    ) -> MatchAdminView {
        MatchAdminView {
            view: self.view(registry, record_head),
            join_code: Some(self.join_code.clone()),
            seat_tokens: self
                .seats
                .iter()
                .filter_map(|seat| Some((seat.id.clone(), seat.token.clone()?)))
                .collect(),
            allowed_actions: self.allowed_actions(registry),
            blockers: self.blockers(registry),
        }
    }

    pub fn any_view(
        &self,
        registry: &Registry,
        head: Option<RecordHead>,
        admin: bool,
    ) -> AnyMatchView {
        if admin {
            AnyMatchView::Admin(Box::new(self.admin_view(registry, head)))
        } else {
            AnyMatchView::Public(Box::new(self.view(registry, head)))
        }
    }

    pub fn summary(&self, registry: &Registry) -> MatchSummary {
        MatchSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            game: self.game,
            phase: self.phase,
            stage: self.stage,
            stage_count: self.stage_count(registry),
            seats: self.seats.len() as u32,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
        }
    }
}

/// What `match_configured` records: the revisions, the rules and the model, never a secret.
fn configuration(registry: &Registry, state: &MatchState, rules: &Rules) -> serde_json::Value {
    let model = match rules {
        Rules::FinePrint(fp) => registry
            .model(fp.model)
            .map(|model| model.describe())
            .unwrap_or_else(|reason| json!({"unavailable": reason})),
        Rules::StopHunt(_) => serde_json::Value::Null,
    };
    json!({
        "match": state.id,
        "name": state.name,
        "game": state.game,
        "settings": state.settings,
        "botshot_revision": std::env::var("BOTSHOT_REVISION").ok(),
        "botshot_version": env!("CARGO_PKG_VERSION"),
        "mtx_revision": crate::MTX_REV,
        "model": model,
        "fixed_instructions_digest": sha256_hex(botshot_models::answer::FIXED_INSTRUCTIONS.as_bytes()),
        "answer_schema_digest": sha256_hex(botshot_models::answer::answer_schema().to_string().as_bytes()),
        "trader_layout_version": botshot_proto::policy::TRADER_LAYOUT_VERSION,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use botshot_engine::testing::TestMarket;
    use botshot_proto::arena::ArenaFactory;

    use super::*;

    fn registry() -> Registry {
        Registry::new(
            vec![Arc::new(TestMarket::new(MarketKind::Practice)) as Arc<dyn ArenaFactory>],
            Err("no model configured".into()),
            None,
        )
    }

    fn fp(registry: &Registry) -> MatchState {
        let settings: Settings = serde_json::from_value(json!({
            "model": "test", "scenarios": ["calm", "drift", "calm"], "prompt_cap_bytes": 20,
        }))
        .unwrap();
        MatchState::new(
            registry,
            "m1".into(),
            "Test",
            GameId::FinePrint,
            &settings,
            "CODE".into(),
        )
        .unwrap()
        .0
    }

    #[test]
    fn a_new_fine_print_match_has_baselines_and_starts_in_draft() {
        let registry = registry();
        let state = fp(&registry);
        assert_eq!(state.phase, Phase::Draft);
        assert_eq!(
            state
                .seats
                .iter()
                .filter(|s| s.kind == SeatKind::Baseline)
                .count(),
            3
        );
        assert_eq!(
            state.allowed_actions(&registry),
            vec![AdminAction::OpenRegistration, AdminAction::Cancel]
        );
    }

    #[test]
    fn prompts_are_capped_in_bytes_and_copies_are_marked() {
        let registry = registry();
        let mut state = fp(&registry);
        state.open_registration().unwrap();
        let (a, _, _) = state.join(&registry, "Kestrel").unwrap();
        let (b, _, _) = state.join(&registry, "Osprey").unwrap();
        assert_eq!(
            state.join(&registry, "kestrel").unwrap_err().code,
            botshot_engine::api::ErrorCode::BadRequest,
            "names are unique without case"
        );
        let too_long = "😀".repeat(6); // 24 bytes, 6 characters
        assert_eq!(
            state
                .submit_prompt(&registry, &a, &too_long, false)
                .unwrap_err()
                .code,
            botshot_engine::api::ErrorCode::TooLarge
        );
        assert!(state.submit_prompt(&registry, &a, "  ", false).is_err());
        state
            .submit_prompt(&registry, &a, "Buy dips.", false)
            .unwrap();
        state
            .submit_prompt(&registry, &b, "Buy dips.", false)
            .unwrap();
        // A seat's own earlier prompt does not count as a copy.
        state
            .submit_prompt(&registry, &a, "Buy dips.", false)
            .unwrap();
        let prompt = |seat: &str| match state.entries.iter().find(|e| e.seat_id() == seat) {
            Some(Entry::Prompt(p)) => p.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(prompt(&b).duplicate_of.as_deref(), Some(a.as_str()));
        assert_eq!(prompt(&a).duplicate_of, None);
        assert_eq!(
            state.entries.len(),
            2,
            "an overwrite replaces the stage's entry"
        );
    }

    #[test]
    fn lock_needs_two_seats_with_prompts_and_carries_prompts_forward() {
        let registry = registry();
        let mut state = fp(&registry);
        state.open_registration().unwrap();
        let (a, _, _) = state.join(&registry, "A").unwrap();
        let (b, _, _) = state.join(&registry, "B").unwrap();
        state.submit_prompt(&registry, &a, "one", false).unwrap();
        let error = state.lock(&registry, &HashMap::new()).unwrap_err();
        assert_eq!(error.code, botshot_engine::api::ErrorCode::Conflict);
        assert!(
            error.message.contains("Fewer than two seats"),
            "{}",
            error.message
        );
        state.submit_prompt(&registry, &b, "two", false).unwrap();
        state.lock(&registry, &HashMap::new()).unwrap();
        assert_eq!(state.phase, Phase::Locked);
        assert!(state.seeds.contains_key(&0));
        assert!(state.entries.iter().all(|e| match e {
            Entry::Prompt(p) => p.locked,
            _ => false,
        }));

        // After heat 1, seat b writes nothing new: at the next lock its prompt carries over.
        state.unlock().unwrap();
        assert_eq!(state.phase, Phase::Registration);
        state.lock(&registry, &HashMap::new()).unwrap();
        state.begin_stage(&registry).unwrap();
        state.close_stage(
            StageResult {
                stage: 0,
                label: "Heat 1".into(),
                scenario: "calm".into(),
                seed: "1".into(),
                rows: vec![],
                pairings: vec![],
                record_head: RecordHead {
                    seq: 0,
                    hash: String::new(),
                },
                ended_at: now_iso(),
            },
            None,
        );
        assert_eq!(state.phase, Phase::Intermission);
        assert_eq!(state.stage, 1);
        state
            .submit_prompt(&registry, &a, "one, rewritten", false)
            .unwrap();
        state.lock(&registry, &HashMap::new()).unwrap();
        let carried: Vec<&PromptEntry> = state
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::Prompt(p) if p.stage == 1 => Some(p),
                _ => None,
            })
            .collect();
        assert_eq!(carried.len(), 2);
        assert!(
            carried
                .iter()
                .any(|p| p.seat_id == b && p.carried && p.text == "two")
        );
        assert!(carried.iter().any(|p| p.seat_id == a && !p.carried));
        // Unlocking after the first stage goes back to intermission and drops the carry.
        state.unlock().unwrap();
        assert_eq!(state.phase, Phase::Intermission);
        assert!(
            !state
                .entries
                .iter()
                .any(|e| matches!(e, Entry::Prompt(p) if p.carried))
        );
    }

    #[test]
    fn phases_refuse_actions_they_do_not_allow() {
        let registry = registry();
        let mut state = fp(&registry);
        assert!(state.lock(&registry, &HashMap::new()).is_err());
        assert!(state.begin_stage(&registry).is_err());
        assert!(state.resume().is_err());
        assert!(state.void_stage("cancel_stage", "x").is_err());
        state.cancel().unwrap();
        assert_eq!(state.phase, Phase::Cancelled);
        assert!(state.cancel().is_err());
        assert!(state.allowed_actions(&registry).is_empty());
    }

    #[test]
    fn settings_that_cannot_work_are_refused_with_the_reason() {
        let registry = registry();
        let settings: Settings = serde_json::from_value(json!({
            "model_deadline_ms": 7000, "think_steps": 4, "step_ms": 1500,
        }))
        .unwrap();
        let error = MatchState::new(
            &registry,
            "x".into(),
            "X",
            GameId::FinePrint,
            &settings,
            "C".into(),
        )
        .unwrap_err();
        assert!(
            error.message.contains("longer than the think time"),
            "{}",
            error.message
        );
    }

    #[test]
    fn stop_hunt_seats_take_house_traders_and_the_first_lock_draws_the_bracket() {
        let registry = registry();
        let settings: Settings = serde_json::from_value(json!({"scenario": "crash"})).unwrap();
        let (mut state, _) = MatchState::new(
            &registry,
            "m".into(),
            "SH",
            GameId::StopHunt,
            &settings,
            "C".into(),
        )
        .unwrap();
        assert!(state.seats.is_empty(), "no baselines in Stop Hunt");
        state.add_seat(&registry, "Holder", Some("hold")).unwrap();
        state.add_seat(&registry, "Sitter", Some("flat")).unwrap();
        assert!(state.add_seat(&registry, "X", Some("oracle")).is_err());
        state.open_registration().unwrap();
        let (player, _, _) = state.join(&registry, "Team").unwrap();
        assert_eq!(
            state
                .submit_house(&registry, &player, "trend", false)
                .unwrap_err()
                .code,
            botshot_engine::api::ErrorCode::Forbidden,
            "players may not pick a built-in trader unless the match allows it"
        );
        state.lock(&registry, &HashMap::new()).unwrap();
        let bracket = state.bracket.as_ref().unwrap();
        assert_eq!(bracket.rounds.len(), 1, "two playable seats: a final");
        assert_eq!(state.dropped, vec![player.clone()]);
        let standings = state.standings();
        assert!(
            standings
                .iter()
                .any(|s| s.seat_id == player && s.eliminated && !s.ranked)
        );
        state.unlock().unwrap();
        assert!(state.bracket.is_none() && state.dropped.is_empty());
    }
}
