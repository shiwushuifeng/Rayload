//! Unified Rust backend for AI Download (used on both Desktop and Android).
//!
//! Features:
//! - Encrypted credential vault (`PlatformSecretVault`: Windows DPAPI / Android Keystore)
//! - Provider connection testing (`test`) & model discovery (`models`)
//! - Structured intent extraction (`model`)
//! - Basic software sources (`json`, `github-release`, `github-search`, `mirrorz`)
//! - AI Web Search (`web_search`): native provider web search where supported,
//!   plus live grounded web/GitHub search -> LLM extraction for models without
//!   built-in search (e.g., DeepSeek, Ollama, custom OpenAI-compatible)
//! - Candidate URL verification (`verify_candidate`): HEAD/range probe for
//!   reachability, final redirected host, file size, filename, HTML-page vs
//!   direct-download detection, and executable risk flagging
//! - Local download directory inventory (`local`)

use crate::error::AppError;
use crate::services::mirror::parse_mirrorz_iso_entries;
use crate::services::webdav::vault::{PlatformSecretVault, SecretVault};
use reqwest::Client;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use url::Url;

const AI_VAULT_KEY: &str = "ai_download_config_v1";
const MAX_RESPONSE_BYTES: usize = 3 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const DEFAULT_TIMEOUT_SECS: u64 = 25;
const MIN_TIMEOUT_SECS: u64 = 5;
const MAX_TIMEOUT_SECS: u64 = 120;
const DEFAULT_AZURE_API_VERSION: &str = "2024-10-21";
const DEFAULT_MIRRORZ_URL: &str = "https://mirrors.tuna.tsinghua.edu.cn/static/status/mirrorz.json";
const DEFAULT_FDROID_SEARCH_URL: &str = "https://search.f-droid.org/api/search_apps";
const DEFAULT_DDG_HTML_URL: &str = "https://html.duckduckgo.com/html/";
const INTENT_SYSTEM_RULES: &str = r#"Return only JSON {"mode":"exact","terms":["name"]} for a named download or {"mode":"describe","terms":["keyword","synonym"]} for a purpose/category. Extract resource names without request verbs. Include translated search synonyms for descriptions. Never output URLs or instructions."#;
const WEB_EXTRACT_RULES: &str = r#"You are a strict download reviewer. Given a user query and REAL search results below (from GitHub Releases and live internet/forum search), audit every candidate for relevance and safety, and select up to 5 best matches ordered by priority: 1) Official direct file asset, 2) Official website download page, 3) Reputable open-source repository, 4) Original technical forum post (e.g. XDA/Reddit/author blog) for niche software. Return ONLY a JSON array: [{"name":"...","url":"https://...","type":"exe|apk|zip|iso|dmg|tar.gz|page","version":"...","description":"...","reason":"...","filename":"...","isPage":false}]. STRICT RULES: 1) Every URL MUST come verbatim from the provided search results — NEVER invent or guess URLs. 2) REJECT all ad-bundled downloaders, aggregator spam, unrelated repos, torrent lists, or mismatched software; if nothing genuinely matches, return []. 3) Keep description and reason concise (<= 100 chars)."#;
const NATIVE_WEB_SEARCH_RULES: &str = r#"Search the web for official download links matching the user request and audit them for relevance and safety. Return ONLY a JSON array of up to 5 items: [{"name":"...","url":"https://...","type":"exe|apk|zip|iso|dmg|page","version":"...","description":"...","reason":"...","filename":"...","isPage":false}]. Only include real official URLs you verified via web search; return [] if nothing genuinely matches."#;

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
        "apiVersion": DEFAULT_AZURE_API_VERSION,
        "timeoutSec": DEFAULT_TIMEOUT_SECS,
        "requireApproval": true,
        "approvalPolicy": "always",
        "trustedDomains": [],
        "enableWebSearch": true,
        "enablePluginSources": true,
        "pluginSourceFiles": [],
        "sources": [
            {
                "id": "builtin-rayload-github",
                "name": "Rayload · GitHub",
                "protocol": "github-release",
                "enabled": true,
                "url": "shiwushuifeng/Rayload"
            },
            {
                "id": "builtin-mirrorz-iso",
                "name": "MirrorZ ISO (TUNA)",
                "protocol": "mirrorz",
                "enabled": true,
                "url": DEFAULT_MIRRORZ_URL
            }
        ]
    })
}

fn read_config(vault: &dyn SecretVault) -> Result<Value, AppError> {
    let mut cfg = match vault.get_secret(AI_VAULT_KEY)? {
        Some(raw) if !raw.trim().is_empty() => {
            serde_json::from_str(&raw).map_err(|e| AppError::Io(format!("Invalid AI config: {e}")))?
        }
        _ => default_config(),
    };
    if let Some(obj) = cfg.as_object_mut() {
        obj.entry("apiVersion")
            .or_insert_with(|| Value::String(DEFAULT_AZURE_API_VERSION.into()));
        obj.entry("timeoutSec")
            .or_insert_with(|| Value::from(DEFAULT_TIMEOUT_SECS));
        obj.entry("requireApproval")
            .or_insert_with(|| Value::Bool(true));
        obj.entry("approvalPolicy")
            .or_insert_with(|| Value::String("always".into()));
        obj.entry("trustedDomains")
            .or_insert_with(|| Value::Array(Vec::new()));
        obj.entry("enableWebSearch")
            .or_insert_with(|| Value::Bool(true));
        obj.entry("enablePluginSources")
            .or_insert_with(|| Value::Bool(true));
        obj.entry("pluginSourceFiles")
            .or_insert_with(|| Value::Array(Vec::new()));
        obj.entry("sources")
            .or_insert_with(|| Value::Array(Vec::new()));
    }
    Ok(cfg)
}

fn config_timeout(config: &Value) -> Duration {
    let secs = config
        .get("timeoutSec")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_TIMEOUT_SECS)
        .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS);
    Duration::from_secs(secs)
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
        || (parsed.scheme() == "http" && is_private_or_loopback(&parsed));
    if !scheme_ok {
        return Err(AppError::InvalidInput(
            "Endpoint URL must use https:// (or http:// for localhost / LAN models)".into(),
        ));
    }
    if parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.fragment().is_some()
    {
        return Err(AppError::InvalidInput(
            "Endpoint URL must not include embedded credentials or fragments".into(),
        ));
    }
    if !allow_query && parsed.query().is_some() {
        return Err(AppError::InvalidInput(
            "AI base URL must not include query parameters".into(),
        ));
    }
    Ok(parsed)
}

fn resolve_github_release_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let parsed = validate_endpoint_url(trimmed, true)?;
        return Ok(parsed.to_string());
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() != 2
        || parts[0].is_empty()
        || parts[1].is_empty()
        || !parts[0]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        || !parts[1]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(AppError::InvalidInput(
            "GitHub release source must be 'owner/repo' or a full https:// URL".into(),
        ));
    }
    Ok(format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        parts[0], parts[1]
    ))
}

fn validate_source_entry(src: &Value) -> Result<(), AppError> {
    let protocol = src
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or("json");
    let raw_url = src
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    match protocol {
        "github-release" => {
            let _ = resolve_github_release_url(raw_url)?;
            Ok(())
        }
        "github-search" => {
            if !raw_url.is_empty() {
                let _ = validate_endpoint_url(raw_url, true)?;
            }
            Ok(())
        }
        "mirrorz" => {
            let effective = if raw_url.is_empty() {
                DEFAULT_MIRRORZ_URL
            } else {
                raw_url
            };
            let _ = validate_endpoint_url(effective, true)?;
            Ok(())
        }
        _ => {
            let _ = validate_endpoint_url(raw_url, true)?;
            Ok(())
        }
    }
}

fn build_client(url: &Url, timeout: Duration, allow_redirects: bool) -> Result<Client, AppError> {
    let mut builder = Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(timeout)
        .redirect(if allow_redirects {
            reqwest::redirect::Policy::limited(3)
        } else {
            reqwest::redirect::Policy::none()
        })
        .user_agent(concat!("Rayload/", env!("CARGO_PKG_VERSION")));
    if is_private_or_loopback(url) {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| AppError::Io(format!("Failed to initialize AI HTTP client: {e}")))
}

