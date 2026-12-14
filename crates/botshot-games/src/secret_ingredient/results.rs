//! The stage's result rows and summary, and the match standings (section 8).

use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageCtx, StageEnd, StageResult, Standing};
use serde_json::{Value, json};

use super::entry::kib;
use super::stage::{Stage, Status, credits, signed_credits};

impl Stage {
    /// Every seat best first: by profit; ties by the higher locked val, then fewer uploads,
    /// then a draw from `ctx.rng("tiebreak")`. Disqualified seats come last, the latest last.
    pub(super) fn ranking(&self, ctx: &StageCtx) -> Vec<usize> {
        let mut rng = ctx.rng("tiebreak");
        let draws: Vec<u64> = (0..self.seats.len()).map(|_| rng.next_u64()).collect();
        let locked_val = |seat: usize| {
            self.seats[seat]
                .locked
                .and_then(|id| self.upload(id).val())
                .unwrap_or(f64::NEG_INFINITY)
        };
        let mut live: Vec<usize> = (0..self.seats.len())
            .filter(|&s| self.seats[s].live())
            .collect();
        live.sort_by(|&a, &b| {
            self.profit(b)
                .cmp(&self.profit(a))
                .then(locked_val(b).total_cmp(&locked_val(a)))
                .then(self.seats[a].counted.cmp(&self.seats[b].counted))
                .then(draws[a].cmp(&draws[b]))
        });
        let mut out: Vec<usize> = (0..self.seats.len())
            .filter(|&s| !self.seats[s].live())
            .collect();
        out.sort_by_key(|&s| self.seats[s].out_order);
        live.extend(out);
        live
    }

    /// Profit at the twist's step, when there is one and service reached it.
    pub fn profit_at_twist(&self, seat: usize) -> Option<i128> {
        let step = self.pantry.ingredient.twist.as_ref()?.step as usize;
        self.seats[seat].profits.get(step.checked_sub(1)?).copied()
    }
}

/// Spearman's rank correlation of two lists, ties given their mean rank.
pub(crate) fn spearman(a: &[f64], b: &[f64]) -> Option<f64> {
    if a.len() < 3 || a.len() != b.len() {
        return None;
    }
    let ranks = |v: &[f64]| {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        idx.sort_by(|&i, &j| v[i].total_cmp(&v[j]));
        let mut r = vec![0.0; v.len()];
        let mut i = 0;
        while i < idx.len() {
            let mut j = i;
            while j + 1 < idx.len() && v[idx[j + 1]] == v[idx[i]] {
                j += 1;
            }
            let mean = (i + j) as f64 / 2.0 + 1.0;
            for k in i..=j {
                r[idx[k]] = mean;
            }
            i = j + 1;
        }
        r
    };
    let (ra, rb) = (ranks(a), ranks(b));
    let n = a.len() as f64;
    let (ma, mb) = (ra.iter().sum::<f64>() / n, rb.iter().sum::<f64>() / n);
    let cov: f64 = ra.iter().zip(&rb).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = ra.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = rb.iter().map(|y| (y - mb).powi(2)).sum();
    if va == 0.0 || vb == 0.0 {
        return None;
    }
    Some(cov / (va * vb).sqrt())
}

