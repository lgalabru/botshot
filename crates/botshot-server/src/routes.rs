//! The routes in `docs/api.md`.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::{
    Extension, Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{
        ConnectInfo, FromRequestParts, Path, Query, Request, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
};
use botshot_engine::api::{
    ActRequest, ActionRequest, AddSeatKind, AddSeatRequest, AdminAction, AdminSession,
    CreateMatchRequest, CrowdJoinRequest, CrowdJoinResponse, CrowdMe, Entry, EntryRequest,
    ErrorCode, FeedHello, FeedMessage, FeedTier, HelloAs, JoinRequest, JoinResponse,
    MatchAdminView, MatchSummary, Me, MediaInfo, Phase, UpdateMatchRequest,
};
use botshot_engine::util::now_iso;
use botshot_kit::Actor;
use http_body_util::BodyExt;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::App;
use crate::auth::bearer;
use crate::error::{ApiErr, ApiResult};
use crate::feed::{Outgoing, Viewer};
use crate::hub::{MAX_MEDIA_BYTES, Slot};
use crate::page;

/// The largest JSON body accepted. A prompt is at most 4000 bytes, which JSON escaping can at
/// most sextuple.
pub const JSON_LIMIT: usize = 64 * 1024;

/// How long a feed connection has to send its hello.
const HELLO_WAIT: Duration = Duration::from_secs(10);
/// How long a connection the server is closing is kept for the client to close its side.
const CLOSE_WAIT: Duration = Duration::from_secs(3);

/// The service's routes.
///
/// Paths ending in `z` are avoided on purpose: Cloud Run reserves some of them.
pub fn router(app: App) -> Router {
    let api = Router::new()
        .route("/api/status", get(api_status))
        .route("/api/catalog", get(catalog))
        .route("/api/matches", get(public_matches))
        .route("/api/matches/{id}", get(public_match))
        .route("/api/matches/{id}/feed", get(feed))
        .route("/api/join", post(join))
        .route("/api/samples/{name}", get(sample))
        .route("/api/matches/{id}/crowd", post(join_crowd))
        .route("/api/matches/{id}/act", post(act))
        .route("/api/matches/{id}/uploads/{slot}", put(my_upload))
        .route("/api/matches/{id}/replay", get(public_replay))
        .route("/api/matches/{id}/media", get(media_list))
        .route("/api/matches/{id}/media/{name}", get(media_get))
        .route("/api/crowd/me", get(crowd_me))
        .route("/api/me", get(me))
        .route("/api/me/entry", put(my_entry))
        .route(
            "/api/me/entry/files/{slot}",
            put(my_entry_file).delete(my_entry_file_delete),
        )
        .route("/api/admin/session", get(admin_session))
        .route("/api/admin/matches", get(admin_matches).post(create_match))
        .route(
            "/api/admin/matches/{id}",
            get(admin_match).patch(update_match).delete(delete_match),
        )
        .route("/api/admin/matches/{id}/seats", post(add_seat))
        .route(
            "/api/admin/matches/{id}/seats/{seat}",
            axum::routing::delete(remove_seat),
        )
        .route(
            "/api/admin/matches/{id}/seats/{seat}/entry",
            put(seat_entry),
        )
        .route(
            "/api/admin/matches/{id}/seats/{seat}/entry/files/{slot}",
            put(seat_entry_file).delete(seat_entry_file_delete),
        )
        .route(
            "/api/admin/matches/{id}/seats/{seat}/uploads/{slot}",
            put(seat_upload),
        )
        .route("/api/admin/matches/{id}/actions", post(action))
        .route("/api/admin/matches/{id}/record", get(record))
        .route("/api/admin/matches/{id}/replay", get(admin_replay))
        .route("/api/admin/matches/{id}/media/{name}", put(media_put))
        .route("/api", get(api_not_found))
        .route("/api/{*rest}", axum::routing::any(api_not_found));

    let router = Router::new()
        .route("/health", get(health))
        .route("/status", get(status_page))
        .merge(api);
    let router = match app.hub().web_dir.clone() {
        Some(dir) => {
            let index = dir.join("index.html");
            router.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)))
        }
        None => router.route("/", get(status_page)).fallback(not_found),
    };
    router
        .method_not_allowed_fallback(method_not_allowed)
        .with_state(app)
}

// --- Plumbing -------------------------------------------------------------------------------

/// A JSON body, read up to [`JSON_LIMIT`].
struct JsonBody<T>(T);

impl<T: DeserializeOwned, S: Send + Sync> axum::extract::FromRequest<S> for JsonBody<T> {
    type Rejection = ApiErr;

    async fn from_request(request: axum::extract::Request, _: &S) -> Result<Self, ApiErr> {
        let bytes = read_body(request.into_body(), JSON_LIMIT).await?;
        parse_json(&bytes).map(JsonBody)
    }
}

async fn read_body(body: Body, limit: usize) -> ApiResult<Bytes> {
    to_bytes(body, limit).await.map_err(|error| {
        // `to_bytes` reports an over-long body as a length-limit error somewhere in its chain.
        let mut source: Option<&dyn std::error::Error> = Some(&error);
        while let Some(current) = source {
            if current.is::<http_body_util::LengthLimitError>() {
                return ApiErr::too_large(format!("The body is over the limit of {limit} bytes"));
            }
            source = current.source();
        }
        ApiErr::bad_request(format!("The body could not be read: {error}"))
    })
}

