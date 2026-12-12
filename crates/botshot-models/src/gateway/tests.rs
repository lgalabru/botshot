use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use botshot_kit::models::{CallTag, Message, Offline};

use super::*;

fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    move |name| map.get(name).cloned()
}

#[test]
fn the_menu_comes_from_the_environment() {
    let config = GatewayConfig::from_vars(vars(&[
        ("BOTSHOT_LLM_URL", "https://llm.example/api/v1/"),
        ("BOTSHOT_LLM_API_KEY", "sk-secret"),
        (
            "BOTSHOT_LLM_MENU",
            "small=openai/gpt-oss-20b@medium, fast=deepseek/v4-flash@none,raw=x/y@default,big=z/w",
        ),
        ("BOTSHOT_LLM_CONCURRENCY", "4"),
        ("BOTSHOT_TEST_MODEL_LATENCY_MS", "0"),
    ]));
    assert!(config.problems.is_empty(), "{:?}", config.problems);
    assert_eq!(config.url.as_deref(), Some("https://llm.example/api/v1"));
    assert_eq!(config.auth, LlmAuth::Key("sk-secret".into()));
    assert!(!format!("{config:?}").contains("sk-secret"));
    assert_eq!(config.concurrency, 4);
    assert_eq!(config.test_latency_ms, (0, 0));
    let entries: Vec<(&str, &str, Option<&str>)> = config
        .menu
        .iter()
        .map(|e| {
            (
                e.id.as_str(),
                e.provider_model.as_str(),
                e.effort.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        entries,
        vec![
            ("small", "openai/gpt-oss-20b", Some("medium")),
            ("fast", "deepseek/v4-flash", Some("none")),
            ("raw", "x/y", None),
            ("big", "z/w", Some("low")),
        ]
    );

    let single = GatewayConfig::from_vars(vars(&[
        ("BOTSHOT_LLM_URL", "https://llm.example/v1"),
        ("BOTSHOT_LLM_MODEL", "small-moe"),
        ("BOTSHOT_LLM_AUTH", "gcp"),
    ]));
    assert_eq!(single.menu[0].id, "configured");
    assert_eq!(single.menu[0].provider_model, "small-moe");
    assert_eq!(single.auth, LlmAuth::Gcp);
    assert_eq!(single.test_latency_ms, DEFAULT_TEST_LATENCY_MS);

    let broken = GatewayConfig::from_vars(vars(&[
        ("BOTSHOT_LLM_URL", "llm.example"),
        ("BOTSHOT_LLM_MENU", "test=a/b,ok=a/b,ok=c/d,nopair,=x"),
        ("BOTSHOT_LLM_CONCURRENCY", "0"),
    ]));
    assert_eq!(broken.url, None);
    assert_eq!(broken.menu.len(), 1);
    assert_eq!(broken.problems.len(), 6, "{:?}", broken.problems);
}

#[test]
fn test_is_always_on_the_menu_and_the_default_when_alone() {
    let gateway = Gateway::test_only();
    let menu = gateway.menu();
    assert_eq!(menu.len(), 1);
    assert_eq!(menu[0].id, TEST_MODEL);
    assert_eq!(gateway.default_model(), TEST_MODEL);

    // Configured models without a URL are listed, unavailable, and calls to them fail at once.
    let config = GatewayConfig::from_vars(vars(&[("BOTSHOT_LLM_MENU", "small=a/b")]));
    let gateway = Gateway::new(config, None);
    let menu = gateway.menu();
    assert_eq!(menu.len(), 2);
    assert!(!menu[0].available);
    assert!(menu[0].note.is_some());
    assert_eq!(gateway.default_model(), TEST_MODEL);
    let result = gateway.start(spec("small", None)).try_take().unwrap();
    assert_eq!(result.status, CallStatus::Failed);
    let unknown = gateway.start(spec("nope", None)).try_take().unwrap();
    assert_eq!(unknown.status, CallStatus::Failed);
}

fn order_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "side": {"type": "string", "enum": ["buy", "sell", "hold"]},
            "size": {"type": "integer", "minimum": 0, "maximum": 10},
            "say": {"type": "string", "maxLength": 40}
        },
        "required": ["side", "size", "say"],
        "additionalProperties": false
    })
}

