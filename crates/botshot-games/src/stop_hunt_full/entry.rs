//! The entry: a Trader file and a Hunter file, the check per file, the summary line and the
//! house teams.

use std::sync::Arc;
use std::time::{Duration, Instant};

use botshot_kit::{
    EntryCheck, EntryDraft, EntrySpec, Env, FileSlot, HouseOption, Layout, Loader, PolicyError,
};
use sha2::{Digest, Sha256};

use super::house::{self, HOUSES, House};
use super::market::HUNTER_OBS;
use super::settings::Rules;

/// Each slot's cap: the weight class.
pub const MAX_BYTES: u64 = 131_072;
/// How long loading a file to check it may take.
const LOAD_DEADLINE: Duration = Duration::from_secs(5);
/// Calls a qualification makes.
pub const QUALIFY_CALLS: usize = 300;

/// The Hunter's shapes: 32 numbers in, `[push, urgency]` out, 16 of state.
pub const HUNTER: Layout = Layout {
    name: "hunter/1",
    observation: HUNTER_OBS,
    state: 16,
    action: 2,
};

/// The 300 observations a Hunter file is qualified on: rows of 32 little-endian float32.
static QUALIFY_HUNTER: &[u8] = include_bytes!("qualify_hunter.bin");

pub(crate) fn qualify_rows() -> Vec<[f32; HUNTER_OBS]> {
    QUALIFY_HUNTER
        .chunks_exact(HUNTER_OBS * 4)
        .map(|row| {
            std::array::from_fn(|i| {
                f32::from_le_bytes([row[4 * i], row[4 * i + 1], row[4 * i + 2], row[4 * i + 3]])
            })
        })
        .collect()
}

/// A slot of the entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Trader,
    Hunter,
}

impl Role {
    pub fn slot(self) -> &'static str {
        match self {
            Self::Trader => "trader",
            Self::Hunter => "hunter",
        }
    }

    pub fn layout(self) -> Layout {
        match self {
            Self::Trader => Layout::TRADER,
            Self::Hunter => HUNTER,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Trader => "Trader",
            Self::Hunter => "Hunter",
        }
    }

    pub fn missing(self) -> &'static str {
        match self {
            Self::Trader => "missing_trader",
            Self::Hunter => "missing_hunter",
        }
    }
}

pub(crate) const ROLES: [Role; 2] = [Role::Trader, Role::Hunter];

pub(crate) fn spec() -> EntrySpec {
    EntrySpec {
        text: None,
        options: Vec::new(),
        files: vec![
            FileSlot {
                slot: "trader".into(),
                label: "Trader model".into(),
                help: "ONNX, layout trader/1, at most 128 KiB.".into(),
                max_bytes: MAX_BYTES,
                required: true,
                accept: ".onnx".into(),
                live: false,
            },
            FileSlot {
                slot: "hunter".into(),
                label: "Hunter model".into(),
                help: "ONNX, layout hunter/1, at most 128 KiB.".into(),
                max_bytes: MAX_BYTES,
                required: true,
                accept: ".onnx".into(),
                live: false,
            },
        ],
        rewrite_between_stages: false,
        public: false,
    }
}

pub(crate) fn house_options() -> Vec<HouseOption> {
    HOUSES
        .iter()
        .map(|house| HouseOption {
            id: house.id.into(),
            label: house.label.into(),
            description: house.description.into(),
        })
        .collect()
}

/// One model file of an entry.
#[derive(Debug, Clone)]
pub(crate) struct ModelFile {
    pub bytes: Arc<[u8]>,
    /// Lowercase hex SHA-256.
    pub digest: String,
}

impl ModelFile {
    pub fn new(bytes: Arc<[u8]>) -> Self {
        let digest = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Self { bytes, digest }
    }

    pub fn size(&self) -> u64 {
        self.bytes.len() as u64
    }
}

