//! The live document (section 7): `public`, each seat's and spectator's `mine`, and `admin`.
//! Nothing hidden is in `public`, a seat's or a spectator's part before `over`.

use botshot_exchange::Side;
use botshot_kit::StageCtx;
use serde_json::{Value, json};

use super::market::UNITS;
use super::service::round2;
use super::stage::{Phase, Stage, Status, Upload, credits};

/// Uploads the public document lists, newest first.
const RECENT_UPLOADS: usize = 30;

impl Stage {
    fn stage_ends_at(&self) -> Option<u64> {
        let r = &self.rules;
        Some(match self.phase {
            Phase::Over => return None,
            Phase::Service => self.phase_ends? + r.over_ms,
            Phase::Buzzer => self.phase_ends? + r.service_steps * r.step_ms + r.over_ms,
            Phase::Training | Phase::Reveal => {
                r.tasting_at(self.tastings) + r.lock_ms + r.service_steps * r.step_ms + r.over_ms
            }
        })
    }

    fn clock_json(&self) -> Value {
        let now = self.now_ms;
        let label = match self.phase {
            Phase::Reveal => "The reveal".to_string(),
            Phase::Training => format!("Training · tasting {}/{}", self.opened, self.tastings),
            Phase::Buzzer => "The buzzer".to_string(),
            Phase::Service => format!("Service · step {}/{}", self.step, self.rules.service_steps),
            Phase::Over => "Over".to_string(),
        };
        let ends = match self.phase {
            Phase::Reveal => Some(self.rules.reveal_ms),
            _ => self.phase_ends,
        };
        json!({
            "phase": self.phase.as_str(), "label": label,
            "ends_in_ms": ends.map(|end| end.saturating_sub(now)),
            "stage_ends_in_ms": self.stage_ends_at().map(|end| end.saturating_sub(now)),
        })
    }

    fn upload_json(&self, u: &Upload) -> Value {
        json!({
            "upload_id": u.id, "seat_id": self.seats[u.seat].id, "at_ms": u.at_ms,
            "bytes": u.size(), "digest": u.digest, "by": u.by.as_str(), "in_pit": u.in_pit,
            "status": u.status.as_str(), "code": u.code(), "shape": u.shape(), "val": u.val(),
        })
    }

