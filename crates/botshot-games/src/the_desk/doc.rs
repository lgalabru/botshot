//! The live document (the design page, section 7): what everyone sees, what a seat sees of its
//! own desk, and what the organizer sees.

use botshot_exchange::MarketStatus;
use serde_json::{Value, json};

use super::bots::Role;
use super::desk::{GoneWhy, LETTERS, Status};
use super::money::{credits, round_to};
use super::settings::Rules;
use super::stage::{Head, LastCall, Table, Usage};
use super::world::{SPECS, World, pair_legs, pair_of};

/// The one-second deviation above which a market looks volatile, before × √tempo: between a
/// thin book's range (0.125%) and a thick book's volatile market (0.3%).
pub(crate) const VOLATILE_LOOK: f64 = 0.0017;

/// What everyone can work out about a market from public data.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stats {
    pub status: &'static str,
    pub mark: Option<f64>,
    /// Percent.
    pub change_60s: f64,
    pub change_5m: f64,
    /// Percent, the deviation of one-second returns over the last minute.
    pub vol_60s: f64,
    pub spread_bps: Option<f64>,
    pub look: &'static str,
}

pub(crate) fn stats(t: &Table, m: usize) -> Stats {
    stats_of(&t.office.world, &t.rules, m)
}

pub(crate) fn stats_of(w: &World, r: &Rules, m: usize) -> Stats {
    let status = match w.status(m) {
        MarketStatus::Trading => "trading",
        MarketStatus::Halted => "halted",
        _ => "unlisted",
    };
    if status == "unlisted" {
        return Stats {
            status,
            mark: None,
            change_60s: 0.0,
            change_5m: 0.0,
            vol_60s: 0.0,
            spread_bps: None,
            look: "unlisted",
        };
    }
    let step = r.step_ms.max(1);
    let s60 = (60_000 / step).max(1) as usize;
    let s5m = (300_000 / step).max(1) as usize;
    let have = w.mkts[m].marks.len().saturating_sub(1);
    let r5m = w.ret(m, s5m);
    let vol_step = w.vol_k(m, s60, 10);
    let vol_1s = vol_step * (1000.0 / step as f64).sqrt();
    let n = s5m.min(have).max(1) as f64;
    // Volatility first: a volatile market wanders far enough to pass the trend test by chance,
    // and a trend agent placed on one loses.
    let look = if status == "halted" {
        "halted"
    } else if vol_1s > VOLATILE_LOOK * r.tempo.sqrt() {
        "volatile"
    } else if have >= 10 && r5m.abs() > 2.0 * vol_step * n.sqrt() {
        if r5m > 0.0 {
            "trending_up"
        } else {
            "trending_down"
        }
    } else {
        "ranging"
    };
    Stats {
        status,
        mark: Some(round_to(w.mark(m), 2)),
        change_60s: round_to(w.ret(m, s60) * 100.0, 2),
        change_5m: round_to(r5m * 100.0, 2),
        vol_60s: round_to(vol_1s * 100.0, 3),
        spread_bps: w.spread_bps(m).map(|s| round_to(s, 1)),
        look,
    }
}

/// Whether an agent's target covers market `sym`.
pub(crate) fn works_on(target: &str, sym: &str) -> bool {
    target == sym || pair_legs(target).is_some_and(|(l, f)| l == sym || f == sym)
}

/// Changes announced and not yet landed: `(id, kind, target, lands_in_ms)`.
pub(crate) fn upcoming(t: &Table, now: u64) -> Vec<(u32, &'static str, String, u64)> {
    t.changes
        .iter()
        .enumerate()
        .filter(|(i, _)| t.announced[*i] && !t.landed[*i])
        .map(|(_, c)| {
            (
                c.id,
                c.kind.as_str(),
                c.target.clone(),
                c.at_ms.saturating_sub(now),
            )
        })
        .collect()
}

fn agent_view(t: &Table, i: usize) -> Value {
    let o = &t.office;
    let a = &o.agents[i];
    let gone = a.status == Status::Gone;
    json!({
        "agent_id": a.id, "role": a.role.as_str(), "target": a.target, "status": a.status.as_str(),
        "capital": credits(a.capital),
        "equity": if gone { credits(a.swept) } else { credits(o.equity(i)) },
        "pnl": credits(o.pnl(i)), "pnl_60s": if gone { 0.0 } else { credits(o.pnl_60s(i)) },
        "exposure": if gone { 0.0 } else { round_to(o.exposure(i), 3) },
        "wage": a.wage(&t.rules), "wages_paid": credits(a.wages_paid), "hired_ms": a.hired_ms,
        "gone_ms": a.gone_ms, "gone_why": a.gone_why.map(GoneWhy::as_str),
    })
}

