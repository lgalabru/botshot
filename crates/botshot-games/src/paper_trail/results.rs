//! The stage's end (`docs/games/paper-trail.md`, sections 8 and 11): the readers' ranking and
//! result rows, the people's ranking (`pt.people`), the audit (`pt.audit`) and the standings.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::{
    DocEventDraft, ResultRow, SeatBrief, StageCtx, StageEnd, StageResult, Standing, Visibility,
};
use serde_json::{Value, json};

use super::code_text;
use super::lottery::{self, Candidate};
use super::stage::{By, Stage, money, round2};
use super::tape::{Row, RowKind};

/// A lead this long, for two person insiders of different codes, makes a seat a suspect.
const SUSPECT_LEAD_S: f64 = 60.0;
/// Tape rows the audit shows before a suspect lead.
const ROWS_BEFORE: usize = 10;

fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// `1,040` or `−310`.
fn whole(x: f64) -> String {
    let text = money(x.round());
    text.trim_end_matches(".00").to_string()
}

impl Stage {
    /// Ranks: score, last round score, fewer late and invalid calls, smaller file; then a seat
    /// whose reader is a seated house reader's own file ranks below that house seat; then a draw
    /// from `ctx.rng("tiebreak")`. Every tie is announced as a ruling and kept in `ties`, by seat.
    /// Disqualified seats come last.
    fn rank(&mut self, ctx: &mut StageCtx) -> (Vec<usize>, BTreeMap<usize, Value>) {
        let key = |s: &super::stage::Seat| {
            (
                s.out,
                -s.score,
                -s.round_scores.last().copied().unwrap_or(0.0),
                s.faults.late + s.faults.invalid,
                s.bytes,
            )
        };
        let mut order: Vec<usize> = (0..self.seats.len()).collect();
        order.sort_by(|&a, &b| {
            let (ka, kb) = (key(&self.seats[a]), key(&self.seats[b]));
            ka.0.cmp(&kb.0)
                .then(ka.1.total_cmp(&kb.1))
                .then(ka.2.total_cmp(&kb.2))
                .then(ka.3.cmp(&kb.3))
                .then(ka.4.cmp(&kb.4))
                .then(a.cmp(&b))
        });
        let mut out = Vec::new();
        let mut ties = BTreeMap::new();
        let mut i = 0;
        while i < order.len() {
            let mut j = i + 1;
            while j < order.len() && key(&self.seats[order[j]]) == key(&self.seats[order[i]]) {
                j += 1;
            }
            let mut group = order[i..j].to_vec();
            if group.len() > 1 {
                // Copies of a house reader in the group go below it; the rest are drawn.
                let copies: Vec<usize> = group
                    .iter()
                    .copied()
                    .filter(|&s| self.copies_house(s, &group))
                    .collect();
                let mut drawn: Vec<usize> = group
                    .iter()
                    .copied()
                    .filter(|s| !copies.contains(s))
                    .collect();
                let mut below = copies.clone();
                if drawn.len() > 1 {
                    self.tiebreak.shuffle(&mut drawn);
                }
                if below.len() > 1 {
                    self.tiebreak.shuffle(&mut below);
                }
                group = drawn.iter().chain(&below).copied().collect();
                let names: Vec<&str> = group.iter().map(|&s| self.seats[s].name.as_str()).collect();
                let text = if copies.is_empty() {
                    format!("Tie on score: {} wins the draw.", names[0])
                } else {
                    let copied: Vec<&str> = copies
                        .iter()
                        .map(|&s| self.seats[s].name.as_str())
                        .collect();
                    format!(
                        "Tie on score: {} {} the house's own file, so {} below it.",
                        copied.join(" and "),
                        if copies.len() == 1 { "plays" } else { "play" },
                        if copies.len() == 1 {
                            "it ranks"
                        } else {
                            "they rank"
                        }
                    )
                };
                let ids: Vec<&str> = group.iter().map(|&s| self.seats[s].id.as_str()).collect();
                let data = json!({"seat_id": self.seats[group[0]].id, "text": text, "order": names,
                                  "seats": ids, "copies": copies.iter().map(|&s| self.seats[s].id.as_str()).collect::<Vec<_>>()});
                ctx.doc().event(
                    DocEventDraft::new("ruling", text)
                        .seat(&self.seats[group[0]].id)
                        .data(data),
                );
                for &s in &group {
                    let by = if copies.contains(&s) {
                        "copy"
                    } else if drawn.len() > 1 {
                        "draw"
                    } else {
                        "original"
                    };
                    let with: Vec<&str> = group
                        .iter()
                        .filter(|&&o| o != s)
                        .map(|&o| self.seats[o].id.as_str())
                        .collect();
                    ties.insert(s, json!({"with": with, "by": by}));
                }
            }
            out.extend(group);
            i = j;
        }
        (out, ties)
    }

    /// Whether seat `s` uploaded the very file of a house seat in `group`.
    pub(crate) fn copies_house(&self, s: usize, group: &[usize]) -> bool {
        let seat = &self.seats[s];
        seat.house.is_none()
            && !seat.digest.is_empty()
            && group.iter().any(|&o| {
                o != s && self.seats[o].house.is_some() && self.seats[o].digest == seat.digest
            })
    }

