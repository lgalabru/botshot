//! What people do during a round: the crowd's paid posts and backing, and the organizer's
//! rulings, strikes, early ends and disqualifications. An error's message starts with the page's
//! error name and a colon (`cooldown: …`), since the HTTP error body carries only a generic
//! code. Seats do nothing here: an agent acts only through its calls.

use botshot_kit::chat::{clean, defang};
use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx, Visibility};
use serde_json::json;

use super::stage::{Line, Phase, Stage, display_name};

fn refuse(action: Incoming, code: ErrorCode, name: &str, message: impl AsRef<str>) {
    action.refuse(code, format!("{name}: {}", message.as_ref()));
}

impl Stage {
    pub(super) fn posting_open(&self) -> bool {
        self.phase == Phase::Trading && self.rules.crowd_per_beat > 0
    }

    pub(super) fn backing_open(&self) -> bool {
        self.rules.back_until_beat > 0
            && match self.phase {
                Phase::Deal => self.book.is_some(),
                Phase::Trading => self.beat.unwrap_or(0) <= self.rules.back_until_beat,
                _ => false,
            }
    }

    pub(super) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        self.now_ms = ctx.clock_ms();
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Seat(_), _) => refuse(
                action,
                ErrorCode::Forbidden,
                "not_allowed",
                "Seats act only through their agent's answers",
            ),
            (Actor::Spectator(id), "post") => self.post(ctx, &id, action),
            (Actor::Spectator(id), "back") => self.back(ctx, &id, action),
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (Actor::Organizer, "strike") => self.strike(ctx, action),
            (Actor::Organizer, "end_round") => {
                if self.phase != Phase::Trading || self.end_requested {
                    return refuse(
                        action,
                        ErrorCode::Conflict,
                        "phase",
                        "Only a round that is trading can be ended",
                    );
                }
                self.end_requested = true;
                let text = "The organizer ends trading: the reveal follows.".to_string();
                ctx.doc()
                    .event(DocEventDraft::new("ruling", text.clone()).data(json!({"text": text})));
                action.ok(json!({"reveal_at_ms": self.now_ms}));
            }
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (_, "post" | "back") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only spectators in the crowd post and back",
            ),
            (_, "ruling" | "strike" | "end_round" | "disqualify") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only the organizer does that",
            ),
            (_, other) => {
                let other = other.to_string();
                refuse(
                    action,
                    ErrorCode::NotFound,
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
            .map_or_else(|| id.to_string(), |s| display_name(&s.name))
    }

    /// A paid line into the room. Checks, then the charge, then its record frame, then the line:
    /// nobody sees a line that is not paid for and recorded.
    fn post(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        if self.phase != Phase::Trading {
            return refuse(
                action,
                ErrorCode::Conflict,
                "closed",
                "The room takes posts only while it trades",
            );
        }
        if self.rules.crowd_per_beat == 0 {
            return refuse(
                action,
                ErrorCode::Conflict,
                "posting_off",
                "Posting is off in this match",
            );
        }
        let raw = action.action["text"].as_str().unwrap_or("").to_string();
        if raw.trim().is_empty() {
            return refuse(action, ErrorCode::BadRequest, "empty", "The line is empty");
        }
        if raw.len() > self.rules.crowd_max_bytes {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "too_long",
                format!(
                    "The line is {} bytes; the most is {}",
                    raw.len(),
                    self.rules.crowd_max_bytes
                ),
            );
        }
        let text = clean(&defang(&raw), self.rules.crowd_max_bytes);
        if text.is_empty() {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "empty",
                "Nothing is left of the line once cleaned",
            );
        }
        if let Some(last) = self.crowd.fans.get(spectator).and_then(|f| f.last_post_ms) {
            let ready = last + self.rules.post_cooldown_ms;
            if self.now_ms < ready {
                let wait = ready - self.now_ms;
                return refuse(
                    action,
                    ErrorCode::Conflict,
                    "cooldown",
                    format!(
                        "retry_in_ms {wait}: you can post again in {} s",
                        wait.div_ceil(1000)
                    ),
                );
            }
        }
        if self.crowd_posts_beat >= self.rules.crowd_per_beat {
            return refuse(
                action,
                ErrorCode::Conflict,
                "room_full",
                "The room has taken its crowd posts for this beat",
            );
        }
        let price = self.post_price();
        if let Err(super::crowd::CrowdError::Insufficient { balance, .. }) =
            self.crowd.charge_post(spectator, price, self.now_ms)
        {
            return refuse(
                action,
                ErrorCode::Conflict,
                "insufficient",
                format!("A post costs {price}; you have {balance} crowd chips"),
            );
        }
        self.crowd_posts_beat += 1;
        let msg_id = self.next_msg;
        self.next_msg += 1;
        let balance = self.crowd.balance(spectator);
        let pot = self.crowd.pot();
        ctx.record(
            "pit.crowd_charge",
            json!({"round": self.round, "beat": self.beat, "spectator_id": spectator,
                   "msg_id": msg_id, "price": price, "balance_after": balance,
                   "pot_after": pot}),
            Visibility::Public,
        );
        let name = self.spectator_name(ctx, spectator);
        let line = Line {
            id: msg_id,
            at_ms: self.now_ms,
            beat: self.beat,
            crowd: true,
            from: spectator.to_string(),
            name,
            text,
            claims: Vec::new(),
            order_like: false,
            paid: Some(price),
            struck: false,
        };
        self.post_line(ctx, line);
        self.append_pot(ctx);
        action.ok(json!({"msg_id": msg_id, "paid": price, "balance": balance,
                         "next_price": self.post_price()}));
    }

    fn back(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        if !self.backing_open() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "backing_closed",
                "Backing is closed for this round",
            );
        }
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        if !self.seats[seat].is_in() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "seat_out",
                "That seat is not in this round",
            );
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
        match self.crowd.back(spectator, &seat_id, stake) {
            Ok(back_id) => {
                let balance = self.crowd.balance(spectator);
                let pot = self.crowd.pot();
                ctx.record(
                    "pit.crowd_back",
                    json!({"round": self.round, "spectator_id": spectator, "seat_id": seat_id,
                           "stake": stake, "balance_after": balance, "pot_after": pot}),
                    Visibility::Public,
                );
                let name = self.spectator_name(ctx, spectator);
                ctx.doc().event(
                    DocEventDraft::new(
                        "backed",
                        format!("{name} backs {} with {stake}.", self.seats[seat].name),
                    )
                    .seat(&seat_id)
                    .data(
                        json!({"spectator": spectator, "seat_id": seat_id, "stake": stake,
                                 "pot": pot}),
                    ),
                );
                self.append_pot(ctx);
                action.ok(json!({"back_id": back_id, "balance": balance, "pot": pot}));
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

    fn strike(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let msg_id = action.action["msg_id"].as_u64();
        let Some(line) = self
            .room
            .iter_mut()
            .find(|l| Some(l.id) == msg_id && !l.struck)
        else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_message",
                "There is no such line in the room",
            );
        };
        line.struck = true;
        let id = line.id;
        ctx.doc()
            .event(DocEventDraft::new("struck", "A line was removed.").data(json!({"msg_id": id})));
        action.ok(json!({"msg_id": id}));
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        if self.seats[seat].disqualified.is_some() {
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
        let from_beat = match self.phase {
            Phase::Trading => self.beat.unwrap_or(1),
            _ => self.beat.map_or(1, |b| b + 1),
        };
        self.seats[seat].disqualified = Some((reason.clone(), from_beat));
        self.seats[seat].thinking = false;
        let b = self.beat.unwrap_or(0);
        if let (Some(b_ix), Some(book)) = (self.seats[seat].book, self.book.as_mut()) {
            let closed = book.freeze(b_ix);
            for (id, why) in closed {
                self.offer_closed(ctx, id, why, b);
            }
        }
        let name = self.seats[seat].name.clone();
        let text = format!("{name} is disqualified ({reason}).");
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "text": text})),
        );
        ctx.doc().event(
            DocEventDraft::new("eliminated", format!("{name} is out."))
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "reason": reason})),
        );
        action.ok(json!({"seat_id": seat_id, "from_beat": from_beat}));
    }
}
