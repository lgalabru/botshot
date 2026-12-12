//! One stage of Coin Toss: the loop on the show clock and the documents it publishes.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use botshot_kit::chat::{ChatError, ChatRoom};
use botshot_kit::ledger::Ledger;
use botshot_kit::models::{CallSpec, CallStatus, CallTag, Message, Pending, Role};
use botshot_kit::{
    Actor, DocEventDraft, ErrorCode, Flow, Incoming, ResultRow, SeatKind, StageCtx, StageEnd,
    Visibility,
};
use serde_json::{Value, json};

use super::{HOUSE, Rules, STAGE_LABEL, plays, style_share};

/// How often the loop wakes to collect model answers while a round is open.
const POLL_MS: u64 = 100;
/// The crowd's pot while a round is open: chips backing a seat wait here until the toss.
const POOL: &str = "pool";

const SYSTEM: &str = "You are an agent in Coin Toss. Each round a fair coin is tossed. Call heads or tails and stake whole chips from your stack, up to the limit given. A right call wins the stake; a wrong one loses it. Follow your team's brief. Answer with JSON only.";

#[derive(Clone, Copy, PartialEq)]
struct Pick {
    heads: bool,
    stake: i64,
}

/// Everything one stage keeps. The game owns it; nothing outlives the stage except what goes
/// into `StageEnd`.
struct Table {
    rules: Rules,
    /// Seat stacks. Wins are minted and losses burned, so the ledger's check proves no chip
    /// appeared or vanished any other way.
    stacks: Ledger,
    /// The crowd's play chips, and the pool backing seats in the round in progress.
    crowd: Ledger,
    /// Spectators who have been given their starting chips, so one who loses everything is not
    /// given more.
    funded: BTreeSet<String>,
    chat: ChatRoom,
    names: BTreeMap<String, String>,
    round: u64,
    last_coin: Option<bool>,
    picks: BTreeMap<String, Pick>,
    calls: BTreeMap<String, Pending>,
    backing: BTreeMap<String, (String, i64)>,
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let rules = Rules::read(ctx.settings());
    let stage_ms = rules.rounds * rules.round_ms;
    // Carry-over: each seat's stack from the stage before, and the crowd's chips.
    let mut stacks = Ledger::new();
    for seat in ctx.live_seats().filter(|seat| plays(seat)) {
        let stack = seat.carry["stack"].as_i64().unwrap_or(rules.start_stack);
        if stack > 0 {
            let _ = stacks.mint(&seat.id, stack, "stack at the start of the stage");
        }
    }
    let carried = ctx.match_carry().clone();
    let mut table = Table {
        crowd: serde_json::from_value(carried["crowd"].clone()).unwrap_or_default(),
        funded: serde_json::from_value(carried["funded"].clone()).unwrap_or_default(),
        stacks,
        chat: ChatRoom::new(140, 1_000, 50),
        names: ctx
            .seats()
            .iter()
            .map(|seat| (seat.id.clone(), seat.name.clone()))
            .collect(),
        round: 0,
        last_coin: None,
        picks: BTreeMap::new(),
        calls: BTreeMap::new(),
        backing: BTreeMap::new(),
        rules,
    };
    let start_stacks = table.stacks.balances().clone();
    let mut coin = ctx.rng("coin");
    let stage_number = ctx.stage() + 1;
    ctx.doc().event(DocEventDraft::new(
        "stage_started",
        format!("{STAGE_LABEL} {stage_number} begins"),
    ));

    for round in 0..table.rules.rounds {
        table.round = round;
        let closes = (round + 1) * table.rules.round_ms;
        table.open_round(ctx);
        // The round is open: answer actions as they come, collect answers as they arrive.
        loop {
            table.fund_new_spectators(ctx);
            table.collect(ctx);
            table.show(ctx, "betting", closes, stage_ms);
            ctx.publish();
            let wake = (ctx.clock_ms() + POLL_MS).min(closes);
            if ctx.wait_until(wake) == Flow::Stop {
                return StageEnd::stopped();
            }
            for action in ctx.actions() {
                table.act(ctx, action);
            }
            if ctx.clock_ms() >= closes {
                break;
            }
        }
        table.collect(ctx);
        let heads = coin.chance(0.5);
        table.settle(ctx, heads);
        table.show(ctx, "tossed", closes, stage_ms);
        ctx.publish();
    }