    /// Lead seconds per seat over the person insiders, for `lead_s` in the row's detail.
    fn lead_list(&self, s: usize) -> Vec<Value> {
        self.seats[s]
            .leads
            .iter()
            .map(|l| json!({"round": l.round, "slot": l.slot, "lead_s": l.lead_s.map(round2)}))
            .collect()
    }

    /// Eligibility for round `r` recomputed from the tape and the opt-outs, as codes.
    fn eligible_again(&self, r: usize) -> Vec<Candidate> {
        let log = &self.logs[r];
        let previous = &self.logs[r - 1];
        let mut fills: BTreeMap<u32, usize> = BTreeMap::new();
        for row in self
            .tape
            .iter()
            .filter(|row| row.kind == RowKind::Fill)
            .filter(|row| row.at_ms >= previous.start_ms && row.at_ms < log.start_ms)
        {
            *fills.entry(row.trader).or_default() += 1;
        }
        let insiders_last: BTreeSet<u32> = previous.slots.iter().map(|s| s.code).collect();
        let records: Vec<lottery::Record> = self
            .traders
            .iter()
            .map(|tr| {
                // Opted out as of the round's start: the last opt-out sent before it.
                let opted_out = self
                    .opts
                    .iter()
                    .rfind(|(code, _, at)| *code == tr.code && *at <= log.start_ms)
                    .is_some_and(|(_, out, _)| *out);
                lottery::Record {
                    code: tr.code,
                    person: tr.person(),
                    taker_fills: fills.get(&tr.code).copied().unwrap_or(0),
                    opted_out,
                    insider_last: insiders_last.contains(&tr.code),
                }
            })
            .collect();
        lottery::eligible(&records, self.rules.eligible_trades)
    }

    /// The audit: each lottery redrawn and re-derived, leads, suspects; and for the organizer,
    /// draws per origin.
    fn audit(&self) -> (Value, Value) {
        let mut lotteries = Vec::new();
        for r in 1..self.logs.len() {
            let log = &self.logs[r];
            let opened = &log.commit_value;
            let redraw =
                lottery::redraw_matches(opened, self.rules.insiders, self.rules.real_first);
            let again: Vec<u32> = self.eligible_again(r).iter().map(|c| c.code).collect();
            let listed: Vec<u32> = opened["eligible"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_u64)
                        .map(|c| c as u32)
                        .collect()
                })
                .unwrap_or_default();
            lotteries.push(json!({
                "round": log.round, "eligible": listed.len(), "insiders": log.k,
                "redraw_matches": redraw, "eligibility_matches": again == listed,
            }));
        }
        let person_code: BTreeMap<(u32, usize), u32> = self
            .logs
            .iter()
            .flat_map(|log| {
                log.slots
                    .iter()
                    .filter(|s| s.person)
                    .map(move |s| ((log.round, s.slot), s.code))
            })
            .collect();
        let mut leads = Vec::new();
        let mut suspects = Vec::new();
        for seat in &self.seats {
            for l in &seat.leads {
                leads.push(json!({"seat_id": seat.id, "round": l.round, "slot": l.slot,
                                  "lead_s": l.lead_s.map(round2)}));
            }
            let strong: Vec<_> = seat
                .leads
                .iter()
                .filter(|l| l.lead_s.is_some_and(|s| s >= SUSPECT_LEAD_S))
                .filter_map(|l| person_code.get(&(l.round, l.slot)).map(|code| (l, *code)))
                .collect();
            let codes: BTreeSet<u32> = strong.iter().map(|(_, code)| *code).collect();
            if codes.len() >= 2 {
                let before: Vec<Value> = strong
                    .iter()
                    .map(|(l, code)| {
                        let at = l.at_ms.unwrap_or(0);
                        let upto = self.tape.partition_point(|row| row.at_ms <= at);
                        let rows: Vec<Value> = self.tape[upto.saturating_sub(ROWS_BEFORE)..upto]
                            .iter()
                            .map(Row::to_json)
                            .collect();
                        json!({"round": l.round, "slot": l.slot, "trader": code_text(*code),
                               "lead_s": l.lead_s.map(round2), "rows": rows})
                    })
                    .collect();
                suspects.push(json!({"seat_id": seat.id, "leads": before}));
            }
        }
        let public = json!({"lotteries": lotteries, "leads": leads, "suspects": suspects});
        let mut wins: BTreeMap<&str, usize> = BTreeMap::new();
        for log in &self.logs {
            for slot in log.slots.iter().filter(|s| s.person) {
                if let Some(&i) = self.by_code.get(&slot.code) {
                    let origin = self.traders[i].origin.as_str();
                    *wins
                        .entry(if origin.is_empty() { "unknown" } else { origin })
                        .or_default() += 1;
                }
            }
        }
        let mut admin = public.clone();
        admin["wins_per_origin"] = json!(wins);
        (public, admin)
    }
}

