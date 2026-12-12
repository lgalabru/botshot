//! The live document: `public`, each seat's `mine`, and `admin` (the design page's
//! `BurnPublic`, `BurnMine` and `BurnAdmin`).

use botshot_kit::StageCtx;
use serde_json::{Map, Value, json};

use super::charging::{self, round2};
use super::entry::thousands;
use super::stage::Stage;
use super::{SYMS, TIERS};

/// How many news items `public.news` holds, newest first.
const NEWS_SHOWN: usize = 6;

impl Stage {
    fn over(&self) -> bool {
        self.ended.is_some() || self.now_ms >= self.rules.duration_ms
    }

    fn status(&self, seat: usize, winner: Option<usize>) -> &'static str {
        if winner == Some(seat) {
            "winner"
        } else if self.seats[seat].live() {
            "in"
        } else {
            "out"
        }
    }

    pub(super) fn public_json(&self) -> Value {
        let over = self.over();
        let mult = self.mult();
        let ranking = self.live_ranking();
        let winner = (over && self.ended.is_some())
            .then(|| ranking.first().copied())
            .flatten();
        let next_level = (!over).then(|| self.next_level_in_ms()).flatten();
        let board: Vec<Value> = ranking
            .iter()
            .enumerate()
            .map(|(rank, &seat)| {
                let wallet = self.wallet(seat);
                let s = &self.seats[seat];
                let label = match &s.out {
                    Some(out) => format!("out {}", ms_text(out.at_ms)),
                    None => thousands(wallet.round() as i64),
                };
                json!({
                    "seat_id": s.id, "rank": rank + 1, "value": round2(wallet), "label": label,
                    "delta": round2(self.delta_60s(seat)), "status": self.status(seat, winner),
                })
            })
            .collect();
        let prices: Map<String, Value> = TIERS
            .iter()
            .map(|tier| {
                let (pin, pout) = charging::prices_at(self.rules.price(*tier), mult);
                (tier.as_str().to_string(), json!({"in": pin, "out": pout}))
            })
            .collect();
        let tokens: Vec<Value> = SYMS
            .iter()
            .enumerate()
            .map(|(t, sym)| {
                json!({"sym": sym.as_str(), "name": sym.name(), "mark": round2(self.mark(t)),
                       "change_60s": (self.ret(t, 60_000) * 10_000.0).round() / 10_000.0})
            })
            .collect();
        let news: Vec<Value> = self
            .published
            .iter()
            .rev()
            .take(NEWS_SHOWN)
            .map(|p| {
                let item = &self.schedule[p.index];
                json!({
                    "id": item.item.id, "sym": item.sym.as_str(), "at_ms": item.at_ms,
                    "headline": item.item.headline, "body": item.item.body,
                    "landed": p.landed.then(|| json!({
                        "impact_pct": item.item.impact_pct, "meaning": item.item.meaning,
                        "class": item.item.class,
                    })),
                })
            })
            .collect();
        let agents: Vec<Value> = (0..self.seats.len())
            .map(|seat| self.agent_json(seat, winner))
            .collect();
        json!({
            "clock": {
                "phase": if over { "over" } else { "trading" },
                "label": format!("Level {} · ×{mult}", self.level),
                "ends_in_ms": next_level,
                "stage_ends_in_ms": (!over).then(|| self.rules.duration_ms.saturating_sub(self.now_ms)),
            },
            "board": board,
            "level": {"n": self.level, "multiplier": mult,
                      "next_at_ms": next_level.map(|ms| self.now_ms + ms)},
            "prices": prices,
            "desk_fee_per_s": self.rules.desk_fee * mult as f64,
            "tokens": tokens,
            "news": news,
            "agents": agents,
            "big_think": self.big,
        })
    }

    fn agent_json(&self, seat: usize, winner: Option<usize>) -> Value {
        let s = &self.seats[seat];
        let wallet = self.wallet(seat);
        let per_sym = |values: [f64; 3]| -> Value {
            let map: Map<String, Value> = SYMS
                .iter()
                .zip(values)
                .map(|(sym, v)| (sym.as_str().to_string(), json!(v)))
                .collect();
            Value::Object(map)
        };
        let positions = [0, 1, 2].map(|t| (self.position(seat, t) * 10.0).round() / 10.0);
        let calls: Map<String, Value> = TIERS
            .iter()
            .map(|tier| (tier.as_str().to_string(), json!(s.calls[*tier as usize])))
            .collect();
        json!({
            "seat_id": s.id, "name": s.name, "status": self.status(seat, winner),
            "policy": s.summary,
            "wallet": round2(wallet),
            "cash": round2(self.ex.cash(s.account).unwrap_or(0.0)),
            "reserved": round2(self.books.reserved(&s.id) as f64 / 100.0),
            "trading_pnl": round2(self.trading_pnl(seat)),
            "spent_thinking": round2(s.spent_thinking as f64 / 100.0),
            "spent_desk": round2(s.spent_desk as f64 / 100.0),
            "burn_per_min": round2(self.burn_per_min(seat)),
            "positions": per_sym(positions),
            "targets": per_sym(s.targets),
            "calls": calls,
            "thinking": s.call.as_ref().map(|c| json!({
                "call_id": c.call_id, "tier": c.tier.as_str(), "trigger": c.trigger.as_str(),
                "started_ms": c.started_ms, "reserved": round2(c.worst as f64 / 100.0),
            })),
            "last_say": s.last_say,
            "out_at_ms": s.out.as_ref().map(|o| o.at_ms),
        })
    }

    pub(super) fn mine_json(&self, seat: usize) -> Value {
        let s = &self.seats[seat];
        let next_routine = match (s.policy.routine_every_s, s.live() && !self.over()) {
            (Some(every), true) if s.call.is_none() => {
                let since = s.last_end_ms.unwrap_or(0);
                Some((since + every * 1000).saturating_sub(self.now_ms))
            }
            _ => None,
        };
        json!({
            "brief": s.brief,
            "options": Value::Object(s.policy.options()),
            "next_routine_in_ms": next_routine,
            "last_call": s.last_call,
        })
    }

    pub(super) fn admin_json(&self) -> Value {
        let fair: Map<String, Value> = SYMS
            .iter()
            .enumerate()
            .map(|(t, sym)| {
                let fair = self.ex.fair_value(self.markets[t]).unwrap_or(0.0);
                (sym.as_str().to_string(), json!(round2(fair)))
            })
            .collect();
        let landed = |index: usize| self.published.iter().any(|p| p.index == index && p.landed);
        let queue: Vec<Value> = self
            .schedule
            .iter()
            .enumerate()
            .filter(|(index, _)| !landed(*index))
            .map(|(_, item)| {
                json!({"id": item.item.id, "sym": item.sym.as_str(), "class": item.item.class,
                       "at_ms": item.at_ms, "impact_pct": item.item.impact_pct})
            })
            .collect();
        let prompts: Map<String, Value> = self
            .seats
            .iter()
            .filter(|s| !s.last_prompt.is_empty())
            .map(|s| (s.id.clone(), json!(s.last_prompt)))
            .collect();
        json!({
            "fair": fair,
            "news_queue": queue,
            "ledger": self.ledger_json(),
            "last_prompts": prompts,
        })
    }

    fn ledger_json(&self) -> Value {
        self.totals.json()
    }

    /// Writes the whole document; only what changed goes out.
    pub(super) fn show(&self, ctx: &mut StageCtx) {
        let public = self.public_json();
        let admin = self.admin_json();
        let mines: Vec<(String, Value)> = (0..self.seats.len())
            .map(|seat| (self.seats[seat].id.clone(), self.mine_json(seat)))
            .collect();
        let doc = ctx.doc();
        doc.set_public(public);
        for (id, mine) in mines {
            doc.set_seat(&id, mine);
        }
        doc.set_admin(admin);
    }
}

fn ms_text(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}
