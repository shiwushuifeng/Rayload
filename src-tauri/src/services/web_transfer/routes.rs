//! Axum routes and security middleware for Web file transfer.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use axum::{
    body::Body,
    extract::{ConnectInfo, Path as UrlPath, State},
    http::{
        header::{
            CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HOST, ORIGIN, RANGE,
            REFERRER_POLICY, SET_COOKIE, X_CONTENT_TYPE_OPTIONS,
        },
        HeaderMap, HeaderValue, Request, StatusCode,
    },
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post, put},
    Extension, Json, Router,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use super::{
    finalize_unique_no_replace, validate_transfer_filename, ActiveUpload, WebFileView,
    WebTransferState, DISK_FREE_BUFFER_BYTES,
};
use crate::api_server::stream_file;
use crate::commands::fs::disk_free_space;

const SESSION_COOKIE_NAME: &str = "rayload_web_session";
const INDEX_HTML: &str = include_str!("assets/index.html");
const APP_JS: &str = include_str!("assets/app.js");
const STYLE_CSS: &str = include_str!("assets/style.css");

pub fn router(state: Arc<WebTransferState>) -> Router {
    let static_routes = Router::new()
        .route("/transfer", get(|| async { Redirect::temporary("/transfer/") }))
        .route("/transfer/", get(serve_index))
        .route("/transfer/app.js", get(serve_js))
        .route("/transfer/style.css", get(serve_css));

    let api_routes = Router::new()
        .route("/api/v1/web/session", post(create_session).delete(delete_session))
        .route("/api/v1/web/files", get(list_files))
        .route("/api/v1/web/files/{id}", get(download_file))
        .route("/api/v1/web/uploads", post(create_upload))
        .route("/api/v1/web/uploads/{id}", put(append_upload).delete(cancel_upload))
        .route("/api/v1/web/uploads/{id}/complete", post(complete_upload));

    Router::new()
        .merge(static_routes)
        .merge(api_routes)
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            require_web_enabled,
        ))
        .with_state(state)
}

async fn require_web_enabled(
    State(state): State<Arc<WebTransferState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if !state.is_enabled() {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(request).await
}

fn static_response(content_type: &'static str, body: &'static str) -> Response {
    let mut response = (StatusCode::OK, body).into_response();
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self'; frame-ancestors 'none'"),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    response
}

async fn serve_index() -> Response {
    static_response("text/html; charset=utf-8", INDEX_HTML)
}

async fn serve_js() -> Response {
    static_response("application/javascript; charset=utf-8", APP_JS)
}

async fn serve_css() -> Response {
    static_response("text/css; charset=utf-8", STYLE_CSS)
}

fn json_error(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}

fn check_mutation_headers(headers: &HeaderMap) -> Result<(), Response> {
    let marker = headers
        .get("x-rayload-web")
        .and_then(|value| value.to_str().ok());
    if marker != Some("1") {
        return Err(json_error(StatusCode::FORBIDDEN, "missing X-Rayload-Web header"));
    }
    if let Some(site) = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok())
    {
        if !matches!(site, "same-origin" | "none") {
            return Err(json_error(StatusCode::FORBIDDEN, "cross-site request rejected"));
        }
    }
    if let Some(origin) = headers.get(ORIGIN).and_then(|value| value.to_str().ok()) {
        let parsed = url::Url::parse(origin)
            .map_err(|_| json_error(StatusCode::FORBIDDEN, "invalid origin"))?;
        let origin_host = parsed
            .host_str()
            .ok_or_else(|| json_error(StatusCode::FORBIDDEN, "invalid origin"))?;
        let expected_authority = headers
            .get(HOST)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        if !expected_authority.is_empty() {
            let origin_authority = match parsed.port() {
                Some(port) => format!("{origin_host}:{port}"),
                None => origin_host.to_string(),
            };
            if !origin_authority.eq_ignore_ascii_case(expected_authority) {
                return Err(json_error(StatusCode::FORBIDDEN, "origin mismatch"));
            }
        }
    }
    Ok(())
}

