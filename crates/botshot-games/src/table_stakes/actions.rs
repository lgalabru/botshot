//! What people do during a stage: the crowd's bets and clock payments, and the organizer's
//! rulings, voids, disqualifications and levels. An error's message starts with the page's
//! error name and a colon (`betting_closed: …`), since the HTTP error body carries only a
//! generic code.

use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx};
use serde_json::{Value, json};

use super::entry::thousands;
use super::stage::{Out, Phase, Stage};

fn refuse(action: Incoming, code: ErrorCode, name: &str, message: impl AsRef<str>) {
    action.refuse(code, format!("{name}: {}", message.as_ref()));
}

impl Stage {
    pub(super) fn betting_open(&self) -> bool {
        matches!(self.phase, Phase::Break | Phase::Deal | Phase::Quotes) && self.ended.is_none()
    }

    pub(super) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        self.now_ms = ctx.clock_ms();
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Spectator(id), "bet_bust") => self.bet(ctx, &id, action),
            (Actor::Spectator(id), "advance_clock") => self.advance(ctx, &id, action),
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (Actor::Organizer, "void_hand") => match self.mark_void() {
                Some(hand) => action.ok(json!({"hand": hand})),
                None => refuse(
                    action,
                    ErrorCode::Conflict,
                    "no_hand",
                    "No hand is being played",
                ),
            },
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (Actor::Organizer, "set_level") => {
                let level = action.action["level"].as_i64().unwrap_or(0);
                if level < 1 || level > i64::from(self.rules.blind_max_level) {
                    return refuse(
                        action,
                        ErrorCode::BadRequest,
                        "bad_level",
                        format!("The level must be 1 to {}", self.rules.blind_max_level),
                    );
                }
                let index = level as u32 - 1;
                self.set_level(index);
                let blind = self.blinds.blind(index);
                action.ok(json!({"level": level, "blind": blind}));
            }
            (_, "bet_bust" | "advance_clock") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only spectators in the crowd bet and pull the clock",
            ),
            (_, "ruling" | "void_hand" | "disqualify" | "set_level") => refuse(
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
                    format!("There is no action {other:?}: agents act only through their calls"),
                )
            }
        }
    }

    fn bet(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        if !self.betting_open() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "betting_closed",
                "Bets close while a hand trades and settles",
            );
        }
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        if !self.seats[seat].is_in() || self.seats[seat].disqualified.is_some() {
            return refuse(action, ErrorCode::Conflict, "seat_out", "That seat is out");
        }
        let stake = match action.action["stake"].as_i64() {
            Some(stake) if stake >= 1 => stake,
            _ => {
                return refuse(
                    action,
                    ErrorCode::BadRequest,
                    "bad_stake",
                    "The stake must be a whole number of at least 1",
                );
            }
        };
        let hand = self.hand.as_ref().map_or(self.hands + 1, |h| h.number);
        match self.crowd.bet(spectator, &seat_id, stake, hand) {
            Ok(bet_id) => {
                let balance = self.crowd.balance(spectator);
                let pool = self.crowd.pool();
                ctx.record(
                    "ts.crowd",
                    json!({"kind": "bet", "bet_id": bet_id, "spectator": spectator,
                           "seat_id": seat_id, "stake": stake, "hand": hand, "pool": pool}),
                    botshot_kit::Visibility::Public,
                );
                self.append_pool(ctx);
                action.ok(json!({"bet_id": bet_id, "balance": balance, "pool": pool}));
            }
            Err(_) => {
                let balance = self.crowd.balance(spectator);
                refuse(
                    action,
                    ErrorCode::Conflict,
                    "insufficient",
                    format!("You have {balance} crowd chips"),
                )
            }
        }
    }

    fn advance(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        let now = self.now_ms;
        let max = self.rules.advance_max_s;
        let seconds = match action.action["seconds"].as_i64() {
            Some(s) if (5..=max).contains(&s) => s,
            _ => {
                return refuse(
                    action,
                    ErrorCode::BadRequest,
                    "bad_seconds",
                    format!("Pull the clock 5 to {max} seconds"),
                );
            }
        };
        if self.ended.is_some() || self.phase == Phase::Over {
            return refuse(
                action,
                ErrorCode::Conflict,
                "max_level",
                "The stage is over",
            );
        }
        let level = self.blinds.level(now);
        if level >= self.blinds.top() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "max_level",
                "The blind is at its top level",
            );
        }
        if level > self.hand_level() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "level_due",
                "The next level is already due; it starts with the next hand",
            );
        }
        if let Some(&last) = self.crowd.last_advance.get(spectator) {
            let ready = last + self.rules.advance_cooldown_ms;
            if now < ready {
                let wait = ready - now;
                return refuse(
                    action,
                    ErrorCode::Conflict,
                    "cooldown",
                    format!(
                        "retry_in_ms {wait}: you can pull the clock again in {} s",
                        wait.div_ceil(1000)
                    ),
                );
            }
        }
        let room = self.blinds.crowd_room_ms(level);
        if room == 0 {
            return refuse(
                action,
                ErrorCode::Conflict,
                "crowd_limit",
                format!(
                    "The crowd has brought this level forward by {} s, the most it may; the next level can be pulled again",
                    self.rules.blind_level_ms / super::stage::CROWD_SHARE / 1000
                ),
            );
        }
        // A pull brings the next level no closer than due, nor past the crowd's share of the
        // level: only the seconds used are paid.
        let remaining = self.blinds.ends_in_ms(now).unwrap_or(0);
        let applied_ms = (seconds as u64 * 1000).min(remaining).min(room);
        let used = applied_ms.div_ceil(1000) as i64;
        let paid = used * self.rules.advance_price;
        if self.crowd.balance(spectator) < paid {
            let balance = self.crowd.balance(spectator);
            return refuse(
                action,
                ErrorCode::Conflict,
                "insufficient",
                format!("{used} s costs {paid}; you have {balance} crowd chips"),
            );
        }
        if self.crowd.pay_clock(spectator, used, paid, now).is_err() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "insufficient",
                "Not enough crowd chips",
            );
        }
        self.blinds.advance_crowd(level, applied_ms);
        let pool = self.crowd.pool();
        let balance = self.crowd.balance(spectator);
        let next = self
            .blinds
            .ends_in_ms(now)
            .filter(|_| self.blinds.level(now) <= self.hand_level());
        let name = ctx
            .spectators()
            .into_iter()
            .find(|s| s.id == spectator)
            .map_or_else(|| spectator.to_string(), |s| s.name);
        ctx.doc().event(
            DocEventDraft::new(
                "clock_advanced",
                format!(
                    "{name} pulls the blind {used} s closer (+{} to the pool).",
                    thousands(paid)
                ),
            )
            .data(json!({"spectator": spectator, "seconds": used, "paid": paid, "pool": pool})),
        );
        ctx.record(
            "ts.crowd",
            json!({"kind": "clock", "spectator": spectator, "seconds": used, "paid": paid,
                   "pool": pool}),
            botshot_kit::Visibility::Public,
        );
        self.append_pool(ctx);
        action.ok(json!({"paid": paid, "balance": balance,
                         "next_level_in_ms": next.unwrap_or(0), "pool": pool}));
    }

    fn ruling(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let text = botshot_kit::chat::clean(action.action["text"].as_str().unwrap_or(""), 500);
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

    fn disqualify(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        if !self.seats[seat].is_in() || self.seats[seat].disqualified.is_some() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "seat_out",
                "That seat is already out",
            );
        }
        let reason = botshot_kit::chat::clean(
            action.action["reason"]
                .as_str()
                .unwrap_or("the organizer's decision"),
            200,
        );
        self.seats[seat].disqualified = Some(reason.clone());
        let name = self.seats[seat].name.clone();
        // During a hand it plays on to the hand's end; otherwise it is out now.
        let in_hand = self.hand.as_ref().is_some_and(|h| h.seats.contains(&seat))
            && matches!(self.phase, Phase::Deal | Phase::Quotes | Phase::Trading);
        let effective = if in_hand {
            self.hand.as_ref().map_or(self.hands, |h| h.number)
        } else {
            let stack = self.stack(seat);
            self.seats[seat].out = Some(Out {
                hand: self.hands,
                stack,
                before: self.seats[seat].before,
                disqualified: true,
            });
            self.hands
        };
        let text = if in_hand {
            format!("{name} is disqualified ({reason}): out at the end of hand {effective}.")
        } else {
            format!("{name} is disqualified ({reason}) and out.")
        };
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "text": text, "effective_hand": effective})),
        );
        if !in_hand {
            let ranking = self.ranking();
            let rank = ranking.iter().position(|&s| s == seat).unwrap_or(0) as u32 + 1;
            let stack = self.stack(seat);
            ctx.record(
                "ts.bust",
                json!({"seat_id": seat_id, "hand": effective, "stack": stack, "floor": Value::Null,
                       "rank": rank, "disqualified": reason}),
                botshot_kit::Visibility::Public,
            );
            ctx.doc().event(
                DocEventDraft::new(
                    "eliminated",
                    format!(
                        "{name} is out in {} with {} chips.",
                        super::stage::ordinal(rank),
                        thousands(stack)
                    ),
                )
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "hand": effective, "stack": stack, "rank": rank})),
            );
        }
        action.ok(json!({"seat_id": seat_id, "effective_hand": effective}));
    }
}
