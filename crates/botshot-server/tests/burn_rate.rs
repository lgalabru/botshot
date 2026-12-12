//! A whole Burn Rate match through the real router, on the test model: the `quick_test`
//! preset from the catalog, house seats seated by the organizer and one team with a brief,
//! lock, start, the organizer's action, the finish, results, standings and the replay. And a
//! pause in the middle of a stage, watched on the organizer's feed.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use botshot_engine::catalog::Registry;
use botshot_kit::Env;
use botshot_kit::offline::OfflineModels;
use botshot_server::{AdminAuth, App, Build, Config, router};
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

const KEY: &str = "a-long-organizer-key-for-burn-rate-tests";

struct Server {
    app: App,
    addr: SocketAddr,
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
            addr,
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_quick_test_burn_rate_match_plays_to_the_end_over_http() {
    let server = Server::start().await;

    // The catalog lists the game with its entry, house seats and presets.
    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "burn_rate")
        .expect("burn_rate is in the catalog")
        .clone();
    assert_eq!(game["number"], 9);
    assert_eq!(game["engine"], "module");
    assert_eq!(game["entry"]["text"]["max_bytes"], 1024);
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
                json!({"name": "Burn", "game": "burn_rate", "tags": ["test"], "settings": preset}),
            ),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let opened = server.action(&id, "open_registration").await;
    let code = opened["join_code"].as_str().unwrap().to_string();

    // One team with a brief, and four house seats from the organizer.
    let joined = server
        .ok(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": code, "team_name": "Reader"})),
        )
        .await;
    let token = joined["token"].as_str().unwrap().to_string();
    let entry = server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token),
            Some(json!({"kind": "module", "text": "Read numbers against consensus.",
                        "options": {"routine_every": "off", "news_tier": "large", "context": "rich"}})),
        )
        .await;
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    assert!(
        entry["summary"]
            .as_str()
            .unwrap()
            .starts_with("Brief 31 B · no routine · news large"),
        "{entry}"
    );
    for (name, house) in [
        ("Miser", "miser"),
        ("Whale", "whale"),
        ("Hound", "hound"),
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

    // No stage runs yet.
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/api/matches/{id}/act"),
            Some(KEY),
            Some(json!({"action": {"type": "advance_level"}})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;

    // The organizer brings a level forward; a seat may not.
    let (status, body) = server
        .call(
            Method::POST,
            &format!("/api/matches/{id}/act"),
            Some(KEY),
            Some(json!({"action": {"type": "advance_level"}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["level"], 2, "{body}");
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/api/matches/{id}/act"),
            Some(&token),
            Some(json!({"action": {"type": "advance_level"}})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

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
    assert_eq!(rows.len(), 5);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["rank"], i + 1);
        assert!(row["detail"]["wallet"].is_number() && row["detail"]["calls"]["large"].is_number());
    }
    let summary = &result["summary"];
    assert!(["bell", "last_running", "all_out"].contains(&summary["end"].as_str().unwrap()));
    assert_eq!(summary["winner_seat_id"], rows[0]["seat_id"]);
    assert!(summary["calls"].as_u64().unwrap() > 0);
    assert!(summary["reads"]["misleading"]["large"]["total"].is_number());
    let standings = done["standings"].as_array().unwrap();
    assert_eq!(standings.len(), 5);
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
    assert_eq!(lines[0]["game"], "burn_rate");
    assert_eq!(lines[0]["tier"], "admin");
    let docs: Vec<&Value> = lines[1..]
        .iter()
        .map(|l| &l["msg"])
        .filter(|m| m["type"] == "doc")
        .collect();
    assert!(docs.len() > 50, "{} doc messages", docs.len());
    let ledgers: Vec<&Value> = docs
        .iter()
        .filter_map(|m| m.get("admin"))
        .map(|a| &a["ledger"])
        .collect();
    assert!(!ledgers.is_empty());
    assert!(
        ledgers.iter().all(|l| l["conserved"] == true),
        "credits are conserved at every step"
    );
    let kinds: Vec<&str> = docs
        .iter()
        .flat_map(|m| m["events"].as_array().into_iter().flatten())
        .filter_map(|e| e["kind"].as_str())
        .collect();
    for kind in [
        "stage_started",
        "level_up",
        "news",
        "think_started",
        "decision",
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
    assert!(
        !String::from_utf8_lossy(&bytes).contains("\"news_queue\""),
        "the public replay hides the admin part"
    );
}

/// The quick test preset's settings, from the catalog.
async fn quick_test_settings(server: &Server) -> Value {
    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "burn_rate")
        .unwrap()["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "quick_test")
        .unwrap()["settings"]
        .clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pause_holds_the_clock_charges_nothing_and_resumes_cleanly() {
    let server = Server::start().await;
    // Long enough to outlive the pause, with a fee gentle enough that nobody is out by then.
    let mut settings = quick_test_settings(&server).await;
    settings["duration_s"] = json!(30);
    settings["desk_fee"] = json!(5.0);
    let step_ms = settings["step_ms"].as_u64().unwrap();
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(json!({"name": "Pause", "game": "burn_rate", "tags": ["test"], "settings": settings})),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    server.action(&id, "open_registration").await;
    for house in ["miser", "whale", "hound", "scalper"] {
        server
            .ok(
                Method::POST,
                &format!("/api/admin/matches/{id}/seats"),
                Some(KEY),
                Some(json!({"name": house, "kind": "house", "house_id": house})),
            )
            .await;
    }
    server.action(&id, "lock").await;

    // The organizer's feed, every message with the moment it arrived.
    let (mut socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/api/matches/{id}/feed", server.addr))
            .await
            .unwrap();
    socket
        .send(Message::Text(
            json!({"type": "hello", "token": KEY}).to_string().into(),
        ))
        .await
        .unwrap();
    let seen = Arc::new(std::sync::Mutex::new(
        Vec::<(std::time::Instant, Value)>::new(),
    ));
    let sink = seen.clone();
    let reader = tokio::spawn(async move {
        while let Some(Ok(message)) = socket.next().await {
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(&text).unwrap();
                sink.lock()
                    .unwrap()
                    .push((std::time::Instant::now(), value));
            }
        }
    });

    server.action(&id, "start").await;
    tokio::time::sleep(Duration::from_millis(3_000)).await;
    server.action(&id, "pause").await;
    let paused_at = std::time::Instant::now();
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let resumed_at = std::time::Instant::now();
    server.action(&id, "resume").await;
    let done = server
        .wait_for(&id, "finished", Duration::from_secs(120))
        .await;
    reader.abort();
    assert_eq!(done["module_results"].as_array().unwrap().len(), 1);

    let docs: Vec<(std::time::Instant, Value)> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, m)| m["type"] == "doc" && m.get("admin").is_some())
        .cloned()
        .collect();
    // A step already under way when the pause lands may still publish; nothing after that.
    let settle = paused_at + Duration::from_millis(step_ms * 2);
    let during: Vec<&Value> = docs
        .iter()
        .filter(|(t, _)| *t > settle && *t < resumed_at)
        .map(|(_, m)| m)
        .collect();
    assert!(during.is_empty(), "{} documents while paused", during.len());
    let (_, before) = docs.iter().rfind(|(t, _)| *t <= settle).unwrap();
    let (_, after) = docs.iter().find(|(t, _)| *t > resumed_at).unwrap();
    let clock = |m: &Value| m["clock_ms"].as_u64().unwrap();
    // The show clock picks up where it stopped: one step on, not two and a half seconds.
    assert!(
        clock(after) > clock(before) && clock(after) - clock(before) <= 2 * step_ms,
        "clock {} before the pause, {} after the resume",
        clock(before),
        clock(after)
    );
    // The desk fee for those steps only, at the level in force, for the seats still in.
    let ledger = |m: &Value| m["admin"]["ledger"].clone();
    let public = after["public"].clone();
    let live = public["agents"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["status"] == "in")
        .count() as f64;
    let mult = public["level"]["multiplier"].as_f64().unwrap();
    let desk = ledger(after)["desk"].as_f64().unwrap() - ledger(before)["desk"].as_f64().unwrap();
    let per_step = 5.0 * mult * step_ms as f64 / 1000.0 * live;
    let steps = (desk / per_step).round();
    assert!(
        (1.0..=2.0).contains(&steps) && (desk - steps * per_step).abs() < 1e-6,
        "desk fee across the pause {desk}; one step charges {per_step}"
    );
    assert!(
        docs.iter()
            .all(|(_, m)| m["admin"]["ledger"]["conserved"] == true),
        "credits are conserved at every step"
    );

    // The record: no game frame between the pause and the resume.
    let (status, bytes) = server
        .raw(
            Method::GET,
            &format!("/api/admin/matches/{id}/record"),
            Some(KEY),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let frames: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let at = |to: &str| {
        frames
            .iter()
            .position(|f| f["kind"] == "phase_changed" && f["body"]["to"] == to && f["stage"] == 0)
    };
    let paused = at("paused").expect("the pause is recorded");
    let resumed = paused
        + frames[paused..]
            .iter()
            .position(|f| f["kind"] == "phase_changed" && f["body"]["by"] == "resume")
            .expect("the resume is recorded");
    let inside: Vec<&Value> = frames[paused..resumed]
        .iter()
        .filter(|f| f["kind"] == "game")
        .collect();
    assert!(
        inside.is_empty(),
        "game frames while paused: {:?}",
        inside
            .iter()
            .map(|f| &f["body"]["kind"])
            .collect::<Vec<_>>()
    );
}