    /// Seats best first, by what the phase ranks on: val in training (no val last), profit
    /// in service; out seats last.
    pub fn board_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.seats.len()).collect();
        let training = self.phase <= Phase::Buzzer;
        order.sort_by(|&a, &b| {
            let (sa, sb) = (&self.seats[a], &self.seats[b]);
            sb.live().cmp(&sa.live()).then_with(|| {
                if training {
                    let (va, vb) = (self.current_val(a), self.current_val(b));
                    vb.is_some()
                        .cmp(&va.is_some())
                        .then(vb.unwrap_or(0.0).total_cmp(&va.unwrap_or(0.0)))
                } else {
                    self.profit(b).cmp(&self.profit(a))
                }
                .then(a.cmp(&b))
            })
        });
        if let Some(w) = self.winner {
            order.retain(|&s| s != w);
            order.insert(0, w);
        }
        order
    }

    fn status(&self, seat: usize) -> &'static str {
        let s = &self.seats[seat];
        if self.winner == Some(seat) {
            "winner"
        } else if !s.live() {
            "out"
        } else if self.phase <= Phase::Training {
            "cooking"
        } else if s.pit.is_some() {
            "pit"
        } else if s.running.is_none() {
            "dark"
        } else if self.phase == Phase::Buzzer {
            "locked"
        } else {
            "trading"
        }
    }

    fn public_json(&self) -> Value {
        let order = self.board_order();
        let rank_of = |seat: usize| order.iter().position(|&s| s == seat).unwrap_or(0) + 1;
        let training = self.phase <= Phase::Buzzer;
        let board: Vec<Value> = order
            .iter()
            .map(|&seat| {
                let s = &self.seats[seat];
                let (value, label) = if training {
                    match self.current_val(seat) {
                        Some(v) => (v, format!("{v:+.1}")),
                        None => (0.0, "—".into()),
                    }
                } else {
                    let p = credits(self.profit(seat));
                    (p, format!("{p:+.0}"))
                };
                let status = match self.status(seat) {
                    "winner" => "winner",
                    "out" => "out",
                    _ => "in",
                };
                json!({"seat_id": s.id, "rank": rank_of(seat), "value": value, "label": label,
                       "status": status, "name": s.name})
            })
            .collect();
        let seats: Vec<Value> = (0..self.seats.len())
            .map(|seat| self.seat_public(seat, rank_of(seat)))
            .collect();
        let uploads: Vec<Value> = self
            .uploads
            .iter()
            .rev()
            .take(RECENT_UPLOADS)
            .map(|u| self.upload_json(u))
            .collect();
        let market = (self.phase >= Phase::Service).then(|| {
            let touch = self.m.touch();
            let volume = self.m.ex.stats(self.m.market).map_or(0.0, |s| s.volume);
            let feeds: Vec<f64> = self.rows.last().map_or(vec![], |r| r.feeds.to_vec());
            json!({"step": self.step, "steps": self.rules.service_steps,
                   "mark": round2(self.m.mark()), "fair": round2(self.m.fair()),
                   "bid": touch.bid, "ask": touch.ask, "volume": volume, "feeds": feeds})
        });
        let (open, close) = self.rules.pit_window();
        let step_ms = self.rules.step_ms;
        let in_service = self.phase == Phase::Service;
        let pit_open = in_service && self.step + 1 >= open && self.step + 1 < close;
        let next_tasting =
            (self.phase == Phase::Training && self.opened < self.tastings).then(|| {
                self.rules
                    .tasting_at(self.opened + 1)
                    .saturating_sub(self.now_ms)
            });
        let opened = (self.phase == Phase::Over).then(|| {
            json!({
                "kinds": self.pantry.ingredient.structures.iter().map(|s| s.to_json()).collect::<Vec<_>>(),
                "twist": self.pantry.ingredient.twist.as_ref().map(|t| json!({"kind": t.kind.as_str(), "step": t.step})),
            })
        });
        json!({
            "clock": self.clock_json(),
            "board": board,
            "card": {
                "feeds": self.card["feeds"], "structures": self.card["structures"],
                "twist": self.card["twist"], "commit": self.card["commit"],
                "files": self.card["files"],
            },
            "tasting": {"k": self.opened, "of": self.tastings, "next_in_ms": next_tasting,
                        "slice_steps": self.rules.slice_steps},
            "seats": seats,
            "uploads": uploads,
            "market": market,
            "pit": {
                "open": pit_open,
                "opens_in_ms": (in_service && self.step + 1 < open).then(|| (open - self.step - 1) * step_ms),
                "closes_in_ms": pit_open.then(|| (close - self.step - 1) * step_ms),
                "tapes": self.tapes.iter().map(|(name, step)| json!({"name": name, "step": step})).collect::<Vec<_>>(),
            },
            "crowd": {"open": self.phase <= Phase::Training, "pool": self.crowd.pool(),
                      "stakes": self.crowd.stakes(), "odds": self.crowd.odds(),
                      "backers": self.crowd.backers.len()},
            "opened": opened,
        })
    }

    fn seat_public(&self, seat: usize, rank: usize) -> Value {
        let s = &self.seats[seat];
        let summary = |id: Option<u32>| {
            id.map(|id| {
                let u = self.upload(id);
                (id, u)
            })
        };
        let current = summary(s.current).map(|(id, u)| {
            json!({"upload_id": id, "bytes": u.size(), "digest": u.digest, "shape": u.shape(),
                   "val": u.val()})
        });
        let locked = summary(s.locked).map(|(id, u)| {
            json!({"upload_id": id, "digest": u.digest, "bytes": u.size(), "val": u.val()})
        });
        let running = s
            .running
            .as_ref()
            .map(|r| json!({"upload_id": r.upload, "digest": self.upload(r.upload).digest}));
        let failed = s
            .uploads
            .iter()
            .filter(|&&id| self.upload(id).status == Status::Failed)
            .count();
        let best = s
            .uploads
            .iter()
            .filter_map(|&id| self.upload(id).val())
            .max_by(f64::total_cmp);
        let account = s.account;
        json!({
            "seat_id": s.id, "name": s.name, "entry": s.summary, "note": s.note,
            "house_id": s.house.map(|h| h.id), "status": self.status(seat), "rank": rank,
            "uploads": s.uploads.len(), "failed": failed, "last_upload_ms": s.last_upload_ms,
            "best_val": best, "current": current, "locked": locked, "running": running,
            "profit": credits(self.profit(seat)), "equity": credits(self.equity(seat)),
            "position": self.m.position(account), "target": round2(s.target),
            "urgency": round2(s.urgency), "idle_paid": credits(s.idle_paid),
            "pit": s.pit.as_ref().map(|p| json!({"start_step": p.start_step, "end_step": p.end_step,
                                                 "stop_uploads": p.uploads})),
            "stops_left": self.rules.pit_stops.saturating_sub(s.stops),
            "faults": s.faults.json(),
        })
    }

    fn seat_mine(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let next = s.last_upload_ms.map_or(0, |last| {
            (last + self.rules.upload_gap_ms).saturating_sub(self.now_ms)
        });
        let uploads: Vec<Value> = s
            .uploads
            .iter()
            .map(|&id| {
                let u = self.upload(id);
                let mut row = self.upload_json(u);
                row["filename"] = json!(u.filename);
                row["detail"] = json!(u.checked.as_ref().map(|c| c.detail.clone()));
                row["slices"] = json!(u.profits.values().copied().collect::<Vec<f64>>());
                row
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
                   "status": l.status})
        });
        json!({
            "next_upload_in_ms": next,
            "uploads_left": self.rules.max_uploads.saturating_sub(s.counted),
            "uploads": uploads, "orders": orders, "last": last,
        })
    }

    fn admin_json(&self) -> Value {
        let idle = self.m.ex.cash_units(self.m.idle).unwrap_or(0);
        let fees = self.m.ex.cash_units(self.m.ex.fee_account()).unwrap_or(0);
        let crowd = self.crowd.check();
        json!({
            "ingredient": self.pantry.ingredient.to_json(),
            "twist": self.pantry.ingredient.twist.as_ref().map(|t| json!({"kind": t.kind.as_str(), "step": t.step})),
            "scorer": {"queued": 0, "busy": self.scorer.busy, "mean_ms": self.scorer.mean_ms()},
            "ledger": {
                "cash_sum": self.checks.get("cash_sum").cloned().unwrap_or(json!(0)),
                "positions_net": self.checks.get("positions_net").cloned().unwrap_or(json!(0)),
                "idle": idle as f64 / UNITS as f64, "fees": fees as f64 / UNITS as f64,
                "ok": self.ledger_ok,
            },
            "crowd_ledger": crowd,
        })
    }

    /// Writes every part of the document that changes with play. Spectators' parts change only
    /// with their own backing and the payout, so those are written by
    /// [`Stage::refresh_spectator`].
    pub(super) fn refresh(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let public = self.public_json();
        ctx.doc().set_public(public);
        for seat in 0..self.seats.len() {
            let mine = self.seat_mine(seat);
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
        let backing: Vec<Value> = self
            .crowd
            .backings
            .iter()
            .filter(|b| b.spectator == id)
            .map(|b| json!({"backing_id": b.id, "seat_id": b.seat_id, "stake": b.stake}))
            .collect();
        let mine = json!({
            "spectator_id": id, "name": name, "balance": self.crowd.balance(id),
            "won": self.crowd.won.get(id).copied().unwrap_or(0), "backing": backing,
        });
        ctx.doc().set_spectator(id, mine);
    }
}
