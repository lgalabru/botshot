//! A whole Pick-Off match through the real router and the real ONNX runner: the `quick_test`
//! preset, the five house makers and one team's upload (it first sends a file over the cap and
//! one that is not a model), spectators who trade, the finish, results and the record.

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

const KEY: &str = "a-long-organizer-key-for-the-pick-off-tests";

const READER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../botshot-games/src/pick_off/house/flow_reader.onnx"
));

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

    async fn upload(&self, token: &str, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
        let (status, body) = self
            .raw(
                Method::PUT,
                &format!("/api/me/entry/files/maker?filename={name}"),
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
}

fn error_name(body: &Value) -> String {
    body["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_quick_test_pick_off_plays_to_the_end_over_http() {
    let server = Server::start().await;

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "pick_off")
        .expect("pick_off is in the catalog")
        .clone();
    assert_eq!(game["engine"], "module");
    let slots = game["entry"]["files"].as_array().unwrap();
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0]["slot"], "maker");
    assert_eq!(slots[0]["max_bytes"], 65536);
    assert_eq!(game["house"].as_array().unwrap().len(), 5);
    let mut settings = game["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "quick_test")
        .unwrap()["settings"]
        .clone();
    // A debug build's runner is slow: longer steps allow a deadline whose fifth, the entry
    // check's limit per call, it meets.
    settings["step_ms"] = json!(500);
    settings["deadline_ms"] = json!(20);

    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(
                json!({"name": "Pick-Off", "game": "pick_off", "tags": ["test"],
                        "settings": settings}),
            ),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let opened = server.action(&id, "open_registration").await;
    let code = opened["join_code"].as_str().unwrap().to_string();

    let joined = server
        .ok(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": code, "team_name": "Readers"})),
        )
        .await;
    let team = joined["token"].as_str().unwrap().to_string();
    server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&team),
            Some(json!({"kind": "module", "options": {}})),
        )
        .await;

    // A file over the cap is refused before the game sees it; one that is not a model fails
    // the check by name; then the team uploads a real model.
    let (status, body) = server.upload(&team, "big.onnx", &vec![7u8; 70_000]).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    let (status, entry) = server
        .upload(&team, "notes.onnx", b"these are not weights")
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["check"]["status"], "failed", "{entry}");
    assert!(
        entry["check"]["detail"]
            .as_str()
            .unwrap()
            .starts_with("not_a_model:"),
        "{entry}"
    );
    let (status, entry) = server.upload(&team, "reader.onnx", READER).await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    assert!(
        entry["summary"].as_str().unwrap().starts_with("Maker · "),
        "{entry}"
    );

    for (name, house) in [
        ("Tight", "tight_quoter"),
        ("Wide", "wide_quoter"),
        ("Skewer", "skewer"),
        ("Leaner", "momentum_leaner"),
        ("Reader", "flow_reader"),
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
    let mut fans = Vec::new();
    for n in 1..=4 {
        let fan = server
            .ok(
                Method::POST,
                &format!("/api/matches/{id}/crowd"),
                None,
                Some(json!({"name": format!("Fan {n}")})),
            )
            .await;
        fans.push(fan["token"].as_str().unwrap().to_string());
    }

    server.action(&id, "lock").await;
    server.action(&id, "start").await;

    // The fans trade until the market closes: buys and sells by turns, each waiting out its
    // cooldown and the warm-up. A seat may not trade, and a bad order is named.
    let (status, body) = server
        .act(
            &id,
            &team,
            json!({"type": "trade", "side": "buy", "qty": 1}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let mut filled = 0;
    let mut refused = std::collections::BTreeMap::<String, u32>::new();
    let started = std::time::Instant::now();
    let mut turn = 0u32;
    let mut bad_sent = false;
    loop {
        let view = server.admin(&id).await;
        if view["phase"] == "finished" {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(300),
            "the match never finished"
        );
        // Once the market is open, and before this turn's orders start any cooldown.
        if filled > 0 && !bad_sent {
            bad_sent = true;
            let (status, body) = server
                .act(
                    &id,
                    &fans[0],
                    json!({"type": "trade", "side": "buy", "qty": 99}),
                )
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(error_name(&body), "bad_qty", "{body}");
        }
        for (n, fan) in fans.iter().enumerate() {
            let side = if (turn + n as u32).is_multiple_of(2) {
                "buy"
            } else {
                "sell"
            };
            let qty = 1 + (turn + n as u32) % 5;
            let (status, body) = server
                .act(&id, fan, json!({"type": "trade", "side": side, "qty": qty}))
                .await;
            if status == StatusCode::OK {
                if body["result"]["filled"].as_i64().unwrap_or(0) > 0 {
                    filled += 1;
                }
            } else {
                *refused.entry(error_name(&body)).or_default() += 1;
            }
        }
        turn += 1;
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    assert!(
        filled >= 20,
        "the fans traded: {filled}, refused {refused:?}"
    );
    assert!(bad_sent);
    // The last two are the host's own answers once the stage has returned: the fans' last turn
    // of orders is sent without looking at the phase, so some of it can arrive after the bell.
    for name in refused.keys() {
        assert!(
            [
                "closed",
                "cooldown",
                "position_limit",
                "no_quote",
                "",
                "the game did not take this action",
                "No stage is running"
            ]
            .contains(&name.as_str()),
            "an unexpected refusal: {refused:?}"
        );
    }

    let done = server.admin(&id).await;
    let result = &done["module_results"].as_array().unwrap()[0];
    assert_eq!(result["label"], "Market");
    assert_eq!(result["voided"], false);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["rank"], i + 1);
    }
    let summary = &result["summary"];
    assert_eq!(summary["zero_sum_ok"], true, "{summary}");
    assert!(summary["jumps"].as_array().unwrap().len() >= 2, "{summary}");

    // The record: every kind of frame was written, and each ledger check held.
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
        "po.makers",
        "po.schedule_commit",
        "po.tip",
        "po.jump",
        "po.quotes",
        "po.fills",
        "po.bonus",
        "po.checks",
        "po.schedule_open",
        "po.final",
    ] {
        assert!(text.contains(kind), "no {kind} in the record");
    }
    assert!(!text.contains("\"ok\":false"), "a ledger check failed");
}
