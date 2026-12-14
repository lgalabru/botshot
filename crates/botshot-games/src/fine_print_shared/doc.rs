//! The live document (`FpPublic`, `FpSeatMine`, `FpSpectatorMine`, `FpAdmin` on the design
//! page) and what one copy is shown at a turn's open.

use serde_json::{Value, json};

use super::agent::Obs;
use super::market::{self, lots_to_ink};
use super::stage::{Phase, SeatKind, Stage, Version, heat_points, round2, round4, round6};

fn version_json(v: &Version) -> Value {
    json!({"version": v.version, "bytes": v.bytes(), "digest": v.digest, "by": v.by,
           "copy_of": v.copy_of})
}

impl Stage {
    fn seat_status(&self, seat: usize) -> &'static str {
        if !self.seats[seat].live() {
            "out"
        } else if self.phase == Phase::Over && self.ranked_seats().first() == Some(&seat) {
            "winner"
        } else {
            "in"
        }
    }

    fn clock_json(&self) -> Value {
        let r = &self.rules;
        let ends_in = self.phase_ends.map(|end| end.saturating_sub(self.now_ms));
        let left = ends_in.unwrap_or(0);
        let heats_after = |h: u32| u64::from(r.heats.saturating_sub(h));
        let stage_ends = match self.phase {
            Phase::Opening => {
                Some(left + u64::from(r.heats) * r.heat_ms + heats_after(1) * r.window_ms)
            }
            Phase::Heat => Some(left + heats_after(self.heat_no) * (r.heat_ms + r.window_ms)),
            Phase::Window => Some(
                left + heats_after(self.window) * r.heat_ms
                    + heats_after(self.window + 1) * r.window_ms,
            ),
            Phase::Over => None,
        };
        let label = match self.phase {
            Phase::Opening => "Opening".to_string(),
            Phase::Heat => {
                let turn = self.heat.as_ref().map_or(0, |h| h.turns_opened);
                format!(
                    "Heat {} of {} · turn {}/{}",
                    self.heat_no,
                    r.heats,
                    turn,
                    r.turns()
                )
            }
            Phase::Window => format!("Rewrite window {} of {}", self.window, r.heats - 1),
            Phase::Over => "Over".to_string(),
        };
        json!({"phase": self.phase.as_str(), "label": label, "ends_in_ms": ends_in,
               "stage_ends_in_ms": stage_ends})
    }

    /// Points banked plus, during a heat, the points the live scores would give.
    fn board_json(&self) -> Vec<Value> {
        let live: Vec<(usize, f64)> = if self.phase == Phase::Heat {
            (0..self.seats.len())
                .filter(|&s| self.seats[s].live())
                .filter_map(|s| self.live_score(s).map(|(m, _)| (s, m)))
                .collect()
        } else {
            Vec::new()
        };
        let pts = heat_points(&live.iter().map(|(_, m)| *m).collect::<Vec<_>>());
        let delta = |seat: usize| live.iter().position(|(s, _)| *s == seat).map(|i| pts[i].1);
        let mut rows: Vec<(usize, f64, Option<f64>)> = (0..self.seats.len())
            .map(|s| {
                let d = delta(s);
                (s, self.seats[s].points + d.unwrap_or(0.0), d)
            })
            .collect();
        let banked = self.ranked_seats();
        rows.sort_by(|a, b| {
            self.seats[a.0]
                .out
                .is_some()
                .cmp(&self.seats[b.0].out.is_some())
                .then(b.1.total_cmp(&a.1))
                .then(
                    banked
                        .iter()
                        .position(|&x| x == a.0)
                        .cmp(&banked.iter().position(|&x| x == b.0)),
                )
        });
        rows.iter()
            .enumerate()
            .map(|(i, (s, value, d))| {
                let label = format!("{} pts", super::stage::points_text(*value));
                let mut row = json!({"seat_id": self.seats[*s].id, "rank": i + 1,
                                     "value": value, "label": label,
                                     "status": self.seat_status(*s)});
                if let Some(d) = d {
                    row["delta"] = json!(d);
                }
                row
            })
            .collect()
    }

    fn seat_json(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let h = self.heat_no.max(1);
        let playing_heat = match self.phase {
            Phase::Opening => 1,
            Phase::Heat => h,
            Phase::Window => self.window,
            Phase::Over => self.rules.heats,
        };
        let playing = if s.kind == SeatKind::Crowd {
            s.latest()
        } else {
            s.playing(playing_heat)
        };
        let next = match self.phase {
            Phase::Over => None,
            _ => {
                let latest = s.latest();
                (latest.version != playing.version).then(|| {
                    json!({"version": latest.version, "bytes": latest.bytes(), "by": latest.by,
                           "copy_of": latest.copy_of})
                })
            }
        };
        let (score, band) = match self.live_score(seat).filter(|_| self.phase == Phase::Heat) {
            Some((m, (lo, hi))) => (json!(round6(m)), json!([round6(lo), round6(hi)])),
            None => (Value::Null, Value::Null),
        };
        let mark = self.mark();
        let max_lots = self.rules.max_lots().max(1);
        let copies: Vec<Value> = self
            .heat
            .as_ref()
            .filter(|_| self.phase == Phase::Heat)
            .map(|run| {
                run.copies
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.seat == seat)
                    .map(|(i, c)| {
                        let pos = run.ex.position_lots(c.account, run.market).unwrap_or(0);
                        json!({"k": c.k, "ret": round6(self.copy_return(i, mark)),
                               "pos": round4(pos as f64 / max_lots as f64),
                               "target": c.urgency.map(|_| round4(c.q as f64 / max_lots as f64)),
                               "quote": c.quote.as_ref().map(|q| json!([q.prices.0, q.prices.1, q.prices.2])),
                               "status": c.status})
                    })
                    .collect()
            })
            .unwrap_or_default();
        let heat_ranks: Vec<Value> = (1..=self.rules.heats)
            .map(|h| s.heats.get(&h).map_or(Value::Null, |x| json!(x.rank)))
            .collect();
        json!({
            "seat_id": s.id, "name": s.name, "kind": s.kind.as_str(),
            "house_id": s.house.map(|h| h.id.clone()),
            "status": self.seat_status(seat), "points": s.points, "heat_ranks": heat_ranks,
            "prompt": version_json(playing), "next": next, "score": score, "band": band,
            "copies": copies, "answers": s.answers.json(),
            "say": s.say.as_ref().map(|(k, text, at)| json!({"k": k, "text": text, "at_ms": at})),
        })
    }

    fn crowd_json(&self) -> Value {
        let (Some(seat), Some(c)) = (self.crowd_seat, self.crowd.as_ref()) else {
            return Value::Null;
        };
        let lines: Vec<Value> = c
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                json!({"line": i + 1, "version": l.version, "text": l.text,
                       "author": if l.text.is_empty() { None } else { l.author.clone() },
                       "since_ms": l.since_ms,
                       "next_fee": c.fee(i, self.now_ms, &self.limits),
                       "pending": l.pending.as_ref().map(|p| json!({"by": p.by, "live_at_ms": p.live_at_ms}))})
            })
            .collect();
        let heat = self.picks_heat.min(self.rules.heats);
        let stakes = c.stakes(heat);
        let pickers = c
            .picks
            .iter()
            .filter(|p| p.heat == heat && !p.refunded)
            .map(|p| p.spectator.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        json!({
            "seat_id": self.seats[seat].id, "bytes": c.prompt().len(), "version": c.version,
            "pot": c.ledger.balance(super::crowd::POT), "fees": c.fees,
            "spectators": c.fans.len(), "lines": lines, "last": self.last_line,
            // The most a line may be, so a phone can count against it before it sends.
            "line_bytes": super::crowd::LINE_BYTES,
            "pool": {"heat": heat, "total": c.ledger.balance(super::crowd::POOL),
                     "carried": c.carried, "stakes": stakes, "pickers": pickers},
        })
    }

    fn heats_json(&self) -> Vec<Value> {
        self.done
            .iter()
            .map(|d| {
                json!({"n": d.n, "winner": d.winners, "scores": d.scores,
                       "fair_end": round4(d.fair_end), "regimes": d.regimes,
                       "pool_paid": d.pool_paid})
            })
            .collect()
    }

    fn public_json(&self) -> Value {
        let heat = self
            .heat
            .as_ref()
            .filter(|_| self.phase == Phase::Heat)
            .map(|run| {
                let picks_left = (run.picks_open && self.picks_open).then(|| {
                    (run.start_ms + self.rules.picks_close_ms).saturating_sub(self.now_ms)
                });
                json!({"n": run.n, "of": self.rules.heats, "try": run.tries,
                   "turn": run.turns_opened, "turns": self.rules.turns(),
                   "picks_open": picks_left.is_some(), "picks_close_in_ms": picks_left})
            });
        let market = self.heat.as_ref().map(|run| {
            let mark = self.mark();
            let ended = self.done.last().filter(|d| d.n == run.n);
            json!({"mark": round4(mark),
                   "change_heat": round6(mark / run.marks[0] - 1.0),
                   "fair_end": ended.map(|d| round4(d.fair_end))})
        });
        let window = (self.phase == Phase::Window).then(|| {
            let posted: Vec<&String> = self
                .seats
                .iter()
                .filter(|s| s.posted_window)
                .map(|s| &s.id)
                .collect();
            json!({"n": self.window, "posted": posted})
        });
        json!({
            "clock": self.clock_json(),
            "board": self.board_json(),
            "heat": heat,
            "market": market,
            "seats": (0..self.seats.len()).map(|s| self.seat_json(s)).collect::<Vec<_>>(),
            "crowd": self.crowd_json(),
            "window": window,
            "last_rewrite": self.last_rewrite.as_ref().map(|(id, v, at)| json!({"seat_id": id, "version": v, "at_ms": at})),
            "heats": self.heats_json(),
        })
    }

    fn seat_mine(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let h = match self.phase {
            Phase::Opening => 1,
            Phase::Heat => self.heat_no,
            Phase::Window => self.window,
            Phase::Over => self.rules.heats,
        };
        let playing = s.playing(h);
        let latest = s.latest();
        let shown = |v: &Version| {
            if v.crowd_text {
                Value::Null
            } else {
                json!(v.text)
            }
        };
        let copies: Vec<Value> = self
            .heat
            .as_ref()
            .map(|run| {
                run.copies
                    .iter()
                    .filter(|c| c.seat == seat)
                    .map(|c| {
                        json!({"k": c.k, "last": c.last.as_ref().map(|l| json!({
                            "turn": l.turn, "status": l.status, "raw": l.raw, "memo": l.memo}))})
                    })
                    .collect()
            })
            .unwrap_or_default();
        let posts_left = if self.phase == Phase::Window {
            super::stage::POSTS_PER_WINDOW.saturating_sub(s.posts_window)
        } else {
            0
        };
        json!({"seat_id": s.id, "text": shown(playing),
               "next_text": (latest.version != playing.version).then(|| shown(latest)),
               "posts_left": posts_left, "copies": copies})
    }

    fn spectator_mine(&self, id: &str, name: &str) -> Value {
        let Some(c) = self.crowd.as_ref() else {
            return json!({"spectator_id": id, "name": name, "balance": 0,
                          "blocked": self.blocked.contains(id), "held": [], "pending": null,
                          "cooldown_in_ms": 0, "fees_paid": 0, "won": 0, "shares": 0,
                          "picks": []});
        };
        let fan = c.fans.get(id).cloned().unwrap_or_default();
        let pending = c.lines.iter().enumerate().find_map(|(i, l)| {
            l.pending
                .as_ref()
                .filter(|p| p.by == id)
                .map(|p| json!({"line": i + 1, "text": p.text, "live_at_ms": p.live_at_ms}))
        });
        let cooldown = fan.last_overwrite_ms.map_or(0, |at| {
            (at + self.limits.cooldown_ms).saturating_sub(self.now_ms)
        });
        let picks: Vec<Value> = c
            .picks
            .iter()
            .filter(|p| p.spectator == id && !p.refunded)
            .map(|p| json!({"pick_id": p.id, "heat": p.heat, "seat_id": p.seat_id, "stake": p.stake}))
            .collect();
        let balance = if c.fans.contains_key(id) {
            c.balance(id)
        } else {
            c.start
        };
        json!({"spectator_id": id, "name": name, "balance": balance,
               "blocked": self.blocked.contains(id), "held": c.held_lines(id),
               "pending": pending, "cooldown_in_ms": cooldown, "fees_paid": fan.fees_paid,
               "won": fan.won, "shares": c.shares_of(id), "picks": picks})
    }

    fn admin_json(&self) -> Value {
        let fair = self
            .heat
            .as_ref()
            .filter(|_| self.phase == Phase::Heat)
            .and_then(|run| run.ex.fair_value(run.market));
        let regimes: Vec<Value> = self
            .heat
            .as_ref()
            .map(|run| {
                run.segments
                    .iter()
                    .map(|s| {
                        json!({"at_ms": run.start_ms + s.start_step * self.rules.step_ms,
                                    "kind": s.regime.as_str()})
                    })
                    .collect()
            })
            .unwrap_or_default();
        let pending: Vec<Value> = self
            .crowd
            .as_ref()
            .map(|c| {
                c.lines
                    .iter()
                    .enumerate()
                    .filter_map(|(i, l)| {
                        l.pending.as_ref().map(|p| {
                            json!({"line": i + 1, "text": p.text,
                                                          "spectator_id": p.by,
                                                          "live_at_ms": p.live_at_ms})
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let ex = self.exchange_check();
        let ledger = self.crowd.as_ref().map(|c| {
            let (balances, pool, pot, house, minted, ok) = c.totals();
            json!({"balances": balances, "pool": pool, "pot": pot, "house": house,
                   "minted": minted, "ok": ok})
        });
        let usage: serde_json::Map<String, Value> = self
            .usage
            .iter()
            .map(|(k, (calls, tokens, cost))| {
                (
                    k.clone(),
                    json!({"calls": calls, "tokens": tokens, "cost_usd": cost}),
                )
            })
            .collect();
        json!({"fair": fair.map(round4), "regimes": regimes,
               "blocked": self.blocked.iter().collect::<Vec<_>>(), "pending": pending,
               "exchange": {"cash_sum_zero": ex["cash_sum_zero"],
                            "positions_net_zero": ex["positions_net_zero"],
                            "bank_ok": ex["bank_ok"]},
               "crowd_ledger": ledger, "usage": usage})
    }

    /// Writes every part of the document. The host sends only what changed.
    pub(super) fn refresh(&mut self, ctx: &mut botshot_kit::StageCtx) {
        let public = self.public_json();
        let admin = self.admin_json();
        let mines: Vec<(String, Value)> = (0..self.seats.len())
            .map(|s| (self.seats[s].id.clone(), self.seat_mine(s)))
            .collect();
        let spectators: Vec<(String, Value)> = ctx
            .spectators()
            .into_iter()
            .map(|s| {
                let mine = self.spectator_mine(&s.id, &super::stage::display_name(&s.name));
                (s.id, mine)
            })
            .collect();
        let doc = ctx.doc();
        doc.set_public(public);
        doc.set_admin(admin);
        for (id, mine) in mines {
            doc.set_seat(&id, mine);
        }
        for (id, mine) in spectators {
            doc.set_spectator(&id, mine);
        }
    }

    // ---- The observation ------------------------------------------------------------------------

    /// What copy `c` is shown at turn `turn`'s open, and its 5-turn mark return for the test
    /// model.
    pub(super) fn observe(
        &self,
        c: usize,
        turn: u32,
        prompts: &[Option<(String, u32, String)>],
    ) -> (Obs, f64) {
        let run = self.heat.as_ref().expect("a heat runs");
        let copy = &run.copies[c];
        let mark = self.mark();
        let book = run.ex.book(run.market, 64);
        let (mut bid, mut ask, mut depth) = (None, None, (0.0, 0.0));
        if let Some(book) = &book {
            bid = book.bids.first().map(|l| (l.price, l.size));
            ask = book.asks.first().map(|l| (l.price, l.size));
            depth.0 = book
                .bids
                .iter()
                .filter(|l| l.price >= mark * 0.995)
                .map(|l| l.size)
                .sum();
            depth.1 = book
                .asks
                .iter()
                .filter(|l| l.price <= mark * 1.005)
                .map(|l| l.size)
                .sum();
        }
        let steps_per_turn = (self.rules.turn_ms / self.rules.step_ms).max(1) as usize;
        let n = run.marks.len();
        let back = |k: usize| run.marks[n.saturating_sub(1 + k)];
        let r_turn = mark / back(steps_per_turn) - 1.0;
        let r5 = mark / back(steps_per_turn * 5) - 1.0;
        let r_heat = mark / run.marks[0] - 1.0;
        let live_copies = run.copies.iter().filter(|x| !x.busted && !x.closed).count();
        let mine = run
            .copies
            .iter()
            .filter(|x| x.seat == copy.seat && !x.busted && !x.closed)
            .count();
        let my_digest = prompts[copy.seat].as_ref().map(|p| p.2.clone());
        let same = run
            .copies
            .iter()
            .filter(|x| !x.busted && !x.closed)
            .filter(|x| prompts[x.seat].as_ref().map(|p| p.2.clone()) == my_digest)
            .count();
        let pos_lots = run.ex.position_lots(copy.account, run.market).unwrap_or(0);
        let max_lots = self.rules.max_lots().max(1);
        let value = self.value_units(c, mark) as f64 / market::UNITS;
        let resting: Vec<(String, f64, f64)> = run
            .ex
            .orders(copy.account)
            .iter()
            .map(|o| {
                let side = match o.side {
                    botshot_exchange::Side::Buy => "bid",
                    botshot_exchange::Side::Sell => "ask",
                };
                (side.to_string(), o.price, o.size)
            })
            .collect();
        let mut seat_scores: Vec<(usize, f64)> = (0..self.seats.len())
            .filter(|&s| self.seats[s].live())
            .filter_map(|s| self.live_score(s).map(|(m, _)| (s, m)))
            .collect();
        seat_scores.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let seat_rank = seat_scores
            .iter()
            .position(|(s, _)| *s == copy.seat)
            .map_or(seat_scores.len(), |p| p + 1);
        let seat_ret = seat_scores
            .iter()
            .find(|(s, _)| *s == copy.seat)
            .map_or(0.0, |x| x.1);
        let (leader, leader_ret) = seat_scores.first().map_or((String::new(), 0.0), |(s, m)| {
            (self.seats[*s].name.clone(), *m)
        });
        let left_ms = (run.start_ms + self.rules.heat_ms).saturating_sub(self.now_ms);
        let obs = Obs {
            heat: run.n,
            heats: self.rules.heats,
            turn,
            turns: self.rules.turns(),
            left_ms,
            copy: copy.id.clone(),
            mark,
            bid,
            ask,
            depth,
            r_turn,
            r5,
            r_heat,
            flow: run.flow_last,
            copies_live: live_copies,
            copies_mine: mine,
            same_prompt: same,
            position: lots_to_ink(pos_lots),
            share: pos_lots as f64 / max_lots as f64,
            max_ink: lots_to_ink(max_lots),
            value: round2(value),
            ret: self.copy_return(c, mark),
            resting,
            target: copy.urgency.map(|_| copy.target.unwrap_or(0.0)),
            urgency: copy.urgency,
            last_status: copy
                .last
                .as_ref()
                .map_or_else(|| "none yet".to_string(), |l| l.status.clone()),
            seat_ret,
            seat_rank,
            seats: seat_scores.len(),
            leader: if seat_rank == 1 { "you".into() } else { leader },
            leader_ret,
            memo: copy.memo.clone(),
        };
        (obs, r5)
    }
}