fn extract_session_token(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for pair in raw.split(';') {
            let Some((name, val)) = pair.trim().split_once('=') else {
                continue;
            };
            if name.trim() == SESSION_COOKIE_NAME {
                let token = val.trim();
                if !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

fn require_valid_session(state: &WebTransferState, headers: &HeaderMap) -> Result<String, Response> {
    let Some(token) = extract_session_token(headers) else {
        return Err(json_error(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    state
        .validate_session(&token)
        .ok_or_else(|| json_error(StatusCode::UNAUTHORIZED, "session expired or invalid"))
}

fn client_ip(connect_info: Option<ConnectInfo<SocketAddr>>) -> IpAddr {
    connect_info
        .map(|info| info.0.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

#[derive(Debug, Deserialize)]
struct CreateSessionRequest {
    code: String,
}

async fn create_session(
    State(state): State<Arc<WebTransferState>>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(payload): Json<CreateSessionRequest>,
) -> Response {
    if let Err(resp) = check_mutation_headers(&headers) {
        return resp;
    }
    let ip = client_ip(connect_info.map(|Extension(peer)| peer));
    if state.check_rate_limited(ip) {
        return json_error(
            StatusCode::TOO_MANY_REQUESTS,
            "too many failed attempts, try again later",
        );
    }
    let Some(token) = state.redeem_pairing_code(&payload.code) else {
        state.record_auth_failure(ip);
        return json_error(StatusCode::UNAUTHORIZED, "invalid or expired pairing code");
    };
    state.reset_rate_limit(ip);
    let mut response = (StatusCode::OK, Json(serde_json::json!({ "status": "ok" }))).into_response();
    if let Ok(cookie) = HeaderValue::from_str(&format!(
        "{SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/"
    )) {
        response.headers_mut().insert(SET_COOKIE, cookie);
    }
    response
}

async fn delete_session(
    State(state): State<Arc<WebTransferState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = check_mutation_headers(&headers) {
        return resp;
    }
    if let Err(resp) = require_valid_session(&state, &headers) {
        return resp;
    }
    if let Some(token) = extract_session_token(&headers) {
        state.remove_session(&token);
    }
    let mut response =
        (StatusCode::OK, Json(serde_json::json!({ "status": "signed_out" }))).into_response();
    response.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_static(
            "rayload_web_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0",
        ),
    );
    response
}

#[derive(Serialize)]
struct FilesResponse {
    files: Vec<WebFileView>,
}

async fn list_files(State(state): State<Arc<WebTransferState>>, headers: HeaderMap) -> Response {
    if let Err(resp) = require_valid_session(&state, &headers) {
        return resp;
    }
    let files: Vec<WebFileView> = state
        .list_files()
        .await
        .into_iter()
        .map(|entry| entry.view())
        .collect();
    (StatusCode::OK, Json(FilesResponse { files })).into_response()
}

async fn download_file(
    State(state): State<Arc<WebTransferState>>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_valid_session(&state, &headers) {
        return resp;
    }
    if state.lookup_file(&id).is_none() {
        let _ = state.list_files().await;
    }
    let Some((path, filename, size)) = state.resolve_contained_file(&id) else {
        return json_error(StatusCode::NOT_FOUND, "file not found");
    };
    let range = headers.get(RANGE).and_then(|value| value.to_str().ok());
    stream_file(&path, &filename, size, range).await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateUploadRequest {
    name: String,
    total_size: u64,
}

async fn create_upload(
    State(state): State<Arc<WebTransferState>>,
    headers: HeaderMap,
    Json(payload): Json<CreateUploadRequest>,
) -> Response {
    if let Err(resp) = check_mutation_headers(&headers) {
        return resp;
    }
    if let Err(resp) = require_valid_session(&state, &headers) {
        return resp;
    }
    let name = match validate_transfer_filename(&payload.name) {
        Ok(name) => name,
        Err(message) => return json_error(StatusCode::BAD_REQUEST, &message),
    };
    let receive_dir = state.receive_dir();
    let temp_dir = state.temp_dir();
    if let Err(error) = tokio::fs::create_dir_all(&temp_dir).await {
        return json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("cannot prepare transfer directory: {error}"),
        );
    }
    if let Some(free) = disk_free_space(receive_dir.to_string_lossy().to_string()) {
        let required = payload.total_size.saturating_add(DISK_FREE_BUFFER_BYTES);
        if free < required {
            return json_error(StatusCode::INSUFFICIENT_STORAGE, "insufficient disk space");
        }
    }

    let id = uuid::Uuid::new_v4().to_string();
    let temp_path = temp_dir.join(format!("{id}.part"));
    if let Err(error) = tokio::fs::File::create(&temp_path).await {
        return json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("cannot create temporary file: {error}"),
        );
    }

    state
        .uploads
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(
            id.clone(),
            ActiveUpload {
                id: id.clone(),
                name,
                temp_path,
                total_size: payload.total_size,
                received_bytes: 0,
                created_at: Instant::now(),
                writing: false,
            },
        );
    state.emit_updated(true);
    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": id, "offset": 0u64 })),
    )
        .into_response()
}

async fn append_upload(
    State(state): State<Arc<WebTransferState>>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if let Err(resp) = check_mutation_headers(&headers) {
        return resp;
    }
    if let Err(resp) = require_valid_session(&state, &headers) {
        return resp;
    }
    let Some(offset) = headers
        .get("x-offset")
        .and_then(|value| value.to_str().ok())
        .and_then(|raw| raw.parse::<u64>().ok())
    else {
        return json_error(StatusCode::BAD_REQUEST, "missing or invalid X-Offset header");
    };

    let (temp_path, total_size, current_received) = {
        let mut guard = state
            .uploads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(entry) = guard.get_mut(&id) else {
            return json_error(StatusCode::NOT_FOUND, "upload not found");
        };
        if entry.writing {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "upload chunk already in progress",
                    "offset": entry.received_bytes
                })),
            )
                .into_response();
        }
        if offset != entry.received_bytes {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "offset mismatch",
                    "offset": entry.received_bytes
                })),
            )
                .into_response();
        }
        if let Some(content_len) = headers
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|raw| raw.parse::<u64>().ok())
        {
            if entry.received_bytes.saturating_add(content_len) > entry.total_size {
                return json_error(StatusCode::BAD_REQUEST, "chunk exceeds declared totalSize");
            }
        }
        entry.writing = true;
        (entry.temp_path.clone(), entry.total_size, entry.received_bytes)
    };

    let write_result = stream_chunk_to_file(
        &state,
        &id,
        &temp_path,
        current_received,
        total_size,
        body,
    )
    .await;

    let mut guard = state
        .uploads
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(entry) = guard.get_mut(&id) {
        entry.writing = false;
        match write_result {
            Ok(new_offset) => {
                entry.received_bytes = new_offset;
                drop(guard);
                state.emit_updated(false);
                (StatusCode::OK, Json(serde_json::json!({ "offset": new_offset }))).into_response()
            }
            Err((status, message)) => json_error(status, &message),
        }
    } else {
        json_error(StatusCode::NOT_FOUND, "upload cancelled")
    }
}

