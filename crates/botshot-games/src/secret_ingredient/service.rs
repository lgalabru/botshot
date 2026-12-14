//! Service (section 2): the step in the page's order, the pit stop, the fills and the ledgers,
//! and the end of the stage.

use std::sync::Arc;
use std::time::Instant;

use botshot_exchange::{AccountId, Side, Trade};
use botshot_kit::{DocEventDraft, PolicyError, Release, StageCtx, StageEnd, Visibility};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::data::digest;
use super::house;
use super::market::{Account, UNITS, WARMUP_STEPS, observe, to_csv};
use super::scorer::Cooked;
use super::stage::{
    By, Faults, LastCall, Pit, PitDone, Running, Stage, Status, credits, series, signed_credits,
};

/// Steps between two `si.fills` frames, and two `si.checks` frames.
const FRAME_EVERY: u64 = 100;
/// Steps between two points of the `profit` series.
const PROFIT_EVERY: u64 = 10;
/// The sous-chef stops when its profit falls this many credits over a tenth of service.
const SOUS_CHEF_FALL: i128 = 150;

impl Stage {
    /// Whether the seat's model is being called this step: live, not dark, not in a stop.
    pub fn trading(&self, seat: usize, step: u64) -> bool {
        let s = &self.seats[seat];
        s.live() && s.running.is_some() && !s.in_pit(step)
    }

    /// One step of service, in the page's order.
    pub(super) fn service_step(&mut self, ctx: &mut StageCtx, step: u64) {
        self.now_ms = ctx.clock_ms();
        self.step = step;
        // With `house_sync`, every check out is applied before the step, whenever it finished.
        self.sync(ctx);
        // (1) Pit stops due.
        for seat in 0..self.seats.len() {
            self.pit_due(ctx, seat, step);
        }
        // (2) Each trading seat's model, on the tape up to the last step.
        let steps = self.rules.service_steps;
        let time_left = (steps - (step - 1)) as f64 / steps as f64;
        for seat in 0..self.seats.len() {
            if self.trading(seat, step) {
                self.call(ctx, seat, time_left);
            }
        }
        // (3) Working orders and flattens, in an order that rotates by one a step.
        let n = self.seats.len();
        for i in 0..n {
            let seat = (i + self.rotate) % n.max(1);
            let account = self.seats[seat].account;
            if self.trading(seat, step) {
                let (target, urgency) = (self.seats[seat].target, self.seats[seat].urgency);
                let mut working = self.seats[seat].working.take();
                self.m.work(
                    account,
                    &mut working,
                    target,
                    urgency,
                    self.rules.max_position,
                );
                self.seats[seat].working = working;
            } else if self.seats[seat].in_pit(step) || !self.seats[seat].live() {
                self.seats[seat].working = None;
                if let Some(report) = self.m.flatten(account) {
                    self.flatten_orders.insert(report.order_id.0);
                } else if let Some(pit) = self.seats[seat].pit.as_mut()
                    && pit.flat_step.is_none()
                    && step >= pit.start_step
                {
                    pit.flat_step = Some(step);
                }
            }
        }
        self.rotate = (self.rotate + 1) % n.max(1);
        // (4) The exchange, along the committed path.
        let tick = self.pantry.path[(WARMUP_STEPS + step - 1) as usize];
        self.m.step(&tick);
        self.rows.push(self.m.row(0, (WARMUP_STEPS + step) as u32));
        self.read_fills();
        // (5) The idle fee, dark seats and stops included.
        let fee = self.rules.idle_units();
        let flat_below = self.rules.flat_below();
        for seat in 0..n {
            if !self.seats[seat].live() {
                continue;
            }
            let account = self.seats[seat].account;
            if (self.m.position(account).abs() as f64) < flat_below {
                self.m.charge_idle(account, fee);
                self.seats[seat].idle_paid += fee;
            }
        }
        // (6) Equity, the board, the series and the document.
        for seat in 0..n {
            let profit = self.profit(seat);
            self.seats[seat].profits.push(profit);
        }
        self.check_ledgers(ctx, step);
        series(
            ctx,
            "mark",
            json!([round2(self.m.mark()), round2(self.m.fair())]),
        );
        if step.is_multiple_of(PROFIT_EVERY) || step == steps {
            let profits: Vec<Value> = (0..n).map(|s| json!(credits(self.profit(s)))).collect();
            series(ctx, "profit", Value::Array(profits));
        }
        if step.is_multiple_of(FRAME_EVERY) || step == steps {
            self.fills_frame(ctx, step);
        }
        self.sous_chef(ctx, step);
        self.refresh(ctx);
        ctx.publish();
    }

