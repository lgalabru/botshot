//! The live document (`docs/games/pick-off.md`, section 7): what everyone sees, a seat's and a
//! spectator's own part, and the organizer's.

use std::collections::{BTreeMap, BTreeSet};

use botshot_exchange::Side;
use botshot_kit::StageCtx;
use serde_json::{Value, json};

use super::market::{Phase, TakerKind, UNITS, credits, price, round2, signed_credits};
use super::results;
use super::schedule::side_word;
use super::stage::Stage;

/// Levels a side of the book shows; trades on the tape; people on the crowd board.
const BOOK_LEVELS: usize = 8;
const TAPE: usize = 40;
const TOP: usize = 10;
/// The look-back of the board's `delta`, `drain_60` and the crowd's `net_10s`.
const DELTA_MS: u64 = 60_000;
const NET_MS: u64 = 10_000;
const FLOW_STEPS: u64 = 20;

impl Stage {
    pub(super) fn public(&mut self, ctx: &mut StageCtx) -> Value {
        let order = self.ranking(ctx);
        let e = &self.e;
        let rules = &e.rules;
        let phase = self.phase();
        let now = self.now_ms;
        let (label, ends) = match phase {
            Phase::Warmup => ("Warm-up", Some(rules.warmup_ms.saturating_sub(now))),
            Phase::Trading => ("Trading", Some(rules.duration_ms.saturating_sub(now))),
            Phase::Over => ("Closed", None),
        };
        let stage_ends = (phase != Phase::Over).then(|| rules.duration_ms.saturating_sub(now));
        let mut rank = vec![0usize; e.makers.len()];
        for (place, &i) in order.iter().enumerate() {
            rank[i] = place + 1;
        }
        let status = |i: usize| {
            if e.makers[i].out {
                "out"
            } else if phase == Phase::Over && rank[i] == 1 {
                "winner"
            } else {
                "in"
            }
        };
        let delta_steps = rules.steps(DELTA_MS) as usize;
        let board: Vec<Value> = order
            .iter()
            .map(|&i| {
                let score = e.score(i);
                let delta = self.drain_of(i, delta_steps);
                json!({"seat_id": e.makers[i].seat_id, "rank": rank[i], "value": credits(score),
                       "label": signed_credits(credits(score)), "delta": credits(delta),
                       "status": status(i)})
            })
            .collect();

        let (bid, ask) = e.touch();
        let mut levels: BTreeMap<(bool, i64), Vec<(String, i64)>> = BTreeMap::new();
        for maker in &e.makers {
            for order in e.ex.orders(maker.account) {
                let key = (
                    order.side == Side::Buy,
                    (order.price * 100.0).round() as i64,
                );
                levels
                    .entry(key)
                    .or_default()
                    .push((maker.seat_id.clone(), order.size.round() as i64));
            }
        }
        let level = |(key, by): (&(bool, i64), &Vec<(String, i64)>)| {
            json!({"price": price(key.1), "size": by.iter().map(|b| b.1).sum::<i64>(),
                   "by": by.iter().map(|(s, n)| json!({"seat_id": s, "size": n}))
                       .collect::<Vec<_>>()})
        };
        let bids: Vec<Value> = levels
            .iter()
            .filter(|(k, _)| k.0)
            .rev()
            .take(BOOK_LEVELS)
            .map(level)
            .collect();
        let asks: Vec<Value> = levels
            .iter()
            .filter(|(k, _)| !k.0)
            .take(BOOK_LEVELS)
            .map(level)
            .collect();

        let k = e.step;
        let recent = e.fills_in(k.saturating_sub(FLOW_STEPS - 1), k);
        let mut market_gross = 0i64;
        let mut flows: Vec<(i64, i64, BTreeMap<usize, i64>)> =
            vec![(0, 0, BTreeMap::new()); e.makers.len()];
        for fill in recent {
            let f = &mut flows[fill.maker];
            f.0 += if fill.taker_buys {
                fill.size
            } else {
                -fill.size
            };
            f.1 += fill.size;
            *f.2.entry(fill.taker).or_insert(0) += fill.size;
            market_gross += fill.size;
        }
        let seats: Vec<Value> = self
            .seats
            .iter()
            .enumerate()
            .map(|(i, seat)| {
                let m = &e.makers[i];
                let resting = e.ex.orders(m.account);
                let side = |s: Side| {
                    resting
                        .iter()
                        .find(|o| o.side == s)
                        .map(|o| json!({"price": o.price, "size": o.size.round() as i64}))
                };
                let (rb, ra) = (
                    resting.iter().find(|o| o.side == Side::Buy),
                    resting.iter().find(|o| o.side == Side::Sell),
                );
                let width = match (rb, ra) {
                    (Some(b), Some(a)) => Some(((a.price - b.price) * 100.0).round() as i64),
                    _ => None,
                };
                let (signed, gross, by) = &flows[i];
                let conc: f64 = if *gross > 0 {
                    by.values()
                        .map(|l| (*l as f64 / *gross as f64).powi(2))
                        .sum()
                } else {
                    0.0
                };
                let onesided = if *gross > 0 {
                    signed.abs() as f64 / *gross as f64
                } else {
                    0.0
                };
                let share = if market_gross > 0 {
                    *gross as f64 / market_gross as f64
                } else {
                    0.0
                };
                let full = m.posted.full.map(|s| if s == Side::Buy { "bid" } else { "ask" });
                json!({
                    "seat_id": seat.seat_id, "name": seat.name, "entry": seat.entry,
                    "model_bytes": seat.bytes, "digest": seat.digest.chars().take(12).collect::<String>(),
                    "rank": rank[i], "status": status(i),
                    "score": credits(e.score(i)), "profit": credits(e.profit(i)),
                    "bonus": credits(m.bonus), "inventory": e.position(m.account),
                    "bid": side(Side::Buy), "ask": side(Side::Sell), "width_ticks": width,
                    "clamped": m.posted.clamped, "full": full, "low_cash": m.posted.low_cash,
                    "flow_20": {"signed": signed, "gross": gross, "onesided": round2(onesided),
                                "conc": round2(conc)},
                    "share_20": round2(share),
                    "picked_off": {"lots": m.picked_lots, "loss": credits(m.picked_loss)},
                    "drain_60": credits(self.drain_of(i, delta_steps)),
                    "faults": m.faults.json(), "dark": m.dark,
                })
            })
            .collect();

        let tip = e.tip_now.as_ref().map(|t| {
            json!({"id": t.jump.id, "tipped": t.drawn.len(), "pool": t.pool.len(),
                   "jump_in_ms": e.step_ms(t.jump.step).saturating_sub(now)})
        });
        let last_jump = e.jumps_done.last().map(|j| {
            let names: Vec<String> = j
                .tipped
                .iter()
                .filter_map(|a| e.taker_index(a))
                .filter(|&t| e.takers[t].kind == TakerKind::Spectator)
                .map(|t| e.takers[t].name.clone())
                .collect();
            let backfill = j.tipped.len() - names.len();
            json!({"id": j.id, "at_ms": j.at_ms, "from": price(j.from), "to": price(j.to),
                   "pct": round2(j.pct), "tipped_names": names, "tipped_backfill": backfill,
                   "tipped_take": credits(j.tipped_take),
                   "picked_off": j.picked.iter().map(|(i, lots, loss)| json!({
                       "seat_id": e.makers[*i].seat_id, "lots": lots, "loss": credits(*loss)}))
                       .collect::<Vec<_>>()})
        });
        let counted = e.window_counted();
        let window_pool = if e.window == 0 {
            0.0
        } else {
            let steps = e.window_end() + 1 - e.window_first;
            credits(
                i128::from(rules.flow_pool) * UNITS * i128::from(steps as i64)
                    / i128::from(rules.window_steps() as i64)
                    + e.carry,
            )
        };
        let bonus = json!({
            "window": e.window,
            "ends_in_ms": e.step_ms(e.window_end()).saturating_sub(now),
            "pool": window_pool,
            "counted": e.makers.iter().zip(&counted)
                .map(|(m, c)| (m.seat_id.clone(), json!(c)))
                .collect::<serde_json::Map<_, _>>(),
        });
        let people = results::people(e);
        let net_from = e.step.saturating_sub(rules.steps(NET_MS));
        let net: i64 = e
            .fills_in(net_from + 1, e.step)
            .iter()
            .map(|f| if f.taker_buys { f.size } else { -f.size })
            .sum();
        let crowd = json!({
            "joined": ctx.spectators().len(),
            "active": e.active_people(now),
            "backfill_on": e.backfill_on,
            "net_10s": net,
            "top": people.iter().take(TOP).enumerate().map(|(n, p)| p.row_at(n + 1))
                .collect::<Vec<_>>(),
        });
        let tape: Vec<Value> = e
            .fills
            .iter()
            .rev()
            .take(TAPE)
            .rev()
            .map(|f| {
                let taker = &e.takers[f.taker];
                let (kind, name) = match taker.kind {
                    TakerKind::Spectator => ("crowd", Some(taker.name.clone())),
                    TakerKind::Backfill => ("backfill", None),
                };
                json!({"id": f.seq, "at_ms": f.at_ms, "seat_id": e.makers[f.maker].seat_id,
                       "side": if f.taker_buys { "buy" } else { "sell" }, "price": price(f.price),
                       "size": f.size, "taker": kind, "name": name})
            })
            .collect();
        json!({
            "clock": {"phase": phase.as_str(), "label": label, "ends_in_ms": ends,
                      "stage_ends_in_ms": stage_ends},
            "board": board,
            "step": e.step,
            "market": {"ref": price(e.now_ref()), "bid": bid.map(price), "ask": ask.map(price),
                       "volume": e.volume, "counted": e.counted_lots},
            "book": {"bids": bids, "asks": asks},
            "seats": seats,
            "tip": tip,
            "last_jump": last_jump,
            "bonus": bonus,
            "crowd": crowd,
            "tape": tape,
        })
    }

