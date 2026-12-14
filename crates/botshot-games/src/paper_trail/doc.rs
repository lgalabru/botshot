//! The live document (`docs/games/paper-trail.md`, section 7): the public room, each
//! spectator's own view with its insider slot, each seat's timing, and the organizer's view.
//! Written when something changed, not every step, so the replay stays small; the writer sends
//! only values that differ from the last publish.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::StageCtx;
use serde_json::{Value, json};

use super::actions::SIZES;
use super::stage::{PhaseKind, Stage, TAPE_SHOWN, round2, round3};
use super::tape::{self, RowKind};
use super::{CELLS, COMPANIES, COMPANY_LIST, OUTCOME_LIST, OUTCOMES, code_text, jump_pct};

fn heat(q: &[f64; CELLS]) -> Value {
    Value::Array(
        (0..COMPANIES)
            .map(|c| {
                json!(
                    (0..OUTCOMES)
                        .map(|o| round3(q[OUTCOMES * c + o]))
                        .collect::<Vec<_>>()
                )
            })
            .collect(),
    )
}

impl Stage {
    pub(crate) fn show(&mut self, ctx: &mut StageCtx) {
        let public = self.public_doc();
        ctx.doc().set_public(public);
        for i in 0..self.traders.len() {
            if let Some(id) = self.traders[i].spectator_id() {
                let id = id.to_string();
                let mine = self.spectator_doc(i);
                ctx.doc().set_spectator(&id, mine);
            }
        }
        for seat in &self.seats {
            let mean = seat.total_micros.checked_div(seat.calls).unwrap_or(0);
            ctx.doc().set_seat(
                &seat.id,
                json!({
                    "seat_id": seat.id,
                    "timing": {"calls": seat.calls, "max_micros": seat.max_micros, "mean_micros": mean},
                    "last": {"tick": seat.last.tick, "chunks": seat.last.chunks, "rows": seat.last.rows,
                             "dropped": seat.last.dropped, "status": seat.last.status,
                             "micros": seat.last.micros},
                }),
            );
        }
        let admin = self.admin_doc();
        ctx.doc().set_admin(admin);
    }

    fn label(&self) -> String {
        let r = self.phase.round;
        let n = self.rules.rounds;
        match self.phase.kind {
            PhaseKind::Warmup => "Warm-up".into(),
            PhaseKind::Trading => format!("Round {r} of {n} · trading"),
            PhaseKind::Reveal => format!("Round {r} of {n} · reveal"),
            PhaseKind::Break => format!("Round {r} of {n} · break"),
            PhaseKind::Over => "Over".into(),
        }
    }

    fn stage_ends_in_ms(&self) -> Option<u64> {
        let rules = &self.rules;
        let full = rules.trading_ms + rules.reveal_ms + rules.break_ms;
        let left = self.phase.end_ms.saturating_sub(self.now);
        let after = u64::from(rules.rounds.saturating_sub(self.phase.round)) * full;
        Some(match self.phase.kind {
            PhaseKind::Warmup => left + u64::from(rules.rounds) * full,
            PhaseKind::Trading => left + rules.reveal_ms + rules.break_ms + after,
            PhaseKind::Reveal => left + rules.break_ms + after,
            PhaseKind::Break => left + after,
            PhaseKind::Over => return None,
        })
    }

    /// Seats ranked by score at the last reveal, then by seat order.
    pub(crate) fn ranked_seats(&self) -> Vec<usize> {
        if !self.final_order.is_empty() {
            return self.final_order.clone();
        }
        let mut order: Vec<usize> = (0..self.seats.len()).collect();
        // Until the end a copy of a house reader shows below the house seat it ties with, as the
        // final ranking will put it; other ties show in seat order.
        let all: Vec<usize> = (0..self.seats.len()).collect();
        order.sort_by(|&a, &b| {
            let (sa, sb) = (&self.seats[a], &self.seats[b]);
            sa.out
                .cmp(&sb.out)
                .then(sb.score.total_cmp(&sa.score))
                .then(self.copies_house(a, &all).cmp(&self.copies_house(b, &all)))
                .then(a.cmp(&b))
        });
        order
    }

    /// People ranked by equity, then rounds traded, then earlier join.
    pub(crate) fn ranked_people(&self) -> Vec<usize> {
        let mut people: Vec<usize> = (0..self.traders.len())
            .filter(|&i| self.traders[i].person())
            .collect();
        let equity: BTreeMap<usize, f64> = people
            .iter()
            .map(|&i| (i, self.ex.equity(self.traders[i].account).unwrap_or(0.0)))
            .collect();
        people.sort_by(|&a, &b| {
            equity[&b]
                .total_cmp(&equity[&a])
                .then(
                    self.traders[b]
                        .rounds_traded
                        .len()
                        .cmp(&self.traders[a].rounds_traded.len()),
                )
                .then(a.cmp(&b))
        });
        people
    }

