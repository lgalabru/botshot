//! The configured model: an OpenAI-compatible chat-completions endpoint.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::answer::{FIXED_INSTRUCTIONS, MAX_OUTPUT_TOKENS, answer_schema};
use crate::{
    CallFuture, CallOutcome, CallStatus, ModelKind, PromptModel, PromptRequest, ResponseBytes,
    TEMPERATURE, TOP_P,
};

/// How the server authenticates to the endpoint.
#[derive(Clone, PartialEq, Eq)]
pub enum LlmAuth {
    None,
    /// Sent as `Authorization: Bearer <key>`.
    Key(String),
    /// A bearer token from the Google metadata server, refreshed before it expires.
    Gcp,
}

impl fmt::Debug for LlmAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The key never reaches a log line, even through a debug print of the configuration.
        match self {
            Self::None => write!(f, "None"),
            Self::Key(_) => write!(f, "Key(<redacted>)"),
            Self::Gcp => write!(f, "Gcp"),
        }
    }
}

/// Where the model is and how to reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmConfig {
    /// The base URL, ending in `/v1`.
    pub base_url: String,
    pub model: String,
    /// The reasoning effort sent with every call (`BOTSHOT_LLM_MODEL=model@effort`), or `None`
    /// to send no reasoning setting. A model that reasons by default can spend the whole output
    /// limit thinking and return no answer; `@none` or `@low` stops that.
    pub effort: Option<String>,
    pub auth: LlmAuth,
}

impl LlmConfig {
    /// Reads `BOTSHOT_LLM_URL`, `BOTSHOT_LLM_MODEL`, `BOTSHOT_LLM_API_KEY` and
    /// `BOTSHOT_LLM_AUTH`. `Ok(None)` when no URL is set: there is no configured model. An error
    /// says which setting is wrong.
    pub fn from_env() -> Result<Option<Self>, String> {
        Self::from_vars(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
    }

    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let Some(base_url) = var("BOTSHOT_LLM_URL") else {
            return Ok(None);
        };
        let base_url = base_url.trim_end_matches('/').to_string();
        if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
            return Err("BOTSHOT_LLM_URL must start with http:// or https://".into());
        }
        if !base_url.ends_with("/v1") {
            return Err("BOTSHOT_LLM_URL must be the API's base URL, ending in /v1".into());
        }
        let model = var("BOTSHOT_LLM_MODEL")
            .ok_or_else(|| "BOTSHOT_LLM_URL is set but BOTSHOT_LLM_MODEL is not".to_string())?;
        // An optional `@effort`, as on the gateway's menu; `@default` sends none.
        let (model, effort) = match model.trim().rsplit_once('@') {
            Some((model, "default")) => (model.to_string(), None),
            Some((model, effort)) if !effort.is_empty() && !model.is_empty() => {
                (model.to_string(), Some(effort.to_string()))
            }
            Some(_) => {
                return Err(format!(
                    "BOTSHOT_LLM_MODEL {model:?} is not of the form model or model@effort"
                ));
            }
            None => (model.trim().to_string(), None),
        };
        let key = var("BOTSHOT_LLM_API_KEY");
        let auth = match (var("BOTSHOT_LLM_AUTH").as_deref(), key) {
            (None, None) => LlmAuth::None,
            (None, Some(key)) => LlmAuth::Key(key),
            (Some("gcp"), None) => LlmAuth::Gcp,
            (Some("gcp"), Some(_)) => {
                return Err(
                    "BOTSHOT_LLM_AUTH=gcp and BOTSHOT_LLM_API_KEY are both set; choose one".into(),
                );
            }
            (Some(other), _) => {
                return Err(format!(
                    "BOTSHOT_LLM_AUTH is {other:?}; the only value it takes is \"gcp\""
                ));
            }
        };
        Ok(Some(Self {
            base_url,
            model,
            effort,
            auth,
        }))
    }

    /// The endpoint's host, for display and the record. Never includes credentials.
    pub fn host(&self) -> String {
        let rest = self
            .base_url
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(&self.base_url);
        let authority = rest.split('/').next().unwrap_or(rest);
        // A URL may carry `user:password@host`; only the host is shown.
        authority
            .rsplit_once('@')
            .map(|(_, host)| host)
            .unwrap_or(authority)
            .to_string()
    }
}

/// The model the server was started with.
#[derive(Clone)]
pub struct ConfiguredModel {
    inner: Arc<Inner>,
}