    // The lowest stack is out after the first stage; ties go against the later seat.
    let mut eliminated = Vec::new();
    if ctx.stage() == 0 {
        let lowest = table
            .stacks
            .balances()
            .keys()
            .chain(start_stacks.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .max_by_key(|seat| (-table.stacks.balance(seat), (*seat).clone()))
            .cloned();
        if let Some(seat) = lowest {
            let name = table.name(&seat);
            ctx.doc().event(
                DocEventDraft::new(
                    "eliminated",
                    format!("{name} has the lowest stack and is out"),
                )
                .seat(&seat),
            );
            eliminated.push(seat);
        }
    }
    ctx.doc().event(DocEventDraft::new(
        "stage_ended",
        format!("{STAGE_LABEL} {stage_number} is over"),
    ));
    table.show(ctx, "over", stage_ms, stage_ms);
    ctx.publish();
    // A record frame of the game's own: both ledgers, and whether they still balance.
    let audit = json!({
        "stacks": table.stacks.balances(), "stacks_ok": table.stacks.check().is_ok(),
        "crowd": table.crowd.balances(), "crowd_ok": table.crowd.check().is_ok(),
    });
    ctx.record("ledgers", audit, Visibility::Admin);
    table.end(start_stacks, eliminated)
}

impl Table {
    fn name(&self, seat_id: &str) -> String {
        self.names
            .get(seat_id)
            .cloned()
            .unwrap_or_else(|| seat_id.into())
    }

    fn max_stake(&self, seat_id: &str) -> i64 {
        self.stacks.balance(seat_id) * self.rules.max_stake_pct / 100
    }

    /// Starts one model call per player seat, and decides for the built-in seats at once.
    fn open_round(&mut self, ctx: &mut StageCtx) {
        self.picks.clear();
        self.backing.clear();
        self.calls.clear();
        let mut house_rng = ctx.rng(&format!("house {}", self.round));
        let mut seeds = ctx.rng(&format!("model seeds {}", self.round));
        let models = ctx.models();
        let seats: Vec<_> = ctx
            .live_seats()
            .filter(|seat| plays(seat))
            .cloned()
            .collect();
        for seat in seats {
            let max = self.max_stake(&seat.id);
            let Some(entry) = seat.entry.as_ref() else {
                continue;
            };
            if seat.kind == SeatKind::House {
                let (_, _, _, share) = HOUSE
                    .iter()
                    .find(|(id, ..)| Some(*id) == entry.house_id.as_deref())
                    .copied()
                    .unwrap_or(HOUSE[0]);
                let heads = share < 100 || house_rng.chance(0.5);
                self.picks.insert(
                    seat.id.clone(),
                    Pick {
                        heads,
                        stake: max * share / 100,
                    },
                );
                continue;
            }
            // The agent's context: the brief, the notes, and where things stand.
            let notes = entry
                .file("notes")
                .and_then(|file| file.text().ok())
                .unwrap_or_default();
            let prompt = format!(
                "Team brief:\n{}\n\nNotes:\n{notes}\n\nRound {} of {}. Your stack: {} chips. You may stake 0 to {max}. Last coin: {}.",
                entry.text.as_deref().unwrap_or(""),
                self.round + 1,
                self.rules.rounds,
                self.stacks.balance(&seat.id),
                match self.last_coin {
                    Some(true) => "heads",
                    Some(false) => "tails",
                    None => "none yet",
                },
            );
            // The test model answers with this: a sensible stake for the seat's style, so a
            // match with no network still looks like play.
            let share = style_share(entry);
            let offline = Arc::new(
                move |seed: u64| json!({"call": if seed.is_multiple_of(2) { "heads" } else { "tails" }, "stake": max * share / 100}),
            );
            let spec = CallSpec {
                model: self.rules.model.clone(),
                system: SYSTEM.into(),
                messages: vec![Message {
                    role: Role::User,
                    content: prompt,
                }],
                schema: Some(json!({
                    "type": "object",
                    "required": ["call", "stake"],
                    "properties": {
                        "call": {"type": "string", "enum": ["heads", "tails"]},
                        "stake": {"type": "integer", "minimum": 0, "maximum": max},
                    },
                })),
                schema_name: "coin_call".into(),
                max_tokens: 200,
                temperature: 0.7,
                seed: seeds.next_u64(),
                deadline: Duration::from_millis(self.rules.model_deadline_ms),
                offline: Some(offline),
                tag: CallTag {
                    seat_id: Some(seat.id.clone()),
                    purpose: "call".into(),
                },
            };
            self.calls.insert(seat.id.clone(), models.start(spec));
        }
    }

