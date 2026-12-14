//! Model calls on a thread of their own. The runner measures a call's time but cannot stop it,
//! so a file that computes far past its deadline, or never answers, would hold every match of
//! the round on the stage's thread. Here the round waits a bounded time and then leaves the
//! model behind: its thread ends when its call does, and it is not called again.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use botshot_kit::{Policy, PolicyError};

/// Late calls in a row after which a model is benched for the rest of the round.
pub(super) const LATE_LIMIT: u32 = 3;

/// How long the round waits for one call before it benches the model: ten deadlines, and never
/// less than half a second, so a busy machine's pause does not bench a sound file.
pub(super) fn stall_wait(deadline_ms: u64) -> Duration {
    Duration::from_millis((deadline_ms * 10).max(500))
}

/// What one call came to.
pub(super) enum Answer {
    Done(Result<Vec<f32>, PolicyError>),
    /// No answer within the wait: the model is still computing.
    Stalled,
}

/// One loaded model and the thread that calls it.
pub(super) struct Worker {
    jobs: Sender<Vec<f32>>,
    answers: Receiver<Result<Vec<f32>, PolicyError>>,
}

impl Worker {
    pub fn spawn(mut policy: Box<dyn Policy>) -> Result<Self, String> {
        let (jobs, inbox) = mpsc::channel::<Vec<f32>>();
        let (outbox, answers) = mpsc::channel();
        thread::Builder::new()
            .name("stop-hunt-model".into())
            .spawn(move || {
                for input in inbox {
                    let result = catch_unwind(AssertUnwindSafe(|| policy.call(&input)))
                        .unwrap_or_else(|_| {
                            Err(PolicyError::Failed("the model's call panicked".into()))
                        });
                    if outbox.send(result).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| format!("no thread for the model: {error}"))?;
        Ok(Self { jobs, answers })
    }

    pub fn call(&self, input: &[f32], wait: Duration) -> Answer {
        if self.jobs.send(input.to_vec()).is_err() {
            return Answer::Done(Err(PolicyError::Failed(
                "the model's thread is gone".into(),
            )));
        }
        match self.answers.recv_timeout(wait) {
            Ok(result) => Answer::Done(result),
            Err(RecvTimeoutError::Timeout) => Answer::Stalled,
            Err(RecvTimeoutError::Disconnected) => Answer::Done(Err(PolicyError::Failed(
                "the model's thread is gone".into(),
            ))),
        }
    }
}

/// Runs `job` on a thread of its own and waits at most `wait` for it: `None` when it did not
/// finish (or no thread could be had), and the thread is left to end by itself.
pub(super) fn bounded<T: Send + 'static>(
    wait: Duration,
    job: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (outbox, answer) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("stop-hunt-check".into())
        .spawn(move || {
            let _ = outbox.send(job());
        });
    if spawned.is_err() {
        return None;
    }
    answer.recv_timeout(wait).ok()
}