fn spec(model: &str, schema: Option<Value>) -> CallSpec {
    CallSpec {
        model: model.into(),
        system: "You trade.".into(),
        messages: vec![Message {
            role: Role::User,
            content: "Decide.".into(),
        }],
        schema,
        schema_name: "order".into(),
        max_tokens: 300,
        temperature: 0.7,
        seed: 42,
        deadline: Duration::from_millis(1500),
        offline: None,
        tag: CallTag {
            seat_id: Some("s1".into()),
            purpose: "decide".into(),
        },
    }
}

#[test]
fn the_test_model_is_seeded_and_valid() {
    let gateway = Gateway::test_only();
    for seed in 0..300 {
        let mut call = spec(TEST_MODEL, Some(order_schema()));
        call.seed = seed;
        let first = gateway.start(call.clone()).try_take().unwrap();
        assert_eq!(first.status, CallStatus::Ok, "{:?}", first.error);
        schema::validate(&order_schema(), first.json.as_ref().unwrap()).unwrap();
        let again = gateway.start(call).try_take().unwrap();
        assert_eq!(first.text, again.text);
        assert_eq!(first.request, again.request);
    }

    let free = gateway.start(spec(TEST_MODEL, None)).try_take().unwrap();
    assert_eq!(free.status, CallStatus::Ok);
    assert!(free.text.starts_with("Test model"));
    assert!(free.json.is_none());

    // An offline heuristic is used as it is, and still checked.
    let mut call = spec(TEST_MODEL, Some(order_schema()));
    let offline: Offline =
        Arc::new(|seed| json!({"side": "hold", "size": seed % 3, "say": "house"}));
    call.offline = Some(offline);
    let result = gateway.start(call.clone()).try_take().unwrap();
    assert_eq!(
        result.json.unwrap(),
        json!({"side": "hold", "size": 0, "say": "house"})
    );
    call.offline = Some(Arc::new(|_| json!({"side": "short"})));
    let result = gateway.start(call).try_take().unwrap();
    assert_eq!(result.status, CallStatus::Invalid);

    // A schema outside the supported subset is refused when the call is made.
    let bad = gateway
        .start(spec(
            TEST_MODEL,
            Some(json!({"type": "string", "pattern": "x"})),
        ))
        .try_take()
        .unwrap();
    assert_eq!(bad.status, CallStatus::Failed);
    assert!(bad.error.unwrap().contains("pattern"));
}

#[test]
fn the_test_model_takes_its_time_and_can_be_late() {
    let mut config = GatewayConfig::test_only();
    config.test_latency_ms = (150, 400);
    let gateway = Gateway::new(config, None);
    let started = Instant::now();
    let mut pending = gateway.start(spec(TEST_MODEL, Some(order_schema())));
    assert!(pending.try_take().is_none());
    let result = pending.wait(Duration::from_secs(2)).unwrap();
    let waited = started.elapsed().as_millis() as u64;
    assert!((150..=400).contains(&result.latency_ms));
    assert!(
        waited + 5 >= result.latency_ms,
        "{waited} {}",
        result.latency_ms
    );
    assert_eq!(result.status, CallStatus::Ok);

    let mut call = spec(TEST_MODEL, Some(order_schema()));
    call.deadline = Duration::from_millis(100);
    let result = gateway.start(call).wait(Duration::from_secs(2)).unwrap();
    assert_eq!(result.status, CallStatus::Late);
    assert_eq!(result.latency_ms, 100);
}

/// What the stub endpoint saw.
#[derive(Clone, Default)]
struct Stub {
    hits: Arc<Mutex<HashMap<String, usize>>>,
    bodies: Arc<Mutex<Vec<Value>>>,
    auth: Arc<Mutex<Vec<Option<String>>>>,
    in_flight: Arc<AtomicUsize>,
    peak: Arc<AtomicUsize>,
    dropped: Arc<AtomicUsize>,
}

/// Counts a handler that never finished because the client went away.
struct DropWatch {
    dropped: Arc<AtomicUsize>,
    armed: bool,
}

impl Drop for DropWatch {
    fn drop(&mut self) {
        if self.armed {
            self.dropped.fetch_add(1, Ordering::SeqCst);
        }
    }
}

fn completion(content: &str, finish: &str) -> String {
    json!({
        "choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": finish}],
        "usage": {
            "prompt_tokens": 120,
            "completion_tokens": 40,
            "completion_tokens_details": {"reasoning_tokens": 12},
            "cost": 0.000123,
        },
    })
    .to_string()
}

