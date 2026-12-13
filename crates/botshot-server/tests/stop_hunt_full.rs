//! A whole Stop Hunt bracket through the real router and the real ONNX runner: the
//! `quick_test` preset, three house teams and one uploaded team that first puts its Hunter
//! file in the Trader slot and a file over the cap in the Hunter slot, spectators who pick
//! matches and enter brackets, both rounds, results, standings and the record.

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

const KEY: &str = "a-long-organizer-key-for-the-stop-hunt-tests";

macro_rules! fixture {
    ($team:literal, $slot:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/harness/fixtures/stop_hunt_full/",
            $team,
            "/",
            $slot,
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
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Sends `action` until the stage is running and takes it.
    async fn when_running(&self, id: &str, token: &str, action: Value) -> Value {
        let started = std::time::Instant::now();
        loop {
            let (status, body) = self.act(id, token, action.clone()).await;
            if status == StatusCode::OK {
                return body;
            }
            let message = body["error"]["message"].as_str().unwrap_or_default();
            assert!(message.contains("not running"), "{status} {body}");
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "{action} was never taken"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn join_crowd(&self, id: &str, name: &str) -> String {
        let fan = self
            .ok(
                Method::POST,
                &format!("/api/matches/{id}/crowd"),
                None,
                Some(json!({ "name": name })),
            )
            .await;
        fan["token"].as_str().unwrap().to_string()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_quick_test_bracket_plays_to_a_champion_over_http() {
    let server = Server::start().await;

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let games = catalog["games"].as_array().unwrap();
    let game = games
        .iter()
        .find(|g| g["id"] == "stop_hunt_full")
        .expect("stop_hunt_full is in the catalog")
        .clone();
    assert_eq!(game["number"], 2);
    assert_eq!(game["engine"], "module");
    assert_eq!(game["retired"], false);
    let slots = game["entry"]["files"].as_array().unwrap();
    assert_eq!(slots.len(), 2);
    assert_eq!(
        (&slots[0]["slot"], &slots[1]["slot"]),
        (&json!("trader"), &json!("hunter"))
    );
    assert!(slots.iter().all(|s| s["max_bytes"] == 131072));
    assert_eq!(game["house"].as_array().unwrap().len(), 6);
    // The first stage stays in the catalog, retired, so its matches still show.
    let first = games.iter().find(|g| g["id"] == "stop_hunt").unwrap();
    assert_eq!(first["retired"], true);
    // Retired is a menu matter: the API still creates its matches, for tests and old scenarios.
    let (status, body) = server
        .call(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(json!({"name": "First stage", "game": "stop_hunt", "settings": {}})),
        )
        .await;
    assert!(status.is_success(), "{status} {body}");

    let mut settings = game["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "quick_test")
        .unwrap()["settings"]
        .clone();
    // A debug build's runner is slow; a generous deadline keeps faults out of the test.
    settings["deadline_ms"] = json!(90);
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(
                json!({"name": "Hunt", "game": "stop_hunt_full", "tags": ["test"],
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
            Some(json!({"code": code, "team_name": "Upload rider"})),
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

    // The Hunter file in the Trader slot fails by name; a file over the cap is refused before
    // the game sees it.
    let (status, entry) = server
        .upload(
            &token,
            "trader",
            "hunter.onnx",
            fixture!("upload_rider", "hunter"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["check"]["status"], "failed", "{entry}");
    let detail = entry["check"]["detail"].as_str().unwrap();
    assert!(detail.contains("trader: not_a_model:"), "{detail}");
    assert!(detail.contains("hunter: missing_hunter:"), "{detail}");
    let (status, body) = server
        .upload(&token, "hunter", "big.onnx", &vec![7u8; 200 * 1024])
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    // Fixed: both files where they belong.
    for (slot, bytes) in [
        ("trader", &fixture!("upload_rider", "trader")[..]),
        ("hunter", &fixture!("upload_rider", "hunter")[..]),
    ] {
        let (status, entry) = server
            .upload(&token, slot, &format!("{slot}.onnx"), bytes)
            .await;
        assert_eq!(status, StatusCode::OK, "{entry}");
        if slot == "hunter" {
            assert_eq!(entry["check"]["status"], "passed", "{entry}");
            let summary = entry["summary"].as_str().unwrap();
            assert!(
                summary.starts_with("Trader 1.3 KiB · Hunter 3.0 KiB"),
                "{summary}"
            );
        }
    }

    for (name, house) in [
        ("Fortress", "fortress"),
        ("Brawler", "brawler"),
        ("Sitter", "sitter"),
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
    let ann = server.join_crowd(&id, "Ann").await;
    let bea = server.join_crowd(&id, "Bea").await;

    server.action(&id, "lock").await;
    server.action(&id, "start").await;

    // Round 1, seat order: s1 v s4, s2 v s3. The crowd picks and fills in brackets.
    let picked = server
        .when_running(
            &id,
            &ann,
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 30}),
        )
        .await;
    assert_eq!(picked["result"]["balance"], 170, "{picked}");
    let entered = server
        .when_running(
            &id,
            &ann,
            json!({"type": "pick_bracket", "picks": ["s1", "s2", "s1"]}),
        )
        .await;
    assert_eq!(entered["result"]["paid"], 20, "{entered}");
    let (status, body) = server
        .act(
            &id,
            &bea,
            json!({"type": "pick_match", "match": 1, "seat_id": "s4", "stake": 15}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .act(
            &id,
            &bea,
            json!({"type": "pick_bracket", "picks": ["s4", "s3", "s4"]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .act(
            &id,
            &bea,
            json!({"type": "pick_bracket", "picks": ["s4", "s4", "s4"]}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("bad_bracket:"),
        "{body}"
    );
    // A seat does not pick.
    let (status, _) = server
        .act(
            &id,
            &token,
            json!({"type": "pick_match", "match": 1, "seat_id": "s1", "stake": 1}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let between = server
        .wait_for(&id, "intermission", Duration::from_secs(120))
        .await;
    let results = between["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["label"], "Semi-finals");
    assert_eq!(results[0]["summary"]["ledger_ok"], true);
    assert_eq!(results[0]["summary"]["crowd"]["staked"], 45);

    // The final: picks are open again for the two left.
    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    let finalist = between["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["eliminated"] == false)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let picked = server
        .when_running(
            &id,
            &bea,
            json!({"type": "pick_match", "match": 1, "seat_id": finalist, "stake": 10}),
        )
        .await;
    assert!(picked["result"]["pool"].as_i64().unwrap() >= 10, "{picked}");
    let (status, body) = server
        .act(
            &id,
            &bea,
            json!({"type": "pick_bracket", "picks": ["s1", "s2", "s1"]}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    let done = server
        .wait_for(&id, "finished", Duration::from_secs(120))
        .await;
    let results = done["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[1]["label"], "Final");
    let champion = results[1]["summary"]["champion"]
        .as_str()
        .unwrap()
        .to_string();
    for result in results {
        assert_eq!(result["voided"], false);
        assert_eq!(result["summary"]["ledger_ok"], true);
    }
    let standings = done["standings"].as_array().unwrap();
    assert_eq!(standings[0]["seat_id"], champion);
    assert_eq!(standings[0]["rank"], 1);

    // The record holds the page's frames, the entries first, and a crowd that balances.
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
    let at = |kind: &str| text.find(kind).unwrap_or_else(|| panic!("no {kind}"));
    assert!(at("hunt.entries") < at("hunt.match_start"));
    for kind in [
        "hunt.bracket",
        "hunt.path_commit",
        "hunt.path_open",
        "hunt.fills",
        "hunt.steps",
        "hunt.actions",
        "hunt.match_end",
        "hunt.crowd",
        "bracket_payout",
    ] {
        at(kind);
    }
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
    assert_eq!(lines[0]["game"], "stop_hunt_full");
    for admin in lines[1..]
        .iter()
        .map(|l| &l["msg"])
        .filter(|m| m["type"] == "doc")
        .filter_map(|m| m.get("admin"))
    {
        if admin["crowd_ledger"].is_object() {
            assert_eq!(admin["crowd_ledger"]["ok"], true, "{admin}");
        }
    }
}