/// A seat's entry, read: its two files and its house team, if any.
#[derive(Debug, Clone)]
pub(crate) struct Team {
    pub trader: Option<ModelFile>,
    pub hunter: Option<ModelFile>,
    pub house: Option<&'static House>,
}

pub(crate) fn resolve(entry: &EntryDraft) -> Option<Team> {
    if let Some(id) = &entry.house_id {
        let house = house::house(id)?;
        return Some(Team {
            trader: house::trader(house.trader).map(|b| ModelFile::new(Arc::from(b))),
            hunter: house::hunter(house.hunter).map(|b| ModelFile::new(Arc::from(b))),
            house: Some(house),
        });
    }
    let read = |slot: &str| {
        entry
            .file(slot)
            .and_then(|f| f.bytes().ok())
            .map(ModelFile::new)
    };
    Some(Team {
        trader: read("trader"),
        hunter: read("hunter"),
        house: None,
    })
}

pub(crate) fn kib(bytes: u64) -> String {
    format!("{:.1} KiB", bytes as f64 / 1024.0)
}

/// `Trader 14.2 KiB · Hunter 9.8 KiB`, or `House: Fortress`.
pub(crate) fn summary(entry: &EntryDraft) -> String {
    if let Some(id) = &entry.house_id {
        return match house::house(id) {
            Some(house) => format!("House: {}", house.label),
            None => format!("House: {id}?"),
        };
    }
    ROLES
        .iter()
        .map(|role| match entry.file(role.slot()) {
            Some(file) => format!("{} {}", role.label(), kib(file.size)),
            None => format!("{} missing", role.label()),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Why a file failed, by the page's name, with the detail.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Refusal {
    pub name: &'static str,
    pub detail: String,
}

/// Qualifies one file as its slot's layout: it must load, then answer 300 calls each within
/// `deadline` with finite numbers. `Ok` says what was measured.
pub(crate) fn qualify(
    loader: &dyn Loader,
    role: Role,
    bytes: &[u8],
    deadline: Duration,
) -> Result<String, Refusal> {
    let not_a_model = |detail: String| Refusal {
        name: "not_a_model",
        detail,
    };
    let layout = role.layout();
    loader
        .load_layout(bytes, &layout, LOAD_DEADLINE)
        .map_err(not_a_model)?;
    match role {
        // The Trader is asked the runner's own fixed questions.
        Role::Trader => loader
            .qualify_layout(bytes, &layout, deadline)
            .map_err(|error| {
                if error.contains("no answer within") {
                    Refusal {
                        name: "slow",
                        detail: error,
                    }
                } else if error.contains("invalid action") {
                    Refusal {
                        name: "invalid",
                        detail: error,
                    }
                } else {
                    not_a_model(error)
                }
            }),
        Role::Hunter => {
            let mut policy = loader
                .load_layout(bytes, &layout, deadline)
                .map_err(not_a_model)?;
            let rows = qualify_rows();
            let mut slowest = Duration::ZERO;
            let mut spent = Duration::ZERO;
            for (i, row) in rows.iter().enumerate() {
                if i == rows.len() / 2 {
                    policy.reset();
                }
                let started = Instant::now();
                let result = policy.call(row);
                let took = started.elapsed();
                slowest = slowest.max(took);
                spent += took;
                let call = i + 1;
                match result {
                    Ok(action) if action.len() == 2 && action.iter().all(|v| v.is_finite()) => {}
                    Ok(action) => {
                        return Err(Refusal {
                            name: "invalid",
                            detail: format!(
                                "qualification call {call} of {}: the action {action:?} is not two finite numbers",
                                rows.len()
                            ),
                        });
                    }
                    Err(PolicyError::Late { limit_ms }) => {
                        return Err(Refusal {
                            name: "slow",
                            detail: format!(
                                "qualification call {call} of {}: no answer within {limit_ms} ms",
                                rows.len()
                            ),
                        });
                    }
                    Err(PolicyError::Invalid(detail)) => {
                        return Err(Refusal {
                            name: "invalid",
                            detail: format!(
                                "qualification call {call} of {}: {detail}",
                                rows.len()
                            ),
                        });
                    }
                    Err(PolicyError::Failed(detail)) => {
                        return Err(not_a_model(format!(
                            "qualification call {call} of {}: {detail}",
                            rows.len()
                        )));
                    }
                }
            }
            let calls = rows.len().max(1) as u32;
            Ok(format!(
                "{} calls answered; slowest {} µs, mean {} µs, against a deadline of {} µs",
                rows.len(),
                slowest.as_micros(),
                (spent / calls).as_micros(),
                deadline.as_micros()
            ))
        }
    }
}

/// How long the check waits for one file: twice what 300 calls at the limit would take, and ten
/// seconds for loading it.
fn check_wait(call_limit: Duration) -> Duration {
    Duration::from_secs(10) + call_limit * (2 * QUALIFY_CALLS as u32)
}

/// Checks both files of an entry: within 131,072 bytes (`over_cap`), loads as its slot's layout
/// (`not_a_model`), 300 qualification calls each under a fifth of the deadline (`slow`) with
/// finite outputs (`invalid`), and both slots filled (`missing_trader`, `missing_hunter`). The
/// detail lists each slot.
pub(crate) fn check(rules: &Rules, entry: &EntryDraft, env: &Env) -> EntryCheck {
    let summary = summary(entry);
    let Some(loader) = env.loader.as_ref() else {
        return EntryCheck::failed(
            summary,
            "no_runner: this server cannot run model files, so Stop Hunt cannot be played here",
        );
    };
    if let Some(id) = &entry.house_id {
        return if house::house(id).is_some() {
            EntryCheck::passed(summary)
        } else {
            EntryCheck::failed(
                summary,
                format!("unknown_house: there is no house team {id:?}"),
            )
        };
    }
    let deadline = Duration::from_micros(rules.deadline_ms * 1000 / 5);
    let mut lines = Vec::new();
    let mut errors = 0;
    for role in ROLES {
        let slot = role.slot();
        let Some(file) = entry.file(slot) else {
            errors += 1;
            lines.push(format!(
                "{slot}: {}: the {} model is required",
                role.missing(),
                role.label()
            ));
            continue;
        };
        if file.size > MAX_BYTES {
            errors += 1;
            lines.push(format!(
                "{slot}: over_cap: {} is {} bytes; the cap is {MAX_BYTES}",
                file.filename, file.size
            ));
            continue;
        }
        let bytes = match file.bytes() {
            Ok(bytes) => bytes,
            Err(error) => {
                errors += 1;
                lines.push(format!("{slot}: not_a_model: {error}"));
                continue;
            }
        };
        // On a thread of its own, so a file whose calls never end costs the check a bounded
        // wait instead of holding it for ever.
        let wait = check_wait(deadline);
        let job = (loader.clone(), bytes.clone());
        let checked = super::worker::bounded(wait, move || {
            qualify(job.0.as_ref(), role, &job.1, deadline)
        })
        .unwrap_or_else(|| {
            Err(Refusal {
                name: "slow",
                detail: format!(
                    "the qualification calls had not finished after {} s",
                    wait.as_secs()
                ),
            })
        });
        match checked {
            Ok(measured) => lines.push(format!(
                "{slot}: {} bytes · {} · {measured}",
                file.size,
                role.layout().name
            )),
            Err(refusal) => {
                errors += 1;
                let detail = if refusal.name == "slow" {
                    format!(
                        "every call must answer within {} µs, a fifth of the deadline: {}",
                        deadline.as_micros(),
                        refusal.detail
                    )
                } else {
                    refusal.detail
                };
                lines.push(format!("{slot}: {}: {detail}", refusal.name));
            }
        }
    }
    let detail = lines.join("\n");
    if errors == 0 {
        EntryCheck {
            detail: Some(detail),
            ..EntryCheck::passed(summary)
        }
    } else {
        EntryCheck::failed(summary, detail)
    }
}