const GOOD: &str = r#"{"side":"buy","size":3,"say":"going long"}"#;

async fn chat(State(stub): State<Stub>, headers: HeaderMap, body: String) -> (StatusCode, String) {
    let request: Value = serde_json::from_str(&body).unwrap();
    let model = request["model"].as_str().unwrap().to_string();
    let hit = {
        let mut hits = stub.hits.lock().unwrap();
        let count = hits.entry(model.clone()).or_default();
        *count += 1;
        *count
    };
    stub.bodies.lock().unwrap().push(request.clone());
    stub.auth.lock().unwrap().push(
        headers
            .get("authorization")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string),
    );
    match model.as_str() {
        "ok" => (StatusCode::OK, completion(GOOD, "stop")),
        "fenced" => (StatusCode::OK, completion(&format!("```json\n{GOOD}\n```"), "stop")),
        "prose" => (StatusCode::OK, completion("I would buy.", "stop")),
        "off-schema" => (StatusCode::OK, completion(r#"{"side":"short","size":3,"say":""}"#, "stop")),
        "cut" => (StatusCode::OK, completion("", "length")),
        "flaky" if hit == 1 => (StatusCode::SERVICE_UNAVAILABLE, "busy".into()),
        "flaky" => (StatusCode::OK, completion(GOOD, "stop")),
        "limited" if hit == 1 => (StatusCode::TOO_MANY_REQUESTS, "slow down".into()),
        "limited" => (StatusCode::OK, completion(GOOD, "stop")),
        "down" => (StatusCode::BAD_GATEWAY, "upstream gone".into()),
        "refuses" => (StatusCode::BAD_REQUEST, "context too long".into()),
        "error-body" => (StatusCode::OK, json!({"error": {"message": "provider exploded"}}).to_string()),
        "picky" if request.get("reasoning").is_some() => (
            StatusCode::BAD_REQUEST,
            json!({"error": {"message": "Unsupported parameter: 'reasoning' is not supported with this model."}}).to_string(),
        ),
        "picky" => (StatusCode::OK, completion(GOOD, "stop")),
        "hang" => {
            let mut watch = DropWatch { dropped: stub.dropped.clone(), armed: true };
            tokio::time::sleep(Duration::from_secs(5)).await;
            watch.armed = false;
            (StatusCode::OK, completion(GOOD, "stop"))
        }
        "busy" => {
            let now = stub.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            stub.peak.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(100)).await;
            stub.in_flight.fetch_sub(1, Ordering::SeqCst);
            (StatusCode::OK, completion(GOOD, "stop"))
        }
        other => (StatusCode::NOT_FOUND, format!("no model {other}")),
    }
}

async fn models() -> String {
    // Every stub model is listed except "missing"; only "ok" has prices.
    let mut data: Vec<Value> = MODELS
        .iter()
        .filter(|model| !["ok", "missing"].contains(model))
        .map(|model| json!({"id": model}))
        .collect();
    data.push(
        json!({"id": "ok", "pricing": {"prompt": "0.0000000900", "completion": "0.0000003600"}}),
    );
    json!({ "data": data }).to_string()
}

async fn serve(stub: Stub) -> SocketAddr {
    let app = Router::new()
        .route("/v1/chat/completions", post(chat))
        .route("/v1/models", get(models))
        .with_state(stub);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    addr
}

const MODELS: &[&str] = &[
    "ok",
    "fenced",
    "prose",
    "off-schema",
    "cut",
    "flaky",
    "limited",
    "down",
    "refuses",
    "error-body",
    "picky",
    "hang",
    "busy",
    "missing",
];

async fn gateway_for(addr: SocketAddr, concurrency: &str) -> Arc<Gateway> {
    let menu: Vec<String> = MODELS.iter().map(|m| format!("{m}={m}")).collect();
    let config = GatewayConfig::from_vars(vars(&[
        ("BOTSHOT_LLM_URL", &format!("http://{addr}/v1")),
        ("BOTSHOT_LLM_API_KEY", "sk-secret"),
        ("BOTSHOT_LLM_MENU", &menu.join(",")),
        ("BOTSHOT_LLM_CONCURRENCY", concurrency),
    ]));
    let gateway = Gateway::new(config, Some(Handle::current()));
    let waiter = gateway.clone();
    tokio::task::spawn_blocking(move || assert!(waiter.wait_for_catalog(Duration::from_secs(5))))
        .await
        .unwrap();
    gateway
}

