//! The server end to end: the real router, a real socket for the feed, matches played on a
//! fast clock.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use botshot_engine::catalog::{Registry, TraderLoader};
use botshot_engine::testing::TestMarket;
use botshot_proto::arena::{ArenaFactory, MarketKind};
use botshot_server::{AdminAuth, App, Build, Config, RunnerLoader, router};
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

const KEY: &str = "a-long-organizer-key-for-tests";

struct Server {
    app: App,
    addr: SocketAddr,
    dir: tempfile::TempDir,
}

fn registry(factories: Vec<Arc<dyn ArenaFactory>>, traders: bool) -> Registry {
    Registry::new(
        factories,
        Err("no model is configured in tests".into()),
        traders.then(|| Arc::new(RunnerLoader) as Arc<dyn TraderLoader>),
    )
}

fn test_market() -> Vec<Arc<dyn ArenaFactory>> {
    vec![Arc::new(TestMarket::new(MarketKind::Practice)) as Arc<dyn ArenaFactory>]
}

async fn serve(app: App) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router(app)).into_future());
    addr
}

impl Server {
    async fn start(registry: Registry, auth: AdminAuth, web_dir: Option<&Path>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self::start_in(dir, registry, auth, web_dir).await
    }

    async fn start_in(
        dir: tempfile::TempDir,
        registry: Registry,
        auth: AdminAuth,
        web_dir: Option<&Path>,
    ) -> Self {
        Self::start_with(dir, None, registry, auth, web_dir).await
    }

    async fn start_with(
        dir: tempfile::TempDir,
        archive_dir: Option<&Path>,
        registry: Registry,
        auth: AdminAuth,
        web_dir: Option<&Path>,
    ) -> Self {
        let app = App::load(Config {
            data_dir: dir.path().to_path_buf(),
            archive_dir: archive_dir.map(Path::to_path_buf),
            web_dir: web_dir.map(Path::to_path_buf),
            auth,
            build: Build::from_env(),
            registry,
        })
        .unwrap();
        let addr = serve(app.clone()).await;
        Self { app, addr, dir }
    }