struct Inner {
    config: LlmConfig,
    client: reqwest::Client,
    gcp: Option<GcpTokens>,
}

impl fmt::Debug for ConfiguredModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfiguredModel")
            .field("config", &self.inner.config)
            .finish()
    }
}

impl ConfiguredModel {
    pub fn new(config: LlmConfig) -> Result<Self, String> {
        // The same user agent as the gateway: some endpoints sit behind filters that refuse
        // requests without one (HTTP 403).
        let client = reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .build()
            .map_err(|error| format!("could not build an HTTP client: {error}"))?;
        let gcp = (config.auth == LlmAuth::Gcp).then(|| GcpTokens::new(client.clone()));
        Ok(Self {
            inner: Arc::new(Inner {
                config,
                client,
                gcp,
            }),
        })
    }

    pub fn config(&self) -> &LlmConfig {
        &self.inner.config
    }
}

impl PromptModel for ConfiguredModel {
    fn kind(&self) -> ModelKind {
        ModelKind::Configured
    }

    fn describe(&self) -> Value {
        json!({
            // Not the host: this goes into the public record, and an endpoint may be private.
            "model": self.inner.config.model,
            "reasoning_effort": self.inner.config.effort,
            "temperature": TEMPERATURE,
            "top_p": TOP_P,
            "max_tokens": MAX_OUTPUT_TOKENS,
        })
    }

    fn call(&self, request: PromptRequest) -> CallFuture {
        let inner = self.inner.clone();
        Box::pin(async move {
            let body = request_body(
                &inner.config.model,
                inner.config.effort.as_deref(),
                &request,
            );
            let started = Instant::now();
            match tokio::time::timeout(request.deadline, inner.send(&body)).await {
                Ok(outcome) => outcome.finish(body, started),
                Err(_) => Sent::late(request.deadline).finish(body, started),
            }
        })
    }
}

/// The request body: fixed instructions as the system message, the team's prompt and the
/// observation as the user message, the answer schema, the output limit and fixed sampling.
pub(crate) fn request_body(model: &str, effort: Option<&str>, request: &PromptRequest) -> String {
    let mut body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": FIXED_INSTRUCTIONS },
            { "role": "user", "content": request.user_message() },
        ],
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "botshot_answer", "strict": true, "schema": answer_schema() },
        },
        "max_tokens": MAX_OUTPUT_TOKENS,
        "temperature": TEMPERATURE,
        "top_p": TOP_P,
        "n": 1,
        "stream": false,
    });
    if let Some(effort) = effort {
        body["reasoning"] = json!({ "effort": effort });
    }
    body.to_string()
}

/// What came back, before timing is attached.
struct Sent {
    status: CallStatus,
    http_status: Option<u16>,
    response: Option<ResponseBytes>,
    content: Option<String>,
    usage: Option<Value>,
    detail: Option<String>,
}

impl Sent {
    fn failed(status: CallStatus, detail: String) -> Self {
        Self {
            status,
            http_status: None,
            response: None,
            content: None,
            usage: None,
            detail: Some(detail),
        }
    }

    fn late(deadline: Duration) -> Self {
        Self::failed(
            CallStatus::Late,
            format!("no answer within {} ms", deadline.as_millis()),
        )
    }

    fn finish(self, request: String, started: Instant) -> CallOutcome {
        CallOutcome {
            model: ModelKind::Configured,
            status: self.status,
            http_status: self.http_status,
            request,
            response: self.response,
            content: self.content,
            usage: self.usage,
            latency_ms: started.elapsed().as_millis() as u64,
            detail: self.detail,
        }
    }
}

impl Inner {
    async fn send(&self, body: &str) -> Sent {
        let url = format!("{}/chat/completions", self.config.base_url);
        let mut builder = self
            .client
            .post(url)
            .header("content-type", "application/json")
            .body(body.to_string());
        match (&self.config.auth, &self.gcp) {
            (LlmAuth::Key(key), _) => builder = builder.bearer_auth(key),
            (LlmAuth::Gcp, Some(tokens)) => match tokens.token().await {
                Ok(token) => builder = builder.bearer_auth(token),
                Err(detail) => return Sent::failed(CallStatus::EndpointFailed, detail),
            },
            _ => {}
        }
        let response = match builder.send().await {
            Ok(response) => response,
            Err(error) => return Sent::failed(transport_status(&error), transport_detail(&error)),
        };
        let http_status = response.status().as_u16();
        let bytes = match response.bytes().await {
            Ok(bytes) => bytes,
            Err(error) => {
                let mut sent = Sent::failed(transport_status(&error), transport_detail(&error));
                sent.http_status = Some(http_status);
                return sent;
            }
        };
        let mut sent = read_response(http_status, &bytes);
        sent.response = Some(ResponseBytes::from_bytes(&bytes));
        sent
    }
}

