//! The model gateway games call (`docs/platform.md`, section 10): a menu of models from the
//! environment, the test model, and calls to an OpenAI-compatible endpoint that always end in one
//! of four ways by their deadline.
//!
//! A game calls [`Models::start`] from its own plain thread; the HTTP work runs on the tokio
//! runtime whose handle the gateway was built with, and the result is sent back over a channel.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use botshot_kit::Rng;
use botshot_kit::models::{
    CallResult, CallSpec, CallStatus, ModelOption, Models, Pending, Role, TEST_MODEL, Usage,
};
use botshot_kit::offline::{test_answer, test_option};
use botshot_kit::schema;
use serde_json::{Map, Value, json};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;

use crate::configured::{GcpTokens, LlmAuth};

/// Calls in flight at once, across every game, unless `BOTSHOT_LLM_CONCURRENCY` says otherwise.
pub const DEFAULT_CONCURRENCY: usize = 32;
/// The reasoning effort sent when a menu entry does not name one. Some menu models reason
/// whether asked or not; a low effort keeps their answers inside a game's deadline.
pub const DEFAULT_EFFORT: &str = "low";
/// The test model's simulated latency, in milliseconds, unless
/// `BOTSHOT_TEST_MODEL_LATENCY_MS` says otherwise.
pub const DEFAULT_TEST_LATENCY_MS: (u64, u64) = (150, 400);
/// How long the price list may take before the menu goes without prices.
const CATALOG_TIMEOUT: Duration = Duration::from_secs(5);
/// The pause before retrying a 429, when the deadline leaves room for it.
const RATE_LIMIT_PAUSE: Duration = Duration::from_millis(250);
/// Request parameters the gateway may drop for a model that refuses them. The rest of the body
/// is what makes the call what it is.
const DROPPABLE: &[&str] = &["reasoning", "seed", "temperature"];

/// One model on the menu, as configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub id: String,
    pub provider_model: String,
    /// The reasoning effort sent with every call, or `None` to send none.
    pub effort: Option<String>,
}

/// Everything the gateway reads from the environment.
#[derive(Debug, Clone, PartialEq)]
pub struct GatewayConfig {
    /// The endpoint's base URL without a trailing slash, when one is set and well formed.
    pub url: Option<String>,
    pub auth: LlmAuth,
    /// The configured models, the default first. The test model is not listed here.
    pub menu: Vec<MenuEntry>,
    pub concurrency: usize,
    /// The test model's simulated latency range in milliseconds; `(0, 0)` turns it off.
    pub test_latency_ms: (u64, u64),
    /// What was wrong with the settings, in words. Never fatal: the affected models are shown
    /// as unavailable instead.
    pub problems: Vec<String>,
}

impl GatewayConfig {
    /// Only the test model, answering at once.
    pub fn test_only() -> Self {
        Self {
            url: None,
            auth: LlmAuth::None,
            menu: Vec::new(),
            concurrency: DEFAULT_CONCURRENCY,
            test_latency_ms: (0, 0),
            problems: Vec::new(),
        }
    }

