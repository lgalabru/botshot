//! What people do (`docs/games/paper-trail.md`, section 6): the crowd's trades, closes, choices
//! and opt-outs, and the organizer's rulings, early round ends, forfeits and disqualifications.
//! Seats have no actions. An error's message starts with the page's error name and a colon
//! (`over_cap: …`), since the HTTP error body carries only a generic code.

use botshot_exchange::{Reject, Side};
use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx, Visibility};
use serde_json::{Value, json};

use super::stage::{By, CROWD_REACH, PhaseKind, Stage, parse_code, round2};
use super::{
    COMPANIES, COMPANY_LIST, OUTCOME_LIST, code_text, company_index, jump_pct, outcome_index,
};

/// Lot sizes a spectator may trade.
pub(crate) const SIZES: [f64; 3] = [5.0, 20.0, 50.0];
/// The window `taps_per_10s` counts over.
const TAP_WINDOW_MS: u64 = 10_000;

/// A refusal: the page's error name, the host's code, a sentence, and what the private
/// `trade_rejected` event carries, if any.
pub(crate) struct Refusal {
    pub name: &'static str,
    pub code: ErrorCode,
    pub message: String,
    pub data: Option<Value>,
}

fn refusal(name: &'static str, message: impl Into<String>) -> Refusal {
    let code = match name {
        "unknown_company" | "bad_size" | "bad_side" | "unknown_event" | "bad_text"
        | "bad_trader" => ErrorCode::BadRequest,
        "unknown_trader" | "unknown_seat" => ErrorCode::NotFound,
        "forbidden" | "not_insider" => ErrorCode::Forbidden,
        _ => ErrorCode::Conflict,
    };
    Refusal {
        name,
        code,
        message: message.into(),
        data: None,
    }
}

fn refuse(action: Incoming, refusal: Refusal) {
    action.refuse(
        refusal.code,
        format!("{}: {}", refusal.name, refusal.message),
    );
}

