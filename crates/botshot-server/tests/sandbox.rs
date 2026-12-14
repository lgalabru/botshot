//! A whole Coin Toss match (the reference module game) through the real router: entries with a
//! file, a crowd, actions from every kind of sender, the live document at all four tiers, two
//! stages, results, the replay, media, and a restart from the archive.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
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

const KEY: &str = "a-long-organizer-key-for-tests";

fn registry() -> Registry {
    let env = Env {
        models: Arc::new(OfflineModels::new()),
        loader: None,
        data_dir: None,
    };
    Registry::new(Vec::new(), Err("no prompt model in tests".into()), None)
        .with_modules(botshot_games::games(), env)
}

struct Server {
    app: App,
    addr: SocketAddr,
    dir: tempfile::TempDir,
}

impl Server {
    /// A server with the organizer key, a data directory of its own and `archive`.
    async fn start(archive: &Path) -> Self {
        Self::start_with(
            tempfile::tempdir().unwrap(),
            Some(archive),
            AdminAuth::new(Some(KEY.into()), ""),
        )
        .await
    }

    /// A server on `dir`, which a test can hand on to a restarted server.
    async fn start_with(dir: tempfile::TempDir, archive: Option<&Path>, auth: AdminAuth) -> Self {
        let app = App::load(Config {
            data_dir: dir.path().to_path_buf(),
            archive_dir: archive.map(Path::to_path_buf),
            web_dir: None,
            auth,
            build: Build::from_env(),
            registry: registry(),
        })
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(axum::serve(listener, router(app.clone())).into_future());
        Self { app, addr, dir }
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        content_type: &str,
        body: Vec<u8>,
    ) -> (StatusCode, Vec<u8>, HeaderMap) {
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
        let bytes = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        let (status, bytes, _) = self
            .raw(method, path, token, "application/json", bytes)
            .await;
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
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

    async fn admin(&self, id: &str) -> Value {
        self.ok(
            Method::GET,
            &format!("/api/admin/matches/{id}"),
            Some(KEY),
            None,
        )
        .await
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

    async fn act(&self, id: &str, token: Option<&str>, action: Value) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            &format!("/api/matches/{id}/act"),
            token,
            Some(json!({ "action": action })),
        )
        .await
    }