    /// Reads `BOTSHOT_LLM_URL`, `BOTSHOT_LLM_API_KEY`, `BOTSHOT_LLM_AUTH`, `BOTSHOT_LLM_MENU`
    /// (or the single `BOTSHOT_LLM_MODEL`), `BOTSHOT_LLM_CONCURRENCY` and
    /// `BOTSHOT_TEST_MODEL_LATENCY_MS`.
    pub fn from_env() -> Self {
        Self::from_vars(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
    }

    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Self {
        let mut config = Self::test_only();
        config.test_latency_ms = DEFAULT_TEST_LATENCY_MS;

        if let Some(url) = var("BOTSHOT_LLM_URL") {
            let url = url.trim().trim_end_matches('/').to_string();
            if url.starts_with("http://") || url.starts_with("https://") {
                config.url = Some(url);
            } else {
                config
                    .problems
                    .push("BOTSHOT_LLM_URL must start with http:// or https://".into());
            }
        }
        let key = var("BOTSHOT_LLM_API_KEY");
        config.auth = match (var("BOTSHOT_LLM_AUTH").as_deref(), key) {
            (Some("gcp"), None) => LlmAuth::Gcp,
            (Some("gcp"), Some(_)) => {
                config.problems.push(
                    "BOTSHOT_LLM_AUTH=gcp and BOTSHOT_LLM_API_KEY are both set; using the key"
                        .into(),
                );
                LlmAuth::Key(var("BOTSHOT_LLM_API_KEY").unwrap_or_default())
            }
            (Some(other), _) => {
                config.problems.push(format!(
                    "BOTSHOT_LLM_AUTH is {other:?}; the only value it takes is \"gcp\""
                ));
                LlmAuth::None
            }
            (None, Some(key)) => LlmAuth::Key(key),
            (None, None) => LlmAuth::None,
        };

        if let Some(menu) = var("BOTSHOT_LLM_MENU") {
            for pair in menu
                .split(',')
                .map(str::trim)
                .filter(|pair| !pair.is_empty())
            {
                match parse_entry(pair) {
                    Ok(entry) if entry.id == TEST_MODEL => config
                        .problems
                        .push("BOTSHOT_LLM_MENU may not redefine the test model".into()),
                    Ok(entry) if config.menu.iter().any(|seen| seen.id == entry.id) => config
                        .problems
                        .push(format!("BOTSHOT_LLM_MENU names {:?} twice", entry.id)),
                    Ok(entry) => config.menu.push(entry),
                    Err(problem) => config.problems.push(problem),
                }
            }
        } else if let Some(model) = var("BOTSHOT_LLM_MODEL") {
            match parse_entry(&format!("configured={model}")) {
                Ok(entry) => config.menu.push(entry),
                Err(problem) => config.problems.push(problem),
            }
        }

        if let Some(raw) = var("BOTSHOT_LLM_CONCURRENCY") {
            match raw.trim().parse::<usize>() {
                Ok(n) if n > 0 => config.concurrency = n,
                _ => config.problems.push(format!(
                    "BOTSHOT_LLM_CONCURRENCY is {raw:?}; it takes a positive whole number"
                )),
            }
        }
        if let Some(raw) = var("BOTSHOT_TEST_MODEL_LATENCY_MS") {
            match parse_latency(&raw) {
                Some(range) => config.test_latency_ms = range,
                None => config.problems.push(format!(
                    "BOTSHOT_TEST_MODEL_LATENCY_MS is {raw:?}; it takes a number of milliseconds \
                     or a range like 150-400"
                )),
            }
        }
        config
    }
}

/// `id=provider-model` with an optional `@effort`; `@default` sends no reasoning setting.
fn parse_entry(pair: &str) -> Result<MenuEntry, String> {
    let Some((id, model)) = pair.split_once('=') else {
        return Err(format!(
            "BOTSHOT_LLM_MENU entry {pair:?} is not of the form id=provider-model"
        ));
    };
    let id = id.trim();
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return Err(format!(
            "BOTSHOT_LLM_MENU id {id:?} must be letters, digits, '-', '_' or '.'"
        ));
    }
    let (model, effort) = match model.trim().rsplit_once('@') {
        Some((model, "default")) => (model, None),
        Some((model, effort)) if !effort.is_empty() => (model, Some(effort.to_string())),
        Some(_) => {
            return Err(format!(
                "BOTSHOT_LLM_MENU entry {pair:?} has an empty effort"
            ));
        }
        None => (model.trim(), Some(DEFAULT_EFFORT.to_string())),
    };
    if model.trim().is_empty() {
        return Err(format!("BOTSHOT_LLM_MENU entry {pair:?} names no model"));
    }
    Ok(MenuEntry {
        id: id.to_string(),
        provider_model: model.trim().to_string(),
        effort,
    })
}

