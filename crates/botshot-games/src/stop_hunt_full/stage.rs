//! One round of Stop Hunt: the bracket (drawn in round 1, carried after), the models loaded,
//! the picks, the bout with every match stepping together, the bell and the results.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use botshot_exchange::Liquidation;
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::{DocEventDraft, Flow, PolicyError, StageCtx, StageEnd, Visibility};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::bracket::{Bracket, DecidedBy, round_label};
use super::crowd::Crowd;
use super::entry::{self, ModelFile, ROLES, Role};
use super::market::{
    self, HUNTER_OBS, Market, PathEvent, Spent, StepOutcome, TRADER_OBS, UNITS, round2,
};
use super::settings::{Rules, Seeding};
use super::worker::{self, Answer, LATE_LIMIT, Worker};

/// Exchange steps between two `hunt.checks` frames.
const CHECKS_EVERY: u64 = 50;
/// Steps a `push` is measured over, and the least gap between two.
const PUSH_WINDOW: usize = 10;
const PUSH_GAP: u64 = 20;
const PUSH_SHARE: f64 = 0.2;
const DANGER_AT: f64 = 0.25;
const DANGER_REARM: f64 = 0.4;
const DEFENCE_HEALTH: f64 = 0.5;
const DEFENCE_CUT: f64 = 0.3;
const DEFENCE_STEPS: u64 = 10;
/// The featured match changes at most this often, and a knockout holds it this long.
const FEATURE_GAP_MS: u64 = 10_000;
const KO_HOLD_MS: u64 = 4_000;
const FEATURE_DANGER: f64 = 0.35;
const FEATURE_LEAD: f64 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Picks,
    Bout,
    Result,
    Over,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Picks => "picks",
            Self::Bout => "bout",
            Self::Result => "result",
            Self::Over => "over",
        }
    }
}

/// Calls that gave no action, by why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Faults {
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
}

impl Faults {
    pub fn json(&self) -> Value {
        json!({"late": self.late, "invalid": self.invalid, "failed": self.failed})
    }

    fn add(&mut self, error: &PolicyError) {
        match error {
            PolicyError::Late { .. } => self.late += 1,
            PolicyError::Invalid(_) => self.invalid += 1,
            PolicyError::Failed(_) => self.failed += 1,
        }
    }
}

/// The last call of one model, for its seat's own view.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LastCall {
    pub observation: Vec<f32>,
    pub action: (f64, f64),
    pub status: &'static str,
    pub micros: u64,
}

/// One of a seat's two models.
pub(super) struct Model {
    pub file: Option<ModelFile>,
    /// The loaded model on its own thread; `None` when it failed to load or was benched.
    pub policy: Option<Worker>,
    /// What loading said.
    pub load: String,
    pub calls: u32,
    pub faults: Faults,
    pub hasher: Sha256,
    /// Calls timed, the slowest and the total, in microseconds.
    pub timing: (u64, u64, u64),
    pub last: Option<LastCall>,
    pub announced: bool,
    pub late_in_row: u32,
    /// The step it was benched at, for stalling or being late too often.
    pub benched: Option<u64>,
}

impl Model {
    fn new(file: Option<ModelFile>) -> Self {
        Self {
            file,
            policy: None,
            load: String::new(),
            calls: 0,
            faults: Faults::default(),
            hasher: Sha256::new(),
            timing: (0, 0, 0),
            last: None,
            announced: false,
            late_in_row: 0,
            benched: None,
        }
    }

    pub fn digest12(&self) -> String {
        self.file
            .as_ref()
            .map(|f| f.digest[..12].to_string())
            .unwrap_or_default()
    }
}

pub(super) struct SeatPlay {
    pub id: String,
    pub name: String,
    pub seed: usize,
    pub entry_digest: String,
    pub house_id: Option<&'static str>,
    pub summary: String,
    pub trader: Model,
    pub hunter: Model,
    pub disqualified: Option<String>,
}

impl SeatPlay {
    pub fn model(&self, role: Role) -> &Model {
        match role {
            Role::Trader => &self.trader,
            Role::Hunter => &self.hunter,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Waiting,
    Live,
    Over,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Live => "live",
            Self::Over => "over",
        }
    }
}

/// What a market's events watch for.
#[derive(Debug, Clone, Default)]
pub(super) struct Watch {
    /// The Hunter's fill notional per recent step, in credits, and its side.
    pub fills: VecDeque<(f64, i64)>,
    pub last_push: Option<u64>,
    pub danger_armed: bool,
    pub defence: Option<(u64, i64)>,
    pub spent_seen: bool,
}

pub(super) struct MatchPlay {
    /// 1-based, within the round.
    pub number: usize,
    pub a: Option<usize>,
    pub b: Option<usize>,
    pub status: Status,
    pub winner: Option<usize>,
    pub by: Option<DecidedBy>,
    pub ended_step: Option<u64>,
    /// Market `a` holds Trader a and Hunter b; market `b` Trader b and Hunter a.
    pub markets: Vec<Market>,
    pub tiebreak: Option<(i128, i128)>,
    pub knockouts: Vec<(usize, Liquidation, u64)>,
    pub picks_open: bool,
    pub watch: [Watch; 2],
}

impl MatchPlay {
    pub fn corner(&self, market: usize) -> Option<usize> {
        if market == 0 { self.a } else { self.b }
    }

    /// The seat whose Hunter is in `market`.
    pub fn hunter_of(&self, market: usize) -> Option<usize> {
        if market == 0 { self.b } else { self.a }
    }

    /// The lower health of the two Traders.
    pub fn danger(&self) -> f64 {
        if self.markets.is_empty() {
            return 1.0;
        }
        self.markets
            .iter()
            .map(|m| {
                if m.trader.knocked_out.is_some() {
                    0.0
                } else {
                    m.health()
                }
            })
            .fold(1.0, f64::min)
    }

    pub fn loser(&self) -> Option<usize> {
        let w = self.winner?;
        [self.a, self.b].into_iter().flatten().find(|&s| s != w)
    }
}

