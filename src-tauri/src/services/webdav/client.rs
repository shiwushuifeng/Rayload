//! Pure-Rust WebDAV HTTP client built on `reqwest` (`rustls-tls`).
//!
//! Handles URL/path normalization, traversal rejection, single-file HTTP/FTP
//! task validation, connection testing, recursive `MKCOL`, collision-safe
//! filename resolution, streaming `PUT` upload with cancellation, and
//! `HEAD`/`PROPFIND` remote size verification.

use crate::error::AppError;
use reqwest::{Client, Method, RequestBuilder, StatusCode};
use serde::Serialize;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::sync::watch;
use url::Url;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const TEST_TIMEOUT: Duration = Duration::from_secs(20);
const CHUNK_SIZE: usize = 64 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
const MAX_COLLISION_ATTEMPTS: usize = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavTestResult {
    pub ok: bool,
    pub status_code: u16,
    pub remote_dir_exists: bool,
    pub plain_http_warning: bool,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct UploadedRemoteFile {
    pub remote_filename: String,
    pub remote_size: u64,
}

#[derive(Debug, Clone)]
pub struct WebDavCredentials {
    pub username: String,
    pub password: String,
}

/// Validates and normalizes a WebDAV base URL.
/// Rejects embedded credentials, queries, fragments, and non-HTTP(S) schemes.
pub fn normalize_base_url(raw: &str) -> Result<Url, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("WebDAV server URL is required".into()));
    }
    let mut url = Url::parse(trimmed)
        .map_err(|_| AppError::InvalidInput("Invalid WebDAV server URL".into()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::InvalidInput(
            "WebDAV server URL must use http:// or https://".into(),
        ));
    }
    if url.host_str().is_none() {
        return Err(AppError::InvalidInput(
            "WebDAV server URL must include a hostname".into(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::InvalidInput(
            "Do not embed credentials in the WebDAV URL; use the username and password fields"
                .into(),
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AppError::InvalidInput(
            "WebDAV server URL must not include query parameters or fragments".into(),
        ));
    }
    let clean_path = url.path().trim_end_matches('/').to_string();
    url.set_path(&clean_path);
    Ok(url)
}

/// Normalizes a remote POSIX directory path and rejects traversal attempts.
pub fn normalize_remote_dir(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Ok("/".to_string());
    }
    if trimmed.contains('\\') || trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::InvalidInput(
            "Remote directory contains invalid characters".into(),
        ));
    }
    let mut segments = Vec::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() {
            continue;
        }
        if segment == "." || segment == ".." {
            return Err(AppError::InvalidInput(
                "Remote directory must not contain relative path segments ('.' or '..')".into(),
            ));
        }
        segments.push(segment);
    }
    if segments.is_empty() {
        Ok("/".to_string())
    } else {
        Ok(format!("/{}", segments.join("/")))
    }
}