    /// A maker's profit change over the last `steps` steps.
    fn drain_of(&self, i: usize, steps: usize) -> i128 {
        let hist = &self.e.makers[i].profit_hist;
        match (hist.back(), hist.len()) {
            (Some(now), n) if n > 0 => now - hist[n.saturating_sub(steps + 1)],
            _ => 0,
        }
    }

    pub(super) fn seat_mine(&self, i: usize) -> Value {
        let m = &self.e.makers[i];
        let last = m.last.as_ref().map(|c| {
            json!({"observation": c.observation, "action": c.action, "status": c.status,
                   "micros": c.micros})
        });
        json!({
            "last": last,
            "quote": {"d_bid": m.posted.d_bid, "d_ask": m.posted.d_ask,
                      "bid_size": m.posted.bid.map_or(0, |b| b.1),
                      "ask_size": m.posted.ask.map_or(0, |a| a.1),
                      "clamped": m.posted.clamped},
        })
    }

    /// One spectator's part. `places` is each ranked taker's place on the people's board, and
    /// `of` how many are on it: worked out once for every spectator in a publish, since a big
    /// crowd would otherwise rank the whole crowd once per person.
    pub(super) fn spectator_mine(
        &self,
        t: usize,
        places: &BTreeMap<usize, usize>,
        of: usize,
    ) -> Value {
        let e = &self.e;
        let rules = &e.rules;
        let taker = &e.takers[t];
        let (cash, position, avg) = match taker.account {
            Some(account) => {
                let view = e.ex.account(account);
                let avg = view
                    .as_ref()
                    .and_then(|v| v.positions.first())
                    .and_then(|p| p.avg_entry)
                    .map(round2);
                (
                    e.ex.cash(account).map_or(rules.crowd_start as f64, round2),
                    e.position(account),
                    avg,
                )
            }
            None => (rules.crowd_start as f64, 0, None),
        };
        let place = places.get(&t).copied();
        let (bid, ask) = e.touch();
        let open = self.phase() == Phase::Trading && !taker.kicked;
        let cap = rules.crowd_max_position;
        let max_buy = if open {
            (cap - position).clamp(0, rules.crowd_max_order)
        } else {
            0
        };
        let max_sell = if open {
            (cap + position).clamp(0, rules.crowd_max_order)
        } else {
            0
        };
        let tip = taker.tip.map(|h| {
            json!({"id": h.jump, "direction": if h.up { "up" } else { "down" },
                   "size_band": h.band,
                   "jump_in_ms": e.step_ms(h.jump_step).saturating_sub(self.now_ms)})
        });
        let last = taker.last.as_ref().map(|l| {
            json!({"order_id": l.order_id, "side": side_word(l.side), "filled": l.filled,
                   "avg_price": l.avg_price.map(round2)})
        });
        json!({
            "spectator_id": taker.id, "name": taker.name, "cash": cash, "position": position,
            "avg_price": avg, "extracted": credits(e.extracted(t)),
            "rank": place.map(|p| p + 1), "of": of, "trades": taker.trades,
            "cooldown_ms": taker.ready_ms.saturating_sub(self.now_ms),
            "max_buy": max_buy, "max_sell": max_sell,
            "buy_at": ask.map(price), "sell_at": bid.map(price),
            "tip": tip, "tips": taker.tips.len(), "kicked": taker.kicked, "last": last,
        })
    }