fn parse_json<T: DeserializeOwned>(bytes: &[u8]) -> ApiResult<T> {
    serde_json::from_slice(bytes).map_err(|error| {
        ApiErr::bad_request(format!("The body is not what this route takes: {error}"))
    })
}

/// An organizer.
struct Admin(AdminSession);

impl FromRequestParts<App> for Admin {
    type Rejection = ApiErr;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, ApiErr> {
        app.hub()
            .auth
            .recognise(&parts.headers)
            .map(Admin)
            .ok_or_else(|| ApiErr::unauthorized("This needs an organizer"))
    }
}

/// A player, by seat token.
struct Player {
    slot: Arc<Slot>,
    seat_id: String,
}

impl FromRequestParts<App> for Player {
    type Rejection = ApiErr;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, ApiErr> {
        let token = bearer(&parts.headers)
            .ok_or_else(|| ApiErr::unauthorized("This needs a seat token"))?;
        let (slot, seat_id) = app
            .hub()
            .seat_for_token(token)
            .ok_or_else(|| ApiErr::unauthorized("The seat token is not valid"))?;
        Ok(Player { slot, seat_id })
    }
}

fn no_store<T: IntoResponse>(body: T) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], body).into_response()
}

fn admin_view(slot: &Slot) -> Json<MatchAdminView> {
    Json(slot.admin_view(&slot.state()))
}

// --- Public ---------------------------------------------------------------------------------

/// Says only that the process is up and serving.
async fn health() -> &'static str {
    "ok\n"
}

async fn status_page(State(app): State<App>) -> Html<String> {
    Html(page::render(&app.hub().status()))
}

async fn api_status(State(app): State<App>) -> Response {
    no_store(Json(app.hub().status()))
}

async fn catalog(State(app): State<App>) -> Response {
    no_store(Json(app.hub().registry.catalog()))
}

fn summaries(app: &App, include_drafts: bool) -> Vec<MatchSummary> {
    let mut summaries: Vec<MatchSummary> = app
        .hub()
        .slots()
        .iter()
        .map(|slot| slot.summary(&slot.state()))
        .filter(|summary| include_drafts || summary.phase != Phase::Draft)
        .collect();
    // ISO timestamps in UTC sort as text.
    summaries.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
    summaries
}

async fn public_matches(State(app): State<App>) -> Response {
    no_store(Json(summaries(&app, false)))
}

fn public_slot(app: &App, id: &str) -> ApiResult<Arc<Slot>> {
    let slot = app.hub().slot(id)?;
    if slot.state().phase == Phase::Draft {
        return Err(ApiErr::not_found(format!("There is no match {id:?}")));
    }
    Ok(slot)
}

async fn public_match(State(app): State<App>, Path(id): Path<String>) -> ApiResult<Response> {
    let slot = public_slot(&app, &id)?;
    let view = slot.view(&slot.state());
    Ok(no_store(Json(view)))
}

async fn join(
    State(app): State<App>,
    JsonBody(request): JsonBody<JoinRequest>,
) -> ApiResult<Json<JoinResponse>> {
    let slot = app
        .hub()
        .slot_for_code(&request.code)
        .ok_or_else(|| ApiErr::not_found("No match has that join code"))?;
    let registry = app.hub().registry.clone();
    let (seat_id, token) = slot.change(|state| {
        let (seat_id, token, frames) = state.join(&registry, &request.team_name)?;
        Ok(((seat_id, token), frames))
    })?;
    Ok(Json(JoinResponse {
        match_id: slot.id.clone(),
        seat_id,
        token,
    }))
}

async fn sample(State(app): State<App>, Path(name): Path<String>) -> ApiResult<Response> {
    let sample = app
        .hub()
        .registry
        .traders()
        .and_then(|loader| loader.samples().into_iter().find(|s| s.name == name))
        .ok_or_else(|| ApiErr::not_found(format!("There is no sample {name:?}")))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", sample.name),
            ),
        ],
        sample.bytes,
    )
        .into_response())
}

// --- Player ---------------------------------------------------------------------------------

async fn me(player: Player) -> Response {
    let view = player.slot.seat_view(&player.slot.state(), &player.seat_id);
    no_store(Json(Me {
        seat_id: player.seat_id,
        match_view: view,
    }))
}

