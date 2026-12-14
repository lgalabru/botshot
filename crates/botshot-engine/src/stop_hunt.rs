//! Stop Hunt, the alpha (`docs/games/stop-hunt.md`): Trader models against a scripted market,
//! one against one in a single-elimination bracket. No Hunters yet.
//!
//! A round is a stage and every pairing in it runs at once. A pairing is two legs with the two
//! market seeds swapped, a break between them, and a sudden-death leg if it is still level. Both
//! Traders start each leg in the same leveraged position and decide every step.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant, SystemTime};

use botshot_proto::arena::{
    ArenaFactory, ArenaSpec, MarketKind, Observation, Orders, StartPosition,
};
use botshot_proto::policy::{PolicyError, TRADER_OBSERVATION_LEN, TraderAction, TraderPolicy};
use botshot_record::{Draft, Kind};
use serde_json::{Value, json};

use crate::api::{
    ArenaStatus, Bracket, BracketRound, DecidedBy, EntryKind, GameId, GameInfo, LeaderRow, Leg,
    LegResult, LiveEventKind, Pairing, Preset, SettingField, Settings, Standing,
};
use crate::catalog::{Registry, market_id, market_label, parse_market};
use crate::segment::{
    Control, Env, EventDraft, LaneCommand, LaneOutcome, LanePlan, LanePolicy, LaneView, Outbox,
    Referee, SegmentEnd, SegmentPlan, SegmentStart, run_segment,
};
use crate::settings::{self, Read, choice, field};
use crate::trader::{action_orders, below_minimum};
use crate::util::{SplitMix, competition_ranks, derive_seed, iso};

pub const STAGE_LABEL: &str = "Round";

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
    let mut scenario_choices = Vec::new();
    for (market, scenario) in registry.all_scenarios() {
        if !scenario.has_margin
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
    let default_scenario = registry
        .scenarios(default_market)
        .iter()
        .find(|scenario| scenario.has_margin)
        .map(|scenario| scenario.id.clone())
        .unwrap_or_else(|| "squeeze".into());
    if !scenario_choices
        .iter()
        .any(|existing| existing.value == default_scenario)
    {
        // The default must be a valid value even when no market offers it yet; `lock` then
        // explains what is missing.
        scenario_choices.push(choice(
            &default_scenario,
            &default_scenario,
            Some("not offered by any registered market".into()),
            false,
        ));
    }
    let sides = vec![
        choice("long", "Long", None, true),
        choice("short", "Short", None, true),
    ];
    vec![
        field("max_seats", "Seats", "Bracket", "The most seats in the bracket, players and built-in traders together. A bracket that is not a power of two is filled with byes.")
            .int(2, 64, 16, None),
        field("house_choice", "Built-in traders for players", "Bracket", "Let a player pick a built-in trader instead of uploading a model.")
            .boolean(false),
        field("market", "Market", "Market", "Which simulator runs the worlds.")
            .choice(market_choices, market_id(default_market)),
        field("scenario", "Scenario", "Market", "The scenario every leg runs. Stop Hunt uses scenarios with margin and liquidation.")
            .choice(scenario_choices, &default_scenario),
        field("seed", "Seed", "Market", "Leave empty to draw each round's seed and the bracket at random when locked. Any text makes them repeat, for tests and rehearsals.")
            .text(""),
        field("steps_per_leg", "Steps per leg", "Clock", "How many steps one leg runs. Traders decide every step.")
            .int(10, 5000, 360, None),
        field("step_ms", "Step period", "Clock", "Show-clock time each step is held for.")
            .int(5, 60_000, 500, Some("ms")),
        field("break_ms", "Break", "Clock", "The pause between the first and second leg.")
            .int(0, 600_000, 60_000, Some("ms")),
        field("decision_deadline_ms", "Decision deadline", "Clock", "How long a Trader has to decide each step. On a timeout its last target stands.")
            .int(1, 10_000, 100, Some("ms")),
        field("leverage", "Starting leverage", "Position", "Both Traders start each leg holding a position this many times their account value.")
            .float(1.0, 50.0, 0.5, 5.0, Some("×")),
        field("start_side", "Starting side", "Position", "The direction of the starting position.")
            .choice(sides, "long"),
        field("min_exposure", "Minimum exposure", "Position", "A Trader holding less than this share of its starting position pays the exposure charge each step.")
            .float(0.0, 1.0, 0.05, 0.25, None),
        field("exposure_charge_bps", "Exposure charge", "Position", "What a step under the minimum exposure costs, in basis points of the starting account value. Taken from the score, not the account.")
            .float(0.0, 100.0, 0.1, 1.0, Some("bps per step")),
    ]
}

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
            "Legs of 360 steps held 0.5 s (3 minutes), a one-minute break, a 100 ms decision deadline, 5× leverage.",
            json!({
                "max_seats": 16, "steps_per_leg": 360, "step_ms": 500, "break_ms": 60000,
                "decision_deadline_ms": 100, "leverage": 5.0, "start_side": "long",
                "min_exposure": 0.25, "exposure_charge_bps": 1.0,
            }),
        ),
        preset(
            "rehearsal",
            "Short rehearsal",
            "Legs of 120 steps at 250 ms (30 seconds) with a 10-second break: long enough to watch uploaded models play.",
            json!({
                "max_seats": 16, "steps_per_leg": 120, "step_ms": 250, "break_ms": 10000,
                "decision_deadline_ms": 100, "leverage": 5.0, "start_side": "long",
                "min_exposure": 0.25, "exposure_charge_bps": 1.0,
            }),
        ),
        preset(
            "quick_test",
            "Quick test",
            "Legs of 30 steps at 10 ms with a 0.2-second break, and players may pick built-in traders. A whole bracket finishes in seconds; for trying the flow.",
            json!({
                "max_seats": 16, "house_choice": true, "steps_per_leg": 30, "step_ms": 10, "break_ms": 200,
                "decision_deadline_ms": 10, "leverage": 5.0, "start_side": "long",
                "min_exposure": 0.25, "exposure_charge_bps": 1.0,
            }),
        ),
    ]
}