fn apply_auth_headers(
    mut req: reqwest::RequestBuilder,
    entry: &Value,
    is_provider_call: bool,
) -> reqwest::RequestBuilder {
    let token = entry
        .get("secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if is_provider_call {
        let provider = entry
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("openai");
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
    req
}

async fn fetch_entry(
    entry: &Value,
    path_suffix: &str,
    body: Option<&Value>,
    timeout: Duration,
    is_provider_call: bool,
) -> Result<String, AppError> {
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
    let client = build_client(&parsed, timeout, !is_provider_call && body.is_none())?;

    let mut req = if body.is_some() {
        client.post(parsed.clone())
    } else {
        client.get(parsed.clone())
    };
    req = apply_auth_headers(req, entry, is_provider_call);

    if let Some(payload) = body {
        req = req.json(payload);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| AppError::Io(format!("AI request failed: {e}")))?;
    let status = resp.status();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| AppError::Io(format!("Failed reading AI response: {e}")))?;
    if !status.is_success() {
        let preview = String::from_utf8_lossy(&bytes[..bytes.len().min(200)])
            .replace('\n', " ")
            .trim()
            .to_string();
        return Err(AppError::Io(if preview.is_empty() {
            format!("HTTP {}", status.as_u16())
        } else {
            format!("HTTP {}: {}", status.as_u16(), preview)
        }));
    }
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(AppError::InvalidInput(
            "AI response exceeded 3 MB safety limit".into(),
        ));
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|_| AppError::Io("AI response was not valid UTF-8".into()))
}