/// Validates a single remote filename (no path separators, traversal, or control chars).
pub fn validate_remote_filename(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err(AppError::InvalidInput("Invalid remote filename".into()));
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::InvalidInput(
            "Remote filename must not contain path separators or control characters".into(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Builds a properly percent-encoded WebDAV URL from base URL + remote dir + optional filename.
pub fn build_remote_url(
    base_url: &Url,
    remote_dir: &str,
    filename: Option<&str>,
) -> Result<Url, AppError> {
    let normalized_dir = normalize_remote_dir(remote_dir)?;
    let mut url = base_url.clone();
    {
        let mut segments = url.path_segments_mut().map_err(|_| {
            AppError::InvalidInput("WebDAV base URL cannot be a base for paths".into())
        })?;
        for seg in normalized_dir.split('/').filter(|s| !s.is_empty()) {
            segments.push(seg);
        }
        if let Some(name) = filename {
            let valid = validate_remote_filename(name)?;
            segments.push(&valid);
        }
    }
    Ok(url)
}

/// Builds a collection (directory) URL guaranteed to end with `/` so WebDAV servers
/// like Apache, nginx, and Nextcloud do not issue 301 redirects on `PROPFIND`/`MKCOL`.
pub fn build_collection_url(base_url: &Url, remote_dir: &str) -> Result<Url, AppError> {
    let mut url = build_remote_url(base_url, remote_dir, None)?;
    if !url.path().ends_with('/') {
        let with_slash = format!("{}/", url.path());
        url.set_path(&with_slash);
    }
    Ok(url)
}

/// Enforces the v1.0.6 policy: WebDAV targets only accept single-file HTTP/HTTPS/FTP URIs.
pub fn validate_webdav_uris(uris: &[String]) -> Result<(), AppError> {
    if uris.is_empty() {
        return Err(AppError::WebDav {
            code: "invalid-uri".into(),
            message: "At least one HTTP, HTTPS, or FTP URL is required for WebDAV targets".into(),
        });
    }
    for raw in uris {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("magnet:")
            || lower.starts_with("ed2k:")
            || lower.starts_with("thunder:")
        {
            return Err(AppError::WebDav {
                code: "multi-file-unsupported".into(),
                message:
                    "WebDAV targets currently support single-file HTTP/FTP downloads only (BitTorrent, Magnet, and ED2K are not supported)."
                        .into(),
            });
        }
        let parsed = Url::parse(trimmed).map_err(|_| AppError::WebDav {
            code: "invalid-uri".into(),
            message: "Invalid download URL for WebDAV target".into(),
        })?;
        if !matches!(parsed.scheme(), "http" | "https" | "ftp") {
            return Err(AppError::WebDav {
                code: "multi-file-unsupported".into(),
                message: "WebDAV targets currently support single-file HTTP, HTTPS, or FTP URLs only."
                    .into(),
            });
        }
        let path_lower = parsed.path().to_ascii_lowercase();
        if path_lower.ends_with(".torrent")
            || path_lower.ends_with(".metalink")
            || path_lower.ends_with(".meta4")
        {
            return Err(AppError::WebDav {
                code: "multi-file-unsupported".into(),
                message:
                    "WebDAV targets currently support single-file HTTP/FTP downloads only (torrent and metalink files are not supported)."
                        .into(),
            });
        }
    }
    Ok(())
}

fn is_local_or_private_host(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => {
            let lower = domain.to_ascii_lowercase();
            lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local")
        }
        Some(url::Host::Ipv4(ip)) => {
            ip.is_loopback() || ip.is_private() || ip.is_link_local()
        }
        Some(url::Host::Ipv6(ip)) => {
            let seg0 = ip.segments()[0];
            ip.is_loopback() || (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
        }
        None => false,
    }
}

pub fn build_http_client(
    base_url: &Url,
    verify_tls: bool,
    timeout: Option<Duration>,
) -> Result<Client, AppError> {
    let mut builder = Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .danger_accept_invalid_certs(!verify_tls)
        .user_agent(concat!("Rayload/", env!("CARGO_PKG_VERSION")));
    if is_local_or_private_host(base_url) {
        builder = builder.no_proxy();
    }
    if let Some(t) = timeout {
        builder = builder.timeout(t);
    }
    builder.build().map_err(|e| AppError::WebDav {
        code: "client-init-failed".into(),
        message: format!("Failed to initialize WebDAV HTTP client: {e}"),
    })
}

fn apply_auth(req: RequestBuilder, creds: Option<&WebDavCredentials>) -> RequestBuilder {
    match creds {
        Some(c) if !c.username.is_empty() || !c.password.is_empty() => {
            req.basic_auth(&c.username, Some(&c.password))
        }
        _ => req,
    }
}

fn map_status_error(status: StatusCode, context: &str) -> AppError {
    let (code, detail) = match status {
        StatusCode::UNAUTHORIZED => ("auth-failed", "Authentication failed (401 Unauthorized)"),
        StatusCode::FORBIDDEN => ("permission-denied", "Permission denied (403 Forbidden)"),
        StatusCode::NOT_FOUND => ("not-found", "Remote path not found (404 Not Found)"),
        StatusCode::CONFLICT => ("conflict", "Remote directory conflict (409 Conflict)"),
        StatusCode::PRECONDITION_FAILED => (
            "conflict",
            "Remote file already exists (412 Precondition Failed)",
        ),
        StatusCode::INSUFFICIENT_STORAGE => (
            "insufficient-storage",
            "Remote WebDAV storage is full (507 Insufficient Storage)",
        ),
        _ => ("http-error", "WebDAV server returned an unexpected HTTP status"),
    };
    AppError::WebDav {
        code: code.into(),
        message: format!("{context}: {detail} [HTTP {}]", status.as_u16()),
    }
}

fn map_reqwest_error(err: &reqwest::Error, context: &str) -> AppError {
    let code = if err.is_timeout() {
        "timeout"
    } else if err.is_connect() {
        "network-error"
    } else {
        "network-error"
    };
    // Avoid `err.to_string()` including URLs with secrets (we already forbid URL creds,
    // and `without_url` guarantees no query/path leakage either).
    let summary = if err.is_timeout() {
        "request timed out"
    } else if err.is_connect() {
        "failed to connect to WebDAV server"
    } else if err.is_body() {
        "transfer interrupted while streaming body"
    } else {
        "network error communicating with WebDAV server"
    };
    AppError::WebDav {
        code: code.into(),
        message: format!("{context}: {summary}"),
    }
}

/// Tests connectivity and authentication against a WebDAV endpoint.
pub async fn test_connection(
    base_url: &Url,
    remote_dir: &str,
    creds: Option<&WebDavCredentials>,
    verify_tls: bool,
) -> Result<WebDavTestResult, AppError> {
    let client = build_http_client(base_url, verify_tls, Some(TEST_TIMEOUT))?;
    let target_url = build_collection_url(base_url, remote_dir)?;
    let plain_http_warning = base_url.scheme() == "http";

    let propfind = Method::from_bytes(b"PROPFIND").map_err(|_| AppError::WebDav {
        code: "internal".into(),
        message: "Failed to build PROPFIND method".into(),
    })?;

    let resp = apply_auth(
        client
            .request(propfind.clone(), target_url.clone())
            .header("Depth", "0"),
        creds,
    )
    .send()
    .await
    .map_err(|e| map_reqwest_error(&e, "Connection test failed"))?;

    let status = resp.status();
    if status.is_success() || status == StatusCode::MULTI_STATUS {
        return Ok(WebDavTestResult {
            ok: true,
            status_code: status.as_u16(),
            remote_dir_exists: true,
            plain_http_warning,
            message: "Connected to WebDAV server".into(),
        });
    }

    if status == StatusCode::NOT_FOUND && normalize_remote_dir(remote_dir)? != "/" {
        // Probe root with authenticated PROPFIND first — many servers allow
        // unauthenticated OPTIONS, which would mask bad credentials.
        let root_url = build_collection_url(base_url, "/")?;
        let root_resp = apply_auth(
            client
                .request(propfind, root_url.clone())
                .header("Depth", "0"),
            creds,
        )
        .send()
        .await
        .map_err(|e| map_reqwest_error(&e, "Connection test failed"))?;
        let root_status = root_resp.status();
        if root_status.is_success() || root_status == StatusCode::MULTI_STATUS {
            return Ok(WebDavTestResult {
                ok: true,
                status_code: root_status.as_u16(),
                remote_dir_exists: false,
                plain_http_warning,
                message: "Connected to WebDAV server (remote folder will be created on upload)"
                    .into(),
            });
        }
        if root_status == StatusCode::METHOD_NOT_ALLOWED {
            let opt_resp = apply_auth(client.request(Method::OPTIONS, root_url), creds)
                .send()
                .await
                .map_err(|e| map_reqwest_error(&e, "Connection test failed"))?;
            let opt_status = opt_resp.status();
            if opt_status.is_success() || opt_status == StatusCode::MULTI_STATUS {
                return Ok(WebDavTestResult {
                    ok: true,
                    status_code: opt_status.as_u16(),
                    remote_dir_exists: false,
                    plain_http_warning,
                    message: "Connected to WebDAV server (remote folder will be created on upload)"
                        .into(),
                });
            }
            return Err(map_status_error(opt_status, "Connection test failed"));
        }
        return Err(map_status_error(root_status, "Connection test failed"));
    }

    if status == StatusCode::METHOD_NOT_ALLOWED {
        let opt_resp = apply_auth(client.request(Method::OPTIONS, target_url), creds)
            .send()
            .await
            .map_err(|e| map_reqwest_error(&e, "Connection test failed"))?;
        let opt_status = opt_resp.status();
        if opt_status.is_success() {
            return Ok(WebDavTestResult {
                ok: true,
                status_code: opt_status.as_u16(),
                remote_dir_exists: true,
                plain_http_warning,
                message: "Connected to WebDAV server".into(),
            });
        }
        return Err(map_status_error(opt_status, "Connection test failed"));
    }

    Err(map_status_error(status, "Connection test failed"))
}

/// Ensures every directory segment of `remote_dir` exists on the WebDAV server via `MKCOL`.
pub async fn ensure_remote_dir(
    client: &Client,
    base_url: &Url,
    remote_dir: &str,
    creds: Option<&WebDavCredentials>,
) -> Result<(), AppError> {
    let normalized = normalize_remote_dir(remote_dir)?;
    if normalized == "/" {
        return Ok(());
    }
    let mkcol = Method::from_bytes(b"MKCOL").map_err(|_| AppError::WebDav {
        code: "internal".into(),
        message: "Failed to build MKCOL method".into(),
    })?;

    let mut current = String::new();
    for segment in normalized.split('/').filter(|s| !s.is_empty()) {
        current.push('/');
        current.push_str(segment);
        let dir_url = build_collection_url(base_url, &current)?;
        let resp = apply_auth(client.request(mkcol.clone(), dir_url), creds)
            .send()
            .await
            .map_err(|e| map_reqwest_error(&e, "Failed to create remote directory"))?;
        let status = resp.status();
        // 201 Created, 200/204 OK, 405 Method Not Allowed (already exists), 301/302 (exists as collection)
        if status.is_success()
            || status == StatusCode::METHOD_NOT_ALLOWED
            || status == StatusCode::MOVED_PERMANENTLY
            || status == StatusCode::FOUND
        {
            continue;
        }
        return Err(map_status_error(status, "Failed to create remote directory"));
    }
    Ok(())
}

/// Generates a collision-free candidate filename (`name (1).ext`, etc.).
fn candidate_filename(desired: &str, attempt: usize) -> String {
    if attempt == 0 {
        return desired.to_string();
    }
    match desired.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            format!("{stem} ({attempt}).{ext}")
        }
        _ => format!("{desired} ({attempt})"),
    }
}

/// Checks via `HEAD` whether a remote file already exists starting from
/// `start_attempt`, returning `(attempt, filename)` for the first free slot.
async fn resolve_unique_filename_from(
    client: &Client,
    base_url: &Url,
    remote_dir: &str,
    clean_name: &str,
    start_attempt: usize,
    creds: Option<&WebDavCredentials>,
) -> Result<(usize, String), AppError> {
    for attempt in start_attempt..=MAX_COLLISION_ATTEMPTS {
        let candidate = candidate_filename(clean_name, attempt);
        let file_url = build_remote_url(base_url, remote_dir, Some(&candidate))?;
        let resp = apply_auth(client.head(file_url), creds)
            .send()
            .await
            .map_err(|e| map_reqwest_error(&e, "Failed to check remote filename"))?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Ok((attempt, candidate));
        }
        if status.is_success() || status == StatusCode::MULTI_STATUS {
            continue;
        }
        return Err(map_status_error(status, "Failed to check remote filename"));
    }
    Err(AppError::WebDav {
        code: "conflict".into(),
        message: "Too many duplicate files with the same name in the remote directory".into(),
    })
}

