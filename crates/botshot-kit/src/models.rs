//! The language-model gateway, as a game sees it (`docs/platform.md`, section 10).
//!
//! A game runs a synchronous loop on the show clock, so a call is started and then collected on
//! a later tick: [`Models::start`] returns at once with a [`Pending`], and the game asks it for
//! the result when it next has time. `botshot-models` implements [`Models`].

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The id of the model that answers with no network. Always on the menu.
pub const TEST_MODEL: &str = "test";

/// One model on the menu, as the catalog shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelOption {
    /// The id a game's settings name: `test`, or an id from `BOTSHOT_LLM_MENU`.
    pub id: String,
    pub label: String,
    /// The endpoint's own name for the model. `None` for the test model.
    pub provider_model: Option<String>,
    pub available: bool,
    /// Why it is not available, in words.
    pub note: Option<String>,
    /// US dollars per million tokens, when the endpoint publishes prices.
    pub input_price: Option<f64>,
    pub output_price: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

/// Who a call is for. Recorded with the call; never sent to the model.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CallTag {
    /// The seat the call is made for. `None` for a house role (an executive, a referee).
    pub seat_id: Option<String>,
    /// What the call is for, in the game's words: "decide", "ask", "referee".
    pub purpose: String,
}

/// The answer the test model gives, from a seed. A game supplies one so that a match played
/// with no network still looks like play.
pub type Offline = Arc<dyn Fn(u64) -> Value + Send + Sync>;

/// One question to a model.
#[derive(Clone)]
pub struct CallSpec {
    /// A [`ModelOption::id`].
    pub model: String,
    pub system: String,
    pub messages: Vec<Message>,
    /// The JSON schema the answer must satisfy. `None` asks for free text.
    pub schema: Option<Value>,
    /// The schema's name, as sent to the endpoint. Letters, digits and underscores.
    pub schema_name: String,
    pub max_tokens: u32,
    pub temperature: f64,
    /// Seeds the test model, and is passed to an endpoint that takes a seed.
    pub seed: u64,
    /// The connection is dropped when this has passed since the call began.
    pub deadline: Duration,
    pub offline: Option<Offline>,
    pub tag: CallTag,
}

/// How a call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallStatus {
    /// An answer arrived in time and, when a schema was given, satisfied it.
    Ok,
    /// An answer arrived in time but was cut off, was not JSON, or did not satisfy the schema.
    Invalid,
    /// The deadline passed.
    Late,
    /// The endpoint or the network failed. Not the seat's fault.
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    /// Part of `completion_tokens`.
    pub reasoning_tokens: u64,
    /// What the endpoint says the call cost, in US dollars.
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallResult {
    pub status: CallStatus,
    /// The answer's text. Empty unless one arrived.
    pub text: String,
    /// The answer as JSON, when `status` is `Ok` and a schema was given.
    pub json: Option<Value>,
    /// Why the status is not `Ok`, in words.
    pub error: Option<String>,
    pub usage: Usage,
    pub latency_ms: u64,
    /// The [`ModelOption::id`] asked.
    pub model: String,
    pub tag: CallTag,
    /// The request body and the response body as sent and received, for the record. The key is
    /// in neither.
    pub request: String,
    pub response: String,
}

/// A call in flight.
pub struct Pending {
    rx: Receiver<CallResult>,
    done: Option<CallResult>,
}

impl Pending {
    /// For implementations of [`Models`]: the gateway sends exactly one result.
    pub fn new(rx: Receiver<CallResult>) -> Self {
        Self { rx, done: None }
    }

    /// A call that has already ended.
    pub fn ready(result: CallResult) -> Self {
        let (_tx, rx) = std::sync::mpsc::channel();
        Self {
            rx,
            done: Some(result),
        }
    }

    /// The result, if the call has ended. Returns it once.
    pub fn try_take(&mut self) -> Option<CallResult> {
        if let Some(result) = self.done.take() {
            return Some(result);
        }
        // Empty and disconnected both mean there is nothing to take.
        self.rx.try_recv().ok()
    }

    /// Waits up to `limit`. `None` means the call is still in flight, or its result was taken.
    pub fn wait(&mut self, limit: Duration) -> Option<CallResult> {
        if let Some(result) = self.done.take() {
            return Some(result);
        }
        // A timeout and a gateway that went away both mean there is nothing to take.
        self.rx.recv_timeout(limit).ok()
    }
}

/// The gateway. Cheap to clone behind an `Arc`; safe to call from any thread.
pub trait Models: Send + Sync {
    fn menu(&self) -> Vec<ModelOption>;
    /// The id of the model a game should use when its settings do not name one.
    fn default_model(&self) -> String;
    /// Starts a call and returns at once. The gateway always sends a result, at the latest just
    /// after the deadline.
    fn start(&self, spec: CallSpec) -> Pending;
}
