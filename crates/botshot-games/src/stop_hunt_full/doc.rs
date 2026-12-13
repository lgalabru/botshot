//! The live document (`docs/games/stop-hunt.md`, section 7): `HuntPublic`, a seat's
//! `HuntSeatMine`, a spectator's `HuntSpectatorMine` and `HuntAdmin`.

use std::collections::BTreeMap;

use botshot_kit::StageCtx;
use serde_json::{Value, json};

use super::entry::ROLES;
use super::market::{self, UNITS, round2};
use super::stage::{MatchPlay, Phase, Stage, corner_name, credits, round3};

/// Bracket leaders the public part lists.
const LEADERS: usize = 10;

impl Stage {
    /// Writes every part of the document. The caller publishes.
    pub(super) fn refresh(&mut self, ctx: &mut StageCtx) {
        let public = self.public_json();
        ctx.doc().set_public(public);
        for seat in 0..self.seats.len() {
            let mine = self.seat_mine(seat);
            let id = self.seats[seat].id.clone();
            ctx.doc().set_seat(&id, mine);
        }
        let ids: Vec<String> = self.crowd.funded.iter().cloned().collect();
        for id in ids {
            self.refresh_spectator(ctx, &id);
        }
        let admin = self.admin_json();
        ctx.doc().set_admin(admin);
    }

    pub(super) fn refresh_spectator(&self, ctx: &mut StageCtx, spectator: &str) {
        let mine = self.spectator_mine(spectator);
        ctx.doc().set_spectator(spectator, mine);
    }

    fn clock_json(&self) -> Value {
        let now = self.now_ms;
        let r = &self.rules;
        let ends_in = self.phase_ends.map(|end| end.saturating_sub(now));
        let left = ends_in.unwrap_or(0);
        let stage_ends = match self.phase {
            Phase::Picks => Some(left + r.bout_steps() * r.step_ms + r.result_ms),
            Phase::Bout => Some(left + r.result_ms),
            Phase::Result => Some(left),
            Phase::Over => None,
        };
        let label = match self.phase {
            Phase::Picks => format!("{} · Picks", self.round_label()),
            Phase::Bout => format!(
                "{} · Step {}/{}",
                self.round_label(),
                self.step,
                r.bout_steps()
            ),
            Phase::Result => format!("{} · Result", self.round_label()),
            Phase::Over => format!("{} · Over", self.round_label()),
        };
        json!({"phase": self.phase.as_str(), "label": label, "ends_in_ms": ends_in,
               "stage_ends_in_ms": stage_ends})
    }