/// Checks via `HEAD` whether a remote file already exists, returning a non-colliding filename.
pub async fn resolve_unique_filename(
    client: &Client,
    base_url: &Url,
    remote_dir: &str,
    desired_name: &str,
    creds: Option<&WebDavCredentials>,
) -> Result<String, AppError> {
    let clean = validate_remote_filename(desired_name)?;
    let (_, name) =
        resolve_unique_filename_from(client, base_url, remote_dir, &clean, 0, creds).await?;
    Ok(name)
}

/// Parses `<getcontentlength>12345</getcontentlength>` (with or without XML namespace prefix).
fn parse_propfind_content_length(xml: &str) -> Option<u64> {
    let lower = xml.to_ascii_lowercase();
    let tag = "getcontentlength";
    let start_tag_pos = lower.find(tag)?;
    let after_open = &xml[start_tag_pos + tag.len()..];
    let gt = after_open.find('>')?;
    let value_start = &after_open[gt + 1..];
    let lt = value_start.find('<')?;
    value_start[..lt].trim().parse::<u64>().ok()
}

/// Verifies the uploaded remote file size via `HEAD`, falling back to `PROPFIND Depth: 0`.
async fn verify_remote_file_size(
    client: &Client,
    file_url: &Url,
    expected_size: u64,
    creds: Option<&WebDavCredentials>,
) -> Result<u64, AppError> {
    let head_resp = apply_auth(client.head(file_url.clone()), creds)
        .send()
        .await
        .map_err(|e| map_reqwest_error(&e, "Remote verification failed"))?;
    let head_status = head_resp.status();
    if !head_status.is_success() {
        return Err(map_status_error(head_status, "Remote verification failed"));
    }

    let remote_size = if let Some(len) = head_resp
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        Some(len)
    } else {
        // Fallback to PROPFIND Depth: 0 when server omits Content-Length on HEAD.
        let propfind = Method::from_bytes(b"PROPFIND").map_err(|_| AppError::WebDav {
            code: "internal".into(),
            message: "Failed to build PROPFIND method".into(),
        })?;
        let pf_resp = apply_auth(
            client.request(propfind, file_url.clone()).header("Depth", "0"),
            creds,
        )
        .send()
        .await
        .map_err(|e| map_reqwest_error(&e, "Remote verification failed"))?;
        if pf_resp.status().is_success() || pf_resp.status() == StatusCode::MULTI_STATUS {
            let body = pf_resp.text().await.unwrap_or_default();
            parse_propfind_content_length(&body)
        } else {
            None
        }
    };

    let actual = remote_size.ok_or_else(|| AppError::WebDav {
        code: "verification-failed".into(),
        message: "WebDAV server did not report uploaded file size for verification".into(),
    })?;
    if actual != expected_size {
        return Err(AppError::WebDav {
            code: "verification-failed".into(),
            message: format!(
                "Remote size mismatch after upload (expected {expected_size} bytes, remote has {actual} bytes)"
            ),
        });
    }
    Ok(actual)
}