/// An arena game answers with `Me`; a module game with the seat's `ModuleEntry`.
async fn my_entry(
    State(app): State<App>,
    player: Player,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Response> {
    if player.slot.state().is_module() {
        let entry = write_module_entry(&app, &player.slot, &player.seat_id, body, false).await?;
        return Ok(Json(entry).into_response());
    }
    write_entry(&app, &player.slot, &player.seat_id, &headers, body, false).await?;
    let view = player.slot.seat_view(&player.slot.state(), &player.seat_id);
    Ok(Json(Me {
        seat_id: player.seat_id,
        match_view: view,
    })
    .into_response())
}

/// A module game's entry: `{ kind: "module", text?, options? }` or `{ kind: "house", house_id }`.
async fn write_module_entry(
    app: &App,
    slot: &Arc<Slot>,
    seat_id: &str,
    body: Body,
    by_organizer: bool,
) -> ApiResult<Entry> {
    let bytes = read_body(body, JSON_LIMIT).await?;
    let request: EntryRequest = parse_json(&bytes)?;
    let registry = app.hub().registry.clone();
    app.hub()
        .change_module_entry(slot, seat_id, |state| match &request {
            EntryRequest::Module { text, options } => state.submit_module(
                &registry,
                seat_id,
                text.as_deref(),
                options.as_ref(),
                by_organizer,
            ),
            EntryRequest::House { house_id } => {
                state.submit_module_house(&registry, seat_id, house_id, by_organizer)
            }
            EntryRequest::Prompt { .. } => Err(ApiErr::bad_request(
                "This game's entries are { \"kind\": \"module\" } or { \"kind\": \"house\" }",
            )),
        })
        .await
}

#[derive(Deserialize)]
struct FileQuery {
    #[serde(default)]
    filename: Option<String>,
}

/// Stores one file of a module entry, up to its slot's limit.
async fn write_entry_file(
    app: &App,
    slot: &Arc<Slot>,
    seat_id: &str,
    slot_name: &str,
    filename: Option<&str>,
    body: Body,
    by_organizer: bool,
) -> ApiResult<Entry> {
    let registry = app.hub().registry.clone();
    let file_slot = slot
        .state()
        .file_slot_allowed(&registry, seat_id, slot_name, by_organizer)?;
    let bytes = read_body(body, file_slot.max_bytes as usize).await?;
    if bytes.is_empty() {
        return Err(ApiErr::bad_request("The file is empty"));
    }
    let filename = clean_filename(filename.unwrap_or(""), slot_name);
    let file = app
        .hub()
        .store_entry_file(slot, bytes.to_vec(), slot_name, &filename)
        .await?;
    app.hub()
        .change_module_entry(slot, seat_id, |state| {
            state.set_module_file(&registry, seat_id, slot_name, Some(file), by_organizer)
        })
        .await
}

async fn delete_entry_file(
    app: &App,
    slot: &Arc<Slot>,
    seat_id: &str,
    slot_name: &str,
    by_organizer: bool,
) -> ApiResult<Entry> {
    let registry = app.hub().registry.clone();
    app.hub()
        .change_module_entry(slot, seat_id, |state| {
            state.set_module_file(&registry, seat_id, slot_name, None, by_organizer)
        })
        .await
}

async fn my_entry_file(
    State(app): State<App>,
    player: Player,
    Path(slot_name): Path<String>,
    Query(query): Query<FileQuery>,
    body: Body,
) -> ApiResult<Json<Entry>> {
    let entry = write_entry_file(
        &app,
        &player.slot,
        &player.seat_id,
        &slot_name,
        query.filename.as_deref(),
        body,
        false,
    )
    .await?;
    Ok(Json(entry))
}

async fn my_entry_file_delete(
    State(app): State<App>,
    player: Player,
    Path(slot_name): Path<String>,
) -> ApiResult<Json<Entry>> {
    let entry = delete_entry_file(&app, &player.slot, &player.seat_id, &slot_name, false).await?;
    Ok(Json(entry))
}

/// A filename as shown: its last path part, printable, at most 100 bytes.
fn clean_filename(raw: &str, fallback: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let mut name = String::new();
    for c in base.chars().filter(|c| !c.is_control()) {
        if name.len() + c.len_utf8() > 100 {
            break;
        }
        name.push(c);
    }
    if name.is_empty() {
        fallback.into()
    } else {
        name
    }
}

// --- The crowd and actions ------------------------------------------------------------------

async fn join_crowd(
    State(app): State<App>,
    Path(id): Path<String>,
    headers: HeaderMap,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    JsonBody(request): JsonBody<CrowdJoinRequest>,
) -> ApiResult<Json<CrowdJoinResponse>> {
    let slot = public_slot(&app, &id)?;
    let address = client_address(&headers, peer.map(|Extension(ConnectInfo(addr))| addr));
    let (spectator_id, token, name) = app.hub().join_crowd(&slot, &request.name, address)?;
    Ok(Json(CrowdJoinResponse {
        match_id: slot.id.clone(),
        spectator_id,
        token,
        name,
    }))
}

/// The address a request came from, for a spectator's origin: the last one in
/// `X-Forwarded-For` when a proxy put one there (the hop that proxy saw, which a client cannot
/// choose), else the connection's own. Used only to digest, never stored or logged.
fn client_address(headers: &HeaderMap, peer: Option<SocketAddr>) -> Option<IpAddr> {
    let forwarded = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|part| part.trim().parse::<IpAddr>().ok())
        .next_back();
    forwarded.or(peer.map(|peer| peer.ip()))
}

async fn crowd_me(State(app): State<App>, headers: HeaderMap) -> ApiResult<Response> {
    let token =
        bearer(&headers).ok_or_else(|| ApiErr::unauthorized("This needs a spectator token"))?;
    let (slot, spectator_id) = app
        .hub()
        .spectator_for_token(token)
        .ok_or_else(|| ApiErr::unauthorized("The spectator token is not valid"))?;
    let state = slot.state();
    let name = state
        .spectator(&spectator_id)
        .map(|spectator| spectator.name.clone())
        .unwrap_or_default();
    Ok(no_store(Json(CrowdMe {
        spectator_id,
        name,
        match_view: slot.view(&state),
    })))
}