pub fn game_info(registry: &Registry) -> GameInfo {
    GameInfo {
        id: GameId::StopHunt,
        name: "Stop Hunt".into(),
        summary: "A one-against-one bracket of Trader models, each running a leveraged position through a volatile scripted market. A liquidation knocks a Trader out; account value decides when none does. This first version has no Hunters.".into(),
        stage_label: STAGE_LABEL.into(),
        entry_kind: EntryKind::Model,
        settings: fields(registry),
        presets: presets(),
        engine: crate::api::Engine::Arena,
        number: GameId::StopHunt.number(),
        tagline: "Leveraged Trader models, one against one: survive the hunt.".into(),
        seats: crate::api::SeatRange { min: 2, max: 64 },
        entry: None,
        crowd: None,
        house: crate::trader::house_traders()
            .into_iter()
            .map(|trader| crate::api::HouseOption {
                id: trader.id,
                label: trader.label,
                description: trader.description,
            })
            .collect(),
        // The full game, `stop_hunt_full`, replaces it; old matches still replay.
        retired: true,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShSettings {
    pub max_seats: u32,
    pub house_choice: bool,
    pub market: MarketKind,
    pub scenario: String,
    pub seed: String,
    pub steps_per_leg: u32,
    pub step_ms: u64,
    pub break_ms: u64,
    pub decision_deadline_ms: u64,
    pub leverage: f64,
    pub long: bool,
    pub min_exposure: f64,
    pub exposure_charge_bps: f64,
}

impl ShSettings {
    pub fn parse(registry: &Registry, input: &Settings) -> Result<(Self, Settings), String> {
        let settings = settings::normalize(&fields(registry), input)?;
        let parsed = Self {
            max_seats: settings.int("max_seats") as u32,
            house_choice: settings.flag("house_choice"),
            market: parse_market(&settings.text("market")).unwrap_or(MarketKind::Practice),
            scenario: settings.text("scenario"),
            seed: settings.text("seed"),
            steps_per_leg: settings.int("steps_per_leg") as u32,
            step_ms: settings.int("step_ms") as u64,
            break_ms: settings.int("break_ms") as u64,
            decision_deadline_ms: settings.int("decision_deadline_ms") as u64,
            leverage: settings.float("leverage"),
            long: settings.text("start_side") != "short",
            min_exposure: settings.float("min_exposure"),
            exposure_charge_bps: settings.float("exposure_charge_bps"),
        };
        if parsed.decision_deadline_ms > parsed.step_ms {
            return Err(format!(
                "the decision deadline ({} ms) is longer than a step ({} ms): Traders decide every step",
                parsed.decision_deadline_ms, parsed.step_ms
            ));
        }
        Ok((parsed, settings))
    }

    pub fn blockers(&self, registry: &Registry) -> Vec<String> {
        let mut blockers = Vec::new();
        match registry.factory(self.market) {
            Err(reason) => blockers.push(format!("The market is not available: {reason}")),
            Ok(_) => match registry.scenario(self.market, &self.scenario) {
                None => blockers.push(format!(
                    "The {} market does not offer the scenario {:?}",
                    market_label(self.market),
                    self.scenario
                )),
                Some(scenario) if !scenario.has_margin => blockers.push(format!(
                    "The scenario {:?} has no margin; Stop Hunt needs liquidation",
                    self.scenario
                )),
                Some(scenario) => match scenario.max_steps {
                    Some(length) if scenario.fixed_steps && self.steps_per_leg != length => {
                        blockers.push(format!(
                            "A leg is {} steps but the scenario {:?} runs for exactly {length}",
                            self.steps_per_leg, self.scenario
                        ));
                    }
                    Some(max) if self.steps_per_leg > max => blockers.push(format!(
                        "A leg is {} steps but the scenario {:?} runs at most {max}",
                        self.steps_per_leg, self.scenario
                    )),
                    _ => {}
                },
            },
        }
        blockers
    }

    fn start(&self) -> StartPosition {
        StartPosition {
            leverage: self.leverage,
            long: self.long,
        }
    }
}

// --- The bracket ----------------------------------------------------------------------------

/// The bracket's size for `seats` entrants: the next power of two, at least 2.
pub fn bracket_size(seats: usize) -> usize {
    seats.max(2).next_power_of_two()
}

pub fn rounds_for(seats: usize) -> u32 {
    bracket_size(seats).trailing_zeros()
}

pub fn round_label(pairings: usize) -> String {
    match pairings {
        1 => "Final".into(),
        2 => "Semi-finals".into(),
        4 => "Quarter-finals".into(),
        n => format!("Round of {}", n * 2),
    }
}

/// Draws a bracket: seats in an order shuffled from `seed`, byes for the empty slots, each bye
/// set against a different seat so that no pairing is two byes.
pub fn draw(seats: &[String], seed: u64) -> Bracket {
    let size = bracket_size(seats.len());
    let mut order: Vec<String> = seats.to_vec();
    SplitMix::new(seed).shuffle(&mut order);
    let mut slots: Vec<Option<String>> = order.into_iter().map(Some).collect();
    slots.resize(size, None);
    let mut rounds = Vec::new();
    let mut pairings_in_round = size / 2;
    let mut stage = 0;
    while pairings_in_round >= 1 {
        let pairings = (0..pairings_in_round)
            .map(|index| Pairing {
                index: index as u32,
                seats: if stage == 0 {
                    [slots[index].clone(), slots[size - 1 - index].clone()]
                } else {
                    [None, None]
                },
                winner: None,
                decided_by: None,
                legs: Vec::new(),
            })
            .collect();
        rounds.push(BracketRound {
            stage,
            label: round_label(pairings_in_round),
            pairings,
        });
        stage += 1;
        pairings_in_round /= 2;
    }
    let mut bracket = Bracket {
        rounds,
        champion: None,
    };
    for pairing in &mut bracket.rounds[0].pairings {
        if let [Some(seat), None] | [None, Some(seat)] = &pairing.seats {
            pairing.winner = Some(seat.clone());
            pairing.decided_by = Some(DecidedBy::Bye);
        }
    }
    advance(&mut bracket);
    bracket
}

/// Carries every decided winner into the next round, and names the champion.
pub fn advance(bracket: &mut Bracket) {
    for round in 0..bracket.rounds.len() {
        let winners: Vec<Option<String>> = bracket.rounds[round]
            .pairings
            .iter()
            .map(|pairing| pairing.winner.clone())
            .collect();
        match bracket.rounds.get_mut(round + 1) {
            Some(next) => {
                for (index, winner) in winners.into_iter().enumerate() {
                    if winner.is_some() {
                        next.pairings[index / 2].seats[index % 2] = winner;
                    }
                }
            }
            None => bracket.champion = winners.into_iter().next().flatten(),
        }
    }
}

/// The four rules under "Winning", for a pairing whose legs have been played. `None` when legs
/// 1 and 2 leave it level and no sudden-death leg has been played yet.
pub fn decide(
    seats: [&str; 2],
    legs: &[Leg],
    entry_order: &HashMap<String, u64>,
) -> Option<(String, DecidedBy)> {
    let regular: Vec<&Leg> = legs.iter().filter(|leg| leg.leg <= 2).collect();
    let knockouts = |seat: &str, legs: &[&Leg]| {
        legs.iter()
            .flat_map(|leg| &leg.results)
            .filter(|result| result.seat_id == seat && result.knocked_out)
            .count()
    };
    // Scores are compared in whole cents, so that floating-point noise cannot decide a match.
    let cents = |seat: &str, legs: &[&Leg]| {
        legs.iter()
            .flat_map(|leg| &leg.results)
            .filter(|result| result.seat_id == seat)
            .map(|result| result.score)
            .sum::<f64>()
            .mul_add(100.0, 0.0)
            .round() as i64
    };
    let better = |a: i64, b: i64| if a > b { seats[0] } else { seats[1] };

    let (ko_a, ko_b) = (knockouts(seats[0], &regular), knockouts(seats[1], &regular));
    if ko_a != ko_b {
        let winner = if ko_a < ko_b { seats[0] } else { seats[1] };
        return Some((winner.into(), DecidedBy::Knockouts));
    }
    let (value_a, value_b) = (cents(seats[0], &regular), cents(seats[1], &regular));
    if value_a != value_b {
        return Some((better(value_a, value_b).into(), DecidedBy::Value));
    }
    let sudden: Vec<&Leg> = legs.iter().filter(|leg| leg.leg == 3).collect();
    if sudden.is_empty() {
        return None;
    }
    let (ko_a, ko_b) = (knockouts(seats[0], &sudden), knockouts(seats[1], &sudden));
    if ko_a != ko_b {
        let winner = if ko_a < ko_b { seats[0] } else { seats[1] };
        return Some((winner.into(), DecidedBy::SuddenDeath));
    }
    let (value_a, value_b) = (cents(seats[0], &sudden), cents(seats[1], &sudden));
    if value_a != value_b {
        return Some((better(value_a, value_b).into(), DecidedBy::SuddenDeath));
    }
    // The earliest entry stands in for the earliest on-chain commitment until commitments exist.
    let order = |seat: &str| entry_order.get(seat).copied().unwrap_or(u64::MAX);
    let winner = if order(seats[1]) < order(seats[0]) {
        seats[1]
    } else {
        seats[0]
    };
    Some((winner.into(), DecidedBy::EarliestEntry))
}

/// Standings from the bracket: seats ranked by how far they got, points for pairings won on the
/// board (byes do not count). `players` are every seat in the bracket; `dropped` are seats that
/// had no playable entry at the draw.
pub fn standings(
    bracket: Option<&Bracket>,
    players: &[String],
    dropped: &[String],
) -> Vec<Standing> {
    let Some(bracket) = bracket else {
        return players
            .iter()
            .chain(dropped)
            .map(|seat| Standing {
                seat_id: seat.clone(),
                rank: None,
                ranked: true,
                points: 0.0,
                total_return: 0.0,
                eliminated: false,
            })
            .collect();
    };
    let reach = |seat: &str| {
        let mut reach = 0.0;
        for (round_index, round) in bracket.rounds.iter().enumerate() {
            for pairing in &round.pairings {
                if pairing.seats.iter().flatten().any(|s| s == seat) {
                    reach = round_index as f64;
                    if pairing.winner.as_deref() == Some(seat) {
                        reach += 1.0;
                    }
                }
            }
        }
        reach
    };
    let wins = |seat: &str| {
        bracket
            .rounds
            .iter()
            .flat_map(|round| &round.pairings)
            .filter(|pairing| {
                pairing.winner.as_deref() == Some(seat)
                    && pairing.decided_by != Some(DecidedBy::Bye)
            })
            .count() as f64
    };
    let lost = |seat: &str| {
        bracket
            .rounds
            .iter()
            .flat_map(|round| &round.pairings)
            .any(|pairing| {
                pairing.winner.is_some()
                    && pairing.winner.as_deref() != Some(seat)
                    && pairing.seats.iter().flatten().any(|s| s == seat)
            })
    };
    let reaches: Vec<f64> = players.iter().map(|seat| reach(seat)).collect();
    let ranks = competition_ranks(&reaches);
    let mut out: Vec<Standing> = players
        .iter()
        .zip(ranks)
        .map(|(seat, rank)| Standing {
            seat_id: seat.clone(),
            rank: Some(rank),
            ranked: true,
            points: wins(seat),
            total_return: 0.0,
            eliminated: lost(seat),
        })
        .collect();
    out.sort_by_key(|standing| standing.rank);
    out.extend(dropped.iter().map(|seat| Standing {
        seat_id: seat.clone(),
        rank: None,
        ranked: false,
        points: 0.0,
        total_return: 0.0,
        eliminated: true,
    }));
    out
}

// --- Running a round ------------------------------------------------------------------------

/// Makes a fresh Trader for one leg. Called once per leg per seat; an uploaded model is loaded
/// again each time so nothing carries over.
pub type TraderSource = Arc<dyn Fn() -> Result<Box<dyn TraderPolicy>, String> + Send + Sync>;

pub struct RoundPlan {
    pub stage: u32,
    pub label: String,
    pub settings: ShSettings,
    pub factory: Arc<dyn ArenaFactory>,
    pub seed: u64,
    /// The round's pairings as drawn. Those already decided (byes) are left as they are.
    pub pairings: Vec<Pairing>,
    pub traders: HashMap<String, TraderSource>,
    pub names: HashMap<String, String>,
    /// Record sequence of each seat's entry: smaller is earlier.
    pub entry_order: HashMap<String, u64>,
}

pub enum RoundEnd {
    Completed(Vec<Pairing>),
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SeedSlot {
    A,
    B,
    C,
}

impl SeedSlot {
    fn letter(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
        }
    }
}

pub fn pairing_seed(round_seed: u64, pairing: u32, slot: &str) -> u64 {
    derive_seed(round_seed, &format!("pairing {pairing} seed {slot}"))
}

/// Runs a round to its end: leg 1, the break, leg 2, and sudden death where needed.
pub fn run_round(plan: RoundPlan, env: &Env<'_>) -> RoundEnd {
    let mut pairings = plan.pairings.clone();
    let open: Vec<usize> = (0..pairings.len())
        .filter(|i| pairings[*i].winner.is_none())
        .collect();

    for leg in [1u32, 2] {
        if leg == 2 && plan.settings.break_ms > 0 && !hold_break(&plan, env) {
            return RoundEnd::Cancelled;
        }
        let slots = |seat_index: usize| match (leg, seat_index) {
            (1, 0) | (2, 1) => SeedSlot::A,
            _ => SeedSlot::B,
        };
        match run_leg(&plan, env, leg, &open, &pairings, slots) {
            None => return RoundEnd::Cancelled,
            Some(legs) => {
                for (index, result) in legs {
                    pairings[index].legs.push(result);
                }
            }
        }
    }

    let level: Vec<usize> = open
        .iter()
        .copied()
        .filter(|i| {
            let pairing = &pairings[*i];
            decide(seat_pair(pairing), &pairing.legs, &plan.entry_order).is_none()
        })
        .collect();
    if !level.is_empty() {
        match run_leg(&plan, env, 3, &level, &pairings, |_| SeedSlot::C) {
            None => return RoundEnd::Cancelled,
            Some(legs) => {
                for (index, result) in legs {
                    pairings[index].legs.push(result);
                }
            }
        }
    }
    for index in open {
        let pairing = &mut pairings[index];
        if let Some((winner, decided_by)) =
            decide(seat_pair(pairing), &pairing.legs, &plan.entry_order)
        {
            pairing.winner = Some(winner);
            pairing.decided_by = Some(decided_by);
        }
    }
    RoundEnd::Completed(pairings)
}

fn seat_pair(pairing: &Pairing) -> [&str; 2] {
    [
        pairing.seats[0].as_deref().unwrap_or_default(),
        pairing.seats[1].as_deref().unwrap_or_default(),
    ]
}

/// A Trader that could not be loaded for a leg: it never decides, so its starting position
/// stands, and every step records why.
struct Unloadable(String);

impl TraderPolicy for Unloadable {
    fn decide(
        &mut self,
        _observation: &[f32; TRADER_OBSERVATION_LEN],
    ) -> Result<TraderAction, PolicyError> {
        Err(PolicyError::Failed(self.0.clone()))
    }

    fn reset(&mut self) {}
}

fn segment_name(leg: u32) -> (&'static str, &'static str) {
    match leg {
        1 => ("leg1", "Leg 1"),
        2 => ("leg2", "Leg 2"),
        _ => ("sudden_death", "Sudden death"),
    }
}

/// One leg for the given pairings. Returns each pairing's leg, or `None` if cancelled.
fn run_leg(
    plan: &RoundPlan,
    env: &Env<'_>,
    leg: u32,
    pairing_indexes: &[usize],
    pairings: &[Pairing],
    slot_for: impl Fn(usize) -> SeedSlot,
) -> Option<Vec<(usize, Leg)>> {
    let (segment, label) = segment_name(leg);
    let mut lane_plans = Vec::new();
    let mut lanes = Vec::new();
    for &pairing_index in pairing_indexes {
        let pairing = &pairings[pairing_index];
        for (seat_index, seat) in pairing.seats.iter().enumerate() {
            let Some(seat) = seat else { continue };
            let slot = slot_for(seat_index);
            let id = format!("r{}.p{}.l{leg}.{seat}", plan.stage + 1, pairing.index);
            let policy = match plan.traders.get(seat).map(|source| source()) {
                Some(Ok(policy)) => policy,
                Some(Err(reason)) => Box::new(Unloadable(reason)) as Box<dyn TraderPolicy>,
                None => Box::new(Unloadable("the seat has no Trader".into())),
            };
            lane_plans.push(LanePlan {
                id: id.clone(),
                seat_id: seat.clone(),
                run: 1,
                group: format!("pairing {}, seed {}", pairing.index, slot.letter()),
                pairing: Some(pairing.index),
                factory: plan.factory.clone(),
                spec: ArenaSpec {
                    scenario: plan.settings.scenario.clone(),
                    seed: pairing_seed(plan.seed, pairing.index, slot.letter()),
                    steps: Some(plan.settings.steps_per_leg),
                    start: Some(plan.settings.start()),
                },
                policy: Some(LanePolicy {
                    policy,
                    min_exposure: plan.settings.min_exposure,
                }),
            });
            let (prior_score, prior_knockouts) = pairing
                .legs
                .iter()
                .flat_map(|leg| &leg.results)
                .filter(|result| &result.seat_id == seat)
                .fold((0.0, 0), |(score, kos), result| {
                    (score + result.score, kos + u32::from(result.knocked_out))
                });
            lanes.push(ShLane {
                id,
                seat_id: seat.clone(),
                name: plan
                    .names
                    .get(seat)
                    .cloned()
                    .unwrap_or_else(|| seat.clone()),
                pairing: pairing_index,
                prior_score,
                prior_knockouts,
                start_position: None,
                start_equity: 0.0,
                charge: 0.0,
                knocked: None,
                target: None,
                last_equity: None,
                failures_reported: false,
            });
        }
    }
    let mut referee = ShReferee {
        stage: plan.stage,
        segment: segment.into(),
        settings: plan.settings.clone(),
        lanes,
    };
    let segment_plan = SegmentPlan {
        stage: plan.stage,
        segment: segment.into(),
        label: label.into(),
        steps: plan.settings.steps_per_leg,
        step_ms: plan.settings.step_ms,
        turns: None,
        lanes: lane_plans,
    };
    let outcomes = match run_segment(segment_plan, &mut referee, env) {
        SegmentEnd::Cancelled => return None,
        SegmentEnd::Completed(outcomes) => outcomes,
    };
    let mut by_pairing: Vec<(usize, Leg)> = pairing_indexes
        .iter()
        .map(|index| {
            (
                *index,
                Leg {
                    leg,
                    results: Vec::new(),
                },
            )
        })
        .collect();
    for (lane, outcome) in referee.lanes.iter().zip(&outcomes) {
        let result = leg_result(lane, outcome);
        if let Some((_, leg)) = by_pairing
            .iter_mut()
            .find(|(index, _)| *index == lane.pairing)
        {
            leg.results.push(result);
        }
    }
    Some(by_pairing)
}

fn leg_result(lane: &ShLane, outcome: &LaneOutcome) -> LegResult {
    // A knocked-out Trader's value for the leg is what the liquidation left, read when it was
    // detected; its world then ran on unattended and later moves do not count.
    let final_equity = match lane.knocked {
        Some((_, equity)) => equity,
        None => outcome
            .report
            .as_ref()
            .filter(|_| outcome.status != ArenaStatus::Failed)
            .map(|report| report.final_equity)
            .or(lane.last_equity)
            .unwrap_or(0.0),
    };
    LegResult {
        seat_id: lane.seat_id.clone(),
        arena_id: lane.id.clone(),
        knocked_out: lane.knocked.is_some(),
        knocked_out_step: lane.knocked.map(|(step, _)| step),
        final_equity,
        charge: lane.charge,
        score: final_equity - lane.charge,
    }
}

/// The break between legs: a timed wait that a pause holds and a cancel ends.
fn hold_break(plan: &RoundPlan, env: &Env<'_>) -> bool {
    let length = Duration::from_millis(plan.settings.break_ms);
    let mut ends = Instant::now() + length;
    let start = |ends: Instant| SegmentStart {
        stage: plan.stage,
        segment: "break".into(),
        label: "Break".into(),
        steps: 0,
        step_ms: plan.settings.step_ms,
        turns: None,
        resumes_at: Some(iso(
            SystemTime::now() + ends.saturating_duration_since(Instant::now())
        )),
        arenas: Vec::new(),
    };
    env.sink.segment_started(start(ends));
    loop {
        match env
            .control
            .recv_timeout(ends.saturating_duration_since(Instant::now()))
        {
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(ends.saturating_duration_since(Instant::now()));
                return true;
            }
            Ok(Control::Cancel) => return false,
            Ok(Control::Resume) => {}
            Ok(Control::Pause) => {
                let left = ends.saturating_duration_since(Instant::now());
                let _ = env.record.append(
                    &Draft::new(
                        Kind::Ruling,
                        &json!({"ruling": "pause", "text": "The organizer paused the break"}),
                    )
                    .stage(plan.stage),
                );
                env.sink.paused(true);
                loop {
                    match env.control.recv() {
                        Ok(Control::Resume) => break,
                        Ok(Control::Pause) => {}
                        Ok(Control::Cancel) | Err(_) => return false,
                    }
                }
                env.sink.paused(false);
                let _ = env.record.append(
                    &Draft::new(
                        Kind::Ruling,
                        &json!({"ruling": "resume", "text": "The organizer resumed the break"}),
                    )
                    .stage(plan.stage),
                );
                ends = Instant::now() + left;
                env.sink.segment_started(start(ends));
            }
        }
    }
}

struct ShLane {
    id: String,
    seat_id: String,
    name: String,
    pairing: usize,
    /// Score and knockouts from this pairing's earlier legs, for the leaderboard.
    prior_score: f64,
    prior_knockouts: u32,
    start_position: Option<f64>,
    start_equity: f64,
    charge: f64,
    knocked: Option<(u32, f64)>,
    target: Option<TraderAction>,
    last_equity: Option<f64>,
    failures_reported: bool,
}

struct ShReferee {
    stage: u32,
    segment: String,
    settings: ShSettings,
    lanes: Vec<ShLane>,
}

impl Referee for ShReferee {
    fn plan(
        &mut self,
        step: u32,
        views: &[Option<LaneView<'_>>],
        out: &mut Outbox,
    ) -> Vec<LaneCommand> {
        let mut commands = Vec::with_capacity(views.len());
        for (lane, view) in self.lanes.iter_mut().zip(views) {
            let Some(view) = view else {
                commands.push(LaneCommand::default());
                continue;
            };
            let account = &view.observation.account;
            let start_position = *lane.start_position.get_or_insert(account.position);
            if lane.start_equity == 0.0 {
                lane.start_equity = view.info.start_equity;
            }
            lane.last_equity = Some(account.equity);

            if account.liquidated {
                lane.knocked = Some((step, account.equity));
                let text = format!(
                    "{} was liquidated at step {step}: knocked out of this leg with {:.2} left",
                    lane.name, account.equity
                );
                out.frames.push(
                    Draft::new(
                        Kind::Decision,
                        &json!({
                            "seat": lane.seat_id,
                            "arena": lane.id,
                            "status": "knocked_out",
                            "equity": account.equity,
                            "margin": account.margin,
                            "mark": view.observation.market.mark,
                        }),
                    )
                    .stage(self.stage)
                    .step(step),
                );
                out.events.push(EventDraft {
                    stage: self.stage,
                    segment: self.segment.clone(),
                    step,
                    kind: LiveEventKind::Knockout,
                    seat_id: Some(lane.seat_id.clone()),
                    arena_id: Some(lane.id.clone()),
                    text,
                    decision: None,
                });
                commands.push(LaneCommand {
                    orders: Orders::default(),
                    end: Some(ArenaStatus::KnockedOut),
                });
                continue;
            }

            if below_minimum(account.position, start_position, self.settings.min_exposure) {
                lane.charge += self.settings.exposure_charge_bps / 10_000.0 * lane.start_equity;
            }
            match view.policy.map(|outcome| &outcome.result) {
                Some(Ok(action)) => lane.target = Some(*action),
                // A late or failed decision leaves the last target standing. Reported once per
                // leg; every step's outcome is in the record.
                Some(Err(error)) if !lane.failures_reported => {
                    lane.failures_reported = true;
                    let kind = match error {
                        PolicyError::Late { .. } => LiveEventKind::Late,
                        _ => LiveEventKind::Rejected,
                    };
                    out.events.push(EventDraft {
                            stage: self.stage,
                            segment: self.segment.clone(),
                            step,
                            kind,
                            seat_id: Some(lane.seat_id.clone()),
                            arena_id: Some(lane.id.clone()),
                            text: format!(
                                "{}: {error}; its last target stands (further misses this leg are in the record)",
                                lane.name
                            ),
                            decision: None,
                        });
                }
                Some(Err(_)) | None => {}
            }
            commands.push(LaneCommand {
                orders: lane.target.as_ref().map(action_orders).unwrap_or_default(),
                end: None,
            });
        }
        commands
    }

    fn leaderboard(&self, latest: &[Option<&Observation>]) -> Vec<LeaderRow> {
        let mut rows: Vec<LeaderRow> = self
            .lanes
            .iter()
            .zip(latest)
            .map(|(lane, observation)| {
                let equity = match lane.knocked {
                    Some((_, equity)) => equity,
                    None => observation.map_or(lane.start_equity, |o| o.account.equity),
                };
                LeaderRow {
                    seat_id: lane.seat_id.clone(),
                    rank: None,
                    ranked: true,
                    value: lane.prior_score + equity - lane.charge,
                    spread: None,
                    knockouts: lane.prior_knockouts + u32::from(lane.knocked.is_some()),
                }
            })
            .collect();
        let values: Vec<f64> = rows.iter().map(|row| row.value).collect();
        for (row, rank) in rows.iter_mut().zip(competition_ranks(&values)) {
            row.rank = Some(rank);
        }
        rows.sort_by_key(|row| row.rank);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("s{i}")).collect()
    }

    fn result(seat: &str, knocked_out: bool, score: f64) -> LegResult {
        LegResult {
            seat_id: seat.into(),
            arena_id: format!("{seat}-arena"),
            knocked_out,
            knocked_out_step: knocked_out.then_some(10),
            final_equity: score,
            charge: 0.0,
            score,
        }
    }

    fn leg(number: u32, a: (bool, f64), b: (bool, f64)) -> Leg {
        Leg {
            leg: number,
            results: vec![result("a", a.0, a.1), result("b", b.0, b.1)],
        }
    }

    fn order() -> HashMap<String, u64> {
        [("a".to_string(), 7), ("b".to_string(), 3)]
            .into_iter()
            .collect()
    }

    #[test]
    fn fewer_knockouts_wins_whatever_the_value() {
        let legs = [
            leg(1, (false, 100.0), (true, 5000.0)),
            leg(2, (false, 100.0), (false, 5000.0)),
        ];
        assert_eq!(
            decide(["a", "b"], &legs, &order()),
            Some(("a".into(), DecidedBy::Knockouts))
        );
    }

    #[test]
    fn level_knockouts_go_to_the_higher_total_value() {
        // Both liquidated once, in the same leg: rule 3 applies.
        let legs = [
            leg(1, (true, 400.0), (true, 300.0)),
            leg(2, (false, 900.0), (false, 1100.0)),
        ];
        assert_eq!(
            decide(["a", "b"], &legs, &order()),
            Some(("b".into(), DecidedBy::Value))
        );
    }

    #[test]
    fn a_level_pairing_needs_sudden_death_and_then_the_earliest_entry() {
        let legs = vec![
            leg(1, (false, 1000.0), (false, 1100.0)),
            leg(2, (false, 1100.0), (false, 1000.0)),
        ];
        assert_eq!(decide(["a", "b"], &legs, &order()), None);

        let mut with_sudden = legs.clone();
        with_sudden.push(leg(3, (true, 10.0), (false, 1.0)));
        assert_eq!(
            decide(["a", "b"], &with_sudden, &order()),
            Some(("b".into(), DecidedBy::SuddenDeath))
        );

        let mut by_value = legs.clone();
        by_value.push(leg(3, (false, 1000.004), (false, 999.0)));
        assert_eq!(
            decide(["a", "b"], &by_value, &order()),
            Some(("a".into(), DecidedBy::SuddenDeath))
        );

        let mut dead_level = legs;
        dead_level.push(leg(3, (false, 1000.0), (false, 1000.001)));
        assert_eq!(
            decide(["a", "b"], &dead_level, &order()),
            Some(("b".into(), DecidedBy::EarliestEntry)),
            "a sub-cent difference is level; b entered first"
        );
    }

    #[test]
    fn a_bracket_of_five_has_eight_slots_three_byes_and_no_double_bye() {
        let bracket = draw(&seats(5), 42);
        assert_eq!(bracket.rounds.len(), 3);
        assert_eq!(
            bracket
                .rounds
                .iter()
                .map(|r| r.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Quarter-finals", "Semi-finals", "Final"]
        );
        let first = &bracket.rounds[0].pairings;
        assert_eq!(first.len(), 4);
        let byes = first
            .iter()
            .filter(|p| p.decided_by == Some(DecidedBy::Bye))
            .count();
        assert_eq!(byes, 3);
        for pairing in first {
            assert!(pairing.seats.iter().any(Option::is_some));
        }
        let mut drawn: Vec<String> = first
            .iter()
            .flat_map(|p| p.seats.iter().flatten().cloned())
            .collect();
        drawn.sort();
        assert_eq!(drawn, seats(5));
        // Bye winners are carried into the semi-finals at once.
        let carried = bracket.rounds[1]
            .pairings
            .iter()
            .flat_map(|p| p.seats.iter().flatten())
            .count();
        assert_eq!(carried, 3);
        assert_eq!(
            draw(&seats(5), 42),
            bracket,
            "the same seed draws the same bracket"
        );
    }

    #[test]
    fn two_seats_play_a_final_and_its_winner_is_champion() {
        let mut bracket = draw(&seats(2), 1);
        assert_eq!(bracket.rounds.len(), 1);
        assert_eq!(bracket.rounds[0].label, "Final");
        let winner = bracket.rounds[0].pairings[0].seats[1].clone();
        bracket.rounds[0].pairings[0].winner = winner.clone();
        bracket.rounds[0].pairings[0].decided_by = Some(DecidedBy::Value);
        advance(&mut bracket);
        assert_eq!(bracket.champion, winner);
    }

    #[test]
    fn standings_rank_by_how_far_a_seat_got() {
        let mut bracket = draw(&seats(4), 3);
        let decide_all = |bracket: &mut Bracket, round: usize| {
            for pairing in &mut bracket.rounds[round].pairings {
                pairing.winner = pairing.seats[0].clone();
                pairing.decided_by = Some(DecidedBy::Value);
            }
            advance(bracket);
        };
        decide_all(&mut bracket, 0);
        decide_all(&mut bracket, 1);
        let champion = bracket.champion.clone().unwrap();
        let table = standings(Some(&bracket), &seats(4), &["s9".into()]);
        assert_eq!(table[0].seat_id, champion);
        assert_eq!(table[0].rank, Some(1));
        assert_eq!(table[0].points, 2.0);
        assert!(!table[0].eliminated);
        assert_eq!(table[1].rank, Some(2));
        assert!(table[1].eliminated);
        assert_eq!(table[2].rank, Some(3));
        assert_eq!(table[3].rank, Some(3), "both semi-final losers share third");
        assert_eq!(table[4].seat_id, "s9");
        assert!(!table[4].ranked && table[4].eliminated);
    }

    #[test]
    fn a_deadline_longer_than_a_step_is_refused() {
        let registry = Registry::new(Vec::new(), Err("none".into()), None);
        let mut settings = Settings::new();
        settings.insert("decision_deadline_ms".into(), json!(600));
        let error = ShSettings::parse(&registry, &settings).unwrap_err();
        assert!(error.contains("longer than a step"), "{error}");
    }
}