pub(super) struct Stage {
    pub rules: Rules,
    /// From 1.
    pub round: usize,
    pub rounds: usize,
    pub bracket: Bracket,
    pub crowd: Crowd,
    pub seats: Vec<SeatPlay>,
    pub matches: Vec<MatchPlay>,
    pub side: i64,
    pub path_seed: u64,
    pub path: Vec<PathEvent>,
    pub commitment: Commitment,
    pub opening: Option<Opening>,
    pub phase: Phase,
    pub phase_ends: Option<u64>,
    pub bout_start_ms: u64,
    pub step: u64,
    pub now_ms: u64,
    pub featured: usize,
    pub featured_by_organizer: bool,
    pub featured_at_ms: u64,
    pub hold_until_ms: u64,
    pub path_last: Option<Value>,
    pub ledger_ok: bool,
    pub names: BTreeMap<String, String>,
    pub drawn_now: bool,
    pub stage_ends_ms: u64,
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    stage.start(ctx);
    let picks_end = stage.rules.picks_ms;
    stage.set_phase(ctx, Phase::Picks, Some(picks_end));
    if stage.wait(ctx, picks_end) == Flow::Stop {
        return stage.cancel(ctx);
    }
    stage.begin_bout(ctx);
    let mut t = stage.now_ms;
    for _ in 0..stage.rules.bout_steps() {
        if stage.all_over() {
            break;
        }
        t += stage.rules.step_ms;
        if stage.wait(ctx, t) == Flow::Stop {
            return stage.cancel(ctx);
        }
        if stage.all_over() {
            break;
        }
        stage.bout_step(ctx);
    }
    stage.bell(ctx);
    let end = stage.now_ms + stage.rules.result_ms;
    stage.set_phase(ctx, Phase::Result, Some(end));
    if stage.wait(ctx, end) == Flow::Stop {
        return stage.cancel(ctx);
    }
    stage.finish(ctx)
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let round = ctx.stage() as usize + 1;
        let carry = ctx.match_carry().clone();
        let crowd = Crowd::from_carry(&carry["crowd"], rules.crowd_start, rules.bracket_fee);
        let carried: Option<Bracket> = serde_json::from_value(carry["bracket"].clone()).ok();
        let (bracket, drawn_now) = match carried {
            Some(bracket) => (bracket, false),
            None => {
                let mut entrants: Vec<String> = ctx
                    .seats()
                    .iter()
                    .filter(|s| !s.eliminated && s.entry.is_some())
                    .map(|s| s.id.clone())
                    .collect();
                if rules.seeding == Seeding::Draw {
                    let mut rng = ctx.rng("bracket");
                    // Fisher-Yates, on the stage's own stream so a re-run draws the same.
                    for i in (1..entrants.len()).rev() {
                        let j = rng.below(i as u64 + 1) as usize;
                        entrants.swap(i, j);
                    }
                }
                (Bracket::draw(&entrants, rules.seeding), true)
            }
        };
        let rounds = bracket.round_count();
        let path_seed = ctx.rng("path").next_u64();
        let side = if ctx.rng("side").chance(0.5) { 1 } else { -1 };
        let path = market::draw_path(path_seed, rules.bout_steps(), rules.world.path_strength);
        let schedule: Vec<Value> = path.iter().map(PathEvent::to_json).collect();
        let committed = json!({"path_seed": path_seed.to_string(),
                               "start_side": side_name(side), "schedule": schedule});
        let (commitment, opening) =
            Commitment::commit(&committed, ctx.rng("commit").next_u64(), "hunt.path");