    async fn wait_for(&self, id: &str, phase: &str) -> Value {
        for _ in 0..3000 {
            let view = self.admin(id).await;
            if view["phase"] == phase {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("match {id} never reached {phase}");
    }

    /// Lines of a replay: the header, then the messages.
    async fn replay(&self, path: &str, token: Option<&str>) -> (Value, Vec<Value>) {
        let (status, bytes, headers) = self
            .raw(Method::GET, path, token, "application/json", Vec::new())
            .await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(headers[header::CONTENT_TYPE], "application/x-ndjson");
        let mut lines = std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        let head = lines.next().unwrap();
        (head, lines.collect())
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(addr: SocketAddr, id: &str, token: Option<&str>) -> Socket {
    let hello = match token {
        Some(token) => json!({ "type": "hello", "token": token }),
        None => json!({ "type": "hello" }),
    };
    connect_with(addr, id, hello).await
}

async fn connect_with(addr: SocketAddr, id: &str, hello: Value) -> Socket {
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
        let message = tokio::time::timeout(Duration::from_secs(30), socket.next())
            .await
            .expect("the feed went quiet")
            .expect("the feed closed")
            .unwrap();
        let Message::Text(text) = message else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        if let Some(previous) = seen.last() {
            assert_eq!(
                value["seq"].as_u64().unwrap(),
                previous["seq"].as_u64().unwrap() + 1,
                "seq rises by one"
            );
        }
        let done = stop(&value);
        seen.push(value);
        if done {
            return;
        }
    }
}

fn finished(message: &Value) -> bool {
    message["type"] == "snapshot" && message["match"]["phase"] == "finished"
}

fn docs(seen: &[Value]) -> impl Iterator<Item = &Value> {
    seen.iter().filter(|m| m["type"] == "doc")
}

fn events(seen: &[Value]) -> Vec<&Value> {
    docs(seen)
        .flat_map(|m| m["events"].as_array().into_iter().flatten())
        .collect()
}

fn entry_of<'a>(view: &'a Value, seat: &str) -> &'a Value {
    view["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["seat_id"] == seat)
        .unwrap_or_else(|| panic!("no entry for {seat}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_coin_toss_match_plays_through_both_stages_and_survives_a_restart() {
    let archive = tempfile::tempdir().unwrap();
    let server = Server::start(archive.path()).await;

    // ---- Setup: a match, two players, a house seat, a crowd ----------------------------------
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            Some(KEY),
            Some(json!({
                "name": "Coins", "game": "sandbox", "tags": ["test", "sandbox"],
                "settings": {"rounds": 5, "round_ms": 500, "model": "test", "model_deadline_ms": 100},
            })),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["tags"], json!(["test", "sandbox"]));
    // Nobody joins a draft's crowd.
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/api/matches/{id}/crowd"),
            None,
            Some(json!({"name": "Early"})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let opened = server.action(&id, "open_registration").await;
    let code = opened["join_code"].as_str().unwrap().to_string();
    let mut tokens = Vec::new();
    for name in ["Ada", "Bea"] {
        let joined = server
            .ok(
                Method::POST,
                "/api/join",
                None,
                Some(json!({"code": code, "team_name": name})),
            )
            .await;
        tokens.push(joined["token"].as_str().unwrap().to_string());
    }
    let (t1, t2) = (tokens[0].as_str(), tokens[1].as_str());

    let entry = server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(t1),
            Some(json!({"kind": "module", "text": "Always call heads.", "options": {"style": "bold"}})),
        )
        .await;
    assert_eq!(entry["check"]["status"], "passed", "{entry}");
    let (status, bytes, _) = server
        .raw(
            Method::PUT,
            "/api/me/entry/files/notes?filename=notes.txt",
            Some(t1),
            "text/plain",
            b"Heads, mostly.".to_vec(),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let entry: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(entry["files"][0]["filename"], "notes.txt");
    assert_eq!(entry["files"][0]["bytes"], 14);
    // A slot the game does not have is refused.
    let (status, _, _) = server
        .raw(
            Method::PUT,
            "/api/me/entry/files/other",
            Some(t1),
            "text/plain",
            b"x".to_vec(),
        )
        .await;
    assert!(status.is_client_error());
    server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(t2),
            Some(json!({"kind": "module", "text": "Call tails."})),
        )
        .await;
    server
        .ok(
            Method::POST,
            &format!("/api/admin/matches/{id}/seats"),
            Some(KEY),
            Some(json!({"name": "House", "kind": "house", "house_id": "cautious"})),
        )
        .await;

    // Entries are private: the public sees a digest, the seat its own text.
    let public = server
        .ok(Method::GET, &format!("/api/matches/{id}"), None, None)
        .await;
    assert!(entry_of(&public, "s1")["text"].is_null());
    assert!(entry_of(&public, "s1")["digest"].is_string());
    let me = server.ok(Method::GET, "/api/me", Some(t1), None).await;
    assert_eq!(entry_of(&me["match"], "s1")["text"], "Always call heads.");
    assert!(entry_of(&me["match"], "s2")["text"].is_null());

    let crowd = server
        .ok(
            Method::POST,
            &format!("/api/matches/{id}/crowd"),
            None,
            Some(json!({"name": "Fan"})),
        )
        .await;
    let ct = crowd["token"].as_str().unwrap().to_string();
    let crowd_me = server
        .ok(Method::GET, "/api/crowd/me", Some(&ct), None)
        .await;
    assert_eq!(crowd_me["spectator_id"], crowd["spectator_id"]);
    assert_eq!(crowd_me["name"], "Fan");

    // A spectator behind a proxy: only a digest of the address is kept, nowhere the address.
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/matches/{id}/crowd"))
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", "203.0.113.7, 198.51.100.9")
        .body(Body::from(json!({"name": "Proxied"}).to_string()))
        .unwrap();
    let response = router(server.app.clone()).oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut kept = String::new();
    let mut dirs = vec![server.dir.path().to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                kept.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap()));
            }
        }
    }
    assert!(!kept.contains("203.0.113.7") && !kept.contains("198.51.100.9"));
    assert!(
        kept.contains("\"origin\": \""),
        "the digest is kept with the spectator"
    );

    // No stage runs yet.
    let (status, _) = server
        .act(&id, Some(t1), json!({"type": "chat", "text": "hi"}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // ---- Stage 1 -------------------------------------------------------------------------------
    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    let mut feeds = [
        connect(server.addr, &id, None).await,
        connect(server.addr, &id, Some(t1)).await,
        connect(server.addr, &id, Some(&ct)).await,
        connect(server.addr, &id, Some(KEY)).await,
    ];
    let mut seen: [Vec<Value>; 4] = Default::default();
    for (feed, seen) in feeds.iter_mut().zip(seen.iter_mut()) {
        read_until(feed, seen, |m| m["type"] == "doc").await;
    }
    assert_eq!(seen[0][0]["tier"], "public");
    assert_eq!(seen[1][0]["tier"], "seat");
    assert_eq!(seen[2][0]["tier"], "spectator");
    assert_eq!(seen[2][0]["spectator_id"], crowd["spectator_id"]);
    assert_eq!(seen[3][0]["tier"], "admin");

    let (status, chat) = server
        .act(&id, Some(t1), json!({"type": "chat", "text": "Good luck"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{chat}");
    assert!(chat["result"]["id"].is_u64());
    let (status, _) = server
        .act(&id, Some(t1), json!({"type": "chat", "text": "Again"}))
        .await;
    assert!(status.is_client_error(), "one line a second");
    let (status, back) = server
        .act(
            &id,
            Some(&ct),
            json!({"type": "back", "seat_id": "s1", "chips": 10}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{back}");
    assert_eq!(back["result"]["chips"], 90);
    let (status, ruling) = server
        .act(&id, Some(KEY), json!({"type": "ruling", "text": "Play on"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{ruling}");
    let (status, _) = server
        .act(&id, Some(&ct), json!({"type": "chat", "text": "me too"}))
        .await;
    assert!(status.is_client_error(), "spectators do not chat");
    let (status, _) = server
        .act(&id, Some(t2), json!({"type": "ruling", "text": "mine"}))
        .await;
    assert!(status.is_client_error(), "seats do not rule");
    let (status, _) = server
        .act(
            &id,
            Some("not-a-token"),
            json!({"type": "chat", "text": "x"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .act(&id, None, json!({"type": "chat", "text": "x"}))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    server.action(&id, "pause").await;
    let (status, _) = server
        .act(&id, Some(t2), json!({"type": "chat", "text": "paused?"}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    tokio::time::sleep(Duration::from_millis(300)).await;
    server.action(&id, "resume").await;

    let between = server.wait_for(&id, "intermission").await;
    assert_eq!(between["module_results"].as_array().unwrap().len(), 1);
    let (status, _) = server
        .act(&id, Some(t1), json!({"type": "chat", "text": "over?"}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Entries may be rewritten between stages.
    server
        .ok(
            Method::PUT,
            "/api/me/entry",
            Some(t2),
            Some(json!({"kind": "module", "text": "Call heads now."})),
        )
        .await;

    // ---- Stage 2 -------------------------------------------------------------------------------
    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    let done = server.wait_for(&id, "finished").await;
    for (feed, seen) in feeds.iter_mut().zip(seen.iter_mut()) {
        read_until(feed, seen, finished).await;
    }

    // Each tier sees its own part of the document and no one else's.
    let [public_seen, seat_seen, crowd_seen, admin_seen] = &seen;
    for message in docs(public_seen) {
        assert!(
            message.get("mine").is_none() && message.get("admin").is_none(),
            "{message}"
        );
    }
    assert!(
        docs(public_seen)
            .any(|m| !m["public"]["clock"].is_null() && !m["public"]["board"].is_null())
    );
    assert!(docs(seat_seen).any(|m| m["mine"]["stack"].is_number()));
    assert!(docs(seat_seen).all(|m| m.get("admin").is_none()));
    assert!(docs(crowd_seen).any(|m| m["mine"]["chips"].is_number()));
    assert!(docs(crowd_seen).all(|m| m.get("admin").is_none()));
    assert!(docs(admin_seen).any(|m| m["admin"].is_object()));
    for kind in [
        "stage_started",
        "chat",
        "ruling",
        "eliminated",
        "stage_ended",
    ] {
        assert!(
            events(public_seen).iter().any(|e| e["kind"] == kind),
            "the public sees {kind}"
        );
    }
    assert!(events(public_seen).iter().all(|e| e["private"] != true));
    // The last snapshot holds the whole document of the last stage: the organizer's holds every
    // event the public's does, and private ones too.
    let ids = |seen: &[Value]| -> Vec<u64> {
        seen.last().unwrap()["doc"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].as_u64().unwrap())
            .collect()
    };
    let (public_ids, admin_ids) = (ids(public_seen), ids(admin_seen));
    assert!(!public_ids.is_empty());
    assert!(public_ids.iter().all(|id| admin_ids.contains(id)));

    // ---- Results ---------------------------------------------------------------------------------
    let results = done["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["stage"], 0);
    assert_eq!(results[1]["stage"], 1);
    assert_eq!(results[0]["rows"].as_array().unwrap().len(), 3);
    assert!(
        results[0]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["eliminated"] == true)
    );
    assert_eq!(done["standings"].as_array().unwrap().len(), 3);
    assert_eq!(done["has_replay"], true);
    let summaries = server.ok(Method::GET, "/api/matches", None, None).await;
    assert_eq!(summaries[0]["tags"], json!(["test", "sandbox"]));
    assert_eq!(summaries[0]["has_replay"], true);

    // ---- Replay ----------------------------------------------------------------------------------
    let (head, lines) = server
        .replay(&format!("/api/matches/{id}/replay"), None)
        .await;
    assert_eq!(head["tier"], "public");
    assert_eq!(head["game"], "sandbox");
    assert_eq!(head["messages"].as_u64().unwrap() as usize, lines.len());
    assert!(lines.iter().any(|l| l["msg"]["type"] == "doc"));
    assert!(
        lines
            .iter()
            .all(|l| l["msg"].get("admin").is_none() && l["msg"].get("mine").is_none())
    );
    assert!(
        lines
            .windows(2)
            .all(|w| w[0]["t"].as_u64() <= w[1]["t"].as_u64())
    );
    let (admin_head, admin_lines) = server
        .replay(&format!("/api/admin/matches/{id}/replay"), Some(KEY))
        .await;
    assert_eq!(admin_head["tier"], "admin");
    assert!(admin_lines.iter().any(|l| l["msg"]["admin"].is_object()));
    let (status, _) = server
        .call(
            Method::GET,
            &format!("/api/admin/matches/{id}/replay"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // ---- Media -----------------------------------------------------------------------------------
    let video = vec![7u8; 100_000];
    let media_path = format!("/api/admin/matches/{id}/media/clip.webm");
    let (status, bytes, _) = server
        .raw(
            Method::PUT,
            &media_path,
            Some(KEY),
            "video/webm",
            video.clone(),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let (status, _, _) = server
        .raw(
            Method::PUT,
            &media_path,
            Some(t1),
            "video/webm",
            video.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = server
        .raw(
            Method::PUT,
            &format!("/api/admin/matches/{id}/media/run.exe"),
            Some(KEY),
            "x",
            vec![1],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let listed = server
        .ok(Method::GET, &format!("/api/matches/{id}/media"), None, None)
        .await;
    assert_eq!(listed[0]["name"], "clip.webm");
    assert_eq!(listed[0]["bytes"], 100_000);
    let (status, got, headers) = server
        .raw(
            Method::GET,
            &format!("/api/matches/{id}/media/clip.webm"),
            None,
            "",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "video/webm");
    assert_eq!(got, video);
    let replay_lines = lines.len();
    // The upload is in the record too.
    let head_before = server.admin(&id).await["record_head"].clone();
    assert_eq!(
        head_before["seq"].as_u64(),
        done["record_head"]["seq"].as_u64().map(|seq| seq + 1)
    );

    // ---- Restart on an empty data directory --------------------------------------------------
    assert!(server.app.hub().flush_archive(Duration::from_secs(10)));
    drop(feeds);
    drop(server);
    let server = Server::start(archive.path()).await;
    let view = server.admin(&id).await;
    assert_eq!(view["phase"], "finished");
    assert_eq!(view["module_results"].as_array().unwrap().len(), 2);
    assert_eq!(view["record_head"], head_before);
    assert_eq!(view["media"][0]["name"], "clip.webm");
    assert_eq!(entry_of(&view, "s1")["files"][0]["filename"], "notes.txt");
    let (_, lines) = server
        .replay(&format!("/api/matches/{id}/replay"), None)
        .await;
    assert!(lines.len() >= replay_lines);
    let (status, got, _) = server
        .raw(
            Method::GET,
            &format!("/api/matches/{id}/media/clip.webm"),
            None,
            "",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got, video);
}

/// The first message on a feed, as JSON.
async fn first_message(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("the feed went quiet")
            .expect("the feed closed")
            .unwrap();
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

/// A sandbox match on `server` with two players with entries and a house seat, locked and ready to start. Every
/// organizer call carries `organizer` (`None` on an open server).
async fn ready_match(
    server: &Server,
    organizer: Option<&str>,
    settings: Value,
) -> (String, Vec<String>) {
    let created = server
        .ok(
            Method::POST,
            "/api/admin/matches",
            organizer,
            Some(json!({"name": "Coins", "game": "sandbox", "settings": settings})),
        )
        .await;
    let id = created["id"].as_str().unwrap().to_string();
    let opened = server
        .ok(
            Method::POST,
            &format!("/api/admin/matches/{id}/actions"),
            organizer,
            Some(json!({"action": "open_registration"})),
        )
        .await;
    let code = opened["join_code"].as_str().unwrap().to_string();
    let mut tokens = Vec::new();
    for name in ["Ada", "Bea"] {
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
                Some(json!({"kind": "module", "text": "Call heads."})),
            )
            .await;
        tokens.push(token);
    }
    // Stage 1 eliminates a seat; a third keeps two for stage 2.
    server
        .ok(
            Method::POST,
            &format!("/api/admin/matches/{id}/seats"),
            organizer,
            Some(json!({"name": "House", "kind": "house", "house_id": "cautious"})),
        )
        .await;
    server
        .ok(
            Method::POST,
            &format!("/api/admin/matches/{id}/actions"),
            organizer,
            Some(json!({"action": "lock"})),
        )
        .await;
    (id, tokens)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unknown_token_is_refused_even_on_an_open_server() {
    let server = Server::start_with(tempfile::tempdir().unwrap(), None, AdminAuth::open()).await;
    let settings =
        json!({"rounds": 30, "round_ms": 500, "model": "test", "model_deadline_ms": 100});
    let (id, tokens) = ready_match(&server, None, settings).await;
    server
        .ok(
            Method::POST,
            &format!("/api/admin/matches/{id}/actions"),
            None,
            Some(json!({"action": "start"})),
        )
        .await;
    let crowd = server
        .ok(
            Method::POST,
            &format!("/api/matches/{id}/crowd"),
            None,
            Some(json!({"name": "Fan"})),
        )
        .await;
    let crowd_token = crowd["token"].as_str().unwrap().to_string();

    // A token of nobody in this match is refused, though anyone may be the organizer here.
    for token in ["not-a-token", KEY] {
        let (status, body) = server
            .act(&id, Some(token), json!({"type": "ruling", "text": "mine"}))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token}: {body}");
    }
    // A seat of another match is nobody in this one.
    let (other, other_tokens) = ready_match(
        &server,
        None,
        json!({"rounds": 3, "round_ms": 500, "model": "test", "model_deadline_ms": 100}),
    )
    .await;
    assert_ne!(other, id);
    let (status, _) = server
        .act(
            &id,
            Some(&other_tokens[0]),
            json!({"type": "chat", "text": "hi"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // With no token at all the request is the organizer's, as the server is open.
    let (status, ruling) = server
        .act(&id, None, json!({"type": "ruling", "text": "Play on"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{ruling}");
    // The match's own seats and spectators act as themselves.
    let (status, chat) = server
        .act(
            &id,
            Some(&tokens[0]),
            json!({"type": "chat", "text": "Good luck"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{chat}");
    let (status, _) = server
        .act(
            &id,
            Some(&crowd_token),
            json!({"type": "ruling", "text": "x"}),
        )
        .await;
    assert!(status.is_client_error(), "a spectator does not rule");
    assert_ne!(status, StatusCode::UNAUTHORIZED);

    // The feed's hello follows the same rule, even when it asks to be the organizer.
    for hello in [
        json!({"type": "hello", "token": "not-a-token"}),
        json!({"type": "hello", "token": "not-a-token", "as": "admin"}),
    ] {
        let mut socket = connect_with(server.addr, &id, hello.clone()).await;
        let message = first_message(&mut socket).await;
        assert_eq!(message["type"], "error", "{hello}: {message}");
        assert_eq!(message["code"], "unauthorized", "{hello}: {message}");
    }
    let mut socket = connect_with(server.addr, &id, json!({"type": "hello", "as": "admin"})).await;
    let message = first_message(&mut socket).await;
    assert_eq!(message["tier"], "admin", "{message}");
    let mut socket = connect(server.addr, &id, Some(&tokens[1])).await;
    assert_eq!(first_message(&mut socket).await["tier"], "seat");

    // The crowd's and the seat's own routes refuse a token they do not know.
    let (status, _) = server
        .call(Method::GET, "/api/crowd/me", Some("not-a-token"), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call(
            Method::PUT,
            "/api/me/entry",
            Some("not-a-token"),
            Some(json!({"kind": "module", "text": "x"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    for match_id in [&id, &other] {
        server
            .ok(
                Method::POST,
                &format!("/api/admin/matches/{match_id}/actions"),
                None,
                Some(json!({"action": "cancel"})),
            )
            .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_while_a_module_stage_is_live_voids_it_and_keeps_what_came_before() {
    let settings = json!({"rounds": 4, "round_ms": 300, "model": "test", "model_deadline_ms": 100});
    let auth = || AdminAuth::new(Some(KEY.into()), "");
    let server = Server::start_with(tempfile::tempdir().unwrap(), None, auth()).await;
    let (id, _) = ready_match(&server, Some(KEY), settings).await;

    // Stage 1 plays out, and media is uploaded, before the restart.
    server.action(&id, "start").await;
    server.wait_for(&id, "intermission").await;
    let video = vec![3u8; 2048];
    let (status, _, _) = server
        .raw(
            Method::PUT,
            &format!("/api/admin/matches/{id}/media/clip.webm"),
            Some(KEY),
            "video/webm",
            video.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, replay_before) = server
        .replay(&format!("/api/matches/{id}/replay"), None)
        .await;
    assert!(replay_before.iter().any(|l| l["msg"]["type"] == "doc"));

    // Stage 2 starts and is still live when the server stops.
    server.action(&id, "lock").await;
    server.action(&id, "start").await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(server.admin(&id).await["phase"], "running");
    // Paused, the old stage's thread writes nothing more, as if the process had stopped.
    server.action(&id, "pause").await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    let restarted = Server::start_with(server.dir, None, auth()).await;
    let view = restarted.admin(&id).await;
    assert_eq!(view["phase"], "locked", "{view}");
    // The voided stage is listed as void, with nothing for anyone.
    let results = view["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{view}");
    assert_eq!(results[0]["voided"], false);
    assert_eq!(results[1]["voided"], true);
    assert_eq!(results[1]["stage"], 1);
    assert!(results[1]["rows"].as_array().unwrap().is_empty());
    let path = restarted.app.hub().slot(&id).unwrap().record.path();
    let frames = botshot_record::read_frames(&path).unwrap();
    let last_ruling = frames
        .iter()
        .rev()
        .find(|f| serde_json::to_value(f.kind).unwrap() == "ruling")
        .unwrap();
    assert_eq!(last_ruling.body_value()["cause"], "restart");
    botshot_record::verify(&path).unwrap();

    // What was written before the restart is still served.
    let (_, replay_after) = restarted
        .replay(&format!("/api/matches/{id}/replay"), None)
        .await;
    assert!(replay_after.len() >= replay_before.len());
    assert_eq!(
        replay_after[..replay_before.len()],
        replay_before[..],
        "the replay before the restart is kept as it was"
    );
    let (status, got, _) = restarted
        .raw(
            Method::GET,
            &format!("/api/matches/{id}/media/clip.webm"),
            None,
            "",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got, video);

    // The organizer starts the stage again, and the match finishes.
    restarted.action(&id, "start").await;
    let done = restarted.wait_for(&id, "finished").await;
    let results = done["module_results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{done}");
    assert_eq!(results[2]["stage"], 1);
    assert_eq!(results[2]["voided"], false);
    assert_eq!(done["standings"].as_array().unwrap().len(), 3);
    botshot_record::verify(&path).unwrap();

    // A restart after the match is over leaves its replay as it was: it still ends on the last
    // board, not on an empty snapshot taken at the restart.
    let (_, replay_done) = restarted
        .replay(&format!("/api/matches/{id}/replay"), None)
        .await;
    let again = Server::start_with(restarted.dir, None, auth()).await;
    let (_, replay_again) = again
        .replay(&format!("/api/matches/{id}/replay"), None)
        .await;
    assert_eq!(replay_again, replay_done);
}
