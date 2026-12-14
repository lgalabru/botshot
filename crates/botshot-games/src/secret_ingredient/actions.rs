//! What people do during a stage (section 6): uploads, pit stops and returns, the crowd's
//! backing, and the organizer's early buzzer, rulings and disqualifications. An error's message
//! starts with the page's error name and a colon (`too_soon: …`), since the HTTP error body
//! carries only a generic code.

use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx, Visibility};
use serde_json::{Value, json};

use super::crowd::CrowdError;
use super::entry::SLOT;
use super::stage::{By, Phase, Stage, thousands_int};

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
        let seat_field = action.action["seat_id"].as_str().unwrap_or("").to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Seat(id), "upload" | "pit_stop" | "pit_return") => match self.seat_index(&id) {
                Some(seat) => self.seat_action(ctx, action, seat, By::Seat),
                None => refuse(
                    action,
                    ErrorCode::Forbidden,
                    "forbidden",
                    "This seat is not playing",
                ),
            },
            (Actor::Organizer, "upload" | "pit_stop" | "pit_return") => {
                match self.seat_index(&seat_field) {
                    Some(seat) => self.seat_action(ctx, action, seat, By::Organizer),
                    None => refuse(
                        action,
                        ErrorCode::NotFound,
                        "unknown_seat",
                        format!("No seat {seat_field:?} is playing"),
                    ),
                }
            }
            (Actor::Spectator(id), "back") => self.back(ctx, &id, action),
            (Actor::Organizer, "end_training") => {
                if self.phase != Phase::Training || self.end_training {
                    return refuse(
                        action,
                        ErrorCode::Conflict,
                        "not_training",
                        "Training is not running",
                    );
                }
                self.end_training = true;
                action.ok(json!({"at_ms": self.now_ms}));
            }
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (_, "upload" | "pit_stop" | "pit_return") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "A seat acts for itself; the organizer may act for any seat",
            ),
            (_, "back") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only spectators in the crowd back a kitchen",
            ),
            (_, "end_training" | "ruling" | "disqualify") => refuse(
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

    fn seat_action(&mut self, ctx: &mut StageCtx, action: Incoming, seat: usize, by: By) {
        match action.kind() {
            "upload" => self.upload_action(ctx, action, seat, by),
            "pit_stop" => {
                let at_step = match action.action.get("at_step") {
                    None | Some(Value::Null) => None,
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
                match self.request_pit(ctx, seat, at_step, by) {
                    Ok(result) => action.ok(result),
                    Err((name, message)) => refuse(action, code_of(name), name, message),
                }
            }
            _ => match self.request_return(seat) {
                Ok(result) => action.ok(result),
                Err((name, message)) => refuse(action, code_of(name), name, message),
            },
        }
    }

    /// An upload: in training, or in the seat's own pit stop, within the gap and the limit.
    /// Refusals are recorded too.
    fn upload_action(&mut self, ctx: &mut StageCtx, action: Incoming, seat: usize, by: By) {
        let now = self.now_ms;
        let in_pit = self.seats[seat].pit.is_some() && self.phase == Phase::Service;
        let s = &self.seats[seat];
        let refusal: Option<(&str, String)> = if action.file().is_none_or(|f| f.slot != SLOT) {
            Some(("bad_file", format!("Uploads go to the {SLOT:?} slot")))
        } else if !s.live() {
            Some(("seat_out", format!("{} is out", s.name)))
        } else if self.phase != Phase::Training && !in_pit {
            Some((
                "not_open",
                "Uploads are taken in training, and in a seat's own pit stop".into(),
            ))
        } else if s.counted >= self.rules.max_uploads {
            Some((
                "upload_limit",
                format!("{} has made its {} uploads", s.name, self.rules.max_uploads),
            ))
        } else if let Some(last) = s.last_upload_ms
            && now < last + self.rules.upload_gap_ms
        {
            let wait = last + self.rules.upload_gap_ms - now;
            Some((
                "too_soon",
                format!(
                    "retry_in_ms {wait}: uploads are at least {} s apart",
                    self.rules.upload_gap_ms / 1000
                ),
            ))
        } else {
            None
        };
        let file = action.file().cloned();
        if let Some((name, message)) = refusal {
            ctx.record(
                "si.upload",
                json!({"upload_id": null, "seat_id": s.id, "at_ms": now, "phase": self.phase.as_str(),
                       "in_pit": in_pit, "by": by.as_str(),
                       "digest": file.as_ref().map(|f| f.digest.clone()),
                       "bytes": file.as_ref().map(|f| f.size), "result": name}),
                Visibility::Public,
            );
            let code = match name {
                "bad_file" => ErrorCode::BadRequest,
                _ => ErrorCode::Conflict,
            };
            return refuse(action, code, name, message);
        }
        let file = file.expect("checked above");
        let bytes = match file.bytes() {
            Ok(bytes) => bytes,
            Err(error) => return refuse(action, ErrorCode::BadRequest, "bad_file", error),
        };
        let id = self.accept_upload(ctx, seat, &file.filename, bytes, by, in_pit, now, 0);
        let u = self.upload(id);
        action.ok(
            json!({"upload_id": id, "digest": u.digest, "bytes": u.size(), "status": "pending"}),
        );
    }

    fn back(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        if self.phase > Phase::Training {
            return refuse(
                action,
                ErrorCode::Conflict,
                "betting_closed",
                "Backing closes at the buzzer",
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
                format!("{name} is out"),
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
        match self.crowd.back(spectator, &seat_id, stake) {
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
            Ok(backing_id) => {
                let pool = self.crowd.pool();
                ctx.record(
                    "si.crowd",
                    json!({"kind": "back", "backing_id": backing_id, "spectator_id": spectator,
                           "seat_id": seat_id, "stake": stake, "pool": pool}),
                    Visibility::Public,
                );
                super::stage::series(ctx, "pool", json!([pool]));
                self.refresh_spectator(ctx, spectator, "");
                action.ok(
                    json!({"backing_id": backing_id, "balance": self.crowd.balance(spectator),
                                 "pool": pool}),
                );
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
        self.disqualified += 1;
        let account = self.seats[seat].account;
        let s = &mut self.seats[seat];
        s.out = Some(reason.clone());
        s.out_order = self.disqualified;
        s.working = None;
        s.pit = None;
        self.m.cancel_all(account);
        let refunds = self.crowd.refund_seat(&id);
        if !refunds.is_empty() {
            ctx.record(
                "si.crowd",
                json!({"kind": "refund", "seat_id": id, "refunds": refunds}),
                Visibility::Public,
            );
            for spectator in refunds.keys() {
                self.refresh_spectator(ctx, spectator, "");
            }
            super::stage::series(ctx, "pool", json!([self.crowd.pool()]));
        }
        let name = self.seats[seat].name.clone();
        let text = if reason.is_empty() {
            format!("{name} is disqualified.")
        } else {
            format!("{name} is disqualified: {reason}")
        };
        ctx.doc().event(
            DocEventDraft::new("disqualified", text)
                .seat(&id)
                .data(json!({"seat_id": id, "reason": reason})),
        );
        action.ok(json!({"seat_id": id}));
    }
}
