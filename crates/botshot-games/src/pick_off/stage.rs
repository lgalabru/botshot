//! One stage of Pick-Off on the show clock: loading the makers, the warm-up and trading steps,
//! actions between steps, the live document, and the end.

use std::time::Duration;

use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::{DocEventDraft, Flow, Loader, Policy, StageCtx, StageEnd, Visibility};
use serde_json::{Value, json};

use super::entry::{self, ModelFile};
use super::market::{
    Engine, LAYOUT, MakerSeed, Out, Phase, TakerKind, UNITS, count_word, credits, price,
};
use super::results;
use super::settings::Rules;

/// Steps between two points of the `scores` series, and of the `inventory` series.
const SCORES_EVERY: u64 = 10;
const INVENTORY_EVERY: u64 = 2;

/// A seat as the stage keeps it beside the engine's maker.
pub(super) struct SeatInfo {
    pub seat_id: String,
    pub name: String,
    pub entry: String,
    pub house_id: Option<&'static str>,
    pub bytes: u64,
    pub digest: String,
    /// What the qualification at stage start measured, or why the model is dark.
    pub qualification: String,
}

pub(super) struct Stage {
    pub e: Engine,
    pub seats: Vec<SeatInfo>,
    pub now_ms: u64,
    pub commitment: Commitment,
    pub opening: Opening,
    /// A tie broken by lot, as the ruling says it.
    pub tiebreak: Option<String>,
    pub ended: bool,
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let mut stage = Stage::new(ctx);
    stage.start(ctx);
    let total = stage.e.rules.total_steps();
    let step_ms = stage.e.rules.step_ms;
    for k in 1..=total {
        if stage.wait(ctx, k * step_ms) == Flow::Stop {
            return stage.cancel(ctx);
        }
        stage.e.step();
        stage.after_step(ctx);
    }
    stage.finish(ctx)
}

impl Stage {
    fn new(ctx: &mut StageCtx) -> Self {
        let rules = Rules::read(ctx.settings());
        let base = ctx.rng("pick_off").next_u64();
        let loader = ctx.loader();
        let deadline = Duration::from_millis(rules.deadline_ms);
        let mut seeds = Vec::new();
        let mut seats = Vec::new();
        for seat in ctx.seats().iter().filter(|s| !s.eliminated) {
            let Some(entry) = seat.entry.as_ref() else {
                continue;
            };
            let model = entry::resolve(entry);
            let (policy, qualification) = match &model {
                Ok(file) => load(loader.as_deref(), file, &rules, deadline),
                Err(error) => (None, error.clone()),
            };
            let file = model.as_ref().ok();
            seats.push(SeatInfo {
                seat_id: seat.id.clone(),
                name: seat.name.clone(),
                entry: entry::summary(entry),
                house_id: file.and_then(|f| f.house).map(|h| h.id),
                bytes: file.map_or(0, ModelFile::size),
                digest: file.map_or_else(String::new, |f| f.digest.clone()),
                qualification,
            });
            seeds.push(MakerSeed {
                seat_id: seat.id.clone(),
                name: seat.name.clone(),
                policy,
            });
        }
        let e = Engine::new(rules, base, seeds);
        let (commitment, opening) = Commitment::commit(
            &e.schedule.to_json(),
            ctx.rng("commit").next_u64(),
            "po.schedule",
        );
        Self {
            e,
            seats,
            now_ms: 0,
            commitment,
            opening,
            tiebreak: None,
            ended: false,
        }
    }

    fn start(&mut self, ctx: &mut StageCtx) {
        let makers: Vec<Value> = self
            .seats
            .iter()
            .zip(&self.e.makers)
            .map(|(s, m)| {
                json!({"seat_id": s.seat_id, "name": s.name, "digest": s.digest,
                       "house_id": s.house_id, "bytes": s.bytes, "layout": LAYOUT.name,
                       "dark": m.dark, "qualification": s.qualification})
            })
            .collect();
        ctx.record("po.makers", json!({"makers": makers}), Visibility::Public);
        ctx.record(
            "po.schedule_commit",
            json!({"commitment": self.commitment.digest, "label": "po.schedule"}),
            Visibility::Public,
        );
        let n = self.e.makers.len();
        let r = self.e.now_ref();
        let text = format!(
            "{} makers, one book. {} at {:.2}.",
            count_word(n),
            super::market::MARKET,
            price(r)
        );
        ctx.doc()
            .event(DocEventDraft::new("stage_started", text).data(json!({
                "seats": n, "maker_cash": self.e.rules.maker_cash, "ref": price(r),
            })));
        for (seat, maker) in self.seats.iter().zip(&self.e.makers) {
            if maker.dark {
                let text = format!(
                    "{}'s model failed to load: it quotes the default, widest and smallest.",
                    seat.name
                );
                ctx.doc().event(
                    DocEventDraft::new("model_fault", text)
                        .seat(&seat.seat_id)
                        .data(json!({"seat_id": seat.seat_id, "status": "dark",
                                     "detail": seat.qualification})),
                );
            }
        }
        self.refresh(ctx);
        ctx.publish();
    }