    pub(super) fn admin(&self) -> Value {
        let e = &self.e;
        let jumps: Vec<Value> = e
            .schedule
            .jumps
            .iter()
            .map(|j| json!({"id": j.id, "step": j.step, "pct": round2(j.pct())}))
            .collect();
        let herds: Vec<Value> = e
            .schedule
            .herds
            .iter()
            .map(|h| json!({"step": h.step, "steps": h.steps, "side": side_word(h.side)}))
            .collect();
        let next = e
            .schedule
            .jumps
            .iter()
            .find(|j| j.tip_step(&e.rules) > e.step)
            .map_or(0, |j| e.tip_pool(j.id, self.now_ms).len());
        let backfill: Vec<usize> = (0..e.takers.len())
            .filter(|&t| e.takers[t].kind == TakerKind::Backfill)
            .collect();
        let tipped = backfill
            .iter()
            .filter(|&&t| e.takers[t].tip.is_some())
            .count();
        let extracted: i128 = backfill.iter().map(|&t| e.extracted(t)).sum();
        let timing: serde_json::Map<String, Value> = e
            .makers
            .iter()
            .map(|m| {
                let (calls, max, total) = m.timing;
                (
                    m.seat_id.clone(),
                    json!({"calls": calls, "max_micros": max,
                           "mean_micros": total.checked_div(calls).unwrap_or(0)}),
                )
            })
            .collect();
        let tip = e.tip_now.as_ref().map(|t| {
            json!({"id": t.jump.id, "direction": if t.jump.up() { "up" } else { "down" },
                   "drawn": t.drawn, "pool": t.pool.len()})
        });
        let kicked: BTreeSet<&str> = e
            .takers
            .iter()
            .filter(|t| t.kicked)
            .map(|t| t.id.as_str())
            .collect();
        json!({
            "schedule": {"jumps": jumps, "herds": herds},
            "tip": tip,
            "next_pool": next,
            "backfill": {"on": e.backfill_on, "tipped": tipped, "extracted": credits(extracted)},
            "ledger": {"cash_sum": e.ledger.cash_sum.to_string(),
                       "positions_net": e.ledger.positions_net,
                       "zero_sum": e.ledger.zero_sum.to_string(), "ok": e.ledger.ok},
            "timing": timing,
            "kicked": kicked,
        })
    }
}