    fn call(&mut self, ctx: &mut StageCtx, seat: usize, time_left: f64) {
        let account = self.seats[seat].account;
        let view = Account {
            time_left,
            position: self.m.position(account) as f64 / self.rules.max_position as f64,
            equity: self.equity(seat) as f64 / (self.rules.start_equity as f64 * UNITS as f64),
        };
        let observation = observe(&self.rows, self.rows.len() - 1, view);
        let step = self.step;
        let s = &mut self.seats[seat];
        let Some(running) = s.running.as_mut() else {
            return;
        };
        let started = Instant::now();
        let result = running.policy.call(&observation);
        let took = started.elapsed().as_micros() as u64;
        if took > s.slowest_call_us {
            s.slowest_call_us = took;
            s.slowest_call_step = step;
        }
        let error = match result {
            Ok(action) if action.len() == 2 && action.iter().all(|v| v.is_finite()) => {
                for v in &action {
                    running.hasher.update(v.to_le_bytes());
                }
                running.ok += 1;
                s.target = f64::from(action[0]).clamp(-1.0, 1.0);
                s.urgency = f64::from(action[1]).clamp(0.0, 1.0);
                None
            }
            Ok(action) => Some(PolicyError::Invalid(format!(
                "{} numbers came back",
                action.len()
            ))),
            Err(error) => Some(error),
        };
        let status = match &error {
            None => "ok",
            Some(e) => {
                running.faults.add(e);
                s.faults.add(e);
                e.status()
            }
        };
        s.last = Some(LastCall {
            observation,
            action: (s.target, s.urgency),
            status,
        });
        // The first fault of a model is announced; the rest are counted.
        if let Some(error) = error {
            let r = s.running.as_ref().map_or(Faults::default(), |r| r.faults);
            if r.late + r.invalid + r.failed == 1 {
                let upload = s.running.as_ref().map_or(0, |r| r.upload);
                let text = format!(
                    "{}'s model #{upload} gave no action ({}): its last one stands.",
                    s.name,
                    error.status()
                );
                let seat_id = s.id.clone();
                ctx.doc()
                    .event(
                        DocEventDraft::new("model_fault", text)
                            .seat(&seat_id)
                            .data(json!({
                                "seat_id": seat_id, "upload_id": upload, "status": error.status(),
                                "detail": error.to_string(),
                            })),
                    );
            }
        }
    }

    /// Takes the trades since the last read: the fill frame, volumes and fees.
    pub(super) fn read_fills(&mut self) {
        let trades: Vec<Trade> = self.m.ex.trades_since(self.trade_seq).to_vec();
        let fee = self.rules.taker_fee_bps as f64 / 10_000.0;
        for trade in trades {
            self.trade_seq = trade.seq;
            let taker = self.seat_of(trade.taker);
            let maker = self.seat_of(trade.maker);
            if taker.is_none() && maker.is_none() {
                continue;
            }
            let flatten = trade
                .taker_order
                .is_some_and(|id| self.flatten_orders.contains(&id.0));
            let side = if trade.taker_side == Side::Buy {
                "buy"
            } else {
                "sell"
            };
            // The service step the fill came in (0 in the warm-up), not the exchange's count.
            self.fills.push(json!([
                self.step,
                self.account_name(trade.taker),
                self.account_name(trade.maker),
                side,
                trade.price,
                trade.size,
                flatten
            ]));
            for seat in [taker, maker].into_iter().flatten() {
                self.seats[seat].volume += trade.size.round() as i64;
            }
            if let Some(seat) = taker {
                self.seats[seat].fees += trade.price * trade.size * fee;
            }
        }
    }

    fn seat_of(&self, account: AccountId) -> Option<usize> {
        self.seats.iter().position(|s| s.account == account)
    }

