//! The live document: `public`, each seat's and spectator's `mine`, and `admin` (the design
//! page's `PitPublic`, `PitSeatMine`, `PitSpectatorMine` and `PitAdmin`).

use botshot_kit::StageCtx;
use serde_json::{Map, Value, json};

use super::deal::{self, COLORS, KINDS, plan_json};
use super::stage::{Phase, ROOM_SHOWN, Stage, claims_json};

impl Stage {
    fn status(&self, seat: usize) -> &'static str {
        if self.seats[seat].disqualified.is_some() || self.seats[seat].book.is_none() {
            "out"
        } else if self.revealed && self.winner == Some(seat) {
            "winner"
        } else {
            "in"
        }
    }

    fn clock_json(&self) -> Value {
        let now = self.now_ms;
        let r = &self.rules;
        let ends_in = self.phase_ends.map(|end| end.saturating_sub(now));
        let phase_left = ends_in.unwrap_or(0);
        let stage_ends = match self.phase {
            Phase::Deal => Some(phase_left + r.trading_ms() + r.reveal_ms),
            Phase::Trading => {
                let after = r.beats.saturating_sub(self.beat.unwrap_or(1)) as u64 * r.beat_ms;
                Some(phase_left + after + r.reveal_ms)
            }
            Phase::Reveal => Some(phase_left),
            Phase::Over => None,
        };
        let label = match self.phase {
            Phase::Deal => format!("Round {}/{} · Deal", self.round, r.rounds),
            Phase::Trading => format!(
                "Round {}/{} · Beat {}/{}",
                self.round,
                r.rounds,
                self.beat.unwrap_or(1),
                r.beats
            ),
            Phase::Reveal => format!("Round {}/{} · Reveal", self.round, r.rounds),
            Phase::Over => format!("Round {}/{} · Over", self.round, r.rounds),
        };
        json!({"phase": self.phase.as_str(), "label": label, "ends_in_ms": ends_in,
               "stage_ends_in_ms": stage_ends})
    }

    fn seats_json(&self) -> Vec<Value> {
        let book = self.book.as_ref();
        (0..self.seats.len())
            .map(|seat| {
                let s = &self.seats[seat];
                let b = s.book;
                let get = |f: &dyn Fn(&super::book::Book, usize) -> deal::Bag| match (book, b) {
                    (Some(book), Some(b)) => f(book, b),
                    _ => deal::Bag::new(),
                };
                let bag = get(&|bk, b| bk.bag(b));
                let target = get(&|bk, b| bk.targets[b].clone());
                let p = self.points(seat);
                json!({
                    "seat_id": s.id, "name": s.name, "entry": s.summary,
                    "status": self.status(seat),
                    "bag": bag, "target": target, "missing": get(&|bk, b| bk.missing(b)),
                    "spares": get(&|bk, b| bk.spares(b)),
                    "filled": deal::filled(&bag, &target), "of": self.rules.shape.bag_units,
                    "done_beat": self.done_beat(seat), "idle": self.is_idle(seat),
                    "thinking": s.thinking, "silent": s.silent, "thought": s.thought,
                    "points": {"gained": p.gained, "supplied": p.supplied, "done": p.done,
                               "early": p.early, "round": p.round(),
                               "match": s.carry.match_points + p.round()},
                    "last_line": s.last_line,
                    "stats": {"offers": s.stats.offers, "deals": s.stats.deals,
                              "claims": s.stats.claims, "bluffs": s.stats.bluffs,
                              "refused": s.stats.refused},
                })
            })
            .collect()
    }

    fn offers_json(&self) -> Vec<Value> {
        let Some(book) = &self.book else {
            return Vec::new();
        };
        let id = |ix: usize| self.seats[self.dealt[ix]].id.clone();
        book.open_offers()
            .map(|o| {
                json!({"id": o.id, "beat": o.beat, "from": id(o.from), "to": o.to.map(id),
                       "give": o.give, "get": o.get, "reply_to": o.reply_to,
                       "expires_beat": o.expires_beat})
            })
            .collect()
    }

    fn deals_json(&self) -> Vec<Value> {
        let Some(book) = &self.book else {
            return Vec::new();
        };
        let id = |ix: usize| self.seats[self.dealt[ix]].id.clone();
        book.deals
            .iter()
            .map(|d| {
                json!({"id": d.id, "offer_id": d.offer_id, "beat": d.beat,
                       "at_ms": self.deal_times.get(&d.id).copied().unwrap_or(0),
                       "maker": id(d.maker), "taker": id(d.taker), "gave": d.gave,
                       "got": d.got, "supplied": d.supplied,
                       "done": d.done.iter().map(|&x| id(x)).collect::<Vec<_>>()})
            })
            .collect()
    }

    fn room_json(&self) -> Vec<Value> {
        let skip = self.room.len().saturating_sub(ROOM_SHOWN);
        self.room[skip..]
            .iter()
            .map(|l| {
                json!({"id": l.id, "at_ms": l.at_ms, "beat": l.beat,
                       "by": if l.crowd { "crowd" } else { "seat" }, "from": l.from,
                       "name": l.name, "text": if l.struck { "" } else { l.text.as_str() },
                       "claims": claims_json(&l.claims), "bluff": l.bluff(),
                       "order_like": l.order_like, "paid": l.paid, "struck": l.struck})
            })
            .collect()
    }

    pub(super) fn public_json(&self) -> Value {
        let board: Vec<Value> = self
            .match_ranking()
            .iter()
            .enumerate()
            .map(|(rank, &seat)| {
                let r = self.match_rank(seat);
                json!({"seat_id": self.seats[seat].id, "rank": rank + 1, "value": r.points,
                       "label": r.points.to_string(), "delta": self.points(seat).round(),
                       "status": self.status(seat)})
            })
            .collect();
        let supply = self
            .book
            .as_ref()
            .map(|b| b.supply.clone())
            .unwrap_or_default();
        let kinds: Vec<Value> = self
            .kinds
            .iter()
            .map(|k| {
                let i = KINDS.iter().position(|x| x == k).unwrap_or(0);
                let mut label = k.clone();
                label[..1].make_ascii_uppercase();
                json!({"id": k, "label": label, "color": COLORS[i],
                       "supply": deal::count(&supply, k)})
            })
            .collect();
        let solution = (self.revealed).then(|| plan_json(&self.plan, &self.ids()));
        json!({
            "clock": self.clock_json(),
            "board": board,
            "round": self.round, "rounds": self.rules.rounds,
            "beat": self.beat, "beats": self.rules.beats,
            "commitment": self.commitment.as_ref().map_or(String::new(), |c| c.0.digest.clone()),
            // Null until the solution is shown: the check means nothing before the opening.
            "seal_checked": if self.revealed { self.seal_holds() } else { None },
            "kinds": kinds,
            "seats": self.seats_json(),
            "offers": self.offers_json(),
            "deals": self.deals_json(),
            "room": self.room_json(),
            "solution": solution,
            "crowd": {
                "spectators": self.crowd.funded.len(), "price": self.post_price(),
                "posts": self.crowd.posts_this_round, "pot": self.crowd.pot(),
                "carried": self.crowd.carried_in, "posting_open": self.posting_open(),
                "backing_open": self.backing_open(), "stakes": self.crowd.stakes(),
                "posts_left_this_beat": if self.posting_open() {
                    self.rules.crowd_per_beat.saturating_sub(self.crowd_posts_beat)
                } else { 0 },
            },
        })
    }

    /// Seat ids in book order.
    fn ids(&self) -> Vec<String> {
        self.dealt
            .iter()
            .map(|&s| self.seats[s].id.clone())
            .collect()
    }

    fn seat_mine(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        json!({
            "seat_id": s.id,
            "results": s.results.iter().map(|r| json!({"offer_id": r.offer_id,
                "action": r.action, "code": r.code})).collect::<Vec<_>>(),
            "last_call": s.last_call,
            "usage": {"calls": s.usage.calls, "tokens": s.usage.tokens,
                      "cost_usd": s.usage.cost_usd},
        })
    }

    fn spectator_mine(&self, id: &str, name: &str) -> Value {
        let fan = self.crowd.fans.get(id).cloned().unwrap_or_default();
        let ready = fan.last_post_ms.map_or(0, |last| {
            (last + self.rules.post_cooldown_ms).saturating_sub(self.now_ms)
        });
        let backs: Vec<Value> = self
            .crowd
            .backs
            .iter()
            .filter(|b| b.spectator == id)
            .map(|b| {
                json!({"back_id": b.id, "round": b.round, "seat_id": b.seat_id,
                            "stake": b.stake})
            })
            .collect();
        json!({
            "spectator_id": id, "name": name, "balance": self.crowd.balance(id),
            "posts": fan.posts, "paid": fan.paid, "won": fan.won,
            "next_price": self.post_price(), "post_ready_in_ms": ready, "backs": backs,
        })
    }

    fn admin_json(&self) -> Value {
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
                           "invalid": s.usage.invalid, "repaired": s.usage.repaired}),
                )
            })
            .collect();
        let (kinds, ok) = match &self.book {
            Some(book) => {
                let totals = book.totals();
                let kinds: Map<String, Value> = self
                    .kinds
                    .iter()
                    .map(|k| {
                        (
                            k.clone(),
                            json!({"total": deal::count(&totals, k),
                                   "expected": deal::count(&book.supply, k)}),
                        )
                    })
                    .collect();
                (kinds, book.conserved())
            }
            None => (Map::new(), true),
        };
        let crowd = self.crowd.check();
        json!({
            "plan": plan_json(&self.plan, &self.ids()),
            "answers": answers,
            "ledger": {"kinds": kinds, "ok": ok},
            "crowd_ledger": crowd,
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
            .map(|s| {
                (
                    s.id.clone(),
                    self.spectator_mine(&s.id, &super::stage::display_name(&s.name)),
                )
            })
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
