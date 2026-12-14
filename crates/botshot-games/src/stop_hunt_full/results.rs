//! A round's result rows and summary, what the match carries to the next round, and the match
//! standings (`docs/games/stop-hunt.md`, section 8).

use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::{Value, json};

use super::bracket::DecidedBy;
use super::stage::{Stage, credits, round3};

/// `m:ss` of the show clock from the bout's start.
fn clock_text(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

pub(super) fn end(stage: &mut Stage) -> StageEnd {
    let mut rows = Vec::new();
    let mut eliminated = Vec::new();
    let mut by_count: BTreeMap<&'static str, usize> =
        DecidedBy::ALL.iter().map(|b| (b.as_str(), 0)).collect();
    let mut ko_steps = Vec::new();
    let mut hunters_spent = 0;
    for mt in &stage.matches {
        if let Some(by) = mt.by {
            *by_count.entry(by.as_str()).or_insert(0) += 1;
            if matches!(by, DecidedBy::Knockout | DecidedBy::DoubleKnockout) {
                ko_steps.extend(mt.ended_step);
            }
        }
        for mk in &mt.markets {
            if mk.hunter.as_ref().is_some_and(|h| h.spent.is_some()) {
                hunters_spent += 1;
            }
        }
        let at = |step: Option<u64>| clock_text(step.unwrap_or(0) * stage.rules.step_ms);
        for (x, seat) in [(0usize, mt.a), (1, mt.b)] {
            let Some(seat) = seat else {
                continue;
            };
            let s = &stage.seats[seat];
            let opponent = if x == 0 { mt.b } else { mt.a };
            let opponent_name = opponent.map(|o| stage.seats[o].name.clone());
            let won = mt.winner == Some(seat);
            let out = !won;
            if out {
                eliminated.push(s.id.clone());
            }
            let other = opponent_name.clone().unwrap_or_default();
            let headline = match (mt.by, won) {
                (Some(DecidedBy::Bye), _) => "Bye".to_string(),
                (Some(DecidedBy::Knockout | DecidedBy::DoubleKnockout), true) => {
                    format!("Beat {other} · KO at {}", at(mt.ended_step))
                }
                (Some(DecidedBy::Knockout | DecidedBy::DoubleKnockout), false) => {
                    format!("Knocked out by {other} at {}", at(mt.ended_step))
                }
                (Some(DecidedBy::Equity), true) => format!("Beat {other} on equity"),
                (Some(DecidedBy::Equity), false) => format!("Lost to {other} on equity"),
                (Some(DecidedBy::Tiebreak), true) => format!("Beat {other} on the tiebreak"),
                (Some(DecidedBy::Tiebreak), false) => format!("Lost to {other} on the tiebreak"),
                (Some(DecidedBy::Walkover), true) => format!("Walkover against {other}"),
                (Some(DecidedBy::Walkover), false) => "Trader failed to load".to_string(),
                (Some(DecidedBy::Disqualified), true) => format!("Through: {other} disqualified"),
                (Some(DecidedBy::Disqualified), false) => "Disqualified".to_string(),
                (None, _) => "Not played".to_string(),
            };
            let market = mt.markets.get(x);
            let equity = market.map(|m| credits(m.trader_equity()));
            // The Hunter this seat sent plays in the other market.
            let hunter = mt.markets.get(1 - x).and_then(|m| {
                m.hunter.as_ref().map(|h| {
                    json!({"notional_used": credits(h.notional_units),
                           "max_position": h.max_abs_position,
                           "loss": credits(h.max_loss_units.max(0)),
                           "spent": h.spent.map(|(step, cause)| json!({"step": step,
                                                                     "cause": cause.as_str()}))})
                })
            });
            let knockout = mt.knockouts.iter().find(|(k, _, _)| *k == x).map(|(_, l, _)| {
                json!({"step": l.step, "equity": l.equity, "maintenance": l.maintenance})
            });
            let faults =
                json!({"trader": s.trader.faults.json(), "hunter": s.hunter.faults.json()});
            let detail = json!({
                "match": mt.number,
                "opponent": opponent.map(|o| stage.seats[o].id.clone()),
                "by": mt.by.map(DecidedBy::as_str), "step": mt.ended_step,
                "equity": equity, "e0": market.map(|m| credits(m.trader.e0)),
                "min_health": market.map(|m| round3(m.trader.min_health)),
                "bleed_paid": market.map(|m| credits(m.trader.bleed_units)),
                "rejects": market.map(|m| m.trader.rejects),
                "faults": faults, "hunter": hunter, "knockout": knockout,
            });
            rows.push(ResultRow {
                seat_id: s.id.clone(),
                rank: None,
                score: equity.unwrap_or(0.0),
                headline,
                eliminated: out,
                detail,
            });
        }
    }
    let mean_ko = if ko_steps.is_empty() {
        Value::Null
    } else {
        json!(round3(
            ko_steps.iter().sum::<u64>() as f64 / ko_steps.len() as f64
        ))
    };
    let crowd = &stage.crowd;
    let summary = json!({
        "round": stage.round, "matches": stage.matches.len(), "by": by_count,
        "hunters_spent": hunters_spent, "mean_ko_step": mean_ko,
        "crowd": {"pickers": crowd.pickers.len(), "staked": crowd.staked,
                  "paid_out": crowd.paid_out, "refunded": crowd.refunded},
        "champion": stage.bracket.champion(),
        "ledger_ok": stage.ledger_ok,
    });
    let match_carry = json!({"bracket": stage.bracket.to_json(), "crowd": stage.crowd.carry()});
    StageEnd {
        label: Some(stage.round_label()),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated,
        match_carry,
    }
}

/// Champion 1, finalist 2, then by the round a seat went out in, later first; seats out in the
/// same round share a rank.
pub(crate) fn standings(seats: &[SeatBrief], results: &[StageResult]) -> Vec<Standing> {
    let played: Vec<&StageResult> = results.iter().filter(|r| !r.voided).collect();
    let entered: Vec<&SeatBrief> = seats.iter().filter(|s| s.entry.is_some()).collect();
    if played.is_empty() {
        return entered
            .iter()
            .map(|seat| Standing {
                seat_id: seat.id.clone(),
                rank: None,
                ranked: false,
                points: 0.0,
                total_return: 0.0,
                eliminated: seat.eliminated,
            })
            .collect();
    }
    // For each seat: rounds won, and the round it went out in (None while still in).
    let mut won: BTreeMap<&str, u32> = BTreeMap::new();
    let mut out_in: BTreeMap<&str, u32> = BTreeMap::new();
    for (i, result) in played.iter().enumerate() {
        for row in &result.rows {
            if row.eliminated {
                out_in.insert(row.seat_id.as_str(), i as u32 + 1);
            } else {
                *won.entry(row.seat_id.as_str()).or_insert(0) += 1;
            }
        }
    }
    // Still in: the champion when the bracket is done, otherwise a live seat.
    let key = |id: &str| -> (u32, u32) {
        match out_in.get(id) {
            None => (u32::MAX, won.get(id).copied().unwrap_or(0)),
            Some(&round) => (round, won.get(id).copied().unwrap_or(0)),
        }
    };
    let mut order: Vec<&SeatBrief> = entered.clone();
    order.sort_by(|x, y| key(&y.id).cmp(&key(&x.id)).then(x.id.cmp(&y.id)));
    let mut out = Vec::new();
    let mut rank = 0;
    let mut last = None;
    for (i, seat) in order.iter().enumerate() {
        let k = key(&seat.id);
        let played_any =
            won.contains_key(seat.id.as_str()) || out_in.contains_key(seat.id.as_str());
        if last != Some(k) {
            rank = i as u32 + 1;
            last = Some(k);
        }
        out.push(Standing {
            seat_id: seat.id.clone(),
            rank: played_any.then_some(rank),
            ranked: played_any,
            points: k.1 as f64,
            total_return: 0.0,
            eliminated: out_in.contains_key(seat.id.as_str()) || seat.eliminated,
        });
    }
    out
}
