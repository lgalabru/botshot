//! A gateway wrapper that reports every finished call, so a host can write each one to the match
//! record without the game doing anything.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::models::{CallResult, CallSpec, ModelOption, Models, Pending};

/// Called once for every call that ends, on whatever thread saw it end.
pub type OnCall = Arc<dyn Fn(&CallResult) + Send + Sync>;

type Job = (Pending, Sender<CallResult>);

/// How a finished call is written to the record: everything but the key, which no request
/// carries.
pub fn call_body(result: &CallResult) -> serde_json::Value {
    serde_json::json!({
        "model": result.model,
        "tag": result.tag,
        "status": result.status,
        "latency_ms": result.latency_ms,
        "usage": result.usage,
        "cost_usd": result.usage.cost_usd,
        "error": result.error,
        "json": result.json,
        "request": result.request,
        "response": result.response,
    })
}

/// Wraps a gateway: calls go through unchanged, and `on_call` hears of each result before the
/// game does.
pub struct RecordedModels {
    inner: Arc<dyn Models>,
    on_call: OnCall,
    /// The thread that watches calls still in flight. Started with the first such call.
    watcher: Mutex<Option<Sender<Job>>>,
}

impl RecordedModels {
    pub fn new(inner: Arc<dyn Models>, on_call: OnCall) -> Self {
        Self {
            inner,
            on_call,
            watcher: Mutex::new(None),
        }
    }

    fn watch(&self, job: Job) {
        let mut watcher = self.watcher.lock().unwrap_or_else(|p| p.into_inner());
        let job = match watcher.as_ref() {
            Some(tx) => match tx.send(job) {
                Ok(()) => return,
                Err(mpsc::SendError(job)) => job,
            },
            None => job,
        };
        let (tx, rx) = mpsc::channel();
        let on_call = self.on_call.clone();
        let spawned = std::thread::Builder::new()
            .name("model-calls".into())
            .spawn(move || run_watcher(rx, on_call));
        if spawned.is_ok() {
            let _ = tx.send(job);
            *watcher = Some(tx);
        }
    }
}

/// Polls the calls in flight until the wrapper is gone and every call has ended. Calls end by
/// their deadline at the latest, so this ends soon after the stage does.
fn run_watcher(rx: Receiver<Job>, on_call: OnCall) {
    let mut flying: Vec<Job> = Vec::new();
    let mut open = true;
    while open || !flying.is_empty() {
        let wait = if flying.is_empty() {
            Duration::from_secs(3600)
        } else {
            Duration::from_millis(5)
        };
        match rx.recv_timeout(wait) {
            Ok(job) => flying.push(job),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => open = false,
        }
        while let Ok(job) = rx.try_recv() {
            flying.push(job);
        }
        flying.retain_mut(|(pending, out)| match pending.try_take() {
            Some(result) => {
                on_call(&result);
                let _ = out.send(result);
                false
            }
            None => true,
        });
    }
}

impl Models for RecordedModels {
    fn menu(&self) -> Vec<ModelOption> {
        self.inner.menu()
    }

    fn default_model(&self) -> String {
        self.inner.default_model()
    }

    fn start(&self, spec: CallSpec) -> Pending {
        let mut pending = self.inner.start(spec);
        // A call that has already ended is reported here, so a game that collects it at once
        // (the test model always ends at once) sees it at once.
        if let Some(result) = pending.try_take() {
            (self.on_call)(&result);
            return Pending::ready(result);
        }
        let (tx, rx) = mpsc::channel();
        self.watch((pending, tx));
        Pending::new(rx)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::models::{CallStatus, CallTag, TEST_MODEL};
    use crate::offline::OfflineModels;

    /// Ends every call 20 ms after it starts, on a thread of its own.
    struct Slow;

    impl Models for Slow {
        fn menu(&self) -> Vec<ModelOption> {
            Vec::new()
        }
        fn default_model(&self) -> String {
            TEST_MODEL.into()
        }
        fn start(&self, spec: CallSpec) -> Pending {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                let result = OfflineModels::new().start(spec).try_take().unwrap();
                let _ = tx.send(result);
            });
            Pending::new(rx)
        }
    }

    fn spec() -> CallSpec {
        CallSpec {
            model: TEST_MODEL.into(),
            system: String::new(),
            messages: Vec::new(),
            schema: Some(json!({"type": "integer"})),
            schema_name: "n".into(),
            max_tokens: 5,
            temperature: 0.0,
            seed: 1,
            deadline: Duration::from_secs(1),
            offline: None,
            tag: CallTag::default(),
        }
    }

    #[test]
    fn every_call_is_reported_once_whether_it_ends_at_once_or_later() {
        let seen = Arc::new(AtomicUsize::new(0));
        let counter = seen.clone();
        let on_call: OnCall = Arc::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let quick = RecordedModels::new(Arc::new(OfflineModels::new()), on_call.clone());
        assert_eq!(
            quick.start(spec()).try_take().unwrap().status,
            CallStatus::Ok
        );
        assert_eq!(seen.load(Ordering::SeqCst), 1);

        let slow = RecordedModels::new(Arc::new(Slow), on_call);
        let mut a = slow.start(spec());
        let mut b = slow.start(spec());
        assert!(a.wait(Duration::from_secs(5)).is_some());
        assert!(b.wait(Duration::from_secs(5)).is_some());
        assert_eq!(seen.load(Ordering::SeqCst), 3);
    }
}