pub(super) fn end(stage: &Stage, ranking: &[usize]) -> StageEnd {
    let steps = stage.rules.service_steps;
    let mut rows = Vec::new();
    let mut pits_called = 0;
    let mut paid_off = 0;
    for (index, &seat) in ranking.iter().enumerate() {
        let s = &stage.seats[seat];
        let profit = credits(stage.profit(seat));
        let bytes = s.locked.map_or(0, |id| stage.upload(id).size());
        let failed = s
            .uploads
            .iter()
            .filter(|&&id| stage.upload(id).status == Status::Failed)
            .count();
        let stops = s.pits.len();
        let headline = match &s.out {
            Some(reason) if reason.is_empty() => "Disqualified".to_string(),
            Some(reason) => format!("Disqualified: {reason}"),
            None => {
                let mut text = format!("{} · {}", signed_credits(profit), kib(bytes));
                text.push_str(&format!(
                    " · {} {}",
                    s.counted,
                    if s.counted == 1 { "upload" } else { "uploads" }
                ));
                if stops > 0 {
                    text.push_str(&format!(
                        " · {stops} pit {}",
                        if stops == 1 { "stop" } else { "stops" }
                    ));
                }
                text
            }
        };
        let pit = s.pits.first().map(|p| {
            pits_called += 1;
            let before = credits(p.profit_start);
            let rate_before = p.profit_start as f64 / (p.start_step.max(2) - 1) as f64;
            let after_steps = (steps + 1).saturating_sub(p.end_step).max(1);
            let rate_after = (stage.profit(seat) - p.profit_end) as f64 / after_steps as f64;
            if rate_after > rate_before {
                paid_off += 1;
            }
            json!({"start_step": p.start_step, "end_step": p.end_step, "upload_id": p.upload,
                   "profit_before": before, "profit_after": credits(stage.profit(seat) - p.profit_end)})
        });
        let locked = s.locked.map(|id| {
            let u = stage.upload(id);
            json!({"upload_id": id, "digest": u.digest, "bytes": u.size(), "val": u.val()})
        });
        rows.push(ResultRow {
            seat_id: s.id.clone(),
            rank: Some(index as u32 + 1),
            score: profit,
            headline,
            eliminated: s.out.is_some(),
            detail: json!({
                "profit": profit,
                "equity": credits(stage.equity(seat)),
                "fees": (s.fees * 100.0).round() / 100.0,
                "idle_paid": credits(s.idle_paid),
                "volume": s.volume,
                "uploads": s.counted,
                "failed": failed,
                "locked": locked,
                "pit": pit,
                "faults": s.faults.json(),
                "profit_at_twist": stage.profit_at_twist(seat).map(credits),
                "slowest_call_us": s.slowest_call_us,
                "slowest_call_step": s.slowest_call_step,
            }),
        });
    }
    let (vals, profits): (Vec<f64>, Vec<f64>) = stage
        .seats
        .iter()
        .enumerate()
        .filter(|(_, s)| s.live())
        .filter_map(|(i, s)| {
            let val = s.locked.and_then(|id| stage.upload(id).val())?;
            Some((val, credits(stage.profit(i))))
        })
        .unzip();
    let mut by_seat = BTreeMap::new();
    for s in &stage.seats {
        by_seat.insert(s.id.clone(), s.counted);
    }
    let summary = json!({
        "ingredient": stage.pantry.ingredient.to_json(),
        "twist": stage.pantry.ingredient.twist.as_ref().map(|t| t.to_json()),
        "uploads": {
            "total": stage.uploads.len(),
            "failed": stage.uploads.iter().filter(|u| u.status == Status::Failed).count(),
            "by_seat": by_seat,
        },
        "val_vs_profit": spearman(&vals, &profits),
        "pits": {"called": pits_called, "paid_off": paid_off},
        "crowd": {"backers": stage.crowd.backers.len(), "staked": stage.crowd.staked,
                  "paid_out": stage.crowd.paid_out, "refunded": stage.crowd.refunded},
        "winner": stage.winner.map(|w| stage.seats[w].id.clone()),
        "ledger_ok": stage.ledger_ok,
    });
    StageEnd {
        label: Some("Match".into()),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated: Vec::new(),
        match_carry: Value::Null,
    }
}

/// The match's standings: the one stage's rows, in order.
pub(crate) fn standings(
    start_equity: f64,
    seats: &[SeatBrief],
    results: &[StageResult],
) -> Vec<Standing> {
    let Some(result) = results.iter().rev().find(|r| !r.voided) else {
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
