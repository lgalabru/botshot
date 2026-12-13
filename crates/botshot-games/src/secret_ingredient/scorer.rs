//! The work done off the stage thread: each upload's check, each tasting of a model on a
//! slice, the house seats' training and the sous-chef's retrain. A thread per job, so no file
//! can hold up another's check or the stage; results come back over channels and the stage
//! applies them, in arrival order, or with `house_sync` at fixed points in a fixed order.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use botshot_kit::{Loader, Policy};

use super::check::{self, Checked};
use super::market::{HISTORY, Row};
use super::taste::{Paper, Tasted, taste};

/// A tasting is never late: the check bounds speed, and wall time would make scores
/// irreproducible. This only stops a stuck call.
const TASTE_DEADLINE: Duration = Duration::from_secs(2);

/// A model loaded for tasting, shared by the threads that taste it, one slice at a time.
pub(crate) type Taster = Arc<Mutex<Box<dyn Policy>>>;

pub(crate) enum Done {
    Checked {
        upload: u32,
        checked: Checked,
        taster: Option<Taster>,
    },
    Tasted {
        upload: u32,
        slice: u32,
        tasted: Tasted,
    },
}

impl Done {
    /// The order results are applied in with `house_sync`: by upload, its check before its
    /// tastings, then by slice.
    pub fn key(&self) -> (u32, u32) {
        match self {
            Self::Checked { upload, .. } => (*upload, 0),
            Self::Tasted { upload, slice, .. } => (*upload, *slice),
        }
    }
}

/// A house checkpoint, or the sous-chef's stop upload when `boundary` is `None`.
pub(crate) struct Cooked {
    pub seat: usize,
    pub boundary: Option<u32>,
    pub bytes: Vec<u8>,
    pub width: usize,
}

pub(crate) struct Scorer {
    loader: Option<Arc<dyn Loader>>,
    tx: Sender<Done>,
    pub rx: Receiver<Done>,
    pub busy: usize,
    pub done: u64,
    pub spent_ms: u64,
    pub cooked_tx: Sender<Cooked>,
    pub cooked_rx: Receiver<Cooked>,
}

impl Scorer {
    pub fn new(loader: Option<Arc<dyn Loader>>) -> Self {
        let (tx, rx) = channel();
        let (cooked_tx, cooked_rx) = channel();
        Self {
            loader,
            tx,
            rx,
            busy: 0,
            done: 0,
            spent_ms: 0,
            cooked_tx,
            cooked_rx,
        }
    }

    /// Checks a file and, when it passes, loads it for tasting.
    pub fn check(&mut self, upload: u32, bytes: Arc<[u8]>, max_bytes: u64, deadline_ms: u64) {
        let tx = self.tx.clone();
        let loader = self.loader.clone();
        self.busy += 1;
        std::thread::spawn(move || {
            let Some(loader) = loader else {
                let checked = Checked {
                    code: Some("not_a_model"),
                    detail: "this server cannot run model files".into(),
                    shape: None,
                    calls: 0,
                    slowest_us: 0,
                    ms: 0,
                };
                let _ = tx.send(Done::Checked {
                    upload,
                    checked,
                    taster: None,
                });
                return;
            };
            let mut checked = check::check(loader.as_ref(), &bytes, max_bytes, deadline_ms);
            let taster = if checked.passed() {
                match loader.load(&bytes, TASTE_DEADLINE) {
                    Ok(policy) => Some(Arc::new(Mutex::new(policy))),
                    Err(error) => {
                        checked.code = Some("not_a_model");
                        checked.detail = error;
                        None
                    }
                }
            } else {
                None
            };
            let _ = tx.send(Done::Checked {
                upload,
                checked,
                taster,
            });
        });
    }

    /// Tastes a model on a slice: state zeroed first, an erring call keeping the last target.
    pub fn taste(
        &mut self,
        upload: u32,
        slice: u32,
        taster: Taster,
        rows: Arc<Vec<Row>>,
        paper: Paper,
    ) {
        let tx = self.tx.clone();
        self.busy += 1;
        std::thread::spawn(move || {
            let mut policy = taster.lock().unwrap_or_else(|p| p.into_inner());
            policy.reset();
            let tasted = taste(
                &mut |obs| {
                    policy
                        .call(obs)
                        .ok()
                        .and_then(|action| action.first().map(|v| f64::from(*v)))
                        .filter(|v| v.is_finite())
                },
                &rows,
                HISTORY,
                paper,
            );
            let _ = tx.send(Done::Tasted {
                upload,
                slice,
                tasted,
            });
        });
    }

    /// Notes a result taken off the channel.
    pub fn finished(&mut self, done: &Done) {
        self.busy = self.busy.saturating_sub(1);
        self.done += 1;
        if let Done::Checked { checked, .. } = done {
            self.spent_ms += checked.ms;
        }
    }

    pub fn mean_ms(&self) -> u64 {
        self.spent_ms.checked_div(self.done).unwrap_or(0)
    }
}
