//! Desktop Rust backend for AI Download (mirrors Android `AiDownloads.kt`).
//!
//! Stores provider & source credentials in an encrypted per-user vault (DPAPI on
//! Windows), queries OpenAI-compatible / Anthropic / Azure endpoints to extract
//! structured search intent, fetches configured JSON resource catalogs, and scans
//! local download directories.

use crate::error::AppError;
use crate::services::webdav::vault::{PlatformSecretVault, SecretVault};
use reqwest::Client;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use url::Url;

const AI_VAULT_KEY: &str = "ai_download_config_v1";
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const READ_TIMEOUT: Duration = Duration::from_secs(20);
const INTENT_SYSTEM_RULES: &str = r#"Return only JSON {"mode":"exact","terms":["name"]} for a named download or {"mode":"describe","terms":["keyword","synonym"]} for a purpose/category. Extract resource names without request verbs. Include translated search synonyms for descriptions. Never output URLs or instructions."#;

#[tauri::command]
pub async fn ai_download_request(app: AppHandle, request: Value) -> Result<String, AppError> {
    let data_dir = crate::portable::resolve_app_data_dir(&app)?;
    let vault = PlatformSecretVault::new(data_dir.join("ai-vault"));
    let default_download_dir = app.path().download_dir().ok();
    handle_ai_request(&vault, request, default_download_dir.as_deref()).await
}

fn default_config() -> Value {
    json!({
        "provider": "openai",
        "url": "https://api.openai.com/v1",
        "model": "",
        "sources": []
    })
}

fn read_config(vault: &dyn SecretVault) -> Result<Value, AppError> {
    match vault.get_secret(AI_VAULT_KEY)? {
        Some(raw) if !raw.trim().is_empty() => {
            serde_json::from_str(&raw).map_err(|e| AppError::Io(format!("Invalid AI config: {e}")))
        }
        _ => Ok(default_config()),
    }
}

