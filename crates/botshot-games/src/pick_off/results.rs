//! The ranking, the stage's result rows and summary, the people's board and the standings.

use std::cmp::Ordering;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::{Value, json};

use super::entry::kib;
use super::market::{Engine, TakerKind, credits, price, round2, signed_credits};
use super::schedule::side_word;
use super::stage::Stage;

/// Live makers by score, then more counted lots, then the smaller pick-off loss, then `lots`
/// (a draw); disqualified makers after them, the earliest out last.
pub fn order(e: &Engine, lots: &[u64]) -> Vec<usize> {
    let mut live: Vec<usize> = (0..e.makers.len()).filter(|&i| !e.makers[i].out).collect();
    live.sort_by(|&a, &b| compare(e, a, b).then(lots[a].cmp(&lots[b])));
    let mut out: Vec<usize> = (0..e.makers.len()).filter(|&i| e.makers[i].out).collect();
    out.sort_by_key(|&i| std::cmp::Reverse(e.makers[i].out_step));
    live.extend(out);
    live
}

fn compare(e: &Engine, a: usize, b: usize) -> Ordering {
    e.score(b)
        .cmp(&e.score(a))
        .then(e.makers[b].counted.cmp(&e.makers[a].counted))
        .then(e.makers[a].picked_loss.cmp(&e.makers[b].picked_loss))
}

/// Two live makers the rules cannot tell apart.
pub fn tied(e: &Engine, a: usize, b: usize) -> bool {
    !e.makers[a].out && !e.makers[b].out && compare(e, a, b) == Ordering::Equal
}

/// A person on the crowd board: taker index, name, extracted in units, trades, tips.
pub struct Person(pub usize, pub String, pub i128, pub u32, pub usize);

impl Person {
    pub fn row_at(&self, rank: usize) -> Value {
        json!({"rank": rank, "name": self.1, "extracted": credits(self.2), "trades": self.3,
               "tipped": self.4})
    }
}

/// Spectators who opened an account and were not kicked: by extracted, then fewer trades,
/// then earlier join.
pub fn people(e: &Engine) -> Vec<Person> {
    let mut out: Vec<(Person, u64)> = e
        .takers
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TakerKind::Spectator && !t.kicked && t.account.is_some())
        .map(|(i, t)| {
            (
                Person(i, t.name.clone(), e.extracted(i), t.trades, t.tips.len()),
                t.joined_ms,
            )
        })
        .collect();
    out.sort_by(|a, b| {
        b.0.2
            .cmp(&a.0.2)
            .then(a.0.3.cmp(&b.0.3))
            .then(a.1.cmp(&b.1))
            .then(a.0.0.cmp(&b.0.0))
    });
    out.into_iter().map(|(p, _)| p).collect()
}

/// Rows with ranks filled in, for the board and the summary.
pub fn people_rows(e: &Engine) -> Vec<Value> {
    people(e)
        .iter()
        .enumerate()
        .map(|(n, p)| p.row_at(n + 1))
        .collect()
}

fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

pub(super) fn end(stage: &Stage, order: &[usize]) -> StageEnd {
    let e = &stage.e;
    let volume_all = e.volume.max(1);
    let rows: Vec<ResultRow> = order
        .iter()
        .enumerate()
        .map(|(place, &i)| {
            let m = &e.makers[i];
            let seat = &stage.seats[i];
            let rank = place + 1;
            let score = credits(e.score(i));
            let share = m.volume as f64 / volume_all as f64;
            let size = if seat.bytes > 0 {
                format!(" · {}", kib(seat.bytes))
            } else {
                String::new()
            };
            let steps = e.step.max(1) as f64;
            ResultRow {
                seat_id: m.seat_id.clone(),
                rank: Some(rank as u32),
                score,
                headline: format!(
                    "{} · {} · {:.0} % of flow{size}",
                    ordinal(rank),
                    signed_credits(score),
                    share * 100.0
                ),
                eliminated: m.out,
                detail: json!({
                    "profit": credits(e.profit(i)),
                    "bonus": credits(m.bonus),
                    "counted": m.counted,
                    "share": round2(share),
                    "volume": m.volume,
                    "picked_off": {"lots": m.picked_lots, "loss": credits(m.picked_loss)},
                    "jumps": m.jumps.iter().map(|(id, before, loss)| json!({
                        "id": id, "position_before": before, "loss": credits(*loss)}))
                        .collect::<Vec<_>>(),
                    "inventory_end": e.position(m.account),
                    "uptime": round2(m.uptime_steps as f64 / steps),
                    "faults": m.faults.json(),
                    "dark": m.dark,
                    "model_bytes": seat.bytes,
                    "digest": seat.digest,
                    "house_id": seat.house_id,
                }),
            }
        })
        .collect();
    let jumps: Vec<Value> = e
        .jumps_done
        .iter()
        .map(|j| {
            json!({"id": j.id, "step": j.step, "pct": round2(j.pct), "from": price(j.from),
                   "to": price(j.to), "tipped": j.tipped.len(),
                   "tipped_take": credits(j.tipped_take)})
        })
        .collect();
    let mut tipped_people = 0;
    let mut tipped_backfill = 0;
    for tip in &e.tips {
        for account in &tip.drawn {
            match e.taker_index(account).map(|t| e.takers[t].kind) {
                Some(TakerKind::Spectator) => tipped_people += 1,
                _ => tipped_backfill += 1,
            }
        }
    }
    let tipped_take: i128 = e.jumps_done.iter().map(|j| j.tipped_take).sum();
    let spectators: Vec<usize> = (0..e.takers.len())
        .filter(|&t| e.takers[t].kind == TakerKind::Spectator)
        .collect();
    let backfill: Vec<usize> = (0..e.takers.len())
        .filter(|&t| e.takers[t].kind == TakerKind::Backfill)
        .collect();
    let summary = json!({
        "jumps": jumps,
        "tips": {"count": e.tips.len(), "tipped_people": tipped_people,
                 "tipped_backfill": tipped_backfill, "tipped_take": credits(tipped_take)},
        "herds": e.schedule.herds.iter().map(|h| json!({
            "step": h.step, "steps": h.steps, "side": side_word(h.side)})).collect::<Vec<_>>(),
        "crowd": {
            "joined": spectators.len(),
            "traded": spectators.iter().filter(|&&t| e.takers[t].trades > 0).count(),
            "orders": spectators.iter().map(|&t| e.takers[t].orders).sum::<u32>(),
            "volume": spectators.iter().map(|&t| e.takers[t].volume).sum::<i64>(),
            "extracted_total": credits(spectators.iter().map(|&t| e.extracted(t)).sum()),
            "people": people_rows(e),
        },
        "backfill": {
            "peak_on": e.backfill_peak,
            "volume": backfill.iter().map(|&t| e.takers[t].volume).sum::<i64>(),
            "extracted": credits(backfill.iter().map(|&t| e.extracted(t)).sum()),
        },
        "zero_sum_ok": e.ledger.ok,
        "tiebreak": stage.tiebreak,
    });
    StageEnd {
        label: Some("Market".into()),
        rows,
        summary,
        ..StageEnd::default()
    }
}

pub fn standings(maker_cash: f64, seats: &[SeatBrief], results: &[StageResult]) -> Vec<Standing> {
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
            total_return: row.detail["profit"].as_f64().unwrap_or(0.0) / maker_cash.max(1.0),
            eliminated: row.eliminated,
        })
        .collect()
}
