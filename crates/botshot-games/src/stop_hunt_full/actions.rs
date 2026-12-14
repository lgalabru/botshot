//! What people do during a round: the crowd's match picks and bracket entries, and the
//! organizer's featured match, rulings, early bells and disqualifications. An error's message
//! starts with the page's error name and a colon, since the HTTP body carries only a generic
//! code. Seats have no actions: the models play.

use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx, Visibility};
use serde_json::{Value, json};

use super::bracket::DecidedBy;
use super::crowd::CrowdError;
use super::stage::{Phase, Stage, Status};

const RULING_CHARS: usize = 280;

fn refuse(action: Incoming, code: ErrorCode, name: &str, message: impl AsRef<str>) {
    action.refuse(code, format!("{name}: {}", message.as_ref()));
}

impl Stage {
    /// Whether the bracket still takes entries: round 1 only, until its picks close.
    pub(super) fn bracket_open(&self) -> bool {
        self.round == 1
            && match self.phase {
                Phase::Picks => true,
                Phase::Bout => self.step < self.rules.pick_steps(),
                _ => false,
            }
    }

    /// The match a request names, by its 1-based number this round.
    fn match_index(&self, value: &Value) -> Option<usize> {
        let number = value.as_u64()? as usize;
        (number >= 1 && number <= self.matches.len()).then(|| number - 1)
    }