    fn public_doc(&self) -> Value {
        let over = self.phase.kind == PhaseKind::Over;
        let board: Vec<Value> = self
            .ranked_seats()
            .iter()
            .enumerate()
            .map(|(rank, &s)| {
                let seat = &self.seats[s];
                let status = if seat.out {
                    "out"
                } else if over && rank == 0 {
                    "winner"
                } else {
                    "in"
                };
                json!({
                    "seat_id": seat.id, "rank": rank + 1, "value": round2(seat.score),
                    "label": format!("{:.0}", seat.score),
                    "delta": seat.round_scores.last().map(|d| round2(*d)),
                    "status": status,
                })
            })
            .collect();
        let companies: Vec<Value> = (0..COMPANIES)
            .map(|c| {
                let market = self.round.markets[c];
                let price = self.ex.mark(market).unwrap_or(self.round.opens[c]);
                let open = self.round.opens[c];
                let volume = self.ex.stats(market).map_or(0.0, |s| s.volume);
                let story = self.round.stories[c].map(|story| {
                    json!({"event": OUTCOME_LIST[story.event].key,
                           "jump_pct": jump_pct(story.event), "at_ms": story.at_ms})
                });
                json!({
                    "ticker": COMPANY_LIST[c].ticker, "name": COMPANY_LIST[c].name,
                    "price": round2(price), "open": round2(open),
                    "change_pct": round2((price / open - 1.0) * 100.0), "volume": volume,
                    "story": story,
                })
            })
            .collect();
        let chosen = self
            .round
            .slots
            .iter()
            .filter(|s| s.choice.is_some())
            .count();
        let busted = self.round.slots.iter().filter(|s| s.bust.is_some()).count();
        let trading = self.phase.kind == PhaseKind::Trading;
        let hot: Vec<Value> = (0..CELLS)
            .filter(|&cell| {
                trading
                    && cell % OUTCOMES != 0
                    && self.round.stories[cell / OUTCOMES].is_none()
                    && self.pooled[cell] >= self.rules.bust_threshold
            })
            .map(|cell| {
                json!({"company": cell / OUTCOMES, "outcome": cell % OUTCOMES,
                       "pooled": round3(self.pooled[cell]),
                       "over_ms": self.round.holds[cell].over_ms(self.now)})
            })
            .collect();
        let seats: Vec<Value> = self
            .seats
            .iter()
            .map(|seat| {
                json!({
                    "seat_id": seat.id, "name": seat.name, "entry": seat.entry,
                    "digest": seat.digest, "bytes": seat.bytes, "heat": heat(&seat.q),
                    "file": tape::base64(&tape::file_bytes(&seat.file)),
                    "status": seat.status,
                    "faults": {"late": seat.faults.late, "invalid": seat.faults.invalid,
                               "failed": seat.faults.failed},
                    "score": round2(seat.score),
                    "round_scores": seat.round_scores.iter().map(|s| round2(*s)).collect::<Vec<_>>(),
                })
            })
            .collect();
        let from = self.tape.len().saturating_sub(TAPE_SHOWN);
        let rows: Vec<Value> = self.tape[from..]
            .iter()
            .map(|row| {
                json!({
                    "id": row.id, "at_ms": row.at_ms,
                    "kind": if row.kind == RowKind::Order { "order" } else { "fill" },
                    "company": row.company, "side": if row.side > 0 { "buy" } else { "sell" },
                    "price": row.price, "size": row.size, "trader": code_text(row.trader),
                    "counter": row.counter.map(code_text),
                    "filled": (row.kind == RowKind::Order).then_some(round3(row.filled)),
                })
            })
            .collect();
        let start = self.rules.start_balance as f64;
        let people: Vec<Value> = self
            .ranked_people()
            .iter()
            .take(10)
            .enumerate()
            .map(|(rank, &i)| {
                let tr = &self.traders[i];
                let equity = self.ex.equity(tr.account).unwrap_or(0.0);
                json!({"rank": rank + 1, "name": tr.name, "equity": round2(equity),
                       "profit": round2(equity - start)})
            })
            .collect();
        let real = self.traders.iter().filter(|t| t.person()).count();
        let reveal = match (self.phase.kind, &self.round.revealed) {
            // Kept once the match is over, so the last round's answers stay on the final screen.
            (PhaseKind::Reveal | PhaseKind::Break | PhaseKind::Over, Some(rev)) => {
                let insiders: Vec<Value> = self
                    .round
                    .slots
                    .iter()
                    .filter_map(|s| {
                        let choice = s.choice.as_ref()?;
                        Some(json!({
                            "slot": s.slot, "trader": code_text(self.traders[s.trader].code),
                            "kind": if s.person { "person" } else { "backfill" },
                            "company": choice.company, "event": OUTCOME_LIST[choice.event].key,
                            "by": choice.by.as_str(), "profit": s.profit,
                            "busted": s.bust.is_some(), "forfeit": s.forfeit,
                        }))
                    })
                    .collect();
                let scores: serde_json::Map<String, Value> = self
                    .seats
                    .iter()
                    .map(|s| {
                        (
                            s.id.clone(),
                            json!(round2(*s.round_scores.last().unwrap_or(&0.0))),
                        )
                    })
                    .collect();
                json!({
                    "round": self.round.round,
                    "outcomes": rev.outcomes.iter().map(|&o| OUTCOME_LIST[o].key).collect::<Vec<_>>(),
                    "jumps": rev.outcomes.iter().map(|&o| OUTCOME_LIST[o].jump).collect::<Vec<_>>(),
                    "fair_end": rev.fair_end.iter().map(|f| round2(*f)).collect::<Vec<_>>(),
                    "closes": rev.closes, "insiders": insiders, "scores": scores,
                    "pot_paid": {"each": rev.pot_each, "to": rev.pot_to},
                })
            }
            _ => Value::Null,
        };
        json!({
            "clock": {
                "phase": self.phase.kind.as_str(), "label": self.label(),
                "ends_in_ms": (!over).then(|| self.phase.end_ms.saturating_sub(self.now)),
                "stage_ends_in_ms": self.stage_ends_in_ms(),
            },
            "board": board,
            "round": self.round.round, "rounds": self.rules.rounds,
            "prior": [self.round.prior[0], self.round.prior[1]],
            "menu": (1..OUTCOMES).map(|o| json!({"event": OUTCOME_LIST[o].key,
                "label": OUTCOME_LIST[o].label, "jump_pct": jump_pct(o)})).collect::<Vec<_>>(),
            "companies": companies,
            "insiders": {"count": self.round.k, "chosen": chosen, "busted": busted},
            "threshold": self.rules.bust_threshold, "hold_ms": self.rules.bust_hold_ms,
            "sizes": SIZES,
            "pooled": heat(&self.pooled), "hot": hot,
            "seats": seats,
            "tape": rows,
            "crowd": {"real": real, "real_active": self.real_active(self.now),
                      "backfill": self.round.backfill_active,
                      "pot": round2(self.ex.cash(self.pot).unwrap_or(0.0)), "people": people},
            "reveal": reveal,
        })
    }