fn parse_latency(raw: &str) -> Option<(u64, u64)> {
    let raw = raw.trim();
    let (low, high) = match raw.split_once('-') {
        Some((low, high)) => (low.trim().parse().ok()?, high.trim().parse().ok()?),
        None => {
            let fixed = raw.parse().ok()?;
            (fixed, fixed)
        }
    };
    (low <= high).then_some((low, high))
}

/// The gateway. Build it once and share it.
pub struct Gateway {
    inner: Arc<Inner>,
}

struct Inner {
    handle: Option<Handle>,
    endpoint: Option<Endpoint>,
    /// The configured entries with their catalog details; the test model is added on reading.
    menu: RwLock<Vec<(MenuEntry, ModelOption)>>,
    default_id: String,
    /// Parameters each provider model has refused, dropped for the rest of the process.
    dropped: Mutex<HashMap<String, BTreeSet<String>>>,
    slots: Arc<Semaphore>,
    test_latency_ms: (u64, u64),
    catalog_done: (Mutex<bool>, Condvar),
}

struct Endpoint {
    base_url: String,
    auth: LlmAuth,
    client: reqwest::Client,
    gcp: Option<GcpTokens>,
}

impl fmt::Debug for Gateway {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The auth is never printed, not even redacted, to keep the key out of every log line.
        f.debug_struct("Gateway")
            .field("menu", &self.menu())
            .field("default", &self.inner.default_id)
            .finish()
    }
}

impl Gateway {
    /// The gateway the environment describes. Never fails: a broken setting makes the affected
    /// models unavailable and is logged. Prices are read in the background.
    pub fn from_env(handle: Handle) -> Arc<Self> {
        Self::new(GatewayConfig::from_env(), Some(handle))
    }

    /// Only the test model. With no runtime, simulated latency (from
    /// `BOTSHOT_TEST_MODEL_LATENCY_MS`, off by default here) runs on a short-lived thread.
    pub fn test_only() -> Arc<Self> {
        let mut config = GatewayConfig::test_only();
        if let Some(range) = std::env::var("BOTSHOT_TEST_MODEL_LATENCY_MS")
            .ok()
            .and_then(|raw| parse_latency(&raw))
        {
            config.test_latency_ms = range;
        }
        Self::new(config, None)
    }

    /// A gateway from explicit settings. Configured models need a runtime handle; without one
    /// they are listed as unavailable.
    pub fn new(config: GatewayConfig, handle: Option<Handle>) -> Arc<Self> {
        for problem in &config.problems {
            tracing::warn!("model gateway: {problem}");
        }
        let endpoint = match (&config.url, &handle) {
            // A generic user agent: some endpoints sit behind filters that refuse requests
            // without one.
            (Some(url), Some(_)) => match reqwest::Client::builder()
                .user_agent(crate::USER_AGENT)
                .build()
            {
                Ok(client) => Some(Endpoint {
                    base_url: url.clone(),
                    gcp: (config.auth == LlmAuth::Gcp).then(|| GcpTokens::new(client.clone())),
                    auth: config.auth.clone(),
                    client,
                }),
                Err(error) => {
                    tracing::warn!("model gateway: could not build an HTTP client: {error}");
                    None
                }
            },
            _ => None,
        };
        let unavailable = if endpoint.is_some() {
            None
        } else if handle.is_none() {
            Some("the gateway has no runtime for network calls".to_string())
        } else if config.url.is_none() {
            Some("BOTSHOT_LLM_URL is not set or not valid".to_string())
        } else {
            Some("the HTTP client could not be built".to_string())
        };
        let menu = config
            .menu
            .iter()
            .map(|entry| {
                let option = ModelOption {
                    id: entry.id.clone(),
                    label: format!("{} ({})", entry.id, entry.provider_model),
                    provider_model: Some(entry.provider_model.clone()),
                    available: unavailable.is_none(),
                    note: unavailable.clone(),
                    input_price: None,
                    output_price: None,
                };
                (entry.clone(), option)
            })
            .collect();
        let default_id = config
            .menu
            .first()
            .filter(|_| unavailable.is_none())
            .map(|entry| entry.id.clone())
            .unwrap_or_else(|| TEST_MODEL.to_string());
        let gateway = Arc::new(Self {
            inner: Arc::new(Inner {
                handle: handle.clone(),
                endpoint,
                menu: RwLock::new(menu),
                default_id,
                dropped: Mutex::new(HashMap::new()),
                slots: Arc::new(Semaphore::new(config.concurrency)),
                test_latency_ms: config.test_latency_ms,
                catalog_done: (Mutex::new(false), Condvar::new()),
            }),
        });
        match (&gateway.inner.endpoint, handle) {
            (Some(_), Some(handle)) if !config.menu.is_empty() => {
                let inner = gateway.inner.clone();
                handle.spawn(async move {
                    inner.read_catalog().await;
                    inner.mark_catalog_done();
                });
            }
            _ => gateway.inner.mark_catalog_done(),
        }
        gateway
    }

