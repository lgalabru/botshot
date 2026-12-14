//! What people do during a stage: a seat's drop, the crowd's bets, and the organizer's drops,
//! rulings, early ring ends and disqualifications. An error's message starts with the page's
//! error name and a colon (`drop_closed: …`), since the HTTP error body carries only a generic
//! code.

use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx, Visibility};
use serde_json::json;

use super::crowd::CrowdError;
use super::stage::{By, Cause, Out, Phase, Stage, credits, thousands_int};

fn refuse(action: Incoming, code: ErrorCode, name: &str, message: impl AsRef<str>) {
    action.refuse(code, format!("{name}: {}", message.as_ref()));
}

fn code_of(name: &str) -> ErrorCode {
    match name {
        "unknown_seat" => ErrorCode::NotFound,
        "bad_step" | "bad_stake" | "bad_text" => ErrorCode::BadRequest,
        _ => ErrorCode::Conflict,
    }
}

impl Stage {
    pub(super) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        self.now_ms = ctx.clock_ms();
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Seat(id), "drop") => match self.seat_index(&id) {
                Some(seat) => self.drop_action(action, seat, By::Seat),
                None => refuse(
                    action,
                    ErrorCode::Forbidden,
                    "forbidden",
                    "This seat is not playing",
                ),
            },
            (Actor::Organizer, "drop") => {
                let id = action.action["seat_id"].as_str().unwrap_or("").to_string();
                match self.seat_index(&id) {
                    Some(seat) => self.drop_action(action, seat, By::Organizer),
                    None => refuse(
                        action,
                        ErrorCode::NotFound,
                        "unknown_seat",
                        format!("No seat {id:?} is playing"),
                    ),
                }
            }
            (Actor::Spectator(id), "bet_cut") => self.bet(ctx, &id, action),
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (Actor::Organizer, "end_ring") => {
                if self.phase != Phase::Ring || self.end_ring {
                    return refuse(
                        action,
                        ErrorCode::Conflict,
                        "not_in_ring",
                        "No ring is being played",
                    );
                }
                self.end_ring = true;
                action.ok(json!({"ring": self.ring, "at_step": self.step + 1}));
            }
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (_, "drop") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "A seat drops itself; the organizer may drop any seat",
            ),
            (_, "bet_cut") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only spectators in the crowd bet",
            ),
            (_, "ruling" | "end_ring" | "disqualify") => refuse(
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

    fn drop_action(&mut self, action: Incoming, seat: usize, by: By) {
        let at_step = match action.action.get("at_step") {
            None | Some(serde_json::Value::Null) => None,
            Some(value) => match value.as_u64() {
                Some(step) => Some(step),
                None => {
                    return refuse(
                        action,
                        ErrorCode::BadRequest,
                        "bad_step",
                        "at_step must be a whole step number",
                    );
                }
            },
        };
        match self.request_drop(seat, at_step, by) {
            Ok(result) => action.ok(result),
            Err((name, message)) => refuse(action, code_of(name), name, message),
        }
    }

    fn bet(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        if !self.bets_open() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "betting_closed",
                "Bets are taken in the first part of a ring",
            );
        }
        if self.k_now() == 0 {
            return refuse(
                action,
                ErrorCode::Conflict,
                "no_cut_this_ring",
                format!("Nobody is cut in ring {}", self.ring),
            );
        }
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_seat",
                format!("No seat {seat_id:?} is playing"),
            );
        };
        if !self.seats[seat].live() {
            let name = self.seats[seat].name.clone();
            return refuse(
                action,
                ErrorCode::Conflict,
                "seat_out",
                format!("{name} is already out"),
            );
        }
        let Some(stake) = action.action["stake"].as_i64() else {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_stake",
                "stake must be a whole number of chips, at least 1",
            );
        };
        match self.crowd.bet(spectator, &seat_id, stake, self.ring) {
            Err(CrowdError::BadStake) => refuse(
                action,
                ErrorCode::BadRequest,
                "bad_stake",
                "stake must be a whole number of chips, at least 1",
            ),
            Err(CrowdError::Insufficient) => {
                let balance = self.crowd.balance(spectator);
                refuse(
                    action,
                    ErrorCode::Conflict,
                    "insufficient",
                    format!("{} chips left", thousands_int(balance)),
                )
            }
            Ok(bet_id) => {
                let pool = self.crowd.pool();
                ctx.record(
                    "sq.crowd",
                    json!({"kind": "bet", "bet_id": bet_id, "spectator_id": spectator,
                           "seat_id": seat_id, "stake": stake, "ring": self.ring, "pool": pool}),
                    Visibility::Public,
                );
                self.append_pool(ctx);
                self.refresh_spectator(ctx, spectator, "");
                action.ok(json!({"bet_id": bet_id, "ring": self.ring,
                                 "balance": self.crowd.balance(spectator), "pool": pool}));
            }
        }
    }

    fn ruling(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let text = action.action["text"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() || text.chars().count() > 280 {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_text",
                "A ruling is 1 to 280 characters",
            );
        }
        let seat_id = action.action["seat_id"].as_str().map(str::to_string);
        let mut draft = DocEventDraft::new("ruling", text.clone());
        if let Some(id) = &seat_id {
            draft = draft.seat(id);
        }
        let event_id = ctx
            .doc()
            .event(draft.data(json!({"seat_id": seat_id, "text": text})));
        action.ok(json!({"event_id": event_id}));
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let reason = action.action["reason"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(seat) = self.seat_index(&id) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_seat",
                format!("No seat {id:?} is playing"),
            );
        };
        if !self.seats[seat].live() || self.phase == Phase::Over {
            let name = self.seats[seat].name.clone();
            return refuse(
                action,
                ErrorCode::Conflict,
                "seat_out",
                format!("{name} is already out"),
            );
        }
        let score = self.score(seat);
        self.disqualified += 1;
        let ring = self.ring;
        self.take_out(
            seat,
            Out {
                ring,
                cause: Cause::Disqualified,
                at_ms: self.now_ms,
                score,
                order: self.disqualified,
                reason: (!reason.is_empty()).then(|| reason.clone()),
            },
        );
        self.closing_progress(ctx);
        let refunds = self.crowd.refund_seat(&id);
        if !refunds.is_empty() {
            ctx.record(
                "sq.crowd",
                json!({"kind": "refund", "seat_id": id, "refunds": refunds}),
                Visibility::Public,
            );
            for spectator in refunds.keys() {
                self.refresh_spectator(ctx, spectator, "");
            }
            self.append_pool(ctx);
        }
        let rank = self.seats.len() + 1 - self.disqualified;
        let name = self.seats[seat].name.clone();
        let text = if reason.is_empty() {
            format!("{name} is disqualified.")
        } else {
            format!("{name} is disqualified: {reason}")
        };
        ctx.doc().event(
            DocEventDraft::new("eliminated", text)
                .seat(&id)
                .data(json!({
                    "seat_id": id, "ring": ring, "score": credits(score), "rank": rank,
                    "cause": "disqualified",
                })),
        );
        if self.live_count() == 1 && self.phase != Phase::Over {
            // The last seat standing has nobody left to beat: the ring ends after this step.
            self.end_ring = self.phase == Phase::Ring;
        }
        action.ok(json!({"seat_id": id, "ring": ring}));
    }
}