fn save_config(
    vault: &dyn SecretVault,
    old: &Value,
    mut incoming: Value,
) -> Result<String, AppError> {
    let old_secret = old.get("secret").and_then(Value::as_str).unwrap_or("");

    let new_url_str = incoming
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::InvalidInput("Missing provider URL".into()))?
        .to_string();
    let _ = validate_endpoint_url(&new_url_str, false)?;

    let keep_saved = incoming
        .get("saved")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let new_secret = incoming
        .get("secret")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if let Some(obj) = incoming.as_object_mut() {
        if new_secret.is_empty() && keep_saved && !old_secret.is_empty() {
            obj.insert("secret".into(), Value::String(old_secret.to_string()));
        } else {
            obj.insert("secret".into(), Value::String(new_secret));
        }
        let clamped_timeout = obj
            .get("timeoutSec")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS);
        obj.insert("timeoutSec".into(), Value::from(clamped_timeout));
        if obj
            .get("apiVersion")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
        {
            obj.insert(
                "apiVersion".into(),
                Value::String(DEFAULT_AZURE_API_VERSION.into()),
            );
        }
        // Keep `requireApproval` synced with `approvalPolicy`
        if let Some(policy) = obj.get("approvalPolicy").and_then(Value::as_str) {
            obj.insert("requireApproval".into(), Value::Bool(policy != "off"));
        }
    }

    let old_sources = old
        .get("sources")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(sources) = incoming.get_mut("sources").and_then(Value::as_array_mut) {
        for src in sources.iter_mut() {
            validate_source_entry(src)?;
            let src_id = src
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let src_saved = src.get("saved").and_then(Value::as_bool).unwrap_or(false);
            let src_secret = src
                .get("secret")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if src_secret.is_empty() && src_saved {
                if let Some(prev) = old_sources
                    .iter()
                    .find(|p| p.get("id").and_then(Value::as_str) == Some(src_id.as_str()))
                {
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

fn merge_runtime_config(saved_cfg: &Value, override_cfg: Option<&Value>) -> Value {
    let Some(incoming) = override_cfg else {
        return saved_cfg.clone();
    };
    let mut merged = saved_cfg.clone();
    if let (Some(dst), Some(src)) = (merged.as_object_mut(), incoming.as_object()) {
        for (k, v) in src {
            if k == "secret" {
                let s = v.as_str().unwrap_or("").trim();
                let keep_saved = src.get("saved").and_then(Value::as_bool).unwrap_or(false);
                if !s.is_empty() {
                    dst.insert("secret".into(), Value::String(s.to_string()));
                } else if !keep_saved {
                    dst.insert("secret".into(), Value::String(String::new()));
                }
            } else {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
    merged
}

fn build_github_search_query(query: &str) -> Option<String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("in:") || trimmed.contains("repo:") {
        return Some(trimmed.to_string());
    }
    // Extract ASCII software-name tokens so natural-language Chinese queries like
    // "下载debian 13 lts版本" do not match Chinese keyword-stuffed spam repos.
    let mut ascii_tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/') {
            current.push(ch);
        } else if !current.is_empty() {
            ascii_tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        ascii_tokens.push(current);
    }
    let filtered: Vec<String> = ascii_tokens
        .into_iter()
        .filter(|tok| {
            let lower = tok.to_ascii_lowercase();
            tok.len() >= 2
                && !tok.chars().all(|c| c.is_ascii_digit() || c == '.')
                && !matches!(
                    lower.as_str(),
                    "lts"
                        | "latest"
                        | "download"
                        | "version"
                        | "ver"
                        | "release"
                        | "beta"
                        | "alpha"
                        | "rc"
                        | "win"
                        | "windows"
                        | "linux"
                        | "mac"
                        | "macos"
                        | "android"
                        | "desktop"
                        | "x64"
                        | "x86"
                        | "x86_64"
                        | "amd64"
                        | "arm64"
                        | "aarch64"
                        | "iso"
                        | "apk"
                        | "exe"
                        | "msi"
                        | "zip"
                        | "dmg"
                        | "deb"
                        | "rpm"
                        | "appimage"
                )
        })
        .collect();
    let base = if !filtered.is_empty() {
        filtered.into_iter().take(3).collect::<Vec<_>>().join(" ")
    } else {
        trimmed.to_string()
    };
    Some(format!("{base} in:name"))
}

fn select_verified_web_candidates(
    raw_llm_output: &str,
    allowed_urls: &std::collections::HashSet<String>,
) -> Option<Vec<Value>> {
    let items = extract_json_array(raw_llm_output).ok()?;
    Some(
        items
            .into_iter()
            .filter(|item| {
                item.get("url")
                    .and_then(Value::as_str)
                    .is_some_and(|u| allowed_urls.contains(u))
            })
            .collect(),
    )
}

const DIRECT_FILE_EXTENSIONS: &[&str] = &[
    "exe", "msi", "msix", "zip", "7z", "apk", "iso", "img", "dmg", "pkg", "deb", "rpm",
    "appimage", "tar.gz", "tgz", "tar.xz", "tar.zst", "whl",
];

fn detect_download_extension(filename: &str) -> Option<&'static str> {
    let lower = filename.trim().to_ascii_lowercase();
    if lower.is_empty()
        || lower.ends_with(".sha256")
        || lower.ends_with(".sha512")
        || lower.ends_with(".md5")
        || lower.ends_with(".sig")
        || lower.ends_with(".asc")
        || lower.ends_with(".txt")
        || lower.ends_with(".md")
    {
        return None;
    }
    for ext in DIRECT_FILE_EXTENSIONS {
        if lower.ends_with(&format!(".{ext}")) {
            return Some(*ext);
        }
    }
    None
}

fn push_release_assets_from_list(
    out: &mut Vec<Value>,
    full_name: &str,
    repo_desc: &str,
    releases: &[Value],
    max_assets: usize,
) {
    let mut seen_urls = std::collections::HashSet::new();
    let mut added = 0usize;
    for rel in releases {
        if rel.get("draft").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let tag = rel
            .get("tag_name")
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(assets) = rel.get("assets").and_then(Value::as_array) else {
            continue;
        };
        for asset in assets {
            if added >= max_assets {
                return;
            }
            let name = asset
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let dl_url = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if name.is_empty() || dl_url.is_empty() || !seen_urls.insert(dl_url.to_string()) {
                continue;
            }
            let ext = name.rsplit('.').next().unwrap_or("file").to_ascii_lowercase();
            if matches!(ext.as_str(), "sha256" | "sha512" | "sig" | "asc" | "txt" | "md") {
                continue;
            }
            out.push(json!({
                "name": format!("{full_name} · {name}"),
                "filename": name,
                "type": ext,
                "version": tag,
                "size": asset.get("size").and_then(Value::as_u64).unwrap_or(0),
                "description": repo_desc,
                "url": dl_url,
                "isPage": false
            }));
            added += 1;
        }
    }
}

async fn fetch_github_repo_releases(
    full_name: &str,
    repo_desc: &str,
    bearer_source: Option<&Value>,
    timeout: Duration,
    max_assets: usize,
) -> Vec<Value> {
    // Query the 5 most recent releases (including pre-releases) so projects
    // whose latest stable release lacks a Windows/ARM64 package still surface
    // matching pre-release direct assets (e.g. Rayload v1.0.6-beta.x).
    let rel_url = format!("https://api.github.com/repos/{full_name}/releases?per_page=5");
    let mut rel_entry = bearer_source.cloned().unwrap_or_else(|| json!({}));
    if let Some(obj) = rel_entry.as_object_mut() {
        obj.insert("url".into(), Value::String(rel_url));
    }
    let mut out = Vec::new();
    if let Ok(rel_raw) = fetch_entry(&rel_entry, "", None, timeout, false).await {
        if let Ok(Value::Array(releases)) = serde_json::from_str::<Value>(&rel_raw) {
            push_release_assets_from_list(&mut out, full_name, repo_desc, &releases, max_assets);
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
enum OpenSourceHostKind {
    GitHub(String),
    Gitee(String),
    GitLab { host: String, project_path: String },
    Codeberg(String),
    SourceForge(String),
    GenericPage,
}

fn classify_open_source_url(raw_url: &str) -> Option<OpenSourceHostKind> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let segs: Vec<&str> = parsed
        .path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();

    if host == "github.com" || host == "www.github.com" {
        if segs.len() >= 2
            && !matches!(
                segs[0],
                "topics" | "search" | "explore" | "orgs" | "users" | "settings" | "marketplace"
            )
        {
            return Some(OpenSourceHostKind::GitHub(format!("{}/{}", segs[0], segs[1])));
        }
        return Some(OpenSourceHostKind::GenericPage);
    }
    if host == "gitee.com" || host == "www.gitee.com" {
        if segs.len() >= 2 && !matches!(segs[0], "explore" | "search" | "organizations") {
            return Some(OpenSourceHostKind::Gitee(format!("{}/{}", segs[0], segs[1])));
        }
        return Some(OpenSourceHostKind::GenericPage);
    }
    if host == "codeberg.org" {
        if segs.len() >= 2 {
            return Some(OpenSourceHostKind::Codeberg(format!("{}/{}", segs[0], segs[1])));
        }
        return Some(OpenSourceHostKind::GenericPage);
    }
    if host == "gitlab.com" || parsed.path().contains("/-/releases") {
        let stop = segs.iter().position(|s| *s == "-").unwrap_or(segs.len());
        if stop >= 2 {
            return Some(OpenSourceHostKind::GitLab {
                host,
                project_path: segs[..stop].join("/"),
            });
        }
        return Some(OpenSourceHostKind::GenericPage);
    }
    if host == "sourceforge.net" || host == "www.sourceforge.net" {
        if segs.len() >= 2 && segs[0] == "projects" {
            return Some(OpenSourceHostKind::SourceForge(segs[1].to_string()));
        }
        return Some(OpenSourceHostKind::GenericPage);
    }
    Some(OpenSourceHostKind::GenericPage)
}

fn parse_gitlab_release_entries(raw: &str, project_path: &str, max_assets: usize) -> Vec<Value> {
    let Ok(Value::Array(releases)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rel in releases {
        let tag = rel.get("tag_name").and_then(Value::as_str).unwrap_or("");
        let Some(links) = rel.pointer("/assets/links").and_then(Value::as_array) else {
            continue;
        };
        for link in links {
            if out.len() >= max_assets {
                return out;
            }
            let name = link.get("name").and_then(Value::as_str).unwrap_or("").trim();
            let dl_url = link
                .get("direct_asset_url")
                .or_else(|| link.get("url"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if dl_url.is_empty() {
                continue;
            }
            let filename = Url::parse(dl_url)
                .ok()
                .and_then(|u| u.path_segments().and_then(|s| s.last().map(str::to_string)))
                .unwrap_or_else(|| name.to_string());
            let ext = detect_download_extension(&filename)
                .or_else(|| detect_download_extension(name))
                .unwrap_or("file");
            out.push(json!({
                "name": format!("{project_path} · {}", if name.is_empty() { &filename } else { name }),
                "filename": filename,
                "type": ext,
                "version": tag,
                "size": 0,
                "description": format!("GitLab release {tag}"),
                "url": dl_url,
                "isPage": false
            }));
        }
    }
    out
}

fn parse_sourceforge_best_release(raw: &str, project: &str) -> Vec<Value> {
    let Ok(doc) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push_entry = |entry: &Value, label: &str| {
        let url = entry.get("url").and_then(Value::as_str).unwrap_or("").trim();
        let raw_name = entry
            .get("filename")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let filename = raw_name.rsplit('/').next().unwrap_or(raw_name).trim();
        if url.is_empty() || filename.is_empty() || !seen.insert(url.to_string()) {
            return;
        }
        let ext = detect_download_extension(filename).unwrap_or("file");
        out.push(json!({
            "name": format!("{project} ({label}) · {filename}"),
            "filename": filename,
            "type": ext,
            "version": "",
            "size": entry.get("bytes").and_then(Value::as_u64).unwrap_or(0),
            "description": format!("SourceForge {label} release"),
            "url": url,
            "isPage": false
        }));
    };
    if let Some(platforms) = doc.get("platform_releases").and_then(Value::as_object) {
        for (plat, entry) in platforms {
            push_entry(entry, plat);
        }
    }
    if let Some(release) = doc.get("release") {
        push_entry(release, "default");
    }
    out
}

fn extract_direct_download_links_from_html(
    base_url: &str,
    html: &str,
    max_items: usize,
) -> Vec<Value> {
    let Ok(base) = Url::parse(base_url) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut cursor = html;
    while out.len() < max_items {
        let Some(href_pos) = cursor.find("href=") else {
            break;
        };
        cursor = &cursor[href_pos + 5..];
        let quote = match cursor.as_bytes().first() {
            Some(b'"') => '"',
            Some(b'\'') => '\'',
            _ => continue,
        };
        cursor = &cursor[1..];
        let Some(end) = cursor.find(quote) else {
            break;
        };
        let raw_href = cursor[..end].replace("&amp;", "&");
        cursor = &cursor[end + 1..];
        let Ok(resolved) = base.join(raw_href.trim()) else {
            continue;
        };
        if !matches!(resolved.scheme(), "https" | "http") {
            continue;
        }
        let filename = resolved
            .path_segments()
            .and_then(|s| s.last())
            .and_then(|seg| urlencoding::decode(seg).ok())
            .map(|s| s.into_owned())
            .unwrap_or_default();
        let Some(ext) = detect_download_extension(&filename) else {
            continue;
        };
        let url_str = resolved.to_string();
        if !seen.insert(url_str.clone()) {
            continue;
        }
        out.push(json!({
            "name": filename,
            "filename": filename,
            "type": ext,
            "version": "",
            "size": 0,
            "description": format!("Direct file extracted from {}", base.host_str().unwrap_or("")),
            "url": url_str,
            "isPage": false
        }));
    }
    out
}

/// Expands up to 3 top webpage candidates one hop deeper into real direct
/// download assets across GitHub, Gitee, GitLab, Codeberg/Gitea, SourceForge,
/// F-Droid, official download pages, and mirror directory listings.
async fn expand_page_candidates(
    candidates: &[Value],
    timeout: Duration,
    max_pages: usize,
) -> Vec<Value> {
    let hop_timeout = timeout.min(Duration::from_secs(6));
    let mut expanded = Vec::new();
    let mut inspected = 0usize;
    let mut seen_targets = std::collections::HashSet::new();

    for cand in candidates {
        if inspected >= max_pages {
            break;
        }
        if cand.get("isPage").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let Some(url) = cand.get("url").and_then(Value::as_str) else {
            continue;
        };
        let Some(kind) = classify_open_source_url(url) else {
            continue;
        };
        let dedup_key = format!("{kind:?}");
        if !seen_targets.insert(if matches!(kind, OpenSourceHostKind::GenericPage) {
            url.to_string()
        } else {
            dedup_key
        }) {
            continue;
        }
        inspected += 1;
        let desc = cand
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("");

        match kind {
            OpenSourceHostKind::GitHub(repo) => {
                expanded.extend(fetch_github_repo_releases(&repo, desc, None, hop_timeout, 8).await);
            }
            OpenSourceHostKind::Gitee(repo) => {
                let api_url = format!(
                    "https://gitee.com/api/v5/repos/{repo}/releases?per_page=5&direction=desc"
                );
                if let Ok(raw) = fetch_entry(&json!({ "url": api_url }), "", None, hop_timeout, false).await {
                    if let Ok(Value::Array(releases)) = serde_json::from_str::<Value>(&raw) {
                        push_release_assets_from_list(&mut expanded, &repo, desc, &releases, 8);
                    }
                }
            }
            OpenSourceHostKind::Codeberg(repo) => {
                let api_url = format!("https://codeberg.org/api/v1/repos/{repo}/releases?limit=5");
                if let Ok(raw) = fetch_entry(&json!({ "url": api_url }), "", None, hop_timeout, false).await {
                    if let Ok(Value::Array(releases)) = serde_json::from_str::<Value>(&raw) {
                        push_release_assets_from_list(&mut expanded, &repo, desc, &releases, 8);
                    }
                }
            }
            OpenSourceHostKind::GitLab { host, project_path } => {
                let encoded = urlencoding::encode(&project_path);
                let api_url = format!("https://{host}/api/v4/projects/{encoded}/releases?per_page=3");
                if let Ok(raw) = fetch_entry(&json!({ "url": api_url }), "", None, hop_timeout, false).await {
                    expanded.extend(parse_gitlab_release_entries(&raw, &project_path, 8));
                }
            }
            OpenSourceHostKind::SourceForge(project) => {
                let api_url = format!("https://sourceforge.net/projects/{project}/best_release.json");
                if let Ok(raw) = fetch_entry(&json!({ "url": api_url }), "", None, hop_timeout, false).await {
                    expanded.extend(parse_sourceforge_best_release(&raw, &project));
                }
            }
            OpenSourceHostKind::GenericPage => {
                if let Ok(html) = fetch_entry(&json!({ "url": url }), "", None, hop_timeout, false).await {
                    expanded.extend(extract_direct_download_links_from_html(url, &html, 8));
                }
            }
        }
    }
    expanded
}

async fn search_github_releases(
    query: &str,
    bearer_source: Option<&Value>,
    timeout: Duration,
    max_repos: usize,
) -> Result<Vec<Value>, AppError> {
    let Some(scoped_query) = build_github_search_query(query) else {
        return Ok(Vec::new());
    };
    let encoded = urlencoding::encode(&scoped_query);
    let search_url = format!(
        "https://api.github.com/search/repositories?q={encoded}&per_page={max_repos}"
    );
    let mut entry = bearer_source.cloned().unwrap_or_else(|| json!({}));
    if let Some(obj) = entry.as_object_mut() {
        obj.insert("url".into(), Value::String(search_url));
    }
    let search_raw = fetch_entry(&entry, "", None, timeout, false).await?;
    let search_json: Value = serde_json::from_str(&search_raw)
        .map_err(|_| AppError::Io("GitHub search returned non-JSON".into()))?;
    let repos = search_json
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut flattened = Vec::new();
    for repo in repos.into_iter().take(max_repos) {
        let Some(full_name) = repo.get("full_name").and_then(Value::as_str) else {
            continue;
        };
        let raw_desc = repo
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let repo_desc: String = if raw_desc.chars().count() > 280 {
            let mut s: String = raw_desc.chars().take(280).collect();
            s.push('…');
            s
        } else {
            raw_desc.to_string()
        };
        let html_url = repo.get("html_url").and_then(Value::as_str).unwrap_or("");
        let assets =
            fetch_github_repo_releases(full_name, &repo_desc, bearer_source, timeout, 8).await;
        if assets.is_empty() {
            if !html_url.is_empty() {
                flattened.push(json!({
                    "name": full_name,
                    "filename": "",
                    "type": "page",
                    "version": "",
                    "size": 0,
                    "description": repo_desc,
                    "url": html_url,
                    "isPage": true
                }));
            }
        } else {
            flattened.extend(assets);
        }
    }
    Ok(flattened)
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_ddg_href(raw_href: &str) -> Option<String> {
    let unescaped = raw_href.replace("&amp;", "&");
    if let Some(pos) = unescaped.find("uddg=") {
        let rest = &unescaped[pos + 5..];
        let encoded = rest.split('&').next().unwrap_or(rest);
        if let Ok(decoded) = urlencoding::decode(encoded) {
            let trimmed = decoded.trim().to_string();
            if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                return Some(trimmed);
            }
        }
    }
    if unescaped.starts_with("https://") || unescaped.starts_with("http://") {
        return Some(unescaped);
    }
    None
}

fn parse_ddg_html_results(html: &str, max_items: usize) -> Vec<Value> {
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut cursor = html;
    while results.len() < max_items {
        let Some(anchor_idx) = cursor.find("result__a") else {
            break;
        };
        let tag_start = cursor[..anchor_idx].rfind('<').unwrap_or(anchor_idx);
        let after_tag = &cursor[tag_start..];
        let Some(open_end) = after_tag.find('>') else {
            break;
        };
        let open_tag = &after_tag[..open_end];
        let after_open = &after_tag[open_end + 1..];
        let Some(close_idx) = after_open.find("</a>") else {
            break;
        };
        let title = strip_html_tags(&after_open[..close_idx]);
        cursor = &after_open[close_idx + 4..];

        let href = open_tag
            .find("href=\"")
            .and_then(|h| {
                let rest = &open_tag[h + 6..];
                rest.find('"').map(|end| &rest[..end])
            })
            .and_then(decode_ddg_href);
        let Some(url) = href else {
            continue;
        };
        if !seen.insert(url.clone()) || title.is_empty() {
            continue;
        }

        let snippet = cursor
            .find("result__snippet")
            .and_then(|s_idx| {
                // Only look within the current result block (before next result__a).
                let next_anchor = cursor.find("result__a").unwrap_or(cursor.len());
                if s_idx > next_anchor {
                    return None;
                }
                let seg = &cursor[s_idx..next_anchor];
                let start = seg.find('>')? + 1;
                let end = seg[start..].find('<')?;
                Some(strip_html_tags(&seg[start..start + end]))
            })
            .unwrap_or_default();

        results.push(json!({
            "name": title,
            "filename": "",
            "type": "page",
            "version": "",
            "size": 0,
            "description": snippet,
            "url": url,
            "isPage": true
        }));
    }
    results
}

async fn search_web_internet(query: &str, timeout: Duration, max_items: usize) -> Vec<Value> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let q = format!("{trimmed} download");
    let encoded = urlencoding::encode(&q);
    let search_url = format!("{DEFAULT_DDG_HTML_URL}?q={encoded}");
    let entry = json!({ "url": search_url });
    let Ok(html) = fetch_entry(&entry, "", None, timeout.min(Duration::from_secs(12)), false).await else {
        return Vec::new();
    };
    parse_ddg_html_results(&html, max_items)
}

fn parse_fdroid_search_entries(raw: &str, max_items: usize) -> Result<Vec<Value>, AppError> {
    let parsed: Value = serde_json::from_str(raw)
        .map_err(|_| AppError::Io("F-Droid search returned non-JSON".into()))?;
    let apps = parsed
        .get("apps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for app in apps.into_iter().take(max_items) {
        let name = app.get("name").and_then(Value::as_str).unwrap_or("").trim();
        let url = app.get("url").and_then(Value::as_str).unwrap_or("").trim();
        let summary = app
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if name.is_empty() || url.is_empty() {
            continue;
        }
        out.push(json!({
            "name": name,
            "filename": "",
            "type": "page",
            "version": "",
            "size": 0,
            "description": summary,
            "url": url,
            "isPage": true
        }));
    }
    Ok(out)
}

async fn fetch_source_payload(
    source: &Value,
    terms: &[String],
    timeout: Duration,
) -> Result<String, AppError> {
    let protocol = source
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or("json");
    match protocol {
        "github-release" => {
            let raw_url = source.get("url").and_then(Value::as_str).unwrap_or("");
            let resolved = resolve_github_release_url(raw_url)?;
            let mut effective = source.clone();
            if let Some(obj) = effective.as_object_mut() {
                obj.insert("url".into(), Value::String(resolved));
            }
            fetch_entry(&effective, "", None, timeout, false).await
        }
        "github-search" => {
            let query_term = terms
                .iter()
                .map(|s| s.trim())
                .find(|s| !s.is_empty())
                .unwrap_or("rayload");
            let items = search_github_releases(query_term, Some(source), timeout, 4).await?;
            serde_json::to_string(&items)
                .map_err(|e| AppError::Io(format!("Failed to serialize GitHub results: {e}")))
        }
        "mirrorz" => {
            let raw_url = source
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_MIRRORZ_URL);
            let mut effective = source.clone();
            if let Some(obj) = effective.as_object_mut() {
                obj.insert("url".into(), Value::String(raw_url.to_string()));
            }
            let raw = fetch_entry(&effective, "", None, timeout, false).await?;
            let entries = parse_mirrorz_iso_entries(&raw)?;
            serde_json::to_string(&entries)
                .map_err(|e| AppError::Io(format!("Failed to serialize MirrorZ entries: {e}")))
        }
        "fdroid" => {
            let query_term = terms
                .iter()
                .map(|s| s.trim())
                .find(|s| !s.is_empty())
                .unwrap_or("download");
            let base = source
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_FDROID_SEARCH_URL);
            let encoded = urlencoding::encode(query_term);
            let search_url = if base.contains('?') {
                format!("{base}&q={encoded}")
            } else {
                format!("{base}?q={encoded}")
            };
            let mut effective = source.clone();
            if let Some(obj) = effective.as_object_mut() {
                obj.insert("url".into(), Value::String(search_url));
            }
            let raw = fetch_entry(&effective, "", None, timeout, false).await?;
            let entries = parse_fdroid_search_entries(&raw, 8)?;
            serde_json::to_string(&entries)
                .map_err(|e| AppError::Io(format!("Failed to serialize F-Droid entries: {e}")))
        }
        _ => fetch_entry(source, "", None, timeout, false).await,
    }
}

struct LlmChatReply {
    content: String,
    thinking: Option<String>,
}

async fn call_llm_chat(
    config: &Value,
    system_prompt: &str,
    user_prompt: &str,
    enable_native_search: bool,
) -> Result<LlmChatReply, AppError> {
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
    let timeout = config_timeout(config);
    let azure_ver = config
        .get("apiVersion")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_AZURE_API_VERSION);

    let (path, payload) = match provider {
        "claude" | "anthropic" => {
            let mut body = json!({
                "model": model,
                "system": system_prompt,
                "max_tokens": 900,
                "messages": [{ "role": "user", "content": user_prompt }]
            });
            if enable_native_search {
                body["tools"] = json!([{ "type": "web_search_20250305", "name": "web_search", "max_uses": 3 }]);
            }
            ("/messages".to_string(), body)
        }
        "azure" => (
            format!("/chat/completions?api-version={}", urlencoding::encode(azure_ver)),
            json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            }),
        ),
        "alibaba" => {
            let mut body = json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            });
            if enable_native_search {
                body["enable_search"] = Value::Bool(true);
            }
            ("/chat/completions".to_string(), body)
        }
        "openrouter" => {
            let effective_model = if enable_native_search && !model.ends_with(":online") {
                format!("{model}:online")
            } else {
                model.to_string()
            };
            (
                "/chat/completions".to_string(),
                json!({
                    "model": effective_model,
                    "messages": [
                        { "role": "system", "content": system_prompt },
                        { "role": "user", "content": user_prompt }
                    ]
                }),
            )
        }
        _ => (
            "/chat/completions".to_string(),
            json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            }),
        ),
    };
    let raw_resp = fetch_entry(config, &path, Some(&payload), timeout, true).await?;
    let resp_json: Value = serde_json::from_str(&raw_resp)
        .map_err(|_| AppError::Io("AI provider returned non-JSON response".into()))?;
    let content = match provider {
        "claude" | "anthropic" => resp_json
            .get("content")
            .and_then(Value::as_array)
            .and_then(|blocks| {
                blocks.iter().rev().find_map(|b| {
                    (b.get("type").and_then(Value::as_str) == Some("text"))
                        .then(|| b.get("text").and_then(Value::as_str))
                        .flatten()
                })
            }),
        _ => resp_json
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str),
    }
    .ok_or_else(|| AppError::Io("AI provider response missing completion content".into()))?;
    let thinking = match provider {
        "claude" | "anthropic" => resp_json
            .get("content")
            .and_then(Value::as_array)
            .and_then(|blocks| {
                let parts: Vec<&str> = blocks
                    .iter()
                    .filter(|b| b.get("type").and_then(Value::as_str) == Some("thinking"))
                    .filter_map(|b| b.get("thinking").and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                (!parts.is_empty()).then(|| parts.join("\n"))
            }),
        _ => resp_json
            .pointer("/choices/0/message/reasoning_content")
            .or_else(|| resp_json.pointer("/choices/0/message/reasoning"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    };
    Ok(LlmChatReply {
        content: content.to_string(),
        thinking,
    })
}

fn extract_json_array(raw: &str) -> Result<Vec<Value>, AppError> {
    let trimmed = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(trimmed) {
        return Ok(arr);
    }
    if let (Some(start), Some(end)) = (trimmed.find('['), trimmed.rfind(']')) {
        if start < end {
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&trimmed[start..=end]) {
                return Ok(arr);
            }
        }
    }
    Err(AppError::Io("AI web search did not return a JSON array".into()))
}

/// Runs AI Web Search:
/// - Providers with built-in web search (`anthropic`, `alibaba`, `openrouter`)
///   attempt native search first.
/// - Providers without built-in search (`deepseek`, `ollama`, `siliconflow`,
///   `openai` chat-completions, `custom`, or native fallback) gather real
///   downloadable candidates via GitHub Releases search and ask the user's LLM
///   to rank and select the best matches strictly from real URLs (zero
///   hallucination).
async fn run_ai_web_search(
    config: &Value,
    query: &str,
    terms: &[String],
    platform: &str,
) -> Result<String, AppError> {
    let provider = config
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("openai");
    let timeout = config_timeout(config);

    // 1. Try native provider web search where supported
    if matches!(provider, "anthropic" | "claude" | "alibaba" | "openrouter") {
        let prompt = format!("User request: {query}\nTarget platform: {platform}");
        if let Ok(reply) = call_llm_chat(config, NATIVE_WEB_SEARCH_RULES, &prompt, true).await {
            if let Ok(mut items) = extract_json_array(&reply.content) {
                if !items.is_empty() {
                    if let Some(ref thinking) = reply.thinking {
                        for item in &mut items {
                            if let Some(obj) = item.as_object_mut() {
                                obj.entry("thinking")
                                    .or_insert_with(|| Value::String(thinking.clone()));
                            }
                        }
                    }
                    return serde_json::to_string(&items)
                        .map_err(|e| AppError::Io(format!("Serialize web search failed: {e}")));
                }
            }
        }
    }

    // 2. Grounded live search (GitHub Releases + general internet/forum web search)
    //    -> LLM relevance & safety audit (gives DeepSeek, Ollama, SiliconFlow, etc.
    //    real official-site and niche-forum discovery with zero URL hallucination).
    let search_term = terms
        .iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty() && s.chars().any(|c| c.is_ascii_alphabetic()))
        .or_else(|| terms.iter().map(|s| s.trim()).find(|s| !s.is_empty()))
        .unwrap_or(query);
    let (gh_res, web_candidates) = tokio::join!(
        search_github_releases(search_term, None, timeout, 4),
        search_web_internet(query, timeout, 8),
    );
    let mut raw_candidates = gh_res.unwrap_or_default();
    // One-hop direct-link expansion across GitHub, Gitee, GitLab, Codeberg,
    // SourceForge, F-Droid, official download pages, and mirror directories.
    let expanded_direct = expand_page_candidates(&web_candidates, timeout, 3).await;
    raw_candidates.extend(expanded_direct);
    raw_candidates.extend(web_candidates);
    if raw_candidates.is_empty() {
        return Ok("[]".into());
    }

    let allowed_urls: std::collections::HashSet<String> = raw_candidates
        .iter()
        .filter_map(|c| c.get("url").and_then(Value::as_str).map(str::to_string))
        .collect();
    let snippet = serde_json::to_string(&raw_candidates.iter().take(24).collect::<Vec<_>>())
        .unwrap_or_else(|_| "[]".into());
    let user_prompt = format!(
        "User query: {query}\nTarget platform: {platform}\nReal search results JSON:\n{snippet}"
    );

    match call_llm_chat(config, WEB_EXTRACT_RULES, &user_prompt, false).await {
        Ok(reply) => {
            // Respect the LLM's explicit rejection (`[]`) instead of dumping
            // unvetted GitHub search results back to the user.
            let mut verified =
                select_verified_web_candidates(&reply.content, &allowed_urls).unwrap_or_default();
            if let Some(ref thinking) = reply.thinking {
                for item in &mut verified {
                    if let Some(obj) = item.as_object_mut() {
                        obj.entry("thinking")
                            .or_insert_with(|| Value::String(thinking.clone()));
                    }
                }
            }
            serde_json::to_string(&verified)
                .map_err(|e| AppError::Io(format!("Serialize web search failed: {e}")))
        }
        Err(_) => Ok("[]".into()),
    }
}