async fn stream_chunk_to_file(
    state: &WebTransferState,
    upload_id: &str,
    temp_path: &std::path::Path,
    start_offset: u64,
    total_size: u64,
    body: Body,
) -> Result<u64, (StatusCode, String)> {
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(temp_path)
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("cannot open temp file: {error}"),
            )
        })?;
    file.seek(std::io::SeekFrom::Start(start_offset))
        .await
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("cannot seek temp file: {error}"),
            )
        })?;

    let mut written = 0u64;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("upload stream failed: {error}"),
            )
        })?;
        let next_total = start_offset.saturating_add(written).saturating_add(bytes.len() as u64);
        if next_total > total_size {
            return Err((
                StatusCode::BAD_REQUEST,
                "uploaded bytes exceed declared totalSize".into(),
            ));
        }
        file.write_all(&bytes).await.map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("disk write failed: {error}"),
            )
        })?;
        written += bytes.len() as u64;
        if let Some(entry) = state
            .uploads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(upload_id)
        {
            entry.received_bytes = start_offset + written;
        }
        state.emit_updated(false);
    }
    file.flush().await.map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("disk flush failed: {error}"),
        )
    })?;
    Ok(start_offset + written)
}

async fn complete_upload(
    State(state): State<Arc<WebTransferState>>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = check_mutation_headers(&headers) {
        return resp;
    }
    if let Err(resp) = require_valid_session(&state, &headers) {
        return resp;
    }

    let (entry_name, entry_temp_path, entry_total_size) = {
        let mut guard = state
            .uploads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(existing) = guard.get_mut(&id) else {
            return json_error(StatusCode::NOT_FOUND, "upload not found");
        };
        if existing.writing {
            return json_error(StatusCode::CONFLICT, "upload chunk still writing");
        }
        if existing.received_bytes != existing.total_size {
            return json_error(
                StatusCode::BAD_REQUEST,
                "uploaded size does not match declared totalSize",
            );
        }
        // Keep the upload entry and temp file intact until finalization
        // succeeds so transient directory/rename failures can be retried with
        // the same upload ID.
        existing.writing = true;
        (
            existing.name.clone(),
            existing.temp_path.clone(),
            existing.total_size,
        )
    };

    let release_for_retry = |state: &WebTransferState, upload_id: &str| {
        if let Some(entry) = state
            .uploads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(upload_id)
        {
            entry.writing = false;
        }
    };

    let receive_dir = state.receive_dir();
    if let Err(error) = tokio::fs::create_dir_all(&receive_dir).await {
        release_for_retry(&state, &id);
        return json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("cannot create receive directory: {error}"),
        );
    }
    let finalize_dir = receive_dir.clone();
    let finalize_temp = entry_temp_path.clone();
    let finalize_name = entry_name.clone();
    let final_path = match tokio::task::spawn_blocking(move || {
        finalize_unique_no_replace(&finalize_temp, &finalize_dir, &finalize_name)
    })
    .await
    {
        Ok(Ok(path)) => path,
        Ok(Err(error)) => {
            release_for_retry(&state, &id);
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("cannot finalize uploaded file: {error}"),
            );
        }
        Err(error) => {
            release_for_retry(&state, &id);
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("cannot finalize uploaded file: {error}"),
            );
        }
    };

    state
        .uploads
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&id);
    let _ = state.list_files().await;
    state.emit_updated(true);
    let final_name = final_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(&entry_name)
        .to_string();
    log::info!(
        target: "web_transfer",
        "web upload completed bytes={}",
        entry_total_size
    );
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "name": final_name,
            "size": entry_total_size,
        })),
    )
        .into_response()
}

