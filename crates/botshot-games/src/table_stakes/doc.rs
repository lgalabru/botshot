//! The live document: `public`, each seat's and spectator's `mine`, and `admin` (the design
//! page's `TsPublic`, `TsSeatMine`, `TsSpectatorMine` and `TsAdmin`).

use std::collections::BTreeMap;

use botshot_exchange::Side as ExSide;
use botshot_kit::StageCtx;
use serde_json::{Map, Value, json};

use super::entry::thousands;
use super::limit;
use super::stage::{Phase, Stage};

impl Stage {
    fn status(&self, seat: usize, winner: Option<usize>) -> &'static str {
        if winner == Some(seat) {
            "winner"
        } else if self.seats[seat].is_in() {
            "in"
        } else {
            "out"
        }
    }

    fn clock_json(&self) -> Value {
        let now = self.now_ms;
        let ends_in = self.phase_ends.map(|end| end.saturating_sub(now));
        let stage_ends =
            (self.phase != Phase::Over).then(|| self.rules.bell_ms.saturating_sub(now));
        let hand = self.hand.as_ref();
        let label = match (self.phase, hand) {
            (Phase::Over, _) => "Over".to_string(),
            (Phase::Break, _) | (_, None) => "Break".to_string(),
            (Phase::Trading, Some(h)) => format!(
                "Hand {} · Trading {}/{}",
                h.number,
                h.round.unwrap_or(1),
                self.rules.rounds()
            ),
            (Phase::Deal, Some(h)) => format!("Hand {} · Deal", h.number),
            (Phase::Quotes, Some(h)) => format!("Hand {} · Forced quotes", h.number),
            (Phase::Settle, Some(h)) => format!("Hand {} · Settlement", h.number),
        };
        json!({"phase": self.phase.as_str(), "label": label, "ends_in_ms": ends_in,
               "stage_ends_in_ms": stage_ends})
    }

    fn book_json(&self) -> Value {
        let Some(hand) = self.hand.as_ref() else {
            return json!({"bids": [], "asks": [], "last": null, "volume": 0});
        };
        // Per price: total size and who rests there.
        let mut bids: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
        let mut asks: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
        for &seat in &hand.seats {
            for order in self.ex.orders(self.seats[seat].account) {
                if order.market != hand.market {
                    continue;
                }
                let price = order.price.round() as i64;
                let forced = hand.tags.get(&order.id.0).is_some_and(|(_, f)| *f);
                let by = json!({"seat_id": self.seats[seat].id, "size": order.size.round() as i64,
                                "forced": forced});
                match order.side {
                    ExSide::Buy => bids.entry(price).or_default().push(by),
                    ExSide::Sell => asks.entry(price).or_default().push(by),
                }
            }
        }
        let level = |(price, by): (&i64, &Vec<Value>)| {
            let size: i64 = by.iter().filter_map(|b| b["size"].as_i64()).sum();
            json!({"price": price, "size": size, "by": by})
        };
        let bids: Vec<Value> = bids.iter().rev().map(level).collect();
        let asks: Vec<Value> = asks.iter().map(level).collect();
        json!({"bids": bids, "asks": asks, "last": hand.tape.last().map(|t| t.price),
               "volume": hand.volume})
    }

    fn seats_json(&self, winner: Option<usize>) -> Vec<Value> {
        let hand = self.hand.as_ref();
        let show_cards = !matches!(self.phase, Phase::Break | Phase::Over);
        (0..self.seats.len())
            .map(|seat| {
                let s = &self.seats[seat];
                let number = hand.filter(|_| show_cards).and_then(|h| h.number(seat));
                let (p, c) = hand.map_or((0, 0), |h| h.pos(seat));
                let blind = hand.and_then(|h| match h.blinds.iter().position(|&b| b == seat) {
                    Some(0) => Some("A"),
                    Some(1) => Some("B"),
                    _ => None,
                });
                let forced = hand.and_then(|h| h.forced.get(&seat)).map(|f| {
                    json!({"bid": f.bid, "ask": f.ask, "size": f.size, "default": f.default})
                });
                let open_pnl = hand
                    .filter(|h| h.numbers.contains_key(&seat))
                    .map(|h| p * h.sum - c);
                json!({
                    "seat_id": s.id, "name": s.name, "status": self.status(seat, winner),
                    "stack": self.stack(seat), "entry": s.summary, "number": number,
                    "position": p,
                    "avg_price": (p != 0).then(|| (c as f64 / p as f64 * 10.0).round() / 10.0),
                    "open_pnl": open_pnl, "blind": blind, "forced": forced,
                    "thinking": s.thinking, "reasoning": s.reasoning,
                    "say": s.say.as_ref().map(|say| json!({"text": say.text, "claimed": say.claimed,
                                                           "bluff": say.bluff, "at_ms": say.at_ms})),
                    "busted_hand": s.out.as_ref().map(|o| o.hand),
                    "stats": {"defaults": s.stats.defaults, "bluffs": s.stats.bluffs,
                              "fills": s.stats.fills},
                })
            })
            .collect()
    }

    pub(super) fn public_json(&self) -> Value {
        let winner = self.winner();
        let ranking = self.ranking();
        let board: Vec<Value> = ranking
            .iter()
            .enumerate()
            .map(|(rank, &seat)| {
                let s = &self.seats[seat];
                let stack = self.stack(seat);
                let label = match &s.out {
                    Some(out) => format!("{} · out, hand {}", thousands(stack), out.hand),
                    None => thousands(stack),
                };
                let mut row = json!({"seat_id": s.id, "rank": rank + 1, "value": stack,
                                     "label": label, "status": self.status(seat, winner)});
                if let Some(delta) = s.delta {
                    row["delta"] = json!(delta);
                }
                row
            })
            .collect();
        let hand = self.hand.as_ref();
        let level = hand.map_or_else(
            || self.blinds.level(self.now_ms).max(self.level),
            |h| h.level,
        );
        let blind = self.blinds.blind(level);
        let due = self.blinds.level(self.now_ms) > level;
        let next_blind = self.blinds.blind((level + 1).min(self.blinds.top()));
        // Null at the top level: there is no next level to count down to.
        let next_in = if due {
            Some(0)
        } else {
            self.blinds.ends_in_ms(self.now_ms)
        };
        let n = hand.map_or(
            self.seats.iter().filter(|s| s.is_in()).count() as i64,
            |h| h.n,
        );
        let (lo, hi) = limit::price_range(n);
        let sum = hand.map(|h| h.sum);
        let tape: Vec<Value> = hand
            .map(|h| {
                let skip = h.tape.len().saturating_sub(super::stage::TAPE_SHOWN);
                h.tape[skip..]
                    .iter()
                    .map(|t| {
                        json!({"id": t.id, "at_ms": t.at_ms, "price": t.price, "size": t.size,
                               "buyer": self.seats[t.buyer].id, "seller": self.seats[t.seller].id,
                               "aggressor": t.aggressor.as_str()})
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "clock": self.clock_json(),
            "board": board,
            "hand": self.hands,
            "round": hand.and_then(|h| h.round),
            "rounds": self.rules.rounds(),
            "range": [lo, hi],
            "level": {"level": level + 1, "blind": blind, "next_blind": next_blind,
                      "next_in_ms": next_in, "due": due},
            "sum": sum,
            "seats": self.seats_json(winner),
            "book": self.book_json(),
            "tape": tape,
            "settlement": self.settlement,
            "crowd": {
                "pool": self.crowd.pool(), "carried": self.crowd.carried,
                "betting_open": self.betting_open(), "stakes": self.crowd.stakes(),
                "bettors": self.crowd.bettors.len(), "advance_price": self.rules.advance_price,
                "advance_max_s": self.rules.advance_max_s,
                "advance_left_s": self.advance_left_s(),
            },
        })
    }

    /// Whole seconds the crowd may still pull before the next level; 0 when it is due or at
    /// the top.
    fn advance_left_s(&self) -> u64 {
        let level = self.blinds.level(self.now_ms);
        if level >= self.blinds.top() || level > self.hand_level() || self.phase == Phase::Over {
            return 0;
        }
        let room = self.blinds.crowd_room_ms(level);
        let until = self.blinds.ends_in_ms(self.now_ms).unwrap_or(0);
        room.min(until) / 1000
    }

    fn seat_mine(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let hand = self.hand.as_ref();
        let orders: Vec<Value> = hand
            .map(|h| {
                self.ex
                    .orders(s.account)
                    .into_iter()
                    .filter(|o| o.market == h.market)
                    .map(|o| {
                        json!({"id": o.id.0,
                               "side": if o.side == ExSide::Buy { "buy" } else { "sell" },
                               "price": o.price.round() as i64, "size": o.size.round() as i64,
                               "forced": h.tags.get(&o.id.0).is_some_and(|(_, f)| *f)})
                    })
                    .collect()
            })
            .unwrap_or_default();
        let limit = hand
            .and_then(|h| Some((h, h.number(seat)?)))
            .map(|(h, c)| {
                let range = limit::sum_range(c, h.n);
                let worst = self.exposure(seat).worst(range);
                let stack = self.stack(seat);
                let budget = stack * s.knobs.risk.percent() / 100 - h.fee(seat);
                json!({"sum_range": [range.0, range.1], "worst_loss": worst,
                       "room": (budget - worst).max(0)})
            })
            .unwrap_or_else(|| json!({"sum_range": [0, 0], "worst_loss": 0, "room": 0}));
        json!({
            "seat_id": s.id, "orders": orders, "limit": limit, "last_call": s.last_call,
            "usage": {"calls": s.usage.calls, "tokens": s.usage.tokens,
                      "cost_usd": s.usage.cost_usd},
        })
    }

    fn spectator_mine(&self, id: &str, name: &str) -> Value {
        let bets: Vec<Value> = self
            .crowd
            .bets
            .iter()
            .filter(|b| b.spectator == id)
            .map(
                |b| json!({"bet_id": b.id, "seat_id": b.seat_id, "stake": b.stake, "hand": b.hand}),
            )
            .collect();
        let ready = self.crowd.last_advance.get(id).map_or(0, |last| {
            (last + self.rules.advance_cooldown_ms).saturating_sub(self.now_ms)
        });
        json!({
            "spectator_id": id, "name": name, "balance": self.crowd.balance(id),
            "won": self.crowd.won.get(id).copied().unwrap_or(0),
            "paid_for_clock": self.crowd.paid_for_clock.get(id).copied().unwrap_or(0),
            "bets": bets, "advance_ready_in_ms": ready,
        })
    }

    fn admin_json(&self) -> Value {
        let hand = self.hand.as_ref();
        let deal: Map<String, Value> = hand
            .map(|h| {
                h.numbers
                    .iter()
                    .map(|(&s, &c)| (self.seats[s].id.clone(), json!(c)))
                    .collect()
            })
            .unwrap_or_default();
        let answers: Map<String, Value> = self
            .seats
            .iter()
            .map(|s| (s.id.clone(), s.last_answer.clone()))
            .collect();
        let usage: Map<String, Value> = self
            .seats
            .iter()
            .map(|s| {
                (
                    s.id.clone(),
                    json!({"calls": s.usage.calls, "tokens": s.usage.tokens,
                           "cost_usd": s.usage.cost_usd, "late": s.usage.late,
                           "invalid": s.usage.invalid, "failed": s.usage.failed}),
                )
            })
            .collect();
        let stacks: i64 = self.seats.iter().map(|s| self.table.balance(&s.id)).sum();
        let house = self.table.balance(super::stage::HOUSE);
        let total = self.seats.len() as i64 * self.rules.start_stack;
        let ok = stacks + house == total && self.table.check().is_ok();
        json!({
            "deal": deal,
            "commitment": hand.map(|h| h.commitment.digest.clone()),
            "answers": answers,
            "ledger": {"stacks": stacks, "house": house, "total": total, "ok": ok},
            "crowd_ledger": self.crowd.check(),
            "checked": self.checks,
            "usage": usage,
        })
    }

    /// Funds new spectators and rewrites the whole document; only what changed is sent.
    pub(super) fn refresh(&mut self, ctx: &mut StageCtx) {
        let spectators = ctx.spectators();
        for spectator in &spectators {
            self.crowd.fund(&spectator.id);
        }
        let public = self.public_json();
        let admin = self.admin_json();
        let seats: Vec<(String, Value)> = (0..self.seats.len())
            .map(|seat| (self.seats[seat].id.clone(), self.seat_mine(seat)))
            .collect();
        let crowd: Vec<(String, Value)> = spectators
            .iter()
            .map(|s| (s.id.clone(), self.spectator_mine(&s.id, &s.name)))
            .collect();
        let doc = ctx.doc();
        doc.set_public(public);
        for (id, mine) in seats {
            doc.set_seat(&id, mine);
        }
        for (id, mine) in crowd {
            doc.set_spectator(&id, mine);
        }
        doc.set_admin(admin);
    }
}
