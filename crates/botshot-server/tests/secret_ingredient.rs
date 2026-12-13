//! A whole Secret Ingredient match through the real router with the ONNX runner: the
//! `quick_test` preset from the catalog, the five house seats and one scripted team that reads
//! the reveal's files from the media routes and uploads over the live route (a passing model, a
//! file over the cap, a file that is not a model, one inside the gap, one after the buzzer, and
//! a pit stop with a stop upload and `pit_return`), spectators who back seats, the results, the
//! record and the files published at the end.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use botshot_engine::catalog::Registry;
use botshot_kit::offline::OfflineModels;
use botshot_kit::{Env, Loader, Policy};
use botshot_runner::{Dense, write_mlp};
use botshot_server::{AdminAuth, App, Build, Config, RunnerLoader, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::Digest;
use tower::ServiceExt;

const KEY: &str = "a-long-organizer-key-for-secret-ingredient-tests";

/// The server's runner with every deadline relaxed: a debug build's calls are slow, and a check
/// that fails only on a test machine's speed is not what this test is about.
struct Relaxed;

const RELAXED: Duration = Duration::from_secs(5);

impl Loader for Relaxed {
    fn max_model_bytes(&self) -> u64 {
        <RunnerLoader as Loader>::max_model_bytes(&RunnerLoader)
    }

    fn load(&self, bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
        <RunnerLoader as Loader>::load(&RunnerLoader, bytes, RELAXED)
    }

    fn qualify(&self, bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        <RunnerLoader as Loader>::qualify(&RunnerLoader, bytes, RELAXED)
    }
}

struct Server {
    app: App,
    _dir: tempfile::TempDir,
}

impl Server {
    fn start() -> Self {
        let env = Env {
            models: Arc::new(OfflineModels::new()),
            loader: Some(Arc::new(Relaxed)),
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
        body: Vec<u8>,
        json_body: bool,
    ) -> (StatusCode, Vec<u8>) {
        let mut request = Request::builder().method(method).uri(path);
        if json_body {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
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
        let (status, bytes) = self.raw(method, path, token, bytes, true).await;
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

    async fn upload(
        &self,
        id: &str,
        token: &str,
        name: &str,
        bytes: Vec<u8>,
    ) -> (StatusCode, Value) {
        let (status, body) = self
            .raw(
                Method::PUT,
                &format!("/api/matches/{id}/uploads/model?filename={name}"),
                Some(token),
                bytes,
                false,
            )
            .await;
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn media(&self, id: &str) -> Vec<String> {
        let listed = self
            .ok(Method::GET, &format!("/api/matches/{id}/media"), None, None)
            .await;
        listed
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["name"].as_str().unwrap().to_string())
            .collect()
    }

    async fn file(&self, id: &str, name: &str) -> Vec<u8> {
        let (status, bytes) = self
            .raw(
                Method::GET,
                &format!("/api/matches/{id}/media/{name}"),
                None,
                Vec::new(),
                false,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{name}");
        bytes
    }

    /// The game frames recorded so far, as `(kind, body)`.
    async fn frames(&self, id: &str) -> Vec<(String, Value)> {
        let (status, bytes) = self
            .raw(
                Method::GET,
                &format!("/api/admin/matches/{id}/record"),
                Some(KEY),
                Vec::new(),
                false,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|f| f["kind"] == "game")
            .map(|f| {
                (
                    f["body"]["kind"].as_str().unwrap_or("").to_string(),
                    f["body"]["body"].clone(),
                )
            })
            .collect()
    }

    /// Waits until a game frame of `kind` is recorded, and returns the first.
    async fn wait_frame(&self, id: &str, kind: &str, limit: Duration) -> Value {
        let started = Instant::now();
        loop {
            if let Some((_, body)) = self.frames(id).await.into_iter().find(|(k, _)| k == kind) {
                return body;
            }
            assert!(started.elapsed() < limit, "no {kind} frame in {limit:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn wait_phase(&self, id: &str, phase: &str, limit: Duration) -> Value {
        let started = Instant::now();
        loop {
            let view = self
                .ok(
                    Method::GET,
                    &format!("/api/admin/matches/{id}"),
                    Some(KEY),
                    None,
                )
                .await;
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

/// A one-layer model that leans on feed `feed`.
fn lean(feed: usize, weight: f32) -> Vec<u8> {
    let mut weights = vec![0.0f32; 24];
    weights[13 + feed] = weight;
    write_mlp(
        &[Dense {
            inputs: 24,
            outputs: 1,
            weights,
            bias: vec![0.0],
            tanh: true,
        }],
        0.5,
    )
}

fn sha(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn message(body: &Value) -> &str {
    body["error"]["message"].as_str().unwrap_or("")
}

// quick_test: reveal 0–3 s; training 3–21 s with a tasting every 3 s; the buzzer 21–23 s;
// service 23–41 s, 180 steps of 100 ms (the pit window is steps 36 to 134; this match's stop is
// 80 steps);
// over 41–43 s.

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_quick_test_match_with_a_team_uploading_live_plays_to_the_end_over_http() {
    let server = Server::start();

    let catalog = server.ok(Method::GET, "/api/catalog", None, None).await;
    let game = catalog["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "secret_ingredient")
        .expect("secret_ingredient is in the catalog")
        .clone();
    assert_eq!(game["number"], 5);
    assert_eq!(game["entry"]["files"][0]["live"], true);
    assert_eq!(game["house"].as_array().unwrap().len(), 5);
    let preset = game["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "quick_test")
        .unwrap()["settings"]
        .clone();
    // A stop of 80 steps, so a debug build's check of the stop upload is back inside it.
    let mut preset = preset;
    preset["pit_s"] = json!(8);
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(
                json!({"name": "Kitchen", "game": "secret_ingredient", "tags": ["test"],
                        "settings": preset}),
            ),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let opened = server.action(&id, "open_registration").await;
    let code = opened["join_code"].as_str().unwrap().to_string();
    for (name, house) in [
        ("Line cook", "line_cook"),
        ("Forager", "forager"),
        ("Taster", "taster"),
        ("Last year", "old_recipe"),
        ("Sous-chef", "sous_chef"),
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
    let joined = server
        .ok(
            Method::POST,
            "/api/join",
            None,
            Some(json!({"code": code, "team_name": "Ridge & Co"})),
        )
        .await;
    let token = joined["token"].as_str().unwrap().to_string();
    let team = joined["seat_id"].as_str().unwrap().to_string();
    let entry = server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token),
            Some(json!({"kind": "module", "text": "Ridge on feeds, then a pit stop"})),
        )
        .await;
    assert_eq!(entry["check"]["status"], "passed", "{entry}");

    let mut fans = Vec::new();
    for name in ["Ann", "Bo", "Cy"] {
        let fan = server
            .ok(
                Method::POST,
                &format!("/api/matches/{id}/crowd"),
                None,
                Some(json!({"name": name})),
            )
            .await;
        fans.push(fan["token"].as_str().unwrap().to_string());
    }

    server.action(&id, "lock").await;
    let (status, _) = server.upload(&id, &token, "early.onnx", lean(0, 0.5)).await;
    assert_eq!(status, StatusCode::CONFLICT, "no stage is running yet");
    server.action(&id, "start").await;
    let start = Instant::now();

    // ---- The reveal: the card and the dataset are served; what is hidden is not. ------------
    let reveal = server
        .wait_frame(&id, "si.reveal", Duration::from_secs(20))
        .await;
    let names = server.media(&id).await;
    assert!(names.contains(&"si-card.json".to_string()), "{names:?}");
    assert!(names.contains(&"si-dataset.csv".to_string()), "{names:?}");
    assert!(
        !names
            .iter()
            .any(|n| n.contains("validation") || n.contains("service")),
        "{names:?}"
    );
    let card: Value = serde_json::from_slice(&server.file(&id, "si-card.json").await).unwrap();
    assert_eq!(card["layout"], "si/1");
    assert_eq!(card["feeds"].as_array().unwrap().len(), 10);
    let dataset = server.file(&id, "si-dataset.csv").await;
    let listed = reveal["files"].as_array().unwrap();
    let ds = listed
        .iter()
        .find(|f| f["name"] == "si-dataset.csv")
        .unwrap();
    assert_eq!(ds["digest"], sha(&dataset));
    assert!(
        std::str::from_utf8(&dataset)
            .unwrap()
            .starts_with("episode,step,ret,")
    );
    let (status, body) = server.upload(&id, &token, "early.onnx", lean(0, 0.5)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(message(&body).starts_with("not_open"), "{body}");

    // ---- Training --------------------------------------------------------------------------
    while start.elapsed() < Duration::from_millis(3_600) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let passing = lean(0, 0.6);
    let (status, body) = server
        .upload(&id, &token, "ridge.onnx", passing.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["status"], "pending", "{body}");
    assert_eq!(body["result"]["digest"], sha(&passing));
    let (status, body) = server.upload(&id, &token, "again.onnx", lean(1, 0.6)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(message(&body).starts_with("too_soon"), "{body}");
    // While paused the host refuses uploads before the game sees them.
    server.action(&id, "pause").await;
    let (status, body) = server
        .upload(&id, &token, "paused.onnx", lean(1, 0.6))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(message(&body).contains("paused"), "{body}");
    server.action(&id, "resume").await;
    // The spectators back seats while training runs.
    for (fan, seat) in fans.iter().zip(["s1", "s2", team.as_str()]) {
        let (status, body) = server
            .act(
                &id,
                fan,
                json!({"type": "back", "seat_id": seat, "stake": 50}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["result"]["balance"], 150, "{body}");
    }
    let (status, body) = server
        .act(
            &id,
            &fans[0],
            json!({"type": "back", "seat_id": "s3", "stake": 500}),
        )
        .await;
    assert!(
        message(&body).starts_with("insufficient"),
        "{status} {body}"
    );
    let (status, _) = server
        .act(
            &id,
            &token,
            json!({"type": "back", "seat_id": "s1", "stake": 5}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    tokio::time::sleep(Duration::from_millis(1_200)).await;
    let over_cap = vec![7u8; 40_000];
    let (status, body) = server
        .upload(&id, &token, "big.onnx", over_cap.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "the cap is the game's: {body}");
    let big = body["result"]["upload_id"].as_u64().unwrap();
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    let (status, body) = server
        .upload(
            &id,
            &token,
            "notes.onnx",
            b"a recipe in words, not a model".to_vec(),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text = body["result"]["upload_id"].as_u64().unwrap();

    // ---- The buzzer --------------------------------------------------------------------------
    let lock = server
        .wait_frame(&id, "si.lock", Duration::from_secs(40))
        .await;
    let (status, body) = server.upload(&id, &token, "late.onnx", lean(2, 0.6)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(message(&body).starts_with("not_open"), "{body}");
    let (_, body) = server
        .act(
            &id,
            &fans[1],
            json!({"type": "back", "seat_id": "s1", "stake": 10}),
        )
        .await;
    assert!(message(&body).starts_with("betting_closed"), "{body}");
    let mine = lock["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["seat_id"] == team.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        mine["digest"],
        sha(&passing),
        "the passing upload is locked: {lock}"
    );

    // ---- Service and the pit stop ------------------------------------------------------------
    while start.elapsed() < Duration::from_millis(23_000 + 5_500) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (status, body) = server.act(&id, &token, json!({"type": "pit_stop"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let tape_name = body["result"]["tape"].as_str().unwrap().to_string();
    let (start_step, end_step) = (
        body["result"]["start_step"].as_u64().unwrap(),
        body["result"]["end_step"].as_u64().unwrap(),
    );
    assert_eq!(end_step - start_step, 80);
    let tape = server.file(&id, &tape_name).await;
    assert!(
        std::str::from_utf8(&tape)
            .unwrap()
            .starts_with("episode,step,ret,")
    );
    // A stop starts on the next step; once under way, there is nothing to return with yet.
    tokio::time::sleep(Duration::from_millis(400)).await;
    let (status, body) = server.act(&id, &token, json!({"type": "pit_return"})).await;
    assert!(message(&body).starts_with("no_upload"), "{status} {body}");
    let stop_model = lean(3, 0.6);
    let (status, body) = server
        .upload(&id, &token, "stop.onnx", stop_model.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "a stop upload: {body}");
    let stop_upload = body["result"]["upload_id"].as_u64().unwrap();
    // Back once the stop upload has passed its check.
    let returned = loop {
        let (status, body) = server.act(&id, &token, json!({"type": "pit_return"})).await;
        if status == StatusCode::OK {
            break body;
        }
        assert!(message(&body).starts_with("no_upload"), "{status} {body}");
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "the stop upload never passed"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(
        returned["result"]["upload_id"].as_u64(),
        Some(stop_upload),
        "{returned}"
    );

    // ---- The end -----------------------------------------------------------------------------
    let done = server
        .wait_phase(&id, "finished", Duration::from_secs(90))
        .await;
    let result = &done["module_results"][0];
    assert_eq!(result["voided"], false);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["rank"], i + 1);
    }
    let ours = rows.iter().find(|r| r["seat_id"] == team.as_str()).unwrap();
    assert_eq!(
        ours["detail"]["pit"]["upload_id"].as_u64(),
        Some(stop_upload),
        "{ours}"
    );
    assert_eq!(ours["detail"]["failed"], 2, "{ours}");
    let summary = &result["summary"];
    assert_eq!(summary["ledger_ok"], true, "{summary}");
    assert_eq!(summary["crowd"]["backers"], 3, "{summary}");
    assert_eq!(summary["crowd"]["staked"], 150, "{summary}");
    assert_eq!(done["standings"].as_array().unwrap().len(), 6);

    let frames = server.frames(&id).await;
    let of = |kind: &str| -> Vec<&Value> {
        frames
            .iter()
            .filter(|(k, _)| k == kind)
            .map(|(_, b)| b)
            .collect()
    };
    let checks = of("si.check");
    let code = |upload: u64| -> Option<String> {
        checks
            .iter()
            .find(|c| c["upload_id"].as_u64() == Some(upload))
            .and_then(|c| c["code"].as_str().map(str::to_string))
    };
    assert_eq!(code(big).as_deref(), Some("over_cap"));
    assert_eq!(code(text).as_deref(), Some("not_a_model"));
    assert_eq!(code(stop_upload), None, "the stop upload passed");
    let uploads = of("si.upload");
    let refused: Vec<String> = uploads
        .iter()
        .filter(|u| u["seat_id"] == team.as_str() && u["upload_id"].is_null())
        .map(|u| {
            u["result"]
                .as_str()
                .unwrap_or("")
                .split(':')
                .next()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(refused, ["not_open", "too_soon", "not_open"], "{uploads:?}");
    let stop = uploads
        .iter()
        .find(|u| u["upload_id"].as_u64() == Some(stop_upload))
        .unwrap();
    assert_eq!(stop["in_pit"], true);
    let pit = of("si.pit");
    assert_eq!(
        pit.len(),
        1 + pit.iter().filter(|p| p["seat_id"] != team.as_str()).count()
    );
    let ours_pit = pit.iter().find(|p| p["seat_id"] == team.as_str()).unwrap();
    assert_eq!(ours_pit["resumed_with"].as_u64(), Some(stop_upload));
    // In the stop every fill of the team's is a flatten.
    let back_at = ours_pit["end_step"].as_u64().unwrap();
    for chunk in of("si.fills") {
        for fill in chunk["fills"].as_array().unwrap() {
            let step = fill[0].as_u64().unwrap();
            let ours = fill[1] == team.as_str() || fill[2] == team.as_str();
            if ours && (start_step..back_at).contains(&step) {
                assert_eq!(fill[6], true, "{fill}");
            }
        }
    }
    assert_eq!(of("si.open")[0]["verified"], true);
    assert_eq!(
        of("si.crowd")
            .iter()
            .filter(|c| c["kind"] == "back")
            .count(),
        3
    );

    // ---- What opens at the end ------------------------------------------------------------
    let names = server.media(&id).await;
    for name in [
        "si-validation.csv".to_string(),
        "si-service.csv".to_string(),
        format!("upload-{}.onnx", sha(&passing)),
        format!("upload-{}.onnx", sha(&stop_model)),
        tape_name.clone(),
    ] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    assert_eq!(
        server
            .file(&id, &format!("upload-{}.onnx", sha(&passing)))
            .await,
        passing
    );
    let commit = &of("si.commit")[0];
    let validation = server.file(&id, "si-validation.csv").await;
    assert_eq!(commit["validation"], sha(&validation));
    let service = server.file(&id, "si-service.csv").await;
    assert_eq!(commit["service"], sha(&service));
}