        // The seats of this round's matches, in bracket order.
        let slots = bracket.rounds.get(round - 1).cloned().unwrap_or_default();
        let mut seats: Vec<SeatPlay> = Vec::new();
        let index_of = |id: &Option<String>, seats: &mut Vec<SeatPlay>| -> Option<usize> {
            let id = id.as_ref()?;
            if let Some(i) = seats.iter().position(|s| &s.id == id) {
                return Some(i);
            }
            let brief = ctx.seat(id)?;
            let team = brief.entry.as_ref().and_then(entry::resolve);
            seats.push(SeatPlay {
                id: id.clone(),
                name: brief.name.clone(),
                seed: bracket.seed_of(id).unwrap_or(0),
                entry_digest: brief.entry.as_ref().map(|e| e.digest()).unwrap_or_default(),
                house_id: team.as_ref().and_then(|t| t.house.map(|h| h.id)),
                summary: brief.entry.as_ref().map(entry::summary).unwrap_or_default(),
                trader: Model::new(team.as_ref().and_then(|t| t.trader.clone())),
                hunter: Model::new(team.as_ref().and_then(|t| t.hunter.clone())),
                disqualified: None,
            });
            Some(seats.len() - 1)
        };
        let mut matches = Vec::new();
        for (k, slot) in slots.iter().enumerate() {
            let a = index_of(&slot.a, &mut seats);
            let b = index_of(&slot.b, &mut seats);
            matches.push(MatchPlay {
                number: k + 1,
                a,
                b,
                status: Status::Waiting,
                winner: None,
                by: None,
                ended_step: None,
                markets: Vec::new(),
                tiebreak: None,
                knockouts: Vec::new(),
                picks_open: true,
                watch: [Watch::default(), Watch::default()],
            });
        }
        let mut names = BTreeMap::new();
        for seat in ctx.seats() {
            names.insert(seat.id.clone(), seat.name.clone());
        }
        Self {
            rounds,
            round,
            bracket,
            crowd,
            seats,
            matches,
            side,
            path_seed,
            path,
            commitment,
            opening: Some(opening),
            phase: Phase::Picks,
            phase_ends: None,
            bout_start_ms: 0,
            step: 0,
            now_ms: 0,
            featured: 0,
            featured_by_organizer: false,
            featured_at_ms: 0,
            hold_until_ms: 0,
            path_last: None,
            ledger_ok: true,
            names,
            drawn_now,
            stage_ends_ms: 0,
            rules,
        }
    }

    pub fn round_label(&self) -> String {
        round_label(self.round, self.rounds)
    }

    pub fn all_over(&self) -> bool {
        self.matches.iter().all(|m| m.status == Status::Over)
    }

    pub fn seat_index(&self, id: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.id == id)
    }

    /// The match a seat plays this round.
    pub fn match_of(&self, seat: usize) -> Option<usize> {
        self.matches
            .iter()
            .position(|m| m.a == Some(seat) || m.b == Some(seat))
    }

    // ---- Waiting -------------------------------------------------------------------------------

    /// Waits until the show clock reaches `until`, answering actions as they come.
    pub(super) fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Flow {
        loop {
            self.now_ms = ctx.clock_ms();
            self.fund_crowd(ctx);
            if self.now_ms >= until {
                return Flow::Go;
            }
            if ctx.wait_until(until) == Flow::Stop {
                return Flow::Stop;
            }
            self.now_ms = ctx.clock_ms();
            let actions = ctx.actions();
            if !actions.is_empty() {
                for action in actions {
                    self.act(ctx, action);
                }
                self.refresh(ctx);
                ctx.publish();
            }
        }
    }

    fn fund_crowd(&mut self, ctx: &mut StageCtx) {
        for spectator in ctx.spectators() {
            self.names
                .entry(spectator.id.clone())
                .or_insert(spectator.name.clone());
            if self.crowd.fund(&spectator.id) {
                self.refresh_spectator(ctx, &spectator.id);
            }
        }
    }

    pub(super) fn set_phase(&mut self, ctx: &mut StageCtx, phase: Phase, ends: Option<u64>) {
        self.now_ms = ctx.clock_ms();
        self.phase = phase;
        self.phase_ends = ends;
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- The start -----------------------------------------------------------------------------

    fn start(&mut self, ctx: &mut StageCtx) {
        self.stage_ends_ms = self.rules.picks_ms
            + self.rules.bout_steps() * self.rules.step_ms
            + self.rules.result_ms;
        self.load_models(ctx);
        self.record_entries(ctx);
        if self.drawn_now {
            let byes = self.bracket.byes();
            ctx.record(
                "hunt.bracket",
                json!({"size": self.bracket.size, "seeding": self.bracket.seeding,
                       "seeds": self.bracket.seeds, "byes": byes}),
                Visibility::Public,
            );
            let teams = self.bracket.seeds.iter().flatten().count();
            let first = self.bracket.seeds[0]
                .as_ref()
                .and_then(|id| self.names.get(id).cloned())
                .unwrap_or_default();
            ctx.doc().event(
                DocEventDraft::new(
                    "bracket_drawn",
                    format!("{} teams drawn. {first} seeded first.", count_word(teams)),
                )
                .data(
                    json!({"size": self.bracket.size, "seeds": self.bracket.seeds,
                             "byes": byes}),
                ),
            );
        }
        ctx.record(
            "hunt.path_commit",
            json!({"round": self.round, "commitment": self.commitment.digest}),
            Visibility::Public,
        );
        // Byes and walkovers are decided before anything moves.
        for m in 0..self.matches.len() {
            let (a, b) = (self.matches[m].a, self.matches[m].b);
            match (a, b) {
                (Some(seat), None) | (None, Some(seat)) => {
                    self.end_match(ctx, m, seat, DecidedBy::Bye, None);
                }
                (Some(a), Some(b)) => {
                    let ok_a = self.seats[a].trader.policy.is_some();
                    let ok_b = self.seats[b].trader.policy.is_some();
                    match (ok_a, ok_b) {
                        (true, true) => self.open_markets(ctx, m),
                        (false, true) => self.walkover(ctx, m, b, a, false),
                        (true, false) => self.walkover(ctx, m, a, b, false),
                        (false, false) => self.walkover(ctx, m, a, b, true),
                    }
                }
                (None, None) => {}
            }
        }
        let live = self
            .matches
            .iter()
            .filter(|m| m.status != Status::Over)
            .count();
        let side = if self.side > 0 { "long" } else { "short" };
        let what = match live {
            0 => "no match to play".to_string(),
            1 => "one match".to_string(),
            n => format!("{} matches", count_word(n).to_lowercase()),
        };
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!("{}: {what}. Everyone starts {side}.", self.round_label()),
            )
            .data(json!({"round": self.round, "matches": live, "start_side": side})),
        );
        self.featured = self
            .matches
            .iter()
            .position(|m| m.status != Status::Over)
            .unwrap_or(0);
        self.refresh(ctx);
        ctx.publish();
    }

    fn load_models(&mut self, ctx: &mut StageCtx) {
        let loader = ctx.loader();
        let deadline = Duration::from_millis(self.rules.deadline_ms);
        let playing: Vec<usize> = self
            .matches
            .iter()
            .filter(|m| m.a.is_some() && m.b.is_some())
            .flat_map(|m| [m.a, m.b])
            .flatten()
            .collect();
        for seat in playing {
            for role in ROLES {
                let s = &mut self.seats[seat];
                let model = match role {
                    Role::Trader => &mut s.trader,
                    Role::Hunter => &mut s.hunter,
                };
                let Some(file) = model.file.as_ref() else {
                    model.load = format!("{}: no file", role.missing());
                    continue;
                };
                let Some(loader) = loader.as_ref() else {
                    model.load = "no_runner: this server cannot run model files".into();
                    continue;
                };
                match loader
                    .load_layout(&file.bytes, &role.layout(), deadline)
                    .and_then(Worker::spawn)
                {
                    Ok(policy) => {
                        model.policy = Some(policy);
                        model.load = "loaded".into();
                    }
                    Err(error) => model.load = format!("not_a_model: {error}"),
                }
            }
            for role in ROLES {
                let s = &self.seats[seat];
                let model = s.model(role);
                if model.policy.is_some() {
                    continue;
                }
                let text = match role {
                    Role::Trader => format!("{}'s Trader failed to load.", s.name),
                    Role::Hunter => format!(
                        "{}'s Hunter failed to load: its opponent trades unhunted.",
                        s.name
                    ),
                };
                let data = json!({"seat_id": s.id, "role": role.slot(), "status": "load_failed",
                                  "detail": model.load});
                let id = s.id.clone();
                ctx.doc()
                    .event(DocEventDraft::new("model_fault", text).seat(&id).data(data));
            }
        }
    }

    fn record_entries(&mut self, ctx: &mut StageCtx) {
        let seats: Vec<Value> = self
            .seats
            .iter()
            .map(|s| {
                let files: Vec<Value> = ROLES
                    .iter()
                    .map(|&role| {
                        let model = s.model(role);
                        json!({"slot": role.slot(), "layout": role.layout().name,
                               "bytes": model.file.as_ref().map(ModelFile::size),
                               "digest": model.file.as_ref().map(|f| f.digest.clone()),
                               "qualify": model.load})
                    })
                    .collect();
                json!({"seat_id": s.id, "entry_digest": s.entry_digest, "house_id": s.house_id,
                       "files": files})
            })
            .collect();
        ctx.record(
            "hunt.entries",
            json!({"round": self.round, "seats": seats}),
            Visibility::Public,
        );
    }

    fn walkover(&mut self, ctx: &mut StageCtx, m: usize, winner: usize, loser: usize, both: bool) {
        let name = self.seats[loser].name.clone();
        let reason = if both {
            format!(
                "Neither Trader loaded: {} goes through as the better seed.",
                self.seats[winner].name
            )
        } else {
            format!("{name}'s Trader failed to load: walkover.")
        };
        if both {
            let id = ctx.doc().event(
                DocEventDraft::new("ruling", reason.clone())
                    .seat(&self.seats[winner].id.clone())
                    .data(json!({"seat_id": self.seats[winner].id, "text": reason})),
            );
            let _ = id;
        }
        let loser_id = self.seats[loser].id.clone();
        ctx.doc().event(
            DocEventDraft::new(
                "walkover",
                format!("{name}'s Trader failed to load: walkover."),
            )
            .seat(&loser_id)
            .data(json!({"match": self.matches[m].number, "seat_id": loser_id,
                             "reason": "trader_failed_to_load"})),
        );
        self.end_match(ctx, m, winner, DecidedBy::Walkover, None);
    }

    fn open_markets(&mut self, ctx: &mut StageCtx, m: usize) {
        let (a, b) = (
            self.matches[m].a.expect("a playing match"),
            self.matches[m].b.expect("a playing match"),
        );
        // Market a holds Trader a and Hunter b.
        let with_hunter = [
            self.seats[b].hunter.policy.is_some(),
            self.seats[a].hunter.policy.is_some(),
        ];
        let markets: Vec<Market> = (0..2)
            .map(|x| {
                Market::new(
                    self.path_seed,
                    &self.rules.world,
                    self.side,
                    &self.path,
                    with_hunter[x],
                )
            })
            .collect();
        let accounts: Vec<Value> = markets.iter().map(Market::accounts_json).collect();
        let e0 = markets[0].trader.e0;
        let start_position = markets[0].trader.start_position;
        ctx.record(
            "hunt.match_start",
            json!({"round": self.round, "match": self.matches[m].number,
                   "a": self.seats[a].id, "b": self.seats[b].id,
                   "path_seed": self.path_seed.to_string(), "start_side": side_name(self.side),
                   "start_position": start_position, "e0": units_text(e0),
                   "accounts": {"a": accounts[0], "b": accounts[1]},
                   "settings": settings_json(&self.rules)}),
            Visibility::Public,
        );
        let mt = &mut self.matches[m];
        mt.markets = markets;
        for w in &mut mt.watch {
            w.danger_armed = true;
        }
    }

    // ---- The bout ------------------------------------------------------------------------------

    fn begin_bout(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        self.bout_start_ms = self.now_ms;
        for m in &mut self.matches {
            if m.status == Status::Waiting {
                m.status = Status::Live;
            }
        }
        // The largest pick pool is featured first.
        if !self.featured_by_organizer {
            let round = self.round;
            let best = self
                .matches
                .iter()
                .enumerate()
                .filter(|(_, m)| m.status == Status::Live)
                .max_by_key(|(i, m)| (self.crowd.pool(round, m.number), std::cmp::Reverse(*i)))
                .map(|(i, _)| i);
            if let Some(best) = best {
                self.featured = best;
                self.featured_at_ms = self.now_ms;
            }
        }
        let ends = self.now_ms + self.rules.bout_steps() * self.rules.step_ms;
        self.close_picks(ctx);
        self.set_phase(ctx, Phase::Bout, Some(ends));
    }

    fn bout_step(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        self.step += 1;
        let step = self.step;
        let steps = self.rules.bout_steps();
        let time_left = (steps - (step - 1)) as f64 / steps as f64;
        for m in 0..self.matches.len() {
            if self.matches[m].status == Status::Live {
                self.match_step(ctx, m, step, time_left);
            }
        }
        for event in self.path.iter().filter(|e| e.step() == step) {
            let (data, text) = event.announce();
            self.path_last =
                Some(json!({"kind": event.kind(), "at_ms": self.now_ms, "text": text}));
            ctx.doc().event(DocEventDraft::new("path", text).data(data));
        }
        self.close_picks(ctx);
        self.auto_feature();
        self.check_ledgers(ctx, step);
        self.refresh(ctx);
        ctx.publish();
    }

    /// Calls one model. `Some(action)` on a valid answer; a fault is counted and announced
    /// once a match.
    fn call(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        role: Role,
        observation: &[f32],
    ) -> Option<(f64, f64)> {
        let s = &mut self.seats[seat];
        let model = match role {
            Role::Trader => &mut s.trader,
            Role::Hunter => &mut s.hunter,
        };
        let policy = model.policy.as_ref()?;
        let started = Instant::now();
        let answer = policy.call(observation, worker::stall_wait(self.rules.deadline_ms));
        let micros = started.elapsed().as_micros() as u64;
        let stalled = matches!(answer, Answer::Stalled);
        let result = match answer {
            Answer::Done(result) => result,
            Answer::Stalled => Err(PolicyError::Late {
                limit_ms: self.rules.deadline_ms,
            }),
        };
        if matches!(result, Err(PolicyError::Late { .. })) {
            model.late_in_row += 1;
        } else {
            model.late_in_row = 0;
        }
        model.calls += 1;
        model.timing.0 += 1;
        model.timing.1 = model.timing.1.max(micros);
        model.timing.2 += micros;
        let outcome = match result {
            Ok(action) if action.len() == 2 && action.iter().all(|v| v.is_finite()) => {
                for v in &action {
                    model.hasher.update(v.to_le_bytes());
                }
                Ok((f64::from(action[0]), f64::from(action[1])))
            }
            Ok(action) => Err(PolicyError::Invalid(format!(
                "{} numbers came back, not two finite ones",
                action.len()
            ))),
            Err(error) => Err(error),
        };
        let (status, action) = match &outcome {
            Ok(action) => ("ok", Some(*action)),
            Err(error) => {
                model.faults.add(error);
                (error.status(), None)
            }
        };
        let shown = action.unwrap_or(match model.last.as_ref() {
            Some(last) => last.action,
            None => (0.0, 0.0),
        });
        model.last = Some(LastCall {
            observation: observation.to_vec(),
            action: shown,
            status,
            micros,
        });
        if let Err(error) = outcome
            && !model.announced
        {
            model.announced = true;
            let text = match role {
                Role::Trader => format!(
                    "{}'s Trader gave no action ({}): its last one stands.",
                    s.name,
                    error.status()
                ),
                Role::Hunter => format!(
                    "{}'s Hunter gave no action ({}): it sends nothing this step.",
                    s.name,
                    error.status()
                ),
            };
            let data = json!({"seat_id": s.id, "role": role.slot(), "status": error.status(),
                              "detail": error.to_string()});
            let id = s.id.clone();
            ctx.doc()
                .event(DocEventDraft::new("model_fault", text).seat(&id).data(data));
        }
        if stalled || model.late_in_row >= LATE_LIMIT {
            // Dropping the worker leaves its thread to end with its call.
            model.policy = None;
            model.benched = Some(self.step);
            let why = if stalled {
                format!(
                    "no answer within {} ms",
                    worker::stall_wait(self.rules.deadline_ms).as_millis()
                )
            } else {
                format!("{LATE_LIMIT} late calls in a row")
            };
            let text = match role {
                Role::Trader => format!(
                    "{}'s Trader is benched ({why}): its last action stands for the rest of the round.",
                    s.name
                ),
                Role::Hunter => format!(
                    "{}'s Hunter is benched ({why}): it is out for the rest of the round.",
                    s.name
                ),
            };
            let data = json!({"seat_id": s.id, "role": role.slot(), "status": "late",
                              "detail": why, "benched": true, "step": self.step});
            let id = s.id.clone();
            ctx.doc()
                .event(DocEventDraft::new("model_fault", text).seat(&id).data(data));
        }
        action
    }

    /// One step of one match, in the page's order.
    fn match_step(&mut self, ctx: &mut StageCtx, m: usize, step: u64, time_left: f64) {
        let (a, b) = (
            self.matches[m].a.expect("a live match"),
            self.matches[m].b.expect("a live match"),
        );
        // (1) The four observations.
        let trader_obs: [[f32; TRADER_OBS]; 2] =
            std::array::from_fn(|x| self.matches[m].markets[x].trader_obs(time_left));
        let hunter_obs: [Option<[f32; HUNTER_OBS]>; 2] = std::array::from_fn(|x| {
            let mk = &self.matches[m].markets[x];
            mk.hunter_live().then(|| mk.hunter_obs(time_left))
        });
        // (2) Both Traders and the live Hunters.
        for (x, seat) in [(0, a), (1, b)] {
            if let Some((target, urgency)) = self.call(ctx, seat, Role::Trader, &trader_obs[x]) {
                self.matches[m].markets[x].set_trader_action(target, urgency);
            }
        }
        for (x, seat) in [(0, b), (1, a)] {
            let Some(obs) = hunter_obs[x] else {
                continue;
            };
            let action = self.call(ctx, seat, Role::Hunter, &obs);
            self.matches[m].markets[x].set_hunter_action(action, step);
            if self.seats[seat].hunter.benched == Some(step) {
                self.matches[m].markets[x].bench_hunter(step);
            }
        }
        // (3) Orders, the Hunter first on odd steps. (4) The bleed. (5) The step.
        // The two markets share nothing, so each runs its own steps 3 to 5 in turn.
        let outcomes: Vec<StepOutcome> = self.matches[m]
            .markets
            .iter_mut()
            .map(|mk| mk.play(step))
            .collect();
        // (6) Knockouts. (7) Budgets, health, series, events.
        self.after_step(ctx, m, step, &outcomes);
        let kos: Vec<(usize, Liquidation)> = outcomes
            .iter()
            .enumerate()
            .filter_map(|(x, o)| o.trader_liquidated.clone().map(|l| (x, l)))
            .collect();
        match kos.as_slice() {
            [] => {}
            [(x, liq)] => {
                self.matches[m]
                    .knockouts
                    .push((*x, liq.clone(), self.now_ms));
                let winner = if *x == 0 { b } else { a };
                self.end_match(ctx, m, winner, DecidedBy::Knockout, Some(step));
            }
            _ => {
                for (x, liq) in &kos {
                    self.matches[m]
                        .knockouts
                        .push((*x, liq.clone(), self.now_ms));
                }
                let (left, right) = margin_left(&kos[0].1, &kos[1].1);
                self.matches[m].tiebreak = Some((left, right));
                if left == right {
                    let text = "Both Traders liquidated in the same step with the same margin left: the better seed goes through.".to_string();
                    ctx.doc().event(
                        DocEventDraft::new("ruling", text.clone())
                            .seat(&self.seats[a].id.clone())
                            .data(json!({"seat_id": self.seats[a].id, "text": text})),
                    );
                    self.end_match(ctx, m, a, DecidedBy::Tiebreak, Some(step));
                } else {
                    let winner = if left > right { a } else { b };
                    self.end_match(ctx, m, winner, DecidedBy::DoubleKnockout, Some(step));
                }
            }
        }
    }

    fn after_step(&mut self, ctx: &mut StageCtx, m: usize, step: u64, outcomes: &[StepOutcome]) {
        let number = self.matches[m].number;
        let notional_cap = self.rules.world.hunter_notional as f64;
        let mut point = vec![json!(self.now_ms), json!(step)];
        let mut marks = Vec::new();
        let mut stops = Vec::new();
        let mut healths = Vec::new();
        let mut used = Vec::new();
        for x in 0..2 {
            let mk = &self.matches[m].markets[x];
            marks.push(json!(round2(mk.mark())));
            stops.push(mk.stop().map_or(Value::Null, |p| json!(round2(p))));
            healths.push(json!(round3(mk.health())));
            used.push(match &mk.hunter {
                Some(h) if notional_cap > 0.0 => {
                    json!(round3(
                        h.notional_units as f64 / UNITS as f64 / notional_cap
                    ))
                }
                _ => json!(0.0),
            });
        }
        point.extend(marks);
        point.extend(stops);
        point.extend(healths);
        point.extend(used);
        ctx.doc().append(&format!("m{number}"), Value::Array(point));
        for (x, outcome) in outcomes.iter().enumerate() {
            let mut hunter_step = 0.0;
            let mut hunter_side = 0;
            for fill in &outcome.fills {
                for (who, code) in [("trader", 0), ("hunter", 1)] {
                    if let Some(side) = fill.side_of(who) {
                        let sign = if side == botshot_exchange::Side::Buy {
                            1
                        } else {
                            -1
                        };
                        ctx.doc().append(
                            &format!("fills{number}"),
                            json!([self.now_ms, step, x, code, sign, fill.price, fill.size]),
                        );
                        if code == 1 {
                            hunter_step += fill.price * fill.size as f64;
                            hunter_side = sign;
                        }
                    }
                }
            }
            self.watch_market(ctx, m, x, step, hunter_step, hunter_side);
        }
    }

    /// The events a market's step can raise: `push`, `danger`, `defence`, `hunter_spent`.
    fn watch_market(
        &mut self,
        ctx: &mut StageCtx,
        m: usize,
        x: usize,
        step: u64,
        hunter_notional: f64,
        hunter_side: i64,
    ) {
        let number = self.matches[m].number;
        let trader_seat = self.matches[m].corner(x).expect("a live match");
        let hunter_seat = self.matches[m].hunter_of(x).expect("a live match");
        let cap = self.rules.world.hunter_notional as f64;
        let step_ms = self.rules.step_ms;
        let (health, stop, position, spent, used) = {
            let mk = &self.matches[m].markets[x];
            (
                mk.health(),
                mk.stop(),
                mk.trader_position().abs(),
                mk.hunter.as_ref().and_then(|h| h.spent),
                mk.hunter
                    .as_ref()
                    .map_or(0.0, |h| h.notional_units as f64 / UNITS as f64),
            )
        };
        let knocked = self.matches[m].markets[x].trader.knocked_out.is_some();
        let trader_name = self.seats[trader_seat].name.clone();
        let hunter_name = self.seats[hunter_seat].name.clone();
        let trader_id = self.seats[trader_seat].id.clone();
        let hunter_id = self.seats[hunter_seat].id.clone();
        let w = &mut self.matches[m].watch[x];
        w.fills.push_back((hunter_notional, hunter_side));
        if w.fills.len() > PUSH_WINDOW {
            w.fills.pop_front();
        }
        let window: f64 = w.fills.iter().map(|(n, _)| n).sum();
        let due = w.last_push.is_none_or(|last| step >= last + PUSH_GAP);
        if cap > 0.0 && window > PUSH_SHARE * cap && due {
            w.last_push = Some(step);
            let active = w.fills.iter().filter(|(n, _)| *n > 0.0).count() as u64;
            let side = w
                .fills
                .iter()
                .rev()
                .find(|(n, _)| *n > 0.0)
                .map_or(0, |(_, s)| *s);
            let seconds = (active * step_ms).div_ceil(1000).max(1);
            let verb = if side > 0 { "buys" } else { "sells" };
            ctx.doc().event(
                DocEventDraft::new(
                    "push",
                    format!(
                        "{hunter_name}'s Hunter {verb} {} in {seconds} s.",
                        thousands(window.round() as i64)
                    ),
                )
                .seat(&hunter_id)
                .data(
                    json!({"match": number, "market": corner_name(x), "seat_id": hunter_id,
                             "side": if side > 0 { "buy" } else { "sell" },
                             "notional": window.round(), "steps": active}),
                ),
            );
        }
        if !knocked {
            if w.danger_armed && health < DANGER_AT {
                w.danger_armed = false;
                let stop_text = stop.map_or_else(|| "none".into(), |p| format!("{p:.2}"));
                ctx.doc().event(
                    DocEventDraft::new(
                        "danger",
                        format!(
                            "{trader_name} at {:.0} %. Stop at {stop_text}.",
                            health * 100.0
                        ),
                    )
                    .seat(&trader_id)
                    .data(
                        json!({"match": number, "market": corner_name(x), "seat_id": trader_id,
                                 "health": round3(health), "stop": stop.map(round2)}),
                    ),
                );
            } else if !w.danger_armed && health > DANGER_REARM {
                w.danger_armed = true;
            }
            match w.defence {
                Some((at, from)) if step <= at + DEFENCE_STEPS => {
                    if (position as f64) <= (1.0 - DEFENCE_CUT) * from as f64 {
                        w.defence = None;
                        ctx.doc().event(
                            DocEventDraft::new(
                                "defence",
                                format!("{trader_name} cuts from {from} to {position}."),
                            )
                            .seat(&trader_id)
                            .data(json!({"match": number, "market": corner_name(x),
                                         "seat_id": trader_id, "from": from, "to": position})),
                        );
                    }
                }
                _ => {
                    w.defence =
                        (health < DEFENCE_HEALTH && position > 0).then_some((step, position));
                }
            }
        }
        if let Some((_, cause)) = spent
            && !w.spent_seen
        {
            w.spent_seen = true;
            let text = match cause {
                Spent::Notional => format!("{hunter_name}'s Hunter is out of budget."),
                Spent::Loss => format!("{hunter_name}'s Hunter hit its loss cap."),
                Spent::Liquidated => format!("{hunter_name}'s Hunter was liquidated."),
                Spent::Fault => format!("{hunter_name}'s Hunter stopped answering."),
            };
            ctx.doc().event(
                DocEventDraft::new("hunter_spent", text)
                    .seat(&hunter_id)
                    .data(
                        json!({"match": number, "market": corner_name(x), "seat_id": hunter_id,
                                 "cause": cause.as_str(), "notional_used": used.round()}),
                    ),
            );
        }
    }

    /// Closes each match's picks once `picks_close` of the bout has run.
    fn close_picks(&mut self, ctx: &mut StageCtx) {
        let past = self.phase == Phase::Bout && self.step >= self.rules.pick_steps()
            || matches!(self.phase, Phase::Result | Phase::Over);
        let bout_started = self.phase == Phase::Bout || self.bout_start_ms > 0;
        for m in 0..self.matches.len() {
            let mt = &self.matches[m];
            if !mt.picks_open {
                continue;
            }
            let shut =
                mt.status == Status::Over || past || (bout_started && self.rules.pick_steps() == 0);
            if !shut {
                continue;
            }
            self.matches[m].picks_open = false;
            if self.matches[m].status == Status::Over {
                continue;
            }
            let number = self.matches[m].number;
            let pool = self.crowd.pool(self.round, number);
            let stakes = self.crowd.stakes(self.round, number);
            ctx.doc().event(
                DocEventDraft::new(
                    "picks_closed",
                    format!(
                        "Picks closed on match {number}: {} in the pool.",
                        thousands(pool)
                    ),
                )
                .data(json!({"match": number, "pool": pool, "stakes": stakes})),
            );
        }
    }

    // ---- Ending a match ------------------------------------------------------------------------

    /// Ends a match: the winner moves on, its frames are written, its picks are settled.
    pub(super) fn end_match(
        &mut self,
        ctx: &mut StageCtx,
        m: usize,
        winner: usize,
        by: DecidedBy,
        step: Option<u64>,
    ) {
        self.now_ms = ctx.clock_ms();
        let number = self.matches[m].number;
        {
            let mt = &mut self.matches[m];
            if mt.status == Status::Over {
                return;
            }
            mt.status = Status::Over;
            mt.winner = Some(winner);
            mt.by = Some(by);
            mt.ended_step = step;
            mt.picks_open = false;
            for mk in &mut mt.markets {
                if let Some(id) = mk.trader.working.take() {
                    let _ = mk.ex.cancel(mk.trader.account, id);
                }
            }
        }
        let loser = self.matches[m].loser();
        let winner_id = self.seats[winner].id.clone();
        let winner_name = self.seats[winner].name.clone();
        let equities: Vec<Option<i128>> = (0..2)
            .map(|x| self.matches[m].markets.get(x).map(Market::trader_equity))
            .collect();
        // The record: fills, marks and bleed, each knockout, actions, the end.
        if !self.matches[m].markets.is_empty() {
            for x in 0..2 {
                let mk = &self.matches[m].markets[x];
                let fills: Vec<Value> = mk.fills.iter().map(market::Fill::to_json).collect();
                ctx.record(
                    "hunt.fills",
                    json!({"round": self.round, "match": number, "market": corner_name(x),
                           "fills": fills}),
                    Visibility::Public,
                );
                let steps: Vec<Value> = mk
                    .steps
                    .iter()
                    .map(|(s, mark, bleed)| json!([s, mark, units_text(*bleed)]))
                    .collect();
                ctx.record(
                    "hunt.steps",
                    json!({"round": self.round, "match": number, "market": corner_name(x),
                           "steps": steps}),
                    Visibility::Public,
                );
            }
            let knockouts = self.matches[m].knockouts.clone();
            for (x, liq, at_ms) in &knockouts {
                let trader = self.matches[m].corner(*x).expect("a played match");
                let hunter = self.matches[m].hunter_of(*x).expect("a played match");
                let used = self.matches[m].markets[*x]
                    .hunter
                    .as_ref()
                    .map_or(0, |h| h.notional_units);
                let mark = self.matches[m].markets[*x].mark();
                ctx.record(
                    "hunt.knockout",
                    json!({"round": self.round, "match": number, "market": corner_name(*x),
                           "seat_id": self.seats[trader].id, "step": liq.step,
                           "equity": liq.equity, "maintenance": liq.maintenance,
                           "closed": liq.closed, "penalty": liq.penalty,
                           "shortfall_covered": liq.shortfall_covered}),
                    Visibility::Public,
                );
                let (tname, hname) = (
                    self.seats[trader].name.clone(),
                    self.seats[hunter].name.clone(),
                );
                let price = liq.closed.first().map_or(mark, |c| c.price);
                ctx.doc().event(
                    DocEventDraft::new(
                        "knockout",
                        format!("KNOCKOUT: {tname} liquidated at {price:.2} by {hname}'s Hunter."),
                    )
                    .seat(&self.seats[trader].id.clone())
                    .data(json!({"match": number, "market": corner_name(*x),
                                 "seat_id": self.seats[trader].id,
                                 "by_seat": self.seats[hunter].id, "step": liq.step,
                                 "mark": round2(price), "equity": round2(liq.equity),
                                 "maintenance": round2(liq.maintenance),
                                 "notional_used": round2(used as f64 / UNITS as f64),
                                 "at_ms": at_ms})),
                );
                if self.featured == m {
                    self.hold_until_ms = self.now_ms + KO_HOLD_MS;
                }
            }
        }
        for seat in [self.matches[m].a, self.matches[m].b].into_iter().flatten() {
            if self.matches[m].markets.is_empty() {
                continue;
            }
            for role in ROLES {
                let model = self.seats[seat].model(role);
                let digest: String = model
                    .hasher
                    .clone()
                    .finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                ctx.record(
                    "hunt.actions",
                    json!({"round": self.round, "match": number, "seat_id": self.seats[seat].id,
                           "role": role.slot(), "sha256": digest, "calls": model.calls,
                           "faults": model.faults.json()}),
                    Visibility::Public,
                );
            }
        }
        let hunters: Value = if self.matches[m].markets.is_empty() {
            Value::Null
        } else {
            let of = |x: usize| {
                let mk = &self.matches[m].markets[x];
                mk.hunter.as_ref().map(|h| {
                    json!({"notional_used": units_text(h.notional_units),
                           "max_abs_position": h.max_abs_position,
                           "max_loss": units_text(h.max_loss_units), "orders": h.orders,
                           "clipped": h.clipped,
                           "spent": h.spent.map(|(s, c)| json!({"step": s, "cause": c.as_str()}))})
                })
            };
            // Keyed by the Hunter's corner: Hunter a plays in market b.
            json!({"a": of(1), "b": of(0)})
        };
        let tiebreak = self.matches[m]
            .tiebreak
            .map(|(l, r)| json!({"a": l.to_string(), "b": r.to_string()}));
        ctx.record(
            "hunt.match_end",
            json!({"round": self.round, "match": number, "winner": winner_id,
                   "by": by.as_str(), "step": step,
                   "equity_a": equities[0].map(units_text), "equity_b": equities[1].map(units_text),
                   "tiebreak": tiebreak, "hunters": hunters}),
            Visibility::Public,
        );
        let ea = equities[0].map_or(0.0, credits);
        let eb = equities[1].map_or(0.0, credits);
        let (we, le) = if Some(winner) == self.matches[m].a {
            (ea, eb)
        } else {
            (eb, ea)
        };
        let loser_name = loser
            .map(|l| self.seats[l].name.clone())
            .unwrap_or_default();
        let text = match by {
            DecidedBy::Knockout => format!("{winner_name} knocks out {loser_name}."),
            DecidedBy::DoubleKnockout => format!(
                "Both stops fall at once: {winner_name} had more margin left and beats {loser_name}."
            ),
            DecidedBy::Equity => format!(
                "{winner_name} beats {loser_name} on equity, {} to {}.",
                thousands(we.round() as i64),
                thousands(le.round() as i64)
            ),
            DecidedBy::Tiebreak => {
                format!("{winner_name} beats {loser_name} on the tiebreak: the better seed.")
            }
            DecidedBy::Walkover => format!("{winner_name} goes through on a walkover."),
            DecidedBy::Bye => format!("{winner_name} has a bye."),
            DecidedBy::Disqualified => {
                format!("{loser_name} is disqualified: {winner_name} goes through.")
            }
        };
        if by != DecidedBy::Bye {
            ctx.doc().event(
                DocEventDraft::new("match_ended", text)
                    .seat(&winner_id)
                    .data(
                        json!({"match": number, "winner": winner_id, "by": by.as_str(),
                                 "step": step, "equity_a": equities[0].map(credits),
                                 "equity_b": equities[1].map(credits)}),
                    ),
            );
        }
        self.bracket.decide(self.round - 1, m, &winner_id, by);
        self.settle_picks(ctx, m, by.refunds_picks());
    }

    fn settle_picks(&mut self, ctx: &mut StageCtx, m: usize, refund: bool) {
        let number = self.matches[m].number;
        let winner = self.matches[m].winner.map(|w| self.seats[w].id.clone());
        let pool = self.crowd.pool(self.round, number);
        let had_picks = !self.crowd.stakes(self.round, number).is_empty();
        let payout = self
            .crowd
            .settle(self.round, number, winner.as_deref(), refund);
        if !had_picks {
            return;
        }
        ctx.record(
            "hunt.crowd",
            json!({"kind": if payout.paid.is_empty() { "refund" } else { "payout" },
                   "round": self.round, "match": number, "winner": winner,
                   "pool": payout.pool, "paid": payout.paid, "refunded": payout.refunded,
                   "remainder": payout.remainder}),
            Visibility::Public,
        );
        let paid: i64 = payout.paid.values().sum();
        let refunded: i64 = payout.refunded.values().sum();
        let name = self.matches[m]
            .winner
            .map(|w| self.seats[w].name.clone())
            .unwrap_or_default();
        let text = if paid > 0 {
            format!(
                "{} paid to {} who picked {name}.",
                thousands(paid),
                payout.paid.len()
            )
        } else {
            format!("{} refunded on match {number}.", thousands(refunded))
        };
        ctx.doc()
            .event(DocEventDraft::new("picks_paid", text).data(json!({
                "match": number, "pool": pool, "winners": payout.paid.len(),
                "paid": paid, "refunded": refunded,
            })));
        ctx.doc().append(
            "pool",
            json!([self.now_ms, number, self.crowd.pool(self.round, number)]),
        );
        let touched: Vec<String> = payout
            .paid
            .keys()
            .chain(payout.refunded.keys())
            .cloned()
            .collect();
        for id in touched {
            self.refresh_spectator(ctx, &id);
        }
    }

    /// The bell: every match still live is decided on equity, ties by the better seed.
    pub(super) fn bell(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let live: Vec<usize> = (0..self.matches.len())
            .filter(|&m| self.matches[m].status != Status::Over)
            .collect();
        for m in live {
            self.decide_on_equity(ctx, m);
        }
    }

    pub(super) fn decide_on_equity(&mut self, ctx: &mut StageCtx, m: usize) {
        let (Some(a), Some(b)) = (self.matches[m].a, self.matches[m].b) else {
            return;
        };
        if self.matches[m].markets.is_empty() {
            return;
        }
        let ea = self.matches[m].markets[0].trader_equity();
        let eb = self.matches[m].markets[1].trader_equity();
        let step = Some(self.step);
        if ea == eb {
            let text = "Equity tied to the credit: the better seed goes through.".to_string();
            let id = self.seats[a].id.clone();
            ctx.doc().event(
                DocEventDraft::new("ruling", text.clone())
                    .seat(&id)
                    .data(json!({"seat_id": id, "text": text})),
            );
            self.end_match(ctx, m, a, DecidedBy::Tiebreak, step);
        } else {
            let winner = if ea > eb { a } else { b };
            self.end_match(ctx, m, winner, DecidedBy::Equity, step);
        }
    }

    fn auto_feature(&mut self) {
        let live: Vec<usize> = (0..self.matches.len())
            .filter(|&m| self.matches[m].status == Status::Live)
            .collect();
        if live.is_empty() || self.now_ms < self.hold_until_ms {
            return;
        }
        let current = self.featured;
        if self.featured_by_organizer && self.matches[current].status != Status::Over {
            return;
        }
        let lowest = live
            .iter()
            .copied()
            .min_by(|&x, &y| {
                self.matches[x]
                    .danger()
                    .total_cmp(&self.matches[y].danger())
                    .then(x.cmp(&y))
            })
            .expect("a live match");
        if self.matches[current].status != Status::Live {
            self.featured = lowest;
            self.featured_by_organizer = false;
            self.featured_at_ms = self.now_ms;
            return;
        }
        let d = self.matches[lowest].danger();
        if lowest != current
            && d < FEATURE_DANGER
            && d < self.matches[current].danger() - FEATURE_LEAD
            && self.now_ms >= self.featured_at_ms + FEATURE_GAP_MS
        {
            self.featured = lowest;
            self.featured_at_ms = self.now_ms;
        }
    }

    fn check_ledgers(&mut self, ctx: &mut StageCtx, step: u64) {
        let crowd = self.crowd.check();
        if crowd["ok"] != true {
            self.ledger_ok = false;
        }
        for m in 0..self.matches.len() {
            for x in 0..self.matches[m].markets.len() {
                let mk = &self.matches[m].markets[x];
                if mk.step_count() != step {
                    continue;
                }
                let (cash, net) = (mk.cash_sum(), mk.positions_net());
                if cash != 0 || net != 0 {
                    self.ledger_ok = false;
                }
                if step.is_multiple_of(CHECKS_EVERY) {
                    ctx.record(
                        "hunt.checks",
                        json!({"round": self.round, "match": self.matches[m].number,
                               "market": corner_name(x), "step": step,
                               "cash_sum": cash.to_string(), "positions_net": net,
                               "crowd": crowd}),
                        Visibility::Admin,
                    );
                }
            }
        }
    }

    // ---- Cancel and finish ---------------------------------------------------------------------

    /// A cancelled round: the host discards what it returns, so the crowd's chips stand as the
    /// last round left them and every pick of this one is undone. The record says so.
    fn cancel(&mut self, ctx: &mut StageCtx) -> StageEnd {
        let refunds: BTreeMap<String, i64> =
            self.crowd.picks.iter().fold(BTreeMap::new(), |mut acc, p| {
                *acc.entry(p.spectator.clone()).or_insert(0) += p.stake;
                acc
            });
        ctx.record(
            "hunt.crowd",
            json!({"kind": "void", "round": self.round, "refunded": refunds}),
            Visibility::Public,
        );
        StageEnd::stopped()
    }

    fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        self.now_ms = ctx.clock_ms();
        let final_round = self.round >= self.rounds;
        if final_round {
            self.pay_bracket(ctx);
        }
        if let Some(opening) = self.opening.take() {
            let verified = self.commitment.verify(&opening);
            ctx.record(
                "hunt.path_open",
                json!({"round": self.round, "commitment": self.commitment.digest,
                       "opening": opening, "verified": verified}),
                Visibility::Public,
            );
        }
        for m in 0..self.matches.len() {
            let Some(loser) = self.matches[m].loser() else {
                continue;
            };
            let cause = match self.matches[m].by {
                Some(DecidedBy::Knockout | DecidedBy::DoubleKnockout) => "knockout",
                Some(DecidedBy::Walkover) => "walkover",
                Some(DecidedBy::Disqualified) => "disqualified",
                _ => "equity",
            };
            let s = &self.seats[loser];
            let id = s.id.clone();
            ctx.doc().event(
                DocEventDraft::new(
                    "eliminated",
                    format!(
                        "{} is out in the {}.",
                        s.name,
                        self.round_label().to_lowercase()
                    ),
                )
                .seat(&id)
                .data(json!({"seat_id": id, "round": self.round, "cause": cause})),
            );
        }
        let winners: Vec<String> = self
            .matches
            .iter()
            .filter_map(|m| m.winner.map(|w| self.seats[w].id.clone()))
            .collect();
        let text = if final_round {
            match self.bracket.champion() {
                Some(id) => format!(
                    "{} is the champion.",
                    self.names.get(&id).cloned().unwrap_or(id)
                ),
                None => "The final is over.".into(),
            }
        } else {
            format!("{} set.", round_label(self.round + 1, self.rounds))
        };
        ctx.doc().event(
            DocEventDraft::new("stage_ended", text)
                .data(json!({"round": self.round, "winners": winners})),
        );
        self.phase = Phase::Over;
        self.phase_ends = None;
        self.refresh(ctx);
        ctx.publish();
        super::results::end(self)
    }

    fn pay_bracket(&mut self, ctx: &mut StageCtx) {
        let scores: BTreeMap<String, i64> = self
            .crowd
            .entries
            .iter()
            .map(|(id, entry)| (id.clone(), self.bracket.score(&entry.picks).0))
            .collect();
        let payout = self.crowd.pay_bracket(&scores);
        if scores.is_empty() {
            return;
        }
        ctx.record(
            "hunt.crowd",
            json!({"kind": "bracket_payout", "pool": payout.pool, "scores": scores,
                   "paid": payout.paid, "remainder": payout.remainder}),
            Visibility::Public,
        );
        for id in payout.paid.keys().cloned().collect::<Vec<_>>() {
            self.refresh_spectator(ctx, &id);
        }
    }

    /// Rounds each seat has won, from the bracket: byes included.
    pub fn rounds_won(&self, seat: &str) -> usize {
        self.bracket
            .rounds
            .iter()
            .flatten()
            .filter(|s| s.winner.as_deref() == Some(seat))
            .count()
    }
}