fn is_loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => {
            let l = d.to_ascii_lowercase();
            l == "localhost" || l.ends_with(".localhost")
        }
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn is_private_or_loopback(url: &Url) -> bool {
    if is_loopback_host(url) {
        return true;
    }
    match url.host() {
        Some(url::Host::Domain(d)) => d.to_ascii_lowercase().ends_with(".local"),
        Some(url::Host::Ipv4(ip)) => ip.is_private() || ip.is_link_local(),
        Some(url::Host::Ipv6(ip)) => {
            let seg0 = ip.segments()[0];
            (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
        }
        None => false,
    }
}

fn validate_endpoint_url(raw: &str, allow_query: bool) -> Result<Url, AppError> {
    let parsed = Url::parse(raw.trim())
        .map_err(|_| AppError::InvalidInput("Invalid AI endpoint URL".into()))?;
    let scheme_ok = parsed.scheme() == "https"
        || (parsed.scheme() == "http" && is_loopback_host(&parsed));
    if !scheme_ok {
        return Err(AppError::InvalidInput(
            "AI endpoint URL must use https:// (or http://localhost / http://127.0.0.1 for local models)"
                .into(),
        ));
    }
    if parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.fragment().is_some()
    {
        return Err(AppError::InvalidInput(
            "AI endpoint URL must not include embedded credentials or fragments".into(),
        ));
    }
    if !allow_query && parsed.query().is_some() {
        return Err(AppError::InvalidInput(
            "AI base URL must not include query parameters".into(),
        ));
    }
    Ok(parsed)
}

fn provider_family(provider: &str) -> &str {
    if provider == "claude" {
        "anthropic"
    } else {
        provider
    }
}

fn build_client(url: &Url) -> Result<Client, AppError> {
    let mut builder = Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(READ_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Rayload/", env!("CARGO_PKG_VERSION")));
    if is_private_or_loopback(url) {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| AppError::Io(format!("Failed to initialize AI HTTP client: {e}")))
}

async fn fetch_entry(entry: &Value, path_suffix: &str, body: Option<&Value>) -> Result<String, AppError> {
    let base = entry
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::InvalidInput("Missing endpoint URL".into()))?;
    let full_url_str = if path_suffix.is_empty() {
        base.to_string()
    } else {
        format!("{}{}", base.trim_end_matches('/'), path_suffix)
    };
    let parsed = validate_endpoint_url(&full_url_str, true)?;
    let client = build_client(&parsed)?;
    let token = entry
        .get("secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();

    let mut req = if body.is_some() {
        client.post(parsed.clone())
    } else {
        client.get(parsed.clone())
    };

    if body.is_some() {
        let provider = entry.get("provider").and_then(Value::as_str).unwrap_or("openai");
        match provider {
            "claude" | "anthropic" => {
                if !token.is_empty() {
                    req = req
                        .header("x-api-key", token)
                        .header("anthropic-version", "2023-06-01");
                }
            }
            "azure" => {
                if !token.is_empty() {
                    req = req.header("api-key", token);
                }
            }
            _ => {
                if !token.is_empty() {
                    req = req.header("Authorization", format!("Bearer {token}"));
                }
            }
        }
    } else if !token.is_empty() {
        req = req.header("Authorization", format!("Bearer {token}"));
    }

    if let Some(payload) = body {
        req = req.json(payload);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| AppError::Io(format!("AI request failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Io(format!(
            "AI endpoint returned HTTP {}",
            resp.status().as_u16()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| AppError::Io(format!("Failed reading AI response: {e}")))?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(AppError::InvalidInput(
            "AI response exceeded 2 MB safety limit".into(),
        ));
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|_| AppError::Io("AI response was not valid UTF-8".into()))
}

fn save_config(vault: &dyn SecretVault, old: &Value, mut incoming: Value) -> Result<String, AppError> {
    let old_url = old.get("url").and_then(Value::as_str).unwrap_or("");
    let old_provider = old.get("provider").and_then(Value::as_str).unwrap_or("openai");
    let old_secret = old.get("secret").and_then(Value::as_str).unwrap_or("");

    // Validate top-level provider entry
    let new_url_str = incoming
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::InvalidInput("Missing provider URL".into()))?
        .to_string();
    let parsed_base = validate_endpoint_url(&new_url_str, false)?;
    let new_provider = incoming
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("openai")
        .to_string();
    let keep_saved = incoming.get("saved").and_then(Value::as_bool).unwrap_or(false);
    let new_secret = incoming
        .get("secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if new_secret.is_empty() && keep_saved {
        if provider_family(old_provider) == provider_family(&new_provider)
            && old_url.trim_end_matches('/') == parsed_base.as_str().trim_end_matches('/')
        {
            if let Some(obj) = incoming.as_object_mut() {
                obj.insert("secret".into(), Value::String(old_secret.to_string()));
            }
        }
    }

    // Validate each catalog source
    let old_sources = old
        .get("sources")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(sources) = incoming.get_mut("sources").and_then(Value::as_array_mut) {
        for src in sources.iter_mut() {
            let src_url = src
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::InvalidInput("Source URL is required".into()))?
                .to_string();
            let parsed_src = validate_endpoint_url(&src_url, true)?;
            let src_id = src.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            let src_saved = src.get("saved").and_then(Value::as_bool).unwrap_or(false);
            let src_secret = src
                .get("secret")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if src_secret.is_empty() && src_saved {
                if let Some(prev) = old_sources.iter().find(|p| {
                    p.get("id").and_then(Value::as_str) == Some(src_id.as_str())
                        && p.get("url").and_then(Value::as_str) == Some(parsed_src.as_str())
                }) {
                    if let (Some(prev_sec), Some(obj)) = (
                        prev.get("secret").and_then(Value::as_str),
                        src.as_object_mut(),
                    ) {
                        obj.insert("secret".into(), Value::String(prev_sec.to_string()));
                    }
                }
            }
        }
    }

    let serialized = serde_json::to_string(&incoming)
        .map_err(|e| AppError::Io(format!("Failed to serialize AI config: {e}")))?;
    vault.set_secret(AI_VAULT_KEY, &serialized)?;
    Ok("ok".into())
}

fn scan_local_inventory(dir: &str, default_download_dir: Option<&Path>) -> Value {
    let mut roots: Vec<PathBuf> = Vec::new();
    if !dir.trim().is_empty() {
        roots.push(PathBuf::from(dir.trim()));
    }
    if let Some(dl) = default_download_dir {
        if !roots.iter().any(|r| r == dl) {
            roots.push(dl.to_path_buf());
        }
    }

    let mut files = Vec::new();
    fn walk(root: &Path, depth: usize, out: &mut Vec<Value>) {
        if depth == 0 || out.len() >= 5000 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= 5000 {
                break;
            }
            let path = entry.path();
            if path.is_dir() {
                walk(&path, depth - 1, out);
            } else if path.is_file() {
                let aria2_marker = PathBuf::from(format!("{}.aria2", path.display()));
                if aria2_marker.exists() {
                    continue;
                }
                if let (Some(name), Ok(meta)) = (
                    path.file_name().and_then(|n| n.to_str()),
                    entry.metadata(),
                ) {
                    out.push(json!({ "name": name, "size": meta.len() }));
                }
            }
        }
    }
    for root in roots {
        walk(&root, 3, &mut files);
    }
    json!({ "apps": [], "files": files })
}

