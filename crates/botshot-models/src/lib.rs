//! The language model behind Fine Print prompts.
//!
//! One interface, [`PromptModel`], and two implementations:
//!
//! - [`ConfiguredModel`]: any OpenAI-compatible chat-completions endpoint, set up from the
//!   environment ([`LlmConfig::from_env`]).
//! - [`TestModel`]: a stand-in that ignores the prompt and returns random valid answers, seeded
//!   by match, seat, heat, run and turn. It exists so the flow can be tried without a model, and
//!   everything that names it says so.
//!
//! Games use [`Gateway`], which implements `botshot_kit::models::Models`: a menu of models,
//! the seeded test model, and calls that always end by their deadline.
//!
//! Every answer is checked again by [`answer::validate`], whatever the model server enforced.
//! A call reports the exact request and response bytes so the engine can record them. An API key
//! travels only in the `Authorization` header, which is never part of what is reported.

pub mod answer;
mod configured;
pub mod gateway;
mod test_model;

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

/// The schema rules every answer is held to; they live in the kit so the offline test model
/// applies the same ones.
pub use botshot_kit::schema;
pub use configured::{ConfiguredModel, LlmAuth, LlmConfig};
pub use gateway::{Gateway, GatewayConfig};
pub use test_model::TestModel;

/// Which of the two models this is. Serialized as the catalog's `ModelInfo.id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Configured,
    Test,
}

/// The user agent on every request either client sends. Some endpoints sit behind filters that
/// answer HTTP 403 to a request without one.
pub const USER_AGENT: &str = concat!("botshot/", env!("CARGO_PKG_VERSION"));

/// Sampling settings sent with every request. Fixed so that every seat is asked the same way.
pub const TEMPERATURE: f64 = 0.7;
pub const TOP_P: f64 = 1.0;

/// One turn's question to the model.
#[derive(Debug, Clone)]
pub struct PromptRequest {
    pub match_id: String,
    pub seat_id: String,
    /// The stage (heat) index, from 0.
    pub stage: u32,
    /// The run number, from 1.
    pub run: u32,
    /// The turn number, from 1.
    pub turn: u32,
    /// The team's prompt.
    pub prompt: String,
    /// The turn's observation, as text.
    pub observation: String,
    /// The connection is dropped when this has passed since the call began.
    pub deadline: Duration,
}

impl PromptRequest {
    /// The user message: the team's prompt, then the observation.
    pub fn user_message(&self) -> String {
        format!(
            "TEAM PROMPT (written by the team in this seat):\n{}\n\nOBSERVATION:\n{}",
            self.prompt, self.observation
        )
    }
}

/// How a call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallStatus {
    /// An answer arrived in time. Whether it is valid is for [`answer::validate`] to say.
    Answered,
    /// The answer reached the output limit and was cut off: invalid.
    CutOff,
    /// The endpoint refused the request with a 4xx. Counted against the seat, like an invalid
    /// answer, because a 4xx says the request was at fault.
    Refused,
    /// The endpoint itself failed: a transport error, a 5xx or an unreadable response. Under the
    /// automatic rule this voids the turn for the whole run group.
    EndpointFailed,
    /// No answer by the deadline.
    Late,
}

/// The bytes a response carried, kept exactly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResponseBytes {
    Text(String),
    /// Not UTF-8: the bytes as lowercase hex.
    Hex(String),
}

impl ResponseBytes {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        match std::str::from_utf8(bytes) {
            Ok(text) => Self::Text(text.to_string()),
            Err(_) => Self::Hex(bytes.iter().map(|byte| format!("{byte:02x}")).collect()),
        }
    }
}

/// Everything a call produced, for the engine to judge and record.
#[derive(Debug, Clone, Serialize)]
pub struct CallOutcome {
    pub model: ModelKind,
    pub status: CallStatus,
    /// The HTTP status, when a response arrived.
    pub http_status: Option<u16>,
    /// The request body exactly as sent.
    pub request: String,
    /// The response body exactly as received.
    pub response: Option<ResponseBytes>,
    /// The answer text: the first choice's message content.
    pub content: Option<String>,
    /// Token counts as the endpoint reported them.
    pub usage: Option<Value>,
    pub latency_ms: u64,
    /// What went wrong, in words, when the status is not `Answered`.
    pub detail: Option<String>,
}

/// A call in flight. It owns everything it needs, so the engine can spawn it and drop it at the
/// deadline, which drops the connection.
pub type CallFuture = Pin<Box<dyn Future<Output = CallOutcome> + Send + 'static>>;

/// A language model that answers Fine Print turns.
pub trait PromptModel: Send + Sync {
    fn kind(&self) -> ModelKind;

    /// What to record about this model in `match_configured`: its name, endpoint host and
    /// sampling settings. Never a key.
    fn describe(&self) -> Value;

    fn call(&self, request: PromptRequest) -> CallFuture;
}