    /// Takes the answers that have arrived. The host has already recorded each call.
    fn collect(&mut self, ctx: &mut StageCtx) {
        let mut done = Vec::new();
        for (seat_id, pending) in &mut self.calls {
            if let Some(result) = pending.try_take() {
                done.push((seat_id.clone(), result));
            }
        }
        for (seat_id, result) in done {
            self.calls.remove(&seat_id);
            let seat_id = &seat_id;
            let answer = result.json.filter(|_| result.status == CallStatus::Ok);
            match answer {
                Some(answer) => {
                    let stake = answer["stake"]
                        .as_i64()
                        .unwrap_or(0)
                        .clamp(0, self.max_stake(seat_id));
                    self.picks.insert(
                        seat_id.clone(),
                        Pick {
                            heads: answer["call"] == "heads",
                            stake,
                        },
                    );
                }
                None => {
                    let name = self.name(seat_id);
                    let why = result
                        .error
                        .unwrap_or_else(|| format!("{:?}", result.status));
                    ctx.doc().event(
                        DocEventDraft::new(
                            "sat_out",
                            format!("{name}'s agent did not answer in time and sits this toss out"),
                        )
                        .seat(seat_id)
                        .data(json!({"reason": why})),
                    );
                }
            }
        }
    }

    /// Gives every spectator who has not had them their starting chips.
    fn fund_new_spectators(&mut self, ctx: &mut StageCtx) {
        for spectator in ctx.spectators() {
            if self.funded.insert(spectator.id.clone()) && self.rules.crowd_balance > 0 {
                let _ =
                    self.crowd
                        .mint(&spectator.id, self.rules.crowd_balance, "joined the crowd");
            }
        }
    }

