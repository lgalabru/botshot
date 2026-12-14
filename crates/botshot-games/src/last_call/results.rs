//! The stage's result rows and summary, and the match standings.

use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::json;

use super::entry::thousands;
use super::stage::{Stage, ordinal, round2};

fn pct(right: u32, of: u32) -> Option<f64> {
    (of > 0).then(|| round2(f64::from(right) * 100.0 / f64::from(of)))
}

pub(super) fn end(stage: &Stage, by: &str) -> StageEnd {
    let ranking = stage.agent_ranking();
    let mut rows = Vec::new();
    for (index, &a) in ranking.iter().enumerate() {
        let agent = &stage.agents[a];
        let player = &stage.players[agent.player];
        let rank = index as u32 + 1;
        let stack = stage.stack(agent.player);
        let s = &player.stats;
        let headline = match (&player.out, index) {
            (Some(out), _) if out.removed => {
                format!("Disqualified in hand {} · {}", out.hand, ordinal(rank))
            }
            (Some(out), _) => format!("Out in hand {} · {}", out.hand, ordinal(rank)),
            (None, 0) => format!(
                "Won · {} chips · {} of {} right",
                thousands(stack),
                s.right,
                s.played
            ),
            (None, _) => format!(
                "{} · {} chips · {} of {} right",
                ordinal(rank),
                thousands(stack),
                s.right,
                s.played
            ),
        };
        rows.push(ResultRow {
            seat_id: agent.seat_id.clone(),
            rank: Some(rank),
            score: stack as f64,
            headline,
            eliminated: player.out.is_some(),
            detail: json!({
                "stack": stack, "peak": player.peak,
                "busted_hand": player.out.as_ref().map(|o| o.hand),
                "played": s.played, "right": s.right, "wrong": s.wrong, "dead": s.dead,
                "staked": s.staked, "won": s.won,
                "best_hand": s.best_hand.map(|(hand, won)| json!({"hand": hand, "won": won})),
                "confidently_wrong": s.confidently_wrong,
                "calls": agent.usage.calls, "late": agent.usage.late,
                "invalid": agent.usage.invalid, "failed": agent.usage.failed,
                "tokens": agent.usage.tokens, "cost_usd": agent.usage.cost_usd,
            }),
        });
    }
    let crowd = stage.crowd_ranking();
    let top: Vec<_> = crowd
        .iter()
        .take(super::doc::LIST_SHOWN)
        .map(|&p| {
            let player = &stage.players[p];
            json!({"pid": player.pid, "name": player.name, "stack": stage.stack(p),
                   "right": player.stats.right, "played": player.stats.played})
        })
        .collect();
    let best_human = crowd.first().map(|&p| {
        let player = &stage.players[p];
        json!({"pid": player.pid, "name": player.name, "stack": stage.stack(p)})
    });
    let summary = json!({
        "hands": stage.counted,
        "dealt": stage.dealt,
        "voided": stage.voided,
        "by": by,
        "levels": stage.level + 1,
        "rollovers": stage.rollovers,
        "returns": stage.returns,
        "biggest_pool": stage.biggest.map(|(hand, pool, multiple)| {
            json!({"hand": hand, "pool": pool, "multiple": multiple.map(round2)})
        }),
        "outcomes": stage.outcomes,
        "bank": {"name": stage.bank.name, "digest": stage.bank.digest},
        "deck_verified": stage.deck_verified,
        "hands_verified": stage.hands_verified,
        "ledger_ok": stage.ledger_ok,
        "agents_right_pct": pct(stage.right_agents.0, stage.right_agents.1),
        "crowd_right_pct": pct(stage.right_crowd.0, stage.right_crowd.1),
        "crowd": {
            "seated": crowd.len(),
            "out": crowd.iter().filter(|&&p| stage.players[p].out.is_some()).count(),
            "best_human": best_human,
            "top": top,
        },
    });
    StageEnd {
        label: Some("Pool".into()),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated: stage
            .agents
            .iter()
            .filter(|a| stage.players[a.player].out.is_some())
            .map(|a| a.seat_id.clone())
            .collect(),
        match_carry: serde_json::Value::Null,
    }
}

/// The match's standings: the one stage's rows, in order.
pub(crate) fn standings(
    start_stack: f64,
    seats: &[SeatBrief],
    results: &[StageResult],
) -> Vec<Standing> {
    let Some(result) = results.iter().rev().find(|result| !result.voided) else {
        return seats
            .iter()
            .filter(|seat| seat.entry.is_some())
            .map(|seat| Standing {
                seat_id: seat.id.clone(),
                rank: None,
                ranked: false,
                points: start_stack,
                total_return: 0.0,
                eliminated: seat.eliminated,
            })
            .collect();
    };
    let start = start_stack.max(1.0);
    result
        .rows
        .iter()
        .map(|row| Standing {
            seat_id: row.seat_id.clone(),
            rank: row.rank,
            ranked: row.rank.is_some(),
            points: row.score,
            total_return: row.score / start - 1.0,
            eliminated: row.eliminated,
        })
        .collect()
}
