//! A call's result rows, summary and carry-over, and the match standings.

use std::collections::BTreeMap;

use botshot_kit::settings::Read;
use botshot_kit::{ResultRow, Rng, SeatBrief, Settings, StageEnd, StageResult, Standing};
use serde_json::json;

use super::agent;
use super::entry::{signed, thousands};
use super::market;
use super::stage::{Stage, round2};

/// One seat, as ranking sees it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RankIn {
    pub seat_id: String,
    pub bankroll: i64,
    /// The bankroll after the previous call.
    pub previous: i64,
    /// Credits spent on bids over the match.
    pub bids: i64,
}

/// Seats best first: by bankroll; ties to the higher bankroll after the previous call, then to
/// less spent on bids over the match, then to a draw seeded by the seats themselves.
pub(crate) fn rank(rows: &[RankIn]) -> Vec<usize> {
    let mut draw: Vec<usize> = (0..rows.len()).collect();
    let seed = rows
        .iter()
        .flat_map(|r| r.seat_id.bytes())
        .fold(0xCBF2_9CE4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)
        });
    Rng::new(seed, "earnings_call tie").shuffle(&mut draw);
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| {
        let (ra, rb) = (&rows[a], &rows[b]);
        rb.bankroll
            .cmp(&ra.bankroll)
            .then(rb.previous.cmp(&ra.previous))
            .then(ra.bids.cmp(&rb.bids))
            .then(draw[a].cmp(&draw[b]))
    });
    order
}

/// A seat's name and a whole-credit amount.
type Named = Option<(String, i64)>;

/// The best and the worst call results, as names and whole credits.
pub(crate) fn best_worst(rows: &[ResultRow], stage: &Stage) -> (Named, Named) {
    let name = |id: &str| {
        stage
            .seats
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.clone())
            .unwrap_or_default()
    };
    let playing: Vec<&ResultRow> = rows
        .iter()
        .filter(|r| stage.seats.iter().any(|s| s.id == r.seat_id && !s.out))
        .collect();
    let best = playing
        .iter()
        .max_by(|a, b| a.score.total_cmp(&b.score))
        .map(|r| (name(&r.seat_id), r.score.round() as i64));
    let worst = playing
        .iter()
        .min_by(|a, b| a.score.total_cmp(&b.score))
        .map(|r| (name(&r.seat_id), r.score.round() as i64));
    (best, worst)
}

