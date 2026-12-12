//! MTX's session report in botshot's terms: results, the audit, and a digest for replay.

use botshot_proto::arena::{ArenaInfo, ArenaReport, Audit, ForcedClose, ForcedCloseReason};
use mtx_grader::risk::ForcedCloseReason as MtxReason;
use mtx_grader::session::SessionReport;
use sha2::{Digest, Sha256};

pub(crate) fn build(info: ArenaInfo, report: &SessionReport, fills: u32) -> ArenaReport {
    ArenaReport {
        info,
        steps_run: report.timeline.steps.len() as u32,
        final_equity: report.end_value_usd,
        max_drawdown: report.max_drawdown_usd,
        fills,
        forced_closes: report
            .forced_closes
            .iter()
            .map(|close| ForcedClose {
                step: close.step as u32,
                reason: match close.reason {
                    MtxReason::StopOut { .. } => ForcedCloseReason::StopOut,
                    MtxReason::Liquidation { .. } => ForcedCloseReason::Liquidation,
                },
                equity_before: close.value_before_usd,
                equity_after: close.value_after_usd,
            })
            .collect(),
        audit: audit(report),
        digest: digest(report),
    }
}

/// The checks MTX's grader makes of a finished session (`disqualification` in its
/// `grade.rs`), which `session::run` does not make itself. The grader stops at the first
/// failure; every failure is listed here.
pub(crate) fn audit(report: &SessionReport) -> Audit {
    let mut failures = Vec::new();
    if !report.refused_calls.is_empty() {
        failures.push(format!(
            "called methods bots may not use: {}",
            report.refused_calls.join(", ")
        ));
    }
    if let Some(breach) = report.mandate.audit(&report.observed()).failure() {
        failures.push(breach.to_string());
    }
    if let Some(breach) = report.order.as_ref().and_then(|order| order.breach()) {
        failures.push(breach);
    }
    // With MTX's keeper in the scenario, an account left liquidatable was cut as far as
    // Phoenix allowed, and what is left is in its value.
    if report.liquidatable && report.liquidator.is_none() {
        failures.push("ended the session liquidatable".to_string());
    }
    Audit { failures }
}

/// Hex SHA-256 of the report and its step-by-step timeline, with the wall-clock fields taken
/// out: the session's and the turns' total wall time, and each turn's duration.
///
/// MTX leaves the timeline out when it serialises a report; it is put back here, because the
/// step-by-step record is what a replay has to reproduce.
pub(crate) fn digest(report: &SessionReport) -> String {
    let mut value = serde_json::to_value(report).expect("MTX's report serialises");
    let mut timeline = serde_json::to_value(&report.timeline).expect("MTX's timeline serialises");
    strip_wall_clock(&mut value, &mut timeline);
    if let Some(object) = value.as_object_mut() {
        object.insert("timeline".into(), timeline);
    }
    let bytes = serde_json::to_vec(&value).expect("a JSON value serialises");
    Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn strip_wall_clock(report: &mut serde_json::Value, timeline: &mut serde_json::Value) {
    if let Some(object) = report.as_object_mut() {
        object.remove("wall_ms");
    }
    if let Some(turns) = report.get_mut("turns").and_then(|t| t.as_object_mut()) {
        turns.remove("wall_ms");
    }
    if let Some(steps) = timeline.get_mut("steps").and_then(|s| s.as_array_mut()) {
        for step in steps {
            if let Some(step) = step.as_object_mut() {
                step.remove("turn_ms");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wall_clock_fields_are_removed_and_nothing_else() {
        let mut report = json!({
            "pnl_usd": 1.5,
            "wall_ms": 3551,
            "turns": { "steps": 5, "overran": 0, "wall_ms": 12, "late_sends": 0 },
        });
        let mut timeline = json!({
            "steps": [
                { "k": 0, "mark_usd": 143.11, "turn_ms": 4, "answered": true },
                { "k": 1, "mark_usd": 138.83 },
            ],
        });
        strip_wall_clock(&mut report, &mut timeline);
        assert_eq!(
            report,
            json!({
                "pnl_usd": 1.5,
                "turns": { "steps": 5, "overran": 0, "late_sends": 0 },
            })
        );
        assert_eq!(
            timeline,
            json!({
                "steps": [
                    { "k": 0, "mark_usd": 143.11, "answered": true },
                    { "k": 1, "mark_usd": 138.83 },
                ],
            })
        );
    }
}
