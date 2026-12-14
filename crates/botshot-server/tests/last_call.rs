//! A whole Last Call match through the real router, on the test model: the `quick_test` preset
//! from the catalog, house seats and one team with a brief, a spectator who sits and stakes, the
//! organizer's ruling, the finish, results, standings and the replay.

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

const KEY: &str = "a-long-organizer-key-for-last-call-tests";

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
async fn a_quick_test_last_call_match_plays_to_the_end_over_http() {
    let server = Server::start().await;

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "last_call")
        .expect("last_call is in the catalog")
        .clone();
    assert_eq!(game["number"], 12);
    assert_eq!(game["engine"], "module");
    assert_eq!(game["entry"]["text"]["max_bytes"], 800);
    assert_eq!(game["house"].as_array().unwrap().len(), 5);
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
            Some(
                json!({"name": "Pool", "game": "last_call", "tags": ["test"],
                        "settings": preset}),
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
            Some(json!({"code": code, "team_name": "Fader"})),
        )
        .await;
    let token = joined["token"].as_str().unwrap().to_string();
    let entry = server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token),
            Some(json!({"kind": "module", "text": "Fade every run-up.",
                        "options": {"risk": "bold", "temperature": 0.7}})),
        )
        .await;
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    assert_eq!(
        entry["summary"], "Brief, 18 bytes · bold · t 0.7",
        "{entry}"
    );
    for (name, house) in [
        ("Follower", "volume_follower"),
        ("Reader", "wallet_reader"),
        ("Survivor", "survivor"),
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

    // Sit during the opening break, then stake once a betting window opens.
    let started = std::time::Instant::now();
    let sat = loop {
        let (status, body) = server.act(&id, &fan, json!({"type": "sit"})).await;
        if status == StatusCode::OK {
            break body;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{status} {body}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(sat["result"]["stack"], 200, "{sat}");
    let staked = loop {
        let (status, body) = server
            .act(&id, &fan, json!({"type": "stake", "between": 120}))
            .await;
        if status == StatusCode::OK {
            break body;
        }
        let message = body["error"]["message"].as_str().unwrap_or_default();
        assert!(
            message.starts_with("betting_closed:") || message.starts_with("below_blind:"),
            "{status} {body}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(40),
            "no betting window"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(staked["result"]["total"], 120, "{staked}");

    // The organizer rules; a seat may not, and may not stake.
    let (status, body) = server
        .act(
            &id,
            KEY,
            json!({"type": "ruling", "text": "Keep it civil."}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = server
        .act(&id, &token, json!({"type": "ruling", "text": "I rule."}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .act(&id, &token, json!({"type": "stake", "down": 50}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let me = server
        .ok(Method::GET, "/api/crowd/me", Some(&fan), None)
        .await;
    assert_eq!(me["spectator_id"], "c1", "{me}");

    let done = server
        .wait_for(&id, "finished", Duration::from_secs(120))
        .await;

    // ---- Results -------------------------------------------------------------------------------
    let results = done["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    let result = &results[0];
    assert_eq!(result["label"], "Pool");
    assert_eq!(result["voided"], false);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["rank"], i + 1);
        assert!(row["detail"]["stack"].is_number() && row["detail"]["calls"].is_number());
    }
    let summary = &result["summary"];
    assert!(["hands", "field"].contains(&summary["by"].as_str().unwrap()));
    assert!(summary["hands"].as_u64().unwrap() >= 1);
    assert_eq!(summary["hands_verified"], summary["dealt"]);
    assert_eq!(summary["deck_verified"], true);
    assert_eq!(summary["ledger_ok"], true);
    assert_eq!(summary["crowd"]["seated"], 1);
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
    assert_eq!(lines[0]["game"], "last_call");
    let docs: Vec<&Value> = lines[1..]
        .iter()
        .map(|l| &l["msg"])
        .filter(|m| m["type"] == "doc")
        .collect();
    assert!(docs.len() > 20, "{} doc messages", docs.len());
    let admins: Vec<&Value> = docs.iter().filter_map(|m| m.get("admin")).collect();
    assert!(!admins.is_empty());
    for admin in &admins {
        if admin["ledger"].is_object() {
            assert_eq!(admin["ledger"]["ok"], true, "chips are conserved: {admin}");
        }
    }
    let kinds: Vec<&str> = docs
        .iter()
        .flat_map(|m| m["events"].as_array().into_iter().flatten())
        .filter_map(|e| e["kind"].as_str())
        .collect();
    for kind in [
        "stage_started",
        "hand_dealt",
        "betting_closed",
        "stakes_revealed",
        "revealed",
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
        !public.contains("\"hand_outcome\""),
        "the public replay hides the admin part"
    );
}