/// The call's end: rows in rank order, the summary, carry-over and eliminations.
pub(super) fn end(stage: &Stage, bankrolls: &BTreeMap<String, i64>) -> StageEnd {
    let ins: Vec<RankIn> = stage
        .seats
        .iter()
        .map(|s| RankIn {
            seat_id: s.id.clone(),
            bankroll: bankrolls[&s.id],
            previous: s.start_cents,
            bids: s.match_bids_cents + s.spent_cents - s.refunds_cents,
        })
        .collect();
    let order = rank(&ins);
    let mut rows = Vec::new();
    let mut carry = BTreeMap::new();
    for (rank, &i) in order.iter().enumerate() {
        let s = &stage.seats[i];
        let bankroll = bankrolls[&s.id];
        let change = bankroll - s.start_cents;
        let bids = s.spent_cents - s.refunds_cents;
        let trading = change + bids;
        let final_position = stage.seat_final_position(i);
        let heard_first = stage
            .answers
            .iter()
            .filter(|a| a.asker.seat_id() == Some(s.id.as_str()))
            .count();
        let mut parts = vec![signed((change as f64 / 100.0).round() as i64)];
        if s.won > 0 {
            parts.push(format!(
                "won {} slot{} for {}",
                s.won,
                if s.won == 1 { "" } else { "s" },
                thousands(bids / 100)
            ));
        }
        if final_position != 0 {
            parts.push(format!(
                "{} {} into the reveal",
                if final_position > 0 { "long" } else { "short" },
                final_position.abs()
            ));
        } else if !s.out {
            parts.push("flat at the reveal".into());
        }
        if s.out {
            parts = vec![format!("out with {}", thousands(bankroll / 100))];
        }
        rows.push(ResultRow {
            seat_id: s.id.clone(),
            rank: Some(rank as u32 + 1),
            score: round2(market::credits(change)),
            headline: parts.join(" · "),
            eliminated: s.out,
            detail: json!({
                "trading": market::credits(trading), "bids": market::credits(s.spent_cents),
                "refunds": market::credits(s.refunds_cents), "won": s.won,
                "heard_first": heard_first, "final_position": final_position,
                "bankroll": market::credits(bankroll),
                "previous_bankroll": market::credits(s.start_cents),
                "match_bids": market::credits(s.match_bids_cents + bids),
                "silent_calls": s.silent_calls,
            }),
        });
        let mut results = s.results.clone();
        if !s.out {
            results.push(agent::result_line(
                stage.call_no,
                &stage.drawn.situation.company,
                change,
            ));
        }
        let keep = results.len().saturating_sub(3);
        carry.insert(
            s.id.clone(),
            json!({"bankroll": bankroll, "previous": s.start_cents,
                   "bids": s.match_bids_cents + bids, "results": results[keep..]}),
        );
    }
    let sit = &stage.drawn.situation;
    let kind = sit.kind();
    let refusals = stage
        .answers
        .iter()
        .filter(|a| a.outcome == "refusal")
        .count();
    let best_question = stage
        .answers
        .iter()
        .filter(|a| a.max_move != 0.0)
        .max_by(|a, b| a.max_move.abs().total_cmp(&b.max_move.abs()))
        .map(|a| json!({"no": a.no, "asker": a.asker.json(), "move_pct": round2(a.max_move * 100.0)}));
    let crowd_balance = stage.rules.crowd_balance * 100;
    let crowd_rows: Vec<(String, String, i64, i64)> = stage
        .crowd
        .values()
        .map(|m| {
            let end = stage.cash_cents(m.account);
            (
                m.id.clone(),
                m.name.clone(),
                end - m.start_cents,
                end - crowd_balance,
            )
        })
        .collect();
    let best_crowd = crowd_rows
        .iter()
        .max_by(|a, b| a.3.cmp(&b.3).then(b.0.cmp(&a.0)))
        .map(|(id, name, _, extracted)| {
            json!({"spectator_id": id, "name": name, "extracted": market::credits(*extracted)})
        });
    let summary = json!({
        "company": sit.company, "ticker": sit.ticker, "kind": kind.as_str(),
        "tone": kind.tone().as_str(), "open": stage.drawn.open, "v": stage.drawn.v,
        "last_before_reveal": stage.last_before_reveal.map(round2),
        "answers": stage.answers.len(), "refusals": refusals, "blocked": stage.blocked,
        "pot": market::credits(stage.pot_to_house), "house": market::credits(stage.books.house),
        "crowd": {
            "extracted": market::credits(crowd_rows.iter().map(|r| r.2).sum::<i64>()),
            "best": best_crowd,
        },
        "best_question": best_question,
        "ledger": stage.ledger_check,
    });
    StageEnd {
        label: Some(format!("Call {}: {}", stage.call_no, sit.company)),
        rows,
        summary,
        carry,
        eliminated: stage
            .seats
            .iter()
            .filter(|s| s.out_now)
            .map(|s| s.id.clone())
            .collect(),
        match_carry: stage.books.json(),
    }
}

impl Stage {
    /// The position a seat held when trading stopped, before settlement made it cash.
    pub fn seat_final_position(&self, seat: usize) -> i64 {
        self.final_positions
            .get(&self.seats[seat].id)
            .copied()
            .unwrap_or(0)
    }
}

/// The match's standings: the latest call's bankrolls, with the page's tie-breaks.
pub(crate) fn standings(
    settings: &Settings,
    seats: &[SeatBrief],
    results: &[StageResult],
) -> Vec<Standing> {
    let start = settings.int("start_bankroll").max(1) as f64;
    let Some(result) = results.iter().rev().find(|r| !r.voided) else {
        return seats
            .iter()
            .filter(|seat| seat.entry.is_some())
            .map(|seat| Standing {
                seat_id: seat.id.clone(),
                rank: None,
                ranked: false,
                points: start,
                total_return: 0.0,
                eliminated: seat.eliminated,
            })
            .collect();
    };
    let num = |row: &ResultRow, key: &str| row.detail[key].as_f64().unwrap_or(0.0);
    let ins: Vec<RankIn> = result
        .rows
        .iter()
        .map(|row| RankIn {
            seat_id: row.seat_id.clone(),
            bankroll: (num(row, "bankroll") * 100.0).round() as i64,
            previous: (num(row, "previous_bankroll") * 100.0).round() as i64,
            bids: (num(row, "match_bids") * 100.0).round() as i64,
        })
        .collect();
    rank(&ins)
        .into_iter()
        .enumerate()
        .map(|(place, i)| {
            let row = &result.rows[i];
            let bankroll = num(row, "bankroll");
            Standing {
                seat_id: row.seat_id.clone(),
                rank: Some(place as u32 + 1),
                ranked: true,
                points: bankroll,
                total_return: bankroll / start - 1.0,
                eliminated: seats.iter().any(|s| s.id == row.seat_id && s.eliminated)
                    || row.eliminated,
            }
        })
        .collect()
}