    /// Waits up to `limit` for the price list. `true` once it has been read or given up on.
    pub fn wait_for_catalog(&self, limit: Duration) -> bool {
        let (done, signal) = &self.inner.catalog_done;
        let guard = done.lock().unwrap_or_else(|poison| poison.into_inner());
        let (guard, _) = signal
            .wait_timeout_while(guard, limit, |done| !*done)
            .unwrap_or_else(|poison| poison.into_inner());
        *guard
    }

    /// The parameters dropped so far for a provider model, for diagnostics.
    pub fn dropped_parameters(&self, provider_model: &str) -> Vec<String> {
        self.inner.dropped_for(provider_model).into_iter().collect()
    }
}

impl Models for Gateway {
    fn menu(&self) -> Vec<ModelOption> {
        let menu = self
            .inner
            .menu
            .read()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut options: Vec<ModelOption> = menu.iter().map(|(_, option)| option.clone()).collect();
        options.push(test_option());
        options
    }

    fn default_model(&self) -> String {
        self.inner.default_id.clone()
    }

    fn start(&self, spec: CallSpec) -> Pending {
        let started = Instant::now();
        if let Some(schema) = &spec.schema
            && let Err(problem) = schema::check_schema(schema)
        {
            return Pending::ready(early_result(
                &spec,
                CallStatus::Failed,
                format!("the game's schema cannot be checked: {problem}"),
            ));
        }
        if spec.model == TEST_MODEL {
            return self.inner.start_test(spec, started);
        }
        let entry = {
            let menu = self
                .inner
                .menu
                .read()
                .unwrap_or_else(|poison| poison.into_inner());
            menu.iter()
                .find(|(entry, _)| entry.id == spec.model)
                .cloned()
        };
        let Some((entry, option)) = entry else {
            let error = format!("there is no model {:?} on the menu", spec.model);
            return Pending::ready(early_result(&spec, CallStatus::Failed, error));
        };
        let (Some(handle), true) = (&self.inner.handle, option.available) else {
            let note = option.note.unwrap_or_else(|| "unavailable".into());
            let error = format!("the model {:?} is unavailable: {note}", spec.model);
            return Pending::ready(early_result(&spec, CallStatus::Failed, error));
        };
        let (tx, rx) = channel();
        let fallback = early_result(
            &spec,
            CallStatus::Failed,
            "the gateway stopped before the call ended".into(),
        );
        let delivery = Delivery {
            tx: Some(tx),
            fallback: Some(fallback),
        };
        let inner = self.inner.clone();
        handle.spawn(async move {
            let result = inner.call(&spec, &entry, started).await;
            tracing::debug!(
                model = %result.model,
                status = ?result.status,
                latency_ms = result.latency_ms,
                purpose = %result.tag.purpose,
                "model call ended"
            );
            delivery.send(result);
        });
        Pending::new(rx)
    }
}