/// Streams a local file to WebDAV via `PUT` and verifies its remote size before returning.
pub async fn upload_and_verify<F, V>(
    base_url: &Url,
    remote_dir: &str,
    desired_filename: &str,
    local_path: &Path,
    creds: Option<&WebDavCredentials>,
    verify_tls: bool,
    cancel_rx: watch::Receiver<bool>,
    on_progress: F,
    on_verifying: V,
) -> Result<UploadedRemoteFile, AppError>
where
    F: Fn(u64, u64) + Send + Sync + 'static,
    V: FnOnce(u64) + Send,
{
    let metadata = tokio::fs::metadata(local_path).await.map_err(|e| AppError::WebDav {
        code: "staging-missing".into(),
        message: format!("Staged file is missing or unreadable: {e}"),
    })?;
    if !metadata.is_file() {
        return Err(AppError::WebDav {
            code: "staging-missing".into(),
            message: "Staged download path is not a regular file".into(),
        });
    }
    let total_size = metadata.len();

    if *cancel_rx.borrow() {
        return Err(AppError::WebDav {
            code: "cancelled".into(),
            message: "WebDAV upload cancelled".into(),
        });
    }

    let client = build_http_client(base_url, verify_tls, None)?;
    ensure_remote_dir(&client, base_url, remote_dir, creds).await?;
    let clean_name = validate_remote_filename(desired_filename)?;
    let progress_cb = Arc::new(on_progress);

    let mut attempt = 0usize;
    loop {
        if *cancel_rx.borrow() {
            return Err(AppError::WebDav {
                code: "cancelled".into(),
                message: "WebDAV upload cancelled".into(),
            });
        }

        let (used_attempt, remote_filename) = resolve_unique_filename_from(
            &client,
            base_url,
            remote_dir,
            &clean_name,
            attempt,
            creds,
        )
        .await?;
        let file_url = build_remote_url(base_url, remote_dir, Some(&remote_filename))?;

        let file = tokio::fs::File::open(local_path)
            .await
            .map_err(|e| AppError::WebDav {
                code: "staging-missing".into(),
                message: format!("Failed to open staged file for upload: {e}"),
            })?;

        let cancel_for_stream = cancel_rx.clone();
        let stream = futures_util::stream::try_unfold(
            (
                file,
                0u64,
                Instant::now() - PROGRESS_INTERVAL,
                cancel_for_stream,
                progress_cb.clone(),
            ),
            move |(mut file, mut sent, mut last_emit, cancel, cb)| async move {
                if *cancel.borrow() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "cancelled",
                    ));
                }
                let mut buf = vec![0u8; CHUNK_SIZE];
                let n = file.read(&mut buf).await?;
                if n == 0 {
                    cb(sent, total_size);
                    return Ok(None);
                }
                buf.truncate(n);
                sent = sent.saturating_add(n as u64);
                if last_emit.elapsed() >= PROGRESS_INTERVAL || sent >= total_size {
                    cb(sent, total_size);
                    last_emit = Instant::now();
                }
                Ok(Some((buf, (file, sent, last_emit, cancel, cb))))
            },
        );

        // Enforce create-only semantics (`If-None-Match: *`) so concurrent
        // uploads targeting the same filename never silently overwrite each other.
        let put_req = apply_auth(
            client
                .put(file_url.clone())
                .header(reqwest::header::CONTENT_LENGTH, total_size)
                .header(reqwest::header::IF_NONE_MATCH, "*")
                .body(reqwest::Body::wrap_stream(stream)),
            creds,
        );

        let put_resp = put_req.send().await.map_err(|e| {
            if *cancel_rx.borrow() {
                AppError::WebDav {
                    code: "cancelled".into(),
                    message: "WebDAV upload cancelled".into(),
                }
            } else {
                map_reqwest_error(&e, "WebDAV upload failed")
            }
        })?;

        if *cancel_rx.borrow() {
            return Err(AppError::WebDav {
                code: "cancelled".into(),
                message: "WebDAV upload cancelled".into(),
            });
        }

        let put_status = put_resp.status();
        if put_status == StatusCode::PRECONDITION_FAILED {
            if used_attempt >= MAX_COLLISION_ATTEMPTS {
                return Err(AppError::WebDav {
                    code: "conflict".into(),
                    message: "Too many concurrent filename collisions in the remote directory"
                        .into(),
                });
            }
            attempt = used_attempt + 1;
            continue;
        }
        if put_status == StatusCode::OK || put_status == StatusCode::NO_CONTENT {
            // RFC 9110 §9.3.4: 200/204 on PUT indicates an existing resource was
            // replaced rather than newly created (201). Preserve local staging
            // rather than risking silent data loss on servers that ignore
            // `If-None-Match: *`.
            return Err(AppError::WebDav {
                code: "ambiguous-overwrite".into(),
                message: format!(
                    "WebDAV server returned HTTP {} instead of 201 Created for create-only upload; local staging preserved",
                    put_status.as_u16()
                ),
            });
        }
        if !put_status.is_success() {
            return Err(map_status_error(put_status, "WebDAV upload failed"));
        }

        on_verifying(total_size);
        let remote_size = verify_remote_file_size(&client, &file_url, total_size, creds).await?;
        return Ok(UploadedRemoteFile {
            remote_filename,
            remote_size,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls_and_rejects_embedded_credentials() {
        let ok = normalize_base_url("https://nas.local:5006/dav/").expect("valid");
        assert_eq!(ok.as_str(), "https://nas.local:5006/dav");

        assert!(normalize_base_url("https://user:pass@nas.local/dav").is_err());
        assert!(normalize_base_url("ftp://nas.local/dav").is_err());
        assert!(normalize_base_url("https://nas.local/dav?token=1").is_err());
    }

    #[test]
    fn normalizes_remote_dir_and_rejects_traversal() {
        assert_eq!(normalize_remote_dir("").expect("root"), "/");
        assert_eq!(normalize_remote_dir("///").expect("root"), "/");
        assert_eq!(
            normalize_remote_dir("downloads/movies/").expect("dir"),
            "/downloads/movies"
        );
        assert!(normalize_remote_dir("/downloads/../secret").is_err());
        assert!(normalize_remote_dir("downloads\\windows").is_err());
        assert!(normalize_remote_dir("./local").is_err());
    }

    #[test]
    fn validates_single_file_http_ftp_uris_only() {
        assert!(validate_webdav_uris(&["https://example.com/archive.zip".into()]).is_ok());
        assert!(validate_webdav_uris(&["ftp://files.example.com/image.iso".into()]).is_ok());
        assert!(validate_webdav_uris(&["magnet:?xt=urn:btih:123456".into()]).is_err());
        assert!(validate_webdav_uris(&["ed2k://|file|a|1|hash|/".into()]).is_err());
        assert!(validate_webdav_uris(&["https://example.com/linux.torrent".into()]).is_err());
        assert!(validate_webdav_uris(&["https://example.com/file.metalink".into()]).is_err());
    }

    #[test]
    fn candidate_filenames_preserve_extension() {
        assert_eq!(candidate_filename("video.mp4", 0), "video.mp4");
        assert_eq!(candidate_filename("video.mp4", 1), "video (1).mp4");
        assert_eq!(candidate_filename("README", 2), "README (2)");
    }

    #[test]
    fn parses_propfind_content_length_with_namespaces() {
        let xml = r#"<D:multistatus><D:response><D:propstat><D:prop><D:getcontentlength>4096</D:getcontentlength></D:prop></D:propstat></D:response></D:multistatus>"#;
        assert_eq!(parse_propfind_content_length(xml), Some(4096));
    }

    #[test]
    fn collection_urls_always_end_with_trailing_slash() {
        let base = normalize_base_url("https://nas.local:5006/dav").expect("base");
        assert_eq!(
            build_collection_url(&base, "/").expect("root").as_str(),
            "https://nas.local:5006/dav/"
        );
        assert_eq!(
            build_collection_url(&base, "/downloads/movies")
                .expect("subdir")
                .as_str(),
            "https://nas.local:5006/dav/downloads/movies/"
        );
    }

    #[test]
    fn local_and_lan_hosts_bypass_system_proxy() {
        assert!(is_local_or_private_host(&Url::parse("http://127.0.0.1:5244/dav").unwrap()));
        assert!(is_local_or_private_host(&Url::parse("http://localhost:5244/dav").unwrap()));
        assert!(is_local_or_private_host(&Url::parse("https://192.168.1.10:5006/dav").unwrap()));
        assert!(is_local_or_private_host(&Url::parse("https://nas.local/dav").unwrap()));
        assert!(!is_local_or_private_host(&Url::parse("https://dav.jianguoyun.com/dav").unwrap()));
    }
}
