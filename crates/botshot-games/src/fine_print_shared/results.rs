//! The match's result rows and summary, and the standings read back from them.

use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::{Value, json};

use super::stage::{Stage, ordinal, points_text};

/// Notional-weighted slippage in basis points over `(sum, notional)` pairs.
fn slippage_bps(parts: impl Iterator<Item = (f64, f64)>) -> Option<f64> {
    let (sum, notional) = parts.fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    (notional > 0.0).then(|| (sum / notional * 100.0).round() / 100.0)
}

pub(super) fn end(stage: &Stage) -> StageEnd {
    let order = stage.ranked_seats();
    let mut rows = Vec::new();
    for (index, &seat) in order.iter().enumerate() {
        let s = &stage.seats[seat];
        let ranks: Vec<String> = (1..=stage.rules.heats)
            .map(|h| s.heats.get(&h).map_or("–".to_string(), |x| ordinal(x.rank)))
            .collect();
        let headline = match &s.out {
            Some(reason) => format!("Disqualified ({reason}) · {} pts", points_text(s.points)),
            None => format!(
                "{} · {} pts · heats {}",
                ordinal(index + 1),
                points_text(s.points),
                ranks.join(", ")
            ),
        };
        let heats: Vec<Value> = s
            .heats
            .iter()
            .map(|(h, x)| {
                json!({"heat": h, "score": x.score, "band": [x.band.0, x.band.1],
                       "rank": x.rank, "points": x.points, "prompt_version": x.prompt_version,
                       "prompt_digest": x.prompt_digest, "copy_of": x.copy_of,
                       "copies": x.copies})
            })
            .collect();
        rows.push(ResultRow {
            seat_id: s.id.clone(),
            rank: Some(index as u32 + 1),
            score: s.points,
            headline,
            eliminated: s.out.is_some(),
            detail: json!({
                "points": s.points, "versions": s.versions.len(),
                "slippage_bps": slippage_bps(s.heats.values().map(|x| x.slippage)),
                "answers": s.answers.json(), "heats": heats,
                "calls": s.calls, "tokens": s.tokens, "cost_usd": s.cost_usd,
            }),
        });
    }
    let heats: Vec<Value> = stage
        .done
        .iter()
        .map(|d| {
            json!({"heat": d.n, "tries": d.tries, "winner": d.winners,
                   "fair_start": d.fair_start, "fair_end": d.fair_end, "regimes": d.regimes,
                   "pool": d.pool, "paid": d.pool_paid})
        })
        .collect();
    let copycat: Vec<Value> = stage
        .copycat
        .iter()
        .map(|r| {
            let score = |id: &str| {
                stage
                    .seat_index(id)
                    .and_then(|i| stage.seats[i].heats.get(&r.heat))
                    .map(|x| x.score)
            };
            let slip = |id: &str| {
                stage
                    .seat_index(id)
                    .and_then(|i| stage.seats[i].heats.get(&r.heat))
                    .and_then(|x| slippage_bps(std::iter::once(x.slippage)))
            };
            // The field: seats whose prompt that heat matched no other seat's.
            let field = slippage_bps(stage.seats.iter().filter_map(|s| {
                let x = s.heats.get(&r.heat)?;
                let shared = stage.seats.iter().any(|o| {
                    o.id != s.id
                        && o.heats
                            .get(&r.heat)
                            .is_some_and(|y| y.prompt_digest == x.prompt_digest)
                });
                (!shared).then_some(x.slippage)
            }));
            json!({"heat": r.heat, "copier": r.copier, "leader": r.leader,
                   "leader_score": score(&r.leader), "copier_score": score(&r.copier),
                   "leader_slippage_bps": slip(&r.leader), "field_slippage_bps": field})
        })
        .collect();
    let crowd = stage.crowd.as_ref().map(|c| {
        let pot_paid: i64 = stage.pot_paid.as_ref().map_or(0, |p| p.paid.values().sum());
        json!({"spectators": c.fans.len(), "overwrites": c.overwrites, "fees": c.fees,
               "pot": stage.pot_paid.as_ref().map_or(0, |p| p.pot), "pot_paid": pot_paid,
               "picks_staked": c.picks_staked, "picks_paid": c.picks_paid,
               "blanked": c.blanked, "blocked": c.blocked})
    });
    let usage: BTreeMap<&String, Value> = stage
        .usage
        .iter()
        .map(|(k, (calls, tokens, cost))| {
            (
                k,
                json!({"calls": calls, "tokens": tokens, "cost_usd": cost}),
            )
        })
        .collect();
    let tiebreak: BTreeMap<&String, u64> = stage.seats.iter().map(|s| (&s.id, s.draw)).collect();
    let summary = json!({
        "calls": {"decide": stage.decide_calls, "rewrite": stage.rewrite_calls},
        "heats": heats,
        "copycat": copycat,
        "crowd": crowd,
        "usage": usage,
        "tiebreak": tiebreak,
        "tiebreak_used": stage.tiebreak_used,
    });
    StageEnd {
        label: Some("Match".into()),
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

/// One stage holds the match: its rows are the standings.
pub(crate) fn standings(seats: &[SeatBrief], results: &[StageResult]) -> Vec<Standing> {
    let played = results
        .iter()
        .rev()
        .find(|r| !r.voided && !r.rows.is_empty());
    let entered = seats.iter().filter(|s| s.entry.is_some());
    let Some(result) = played else {
        return entered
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
    let mut out: Vec<Standing> = result
        .rows
        .iter()
        .map(|row| Standing {
            seat_id: row.seat_id.clone(),
            rank: row.rank,
            ranked: row.rank.is_some(),
            points: row.score,
            total_return: row.detail["heats"]
                .as_array()
                .map_or(0.0, |h| h.iter().filter_map(|x| x["score"].as_f64()).sum()),
            eliminated: row.eliminated,
        })
        .collect();
    for seat in entered {
        if !out.iter().any(|s| s.seat_id == seat.id) {
            out.push(Standing {
                seat_id: seat.id.clone(),
                rank: None,
                ranked: false,
                points: 0.0,
                total_return: 0.0,
                eliminated: seat.eliminated,
            });
        }
    }
    out
}