async fn finish(pending: Pending) -> CallResult {
    tokio::task::spawn_blocking(move || {
        let mut pending = pending;
        pending
            .wait(Duration::from_secs(10))
            .expect("a result is always delivered")
    })
    .await
    .unwrap()
}

async fn ask(gateway: &Gateway, model: &str) -> CallResult {
    finish(gateway.start(spec(model, Some(order_schema())))).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_status_comes_from_what_the_endpoint_did() {
    let stub = Stub::default();
    let addr = serve(stub.clone()).await;
    let gateway = gateway_for(addr, "32").await;

    let menu = gateway.menu();
    let ok = menu.iter().find(|option| option.id == "ok").unwrap();
    assert_eq!((ok.input_price, ok.output_price), (Some(0.09), Some(0.36)));
    assert!(ok.available);
    let missing = menu.iter().find(|option| option.id == "missing").unwrap();
    assert!(
        !missing.available,
        "a model the endpoint does not list is unavailable"
    );
    assert_eq!(gateway.default_model(), "ok");

    let result = ask(&gateway, "ok").await;
    assert_eq!(result.status, CallStatus::Ok, "{:?}", result.error);
    assert_eq!(result.json.as_ref().unwrap()["side"], "buy");
    assert_eq!(result.usage.prompt_tokens, 120);
    assert_eq!(result.usage.completion_tokens, 40);
    assert_eq!(result.usage.reasoning_tokens, 12);
    assert_eq!(result.usage.cost_usd, Some(0.000123));
    assert_eq!(result.tag.purpose, "decide");
    let sent: Value = serde_json::from_str(&result.request).unwrap();
    assert_eq!(sent["model"], "ok");
    assert_eq!(
        sent["messages"][0],
        json!({"role": "system", "content": "You trade."})
    );
    assert_eq!(sent["reasoning"], json!({"effort": "low"}));
    assert_eq!(sent["response_format"]["type"], "json_schema");
    assert_eq!(sent["response_format"]["json_schema"]["name"], "order");
    assert_eq!(sent["response_format"]["json_schema"]["strict"], true);
    assert_eq!(
        sent["response_format"]["json_schema"]["schema"],
        order_schema()
    );
    assert_eq!(
        serde_json::from_str::<Value>(&result.response).unwrap()["usage"]["cost"],
        0.000123
    );
    assert_eq!(
        stub.auth.lock().unwrap()[0].as_deref(),
        Some("Bearer sk-secret")
    );
    let recorded = serde_json::to_string(&result).unwrap();
    assert!(!recorded.contains("sk-secret"));
    assert!(!format!("{gateway:?}").contains("sk-secret"));

    assert_eq!(ask(&gateway, "fenced").await.status, CallStatus::Ok);
    for model in ["prose", "off-schema", "cut"] {
        let result = ask(&gateway, model).await;
        assert_eq!(result.status, CallStatus::Invalid, "{model}");
        assert!(result.error.is_some());
        assert!(!result.response.is_empty());
    }
    assert!(
        ask(&gateway, "cut")
            .await
            .error
            .unwrap()
            .contains("12 reasoning tokens")
    );
    for model in ["down", "refuses", "error-body", "missing"] {
        let result = ask(&gateway, model).await;
        assert_eq!(result.status, CallStatus::Failed, "{model}");
        assert!(!result.error.unwrap().contains("sk-secret"));
    }

    // Free text: no response_format, any text is fine.
    let free = finish(gateway.start(spec("prose", None))).await;
    assert_eq!(free.status, CallStatus::Ok);
    assert_eq!(free.text, "I would buy.");
    assert!(
        serde_json::from_str::<Value>(&free.request)
            .unwrap()
            .get("response_format")
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn overload_is_retried_once() {
    let stub = Stub::default();
    let addr = serve(stub.clone()).await;
    let gateway = gateway_for(addr, "32").await;
    assert_eq!(ask(&gateway, "flaky").await.status, CallStatus::Ok);
    assert_eq!(ask(&gateway, "limited").await.status, CallStatus::Ok);
    assert_eq!(ask(&gateway, "down").await.status, CallStatus::Failed);
    let hits = stub.hits.lock().unwrap().clone();
    assert_eq!(hits["flaky"], 2);
    assert_eq!(hits["limited"], 2);
    assert_eq!(hits["down"], 2, "one retry, not more");
    assert_eq!(hits.get("refuses"), None);
    ask(&gateway, "refuses").await;
    assert_eq!(
        stub.hits.lock().unwrap()["refuses"],
        1,
        "a plain 400 is not retried"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_connection_is_dropped_at_the_deadline() {
    let stub = Stub::default();
    let addr = serve(stub.clone()).await;
    let gateway = gateway_for(addr, "32").await;
    let mut call = spec("hang", Some(order_schema()));
    call.deadline = Duration::from_millis(300);
    let started = Instant::now();
    let result = finish(gateway.start(call)).await;
    let waited = started.elapsed();
    assert_eq!(result.status, CallStatus::Late);
    assert!(
        waited >= Duration::from_millis(300) && waited < Duration::from_millis(600),
        "{waited:?}"
    );
    assert!(
        result.request.contains("\"hang\""),
        "a late call still records its request"
    );
    // The server sees the client go away: its handler is dropped mid-sleep.
    for _ in 0..50 {
        if stub.dropped.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(stub.dropped.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_parameter_is_dropped_for_that_model_from_then_on() {
    let stub = Stub::default();
    let addr = serve(stub.clone()).await;
    let gateway = gateway_for(addr, "32").await;
    let first = ask(&gateway, "picky").await;
    assert_eq!(first.status, CallStatus::Ok, "{:?}", first.error);
    assert!(
        serde_json::from_str::<Value>(&first.request)
            .unwrap()
            .get("reasoning")
            .is_none()
    );
    assert_eq!(
        gateway.dropped_parameters("picky"),
        vec!["reasoning".to_string()]
    );
    assert_eq!(ask(&gateway, "picky").await.status, CallStatus::Ok);
    assert_eq!(
        stub.hits.lock().unwrap()["picky"],
        3,
        "two for the first call, one after"
    );
    // Other models still get the parameter.
    let ok = ask(&gateway, "ok").await;
    assert!(
        serde_json::from_str::<Value>(&ok.request)
            .unwrap()
            .get("reasoning")
            .is_some()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn calls_over_the_cap_queue_and_their_deadline_counts_from_the_start() {
    let stub = Stub::default();
    let addr = serve(stub.clone()).await;
    let gateway = gateway_for(addr, "3").await;
    let pendings: Vec<Pending> = (0..9)
        .map(|_| gateway.start(spec("busy", Some(order_schema()))))
        .collect();
    let mut results = Vec::new();
    for pending in pendings {
        results.push(finish(pending).await);
    }
    assert!(results.iter().all(|result| result.status == CallStatus::Ok));
    assert_eq!(stub.peak.load(Ordering::SeqCst), 3);
    let slowest = results
        .iter()
        .map(|result| result.latency_ms)
        .max()
        .unwrap();
    assert!(
        slowest >= 300,
        "nine calls, three at a time, 100 ms each: {slowest}"
    );

    // A queued call that waits past its deadline is late without ever being sent.
    let blockers: Vec<Pending> = (0..3)
        .map(|_| {
            let mut call = spec("hang", None);
            call.deadline = Duration::from_millis(800);
            gateway.start(call)
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut queued = spec("ok", None);
    queued.deadline = Duration::from_millis(200);
    let before = stub.hits.lock().unwrap().get("ok").copied().unwrap_or(0);
    let result = finish(gateway.start(queued)).await;
    assert_eq!(result.status, CallStatus::Late);
    assert!(result.latency_ms < 400);
    assert_eq!(
        stub.hits.lock().unwrap().get("ok").copied().unwrap_or(0),
        before
    );
    for pending in blockers {
        assert_eq!(finish(pending).await.status, CallStatus::Late);
    }
}

#[test]
fn refused_parameters_are_read_from_the_error() {
    let sent = r#"{"model":"m","seed":1,"temperature":0.7,"reasoning":{"effort":"low"}}"#;
    assert_eq!(
        refused_parameters(br#"{"error":"Unsupported parameter: temperature"}"#, sent),
        vec!["temperature".to_string()]
    );
    assert!(refused_parameters(b"context length exceeded", sent).is_empty());
    // A parameter that was not sent is never "dropped".
    let no_seed = r#"{"model":"m"}"#;
    assert!(refused_parameters(b"unknown field seed", no_seed).is_empty());
}
