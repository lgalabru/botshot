//! The live document: the public part, each seat's and spectator's own, and the organizer's.

use botshot_kit::StageCtx;
use serde_json::{Value, json};

use super::entry::thousands;
use super::market;
use super::results::{RankIn, rank};
use super::stage::{Answer, Phase, Stage, Step, round2};

fn answer_json(a: &Answer) -> Value {
    json!({
        "no": a.no, "slot": a.slot, "asker": a.asker.json(), "paid": market::credits(a.paid_cents),
        "question": a.question, "answer": a.answer, "outcome": a.outcome,
        "released_ms": a.released_ms, "field_ms": a.field_ms,
        "price_at_release": round2(a.price_at_release),
    })
}

impl Stage {
    fn clock(&self) -> Value {
        let now = self.now_ms;
        let (label, ends) = match self.phase {
            Phase::Briefing => ("Briefing".to_string(), self.rules.briefing_ms),
            Phase::Call => {
                let label = match self.slot_open() {
                    Some(slot) => format!("Q&A · slot {} of {}", slot.no, self.slots.len()),
                    None => "Q&A".into(),
                };
                (label, self.call_end_ms)
            }
            Phase::Closing => ("Closing".to_string(), self.closing_end_ms()),
            Phase::Reveal => ("Reveal".to_string(), self.reveal_end_ms()),
        };
        json!({
            "phase": self.phase.as_str(), "label": label,
            "ends_in_ms": ends.saturating_sub(now),
            "stage_ends_in_ms": self.reveal_end_ms().saturating_sub(now),
        })
    }

    /// Seats in board order now, with their bankroll at the mid in hundredths.
    fn board_order(&self) -> Vec<(usize, i64)> {
        let values: Vec<i64> = self
            .seats
            .iter()
            .map(|s| (self.value(s.account) * 100.0).round() as i64)
            .collect();
        let ins: Vec<RankIn> = self
            .seats
            .iter()
            .zip(&values)
            .map(|(s, &v)| RankIn {
                seat_id: s.id.clone(),
                bankroll: v,
                previous: s.start_cents,
                bids: s.match_bids_cents + s.spent_cents - s.refunds_cents,
            })
            .collect();
        rank(&ins).into_iter().map(|i| (i, values[i])).collect()
    }

    fn board(&self) -> Vec<Value> {
        let last = self.done && self.call_no == self.calls;
        self.board_order()
            .into_iter()
            .enumerate()
            .map(|(place, (i, cents))| {
                let s = &self.seats[i];
                let status = if s.out {
                    "out"
                } else if last && place == 0 {
                    "winner"
                } else {
                    "in"
                };
                json!({
                    "seat_id": s.id, "rank": place + 1, "value": market::credits(cents),
                    "label": thousands((cents as f64 / 100.0).round() as i64),
                    "delta": round2(market::credits(cents - s.start_cents)), "status": status,
                })
            })
            .collect()
    }

    /// Spectators best first by what they have made over the match.
    fn crowd_ranking(&self) -> Vec<(String, String, f64)> {
        let base = market::credits(self.rules.crowd_balance * 100);
        let mut rows: Vec<(String, String, f64)> = self
            .crowd
            .values()
            .map(|m| (m.id.clone(), m.name.clone(), self.value(m.account) - base))
            .collect();
        rows.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
        rows
    }

