//! One table: four desks on one exchange for one stage. Setup, the trading steps, the bell.

use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::models::{CallSpec, CallStatus, CallTag, Message, Pending, Role as MsgRole};
use botshot_kit::{
    Actor, DocEventDraft, ErrorCode, Flow, Incoming, Rng, StageCtx, StageEnd, Visibility,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::agent;
use super::bots::Role;
use super::desk::{By, GoneWhy, Happening, LETTERS, Office, Op, Refusal, Status, refusal};
use super::doc;
use super::entry::{Resolved, resolve};
use super::house::HOUSE;
use super::money::{Cents, credits, signed, whole};
use super::results;
use super::schedule::{self, Change, Kind};
use super::settings::Rules;
use super::world::{SPECS, World, pair_legs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    House,
    Console,
}

impl Control {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::House => "house",
            Self::Console => "console",
        }
    }
}

/// A house call in flight.
pub(crate) struct Call {
    pub id: String,
    pub pending: Pending,
    pub pauses: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Usage {
    pub calls: u32,
    pub ok: u32,
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
    pub superseded: u32,
    pub discarded: u32,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LastCall {
    pub call_id: String,
    pub status: &'static str,
    pub latency_ms: u64,
    pub answer: Option<Value>,
    /// Show clock when the call ended.
    pub at_ms: u64,
}

/// One of the desk head's answers and what became of its orders, for the next prompt.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Turn {
    pub at_ms: u64,
    pub radio: String,
    pub orders: Vec<(String, String)>,
}

/// Who runs a desk, and what they have done.
pub(crate) struct Head {
    /// `None` for a house filler.
    pub seat_id: Option<String>,
    pub name: String,
    pub entry: String,
    pub resolved: Resolved,
    pub control: Control,
    pub last_seat_ms: u64,
    pub console_since: Option<u64>,
    pub console_ms: u64,
    pub call: Option<Call>,
    pub last_call_ms: Option<u64>,
    /// Something happened since the last call that should bring the next one forward.
    pub nudge: bool,
    /// Start a call at the next step, gap or not.
    pub now: bool,
    pub last_call: Option<LastCall>,
    pub turns: VecDeque<Turn>,
    pub usage: Usage,
    pub reports: Vec<Value>,
    pub peak_worth: Cents,
    pub worth_minute: Cents,
    pub last_prompt: String,
}

/// An order waiting for the next step.
pub(crate) struct Queued {
    pub desk: usize,
    pub op: Op,
    pub by: By,
    pub call_id: Option<String>,
    pub note: Option<String>,
    pub reply: Option<Incoming>,
}

/// Which table this stage is and who sits at it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Layout {
    pub kind: &'static str,
    pub table: &'static str,
    /// Seats that go through from this table; 0 in the final.
    pub advance: usize,
    pub seats: Vec<String>,
    /// The house options filling the empty desks.
    pub fillers: Vec<&'static str>,
    /// Both semi-finals' seats, for the record.
    pub tables: Value,
}

pub(crate) struct Table {
    pub rules: Rules,
    pub stage: u32,
    pub layout: Layout,
    pub office: Office,
    pub heads: Vec<Head>,
    pub changes: Vec<Change>,
    pub announced: Vec<bool>,
    pub landed: Vec<bool>,
    pub resumed: Vec<bool>,
    pub scouted: BTreeSet<(usize, u32)>,
    pub queue: Vec<Queued>,
    pub radio: VecDeque<Value>,
    /// The desk ahead, since when, and why.
    pub leader: Option<(usize, u64, String)>,
    /// The order of finish, once the bell has rung.
    pub final_order: Option<Vec<usize>>,
    /// Which desks had an agent at the last step, so a desk left with none is told once.
    pub staffed: Vec<bool>,
    pub last_change: Vec<Option<(String, Value, u64)>>,
    pub phase: &'static str,
    pub setup_ms: u64,
    pub trading_ms: u64,
    pub bell_ms: u64,
    pub model: String,
    pub commitment: Commitment,
    pub opening: Opening,
    call_rng: Rng,
    tape_seq: u64,
    next_series_ms: u64,
    next_agent_series_ms: u64,
    next_ledger_ms: u64,
    next_wages_ms: u64,
    minute: u64,
    calls_started: u64,
}

/// What happens when the stage is cancelled: the schedule is opened in the record.
fn cancelled(t: &mut Table, ctx: &mut StageCtx) -> StageEnd {
    t.open_schedule(ctx);
    StageEnd::stopped()
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let rules = Rules::read(ctx.settings());
    let layout = results::layout(ctx);
    let mut t = Table::new(ctx, rules, layout);
    t.start(ctx);
    let step = t.rules.step_ms.max(1);
    let mut clock = 0;
    while clock < t.setup_ms {
        if t.wait(ctx, clock) == Flow::Stop {
            return cancelled(&mut t, ctx);
        }
        t.step(ctx, None);
        clock += step;
    }
    let ticks = t.trading_ms / step;
    t.phase = "trading";
    for tick in 0..ticks {
        if t.wait(ctx, t.setup_ms + tick * step) == Flow::Stop {
            return cancelled(&mut t, ctx);
        }
        t.step(ctx, Some(tick));
    }
    if t.wait(ctx, t.bell_ms) == Flow::Stop {
        return cancelled(&mut t, ctx);
    }
    t.bell(ctx)
}

pub(crate) fn digest(text: &str) -> String {
    let hash = Sha256::digest(text.as_bytes());
    hash.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn desk_name(letter: &str) -> String {
    format!("Desk {letter}")
}

fn a_role(role: Role) -> &'static str {
    match role {
        Role::Maker => "a maker",
        Role::Trend => "a trend agent",
        Role::Arb => "an arb",
        Role::Scout => "a scout",
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Listing => "Listing",
        Kind::Halt => "Halt",
        Kind::VolShift => "Volatility shift",
        Kind::TrendTurn => "Trend turn",
        Kind::Decouple => "Decouple",
    }
}

impl Table {
    fn new(ctx: &mut StageCtx, rules: Rules, layout: Layout) -> Self {
        let stage = ctx.stage();
        let final_stage = layout.kind == "final";
        let trading_ms = rules.trading_ms(final_stage);
        let mut chars_rng = ctx.rng("characters");
        let chars = schedule::deal(&mut chars_rng);
        let changes = schedule::draw(&rules, trading_ms, &chars, &mut ctx.rng("schedule"));
        let link_seeds: Vec<(&str, u64)> = ["OIL/GAS", "CUP/TIN"]
            .into_iter()
            .map(|p| (p, ctx.rng(&format!("link/{p}")).next_u64()))
            .collect();
        let exchange_seed = ctx.rng("exchange").next_u64();
        let mut world = World::new(
            exchange_seed,
            &rules,
            |_| true,
            |spec| chars[spec.sym],
            &link_seeds,
        );
        schedule::program(&mut world, &changes, &rules);
        let value = schedule::commitment_value(stage, &chars, &changes, &link_seeds, exchange_seed);
        let (commitment, opening) =
            Commitment::commit(&value, ctx.rng("commit").next_u64(), "the_desk/schedule");
        let office = Office::new(rules.clone(), world, 4);

        let mut heads = Vec::new();
        for seat_id in &layout.seats {
            let seat = ctx.seat(seat_id).expect("a seat at the table");
            let resolved = seat
                .entry
                .as_ref()
                .and_then(resolve)
                .unwrap_or_else(|| Resolved::of_house(&HOUSE[0]));
            let entry = seat
                .entry
                .as_ref()
                .map_or_else(String::new, super::entry::summary);
            heads.push(Head::new(
                Some(seat_id.clone()),
                seat.name.clone(),
                entry,
                resolved,
            ));
        }
        for id in &layout.fillers {
            let house = super::house::house(id).expect("a house option");
            heads.push(Head::new(
                None,
                house.label.to_string(),
                format!("House: {}", house.label),
                Resolved::of_house(house),
            ));
        }
        let n = changes.len();
        let desks = heads.len();
        let model = rules.model.clone();
        let setup_ms = rules.setup_ms;
        Self {
            stage,
            office,
            heads,
            announced: vec![false; n],
            landed: vec![false; n],
            resumed: vec![false; n],
            changes,
            scouted: BTreeSet::new(),
            queue: Vec::new(),
            radio: VecDeque::new(),
            leader: None,
            final_order: None,
            staffed: vec![false; desks],
            last_change: vec![None; SPECS.len()],
            phase: "setup",
            setup_ms,
            trading_ms,
            bell_ms: setup_ms + trading_ms,
            model,
            commitment,
            opening,
            call_rng: ctx.rng("call"),
            tape_seq: 0,
            next_series_ms: 0,
            next_agent_series_ms: 0,
            next_ledger_ms: 0,
            next_wages_ms: setup_ms + 60_000,
            minute: 0,
            calls_started: 0,
            layout,
            rules,
        }
    }

