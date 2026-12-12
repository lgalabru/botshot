//! The MTX scenarios botshot offers: each one has been run through this adapter.
//!
//! Each entry names a scenario file and a snapshot inside a checkout of MTX (see
//! [`super::data`]). `steps` is what MTX runs the scenario for: its slots, two to a step.
//! `src/arena/tests.rs` checks that every entry loads with that length, and its ignored
//! `measure_steps` plays every entry to the end, idle and trading.

use botshot_proto::arena::ScenarioInfo;

pub(crate) struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// The scenario file, relative to the MTX checkout.
    pub scenario: &'static str,
    /// The snapshot directory, under the checkout's `snapshots/`.
    pub snapshot: &'static str,
    pub steps: u32,
}

pub(crate) const CATALOG: &[Entry] = &[
    Entry {
        id: "mtx-spcx-dip-5",
        label: "SPCX dip, 5 steps",
        description: "SPCX perpetual on Phoenix. A scripted 3% dip and recovery; nobody else \
                      trades. Position cap 70 SPCX, drawdown limit $1,000. MTX's studio \
                      scenario practice-101.",
        scenario: "crates/cli/src/studio/scenarios/practice-101.json",
        snapshot: "phoenix-spcx-2026-10-29",
        steps: 5,
    },
    Entry {
        id: "mtx-spcx-10",
        label: "SPCX, 10 steps",
        description: "SPCX perpetual on Phoenix with a scripted path; nobody else trades. \
                      MTX's studio scenario practice-102.",
        scenario: "crates/cli/src/studio/scenarios/practice-102.json",
        snapshot: "phoenix-spcx-2026-10-29",
        steps: 10,
    },
    Entry {
        id: "mtx-spcx-impact-60",
        label: "SPCX with impact and noise traders, 60 steps",
        description: "SPCX perpetual on Phoenix. A 2% dip and recovery, price impact that \
                      keeps half of what trades push, and simulated noise traders. Position cap \
                      700 SPCX, drawdown limit $20,000. MTX's studio scenario practice-103.",
        scenario: "crates/cli/src/studio/scenarios/practice-103.json",
        snapshot: "phoenix-spcx-2026-10-29",
        steps: 60,
    },
    Entry {
        id: "mtx-nvda-flash-crash-328",
        label: "NVDA flash crash, 328 steps",
        description: "NVDA perpetual on Phoenix: MTX's flash-crash practice session 1, with \
                      informed traders, chasers and noise, and price impact. Position cap 62 \
                      NVDA, drawdown limit $1,000.",
        scenario: "bench/tasks/flash-crash-nvda/environment/practice/practice-1.json",
        snapshot: "phoenix-perps-2026-11-13",
        steps: 328,
    },
];

pub(crate) fn find(id: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|entry| entry.id == id)
}

pub(crate) fn infos() -> Vec<ScenarioInfo> {
    CATALOG
        .iter()
        .map(|entry| ScenarioInfo {
            id: entry.id.to_string(),
            label: entry.label.to_string(),
            description: entry.description.to_string(),
            max_steps: Some(entry.steps),
            // An MTX scenario is a script of slots: it runs for its own length and no other.
            fixed_steps: true,
            // Phoenix perpetuals: the account is margined and Phoenix can say it is
            // liquidatable. None of these scenarios runs MTX's liquidation keeper, so nothing
            // ever cuts an account: one that ends liquidatable fails the audit instead. With
            // no liquidation these are Fine Print scenarios, not Stop Hunt ones.
            has_margin: false,
        })
        .collect()
}