/// Sends exactly one result: the call's, or, if the task is dropped first (the runtime shut
/// down), a failure, so that a game waiting on a [`Pending`] is never left hanging.
struct Delivery {
    tx: Option<Sender<CallResult>>,
    fallback: Option<CallResult>,
}

impl Delivery {
    fn send(mut self, result: CallResult) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(result);
        }
    }
}

impl Drop for Delivery {
    fn drop(&mut self) {
        if let (Some(tx), Some(fallback)) = (self.tx.take(), self.fallback.take()) {
            let _ = tx.send(fallback);
        }
    }
}

fn early_result(spec: &CallSpec, status: CallStatus, error: String) -> CallResult {
    CallResult {
        status,
        text: String::new(),
        json: None,
        error: Some(error),
        usage: Usage::default(),
        latency_ms: 0,
        model: spec.model.clone(),
        tag: spec.tag.clone(),
        request: String::new(),
        response: String::new(),
    }
}

/// The messages as the endpoint takes them: the system message first, when there is one.
fn messages(spec: &CallSpec) -> Vec<Value> {
    let mut messages = Vec::with_capacity(spec.messages.len() + 1);
    if !spec.system.is_empty() {
        messages.push(json!({"role": "system", "content": spec.system}));
    }
    for message in &spec.messages {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        messages.push(json!({"role": role, "content": message.content}));
    }
    messages
}

/// The request body for one attempt, leaving out any parameter this model has refused.
fn request_body(
    provider_model: &str,
    spec: &CallSpec,
    effort: Option<&str>,
    dropped: &BTreeSet<String>,
) -> String {
    let mut body = Map::new();
    body.insert("model".into(), json!(provider_model));
    body.insert("messages".into(), Value::Array(messages(spec)));
    body.insert("max_tokens".into(), json!(spec.max_tokens));
    let keep = |name: &str| !dropped.contains(name);
    if keep("temperature") {
        body.insert("temperature".into(), json!(spec.temperature));
    }
    if keep("seed") {
        // Some endpoints take only 32-bit seeds.
        body.insert("seed".into(), json!(spec.seed & 0x7fff_ffff));
    }
    if let Some(effort) = effort
        && keep("reasoning")
    {
        body.insert("reasoning".into(), json!({ "effort": effort }));
    }
    if let Some(schema) = &spec.schema {
        let name = if spec.schema_name.is_empty() {
            "answer"
        } else {
            spec.schema_name.as_str()
        };
        body.insert(
            "response_format".into(),
            json!({
                "type": "json_schema",
                "json_schema": { "name": name, "strict": true, "schema": schema },
            }),
        );
    }
    body.insert("stream".into(), json!(false));
    Value::Object(body).to_string()
}

/// What one attempt got back.
enum Reply {
    Transport(String),
    Http(u16, Vec<u8>),
}

