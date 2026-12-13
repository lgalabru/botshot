//! The bracket, each stage's result rows and summary, and the match standings.

use std::collections::BTreeMap;

use botshot_kit::{
    DocEventDraft, ResultRow, SeatBrief, StageCtx, StageEnd, StageResult, Standing, Visibility,
};
use serde_json::{Value, json};

use super::bots::{ROLES, Role};
use super::desk::{GoneWhy, LETTERS};
use super::house::HOUSE;
use super::money::{Cents, credits, ordinal, whole};
use super::stage::{Layout, Table, desk_name};

/// How many stages: one table for 2–4 seats; two semi-finals and a final for 5–8.
pub(crate) fn stage_count(seats: usize) -> u32 {
    if seats <= 4 { 1 } else { 3 }
}

/// The two semi-final tables: seats shuffled, the larger half first.
pub(crate) fn split(seats: &[String], rng: &mut botshot_kit::Rng) -> (Vec<String>, Vec<String>) {
    let mut ids = seats.to_vec();
    rng.shuffle(&mut ids);
    let a = ids.len().div_ceil(2);
    let b = ids.split_off(a);
    (ids, b)
}

/// House options to fill a table, none of them already seated there.
pub(crate) fn fillers(
    seated: &[Option<String>],
    need: usize,
    rng: &mut botshot_kit::Rng,
) -> Vec<&'static str> {
    let mut free: Vec<&'static str> = HOUSE
        .iter()
        .map(|h| h.id)
        .filter(|id| !seated.iter().any(|s| s.as_deref() == Some(*id)))
        .collect();
    rng.shuffle(&mut free);
    free.truncate(need);
    free
}

/// Which table this stage is, and who sits at it.
pub(crate) fn layout(ctx: &StageCtx) -> Layout {
    let stage = ctx.stage();
    let all: Vec<String> = ctx.seats().iter().map(|s| s.id.clone()).collect();
    let (kind, table, advance, seats, tables) = if ctx.stage_count() == 1 {
        let live: Vec<String> = ctx.live_seats().map(|s| s.id.clone()).collect();
        ("final", "F", 0, live, Value::Null)
    } else if stage < 2 {
        let carried = &ctx.match_carry()["tables"];
        let (a, b) = match (carried["A"].as_array(), carried["B"].as_array()) {
            (Some(a), Some(b)) => (
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect(),
                b.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect(),
            ),
            _ => split(&all, &mut ctx.rng("tables")),
        };
        let tables = json!({"A": a, "B": b});
        if stage == 0 {
            ("semi", "A", 2, a, tables)
        } else {
            ("semi", "B", 2, b, tables)
        }
    } else {
        let live: Vec<String> = ctx.live_seats().map(|s| s.id.clone()).collect();
        ("final", "F", 0, live, ctx.match_carry()["tables"].clone())
    };
    let seated: Vec<Option<String>> = seats
        .iter()
        .map(|id| {
            ctx.seat(id)
                .and_then(|s| s.entry.as_ref())
                .and_then(|e| e.house_id.clone())
        })
        .collect();
    let need = 4usize.saturating_sub(seats.len());
    let fillers = fillers(&seated, need, &mut ctx.rng("fillers"));
    Layout {
        kind,
        table,
        advance,
        seats,
        fillers,
        tables,
    }
}