    /// Waits until the show clock reaches `until`, answering actions as they come.
    fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Flow {
        loop {
            self.now_ms = ctx.clock_ms();
            if self.now_ms >= until {
                return Flow::Go;
            }
            if ctx.wait_until(until) == Flow::Stop {
                return Flow::Stop;
            }
            self.now_ms = ctx.clock_ms();
            let actions = ctx.actions();
            if !actions.is_empty() {
                for action in actions {
                    self.act(ctx, action);
                }
                self.drain(ctx);
                self.refresh(ctx);
                ctx.publish();
            }
        }
    }

    /// Turns what the engine produced into record frames and document events.
    pub(super) fn drain(&mut self, ctx: &mut StageCtx) {
        for out in std::mem::take(&mut self.e.outbox) {
            match out {
                Out::Record(kind, body, visibility) => ctx.record(&kind, body, visibility),
                Out::Event(draft) => {
                    ctx.doc().event(draft);
                }
            }
        }
    }

    fn after_step(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let k = self.e.step;
        self.drain(ctx);
        let (bid, ask) = self.e.touch();
        let at = self.e.step_ms(k);
        ctx.doc().append(
            "ref",
            json!([at, price(self.e.now_ref()), bid.map(price), ask.map(price)]),
        );
        // People's orders arrive between steps: the count runs from the last point published
        // to this one, and starts again here.
        let f = std::mem::take(&mut self.e.step_flow);
        ctx.doc().append(
            "flow",
            json!([at, f.crowd.0, f.crowd.1, f.backfill.0, f.backfill.1]),
        );
        if k.is_multiple_of(SCORES_EVERY) || k == self.e.rules.total_steps() {
            let mut point = vec![json!(at)];
            point.extend((0..self.e.makers.len()).map(|i| json!(credits(self.e.score(i)))));
            ctx.doc().append("scores", Value::Array(point));
        }
        if k.is_multiple_of(INVENTORY_EVERY) {
            let mut point = vec![json!(at)];
            point.extend(
                self.e
                    .makers
                    .iter()
                    .map(|m| json!(self.e.position(m.account))),
            );
            ctx.doc().append("inventory", Value::Array(point));
        }
        if let Some(jump) = self.e.jumps_done.last().filter(|j| j.step == k) {
            let point = json!([
                jump.at_ms,
                jump.id,
                super::market::round2(jump.pct),
                jump.tipped.len()
            ]);
            ctx.doc().append("jumps", point);
        }
        self.refresh(ctx);
        ctx.publish();
    }

    /// Writes the whole live document: public, each seat's and spectator's part, admin.
    pub(super) fn refresh(&mut self, ctx: &mut StageCtx) {
        for spectator in ctx.spectators() {
            self.e
                .spectator(&spectator.id, &spectator.name, self.now_ms);
        }
        let public = self.public(ctx);
        ctx.doc().set_public(public);
        for i in 0..self.e.makers.len() {
            let mine = self.seat_mine(i);
            let id = self.e.makers[i].seat_id.clone();
            ctx.doc().set_seat(&id, mine);
        }
        let people = results::people(&self.e);
        let places: std::collections::BTreeMap<usize, usize> =
            people.iter().enumerate().map(|(n, p)| (p.0, n)).collect();
        for t in 0..self.e.takers.len() {
            if self.e.takers[t].kind == TakerKind::Spectator {
                let mine = self.spectator_mine(t, &places, people.len());
                let id = self.e.takers[t].id.clone();
                ctx.doc().set_spectator(&id, mine);
            }
        }
        let admin = self.admin();
        ctx.doc().set_admin(admin);
    }

    fn cancel(&mut self, ctx: &mut StageCtx) -> StageEnd {
        self.e.flush_rows();
        self.drain(ctx);
        ctx.record(
            "po.cancelled",
            json!({"step": self.e.step, "schedule": self.opening.value, "salt": self.opening.salt}),
            Visibility::Admin,
        );
        StageEnd::stopped()
    }

    fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        // Orders that arrived with the last step are answered by the game (`closed`), not
        // dropped.
        self.now_ms = ctx.clock_ms();
        for action in ctx.actions() {
            self.act(ctx, action);
        }
        self.ended = true;
        self.e.flush_rows();
        self.drain(ctx);
        ctx.record(
            "po.schedule_open",
            json!({"commitment": self.commitment.digest, "salt": self.opening.salt,
                   "schedule": self.opening.value,
                   "verified": self.commitment.verify(&self.opening)}),
            Visibility::Public,
        );
        let order = self.ranking(ctx);
        let r = self.e.now_ref();
        let mut accounts = Vec::new();
        for (i, m) in self.e.makers.iter().enumerate() {
            accounts.push(json!({"account": m.seat_id, "kind": "seat",
                "cash_units": self.e.ex.cash_units(m.account).unwrap_or(0).to_string(),
                "position": self.e.position(m.account),
                "profit": credits(self.e.profit(i)),
                "profit_units": self.e.profit(i).to_string()}));
        }
        for (t, taker) in self.e.takers.iter().enumerate() {
            let Some(account) = taker.account else {
                continue;
            };
            let kind = match taker.kind {
                TakerKind::Spectator => "spectator",
                TakerKind::Backfill => "backfill",
            };
            accounts.push(json!({"account": taker.id, "kind": kind,
                "cash_units": self.e.ex.cash_units(account).unwrap_or(0).to_string(),
                "position": self.e.position(account),
                "extracted": credits(self.e.extracted(t)),
                "extracted_units": self.e.extracted(t).to_string()}));
        }
        ctx.record(
            "po.final",
            json!({"ref": price(r), "ref_ticks": r, "units_per_credit": UNITS.to_string(),
                   "accounts": accounts, "zero_sum_ok": self.e.ledger.ok}),
            Visibility::Public,
        );
        let people = results::people(&self.e);
        let winner = order.first().copied();
        let people_winner = people.first().map(|p| p.1.clone());
        let text = match winner {
            Some(i) => {
                let seat = &self.seats[i];
                let size = if seat.bytes > 0 {
                    format!(" on {}", entry::kib(seat.bytes))
                } else {
                    String::new()
                };
                let crowd = people_winner
                    .as_ref()
                    .map(|name| format!(" {name} tops the crowd."))
                    .unwrap_or_default();
                format!("{} wins{size}.{crowd}", seat.name)
            }
            None => "The market closes with no maker.".into(),
        };
        let data = json!({
            "winner": winner.map(|i| self.seats[i].seat_id.clone()),
            "score": winner.map(|i| credits(self.e.score(i))),
            "people_winner": people_winner,
        });
        let mut draft = DocEventDraft::new("stage_ended", text).data(data);
        if let Some(i) = winner {
            draft = draft.seat(&self.seats[i].seat_id.clone());
        }
        ctx.doc().event(draft);
        self.refresh(ctx);
        ctx.publish();
        results::end(self, &order)
    }

    /// Seats best first, by score, then counted lots, then the smaller pick-off loss, then a
    /// draw by lot announced as a ruling; disqualified seats last.
    pub(super) fn ranking(&mut self, ctx: &mut StageCtx) -> Vec<usize> {
        let mut rng = ctx.rng("tiebreak");
        let lots: Vec<u64> = (0..self.e.makers.len()).map(|_| rng.next_u64()).collect();
        let order = results::order(&self.e, &lots);
        if self.ended && self.tiebreak.is_none() {
            for pair in order.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if results::tied(&self.e, a, b) {
                    let text = format!(
                        "Tie at the bell between {} and {}: score, counted lots and pick-off loss are equal, so a draw by lot ranks {} first.",
                        self.seats[a].name, self.seats[b].name, self.seats[a].name
                    );
                    ctx.doc().event(
                        DocEventDraft::new("ruling", text.clone()).data(json!({"text": text})),
                    );
                    self.tiebreak = Some(text);
                }
            }
        }
        order
    }

    pub(super) fn phase(&self) -> Phase {
        if self.ended {
            Phase::Over
        } else {
            self.e.phase()
        }
    }
}

/// Qualifies and loads one maker through the kit's loader. A file that does not is dark.
fn load(
    loader: Option<&dyn Loader>,
    file: &ModelFile,
    rules: &Rules,
    deadline: Duration,
) -> (Option<Box<dyn Policy>>, String) {
    let Some(loader) = loader else {
        return (None, "this server cannot run model files".into());
    };
    if file.house.is_none() && file.size() > rules.model_cap_bytes {
        return (
            None,
            format!(
                "over_cap: {} bytes; the cap is {}",
                file.size(),
                rules.model_cap_bytes
            ),
        );
    }
    let qualification = match entry::qualify(loader, &file.bytes, deadline) {
        Ok(measured) => measured,
        Err(error) => return (None, error),
    };
    match loader.load_layout(&file.bytes, &LAYOUT, deadline) {
        Ok(policy) => (Some(policy), qualification),
        Err(error) => (None, error),
    }
}
