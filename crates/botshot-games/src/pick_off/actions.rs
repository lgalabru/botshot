//! What people do during the stage: the crowd's trades and the organizer's rulings,
//! disqualifications and kicks. An error's message starts with the page's error name and a
//! colon (`cooldown: retry_in_ms 420`), since the HTTP error body carries only a generic code.
//! Makers do nothing here: a maker acts only through its model.

use botshot_exchange::Side;
use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx};
use serde_json::{Value, json};

use super::market::{Refusal, Taken, credits, price, round2};
use super::stage::Stage;

/// The longest ruling the organizer may post.
const RULING_BYTES: usize = 280;

fn refuse(action: Incoming, code: ErrorCode, name: &str, message: impl AsRef<str>) {
    action.refuse(code, format!("{name}: {}", message.as_ref()));
}

fn code_of(name: &str) -> ErrorCode {
    match name {
        "bad_qty" | "bad_side" => ErrorCode::BadRequest,
        "kicked" => ErrorCode::Forbidden,
        _ => ErrorCode::Conflict,
    }
}

impl Stage {
    pub(super) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Seat(_), _) => refuse(
                action,
                ErrorCode::Forbidden,
                "not_allowed",
                "Makers act only through their model",
            ),
            (Actor::Spectator(id), "trade") => self.trade(ctx, &id, action),
            (Actor::Spectator(id), "flatten") => self.flatten(ctx, &id, action),
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (Actor::Organizer, "kick") => self.kick(ctx, action),
            (_, "trade" | "flatten") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only spectators in the crowd trade",
            ),
            (_, "ruling" | "disqualify" | "kick") => refuse(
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

    fn taker_for(&mut self, ctx: &StageCtx, id: &str) -> usize {
        let name = ctx
            .spectators()
            .into_iter()
            .find(|s| s.id == id)
            .map_or_else(|| id.to_string(), |s| s.name);
        self.e.spectator(id, &name, self.now_ms)
    }

    fn answer(&self, t: usize, taken: &Taken) -> Value {
        let e = &self.e;
        let account = e.takers[t]
            .account
            .expect("a taker that traded has an account");
        json!({
            "order_id": taken.order_id,
            "filled": taken.filled,
            "avg_price": taken.avg_price.map(round2),
            "fills": taken.fills.iter().map(|(m, p, n)| json!({
                "seat_id": e.makers[*m].seat_id, "price": price(*p), "size": n}))
                .collect::<Vec<_>>(),
            "position": e.position(account),
            "cash": e.ex.cash(account).map(round2),
            "extracted": credits(e.extracted(t)),
            "cooldown_ms": e.rules.crowd_cooldown_ms,
        })
    }

    fn send(&mut self, t: usize, side: Side, qty: i64, action: Incoming) {
        match self.e.take(t, side, qty, self.now_ms) {
            Ok(taken) => {
                let body = self.answer(t, &taken);
                action.ok(body);
            }
            Err(Refusal { name, message }) => refuse(action, code_of(name), name, message),
        }
    }

    fn trade(&mut self, ctx: &mut StageCtx, id: &str, action: Incoming) {
        let t = self.taker_for(ctx, id);
        let side = match action.action.get("side").and_then(Value::as_str) {
            Some("buy") => Side::Buy,
            Some("sell") => Side::Sell,
            _ => {
                return refuse(
                    action,
                    ErrorCode::BadRequest,
                    "bad_side",
                    "side is \"buy\" or \"sell\"",
                );
            }
        };
        let qty = action
            .action
            .get("qty")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        self.send(t, side, qty, action);
    }

    fn flatten(&mut self, ctx: &mut StageCtx, id: &str, action: Incoming) {
        let t = self.taker_for(ctx, id);
        let pos = self.e.takers[t]
            .account
            .map_or(0, |account| self.e.position(account));
        if pos == 0 && !self.e.takers[t].kicked && self.e.phase() == super::market::Phase::Trading {
            let ready = self.e.takers[t].ready_ms;
            if self.now_ms >= ready {
                return refuse(action, ErrorCode::Conflict, "flat", "You hold nothing");
            }
        }
        let side = if pos > 0 { Side::Sell } else { Side::Buy };
        let qty = pos.abs().min(self.e.rules.crowd_max_order).max(1);
        if pos == 0 {
            // Kicked, closed or cooling down: the order is refused with that name.
            match self.e.take(t, side, 0, self.now_ms) {
                Err(Refusal { name, message }) if name != "bad_qty" => {
                    return refuse(action, code_of(name), name, message);
                }
                _ => return refuse(action, ErrorCode::Conflict, "flat", "You hold nothing"),
            }
        }
        self.send(t, side, qty, action);
    }

    fn ruling(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let text = action
            .action
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() || text.len() > RULING_BYTES {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_text",
                format!("A ruling is 1 to {RULING_BYTES} bytes of text"),
            );
        }
        let seat_id = action
            .action
            .get("seat_id")
            .and_then(Value::as_str)
            .map(str::to_string);
        let mut draft = DocEventDraft::new("ruling", text.clone())
            .data(json!({"seat_id": seat_id, "text": text}));
        if let Some(seat) = &seat_id {
            draft = draft.seat(seat);
        }
        let event_id = ctx.doc().event(draft);
        action.ok(json!({"event_id": event_id}));
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let seat_id = action
            .action
            .get("seat_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let reason = action
            .action
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(i) = self.e.makers.iter().position(|m| m.seat_id == seat_id) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_seat",
                format!("There is no maker {seat_id:?}"),
            );
        };
        if self.e.makers[i].out {
            return refuse(
                action,
                ErrorCode::Conflict,
                "seat_out",
                "That maker is already out",
            );
        }
        self.e.disqualify(i);
        let name = self.e.makers[i].name.clone();
        let text = if reason.is_empty() {
            format!("{name} is disqualified.")
        } else {
            format!("{name} is disqualified: {reason}")
        };
        ctx.doc().event(
            DocEventDraft::new("eliminated", text)
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "cause": "disqualified", "reason": reason})),
        );
        action.ok(json!({"seat_id": seat_id, "at_step": self.e.step}));
    }

    fn kick(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let id = action
            .action
            .get("spectator_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !ctx.spectators().iter().any(|s| s.id == id) {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_spectator",
                format!("There is no spectator {id:?}"),
            );
        }
        let t = self.taker_for(ctx, &id);
        if self.e.takers[t].kicked {
            return refuse(
                action,
                ErrorCode::Conflict,
                "already_kicked",
                "That spectator is already out of trading",
            );
        }
        self.e.kick(t);
        let position = self.e.takers[t]
            .account
            .map_or(0, |account| self.e.position(account));
        action.ok(json!({"spectator_id": id, "position": position}));
    }
}
