//! The stage's result rows and summary, and the match standings.

use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::json;

use super::entry::kib;
use super::market::Episode;
use super::stage::{By, Cause, Stage, credits, ordinal, signed_credits};

pub(super) fn end(stage: &Stage, ranking: &[usize]) -> StageEnd {
    let mut rows = Vec::new();
    for (index, &seat) in ranking.iter().enumerate() {
        let s = &stage.seats[seat];
        let rank = index + 1;
        let score = credits(stage.score(seat));
        let headline = match &s.out {
            Some(out) if out.cause == Cause::Disqualified => {
                format!("Disqualified in ring {} · {}", out.ring, ordinal(rank))
            }
            Some(out) => format!("Cut in ring {} · {}", out.ring, ordinal(rank)),
            None if stage.winner == Some(seat) => format!(
                "Won · {} · {}",
                signed_credits(score),
                kib(s.running_bytes())
            ),
            None => format!("{} · {}", ordinal(rank), signed_credits(score)),
        };
        let rings: Vec<_> = s
            .rings
            .iter()
            .map(|r| {
                json!({
                    "ring": r.ring, "rung": r.rung, "bytes": r.bytes, "digest": r.digest,
                    "pre": credits(r.pre), "post": credits(r.post), "mult": r.mult as f64 / 10.0,
                    "ring_score": credits(r.ring_score), "idle_paid": credits(r.idle_paid),
                    "fees": credits(r.fees), "faults": r.faults.json(),
                })
            })
            .collect();
        rows.push(ResultRow {
            seat_id: s.id.clone(),
            rank: Some(rank as u32),
            score,
            headline,
            eliminated: s.out.is_some(),
            detail: json!({
                "score": score,
                "equity": credits(stage.equity(seat)),
                "cut_ring": s.out.as_ref().filter(|o| o.cause == Cause::Cut).map(|o| o.ring),
                "disqualified": s.out.as_ref().filter(|o| o.cause == Cause::Disqualified)
                    .map(|o| json!({"ring": o.ring, "reason": o.reason})),
                "drops": s.drops.iter().map(|(ring, by, post)| {
                    json!({"ring": ring, "by": by.as_str(), "post": credits(*post)})
                }).collect::<Vec<_>>(),
                "volume": s.volume,
                "max_micros": s.timing.1,
                "rings": rings,
            }),
        });
    }
    let drops: Vec<&(usize, By, i128)> = stage.seats.iter().flat_map(|s| &s.drops).collect();
    let (mut echoes, mut whispers, mut decoys) = (0, 0, 0);
    for episode in &stage.m.episodes {
        match episode {
            Episode::Echo { decoy: true, .. } | Episode::Whisper { decoy: true, .. } => decoys += 1,
            Episode::Echo { .. } => echoes += 1,
            Episode::Whisper { .. } => whispers += 1,
            Episode::Drift { .. } => {}
        }
    }
    let summary = json!({
        "seats": stage.seats.len(),
        "cuts_per_ring": stage.cuts_per_ring,
        "drops": {
            "count": drops.len(),
            "by_rule": drops.iter().filter(|d| d.1 == By::Rule).count(),
            "by_seat": drops.iter().filter(|d| d.1 == By::Seat).count(),
            "by_organizer": drops.iter().filter(|d| d.1 == By::Organizer).count(),
            "paid_off": drops.iter().filter(|d| d.2 > 0).count(),
        },
        "market": {"echoes": echoes, "whispers": whispers, "decoys": decoys},
        "crowd": {
            "bettors": stage.crowd.bettors.len(), "staked": stage.crowd.staked,
            "paid_out": stage.crowd.paid_out,
        },
        "winner": stage.winner.map(|w| json!({
            "seat_id": stage.seats[w].id, "rung_bytes": stage.seats[w].running_bytes(),
        })),
        "ledger_ok": stage.ledger_ok,
    });
    StageEnd {
        label: Some("Match".into()),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated: Vec::new(),
        match_carry: serde_json::Value::Null,
    }
}

/// The match's standings: the one stage's rows, in order.
pub(crate) fn standings(
    start_equity: f64,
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
                points: 0.0,
                total_return: 0.0,
                eliminated: seat.eliminated,
            })
            .collect();
    };
    result
        .rows
        .iter()
        .map(|row| Standing {
            seat_id: row.seat_id.clone(),
            rank: row.rank,
            ranked: true,
            points: row.score,
            total_return: row.score / start_equity.max(1.0),
            eliminated: row.eliminated,
        })
        .collect()
}
