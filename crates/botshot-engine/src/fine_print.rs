//! Fine Print (`docs/games/fine-print.md`): every seat's prompt on the same model and the same
//! markets, several runs per seat on matched seeds, scored by rank over heats.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use botshot_models::answer::{Action, validate};
use botshot_models::{CallOutcome, CallStatus, ModelKind, PromptModel, PromptRequest};
use botshot_proto::arena::{ArenaFactory, ArenaSpec, Intent, MarketKind, Observation, Orders};
use botshot_record::{Draft, Kind, Visibility, sha256_hex};
use serde_json::{Value, json};

use crate::api::{
    ArenaStatus, DecisionCounts, DecisionData, EntryKind, GameId, GameInfo, LeaderRow,
    LiveEventKind, Preset, RunResult, SettingField, Settings, StageResult, StageRow, Standing,
};
use crate::catalog::{Registry, market_id, market_label, parse_market};
use crate::schedule::TurnSchedule;
use crate::segment::{
    Env, EventDraft, LaneCommand, LaneOutcome, LanePlan, LaneView, Outbox, Referee, SegmentEnd,
    SegmentPlan, run_segment,
};
use crate::settings::{self, Read, choice, field};
use crate::util::{competition_ranks, competition_ranks_by, derive_seed};

pub const STAGE_LABEL: &str = "Heat";

/// The scenarios the game document names for its three heats.
const DESIGNED_SCENARIOS: [&str; 3] = ["trend", "range", "shock"];

/// The settings form. Defaults are the document's numbers.
pub fn fields(registry: &Registry) -> Vec<SettingField> {
    let default_market = registry.default_market();
    let market_choices = registry
        .markets()
        .into_iter()
        .map(|market| {
            choice(
                market_id(market.id),
                &market.label,
                market.note.clone(),
                market.available,
            )
        })
        .collect();
    // Scenarios without margin, from every registered market; a choice names its market.
    let mut scenario_choices = Vec::new();
    for (market, scenario) in registry.all_scenarios() {
        if scenario.has_margin
            || scenario_choices
                .iter()
                .any(|existing: &crate::api::Choice| existing.value == scenario.id)
        {
            continue;
        }
        scenario_choices.push(choice(
            &scenario.id,
            &scenario.label,
            Some(format!(
                "{}: {}",
                market_label(market),
                scenario.description
            )),
            registry.factory(market).is_ok(),
        ));
    }
    let default_scenarios = default_scenarios(registry, default_market, 3);
    for id in &default_scenarios {
        if !scenario_choices
            .iter()
            .any(|existing| &existing.value == id)
        {
            // The defaults must be valid values even when no market offers them yet; `lock`
            // then explains what is missing.
            scenario_choices.push(choice(
                id,
                id,
                Some("not offered by any registered market".into()),
                false,
            ));
        }
    }
    let models = registry
        .models()
        .into_iter()
        .map(|model| {
            let id = match model.id {
                ModelKind::Configured => "configured",
                ModelKind::Test => "test",
            };
            choice(id, &model.label, model.note, model.available)
        })
        .collect();
    vec![
        field("heats", "Heats", "Match", "How many heats the match has. Each heat is one stage, with a rewrite window before the next.")
            .int(1, 5, 3, None),
        field("max_seats", "Seats", "Match", "The most teams that can join. Baselines do not count.")
            .int(2, 64, 16, None),
        field("prompt_cap_bytes", "Prompt cap", "Match", "The longest prompt accepted, in bytes of UTF-8 (an emoji is four).")
            .int(1, 4000, 700, Some("bytes")),
        field("baselines", "Baselines", "Match", "Run three reference seats alongside: one that does nothing and two simple fixed rules. They are never ranked.")
            .boolean(true),
        field("model", "Model", "Model", "The language model every prompt is run on.")
            .choice(models, "configured"),
        field("model_deadline_ms", "Model deadline", "Model", "How long the model has to answer. The connection is dropped at the deadline and the turn counts as late.")
            .int(10, 60_000, 5000, Some("ms")),
        field("market", "Market", "Market", "Which simulator runs the arenas.")
            .choice(market_choices, market_id(default_market)),
        field("scenarios", "Scenarios", "Market", "The scenario for each heat, in order. Fine Print uses scenarios without margin.")
            .choice_list(scenario_choices, "heats", default_scenarios),
        field("runs", "Runs per seat", "Market", "Independent runs of each prompt per heat. Run i of every seat shares market seed i.")
            .int(1, 16, 3, None),
        field("seed", "Seed", "Market", "Leave empty to draw each heat's seed at random when it is locked. Any text makes every seed repeat, for tests and rehearsals.")
            .text(""),
        field("turns", "Turns per heat", "Clock", "Decisions each run makes per heat.")
            .int(1, 240, 60, None),
        field("steps_per_turn", "Steps per turn", "Clock", "How many simulated steps one turn spans.")
            .int(1, 100, 10, None),
        field("step_ms", "Step period", "Clock", "Show-clock time each step is held for.")
            .int(5, 60_000, 1500, Some("ms")),
        field("think_steps", "Think steps", "Clock", "Steps from a turn opening to its answer taking effect. The model deadline must fit inside them.")
            .int(1, 99, 4, None),
        field("stagger_steps", "Stagger", "Clock", "Each run number opens its turns this many steps after the one before, so the model sees smaller bursts.")
            .int(0, 50, 2, Some("steps")),
    ]
}

fn default_scenarios(registry: &Registry, market: MarketKind, heats: usize) -> Vec<String> {
    let available: Vec<&str> = registry
        .scenarios(market)
        .iter()
        .filter(|scenario| !scenario.has_margin)
        .map(|scenario| scenario.id.as_str())
        .collect();
    if DESIGNED_SCENARIOS
        .iter()
        .all(|wanted| available.contains(wanted))
    {
        return DESIGNED_SCENARIOS.iter().map(|id| id.to_string()).collect();
    }
    if available.is_empty() {
        // Nothing to choose from: the defaults still name the designed scenarios, and `lock`
        // explains that the market does not offer them.
        return DESIGNED_SCENARIOS.iter().map(|id| id.to_string()).collect();
    }
    (0..heats)
        .map(|heat| available[heat % available.len()].to_string())
        .collect()
}