    pub(super) fn show(&self, ctx: &mut StageCtx) {
        let sit = &self.drawn.situation;
        let mid = self.mid();
        let market_json = json!({
            "mid": round2(mid),
            "bid": self.ex.best_bid(self.market).map(round2),
            "ask": self.ex.best_ask(self.market).map(round2),
            "last": self.ex.last_price(self.market).map(round2),
            "volume": self.volume,
            "halted": !self.trading(),
        });
        let slot = self.slot_open().map(|slot| {
            json!({"no": slot.no, "of": self.slots.len(),
                   "closes_in_ms": slot.closes_ms.min(self.call_end_ms).saturating_sub(self.now_ms),
                   "bidders": slot.sealed.len()})
        });
        let pending = self.pipeline.as_ref().map(|p| {
            let step = match p.step {
                Step::Executive(_) => "executive",
                Step::Referee(..) => "referee",
                Step::Ready(..) => "ready",
            };
            json!({"no": p.no, "asker": p.q.asker.json(), "question": p.q.question,
                   "attempt": p.attempt, "slot": p.q.slot,
                   "paid": market::credits(p.q.paid_cents), "step": step})
        });
        let seats: Vec<Value> = self
            .seats
            .iter()
            .map(|s| {
                json!({
                    "seat_id": s.id, "position": self.position(s.account), "say": s.say,
                    "heard": s.heard.len(), "won": s.won,
                    "spent": market::credits(s.spent_cents - s.refunds_cents),
                    "status": s.status(),
                })
            })
            .collect();
        let ranking = self.crowd_ranking();
        let crowd_board: Vec<Value> = ranking
            .iter()
            .take(10)
            .map(|(id, name, extracted)| {
                json!({"spectator_id": id, "name": name, "value": round2(*extracted),
                       "label": format!("{}{}", if *extracted >= 0.0 { "+" } else { "" },
                                        thousands(extracted.round() as i64))})
            })
            .collect();
        let net: f64 = self.crowd.values().map(|m| self.position(m.account)).sum();
        let truth = (self.phase == Phase::Reveal).then(|| {
            let kind = sit.kind();
            json!({"kind": kind.as_str(), "tone": kind.tone().as_str(), "hidden": sit.hidden,
                   "v": self.drawn.v})
        });
        let public = json!({
            "clock": self.clock(),
            "board": self.board(),
            "call": {
                "no": self.call_no, "of": self.calls, "company": sit.company,
                "ticker": sit.ticker, "sector": sit.sector, "profile": sit.profile,
                "public_facts": sit.public, "open": self.drawn.open,
                "commit": self.commitment.digest,
            },
            "market": market_json,
            "slot": slot,
            "pending": pending,
            "answers": self.answers.iter().map(answer_json).collect::<Vec<_>>(),
            "seats": seats,
            "crowd": {"count": self.crowd.len(), "position": net, "board": crowd_board},
            "pot": market::credits(self.cash_cents(self.pot)),
            "truth": truth,
        });
        ctx.doc().set_public(public);
        for seat in 0..self.seats.len() {
            let mine = self.seat_mine(seat);
            let id = self.seats[seat].id.clone();
            ctx.doc().set_seat(&id, mine);
        }
        for (place, (id, _, extracted)) in ranking.iter().enumerate() {
            let m = &self.crowd[id];
            let mine = json!({
                "balance": round2(self.value(m.account)), "cash": round2(self.cash(m.account)),
                "position": self.position(m.account), "limit": self.rules.crowd_max_position,
                "extracted": round2(*extracted), "rank": place + 1,
                "bids": m.bids.iter().map(|b| json!({"slot": b.slot, "amount": b.amount,
                        "question": b.question, "status": b.status})).collect::<Vec<_>>(),
                "fills": m.fills.iter().cloned().collect::<Vec<_>>(),
            });
            ctx.doc().set_spectator(id, mine);
        }
        let admin = self.admin();
        ctx.doc().set_admin(admin);
    }

    fn seat_mine(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let answers: Vec<Value> = self
            .answers
            .iter()
            .map(|a| {
                let mut v = answer_json(a);
                v["mine"] = json!(a.asker.seat_id() == Some(s.id.as_str()));
                v["received_ms"] = json!(s.heard.get(&a.no).copied());
                v
            })
            .collect();
        json!({
            "bankroll": round2(self.value(s.account)), "cash": round2(self.cash(s.account)),
            "position": self.position(s.account), "limit": s.limit(&self.rules),
            "target": s.target, "answers": answers,
            "bids": s.bids.iter().map(|b| json!({"slot": b.slot, "amount": b.amount,
                    "question": b.question, "won": b.won})).collect::<Vec<_>>(),
            "calls": s.calls.iter().map(|(purpose, at, status)| json!({
                "purpose": purpose.as_str(), "at_ms": at, "status": status})).collect::<Vec<_>>(),
        })
    }

    fn admin(&self) -> Value {
        let sealed: Vec<Value> = self
            .slots
            .iter()
            .filter(|slot| !slot.sealed.is_empty())
            .map(|slot| {
                json!({"slot": slot.no, "bids": slot.sealed.iter().map(|b| json!({
                    "who": b.who.json(), "amount": b.amount, "question": b.question,
                })).collect::<Vec<_>>()})
            })
            .collect();
        let referee: Vec<Value> = self
            .referee
            .iter()
            .map(|r| {
                json!({"no": r.no, "attempt": r.attempt, "verdict": r.verdict,
                       "reason": r.reason, "draft": r.draft})
            })
            .collect();
        json!({
            "situation": self.drawn.situation, "salt": self.opening.salt,
            "multiplier": self.drawn.multiplier, "v": self.drawn.v,
            "sealed": sealed, "referee": referee, "ledger": self.ledger(),
        })
    }
}
