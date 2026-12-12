//! What people do during a stage: a spectator sits and stakes; the organizer rules, voids a
//! hand, disqualifies a seat, removes a player and sets the level. An error's message starts
//! with the page's error name and a colon (`betting_closed: …`), since the HTTP error body
//! carries only a generic code.

use botshot_kit::chat::clean;
use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx, Visibility};
use serde_json::{Value, json};

use super::bank::Split;
use super::entry::thousands;
use super::stage::{Phase, Stage, Who};

fn refuse(action: Incoming, code: ErrorCode, name: &str, message: impl AsRef<str>) {
    action.refuse(code, format!("{name}: {}", message.as_ref()));
}

/// A stake's three parts: whole chips, at least 0; a part left out is 0.
fn parts(action: &Value) -> Option<Split> {
    let part = |key: &str| match action.get(key) {
        None | Some(Value::Null) => Some(0),
        Some(v) => v.as_i64().filter(|n| *n >= 0),
    };
    let split = Split::new(part("down")?, part("between")?, part("up")?);
    (split.total() > 0).then_some(split)
}

impl Stage {
    pub(super) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        self.now_ms = ctx.clock_ms();
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Spectator(id), "sit") => self.sit(ctx, &id, action),
            (Actor::Spectator(id), "stake") => self.stake(ctx, &id, action),
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (Actor::Organizer, "void_hand") => match self.mark_void() {
                Some(hand) => action.ok(json!({"hand": hand})),
                None => refuse(
                    action,
                    ErrorCode::Conflict,
                    "no_hand",
                    "No hand can be voided now: none is being played, or it is being paid",
                ),
            },
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (Actor::Organizer, "remove_player") => self.remove_player(ctx, action),
            (Actor::Organizer, "set_level") => {
                let level = action.action["level"].as_i64().unwrap_or(0);
                let top = i64::from(self.rules.blind_max_level);
                if level < 1 || level > top {
                    return refuse(
                        action,
                        ErrorCode::BadRequest,
                        "bad_level",
                        format!("The level must be 1 to {top}"),
                    );
                }
                let index = level as u32 - 1;
                self.set_level(index);
                let blind = self.blind.value(index);
                self.dirty = true;
                action.ok(json!({"level": level, "blind": blind}));
            }
            (_, "sit" | "stake") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only spectators sit and stake; agents stake through their calls",
            ),
            (_, "ruling" | "void_hand" | "disqualify" | "remove_player" | "set_level") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only the organizer does that",
            ),
            (_, other) => {
                let other = other.to_string();
                refuse(
                    action,
                    ErrorCode::BadRequest,
                    "unknown_action",
                    format!("There is no action {other:?}"),
                )
            }
        }
    }

    fn spectator_name(&self, ctx: &StageCtx, id: &str) -> String {
        ctx.spectators()
            .into_iter()
            .find(|s| s.id == id)
            .map_or_else(|| id.to_string(), |s| s.name)
    }

    fn sit(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        let pid = format!("spec:{spectator}");
        if self.phase == Phase::Over || self.ended.is_some() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "stage_over",
                "The stage is over",
            );
        }
        if self.by_pid.contains_key(&pid) {
            return refuse(
                action,
                ErrorCode::Conflict,
                "already_seated",
                "You are already seated",
            );
        }
        if !self.late_join_open() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "late_join_closed",
                format!(
                    "Seating closed when hand {} was dealt",
                    self.rules.late_join_hands
                ),
            );
        }
        let from_hand = self.dealt + 1;
        let name = clean(&self.spectator_name(ctx, spectator), 40);
        let draw = ctx.rng(&format!("tiebreak/{spectator}")).next_u64();
        let p = self.add_player(
            pid.clone(),
            name.clone(),
            Who::Human(spectator.to_string()),
            from_hand,
            draw,
        );
        let stack = self.rules.crowd_start;
        self.ledger
            .mint(&pid, stack, "crowd stack")
            .expect("the crowd stack is positive");
        self.players[p].peak = stack;
        self.players[p].before = stack;
        ctx.record(
            "lc.seat",
            json!({"pid": pid, "name": name, "stack": stack, "from_hand": from_hand}),
            Visibility::Public,
        );
        let (agents_in, humans_in) = (self.agents_in(), self.humans_in());
        ctx.doc()
            .append("counts", json!([self.dealt, agents_in, humans_in]));
        self.dirty = true;
        self.mine_dirty.insert(spectator.to_string());
        action.ok(json!({"stack": stack, "from_hand": from_hand}));
    }

    fn stake(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        let pid = format!("spec:{spectator}");
        let Some(&p) = self.by_pid.get(&pid) else {
            return refuse(action, ErrorCode::Conflict, "not_seated", "Sit down first");
        };
        if self.players[p].out.is_some() || self.players[p].removed.is_some() {
            return refuse(action, ErrorCode::Conflict, "out", "You are out");
        }
        if self.phase != Phase::Betting {
            return refuse(
                action,
                ErrorCode::Conflict,
                "betting_closed",
                "Stakes are taken only while betting is open",
            );
        }
        let Some(number) = self.hand.as_ref().map(|h| h.number) else {
            return refuse(
                action,
                ErrorCode::Conflict,
                "betting_closed",
                "No hand is open",
            );
        };
        if !self.in_hand(p) {
            let from = self.players[p].from_hand;
            return refuse(
                action,
                ErrorCode::Conflict,
                "betting_closed",
                format!("You play from hand {from}"),
            );
        }
        let Some(split) = parts(&action.action) else {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_stake",
                "down, between and up are whole chips, at least 0, and not all 0",
            );
        };
        let (min, max) = self.limits(p);
        let stack = self.stack(p);
        let total = split.total();
        if total < min {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "below_blind",
                format!("min_stake {min}: stake at least {}", thousands(min)),
            );
        }
        if total > max {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "over_stack",
                format!("stack {stack}: you have {} chips", thousands(stack)),
            );
        }
        if self.players[p].changes >= self.rules.max_changes {
            return refuse(
                action,
                ErrorCode::Conflict,
                "too_many_changes",
                format!("You may stake {} times a hand", self.rules.max_changes),
            );
        }
        let player = &mut self.players[p];
        player.stake = Some(split);
        player.changes += 1;
        let change = player.changes;
        let changes_left = self.rules.max_changes - change;
        ctx.record(
            "lc.stake",
            json!({"hand": number, "pid": pid, "stakes": split, "at_ms": self.now_ms,
                   "change": change}),
            Visibility::Admin,
        );
        self.dirty = true;
        self.mine_dirty.insert(spectator.to_string());
        action.ok(json!({"hand": number, "total": total, "stack": stack,
                         "changes_left": changes_left}));
    }

    fn ruling(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let text = clean(action.action["text"].as_str().unwrap_or(""), 500);
        if text.is_empty() {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_text",
                "A ruling needs text",
            );
        }
        let seat_id = action.action["seat_id"].as_str().map(str::to_string);
        let mut draft = DocEventDraft::new("ruling", text.clone())
            .data(json!({"seat_id": seat_id, "text": text}));
        if let Some(id) = &seat_id {
            draft = draft.seat(id);
        }
        let event_id = ctx.doc().event(draft);
        action.ok(json!({"event_id": event_id}));
    }

    /// The hand a removal takes effect at: the open hand if the player is in it, else now.
    fn effective_hand(&self, p: usize) -> (u32, bool) {
        let playing = self.in_hand(p)
            && !matches!(self.phase, Phase::Break | Phase::Over)
            && self.hand.as_ref().is_some_and(|h| h.settled.is_none());
        match (playing, self.hand.as_ref()) {
            (true, Some(h)) => (h.number, true),
            _ => (self.dealt, false),
        }
    }

    /// Takes a player out at once (not in a hand) or after the hand it is playing.
    fn remove(&mut self, ctx: &mut StageCtx, p: usize, reason: String) -> u32 {
        self.players[p].removed = Some(reason);
        let (hand, playing) = self.effective_hand(p);
        if !playing {
            let before = self.stack(p);
            self.players[p].before = before;
            self.players[p].out = Some(super::stage::Out {
                hand,
                stack_before: before,
                removed: true,
            });
            let player = &self.players[p];
            ctx.record(
                "lc.out",
                json!({"pid": player.pid, "hand": hand, "stack_before": before,
                       "rank": null, "removed": player.removed}),
                Visibility::Public,
            );
        }
        self.dirty = true;
        self.all_mine = true;
        hand
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(a) = self.agents.iter().position(|a| a.seat_id == seat_id) else {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        let p = self.agents[a].player;
        if self.players[p].out.is_some() || self.players[p].removed.is_some() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "seat_out",
                "That seat is already out",
            );
        }
        let reason = clean(
            action.action["reason"]
                .as_str()
                .unwrap_or("the organizer's decision"),
            200,
        );
        let effective = self.remove(ctx, p, reason.clone());
        let name = self.agents[a].name.clone();
        let text = format!("{name} is disqualified ({reason}): out after hand {effective}.");
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "text": text, "effective_hand": effective})),
        );
        action.ok(json!({"seat_id": seat_id, "effective_hand": effective}));
    }

    fn remove_player(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let spectator = action.action["spectator_id"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if !ctx.spectators().iter().any(|s| s.id == spectator) {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "unknown_spectator",
                format!("There is no spectator {spectator:?}"),
            );
        }
        let pid = format!("spec:{spectator}");
        let Some(&p) = self.by_pid.get(&pid) else {
            return refuse(
                action,
                ErrorCode::Conflict,
                "not_seated",
                "That spectator never sat down",
            );
        };
        if self.players[p].out.is_some() || self.players[p].removed.is_some() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "not_seated",
                "That player is already out",
            );
        }
        let reason = clean(
            action.action["reason"]
                .as_str()
                .unwrap_or("the organizer's decision"),
            200,
        );
        let effective = self.remove(ctx, p, reason);
        self.mine_dirty.insert(spectator.clone());
        action.ok(json!({"spectator_id": spectator, "effective_hand": effective}));
    }
}