    pub fn now(&self) -> u64 {
        self.office.now_ms
    }

    pub fn desk_of_seat(&self, seat_id: &str) -> Option<usize> {
        self.heads
            .iter()
            .position(|h| h.seat_id.as_deref() == Some(seat_id))
    }

    /// Desks best first: worth, then worth at the previous whole minute, then less paid in
    /// fees, then a seeded draw. Disqualified desks last.
    pub fn ranking(&self, draw: &[u64]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.heads.len()).collect();
        order.sort_by(|&a, &b| {
            let da = self.office.desks[a].disqualified;
            let db = self.office.desks[b].disqualified;
            da.cmp(&db)
                .then(self.office.worth(b).cmp(&self.office.worth(a)))
                .then(self.heads[b].worth_minute.cmp(&self.heads[a].worth_minute))
                .then(
                    self.office.desks[a]
                        .fees_paid
                        .cmp(&self.office.desks[b].fees_paid),
                )
                .then(draw.get(a).cmp(&draw.get(b)))
        });
        order
    }

    /// Rank by worth for the live board, level desks sharing a rank and a disqualified desk
    /// last; once the bell has rung, the order of finish.
    pub fn live_rank(&self, desk: usize) -> usize {
        if let Some(order) = &self.final_order {
            return 1 + order.iter().position(|d| *d == desk).unwrap_or(desk);
        }
        let key = |d: usize| (!self.office.desks[d].disqualified, self.office.worth(d));
        let k = key(desk);
        1 + (0..self.heads.len()).filter(|&d| key(d) > k).count()
    }

    /// The desk ranked first right now: the order of finish once the bell has rung.
    pub fn first(&self) -> usize {
        if let Some(order) = &self.final_order {
            return order[0];
        }
        (0..self.heads.len())
            .max_by_key(|&d| {
                (
                    !self.office.desks[d].disqualified,
                    self.office.worth(d),
                    std::cmp::Reverse(d),
                )
            })
            .unwrap_or(0)
    }

    fn start(&mut self, ctx: &mut StageCtx) {
        ctx.record(
            "desk.tables",
            json!({"stage": self.stage, "tables": self.layout.tables, "fillers": self.layout.fillers,
                   "kind": self.layout.kind, "table": self.layout.table,
                   "desks": self.heads.iter().enumerate().map(|(d, h)| json!({
                       "desk": LETTERS[d], "seat_id": h.seat_id, "house": h.seat_id.is_none().then(|| h.resolved.id())
                   })).collect::<Vec<_>>()}),
            Visibility::Public,
        );
        for (d, h) in self.heads.iter().enumerate() {
            let system = agent::system_prompt(&self.rules, &h.resolved.brief);
            ctx.record(
                "desk.briefs",
                json!({"stage": self.stage, "desk": LETTERS[d], "seat_id": h.seat_id,
                       "entry_digest": digest(&h.resolved.brief), "house": h.resolved.id(),
                       "pace": h.resolved.knobs.pace.as_str(), "temperature": h.resolved.knobs.temperature,
                       "prompt_digest": digest(&system)}),
                Visibility::Public,
            );
        }
        ctx.record(
            "desk.schedule_commit",
            json!({"stage": self.stage, "commitment": self.commitment.digest}),
            Visibility::Public,
        );
        let names: Vec<String> = (0..self.heads.len())
            .map(|d| format!("{} {}", LETTERS[d], self.heads[d].name))
            .collect();
        let text = format!(
            "{}: four desks, {} each.",
            self.stage_title(),
            whole(self.rules.start_treasury)
        );
        ctx.doc()
            .event(DocEventDraft::new("stage_started", text).data(json!({
                "stage": self.stage, "kind": self.layout.kind, "desks": names,
                "commitment": self.commitment.digest,
            })));
        for d in 0..self.heads.len() {
            self.heads[d].peak_worth = self.office.worth(d);
            self.heads[d].worth_minute = self.office.worth(d);
            self.record_control(ctx, d, "start");
        }
        self.publish(ctx);
    }

    pub fn stage_title(&self) -> String {
        match (self.layout.kind, self.layout.table) {
            ("semi", t) => format!("Semi-final {t}"),
            _ => "The final".into(),
        }
    }

    /// Waits for `until`, answering what can be answered at once and queueing orders.
    fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Flow {
        loop {
            for incoming in ctx.actions() {
                self.receive(ctx, incoming);
            }
            if ctx.clock_ms() >= until {
                ctx.publish();
                return Flow::Go;
            }
            if ctx.wait_until(until) == Flow::Stop {
                for q in self.queue.drain(..) {
                    if let Some(reply) = q.reply {
                        reply.refuse(ErrorCode::Conflict, "stage_over: the stage was cancelled");
                    }
                }
                return Flow::Stop;
            }
        }
    }

    // ---- Actions --------------------------------------------------------------------------------

    fn receive(&mut self, ctx: &mut StageCtx, incoming: Incoming) {
        let kind = incoming.kind().to_string();
        let now = ctx.clock_ms();
        match incoming.actor.clone() {
            Actor::Spectator(_) => {
                incoming.refuse(ErrorCode::Forbidden, "forbidden: the crowd cannot act here");
            }
            Actor::Organizer => self.organizer(ctx, incoming, &kind),
            Actor::Seat(seat_id) => {
                let Some(desk) = self.desk_of_seat(&seat_id) else {
                    return incoming.refuse(
                        ErrorCode::Conflict,
                        "no_desk: you have no desk at this table",
                    );
                };
                if self.office.desks[desk].disqualified {
                    return incoming
                        .refuse(ErrorCode::Conflict, "no_desk: the desk was disqualified");
                }
                match kind.as_str() {
                    "take_desk" | "hold_desk" | "release_desk" => {
                        self.heads[desk].last_seat_ms = now;
                        match kind.as_str() {
                            "take_desk" => self.set_control(ctx, desk, Control::Console, "take"),
                            "release_desk" => {
                                self.set_control(ctx, desk, Control::House, "release")
                            }
                            _ => {}
                        }
                        incoming.ok(json!({"control": self.heads[desk].control.as_str()}));
                    }
                    "hire" | "fund" | "withdraw" | "move" | "recall" => {
                        match parse_order(&incoming.action) {
                            Err(r) => incoming.refuse(r.code, format!("{}: {}", r.name, r.text)),
                            Ok((op, note)) => {
                                self.heads[desk].last_seat_ms = now;
                                self.set_control(ctx, desk, Control::Console, "order");
                                self.queue.push(Queued {
                                    desk,
                                    op,
                                    by: By::Console,
                                    call_id: None,
                                    note,
                                    reply: Some(incoming),
                                });
                            }
                        }
                    }
                    "ruling" | "disqualify" => incoming.refuse(
                        ErrorCode::Forbidden,
                        "forbidden: only the organizer may do that",
                    ),
                    other => incoming.refuse(
                        ErrorCode::BadRequest,
                        format!("unknown_action: The Desk has no action {other:?}"),
                    ),
                }
            }
        }
    }

    fn organizer(&mut self, ctx: &mut StageCtx, incoming: Incoming, kind: &str) {
        let action = incoming.action.clone();
        let seat_id = action
            .get("seat_id")
            .and_then(Value::as_str)
            .map(str::to_string);
        match kind {
            "ruling" => {
                let text = action
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|t| botshot_kit::chat::clean(t, 400))
                    .unwrap_or_default();
                if text.is_empty() {
                    return incoming.refuse(ErrorCode::BadRequest, "bad_text: a ruling needs text");
                }
                let mut draft = DocEventDraft::new("ruling", text.clone())
                    .data(json!({"seat_id": seat_id, "text": text}));
                if let Some(s) = &seat_id {
                    draft = draft.seat(s);
                }
                let id = ctx.doc().event(draft);
                incoming.ok(json!({"event_id": id}));
            }
            "release_desk" | "disqualify" => {
                let Some(seat_id) = seat_id else {
                    return incoming.refuse(ErrorCode::NotFound, "unknown_seat: name a seat_id");
                };
                if ctx.seat(&seat_id).is_none() {
                    return incoming.refuse(
                        ErrorCode::NotFound,
                        format!("unknown_seat: no seat {seat_id:?}"),
                    );
                }
                let Some(desk) = self.desk_of_seat(&seat_id) else {
                    return incoming.refuse(
                        ErrorCode::Conflict,
                        "no_desk: that seat has no desk at this table",
                    );
                };
                if kind == "release_desk" {
                    self.set_control(ctx, desk, Control::House, "organizer");
                    incoming.ok(json!({"control": self.heads[desk].control.as_str()}));
                } else {
                    let reason = action
                        .get("reason")
                        .and_then(Value::as_str)
                        .map(|t| botshot_kit::chat::clean(t, 200))
                        .unwrap_or_default();
                    self.disqualify(ctx, desk, &reason);
                    incoming.ok(json!({"seat_id": seat_id}));
                }
            }
            other => incoming.refuse(
                ErrorCode::BadRequest,
                format!("unknown_action: the organizer has no action {other:?} here"),
            ),
        }
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, desk: usize, reason: &str) {
        if self.office.desks[desk].disqualified {
            return;
        }
        self.office.now_ms = self.office.now_ms.max(ctx.clock_ms().min(self.bell_ms));
        if let Some(call) = self.heads[desk].call.take() {
            self.supersede(desk, call);
        }
        let ids = self.office.disqualify(desk);
        for i in ids {
            self.record_agent(ctx, i);
        }
        let mut retained = Vec::new();
        for q in self.queue.drain(..) {
            if q.desk == desk {
                if let Some(reply) = q.reply {
                    reply.refuse(ErrorCode::Conflict, "no_desk: the desk was disqualified");
                }
            } else {
                retained.push(q);
            }
        }
        self.queue = retained;
        let letter = LETTERS[desk];
        let text = if reason.is_empty() {
            format!("{} is disqualified.", desk_name(letter))
        } else {
            format!("{} is disqualified: {reason}", desk_name(letter))
        };
        let mut draft = DocEventDraft::new("ruling", text.clone()).data(
            json!({"seat_id": self.heads[desk].seat_id, "text": text, "cause": "disqualify"}),
        );
        if let Some(s) = &self.heads[desk].seat_id {
            draft = draft.seat(s);
        }
        ctx.doc().event(draft);
    }

    fn supersede(&mut self, desk: usize, call: Call) {
        let at_ms = self.now();
        let h = &mut self.heads[desk];
        h.usage.superseded += 1;
        h.last_call = Some(LastCall {
            call_id: call.id,
            status: "superseded",
            latency_ms: 0,
            at_ms,
            answer: None,
        });
    }

    fn set_control(&mut self, ctx: &mut StageCtx, desk: usize, control: Control, cause: &str) {
        let now = ctx.clock_ms();
        if self.heads[desk].control == control {
            return;
        }
        match control {
            Control::Console => {
                if let Some(call) = self.heads[desk].call.take() {
                    self.supersede(desk, call);
                }
                self.heads[desk].console_since = Some(now);
            }
            Control::House => {
                let h = &mut self.heads[desk];
                if let Some(since) = h.console_since.take() {
                    h.console_ms += now.saturating_sub(since);
                }
                h.now = true;
            }
        }
        self.heads[desk].control = control;
        let letter = LETTERS[desk];
        let text = match (control, cause) {
            (Control::Console, _) => format!("A person takes {}.", desk_name(letter)),
            (Control::House, "idle") => format!(
                "{} goes back to its house desk head: the console went quiet.",
                desk_name(letter)
            ),
            (Control::House, _) => {
                format!("{} goes back to its house desk head.", desk_name(letter))
            }
        };
        let mut draft = DocEventDraft::new("control", text).data(json!({
            "desk": letter, "control": control.as_str(), "cause": cause}));
        if let Some(s) = &self.heads[desk].seat_id {
            draft = draft.seat(s);
        }
        ctx.doc().event(draft);
        self.record_control(ctx, desk, cause);
    }

    fn record_control(&self, ctx: &mut StageCtx, desk: usize, cause: &str) {
        ctx.record(
            "desk.control",
            json!({"desk": LETTERS[desk], "seat_id": self.heads[desk].seat_id,
                   "control": self.heads[desk].control.as_str(), "cause": cause,
                   "at_ms": ctx.clock_ms()}),
            Visibility::Public,
        );
    }

    // ---- The step -------------------------------------------------------------------------------

    /// One step. `tick` is `None` in setup, where only house answers and orders run.
    fn step(&mut self, ctx: &mut StageCtx, tick: Option<u64>) {
        let now = ctx.clock_ms();
        self.office.begin_step(now);
        // Console seats that went quiet go back to the house.
        for d in 0..self.heads.len() {
            let h = &self.heads[d];
            if h.control == Control::Console
                && now.saturating_sub(h.last_seat_ms) >= self.rules.console_idle_ms
            {
                self.set_control(ctx, d, Control::House, "idle");
            }
        }
        // (1) finished house calls.
        self.collect(ctx);
        // (2) orders, in arrival order.
        self.apply_orders(ctx, tick);
        if let Some(tick) = tick {
            // (3) announcements and scout reports.
            self.announce(ctx);
            // (4) the game's own fair-value moves, then the followers' fairs.
            for i in 0..self.changes.len() {
                let c = &self.changes[i];
                match c.kind {
                    Kind::Decouple if c.tick == tick => {
                        if let Some(p) = self.office.world.pair_index(&c.target) {
                            let steps = self.rules.steps(self.rules.decouple_ms);
                            self.office.world.decouple(p, c.size, steps);
                        }
                    }
                    Kind::Halt if c.end_tick == Some(tick) => {
                        if let Some(m) = self.office.world.index(&c.target)
                            && self.office.world.mkts[m].spec.follows.is_some()
                        {
                            self.office.world.shock_follower(m, c.size);
                        }
                    }
                    _ => {}
                }
            }
            self.office.world.link();
            // (5) agents act. (6) the exchange steps.
            self.office.act();
            self.office.world.advance();
            self.land(ctx, tick);
            self.record_fills(ctx, tick);
            // (7) wages, arrears, blow-outs, moves, sweeps.
            let happenings = self.office.settle();
            self.report(ctx, &happenings);
            self.office.trail();
            // (8) worth and series.
            self.track(ctx);
        }
        // The leader and the empty desks every step, setup included: a hire's fee moves worth.
        self.lead(ctx);
        self.staffing(ctx);
        self.start_calls(ctx);
        self.publish(ctx);
    }

    fn collect(&mut self, ctx: &mut StageCtx) {
        let pauses = ctx.pauses();
        for d in 0..self.heads.len() {
            let Some(call) = self.heads[d].call.as_mut() else {
                continue;
            };
            if call.pauses != pauses {
                // A pause holds the clock but not the call's deadline: start afresh.
                let call = self.heads[d].call.take().expect("a call");
                let h = &mut self.heads[d];
                h.usage.discarded += 1;
                h.now = true;
                h.last_call = Some(LastCall {
                    call_id: call.id,
                    status: "late",
                    latency_ms: 0,
                    at_ms: ctx.clock_ms(),
                    answer: None,
                });
                continue;
            }
            let Some(result) = call.pending.try_take() else {
                continue;
            };
            let call = self.heads[d].call.take().expect("a call");
            let h = &mut self.heads[d];
            h.usage.prompt_tokens += result.usage.prompt_tokens;
            h.usage.completion_tokens += result.usage.completion_tokens;
            h.usage.cost_usd += result.usage.cost_usd.unwrap_or(0.0);
            let status = match result.status {
                CallStatus::Ok => "ok",
                CallStatus::Invalid => "invalid",
                CallStatus::Late => "late",
                CallStatus::Failed => "failed",
            };
            h.last_call = Some(LastCall {
                call_id: call.id.clone(),
                status,
                latency_ms: result.latency_ms,
                at_ms: ctx.clock_ms(),
                answer: result.json.clone(),
            });
            match result.status {
                CallStatus::Ok => {
                    h.usage.ok += 1;
                    let answer = result.json.unwrap_or(Value::Null);
                    let (radio, ops) = agent::read_answer(&answer, self.rules.max_orders_per_turn);
                    let radio = botshot_kit::chat::clean(&radio, 160);
                    h.turns.push_back(Turn {
                        at_ms: ctx.clock_ms(),
                        radio: radio.clone(),
                        orders: Vec::new(),
                    });
                    while h.turns.len() > 3 {
                        h.turns.pop_front();
                    }
                    if ops.is_empty() {
                        if !radio.is_empty() {
                            self.broadcast(ctx, d, By::House, &radio, &[]);
                        }
                    } else {
                        for (k, op) in ops.into_iter().enumerate() {
                            self.queue.push(Queued {
                                desk: d,
                                op,
                                by: By::House,
                                call_id: Some(call.id.clone()),
                                note: (k == 0 && !radio.is_empty()).then(|| radio.clone()),
                                reply: None,
                            });
                        }
                    }
                }
                CallStatus::Invalid => h.usage.invalid += 1,
                CallStatus::Late => h.usage.late += 1,
                CallStatus::Failed => {
                    h.usage.failed += 1;
                    h.now = true;
                }
            }
        }
    }

    fn apply_orders(&mut self, ctx: &mut StageCtx, tick: Option<u64>) {
        let queue = std::mem::take(&mut self.queue);
        // Radio lines go out once per desk and sender, with every order they came with.
        let mut lines: Vec<(usize, By, String, Vec<String>)> = Vec::new();
        for q in queue {
            let result = self.office.apply(q.desk, &q.op);
            self.after_order(ctx, &q, &result, tick);
            if result.is_ok() || q.by == By::House {
                let short = q.op.short();
                let idx = lines
                    .iter()
                    .position(|(d, by, _, _)| *d == q.desk && *by == q.by);
                match idx {
                    Some(i) => {
                        if result.is_ok() {
                            lines[i].3.push(short);
                        }
                        if let Some(n) = &q.note
                            && lines[i].2.is_empty()
                        {
                            lines[i].2 = n.clone();
                        }
                    }
                    None => lines.push((
                        q.desk,
                        q.by,
                        q.note.clone().unwrap_or_default(),
                        if result.is_ok() { vec![short] } else { vec![] },
                    )),
                }
            }
            match (q.reply, result) {
                (Some(reply), Ok(applied)) => reply.ok(applied.result),
                (Some(reply), Err(r)) => {
                    reply.refuse(r.code, format!("{}: {}", r.name, r.text));
                }
                (None, _) => {}
            }
        }
        for (d, by, text, orders) in lines {
            if !text.is_empty() || !orders.is_empty() {
                self.broadcast(ctx, d, by, &text, &orders);
            }
        }
    }

    fn after_order(
        &mut self,
        ctx: &mut StageCtx,
        q: &Queued,
        result: &Result<super::desk::Applied, Refusal>,
        tick: Option<u64>,
    ) {
        let d = q.desk;
        let letter = LETTERS[d];
        let now = ctx.clock_ms();
        let (accepted, reason, fee) = match result {
            Ok(a) => (true, None, a.fee),
            Err(r) => (false, Some(r.name), 0),
        };
        ctx.record(
            "desk.order",
            json!({"at_ms": now, "step": tick, "desk": letter, "by": q.by.as_str(),
                   "call_id": q.call_id, "op": q.op.name(), "fields": q.op.fields(),
                   "accepted": accepted, "reason": reason, "fee": credits(fee),
                   "treasury_after": credits(self.office.treasury(d))}),
            Visibility::Public,
        );
        // The desk head's own record of what came of its orders.
        if q.by == By::House
            && let Some(turn) = self.heads[d].turns.back_mut()
        {
            let outcome = match result {
                Ok(a) => {
                    let id = &self.office.agents[a.agent].id;
                    format!("done ({id})")
                }
                Err(r) => format!("refused: {}: {}", r.name, r.text),
            };
            turn.orders.push((q.op.short(), outcome));
        }
        match result {
            Ok(applied) => {
                ctx.doc()
                    .append("orders", json!([now, letter, q.op.name(), credits(fee)]));
                let a = &self.office.agents[applied.agent];
                let (kind, text, data) = match &q.op {
                    Op::Hire { capital, .. } => (
                        "hired",
                        if *capital > 0 && a.role != Role::Scout {
                            format!(
                                "{} hires {} on {} with {}.",
                                desk_name(letter),
                                a_role(a.role),
                                a.target,
                                whole(*capital)
                            )
                        } else {
                            format!(
                                "{} hires {} on {}.",
                                desk_name(letter),
                                a_role(a.role),
                                a.target
                            )
                        },
                        json!({"desk": letter, "agent_id": a.id, "role": a.role.as_str(),
                               "target": a.target, "amount": credits(a.capital), "fee": credits(fee),
                               "by": q.by.as_str()}),
                    ),
                    Op::Fund { amount, .. } | Op::Withdraw { amount, .. } => {
                        let funded = matches!(q.op, Op::Fund { .. });
                        (
                            if funded { "funded" } else { "withdrawn" },
                            format!(
                                "{} {} {} {} {}.",
                                desk_name(letter),
                                if funded { "puts" } else { "takes" },
                                whole(*amount),
                                if funded { "into" } else { "out of" },
                                a.id
                            ),
                            json!({"desk": letter, "agent_id": a.id, "role": a.role.as_str(),
                                   "target": a.target, "amount": credits(*amount), "fee": credits(fee),
                                   "by": q.by.as_str()}),
                        )
                    }
                    Op::Move { target, .. } => {
                        let from = a.target.clone();
                        (
                            "moved",
                            format!(
                                "{} moves its {} agent from {} to {}.",
                                desk_name(letter),
                                a.role.as_str(),
                                from,
                                target
                            ),
                            json!({"desk": letter, "agent_id": a.id, "from": from, "to": target,
                                   "fee": credits(fee), "by": q.by.as_str()}),
                        )
                    }
                    Op::Recall { .. } => (
                        "recalled",
                        format!(
                            "{} recalls its {} agent on {}.",
                            desk_name(letter),
                            a.role.as_str(),
                            a.target
                        ),
                        json!({"desk": letter, "agent_id": a.id, "from": a.target, "to": null,
                               "fee": credits(fee), "by": q.by.as_str()}),
                    ),
                };
                let mut draft = DocEventDraft::new(kind, text).data(data);
                if let Some(s) = &self.heads[d].seat_id {
                    draft = draft.seat(s);
                }
                ctx.doc().event(draft);
                let i = applied.agent;
                if !matches!(q.op, Op::Fund { .. } | Op::Withdraw { .. }) {
                    self.record_agent(ctx, i);
                }
            }
            Err(r) => {
                self.office.desks[d].stats.rejected += 1;
                if let Some(s) = self.heads[d].seat_id.clone() {
                    let op = q.op.name();
                    let text = format!("{} refused: {}.", capitalise(op), r.text);
                    let mut data = json!({"op": op, "reason": r.name});
                    if let Some(max) = r.max {
                        data["max"] = json!(credits(max));
                    }
                    ctx.doc().event(
                        DocEventDraft::new("rejected", text)
                            .seat(&s)
                            .data(data)
                            .to(Visibility::Seat(s.clone())),
                    );
                }
            }
        }
    }

    fn broadcast(
        &mut self,
        ctx: &mut StageCtx,
        desk: usize,
        by: By,
        text: &str,
        orders: &[String],
    ) {
        let letter = LETTERS[desk];
        let now = ctx.clock_ms();
        let line = json!({"at_ms": now, "desk": letter, "by": by.as_str(), "text": text,
                          "orders": orders});
        self.radio.push_back(line);
        while self.radio.len() > 12 {
            self.radio.pop_front();
        }
        let shown = if text.is_empty() {
            format!("{letter}: {}", orders.join(", "))
        } else {
            format!("{letter}: \"{text}\"")
        };
        let mut draft = DocEventDraft::new("radio", shown).data(json!({
            "desk": letter, "by": by.as_str(), "orders": orders,
            "from": format!("{} ({})", desk_name(letter), self.heads[desk].name), "text": text}));
        if let Some(s) = &self.heads[desk].seat_id {
            draft = draft.seat(s);
        }
        ctx.doc().event(draft);
    }

    /// Public warnings and scout reports that are due.
    fn announce(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        for i in 0..self.changes.len() {
            let c = self.changes[i].clone();
            if self.landed[i] {
                continue;
            }
            let lead = if c.kind == Kind::Listing {
                self.rules.listing_notice_ms
            } else {
                self.rules.public_lead_ms
            };
            if !self.announced[i] && now + lead >= c.at_ms {
                self.announced[i] = true;
                let lands_in = c.at_ms.saturating_sub(now);
                let text = format!(
                    "{} coming on {} in {} s.",
                    kind_name(c.kind),
                    c.target,
                    lands_in.div_ceil(1000)
                );
                ctx.doc().event(DocEventDraft::new("announced", text).data(json!({
                    "id": c.id, "kind": c.kind.as_str(), "target": c.target, "lands_in_ms": lands_in})));
                self.nudge_where(&c.target);
            }
            if now + self.rules.scout_lead_ms >= c.at_ms {
                for d in 0..self.heads.len() {
                    if self.scouted.contains(&(d, c.id)) {
                        continue;
                    }
                    let has_scout = self.office.desk_agents(d).any(|(_, a)| {
                        a.role == Role::Scout && a.status == Status::Working && a.target == c.sector
                    });
                    if !has_scout {
                        continue;
                    }
                    self.scouted.insert((d, c.id));
                    let lands_in = c.at_ms.saturating_sub(now);
                    let report = json!({"id": c.id, "kind": c.kind.as_str(), "target": c.target,
                                        "lands_at_ms": c.at_ms, "lands_in_ms": lands_in,
                                        "detail": c.detail});
                    self.heads[d].reports.push(report);
                    self.heads[d].nudge = true;
                    if let Some(s) = self.heads[d].seat_id.clone() {
                        let text = format!("Scout: {}", scout_text(&c, lands_in));
                        ctx.doc().event(
                            DocEventDraft::new("scout_report", text)
                                .seat(&s)
                                .data(json!({"id": c.id, "kind": c.kind.as_str(),
                                             "target": c.target, "lands_in_ms": lands_in,
                                             "detail": c.detail}))
                                .to(Visibility::Seat(s.clone())),
                        );
                    }
                }
            }
        }
    }

    /// Brings forward the next call of every desk with an agent on `target`.
    fn nudge_where(&mut self, target: &str) {
        let legs: Vec<&str> = match pair_legs(target) {
            Some((l, f)) => vec![l, f],
            None => vec![target],
        };
        for d in 0..self.heads.len() {
            let touches = self.office.desk_agents(d).any(|(_, a)| {
                a.active()
                    && (a.target == target
                        || legs.contains(&a.target.as_str())
                        || pair_legs(&a.target)
                            .is_some_and(|(l, f)| legs.contains(&l) || legs.contains(&f)))
            });
            if touches {
                self.heads[d].nudge = true;
            }
        }
    }

    /// Changes that landed with this step, and halts that reopened.
    fn land(&mut self, ctx: &mut StageCtx, tick: u64) {
        let now = ctx.clock_ms();
        for i in 0..self.changes.len() {
            let c = self.changes[i].clone();
            if c.tick == tick && !self.landed[i] {
                self.landed[i] = true;
                if let (Some(after), Some(m)) = (c.after, self.office.world.index(&c.target)) {
                    self.office.world.mkts[m].state = after;
                }
                ctx.record(
                    "desk.change",
                    json!({"id": c.id, "kind": c.kind.as_str(), "target": c.target,
                           "at_ms": c.at_ms, "step": tick + 1, "detail": c.detail}),
                    Visibility::Public,
                );
                let text = landed_text(&c);
                ctx.doc()
                    .event(DocEventDraft::new(c.kind.landed(), text).data(json!({
                    "id": c.id, "target": c.target, "detail": c.detail})));
                for sym in schedule::legs(&c.target) {
                    if let Some(k) = SPECS.iter().position(|s| s.sym == sym) {
                        self.last_change[k] =
                            Some((c.kind.landed().to_string(), c.detail.clone(), now));
                    }
                }
                self.nudge_where(&c.target);
            }
            if c.kind == Kind::Halt && c.end_tick == Some(tick) && !self.resumed[i] {
                self.resumed[i] = true;
                let text = format!(
                    "{} reopens {:.1}% {}.",
                    c.target,
                    (c.size * 100.0).abs(),
                    if c.size >= 0.0 { "higher" } else { "lower" }
                );
                ctx.doc()
                    .event(DocEventDraft::new("resumed", text).data(json!({
                    "id": c.id, "target": c.target, "detail": c.detail})));
                if let Some(k) = SPECS.iter().position(|s| s.sym == c.target) {
                    self.last_change[k] = Some(("resumed".into(), c.detail.clone(), now));
                }
                self.nudge_where(&c.target);
            }
        }
    }

    fn record_fills(&mut self, ctx: &mut StageCtx, tick: u64) {
        let rows = self.office.fills_since(self.tape_seq);
        if let Some(last) = self.office.world.ex.tape().last() {
            self.tape_seq = last.seq;
        }
        if !rows.is_empty() {
            ctx.record(
                "desk.fills",
                json!({"step": tick + 1, "at_ms": ctx.clock_ms(), "rows": rows}),
                Visibility::Public,
            );
        }
    }

    pub fn record_agent(&self, ctx: &mut StageCtx, agent: usize) {
        let a = &self.office.agents[agent];
        ctx.record(
            "desk.agent",
            json!({"agent_id": a.id, "desk": LETTERS[a.desk], "account": a.bot.account.0,
                   "role": a.role.as_str(), "target": a.target, "status": a.status.as_str(),
                   "why": a.gone_why.map(GoneWhy::as_str), "at_ms": self.office.now_ms,
                   "step": self.office.world.ex.current_step(), "capital": credits(a.capital),
                   "pay_from_ms": a.pay_from_ms, "pay_to_ms": a.pay_to_ms}),
            Visibility::Public,
        );
    }

    fn report(&mut self, ctx: &mut StageCtx, happenings: &[Happening]) {
        for h in happenings {
            match *h {
                Happening::Moved { agent } | Happening::Gone { agent } => {
                    self.record_agent(ctx, agent);
                    if matches!(h, Happening::Gone { .. }) {
                        let a = &self.office.agents[agent];
                        let letter = LETTERS[a.desk];
                        let pnl = a.final_pnl;
                        let text = format!(
                            "{} is off the desk: {} traded, {} in wages.",
                            a.id,
                            signed(pnl),
                            whole(a.wages_paid)
                        );
                        let data = json!({"desk": letter, "agent_id": a.id,
                                          "why": a.gone_why.map(GoneWhy::as_str),
                                          "swept": credits(a.swept), "pnl": credits(pnl),
                                          "wages_paid": credits(a.wages_paid)});
                        let rows = json!([{"agent_id": a.id,
                            "active_ms": a.pay_to_ms.unwrap_or(self.now()).saturating_sub(a.pay_from_ms),
                            "paid": credits(a.wages_paid)}]);
                        let mut draft = DocEventDraft::new("agent_gone", text).data(data);
                        if let Some(s) = &self.heads[a.desk].seat_id {
                            draft = draft.seat(s);
                        }
                        ctx.doc().event(draft);
                        ctx.record(
                            "desk.wages",
                            json!({"desk": letter, "at_ms": self.now(), "rows": rows}),
                            Visibility::Public,
                        );
                    }
                }
                Happening::BlownOut { agent, equity } => {
                    self.record_agent(ctx, agent);
                    let a = &self.office.agents[agent];
                    let d = a.desk;
                    let text = format!(
                        "{}'s {} agent on {} blows out at {} of {}.",
                        desk_name(LETTERS[d]),
                        a.role.as_str(),
                        a.target,
                        whole(equity),
                        whole(a.capital)
                    );
                    let data = json!({"desk": LETTERS[d], "agent_id": a.id, "equity": credits(equity),
                                      "capital": credits(a.capital),
                                      "treasury": credits(self.office.treasury(d))});
                    self.desk_event(ctx, d, "blown_out", text, data);
                    self.heads[d].nudge = true;
                }
                Happening::Walkout { agent } => {
                    self.record_agent(ctx, agent);
                    let a = &self.office.agents[agent];
                    let d = a.desk;
                    let text = format!(
                        "{} can't make payroll: its {} {} walks out.",
                        desk_name(LETTERS[d]),
                        a.target,
                        a.role.as_str()
                    );
                    let data = json!({"desk": LETTERS[d], "agent_id": a.id,
                                      "equity": credits(self.office.equity(agent)),
                                      "capital": credits(a.capital),
                                      "treasury": credits(self.office.treasury(d))});
                    self.desk_event(ctx, d, "walkout", text, data);
                    self.heads[d].nudge = true;
                }
                Happening::Arrears { desk } => {
                    let text = format!(
                        "{} is in arrears: its treasury is at {}.",
                        desk_name(LETTERS[desk]),
                        whole(self.office.treasury(desk))
                    );
                    let data = json!({"desk": LETTERS[desk], "agent_id": null, "equity": null,
                                      "capital": null,
                                      "treasury": credits(self.office.treasury(desk))});
                    self.desk_event(ctx, desk, "arrears", text, data);
                    self.heads[desk].nudge = true;
                }
            }
        }
    }

    fn desk_event(&self, ctx: &mut StageCtx, desk: usize, kind: &str, text: String, data: Value) {
        let mut draft = DocEventDraft::new(kind, text).data(data);
        if let Some(s) = &self.heads[desk].seat_id {
            draft = draft.seat(s);
        }
        ctx.doc().event(draft);
    }

    /// Worth, peaks, the minute marks, series, the leader and the periodic record frames.
    fn track(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        let worths: Vec<Cents> = (0..self.heads.len())
            .map(|d| self.office.worth(d))
            .collect();
        for (d, w) in worths.iter().enumerate() {
            self.heads[d].peak_worth = self.heads[d].peak_worth.max(*w);
        }
        let minute = now.saturating_sub(self.setup_ms) / 60_000;
        if minute > self.minute {
            self.minute = minute;
            for (d, w) in worths.iter().enumerate() {
                self.heads[d].worth_minute = *w;
            }
        }
        if now >= self.next_series_ms {
            self.next_series_ms = now + 2_000;
            for (d, w) in worths.iter().enumerate() {
                ctx.doc()
                    .append(&format!("worth:{}", LETTERS[d]), json!([now, credits(*w)]));
            }
            for m in 0..self.office.world.mkts.len() {
                if self.office.world.status(m) != botshot_exchange::MarketStatus::NotListed {
                    let sym = self.office.world.mkts[m].spec.sym;
                    let mark = super::money::round_to(self.office.world.mark(m), 2);
                    ctx.doc().append(&format!("mark:{sym}"), json!([now, mark]));
                }
            }
        }
        if now >= self.next_agent_series_ms {
            self.next_agent_series_ms = now + 5_000;
            for i in 0..self.office.agents.len() {
                if self.office.agents[i].active() {
                    let id = self.office.agents[i].id.clone();
                    let (e, p) = (self.office.equity(i), self.office.pnl(i));
                    ctx.doc()
                        .append(&format!("agent:{id}"), json!([now, credits(e), credits(p)]));
                }
            }
        }
        if now >= self.next_ledger_ms {
            self.next_ledger_ms = now + 10_000;
            ctx.record("desk.ledger", self.office.check(), Visibility::Public);
        }
        if now >= self.next_wages_ms {
            self.next_wages_ms += 60_000;
            self.record_wages(ctx);
        }
    }

    fn record_wages(&self, ctx: &mut StageCtx) {
        for (d, letter) in LETTERS.iter().enumerate().take(self.heads.len()) {
            let rows: Vec<Value> = self
                .office
                .desk_agents(d)
                .filter(|(_, a)| a.active())
                .map(|(_, a)| {
                    json!({"agent_id": a.id,
                           "active_ms": a.pay_to_ms.unwrap_or(self.now()).min(self.now()).saturating_sub(a.pay_from_ms),
                           "paid": credits(a.wages_paid)})
                })
                .collect();
            if !rows.is_empty() {
                ctx.record(
                    "desk.wages",
                    json!({"desk": letter, "at_ms": self.now(), "rows": rows}),
                    Visibility::Public,
                );
            }
        }
    }

    /// The best agent of a desk, as the leader banner shows it: `trend NET +4,100`.
    fn best_agent(&self, desk: usize) -> Option<(Cents, String)> {
        self.office
            .desk_agents(desk)
            .filter(|(_, a)| a.role != Role::Scout)
            .map(|(i, a)| (self.office.pnl(i), a))
            .max_by_key(|(p, a)| (*p, std::cmp::Reverse(a.id.clone())))
            .map(|(p, a)| (p, format!("{} {} {}", a.role.as_str(), a.target, signed(p))))
    }

    /// Why a desk leads, in a few words: whichever of trading, wages and fees puts it furthest
    /// ahead of the next desk. Early in a stage that is usually what it has not spent.
    pub fn why(&self, desk: usize) -> String {
        let o = &self.office;
        let trading = |d: usize| -> Cents { o.desk_agents(d).map(|(i, _)| o.pnl(i)).sum() };
        let next = (0..self.heads.len())
            .filter(|&d| d != desk && !o.desks[d].disqualified)
            .max_by_key(|&d| (o.worth(d), std::cmp::Reverse(d)));
        let best = self.best_agent(desk);
        let Some(next) = next else {
            return best.map_or_else(|| "cash in the treasury".into(), |(_, w)| w);
        };
        let them = desk_name(LETTERS[next]);
        let by_trading = trading(desk) - trading(next);
        let by_fees = o.desks[next].fees_paid - o.desks[desk].fees_paid;
        let by_wages = o.desks[next].wages_paid - o.desks[desk].wages_paid;
        if by_trading >= by_fees.max(by_wages) && by_trading > 0 {
            // One agent is the reason only when it made at least half the margin.
            return match best {
                Some((p, w)) if p > 0 && 2 * p >= by_trading => w,
                _ => format!(
                    "trading {} to {them}'s {}",
                    signed(trading(desk)),
                    signed(trading(next))
                ),
            };
        }
        if by_fees >= by_wages && by_fees > 0 {
            return format!("{} less in fees than {them}", whole(by_fees));
        }
        if by_wages > 0 {
            return format!("{} less in wages than {them}", whole(by_wages));
        }
        if o.worth(desk) == o.worth(next) {
            return format!("level with {them}, first by desk order");
        }
        best.map_or_else(|| "cash in the treasury".into(), |(_, w)| w)
    }

    /// Keeps `leader` on the desk ranked first, at every step and at the bell.
    pub(crate) fn lead(&mut self, ctx: &mut StageCtx) {
        let best = self.first();
        let now = ctx.clock_ms();
        match &self.leader {
            Some((d, _, _)) if *d == best => {
                let why = self.why(best);
                if let Some(l) = self.leader.as_mut() {
                    l.2 = why;
                }
            }
            _ => {
                // Everyone is level at the start: the first leader is the first to pull ahead.
                let worths: Vec<Cents> = (0..self.heads.len())
                    .filter(|&d| !self.office.desks[d].disqualified)
                    .map(|d| self.office.worth(d))
                    .collect();
                if self.leader.is_none()
                    && self.final_order.is_none()
                    && worths.iter().all(|w| *w == worths[0])
                {
                    return;
                }
                let why = self.why(best);
                let letter = LETTERS[best];
                let text = format!("{} leads: {}.", desk_name(letter), why);
                ctx.doc()
                    .event(DocEventDraft::new("lead_change", text).data(json!({
                    "desk": letter, "worth": credits(self.office.worth(best)), "why": why})));
                self.leader = Some((best, now, why));
            }
        }
    }

    /// A desk whose last agent has left gets one `desk_empty` event: on screen it is a desk
    /// standing in cash, out of the race unless it hires again.
    fn staffing(&mut self, ctx: &mut StageCtx) {
        for (d, letter) in LETTERS.iter().copied().enumerate().take(self.heads.len()) {
            let mut last: Option<(u64, GoneWhy)> = None;
            let mut working = false;
            for (_, a) in self.office.desk_agents(d) {
                if a.active() {
                    working = true;
                } else if let (Some(at), Some(why)) = (a.gone_ms, a.gone_why)
                    && last.is_none_or(|(t, _)| at >= t)
                {
                    last = Some((at, why));
                }
            }
            let was = std::mem::replace(&mut self.staffed[d], working);
            if !was || working || self.office.desks[d].disqualified {
                continue;
            }
            let how = match last.map(|(_, w)| w) {
                Some(GoneWhy::BlownOut) => "its last agent blew out",
                Some(GoneWhy::Walkout) => "its last agent walked out over unpaid wages",
                _ => "its last agent was recalled",
            };
            let treasury = self.office.treasury(d);
            let text = format!(
                "{} has no agents left: {how}. It sits on {} in cash.",
                desk_name(letter),
                whole(treasury)
            );
            let data = json!({"desk": letter, "why": last.map(|(_, w)| w.as_str()),
                              "treasury": credits(treasury), "worth": credits(self.office.worth(d))});
            self.desk_event(ctx, d, "desk_empty", text, data);
        }
    }

    // ---- House calls ----------------------------------------------------------------------------

    fn start_calls(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        if now >= self.bell_ms {
            return;
        }
        for d in 0..self.heads.len() {
            let h = &self.heads[d];
            if h.control != Control::House || h.call.is_some() || self.office.desks[d].disqualified
            {
                continue;
            }
            let interval = h
                .resolved
                .knobs
                .pace
                .interval(self.rules.think_ms)
                .max(self.rules.min_gap_ms);
            let due = match h.last_call_ms {
                None => true,
                Some(_) if h.now => true,
                Some(last) => {
                    let since = now.saturating_sub(last);
                    since >= self.rules.min_gap_ms && (since >= interval || h.nudge)
                }
            };
            if due {
                self.call(ctx, d);
            }
        }
    }

    fn call(&mut self, ctx: &mut StageCtx, desk: usize) {
        let now = ctx.clock_ms();
        self.calls_started += 1;
        let id = format!("{}-{}-{}", self.stage, LETTERS[desk], self.calls_started);
        let observation = agent::observation(self, desk);
        let system = agent::system_prompt(&self.rules, &self.heads[desk].resolved.brief);
        let user = agent::user_message(&observation);
        let params = self.heads[desk].resolved.params;
        let limits = agent::OfflineLimits::of(&self.rules);
        let obs = observation.clone();
        let seed = self.call_rng.next_u64();
        let h = &mut self.heads[desk];
        let spec = CallSpec {
            model: self.model.clone(),
            system,
            messages: vec![Message {
                role: MsgRole::User,
                content: user.clone(),
            }],
            schema: Some(agent::answer_schema(self.rules.max_orders_per_turn)),
            schema_name: "desk_orders".into(),
            max_tokens: 500,
            temperature: h.resolved.knobs.temperature,
            seed,
            deadline: Duration::from_millis(self.rules.answer_ms),
            offline: Some(std::sync::Arc::new(move |seed| {
                agent::offline_answer(&obs, &params, &limits, seed)
            })),
            tag: CallTag {
                seat_id: h.seat_id.clone(),
                purpose: "desk".into(),
            },
        };
        h.last_prompt = user;
        h.usage.calls += 1;
        h.last_call_ms = Some(now);
        h.nudge = false;
        h.now = false;
        let pending = ctx.models().start(spec);
        h.call = Some(Call {
            id,
            pending,
            pauses: ctx.pauses(),
        });
    }

    // ---- The document ---------------------------------------------------------------------------

    fn publish(&mut self, ctx: &mut StageCtx) {
        let now = ctx.clock_ms();
        let public = doc::public(self, now);
        ctx.doc().set_public(public);
        for d in 0..self.heads.len() {
            if let Some(s) = self.heads[d].seat_id.clone() {
                let mine = doc::mine(self, d, now);
                ctx.doc().set_seat(&s, mine);
            }
        }
        let admin = doc::admin(self);
        ctx.doc().set_admin(admin);
        ctx.publish();
    }

    // ---- The bell -------------------------------------------------------------------------------

    fn bell(&mut self, ctx: &mut StageCtx) -> StageEnd {
        let now = ctx.clock_ms();
        self.phase = "over";
        self.office.begin_step(self.bell_ms);
        self.office.pay_all();
        for d in 0..self.heads.len() {
            if let Some(since) = self.heads[d].console_since.take() {
                self.heads[d].console_ms += now.saturating_sub(since);
            }
            self.heads[d].call = None;
        }
        for q in self.queue.drain(..) {
            if let Some(reply) = q.reply {
                reply.refuse(ErrorCode::Conflict, "stage_over: the bell has rung");
            }
        }
        let worths: Vec<Cents> = (0..self.heads.len())
            .map(|d| self.office.worth(d))
            .collect();
        for (d, w) in worths.iter().enumerate() {
            self.heads[d].peak_worth = self.heads[d].peak_worth.max(*w);
            ctx.doc()
                .append(&format!("worth:{}", LETTERS[d]), json!([now, credits(*w)]));
        }
        self.record_wages(ctx);
        ctx.record("desk.ledger", self.office.check(), Visibility::Public);
        self.open_schedule(ctx);
        let end = results::end(self, ctx);
        self.publish(ctx);
        end
    }

    fn open_schedule(&self, ctx: &mut StageCtx) {
        ctx.record(
            "desk.schedule_open",
            json!({"stage": self.stage, "commitment": self.commitment.digest,
                   "value": self.opening.value, "salt": self.opening.salt}),
            Visibility::Public,
        );
    }
}

