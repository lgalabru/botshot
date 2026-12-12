//! The live document: `public`, each seat's and spectator's `mine`, and `admin` (the design
//! page's `SqPublic`, `SqSeatMine`, `SqSpectatorMine` and `SqAdmin`).

use botshot_exchange::Side;
use botshot_kit::StageCtx;
use serde_json::{Map, Value, json};

use super::market::UNITS;
use super::stage::{Phase, Stage, credits, round2};
use super::{RINGS, cap};

/// The first hex digits of a digest that the board shows.
const SHORT_DIGEST: usize = 12;

impl Stage {
    /// When the stage should end on the show clock, if every ring runs its full length.
    fn stage_ends_at(&self) -> Option<u64> {
        let r = &self.rules;
        let ring = r.steps_per_ring * r.step_ms;
        let round = r.swap_ms + ring + r.cut_ms;
        let ends = self.phase_ends?;
        let left = |done: usize| (RINGS - done.min(RINGS)) as u64;
        Some(match self.phase {
            Phase::Warmup => ends + ring + r.cut_ms + (RINGS as u64 - 1) * round,
            Phase::Ring => ends + r.cut_ms + left(self.ring) * round,
            Phase::Cut => ends + left(self.ring) * round,
            Phase::Swap => ends + ring + r.cut_ms + left(self.ring + 1) * round,
            Phase::Over => return None,
        })
    }

    fn clock_json(&self) -> Value {
        let now = self.now_ms;
        let label = match self.phase {
            Phase::Warmup => "Warm-up".to_string(),
            Phase::Ring => format!(
                "Ring {} · step {}/{}",
                self.ring, self.step, self.rules.steps_per_ring
            ),
            Phase::Cut => format!("Ring {} · the cut", self.ring),
            Phase::Swap => format!("Swap to ring {}", self.ring + 1),
            Phase::Over => "Over".to_string(),
        };
        json!({
            "phase": self.phase.as_str(), "label": label,
            "ends_in_ms": self.phase_ends.map(|end| end.saturating_sub(now)),
            "stage_ends_in_ms": self.stage_ends_at().map(|end| end.saturating_sub(now)),
        })
    }

    fn edge(&self, seat: usize) -> f64 {
        let h = &self.seats[seat].history;
        match (h.front(), h.back()) {
            (Some(first), Some(last)) => credits(last.1 - first.1),
            _ => 0.0,
        }
    }

    fn delta(&self, seat: usize) -> Option<f64> {
        let h = &self.seats[seat].history;
        if !self.seats[seat].live() || h.len() < 2 {
            return None;
        }
        Some(credits(h.back()?.0 - h.front()?.0))
    }

    fn public_json(&self) -> Value {
        let worst = self.worst_first();
        // Zones and the line belong to a running ring; between rings nobody is in danger.
        let running = self.phase == Phase::Ring;
        let k = if running { self.k_now() } else { 0 };
        let line = if running { self.line_now() } else { None };
        let (cut_count, cut_survivors) = self.cut_shown();
        // During the cut the line shown is the one the cut was made at.
        let cut_line = match (&self.phase, &self.last_cut) {
            (Phase::Cut, Some(cut)) if cut["ring"] == json!(self.ring) => cut["line"].clone(),
            _ => json!(line.map(credits)),
        };
        let ranking = self.ranking();
        let rank_of = |seat: usize| ranking.iter().position(|&s| s == seat).unwrap_or(0) + 1;
        let board: Vec<Value> = ranking
            .iter()
            .map(|&seat| {
                let s = &self.seats[seat];
                let status = if self.winner == Some(seat) {
                    "winner"
                } else if s.live() {
                    "in"
                } else {
                    "out"
                };
                let mut row = json!({
                    "seat_id": s.id, "rank": rank_of(seat), "value": credits(self.score(seat)),
                    "label": s.name, "status": status,
                });
                if let Some(delta) = self.delta(seat) {
                    row["delta"] = json!(delta);
                }
                row
            })
            .collect();
        let seats: Vec<Value> = (0..self.seats.len())
            .map(|seat| {
                let s = &self.seats[seat];
                let account = s.account;
                let (_, _, ring_score) = self.ring_score_now(seat);
                let dark = s.live() && s.running.is_none();
                json!({
                    "seat_id": s.id, "name": s.name, "entry": s.summary,
                    "zone": self.zone(seat, &worst, k, line).as_str(), "rank": rank_of(seat),
                    "rung": s.running.map_or(0, |slot| slot + 1), "rung_bytes": s.running_bytes(),
                    "digest": s.running_digest().chars().take(SHORT_DIGEST).collect::<String>(),
                    "dropped": s.dropped.as_ref().map(|d| json!({"at_ms": d.at_ms, "by": d.by.as_str()})),
                    "mult": if s.ed.is_some() { self.rules.mult() } else { 1.0 },
                    "score": credits(self.score(seat)), "ring_score": credits(ring_score),
                    "margin": if s.live() { line.map(|l| credits(self.score(seat) - l)) } else { None },
                    "equity": credits(self.equity(seat)),
                    "position": self.m.position(account),
                    "target": round2(s.target), "urgency": round2(s.urgency),
                    "edge_60": self.edge(seat), "faults": s.faults_total.json(), "dark": dark,
                    "cut_ring": s.out.as_ref().map(|o| o.ring),
                })
            })
            .collect();
        let touch = self.m.touch();
        let volume = self
            .m
            .ex
            .stats(self.m.market)
            .map_or(0.0, |stats| stats.volume);
        let next_bytes = (self.ring < RINGS && self.ring > 0).then(|| cap(self.ring + 1));
        let drop_open = self.drop_open();
        let drop_closes =
            drop_open.then(|| (self.rules.drop_steps() - self.step) * self.rules.step_ms);
        let bets_open = self.bets_open() && k > 0;
        let bets_closes =
            bets_open.then(|| (self.rules.bet_steps() - self.step) * self.rules.step_ms);
        let caps: Vec<u64> = (1..=RINGS).map(cap).collect();
        json!({
            "clock": self.clock_json(),
            "board": board,
            "ring": self.ring, "rings": RINGS, "step": self.step,
            "steps_per_ring": self.rules.steps_per_ring, "caps": caps,
            "cap": {"bytes": cap(self.ring.max(1)), "next_bytes": next_bytes},
            "cut": {"count": cut_count, "survivors": cut_survivors, "line": cut_line,
                    "band": self.rules.line_band},
            "drop": {"open": drop_open, "closes_in_ms": drop_closes, "mult": self.rules.mult()},
            "market": {
                "mark": round2(self.m.mark()), "fair": round2(self.m.fair()),
                "bid": touch.bid, "ask": touch.ask, "volume": volume,
                "last_event": self.last_event,
            },
            "seats": seats,
            "tape": self.tape.iter().rev().cloned().collect::<Vec<_>>(),
            "swap": self.swap,
            "last_cut": self.last_cut,
            "crowd": {
                "ring": self.ring, "open": bets_open, "closes_in_ms": bets_closes,
                "pool": self.crowd.pool(), "carried": self.crowd.carried,
                "stakes": self.crowd.stakes(), "bettors": self.crowd.bettors.len(),
            },
        })
    }

