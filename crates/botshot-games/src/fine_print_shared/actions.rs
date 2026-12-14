//! What people do: teams post prompts in windows, spectators overwrite crowd lines and pick,
//! organizers moderate and rule. An error's message starts with the page's error name and a
//! colon (`stale_line: …`), since the HTTP error body carries only a generic code.

use std::collections::BTreeSet;

use botshot_kit::chat::clean;
use botshot_kit::{Actor, DocEventDraft, ErrorCode, Incoming, StageCtx, Visibility};
use serde_json::json;

use super::crowd::{self, LineError};
use super::entry::{self, PromptError};
use super::stage::{
    POSTS_PER_WINDOW, Phase, Post, RESTART_MS, SeatKind, Stage, display_name, quotes_any,
};

fn refuse(action: Incoming, code: ErrorCode, name: &str, message: impl AsRef<str>) {
    action.refuse(code, format!("{name}: {}", message.as_ref()));
}

/// The page's codes: 400 for malformed input, 403 for a blocked or wrong sender, 404 for
/// something unknown, else 409.
pub(super) fn code_for(name: &str) -> ErrorCode {
    match name {
        "empty" | "too_long" | "over_cap" | "filtered" => ErrorCode::BadRequest,
        n if n.starts_with("bad_") => ErrorCode::BadRequest,
        "blocked" | "forbidden" => ErrorCode::Forbidden,
        n if n.starts_with("unknown_") => ErrorCode::NotFound,
        _ => ErrorCode::Conflict,
    }
}

fn no(action: Incoming, name: &str, message: impl AsRef<str>) {
    refuse(action, code_for(name), name, message);
}

impl Stage {
    pub(super) fn edits_open(&self) -> bool {
        matches!(self.phase, Phase::Opening | Phase::Heat | Phase::Window)
    }

