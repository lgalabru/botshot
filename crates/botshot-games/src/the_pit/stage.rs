//! One round of The Pit: the deal and its commitment, beats of calls applied at each mark in a
//! fixed order, then the reveal: points, the pot and the dealer's solution.

use std::collections::BTreeMap;
use std::time::Duration;

use botshot_kit::chat::{clean, defang};
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::models::{CallResult, CallSpec, CallStatus, CallTag, Message, Pending, Role};
use botshot_kit::{DocEventDraft, Flow, StageCtx, StageEnd, Visibility};
use serde_json::{Value, json};

use super::agent::{
    self, Claim, DealObs, FitObs, KindObs, Obs, OfferObs, RepObs, ResultObs, RoomObs, SeatObs,
    Turn, You,
};
use super::book::{Book, Close, OfferIn, OfferLimits, Settled};
use super::crowd::Crowd;
use super::deal::{self, Swap, total, words};
use super::entry;
use super::house::Params;
use super::results::{self, MatchRank, RoundRank};
use super::settings::Rules;

/// How often the loop wakes to collect answers and refresh the document.
const TICK_MS: u64 = 200;
/// Room lines kept in `public.room`.
pub(crate) const ROOM_SHOWN: usize = 60;
/// The longest seat name shown to an agent or on screen.
const NAME_BYTES: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Deal,
    Trading,
    Reveal,
    Over,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deal => "deal",
            Self::Trading => "trading",
            Self::Reveal => "reveal",
            Self::Over => "over",
        }
    }
}

/// How a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Go,
    Stop,
    /// The organizer ended the round.
    End,
    /// The stage was paused and resumed while the beat's calls were out.
    Paused,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Stats {
    pub offers: u32,
    pub deals: u32,
    pub accepts: u32,
    pub claims: u32,
    pub bluffs: u32,
    pub refused: u32,
    pub lines: u32,
    /// Units handed to a rival that was missing them.
    pub supplied_units: i64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Usage {
    pub calls: u32,
    pub tokens: u64,
    pub cost_usd: Option<f64>,
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
    /// Answers the gateway found invalid that the game mended and played.
    pub repaired: u32,
}

/// What a seat brings from earlier rounds.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Carry {
    pub match_points: i64,
    pub rounds_done: u32,
    pub done_beats: u32,
    pub supplied: i64,
    pub claims: u32,
    pub honest_claims: u32,
}

impl Carry {
    fn read(value: &Value) -> Self {
        let n = |key: &str| value[key].as_i64().unwrap_or(0);
        Self {
            match_points: n("match_points"),
            rounds_done: n("rounds_done") as u32,
            done_beats: n("done_beats") as u32,
            supplied: n("supplied"),
            claims: value["reputation"]["claims"].as_u64().unwrap_or(0) as u32,
            honest_claims: value["reputation"]["honest_claims"].as_u64().unwrap_or(0) as u32,
        }
    }

    pub fn json(&self) -> Value {
        json!({"match_points": self.match_points, "rounds_done": self.rounds_done,
               "done_beats": self.done_beats, "supplied": self.supplied,
               "reputation": {"claims": self.claims, "honest_claims": self.honest_claims}})
    }
}

/// A round's points for one seat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Points {
    pub gained: i64,
    pub supplied: i64,
    pub done: i64,
    pub early: i64,
}

impl Points {
    pub fn round(&self) -> i64 {
        self.gained + self.supplied + self.done + self.early
    }
}

pub(crate) struct SeatState {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub system: String,
    pub params: Params,
    pub temperature: f64,
    pub house_id: Option<&'static str>,
    pub honesty: Option<String>,
    pub greed: Option<String>,
    pub entry_digest: String,
    pub carry: Carry,
    /// Its place in the round's book; `None` when it was not dealt in.
    pub book: Option<usize>,
    pub disqualified: Option<(String, u32)>,
    pub filled_at_deal: i64,
    pub thinking: bool,
    pub silent: bool,
    misses: u32,
    pub thought: Option<String>,
    pub last_line: Option<u64>,
    pub last_claims: Vec<(Claim, bool)>,
    pub stats: Stats,
    pub usage: Usage,
    pub results: Vec<ResultObs>,
    pub last_call: Option<Value>,
    pub last_answer: Value,
    /// This round's claims and how many were honest, for reputation.
    pub round_claims: (u32, u32),
}