fn transport_status(error: &reqwest::Error) -> CallStatus {
    if error.is_timeout() {
        CallStatus::Late
    } else {
        CallStatus::EndpointFailed
    }
}

fn transport_detail(error: &reqwest::Error) -> String {
    // reqwest's message names the URL, which holds no secret: keys travel in a header.
    format!("could not reach the model endpoint: {error}")
}

/// Classifies a response that arrived in full.
fn read_response(http_status: u16, bytes: &[u8]) -> Sent {
    let mut sent = Sent {
        status: CallStatus::Answered,
        http_status: Some(http_status),
        response: None,
        content: None,
        usage: None,
        detail: None,
    };
    if http_status >= 500 {
        sent.status = CallStatus::EndpointFailed;
        sent.detail = Some(format!("the model endpoint failed with HTTP {http_status}"));
        return sent;
    }
    if !(200..300).contains(&http_status) {
        sent.status = CallStatus::Refused;
        sent.detail = Some(format!(
            "the model endpoint refused the request: HTTP {http_status}"
        ));
        return sent;
    }
    let parsed: Option<Value> = serde_json::from_slice(bytes).ok();
    let choice = parsed
        .as_ref()
        .and_then(|value| value.get("choices"))
        .and_then(|choices| choices.get(0));
    let content = choice
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str);
    sent.usage = parsed
        .as_ref()
        .and_then(|value| value.get("usage"))
        .cloned();
    let Some(content) = content else {
        sent.status = CallStatus::EndpointFailed;
        sent.detail = Some("the endpoint's response has no message content".into());
        return sent;
    };
    sent.content = Some(content.to_string());
    if choice
        .and_then(|choice| choice.get("finish_reason"))
        .and_then(Value::as_str)
        == Some("length")
    {
        sent.status = CallStatus::CutOff;
        sent.detail = Some(format!(
            "the answer reached the {MAX_OUTPUT_TOKENS}-token output limit and was cut off"
        ));
    }
    sent
}

/// Bearer tokens from the Google metadata server.
pub(crate) struct GcpTokens {
    client: reqwest::Client,
    url: String,
    cached: Mutex<Option<(String, Instant)>>,
}

/// A token is replaced when less than this is left of its life.
const REFRESH_MARGIN: Duration = Duration::from_secs(300);

impl GcpTokens {
    pub(crate) fn new(client: reqwest::Client) -> Self {
        // GCE_METADATA_HOST is the variable Google's own client libraries read to find the
        // metadata server somewhere other than its usual name, as an emulator does.
        let host = std::env::var("GCE_METADATA_HOST")
            .ok()
            .filter(|host| !host.is_empty())
            .unwrap_or_else(|| "metadata.google.internal".into());
        Self {
            client,
            url: format!(
                "http://{host}/computeMetadata/v1/instance/service-accounts/default/token"
            ),
            cached: Mutex::new(None),
        }
    }