pub(crate) fn finish(stage: &mut Stage, ctx: &mut StageCtx) -> StageEnd {
    let (ranking, ties) = stage.rank(ctx);
    stage.final_order = ranking.clone();

    // The people.
    let people_order = stage.ranked_people();
    let people: Vec<Value> = people_order
        .iter()
        .enumerate()
        .map(|(rank, &i)| {
            let tr = &stage.traders[i];
            let cash = stage.ex.cash(tr.account).unwrap_or(0.0);
            json!({
                "rank": rank + 1, "name": tr.name, "trader": code_text(tr.code),
                "profit": round2(cash - stage.rules.start_balance as f64),
                "rounds_traded": tr.rounds_traded.iter().filter(|&&r| r > 0).count(),
                "insider_rounds": tr.insider_rounds, "busted": tr.busted_rounds,
            })
        })
        .collect();
    let people_frame: Vec<Value> = people_order
        .iter()
        .map(|&i| {
            let tr = &stage.traders[i];
            json!({"trader": tr.code, "name": tr.name,
                   "cash": round2(stage.ex.cash(tr.account).unwrap_or(0.0)),
                   "rounds_traded": tr.rounds_traded.iter().filter(|&&r| r > 0).count(),
                   "insider_rounds": tr.insider_rounds})
        })
        .collect();
    ctx.record(
        "pt.people",
        json!({ "people": people_frame }),
        Visibility::Public,
    );

    let (audit, admin_audit) = stage.audit();
    ctx.record("pt.audit", audit.clone(), Visibility::Public);
    ctx.record("pt.audit", admin_audit, Visibility::Admin);

    // Rows.
    let mut rows = Vec::new();
    for (index, &s) in ranking.iter().enumerate() {
        let seat = &stage.seats[s];
        let rank = index + 1;
        let score = round2(seat.score);
        let headline = if seat.out {
            format!("Disqualified · {}", ordinal(rank))
        } else if index == 0 {
            format!("Won · {} · {}", whole(score), stage.summary_kib(seat))
        } else {
            format!("{} · {}", ordinal(rank), whole(score))
        };
        rows.push(ResultRow {
            seat_id: seat.id.clone(),
            rank: Some(rank as u32),
            score,
            headline,
            eliminated: seat.out,
            detail: json!({
                "score": score,
                "round_scores": seat.round_scores.iter().map(|r| round2(*r)).collect::<Vec<_>>(),
                "bytes": seat.bytes, "digest": seat.digest, "house_id": seat.house,
                "calls": seat.calls, "late": seat.faults.late, "invalid": seat.faults.invalid,
                "failed": seat.faults.failed, "dark": seat.dark,
                "busts_joined": seat.busts_joined, "false_alarms": seat.false_alarms,
                "max_micros": seat.max_micros,
                "lead_s": stage.lead_list(s),
                "tie": ties.get(&s),
            }),
        });
    }

    // The summary.
    let slots: Vec<_> = stage.logs.iter().flat_map(|l| &l.slots).collect();
    let summary = json!({
        "rounds": stage.logs.len().saturating_sub(1),
        "insiders": {
            "total": slots.len(),
            "people": slots.iter().filter(|s| s.person).count(),
            "backfill": slots.iter().filter(|s| !s.person).count(),
            "auto": slots.iter().filter(|s| s.by == By::Auto).count(),
            "busted": slots.iter().filter(|s| s.busted).count(),
        },
        "pot": {"forfeited": round2(stage.pot_forfeited), "paid": round2(stage.pot_paid)},
        "insider_list": stage.logs.iter().flat_map(|log| log.slots.iter().map(move |s| json!({
            "round": log.round, "slot": s.slot, "trader": code_text(s.code),
            "kind": if s.person { "person" } else { "backfill" },
            "style": s.style.map(|st| st.as_str()), "by": s.by.as_str(),
            "company": s.company, "event": super::OUTCOME_LIST[s.event].key,
            "chosen_ms": s.chosen_ms, "busted": s.busted,
        }))).collect::<Vec<_>>(),
        "people": people,
        "audit": audit,
        "ledger_ok": stage.ledger_ok,
    });

    if let Some(&w) = ranking.first() {
        let winner = &stage.seats[w];
        let top = people_order.first().map(|&i| stage.traders[i].name.clone());
        let text = match &top {
            Some(name) => format!(
                "{} wins with {}. Top trader: {name}.",
                winner.name,
                whole(winner.score)
            ),
            None => format!("{} wins with {}.", winner.name, whole(winner.score)),
        };
        let data =
            json!({"winner": winner.id, "score": round2(winner.score), "people_winner": top});
        ctx.doc().event(
            DocEventDraft::new("stage_ended", text)
                .seat(&winner.id)
                .data(data),
        );
    }
    stage.show(ctx);
    ctx.publish();

    StageEnd {
        label: Some("Match".into()),
        rows,
        summary,
        carry: BTreeMap::new(),
        eliminated: Vec::new(),
        match_carry: Value::Null,
    }
}

/// The match's standings: the stage's rows in order; unranked if it never finished.
pub(crate) fn standings(
    _rounds: i64,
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
            total_return: 0.0,
            eliminated: row.eliminated,
        })
        .collect()
}
