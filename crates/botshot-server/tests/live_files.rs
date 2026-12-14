//! A module game's live files through the real router: a seat's and an organizer's upload to a
//! live slot while a stage runs, with the refusals around it, and the files a game publishes
//! with the match's media, at once or when the stage ends.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use botshot_engine::catalog::Registry;
use botshot_kit::offline::OfflineModels;
use botshot_kit::{
    Engine, EntryCheck, EntryDraft, EntryKind, EntrySpec, Env, FileSlot, Flow, Game, GameId,
    GameInfo, Release, SeatBrief, SeatRange, Settings, StageCtx, StageEnd, StageResult, Standing,
};
use botshot_server::{AdminAuth, App, Build, Config, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::Digest;
use tower::ServiceExt;

const KEY: &str = "a-long-organizer-key-for-tests";

/// Answers every upload with what the stage read, until the organizer sends `end`.
struct Inbox;

impl Game for Inbox {
    fn id(&self) -> GameId {
        GameId::Sandbox
    }

    fn info(&self, _env: &Env) -> GameInfo {
        let slot = |name: &str, live: bool| FileSlot {
            slot: name.into(),
            label: name.into(),
            help: String::new(),
            max_bytes: 64,
            required: false,
            accept: String::new(),
            live,
        };
        GameInfo {
            id: GameId::Sandbox,
            name: "Inbox".into(),
            summary: String::new(),
            stage_label: "Stage".into(),
            entry_kind: EntryKind::Module,
            settings: Vec::new(),
            presets: Vec::new(),
            engine: Engine::Module,
            number: 0,
            tagline: String::new(),
            seats: SeatRange { min: 1, max: 4 },
            entry: Some(EntrySpec {
                text: None,
                options: Vec::new(),
                files: vec![slot("model", true), slot("notes", false)],
                rewrite_between_stages: false,
                public: false,
            }),
            crowd: None,
            house: Vec::new(),
            retired: false,
        }
    }

    fn settings(&self, raw: &Settings, _env: &Env) -> Result<Settings, String> {
        Ok(raw.clone())
    }

    fn stage_count(&self, _settings: &Settings, _seats: usize) -> u32 {
        1
    }

    fn check_entry(&self, _: &Settings, _: &EntryDraft, _: &Env) -> EntryCheck {
        EntryCheck::passed("")
    }

    fn blockers(&self, _: &Settings, _: &[SeatBrief]) -> Vec<String> {
        Vec::new()
    }

    fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd {
        ctx.publish_file(
            "card.json",
            b"{\"open\":1}".to_vec(),
            "application/json",
            Release::Now,
        )
        .unwrap();
        ctx.publish_file(
            "sealed.csv",
            b"a,b\n1,2\n".to_vec(),
            "text/csv",
            Release::AtEnd,
        )
        .unwrap();
        let mut until = 60_000;
        while ctx.wait_until(until) == Flow::Go && ctx.clock_ms() < until {
            for incoming in ctx.actions() {
                if incoming.kind() == "end" {
                    until = ctx.clock_ms();
                    incoming.ok(json!({}));
                    continue;
                }
                let Some(file) = incoming.file().cloned() else {
                    incoming.refuse(botshot_kit::ErrorCode::BadRequest, "not an upload");
                    continue;
                };
                let read = file.bytes().map(|bytes| bytes.to_vec()).unwrap_or_default();
                let answer = json!({"action": incoming.action, "actor": incoming.actor,
                                    "read": String::from_utf8_lossy(&read)});
                incoming.ok(answer);
            }
        }
        StageEnd::default()
    }

    fn standings(&self, _: &Settings, _: &[SeatBrief], _: &[StageResult]) -> Vec<Standing> {
        Vec::new()
    }
}

struct Server {
    app: App,
    _dir: tempfile::TempDir,
}

impl Server {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let env = Env {
            models: Arc::new(OfflineModels::new()),
            loader: None,
            data_dir: None,
        };
        let registry = Registry::new(Vec::new(), Err("no prompt model in tests".into()), None)
            .with_modules(vec![Arc::new(Inbox) as Arc<dyn Game>], env);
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
    ) -> (StatusCode, Value, Vec<u8>) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = router(self.app.clone())
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, value, bytes.to_vec())
    }

    async fn json(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Value,
    ) -> (StatusCode, Value) {
        let (status, value, _) = self
            .raw(method, path, token, body.to_string().into_bytes())
            .await;
        (status, value)
    }

    async fn ok(&self, method: Method, path: &str, token: Option<&str>, body: Value) -> Value {
        let (status, value) = self.json(method.clone(), path, token, body).await;
        assert!(status.is_success(), "{method} {path}: {status} {value}");
        value
    }

    async fn action(&self, id: &str, action: &str) {
        self.ok(
            Method::POST,
            &format!("/api/admin/matches/{id}/actions"),
            Some(KEY),
            json!({ "action": action }),
        )
        .await;
    }

    async fn wait_for(&self, id: &str, phase: &str) {
        for _ in 0..1000 {
            let view = self
                .ok(
                    Method::GET,
                    &format!("/api/admin/matches/{id}"),
                    Some(KEY),
                    Value::Null,
                )
                .await;
            if view["phase"] == phase {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("match {id} never reached {phase}");
    }

    /// A match with one seat, locked; returns its id, the seat's id and token.
    async fn ready(&self) -> (String, String, String) {
        let created = self
            .ok(
                Method::POST,
                "/api/admin/matches",
                Some(KEY),
                json!({"name": "Inbox", "game": "sandbox"}),
            )
            .await;
        let id = created["id"].as_str().unwrap().to_string();
        let opened = self
            .ok(
                Method::POST,
                &format!("/api/admin/matches/{id}/actions"),
                Some(KEY),
                json!({"action": "open_registration"}),
            )
            .await;
        let code = opened["join_code"].as_str().unwrap();
        let joined = self
            .ok(
                Method::POST,
                "/api/join",
                None,
                json!({"code": code, "team_name": "Ada"}),
            )
            .await;
        let token = joined["token"].as_str().unwrap().to_string();
        let seat = joined["seat_id"].as_str().unwrap().to_string();
        self.ok(
            Method::PUT,
            "/api/me/entry",
            Some(&token),
            json!({"kind": "module"}),
        )
        .await;
        self.action(&id, "lock").await;
        (id, seat, token)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_live_slot_takes_files_and_published_files_are_served() {
    let server = Server::start();
    let (id, seat, token) = server.ready().await;
    let mine = format!("/api/matches/{id}/uploads/model?filename=dir/first.onnx");

    let (status, _, _) = server
        .raw(Method::PUT, &mine, Some(&token), b"early".to_vec())
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "no stage is running yet");

    server.action(&id, "start").await;
    server.wait_for(&id, "running").await;
    let media = format!("/api/matches/{id}/media");
    let mut listed = Value::Null;
    for _ in 0..200 {
        listed = server.ok(Method::GET, &media, None, Value::Null).await;
        if listed.as_array().is_some_and(|list| !list.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["card.json"], "the end's file waits for the end");
    assert_eq!(listed[0]["content_type"], "application/json");
    let (status, _, bytes) = server
        .raw(Method::GET, &format!("{media}/card.json"), None, Vec::new())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, b"{\"open\":1}");

    let (status, answer, _) = server
        .raw(Method::PUT, &mine, Some(&token), b"weights".to_vec())
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let result = &answer["result"];
    assert_eq!(result["read"], "weights");
    assert_eq!(result["actor"], json!({"kind": "seat", "id": seat}));
    assert_eq!(result["action"]["type"], "upload");
    assert_eq!(result["action"]["slot"], "model");
    assert_eq!(result["action"]["filename"], "first.onnx");
    assert_eq!(result["action"]["bytes"], 7);
    let digest: String = sha2::Sha256::digest(b"weights")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(result["action"]["digest"], digest);
    assert!(result["action"].get("seat_id").is_none());

    let organizer = format!("/api/admin/matches/{id}/seats/{seat}/uploads/model");
    let (status, answer, _) = server
        .raw(Method::PUT, &organizer, Some(KEY), b"for the seat".to_vec())
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["result"]["actor"], json!({"kind": "organizer"}));
    assert_eq!(answer["result"]["action"]["seat_id"], seat.as_str());
    assert_eq!(answer["result"]["action"]["filename"], "model");

    let refusals = [
        (
            mine.clone(),
            Some(token.as_str()),
            vec![b'x'; 65],
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            mine.clone(),
            Some(token.as_str()),
            Vec::new(),
            StatusCode::BAD_REQUEST,
        ),
        (
            format!("/api/matches/{id}/uploads/notes"),
            Some(token.as_str()),
            b"text".to_vec(),
            StatusCode::BAD_REQUEST,
        ),
        (
            format!("/api/matches/{id}/uploads/nothing"),
            Some(token.as_str()),
            b"text".to_vec(),
            StatusCode::NOT_FOUND,
        ),
        (mine.clone(), None, b"x".to_vec(), StatusCode::UNAUTHORIZED),
        (
            format!("/api/admin/matches/{id}/seats/s9/uploads/model"),
            Some(KEY),
            b"x".to_vec(),
            StatusCode::NOT_FOUND,
        ),
        (
            organizer.clone(),
            Some(token.as_str()),
            b"x".to_vec(),
            StatusCode::UNAUTHORIZED,
        ),
    ];
    for (path, token, body, expected) in refusals {
        let (status, answer, _) = server.raw(Method::PUT, &path, token, body).await;
        assert_eq!(status, expected, "{path}: {answer}");
    }

    // The upload is recorded with its answer, without its bytes.
    let path = server.app.hub().slot(&id).unwrap().record.path();
    let record = std::fs::read_to_string(path).unwrap();
    let uploads: Vec<Value> = record
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|frame| frame.to_string().contains("\"upload\""))
        .collect();
    assert_eq!(uploads.len(), 2, "{uploads:?}");

    server
        .ok(
            Method::POST,
            &format!("/api/matches/{id}/act"),
            Some(KEY),
            json!({"action": {"type": "end"}}),
        )
        .await;
    server.wait_for(&id, "finished").await;
    let (status, _, bytes) = server
        .raw(
            Method::GET,
            &format!("{media}/sealed.csv"),
            None,
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "served once the stage ended");
    assert_eq!(bytes, b"a,b\n1,2\n");
    let listed = server.ok(Method::GET, &media, None, Value::Null).await;
    assert_eq!(listed.as_array().unwrap().len(), 2);
    assert_eq!(listed[1]["content_type"], "text/csv");
    let (status, _, _) = server
        .raw(Method::PUT, &mine, Some(&token), b"late".to_vec())
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "the stage is over");
}