/// The preset forms. They leave the market, scenarios and seed as the organizer set them.
pub fn presets() -> Vec<Preset> {
    let preset = |id: &str, label: &str, description: &str, values: Value| Preset {
        id: id.into(),
        label: label.into(),
        description: description.into(),
        settings: serde_json::from_value(values).expect("a preset is an object"),
    };
    vec![
        preset(
            "show",
            "The show, as designed",
            "Three 15-minute heats: 60 turns of 10 steps held 1.5 s, a 5-second model deadline taking effect at the fourth step, three runs per seat, baselines on. About 47 minutes of play.",
            json!({
                "heats": 3, "max_seats": 16, "prompt_cap_bytes": 700, "baselines": true,
                "model": "configured", "model_deadline_ms": 5000, "runs": 3,
                "turns": 60, "steps_per_turn": 10, "step_ms": 1500, "think_steps": 4, "stagger_steps": 2,
            }),
        ),
        preset(
            "rehearsal",
            "Short rehearsal",
            "Three heats of 12 turns on the configured model, each turn 6 steps of 1 s with a 2.5-second deadline. About a minute and a quarter per heat: long enough to see a real model keep up.",
            json!({
                "heats": 3, "max_seats": 16, "prompt_cap_bytes": 700, "baselines": true,
                "model": "configured", "model_deadline_ms": 2500, "runs": 2,
                "turns": 12, "steps_per_turn": 6, "step_ms": 1000, "think_steps": 3, "stagger_steps": 1,
            }),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Three heats of 5 turns at 20 ms a step on the test model, which ignores prompts and answers at random. Finishes in a few seconds; for trying the flow.",
            json!({
                "heats": 3, "max_seats": 16, "prompt_cap_bytes": 700, "baselines": true,
                "model": "test", "model_deadline_ms": 40, "runs": 2,
                "turns": 5, "steps_per_turn": 4, "step_ms": 20, "think_steps": 2, "stagger_steps": 1,
            }),
        ),
    ]
}

pub fn game_info(registry: &Registry) -> GameInfo {
    GameInfo {
        id: GameId::FinePrint,
        name: "Fine Print".into(),
        summary: "Every team gets the same model, the same instructions and the same market. The only entry is a short prompt, public once posted, with a rewrite window between heats.".into(),
        stage_label: STAGE_LABEL.into(),
        entry_kind: EntryKind::Prompt,
        settings: fields(registry),
        presets: presets(),
        engine: crate::api::Engine::Arena,
        number: GameId::FinePrint.number(),
        tagline: "Same model, same market: the prompt is the only edge.".into(),
        seats: crate::api::SeatRange { min: 2, max: 64 },
        entry: None,
        crowd: None,
        house: Vec::new(),
        retired: false,
    }
}

/// Fine Print settings, read and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct FpSettings {
    pub heats: u32,
    pub max_seats: u32,
    pub prompt_cap_bytes: usize,
    pub baselines: bool,
    pub model: ModelKind,
    pub model_deadline_ms: u64,
    pub market: MarketKind,
    pub scenarios: Vec<String>,
    pub runs: u32,
    pub seed: String,
    pub turns: u32,
    pub steps_per_turn: u32,
    pub step_ms: u64,
    pub think_steps: u32,
    pub stagger_steps: u32,
}

impl FpSettings {
    /// Checks settings against the form and the rules that tie them together.
    pub fn parse(registry: &Registry, input: &Settings) -> Result<(Self, Settings), String> {
        let settings = settings::normalize(&fields(registry), input)?;
        let parsed = Self {
            heats: settings.int("heats") as u32,
            max_seats: settings.int("max_seats") as u32,
            prompt_cap_bytes: settings.int("prompt_cap_bytes") as usize,
            baselines: settings.flag("baselines"),
            model: if settings.text("model") == "test" {
                ModelKind::Test
            } else {
                ModelKind::Configured
            },
            model_deadline_ms: settings.int("model_deadline_ms") as u64,
            market: parse_market(&settings.text("market")).unwrap_or(MarketKind::Practice),
            scenarios: settings.list("scenarios"),
            runs: settings.int("runs") as u32,
            seed: settings.text("seed"),
            turns: settings.int("turns") as u32,
            steps_per_turn: settings.int("steps_per_turn") as u32,
            step_ms: settings.int("step_ms") as u64,
            think_steps: settings.int("think_steps") as u32,
            stagger_steps: settings.int("stagger_steps") as u32,
        };
        parsed
            .schedule()
            .check(parsed.model_deadline_ms, parsed.step_ms)?;
        Ok((parsed, settings))
    }

    pub fn schedule(&self) -> TurnSchedule {
        TurnSchedule {
            steps_per_turn: self.steps_per_turn,
            think_steps: self.think_steps,
            stagger: self.stagger_steps,
            turns: self.turns,
        }
    }

    /// Steps in one heat: enough for every run to play every turn.
    pub fn heat_steps(&self) -> u32 {
        self.schedule().steps(self.runs)
    }

    /// Why heat `stage` cannot be locked or started with what this server has, in words.
    pub fn blockers(&self, registry: &Registry, stage: u32) -> Vec<String> {
        let mut blockers = Vec::new();
        if let Err(reason) = registry.model(self.model) {
            blockers.push(format!("The prompt model is not available: {reason}"));
        }
        match registry.factory(self.market) {
            Err(reason) => blockers.push(format!("The market is not available: {reason}")),
            Ok(_) => match self.scenarios.get(stage as usize) {
                None => blockers.push(format!("No scenario is set for heat {}", stage + 1)),
                Some(id) => match registry.scenario(self.market, id) {
                    None => blockers.push(format!(
                        "The {} market does not offer the scenario {id:?} set for heat {}",
                        market_label(self.market),
                        stage + 1
                    )),
                    Some(scenario) if scenario.has_margin => blockers.push(format!(
                        "The scenario {id:?} trades on margin; Fine Print uses scenarios without it"
                    )),
                    Some(scenario) => {
                        let needs = self.heat_steps();
                        match scenario.max_steps {
                            Some(length) if scenario.fixed_steps && needs != length => {
                                blockers.push(format!(
                                    "Heat {} needs {needs} steps but the scenario {id:?} runs for exactly {length}: set turns × steps per turn, plus the stagger for each extra run, to {length}",
                                    stage + 1
                                ));
                            }
                            Some(max) if needs > max => blockers.push(format!(
                                "A heat needs {needs} steps but the scenario {id:?} runs at most {max}"
                            )),
                            _ => {}
                        }
                    }
                },
            },
        }
        blockers
    }
}

/// The three baseline seats: fixed rules, run like any seat and never ranked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Baseline {
    Idle,
    Follow,
    Fade,
}

/// `(seat id, name, rule)` for each baseline.
pub fn baselines() -> [(&'static str, &'static str, Baseline); 3] {
    [
        ("b1", "Baseline: does nothing", Baseline::Idle),
        ("b2", "Baseline: follows the last turn", Baseline::Follow),
        ("b3", "Baseline: fades the last turn", Baseline::Fade),
    ]
}

pub fn baseline_rule(seat_id: &str) -> Option<Baseline> {
    baselines()
        .into_iter()
        .find(|(id, _, _)| *id == seat_id)
        .map(|(_, _, rule)| rule)
}