impl Stage {
    pub(crate) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let kind = action.kind().to_string();
        let actor = action.actor.clone();
        let result = match (&actor, kind.as_str()) {
            (Actor::Spectator(id), "trade" | "close" | "choose" | "opt_out") => {
                if !self.by_spectator.contains_key(id) {
                    self.join_crowd(ctx);
                }
                let Some(&i) = self.by_spectator.get(id) else {
                    return refuse(
                        action,
                        refusal("forbidden", "Join the crowd before you act"),
                    );
                };
                self.traders[i].last_action_ms = Some(ctx.clock_ms());
                let result = match kind.as_str() {
                    "trade" => self.trade(ctx, i, &action.action),
                    "close" => self.close(ctx, i, &action.action),
                    "choose" => self.choose(ctx, i, &action.action),
                    _ => self.opt_out(ctx, i, &action.action),
                };
                if let Err(r) = &result
                    && let Some(data) = &r.data
                {
                    ctx.doc().event(
                        DocEventDraft::new("trade_rejected", r.message.clone())
                            .to(Visibility::Spectator(id.clone()))
                            .data(data.clone()),
                    );
                }
                result
            }
            (Actor::Organizer, "ruling") => self.ruling(ctx, &action.action),
            (Actor::Organizer, "end_round") => self.end_round(ctx),
            (Actor::Organizer, "forfeit") => self.organizer_forfeit(ctx, &action.action),
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, &action.action),
            (_, "trade" | "close" | "choose" | "opt_out") => Err(refusal(
                "forbidden",
                "Only spectators in the crowd trade; seats have no actions",
            )),
            (_, "ruling" | "end_round" | "forfeit" | "disqualify") => {
                Err(refusal("forbidden", "Only the organizer does that"))
            }
            (_, other) => Err(Refusal {
                name: "unknown_action",
                code: ErrorCode::BadRequest,
                message: format!("There is no action {other:?}"),
                data: None,
            }),
        };
        match result {
            Ok(value) => action.ok(value),
            Err(r) => refuse(action, r),
        }
    }

    fn trading_open(&self) -> bool {
        matches!(self.phase.kind, PhaseKind::Warmup | PhaseKind::Trading)
    }

    fn company_of(value: &Value) -> Result<usize, Refusal> {
        let text = value["company"].as_str().unwrap_or("");
        company_index(&text.to_uppercase())
            .or_else(|| {
                value["company"]
                    .as_u64()
                    .map(|c| c as usize)
                    .filter(|&c| c < COMPANIES)
            })
            .ok_or_else(|| refusal("unknown_company", format!("There is no company {text:?}")))
    }

    /// Takes a tap if the spectator has one left in the window.
    fn tap(&mut self, i: usize, now: u64) -> Result<(), Refusal> {
        let limit = self.rules.taps_per_10s;
        let taps = &mut self.traders[i].taps;
        while taps.front().is_some_and(|&at| at + TAP_WINDOW_MS <= now) {
            taps.pop_front();
        }
        if taps.len() >= limit {
            let retry = taps.front().map_or(0, |&at| at + TAP_WINDOW_MS - now);
            return Err(Refusal {
                data: Some(json!({"reason": "rate_limited", "retry_in_ms": retry})),
                ..refusal(
                    "rate_limited",
                    format!(
                        "{limit} orders per 10 s: try again in {:.1} s",
                        retry as f64 / 1000.0
                    ),
                )
            });
        }
        taps.push_back(now);
        Ok(())
    }

    pub(crate) fn taps_left(&self, i: usize, now: u64) -> usize {
        let used = self.traders[i]
            .taps
            .iter()
            .filter(|&&at| at + TAP_WINDOW_MS > now)
            .count();
        self.rules.taps_per_10s.saturating_sub(used)
    }

    fn trade(&mut self, ctx: &mut StageCtx, i: usize, value: &Value) -> Result<Value, Refusal> {
        if !self.trading_open() {
            return Err(refusal(
                "market_closed",
                "The markets are closed until the next round",
            ));
        }
        let company = Self::company_of(value)?;
        let side = match value["side"].as_str() {
            Some("buy") => Side::Buy,
            Some("sell") => Side::Sell,
            _ => return Err(refusal("bad_side", "side is \"buy\" or \"sell\"")),
        };
        let size = value["size"].as_f64().unwrap_or(0.0);
        if !SIZES.contains(&size) {
            return Err(refusal("bad_size", "size is 5, 20 or 50 lots"));
        }
        let sign: i64 = if side == Side::Buy { 1 } else { -1 };
        let room = self.round.caps[company] - self.position(i, company) * sign;
        if (room as f64) < size {
            let max_lots = room.max(0);
            let ticker = COMPANY_LIST[company].ticker;
            return Err(Refusal {
                data: Some(json!({"reason": "over_cap", "max_lots": max_lots})),
                ..refusal(
                    "over_cap",
                    format!("Over your cap in {ticker}: at most {max_lots} lots."),
                )
            });
        }
        self.send(ctx, i, company, side, size)
    }

    fn close(&mut self, ctx: &mut StageCtx, i: usize, value: &Value) -> Result<Value, Refusal> {
        if !self.trading_open() {
            return Err(refusal(
                "market_closed",
                "The markets are closed until the next round",
            ));
        }
        let company = Self::company_of(value)?;
        let held = self.position(i, company);
        if held == 0 {
            return Err(refusal(
                "flat",
                format!("You hold nothing in {}", COMPANY_LIST[company].ticker),
            ));
        }
        let side = if held > 0 { Side::Sell } else { Side::Buy };
        self.send(ctx, i, company, side, held.unsigned_abs() as f64)
    }

    /// One spectator order, 1 % through the touch.
    fn send(
        &mut self,
        ctx: &mut StageCtx,
        i: usize,
        company: usize,
        side: Side,
        size: f64,
    ) -> Result<Value, Refusal> {
        let now = ctx.clock_ms();
        let no_liquidity = || Refusal {
            data: Some(json!({"reason": "no_liquidity"})),
            ..refusal("no_liquidity", "Nothing on the book to trade against")
        };
        let Some(price) = self.limit(company, side, CROWD_REACH) else {
            return Err(no_liquidity());
        };
        self.tap(i, now)?;
        let report = match self.submit(i, company, side, size, price, now.max(self.now)) {
            Ok(report) => report,
            Err(Reject::InsufficientCash | Reject::InsufficientMargin) => {
                return Err(Refusal {
                    data: Some(json!({"reason": "insufficient"})),
                    ..refusal("insufficient", "Not enough credits for that order")
                });
            }
            Err(Reject::PositionCap) => {
                return Err(Refusal {
                    data: Some(json!({"reason": "over_cap", "max_lots": 0})),
                    ..refusal("over_cap", "The order would take you past your cap")
                });
            }
            Err(Reject::Halted | Reject::Settled | Reject::NotListed) => {
                return Err(refusal("market_closed", "The market is closed"));
            }
            Err(other) => return Err(refusal("trade_failed", other.to_string())),
        };
        if report.filled <= 0.0 {
            return Err(no_liquidity());
        }
        // In line for the pot: an order of its own filled this round, as the tape shows.
        self.traders[i].traded_this_round = true;
        self.dirty = true;
        let account = self.traders[i].account;
        Ok(json!({
            "order_id": report.order_id.0,
            "filled": report.filled,
            "avg_price": report.avg_price.map(round2),
            "position": self.position(i, company),
            "cash": round2(self.ex.cash(account).unwrap_or(0.0)),
            "equity": round2(self.ex.equity(account).unwrap_or(0.0)),
        }))
    }

    fn choose(&mut self, ctx: &mut StageCtx, i: usize, value: &Value) -> Result<Value, Refusal> {
        let round = self.round.round;
        let Some(s) = self
            .round
            .slots
            .iter()
            .position(|slot| slot.trader == i && self.phase.kind == PhaseKind::Trading)
        else {
            return Err(refusal("not_insider", "You are not an insider this round"));
        };
        // Late is late, whether or not the choice made for it has landed yet.
        match &self.round.slots[s].choice {
            Some(choice) if choice.by == By::Person => {
                return Err(refusal("already_chosen", "Your choice is made"));
            }
            Some(_) => {
                return Err(refusal(
                    "choose_closed",
                    "The time to choose has passed: the choice was made for you",
                ));
            }
            None if ctx.clock_ms() >= self.phase.start_ms + self.rules.choose_ms => {
                return Err(refusal("choose_closed", "The time to choose has passed"));
            }
            None => {}
        }
        let company = Self::company_of(value)?;
        if !self.round.slots[s].shortlist.contains(&company) {
            let [a, b] = self.round.slots[s].shortlist;
            return Err(refusal(
                "not_on_shortlist",
                format!(
                    "Pick {} or {}",
                    COMPANY_LIST[a].ticker, COMPANY_LIST[b].ticker
                ),
            ));
        }
        let event = value["event"]
            .as_str()
            .and_then(outcome_index)
            .filter(|&o| o > 0)
            .ok_or_else(|| refusal("unknown_event", "event is one of the six on the menu"))?;
        let commitment = self.make_choice(ctx, s, company, event, By::Person);
        Ok(json!({
            "round": round, "company": company, "event": OUTCOME_LIST[event].key,
            "jump_pct": jump_pct(event), "commitment": commitment.digest,
        }))
    }

    fn opt_out(&mut self, ctx: &mut StageCtx, i: usize, value: &Value) -> Result<Value, Refusal> {
        let out = value["out"].as_bool().unwrap_or(true);
        let now = ctx.clock_ms();
        let tr = &mut self.traders[i];
        tr.opted_out = out;
        let code = tr.code;
        self.opts.push((code, out, now));
        ctx.record(
            "pt.opt",
            json!({"trader": code, "out": out, "at_ms": now}),
            Visibility::Public,
        );
        self.dirty = true;
        Ok(json!({"eligible_next": self.eligible_next(i)}))
    }

    /// Whether trader `i` would be eligible if the next draw were now.
    pub(crate) fn eligible_next(&self, i: usize) -> bool {
        let tr = &self.traders[i];
        let insider_now = self.round.slots.iter().any(|s| s.trader == i);
        !tr.opted_out && !insider_now && tr.taker_fills >= self.rules.eligible_trades
    }

    fn ruling(&mut self, ctx: &mut StageCtx, value: &Value) -> Result<Value, Refusal> {
        let text = value["text"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() || text.chars().count() > 500 {
            return Err(refusal("bad_text", "A ruling is 1 to 500 characters"));
        }
        let seat_id = value["seat_id"].as_str().map(str::to_string);
        let mut draft = DocEventDraft::new("ruling", text.clone())
            .data(json!({"seat_id": seat_id, "text": text}));
        if let Some(seat) = &seat_id {
            draft = draft.seat(seat);
        }
        let event_id = ctx.doc().event(draft);
        self.rulings += 1;
        Ok(json!({"event_id": event_id}))
    }

    fn end_round(&mut self, _ctx: &mut StageCtx) -> Result<Value, Refusal> {
        if self.phase.kind != PhaseKind::Trading {
            return Err(refusal("not_trading", "No round is trading"));
        }
        // Trading ends at the next step: nothing steps after this one.
        let at = self.now + self.rules.step_ms;
        self.phase.end_ms = self.phase.end_ms.min(at);
        self.dirty = true;
        Ok(json!({"round": self.round.round, "at_ms": self.phase.end_ms}))
    }

    fn organizer_forfeit(&mut self, ctx: &mut StageCtx, value: &Value) -> Result<Value, Refusal> {
        let Some(code) = parse_code(&value["trader"]) else {
            return Err(refusal("unknown_trader", "trader is a code such as #0412"));
        };
        let Some(&i) = self.by_code.get(&code) else {
            return Err(refusal(
                "unknown_trader",
                format!("No trader {}", code_text(code)),
            ));
        };
        if self.phase.kind != PhaseKind::Trading {
            return Err(refusal("not_trading", "No round is trading"));
        }
        self.traders[i].forfeited = true;
        let reason = value["reason"].as_str().unwrap_or("").to_string();
        ctx.record(
            "pt.forfeit",
            json!({"round": self.round.round, "trader": code, "reason": reason}),
            Visibility::Admin,
        );
        Ok(json!({"round": self.round.round, "trader": code_text(code)}))
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, value: &Value) -> Result<Value, Refusal> {
        let id = value["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seats.iter_mut().find(|s| s.id == id) else {
            return Err(refusal(
                "unknown_seat",
                format!("No seat {id:?} is playing"),
            ));
        };
        if seat.out {
            return Err(refusal("seat_out", format!("{} is already out", seat.name)));
        }
        seat.out = true;
        seat.status = "out";
        let name = seat.name.clone();
        let reason = value["reason"].as_str().unwrap_or("").to_string();
        // The record says when the seat left the pool, so a bust can be checked from it.
        ctx.record(
            "pt.disqualified",
            json!({"seat_id": id, "at_ms": ctx.clock_ms(), "reason": reason}),
            Visibility::Public,
        );
        ctx.doc().event(
            DocEventDraft::new("eliminated", format!("{name} is disqualified."))
                .seat(&id)
                .data(json!({"seat_id": id, "cause": "disqualified", "reason": reason})),
        );
        self.dirty = true;
        Ok(json!({"seat_id": id}))
    }
}