    pub fn account_name(&self, account: AccountId) -> String {
        if let Some(seat) = self.seat_of(account) {
            return self.seats[seat].id.clone();
        }
        if Some(account) == self.m.ex.house_account(self.m.market) {
            return "house".into();
        }
        if Some(account) == self.m.ex.noise_account(self.m.market) {
            return "noise".into();
        }
        format!("account {}", account.0)
    }

    fn fills_frame(&mut self, ctx: &mut StageCtx, step: u64) {
        let fills = std::mem::take(&mut self.fills);
        ctx.record(
            "si.fills",
            json!({"to_step": step, "fills": fills}),
            Visibility::Public,
        );
    }

    /// Conservation: exchange cash sums to zero and positions net to zero, the idle account
    /// counted; the crowd's chips balance.
    pub(super) fn check_ledgers(&mut self, ctx: &mut StageCtx, step: u64) {
        let cash = self.m.cash_sum();
        let net = self.m.positions_net();
        let crowd = self.crowd.check();
        if cash != 0 || net != 0 || crowd["ok"] != true {
            self.ledger_ok = false;
        }
        self.checks = json!({"cash_sum": cash as f64 / UNITS as f64, "positions_net": net});
        if step.is_multiple_of(FRAME_EVERY) || step == self.rules.service_steps {
            ctx.record(
                "si.checks",
                json!({"step": step, "cash_sum": cash.to_string(), "positions_net": net,
                       "crowd": crowd, "ok": self.ledger_ok}),
                Visibility::Admin,
            );
        }
    }

    // ---- The pit stop --------------------------------------------------------------------------

    /// Asks for a pit stop from `at_step` (the next step when `None`). The caller checked who.
    pub(super) fn request_pit(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        at_step: Option<u64>,
        by: By,
    ) -> Result<Value, (&'static str, String)> {
        let s = &self.seats[seat];
        if !s.live() {
            return Err(("seat_out", format!("{} is out", s.name)));
        }
        if self.phase != super::stage::Phase::Service {
            return Err(("not_service", "Pit stops are called in service".into()));
        }
        let (open, close) = self.rules.pit_window();
        let next = self.step + 1;
        if next >= close {
            return Err((
                "pit_closed",
                format!("The pit window closed at step {close}"),
            ));
        }
        // A stop booked ahead names its step; one called now must be in the window.
        if at_step.is_none() && next < open {
            return Err((
                "pit_closed",
                format!("The pit window opens at step {open}; book a stop ahead with at_step"),
            ));
        }
        if s.pit.is_some() {
            return Err(("in_pit", format!("{} is already in a pit stop", s.name)));
        }
        if s.stops >= self.rules.pit_stops {
            return Err((
                "no_stops_left",
                format!("{} has used its {} pit stops", s.name, self.rules.pit_stops),
            ));
        }
        if s.running.is_none() {
            return Err(("dark", format!("{} has no model running", s.name)));
        }
        let start = at_step.unwrap_or(next.max(open));
        if start < next || start < open || start >= close {
            return Err((
                "bad_step",
                format!(
                    "at_step must be a step from {} to {} inside the pit window",
                    next.max(open),
                    close - 1
                ),
            ));
        }
        let end = (start + self.rules.pit_steps).min(self.rules.service_steps + 1);
        let tape_name = format!("si-tape-{}.csv", self.step);
        let tape = to_csv(&self.rows);
        let tape_digest = digest(&tape);
        let _ = ctx.publish_file(&tape_name, tape, "text/csv", Release::Now);
        self.tapes.push((tape_name.clone(), self.step));
        let profit = self.profit(seat);
        let house_due = self.seats[seat]
            .house
            .filter(|h| h.id == "sous_chef")
            .map(|_| start + self.rules.pit_steps / 2);
        if house_due.is_some() {
            // The retrain starts at once, on the tape the stop published.
            let tx = self.scorer.cooked_tx.clone();
            let rows = self.dataset.clone();
            let tape_rows = self.rows.clone();
            let width = self.seats[seat]
                .running
                .as_ref()
                .map_or(house::FORAGER_MAX_WIDTH, |r| self.upload(r.upload).width);
            let cap = self.rules.max_model_bytes;
            std::thread::spawn(move || {
                let bytes = house::stop_upload(&rows, &tape_rows, width, cap);
                let _ = tx.send(Cooked {
                    seat,
                    boundary: None,
                    bytes,
                    width,
                });
            });
        }
        let s = &mut self.seats[seat];
        s.stops += 1;
        s.pit = Some(Pit {
            by,
            called_step: self.step,
            start_step: start,
            end_step: end,
            tape: tape_name.clone(),
            tape_digest,
            uploads: Vec::new(),
            profit_at_call: profit,
            flat_step: None,
            returning: false,
            house_due,
        });
        let (name, seat_id) = (s.name.clone(), s.id.clone());
        ctx.doc().event(
            DocEventDraft::new(
                "pit_called",
                format!(
                    "{name} calls a pit stop at {}.",
                    signed_credits(credits(profit))
                ),
            )
            .seat(&seat_id)
            .data(
                json!({"seat_id": seat_id, "start_step": start, "end_step": end,
                         "tape": tape_name, "profit": credits(profit)}),
            ),
        );
        Ok(json!({"start_step": start, "end_step": end, "tape": tape_name}))
    }

