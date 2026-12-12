//! A whole Earnings Call match through the real router, on the test model: the `quick_test`
//! preset from the catalog, one team with a brief and four house analysts, a spectator who
//! trades and bids, the organizer's actions, the finish, results, standings and the record.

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
use tower::ServiceExt;

const KEY: &str = "a-long-organizer-key-for-earnings-call-tests";

struct Server {
    app: App,
    _dir: tempfile::TempDir,
}

impl Server {
    fn start() -> Self {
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
        Self { app, _dir: dir }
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

    async fn act(&self, id: &str, token: &str, action: Value) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            &format!("/api/matches/{id}/act"),
            Some(token),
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
async fn a_quick_test_earnings_call_plays_to_the_end_over_http() {
    let server = Server::start();

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "earnings_call")
        .expect("earnings_call is in the catalog")
        .clone();
    assert_eq!(game["number"], 10);
    assert_eq!(game["engine"], "module");
    assert_eq!(game["entry"]["text"]["max_bytes"], 1200);
    assert_eq!(game["house"].as_array().unwrap().len(), 5);
    let settings = game["presets"]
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
                json!({"name": "Call", "game": "earnings_call", "tags": ["test"],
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
            Some(json!({"code": code, "team_name": "Reader"})),
        )
        .await;
    let token = joined["token"].as_str().unwrap().to_string();
    let entry = server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token),
            Some(
                json!({"kind": "module", "text": "Short anything that dodges.",
                        "options": {"max_bid_pct": 8, "position_pct": 80, "react": true}}),
            ),
        )
        .await;
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    assert_eq!(
        entry["summary"],
        "Brief, 27 bytes · bids ≤ 8% · position 80% · reacts"
    );
    for (name, house) in [
        ("Forensic", "forensic"),
        ("Hawk", "hawk"),
        ("Contrarian", "contrarian"),
        ("Lie detector", "dodge_reader"),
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
    let crowd = server
        .ok(
            Method::POST,
            &format!("/api/matches/{id}/crowd"),
            None,
            Some(json!({"name": "Fan"})),
        )
        .await;
    let fan = crowd["token"].as_str().unwrap().to_string();

    server.action(&id, "lock").await;
    server.action(&id, "start").await;

    // In the briefing the market is shut; once the call starts the spectator trades and bids.
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    let (status, body) = server
        .act(&id, &fan, json!({"type": "trade", "side": "buy", "qty": 2}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    tokio::time::sleep(Duration::from_millis(5_000)).await;
    let (status, body) = server
        .act(&id, &fan, json!({"type": "trade", "side": "buy", "qty": 2}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["filled"], 2.0, "{body}");
    let (status, body) = server
        .act(
            &id,
            &fan,
            json!({"type": "bid", "slot": 1, "amount": 400, "question": "Is a deal being discussed?"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .act(
            &id,
            &fan,
            json!({"type": "bid", "slot": 1, "amount": 5, "question": "Too cheap?"}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    // A seat acts through its model, not through this route.
    let (status, _) = server
        .act(
            &id,
            &token,
            json!({"type": "trade", "side": "buy", "qty": 1}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // The organizer drops slot 3 now and, once slot 1 has closed, cuts the questions short.
    let (status, body) = server
        .act(&id, KEY, json!({"type": "skip_slot", "slot": 3}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    tokio::time::sleep(Duration::from_millis(9_500)).await;
    let (status, body) = server.act(&id, KEY, json!({"type": "end_call"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let done = server
        .wait_for(&id, "finished", Duration::from_secs(90))
        .await;

    // ---- Results -------------------------------------------------------------------------------
    let results = done["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    let result = &results[0];
    assert!(result["label"].as_str().unwrap().starts_with("Call 1: "));
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    for row in rows {
        let bankroll = row["detail"]["bankroll"].as_f64().unwrap();
        assert!((bankroll - 10_000.0 - row["score"].as_f64().unwrap()).abs() < 0.005);
    }
    let summary = &result["summary"];
    assert!(summary["v"].as_f64().unwrap() > 0.0);
    assert_eq!(done["standings"].as_array().unwrap().len(), 5);

    // ---- The record ------------------------------------------------------------------------------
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
    let game_frames: Vec<&Value> = frames.iter().filter(|f| f["kind"] == "game").collect();
    let of = |kind: &str| {
        game_frames
            .iter()
            .filter(|f| f["body"]["kind"] == kind)
            .map(|f| &f["body"]["body"])
            .collect::<Vec<_>>()
    };
    let ledger = of("ledger_check");
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0]["conserved"], true, "{}", ledger[0]);
    assert_eq!(ledger[0]["expected"], 5.0 * 10_000.0 + 1_000.0);
    assert_eq!(of("situation_commit").len(), 1);
    assert_eq!(of("situation_open").len(), 1);
    assert_eq!(of("settlement").len(), 1);
    // The spectator's 400 bought slot 1.
    let auctions = of("auction");
    let slot1 = auctions.iter().find(|a| a["slot"] == 1).unwrap();
    assert_eq!(slot1["winner"]["kind"], "spectator", "{slot1}");

    // The public replay keeps the organizer's part to itself.
    let (status, bytes) = server
        .raw(
            Method::GET,
            &format!("/api/matches/{id}/replay"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        !text.contains("\"sealed\""),
        "sealed bids stay with the organizer"
    );
}