fn desk_view(t: &Table, d: usize) -> Value {
    let o = &t.office;
    let h = &t.heads[d];
    let desk = &o.desks[d];
    let mut working: Vec<Value> = Vec::new();
    let mut gone: Vec<Value> = Vec::new();
    for (i, a) in o.desk_agents(d) {
        if a.active() {
            working.push(agent_view(t, i));
        } else {
            gone.push(agent_view(t, i));
        }
    }
    let skip = gone.len().saturating_sub(4);
    working.extend(gone.into_iter().skip(skip));
    let trading_pnl: i64 = o.desk_agents(d).map(|(i, _)| o.pnl(i)).sum();
    json!({
        "desk": LETTERS[d], "seat_id": h.seat_id, "name": h.name, "entry": h.entry,
        "control": h.control.as_str(), "thinking": h.call.is_some(), "rank": t.live_rank(d),
        "arrears": o.treasury(d) < 0, "orders": desk.stats.orders,
        "worth": credits(o.worth(d)), "treasury": credits(o.treasury(d)),
        "trading_pnl": credits(trading_pnl), "wages_paid": credits(desk.wages_paid),
        "fees_paid": credits(desk.fees_paid), "agents": working,
    })
}

fn market_view(t: &Table, m: usize) -> Value {
    let s = stats(t, m);
    let spec = t.office.world.mkts[m].spec;
    let agents: Vec<Value> = t
        .office
        .agents
        .iter()
        .filter(|a| a.active() && a.role != Role::Scout && works_on(&a.target, spec.sym))
        .map(|a| json!({"agent_id": a.id, "desk": LETTERS[a.desk], "role": a.role.as_str()}))
        .collect();
    let k = SPECS.iter().position(|x| x.sym == spec.sym).unwrap_or(0);
    let last = t.last_change[k]
        .as_ref()
        .map(|(kind, detail, at)| json!({"kind": kind, "detail": detail, "at_ms": at}));
    json!({
        "sym": spec.sym, "name": spec.name, "sector": spec.sector, "book": spec.book.as_str(),
        "pair": pair_of(spec.sym), "status": s.status, "look": s.look, "mark": s.mark,
        "change_60s": s.change_60s, "change_5m": s.change_5m, "vol_60s": s.vol_60s,
        "spread_bps": s.spread_bps, "agents": agents, "last_change": last,
    })
}

pub(crate) fn public(t: &Table, now: u64) -> Value {
    let r = &t.rules;
    let (ends_in, label) = match t.phase {
        "setup" => (Some(t.setup_ms.saturating_sub(now)), "Setup"),
        "trading" => (Some(t.bell_ms.saturating_sub(now)), "Trading"),
        _ => (None, "Over"),
    };
    let board: Vec<Value> = t
        .heads
        .iter()
        .enumerate()
        .filter(|(_, h)| h.seat_id.is_some())
        .map(|(d, h)| {
            let worth = t.office.worth(d);
            json!({"seat_id": h.seat_id, "rank": t.live_rank(d), "value": credits(worth),
                   "label": format!("{} · {}", LETTERS[d], super::money::whole(worth)),
                   "delta": credits(worth - r.start_treasury),
                   "status": if t.office.desks[d].disqualified { "out" } else { "in" }})
        })
        .collect();
    let leader = t
        .leader
        .as_ref()
        .map(|(d, since, why)| json!({"desk": LETTERS[*d], "since_ms": since, "why": why}));
    json!({
        "clock": {"phase": t.phase, "label": label, "ends_in_ms": ends_in,
                  "stage_ends_in_ms": if t.phase == "over" { None } else { Some(t.bell_ms.saturating_sub(now)) }},
        "board": board,
        "stage": {"n": t.stage + 1, "kind": t.layout.kind, "table": t.layout.table,
                  "advance": t.layout.advance},
        "desks": (0..t.heads.len()).map(|d| desk_view(t, d)).collect::<Vec<_>>(),
        "markets": (0..t.office.world.mkts.len()).map(|m| market_view(t, m)).collect::<Vec<_>>(),
        "upcoming": upcoming(t, now).into_iter().map(|(id, kind, target, lands_in)| json!({
            "id": id, "kind": kind, "target": target, "lands_in_ms": lands_in})).collect::<Vec<_>>(),
        "radio": t.radio.iter().collect::<Vec<_>>(),
        "fees": {"hire": credits(r.fee_hire), "fund": credits(r.fee_fund),
                 "withdraw": credits(r.fee_withdraw), "move": credits(r.fee_move),
                 "recall": credits(r.fee_recall)},
        "wages": {"maker": r.wages[0], "trend": r.wages[1], "arb": r.wages[2], "scout": r.wages[3]},
        "leader": leader,
    })
}