    pub(super) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        self.now_ms = ctx.clock_ms();
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Spectator(id), "pick_match") => self.pick_match(ctx, &id, action),
            (Actor::Spectator(id), "pick_bracket") => self.pick_bracket(ctx, &id, action),
            (Actor::Organizer, "feature") => self.feature(action),
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (Actor::Organizer, "end_bout") => self.end_bout(ctx, action),
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (_, "pick_match" | "pick_bracket") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only spectators in the crowd pick",
            ),
            (_, "feature" | "ruling" | "end_bout" | "disqualify") => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Only the organizer does that",
            ),
            (Actor::Seat(_), _) => refuse(
                action,
                ErrorCode::Forbidden,
                "forbidden",
                "Seats have no actions: the models play",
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

    fn pick_match(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        let Some(m) = self.match_index(&action.action["match"]) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_match",
                format!("This round has matches 1 to {}", self.matches.len()),
            );
        };
        let number = self.matches[m].number;
        if self.matches[m].status == Status::Over {
            return refuse(
                action,
                ErrorCode::Conflict,
                "match_over",
                format!("Match {number} is over"),
            );
        }
        if !self.matches[m].picks_open {
            return refuse(
                action,
                ErrorCode::Conflict,
                "picks_closed",
                format!("Picks on match {number} are closed"),
            );
        }
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let in_match = [self.matches[m].a, self.matches[m].b]
            .into_iter()
            .flatten()
            .any(|s| self.seats[s].id == seat_id);
        if !in_match {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "unknown_seat",
                format!("{seat_id:?} does not play match {number}"),
            );
        }
        let Some(stake) = action.action["stake"].as_i64() else {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_stake",
                "The stake is a whole number of chips, at least 1",
            );
        };
        match self
            .crowd
            .pick(spectator, self.round, number, &seat_id, stake)
        {
            Ok(pick) => {
                let pool = self.crowd.pool(self.round, number);
                let balance = self.crowd.balance(spectator);
                ctx.record(
                    "hunt.crowd",
                    json!({"kind": "pick", "pick_id": pick.id, "spectator_id": spectator,
                           "round": self.round, "match": number, "seat_id": seat_id,
                           "stake": stake}),
                    Visibility::Public,
                );
                ctx.doc().append("pool", json!([self.now_ms, number, pool]));
                self.refresh_spectator(ctx, spectator);
                action.ok(
                    json!({"pick_id": pick.id, "round": self.round, "match": number,
                                 "balance": balance, "pool": pool}),
                );
            }
            Err(CrowdError::BadStake) => refuse(
                action,
                ErrorCode::BadRequest,
                "bad_stake",
                "The stake is a whole number of chips, at least 1",
            ),
            Err(CrowdError::Insufficient) => {
                let balance = self.crowd.balance(spectator);
                refuse(
                    action,
                    ErrorCode::Conflict,
                    "insufficient",
                    format!("A stake of {stake} is more than your {balance} chips"),
                )
            }
        }
    }

    fn pick_bracket(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        self.crowd.fund(spectator);
        if !self.bracket_open() {
            return refuse(
                action,
                ErrorCode::Conflict,
                "bracket_closed",
                "Brackets are taken only in the first round, until its picks close",
            );
        }
        let picks: Option<Vec<String>> = action.action["picks"].as_array().and_then(|list| {
            list.iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect()
        });
        let Some(picks) = picks else {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_bracket",
                format!(
                    "picks is a list of {} seat ids, match order, round by round",
                    self.bracket.entry_len()
                ),
            );
        };
        if let Err(why) = self.bracket.check_entry(&picks) {
            return refuse(action, ErrorCode::BadRequest, "bad_bracket", why);
        }
        match self.crowd.enter(spectator, picks.clone()) {
            Ok((entry, paid)) => {
                let balance = self.crowd.balance(spectator);
                let pool = self.crowd.bracket_pool();
                ctx.record(
                    "hunt.crowd",
                    json!({"kind": "bracket", "entry_id": entry.id, "spectator_id": spectator,
                           "picks": picks, "paid": paid}),
                    Visibility::Public,
                );
                self.refresh_spectator(ctx, spectator);
                action.ok(
                    json!({"entry_id": entry.id, "paid": paid, "balance": balance,
                                 "pool": pool}),
                );
            }
            Err(_) => {
                let balance = self.crowd.balance(spectator);
                let fee = self.rules.bracket_fee;
                refuse(
                    action,
                    ErrorCode::Conflict,
                    "insufficient",
                    format!("The bracket costs {fee}; you have {balance} chips"),
                )
            }
        }
    }

    fn feature(&mut self, action: Incoming) {
        if action.action["auto"] == true {
            self.featured_by_organizer = false;
            self.featured_at_ms = 0;
            self.hold_until_ms = 0;
            let number = self.matches.get(self.featured).map_or(0, |m| m.number);
            return action.ok(json!({"match": number, "by": "auto"}));
        }
        let Some(m) = self.match_index(&action.action["match"]) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_match",
                format!("This round has matches 1 to {}", self.matches.len()),
            );
        };
        self.featured = m;
        self.featured_by_organizer = true;
        self.featured_at_ms = self.now_ms;
        action.ok(json!({"match": self.matches[m].number, "by": "organizer"}));
    }

    fn ruling(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let text = action.action["text"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() || text.chars().count() > RULING_CHARS {
            return refuse(
                action,
                ErrorCode::BadRequest,
                "bad_text",
                format!("A ruling is 1 to {RULING_CHARS} characters"),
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

    fn end_bout(&mut self, ctx: &mut StageCtx, action: Incoming) {
        if self.phase != Phase::Bout {
            return refuse(
                action,
                ErrorCode::Conflict,
                "not_in_bout",
                "Only a bout can be ended",
            );
        }
        let chosen: Vec<usize> = if action.action["match"].is_null() {
            (0..self.matches.len())
                .filter(|&m| self.matches[m].status != Status::Over)
                .collect()
        } else {
            let Some(m) = self.match_index(&action.action["match"]) else {
                return refuse(
                    action,
                    ErrorCode::NotFound,
                    "unknown_match",
                    format!("This round has matches 1 to {}", self.matches.len()),
                );
            };
            if self.matches[m].status == Status::Over {
                let number = self.matches[m].number;
                return refuse(
                    action,
                    ErrorCode::Conflict,
                    "match_over",
                    format!("Match {number} is over"),
                );
            }
            vec![m]
        };
        let numbers: Vec<usize> = chosen.iter().map(|&m| self.matches[m].number).collect();
        let text = match numbers.as_slice() {
            [one] => format!("The organizer rings the bell on match {one}."),
            _ => "The organizer rings the bell on every match.".to_string(),
        };
        ctx.doc()
            .event(DocEventDraft::new("ruling", text.clone()).data(json!({"text": text})));
        for m in chosen {
            self.decide_on_equity(ctx, m);
        }
        action.ok(json!({"matches": numbers, "at_step": self.step}));
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let reason = action.action["reason"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_seat",
                format!("{seat_id:?} does not play this round"),
            );
        };
        let Some(m) = self.match_of(seat) else {
            return refuse(
                action,
                ErrorCode::NotFound,
                "unknown_seat",
                format!("{seat_id:?} does not play this round"),
            );
        };
        let opponent = [self.matches[m].a, self.matches[m].b]
            .into_iter()
            .flatten()
            .find(|&s| s != seat);
        let (Some(opponent), false) = (opponent, self.matches[m].status == Status::Over) else {
            return refuse(
                action,
                ErrorCode::Conflict,
                "seat_out",
                format!("{seat_id:?} has no match left to play this round"),
            );
        };
        let name = self.seats[seat].name.clone();
        let reason = if reason.is_empty() {
            "the organizer's ruling".to_string()
        } else {
            reason
        };
        self.seats[seat].disqualified = Some(reason.clone());
        let text = format!("{name} is disqualified: {reason}.");
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "text": text})),
        );
        let step = (self.phase == Phase::Bout).then_some(self.step);
        self.end_match(ctx, m, opponent, DecidedBy::Disqualified, step);
        action.ok(json!({"seat_id": seat_id, "match": self.matches[m].number}));
    }
}