impl Head {
    fn new(seat_id: Option<String>, name: String, entry: String, resolved: Resolved) -> Self {
        Self {
            seat_id,
            name,
            entry,
            resolved,
            control: Control::House,
            last_seat_ms: 0,
            console_since: None,
            console_ms: 0,
            call: None,
            last_call_ms: None,
            nudge: false,
            now: false,
            last_call: None,
            turns: VecDeque::new(),
            usage: Usage::default(),
            reports: Vec::new(),
            peak_worth: 0,
            worth_minute: 0,
            last_prompt: String::new(),
        }
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn pct(detail: &Value, key: &str) -> f64 {
    detail.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// `NET halts in 60 s for 45 s, gap −6%`.
pub(crate) fn scout_text(c: &Change, lands_in_ms: u64) -> String {
    let s = lands_in_ms.div_ceil(1000);
    match c.kind {
        Kind::Listing => format!(
            "{} lists in {s} s, heading {}.",
            c.target,
            c.detail.get("dir").and_then(Value::as_str).unwrap_or("?")
        ),
        Kind::Halt => format!(
            "{} halts in {s} s for {} s, gap {:+.1}%.",
            c.target,
            c.detail.get("halt_s").and_then(Value::as_u64).unwrap_or(0),
            pct(&c.detail, "gap_pct")
        ),
        Kind::VolShift => format!(
            "{} turns {} in {s} s.",
            c.target,
            if pct(&c.detail, "factor") > 1.0 {
                "volatile"
            } else {
                "calm"
            }
        ),
        Kind::TrendTurn => format!(
            "{} starts trending {} in {s} s.",
            c.target,
            c.detail.get("dir").and_then(Value::as_str).unwrap_or("?")
        ),
        Kind::Decouple => format!(
            "{} comes apart in {s} s, {:+.1}% over {} s.",
            c.target,
            pct(&c.detail, "gap_pct"),
            c.detail
                .get("decouple_s")
                .and_then(Value::as_u64)
                .unwrap_or(0)
        ),
    }
}

fn landed_text(c: &Change) -> String {
    match c.kind {
        Kind::Listing => format!(
            "{} lists and heads {}.",
            c.target,
            c.detail.get("dir").and_then(Value::as_str).unwrap_or("?")
        ),
        Kind::Halt => format!(
            "{} halts for {} s.",
            c.target,
            c.detail.get("halt_s").and_then(Value::as_u64).unwrap_or(0)
        ),
        Kind::VolShift => format!(
            "{} turns {}.",
            c.target,
            if pct(&c.detail, "factor") > 1.0 {
                "volatile"
            } else {
                "calm again"
            }
        ),
        Kind::TrendTurn => format!(
            "{} turns: now trending {}.",
            c.target,
            c.detail.get("dir").and_then(Value::as_str).unwrap_or("?")
        ),
        Kind::Decouple => format!(
            "{} comes apart: {:+.1}% over {} s.",
            c.target,
            pct(&c.detail, "gap_pct"),
            c.detail
                .get("decouple_s")
                .and_then(Value::as_u64)
                .unwrap_or(0)
        ),
    }
}

/// An order action's fields, read. Problems with what was sent are refused at once.
pub(crate) fn parse_order(action: &Value) -> Result<(Op, Option<String>), Refusal> {
    let note = match action.get("note") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) => {
            if n.len() > 80 {
                return Err(refusal("bad_note", "A note is at most 80 bytes"));
            }
            let n = botshot_kit::chat::clean(n, 80);
            (!n.is_empty()).then_some(n)
        }
        Some(_) => return Err(refusal("bad_note", "A note is text")),
    };
    let text = |key: &str| action.get(key).and_then(Value::as_str).map(str::to_string);
    let money = |key: &str| -> Option<Cents> {
        let v = action.get(key)?.as_f64()?;
        (v.is_finite() && v.abs() < 1e12).then(|| (v * 100.0).round() as Cents)
    };
    let agent_id =
        || text("agent_id").ok_or_else(|| refusal("unknown_agent", "Name the agent: agent_id"));
    let kind = action.get("type").and_then(Value::as_str).unwrap_or("");
    let op = match kind {
        "hire" => {
            let role = text("role").ok_or_else(|| refusal("bad_role", "Name a role"))?;
            let target = text("target").ok_or_else(|| refusal("bad_target", "Name a target"))?;
            let capital = match action.get("capital") {
                None | Some(Value::Null) if role == "scout" => 0,
                _ => money("capital")
                    .ok_or_else(|| refusal("bad_capital", "Capital is a number of credits"))?,
            };
            Op::Hire {
                role,
                target,
                capital,
            }
        }
        "fund" | "withdraw" => {
            let agent_id = agent_id()?;
            let amount = money("amount")
                .ok_or_else(|| refusal("bad_amount", "The amount is a number of credits"))?;
            if kind == "fund" {
                Op::Fund { agent_id, amount }
            } else {
                Op::Withdraw { agent_id, amount }
            }
        }
        "move" => Op::Move {
            agent_id: agent_id()?,
            target: text("target").ok_or_else(|| refusal("bad_target", "Name a target"))?,
        },
        "recall" => Op::Recall {
            agent_id: agent_id()?,
        },
        other => {
            return Err(refusal(
                "unknown_action",
                format!("The Desk has no action {other:?}"),
            ));
        }
    };
    Ok((op, note))
}