pub(crate) fn mine(t: &Table, d: usize, now: u64) -> Value {
    let h = &t.heads[d];
    let free: serde_json::Map<String, Value> = t
        .office
        .desk_agents(d)
        .filter(|(_, a)| a.active() && a.role != Role::Scout)
        .map(|(i, a)| (a.id.clone(), json!(credits(t.office.free(i)))))
        .collect();
    let reports: Vec<Value> = h
        .reports
        .iter()
        .filter(|rep| rep["lands_at_ms"].as_u64().unwrap_or(0) + 30_000 > now)
        .map(|rep| {
            json!({"id": rep["id"], "kind": rep["kind"], "target": rep["target"],
                   "lands_at_ms": rep["lands_at_ms"], "detail": rep["detail"]})
        })
        .collect();
    json!({
        "desk": if t.office.desks[d].disqualified { None } else { Some(LETTERS[d]) },
        "control": h.control.as_str(),
        "free": free,
        "scout_reports": reports,
        "last_call": h.last_call.as_ref().map(last_call),
    })
}

fn last_call(c: &LastCall) -> Value {
    json!({"call_id": c.call_id, "status": c.status, "latency_ms": c.latency_ms,
           "answer": c.answer, "at_ms": c.at_ms})
}

/// A desk's house calls this stage: how many, how they ended, tokens and cost.
fn usage(u: &Usage) -> Value {
    json!({"calls": u.calls, "ok": u.ok, "late": u.late, "invalid": u.invalid, "failed": u.failed,
           "superseded": u.superseded, "discarded": u.discarded,
           "prompt_tokens": u.prompt_tokens, "completion_tokens": u.completion_tokens,
           "cost_usd": round_to(u.cost_usd, 6)})
}

pub(crate) fn admin(t: &Table) -> Value {
    let w = &t.office.world;
    let characters: serde_json::Map<String, Value> = w
        .mkts
        .iter()
        .map(|m| (m.spec.sym.to_string(), json!(m.state.label())))
        .collect();
    let fair: serde_json::Map<String, Value> = w
        .mkts
        .iter()
        .map(|m| {
            (
                m.spec.sym.to_string(),
                json!(round_to(w.ex.peek_fair(m.id, 0).unwrap_or(0.0), 3)),
            )
        })
        .collect();
    let gaps: serde_json::Map<String, Value> = w
        .pairs
        .iter()
        .map(|p| (p.name.to_string(), json!(round_to(p.gap * 100.0, 3))))
        .collect();
    let schedule: Vec<Value> = t
        .changes
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({"id": c.id, "kind": c.kind.as_str(), "target": c.target, "at_ms": c.at_ms,
                   "detail": c.detail, "landed": t.landed[i]})
        })
        .collect();
    let prompts: serde_json::Map<String, Value> = t
        .heads
        .iter()
        .enumerate()
        .map(|(d, h)| (LETTERS[d].to_string(), json!(h.last_prompt)))
        .collect();
    let by_desk = |f: &dyn Fn(&Head) -> Value| -> serde_json::Map<String, Value> {
        t.heads
            .iter()
            .enumerate()
            .map(|(d, h)| (LETTERS[d].to_string(), f(h)))
            .collect()
    };
    json!({
        "characters": characters, "fair": fair, "gaps": gaps, "schedule": schedule,
        "ledger": t.office.check(), "last_prompts": prompts,
        "usage": by_desk(&|h| usage(&h.usage)),
        "last_calls": by_desk(&|h| h.last_call.as_ref().map_or(Value::Null, last_call)),
    })
}