    async fn raw(&self, request: Request<Body>) -> (StatusCode, Vec<u8>, header::HeaderMap) {
        let response = router(self.app.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, bytes.to_vec(), headers)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let (status, bytes, _) = self.raw(request).await;
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()))
        };
        (status, value)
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
            None,
            Some(json!({"action": action})),
        )
        .await
    }

    async fn upload(&self, token: &str, bytes: Vec<u8>, filename: &str) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(Method::PUT)
            .uri("/api/me/entry")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header("x-filename", filename)
            .body(Body::from(bytes))
            .unwrap();
        let (status, bytes, _) = self.raw(request).await;
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    /// Polls until the match reaches `phase`.
    async fn wait_for(&self, id: &str, phase: &str) -> Value {
        for _ in 0..2000 {
            let view = self
                .ok(Method::GET, &format!("/api/admin/matches/{id}"), None, None)
                .await;
            if view["phase"] == phase {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("match {id} never reached {phase}");
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(addr: SocketAddr, id: &str, hello: Value) -> Socket {
    let (mut socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{addr}/api/matches/{id}/feed"))
            .await
            .unwrap();
    socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .unwrap();
    socket
}

/// Reads feed messages until one satisfies `stop`, checking that `seq` rises by one.
async fn read_until(socket: &mut Socket, seen: &mut Vec<Value>, stop: impl Fn(&Value) -> bool) {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(20), socket.next())
            .await
            .expect("the feed went quiet")
            .expect("the feed closed")
            .unwrap();
        let Message::Text(text) = message else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        if let Some(previous) = seen.last()
            && let (Some(a), Some(b)) = (previous["seq"].as_u64(), value["seq"].as_u64())
        {
            assert_eq!(b, a + 1, "seq rises by one");
        }
        let done = stop(&value);
        seen.push(value);
        if done {
            return;
        }
    }
}

fn snapshot_in(phase: &'static str) -> impl Fn(&Value) -> bool {
    move |m| m["type"] == "snapshot" && m["match"]["phase"] == phase
}

fn fine_print_settings() -> Value {
    json!({
        "heats": 2, "runs": 2, "turns": 3, "steps_per_turn": 4, "think_steps": 2,
        "step_ms": 5, "stagger_steps": 1, "model_deadline_ms": 10, "model": "test",
        "market": "practice", "scenarios": ["calm", "drift"], "prompt_cap_bytes": 40,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fine_print_match_runs_from_creation_to_standings() {
    let server = Server::start(registry(test_market(), false), AdminAuth::open(), None).await;

    let status = server.ok(Method::GET, "/api/status", None, None).await;
    assert_eq!(status["runs_matches"], true);
    assert_eq!(status["admin_auth"], "open");
    assert_eq!(status["mtx_revision"].as_str().unwrap().len(), 40);
    // The model gateway's menu: with nothing configured, only the test model, the default.
    assert_eq!(status["models"][0]["id"], "test");
    assert_eq!(status["models"][0]["available"], true);
    assert_eq!(status["models"][0]["default"], true);
    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    assert_eq!(catalog["gateway_models"], status["models"]);

    // Settings that cannot work are refused with the reason.
    let (code, error) = server
        .call(
            Method::POST,
            "/api/admin/matches",
            None,
            Some(json!({"name": "Bad", "game": "fine_print", "settings": {"model_deadline_ms": 9000, "step_ms": 1000, "think_steps": 4}})),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "bad_request", "{error}");

    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            None,
            Some(
                json!({"name": "Friday", "game": "fine_print", "settings": fine_print_settings()}),
            ),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let code = created["join_code"].as_str().unwrap().to_string();
    assert_eq!(created["phase"], "draft");
    assert_eq!(
        created["seats"].as_array().unwrap().len(),
        3,
        "three baselines"
    );

    // A draft is invisible to the public.
    let (status, _) = server
        .call(Method::GET, &format!("/api/matches/{id}"), None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let public = server.ok(Method::GET, "/api/matches", None, None).await;
    assert!(public.as_array().unwrap().is_empty());
    let (status, _) = server
        .call(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": code, "team_name": "Early"})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "nobody joins a draft");

    server.action(&id, "open_registration").await;
    let joined_a = server
        .ok(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": code.to_lowercase(), "team_name": "Kestrel"})),
        )
        .await;
    let joined_b = server
        .ok(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": code, "team_name": "Osprey"})),
        )
        .await;
    let token_a = joined_a["token"].as_str().unwrap().to_string();
    let token_b = joined_b["token"].as_str().unwrap().to_string();
    let seat_a = joined_a["seat_id"].as_str().unwrap().to_string();

    let me = server
        .ok(Method::GET, "/api/me", Some(&token_a), None)
        .await;
    assert_eq!(me["seat_id"], seat_a);
    assert_eq!(me["match"]["id"], id);
    let (status, _) = server
        .call(Method::GET, "/api/me", Some("not-a-token"), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The cap is in bytes: ten emoji are forty bytes, eleven are too many.
    let (status, error) = server
        .call(
            Method::PUT,
            "/api/me/entry",
            Some(&token_a),
            Some(json!({"kind": "prompt", "text": "🦅".repeat(11)})),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{error}");
    let (status, _) = server
        .call(
            Method::PUT,
            "/api/me/entry",
            Some(&token_a),
            Some(json!({"kind": "prompt", "text": "x", "extra": 1})),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "unknown fields are refused"
    );
    server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token_a),
            Some(json!({"kind": "prompt", "text": "🦅".repeat(10)})),
        )
        .await;
    server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token_b),
            Some(json!({"kind": "prompt", "text": "Fade every rally."})),
        )
        .await;

    // Spectators and a seat follow the feed.
    let mut public = connect(server.addr, &id, json!({"type": "hello"})).await;
    let mut seat = connect(server.addr, &id, json!({"type": "hello", "token": token_a})).await;
    let mut public_seen = Vec::new();
    let mut seat_seen = Vec::new();
    read_until(&mut public, &mut public_seen, |m| m["type"] == "snapshot").await;
    read_until(&mut seat, &mut seat_seen, |m| m["type"] == "snapshot").await;
    assert_eq!(public_seen[0]["seq"], 1);
    assert_eq!(public_seen[0]["tier"], "public");
    assert_eq!(seat_seen[0]["tier"], "seat");
    assert_eq!(seat_seen[0]["seat_id"], seat_a);
    assert!(
        public_seen[0]["match"].get("join_code").is_none(),
        "the public never sees the code"
    );

    for heat in 0..2 {
        let locked = server.action(&id, "lock").await;
        assert_eq!(locked["phase"], "locked", "{locked}");
        server.action(&id, "start").await;
        let phase = if heat == 0 {
            "intermission"
        } else {
            "finished"
        };
        read_until(&mut public, &mut public_seen, snapshot_in(phase)).await;
        read_until(&mut seat, &mut seat_seen, snapshot_in(phase)).await;
    }

    let ticks = public_seen.iter().filter(|m| m["type"] == "tick").count();
    assert!(ticks > 20, "ticks were streamed: {ticks}");
    let decisions: Vec<&Value> = public_seen
        .iter()
        .filter(|m| m["type"] == "event" && m["event"]["kind"] == "decision")
        .collect();
    assert!(!decisions.is_empty());
    let public_text = serde_json::to_string(&public_seen).unwrap();
    assert!(!public_text.contains("\"memo\"") && !public_text.contains("\"raw\""));
    let own_decisions = seat_seen
        .iter()
        .filter(|m| m["type"] == "event" && m["event"]["kind"] == "decision")
        .filter(|m| m["event"]["seat_id"] == seat_a);
    for message in own_decisions {
        assert!(
            message["event"]["decision"].get("memo").is_some(),
            "{message}"
        );
    }
    let others = seat_seen
        .iter()
        .filter(|m| m["type"] == "event" && m["event"]["kind"] == "decision")
        .filter(|m| m["event"]["seat_id"] != seat_a);
    for message in others {
        assert!(
            message["event"]["decision"].get("memo").is_none(),
            "{message}"
        );
    }

    let view = server.wait_for(&id, "finished").await;
    let results = view["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["label"], "Heat 1");
    assert_eq!(results[1]["scenario"], "drift");
    assert!(
        results[0]["seed"].as_str().unwrap().parse::<u64>().is_ok(),
        "the seed is published"
    );
    let rows = results[0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 5, "two players and three baselines");
    let points: f64 = rows.iter().map(|r| r["points"].as_f64().unwrap()).sum();
    assert_eq!(points, 3.0, "two ranked seats share 2 + 1 points");
    assert!(rows[2..].iter().all(|r| r["ranked"] == false));
    let standings = view["standings"].as_array().unwrap();
    assert_eq!(standings[0]["rank"], 1);
    assert_eq!(standings.iter().filter(|s| s["ranked"] == true).count(), 2);

    // Arena games keep a replay too: what the public feed showed, in order.
    assert_eq!(view["has_replay"], true);
    let (status, bytes, headers) = server
        .raw(
            Request::builder()
                .uri(format!("/api/matches/{id}/replay"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/x-ndjson");
    let lines: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines[0]["tier"], "public");
    assert_eq!(
        lines[0]["messages"].as_u64().unwrap() as usize,
        lines.len() - 1
    );
    assert!(lines.iter().any(|line| line["msg"]["type"] == "tick"));
    // Heat 2 carried both prompts over.
    let carried = view["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["stage"] == 1 && e["carried"] == true)
        .count();
    assert_eq!(carried, 2);

    // The record downloads whole and verifies.
    let (status, bytes, headers) = server
        .raw(
            Request::get(format!("/api/admin/matches/{id}/record"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/x-ndjson");
    let path = server.dir.path().join("download.jsonl");
    std::fs::write(&path, &bytes).unwrap();
    let verified = botshot_record::verify(&path).unwrap();
    let head = verified.head.expect("the record has frames");
    assert_eq!(Some(head.seq), view["record_head"]["seq"].as_u64());
    assert_eq!(head.hash, view["record_head"]["hash"].as_str().unwrap());
    let kinds: Vec<String> = botshot_record::read_frames(&path)
        .unwrap()
        .iter()
        .map(|frame| {
            serde_json::to_value(frame.kind)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    for kind in [
        "match_configured",
        "entry_submitted",
        "seed_committed",
        "model_call",
        "decision",
        "score",
        "seed_revealed",
    ] {
        assert!(
            kinds.iter().any(|k| k == kind),
            "the record has {kind} frames"
        );
    }
    // No secret ends up in the record: not the seat tokens, not the join code.
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains(&token_a) && !text.contains(&token_b) && !text.contains(&code));

    // A finished match cannot be changed or deleted mid-stage, but can be deleted now.
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/api/admin/matches/{id}/actions"),
            None,
            Some(json!({"action": "start"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/api/admin/matches/{id}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server
        .call(Method::GET, &format!("/api/admin/matches/{id}"), None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_organizer_pauses_resumes_and_cancels_a_stage() {
    let server = Server::start(registry(test_market(), false), AdminAuth::open(), None).await;
    let mut settings = fine_print_settings();
    settings["turns"] = json!(200);
    settings["step_ms"] = json!(10);
    settings["model_deadline_ms"] = json!(20);
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            None,
            Some(json!({"name": "Long", "game": "fine_print", "settings": settings})),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    for name in ["A", "B"] {
        server
            .ok(
                Method::POST,
                &format!("/api/admin/matches/{id}/seats"),
                None,
                Some(json!({"name": name, "kind": "player"})),
            )
            .await;
    }
    for seat in ["s1", "s2"] {
        server
            .ok(
                Method::PUT,
                &format!("/api/admin/matches/{id}/seats/{seat}/entry"),
                None,
                Some(json!({"kind": "prompt", "text": format!("prompt of {seat}")})),
            )
            .await;
    }
    server.action(&id, "open_registration").await;
    server.action(&id, "lock").await;
    let running = server.action(&id, "start").await;
    assert_eq!(running["phase"], "running");
    assert!(
        running["allowed_actions"]
            .as_array()
            .unwrap()
            .contains(&json!("pause"))
    );

    let mut admin = connect(server.addr, &id, json!({"type": "hello", "as": "admin"})).await;
    let mut seen = Vec::new();
    read_until(&mut admin, &mut seen, |m| m["type"] == "tick").await;
    assert_eq!(seen[0]["tier"], "admin");
    assert!(seen[0]["match"]["join_code"].is_string());

    let paused = server.action(&id, "pause").await;
    assert_eq!(paused["phase"], "paused");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let ticks_before = seen.len();
    read_until(&mut admin, &mut seen, |m| {
        m["type"] == "match" && m["match"]["phase"] == "paused"
    })
    .await;
    // Anything still in flight when the clock stopped has arrived; nothing more ticks.
    tokio::time::sleep(Duration::from_millis(150)).await;
    let step_at_pause = server
        .app
        .hub()
        .slot(&id)
        .unwrap()
        .record
        .head()
        .unwrap()
        .seq;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        server
            .app
            .hub()
            .slot(&id)
            .unwrap()
            .record
            .head()
            .unwrap()
            .seq,
        step_at_pause,
        "the clock is held"
    );
    assert!(seen.len() >= ticks_before);

    server.action(&id, "resume").await;
    read_until(&mut admin, &mut seen, |m| m["type"] == "tick").await;
    let cancelled = server.action(&id, "cancel_stage").await;
    assert_eq!(cancelled["phase"], "locked");
    assert!(
        cancelled["results"].as_array().unwrap().is_empty(),
        "a void stage has no result"
    );
    read_until(&mut admin, &mut seen, |m| {
        m["type"] == "snapshot" && m["live"].is_null()
    })
    .await;

    // The locked stage can start again and is cancelled with the match.
    server.action(&id, "start").await;
    let cancelled = server.action(&id, "cancel").await;
    assert_eq!(cancelled["phase"], "cancelled");
    assert!(cancelled["allowed_actions"].as_array().unwrap().is_empty());
    let path = server.app.hub().slot(&id).unwrap().record.path();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let frames = botshot_record::read_frames(&path).unwrap();
    let rulings = frames
        .iter()
        .filter(|f| serde_json::to_value(f.kind).unwrap() == "ruling")
        .count();
    assert!(
        rulings >= 4,
        "pause, resume and two voids are rulings: {rulings}"
    );
    botshot_record::verify(&path).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_while_a_stage_is_live_voids_it() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().to_path_buf();
    let id = {
        let server = Server::start_in(
            tempfile::TempDir::new_in(&data).unwrap(),
            registry(test_market(), false),
            AdminAuth::open(),
            None,
        )
        .await;
        let mut settings = fine_print_settings();
        settings["turns"] = json!(200);
        settings["step_ms"] = json!(10);
        settings["model_deadline_ms"] = json!(20);
        let created = server
            .ok(
                Method::POST,
                "/api/admin/matches",
                None,
                Some(json!({"name": "R", "game": "fine_print", "settings": settings})),
            )
            .await;
        let id = created["id"].as_str().unwrap().to_string();
        for name in ["A", "B"] {
            server
                .ok(
                    Method::POST,
                    &format!("/api/admin/matches/{id}/seats"),
                    None,
                    Some(json!({"name": name, "kind": "player"})),
                )
                .await;
        }
        for seat in ["s1", "s2"] {
            server
                .ok(
                    Method::PUT,
                    &format!("/api/admin/matches/{id}/seats/{seat}/entry"),
                    None,
                    Some(json!({"kind": "prompt", "text": seat})),
                )
                .await;
        }
        server.action(&id, "open_registration").await;
        server.action(&id, "lock").await;
        server.action(&id, "start").await;
        // Paused, the old stage's thread writes nothing more, as if the process had stopped.
        tokio::time::sleep(Duration::from_millis(50)).await;
        server.action(&id, "pause").await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        // The new server opens the same directory.
        let restarted = Server::start_in(
            server.dir,
            registry(test_market(), false),
            AdminAuth::open(),
            None,
        )
        .await;
        let view = restarted
            .ok(Method::GET, &format!("/api/admin/matches/{id}"), None, None)
            .await;
        assert_eq!(view["phase"], "locked");
        let path = restarted.app.hub().slot(&id).unwrap().record.path();
        let frames = botshot_record::read_frames(&path).unwrap();
        let last_ruling = frames
            .iter()
            .rev()
            .find(|f| serde_json::to_value(f.kind).unwrap() == "ruling")
            .unwrap();
        assert_eq!(last_ruling.body_value()["cause"], "restart");
        botshot_record::verify(&path).unwrap();
        // It can run again from there.
        restarted.action(&id, "start").await;
        restarted.action(&id, "cancel").await;
        id
    };
    assert!(!id.is_empty());
}

fn stop_hunt_settings(scenario: &str) -> Value {
    json!({
        "scenario": scenario, "market": "practice", "steps_per_leg": 30, "step_ms": 5,
        "break_ms": 20, "decision_deadline_ms": 5, "leverage": 5.0,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_hunt_bracket_of_built_in_traders_plays_to_a_champion() {
    let server = Server::start(registry(test_market(), false), AdminAuth::open(), None).await;
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            None,
            Some(json!({"name": "Bracket", "game": "stop_hunt", "settings": stop_hunt_settings("crash")})),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    for (name, house) in [
        ("Holder", "hold"),
        ("Trend", "trend"),
        ("Deleverager", "deleverage"),
        ("Sitter", "flat"),
    ] {
        server
            .ok(
                Method::POST,
                &format!("/api/admin/matches/{id}/seats"),
                None,
                Some(json!({"name": name, "kind": "house", "house_id": house})),
            )
            .await;
    }
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/api/admin/matches/{id}/seats"),
            None,
            Some(json!({"name": "Oracle", "kind": "house", "house_id": "oracle"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    server.action(&id, "open_registration").await;
    let locked = server.action(&id, "lock").await;
    let bracket = &locked["bracket"];
    assert_eq!(bracket["rounds"].as_array().unwrap().len(), 2);
    assert_eq!(bracket["rounds"][0]["label"], "Semi-finals");
    assert_eq!(locked["stage_count"], 2);

    let mut feed = connect(server.addr, &id, json!({"type": "hello"})).await;
    let mut seen = Vec::new();
    read_until(&mut feed, &mut seen, |m| m["type"] == "snapshot").await;
    server.action(&id, "start").await;
    read_until(&mut feed, &mut seen, snapshot_in("intermission")).await;
    let segments: Vec<&str> = seen
        .iter()
        .filter(|m| m["type"] == "snapshot")
        .filter_map(|m| m["live"]["segment"].as_str())
        .collect();
    assert!(
        segments.starts_with(&["leg1", "break", "leg2"]),
        "{segments:?}"
    );
    let (status, _) = server
        .call(
            Method::PUT,
            &format!("/api/admin/matches/{id}/seats/s1/entry"),
            None,
            Some(json!({"kind": "house", "house_id": "flat"})),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "Stop Hunt entries are fixed once the bracket is drawn"
    );

    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    read_until(&mut feed, &mut seen, snapshot_in("finished")).await;
    let view = server.wait_for(&id, "finished").await;
    let champion = view["bracket"]["champion"]
        .as_str()
        .expect("a champion")
        .to_string();
    let final_round = &view["bracket"]["rounds"][1]["pairings"][0];
    assert_eq!(final_round["winner"], champion);
    assert!(final_round["decided_by"].is_string());
    assert!(final_round["legs"].as_array().unwrap().len() >= 2);
    assert_eq!(view["standings"][0]["seat_id"], champion);
    assert_eq!(view["standings"][0]["rank"], 1);
    assert_eq!(view["results"].as_array().unwrap().len(), 2);
    let path = server.app.hub().slot(&id).unwrap().record.path();
    botshot_record::verify(&path).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn uploaded_models_play_stop_hunt_on_the_practice_market() {
    let server = Server::start(
        registry(vec![botshot_practice::factory()], true),
        AdminAuth::open(),
        None,
    )
    .await;
    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let margin = catalog["markets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "practice")
        .unwrap()["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["has_margin"] == true)
        .expect("the practice market has a margin scenario")["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mtx = catalog["markets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "mtx")
        .unwrap();
    assert_eq!(
        mtx["available"], false,
        "no MTX factory is registered: {mtx}"
    );
    let samples = catalog["stop_hunt"]["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 3);

    let mut settings = stop_hunt_settings(&margin);
    // Real model files run here, 300 timed calls each before they may play. On a machine
    // busy with other builds one call in a few hundred takes over 5 ms, which failed the
    // check and this test with it; the test is about uploads, not about speed.
    settings["decision_deadline_ms"] = json!(50);
    settings["step_ms"] = json!(50);
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            None,
            Some(json!({"name": "Models", "game": "stop_hunt", "settings": settings})),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let code = created["join_code"].as_str().unwrap().to_string();
    server.action(&id, "open_registration").await;

    let mut tokens = Vec::new();
    for sample in samples {
        let name = sample["name"].as_str().unwrap();
        let (status, bytes, _) = server
            .raw(
                Request::get(sample["url"].as_str().unwrap())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let joined = server
            .ok(
                Method::POST,
                "/api/join",
                None,
                Some(json!({"code": code, "team_name": name})),
            )
            .await;
        let token = joined["token"].as_str().unwrap().to_string();
        let (status, me) = server
            .upload(&token, bytes, &format!("C:\\models\\{name}"))
            .await;
        assert_eq!(status, StatusCode::OK, "{me}");
        let entry = me["match"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["seat_id"] == me["seat_id"])
            .unwrap()
            .clone();
        assert_eq!(entry["kind"], "model");
        assert_eq!(entry["filename"], name, "only the file's own name is kept");
        assert_eq!(entry["qualification"]["status"], "passed", "{entry}");
        tokens.push(token);
    }
    // A file that is not a model is stored and fails its check; an oversized one is refused.
    let joined = server
        .ok(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": code, "team_name": "Junk"})),
        )
        .await;
    let junk = joined["token"].as_str().unwrap().to_string();
    let (status, me) = server
        .upload(&junk, b"not an onnx file".to_vec(), "junk.onnx")
        .await;
    assert_eq!(status, StatusCode::OK);
    let entry = me["match"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["seat_id"] == me["seat_id"])
        .unwrap()
        .clone();
    assert_eq!(entry["qualification"]["status"], "failed");
    let (status, error) = server
        .upload(&junk, vec![0u8; (8 << 20) + 1], "big.onnx")
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{error}");
    let (status, _) = server
        .call(
            Method::PUT,
            "/api/me/entry",
            Some(&junk),
            Some(json!({"kind": "house", "house_id": "hold"})),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "this match does not let players pick a built-in trader"
    );

    let locked = server.action(&id, "lock").await;
    let dropped = locked["standings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["seat_id"] == me["seat_id"])
        .unwrap()
        .clone();
    assert_eq!(
        dropped["ranked"], false,
        "the seat whose model failed is left out of the bracket"
    );
    server.action(&id, "start").await;
    let view = server.wait_for(&id, "intermission").await;
    assert_eq!(view["results"][0]["pairings"].as_array().unwrap().len(), 2);
    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    let view = server.wait_for(&id, "finished").await;
    assert!(
        view["bracket"]["champion"].is_string(),
        "{}",
        view["bracket"]
    );
    let path = server.app.hub().slot(&id).unwrap().record.path();
    botshot_record::verify(&path).unwrap();
    drop(tokens);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn organizers_are_recognised_by_key_or_identity_and_nobody_else() {
    let auth = AdminAuth::new(Some(KEY.into()), "organizer@example.com");
    let server = Server::start(registry(test_market(), false), auth, None).await;
    let status = server.ok(Method::GET, "/api/status", None, None).await;
    assert_eq!(status["admin_auth"], "required");

    let (code, error) = server
        .call(Method::GET, "/api/admin/session", None, None)
        .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    assert_eq!(error["error"]["code"], "unauthorized");
    let (code, _) = server
        .call(Method::GET, "/api/admin/matches", Some("wrong"), None)
        .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    let session = server
        .ok(Method::GET, "/api/admin/session", Some(KEY), None)
        .await;
    assert_eq!(session["via"], "key");

    let request = |email: &str| {
        Request::get("/api/admin/session")
            .header("x-goog-authenticated-user-email", email)
            .body(Body::empty())
            .unwrap()
    };
    let (code, body, _) = server
        .raw(request("accounts.google.com:Organizer@Example.com"))
        .await;
    assert_eq!(code, StatusCode::OK);
    let session: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(session["via"], "identity");
    assert_eq!(session["identity"], "organizer@example.com");
    let (code, _, _) = server
        .raw(request("accounts.google.com:someone@example.com"))
        .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);

    // The feed: asking for the organizer tier needs the key in the hello.
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(json!({"name": "A", "game": "fine_print", "settings": fine_print_settings()})),
        )
        .await;
    let id = created["id"].as_str().unwrap();
    let mut socket = connect(
        server.addr,
        id,
        json!({"type": "hello", "as": "admin", "token": "wrong"}),
    )
    .await;
    let mut seen = Vec::new();
    read_until(&mut socket, &mut seen, |m| m["type"] == "error").await;
    assert_eq!(seen[0]["code"], "unauthorized");
    let mut socket = connect(server.addr, id, json!({"type": "hello"})).await;
    let mut seen = Vec::new();
    read_until(&mut socket, &mut seen, |m| m["type"] == "error").await;
    assert_eq!(
        seen[0]["code"], "not_found",
        "the public cannot follow a draft"
    );
    let mut socket = connect(
        server.addr,
        id,
        json!({"type": "hello", "as": "admin", "token": KEY}),
    )
    .await;
    let mut seen = Vec::new();
    read_until(&mut socket, &mut seen, |m| m["type"] == "snapshot").await;
    assert_eq!(seen[0]["tier"], "admin");
    // The key is enough on its own: this is the hello the web app's console sends.
    let mut socket = connect(server.addr, id, json!({"type": "hello", "token": KEY})).await;
    let mut seen = Vec::new();
    read_until(&mut socket, &mut seen, |m| m["type"] == "snapshot").await;
    assert_eq!(seen[0]["tier"], "admin");
}

/// The Cloud Run case: the data directory is gone, the archive is not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_finished_match_comes_back_from_the_archive_on_an_empty_data_directory() {
    let archive = tempfile::tempdir().unwrap();
    let (id, deleted, head) = {
        let server = Server::start_with(
            tempfile::tempdir().unwrap(),
            Some(archive.path()),
            registry(test_market(), false),
            AdminAuth::open(),
            None,
        )
        .await;
        let mut ids = Vec::new();
        for name in ["Kept", "Deleted"] {
            let created = server
                .ok(
                    Method::POST,
                    "/api/admin/matches",
                    None,
                    Some(json!({"name": name, "game": "fine_print", "settings": fine_print_settings()})),
                )
                .await;
            ids.push(created["id"].as_str().unwrap().to_string());
        }
        let id = ids[0].clone();
        for name in ["A", "B"] {
            server
                .ok(
                    Method::POST,
                    &format!("/api/admin/matches/{id}/seats"),
                    None,
                    Some(json!({"name": name, "kind": "player"})),
                )
                .await;
        }
        for seat in ["s1", "s2"] {
            server
                .ok(
                    Method::PUT,
                    &format!("/api/admin/matches/{id}/seats/{seat}/entry"),
                    None,
                    Some(json!({"kind": "prompt", "text": seat})),
                )
                .await;
        }
        server.action(&id, "open_registration").await;
        server.action(&id, "lock").await;
        server.action(&id, "start").await;
        let view = server.wait_for(&id, "intermission").await;
        server
            .ok(
                Method::DELETE,
                &format!("/api/admin/matches/{}", ids[1]),
                None,
                None,
            )
            .await;
        assert!(server.app.hub().flush_archive(Duration::from_secs(10)));
        (id, ids[1].clone(), view["record_head"].clone())
    };

    let restarted = Server::start_with(
        tempfile::tempdir().unwrap(),
        Some(archive.path()),
        registry(test_market(), false),
        AdminAuth::open(),
        None,
    )
    .await;
    let view = restarted
        .ok(Method::GET, &format!("/api/admin/matches/{id}"), None, None)
        .await;
    assert_eq!(view["phase"], "intermission");
    assert_eq!(view["results"].as_array().unwrap().len(), 1);
    assert_eq!(view["record_head"], head, "the record came back whole");
    let (status, _) = restarted
        .call(
            Method::GET,
            &format!("/api/admin/matches/{deleted}"),
            None,
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a deleted match stays deleted"
    );
    // The restored match goes on: the next heat can be locked and started.
    restarted.action(&id, "lock").await;
    restarted.action(&id, "start").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_web_app_is_served_with_its_index_as_the_fallback() {
    let web = tempfile::tempdir().unwrap();
    std::fs::write(web.path().join("index.html"), "<html>app</html>").unwrap();
    std::fs::write(web.path().join("app.js"), "console.log(1)").unwrap();
    let server = Server::start(
        registry(test_market(), false),
        AdminAuth::open(),
        Some(web.path()),
    )
    .await;
    let get = |path: &str| Request::get(path).body(Body::empty()).unwrap();

    let (status, body, _) = server.raw(get("/")).await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::OK, &b"<html>app</html>"[..])
    );
    let (status, body, _) = server.raw(get("/matches/abc")).await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::OK, &b"<html>app</html>"[..])
    );
    let (status, body, _) = server.raw(get("/app.js")).await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::OK, &b"console.log(1)"[..])
    );
    let (status, body, _) = server.raw(get("/status")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(body).unwrap().contains("Runs matches"));
    let (status, body, _) = server.raw(get("/health")).await;
    assert_eq!((status, body.as_slice()), (StatusCode::OK, &b"ok\n"[..]));

    // Nothing under /api falls through to the app.
    let (status, error) = server
        .call(Method::GET, "/api/nothing/here", None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["error"]["code"], "not_found");
    let (status, error) = server
        .call(Method::DELETE, "/api/catalog", None, None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    let (status, _) = server
        .call(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": "x".repeat(70_000), "team_name": "t"})),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_web_app_the_root_is_the_status_page() {
    let server = Server::start(registry(test_market(), false), AdminAuth::open(), None).await;
    let (status, body, headers) = server
        .raw(Request::get("/").body(Body::empty()).unwrap())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    assert!(String::from_utf8(body).unwrap().contains("MTX pin"));
    let (status, _, _) = server
        .raw(Request::get("/elsewhere").body(Body::empty()).unwrap())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