    fn spectator_doc(&self, i: usize) -> Value {
        let tr = &self.traders[i];
        let account = tr.account;
        let cash = self.ex.cash(account).unwrap_or(0.0);
        let equity = self.ex.equity(account).unwrap_or(0.0);
        let rank = self
            .ranked_people()
            .iter()
            .position(|&p| p == i)
            .map_or(0, |r| r + 1);
        let positions: Vec<Value> = (0..COMPANIES)
            .filter_map(|c| {
                let view = self.ex.account(account)?;
                let p = view
                    .positions
                    .iter()
                    .find(|p| p.market == self.round.markets[c] && p.size != 0.0)?;
                Some(json!({"company": c, "size": p.size,
                            "avg_price": p.avg_entry.map(round2), "pnl": round2(p.unrealized_pnl)}))
            })
            .collect();
        let insider = self
            .round
            .slots
            .iter()
            .find(|s| s.trader == i && self.phase.kind != PhaseKind::Warmup)
            .map(|slot| {
                let choose_end = self.phase.start_ms + self.rules.choose_ms;
                let choose_ends_in_ms = (self.phase.kind == PhaseKind::Trading
                    && slot.choice.is_none())
                .then(|| choose_end.saturating_sub(self.now));
                let choice = slot.choice.as_ref().map(|c| {
                    json!({"company": c.company, "event": OUTCOME_LIST[c.event].key,
                           "jump_pct": jump_pct(c.event), "by": c.by.as_str(),
                           "commitment": c.commitment.digest})
                });
                let danger = slot
                    .choice
                    .as_ref()
                    .filter(|_| self.phase.kind == PhaseKind::Trading && slot.bust.is_none())
                    .map(|c| {
                        let cell = OUTCOMES * c.company + c.event;
                        let over_ms = self.round.holds[cell].over_ms(self.now);
                        let over = self.round.holds[cell].since_ms.is_some();
                        let by_seat: serde_json::Map<String, Value> = self
                            .seats
                            .iter()
                            .filter(|s| s.pooled())
                            .map(|s| (s.id.clone(), json!(round3(s.q[cell]))))
                            .collect();
                        json!({
                            "pooled": round3(self.pooled[cell]),
                            "threshold": self.rules.bust_threshold, "over_ms": over_ms,
                            "bust_in_ms": over.then(|| self.rules.bust_hold_ms.saturating_sub(over_ms)),
                            "by_seat": by_seat,
                        })
                    });
                let round_pnl = round2(equity - tr.round_start_cash);
                json!({
                    "round": self.round.round, "slot": slot.slot, "shortlist": slot.shortlist,
                    "choose_ends_in_ms": choose_ends_in_ms, "choice": choice, "danger": danger,
                    "round_pnl": round_pnl, "at_risk": round_pnl.max(0.0),
                    "busted": slot.bust.is_some(),
                    "forfeit": self.round.revealed.as_ref().map(|_| slot.forfeit),
                })
            });
        let max_lots: Vec<i64> = self.round.caps.to_vec();
        json!({
            "spectator_id": tr.spectator_id(), "name": tr.name, "trader": code_text(tr.code),
            "cash": round2(cash), "equity": round2(equity),
            "profit": round2(equity - self.rules.start_balance as f64), "rank": rank,
            "positions": positions, "max_lots": max_lots,
            "taps_left": self.taps_left(i, self.now), "eligible_next": self.eligible_next(i),
            "opted_out": tr.opted_out, "insider_rounds": tr.insider_rounds,
            "insider": insider,
        })
    }

