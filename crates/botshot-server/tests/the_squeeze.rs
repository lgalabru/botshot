//! A whole Squeeze match through the real router and the real ONNX runner: the `quick_test`
//! preset, three house ladders and two teams' uploads (one first sends a file that is not a
//! model and one over its cap), a crowd bet, a seat's drop, the finish, results and the replay.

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

const KEY: &str = "a-long-organizer-key-for-the-squeeze-tests";

macro_rules! house_rung {
    ($ladder:literal, $rung:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../botshot-games/src/the_squeeze/house/",
            $ladder,
            "/r",
            $rung,
            ".onnx"
        ))
    };
}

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
        self.until_taken_unless(id, token, action, retry, None)
            .await
            .expect("no refusal ends this wait")
    }

    /// As `until_taken`, but the refusal named `stop` ends the wait with `None`.
    async fn until_taken_unless(
        &self,
        id: &str,
        token: &str,
        action: Value,
        retry: &[&str],
        stop: Option<&str>,
    ) -> Option<Value> {
        let started = std::time::Instant::now();
        loop {
            let (status, body) = self.act(id, token, action.clone()).await;
            if status == StatusCode::OK {
                return Some(body);
            }
            let message = body["error"]["message"].as_str().unwrap_or_default();
            if stop.is_some_and(|name| message.starts_with(&format!("{name}:"))) {
                return None;
            }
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
async fn a_quick_test_squeeze_plays_to_the_end_over_http() {
    let server = Server::start().await;

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "the_squeeze")
        .expect("the_squeeze is in the catalog")
        .clone();
    assert_eq!(game["number"], 1);
    assert_eq!(game["engine"], "module");
    let slots = game["entry"]["files"].as_array().unwrap();
    assert_eq!(slots.len(), 7);
    assert_eq!(slots[0]["max_bytes"], 131072);
    assert_eq!(slots[6]["max_bytes"], 2048);
    assert_eq!(slots[6]["required"], true);
    assert_eq!(game["house"].as_array().unwrap().len(), 6);
    let mut settings = game["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "quick_test")
        .unwrap()["settings"]
        .clone();
    // A debug build's runner is slow; a generous deadline keeps the faults out of the test.
    settings["deadline_ms"] = json!(90);

    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(
                json!({"name": "Squeeze", "game": "the_squeeze", "tags": ["test"],
                        "settings": settings}),
            ),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let opened = server.action(&id, "open_registration").await;
    let code = opened["join_code"].as_str().unwrap().to_string();

    let mut tokens = Vec::new();
    for name in ["Small ladder", "Junk"] {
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
                Some(json!({"kind": "module", "options": {"auto_drop": "never"}})),
            )
            .await;
        tokens.push(token);
    }
    let (small, junk) = (tokens[0].as_str(), tokens[1].as_str());

    // A ladder of the three smallest rungs: ring 1 to 5 run r5.
    let mut entry = Value::Null;
    for (slot, bytes) in [
        ("r5", &house_rung!("full", "5")[..]),
        ("r6", &house_rung!("full", "6")[..]),
        ("r7", &house_rung!("full", "7")[..]),
    ] {
        let (status, body) = server
            .upload(small, slot, &format!("full_{slot}.onnx"), bytes)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        entry = body;
    }
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    assert!(
        entry["summary"]
            .as_str()
            .unwrap()
            .starts_with("Ladder 3/7 · "),
        "{entry}"
    );

    // A file that is not a model fails the check by name; one over its slot's cap is refused
    // before the game sees it.
    let (status, entry) = server
        .upload(junk, "r7", "notes.onnx", b"these are not weights")
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["check"]["status"], "failed", "{entry}");
    assert!(
        entry["check"]["detail"]
            .as_str()
            .unwrap()
            .contains("r7: not_a_model:"),
        "{entry}"
    );
    let (status, body) = server
        .upload(junk, "r7", "big.onnx", house_rung!("full", "6"))
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    // The team fixes its ladder with a real model.
    let (status, entry) = server
        .upload(junk, "r7", "trend_r7.onnx", house_rung!("trend", "7"))
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["check"]["status"], "passed", "{entry}");

    for (name, house) in [
        ("Full stack", "full_stack"),
        ("Trend rider", "trend_rider"),
        ("Scalper", "scalper"),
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
    let fan = server
        .ok(
            Method::POST,
            &format!("/api/matches/{id}/crowd"),
            None,
            Some(json!({"name": "Fan"})),
        )
        .await;
    let fan = fan["token"].as_str().unwrap().to_string();

    server.action(&id, "lock").await;
    server.action(&id, "start").await;

    // Five seats cut nobody until ring 4 (0001111): bets wait for a ring that cuts.
    let bet = server
        .until_taken(
            &id,
            &fan,
            json!({"type": "bet_cut", "seat_id": "s2", "stake": 10}),
            &["betting_closed", "no_cut_this_ring"],
        )
        .await;
    assert_eq!(bet["result"]["balance"], 190, "{bet}");
    // The small ladder runs r5 until ring 5, so it can first drop there, to r6. The server
    // draws the match's seed itself, and now and then the market it deals cuts the small
    // ladder at ring 4, before it may drop: then there is no drop to check.
    let dropped = server
        .until_taken_unless(
            &id,
            small,
            json!({"type": "drop"}),
            &["drop_closed", "no_smaller_rung"],
            Some("seat_out"),
        )
        .await;
    if let Some(dropped) = &dropped {
        assert!(
            dropped["result"]["to_rung"].as_u64().unwrap() > 5,
            "{dropped}"
        );
        let (status, body) = server
            .act(
                &id,
                small,
                json!({"type": "bet_cut", "seat_id": "s2", "stake": 1}),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }

    let done = server
        .wait_for(&id, "finished", Duration::from_secs(300))
        .await;
    let result = &done["module_results"].as_array().unwrap()[0];
    assert_eq!(result["label"], "Match");
    assert_eq!(result["voided"], false);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    assert!(rows[0]["headline"].as_str().unwrap().starts_with("Won · "));
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["rank"], i + 1);
    }
    let summary = &result["summary"];
    assert_eq!(summary["cuts_per_ring"], json!([0, 0, 0, 1, 1, 1, 1]));
    assert_eq!(summary["ledger_ok"], true);
    if dropped.is_some() {
        assert!(summary["drops"]["by_seat"].as_u64().unwrap() >= 1);
    }
    assert_eq!(summary["crowd"]["staked"], 10);

    // The replay: conservation held in every admin part. The record: the frames were written.
    let (status, bytes) = server
        .raw(
            Method::GET,
            &format!("/api/admin/matches/{id}/replay"),
            Some(KEY),
            "application/json",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let lines: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["game"], "the_squeeze");
    let docs: Vec<&Value> = lines[1..]
        .iter()
        .map(|l| &l["msg"])
        .filter(|m| m["type"] == "doc")
        .collect();
    for admin in docs.iter().filter_map(|m| m.get("admin")) {
        if admin["ledger"].is_object() {
            assert_eq!(admin["ledger"]["ok"], true, "{admin}");
            assert_eq!(admin["crowd_ledger"]["ok"], true, "{admin}");
        }
    }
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
    for kind in ["sq.ladders", "sq.market_commit", "sq.market_open", "sq.cut"] {
        assert!(text.contains(kind), "no {kind} in the record");
    }
    if dropped.is_some() {
        assert!(text.contains("sq.drop"), "no sq.drop in the record");
    }
}