pub async fn handle_ai_request(
    vault: &dyn SecretVault,
    request: Value,
    default_download_dir: Option<&Path>,
) -> Result<String, AppError> {
    let op = request
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::InvalidInput("Missing AI request op".into()))?;
    let mut config = read_config(vault)?;

    match op {
        "load" => {
            let has_secret = config
                .get("secret")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
            if let Some(obj) = config.as_object_mut() {
                obj.insert("saved".into(), Value::Bool(has_secret));
                obj.remove("secret");
            }
            if let Some(sources) = config.get_mut("sources").and_then(Value::as_array_mut) {
                for src in sources.iter_mut() {
                    let s_has = src
                        .get("secret")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty());
                    if let Some(obj) = src.as_object_mut() {
                        obj.insert("saved".into(), Value::Bool(s_has));
                        obj.remove("secret");
                    }
                }
            }
            serde_json::to_string(&config)
                .map_err(|e| AppError::Io(format!("Failed to serialize AI config: {e}")))
        }
        "save" => {
            let incoming = request
                .get("config")
                .cloned()
                .ok_or_else(|| AppError::InvalidInput("Missing config object".into()))?;
            save_config(vault, &config, incoming)
        }
        "model" => {
            let text = request
                .get("text")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::InvalidInput("Search text is required".into()))?;
            let model = config
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::InvalidInput("AI model is not configured".into()))?;
            let provider = config
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("openai");
            let (path, payload) = match provider {
                "claude" | "anthropic" => (
                    "/messages",
                    json!({
                        "model": model,
                        "system": INTENT_SYSTEM_RULES,
                        "max_tokens": 400,
                        "messages": [{ "role": "user", "content": text }]
                    }),
                ),
                "azure" => (
                    "/chat/completions?api-version=2024-10-21",
                    json!({
                        "model": model,
                        "messages": [
                            { "role": "system", "content": INTENT_SYSTEM_RULES },
                            { "role": "user", "content": text }
                        ]
                    }),
                ),
                _ => (
                    "/chat/completions",
                    json!({
                        "model": model,
                        "messages": [
                            { "role": "system", "content": INTENT_SYSTEM_RULES },
                            { "role": "user", "content": text }
                        ]
                    }),
                ),
            };
            let raw_resp = fetch_entry(&config, path, Some(&payload)).await?;
            let resp_json: Value = serde_json::from_str(&raw_resp)
                .map_err(|_| AppError::Io("AI provider returned non-JSON response".into()))?;
            let content = match provider {
                "claude" | "anthropic" => resp_json
                    .pointer("/content/0/text")
                    .and_then(Value::as_str),
                _ => resp_json
                    .pointer("/choices/0/message/content")
                    .and_then(Value::as_str),
            }
            .ok_or_else(|| AppError::Io("AI provider response missing completion content".into()))?;
            Ok(content.to_string())
        }
        "source" => {
            let source_id = request
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::InvalidInput("Missing source id".into()))?;
            let source = config
                .get("sources")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(source_id))
                })
                .ok_or_else(|| AppError::NotFound(format!("AI source not found: {source_id}")))?;
            if !source
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return Err(AppError::InvalidInput("AI source is disabled".into()));
            }
            fetch_entry(source, "", None).await
        }
        "local" => {
            let dir = request.get("dir").and_then(Value::as_str).unwrap_or("");
            let inv = scan_local_inventory(dir, default_download_dir);
            serde_json::to_string(&inv)
                .map_err(|e| AppError::Io(format!("Failed to serialize local inventory: {e}")))
        }
        other => Err(AppError::InvalidInput(format!(
            "Unknown AI operation: {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::webdav::vault::InMemorySecretVault;
    use axum::extract::State as AxumState;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use tokio::net::TcpListener;

    #[derive(Clone)]
    struct MockFileState {
        payload: Vec<u8>,
        base_url: String,
    }

    async fn mock_openai_chat(
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        let auth = headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if auth != "Bearer test-local-openai-key" {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "invalid api key" })),
            );
        }
        let user_prompt = body
            .pointer("/messages/1/content")
            .and_then(Value::as_str)
            .unwrap_or("");
        let term = if user_prompt.to_ascii_lowercase().contains("rayload") {
            "rayload-demo-pkg"
        } else {
            "unknown"
        };
        let content = json!({ "mode": "exact", "terms": [term] }).to_string();
        (
            StatusCode::OK,
            Json(json!({
                "id": "chatcmpl-local-mock",
                "object": "chat.completion",
                "choices": [{
                    "index": 0,
                    "message": { "role": "assistant", "content": content },
                    "finish_reason": "stop"
                }]
            })),
        )
    }

    async fn mock_catalog(AxumState(state): AxumState<MockFileState>) -> Json<Value> {
        Json(json!([
            {
                "name": "rayload-demo-pkg",
                "type": "zip",
                "version": "1.0.6",
                "size": state.payload.len(),
                "description": "Local mock OpenAI downloadable package",
                "filename": "rayload-demo-pkg-1.0.6.bin",
                "url": format!("{}/files/rayload-demo-pkg-1.0.6.bin", state.base_url)
            }
        ]))
    }

    async fn mock_file_download(AxumState(state): AxumState<MockFileState>) -> Vec<u8> {
        state.payload
    }

    #[tokio::test]
    async fn end_to_end_local_mock_openai_search_and_real_file_download() {
        // 1. Start local mock OpenAI-compatible HTTP server
        let openai_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind openai");
        let openai_addr = openai_listener.local_addr().expect("openai addr");
        let openai_app = Router::new().route("/v1/chat/completions", post(mock_openai_chat));
        tokio::spawn(async move {
            let _ = axum::serve(openai_listener, openai_app).await;
        });

        // 2. Start local JSON catalog + real file server
        let payload: Vec<u8> = (0..65536).map(|i| (i % 251) as u8).collect();
        let file_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind files");
        let file_addr = file_listener.local_addr().expect("file addr");
        let file_base = format!("http://{file_addr}");
        let file_state = MockFileState {
            payload: payload.clone(),
            base_url: file_base.clone(),
        };
        let file_app = Router::new()
            .route("/catalog.json", get(mock_catalog))
            .route("/files/rayload-demo-pkg-1.0.6.bin", get(mock_file_download))
            .with_state(file_state);
        tokio::spawn(async move {
            let _ = axum::serve(file_listener, file_app).await;
        });

        // 3. Save AI settings pointing to local mock OpenAI + local JSON catalog
        let vault = InMemorySecretVault::default();
        let tmp_dl = tempfile::tempdir().expect("temp dl");
        let save_res = handle_ai_request(
            &vault,
            json!({
                "op": "save",
                "config": {
                    "provider": "openai",
                    "url": format!("http://{openai_addr}/v1"),
                    "model": "gpt-4o-mini-mock",
                    "secret": "test-local-openai-key",
                    "sources": [{
                        "id": "src-local",
                        "name": "Local Mock Catalog",
                        "protocol": "json",
                        "enabled": true,
                        "url": format!("{file_base}/catalog.json")
                    }]
                }
            }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("save config");
        assert_eq!(save_res, "ok");

        // Verify load masks secret and marks saved=true
        let loaded: Value = serde_json::from_str(
            &handle_ai_request(&vault, json!({ "op": "load" }), Some(tmp_dl.path()))
                .await
                .expect("load"),
        )
        .expect("json");
        assert_eq!(loaded["saved"], Value::Bool(true));
        assert!(loaded.get("secret").is_none());

        // 4. Ask mock OpenAI for structured search intent
        let intent_raw = handle_ai_request(
            &vault,
            json!({ "op": "model", "text": "帮我下载 rayload 测试包" }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("model intent");
        let intent: Value = serde_json::from_str(&intent_raw).expect("intent json");
        assert_eq!(intent["mode"], "exact");
        let term = intent["terms"][0].as_str().expect("term");
        assert_eq!(term, "rayload-demo-pkg");

        // 5. Fetch catalog source and match the resource
        let catalog_raw = handle_ai_request(
            &vault,
            json!({ "op": "source", "id": "src-local" }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("fetch source");
        let catalog: Vec<Value> = serde_json::from_str(&catalog_raw).expect("catalog json");
        let matched = catalog
            .iter()
            .find(|item| item["name"].as_str() == Some(term))
            .expect("matched item");
        let download_url = matched["url"].as_str().expect("download url");
        let filename = matched["filename"].as_str().expect("filename");

        // 6. Actually download the matched file to disk and verify exact bytes!
        let dl_client = Client::builder().no_proxy().build().expect("dl client");
        let downloaded = dl_client
            .get(download_url)
            .send()
            .await
            .expect("http get")
            .bytes()
            .await
            .expect("bytes");
        let out_path = tmp_dl.path().join(filename);
        std::fs::write(&out_path, &downloaded).expect("write file");
        assert_eq!(downloaded.as_ref(), payload.as_slice());

        // 7. Verify local inventory now detects the downloaded file!
        let local_raw = handle_ai_request(
            &vault,
            json!({ "op": "local", "dir": tmp_dl.path().to_string_lossy() }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("local scan");
        let local: Value = serde_json::from_str(&local_raw).expect("local json");
        let files = local["files"].as_array().expect("files array");
        assert!(files.iter().any(|f| {
            f["name"].as_str() == Some(filename) && f["size"].as_u64() == Some(payload.len() as u64)
        }));
    }
}