    fn admin_doc(&self) -> Value {
        let fair: Vec<f64> = (0..COMPANIES)
            .map(|c| round2(self.ex.fair_value(self.round.markets[c]).unwrap_or(0.0)))
            .collect();
        let mut by_character: BTreeMap<&str, usize> = BTreeMap::new();
        for tr in &self.traders {
            if let super::stage::Who::Backfill { character } = tr.who
                && tr.active
            {
                *by_character.entry(character.as_str()).or_default() += 1;
            }
        }
        let insiders: Vec<Value> = self
            .round
            .slots
            .iter()
            .map(|s| {
                let tr = &self.traders[s.trader];
                let (pooled, over_ms) = s.choice.as_ref().map_or((0.0, 0), |c| {
                    let cell = OUTCOMES * c.company + c.event;
                    // A broken story's cell stops ticking, so its hold would only grow.
                    let over = if s.bust.is_some() {
                        0
                    } else {
                        self.round.holds[cell].over_ms(self.now)
                    };
                    (round3(self.pooled[cell]), over)
                });
                json!({
                    "slot": s.slot, "trader": code_text(tr.code),
                    "spectator_id": tr.spectator_id(), "style": s.style.map(|st| st.as_str()),
                    "shortlist": s.shortlist,
                    "choice": s.choice.as_ref().map(|c| json!({
                        "company": c.company, "event": OUTCOME_LIST[c.event].key, "by": c.by.as_str(),
                    })),
                    "pooled": pooled, "over_ms": over_ms,
                })
            })
            .collect();
        let cash: i128 = self
            .ex
            .account_ids()
            .iter()
            .map(|&a| self.ex.cash_units(a).unwrap_or(0))
            .sum();
        let nets: Vec<i64> = self
            .round
            .markets
            .iter()
            .map(|&m| {
                self.ex
                    .account_ids()
                    .iter()
                    .map(|&a| self.ex.position_lots(a, m).unwrap_or(0))
                    .sum()
            })
            .collect();
        let mut per_origin: BTreeMap<&str, usize> = BTreeMap::new();
        for tr in self
            .traders
            .iter()
            .filter(|t| t.person() && !t.origin.is_empty())
        {
            *per_origin.entry(tr.origin.as_str()).or_default() += 1;
        }
        let distinct: BTreeSet<&str> = per_origin.keys().copied().collect();
        json!({
            "fair": fair,
            "backfill": {"active": self.round.backfill_active, "by_character": by_character},
            "lottery": {
                "round": self.round.round, "eligible": self.round.eligible.len(),
                "real_eligible": self.round.real_eligible, "seed": self.round.seed.to_string(),
                "insiders": insiders,
            },
            "ledger": {
                "cash_sum": cash as f64 / 1e6, "positions_net": nets,
                "pot": round2(self.ex.cash(self.pot).unwrap_or(0.0)),
                "fees": round2(self.ex.cash(self.ex.fee_account()).unwrap_or(0.0)),
                "ok": self.ledger_ok,
            },
            "origins": {"distinct": distinct.len(),
                        "max_accounts": per_origin.values().copied().max().unwrap_or(0)},
        })
    }
}
