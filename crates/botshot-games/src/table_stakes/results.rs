//! The stage's result rows and summary, and the match standings.

use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::json;

use super::entry::thousands;
use super::stage::{Stage, ordinal};

/// One seat, as ranking sees it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RankIn {
    /// Its place in seat order.
    pub seat: usize,
    pub stack: i64,
    /// Its stack before the last hand it played.
    pub before: i64,
    pub defaults: u32,
    /// Its seeded draw, the last tie-break.
    pub draw: u64,
    /// When it went out: the hand, its stack then, its stack before that hand, disqualified.
    pub out: Option<(u32, i64, i64, bool)>,
}

/// Seats best first. Seats still in rank by stack, then the stack before the final hand, then
/// fewer default quotes, then the seeded draw. Then seats that bust, later first; busts in one
/// settlement by stack, then the stack before the hand. Then disqualified seats, later first.
pub(crate) fn rank(rows: &[RankIn]) -> Vec<usize> {
    let group = |row: &RankIn| match row.out {
        None => 0,
        Some((_, _, _, false)) => 1,
        Some(_) => 2,
    };
    let mut sorted: Vec<&RankIn> = rows.iter().collect();
    sorted.sort_by(|a, b| {
        group(a).cmp(&group(b)).then_with(|| match (a.out, b.out) {
            (None, None) => b
                .stack
                .cmp(&a.stack)
                .then(b.before.cmp(&a.before))
                .then(a.defaults.cmp(&b.defaults))
                .then(a.draw.cmp(&b.draw)),
            (Some((ha, sa, ba, _)), Some((hb, sb, bb, _))) => hb
                .cmp(&ha)
                .then(sb.cmp(&sa))
                .then(bb.cmp(&ba))
                .then(a.seat.cmp(&b.seat)),
            _ => std::cmp::Ordering::Equal,
        })
    });
    sorted.into_iter().map(|row| row.seat).collect()
}

pub(super) fn end(stage: &Stage, by: &str, ranking: &[usize]) -> StageEnd {
    let mut rows = Vec::new();
    for (index, &seat) in ranking.iter().enumerate() {
        let s = &stage.seats[seat];
        let rank = index as u32 + 1;
        let stack = s
            .out
            .as_ref()
            .map_or_else(|| stage.stack(seat), |o| o.stack);
        let headline = match (&s.out, index) {
            (Some(out), _) if out.disqualified => {
                format!("Disqualified in hand {} · {}", out.hand, ordinal(rank))
            }
            (Some(out), 0) => format!("Last out, hand {} · {} chips", out.hand, thousands(stack)),
            (Some(out), _) => format!("Out in hand {} · {}", out.hand, ordinal(rank)),
            (None, 0) => format!("Won · {} chips · {} hands", thousands(stack), stage.hands),
            (None, _) => format!("{} at the bell · {} chips", ordinal(rank), thousands(stack)),
        };
        rows.push(ResultRow {
            seat_id: s.id.clone(),
            rank: Some(rank),
            score: stack as f64,
            headline,
            eliminated: s.out.is_some(),
            detail: json!({
                "stack": stack, "peak": s.peak, "busted_hand": s.out.as_ref().map(|o| o.hand),
                "hands": s.stats.hands, "forced_quotes": s.stats.forced_quotes,
                "defaults": s.stats.defaults, "fees": s.stats.fees, "fills": s.stats.fills,
                "volume": s.stats.volume, "pnl_forced": s.stats.pnl_forced,
                "pnl_other": s.stats.pnl_other, "chat_lines": s.stats.chat_lines,
                "claims": s.stats.claims, "bluffs": s.stats.bluffs, "calls": s.usage.calls,
                "late": s.usage.late, "invalid": s.usage.invalid, "tokens": s.usage.tokens,
                "cost_usd": s.usage.cost_usd,
            }),
        });
    }
    let summary = json!({
        "hands": stage.hands,
        "by": by,
        "levels": stage.level + 1,
        "crowd_levels": stage.crowd_levels,
        "biggest_swing": stage.biggest_swing.as_ref().map(|(hand, seat, delta)| {
            json!({"hand": hand, "seat_id": seat, "delta": delta})
        }),
        "volume": stage.volume,
        "deals_verified": stage.deals_verified,
        "crowd": {
            "bettors": stage.crowd.bettors.len(), "pools_paid": stage.crowd.pools_paid,
            "paid_out": stage.crowd.paid_out, "clock_seconds": stage.crowd.clock_seconds,
            "clock_paid": stage.crowd.clock_paid,
        },
    });
    StageEnd {
        label: Some("Table".into()),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated: stage
            .seats
            .iter()
            .filter(|s| s.out.is_some())
            .map(|s| s.id.clone())
            .collect(),
        match_carry: stage.crowd.carry(),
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
            ranked: true,
            points: row.score,
            total_return: row.score / start - 1.0,
            eliminated: row.eliminated,
        })
        .collect()
}