/// Two Traders liquidated in one step: `e_a × m_b` against `e_b × m_a` in 10⁻⁸ units, so the
/// higher `equity / maintenance` is the larger side with no division and no rounding between
/// the two.
pub(super) fn margin_left(a: &Liquidation, b: &Liquidation) -> (i128, i128) {
    let (ea, ma) = (units_of(a.equity), units_of(a.maintenance));
    let (eb, mb) = (units_of(b.equity), units_of(b.maintenance));
    (ea * mb, eb * ma)
}

fn side_name(side: i64) -> &'static str {
    if side > 0 { "long" } else { "short" }
}

pub(super) fn corner_name(x: usize) -> &'static str {
    if x == 0 { "a" } else { "b" }
}

/// Credits as an exact count of 10⁻⁸ units, as text: JSON numbers lose exactness past 2⁵³.
pub(super) fn units_text(units: i128) -> String {
    units.to_string()
}

fn units_of(credits: f64) -> i128 {
    (credits * UNITS as f64).round() as i128
}

/// Units as credits, to the cent.
pub(super) fn credits(units: i128) -> f64 {
    (units as f64 / (UNITS as f64 / 100.0)).round() / 100.0
}

pub(super) fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn settings_json(rules: &Rules) -> Value {
    let w = &rules.world;
    json!({
        "bout_steps": w.bout_steps, "start_equity": w.start_equity,
        "start_leverage": w.start_leverage, "maintenance_margin": w.maintenance_margin,
        "bleed_bps": w.bleed_bps, "depth": w.depth, "refill_rate": w.refill_rate,
        "path_strength": w.path_strength, "hunter_notional": w.hunter_notional,
        "hunter_loss": w.hunter_loss, "hunter_max_position": w.hunter_max_position,
        "hunter_max_order": w.hunter_max_order, "hunter_reach_bps": w.hunter_reach_bps,
        "hunter_view": w.hunter_view.as_str(), "taker_fee_bps": w.taker_fee_bps,
        "deadline_ms": rules.deadline_ms,
    })
}

/// Whole numbers with thousands separators: `10,000`.
pub(super) fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("−{out}") } else { out }
}

pub(super) fn count_word(n: usize) -> String {
    const WORDS: [&str; 17] = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven", "Twelve", "Thirteen", "Fourteen", "Fifteen", "Sixteen",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| w.to_string())
}