    fn seat_json(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let ladder: Vec<Value> = (0..RINGS)
            .map(|k| {
                let file = s.rungs[k].file.as_ref();
                json!({
                    "ring": k + 1, "slot": format!("r{}", k + 1),
                    "bytes": file.map_or(0, |f| f.size()),
                    "digest": file.map_or_else(String::new, |f| f.digest.clone()),
                    "resolved": s.runs[k].map_or_else(|| "dark".to_string(), |slot| format!("r{}", slot + 1)),
                })
            })
            .collect();
        let orders: Vec<Value> = self
            .m
            .ex
            .orders(s.account)
            .iter()
            .map(|o| {
                json!({"id": o.id.0, "side": if o.side == Side::Buy { "buy" } else { "sell" },
                       "price": o.price, "size": o.size})
            })
            .collect();
        let last = s.last.as_ref().map(|l| {
            json!({"observation": l.observation.to_vec(), "action": [l.action.0, l.action.1],
                   "status": l.status, "micros": l.micros})
        });
        json!({
            "ladder": ladder,
            "auto_drop": {"rule": s.auto.rule.as_str(), "margin": s.auto.margin, "after": s.auto.after},
            "orders": orders,
            "last": last,
        })
    }

    fn admin_json(&self) -> Value {
        let now = self.m.step_count();
        let schedule: Vec<Value> = self
            .m
            .episodes
            .iter()
            .filter(|e| e.step() >= now)
            .take(20)
            .map(|e| json!({"step": e.step(), "kind": e.kind(), "detail": e.to_json()}))
            .collect();
        let idle = self.m.ex.cash_units(self.m.idle).unwrap_or(0);
        let fees = self.m.ex.cash_units(self.m.ex.fee_account()).unwrap_or(0);
        let mut timing = Map::new();
        for s in &self.seats {
            let (calls, max, total) = s.timing;
            timing.insert(
                s.id.clone(),
                json!({"calls": calls, "max_micros": max,
                       "mean_micros": total.checked_div(calls).unwrap_or(0)}),
            );
        }
        let crowd = self.crowd.check();
        json!({
            "schedule": schedule,
            "ledger": {
                "cash_sum": self.checks.get("cash_sum").cloned().unwrap_or(json!(0)),
                "positions_net": self.checks.get("positions_net").cloned().unwrap_or(json!(0)),
                "idle": idle as f64 / UNITS as f64, "fees": fees as f64 / UNITS as f64,
                "ok": self.ledger_ok,
            },
            "crowd_ledger": crowd,
            "timing": timing,
        })
    }

    /// Writes every part of the document that changes with play. Spectators' parts change only
    /// with their own bets and payouts, so those are written by [`Stage::refresh_spectator`].
    pub(super) fn refresh(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        for trade in std::mem::take(&mut self.fresh_trades) {
            ctx.doc().append("trades", trade);
        }
        let public = self.public_json();
        ctx.doc().set_public(public);
        for seat in 0..self.seats.len() {
            let mine = self.seat_json(seat);
            let id = self.seats[seat].id.clone();
            ctx.doc().set_seat(&id, mine);
        }
        let admin = self.admin_json();
        ctx.doc().set_admin(admin);
    }

    pub(super) fn refresh_spectator(&mut self, ctx: &mut StageCtx, id: &str, name: &str) {
        let name = if name.is_empty() {
            ctx.spectators()
                .into_iter()
                .find(|s| s.id == id)
                .map_or_else(|| id.to_string(), |s| s.name)
        } else {
            name.to_string()
        };
        let bets: Vec<Value> = self
            .crowd
            .bets
            .iter()
            .filter(|bet| bet.spectator == id)
            .map(|bet| {
                json!({"bet_id": bet.id, "ring": bet.ring, "seat_id": bet.seat_id, "stake": bet.stake})
            })
            .collect();
        let mine = json!({
            "spectator_id": id, "name": name, "balance": self.crowd.balance(id),
            "won": self.crowd.won.get(id).copied().unwrap_or(0), "bets": bets,
        });
        ctx.doc().set_spectator(id, mine);
    }
}