fn body_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A short excerpt of an error body for the error message.
fn excerpt(bytes: &[u8]) -> String {
    let text = body_text(bytes);
    let mut out = String::new();
    for word in text.split_whitespace() {
        if out.len() + word.len() + 1 > 200 {
            out.push_str(" ...");
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// The droppable parameters a 400 says the model does not take, if it says so.
fn refused_parameters(bytes: &[u8], sent: &str) -> Vec<String> {
    let text = body_text(bytes).to_lowercase();
    let complains = [
        "unsupported",
        "not support",
        "unknown",
        "unrecognized",
        "not allowed",
        "not permitted",
        "invalid",
        "extra",
    ]
    .iter()
    .any(|phrase| text.contains(phrase));
    if !complains {
        return Vec::new();
    }
    let Ok(Value::Object(sent)) = serde_json::from_str::<Value>(sent) else {
        return Vec::new();
    };
    DROPPABLE
        .iter()
        .filter(|name| sent.contains_key(**name) && text.contains(**name))
        .map(|name| name.to_string())
        .collect()
}

fn usage_of(body: &Value) -> Usage {
    let usage = &body["usage"];
    Usage {
        prompt_tokens: usage["prompt_tokens"].as_u64().unwrap_or(0),
        completion_tokens: usage["completion_tokens"].as_u64().unwrap_or(0),
        reasoning_tokens: usage["completion_tokens_details"]["reasoning_tokens"]
            .as_u64()
            .unwrap_or(0),
        cost_usd: usage["cost"].as_f64(),
    }
}

/// An answer's JSON, tolerating a Markdown code fence around it.
fn parse_answer(text: &str) -> Result<Value, String> {
    let trimmed = text.trim();
    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed);
    serde_json::from_str(unfenced.trim())
        .map_err(|error| format!("the answer is not JSON: {error}"))
}

/// How a call ended, before timing and the record are attached.
struct Verdict {
    status: CallStatus,
    text: String,
    json: Option<Value>,
    error: Option<String>,
    usage: Usage,
}

impl Verdict {
    fn failed(error: String) -> Self {
        Self {
            status: CallStatus::Failed,
            text: String::new(),
            json: None,
            error: Some(error),
            usage: Usage::default(),
        }
    }
}

/// Classifies a 2xx response.
fn judge(bytes: &[u8], spec: &CallSpec) -> Verdict {
    let Ok(body) = serde_json::from_slice::<Value>(bytes) else {
        return Verdict::failed("the endpoint's response is not JSON".into());
    };
    let usage = usage_of(&body);
    let mut verdict = Verdict {
        usage,
        ..Verdict::failed(String::new())
    };
    let Some(choice) = body["choices"].get(0) else {
        let reason = body["error"]["message"]
            .as_str()
            .map(|message| format!("the endpoint answered with an error: {message}"))
            .unwrap_or_else(|| "the endpoint's response has no choices".into());
        verdict.error = Some(reason);
        return verdict;
    };
    let text = choice["message"]["content"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let cut_off = choice["finish_reason"].as_str() == Some("length");
    verdict.text = text.clone();
    verdict.status = CallStatus::Invalid;
    if cut_off {
        verdict.error = Some(if text.trim().is_empty() {
            format!(
                "the {}-token output limit was reached before an answer ({} reasoning tokens)",
                spec.max_tokens, usage.reasoning_tokens
            )
        } else {
            format!(
                "the answer reached the {}-token output limit and was cut off",
                spec.max_tokens
            )
        });
        return verdict;
    }
    if text.trim().is_empty() {
        verdict.error = Some("the answer was empty".into());
        return verdict;
    }
    if let Some(schema) = &spec.schema {
        let checked = parse_answer(&text).and_then(|value| {
            schema::validate(schema, &value)
                .map(|()| value)
                .map_err(|problem| format!("the answer does not satisfy the schema: {problem}"))
        });
        match checked {
            Ok(value) => verdict.json = Some(value),
            Err(problem) => {
                verdict.error = Some(problem);
                return verdict;
            }
        }
    }
    verdict.status = CallStatus::Ok;
    verdict.error = None;
    verdict
}

impl Inner {
    fn mark_catalog_done(&self) {
        let (done, signal) = &self.catalog_done;
        *done.lock().unwrap_or_else(|poison| poison.into_inner()) = true;
        signal.notify_all();
    }

    fn dropped_for(&self, provider_model: &str) -> BTreeSet<String> {
        self.dropped
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(provider_model)
            .cloned()
            .unwrap_or_default()
    }

    /// Reads the endpoint's model list for prices and availability. Never fatal.
    async fn read_catalog(&self) {
        let Some(endpoint) = &self.endpoint else {
            return;
        };
        let fetched = tokio::time::timeout(CATALOG_TIMEOUT, async {
            let request = endpoint
                .authorize(endpoint.client.get(format!("{}/models", endpoint.base_url)))
                .await?;
            let response = request
                .send()
                .await
                .map_err(|error| format!("could not reach the endpoint: {error}"))?;
            if !response.status().is_success() {
                return Err(format!("HTTP {}", response.status().as_u16()));
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|error| format!("could not read the model list: {error}"))?;
            serde_json::from_slice::<Value>(&bytes)
                .map_err(|error| format!("unreadable model list: {error}"))
        })
        .await;
        let list = match fetched {
            Ok(Ok(list)) => list,
            Ok(Err(problem)) => {
                tracing::warn!("model gateway: no price list: {problem}");
                return;
            }
            Err(_) => {
                tracing::warn!("model gateway: the price list took too long; going without");
                return;
            }
        };
        let Some(models) = list["data"].as_array() else {
            tracing::warn!("model gateway: the model list has no data");
            return;
        };
        let per_million = |value: &Value| -> Option<f64> {
            let per_token = match value {
                Value::String(text) => text.trim().parse::<f64>().ok()?,
                Value::Number(number) => number.as_f64()?,
                _ => return None,
            };
            // Rounded so that 0.09 does not show as 0.09000000000000001.
            (per_token >= 0.0).then(|| (per_token * 1e6 * 1e6).round() / 1e6)
        };
        let mut menu = self
            .menu
            .write()
            .unwrap_or_else(|poison| poison.into_inner());
        for (entry, option) in menu.iter_mut() {
            match models
                .iter()
                .find(|model| model["id"].as_str() == Some(entry.provider_model.as_str()))
            {
                Some(model) => {
                    option.input_price = per_million(&model["pricing"]["prompt"]);
                    option.output_price = per_million(&model["pricing"]["completion"]);
                }
                None => {
                    option.available = false;
                    option.note = Some("the endpoint does not list this model".into());
                }
            }
        }
    }

    /// One call to the endpoint, ending by its deadline.
    async fn call(&self, spec: &CallSpec, entry: &MenuEntry, started: Instant) -> CallResult {
        let deadline = tokio::time::Instant::from_std(started + spec.deadline);
        // What was last sent and received, kept outside the timed future so that a late call
        // still records its request.
        let record = Mutex::new((String::new(), String::new()));
        let verdict =
            match tokio::time::timeout_at(deadline, self.attempts(spec, entry, &record)).await {
                Ok(verdict) => verdict,
                Err(_) => Verdict {
                    status: CallStatus::Late,
                    ..Verdict::failed(format!(
                        "no answer within {} ms; the connection was dropped",
                        spec.deadline.as_millis()
                    ))
                },
            };
        let (request, response) = record
            .into_inner()
            .unwrap_or_else(|poison| poison.into_inner());
        CallResult {
            status: verdict.status,
            text: verdict.text,
            json: verdict.json,
            error: verdict.error,
            usage: verdict.usage,
            latency_ms: started.elapsed().as_millis() as u64,
            model: spec.model.clone(),
            tag: spec.tag.clone(),
            request,
            response,
        }
    }

    async fn attempts(
        &self,
        spec: &CallSpec,
        entry: &MenuEntry,
        record: &Mutex<(String, String)>,
    ) -> Verdict {
        let Some(endpoint) = &self.endpoint else {
            return Verdict::failed("no endpoint is configured".into());
        };
        // Queued calls wait here; the deadline already counts, from when the game started them.
        let Ok(_permit) = self.slots.clone().acquire_owned().await else {
            return Verdict::failed("the gateway is shutting down".into());
        };
        let mut retried_overload = false;
        let mut retried_parameters = false;
        loop {
            let dropped = self.dropped_for(&entry.provider_model);
            let body = request_body(
                &entry.provider_model,
                spec,
                entry.effort.as_deref(),
                &dropped,
            );
            {
                let mut record = record.lock().unwrap_or_else(|poison| poison.into_inner());
                record.0 = body.clone();
                record.1.clear();
            }
            let reply = endpoint.send(&body).await;
            let (status, bytes) = match reply {
                Reply::Transport(error) => return Verdict::failed(error),
                Reply::Http(status, bytes) => (status, bytes),
            };
            record.lock().unwrap_or_else(|poison| poison.into_inner()).1 = body_text(&bytes);
            if status == 429 || status >= 500 {
                if !retried_overload {
                    retried_overload = true;
                    if status == 429 {
                        tokio::time::sleep(RATE_LIMIT_PAUSE).await;
                    }
                    continue;
                }
                return Verdict::failed(format!(
                    "the endpoint failed with HTTP {status}, twice: {}",
                    excerpt(&bytes)
                ));
            }
            if status == 400 && !retried_parameters {
                let refused = refused_parameters(&bytes, &body);
                if !refused.is_empty() {
                    retried_parameters = true;
                    tracing::warn!(
                        model = %entry.provider_model,
                        parameters = ?refused,
                        "model gateway: the endpoint refused parameters; dropping them for this model"
                    );
                    self.dropped
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .entry(entry.provider_model.clone())
                        .or_default()
                        .extend(refused);
                    continue;
                }
            }
            if !(200..300).contains(&status) {
                return Verdict::failed(format!(
                    "the endpoint refused the request with HTTP {status}: {}",
                    excerpt(&bytes)
                ));
            }
            return judge(&bytes, spec);
        }
    }

    /// The test model: no network, an answer from the seed, after a seeded pause.
    fn start_test(&self, spec: CallSpec, started: Instant) -> Pending {
        // The answer is the kit's, so a game tested on the kit's offline gateway sees exactly
        // what it sees here; only the pause is the gateway's.
        let (low, high) = self.test_latency_ms;
        let latency = low + Rng::new(spec.seed, "test model latency").below(high - low + 1);
        let mut result = test_answer(&spec);
        let deadline_ms = spec.deadline.as_millis() as u64;
        let delay = if latency >= deadline_ms {
            result.status = CallStatus::Late;
            result.text.clear();
            result.json = None;
            result.response.clear();
            result.error = Some(format!(
                "no answer within {deadline_ms} ms (the test model's simulated latency)"
            ));
            deadline_ms
        } else {
            latency
        };
        result.latency_ms = delay;
        if delay == 0 {
            return Pending::ready(result);
        }
        let (tx, rx) = channel();
        let due = started + Duration::from_millis(delay);
        match &self.handle {
            Some(handle) => {
                handle.spawn(async move {
                    tokio::time::sleep_until(tokio::time::Instant::from_std(due)).await;
                    let _ = tx.send(result);
                });
            }
            None => {
                std::thread::spawn(move || {
                    std::thread::sleep(due.saturating_duration_since(Instant::now()));
                    let _ = tx.send(result);
                });
            }
        }
        Pending::new(rx)
    }
}

impl Endpoint {
    async fn authorize(
        &self,
        builder: reqwest::RequestBuilder,
    ) -> Result<reqwest::RequestBuilder, String> {
        Ok(match (&self.auth, &self.gcp) {
            (LlmAuth::Key(key), _) => builder.bearer_auth(key),
            (LlmAuth::Gcp, Some(tokens)) => builder.bearer_auth(tokens.token().await?),
            _ => builder,
        })
    }

    async fn send(&self, body: &str) -> Reply {
        let builder = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .header("content-type", "application/json")
            .body(body.to_string());
        let builder = match self.authorize(builder).await {
            Ok(builder) => builder,
            Err(problem) => return Reply::Transport(problem),
        };
        let response = match builder.send().await {
            Ok(response) => response,
            // reqwest's message names the URL, which holds no secret: the key is in a header.
            Err(error) => {
                return Reply::Transport(format!("could not reach the model endpoint: {error}"));
            }
        };
        let status = response.status().as_u16();
        match response.bytes().await {
            Ok(bytes) => Reply::Http(status, bytes.to_vec()),
            Err(error) => Reply::Transport(format!("the endpoint's response broke off: {error}")),
        }
    }
}

#[cfg(test)]
mod tests;