/// Who sent an action: a seat or a spectator of this match by token, else an organizer.
///
/// A token that is neither of this match's seats or spectators nor the organizer key is refused
/// in every mode, open included: a stale or mistyped token must never act as the organizer. Only
/// a request with no token at all is checked as an organizer's.
fn actor_for(app: &App, slot: &Slot, headers: &HeaderMap) -> ApiResult<Actor> {
    if let Some(token) = bearer(headers) {
        if let Some(seat) = slot.seat_for_token(token) {
            return Ok(Actor::Seat(seat));
        }
        if let Some(spectator) = slot.spectator_for_token(token) {
            return Ok(Actor::Spectator(spectator));
        }
        if app.hub().auth.is_key(token) {
            return Ok(Actor::Organizer);
        }
        return Err(ApiErr::unauthorized(
            "The token is not valid for this match",
        ));
    }
    app.hub()
        .auth
        .recognise(headers)
        .map(|_| Actor::Organizer)
        .ok_or_else(|| {
            ApiErr::unauthorized("This needs a seat or spectator token, or an organizer")
        })
}

async fn act(
    State(app): State<App>,
    Path(id): Path<String>,
    headers: HeaderMap,
    JsonBody(request): JsonBody<ActRequest>,
) -> ApiResult<Response> {
    let slot = app.hub().slot(&id)?;
    let actor = actor_for(&app, &slot, &headers)?;
    let response = app.hub().act(&slot, actor, request.action).await?;
    Ok(no_store(Json(response)))
}

/// A live slot's file, sent while a stage runs: checked against the slot before its body is
/// read, stored by its digest, then answered by the game as an `upload` action.
async fn live_upload(
    app: &App,
    slot: &Arc<Slot>,
    actor: Actor,
    seat_id: &str,
    slot_name: &str,
    filename: Option<&str>,
    body: Body,
) -> ApiResult<Response> {
    let file_slot = app.hub().live_slot(slot, seat_id, slot_name)?;
    let bytes = read_body(body, file_slot.max_bytes as usize).await?;
    if bytes.is_empty() {
        return Err(ApiErr::bad_request("The file is empty"));
    }
    let filename = clean_filename(filename.unwrap_or(""), slot_name);
    let file = app
        .hub()
        .store_entry_file(slot, bytes.to_vec(), slot_name, &filename)
        .await?;
    let response = app.hub().upload(slot, actor, seat_id, file).await?;
    Ok(no_store(Json(response)))
}

async fn my_upload(
    State(app): State<App>,
    Path((id, slot_name)): Path<(String, String)>,
    Query(query): Query<FileQuery>,
    player: Player,
    body: Body,
) -> ApiResult<Response> {
    if player.slot.id != id {
        return Err(ApiErr::unauthorized(
            "The token is not valid for this match",
        ));
    }
    let seat_id = player.seat_id.clone();
    live_upload(
        &app,
        &player.slot,
        Actor::Seat(seat_id.clone()),
        &seat_id,
        &slot_name,
        query.filename.as_deref(),
        body,
    )
    .await
}

async fn seat_upload(
    State(app): State<App>,
    _: Admin,
    Path((id, seat, slot_name)): Path<(String, String, String)>,
    Query(query): Query<FileQuery>,
    body: Body,
) -> ApiResult<Response> {
    let slot = app.hub().slot(&id)?;
    live_upload(
        &app,
        &slot,
        Actor::Organizer,
        &seat,
        &slot_name,
        query.filename.as_deref(),
        body,
    )
    .await
}

// --- Replay and media -----------------------------------------------------------------------

