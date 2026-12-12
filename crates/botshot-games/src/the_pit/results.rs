//! Ranking a round and the match, the round's result rows and summary, what each seat carries,
//! and the match standings.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use botshot_kit::{ResultRow, SeatBrief, StageEnd, StageResult, Standing};
use serde_json::{Value, json};

use super::stage::Stage;

/// One seat, as the round's ranking sees it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RoundRank {
    pub seat: usize,
    pub out: bool,
    pub points: i64,
    pub done_beat: Option<u32>,
    pub supplied: i64,
    pub draw: u64,
}

/// One seat, as the match board sees it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MatchRank {
    pub seat: usize,
    pub out: bool,
    pub points: i64,
    pub rounds_done: u32,
    pub done_beats: u32,
    pub supplied: i64,
    pub draw: u64,
}

/// Round points, then the earlier done beat (never done is last), then supplied, then the
/// draw. Disqualified seats last.
pub(crate) fn rank_round(rows: &[RoundRank]) -> Vec<usize> {
    let mut sorted: Vec<&RoundRank> = rows.iter().collect();
    sorted.sort_by(|a, b| {
        a.out
            .cmp(&b.out)
            .then(b.points.cmp(&a.points))
            .then(cmp_done(a.done_beat, b.done_beat))
            .then(b.supplied.cmp(&a.supplied))
            .then(a.draw.cmp(&b.draw))
    });
    sorted.into_iter().map(|r| r.seat).collect()
}