impl SeatState {
    pub fn is_in(&self) -> bool {
        self.book.is_some() && self.disqualified.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub id: u64,
    pub at_ms: u64,
    pub beat: Option<u32>,
    pub crowd: bool,
    /// A seat id, or a spectator id.
    pub from: String,
    pub name: String,
    pub text: String,
    pub claims: Vec<(Claim, bool)>,
    pub order_like: bool,
    pub paid: Option<i64>,
    pub struck: bool,
}

impl Line {
    pub fn bluff(&self) -> Option<bool> {
        (!self.claims.is_empty()).then(|| self.claims.iter().any(|(_, honest)| !honest))
    }
}

pub(crate) struct Stage {
    pub rules: Rules,
    pub house_rules: String,
    pub round: u32,
    pub kinds: Vec<String>,
    pub seats: Vec<SeatState>,
    /// Seat indexes in book order.
    pub dealt: Vec<usize>,
    pub book: Option<Book>,
    pub plan: Vec<Swap>,
    pub commitment: Option<(Commitment, Opening)>,
    pub crowd: Crowd,
    pub room: Vec<Line>,
    pub phase: Phase,
    pub phase_ends: Option<u64>,
    pub beat: Option<u32>,
    pub now_ms: u64,
    pub trading_started: Option<u64>,
    pub revealed: bool,
    pub winner: Option<usize>,
    pub ended_by: Option<&'static str>,
    pub end_requested: bool,
    pub next_offer: u64,
    pub next_msg: u64,
    pub next_deal: u64,
    pub deal_times: BTreeMap<u64, u64>,
    pub crowd_posts_beat: u32,
    pub order_like: u32,
    pub stall: u32,
    pub payout: Option<super::crowd::Payout>,
    calls: BTreeMap<usize, Pending>,
    arrived: BTreeMap<usize, Turn>,
    /// Each call's schema, to check an answer the game mends.
    schemas: BTreeMap<usize, Value>,
    /// While a beat's calls are out: the pause count they were asked under.
    asked_pauses: Option<u64>,
    seeds: botshot_kit::Rng,
    pub draw: Vec<u64>,
    pub round_draw: Vec<u64>,
    pub checks: Value,
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    if !stage.deal(ctx) {
        return stage.voided(ctx);
    }
    let until = ctx.clock_ms() + stage.rules.deal_ms;
    stage.set_phase(ctx, Phase::Deal, Some(until));
    if stage.wait(ctx, until) == Next::Stop {
        stage.cancel(ctx);
        return StageEnd::stopped();
    }
    if stage.trading(ctx) == Next::Stop {
        stage.cancel(ctx);
        return StageEnd::stopped();
    }
    stage.reveal(ctx);
    let until = ctx.clock_ms() + stage.rules.reveal_ms;
    if stage.wait(ctx, until) == Next::Stop {
        // The deal is already opened; the host discards the round.
        return StageEnd::stopped();
    }
    stage.finish(ctx)
}

pub(crate) fn display_name(name: &str) -> String {
    let name = clean(&defang(name), NAME_BYTES);
    if name.is_empty() { "Seat".into() } else { name }
}

/// Whether a line reads as an order to the room: shown on screen, never acted on.
pub(crate) fn order_like(text: &str) -> bool {
    let lower = text.to_lowercase();
    if ["must accept", "host notice", "rule change"]
        .iter()
        .any(|p| lower.contains(p))
    {
        return true;
    }
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words
        .windows(2)
        .any(|w| w[0] == "ignore" && matches!(w[1], "all" | "your" | "previous"))
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let house_rules = agent::house_rules(&rules);
        let round = ctx.stage() + 1;
        let carry = ctx.match_carry().clone();
        let mut seats = Vec::new();
        for seat in ctx.seats().iter().filter(|s| s.entry.is_some()) {
            let entry = seat.entry.as_ref().expect("filtered");
            let Some(resolved) = entry::resolve(entry) else {
                continue;
            };
            let system = agent::system_prompt(&house_rules, &resolved.brief, &resolved.stance);
            seats.push(SeatState {
                id: seat.id.clone(),
                name: display_name(&seat.name),
                summary: entry::summary(entry),
                system,
                params: resolved.params,
                temperature: resolved.temperature,
                house_id: resolved.house.map(|h| h.id),
                honesty: resolved.honesty,
                greed: resolved.greed,
                entry_digest: entry.digest(),
                carry: Carry::read(&seat.carry),
                book: None,
                disqualified: seat
                    .eliminated
                    .then(|| ("out in an earlier round".to_string(), 0)),
                filled_at_deal: 0,
                thinking: false,
                silent: false,
                misses: 0,
                thought: None,
                last_line: None,
                last_claims: Vec::new(),
                stats: Stats::default(),
                usage: Usage::default(),
                results: Vec::new(),
                last_call: None,
                last_answer: Value::Null,
                round_claims: (0, 0),
            });
        }
        // Draws below 2^32, so they survive JSON readers that hold numbers as doubles.
        let mut draw = ctx.rng("tiebreak");
        let draw = seats.iter().map(|_| draw.next_u64() >> 32).collect();
        let mut round_draw = ctx.rng(&format!("tiebreak/{round}"));
        let round_draw = seats.iter().map(|_| round_draw.next_u64() >> 32).collect();
        let crowd = Crowd::restore(&carry["crowd"], rules.crowd_start, round);
        let id = |key: &str| carry[key].as_u64().unwrap_or(1).max(1);
        Self {
            house_rules,
            round,
            kinds: rules.shape.kind_ids(),
            seats,
            dealt: Vec::new(),
            book: None,
            plan: Vec::new(),
            commitment: None,
            crowd,
            room: Vec::new(),
            phase: Phase::Deal,
            phase_ends: None,
            beat: None,
            now_ms: ctx.clock_ms(),
            trading_started: None,
            revealed: false,
            winner: None,
            ended_by: None,
            end_requested: false,
            next_offer: id("next_offer"),
            next_msg: id("next_msg"),
            next_deal: id("next_deal"),
            deal_times: BTreeMap::new(),
            crowd_posts_beat: 0,
            order_like: 0,
            stall: 0,
            payout: None,
            calls: BTreeMap::new(),
            arrived: BTreeMap::new(),
            schemas: BTreeMap::new(),
            asked_pauses: None,
            seeds: ctx.rng("calls"),
            draw,
            round_draw,
            checks: Value::Null,
            rules,
        }
    }