/// `replay.jsonl` at one tier: a header line, then `{ t, msg }` per message.
async fn replay(app: &App, slot: &Slot, tier: FeedTier) -> ApiResult<Response> {
    let path = app.hub().store.replay_path(&slot.id);
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(ApiErr::internal(error)),
    };
    let tier_name = serde_json::to_value(tier).map_err(ApiErr::internal)?;
    // What a game took back (`ctx.redact`) never reaches the public replay again.
    let redacted = if tier == FeedTier::Public {
        redactions(&app.hub().store.record_path(&slot.id))
    } else {
        Vec::new()
    };
    let mut lines: Vec<(u64, Value)> = Vec::new();
    // A line being written right now may be cut off; it is skipped.
    for line in text.lines() {
        let Ok(mut record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if record["tier"] != tier_name {
            continue;
        }
        let wall = record["wall_ms"].as_u64().unwrap_or(0);
        let mut msg = record["msg"].take();
        botshot_kit::doc::redact(&mut msg, &redacted);
        lines.push((wall, msg));
    }
    let first = lines.first().map_or(0, |(wall, _)| *wall);
    let last = lines.last().map_or(0, |(wall, _)| *wall);
    let game = slot.state().game;
    let mut out = serde_json::to_vec(&json!({
        "match_id": slot.id, "game": game, "tier": tier,
        "duration_ms": last.saturating_sub(first), "messages": lines.len(),
    }))
    .map_err(ApiErr::internal)?;
    out.push(b'\n');
    for (wall, msg) in lines {
        let line = json!({"t": wall.saturating_sub(first), "msg": msg});
        out.extend(serde_json::to_vec(&line).map_err(ApiErr::internal)?);
        out.push(b'\n');
    }
    Ok((
        [
            (header::CONTENT_TYPE, "application/x-ndjson"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        out,
    )
        .into_response())
}

/// The texts a match's games redacted, from its record's organizer frames.
fn redactions(record: &std::path::Path) -> Vec<String> {
    let Ok(frames) = botshot_record::read_frames(record) else {
        return Vec::new();
    };
    frames
        .iter()
        .filter(|frame| frame.kind == botshot_record::Kind::Game)
        .map(|frame| frame.body_value())
        .filter(|body| body["kind"] == botshot_kit::doc::REDACTION_KIND)
        .filter_map(|body| body["body"]["text"].as_str().map(str::to_string))
        .collect()
}

async fn public_replay(State(app): State<App>, Path(id): Path<String>) -> ApiResult<Response> {
    let slot = public_slot(&app, &id)?;
    replay(&app, &slot, FeedTier::Public).await
}

async fn admin_replay(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let slot = app.hub().slot(&id)?;
    replay(&app, &slot, FeedTier::Admin).await
}

/// The content type a stored file is served with, from its name's extension. Names are
/// letters, digits, `.`, `_` and `-`, at most 100 bytes, with one of the extensions below.
fn media_type(name: &str) -> ApiResult<&'static str> {
    let valid = !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !valid {
        return Err(ApiErr::bad_request(
            "A media name is 1 to 100 letters, digits, '.', '_' or '-', not starting with '.'",
        ));
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("webm") => Ok("video/webm"),
        Some("mp4") => Ok("video/mp4"),
        Some("png") => Ok("image/png"),
        Some("jpg" | "jpeg") => Ok("image/jpeg"),
        Some("json") => Ok("application/json"),
        Some("jsonl" | "ndjson") => Ok("application/x-ndjson"),
        Some("txt" | "log" | "md") => Ok("text/plain; charset=utf-8"),
        Some("html") => Ok("text/html; charset=utf-8"),
        _ => Err(ApiErr::bad_request(
            "Media must be .webm, .mp4, .png, .jpg, .jpeg, .json, .jsonl, .ndjson, .txt, .log, .md or .html",
        )),
    }
}

async fn media_list(State(app): State<App>, Path(id): Path<String>) -> ApiResult<Response> {
    let slot = public_slot(&app, &id)?;
    let media = slot.state().media.clone();
    Ok(no_store(Json(media)))
}

async fn media_get(
    State(app): State<App>,
    Path((id, name)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let slot = public_slot(&app, &id)?;
    let info = slot
        .state()
        .media
        .iter()
        .find(|media| media.name == name)
        .cloned()
        .ok_or_else(|| ApiErr::not_found(format!("There is no media {name:?}")))?;
    let path = app.hub().media_path(&slot.id, &info.name);
    // Cloud Run refuses a response over 32 MiB that states its length, and recordings are
    // larger. A range request is answered with at most MEDIA_CHUNK bytes from its start, which
    // a video player follows with the next range; a whole-file request is streamed without a
    // length, which the proxy passes through in chunks.
    let mut request = request;
    let ranged = match request.headers().get(header::RANGE) {
        Some(value) => {
            if let Some(capped) = value.to_str().ok().and_then(capped_range) {
                request.headers_mut().insert(header::RANGE, capped);
            }
            true
        }
        None => false,
    };
    // ServeFile streams the file and answers range requests, which video players use.
    let mut response = ServeFile::new(path)
        .try_call(request)
        .await
        .map_err(ApiErr::internal)?
        .map(Body::new);
    if response.status().is_success()
        && let Ok(value) = HeaderValue::from_str(&info.content_type)
    {
        response.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    if !ranged && response.status() == StatusCode::OK && info.bytes > MEDIA_CHUNK {
        response.headers_mut().remove(header::CONTENT_LENGTH);
    }
    Ok(response)
}

/// The most bytes one range response carries; well under Cloud Run's 32 MiB response limit.
const MEDIA_CHUNK: u64 = 8 << 20;

/// A single `bytes=start-[end]` range that asks for more than [`MEDIA_CHUNK`], cut to that many
/// bytes from its start. `None` leaves the header as it is: a small range, a suffix range
/// (`bytes=-n`), several ranges, or one this does not understand.
fn capped_range(value: &str) -> Option<HeaderValue> {
    let spec = value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let limit = start.checked_add(MEDIA_CHUNK - 1)?;
    let end = match end.trim() {
        "" => u64::MAX,
        end => end.parse().ok()?,
    };
    if end <= limit {
        return None;
    }
    HeaderValue::from_str(&format!("bytes={start}-{limit}")).ok()
}

async fn media_put(
    State(app): State<App>,
    _: Admin,
    Path((id, name)): Path<(String, String)>,
    body: Body,
) -> ApiResult<Json<MediaInfo>> {
    let slot = app.hub().slot(&id)?;
    let content_type = media_type(&name)?;
    let dir = app.hub().store.media_dir(&slot.id);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(ApiErr::internal)?;
    let temporary = dir.join(format!(".{name}.upload"));
    let mut file = tokio::fs::File::create(&temporary)
        .await
        .map_err(ApiErr::internal)?;
    // Streamed to disk, so a video never has to fit in memory.
    let mut body = body;
    let mut size: u64 = 0;
    let mut hasher = Sha256::new();
    let outcome: ApiResult<()> = async {
        while let Some(frame) = body.frame().await {
            let frame = frame
                .map_err(|error| ApiErr::bad_request(format!("The upload failed: {error}")))?;
            let Ok(data) = frame.into_data() else {
                continue;
            };
            size += data.len() as u64;
            if size > MAX_MEDIA_BYTES {
                return Err(ApiErr::too_large(format!(
                    "A media file is at most {} MB",
                    MAX_MEDIA_BYTES / (1024 * 1024)
                )));
            }
            hasher.update(&data);
            file.write_all(&data).await.map_err(ApiErr::internal)?;
        }
        file.sync_all().await.map_err(ApiErr::internal)?;
        Ok(())
    }
    .await;
    if let Err(error) = outcome {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(error);
    }
    if size == 0 {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(ApiErr::bad_request("The file is empty"));
    }
    tokio::fs::rename(&temporary, dir.join(&name))
        .await
        .map_err(ApiErr::internal)?;
    let digest = hex::encode(hasher.finalize());
    let info = MediaInfo {
        name,
        bytes: size,
        content_type: content_type.into(),
        uploaded_at: now_iso(),
    };
    app.hub().media_stored(&slot, info.clone(), &digest)?;
    Ok(Json(info))
}

/// A prompt or built-in trader as JSON, or a model file as the raw body.
async fn write_entry(
    app: &App,
    slot: &Arc<Slot>,
    seat_id: &str,
    headers: &HeaderMap,
    body: Body,
    by_organizer: bool,
) -> ApiResult<()> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let registry = app.hub().registry.clone();
    if content_type.starts_with("application/octet-stream") {
        let limit = registry
            .traders()
            .map(|loader| loader.max_model_bytes() as usize)
            .ok_or_else(|| {
                ApiErr::unavailable("Uploaded models are not supported by this build")
            })?;
        let filename = model_filename(headers);
        let bytes = read_body(body, limit).await?;
        if bytes.is_empty() {
            return Err(ApiErr::bad_request("The model file is empty"));
        }
        return app
            .hub()
            .upload_model(slot, seat_id, &filename, bytes.to_vec(), by_organizer)
            .await;
    }
    let bytes = read_body(body, JSON_LIMIT).await?;
    let request: EntryRequest = parse_json(&bytes)?;
    slot.change(|state| {
        let frames = match &request {
            EntryRequest::Prompt { text } => {
                state.submit_prompt(&registry, seat_id, text, by_organizer)?
            }
            EntryRequest::House { house_id } => {
                state.submit_house(&registry, seat_id, house_id, by_organizer)?
            }
            EntryRequest::Module { .. } => {
                return Err(ApiErr::bad_request("Module entries are for module games"));
            }
        };
        Ok(((), frames))
    })
}

/// The name a model was uploaded under: the last path part of `X-Filename`, printable, at most
/// 100 bytes.
fn model_filename(headers: &HeaderMap) -> String {
    let raw = headers
        .get("x-filename")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let mut name = String::new();
    for c in base.chars().filter(|c| !c.is_control()) {
        if name.len() + c.len_utf8() > 100 {
            break;
        }
        name.push(c);
    }
    if name.is_empty() {
        "model.onnx".into()
    } else {
        name
    }
}

// --- Organizer ------------------------------------------------------------------------------

async fn admin_session(Admin(session): Admin) -> Response {
    no_store(Json(session))
}

async fn admin_matches(State(app): State<App>, _: Admin) -> Response {
    no_store(Json(summaries(&app, true)))
}

async fn create_match(
    State(app): State<App>,
    _: Admin,
    JsonBody(request): JsonBody<CreateMatchRequest>,
) -> ApiResult<Json<MatchAdminView>> {
    let slot = app.hub().create_match(
        &request.name,
        request.game,
        &request.settings,
        &request.tags,
    )?;
    Ok(admin_view(&slot))
}

async fn admin_match(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let slot = app.hub().slot(&id)?;
    Ok(no_store(admin_view(&slot)))
}

async fn update_match(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    JsonBody(request): JsonBody<UpdateMatchRequest>,
) -> ApiResult<Json<MatchAdminView>> {
    let slot = app.hub().slot(&id)?;
    let registry = app.hub().registry.clone();
    slot.change(|state| {
        let frames = state.update(
            &registry,
            request.name.as_deref(),
            request.settings.as_ref(),
        )?;
        Ok(((), frames))
    })?;
    Ok(admin_view(&slot))
}

async fn delete_match(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    app.hub().delete_match(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_seat(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    JsonBody(request): JsonBody<AddSeatRequest>,
) -> ApiResult<Json<MatchAdminView>> {
    let slot = app.hub().slot(&id)?;
    let registry = app.hub().registry.clone();
    let house = match (request.kind, request.house_id.as_deref()) {
        (AddSeatKind::Player, None) => None,
        (AddSeatKind::Player, Some(_)) => {
            return Err(ApiErr::bad_request("A player seat takes no house_id"));
        }
        (AddSeatKind::House, Some(id)) => Some(id),
        (AddSeatKind::House, None) => {
            return Err(ApiErr::bad_request(
                "A built-in trader's seat needs a house_id",
            ));
        }
    };
    let seat_id = slot.change(|state| {
        let (seat_id, frames) = state.add_seat(&registry, &request.name, house)?;
        Ok((seat_id, frames))
    })?;
    // A module game's built-in entry is checked like any other.
    if house.is_some() && slot.state().is_module() {
        app.hub().check_module_entry(&slot, &seat_id).await?;
    }
    Ok(admin_view(&slot))
}

async fn remove_seat(
    State(app): State<App>,
    _: Admin,
    Path((id, seat)): Path<(String, String)>,
) -> ApiResult<Json<MatchAdminView>> {
    let slot = app.hub().slot(&id)?;
    slot.change(|state| Ok(((), state.remove_seat(&seat)?)))?;
    Ok(admin_view(&slot))
}

/// An arena game answers with the match; a module game with the seat's `ModuleEntry`.
async fn seat_entry(
    State(app): State<App>,
    _: Admin,
    Path((id, seat)): Path<(String, String)>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Response> {
    let slot = app.hub().slot(&id)?;
    if slot.state().is_module() {
        let entry = write_module_entry(&app, &slot, &seat, body, true).await?;
        return Ok(Json(entry).into_response());
    }
    write_entry(&app, &slot, &seat, &headers, body, true).await?;
    Ok(admin_view(&slot).into_response())
}

async fn seat_entry_file(
    State(app): State<App>,
    _: Admin,
    Path((id, seat, slot_name)): Path<(String, String, String)>,
    Query(query): Query<FileQuery>,
    body: Body,
) -> ApiResult<Json<Entry>> {
    let slot = app.hub().slot(&id)?;
    let entry = write_entry_file(
        &app,
        &slot,
        &seat,
        &slot_name,
        query.filename.as_deref(),
        body,
        true,
    )
    .await?;
    Ok(Json(entry))
}

async fn seat_entry_file_delete(
    State(app): State<App>,
    _: Admin,
    Path((id, seat, slot_name)): Path<(String, String, String)>,
) -> ApiResult<Json<Entry>> {
    let slot = app.hub().slot(&id)?;
    let entry = delete_entry_file(&app, &slot, &seat, &slot_name, true).await?;
    Ok(Json(entry))
}

async fn action(
    State(app): State<App>,
    _: Admin,
    Path(id): Path<String>,
    JsonBody(request): JsonBody<ActionRequest>,
) -> ApiResult<Json<MatchAdminView>> {
    let hub = app.hub();
    let slot = hub.slot(&id)?;
    match request.action {
        AdminAction::OpenRegistration => {
            slot.change(|state| Ok(((), state.open_registration()?)))?
        }
        AdminAction::Lock => hub.lock_stage(&slot).await?,
        AdminAction::Unlock => slot.change(|state| Ok(((), state.unlock()?)))?,
        AdminAction::Start => hub.start_stage(&slot)?,
        AdminAction::Pause => hub.pause(&slot)?,
        AdminAction::Resume => hub.resume(&slot)?,
        AdminAction::CancelStage => hub.cancel(&slot, false)?,
        AdminAction::Cancel => hub.cancel(&slot, true)?,
    }
    Ok(admin_view(&slot))
}

async fn record(State(app): State<App>, _: Admin, Path(id): Path<String>) -> ApiResult<Response> {
    let slot = app.hub().slot(&id)?;
    let path = slot.record.path();
    let mut bytes = tokio::fs::read(&path).await.map_err(ApiErr::internal)?;
    // A frame being appended right now may be half written; the download ends at the last
    // whole one.
    let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    bytes.truncate(whole);
    Ok((
        [
            (header::CONTENT_TYPE, "application/x-ndjson".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"botshot-{id}.jsonl\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn api_not_found() -> ApiErr {
    ApiErr::not_found("There is no such API route")
}

async fn method_not_allowed() -> ApiErr {
    ApiErr::new(
        ErrorCode::BadRequest,
        "This route does not take that method",
    )
}

async fn not_found() -> (StatusCode, &'static str) {
    (StatusCode::NOT_FOUND, "not found\n")
}

// --- The feed -------------------------------------------------------------------------------

async fn feed(
    State(app): State<App>,
    Path(id): Path<String>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    let slot = app.hub().slot(&id)?;
    // Behind Google's sign-in proxy the organizer's identity arrives on the upgrade request; a
    // key arrives in the hello instead, since browsers cannot set headers on a WebSocket.
    let identified = app.hub().auth.admin_without_key(&headers);
    Ok(upgrade
        .max_message_size(16 * 1024)
        .on_upgrade(move |socket| serve_feed(app, slot, identified, socket)))
}

async fn send(socket: &mut WebSocket, message: &FeedMessage) -> bool {
    match serde_json::to_string(message) {
        Ok(text) => socket.send(Message::Text(text.into())).await.is_ok(),
        Err(_) => false,
    }
}

async fn refuse(mut socket: WebSocket, code: ErrorCode, message: &str) {
    let _ = send(
        &mut socket,
        &FeedMessage::Error {
            code,
            message: message.into(),
        },
    )
    .await;
    close(socket).await;
}

/// Ends a connection so that what was just sent arrives. The close is sent, and the socket is
/// kept until the client closes its side or a few seconds pass. A socket dropped straight after
/// a send can lose that message on the way through a proxy: Google's sign-in proxy delivered a
/// bare disconnect in place of the error.
async fn close(mut socket: WebSocket) {
    let _ = socket.send(Message::Close(None)).await;
    let _ = tokio::time::timeout(CLOSE_WAIT, async {
        while let Some(Ok(message)) = socket.recv().await {
            if matches!(message, Message::Close(_)) {
                break;
            }
        }
    })
    .await;
}

/// Who the hello says the connection is, if the server agrees.
fn viewer_for(
    app: &App,
    slot: &Slot,
    hello: &FeedHello,
    identified: bool,
) -> Result<Viewer, (ErrorCode, String)> {
    let token = hello.token.as_deref().filter(|token| !token.is_empty());
    // The organizer key is a credential on its own: a hello carrying it is an organizer's,
    // with or without `as`. `as: "admin"` is for organizers the server knows another way.
    let keyed = token.is_some_and(|token| app.hub().auth.is_key(token));
    // As on `act`: a token that is not the key and matches no seat or spectator of this match
    // is refused, even when the hello asks to be the organizer on an open server.
    if let Some(token) = token
        && !keyed
        && slot.seat_for_token(token).is_none()
        && slot.spectator_for_token(token).is_none()
    {
        return Err((
            ErrorCode::Unauthorized,
            "The token is not valid for this match".into(),
        ));
    }
    if keyed || hello.as_ == Some(HelloAs::Admin) {
        let is_admin = keyed || identified;
        return if is_admin {
            Ok(Viewer::Admin)
        } else {
            Err((ErrorCode::Unauthorized, "This needs an organizer".into()))
        };
    }
    let viewer = match token {
        None => Viewer::Public,
        Some(token) => match (slot.seat_for_token(token), slot.spectator_for_token(token)) {
            (Some(seat), _) => Viewer::Seat(seat),
            (None, Some(spectator)) => Viewer::Spectator(spectator),
            (None, None) => unreachable!("an unknown token was refused above"),
        },
    };
    if viewer == Viewer::Public && slot.state().phase == Phase::Draft {
        return Err((
            ErrorCode::NotFound,
            format!("There is no match {:?}", slot.id),
        ));
    }
    Ok(viewer)
}

async fn serve_feed(app: App, slot: Arc<Slot>, identified: bool, mut socket: WebSocket) {
    let hello = match tokio::time::timeout(HELLO_WAIT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<FeedHello>(&text),
        Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) => return,
        Ok(Some(Ok(_))) => {
            return refuse(
                socket,
                ErrorCode::BadRequest,
                "The first message must be a hello, as text",
            )
            .await;
        }
        Err(_) => return refuse(socket, ErrorCode::BadRequest, "No hello arrived in time").await,
    };
    let hello = match hello {
        Ok(hello) => hello,
        Err(error) => {
            return refuse(
                socket,
                ErrorCode::BadRequest,
                &format!("The hello is not valid: {error}"),
            )
            .await;
        }
    };
    let viewer = match viewer_for(&app, &slot, &hello, identified) {
        Ok(viewer) => viewer,
        Err((code, message)) => return refuse(socket, code, &message).await,
    };
    let mut subscription = slot.subscribe();
    let mut seq = 0u64;
    loop {
        tokio::select! {
            outgoing = subscription.rx.recv() => {
                if subscription.behind.load(Ordering::Acquire) {
                    return refuse(socket, ErrorCode::Unavailable, "This connection fell behind the feed; reconnect for a fresh snapshot").await;
                }
                let Some(outgoing) = outgoing else {
                    return close(socket).await;
                };
                // A change that holds nothing for this viewer is not sent and takes no number.
                let Some(message) = viewer.message(&outgoing, seq + 1) else {
                    continue;
                };
                seq += 1;
                if !send(&mut socket, &message).await {
                    return;
                }
                if matches!(*outgoing, Outgoing::Closed(_)) {
                    return close(socket).await;
                }
            }
            incoming = socket.recv() => match incoming {
                // Clients have nothing more to say after the hello; anything else is ignored.
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {}
            }
        }
    }
}

#[cfg(test)]
mod origin_tests {
    use super::*;

    #[test]
    fn the_address_is_the_last_forwarded_hop_or_the_peer() {
        let peer: SocketAddr = "192.0.2.1:4000".parse().unwrap();
        let mut headers = HeaderMap::new();
        assert_eq!(
            client_address(&headers, Some(peer)),
            Some("192.0.2.1".parse().unwrap())
        );
        assert_eq!(client_address(&headers, None), None);
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("203.0.113.7, 198.51.100.9"),
        );
        assert_eq!(
            client_address(&headers, Some(peer)),
            Some("198.51.100.9".parse().unwrap())
        );
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("not an address"),
        );
        assert_eq!(
            client_address(&headers, Some(peer)),
            Some("192.0.2.1".parse().unwrap())
        );
    }
}

#[cfg(test)]
mod media_range_tests {
    use super::{MEDIA_CHUNK, capped_range};

    #[test]
    fn a_large_or_open_range_is_cut_to_one_chunk_from_its_start() {
        let end = MEDIA_CHUNK - 1;
        assert_eq!(
            capped_range("bytes=0-").unwrap(),
            format!("bytes=0-{end}").as_str()
        );
        assert_eq!(
            capped_range("bytes=100-999999999").unwrap(),
            format!("bytes=100-{}", 100 + end).as_str()
        );
    }

    #[test]
    fn small_suffix_and_multiple_ranges_are_left_alone() {
        assert!(capped_range("bytes=0-1023").is_none());
        assert!(capped_range(&format!("bytes=0-{}", MEDIA_CHUNK - 1)).is_none());
        assert!(capped_range("bytes=-500").is_none());
        assert!(capped_range("bytes=0-10,20-30").is_none());
        assert!(capped_range("items=0-").is_none());
    }
}