async fn cancel_upload(
    State(state): State<Arc<WebTransferState>>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = check_mutation_headers(&headers) {
        return resp;
    }
    if let Err(resp) = require_valid_session(&state, &headers) {
        return resp;
    }
    let removed = state
        .uploads
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&id);
    if let Some(entry) = removed {
        let _ = tokio::fs::remove_file(&entry.temp_path).await;
        state.emit_updated(true);
    }
    (StatusCode::OK, Json(serde_json::json!({ "status": "cancelled" }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_auth::{AuthService, HEARTBEAT_TTL};
    use crate::api_server::{
        serve_with_shutdown, Backend, BackendFuture, DeviceStatus, HandoffRequest, HandoffResult,
        HandoffTask, TaskAction, WebCompletedFile,
    };
    use axum::http::header::{ACCEPT_RANGES, CONTENT_RANGE};

    struct WebStub {
        completed: Vec<WebCompletedFile>,
    }

    impl Backend for WebStub {
        fn status(&self) -> BackendFuture<DeviceStatus> {
            Box::pin(async {
                Ok(DeviceStatus {
                    download_speed: 0,
                    active_tasks: 0,
                })
            })
        }

        fn handoff(&self, _request: HandoffRequest) -> BackendFuture<HandoffResult> {
            Box::pin(async { Ok(HandoffResult { gid: "g1".into() }) })
        }

        fn task(&self, gid: String) -> BackendFuture<HandoffTask> {
            Box::pin(async move {
                Ok(HandoffTask {
                    gid,
                    ..Default::default()
                })
            })
        }

        fn task_action(&self, _gid: String, _action: TaskAction) -> BackendFuture<()> {
            Box::pin(async { Ok(()) })
        }

        fn completed_single_files(&self) -> BackendFuture<Vec<WebCompletedFile>> {
            let items = self.completed.clone();
            Box::pin(async move { Ok(items) })
        }
    }

    async fn setup(
        enabled: bool,
        completed: Vec<WebCompletedFile>,
    ) -> (String, Arc<WebTransferState>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let web = Arc::new(WebTransferState::new(enabled));
        let backend: Arc<dyn Backend> = Arc::new(WebStub { completed });
        web.set_test_backend(Arc::clone(&backend), dir.path().join("WebTransfer"));
        if enabled {
            web.rotate_code();
        }
        let auth = Arc::new(AuthService::new("admin", "secret", HEARTBEAT_TTL));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::watch::channel(false);
        let web_clone = Arc::clone(&web);
        tokio::spawn(async move {
            // Keep the shutdown channel open for the lifetime of this test server.
            let _shutdown = tx;
            serve_with_shutdown(listener, backend, auth, Some(web_clone), rx).await.unwrap();
        });
        (format!("http://{addr}"), web, dir)
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    async fn login_cookie(base: &str, web: &WebTransferState) -> String {
        let (code, _) = web.current_pairing_code();
        let res = client()
            .post(format!("{base}/api/v1/web/session"))
            .header("x-rayload-web", "1")
            .json(&serde_json::json!({ "code": code }))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), reqwest::StatusCode::OK);
        let set_cookie = res.headers().get(SET_COOKIE).unwrap().to_str().unwrap();
        set_cookie.split(';').next().unwrap().to_string()
    }

    #[tokio::test]
    async fn disabled_state_returns_404_on_all_web_routes() {
        let (base, _web, _dir) = setup(false, Vec::new()).await;
        let http = client();
        assert_eq!(
            http.get(format!("{base}/transfer/")).send().await.unwrap().status(),
            reqwest::StatusCode::NOT_FOUND
        );
        assert_eq!(
            http.get(format!("{base}/api/v1/web/files"))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::NOT_FOUND
        );
        assert_eq!(
            http.post(format!("{base}/api/v1/web/session"))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn pairing_code_is_one_time_and_rate_limited_after_five_failures() {
        let (base, web, _dir) = setup(true, Vec::new()).await;
        let http = client();
        let (first_code, _) = web.current_pairing_code();
        let _cookie = login_cookie(&base, &web).await;

        let reuse = http
            .post(format!("{base}/api/v1/web/session"))
            .header("x-rayload-web", "1")
            .json(&serde_json::json!({ "code": first_code }))
            .send()
            .await
            .unwrap();
        assert_eq!(reuse.status(), reqwest::StatusCode::UNAUTHORIZED);

        for _ in 0..4 {
            let bad = http
                .post(format!("{base}/api/v1/web/session"))
                .header("x-rayload-web", "1")
                .json(&serde_json::json!({ "code": "WRONG999" }))
                .send()
                .await
                .unwrap();
            assert_eq!(bad.status(), reqwest::StatusCode::UNAUTHORIZED);
        }
        let limited = http
            .post(format!("{base}/api/v1/web/session"))
            .header("x-rayload-web", "1")
            .json(&serde_json::json!({ "code": "WRONG999" }))
            .send()
            .await
            .unwrap();
        assert_eq!(limited.status(), reqwest::StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn rejects_missing_cookie_or_missing_web_header() {
        let (base, web, _dir) = setup(true, Vec::new()).await;
        let http = client();
        let cookie = login_cookie(&base, &web).await;

        let no_cookie = http
            .get(format!("{base}/api/v1/web/files"))
            .send()
            .await
            .unwrap();
        assert_eq!(no_cookie.status(), reqwest::StatusCode::UNAUTHORIZED);

        let no_header = http
            .post(format!("{base}/api/v1/web/uploads"))
            .header(COOKIE, &cookie)
            .json(&serde_json::json!({ "name": "a.txt", "totalSize": 3 }))
            .send()
            .await
            .unwrap();
        assert_eq!(no_header.status(), reqwest::StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn chunked_upload_validates_filename_order_size_and_duplicates() {
        let (base, web, dir) = setup(true, Vec::new()).await;
        let http = client();
        let cookie = login_cookie(&base, &web).await;

        let bad_name = http
            .post(format!("{base}/api/v1/web/uploads"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .json(&serde_json::json!({ "name": "../escape.txt", "totalSize": 5 }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_name.status(), reqwest::StatusCode::BAD_REQUEST);

        std::fs::create_dir_all(dir.path().join("WebTransfer")).unwrap();
        std::fs::write(dir.path().join("WebTransfer").join("hello.txt"), b"old").unwrap();

        let create = http
            .post(format!("{base}/api/v1/web/uploads"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .json(&serde_json::json!({ "name": "hello.txt", "totalSize": 5 }))
            .send()
            .await
            .unwrap();
        assert_eq!(create.status(), reqwest::StatusCode::CREATED);
        let created_json: serde_json::Value = create.json().await.unwrap();
        let upload_id = created_json["id"].as_str().unwrap();

        let bad_offset = http
            .put(format!("{base}/api/v1/web/uploads/{upload_id}"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .header("x-offset", "2")
            .body("llo")
            .send()
            .await
            .unwrap();
        assert_eq!(bad_offset.status(), reqwest::StatusCode::CONFLICT);

        let part1 = http
            .put(format!("{base}/api/v1/web/uploads/{upload_id}"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .header("x-offset", "0")
            .body("he")
            .send()
            .await
            .unwrap();
        assert_eq!(part1.status(), reqwest::StatusCode::OK);

        let early_complete = http
            .post(format!("{base}/api/v1/web/uploads/{upload_id}/complete"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .send()
            .await
            .unwrap();
        assert_eq!(early_complete.status(), reqwest::StatusCode::BAD_REQUEST);

        let part2 = http
            .put(format!("{base}/api/v1/web/uploads/{upload_id}"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .header("x-offset", "2")
            .body("llo")
            .send()
            .await
            .unwrap();
        assert_eq!(part2.status(), reqwest::StatusCode::OK);

        let complete = http
            .post(format!("{base}/api/v1/web/uploads/{upload_id}/complete"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .send()
            .await
            .unwrap();
        assert_eq!(complete.status(), reqwest::StatusCode::OK);
        let done_json: serde_json::Value = complete.json().await.unwrap();
        assert_eq!(done_json["name"], "hello (1).txt");
        assert_eq!(
            std::fs::read(dir.path().join("WebTransfer").join("hello (1).txt")).unwrap(),
            b"hello"
        );
    }

    #[tokio::test]
    async fn download_supports_byte_range_and_blocks_unknown_or_escaped_files() {
        let task_dir = tempfile::tempdir().unwrap();
        let file_path = task_dir.path().join("payload.bin");
        std::fs::write(&file_path, b"0123456789").unwrap();
        let (base, web, _dir) = setup(
            true,
            vec![WebCompletedFile {
                gid: "g1".into(),
                path: file_path,
                filename: "payload.bin".into(),
                size: 10,
            }],
        )
        .await;
        let http = client();
        let cookie = login_cookie(&base, &web).await;

        let list_json: serde_json::Value = http
            .get(format!("{base}/api/v1/web/files"))
            .header(COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let id = list_json["files"][0]["id"].as_str().unwrap();

        let range_res = http
            .get(format!("{base}/api/v1/web/files/{id}"))
            .header(COOKIE, &cookie)
            .header(RANGE, "bytes=2-5")
            .send()
            .await
            .unwrap();
        assert_eq!(range_res.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(range_res.headers().get(ACCEPT_RANGES).unwrap(), "bytes");
        assert_eq!(range_res.headers().get(CONTENT_RANGE).unwrap(), "bytes 2-5/10");
        assert_eq!(&range_res.bytes().await.unwrap()[..], b"2345");

        let bad_range = http
            .get(format!("{base}/api/v1/web/files/{id}"))
            .header(COOKIE, &cookie)
            .header(RANGE, "bytes=999-1000")
            .send()
            .await
            .unwrap();
        assert_eq!(bad_range.status(), reqwest::StatusCode::RANGE_NOT_SATISFIABLE);

        let traversal = http
            .get(format!("{base}/api/v1/web/files/..%2Fsecret"))
            .header(COOKIE, &cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(traversal.status(), reqwest::StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn concurrent_same_name_finalizations_preserve_both_files_with_distinct_names() {
        let (base, web, dir) = setup(true, Vec::new()).await;
        let http = client();
        let cookie = login_cookie(&base, &web).await;

        let mut upload_ids = Vec::new();
        for payload in [b"first-payload-111".as_slice(), b"second-payload-222".as_slice()] {
            let created: serde_json::Value = http
                .post(format!("{base}/api/v1/web/uploads"))
                .header(COOKIE, &cookie)
                .header("x-rayload-web", "1")
                .json(&serde_json::json!({ "name": "dup.bin", "totalSize": payload.len() }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let id = created["id"].as_str().unwrap().to_string();
            let put = http
                .put(format!("{base}/api/v1/web/uploads/{id}"))
                .header(COOKIE, &cookie)
                .header("x-rayload-web", "1")
                .header("x-offset", "0")
                .body(payload.to_vec())
                .send()
                .await
                .unwrap();
            assert_eq!(put.status(), reqwest::StatusCode::OK);
            upload_ids.push(id);
        }

        let futs = upload_ids.into_iter().map(|id| {
            let http = http.clone();
            let base = base.clone();
            let cookie = cookie.clone();
            async move {
                let res = http
                    .post(format!("{base}/api/v1/web/uploads/{id}/complete"))
                    .header(COOKIE, &cookie)
                    .header("x-rayload-web", "1")
                    .send()
                    .await
                    .unwrap();
                assert_eq!(res.status(), reqwest::StatusCode::OK);
                res.json::<serde_json::Value>().await.unwrap()
            }
        });

        let completed = futures_util::future::join_all(futs).await;
        let mut names: Vec<String> = completed
            .iter()
            .map(|v| v["name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        assert_eq!(names, vec!["dup (1).bin", "dup.bin"]);

        let mut contents: Vec<Vec<u8>> = names
            .iter()
            .map(|name| std::fs::read(dir.path().join("WebTransfer").join(name)).unwrap())
            .collect();
        contents.sort();
        assert_eq!(
            contents,
            vec![b"first-payload-111".to_vec(), b"second-payload-222".to_vec()]
        );
    }

    #[tokio::test]
    async fn finalization_failure_retains_upload_id_and_temp_file_for_retry() {
        let (base, web, dir) = setup(true, Vec::new()).await;
        let http = client();
        let cookie = login_cookie(&base, &web).await;

        let payload = b"retry-complete-bytes";
        let created: serde_json::Value = http
            .post(format!("{base}/api/v1/web/uploads"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .json(&serde_json::json!({ "name": "retry.bin", "totalSize": payload.len() }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let id = created["id"].as_str().unwrap().to_string();
        let put = http
            .put(format!("{base}/api/v1/web/uploads/{id}"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .header("x-offset", "0")
            .body(payload.to_vec())
            .send()
            .await
            .unwrap();
        assert_eq!(put.status(), reqwest::StatusCode::OK);

        // Simulate a transient receive-directory failure by pointing override at a file path.
        let blocking_file = dir.path().join("not-a-directory");
        std::fs::write(&blocking_file, b"blocker").unwrap();
        let original_receive = web.receive_dir();
        web.set_test_backend(Arc::new(WebStub { completed: Vec::new() }), blocking_file.clone());

        let failed = http
            .post(format!("{base}/api/v1/web/uploads/{id}/complete"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .send()
            .await
            .unwrap();
        assert_eq!(failed.status(), reqwest::StatusCode::INTERNAL_SERVER_ERROR);

        // Restore valid receive dir and retry with the SAME upload ID.
        web.set_test_backend(Arc::new(WebStub { completed: Vec::new() }), original_receive.clone());
        let retried = http
            .post(format!("{base}/api/v1/web/uploads/{id}/complete"))
            .header(COOKIE, &cookie)
            .header("x-rayload-web", "1")
            .send()
            .await
            .unwrap();
        assert_eq!(retried.status(), reqwest::StatusCode::OK);
        let done: serde_json::Value = retried.json().await.unwrap();
        assert_eq!(done["name"], "retry.bin");
        assert_eq!(std::fs::read(original_receive.join("retry.bin")).unwrap(), payload);
    }
}