fn cmp_done(a: Option<u32>, b: Option<u32>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// Match points, then rounds done, then the smaller sum of done beats, then supplied, then the
/// draw. Seats out last.
pub(crate) fn rank_match(rows: &[MatchRank]) -> Vec<usize> {
    let mut sorted: Vec<&MatchRank> = rows.iter().collect();
    sorted.sort_by(|a, b| {
        a.out
            .cmp(&b.out)
            .then(b.points.cmp(&a.points))
            .then(b.rounds_done.cmp(&a.rounds_done))
            .then(a.done_beats.cmp(&b.done_beats))
            .then(b.supplied.cmp(&a.supplied))
            .then(a.draw.cmp(&b.draw))
    });
    sorted.into_iter().map(|r| r.seat).collect()
}

fn match_carry(stage: &Stage) -> Value {
    json!({"crowd": stage.crowd.carry(), "next_offer": stage.next_offer,
           "next_msg": stage.next_msg, "next_deal": stage.next_deal})
}

pub(super) fn end(stage: &Stage) -> StageEnd {
    let ranking = stage.round_ranking();
    let book = stage.book();
    let mut rows = Vec::new();
    let mut carry = BTreeMap::new();
    for (index, &seat) in ranking.iter().enumerate() {
        let s = &stage.seats[seat];
        let b = s.book.expect("dealt");
        let p = stage.points(seat);
        let done_beat = book.done_beat[b];
        let missing_end = super::deal::total(&book.missing(b));
        let deals = s.stats.deals;
        let plural = |n: u32| if n == 1 { "deal" } else { "deals" };
        let headline = match (&s.disqualified, done_beat) {
            (Some((reason, _)), _) => format!("Disqualified ({reason}) · {} pts", p.round()),
            (None, Some(beat)) => format!(
                "Complete in beat {beat} · {} pts · {deals} {}",
                p.round(),
                plural(deals)
            ),
            (None, None) => format!(
                "{missing_end} short · {} pts · {deals} {}",
                p.round(),
                plural(deals)
            ),
        };
        rows.push(ResultRow {
            seat_id: s.id.clone(),
            rank: Some(index as u32 + 1),
            score: p.round() as f64,
            headline,
            eliminated: s.disqualified.is_some(),
            detail: json!({
                "gained": p.gained, "supplied": p.supplied, "done": p.done, "early": p.early,
                "done_beat": done_beat, "missing_end": missing_end, "deals": deals,
                "offers": s.stats.offers, "accepts": s.stats.accepts,
                "refused": s.stats.refused, "claims": s.stats.claims, "bluffs": s.stats.bluffs,
                "calls": s.usage.calls, "late": s.usage.late, "invalid": s.usage.invalid,
                "repaired": s.usage.repaired,
                "tokens": s.usage.tokens, "cost_usd": s.usage.cost_usd,
            }),
        });
        let mut next = s.carry.clone();
        next.match_points += p.round();
        next.rounds_done += u32::from(done_beat.is_some());
        next.done_beats += done_beat.unwrap_or(0);
        next.supplied += p.supplied;
        next.claims += s.round_claims.0;
        next.honest_claims += s.round_claims.1;
        carry.insert(s.id.clone(), next.json());
    }
    let payout = stage.payout.clone();
    let bluffs: u32 = stage.seats.iter().map(|s| s.stats.bluffs).sum();
    let units_moved: i64 = book
        .deals
        .iter()
        .map(|d| super::deal::total(&d.gave) + super::deal::total(&d.got))
        .sum();
    let tiebreak: BTreeMap<&String, u64> = stage
        .seats
        .iter()
        .zip(&stage.draw)
        .map(|(s, d)| (&s.id, *d))
        .collect();
    let summary = json!({
        "round": stage.round,
        "commitment": stage.commitment.as_ref().map(|c| c.0.digest.clone()),
        "seal_checked": stage.seal_holds(),
        "plan_swaps": stage.plan.len(),
        "deals": book.deals.len(),
        "units_moved": units_moved,
        "done": ranking.iter().filter(|&&s| stage.is_done(s)).count(),
        "bluffs": bluffs,
        "order_like": stage.order_like,
        "ended_by": stage.ended_by,
        "winner": stage.winner.map(|w| stage.seats[w].id.clone()),
        "crowd": {
            "posts": stage.crowd.posts_this_round, "paid": stage.crowd.paid_this_round,
            "backers": stage.crowd.backers(),
            "pot_paid": payout.as_ref().map_or(0, |p| p.paid.values().sum::<i64>()),
            "carried": payout.as_ref().map_or(0, |p| p.carried),
        },
        "tiebreak": tiebreak,
    });
    StageEnd {
        label: Some(format!("Round {}", stage.round)),
        rows,
        summary,
        carry,
        eliminated: stage
            .seats
            .iter()
            .filter(|s| s.disqualified.is_some())
            .map(|s| s.id.clone())
            .collect(),
        match_carry: match_carry(stage),
    }
}

/// A round the dealer could not deal: no points, nothing carried but the crowd.
pub(super) fn voided(stage: &Stage) -> StageEnd {
    let rows = stage
        .seats
        .iter()
        .filter(|s| s.disqualified.is_none())
        .map(|s| ResultRow {
            seat_id: s.id.clone(),
            rank: None,
            score: 0.0,
            headline: "Round void: no deal".into(),
            eliminated: false,
            detail: json!({"voided": true}),
        })
        .collect();
    StageEnd {
        label: Some(format!("Round {}", stage.round)),
        rows,
        summary: json!({"round": stage.round, "voided": true, "deals": 0}),
        carry: BTreeMap::new(),
        eliminated: Vec::new(),
        match_carry: match_carry(stage),
    }
}

/// The match: points summed over rounds, then rounds done, done beats, supplied and the last
/// round's draw.
pub(crate) fn standings(seats: &[SeatBrief], results: &[StageResult]) -> Vec<Standing> {
    let played: Vec<&StageResult> = results
        .iter()
        .filter(|r| !r.voided && r.summary["voided"] != true)
        .collect();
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
    let draw = &played.last().expect("not empty").summary["tiebreak"];
    let rows: Vec<MatchRank> = entered
        .iter()
        .enumerate()
        .map(|(i, seat)| {
            let mut rank = MatchRank {
                seat: i,
                out: seat.eliminated,
                points: 0,
                rounds_done: 0,
                done_beats: 0,
                supplied: 0,
                draw: draw[&seat.id].as_u64().unwrap_or(u64::MAX),
            };
            for result in &played {
                if let Some(row) = result.rows.iter().find(|r| r.seat_id == seat.id) {
                    rank.points += row.score as i64;
                    if let Some(beat) = row.detail["done_beat"].as_u64() {
                        rank.rounds_done += 1;
                        rank.done_beats += beat as u32;
                    }
                    rank.supplied += row.detail["supplied"].as_i64().unwrap_or(0);
                    rank.out |= row.eliminated;
                }
            }
            rank
        })
        .collect();
    let order = rank_match(&rows);
    order
        .iter()
        .enumerate()
        .map(|(place, &i)| Standing {
            seat_id: entered[i].id.clone(),
            rank: Some(place as u32 + 1),
            ranked: true,
            points: rows[i].points as f64,
            total_return: 0.0,
            eliminated: rows[i].out,
        })
        .collect()
}