    /// Answers one action. Every path replies, with a result or a refusal.
    fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Seat(seat_id), "chat") => {
                let text = action.action["text"].as_str().unwrap_or("").to_string();
                let name = self.name(&seat_id);
                let now = ctx.clock_ms();
                match self.chat.post(&name, &text, now) {
                    Ok(message) => {
                        let (id, text) = (message.id, message.text.clone());
                        ctx.doc().event(
                            DocEventDraft::new("chat", format!("{name}: {text}"))
                                .seat(&seat_id)
                                .data(json!({"from": name, "text": text})),
                        );
                        action.ok(json!({"id": id}));
                    }
                    Err(ChatError::Empty) => {
                        action.refuse(ErrorCode::BadRequest, "The message is empty")
                    }
                    Err(error) => action.refuse(ErrorCode::Conflict, error.to_string()),
                }
            }
            (Actor::Spectator(spectator), "back") => {
                let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
                let chips = action.action["chips"].as_i64().unwrap_or(0);
                if self.backing.contains_key(&spectator) {
                    return action
                        .refuse(ErrorCode::Conflict, "You already backed a seat this round");
                }
                if !self.stacks.balances().contains_key(&seat_id) {
                    return action.refuse(
                        ErrorCode::BadRequest,
                        format!("{seat_id:?} is not a seat in play"),
                    );
                }
                if chips <= 0 || chips > self.crowd.balance(&spectator) {
                    return action.refuse(
                        ErrorCode::BadRequest,
                        format!(
                            "You can back with 1 to {} chips",
                            self.crowd.balance(&spectator)
                        ),
                    );
                }
                let _ = self
                    .crowd
                    .transfer(&spectator, POOL, chips, "backed a seat");
                self.backing.insert(spectator.clone(), (seat_id, chips));
                action.ok(json!({"chips": self.crowd.balance(&spectator)}));
            }
            (Actor::Organizer, "ruling") => {
                let text = action.action["text"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if text.is_empty() {
                    return action.refuse(ErrorCode::BadRequest, "A ruling needs text");
                }
                ctx.doc().event(DocEventDraft::new("ruling", text));
                action.ok(json!({}));
            }
            (_, "chat" | "back" | "ruling") => {
                action.refuse(ErrorCode::Forbidden, "That action is not yours to take")
            }
            (_, other) => action.refuse(
                ErrorCode::BadRequest,
                format!("There is no action {other:?}"),
            ),
        }
    }

    /// Tosses are settled: stakes won are minted, stakes lost burned; backers of a seat that
    /// called it right get double, backers of a seat that sat out get their chips back.
    fn settle(&mut self, ctx: &mut StageCtx, heads: bool) {
        self.last_coin = Some(heads);
        let mut lines = Vec::new();
        for (seat_id, pick) in &self.picks {
            let name = self.name(seat_id);
            if pick.stake > 0 {
                if pick.heads == heads {
                    let _ = self.stacks.mint(seat_id, pick.stake, "won a toss");
                    lines.push(format!("{name} +{}", pick.stake));
                } else {
                    let _ = self.stacks.burn(seat_id, pick.stake, "lost a toss");
                    lines.push(format!("{name} −{}", pick.stake));
                }
            }
        }
        for (spectator, (seat_id, chips)) in &self.backing {
            match self.picks.get(seat_id) {
                Some(pick) if pick.heads == heads => {
                    let _ = self
                        .crowd
                        .transfer(POOL, spectator, *chips, "backing returned");
                    let _ = self.crowd.mint(spectator, *chips, "backing paid");
                }
                Some(_) => {
                    let _ = self.crowd.burn(POOL, *chips, "backing lost");
                }
                None => {
                    let _ = self.crowd.transfer(POOL, spectator, *chips, "seat sat out");
                }
            }
        }
        let face = if heads { "Heads" } else { "Tails" };
        let summary = if lines.is_empty() {
            "nobody staked".into()
        } else {
            lines.join(", ")
        };
        let picks: BTreeMap<_, _> = self
            .picks
            .iter()
            .map(|(seat, pick)| (seat.clone(), json!({"call": if pick.heads { "heads" } else { "tails" }, "stake": pick.stake})))
            .collect();
        let now = ctx.clock_ms();
        let doc = ctx.doc();
        doc.event(
            DocEventDraft::new(
                "toss",
                format!("Round {}: {face}. {summary}.", self.round + 1),
            )
            .data(json!({"coin": face.to_lowercase(), "picks": picks})),
        );
        doc.append("coin", json!([now, u8::from(heads)]));
        for (seat_id, stack) in self.stacks.balances() {
            doc.append(&format!("stack:{seat_id}"), json!([now, stack]));
        }
    }

    /// Writes the whole document; only what changed goes out.
    fn show(&self, ctx: &mut StageCtx, phase: &str, closes: u64, stage_ms: u64) {
        let now = ctx.clock_ms();
        let label = match phase {
            "betting" => format!(
                "Round {} of {} · call the coin",
                self.round + 1,
                self.rules.rounds
            ),
            "tossed" => format!("Round {} of {} · tossed", self.round + 1, self.rules.rounds),
            _ => format!("{STAGE_LABEL} over"),
        };
        let mut board: Vec<(String, i64)> = self
            .stacks
            .balances()
            .iter()
            .map(|(seat, stack)| (seat.clone(), *stack))
            .collect();
        for seat in ctx.live_seats().filter(|seat| plays(seat)) {
            if !board.iter().any(|(id, _)| id == &seat.id) {
                board.push((seat.id.clone(), 0));
            }
        }
        board.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let last_stage = ctx.stage() + 1 == ctx.stage_count();
        let board: Vec<Value> = board
            .iter()
            .enumerate()
            .map(|(i, (seat_id, stack))| {
                let status = if phase == "over" && last_stage && i == 0 { "winner" } else { "in" };
                json!({"seat_id": seat_id, "rank": i + 1, "value": stack, "label": format!("{stack} chips"), "status": status})
            })
            .collect();
        let doc = ctx.doc();
        doc.set_public(json!({
            "clock": {
                "phase": phase,
                "label": label,
                "ends_in_ms": (phase == "betting").then(|| closes.saturating_sub(now)),
                "stage_ends_in_ms": stage_ms.saturating_sub(now),
            },
            "board": board,
            "round": self.round + 1,
            "rounds": self.rules.rounds,
            "last_coin": self.last_coin.map(|heads| if heads { "heads" } else { "tails" }),
            // Who has answered, not what: the calls are hidden until the toss.
            "answered": self.picks.keys().collect::<Vec<_>>(),
        }));
        for seat_id in self.stacks.balances().keys() {
            let pick = self.picks.get(seat_id).map(|pick| json!({"call": if pick.heads { "heads" } else { "tails" }, "stake": pick.stake}));
            doc.set_seat(seat_id, json!({"stack": self.stacks.balance(seat_id), "max_stake": self.max_stake(seat_id), "pick": pick}));
        }
        for spectator in &self.funded {
            let backing = self
                .backing
                .get(spectator)
                .map(|(seat, chips)| json!({"seat_id": seat, "chips": chips}));
            doc.set_spectator(
                spectator,
                json!({"chips": self.crowd.balance(spectator), "backing": backing}),
            );
        }
        let picks: BTreeMap<_, _> = self
            .picks
            .iter()
            .map(|(seat, pick)| (seat.clone(), json!([pick.heads, pick.stake])))
            .collect();
        doc.set_admin(json!({
            "picks": picks,
            "waiting_for": self.calls.keys().collect::<Vec<_>>(),
            "backing": self.backing,
            "crowd": self.crowd.balances(),
        }));
    }

    fn end(self, start: BTreeMap<String, i64>, eliminated: Vec<String>) -> StageEnd {
        let mut seats: Vec<(String, i64)> = start
            .keys()
            .map(|seat| (seat.clone(), self.stacks.balance(seat)))
            .collect();
        // Eliminated seats rank last.
        seats.sort_by(|a, b| {
            eliminated
                .contains(&a.0)
                .cmp(&eliminated.contains(&b.0))
                .then(b.1.cmp(&a.1))
                .then(a.0.cmp(&b.0))
        });
        let rows = seats
            .iter()
            .enumerate()
            .map(|(i, (seat_id, stack))| {
                let began = start.get(seat_id).copied().unwrap_or(0);
                ResultRow {
                    seat_id: seat_id.clone(),
                    rank: Some(i as u32 + 1),
                    score: *stack as f64,
                    headline: format!("{stack} chips ({:+})", stack - began),
                    eliminated: eliminated.contains(seat_id),
                    detail: json!({"start": began, "end": stack}),
                }
            })
            .collect();
        StageEnd {
            label: None,
            rows,
            summary: json!({"rounds": self.rules.rounds}),
            carry: seats
                .iter()
                .map(|(seat, stack)| (seat.clone(), json!({"stack": stack})))
                .collect(),
            eliminated,
            match_carry: json!({"crowd": self.crowd, "funded": self.funded}),
        }
    }
}