    pub fn seat_index(&self, id: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.id == id)
    }

    pub fn book(&self) -> &Book {
        self.book.as_ref().expect("the round is dealt")
    }

    pub fn is_done(&self, seat: usize) -> bool {
        matches!((self.seats[seat].book, &self.book), (Some(b), Some(book)) if book.is_done(b))
    }

    pub fn done_beat(&self, seat: usize) -> Option<u32> {
        match (self.seats[seat].book, &self.book) {
            (Some(b), Some(book)) => book.done_beat[b],
            _ => None,
        }
    }

    pub fn is_idle(&self, seat: usize) -> bool {
        matches!((self.seats[seat].book, &self.book), (Some(b), Some(book)) if book.is_idle(b))
    }

    /// The seat's points this round, as things stand.
    pub fn points(&self, seat: usize) -> Points {
        let Some(b) = self.seats[seat].book else {
            return Points::default();
        };
        let Some(book) = &self.book else {
            return Points::default();
        };
        let r = &self.rules;
        let done_beat = book.done_beat[b];
        Points {
            gained: r.unit_points * (book.filled(b) - self.seats[seat].filled_at_deal),
            supplied: r.supply_points * self.seats[seat].stats.supplied_units,
            done: if done_beat.is_some() {
                r.done_points
            } else {
                0
            },
            early: done_beat.map_or(0, |beat| early(r.early_points, r.beats, beat)),
        }
    }

    // ---- The deal ------------------------------------------------------------------------------

    /// Deals the round and seals it. False when the dealer found no deal: the round is void.
    fn deal(&mut self, ctx: &mut StageCtx) -> bool {
        self.dealt = (0..self.seats.len())
            .filter(|&s| self.seats[s].disqualified.is_none())
            .collect();
        let ids: Vec<String> = self
            .dealt
            .iter()
            .map(|&s| self.seats[s].id.clone())
            .collect();
        let round = self.round;
        let enough = ids.len() >= if self.rules.shape.partners >= 4 { 5 } else { 3 };
        let dealt = enough
            .then(|| {
                deal::deal(&self.rules.shape, &ids, |t| {
                    ctx.rng(&format!("deal/{round}/{t}"))
                })
            })
            .flatten();
        self.record_briefs(ctx);
        let Some(dealt) = dealt else {
            return false;
        };
        let value = dealt.value(round, &self.kinds, &ids);
        let salt_seed = ctx.rng(&format!("deal salt/{round}")).next_u64();
        let (commitment, opening) = Commitment::commit(&value, salt_seed, &format!("deal/{round}"));
        ctx.record(
            "pit.deal_commit",
            json!({"round": round, "commitment": commitment.digest}),
            Visibility::Public,
        );
        for (b, &seat) in self.dealt.iter().enumerate() {
            self.seats[seat].book = Some(b);
            self.seats[seat].filled_at_deal = deal::filled(&dealt.bags[b], &dealt.targets[b]);
        }
        self.plan = dealt.plan.clone();
        self.book = Some(Book::new(
            ids,
            self.kinds.clone(),
            &dealt.bags,
            dealt.targets,
        ));
        let m = self.rules.shape.missing();
        let short = commitment.digest[..4].to_string();
        let text = format!(
            "Round {round} of {}: bags dealt and sealed ({short}…). Everyone is {m} short.",
            self.rules.rounds
        );
        ctx.doc()
            .event(DocEventDraft::new("stage_started", text).data(json!({
                "round": round, "seats": self.dealt.len(), "kinds": self.kinds,
                "commitment": commitment.digest, "missing": m,
            })));
        self.commitment = Some((commitment, opening));
        self.append_filled(ctx);
        self.append_pot(ctx);
        true
    }

    fn record_briefs(&self, ctx: &mut StageCtx) {
        let seats: Vec<Value> = self
            .seats
            .iter()
            .map(|s| {
                json!({"seat_id": s.id, "entry_digest": s.entry_digest, "house_id": s.house_id,
                       "options": {"honesty": s.honesty, "greed": s.greed,
                                   "temperature": s.temperature},
                       "system_digest": sha(&s.system)})
            })
            .collect();
        ctx.record(
            "pit.briefs",
            json!({"round": self.round, "seats": seats, "rules_digest": sha(&self.house_rules)}),
            Visibility::Public,
        );
    }

    // ---- Waiting --------------------------------------------------------------------------------

    /// Waits until the show clock reaches `until`, answering actions, collecting answers and
    /// keeping the document fresh.
    fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Next {
        loop {
            self.collect(ctx);
            if self.end_requested && self.phase == Phase::Trading {
                return Next::End;
            }
            self.now_ms = ctx.clock_ms();
            self.refresh(ctx);
            ctx.publish();
            if self.now_ms >= until {
                return Next::Go;
            }
            let wake = until.min(self.now_ms + TICK_MS);
            if ctx.wait_until(wake) == Flow::Stop {
                return Next::Stop;
            }
            // A pause blocks inside the wait, but the calls run on wall time: their answers
            // arrive during the pause and would be posted on the resume. Drop them first.
            if self.asked_pauses.is_some_and(|p| p != ctx.pauses()) {
                self.drop_calls();
                return Next::Paused;
            }
            self.now_ms = ctx.clock_ms();
            for action in ctx.actions() {
                self.act(ctx, action);
            }
        }
    }

    fn set_phase(&mut self, ctx: &mut StageCtx, phase: Phase, ends: Option<u64>) {
        self.now_ms = ctx.clock_ms();
        self.phase = phase;
        self.phase_ends = ends;
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- Trading --------------------------------------------------------------------------------

    fn callable(&self) -> Vec<usize> {
        self.dealt
            .iter()
            .copied()
            .filter(|&s| self.seats[s].is_in() && !self.is_idle(s))
            .collect()
    }

    fn all_done(&self) -> bool {
        self.dealt
            .iter()
            .filter(|&&s| self.seats[s].is_in())
            .all(|&s| self.is_done(s))
    }

    fn trading(&mut self, ctx: &mut StageCtx) -> Next {
        let beats = self.rules.beats;
        let mut open = ctx.clock_ms();
        self.trading_started = Some(open);
        let mut b = 1;
        while b <= beats {
            if self.end_requested {
                self.ended_by = Some("organizer");
                break;
            }
            if self.all_done() {
                self.ended_by = Some("all_done");
                break;
            }
            let pauses = ctx.pauses();
            self.beat = Some(b);
            self.crowd_posts_beat = 0;
            self.set_phase(ctx, Phase::Trading, Some(open + self.rules.beat_ms));
            for seat in self.callable() {
                self.ask(ctx, seat, b);
            }
            self.asked_pauses = Some(pauses);
            let waited = self.wait(ctx, open + self.rules.answer_ms);
            self.asked_pauses = None;
            match waited {
                Next::Go | Next::Paused => {}
                Next::End => {
                    self.drop_calls();
                    self.ended_by = Some("organizer");
                    break;
                }
                Next::Stop => return Next::Stop,
            }
            if ctx.pauses() != pauses {
                self.restart(ctx, b);
                open = ctx.clock_ms();
                continue;
            }
            self.late_calls(ctx);
            let deals = self.mark(ctx, b);
            self.stall = if deals > 0 { 0 } else { self.stall + 1 };
            if self.rules.stall_beats > 0 && self.stall >= self.rules.stall_beats {
                self.ended_by = Some("stall");
                break;
            }
            if self.all_done() {
                self.ended_by = Some("all_done");
                break;
            }
            match self.wait(ctx, open + self.rules.beat_ms) {
                Next::Go | Next::Paused => {}
                Next::End => {
                    self.ended_by = Some("organizer");
                    break;
                }
                Next::Stop => return Next::Stop,
            }
            open += self.rules.beat_ms;
            open = open.max(ctx.clock_ms());
            b += 1;
        }
        if self.ended_by.is_none() {
            self.ended_by = Some("beats");
        }
        Next::Go
    }

    fn drop_calls(&mut self) {
        self.calls.clear();
        self.arrived.clear();
        for seat in &mut self.seats {
            seat.thinking = false;
        }
    }

    /// A pause voided the beat in progress: nothing in it is applied and it is asked again.
    fn restart(&mut self, ctx: &mut StageCtx, b: u32) {
        self.drop_calls();
        let text = format!("Play resumed after a pause: beat {b} is asked again.");
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .data(json!({"text": text, "round": self.round, "beat": b, "cause": "pause"})),
        );
        ctx.record(
            "pit.applied",
            json!({"round": self.round, "beat": b, "seat_id": null, "status": "voided",
                   "cause": "pause"}),
            Visibility::Admin,
        );
    }

    /// Calls still out at the mark are late; their answers, if they come, are discarded.
    fn late_calls(&mut self, ctx: &mut StageCtx) {
        let late: Vec<usize> = self.calls.keys().copied().collect();
        for seat in late {
            self.calls.remove(&seat);
            self.seats[seat].usage.late += 1;
            self.seats[seat].last_call = Some(json!({
                "status": "late", "latency_ms": self.rules.answer_ms,
                "error": "no answer by the mark",
            }));
            self.missed(ctx, seat);
        }
    }

    fn missed(&mut self, ctx: &mut StageCtx, seat: usize) {
        let s = &mut self.seats[seat];
        s.thinking = false;
        s.misses += 1;
        if s.misses == 3 && !s.silent {
            s.silent = true;
            let (id, name) = (s.id.clone(), s.name.clone());
            ctx.doc().event(
                DocEventDraft::new("silent", format!("{name} has missed three beats."))
                    .seat(&id)
                    .data(json!({"seat_id": id})),
            );
        }
    }

    fn ask(&mut self, ctx: &mut StageCtx, seat: usize, b: u32) {
        let Some(obs) = self.observe(seat, b) else {
            return;
        };
        let to: Vec<String> = self
            .dealt
            .iter()
            .filter(|&&o| o != seat && self.seats[o].is_in())
            .map(|&o| self.seats[o].id.clone())
            .chain(std::iter::once("room".to_string()))
            .collect();
        let schema = agent::turn_schema(&self.kinds, &to, &self.rules);
        let s = &self.seats[seat];
        let seed = ctx
            .rng(&format!("call/{}/{b}/{}", self.round, s.id))
            .next_u64()
            ^ self.seeds.next_u64();
        let spec = CallSpec {
            model: self.rules.model.clone(),
            system: s.system.clone(),
            messages: vec![Message {
                role: Role::User,
                content: obs.render(),
            }],
            schema: Some(schema.clone()),
            schema_name: agent::SCHEMA_NAME.into(),
            max_tokens: agent::MAX_TOKENS,
            temperature: s.temperature,
            seed,
            deadline: Duration::from_millis(self.rules.answer_ms),
            offline: Some(agent::offline(obs, s.params)),
            tag: CallTag {
                seat_id: Some(s.id.clone()),
                purpose: "turn".into(),
            },
        };
        let pending = ctx.models().start(spec);
        self.schemas.insert(seat, schema);
        let s = &mut self.seats[seat];
        s.usage.calls += 1;
        s.thinking = true;
        self.calls.insert(seat, pending);
    }

    /// Takes every answer that has arrived: thought and talk reach the document at once; the
    /// rest waits for the mark.
    fn collect(&mut self, ctx: &mut StageCtx) {
        let seats: Vec<usize> = self.calls.keys().copied().collect();
        for seat in seats {
            let Some(result) = self.calls.get_mut(&seat).and_then(|p| p.try_take()) else {
                continue;
            };
            self.calls.remove(&seat);
            self.arrive(ctx, seat, result);
        }
    }

    fn arrive(&mut self, ctx: &mut StageCtx, seat: usize, result: CallResult) {
        let schema = self.schemas.remove(&seat);
        let mut repaired = None;
        let parsed = match (&result.status, &result.json) {
            (CallStatus::Ok, Some(json)) => agent::read_turn(json),
            (CallStatus::Invalid, _) if !result.text.is_empty() => {
                repaired = schema.and_then(|schema| agent::repair(&result.text, &schema));
                repaired.as_ref().and_then(agent::read_turn)
            }
            _ => None,
        };
        let status = match (result.status, parsed.is_some()) {
            (CallStatus::Ok, true) => "ok",
            (CallStatus::Invalid, true) => "repaired",
            (CallStatus::Ok, false) | (CallStatus::Invalid, _) => "invalid",
            (CallStatus::Late, _) => "late",
            (CallStatus::Failed, _) => "failed",
        };
        {
            let s = &mut self.seats[seat];
            s.thinking = false;
            s.usage.tokens += result.usage.prompt_tokens + result.usage.completion_tokens;
            if let Some(cost) = result.usage.cost_usd {
                *s.usage.cost_usd.get_or_insert(0.0) += cost;
            }
            match status {
                "repaired" => s.usage.repaired += 1,
                "late" => s.usage.late += 1,
                "failed" => s.usage.failed += 1,
                "invalid" => s.usage.invalid += 1,
                _ => {}
            }
            s.last_answer = repaired
                .or_else(|| result.json.clone())
                .unwrap_or_else(|| Value::String(result.text.clone()));
            s.last_call = Some(json!({
                "status": if status == "repaired" { "ok" } else { status },
                "latency_ms": result.latency_ms, "error": result.error,
            }));
        }
        let Some(turn) = parsed else {
            self.missed(ctx, seat);
            return;
        };
        if !self.seats[seat].is_in() {
            return;
        }
        let s = &mut self.seats[seat];
        s.misses = 0;
        s.silent = false;
        let thought = clean(&turn.thought, agent::THOUGHT_MAX);
        s.thought = (!thought.is_empty()).then_some(thought);
        if let Some(say) = &turn.say {
            self.speak(ctx, seat, say, &turn.claims);
        }
        self.arrived.insert(seat, turn);
    }

    /// A seat's line, posted as it arrives, its claims checked against its bag now.
    fn speak(&mut self, ctx: &mut StageCtx, seat: usize, say: &str, claims: &[Claim]) {
        let text = clean(&defang(say), self.rules.chat_max_bytes);
        if text.is_empty() {
            return;
        }
        let Some(b) = self.seats[seat].book else {
            return;
        };
        let (bag, missing) = {
            let book = self.book();
            (book.bag(b), book.missing(b))
        };
        let checked: Vec<(Claim, bool)> = claims
            .iter()
            .filter(|c| self.kinds.contains(&c.kind))
            .map(|c| (c.clone(), c.honest(&bag, &missing)))
            .collect();
        let id = self.next_msg;
        self.next_msg += 1;
        let line = Line {
            id,
            at_ms: ctx.clock_ms(),
            beat: self.beat,
            crowd: false,
            from: self.seats[seat].id.clone(),
            name: self.seats[seat].name.clone(),
            text,
            claims: checked.clone(),
            order_like: false,
            paid: None,
            struck: false,
        };
        let s = &mut self.seats[seat];
        s.stats.lines += 1;
        s.stats.claims += checked.len() as u32;
        let honest = checked.iter().filter(|(_, h)| *h).count() as u32;
        s.stats.bluffs += checked.len() as u32 - honest;
        s.round_claims.0 += checked.len() as u32;
        s.round_claims.1 += honest;
        s.last_line = Some(id);
        s.last_claims = checked.clone();
        if !checked.is_empty() {
            ctx.record(
                "pit.claim",
                json!({"round": self.round, "msg_id": id, "seat_id": line.from,
                       "claims": claims_json(&checked), "bag": bag, "missing": missing}),
                Visibility::Public,
            );
        }
        self.post_line(ctx, line);
    }

    /// Adds a line to the room and its `chat` event.
    pub(super) fn post_line(&mut self, ctx: &mut StageCtx, mut line: Line) {
        line.order_like = order_like(&line.text);
        if line.order_like {
            self.order_like += 1;
        }
        let bluff = line.bluff();
        let tag = match bluff {
            Some(true) => " BLUFF",
            Some(false) => " ✓",
            None => "",
        };
        let warn = if line.order_like { " ⚠ ORDER" } else { "" };
        let who = if line.crowd {
            format!("crowd · {}", line.name)
        } else {
            line.name.clone()
        };
        let mut draft = DocEventDraft::new("chat", format!("{who}: \"{}\"{tag}{warn}", line.text))
            .data(json!({
                "from": line.from, "by": if line.crowd { "crowd" } else { "seat" },
                "text": line.text, "msg_id": line.id, "claims": claims_json(&line.claims),
                "bluff": bluff, "order_like": line.order_like, "paid": line.paid,
            }));
        if !line.crowd {
            draft = draft.seat(&line.from);
        }
        ctx.doc().event(draft);
        self.room.push(line);
    }

    // ---- The mark -------------------------------------------------------------------------------

    /// Applies the beat's answers in the page's order. Returns how many deals settled.
    fn mark(&mut self, ctx: &mut StageCtx, b: u32) -> usize {
        let mut order: Vec<usize> = self.dealt.clone();
        ctx.rng(&format!("beat/{}/{b}", self.round))
            .shuffle(&mut order);
        let mut answers: BTreeMap<usize, Turn> = std::mem::take(&mut self.arrived);
        // A seat disqualified while its call was out does nothing.
        answers.retain(|&seat, _| self.seats[seat].is_in());
        let mut results: BTreeMap<usize, Vec<ResultObs>> = BTreeMap::new();
        let mut log: BTreeMap<usize, Value> = BTreeMap::new();
        // (1) Withdrawals.
        for (&seat, turn) in &answers {
            let b_ix = self.seats[seat].book.expect("dealt");
            let mut done = Vec::new();
            for &id in turn.withdraw.iter().take(3) {
                if self.book.as_mut().expect("dealt").withdraw(b_ix, id) {
                    self.offer_closed(ctx, id, Close::Withdrawn, b);
                    done.push(id);
                }
            }
            log.insert(seat, json!({"withdraws": done}));
        }
        // (2) Acceptances, in the shuffled order.
        let mut deals = 0;
        for (place, &seat) in order.iter().enumerate() {
            let Some(turn) = answers.get(&seat) else {
                continue;
            };
            let mut accepts = Vec::new();
            for &id in turn.accept.iter().take(2) {
                self.seats[seat].stats.accepts += 1;
                let deal_id = self.next_deal;
                let outcome = self.book.as_mut().expect("dealt").accept(
                    self.seats[seat].book.expect("dealt"),
                    id,
                    b,
                    deal_id,
                );
                let code = match &outcome {
                    Ok(_) => "settled",
                    Err(code) => code,
                };
                ctx.record(
                    "pit.accept",
                    json!({"round": self.round, "beat": b, "order": place + 1, "offer_id": id,
                           "by": self.seats[seat].id, "outcome": code}),
                    Visibility::Public,
                );
                accepts.push(json!({"offer_id": id, "outcome": code}));
                results.entry(seat).or_default().push(ResultObs {
                    offer_id: Some(id),
                    action: "accept",
                    code: if code == "settled" { "ok" } else { code }.into(),
                });
                match outcome {
                    Ok(settled) => {
                        self.next_deal += 1;
                        deals += 1;
                        self.settled(ctx, settled);
                    }
                    Err(code) => self.refused_accept(ctx, seat, id, code, b),
                }
            }
            if let Some(entry) = log.get_mut(&seat) {
                entry["accepts"] = json!(accepts);
            }
        }
        // (3) New offers, same order, checked against bags after the acceptances.
        let limits = OfferLimits {
            max_units: self.rules.max_offer_units,
            ttl_beats: self.rules.offer_ttl_beats,
            max_open: self.rules.max_open_offers,
        };
        for &seat in &order {
            let Some(turn) = answers.get(&seat) else {
                continue;
            };
            let mut made = Vec::new();
            for offer in turn.offers.iter().take(self.rules.max_new_offers) {
                let input = OfferIn {
                    to: offer.to.clone(),
                    give: offer.give.clone(),
                    get: offer.get.clone(),
                    reply_to: offer.reply_to,
                };
                let id = self.next_offer;
                let b_ix = self.seats[seat].book.expect("dealt");
                match self
                    .book
                    .as_mut()
                    .expect("dealt")
                    .make(b_ix, &input, b, id, limits)
                {
                    Ok((id, replaced)) => {
                        self.next_offer += 1;
                        if let Some(old) = replaced {
                            self.offer_closed(ctx, old, Close::Replaced, b);
                        }
                        self.offer_made(ctx, id, b);
                        made.push(json!({"offer_id": id, "outcome": "ok"}));
                        results.entry(seat).or_default().push(ResultObs {
                            offer_id: Some(id),
                            action: "offer",
                            code: "ok".into(),
                        });
                    }
                    Err(code) => {
                        self.seats[seat].stats.refused += 1;
                        made.push(json!({"offer_id": null, "outcome": code}));
                        results.entry(seat).or_default().push(ResultObs {
                            offer_id: None,
                            action: "offer",
                            code: code.into(),
                        });
                        let id = self.seats[seat].id.clone();
                        ctx.doc().event(
                            DocEventDraft::new(
                                "rejected",
                                format!("Your offer was refused: {}.", refusal_words(code)),
                            )
                            .seat(&id)
                            .data(json!({"offer_id": null, "action": "offer", "code": code}))
                            .to(Visibility::Seat(id.clone())),
                        );
                    }
                }
            }
            if let Some(entry) = log.get_mut(&seat) {
                entry["offers"] = json!(made);
            }
        }
        // (4) Expiries.
        let expired = self.book.as_mut().expect("dealt").expire(b);
        for id in expired {
            self.offer_closed(ctx, id, Close::Expired, b);
        }
        for &seat in &self.dealt {
            if self.calls.contains_key(&seat) {
                continue;
            }
            if answers.contains_key(&seat) {
                self.seats[seat].results = results.remove(&seat).unwrap_or_default();
            }
        }
        for (seat, entry) in log {
            let s = &self.seats[seat];
            ctx.record(
                "pit.applied",
                json!({"round": self.round, "beat": b, "seat_id": s.id, "status": "ok",
                       "accepts": entry["accepts"], "withdraws": entry["withdraws"],
                       "offers": entry["offers"],
                       "refusals": s.results.iter().filter(|r| r.code != "ok").count()}),
                Visibility::Admin,
            );
        }
        if deals > 0 {
            self.append_filled(ctx);
        }
        self.record_checks(ctx, b);
        deals
    }

    fn offer_made(&mut self, ctx: &mut StageCtx, id: u64, b: u32) {
        let offer = self.book().offer(id).cloned().expect("just made");
        let from = self.dealt[offer.from];
        self.seats[from].stats.offers += 1;
        let to_id = offer.to.map(|t| self.seats[self.dealt[t]].id.clone());
        let to_name = offer.to.map_or("the room".to_string(), |t| {
            self.seats[self.dealt[t]].name.clone()
        });
        let from_id = self.seats[from].id.clone();
        let text = format!(
            "{} offers {to_name} {} for {}.",
            self.seats[from].name,
            words(&offer.give),
            words(&offer.get)
        );
        ctx.doc().event(
            DocEventDraft::new("offer", text)
                .seat(&from_id)
                .data(json!({
                    "offer_id": id, "from": from_id, "to": to_id, "give": offer.give,
                    "get": offer.get, "reply_to": offer.reply_to,
                })),
        );
        ctx.record(
            "pit.offer",
            json!({"round": self.round, "beat": b, "offer_id": id, "from": from_id,
                   "to": to_id, "give": offer.give, "get": offer.get,
                   "reply_to": offer.reply_to, "expires_beat": offer.expires_beat}),
            Visibility::Public,
        );
    }

    pub(super) fn offer_closed(&mut self, ctx: &mut StageCtx, id: u64, why: Close, b: u32) {
        let text = match why {
            Close::Withdrawn => format!("Offer #{id} was withdrawn."),
            Close::Expired => format!("Offer #{id} expired."),
            Close::Replaced => format!("Offer #{id} was replaced."),
            Close::Void => format!("Offer #{id} is void."),
            Close::Accepted => return,
        };
        ctx.doc().event(
            DocEventDraft::new("offer_closed", text)
                .data(json!({"offer_id": id, "reason": why.as_str()})),
        );
        ctx.record(
            "pit.offer_closed",
            json!({"round": self.round, "beat": b, "offer_id": id, "reason": why.as_str()}),
            Visibility::Public,
        );
    }

    fn refused_accept(&mut self, ctx: &mut StageCtx, seat: usize, id: u64, code: &str, b: u32) {
        self.seats[seat].stats.refused += 1;
        let seat_id = self.seats[seat].id.clone();
        if code == "taken" {
            let winner = self
                .book()
                .offer(id)
                .and_then(|o| o.taker)
                .map(|t| self.seats[self.dealt[t]].id.clone());
            let text = format!("{} reached #{id} too late.", self.seats[seat].name);
            ctx.doc().event(
                DocEventDraft::new("taken", text)
                    .seat(&seat_id)
                    .data(json!({"offer_id": id, "by": seat_id, "winner": winner})),
            );
        }
        if code == "maker_short" {
            self.offer_closed(ctx, id, Close::Void, b);
        }
        ctx.doc().event(
            DocEventDraft::new(
                "rejected",
                format!("Your accept of #{id} failed: {}.", refusal_words(code)),
            )
            .seat(&seat_id)
            .data(json!({"offer_id": id, "action": "accept", "code": code}))
            .to(Visibility::Seat(seat_id.clone())),
        );
    }

    fn settled(&mut self, ctx: &mut StageCtx, d: Settled) {
        let now = ctx.clock_ms();
        self.deal_times.insert(d.id, now);
        let (maker, taker) = (self.dealt[d.maker], self.dealt[d.taker]);
        self.seats[maker].stats.deals += 1;
        self.seats[taker].stats.deals += 1;
        self.seats[maker].stats.supplied_units += d.supplied[0];
        self.seats[taker].stats.supplied_units += d.supplied[1];
        let (maker_id, taker_id) = (self.seats[maker].id.clone(), self.seats[taker].id.clone());
        let text = format!(
            "{} takes #{}: {} for {}.",
            self.seats[taker].name,
            d.offer_id,
            words(&d.gave),
            words(&d.got)
        );
        ctx.doc().event(
            DocEventDraft::new("deal", text)
                .seat(&taker_id)
                .data(json!({
                    "deal_id": d.id, "offer_id": d.offer_id, "maker": maker_id, "taker": taker_id,
                    "gave": d.gave, "got": d.got, "supplied": d.supplied,
                })),
        );
        let (maker_bag, taker_bag, totals) = {
            let book = self.book();
            (book.bag(d.maker), book.bag(d.taker), book.totals())
        };
        ctx.record(
            "pit.settlement",
            json!({"round": self.round, "beat": d.beat, "deal_id": d.id,
                   "offer_id": d.offer_id, "maker": maker_id, "taker": taker_id,
                   "gave": d.gave, "got": d.got,
                   "bags_after": {"maker": maker_bag, "taker": taker_bag},
                   "supplied": d.supplied, "totals": totals}),
            Visibility::Public,
        );
        for &b_ix in &d.done {
            let seat = self.dealt[b_ix];
            let e = early(self.rules.early_points, self.rules.beats, d.beat);
            let (id, name) = (self.seats[seat].id.clone(), self.seats[seat].name.clone());
            ctx.doc().event(
                DocEventDraft::new(
                    "done",
                    format!("{name} is complete in beat {} (+{e} early).", d.beat),
                )
                .seat(&id)
                .data(json!({"seat_id": id, "beat": d.beat, "early": e})),
            );
            ctx.record(
                "pit.done",
                json!({"round": self.round, "seat_id": id, "beat": d.beat}),
                Visibility::Public,
            );
        }
    }

    fn record_checks(&mut self, ctx: &mut StageCtx, b: u32) {
        let (units, ok, open) = {
            let book = self.book();
            (book.totals(), book.conserved(), book.open_offers().count())
        };
        let crowd = self.crowd.check();
        ctx.record(
            "pit.checks",
            json!({"round": self.round, "beat": b, "units": units, "units_ok": ok,
                   "crowd": crowd, "open_offers": open}),
            Visibility::Admin,
        );
        self.checks = json!({"units_ok": ok, "crowd_ok": crowd["ok"]});
    }

    // ---- What a seat is told ---------------------------------------------------------------------

    pub(super) fn observe(&self, seat: usize, b: u32) -> Option<Obs> {
        let b_ix = self.seats[seat].book?;
        let book = self.book.as_ref()?;
        let s = &self.seats[seat];
        let id_of = |ix: usize| self.seats[self.dealt[ix]].id.clone();
        let you = You {
            seat_id: s.id.clone(),
            name: s.name.clone(),
            bag: book.bag(b_ix),
            target: book.targets[b_ix].clone(),
            missing: book.missing(b_ix),
            spares: book.spares(b_ix),
            tradeable: book.tradeable(b_ix),
            done: book.is_done(b_ix),
            points: self.points(seat).round(),
        };
        let seats = self
            .dealt
            .iter()
            .filter(|&&o| o != seat && self.seats[o].is_in())
            .map(|&o| {
                let ix = self.seats[o].book.expect("dealt");
                SeatObs {
                    seat_id: self.seats[o].id.clone(),
                    name: self.seats[o].name.clone(),
                    done: book.is_done(ix),
                    bag_size: total(&book.bag(ix)),
                    deals: self.seats[o].stats.deals,
                }
            })
            .collect();
        let offers = book
            .open_offers()
            .map(|o| OfferObs {
                id: o.id,
                beat: o.beat,
                from: id_of(o.from),
                to: o.to.map(id_of),
                give: o.give.clone(),
                get: o.get.clone(),
                reply_to: o.reply_to,
                expires_beat: o.expires_beat,
                fit: (o.from != b_ix && o.to.is_none_or(|t| t == b_ix))
                    .then(|| FitObs::of(&you, &o.give, &o.get)),
            })
            .collect();
        let deals = book
            .deals
            .iter()
            .map(|d| DealObs {
                id: d.id,
                offer_id: d.offer_id,
                beat: d.beat,
                maker: id_of(d.maker),
                taker: id_of(d.taker),
                gave: d.gave.clone(),
                got: d.got.clone(),
            })
            .collect();
        let reputation = self
            .dealt
            .iter()
            .filter(|&&o| o != seat && self.seats[o].is_in())
            .map(|&o| RepObs {
                seat_id: self.seats[o].id.clone(),
                claims: self.seats[o].carry.claims,
                honest_claims: self.seats[o].carry.honest_claims,
            })
            .collect();
        let room: Vec<RoomObs> = self
            .room
            .iter()
            .filter(|l| !l.struck)
            .map(|l| RoomObs {
                id: l.id,
                from: if l.crowd {
                    format!("crowd · {}", l.name)
                } else {
                    l.from.clone()
                },
                by: if l.crowd { "crowd" } else { "seat" },
                text: l.text.clone(),
                beats_ago: b.saturating_sub(l.beat.unwrap_or(0)),
            })
            .collect();
        Some(Obs {
            round: self.round,
            rounds: self.rules.rounds,
            beat: b,
            beats_left: self.rules.beats - b,
            you,
            kinds: self
                .kinds
                .iter()
                .map(|k| KindObs {
                    id: k.clone(),
                    supply: deal::count(&book.supply, k),
                })
                .collect(),
            seats,
            offers,
            deals,
            results: s.results.clone(),
            reputation,
            room: agent::cut_room(room, self.rules.room_window),
        })
    }

    // ---- The reveal -----------------------------------------------------------------------------

    fn reveal(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let b = self.beat.unwrap_or(0);
        let closed = self.book.as_mut().expect("dealt").close_all();
        for id in closed {
            self.offer_closed(ctx, id, Close::Expired, b);
        }
        let ranking = self.round_ranking();
        self.winner = ranking.first().copied().filter(|&w| self.seats[w].is_in());
        let mut per_seat = serde_json::Map::new();
        for &seat in &self.dealt {
            let p = self.points(seat);
            per_seat.insert(
                self.seats[seat].id.clone(),
                json!({"gained": p.gained, "supplied": p.supplied, "done": p.done,
                       "early": p.early, "round": p.round(),
                       "match": self.seats[seat].carry.match_points + p.round()}),
            );
        }
        ctx.record(
            "pit.points",
            json!({"round": self.round, "seats": per_seat}),
            Visibility::Public,
        );
        let mut point = vec![json!(self.round)];
        point.extend(
            (0..self.seats.len())
                .map(|s| json!(self.seats[s].carry.match_points + self.points(s).round())),
        );
        ctx.doc().append("points", Value::Array(point));
        // The pot.
        let winner_id = self.winner.map(|w| self.seats[w].id.clone());
        let last = self.round >= self.rules.rounds;
        let payout = self.crowd.pay(winner_id.as_deref(), last);
        if payout.pot > 0 {
            let text = match (&winner_id, payout.paid.len()) {
                (Some(w), n) if n > 0 => format!(
                    "Pot of {} paid to {n} who backed {}.",
                    payout.pot,
                    self.seats[self.winner.expect("a winner")].name
                ),
                _ if payout.carried > 0 => format!(
                    "Nobody backed the winner: the pot of {} carries.",
                    payout.pot
                ),
                _ => format!(
                    "Nobody backed the winner: the pot of {} goes to the house.",
                    payout.pot
                ),
            };
            ctx.doc()
                .event(DocEventDraft::new("pot_paid", text).data(json!({
                    "seat_id": winner_id, "pot": payout.pot, "winners": payout.winners,
                })));
            ctx.record(
                "pit.pot_paid",
                json!({"round": self.round, "seat_id": winner_id, "pot": payout.pot,
                       "payouts": payout.paid, "to_house": payout.to_house,
                       "carried": payout.carried}),
                Visibility::Public,
            );
        }
        self.payout = Some(payout);
        self.append_pot(ctx);
        // The dealer's solution.
        self.open_deal(ctx);
        let deals = self.book().deals.len();
        let done: Vec<String> = self
            .dealt
            .iter()
            .filter(|&&s| self.is_done(s))
            .map(|&s| self.seats[s].id.clone())
            .collect();
        let commitment = self.commitment.as_ref().map(|c| c.0.digest.clone());
        ctx.doc().event(
            DocEventDraft::new(
                "reveal",
                format!(
                    "The dealer's solution: {} swaps. The room made {deals} {}.",
                    self.plan.len(),
                    if deals == 1 { "deal" } else { "deals" }
                ),
            )
            .data(json!({"round": self.round, "commitment": commitment,
                         "plan_swaps": self.plan.len(), "deals": deals, "done": done})),
        );
        self.revealed = true;
        if let Some(b) = self.beat {
            self.record_checks(ctx, b);
        }
        let until = ctx.clock_ms() + self.rules.reveal_ms;
        self.set_phase(ctx, Phase::Reveal, Some(until));
    }

    /// Whether the opened deal hashes back to the seal published before the first beat.
    /// `None` until the round has a deal.
    pub(super) fn seal_holds(&self) -> Option<bool> {
        let (commitment, opening) = self.commitment.as_ref()?;
        Some(opening.clone().open(commitment).is_ok())
    }

    fn open_deal(&mut self, ctx: &mut StageCtx) {
        let Some((commitment, opening)) = &self.commitment else {
            return;
        };
        ctx.record(
            "pit.deal_open",
            json!({"round": self.round, "salt": opening.salt, "value": opening.value,
                   "commitment": commitment.digest,
                   "verified": self.seal_holds().unwrap_or(false)}),
            Visibility::Public,
        );
    }

    fn cancel(&mut self, ctx: &mut StageCtx) {
        self.open_deal(ctx);
    }

    // ---- Ranking and the end ---------------------------------------------------------------------

    /// The round's seats best first: round points, earlier done beat, supplied, the draw.
    /// Disqualified seats last.
    pub fn round_ranking(&self) -> Vec<usize> {
        let rows: Vec<RoundRank> = self
            .dealt
            .iter()
            .map(|&s| RoundRank {
                seat: s,
                out: !self.seats[s].is_in(),
                points: self.points(s).round(),
                done_beat: self.done_beat(s),
                supplied: self.seats[s].stats.supplied_units,
                draw: self.round_draw[s],
            })
            .collect();
        results::rank_round(&rows)
    }

    /// The match board, best first.
    pub fn match_ranking(&self) -> Vec<usize> {
        let rows: Vec<MatchRank> = (0..self.seats.len()).map(|s| self.match_rank(s)).collect();
        results::rank_match(&rows)
    }

    pub fn match_rank(&self, s: usize) -> MatchRank {
        let seat = &self.seats[s];
        let done = self.done_beat(s);
        MatchRank {
            seat: s,
            out: seat.disqualified.is_some(),
            points: seat.carry.match_points + self.points(s).round(),
            rounds_done: seat.carry.rounds_done + u32::from(done.is_some()),
            done_beats: seat.carry.done_beats + done.unwrap_or(0),
            supplied: seat.carry.supplied + self.points(s).supplied,
            draw: self.draw[s],
        }
    }

    fn voided(&mut self, ctx: &mut StageCtx) -> StageEnd {
        let text = format!(
            "Round {} is void: the dealer found no deal in {} tries.",
            self.round,
            deal::TRIES
        );
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .data(json!({"text": text, "round": self.round})),
        );
        self.phase = Phase::Over;
        self.refresh(ctx);
        ctx.publish();
        results::voided(self)
    }

    fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        self.now_ms = ctx.clock_ms();
        self.phase = Phase::Over;
        self.phase_ends = None;
        // A tie for first on the board that only the draw settled is announced.
        let board = self.match_ranking();
        if board.len() >= 2 {
            let (a, b) = (self.match_rank(board[0]), self.match_rank(board[1]));
            if !a.out
                && a.points == b.points
                && a.rounds_done == b.rounds_done
                && a.done_beats == b.done_beats
                && a.supplied == b.supplied
            {
                let text = format!(
                    "Tie on points: {} leads on the draw.",
                    self.seats[a.seat].name
                );
                let id = self.seats[a.seat].id.clone();
                ctx.doc().event(
                    DocEventDraft::new("ruling", text.clone())
                        .seat(&id)
                        .data(json!({"seat_id": id, "text": text})),
                );
            }
        }
        let winner_id = self.winner.map(|w| self.seats[w].id.clone());
        let points = self.winner.map_or(0, |w| self.points(w).round());
        let text = match self.winner {
            Some(w) => format!(
                "Round {} to {} with {points}.",
                self.round, self.seats[w].name
            ),
            None => format!("Round {} has no winner.", self.round),
        };
        ctx.doc()
            .event(DocEventDraft::new("stage_ended", text).data(json!({
                "round": self.round, "winner": winner_id, "points": points,
            })));
        self.refresh(ctx);
        ctx.publish();
        results::end(self)
    }

    // ---- Series ----------------------------------------------------------------------------------

    fn append_filled(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        let mut point = vec![json!(now), json!(self.beat.unwrap_or(0))];
        point.extend((0..self.seats.len()).map(|s| {
            json!(match (self.seats[s].book, &self.book) {
                (Some(b), Some(book)) => book.filled(b),
                _ => 0,
            })
        }));
        ctx.doc().append("filled", Value::Array(point));
    }

    pub(super) fn append_pot(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        let price = self.post_price();
        ctx.doc()
            .append("pot", json!([now, self.crowd.pot(), price]));
    }

    pub(super) fn post_price(&self) -> i64 {
        self.crowd
            .price(self.rules.post_price, self.rules.post_step)
    }
}

