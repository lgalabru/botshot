//! A whole match of The Desk through the real router, on the test model: the `quick_test`
//! preset from the catalog, three house desk heads and one team whose person takes the console,
//! sends orders good and bad, and gives the desk back; then results, standings and the replay.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use botshot_engine::catalog::Registry;
use botshot_kit::Env;
use botshot_kit::offline::OfflineModels;
use botshot_server::{AdminAuth, App, Build, Config, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tower::ServiceExt;

const KEY: &str = "a-long-organizer-key-for-the-desk-tests";

struct Server {
    app: App,
    _addr: SocketAddr,
    _dir: tempfile::TempDir,
}

impl Server {
    async fn start() -> Self {
        let env = Env {
            models: Arc::new(OfflineModels::new()),
            loader: None,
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
        body: Option<Value>,
    ) -> (StatusCode, Vec<u8>) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let bytes = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        let response = router(self.app.clone())
            .oneshot(request.body(Body::from(bytes)).unwrap())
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
        let (status, bytes) = self.raw(method, path, token, body).await;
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
}

impl Server {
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_quick_test_desk_match_plays_to_the_end_over_http_with_a_console() {
    let server = Server::start().await;

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "the_desk")
        .expect("the_desk is in the catalog")
        .clone();
    assert_eq!(game["number"], 8);
    assert_eq!(game["engine"], "module");
    assert_eq!(game["entry"]["text"]["max_bytes"], 800);
    assert_eq!(game["entry"]["rewrite_between_stages"], true);
    assert_eq!(game["house"].as_array().unwrap().len(), 6);
    let preset = game["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "quick_test")
        .unwrap()["settings"]
        .clone();

    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(json!({"name": "Desk", "game": "the_desk", "tags": ["test"], "settings": preset})),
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
            Some(json!({"code": code, "team_name": "Console"})),
        )
        .await;
    let token = joined["token"].as_str().unwrap().to_string();
    let entry = server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token),
            Some(json!({"kind": "module", "text": "Makers on calm markets.",
                        "options": {"pace": "fast", "temperature": 0.5}})),
        )
        .await;
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    assert_eq!(
        entry["summary"], "Brief, 23 bytes · fast · t 0.5",
        "{entry}"
    );
    for (name, house) in [
        ("Steady", "steady"),
        ("Chaser", "chaser"),
        ("Spymaster", "spymaster"),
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
    server.action(&id, "lock").await;
    server.action(&id, "start").await;

    // The person takes the desk as soon as the stage is running.
    let started = std::time::Instant::now();
    let taken = loop {
        let (status, body) = server.act(&id, &token, json!({"type": "take_desk"})).await;
        if status == StatusCode::OK {
            break body;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{status} {body}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(taken["result"]["control"], "console", "{taken}");
    let error = |body: &Value| body["error"]["message"].as_str().unwrap_or("").to_string();

    let (status, body) = server
        .act(
            &id,
            &token,
            json!({"type": "hire", "role": "maker", "target": "ORE",
                                  "capital": 20000, "note": "Calm book"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let agent = body["result"]["agent_id"].as_str().unwrap().to_string();
    assert_eq!(body["result"]["fee"], 100.0, "{body}");
    let (status, body) = server
        .act(
            &id,
            &token,
            json!({"type": "hire", "role": "trend", "target": "NET", "capital": 40000}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .act(
            &id,
            &token,
            json!({"type": "hire", "role": "trend", "target": "CHP", "capital": 40000}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(error(&body).starts_with("treasury_short:"), "{body}");
    let (status, body) = server
        .act(&id, &token, json!({"type": "recall", "agent_id": "Z9"}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(error(&body).starts_with("unknown_agent:"), "{body}");
    let (status, body) = server
        .act(
            &id,
            &token,
            json!({"type": "withdraw", "agent_id": agent, "amount": 900000}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(error(&body).starts_with("insufficient_free:"), "{body}");
    let (status, body) = server
        .act(&id, &token, json!({"type": "recall", "agent_id": agent}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["status"], "closing", "{body}");
    // The organizer rules; a seat may not.
    let (status, _) = server
        .act(&id, KEY, json!({"type": "ruling", "text": "Play on."}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .act(&id, &token, json!({"type": "ruling", "text": "I rule."}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = server
        .act(&id, &token, json!({"type": "release_desk"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["control"], "house");

    let done = server
        .wait_for(&id, "finished", Duration::from_secs(120))
        .await;

    // ---- Results -------------------------------------------------------------------------------
    let results = done["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    let result = &results[0];
    assert_eq!(result["label"], "Final");
    assert_eq!(result["voided"], false);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["rank"], i + 1);
        assert!(row["detail"]["worth"].is_number() && row["detail"]["house_calls"].is_number());
    }
    let console = rows.iter().find(|r| r["seat_id"] == "s1").unwrap();
    assert!(
        console["detail"]["console_ms"].as_u64().unwrap() > 0,
        "{console}"
    );
    assert!(
        console["detail"]["hires"].as_u64().unwrap() >= 2,
        "{console}"
    );
    assert_eq!(result["summary"]["kind"], "final");
    assert_eq!(result["summary"]["schedule_opened"], true);
    let standings = done["standings"].as_array().unwrap();
    assert_eq!(standings.len(), 4);
    assert_eq!(standings[0]["seat_id"], rows[0]["seat_id"]);
    assert_eq!(done["has_replay"], true);

    // ---- The replay ------------------------------------------------------------------------------
    let (status, bytes) = server
        .raw(
            Method::GET,
            &format!("/api/admin/matches/{id}/replay"),
            Some(KEY),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let lines: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["game"], "the_desk");
    let docs: Vec<&Value> = lines[1..]
        .iter()
        .map(|l| &l["msg"])
        .filter(|m| m["type"] == "doc")
        .collect();
    assert!(docs.len() > 10, "{} doc messages", docs.len());
    for admin in docs.iter().filter_map(|m| m.get("admin")) {
        if admin["ledger"].is_object() {
            assert_eq!(admin["ledger"]["ok"], true, "money is conserved: {admin}");
        }
    }
    let kinds: Vec<&str> = docs
        .iter()
        .flat_map(|m| m["events"].as_array().into_iter().flatten())
        .filter_map(|e| e["kind"].as_str())
        .collect();
    for kind in [
        "stage_started",
        "hired",
        "recalled",
        "control",
        "radio",
        "ruling",
        "stage_ended",
    ] {
        assert!(kinds.contains(&kind), "{kind} in the replay");
    }
    let (status, bytes) = server
        .raw(
            Method::GET,
            &format!("/api/matches/{id}/replay"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let public = String::from_utf8_lossy(&bytes);
    assert!(
        !public.contains("\"characters\""),
        "the public replay hides the organizer's part"
    );
    assert!(
        !public.contains("\"scout_reports\":[{"),
        "the public replay hides each desk's part"
    );
}