    /// Every seat of the bracket by rounds won; `out` once it has lost.
    fn board_json(&self) -> Vec<Value> {
        let champion = self.bracket.champion();
        let mut rows: Vec<(String, usize, &'static str)> = self
            .bracket
            .seeds
            .iter()
            .flatten()
            .map(|id| {
                let lost = self.bracket.rounds.iter().flatten().any(|slot| {
                    slot.winner.as_ref().is_some_and(|w| w != id)
                        && (slot.a.as_ref() == Some(id) || slot.b.as_ref() == Some(id))
                });
                let status = if champion.as_ref() == Some(id) {
                    "winner"
                } else if lost {
                    "out"
                } else {
                    "in"
                };
                (id.clone(), self.rounds_won(id), status)
            })
            .collect();
        rows.sort_by(|x, y| {
            (x.2 == "out")
                .cmp(&(y.2 == "out"))
                .then(y.1.cmp(&x.1))
                .then(self.bracket.seed_of(&x.0).cmp(&self.bracket.seed_of(&y.0)))
        });
        let mut out = Vec::new();
        let mut rank = 0;
        let mut last: Option<(bool, usize)> = None;
        for (i, (id, won, status)) in rows.iter().enumerate() {
            let key = (*status == "out", *won);
            if last != Some(key) {
                rank = i + 1;
                last = Some(key);
            }
            let label = match *won {
                1 => "1 round won".to_string(),
                n => format!("{n} rounds won"),
            };
            out.push(
                json!({"seat_id": id, "name": self.names.get(id), "rank": rank,
                            "value": won, "label": label, "status": status}),
            );
        }
        out
    }

    fn seat_brief(&self, seat: Option<usize>) -> Value {
        let Some(seat) = seat else {
            return Value::Null;
        };
        let s = &self.seats[seat];
        json!({"seat_id": s.id, "name": s.name, "seed": s.seed, "entry": s.summary,
               "trader_digest": s.trader.digest12(), "hunter_digest": s.hunter.digest12()})
    }

    fn market_json(&self, mt: &MatchPlay, x: usize) -> Value {
        let Some(mk) = mt.markets.get(x) else {
            return Value::Null;
        };
        let trader_seat = mt.corner(x).expect("a market's corner");
        let hunter_seat = mt.hunter_of(x).expect("a market's corner");
        let touch = mk.touch();
        let (depth_bid, depth_ask) = mk.band_depth();
        let w = &mk.rules;
        let t = &mk.trader;
        let knocked_out = mt
            .knockouts
            .iter()
            .find(|(k, _, _)| *k == x)
            .map(|(_, liq, at_ms)| {
                let mark = liq.closed.first().map_or(mk.mark(), |c| c.price);
                json!({"step": liq.step, "at_ms": at_ms, "mark": round2(mark),
                       "equity": round2(liq.equity), "maintenance": round2(liq.maintenance)})
            });
        let trader = json!({
            "seat_id": self.seats[trader_seat].id,
            "equity": credits(mk.trader_equity()), "e0": credits(t.e0),
            "position": mk.trader_position(), "start_position": t.start_position,
            "health": round3(if t.knocked_out.is_some() { 0.0 } else { mk.health() }),
            "margin_ratio": round3(mk.margin_ratio()), "stop": mk.stop().map(round2),
            "bleed_paid": credits(t.bleed_units), "target": round3(t.target),
            "urgency": round3(t.urgency), "rejects": t.rejects, "knocked_out": knocked_out,
            "faults": self.seats[trader_seat].trader.faults.json(),
        });
        let hunter = mk.hunter.as_ref().map(|h| {
            json!({
                "seat_id": self.seats[hunter_seat].id,
                "notional_used": credits(h.notional_units), "notional_cap": w.hunter_notional,
                "loss": credits(mk.hunter_loss_units(h).max(0)), "loss_cap": w.hunter_loss,
                "position": mk.position(h.account), "position_cap": w.hunter_max_position,
                "push": round3(h.push), "urgency": round3(h.urgency),
                "faults": self.seats[hunter_seat].hunter.faults.json(),
                "spent": h.spent.map(|(step, cause)| json!({"step": step, "cause": cause.as_str()})),
            })
        });
        json!({
            "mark": round2(mk.mark()), "mid": mk.mid().map(round2), "bid": touch.bid,
            "ask": touch.ask, "fair": round2(mk.fair()),
            "depth_bid": round3(depth_bid), "depth_ask": round3(depth_ask),
            "thin": market::thin_at(&self.path, self.step.max(1)) && self.phase == Phase::Bout,
            "trader": trader, "hunter": hunter,
        })
    }

    fn matches_json(&self) -> Vec<Value> {
        self.matches
            .iter()
            .map(|mt| {
                let markets = if mt.markets.is_empty() {
                    Value::Null
                } else {
                    json!({"a": self.market_json(mt, 0), "b": self.market_json(mt, 1)})
                };
                json!({
                    "match": mt.number, "status": mt.status.as_str(),
                    "seats": {"a": self.seat_brief(mt.a), "b": self.seat_brief(mt.b)},
                    "winner": mt.winner.map(|w| self.seats[w].id.clone()),
                    "by": mt.by.map(|b| b.as_str()), "ended_step": mt.ended_step,
                    "danger": round3(mt.danger()), "markets": markets,
                })
            })
            .collect()
    }

    /// When a match's picks close, from now: in the picks phase the bout's start plus the
    /// steps before the close.
    fn closes_in(&self, mt: &MatchPlay) -> Option<u64> {
        if !mt.picks_open {
            return None;
        }
        let r = &self.rules;
        let after_bout = r.pick_steps().saturating_sub(self.step) * r.step_ms;
        match self.phase {
            Phase::Picks => Some(
                self.phase_ends
                    .unwrap_or(self.now_ms)
                    .saturating_sub(self.now_ms)
                    + after_bout,
            ),
            Phase::Bout => Some(after_bout),
            _ => None,
        }
    }

    fn crowd_json(&self) -> Value {
        let picks: Vec<Value> = self
            .matches
            .iter()
            .filter(|mt| mt.a.is_some() && mt.b.is_some())
            .map(|mt| {
                json!({"match": mt.number, "open": mt.picks_open,
                       "closes_in_ms": self.closes_in(mt),
                       "pool": self.crowd.pool(self.round, mt.number),
                       "stakes": self.crowd.stakes(self.round, mt.number)})
            })
            .collect();
        let mut leaders: Vec<(String, i64, i64)> = self
            .crowd
            .entries
            .iter()
            .map(|(id, entry)| {
                let (points, max) = self.bracket.score(&entry.picks);
                (id.clone(), points, max)
            })
            .collect();
        leaders.sort_by(|x, y| y.1.cmp(&x.1).then(y.2.cmp(&x.2)).then(x.0.cmp(&y.0)));
        let leaders: Vec<Value> = leaders
            .iter()
            .take(LEADERS)
            .map(|(id, points, max)| {
                json!({"spectator_id": id, "name": self.names.get(id).cloned().unwrap_or_default(),
                       "points": points, "max": max})
            })
            .collect();
        json!({
            "picks": picks,
            "bracket": {"open": self.bracket_open(), "entries": self.crowd.entries.len(),
                        "pool": self.crowd.bracket_pool(), "leaders": leaders},
            "bettors": self.crowd.pickers.len(),
        })
    }

    pub(super) fn public_json(&self) -> Value {
        let featured = self.matches.get(self.featured).map_or(0, |m| m.number);
        json!({
            "clock": self.clock_json(),
            "board": self.board_json(),
            "round": self.round, "rounds": self.rounds, "round_label": self.round_label(),
            "step": self.step, "bout_steps": self.rules.bout_steps(),
            "start_side": if self.side > 0 { "long" } else { "short" },
            "bracket": self.bracket.public(),
            "matches": self.matches_json(),
            "featured": {"match": featured,
                         "by": if self.featured_by_organizer { "organizer" } else { "auto" }},
            "path_last": self.path_last,
            "crowd": self.crowd_json(),
        })
    }

    fn seat_mine(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let last: Vec<Value> = ROLES
            .iter()
            .filter_map(|&role| {
                let call = s.model(role).last.as_ref()?;
                Some(json!({"role": role.slot(), "observation": call.observation,
                            "action": [call.action.0, call.action.1], "status": call.status,
                            "micros": call.micros}))
            })
            .collect();
        json!({"last": last})
    }

    fn spectator_mine(&self, spectator: &str) -> Value {
        let picks: Vec<Value> = self
            .crowd
            .history
            .iter()
            .filter(|p| p.spectator == spectator)
            .map(|p| {
                json!({"pick_id": p.id, "round": p.round, "match": p.match_no,
                       "seat_id": p.seat_id, "stake": p.stake})
            })
            .collect();
        let bracket = self.crowd.entries.get(spectator).map(|entry| {
            let (points, max) = self.bracket.score(&entry.picks);
            let better = self
                .crowd
                .entries
                .values()
                .filter(|e| self.bracket.score(&e.picks).0 > points)
                .count();
            json!({"entry_id": entry.id, "picks": entry.picks, "points": points, "max": max,
                   "rank": better + 1})
        });
        json!({
            "spectator_id": spectator,
            "name": self.names.get(spectator).cloned().unwrap_or_default(),
            "balance": self.crowd.balance(spectator),
            "won": self.crowd.won.get(spectator).copied().unwrap_or(0),
            "picks": picks, "bracket": bracket,
        })
    }

    fn admin_json(&self) -> Value {
        let path: Vec<Value> = self.path.iter().map(|e| e.to_json()).collect();
        let mut ledgers = Vec::new();
        for mt in &self.matches {
            for (x, mk) in mt.markets.iter().enumerate() {
                let (cash, net) = (mk.cash_sum(), mk.positions_net());
                ledgers.push(json!({"match": mt.number, "market": corner_name(x),
                                    "cash_sum": cash as f64 / UNITS as f64,
                                    "positions_net": net, "ok": cash == 0 && net == 0}));
            }
        }
        let mut timing = BTreeMap::new();
        for s in &self.seats {
            for role in ROLES {
                let (calls, max, total) = s.model(role).timing;
                if calls == 0 {
                    continue;
                }
                timing.insert(
                    format!("{}/{}", s.id, role.slot()),
                    json!({"calls": calls, "max_micros": max, "mean_micros": total / calls}),
                );
            }
        }
        json!({"path": path, "ledgers": ledgers, "crowd_ledger": self.crowd.check(),
               "timing": timing, "ledger_ok": self.ledger_ok})
    }
}
