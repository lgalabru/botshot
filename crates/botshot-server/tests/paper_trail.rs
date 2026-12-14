//! A whole Paper Trail match through the real router and the real ONNX runner: the `quick_test`
//! preset, three house readers and two teams' uploads (one first sends a file over the cap, a
//! file that is not a model and a Trader), spectators who trade, the drawn one who chooses, the
//! finish, results and the record.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use botshot_engine::catalog::Registry;
use botshot_kit::Env;
use botshot_kit::offline::OfflineModels;
use botshot_server::{AdminAuth, App, Build, Config, RunnerLoader, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tower::ServiceExt;

const KEY: &str = "a-long-organizer-key-for-paper-trail-tests";

macro_rules! house_reader {
    ($id:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../botshot-games/src/paper_trail/house/",
            $id,
            ".onnx"
        ))
    };
}

const TRADER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../botshot-runner/samples/hold.onnx"
));

const COMPANIES: [&str; 6] = ["HALO", "MRSH", "KITE", "PLUM", "VOLT", "ORCA"];

struct Server {
    app: App,
    _addr: SocketAddr,
    _dir: tempfile::TempDir,
}

impl Server {
    async fn start() -> Self {
        let env = Env {
            models: Arc::new(OfflineModels::new()),
            loader: Some(Arc::new(RunnerLoader)),
            data_dir: None,
        };
        let registry = Registry::new(Vec::new(), Err("no prompt model in tests".into()), None)
            .with_modules(botshot_games::games(), env);
        let dir = tempfile::tempdir().unwrap();
        let app = App::load(Config {
            data_dir: dir.path().to_path_buf(),
            archive_dir: None,
            web_dir: None,
            auth: AdminAuth::new(Some(KEY.into()), ""),
            build: Build::from_env(),
            registry,
        })
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(axum::serve(listener, router(app.clone())).into_future());
        Self {
            app,
            _addr: addr,
            _dir: dir,
        }
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        content_type: &str,
        body: Vec<u8>,
    ) -> (StatusCode, Vec<u8>) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, content_type);
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = router(self.app.clone())
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec())
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let bytes = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        let (status, bytes) = self
            .raw(method, path, token, "application/json", bytes)
            .await;
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn ok(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Value {
        let (status, value) = self.call(method.clone(), path, token, body).await;
        assert!(status.is_success(), "{method} {path}: {status} {value}");
        value
    }

    async fn upload(
        &self,
        token: &str,
        slot: &str,
        name: &str,
        bytes: &[u8],
    ) -> (StatusCode, Value) {
        let (status, body) = self
            .raw(
                Method::PUT,
                &format!("/api/me/entry/files/{slot}?filename={name}"),
                Some(token),
                "application/octet-stream",
                bytes.to_vec(),
            )
            .await;
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn action(&self, id: &str, action: &str) -> Value {
        self.ok(
            Method::POST,
            &format!("/api/admin/matches/{id}/actions"),
            Some(KEY),
            Some(json!({ "action": action })),
        )
        .await
    }

    async fn admin(&self, id: &str) -> Value {
        self.ok(
            Method::GET,
            &format!("/api/admin/matches/{id}"),
            Some(KEY),
            None,
        )
        .await
    }

    async fn act(&self, id: &str, token: &str, action: Value) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            &format!("/api/matches/{id}/act"),
            Some(token),
            Some(json!({ "action": action })),
        )
        .await
    }

    async fn wait_for(&self, id: &str, phase: &str, limit: Duration) -> Value {
        let started = std::time::Instant::now();
        loop {
            let view = self.admin(id).await;
            if view["phase"] == phase {
                return view;
            }
            assert!(
                started.elapsed() < limit,
                "match {id} never reached {phase}: {}",
                view["phase"]
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Sends `action` until the game takes it, while `retry` names the refusals to wait out.
    async fn until_taken(&self, id: &str, token: &str, action: Value, retry: &[&str]) -> Value {
        let started = std::time::Instant::now();
        loop {
            let (status, body) = self.act(id, token, action.clone()).await;
            if status == StatusCode::OK {
                return body;
            }
            let message = body["error"]["message"].as_str().unwrap_or_default();
            assert!(
                retry
                    .iter()
                    .any(|name| message.starts_with(&format!("{name}:")))
                    || message.contains("not running"),
                "{status} {body}"
            );
            assert!(
                started.elapsed() < Duration::from_secs(120),
                "{action} was never taken"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_quick_test_paper_trail_plays_to_the_end_over_http() {
    let server = Server::start().await;

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "paper_trail")
        .expect("paper_trail is in the catalog")
        .clone();
    assert_eq!(game["number"], 6);
    assert_eq!(game["engine"], "module");
    let slots = game["entry"]["files"].as_array().unwrap();
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0]["slot"], "reader");
    assert_eq!(slots[0]["max_bytes"], 262_144);
    assert_eq!(game["house"].as_array().unwrap().len(), 5);
    let mut settings = game["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "quick_test")
        .unwrap()["settings"]
        .clone();
    // A debug build's runner is slow; the longest deadline keeps late calls out of the test.
    settings["deadline_ms"] = json!(1000);

    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(
                json!({"name": "Paper Trail", "game": "paper_trail", "tags": ["test"],
                        "settings": settings}),
            ),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let opened = server.action(&id, "open_registration").await;
    let code = opened["join_code"].as_str().unwrap().to_string();

    let mut tokens = Vec::new();
    for name in ["Flow team", "Mixed bag"] {
        let joined = server
            .ok(
                Method::POST,
                "/api/join",
                None,
                Some(json!({"code": code, "team_name": name})),
            )
            .await;
        let token = joined["token"].as_str().unwrap().to_string();
        server
            .ok(
                Method::PUT,
                "/api/me/entry",
                Some(&token),
                Some(json!({"kind": "module"})),
            )
            .await;
        tokens.push(token);
    }
    let (flow, mixed) = (tokens[0].as_str(), tokens[1].as_str());

    let (status, entry) = server
        .upload(flow, "reader", "mine.onnx", house_reader!("flow_reader"))
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    assert!(
        entry["summary"].as_str().unwrap().starts_with("Reader · "),
        "{entry}"
    );

    // Over the slot's cap is refused before the game sees it; a file that is not a model and a
    // Trader each fail the check by name.
    let (status, body) = server
        .upload(mixed, "reader", "big.onnx", &vec![0u8; 300 * 1024])
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    for (name, bytes, error) in [
        ("notes.onnx", &b"these are not weights"[..], "not_a_model:"),
        ("hold.onnx", TRADER, "bad_contract:"),
    ] {
        let (status, entry) = server.upload(mixed, "reader", name, bytes).await;
        assert_eq!(status, StatusCode::OK, "{entry}");
        assert_eq!(entry["check"]["status"], "failed", "{entry}");
        let detail = entry["check"]["detail"].as_str().unwrap();
        assert!(detail.contains(error), "{name}: {detail}");
    }
    let (status, entry) = server
        .upload(mixed, "reader", "careful.onnx", house_reader!("skeptic"))
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["check"]["status"], "passed", "{entry}");

    for (name, house) in [
        ("Prior", "prior"),
        ("Whale watcher", "whale_watcher"),
        ("Hothead", "hothead"),
    ] {
        server
            .ok(
                Method::POST,
                &format!("/api/admin/matches/{id}/seats"),
                Some(KEY),
                Some(json!({"name": name, "kind": "house", "house_id": house})),
            )
            .await;
    }
    let mut crowd = Vec::new();
    for name in ["Ada", "Bo", "Cy", "Di"] {
        let joined = server
            .ok(
                Method::POST,
                &format!("/api/matches/{id}/crowd"),
                None,
                Some(json!({"name": name})),
            )
            .await;
        crowd.push(joined["token"].as_str().unwrap().to_string());
    }

    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    // The stage qualifies its five readers before it answers anyone: 300 calls each, which in
    // a debug build on a busy machine can outlast the two seconds the host waits for an answer
    // (503). Staying in the draw changes nothing, so it is safe to send until it is answered.
    let started = std::time::Instant::now();
    loop {
        let (status, body) = server
            .act(&id, &crowd[0], json!({"type": "opt_out", "out": false}))
            .await;
        if status == StatusCode::OK {
            break;
        }
        assert!(
            status == StatusCode::SERVICE_UNAVAILABLE
                || body["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("not running"),
            "{status} {body}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "the stage never answered"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // Everyone trades in the warm-up.
    for (i, token) in crowd.iter().enumerate() {
        let side = if i % 2 == 0 { "buy" } else { "sell" };
        let trade = json!({"type": "trade", "company": COMPANIES[i], "side": side, "size": 5});
        let taken = server
            .until_taken(&id, token, trade, &["market_closed"])
            .await;
        assert_eq!(taken["result"]["filled"].as_f64(), Some(5.0), "{taken}");
    }
    // A seat may not trade.
    let (status, body) = server
        .act(
            &id,
            flow,
            json!({"type": "trade", "company": "HALO", "side": "buy", "size": 5}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    // Round 1 draws one of the four. Each tries every company until one choice is taken: the
    // rest are told they are not insiders, or that the company is not on their list.
    let started = std::time::Instant::now();
    let (insider, company) = 'found: loop {
        for token in &crowd {
            for company in COMPANIES {
                let choice = json!({"type": "choose", "company": company, "event": "merger"});
                let (status, body) = server.act(&id, token, choice).await;
                if status == StatusCode::OK {
                    break 'found (token.clone(), company);
                }
                let message = body["error"]["message"].as_str().unwrap_or_default();
                assert!(
                    ["not_insider:", "not_on_shortlist:"]
                        .iter()
                        .any(|name| message.starts_with(name)),
                    "{status} {body}"
                );
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "nobody could choose"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let (status, body) = server
        .act(
            &id,
            &insider,
            json!({"type": "choose", "company": company, "event": "recall"}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("already_chosen:"),
        "{body}"
    );
    // The insider trades on it; a bystander trades too.
    for token in [&insider, &crowd[0], &crowd[1]] {
        server
            .until_taken(
                &id,
                token,
                json!({"type": "trade", "company": company, "side": "buy", "size": 20}),
                &["rate_limited"],
            )
            .await;
    }

    let done = server
        .wait_for(&id, "finished", Duration::from_secs(300))
        .await;
    let result = &done["module_results"].as_array().unwrap()[0];
    assert_eq!(result["voided"], false);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["rank"], i + 1);
    }
    // The teams joined first, so the prior is the third seat.
    let prior = rows.iter().find(|r| r["seat_id"] == "s3").unwrap();
    assert_eq!(
        prior["detail"]["round_scores"],
        json!([0.0, 0.0]),
        "{prior}"
    );
    let summary = &result["summary"];
    assert_eq!(summary["ledger_ok"], true, "{summary}");
    assert_eq!(summary["insiders"]["total"], 2, "{summary}");
    assert_eq!(summary["insiders"]["people"], 2, "{summary}");

    // The record: the frames were written, and the person's choice was theirs.
    let (status, bytes) = server
        .raw(
            Method::GET,
            &format!("/api/admin/matches/{id}/record"),
            Some(KEY),
            "application/json",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8_lossy(&bytes);
    for kind in [
        "pt.entries",
        "pt.tape",
        "pt.call",
        "pt.case",
        "pt.lottery_commit",
        "pt.lottery_open",
        "pt.choice_commit",
        "pt.choice_open",
        "pt.reveal",
        "pt.score",
        "pt.checks",
    ] {
        assert!(text.contains(kind), "no {kind} in the record");
    }
    let records: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|l| game_record(&l).cloned())
        .collect();
    let by: Vec<&Value> = records
        .iter()
        .filter(|r| r["kind"] == "pt.choice_commit")
        .map(|r| &r["body"]["by"])
        .collect();
    assert_eq!(by, [&json!("person"), &json!("auto")], "{by:?}");
    let faults = records
        .iter()
        .filter(|r| r["kind"] == "doc_event" && r["body"]["event"]["kind"] == "model_fault")
        .count();
    assert_eq!(faults, 0);
}

/// The game's own `{kind, body}`, which a record line of kind `game` carries as its body.
fn game_record(line: &Value) -> Option<&Value> {
    (line["kind"] == "game").then_some(&line["body"])
}