    pub(super) fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        self.now_ms = ctx.clock_ms();
        let kind = action.kind().to_string();
        match (action.actor.clone(), kind.as_str()) {
            (Actor::Seat(id), "post_prompt") => self.post_prompt(ctx, &id, action),
            (Actor::Organizer, "post_prompt") => {
                let id = action.action["seat_id"].as_str().unwrap_or("").to_string();
                self.post_prompt(ctx, &id, action);
            }
            (Actor::Spectator(id), "overwrite_line") => self.overwrite_line(ctx, &id, action),
            (Actor::Spectator(id), "pick") => self.pick(ctx, &id, action),
            (Actor::Organizer, "blank_line") => self.blank_line(ctx, action),
            (Actor::Organizer, "block_spectator") => self.block_spectator(ctx, action),
            (Actor::Organizer, "void_heat") => self.void_heat_action(ctx, action),
            (Actor::Organizer, "end_window") => self.end_window(ctx, action),
            (Actor::Organizer, "disqualify") => self.disqualify(ctx, action),
            (Actor::Organizer, "ruling") => self.ruling(ctx, action),
            (_, "post_prompt") => no(
                action,
                "forbidden",
                "Only a seat or the organizer posts a prompt",
            ),
            (_, "overwrite_line" | "pick") => no(
                action,
                "forbidden",
                "Only spectators overwrite lines and pick",
            ),
            (
                _,
                "blank_line" | "block_spectator" | "void_heat" | "end_window" | "disqualify"
                | "ruling",
            ) => no(action, "forbidden", "Only the organizer does that"),
            (_, other) => {
                let other = other.to_string();
                no(
                    action,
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

    /// Mints a spectator's starting chips the first time the stage sees them.
    pub(super) fn fund(&mut self, ctx: &mut StageCtx, spectator: &str) {
        let Some(c) = self.crowd.as_mut() else {
            return;
        };
        if let Some(amount) = c.fund(spectator) {
            let (balance, pool, pot) = self.crowd_numbers(spectator);
            ctx.record(
                "fp.crowd",
                json!({"op": "mint", "spectator_id": spectator, "amount": amount,
                       "balance_after": balance, "pool_after": pool, "pot_after": pot}),
                Visibility::Public,
            );
        }
    }

    fn post_prompt(&mut self, ctx: &mut StageCtx, seat_id: &str, action: Incoming) {
        let Some(seat) = self.seat_index(seat_id) else {
            return no(
                action,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        if self.phase != Phase::Window {
            return no(action, "closed", "Prompts change only in a rewrite window");
        }
        if self.seats[seat].kind == SeatKind::Crowd {
            return no(action, "crowd_seat", "The crowd seat's prompt is its lines");
        }
        if !self.seats[seat].live() {
            return no(action, "seat_out", "That seat is out");
        }
        if self.seats[seat].posts_window >= POSTS_PER_WINDOW {
            return no(
                action,
                "too_many",
                format!("{POSTS_PER_WINDOW} posts a window is the most"),
            );
        }
        let raw = action.action["text"].as_str().unwrap_or("");
        let text = match entry::check_prompt(raw) {
            Ok(text) => text,
            Err(e @ (PromptError::Empty | PromptError::OverCap(_))) => {
                return no(action, e.name(), e.message());
            }
        };
        let by = if matches!(action.actor, Actor::Organizer) {
            "organizer"
        } else {
            "team"
        };
        match self.post_version(ctx, seat, text, Post::by(by)) {
            Ok(version) => {
                self.seats[seat].posts_window += 1;
                let v = self.seats[seat].latest();
                action.ok(
                    json!({"version": version, "bytes": v.bytes(), "digest": v.digest,
                                 "plays_from_heat": v.plays_from_heat}),
                );
            }
            Err(name) => no(action, name, "That is the prompt already posted"),
        }
    }

    fn overwrite_line(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        if self.crowd.is_none() {
            return no(action, "no_crowd_seat", "This match has no crowd seat");
        }
        if self.blocked.contains(spectator) {
            return no(action, "blocked", "The organizer blocked you");
        }
        if !self.edits_open() {
            return no(action, "closed", "Lines are closed");
        }
        self.fund(ctx, spectator);
        let line = action.action["line"].as_i64().unwrap_or(0);
        let raw = action.action["text"].as_str().unwrap_or("");
        let expect = action.action["expect_version"].as_i64().unwrap_or(-1);
        let now = self.now_ms;
        let limits = self.limits;
        let c = self.crowd.as_mut().expect("checked");
        match c.overwrite(spectator, line, raw, expect, now, &limits) {
            Ok(acc) => {
                let text = c.lines[acc.line - 1]
                    .pending
                    .as_ref()
                    .map(|p| p.text.clone())
                    .unwrap_or_default();
                let (balance, pool, pot) = self.crowd_numbers(spectator);
                ctx.record(
                    "fp.crowd",
                    json!({"op": "overwrite", "spectator_id": spectator, "amount": acc.fee,
                           "line": acc.line, "balance_after": balance, "pool_after": pool,
                           "pot_after": pot}),
                    Visibility::Public,
                );
                ctx.record(
                    "fp.crowd_line",
                    json!({"line": acc.line, "version": acc.version, "op": "pending",
                           "text": text, "spectator_id": spectator}),
                    Visibility::Admin,
                );
                let name = self.spectator_name(ctx, spectator);
                ctx.doc().event(
                    DocEventDraft::new(
                        "line_overwritten",
                        format!("Line {} overwritten by {name} for {}.", acc.line, acc.fee),
                    )
                    .data(
                        json!({"line": acc.line, "version": acc.version, "by": spectator,
                                 "fee": acc.fee}),
                    ),
                );
                self.last_line = Some(json!({"line": acc.line, "version": acc.version,
                                             "by": spectator, "at_ms": now, "live": false,
                                             "fee": acc.fee}));
                action.ok(
                    json!({"line": acc.line, "version": acc.version, "fee": acc.fee,
                                 "balance": acc.balance, "live_at_ms": acc.live_at_ms,
                                 "next_fee": acc.next_fee}),
                );
                // A hold of zero is live at once.
                self.promote_lines(ctx);
            }
            Err(e) => {
                let name = e.name();
                let mut message = e.message();
                match e {
                    LineError::Stale(v) => message = format!("{message} (version {v})"),
                    LineError::Pending(ms) | LineError::Cooldown(ms) => {
                        message = format!("{message} (retry_in_ms {ms})");
                    }
                    _ => {}
                }
                no(action, name, message);
            }
        }
    }

    fn pick(&mut self, ctx: &mut StageCtx, spectator: &str, action: Incoming) {
        if self.blocked.contains(spectator) {
            return no(action, "blocked", "The organizer blocked you");
        }
        if self.crowd.is_none() {
            return no(action, "picks_closed", "This match has no crowd chips");
        }
        let open = self.picks_open
            && match self.phase {
                Phase::Opening => self.picks_heat == 1,
                Phase::Window => self.picks_heat == self.window + 1,
                Phase::Heat => {
                    self.picks_heat == self.heat_no
                        && self.heat.as_ref().is_some_and(|r| r.picks_open)
                }
                Phase::Over => false,
            };
        if !open {
            return no(action, "picks_closed", "Picks for this heat are closed");
        }
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return no(
                action,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        if !self.seats[seat].live() {
            return no(action, "seat_out", "That seat is out");
        }
        let stake = match action.action["stake"].as_i64() {
            Some(s) if s >= 1 => s,
            _ => {
                return no(
                    action,
                    "bad_stake",
                    "A stake is a whole number of chips, 1 or more",
                );
            }
        };
        self.fund(ctx, spectator);
        let heat = self.picks_heat;
        let c = self.crowd.as_mut().expect("checked");
        match c.pick(spectator, heat, &seat_id, stake) {
            Ok(pick_id) => {
                let (balance, pool, pot) = self.crowd_numbers(spectator);
                ctx.record(
                    "fp.crowd",
                    json!({"op": "pick", "spectator_id": spectator, "amount": stake,
                           "seat_id": seat_id, "heat": heat, "balance_after": balance,
                           "pool_after": pool, "pot_after": pot}),
                    Visibility::Public,
                );
                let at = self.now_ms;
                ctx.doc().append("pool", json!([at, heat, pool]));
                action.ok(
                    json!({"pick_id": pick_id, "heat": heat, "balance": balance, "pool": pool}),
                );
            }
            Err(balance) => no(
                action,
                "insufficient",
                format!("the stake is {stake} and you hold {balance}"),
            ),
        }
    }

    fn blank_line(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let number = action.action["line"].as_i64().unwrap_or(0);
        if !(1..=crowd::LINES as i64).contains(&number) || self.crowd.is_none() {
            return no(
                action,
                "bad_line",
                format!("lines are numbered 1 to {}", crowd::LINES),
            );
        }
        let reason = clean(action.action["reason"].as_str().unwrap_or(""), 200);
        let line = number as usize - 1;
        let now = self.now_ms;
        let c = self.crowd.as_mut().expect("checked");
        let live_before = !c.lines[line].text.is_empty();
        let Some(gone) = c.blank(line, now) else {
            return no(action, "no_text", "That line is empty");
        };
        let version = c.lines[line].version;
        self.after_blank(ctx, number as usize, version, gone.clone(), live_before);
        self.after_blanks(ctx, live_before, &gone);
        ctx.record(
            "fp.moderation",
            json!({"op": "blank", "line": number, "spectator_id": null, "reason": reason}),
            Visibility::Public,
        );
        action.ok(json!({"line": number, "version": version}));
    }

    /// A line is gone: its texts are taken back from the replay, and so is every say that
    /// quoted it.
    fn after_blank(
        &mut self,
        ctx: &mut StageCtx,
        number: usize,
        version: u32,
        gone: Vec<String>,
        live_changed: bool,
    ) {
        for text in &gone {
            ctx.redact(text);
        }
        ctx.record(
            "fp.crowd_line",
            json!({"line": number, "version": version, "op": "blanked", "text": null,
                   "spectator_id": null, "live_cleared": live_changed}),
            Visibility::Admin,
        );
        ctx.doc().event(
            DocEventDraft::new("line_blanked", "A crowd line was removed by the organizer.")
                .data(json!({"line": number, "version": version})),
        );
        if let Some(last) = &self.last_line
            && last["line"] == json!(number)
        {
            self.last_line = None;
        }
        // Says already shown that quote the line leave the replay, and the one on screen goes.
        let quoted: Vec<String> = self
            .said
            .iter()
            .filter(|said| quotes_any(said, &gone))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for said in &quoted {
            ctx.redact(said);
        }
        for seat in &mut self.seats {
            if seat
                .say
                .as_ref()
                .is_some_and(|(_, text, _)| quotes_any(text, &gone))
            {
                seat.say = None;
            }
        }
        self.blanked_text.extend(gone.iter().cloned());
    }

    /// After every line of one moderation action is blanked: one new crowd version when live
    /// text changed (two lines struck at once make one version, recorded after both frames),
    /// then every copy of the crowd's text loses the lines.
    fn after_blanks(&mut self, ctx: &mut StageCtx, live_changed: bool, gone: &[String]) {
        if live_changed {
            self.crowd_version_changed(ctx);
        }
        self.strip_blanked_copies(ctx, gone);
    }

    /// Every other seat playing the crowd's text (the Copycat, or a team that copied it) loses
    /// the blanked line from the next turn: a new version without it, recorded before it plays.
    fn strip_blanked_copies(&mut self, ctx: &mut StageCtx, gone: &[String]) {
        let plays_from = if self.phase == Phase::Heat {
            self.heat_no
        } else {
            self.next_heat()
        };
        for seat in 0..self.seats.len() {
            if Some(seat) == self.crowd_seat || !self.seats[seat].live() {
                continue;
            }
            let latest = self.seats[seat].latest();
            let lines: Vec<&str> = latest.text.split('\n').collect();
            if !lines.iter().any(|line| gone.iter().any(|g| g == line)) {
                continue;
            }
            let text = lines
                .into_iter()
                .filter(|line| !gone.iter().any(|g| g == line))
                .collect::<Vec<_>>()
                .join("\n");
            let copied_from = latest
                .copied_from
                .clone()
                .or_else(|| self.crowd_seat.map(|c| self.seats[c].id.clone()));
            let post = Post {
                copied_from,
                plays_from: Some(plays_from),
                note: Some("A crowd line the organizer removed is taken out.".into()),
                ..Post::by("organizer")
            };
            let _ = self.post_version(ctx, seat, text, post);
        }
    }

    fn block_spectator(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let id = action.action["spectator_id"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let known = ctx.spectators().iter().any(|s| s.id == id)
            || self
                .crowd
                .as_ref()
                .is_some_and(|c| c.fans.contains_key(&id));
        if id.is_empty() || !known {
            return no(
                action,
                "unknown_spectator",
                format!("There is no spectator {id:?}"),
            );
        }
        let reason = clean(action.action["reason"].as_str().unwrap_or(""), 200);
        self.blocked.insert(id.clone());
        let mut blanked = Vec::new();
        let now = self.now_ms;
        if let Some(c) = self.crowd.as_mut() {
            let fan = c.fans.entry(id.clone()).or_default();
            if !fan.blocked {
                fan.blocked = true;
                c.blocked += 1;
            }
            for line in 0..crowd::LINES {
                let live_before = !c.lines[line].text.is_empty()
                    && c.lines[line].author.as_deref() == Some(id.as_str());
                if let Some(gone) = c.strike(line, &id, now) {
                    blanked.push((line + 1, c.lines[line].version, gone, live_before));
                }
            }
        }
        let lines: Vec<usize> = blanked.iter().map(|b| b.0).collect();
        let any_live = blanked.iter().any(|b| b.3);
        let all_gone: Vec<String> = blanked.iter().flat_map(|b| b.2.clone()).collect();
        for (number, version, gone, live) in blanked {
            self.after_blank(ctx, number, version, gone, live);
        }
        self.after_blanks(ctx, any_live, &all_gone);
        ctx.record(
            "fp.moderation",
            json!({"op": "block", "line": null, "spectator_id": id, "reason": reason}),
            Visibility::Public,
        );
        let name = self.spectator_name(ctx, &id);
        ctx.doc().event(
            DocEventDraft::new("spectator_blocked", format!("{name} is blocked."))
                .data(json!({"spectator_id": id, "lines": lines})),
        );
        action.ok(json!({"spectator_id": id, "lines_blanked": lines.len()}));
    }

    fn void_heat_action(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let reason = clean(
            action.action["reason"]
                .as_str()
                .unwrap_or("the organizer's decision"),
            200,
        );
        let Some(run) = self.heat.as_mut().filter(|_| self.phase == Phase::Heat) else {
            return no(action, "phase", "Only a heat that is trading can be voided");
        };
        if run.voided_once || run.void_requested.is_some() {
            return no(action, "void_limit", "A heat is voided at most once");
        }
        run.void_requested = Some(reason);
        let (h, tries) = (run.n, run.tries);
        let _ = ctx;
        action.ok(json!({"heat": h, "try": tries + 1, "restart_at_ms": self.now_ms + RESTART_MS}));
    }

    fn end_window(&mut self, ctx: &mut StageCtx, action: Incoming) {
        if self.phase != Phase::Window || self.window_end_requested {
            return no(action, "phase", "Only an open window can be ended");
        }
        self.window_end_requested = true;
        let text = "The organizer closes the window early.".to_string();
        ctx.doc()
            .event(DocEventDraft::new("ruling", text.clone()).data(json!({"text": text})));
        action.ok(json!({"heat_starts_at_ms": self.now_ms}));
    }

    fn disqualify(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let seat_id = action.action["seat_id"].as_str().unwrap_or("").to_string();
        let Some(seat) = self.seat_index(&seat_id) else {
            return no(
                action,
                "unknown_seat",
                format!("There is no seat {seat_id:?}"),
            );
        };
        if !self.seats[seat].live() {
            return no(action, "seat_out", "That seat is already out");
        }
        let reason = clean(
            action.action["reason"]
                .as_str()
                .unwrap_or("the organizer's decision"),
            200,
        );
        self.seats[seat].out = Some(reason.clone());
        if let Some(call) = self.seats[seat].rewrite.take() {
            drop(call);
        }
        // Its copies close now and score what they hold.
        let copies: Vec<usize> = self
            .heat
            .as_ref()
            .map(|r| {
                r.copies
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.seat == seat && !c.closed)
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default();
        for c in copies {
            self.close_copy(c);
        }
        if let Some(c) = self.crowd.as_mut() {
            let refunds = c.refund(|p| p.seat_id == seat_id);
            for (spectator, stake, heat, sid) in refunds {
                let (balance, pool, pot) = self.crowd_numbers(&spectator);
                ctx.record(
                    "fp.crowd",
                    json!({"op": "refund", "spectator_id": spectator, "amount": stake,
                           "heat": heat, "seat_id": sid, "balance_after": balance,
                           "pool_after": pool, "pot_after": pot}),
                    Visibility::Public,
                );
            }
        }
        let name = self.seats[seat].name.clone();
        let text = format!("{name} is disqualified ({reason}).");
        ctx.doc().event(
            DocEventDraft::new("eliminated", text)
                .seat(&seat_id)
                .data(json!({"seat_id": seat_id, "reason": reason})),
        );
        self.refresh(ctx);
        action.ok(json!({"seat_id": seat_id}));
    }

    fn ruling(&mut self, ctx: &mut StageCtx, action: Incoming) {
        let text = clean(action.action["text"].as_str().unwrap_or(""), 500);
        if text.is_empty() {
            return no(action, "bad_text", "A ruling needs text");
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
}