/// The stage's end: ranks, rows, summary, the record's last frames.
pub(crate) fn end(t: &mut Table, ctx: &mut StageCtx) -> StageEnd {
    let n = t.heads.len();
    let mut tiebreak = ctx.rng("tiebreak");
    let draw: Vec<u64> = (0..n).map(|_| tiebreak.next_u64()).collect();
    let order = t.ranking(&draw);
    // The document's leader and ranks are the order of finish from here on.
    t.final_order = Some(order.clone());
    t.lead(ctx);
    let o = &t.office;
    let worths: Vec<Cents> = (0..n).map(|d| o.worth(d)).collect();

    // Ties to the hundredth are settled in the open.
    for pair in order.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if worths[a] == worths[b] && !o.desks[a].disqualified && !o.desks[b].disqualified {
            let how = if t.heads[a].worth_minute != t.heads[b].worth_minute {
                "worth at the previous whole minute"
            } else if o.desks[a].fees_paid != o.desks[b].fees_paid {
                "fees"
            } else {
                "a seeded draw"
            };
            let text = format!(
                "Tie at the bell: {} ranks ahead of {} on {how}.",
                desk_name(LETTERS[a]),
                desk_name(LETTERS[b])
            );
            ctx.doc()
                .event(DocEventDraft::new("ruling", text.clone()).data(json!({
                "seat_id": t.heads[a].seat_id, "text": text, "cause": "tie"})));
        }
    }

    // Seats in desk order of finish; the top `advance` of them go through.
    let seat_order: Vec<usize> = order
        .iter()
        .copied()
        .filter(|d| t.heads[*d].seat_id.is_some())
        .collect();
    let advancing: Vec<usize> = seat_order
        .iter()
        .copied()
        .filter(|d| !o.desks[*d].disqualified)
        .take(t.layout.advance)
        .collect();
    let mut rows = Vec::new();
    let mut eliminated = Vec::new();
    for (k, &d) in seat_order.iter().enumerate() {
        let h = &t.heads[d];
        let seat_id = h.seat_id.clone().expect("a seat");
        let rank = k as u32 + 1;
        let worth = worths[d];
        let first = order[0] == d;
        let through = advancing.contains(&d);
        let out = t.layout.kind == "semi" && !through;
        let headline = if o.desks[d].disqualified {
            format!("Disqualified · {}", whole(worth))
        } else if first {
            format!("Wins · {}", whole(worth))
        } else if t.layout.kind == "semi" && through {
            format!("Through · {} · {}", ordinal(rank as usize), whole(worth))
        } else if out {
            format!("Out · {} · {}", ordinal(rank as usize), whole(worth))
        } else {
            format!("{} · {}", ordinal(rank as usize), whole(worth))
        };
        if out {
            eliminated.push(seat_id.clone());
        }
        rows.push(ResultRow {
            seat_id,
            rank: Some(rank),
            score: credits(worth),
            headline,
            eliminated: out,
            detail: detail(t, d),
        });
    }

    let mut by_role = serde_json::Map::new();
    for role in ROLES {
        let (mut agents, mut pnl, mut wages) = (0, 0, 0);
        for (i, a) in o.agents.iter().enumerate() {
            if a.role == role {
                agents += 1;
                pnl += o.pnl(i);
                wages += a.wages_paid;
            }
        }
        by_role.insert(
            role.as_str().into(),
            json!({"agents": agents, "pnl": credits(pnl), "wages": credits(wages)}),
        );
    }
    let ranks: Vec<Value> = order
        .iter()
        .map(|&d| {
            json!({"desk": LETTERS[d], "seat_id": t.heads[d].seat_id, "name": t.heads[d].name,
                   "worth": credits(worths[d])})
        })
        .collect();
    let advance: Vec<String> = advancing
        .iter()
        .filter_map(|d| t.heads[*d].seat_id.clone())
        .collect();
    let calls: u32 = t.heads.iter().map(|h| h.usage.calls).sum();
    let cost: f64 = t.heads.iter().map(|h| h.usage.cost_usd).sum();
    let summary = json!({
        "kind": t.layout.kind, "table": t.layout.table, "ranks": ranks, "advance": advance,
        "fillers": t.layout.fillers, "schedule_opened": true, "changes": t.changes.len(),
        "by_role": by_role, "house_calls": calls, "cost_usd": cost,
    });

    for d in 0..n {
        let agents: Vec<Value> = o
            .desk_agents(d)
            .map(|(_, a)| {
                let positions: Vec<Value> = o
                    .world
                    .mkts
                    .iter()
                    .filter_map(|m| {
                        let lots = o.world.ex.position_lots(a.bot.account, m.id)?;
                        (lots != 0).then(|| {
                            json!({"market": m.spec.sym, "size": o.world.ex.position(a.bot.account, m.id),
                                   "mark": o.world.ex.mark(m.id)})
                        })
                    })
                    .collect();
                json!({"agent_id": a.id, "status": a.status.as_str(),
                       "cash": o.world.ex.cash(a.bot.account), "positions": positions})
            })
            .collect();
        let rank = order.iter().position(|x| *x == d).unwrap_or(0) + 1;
        ctx.record(
            "desk.result",
            json!({"desk": LETTERS[d], "seat_id": t.heads[d].seat_id,
                   "treasury": credits(o.treasury(d)), "agents": agents,
                   "worth": credits(worths[d]), "rank": rank,
                   "advance": advancing.contains(&d)}),
            Visibility::Public,
        );
    }

    let winner = order[0];
    let text = match t.layout.kind {
        "semi" => {
            let through: Vec<&str> = advancing.iter().map(|d| LETTERS[*d]).collect();
            format!(
                "{} wins the semi; {} go through.",
                desk_name(LETTERS[winner]),
                through.join(" and ")
            )
        }
        _ => format!(
            "{} wins the final with {}.",
            desk_name(LETTERS[winner]),
            whole(worths[winner])
        ),
    };
    ctx.doc()
        .event(DocEventDraft::new("stage_ended", text).data(json!({
            "ranks": order.iter().map(|d| LETTERS[*d]).collect::<Vec<_>>(),
            "advance": advance,
            "worths": worths.iter().map(|w| credits(*w)).collect::<Vec<_>>(),
        })));
    let match_carry = if t.layout.kind == "semi" {
        json!({"tables": t.layout.tables})
    } else {
        Value::Null
    };
    StageEnd {
        label: Some(match t.layout.kind {
            "semi" => format!("Semi-final {}", t.layout.table),
            _ => "Final".into(),
        }),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated,
        match_carry,
    }
}