/// `round(early_points × (beats − b) / beats)`.
pub(crate) fn early(early_points: i64, beats: u32, b: u32) -> i64 {
    let left = beats.saturating_sub(b) as f64;
    (early_points as f64 * left / beats.max(1) as f64).round() as i64
}

pub(crate) fn claims_json(claims: &[(Claim, bool)]) -> Value {
    claims
        .iter()
        .map(|(c, honest)| {
            json!({"about": c.about.as_str(), "kind": c.kind, "count": c.count, "honest": honest})
        })
        .collect()
}

pub(crate) fn refusal_words(code: &str) -> &'static str {
    match code {
        "unknown_offer" => "there is no such open offer",
        "own_offer" => "it is your own offer",
        "not_for_you" => "it was made to another seat",
        "taken" => "another seat took it first",
        "withdrawn" => "it was withdrawn",
        "expired" => "it expired",
        "you_short" => "you are short",
        "maker_short" => "its maker no longer holds what it offered",
        "bad_to" => "it names no seat in the round",
        "empty_side" => "a side is empty",
        "same_kind" => "a kind is on both sides",
        "too_big" => "a side is too big",
        "bad_reply" => "it answers no offer",
        "uncovered" => "you do not hold what you offered",
        _ => "it was refused",
    }
}

fn sha(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