impl Baseline {
    /// The rule's decision at a turn opening, from the marks so far (most recent first).
    fn decide(self, marks: &VecDeque<f64>, steps_per_turn: u32) -> Vec<Action> {
        let move_over_turn = match (marks.front(), marks.get(steps_per_turn as usize)) {
            (Some(now), Some(before)) => now - before,
            _ => 0.0,
        };
        let lean = |sign: f64| {
            vec![Action::Target {
                position: 0.5 * sign,
                urgency: botshot_models::answer::Urgency::Normal,
            }]
        };
        match self {
            Self::Idle => Vec::new(),
            Self::Follow if move_over_turn > 0.0 => lean(1.0),
            Self::Follow if move_over_turn < 0.0 => lean(-1.0),
            Self::Fade if move_over_turn > 0.0 => lean(-1.0),
            Self::Fade if move_over_turn < 0.0 => lean(1.0),
            _ => Vec::new(),
        }
    }
}

/// Who plays a seat in a heat.
#[derive(Debug, Clone)]
pub enum HeatDriver {
    Prompt(String),
    Baseline(Baseline),
}

#[derive(Debug, Clone)]
pub struct HeatSeat {
    pub seat_id: String,
    pub name: String,
    pub driver: HeatDriver,
}

/// One heat, ready to run.
pub struct HeatPlan {
    pub match_id: String,
    pub stage: u32,
    pub settings: FpSettings,
    pub scenario: String,
    pub factory: Arc<dyn ArenaFactory>,
    /// The heat's seed. Market seed *i* is derived from it and the run number.
    pub seed: u64,
    pub seats: Vec<HeatSeat>,
    pub model: Arc<dyn PromptModel>,
    /// Where model calls run.
    pub runtime: tokio::runtime::Handle,
}

/// The market seed run `run` of every seat plays in a heat.
pub fn run_seed(heat_seed: u64, run: u32) -> u64 {
    derive_seed(heat_seed, &format!("run {run}"))
}

pub fn arena_id(stage: u32, seat_id: &str, run: u32) -> String {
    format!("h{}.{seat_id}.r{run}", stage + 1)
}

/// A seat's runs in a finished heat.
#[derive(Debug, Clone)]
pub struct SeatRuns {
    pub seat_id: String,
    pub runs: Vec<RunResult>,
}

pub enum HeatEnd {
    Completed(Vec<SeatRuns>),
    Cancelled,
}

/// Runs one heat to its end.
pub fn run_heat(plan: HeatPlan, env: &Env<'_>) -> HeatEnd {
    let settings = plan.settings.clone();
    let steps = settings.heat_steps();
    let mut lanes = Vec::new();
    let mut lane_plans = Vec::new();
    for (seat_index, seat) in plan.seats.iter().enumerate() {
        for run in 1..=settings.runs {
            let id = arena_id(plan.stage, &seat.seat_id, run);
            lane_plans.push(LanePlan {
                id: id.clone(),
                seat_id: seat.seat_id.clone(),
                run,
                group: format!("run {run}"),
                pairing: None,
                factory: plan.factory.clone(),
                spec: ArenaSpec {
                    scenario: plan.scenario.clone(),
                    seed: run_seed(plan.seed, run),
                    steps: Some(steps),
                    start: None,
                },
                policy: None,
            });
            lanes.push(FpLane::new(seat_index, run, id, &settings));
        }
    }
    let mut referee = FpReferee {
        match_id: plan.match_id.clone(),
        stage: plan.stage,
        settings: settings.clone(),
        seats: plan.seats.clone(),
        model: plan.model.clone(),
        runtime: plan.runtime.clone(),
        lanes,
        pending: BTreeMap::new(),
    };
    let segment = SegmentPlan {
        stage: plan.stage,
        segment: "heat".into(),
        label: format!("{STAGE_LABEL} {}", plan.stage + 1),
        steps,
        step_ms: settings.step_ms,
        turns: Some(settings.turns),
        lanes: lane_plans,
    };
    match run_segment(segment, &mut referee, env) {
        SegmentEnd::Cancelled => {
            referee.abort_pending();
            HeatEnd::Cancelled
        }
        SegmentEnd::Completed(outcomes) => {
            referee.abort_pending();
            HeatEnd::Completed(referee.results(&outcomes))
        }
    }
}

struct FpLane {
    seat: usize,
    run: u32,
    id: String,
    memo: String,
    target: Option<(f64, botshot_models::answer::Urgency)>,
    /// One-off intents for the step a decision takes effect at: cancel, then quote.
    once: Vec<Intent>,
    marks: VecDeque<f64>,
    start_equity: Option<f64>,
    peak_equity: f64,
    counts: DecisionCounts,
}

impl FpLane {
    fn new(seat: usize, run: u32, id: String, settings: &FpSettings) -> Self {
        Self {
            seat,
            run,
            id,
            memo: String::new(),
            target: None,
            once: Vec::new(),
            marks: VecDeque::with_capacity(history_len(settings)),
            start_equity: None,
            peak_equity: 0.0,
            counts: DecisionCounts::default(),
        }
    }
}

/// Marks kept per lane: enough for a return over five turns.
fn history_len(settings: &FpSettings) -> usize {
    5 * settings.steps_per_turn as usize + 1
}

enum Pending {
    Model {
        answer: mpsc::Receiver<CallOutcome>,
        task: tokio::task::JoinHandle<()>,
    },
    Scripted(Vec<Action>),
}

struct GroupTurn {
    turn: u32,
    opened_step: u32,
    effect_step: u32,
    opened_at: Instant,
    calls: Vec<(usize, Pending)>,
}

/// How one seat's turn came out.
enum Verdict {
    Accepted {
        actions: Vec<Action>,
        memo: String,
        say: String,
    },
    Rejected(String),
    Late(String),
    EndpointFailed(String),
}

struct FpReferee {
    match_id: String,
    stage: u32,
    settings: FpSettings,
    seats: Vec<HeatSeat>,
    model: Arc<dyn PromptModel>,
    runtime: tokio::runtime::Handle,
    lanes: Vec<FpLane>,
    /// The turn in flight for each run group.
    pending: BTreeMap<u32, GroupTurn>,
}

impl FpReferee {
    fn event(&self, step: u32, kind: LiveEventKind, text: String) -> EventDraft {
        EventDraft {
            stage: self.stage,
            segment: "heat".into(),
            step,
            kind,
            seat_id: None,
            arena_id: None,
            text,
            decision: None,
        }
    }