fn detail(t: &Table, d: usize) -> Value {
    let o = &t.office;
    let h = &t.heads[d];
    let s = &o.desks[d].stats;
    let mut equity = 0;
    let mut trading = 0;
    let mut exchange_fees = 0.0;
    for (i, a) in o.desk_agents(d) {
        trading += o.pnl(i);
        if a.active() {
            equity += o.equity(i);
        }
        exchange_fees += o
            .world
            .ex
            .account(a.bot.account)
            .map(|acc| acc.positions.iter().map(|p| p.fees_paid).sum::<f64>())
            .unwrap_or(0.0);
    }
    let scouts = h.reports.len();
    json!({
        "worth": credits(o.worth(d)), "treasury": credits(o.treasury(d)),
        "agents_equity": credits(equity), "trading_pnl": credits(trading),
        "wages": credits(o.desks[d].wages_paid), "fees": credits(o.desks[d].fees_paid),
        "exchange_fees": super::money::round_to(exchange_fees, 2),
        "hires": s.hires, "funds": s.funds, "withdraws": s.withdraws, "moves": s.moves,
        "recalls": s.recalls, "blown_out": s.blown_out, "walkouts": s.walkouts,
        "rejected": s.rejected, "peak_worth": credits(h.peak_worth), "console_ms": h.console_ms,
        "house_calls": h.usage.calls, "late": h.usage.late, "invalid": h.usage.invalid,
        "failed": h.usage.failed, "superseded": h.usage.superseded, "discarded": h.usage.discarded,
        "prompt_tokens": h.usage.prompt_tokens, "completion_tokens": h.usage.completion_tokens,
        "cost_usd": h.usage.cost_usd, "scout_reports": scouts,
        "gone": o.desk_agents(d).filter(|(_, a)| a.gone_why == Some(GoneWhy::Recall)).count(),
        "scouts": o.desk_agents(d).filter(|(_, a)| a.role == Role::Scout).count(),
    })
}

/// The final's places first, then semi-final thirds by worth, then fourths.
pub(crate) fn standings(start: f64, seats: &[SeatBrief], results: &[StageResult]) -> Vec<Standing> {
    let played: Vec<&StageResult> = results.iter().filter(|r| !r.voided).collect();
    let mut out: Vec<Standing> = Vec::new();
    let start = start.max(1.0);
    let standing = |row: &ResultRow, eliminated: bool| Standing {
        seat_id: row.seat_id.clone(),
        rank: None,
        ranked: true,
        points: row.score,
        total_return: row.score / start - 1.0,
        eliminated,
    };
    if let Some(fin) = played.iter().find(|r| r.summary["kind"] == "final") {
        let mut rows: Vec<&ResultRow> = fin.rows.iter().collect();
        rows.sort_by_key(|r| r.rank.unwrap_or(u32::MAX));
        out.extend(rows.into_iter().map(|r| standing(r, false)));
    }
    let semis: Vec<&&StageResult> = played
        .iter()
        .filter(|r| r.summary["kind"] == "semi")
        .collect();
    let mut by_rank: BTreeMap<u32, Vec<&ResultRow>> = BTreeMap::new();
    for r in &semis {
        for row in &r.rows {
            if !out.iter().any(|s| s.seat_id == row.seat_id) && row.eliminated {
                by_rank
                    .entry(row.rank.unwrap_or(u32::MAX))
                    .or_default()
                    .push(row);
            }
        }
    }
    // Before the final, seats still in come first.
    for r in &semis {
        for row in &r.rows {
            if !row.eliminated && !out.iter().any(|s| s.seat_id == row.seat_id) {
                out.push(standing(row, false));
            }
        }
    }
    for (_, mut rows) in by_rank {
        rows.sort_by(|a, b| b.score.total_cmp(&a.score));
        out.extend(rows.into_iter().map(|r| standing(r, true)));
    }
    for (k, s) in out.iter_mut().enumerate() {
        s.rank = Some(k as u32 + 1);
    }
    for seat in seats {
        if seat.entry.is_some() && !out.iter().any(|s| s.seat_id == seat.id) {
            out.push(Standing {
                seat_id: seat.id.clone(),
                rank: None,
                ranked: false,
                points: start,
                total_return: 0.0,
                eliminated: seat.eliminated,
            });
        }
    }
    out
}
