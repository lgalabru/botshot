//! The routes in `docs/api.md`.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::{
    Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{
        FromRequestParts, Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
};
use botshot_engine::api::{
    ActionRequest, AddSeatKind, AddSeatRequest, AdminAction, AdminSession, CreateMatchRequest,
    EntryRequest, ErrorCode, FeedHello, FeedMessage, HelloAs, JoinRequest, JoinResponse,
    MatchAdminView, MatchSummary, Me, Phase, UpdateMatchRequest,
};
use serde::de::DeserializeOwned;
use tower_http::services::{ServeDir, ServeFile};

use crate::App;
use crate::auth::bearer;
use crate::error::{ApiErr, ApiResult};
use crate::feed::{Outgoing, Viewer};
use crate::hub::Slot;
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
        .route("/api/me", get(me))
        .route("/api/me/entry", put(my_entry))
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
        .route("/api/admin/matches/{id}/actions", post(action))
        .route("/api/admin/matches/{id}/record", get(record))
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
        .map(|slot| slot.state().summary(&app.hub().registry))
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
    let view = player.slot.view(&player.slot.state());
    no_store(Json(Me {
        seat_id: player.seat_id,
        match_view: view,
    }))
}

async fn my_entry(
    State(app): State<App>,
    player: Player,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<Me>> {
    write_entry(&app, &player.slot, &player.seat_id, &headers, body, false).await?;
    let view = player.slot.view(&player.slot.state());
    Ok(Json(Me {
        seat_id: player.seat_id,
        match_view: view,
    }))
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
    let slot = app
        .hub()
        .create_match(&request.name, request.game, &request.settings)?;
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
    slot.change(|state| {
        let (_, frames) = state.add_seat(&registry, &request.name, house)?;
        Ok(((), frames))
    })?;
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

async fn seat_entry(
    State(app): State<App>,
    _: Admin,
    Path((id, seat)): Path<(String, String)>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<MatchAdminView>> {
    let slot = app.hub().slot(&id)?;
    write_entry(&app, &slot, &seat, &headers, body, true).await?;
    Ok(admin_view(&slot))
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
        Some(token) => match slot.seat_for_token(token) {
            Some(seat) => Viewer::Seat(seat),
            None => {
                return Err((
                    ErrorCode::Unauthorized,
                    "The seat token is not valid for this match".into(),
                ));
            }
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
                seq += 1;
                if !send(&mut socket, &viewer.message(&outgoing, seq)).await {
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