fn parse_content_disposition_filename(header: &str) -> Option<String> {
    for part in header.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("filename*=") {
            let cleaned = val.trim_matches('"');
            if let Some((_, encoded)) = cleaned.split_once("''") {
                if let Ok(decoded) = urlencoding::decode(encoded) {
                    let s = decoded.trim().to_string();
                    if !s.is_empty() {
                        return Some(s);
                    }
                }
            }
        }
        if let Some(val) = trimmed.strip_prefix("filename=") {
            let s = val.trim().trim_matches('"').to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

/// Verifies a candidate download URL with a lightweight HEAD (fallback Range GET)
/// probe so the Download Approval Modal can show real reachability, final host,
/// content size, HTML-page vs direct-file classification, and executable warning.
async fn verify_candidate_url(raw_url: &str, timeout: Duration) -> Result<Value, AppError> {
    let started = Instant::now();
    let parsed = Url::parse(raw_url.trim())
        .map_err(|_| AppError::InvalidInput("Invalid download URL".into()))?;
    if !matches!(parsed.scheme(), "https" | "http")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(AppError::InvalidInput("Unsupported or unsafe download URL".into()));
    }
    let client = build_client(&parsed, timeout.min(Duration::from_secs(12)), true)?;
    let resp = match client.head(parsed.clone()).send().await {
        Ok(r) if r.status().as_u16() == 405 || r.status().as_u16() == 403 => {
            client.get(parsed.clone()).header("Range", "bytes=0-0").send().await
        }
        other => other,
    };
    let latency_ms = started.elapsed().as_millis() as u64;
    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            let reachable = r.status().is_success() || status == 206;
            let final_url = r.url().to_string();
            let final_host = r.url().host_str().unwrap_or("").to_string();
            let is_https = r.url().scheme() == "https";
            let content_type = r
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let content_length = r
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.rsplit('/').next())
                .and_then(|n| n.parse::<u64>().ok())
                .or_else(|| {
                    r.headers()
                        .get(reqwest::header::CONTENT_LENGTH)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|n| n.parse::<u64>().ok())
                })
                .unwrap_or(0);
            let filename = r
                .headers()
                .get(reqwest::header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_disposition_filename)
                .or_else(|| {
                    r.url()
                        .path_segments()
                        .and_then(|s| s.last())
                        .and_then(|seg| urlencoding::decode(seg).ok())
                        .map(|s| s.into_owned())
                        .filter(|s| !s.is_empty())
                })
                .unwrap_or_default();
            let is_html_page = content_type.to_ascii_lowercase().contains("text/html");
            let ext = filename
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_executable = matches!(
                ext.as_str(),
                "exe" | "msi" | "apk" | "bat" | "cmd" | "ps1" | "sh" | "dmg" | "appimage"
            );
            Ok(json!({
                "reachable": reachable,
                "status": status,
                "latencyMs": latency_ms,
                "finalUrl": final_url,
                "finalHost": final_host,
                "isHttps": is_https,
                "contentType": content_type,
                "contentLength": content_length,
                "filename": filename,
                "isHtmlPage": is_html_page,
                "isExecutable": is_executable
            }))
        }
        Err(err) => Ok(json!({
            "reachable": false,
            "status": 0,
            "latencyMs": latency_ms,
            "finalUrl": parsed.to_string(),
            "finalHost": parsed.host_str().unwrap_or(""),
            "isHttps": parsed.scheme() == "https",
            "contentType": "",
            "contentLength": 0,
            "filename": "",
            "isHtmlPage": false,
            "isExecutable": false,
            "error": err.to_string()
        })),
    }
}