    fn open_turn(
        &mut self,
        run: u32,
        turn: u32,
        step: u32,
        views: &[Option<LaneView<'_>>],
        out: &mut Outbox,
    ) {
        let opened_at = Instant::now();
        let deadline = Duration::from_millis(self.settings.model_deadline_ms);
        let mut calls = Vec::new();
        let mut digests = Vec::new();
        for (index, lane) in self.lanes.iter().enumerate() {
            if lane.run != run {
                continue;
            }
            let Some(view) = &views[index] else { continue };
            let seat = &self.seats[lane.seat];
            match &seat.driver {
                HeatDriver::Baseline(rule) => {
                    digests.push(json!({
                        "arena": lane.id,
                        "observation": sha256_hex(&serde_json::to_vec(view.observation).unwrap_or_default()),
                    }));
                    calls.push((
                        index,
                        Pending::Scripted(rule.decide(&lane.marks, self.settings.steps_per_turn)),
                    ));
                }
                HeatDriver::Prompt(prompt) => {
                    let observation =
                        observation_text(&self.settings, self.stage, turn, lane, view);
                    digests.push(json!({
                        "arena": lane.id,
                        "observation": sha256_hex(observation.as_bytes()),
                    }));
                    let request = PromptRequest {
                        match_id: self.match_id.clone(),
                        seat_id: seat.seat_id.clone(),
                        stage: self.stage,
                        run,
                        turn,
                        prompt: prompt.clone(),
                        observation,
                        deadline,
                    };
                    let (tx, rx) = mpsc::sync_channel(1);
                    let call = self.model.call(request);
                    let task = self.runtime.spawn(async move {
                        let _ = tx.send(call.await);
                    });
                    calls.push((index, Pending::Model { answer: rx, task }));
                }
            }
        }
        let effect_step = self.settings.schedule().effect_step(step);
        out.frames.push(
            Draft::new(
                Kind::TurnOpened,
                &json!({
                    "run": run,
                    "turn": turn,
                    "opened_step": step,
                    "effect_step": effect_step,
                    "deadline_ms": self.settings.model_deadline_ms,
                    "observations": digests,
                }),
            )
            .stage(self.stage)
            .turn(turn)
            .step(step),
        );
        self.pending.insert(
            run,
            GroupTurn {
                turn,
                opened_step: step,
                effect_step,
                opened_at,
                calls,
            },
        );
    }

    /// Rules 3 to 5 of the turn loop, and the automatic void-turn rule, for one run group.
    fn resolve_turn(&mut self, run: u32, group: GroupTurn, step: u32, out: &mut Outbox) {
        let deadline = group.opened_at + Duration::from_millis(self.settings.model_deadline_ms);
        let mut verdicts = Vec::with_capacity(group.calls.len());
        for (lane, pending) in group.calls {
            match pending {
                Pending::Scripted(actions) => verdicts.push((
                    lane,
                    None,
                    Verdict::Accepted {
                        actions,
                        memo: String::new(),
                        say: String::new(),
                    },
                )),
                Pending::Model { answer, task } => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    let outcome = answer.recv_timeout(left).ok();
                    // Past the deadline the call is dropped, and with it the connection.
                    task.abort();
                    let verdict = judge(outcome.as_ref(), self.settings.model_deadline_ms);
                    verdicts.push((lane, outcome, verdict));
                }
            }
        }
        let void = verdicts.iter().find_map(|(_, _, verdict)| match verdict {
            Verdict::EndpointFailed(detail) => Some(detail.clone()),
            _ => None,
        });

        for (lane_index, outcome, verdict) in &verdicts {
            let lane = &self.lanes[*lane_index];
            let seat = &self.seats[lane.seat];
            let visibility = Visibility::Seat(seat.seat_id.clone());
            if let Some(outcome) = outcome {
                out.frames.push(
                    Draft::new(
                        Kind::ModelCall,
                        &json!({
                            "seat": seat.seat_id,
                            "arena": lane.id,
                            "run": run,
                            "turn": group.turn,
                            "call": outcome,
                        }),
                    )
                    .visibility(visibility.clone())
                    .stage(self.stage)
                    .turn(group.turn)
                    .step(step),
                );
            }
            let (status, actions, reason) = match verdict {
                Verdict::Accepted { actions, .. } => ("accepted", actions.clone(), None),
                Verdict::Rejected(reason) => ("rejected", Vec::new(), Some(reason.clone())),
                Verdict::Late(reason) => ("late", Vec::new(), Some(reason.clone())),
                Verdict::EndpointFailed(reason) => {
                    ("endpoint_failed", Vec::new(), Some(reason.clone()))
                }
            };
            out.frames.push(
                Draft::new(
                    Kind::Decision,
                    &json!({
                        "seat": seat.seat_id,
                        "arena": lane.id,
                        "run": run,
                        "turn": group.turn,
                        "opened_step": group.opened_step,
                        "status": status,
                        "void": void.is_some(),
                        "actions": actions,
                        "memo": match verdict { Verdict::Accepted { memo, .. } => Some(memo), _ => None },
                        "reason": reason,
                        "effective_step": (void.is_none() && status == "accepted").then_some(step),
                    }),
                )
                .visibility(visibility)
                .stage(self.stage)
                .turn(group.turn)
                .step(step),
            );
        }

        if let Some(detail) = void {
            let text = format!(
                "Turn {} of run {run} is void: the model endpoint failed ({detail}). No new decision takes effect for any seat in run {run}; standing decisions continue.",
                group.turn
            );
            out.frames.push(
                Draft::new(
                    Kind::Ruling,
                    &json!({"ruling": "void_turn", "run": run, "turn": group.turn, "cause": detail, "text": text}),
                )
                .stage(self.stage)
                .turn(group.turn)
                .step(step),
            );
            out.events
                .push(self.event(step, LiveEventKind::Ruling, text));
            return;
        }

        for (lane_index, outcome, verdict) in verdicts {
            let latency_ms = outcome.as_ref().map(|outcome| outcome.latency_ms);
            let raw = outcome.as_ref().and_then(|outcome| outcome.content.clone());
            let lane = &mut self.lanes[lane_index];
            let seat = &self.seats[lane.seat];
            let is_baseline = matches!(seat.driver, HeatDriver::Baseline(_));
            let mut decision = DecisionData {
                turn: group.turn,
                run,
                actions: Vec::new(),
                say: None,
                effective_step: None,
                latency_ms,
                reason: None,
                memo: Some(None),
                raw: Some(raw),
            };
            let (kind, text) = match verdict {
                Verdict::Accepted { actions, memo, say } => {
                    lane.counts.accepted += 1;
                    apply(lane, &actions);
                    if !is_baseline {
                        lane.memo = memo.clone();
                    }
                    let summary = if actions.is_empty() {
                        "no change".to_string()
                    } else {
                        actions
                            .iter()
                            .map(Action::describe)
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    // What the model said travels in `decision.say`, where a client shows it as
                    // a quotation; repeating it here would print it twice.
                    let text = format!("{} run {run}: {summary}", seat.name);
                    decision.actions = actions;
                    decision.say = (!say.is_empty()).then_some(say);
                    decision.effective_step = Some(step);
                    decision.memo = Some((!is_baseline).then_some(memo));
                    (LiveEventKind::Decision, text)
                }
                Verdict::Rejected(reason) => {
                    lane.counts.rejected += 1;
                    let text = format!(
                        "{} run {run}: answer refused ({reason}); the previous decision stands",
                        seat.name
                    );
                    decision.reason = Some(reason);
                    (LiveEventKind::Rejected, text)
                }
                Verdict::Late(reason) => {
                    lane.counts.late += 1;
                    let text = format!(
                        "{} run {run}: no answer in time; the previous decision stands",
                        seat.name
                    );
                    decision.reason = Some(reason);
                    (LiveEventKind::Late, text)
                }
                Verdict::EndpointFailed(_) => unreachable!("a failure voids the turn above"),
            };
            if is_baseline {
                // Baselines are scripts; their decisions are in the record, not the event list.
                continue;
            }
            out.events.push(EventDraft {
                seat_id: Some(seat.seat_id.clone()),
                arena_id: Some(lane.id.clone()),
                decision: Some(decision),
                ..self.event(step, kind, text)
            });
        }
    }

    fn abort_pending(&mut self) {
        for (_, group) in std::mem::take(&mut self.pending) {
            for (_, pending) in group.calls {
                if let Pending::Model { task, .. } = pending {
                    task.abort();
                }
            }
        }
    }

    fn results(&self, outcomes: &[LaneOutcome]) -> Vec<SeatRuns> {
        let mut seats: Vec<SeatRuns> = self
            .seats
            .iter()
            .map(|seat| SeatRuns {
                seat_id: seat.seat_id.clone(),
                runs: Vec::new(),
            })
            .collect();
        for (lane, outcome) in self.lanes.iter().zip(outcomes) {
            seats[lane.seat]
                .runs
                .push(run_result(&lane.id, lane.run, lane.counts, outcome));
        }
        seats
    }
}

/// A finished arena as a `RunResult`. A failed arena has no result: its return is 0 and it is
/// left out of the seat's mean.
pub fn run_result(
    arena_id: &str,
    run: u32,
    counts: DecisionCounts,
    outcome: &LaneOutcome,
) -> RunResult {
    let start_equity = outcome
        .report
        .as_ref()
        .map(|report| report.info.start_equity)
        .or(outcome.info.as_ref().map(|info| info.start_equity))
        .unwrap_or(0.0);
    match (&outcome.report, outcome.status) {
        (Some(report), status) if status != ArenaStatus::Failed => RunResult {
            arena_id: arena_id.into(),
            run,
            status,
            start_equity,
            final_equity: report.final_equity,
            return_: if start_equity > 0.0 {
                report.final_equity / start_equity - 1.0
            } else {
                0.0
            },
            max_drawdown: report.max_drawdown,
            fills: report.fills,
            decisions: counts,
            audit_failures: report.audit.failures.clone(),
        },
        _ => RunResult {
            arena_id: arena_id.into(),
            run,
            status: ArenaStatus::Failed,
            start_equity,
            final_equity: start_equity,
            return_: 0.0,
            max_drawdown: 0.0,
            fills: 0,
            decisions: counts,
            audit_failures: Vec::new(),
        },
    }
}

/// How a call counts. Only the endpoint's own failure voids a turn; a slow, refused or invalid
/// answer is the seat's own result.
fn judge(outcome: Option<&CallOutcome>, deadline_ms: u64) -> Verdict {
    let Some(outcome) = outcome else {
        return Verdict::Late(format!("no answer within {deadline_ms} ms"));
    };
    let detail = || outcome.detail.clone().unwrap_or_default();
    match outcome.status {
        CallStatus::Late => Verdict::Late(detail()),
        CallStatus::EndpointFailed => Verdict::EndpointFailed(detail()),
        CallStatus::Refused | CallStatus::CutOff => Verdict::Rejected(detail()),
        CallStatus::Answered => match validate(outcome.content.as_deref().unwrap_or_default()) {
            Ok(answer) => Verdict::Accepted {
                actions: answer.actions,
                memo: answer.memo,
                say: answer.say,
            },
            Err(reason) => Verdict::Rejected(reason),
        },
    }
}

/// A valid answer replaces the standing decision ("How a decision becomes orders").
fn apply(lane: &mut FpLane, actions: &[Action]) {
    for action in actions {
        match *action {
            Action::Target { position, urgency } => lane.target = Some((position, urgency)),
            Action::Quote {
                bid_bps,
                ask_bps,
                size,
            } => lane.once.push(Intent::Quote {
                bid_bps,
                ask_bps,
                size,
            }),
            Action::CancelAll => lane.once.insert(0, Intent::CancelAll),
        }
    }
}

/// This step's orders from the standing decision: one-off intents once, the target every step.
fn standing_orders(lane: &mut FpLane) -> Orders {
    let mut intents: Vec<Intent> = std::mem::take(&mut lane.once);
    if let Some((position, urgency)) = lane.target {
        intents.push(Intent::Target {
            position,
            urgency: urgency.to_proto(),
        });
    }
    Orders { intents }
}

impl Referee for FpReferee {
    fn plan(
        &mut self,
        step: u32,
        views: &[Option<LaneView<'_>>],
        out: &mut Outbox,
    ) -> Vec<LaneCommand> {
        let history = history_len(&self.settings);
        for (lane, view) in self.lanes.iter_mut().zip(views) {
            if let Some(view) = view {
                lane.marks.push_front(view.observation.market.mark);
                lane.marks.truncate(history);
                let start = *lane.start_equity.get_or_insert(view.info.start_equity);
                lane.peak_equity = lane
                    .peak_equity
                    .max(view.observation.account.equity)
                    .max(start);
            }
        }
        let schedule = self.settings.schedule();
        for run in 1..=self.settings.runs {
            if self
                .pending
                .get(&run)
                .is_some_and(|group| group.effect_step == step)
            {
                let group = self.pending.remove(&run).expect("checked above");
                self.resolve_turn(run, group, step, out);
            }
            if let Some(turn) = schedule.opens(run, step) {
                self.open_turn(run, turn, step, views, out);
            }
        }
        self.lanes
            .iter_mut()
            .zip(views)
            .map(|(lane, view)| LaneCommand {
                orders: if view.is_some() {
                    standing_orders(lane)
                } else {
                    Orders::default()
                },
                end: None,
            })
            .collect()
    }

    fn leaderboard(&self, latest: &[Option<&Observation>]) -> Vec<LeaderRow> {
        leaderboard(&self.seats, &self.lanes, latest)
    }

    fn turn(&self, step: u32) -> Option<u32> {
        Some(self.settings.schedule().turn_at(step))
    }
}

fn leaderboard(
    seats: &[HeatSeat],
    lanes: &[FpLane],
    latest: &[Option<&Observation>],
) -> Vec<LeaderRow> {
    let mut rows: Vec<LeaderRow> = seats
        .iter()
        .enumerate()
        .map(|(seat_index, seat)| {
            let returns: Vec<f64> = lanes
                .iter()
                .zip(latest)
                .filter(|(lane, _)| lane.seat == seat_index)
                .filter_map(|(lane, observation)| {
                    let start = lane.start_equity.filter(|start| *start > 0.0)?;
                    Some(observation.as_ref()?.account.equity / start - 1.0)
                })
                .collect();
            let (mean, spread) = mean_and_spread(&returns);
            LeaderRow {
                seat_id: seat.seat_id.clone(),
                rank: None,
                ranked: matches!(seat.driver, HeatDriver::Prompt(_)),
                value: mean,
                spread: Some(spread),
                knockouts: 0,
            }
        })
        .collect();
    let ranked: Vec<usize> = (0..rows.len()).filter(|i| rows[*i].ranked).collect();
    let values: Vec<f64> = ranked.iter().map(|i| rows[*i].value).collect();
    for (position, rank) in competition_ranks(&values).into_iter().enumerate() {
        rows[ranked[position]].rank = Some(rank);
    }
    rows.sort_by(|a, b| {
        b.ranked
            .cmp(&a.ranked)
            .then(a.rank.unwrap_or(u32::MAX).cmp(&b.rank.unwrap_or(u32::MAX)))
            .then(b.value.total_cmp(&a.value))
    });
    rows
}

fn mean_and_spread(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let max = values.iter().cloned().fold(f64::MIN, f64::max);
    let min = values.iter().cloned().fold(f64::MAX, f64::min);
    (mean, max - min)
}

/// The turn's observation as the model reads it ("What the model is given each turn").
fn observation_text(
    settings: &FpSettings,
    stage: u32,
    turn: u32,
    lane: &FpLane,
    view: &LaneView<'_>,
) -> String {
    let market = &view.observation.market;
    let account = &view.observation.account;
    let info = view.info;
    let max = info.max_position;
    let mut text = String::new();
    let _ = writeln!(
        text,
        "Clock: heat {} of {}, turn {turn} of {}, {} turns left after this one. A turn is {} steps of {} ms; this answer takes effect {} steps after the turn opened.",
        stage + 1,
        settings.heats,
        settings.turns,
        settings.turns - turn,
        settings.steps_per_turn,
        settings.step_ms,
        settings.think_steps,
    );
    let _ = writeln!(
        text,
        "Market ({}): mark {:.4}, index {:.4}, best bid {:.4} for {:.4}, best ask {:.4} for {:.4}.",
        info.instrument,
        market.mark,
        market.index,
        market.bid,
        market.bid_size,
        market.ask,
        market.ask_size,
    );
    let horizon = |steps: usize| match (lane.marks.front(), lane.marks.get(steps)) {
        (Some(now), Some(before)) if *before > 0.0 => {
            format!("{:+.3}%", (now / before - 1.0) * 100.0)
        }
        _ => "n/a".into(),
    };
    let k = settings.steps_per_turn as usize;
    let _ = writeln!(
        text,
        "Returns of the mark: last step {}, last turn ({k} steps) {}, last 5 turns {}.",
        horizon(1),
        horizon(k),
        horizon(5 * k),
    );
    let fraction = if max > 0.0 {
        account.position / max
    } else {
        0.0
    };
    let _ = writeln!(
        text,
        "Account: position {:+.4} ({:+.2} of the maximum), account value {:.2}, unrealised profit {:+.2}, starting value {:.2}.",
        account.position, fraction, account.equity, account.unrealized_pnl, info.start_equity,
    );
    if account.resting.is_empty() {
        let _ = writeln!(text, "Resting orders: none.");
    } else {
        let orders: Vec<String> = account
            .resting
            .iter()
            .map(|order| {
                let side = match order.side {
                    botshot_proto::arena::Side::Bid => "bid",
                    botshot_proto::arena::Side::Ask => "ask",
                };
                format!("{side} {:.4} at {:.4}", order.size, order.price)
            })
            .collect();
        let _ = writeln!(text, "Resting orders: {}.", orders.join("; "));
    }
    let drawdown = if lane.peak_equity > 0.0 {
        (1.0 - account.equity / lane.peak_equity).max(0.0) * 100.0
    } else {
        0.0
    };
    let _ = writeln!(
        text,
        "Limits: maximum position {max:.4} either way; room to buy {:.4}, room to sell {:.4}. Drawdown from the high so far {drawdown:.2}%. This market reports no drawdown limit.",
        (max - account.position).max(0.0),
        (max + account.position).max(0.0),
    );
    let memo = if lane.memo.is_empty() {
        "(empty)"
    } else {
        lane.memo.as_str()
    };
    let _ = write!(text, "Memo from your last turn: {memo}");
    text
}

/// How a seat takes part in a heat's scoring.
#[derive(Debug, Clone, PartialEq)]
pub enum SeatClass {
    /// A player's prompt, ranked.
    Ranked,
    /// A prompt byte-identical to one another seat posted earlier: no points.
    Duplicate {
        of: String,
    },
    Baseline,
    /// No prompt for this heat.
    SatOut,
}

#[derive(Debug, Clone)]
pub struct ScoreInput {
    pub seat_id: String,
    pub class: SeatClass,
    pub runs: Vec<RunResult>,
}

/// Scores a heat ("Scoring"): a run's return; a run that fails the simulator's audit takes the
/// worst result of the heat; the seat's mean and spread; points by rank with ties sharing;
/// rows best first with unranked seats and baselines after.
pub fn score_heat(inputs: Vec<ScoreInput>) -> Vec<StageRow> {
    let worst = inputs
        .iter()
        .flat_map(|input| &input.runs)
        .filter(|run| run.status != ArenaStatus::Failed)
        .map(|run| run.return_)
        .fold(None, |worst: Option<f64>, value| {
            Some(worst.map_or(value, |worst| worst.min(value)))
        });
    let mut rows: Vec<(StageRow, SeatClass)> = inputs
        .into_iter()
        .map(|input| {
            let mut notes = Vec::new();
            let mut runs = input.runs;
            for run in &mut runs {
                if run.status != ArenaStatus::Failed && !run.audit_failures.is_empty() {
                    run.return_ = worst.unwrap_or(run.return_).min(run.return_);
                    notes.push(format!(
                        "run {} broke the simulator's audit and scores the heat's worst result",
                        run.run
                    ));
                }
                if run.status == ArenaStatus::Failed {
                    notes.push(format!("run {} failed and has no result", run.run));
                }
            }
            let returns: Vec<f64> = runs
                .iter()
                .filter(|run| run.status != ArenaStatus::Failed)
                .map(|run| run.return_)
                .collect();
            let (mean, spread) = mean_and_spread(&returns);
            match &input.class {
                SeatClass::Duplicate { of } => notes.insert(
                    0,
                    format!("identical to a prompt {of} posted earlier: no points"),
                ),
                SeatClass::SatOut => notes.insert(0, "sat out: no prompt".into()),
                SeatClass::Baseline => notes.insert(0, "baseline: not ranked".into()),
                SeatClass::Ranked if returns.is_empty() && !runs.is_empty() => {
                    notes.insert(0, "no run has a result: not ranked".into())
                }
                SeatClass::Ranked => {}
            }
            let ranked = input.class == SeatClass::Ranked && !returns.is_empty();
            (
                StageRow {
                    seat_id: input.seat_id,
                    rank: None,
                    ranked,
                    points: 0.0,
                    mean_return: mean,
                    spread,
                    runs,
                    note: (!notes.is_empty()).then(|| notes.join("; ")),
                },
                input.class,
            )
        })
        .collect();

    let ranked: Vec<usize> = (0..rows.len()).filter(|i| rows[*i].0.ranked).collect();
    let field = ranked.len() as f64;
    let means: Vec<f64> = ranked.iter().map(|i| rows[*i].0.mean_return).collect();
    let ranks = competition_ranks(&means);
    for (position, rank) in ranks.iter().enumerate() {
        let tied = ranks.iter().filter(|other| *other == rank).count() as f64;
        let row = &mut rows[ranked[position]].0;
        row.rank = Some(*rank);
        // Places rank..rank+tied-1 are worth field, field-1, ...; tied seats share them evenly.
        row.points = field - f64::from(*rank) + 1.0 - (tied - 1.0) / 2.0;
    }
    rows.sort_by(|(a, a_class), (b, b_class)| {
        let order = |row: &StageRow, class: &SeatClass| match (row.ranked, class) {
            (true, _) => 0,
            (false, SeatClass::Baseline) => 2,
            (false, _) => 1,
        };
        order(a, a_class)
            .cmp(&order(b, b_class))
            .then(a.rank.unwrap_or(u32::MAX).cmp(&b.rank.unwrap_or(u32::MAX)))
            .then(b.mean_return.total_cmp(&a.mean_return))
    });
    rows.into_iter().map(|(row, _)| row).collect()
}

/// Match standings: points over heats, total return breaking ties. `players` are the seats
/// that are ranked; any other seat that appears in results is listed after them, unranked.
pub fn standings(players: &[String], others: &[String], results: &[StageResult]) -> Vec<Standing> {
    let total = |seat: &str| {
        results
            .iter()
            .flat_map(|result| &result.rows)
            .filter(|row| row.seat_id == seat)
            .fold((0.0, 0.0), |(points, total), row| {
                let has_result = row.runs.iter().any(|run| run.status != ArenaStatus::Failed);
                (
                    points + row.points,
                    total + if has_result { row.mean_return } else { 0.0 },
                )
            })
    };
    let keys: Vec<(f64, f64)> = players.iter().map(|seat| total(seat)).collect();
    let ranks = competition_ranks_by(&keys);
    let mut out: Vec<Standing> = players
        .iter()
        .zip(&keys)
        .zip(&ranks)
        .map(|((seat, (points, total_return)), rank)| Standing {
            seat_id: seat.clone(),
            rank: Some(*rank),
            ranked: true,
            points: *points,
            total_return: *total_return,
            eliminated: false,
        })
        .collect();
    out.sort_by_key(|standing| standing.rank);
    for seat in others {
        let (points, total_return) = total(seat);
        out.push(Standing {
            seat_id: seat.clone(),
            rank: None,
            ranked: false,
            points,
            total_return,
            eliminated: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(run: u32, return_: f64) -> RunResult {
        RunResult {
            arena_id: format!("a{run}"),
            run,
            status: ArenaStatus::Done,
            start_equity: 1000.0,
            final_equity: 1000.0 * (1.0 + return_),
            return_,
            max_drawdown: 0.0,
            fills: 0,
            decisions: DecisionCounts::default(),
            audit_failures: vec![],
        }
    }

    fn input(seat: &str, class: SeatClass, returns: &[f64]) -> ScoreInput {
        ScoreInput {
            seat_id: seat.into(),
            class,
            runs: returns
                .iter()
                .enumerate()
                .map(|(i, r)| run(i as u32 + 1, *r))
                .collect(),
        }
    }

    fn row<'a>(rows: &'a [StageRow], seat: &str) -> &'a StageRow {
        rows.iter().find(|row| row.seat_id == seat).unwrap()
    }

    #[test]
    fn points_go_by_rank_and_ties_share_them() {
        let rows = score_heat(vec![
            input("a", SeatClass::Ranked, &[0.02, 0.04]),
            input("b", SeatClass::Ranked, &[0.01, 0.01]),
            input("c", SeatClass::Ranked, &[0.0, 0.02]),
            input("d", SeatClass::Ranked, &[-0.05, 0.01]),
        ]);
        assert_eq!(
            rows.iter().map(|r| r.seat_id.as_str()).collect::<Vec<_>>(),
            vec!["a", "b", "c", "d"]
        );
        assert_eq!(row(&rows, "a").rank, Some(1));
        assert_eq!(row(&rows, "a").points, 4.0);
        // b and c both average 0.01: they share places 2 and 3, worth 3 and 2.
        assert_eq!(row(&rows, "b").rank, Some(2));
        assert_eq!(row(&rows, "c").rank, Some(2));
        assert_eq!(row(&rows, "b").points, 2.5);
        assert_eq!(row(&rows, "c").points, 2.5);
        assert_eq!(row(&rows, "d").rank, Some(4));
        assert_eq!(row(&rows, "d").points, 1.0);
        assert!((row(&rows, "d").spread - 0.06).abs() < 1e-12);
        assert!((row(&rows, "a").mean_return - 0.03).abs() < 1e-12);
    }

    #[test]
    fn duplicates_sat_out_and_baselines_earn_nothing_and_come_last() {
        let rows = score_heat(vec![
            input("base", SeatClass::Baseline, &[0.5]),
            input("copy", SeatClass::Duplicate { of: "a".into() }, &[0.9]),
            input("a", SeatClass::Ranked, &[0.1]),
            input("idle", SeatClass::SatOut, &[]),
            input("b", SeatClass::Ranked, &[0.2]),
        ]);
        let order: Vec<&str> = rows.iter().map(|r| r.seat_id.as_str()).collect();
        assert_eq!(order, vec!["b", "a", "copy", "idle", "base"]);
        assert_eq!(row(&rows, "b").points, 2.0);
        assert_eq!(row(&rows, "a").points, 1.0);
        for seat in ["copy", "idle", "base"] {
            let row = row(&rows, seat);
            assert_eq!(row.points, 0.0, "{seat}");
            assert_eq!(row.rank, None, "{seat}");
            assert!(!row.ranked, "{seat}");
        }
        assert!(
            row(&rows, "copy")
                .note
                .as_ref()
                .unwrap()
                .contains("identical to a prompt a")
        );
        assert_eq!(
            row(&rows, "idle").note.as_deref(),
            Some("sat out: no prompt")
        );
    }

    #[test]
    fn a_run_that_breaks_its_audit_scores_the_worst_result_of_the_heat() {
        let mut cheat = input("cheat", SeatClass::Ranked, &[0.3, 0.1]);
        cheat.runs[0].audit_failures = vec!["position over the mandate".into()];
        let rows = score_heat(vec![
            cheat,
            input("a", SeatClass::Ranked, &[-0.04, 0.02]),
            input("base", SeatClass::Baseline, &[-0.01]),
        ]);
        let cheat = row(&rows, "cheat");
        assert_eq!(cheat.runs[0].return_, -0.04);
        assert!((cheat.mean_return - 0.03).abs() < 1e-12);
        assert!(
            cheat
                .note
                .as_ref()
                .unwrap()
                .contains("run 1 broke the simulator's audit")
        );
    }

    #[test]
    fn a_failed_run_is_left_out_of_the_mean() {
        let mut seat = input("a", SeatClass::Ranked, &[0.1, 0.5]);
        seat.runs[1].status = ArenaStatus::Failed;
        let mut gone = input("b", SeatClass::Ranked, &[0.2]);
        gone.runs[0].status = ArenaStatus::Failed;
        let rows = score_heat(vec![seat, gone]);
        assert!((row(&rows, "a").mean_return - 0.1).abs() < 1e-12);
        assert_eq!(row(&rows, "a").points, 1.0, "the only ranked seat");
        assert!(!row(&rows, "b").ranked);
        assert!(
            row(&rows, "b")
                .note
                .as_ref()
                .unwrap()
                .contains("no run has a result")
        );
    }

    fn result(stage: u32, rows: Vec<StageRow>) -> StageResult {
        StageResult {
            stage,
            label: format!("Heat {}", stage + 1),
            scenario: "trend".into(),
            seed: "0".into(),
            rows,
            pairings: vec![],
            record_head: crate::api::RecordHead {
                seq: 0,
                hash: String::new(),
            },
            ended_at: String::new(),
        }
    }

    #[test]
    fn standings_sum_points_and_break_ties_on_total_return() {
        let heat1 = score_heat(vec![
            input("a", SeatClass::Ranked, &[0.05]),
            input("b", SeatClass::Ranked, &[0.01]),
            input("c", SeatClass::Ranked, &[-0.02]),
            input("base", SeatClass::Baseline, &[0.0]),
        ]);
        let heat2 = score_heat(vec![
            input("a", SeatClass::Ranked, &[-0.01]),
            input("b", SeatClass::Ranked, &[0.02]),
            input("c", SeatClass::Ranked, &[-0.03]),
            input("base", SeatClass::Baseline, &[0.0]),
        ]);
        // a: 3 + 2 = 5 points, total 0.04. b: 2 + 3 = 5 points, total 0.03. c: 2 points.
        let table = standings(
            &["a".into(), "b".into(), "c".into()],
            &["base".into()],
            &[result(0, heat1), result(1, heat2)],
        );
        let order: Vec<(&str, Option<u32>)> =
            table.iter().map(|s| (s.seat_id.as_str(), s.rank)).collect();
        assert_eq!(
            order,
            vec![
                ("a", Some(1)),
                ("b", Some(2)),
                ("c", Some(3)),
                ("base", None)
            ]
        );
        assert_eq!(table[0].points, 5.0);
        assert!((table[0].total_return - 0.04).abs() < 1e-12);
        assert!(!table[3].ranked);
    }

    #[test]
    fn exactly_level_seats_share_a_standing() {
        let heat = score_heat(vec![
            input("a", SeatClass::Ranked, &[0.01]),
            input("b", SeatClass::Ranked, &[0.01]),
        ]);
        let table = standings(&["a".into(), "b".into()], &[], &[result(0, heat)]);
        assert_eq!(table[0].rank, Some(1));
        assert_eq!(table[1].rank, Some(1));
    }

    #[test]
    fn a_decision_becomes_orders_as_the_table_says() {
        let settings_for_lane = FpSettings {
            heats: 1,
            max_seats: 2,
            prompt_cap_bytes: 700,
            baselines: false,
            model: ModelKind::Test,
            model_deadline_ms: 10,
            market: MarketKind::Practice,
            scenarios: vec!["trend".into()],
            runs: 1,
            seed: String::new(),
            turns: 1,
            steps_per_turn: 4,
            step_ms: 10,
            think_steps: 1,
            stagger_steps: 0,
        };
        let mut lane = FpLane::new(0, 1, "x".into(), &settings_for_lane);
        use botshot_models::answer::Urgency as U;
        apply(
            &mut lane,
            &[
                Action::Target {
                    position: 0.6,
                    urgency: U::Normal,
                },
                Action::Quote {
                    bid_bps: 8.0,
                    ask_bps: 12.0,
                    size: 0.1,
                },
                Action::CancelAll,
            ],
        );
        let target = Intent::Target {
            position: 0.6,
            urgency: botshot_proto::arena::Urgency::Normal,
        };
        // At the step it takes effect: cancel first, then the quote once, then the target.
        assert_eq!(
            standing_orders(&mut lane).intents,
            vec![
                Intent::CancelAll,
                Intent::Quote {
                    bid_bps: 8.0,
                    ask_bps: 12.0,
                    size: 0.1
                },
                target
            ]
        );
        // On later steps only the target is re-sent.
        assert_eq!(standing_orders(&mut lane).intents, vec![target]);
        // An empty answer changes nothing; an answer without a target keeps it.
        apply(&mut lane, &[]);
        assert_eq!(standing_orders(&mut lane).intents, vec![target]);
        apply(&mut lane, &[Action::CancelAll]);
        assert_eq!(
            standing_orders(&mut lane).intents,
            vec![Intent::CancelAll, target]
        );
    }

    #[test]
    fn baselines_follow_or_fade_the_last_turn() {
        let marks: VecDeque<f64> = [101.0, 100.5, 100.0].into_iter().collect();
        let target = |actions: Vec<Action>| match actions.first() {
            Some(Action::Target { position, .. }) => Some(*position),
            _ => None,
        };
        assert_eq!(target(Baseline::Follow.decide(&marks, 2)), Some(0.5));
        assert_eq!(target(Baseline::Fade.decide(&marks, 2)), Some(-0.5));
        assert_eq!(target(Baseline::Idle.decide(&marks, 2)), None);
        assert_eq!(
            target(Baseline::Follow.decide(&marks, 5)),
            None,
            "no history yet"
        );
    }

    #[test]
    fn judging_separates_the_seats_fault_from_the_platforms() {
        let outcome = |status, content: Option<&str>| CallOutcome {
            model: ModelKind::Configured,
            status,
            http_status: Some(200),
            request: String::new(),
            response: None,
            content: content.map(str::to_string),
            usage: None,
            latency_ms: 5,
            detail: Some("detail".into()),
        };
        assert!(matches!(judge(None, 100), Verdict::Late(_)));
        assert!(matches!(
            judge(Some(&outcome(CallStatus::EndpointFailed, None)), 100),
            Verdict::EndpointFailed(_)
        ));
        assert!(matches!(
            judge(Some(&outcome(CallStatus::Refused, None)), 100),
            Verdict::Rejected(_)
        ));
        assert!(matches!(
            judge(Some(&outcome(CallStatus::CutOff, Some("{"))), 100),
            Verdict::Rejected(_)
        ));
        assert!(matches!(
            judge(
                Some(&outcome(CallStatus::Answered, Some("{\"actions\":5}"))),
                100
            ),
            Verdict::Rejected(_)
        ));
        assert!(matches!(
            judge(
                Some(&outcome(CallStatus::Answered, Some("{\"actions\":[]}"))),
                100
            ),
            Verdict::Accepted { .. }
        ));
    }
}