    /// `pit_return`: the stop ends before the next step, once a stop upload has passed.
    pub(super) fn request_return(&mut self, seat: usize) -> Result<Value, (&'static str, String)> {
        let next = self.step + 1;
        let latest = self.passing_stop_upload(seat);
        let s = &mut self.seats[seat];
        let Some(pit) = s.pit.as_mut().filter(|p| next > p.start_step) else {
            return Err(("not_in_pit", format!("{} is not in a pit stop", s.name)));
        };
        let Some(upload) = latest else {
            return Err((
                "no_upload",
                "No upload made in this stop has passed its check yet".into(),
            ));
        };
        pit.returning = true;
        Ok(json!({"upload_id": upload, "at_step": next}))
    }

    /// The latest upload of the seat's stop that passed.
    fn passing_stop_upload(&self, seat: usize) -> Option<u32> {
        let pit = self.seats[seat].pit.as_ref()?;
        pit.uploads
            .iter()
            .rev()
            .copied()
            .find(|&id| self.upload(id).status == Status::Passed)
    }

    /// A stop's start (the working order goes; flattening is in the step), the sous-chef's
    /// stop upload, and a stop's end.
    fn pit_due(&mut self, ctx: &mut StageCtx, seat: usize, step: u64) {
        let Some(pit) = self.seats[seat].pit.clone() else {
            return;
        };
        if step == pit.start_step {
            let account = self.seats[seat].account;
            self.seats[seat].working = None;
            self.m.cancel_all(account);
        }
        if let Some(due) = pit.house_due
            && step >= due
        {
            if self.sync {
                while self.seats[seat].stop_upload.is_none() {
                    match self.scorer.cooked_rx.recv() {
                        Ok(cooked) => {
                            let s = &mut self.seats[cooked.seat];
                            match cooked.boundary {
                                None => s.stop_upload = Some((cooked.bytes, cooked.width)),
                                Some(k) => {
                                    s.cooked.insert(k, (cooked.bytes, cooked.width));
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            if let Some((bytes, width)) = self.seats[seat].stop_upload.take() {
                if let Some(p) = self.seats[seat].pit.as_mut() {
                    p.house_due = None;
                }
                let now = if self.sync {
                    self.service_ms + step * self.rules.step_ms
                } else {
                    ctx.clock_ms()
                };
                self.accept_upload(
                    ctx,
                    seat,
                    "sous_chef-stop.onnx",
                    Arc::from(bytes),
                    By::House,
                    true,
                    now,
                    width,
                );
            }
        }
        let pit = self.seats[seat].pit.clone().expect("checked above");
        if step >= pit.end_step || pit.returning {
            self.sync(ctx);
            self.end_pit(ctx, seat, step);
        }
    }

    fn end_pit(&mut self, ctx: &mut StageCtx, seat: usize, step: u64) {
        let Some(pit) = self.seats[seat].pit.take() else {
            return;
        };
        let profit = self.profit(seat);
        let mut resumed = None;
        if let Some(id) = pit
            .uploads
            .iter()
            .rev()
            .copied()
            .find(|&id| self.upload(id).status == Status::Passed)
        {
            match self.load_for_service(id) {
                Ok(policy) => resumed = Some((id, policy)),
                Err(error) => {
                    let s = &self.seats[seat];
                    let seat_id = s.id.clone();
                    let text = format!(
                        "{}'s stop upload #{id} failed to load: the locked model resumes.",
                        s.name
                    );
                    ctx.doc()
                        .event(DocEventDraft::new("model_fault", text).seat(&seat_id).data(
                            json!({
                                "seat_id": seat_id, "upload_id": id, "status": "load_failed",
                                "detail": error,
                            }),
                        ));
                }
            }
        }
        let retrained = resumed.is_some();
        if let Some((id, policy)) = resumed {
            // The stop upload takes over with zero state.
            let old = self.seats[seat].running.replace(Running {
                upload: id,
                policy,
                from_step: step,
                hasher: Sha256::new(),
                ok: 0,
                faults: Faults::default(),
            });
            if let Some(old) = old {
                let body = self.actions_body(seat, &old, step - 1);
                self.seats[seat].actions.push(body);
            }
        }
        let s = &mut self.seats[seat];
        let running = s.running.as_ref().map(|r| r.upload);
        let digest_now = running.map(|id| self.uploads[id as usize].digest.clone());
        let (name, seat_id) = (s.name.clone(), s.id.clone());
        s.pits.push(PitDone {
            start_step: pit.start_step,
            end_step: step,
            upload: retrained.then_some(running).flatten(),
            profit_start: pit.profit_at_call,
            profit_end: profit,
        });
        ctx.record(
            "si.pit",
            json!({"seat_id": seat_id, "by": pit.by.as_str(), "called_step": pit.called_step,
                   "start_step": pit.start_step, "end_step": step, "tape": pit.tape,
                   "tape_digest": pit.tape_digest, "uploads": pit.uploads,
                   "flat_step": pit.flat_step,
                   "resumed_with": running, "digest": digest_now}),
            Visibility::Public,
        );
        let text = match (retrained, running) {
            (true, Some(id)) => format!("{name} is back on #{id}."),
            (_, Some(id)) => format!("{name} is back on its locked model #{id}."),
            _ => format!("{name} is back, with no model."),
        };
        ctx.doc()
            .event(DocEventDraft::new("pit_ended", text).seat(&seat_id).data(
                json!({"seat_id": seat_id, "at_step": step, "upload_id": running,
                             "digest": digest_now, "retrained": retrained}),
            ));
    }

    /// The sous-chef's rule: in the window, with a stop left, when its profit fell
    /// [`SOUS_CHEF_FALL`] over the last tenth of service, it calls a stop for the next step.
    fn sous_chef(&mut self, ctx: &mut StageCtx, step: u64) {
        let (open, close) = self.rules.pit_window();
        if step + 1 < open || step + 1 >= close {
            return;
        }
        let back = (self.rules.service_steps / 10).max(1) as usize;
        for seat in 0..self.seats.len() {
            let s = &self.seats[seat];
            if s.house.is_none_or(|h| h.id != "sous_chef")
                || !s.live()
                || s.pit.is_some()
                || s.running.is_none()
                || s.stops >= self.rules.pit_stops
                || s.profits.len() <= back
            {
                continue;
            }
            let now = s.profits[s.profits.len() - 1];
            let then = s.profits[s.profits.len() - 1 - back];
            if then - now >= SOUS_CHEF_FALL * UNITS {
                let _ = self.request_pit(ctx, seat, None, By::House);
            }
        }
    }

    pub(super) fn actions_body(&self, seat: usize, running: &Running, to_step: u64) -> Value {
        let s = &self.seats[seat];
        json!({"seat_id": s.id, "upload_id": running.upload,
               "digest": self.upload(running.upload).digest,
               "from_step": running.from_step, "to_step": to_step,
               "calls": running.ok + running.faults.late + running.faults.invalid + running.faults.failed,
               "ok": running.ok, "faults": running.faults.json(),
               "sha256": hex(&running.hasher.clone().finalize())})
    }

    // ---- The end -------------------------------------------------------------------------------

    /// After the last step: the standings, `si.actions`, `si.result`, the crowd's payout, the
    /// opening and the result rows.
    pub(super) fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        self.now_ms = ctx.clock_ms();
        let last = self.rules.service_steps;
        // Stops still running at the end end with it.
        for seat in 0..self.seats.len() {
            if self.seats[seat].pit.is_some() {
                self.end_pit(ctx, seat, last + 1);
            }
        }
        if !self.fills.is_empty() {
            self.fills_frame(ctx, last);
        }
        let mut actions = Vec::new();
        for seat in 0..self.seats.len() {
            let mut bodies = std::mem::take(&mut self.seats[seat].actions);
            if let Some(running) = self.seats[seat].running.as_ref() {
                bodies.push(self.actions_body(seat, running, last));
            }
            actions.extend(bodies);
        }
        ctx.record("si.actions", json!({"models": actions}), Visibility::Public);
        let start = i128::from(self.rules.start_equity) * UNITS;
        let results: Vec<Value> = (0..self.seats.len())
            .map(|seat| {
                let s = &self.seats[seat];
                json!({"seat_id": s.id, "E0": start.to_string(), "E1": self.equity(seat).to_string(),
                       "profit": self.profit(seat).to_string(),
                       "fees": ((s.fees * UNITS as f64).round() as i128).to_string(),
                       "idle_paid": s.idle_paid.to_string()})
            })
            .collect();
        ctx.record("si.result", json!({"seats": results}), Visibility::Public);
        let ranking = self.ranking(ctx);
        self.winner = ranking.first().copied().filter(|&w| self.seats[w].live());
        let winner_id = self.winner.map(|w| self.seats[w].id.clone());
        let payout = self.crowd.settle(winner_id.as_deref());
        ctx.record(
            "si.crowd",
            json!({"kind": "payout", "winner": winner_id, "pool": payout.pool,
                   "paid": payout.paid, "remainder": payout.remainder,
                   "refunded": payout.refunded, "winners": payout.winners}),
            Visibility::Public,
        );
        if payout.pool > 0 {
            let paid: i64 = payout.paid.values().sum();
            let text = match self.winner {
                Some(w) if payout.winners > 0 => format!(
                    "{} paid to {} who backed {}.",
                    super::stage::thousands_int(paid),
                    payout.paid.len(),
                    self.seats[w].name
                ),
                Some(w) => format!(
                    "Nobody backed {}: {} chips go back to {} backers.",
                    self.seats[w].name,
                    super::stage::thousands_int(payout.pool),
                    payout.refunded.len()
                ),
                None => format!(
                    "Nobody is left to win: {} chips go back.",
                    super::stage::thousands_int(payout.pool)
                ),
            };
            let refunded: i64 = payout.refunded.values().sum();
            ctx.doc()
                .event(DocEventDraft::new("backing_paid", text).data(json!({
                    "pool": payout.pool, "winners": payout.paid.len(), "paid": paid,
                    "refunded": refunded,
                })));
        }
        let spectators: Vec<(String, String)> = ctx
            .spectators()
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect();
        for (id, name) in spectators {
            self.refresh_spectator(ctx, &id, &name);
        }
        self.open(ctx);
        let (text, data) = match self.winner {
            Some(w) => {
                let s = &self.seats[w];
                let bytes = s
                    .running
                    .as_ref()
                    .map_or(0, |r| self.upload(r.upload).size());
                (
                    format!(
                        "{} wins, {}, on {}.",
                        s.name,
                        signed_credits(credits(self.profit(w))),
                        super::entry::kib(bytes)
                    ),
                    json!({"winner": s.id, "profit": credits(self.profit(w)), "bytes": bytes,
                           "uploads": s.counted}),
                )
            }
            None => (
                "Nobody is left to win.".into(),
                json!({"winner": null, "profit": null, "bytes": null, "uploads": null}),
            ),
        };
        ctx.doc()
            .event(DocEventDraft::new("stage_ended", text).data(data));
        super::results::end(self, &ranking)
    }
}

pub(super) fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