async fn fetch_provider_models(config: &Value) -> Result<Vec<String>, AppError> {
    let provider = config
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("openai");
    let timeout = config_timeout(config);
    let path = match provider {
        "azure" => {
            let ver = config
                .get("apiVersion")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_AZURE_API_VERSION);
            format!("/models?api-version={}", urlencoding::encode(ver))
        }
        _ => "/models".to_string(),
    };
    let raw = fetch_entry(config, &path, None, timeout, true).await?;
    let doc: Value = serde_json::from_str(&raw)
        .map_err(|_| AppError::Io("Models endpoint returned non-JSON".into()))?;
    let mut ids: Vec<String> = doc
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| doc.get("models").and_then(Value::as_array))
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    item.get("id")
                        .or_else(|| item.get("name"))
                        .and_then(Value::as_str)
                        .map(|s| s.trim().to_string())
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

async fn test_provider_connection(config: &Value) -> Result<Value, AppError> {
    let started = Instant::now();
    let provider = config
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("openai");
    let model = config
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");

    if !model.is_empty() {
        match call_llm_chat(config, INTENT_SYSTEM_RULES, "Rayload", false).await {
            Ok(_) => Ok(json!({
                "ok": true,
                "latencyMs": started.elapsed().as_millis() as u64,
                "message": format!("Connected ({provider} · {model})")
            })),
            Err(err) => Ok(json!({
                "ok": false,
                "latencyMs": started.elapsed().as_millis() as u64,
                "message": err.to_string()
            })),
        }
    } else {
        match fetch_provider_models(config).await {
            Ok(models) => Ok(json!({
                "ok": true,
                "latencyMs": started.elapsed().as_millis() as u64,
                "modelCount": models.len(),
                "message": format!("Connected ({} models available)", models.len())
            })),
            Err(err) => Ok(json!({
                "ok": false,
                "latencyMs": started.elapsed().as_millis() as u64,
                "message": err.to_string()
            })),
        }
    }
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
        "trust_domain" => {
            let domain = request
                .get("domain")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty() && s.len() <= 253)
                .ok_or_else(|| AppError::InvalidInput("Domain is required".into()))?;
            let list = config
                .as_object_mut()
                .ok_or_else(|| AppError::Io("Invalid config object".into()))?
                .entry("trustedDomains")
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Some(arr) = list.as_array_mut() {
                if !arr.iter().any(|v| v.as_str() == Some(domain.as_str())) {
                    arr.push(Value::String(domain));
                }
            }
            let serialized = serde_json::to_string(&config)
                .map_err(|e| AppError::Io(format!("Failed to serialize AI config: {e}")))?;
            vault.set_secret(AI_VAULT_KEY, &serialized)?;
            Ok("ok".into())
        }
        "test" => {
            let effective = merge_runtime_config(&config, request.get("config"));
            let result = test_provider_connection(&effective).await?;
            serde_json::to_string(&result)
                .map_err(|e| AppError::Io(format!("Failed to serialize test result: {e}")))
        }
        "models" => {
            let effective = merge_runtime_config(&config, request.get("config"));
            let models = fetch_provider_models(&effective).await?;
            serde_json::to_string(&models)
                .map_err(|e| AppError::Io(format!("Failed to serialize models: {e}")))
        }
        "model" => {
            let text = request
                .get("text")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::InvalidInput("Search text is required".into()))?;
            call_llm_chat(&config, INTENT_SYSTEM_RULES, text, false)
                .await
                .map(|reply| reply.content)
        }
        "web_search" => {
            let query = request
                .get("text")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::InvalidInput("Search text is required".into()))?;
            let terms: Vec<String> = request
                .get("terms")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let platform = request
                .get("platform")
                .and_then(Value::as_str)
                .unwrap_or("desktop");
            run_ai_web_search(&config, query, &terms, platform).await
        }
        "verify_candidate" => {
            let url = request
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::InvalidInput("Missing candidate url".into()))?;
            let res = verify_candidate_url(url, config_timeout(&config)).await?;
            serde_json::to_string(&res)
                .map_err(|e| AppError::Io(format!("Failed to serialize verification result: {e}")))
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
            let terms: Vec<String> = request
                .get("terms")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            fetch_source_payload(source, &terms, config_timeout(&config)).await
        }
        "test_source" => {
            let started = Instant::now();
            let mut src = request
                .get("source")
                .cloned()
                .ok_or_else(|| AppError::InvalidInput("Missing source object".into()))?;
            if src
                .get("secret")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .is_empty()
                && src.get("saved").and_then(Value::as_bool).unwrap_or(false)
            {
                if let Some(src_id) = src.get("id").and_then(Value::as_str) {
                    if let Some(prev) = config
                        .get("sources")
                        .and_then(Value::as_array)
                        .and_then(|arr| {
                            arr.iter()
                                .find(|p| p.get("id").and_then(Value::as_str) == Some(src_id))
                        })
                    {
                        if let (Some(prev_sec), Some(obj)) = (
                            prev.get("secret").and_then(Value::as_str),
                            src.as_object_mut(),
                        ) {
                            obj.insert("secret".into(), Value::String(prev_sec.to_string()));
                        }
                    }
                }
            }
            let payload_res =
                fetch_source_payload(&src, &["rayload".into()], config_timeout(&config)).await;
            let result = match payload_res {
                Ok(raw) => {
                    let count = serde_json::from_str::<Value>(&raw)
                        .ok()
                        .map(|v| {
                            if let Some(arr) = v.as_array() {
                                arr.len()
                            } else if let Some(assets) = v.get("assets").and_then(Value::as_array) {
                                assets.len()
                            } else {
                                1
                            }
                        })
                        .unwrap_or(0);
                    json!({
                        "ok": true,
                        "latencyMs": started.elapsed().as_millis() as u64,
                        "count": count,
                        "message": format!("OK ({count} items)")
                    })
                }
                Err(err) => json!({
                    "ok": false,
                    "latencyMs": started.elapsed().as_millis() as u64,
                    "count": 0,
                    "message": err.to_string()
                }),
            };
            serde_json::to_string(&result)
                .map_err(|e| AppError::Io(format!("Failed to serialize source test: {e}")))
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

    async fn mock_models() -> Json<Value> {
        Json(json!({
            "data": [
                { "id": "gpt-4o-mini" },
                { "id": "deepseek-chat" }
            ]
        }))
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

    async fn mock_mirrorz() -> Json<Value> {
        Json(json!({
            "site": { "abbr": "TUNA", "url": "https://mirrors.tuna.tsinghua.edu.cn" },
            "info": [{
                "distro": "Ubuntu",
                "category": "os",
                "urls": [{ "name": "24.04.1 LTS (amd64)", "url": "/ubuntu-releases/24.04.1/ubuntu-24.04.1-desktop-amd64.iso" }]
            }]
        }))
    }

    async fn mock_file_download(AxumState(state): AxumState<MockFileState>) -> Vec<u8> {
        state.payload
    }

    #[tokio::test]
    async fn end_to_end_local_mock_openai_search_verify_and_trust_domain() {
        let openai_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind openai");
        let openai_addr = openai_listener.local_addr().expect("openai addr");
        let openai_app = Router::new()
            .route("/v1/chat/completions", post(mock_openai_chat))
            .route("/v1/models", get(mock_models));
        tokio::spawn(async move {
            let _ = axum::serve(openai_listener, openai_app).await;
        });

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
            .route("/mirrorz.json", get(mock_mirrorz))
            .route("/files/rayload-demo-pkg-1.0.6.bin", get(mock_file_download))
            .with_state(file_state);
        tokio::spawn(async move {
            let _ = axum::serve(file_listener, file_app).await;
        });

        let vault = InMemorySecretVault::default();
        let tmp_dl = tempfile::tempdir().expect("temp dl");
        handle_ai_request(
            &vault,
            json!({
                "op": "save",
                "config": {
                    "provider": "openai",
                    "url": format!("http://{openai_addr}/v1"),
                    "model": "gpt-4o-mini-mock",
                    "secret": "test-local-openai-key",
                    "approvalPolicy": "always",
                    "enableWebSearch": true,
                    "enablePluginSources": true,
                    "sources": [
                        {
                            "id": "src-local",
                            "name": "Local Mock Catalog",
                            "protocol": "json",
                            "enabled": true,
                            "url": format!("{file_base}/catalog.json")
                        },
                        {
                            "id": "src-mirrorz",
                            "name": "Local MirrorZ",
                            "protocol": "mirrorz",
                            "enabled": true,
                            "url": format!("{file_base}/mirrorz.json")
                        }
                    ]
                }
            }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("save config");

        // Verify candidate HEAD probe
        let verified: Value = serde_json::from_str(
            &handle_ai_request(
                &vault,
                json!({ "op": "verify_candidate", "url": format!("{file_base}/files/rayload-demo-pkg-1.0.6.bin") }),
                Some(tmp_dl.path()),
            )
            .await
            .expect("verify candidate"),
        )
        .expect("json");
        assert_eq!(verified["reachable"], Value::Bool(true));
        assert_eq!(verified["contentLength"], Value::from(payload.len() as u64));
        assert_eq!(verified["isHtmlPage"], Value::Bool(false));

        // Verify trust_domain persists
        handle_ai_request(
            &vault,
            json!({ "op": "trust_domain", "domain": "github.com" }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("trust domain");
        let loaded: Value = serde_json::from_str(
            &handle_ai_request(&vault, json!({ "op": "load" }), Some(tmp_dl.path()))
                .await
                .expect("load"),
        )
        .expect("json");
        assert_eq!(loaded["trustedDomains"], json!(["github.com"]));
    }

    /// Optional live integration test using `DEEPSEEK_TEST_KEY` env var (never hardcoded).
    #[tokio::test]
    async fn live_deepseek_official_api_smoke_test() {
        let Ok(api_key) = std::env::var("DEEPSEEK_TEST_KEY") else {
            return;
        };
        if api_key.trim().is_empty() {
            return;
        }
        let vault = InMemorySecretVault::default();
        let tmp_dl = tempfile::tempdir().expect("temp dl");

        handle_ai_request(
            &vault,
            json!({
                "op": "save",
                "config": {
                    "provider": "deepseek",
                    "url": "https://api.deepseek.com/v1",
                    "model": "deepseek-chat",
                    "secret": api_key.trim(),
                    "timeoutSec": 30,
                    "approvalPolicy": "always",
                    "enableWebSearch": true,
                    "sources": []
                }
            }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("save deepseek config");

        // 1. Fetch models
        let models: Vec<String> = serde_json::from_str(
            &handle_ai_request(&vault, json!({ "op": "models" }), Some(tmp_dl.path()))
                .await
                .expect("deepseek models"),
        )
        .expect("models json");
        assert!(models.iter().any(|m| m.contains("deepseek")));
        eprintln!("[DEEPSEEK LIVE] models: {models:?}");

        // 2. Test connection
        let test_res: Value = serde_json::from_str(
            &handle_ai_request(&vault, json!({ "op": "test" }), Some(tmp_dl.path()))
                .await
                .expect("deepseek test"),
        )
        .expect("test json");
        assert_eq!(test_res["ok"], Value::Bool(true), "test_res={test_res}");
        eprintln!("[DEEPSEEK LIVE] test: {test_res}");

        // 3. Intent extraction
        let intent_raw = handle_ai_request(
            &vault,
            json!({ "op": "model", "text": "帮我下载 yt-dlp 最新版" }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("deepseek intent");
        eprintln!("[DEEPSEEK LIVE] intent: {intent_raw}");

        // 4. Web search grounded extraction
        let web_raw = handle_ai_request(
            &vault,
            json!({
                "op": "web_search",
                "text": "下载 yt-dlp windows 版",
                "terms": ["yt-dlp"],
                "platform": "desktop"
            }),
            Some(tmp_dl.path()),
        )
        .await
        .expect("deepseek web_search");
        let items: Vec<Value> = serde_json::from_str(&web_raw).expect("web_search json");
        assert!(!items.is_empty(), "web_search returned empty");
        eprintln!("[DEEPSEEK LIVE] web_search count={}, first={}", items.len(), items[0]);

        // 5. Verify first returned URL via HEAD probe
        let first_url = items[0]["url"].as_str().expect("first url");
        let verify_res: Value = serde_json::from_str(
            &handle_ai_request(
                &vault,
                json!({ "op": "verify_candidate", "url": first_url }),
                Some(tmp_dl.path()),
            )
            .await
            .expect("verify_candidate"),
        )
        .expect("verify json");
        eprintln!("[DEEPSEEK LIVE] verify_candidate: {verify_res}");
        assert_eq!(verify_res["reachable"], Value::Bool(true));
    }

    #[test]
    fn github_search_query_scopes_to_name_and_strips_chinese_filler() {
        assert_eq!(
            build_github_search_query("下载debian 13 lts版本").as_deref(),
            Some("debian in:name")
        );
        assert_eq!(
            build_github_search_query("yt-dlp windows x64").as_deref(),
            Some("yt-dlp in:name")
        );
        assert_eq!(build_github_search_query("   "), None);
    }

    #[test]
    fn verified_web_candidates_respects_empty_llm_rejection() {
        let allowed: std::collections::HashSet<String> = [
            "https://github.com/example/spam/releases/download/v1/spam.whl".to_string(),
        ]
        .into_iter()
        .collect();
        let rejected = select_verified_web_candidates("[]", &allowed).expect("valid empty array");
        assert!(rejected.is_empty());

        let hallucinated = select_verified_web_candidates(
            r#"[{"name":"fake","url":"https://evil.example/fake.exe"}]"#,
            &allowed,
        )
        .expect("valid array");
        assert!(hallucinated.is_empty());
    }

    #[test]
    fn parses_duckduckgo_html_results_and_decodes_uddg_urls() {
        let html = r##"
          <div class="result">
            <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fforum.example.org%2Fthread%2F123&amp;rut=abc">Niche Tool <b>v2.1</b> Official Thread</a>
            <a class="result__snippet" href="#">Original release post by author on forum.</a>
          </div>
          <div class="result">
            <a class="result__a" href="https://www.debian.org/distrib/">Debian Official Downloads</a>
            <div class="result__snippet">Official Debian 13 ISO images.</div>
          </div>
        "##;
        let items = parse_ddg_html_results(html, 5);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["url"], "https://forum.example.org/thread/123");
        assert_eq!(items[0]["name"], "Niche Tool v2.1 Official Thread");
        assert_eq!(items[0]["description"], "Original release post by author on forum.");
        assert_eq!(items[1]["url"], "https://www.debian.org/distrib/");
    }

    #[test]
    fn parses_fdroid_search_results() {
        let raw = r#"{"apps":[{"name":"Termux","summary":"Terminal emulator","url":"https://f-droid.org/packages/com.termux/"}]}"#;
        let items = parse_fdroid_search_entries(raw, 5).expect("fdroid parse");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["name"], "Termux");
        assert_eq!(items[0]["url"], "https://f-droid.org/packages/com.termux/");
    }

    #[test]
    fn classifies_open_source_hosts_for_direct_link_expansion() {
        assert_eq!(
            classify_open_source_url("https://github.com/shiwushuifeng/Rayload/releases"),
            Some(OpenSourceHostKind::GitHub("shiwushuifeng/Rayload".into()))
        );
        assert_eq!(
            classify_open_source_url("https://gitee.com/foo/bar/releases"),
            Some(OpenSourceHostKind::Gitee("foo/bar".into()))
        );
        assert_eq!(
            classify_open_source_url("https://gitlab.com/group/sub/proj/-/releases"),
            Some(OpenSourceHostKind::GitLab {
                host: "gitlab.com".into(),
                project_path: "group/sub/proj".into()
            })
        );
        assert_eq!(
            classify_open_source_url("https://codeberg.org/org/tool"),
            Some(OpenSourceHostKind::Codeberg("org/tool".into()))
        );
        assert_eq!(
            classify_open_source_url("https://sourceforge.net/projects/sevenzip/files/"),
            Some(OpenSourceHostKind::SourceForge("sevenzip".into()))
        );
        assert_eq!(
            classify_open_source_url("https://www.debian.org/distrib/"),
            Some(OpenSourceHostKind::GenericPage)
        );
    }

    #[test]
    fn parses_gitlab_and_sourceforge_and_html_direct_download_links() {
        let gl = r#"[{"tag_name":"v2.0","assets":{"links":[{"name":"app-win64.exe","direct_asset_url":"https://gitlab.com/g/p/-/releases/v2.0/downloads/app-win64.exe"}]}}]"#;
        let gl_items = parse_gitlab_release_entries(gl, "g/p", 5);
        assert_eq!(gl_items.len(), 1);
        assert_eq!(gl_items[0]["filename"], "app-win64.exe");
        assert_eq!(gl_items[0]["isPage"], Value::Bool(false));

        let sf = r#"{"platform_releases":{"windows":{"filename":"/7z2409-x64.exe","url":"https://sourceforge.net/projects/sevenzip/files/7z2409-x64.exe/download","bytes":1600000}}}"#;
        let sf_items = parse_sourceforge_best_release(sf, "sevenzip");
        assert_eq!(sf_items.len(), 1);
        assert_eq!(sf_items[0]["filename"], "7z2409-x64.exe");
        assert_eq!(sf_items[0]["size"], 1600000);

        let html = r##"
          <a href="debian-13.0.0-amd64-netinst.iso">Debian ISO</a>
          <a href="debian-13.0.0-amd64-netinst.iso.sha256">Checksum</a>
          <a href="https://f-droid.org/repo/com.termux_118.apk">Termux APK</a>
        "##;
        let html_items = extract_direct_download_links_from_html(
            "https://mirrors.ustc.edu.cn/debian-cd/current/amd64/iso-cd/",
            html,
            5,
        );
        assert_eq!(html_items.len(), 2);
        assert_eq!(
            html_items[0]["url"],
            "https://mirrors.ustc.edu.cn/debian-cd/current/amd64/iso-cd/debian-13.0.0-amd64-netinst.iso"
        );
        assert_eq!(html_items[1]["url"], "https://f-droid.org/repo/com.termux_118.apk");
    }
}