    pub(crate) async fn token(&self) -> Result<String, String> {
        let mut cached = self.cached.lock().await;
        if let Some((token, expires)) = cached.as_ref()
            && expires.saturating_duration_since(Instant::now()) > REFRESH_MARGIN
        {
            return Ok(token.clone());
        }
        let fetched_at = Instant::now();
        let response = self
            .client
            .get(&self.url)
            .header("Metadata-Flavor", "Google")
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|error| format!("could not reach the metadata server: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "the metadata server refused a token: HTTP {}",
                response.status().as_u16()
            ));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|error| format!("could not read the metadata server's answer: {error}"))?;
        let body: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("unreadable token from the metadata server: {error}"))?;
        let token = body
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or("the metadata server's answer has no access_token")?
            .to_string();
        let lifetime = body.get("expires_in").and_then(Value::as_u64).unwrap_or(0);
        *cached = Some((token.clone(), fetched_at + Duration::from_secs(lifetime)));
        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::SocketAddr;
    use std::sync::Mutex as StdMutex;

    use axum::Router;
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::post;

    use super::*;
    use crate::answer::validate;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn configuration_comes_from_the_environment() {
        assert_eq!(LlmConfig::from_vars(vars(&[])), Ok(None));
        let config = LlmConfig::from_vars(vars(&[
            ("BOTSHOT_LLM_URL", "https://llm.example/v1/"),
            ("BOTSHOT_LLM_MODEL", "small-moe"),
            ("BOTSHOT_LLM_API_KEY", "sk-secret"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(config.base_url, "https://llm.example/v1");
        assert_eq!(config.effort, None);
        assert_eq!(config.auth, LlmAuth::Key("sk-secret".into()));
        let effort = LlmConfig::from_vars(vars(&[
            ("BOTSHOT_LLM_URL", "https://llm.example/v1"),
            ("BOTSHOT_LLM_MODEL", "org/small-moe@none"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(
            (effort.model.as_str(), effort.effort.as_deref()),
            ("org/small-moe", Some("none"))
        );
        assert!(!format!("{config:?}").contains("sk-secret"));

        let gcp = LlmConfig::from_vars(vars(&[
            ("BOTSHOT_LLM_URL", "https://llm.example/v1"),
            ("BOTSHOT_LLM_MODEL", "m"),
            ("BOTSHOT_LLM_AUTH", "gcp"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(gcp.auth, LlmAuth::Gcp);

        for broken in [
            vec![("BOTSHOT_LLM_URL", "https://llm.example/v1")],
            vec![
                ("BOTSHOT_LLM_URL", "https://llm.example"),
                ("BOTSHOT_LLM_MODEL", "m"),
            ],
            vec![
                ("BOTSHOT_LLM_URL", "llm.example/v1"),
                ("BOTSHOT_LLM_MODEL", "m"),
            ],
            vec![
                ("BOTSHOT_LLM_URL", "https://llm.example/v1"),
                ("BOTSHOT_LLM_MODEL", "m"),
                ("BOTSHOT_LLM_AUTH", "aws"),
            ],
            vec![
                ("BOTSHOT_LLM_URL", "https://llm.example/v1"),
                ("BOTSHOT_LLM_MODEL", "m"),
                ("BOTSHOT_LLM_AUTH", "gcp"),
                ("BOTSHOT_LLM_API_KEY", "k"),
            ],
        ] {
            assert!(LlmConfig::from_vars(vars(&broken)).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn the_host_shown_never_carries_credentials() {
        let config = LlmConfig {
            base_url: "https://user:pass@llm.example:8443/v1".into(),
            model: "m".into(),
            effort: None,
            auth: LlmAuth::None,
        };
        assert_eq!(config.host(), "llm.example:8443");
    }

    #[test]
    fn the_request_carries_instructions_prompt_schema_and_limits() {
        let request = PromptRequest {
            match_id: "m".into(),
            seat_id: "s1".into(),
            stage: 0,
            run: 1,
            turn: 1,
            prompt: "Buy dips.".into(),
            observation: "mark 100".into(),
            deadline: Duration::from_secs(5),
        };
        let body: Value = serde_json::from_str(&request_body("small-moe", None, &request)).unwrap();
        assert!(body.get("reasoning").is_none());
        let reasoned: Value =
            serde_json::from_str(&request_body("small-moe", Some("none"), &request)).unwrap();
        assert_eq!(reasoned["reasoning"]["effort"], "none");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], FIXED_INSTRUCTIONS);
        let user = body["messages"][1]["content"].as_str().unwrap();
        assert!(user.contains("Buy dips.") && user.contains("mark 100"));
        assert!(user.find("Buy dips.") < user.find("mark 100"));
        assert_eq!(body["max_tokens"], 256);
        assert_eq!(body["temperature"], TEMPERATURE);
        assert_eq!(
            body["response_format"]["json_schema"]["schema"],
            answer_schema()
        );
    }

    #[derive(Clone, Default)]
    struct Fake {
        seen_auth: Arc<StdMutex<Vec<Option<String>>>>,
        seen_agent: Arc<StdMutex<Vec<Option<String>>>>,
    }

    async fn fake_completions(
        State(fake): State<Fake>,
        headers: HeaderMap,
        body: String,
    ) -> (StatusCode, String) {
        let header = |name: &str| {
            headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
        };
        fake.seen_auth.lock().unwrap().push(header("authorization"));
        fake.seen_agent.lock().unwrap().push(header("user-agent"));
        let request: Value = serde_json::from_str(&body).unwrap();
        let user = request["messages"][1]["content"].as_str().unwrap();
        let answer = r#"{"actions":[{"type":"target","position":0.5,"urgency":"normal"}],"memo":"m","say":"s"}"#;
        if user.contains("FAIL") {
            return (StatusCode::BAD_GATEWAY, "upstream gone".into());
        }
        if user.contains("REFUSE") {
            return (StatusCode::BAD_REQUEST, "context too long".into());
        }
        if user.contains("SLOW") {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let finish = if user.contains("CUT") {
            "length"
        } else {
            "stop"
        };
        let response = json!({
            "choices": [{"message": {"role": "assistant", "content": answer}, "finish_reason": finish}],
            "usage": {"prompt_tokens": 900, "completion_tokens": 30},
        });
        (StatusCode::OK, response.to_string())
    }

    async fn serve(fake: Fake) -> SocketAddr {
        let app = Router::new()
            .route("/v1/chat/completions", post(fake_completions))
            .with_state(fake);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        addr
    }

    fn ask(prompt: &str) -> PromptRequest {
        PromptRequest {
            match_id: "m".into(),
            seat_id: "s1".into(),
            stage: 0,
            run: 1,
            turn: 1,
            prompt: prompt.into(),
            observation: "mark 100".into(),
            deadline: Duration::from_millis(200),
        }
    }

    #[tokio::test]
    async fn calls_are_classified_by_what_the_endpoint_did() {
        let fake = Fake::default();
        let addr = serve(fake.clone()).await;
        let model = ConfiguredModel::new(LlmConfig {
            base_url: format!("http://{addr}/v1"),
            model: "small-moe".into(),
            effort: None,
            auth: LlmAuth::Key("sk-secret".into()),
        })
        .unwrap();

        let ok = model.call(ask("Buy dips.")).await;
        assert_eq!(ok.status, CallStatus::Answered);
        assert_eq!(ok.http_status, Some(200));
        validate(ok.content.as_deref().unwrap()).unwrap();
        assert_eq!(ok.usage.as_ref().unwrap()["completion_tokens"], 30);
        match ok.response.as_ref().unwrap() {
            ResponseBytes::Text(text) => assert!(text.contains("\"finish_reason\":\"stop\"")),
            other => panic!("{other:?}"),
        }
        assert!(ok.request.contains("Buy dips."));
        let recorded = serde_json::to_string(&ok).unwrap();
        assert!(!recorded.contains("sk-secret"), "the key is never recorded");
        assert_eq!(
            fake.seen_auth.lock().unwrap()[0].as_deref(),
            Some("Bearer sk-secret")
        );

        assert_eq!(
            model.call(ask("FAIL")).await.status,
            CallStatus::EndpointFailed
        );
        let refused = model.call(ask("REFUSE")).await;
        assert_eq!(refused.status, CallStatus::Refused);
        assert_eq!(refused.http_status, Some(400));
        assert_eq!(model.call(ask("CUT")).await.status, CallStatus::CutOff);

        // Every request names botshot, so a filter that refuses requests without a user agent
        // lets it through.
        let agents = fake.seen_agent.lock().unwrap().clone();
        assert_eq!(agents.len(), 4);
        for agent in agents {
            assert_eq!(agent.as_deref(), Some(crate::USER_AGENT));
        }
        assert!(crate::USER_AGENT.starts_with("botshot/"));

        let started = Instant::now();
        let slow = model.call(ask("SLOW")).await;
        assert_eq!(slow.status, CallStatus::Late);
        assert!(
            started.elapsed() < Duration::from_millis(450),
            "dropped at the deadline"
        );
    }

    #[tokio::test]
    async fn an_unreachable_endpoint_is_an_endpoint_failure() {
        // Bind and drop a listener so the port is known to be closed.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let model = ConfiguredModel::new(LlmConfig {
            base_url: format!("http://{addr}/v1"),
            model: "m".into(),
            effort: None,
            auth: LlmAuth::None,
        })
        .unwrap();
        assert_eq!(
            model.call(ask("x")).await.status,
            CallStatus::EndpointFailed
        );
    }

    #[test]
    fn a_response_without_content_is_the_endpoints_fault() {
        assert_eq!(
            read_response(200, b"{\"choices\":[]}").status,
            CallStatus::EndpointFailed
        );
        assert_eq!(
            read_response(200, b"<html>").status,
            CallStatus::EndpointFailed
        );
        assert_eq!(read_response(503, b"").status, CallStatus::EndpointFailed);
        assert_eq!(read_response(429, b"").status, CallStatus::Refused);
    }
}
