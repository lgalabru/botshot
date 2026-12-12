//! Ranking, the stage's result rows and summary, and the match standings.

use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::{Map, Value, json};

use super::charging::{Cents, round2};
use super::entry::thousands;
use super::stage::Stage;
use super::{CLASSES, TIERS};

/// One seat, as ranking sees it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RankIn {
    /// The seat's position in seat order.
    pub seat: usize,
    pub wallet: f64,
    pub spent_thinking: Cents,
    /// When it went out (the step) and its wallet before the close.
    pub out: Option<(u64, f64)>,
}

/// Seats best first. Survivors rank above eliminated seats, by wallet; ties go to less spent on
/// thinking, then seat order. Eliminated seats rank by when they went out, later is better;
/// seats out in the same step by wallet before the close, then seat order.
pub(crate) fn rank(rows: &[RankIn]) -> Vec<usize> {
    let mut sorted: Vec<&RankIn> = rows.iter().collect();
    sorted.sort_by(|a, b| match (a.out, b.out) {
        (None, None) => b
            .wallet
            .total_cmp(&a.wallet)
            .then(a.spent_thinking.cmp(&b.spent_thinking))
            .then(a.seat.cmp(&b.seat)),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (Some((sa, wa)), Some((sb, wb))) => sb
            .cmp(&sa)
            .then(wb.total_cmp(&wa))
            .then(a.seat.cmp(&b.seat)),
    });
    sorted.into_iter().map(|row| row.seat).collect()
}

fn ms_text(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The stage's end: rows in rank order, the summary, the eliminated seats.
pub(super) fn end(stage: &Stage, end: &str, ranking: &[usize]) -> StageEnd {
    let mut rows = Vec::new();
    for (rank, &seat) in ranking.iter().enumerate() {
        let s = &stage.seats[seat];
        let wallet = match &s.out {
            Some(out) => out.after,
            None => stage.wallet(seat),
        };
        let headline = match (&s.out, rank, end) {
            (Some(out), _, _) => format!("Out at {} (level {})", ms_text(out.at_ms), out.level),
            (None, 0, "last_running") => {
                format!(
                    "Last running · {} credits",
                    thousands(wallet.round() as i64)
                )
            }
            (None, 0, _) => format!("Richest at the bell · {}", thousands(wallet.round() as i64)),
            (None, _, _) => format!("At the bell · {}", thousands(wallet.round() as i64)),
        };
        let calls: Map<String, Value> = TIERS
            .iter()
            .map(|tier| (tier.as_str().to_string(), json!(s.calls[*tier as usize])))
            .collect();
        rows.push(ResultRow {
            seat_id: s.id.clone(),
            rank: Some(rank as u32 + 1),
            score: round2(wallet),
            headline,
            eliminated: s.out.is_some(),
            detail: json!({
                "wallet": round2(wallet),
                "trading_pnl": round2(stage.trading_pnl(seat)),
                "spent_thinking": round2(s.spent_thinking as f64 / 100.0),
                "spent_desk": round2(s.spent_desk as f64 / 100.0),
                "fees": round2(stage.fees_paid(seat)),
                "calls": calls,
                "wasted": s.wasted, "refused": s.refused,
                "big_thinks": s.big_thinks, "paid_off": s.paid_off,
                "out_at_ms": s.out.as_ref().map(|o| o.at_ms),
                "out_level": s.out.as_ref().map(|o| o.level),
            }),
        });
    }
    let winner = ranking.first().map(|&i| stage.seats[i].id.clone());
    let mut reads = Map::new();
    for class in CLASSES {
        let mut by_tier = Map::new();
        for tier in TIERS {
            let (right, total) = stage
                .reads
                .get(&(class.to_string(), tier))
                .copied()
                .unwrap_or((0, 0));
            by_tier.insert(
                tier.as_str().into(),
                json!({"right": right, "total": total}),
            );
        }
        reads.insert(class.into(), Value::Object(by_tier));
    }
    let news: Vec<Value> = stage
        .published
        .iter()
        .map(|p| {
            let item = &stage.schedule[p.index];
            json!({"id": item.item.id, "sym": item.sym.as_str(), "class": item.item.class,
                   "impact_pct": item.item.impact_pct, "best_seat_id": p.best_seat})
        })
        .collect();
    let thinking: Cents = stage.seats.iter().map(|s| s.spent_thinking).sum();
    let desk: Cents = stage.seats.iter().map(|s| s.spent_desk).sum();
    let summary = json!({
        "end": end, "winner_seat_id": winner, "duration_ms": stage.now_ms,
        "levels": stage.level, "calls": stage.calls_total,
        "credits_thinking": round2(thinking as f64 / 100.0),
        "credits_desk": round2(desk as f64 / 100.0),
        "news": news, "reads": reads,
    });
    StageEnd {
        label: Some("Final".into()),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated: stage
            .seats
            .iter()
            .filter(|s| s.out.is_some())
            .map(|s| s.id.clone())
            .collect(),
        match_carry: Value::Null,
    }
}

/// The match's standings: the one stage's rows, in order.
pub(crate) fn standings(
    start_wallet: f64,
    seats: &[SeatBrief],
    results: &[StageResult],
) -> Vec<Standing> {
    let result = results.iter().rev().find(|result| !result.voided);
    let Some(result) = result else {
        return seats
            .iter()
            .filter(|seat| seat.entry.is_some())
            .map(|seat| Standing {
                seat_id: seat.id.clone(),
                rank: None,
                ranked: false,
                points: start_wallet,
                total_return: 0.0,
                eliminated: seat.eliminated,
            })
            .collect();
    };
    let start = start_wallet.max(1.0);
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
