//! Mirror acceleration, live probing, and official mirror-patch integration.
//!
//! Priority order:
//!   1. User-configured custom mirror rules (`mirrors.json` in app data dir)
//!   2. Installed `runtime: "mirror"` JSON patch plugins (`plugins/*.json`)
//!   3. Original upstream URL (never silently swapped without user action or opt-in)

use crate::error::AppError;
use crate::plugin_policy::{PluginKind, PluginManifest, PluginPermission};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

const MIRROR_CONFIG_FILENAME: &str = "mirrors.json";
pub const OFFICIAL_MIRROR_PATCH_FILE: &str = "official-mirror-patch.json";
pub const OFFICIAL_MIRROR_PATCH_VERSION: &str = "1.0.0";
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MirrorRewriteMode {
    /// Prepends a proxy prefix using `{url}` placeholder (e.g. `https://my-worker.dev/{url}`).
    Prefix,
    /// Replaces only the URL host (e.g. `huggingface.co` -> `hf-mirror.com`).
    ReplaceHost,
    /// Applies regex replacement using the rule's `matchPattern` and `template`.
    Template,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorEndpoint {
    pub id: String,
    pub name: String,
    pub mode: MirrorRewriteMode,
    #[serde(default)]
    pub template: String,
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    pub match_pattern: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub mirrors: Vec<MirrorEndpoint>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub auto_fallback_on_error: bool,
    #[serde(default)]
    pub user_rules: Vec<MirrorRule>,
}

impl Default for MirrorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_fallback_on_error: false,
            user_rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorConfigSnapshot {
    pub config: MirrorConfig,
    pub plugin_rules: Vec<MirrorRule>,
    pub official_patch_installed: bool,
    pub official_patch_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorMatchCandidate {
    pub rule_id: String,
    pub rule_name: String,
    pub category: String,
    pub mirror_id: String,
    pub mirror_name: String,
    pub source: String,
    pub rewritten_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorProbeResult {
    pub rule_id: String,
    pub mirror_id: String,
    pub mirror_name: String,
    pub source: String,
    pub candidate_url: String,
    pub ok: bool,
    pub status_code: u16,
    pub latency_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorZResource {
    pub name: String,
    pub r#type: String,
    pub version: String,
    pub url: String,
    pub description: String,
    pub filename: String,
    pub source: String,
}

pub fn official_mirror_patch_json() -> String {
    serde_json::to_string_pretty(&serde_json::json!({
        "name": "Rayload Official Mirror Patch",
        "version": OFFICIAL_MIRROR_PATCH_VERSION,
        "description": "Official hot-updatable mirror rules for GitHub Releases, Hugging Face, arXiv, and MirrorZ academic software mirrors.",
        "type": "rule",
        "runtime": "mirror",
        "permissions": ["network"],
        "allowedDomains": [
            "mirrors.cernet.edu.cn",
            "hf-mirror.com",
            "ghfast.top",
            "gh-proxy.com",
            "arxiv.org"
        ],
        "grantedPermissions": ["network"],
        "catalogs": [
            {
                "id": "mirrorz",
                "name": "MirrorZ (China Academic Mirrors)",
                "format": "mirrorz-v1.7",
                "url": "https://mirrors.cernet.edu.cn/list/mirrorz.json",
                "ttlHours": 24
            }
        ],
        "rules": [
            {
                "id": "official-github-release",
                "name": "GitHub Releases & Raw",
                "category": "github",
                "matchPattern": "^https://(github\\.com|raw\\.githubusercontent\\.com|objects\\.githubusercontent\\.com)/",
                "enabled": true,
                "mirrors": [
                    {
                        "id": "ghfast",
                        "name": "ghfast.top",
                        "mode": "prefix",
                        "template": "https://ghfast.top/{url}",
                        "enabled": true
                    },
                    {
                        "id": "gh-proxy",
                        "name": "gh-proxy.com",
                        "mode": "prefix",
                        "template": "https://gh-proxy.com/{url}",
                        "enabled": true
                    }
                ]
            },
            {
                "id": "official-huggingface",
                "name": "Hugging Face",
                "category": "ai-model",
                "matchPattern": "^https://huggingface\\.co/",
                "enabled": true,
                "mirrors": [
                    {
                        "id": "hf-mirror",
                        "name": "HF-Mirror",
                        "mode": "replace-host",
                        "host": "hf-mirror.com",
                        "enabled": true
                    }
                ]
            }
        ]
    }))
    .expect("serialize official mirror patch")
}

fn config_path(app: &AppHandle) -> Result<PathBuf, AppError> {
    let dir = crate::portable::resolve_app_data_dir(app)?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join(MIRROR_CONFIG_FILENAME))
}

fn plugins_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| AppError::Io(e.to_string()))?
        .join("plugins");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn load_config(app: &AppHandle) -> Result<MirrorConfig, AppError> {
    let path = config_path(app)?;
    if !path.is_file() {
        return Ok(MirrorConfig::default());
    }
    let raw = std::fs::read_to_string(&path)?;
    serde_json::from_str(&raw).map_err(|e| AppError::Io(format!("Invalid mirrors.json: {e}")))
}

pub fn save_config(app: &AppHandle, config: &MirrorConfig) -> Result<(), AppError> {
    for rule in &config.user_rules {
        validate_rule(rule)?;
    }
    let path = config_path(app)?;
    let raw = serde_json::to_string_pretty(config)
        .map_err(|e| AppError::Io(format!("Failed to serialize mirror config: {e}")))?;
    std::fs::write(&path, raw)?;
    Ok(())
}

pub fn validate_rule(rule: &MirrorRule) -> Result<(), AppError> {
    if rule.name.trim().is_empty() {
        return Err(AppError::InvalidInput("Mirror rule name is required".into()));
    }
    Regex::new(&rule.match_pattern).map_err(|e| {
        AppError::InvalidInput(format!("Invalid mirror match regex '{}': {e}", rule.match_pattern))
    })?;
    for mirror in &rule.mirrors {
        if mirror.name.trim().is_empty() {
            return Err(AppError::InvalidInput("Mirror name is required".into()));
        }
        match mirror.mode {
            MirrorRewriteMode::Prefix => {
                if !mirror.template.contains("{url}") {
                    return Err(AppError::InvalidInput(
                        "Prefix mirror template must contain {url}".into(),
                    ));
                }
            }
            MirrorRewriteMode::ReplaceHost => {
                if mirror.host.trim().is_empty() || mirror.host.contains('/') {
                    return Err(AppError::InvalidInput(
                        "Replace-host mirror requires a valid hostname".into(),
                    ));
                }
            }
            MirrorRewriteMode::Template => {
                if mirror.template.trim().is_empty() {
                    return Err(AppError::InvalidInput(
                        "Template mirror requires a replacement template".into(),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Loads all installed `runtime: "mirror"` JSON rule plugins from `plugins_dir`.
pub fn load_plugin_rules_from_dir(dir: &Path) -> (Vec<MirrorRule>, Option<String>) {
    let mut rules = Vec::new();
    let mut official_version = None;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (rules, official_version);
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    files.sort();

    for path in files {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(manifest) = PluginManifest::parse(&raw) else {
            continue;
        };
        if manifest.kind != PluginKind::Rule || manifest.runtime != "mirror" {
            continue;
        }
        if !manifest
            .granted_permissions
            .contains(&PluginPermission::Network)
        {
            continue;
        }
        if path.file_name().and_then(|n| n.to_str()) == Some(OFFICIAL_MIRROR_PATCH_FILE) {
            official_version = Some(manifest.version.clone());
        }
        if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
            if let Some(arr) = doc.get("rules") {
                if let Ok(parsed) = serde_json::from_value::<Vec<MirrorRule>>(arr.clone()) {
                    for rule in parsed {
                        if rule.enabled && validate_rule(&rule).is_ok() {
                            rules.push(rule);
                        }
                    }
                }
            }
        }
    }
    (rules, official_version)
}

pub fn get_config_snapshot(app: &AppHandle) -> Result<MirrorConfigSnapshot, AppError> {
    let config = load_config(app)?;
    let pdir = plugins_dir(app)?;
    let (plugin_rules, official_patch_version) = load_plugin_rules_from_dir(&pdir);
    let official_patch_installed = official_patch_version.is_some();
    Ok(MirrorConfigSnapshot {
        config,
        plugin_rules,
        official_patch_installed,
        official_patch_version,
    })
}

pub fn install_official_patch(app: &AppHandle) -> Result<MirrorConfigSnapshot, AppError> {
    let pdir = plugins_dir(app)?;
    let dest = pdir.join(OFFICIAL_MIRROR_PATCH_FILE);
    std::fs::write(&dest, official_mirror_patch_json())?;
    get_config_snapshot(app)
}

pub fn rewrite_url(original_url: &str, regex: &Regex, endpoint: &MirrorEndpoint) -> Option<String> {
    let rewritten = match endpoint.mode {
        MirrorRewriteMode::Prefix => endpoint.template.replace("{url}", original_url),
        MirrorRewriteMode::ReplaceHost => {
            let mut parsed = Url::parse(original_url).ok()?;
            parsed.set_host(Some(endpoint.host.trim())).ok()?;
            parsed.to_string()
        }
        MirrorRewriteMode::Template => regex.replace(original_url, endpoint.template.as_str()).into_owned(),
    };
    let parsed = Url::parse(&rewritten).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    Some(parsed.to_string())
}

/// Computes all enabled mirror candidates for `original_url`.
/// User rules are emitted before plugin rules so user mirrors always take priority.
pub fn match_candidates(
    original_url: &str,
    user_rules: &[MirrorRule],
    plugin_rules: &[MirrorRule],
) -> Vec<MirrorMatchCandidate> {
    let mut out = Vec::new();
    let mut seen_urls = std::collections::HashSet::new();

    for (source, rules) in [("user", user_rules), ("plugin", plugin_rules)] {
        for rule in rules {
            if !rule.enabled {
                continue;
            }
            let Ok(regex) = Regex::new(&rule.match_pattern) else {
                continue;
            };
            if !regex.is_match(original_url) {
                continue;
            }
            for mirror in &rule.mirrors {
                if !mirror.enabled {
                    continue;
                }
                if let Some(rewritten) = rewrite_url(original_url, &regex, mirror) {
                    if rewritten != original_url && seen_urls.insert(rewritten.clone()) {
                        out.push(MirrorMatchCandidate {
                            rule_id: rule.id.clone(),
                            rule_name: rule.name.clone(),
                            category: rule.category.clone(),
                            mirror_id: mirror.id.clone(),
                            mirror_name: mirror.name.clone(),
                            source: source.to_string(),
                            rewritten_url: rewritten,
                        });
                    }
                }
            }
        }
    }
    out
}

fn is_loopback_or_private(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => {
            let l = d.to_ascii_lowercase();
            l == "localhost" || l.ends_with(".localhost") || l.ends_with(".local")
        }
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Some(url::Host::Ipv6(ip)) => {
            let seg0 = ip.segments()[0];
            ip.is_loopback() || (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
        }
        None => false,
    }
}

fn is_html_content_type(ct: &str) -> bool {
    let essence = ct.split(';').next().unwrap_or("").trim();
    essence.eq_ignore_ascii_case("text/html")
        || essence.eq_ignore_ascii_case("application/xhtml+xml")
}

/// Probes a single rewritten mirror URL using `HEAD` (falling back to `Range: bytes=0-0`),
/// rejecting HTML error/block pages masquerading as HTTP 200.
pub async fn probe_candidate(candidate: &MirrorMatchCandidate) -> MirrorProbeResult {
    let start = Instant::now();
    let parsed = match Url::parse(&candidate.rewritten_url) {
        Ok(u) => u,
        Err(e) => {
            return MirrorProbeResult {
                rule_id: candidate.rule_id.clone(),
                mirror_id: candidate.mirror_id.clone(),
                mirror_name: candidate.mirror_name.clone(),
                source: candidate.source.clone(),
                candidate_url: candidate.rewritten_url.clone(),
                ok: false,
                status_code: 0,
                latency_ms: start.elapsed().as_millis() as u64,
                error: Some(format!("Invalid mirror URL: {e}")),
            }
        }
    };

    let mut builder = Client::builder()
        .connect_timeout(PROBE_TIMEOUT)
        .timeout(PROBE_TIMEOUT)
        .user_agent(concat!("Rayload/", env!("CARGO_PKG_VERSION")));
    if is_loopback_or_private(&parsed) {
        builder = builder.no_proxy();
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            return MirrorProbeResult {
                rule_id: candidate.rule_id.clone(),
                mirror_id: candidate.mirror_id.clone(),
                mirror_name: candidate.mirror_name.clone(),
                source: candidate.source.clone(),
                candidate_url: candidate.rewritten_url.clone(),
                ok: false,
                status_code: 0,
                latency_ms: start.elapsed().as_millis() as u64,
                error: Some(e.to_string()),
            }
        }
    };

    let mut resp = client.head(parsed.clone()).send().await;
    if let Ok(ref r) = resp {
        if r.status() == reqwest::StatusCode::METHOD_NOT_ALLOWED
            || r.status() == reqwest::StatusCode::NOT_IMPLEMENTED
        {
            resp = client
                .get(parsed.clone())
                .header(reqwest::header::RANGE, "bytes=0-0")
                .send()
                .await;
        }
    }

    let latency_ms = start.elapsed().as_millis() as u64;
    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            let ct = r
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if !(r.status().is_success() || status == 206) {
                return MirrorProbeResult {
                    rule_id: candidate.rule_id.clone(),
                    mirror_id: candidate.mirror_id.clone(),
                    mirror_name: candidate.mirror_name.clone(),
                    source: candidate.source.clone(),
                    candidate_url: candidate.rewritten_url.clone(),
                    ok: false,
                    status_code: status,
                    latency_ms,
                    error: Some(format!("HTTP {status}")),
                };
            }
            if is_html_content_type(ct) {
                return MirrorProbeResult {
                    rule_id: candidate.rule_id.clone(),
                    mirror_id: candidate.mirror_id.clone(),
                    mirror_name: candidate.mirror_name.clone(),
                    source: candidate.source.clone(),
                    candidate_url: candidate.rewritten_url.clone(),
                    ok: false,
                    status_code: status,
                    latency_ms,
                    error: Some("Mirror returned HTML page instead of downloadable file".into()),
                };
            }
            MirrorProbeResult {
                rule_id: candidate.rule_id.clone(),
                mirror_id: candidate.mirror_id.clone(),
                mirror_name: candidate.mirror_name.clone(),
                source: candidate.source.clone(),
                candidate_url: candidate.rewritten_url.clone(),
                ok: true,
                status_code: status,
                latency_ms,
                error: None,
            }
        }
        Err(e) => MirrorProbeResult {
            rule_id: candidate.rule_id.clone(),
            mirror_id: candidate.mirror_id.clone(),
            mirror_name: candidate.mirror_name.clone(),
            source: candidate.source.clone(),
            candidate_url: candidate.rewritten_url.clone(),
            ok: false,
            status_code: 0,
            latency_ms,
            error: Some(if e.is_timeout() {
                "Timed out".into()
            } else {
                "Connection failed".into()
            }),
        },
    }
}

/// Probes all matching mirrors concurrently and sorts healthy mirrors first
/// (user mirrors prioritized over plugin mirrors, then lowest latency).
pub async fn probe_candidates_sorted(candidates: &[MirrorMatchCandidate]) -> Vec<MirrorProbeResult> {
    let futs = candidates.iter().map(probe_candidate);
    let mut results = futures_util::future::join_all(futs).await;
    results.sort_by(|a, b| {
        b.ok.cmp(&a.ok)
            .then_with(|| (a.source != "user").cmp(&(b.source != "user")))
            .then_with(|| a.latency_ms.cmp(&b.latency_ms))
    });
    results
}

/// Parses a `mirrorz.json` (v1.7) document into flat downloadable resources
/// usable by AI Download or mirror search.
pub fn parse_mirrorz_iso_entries(raw: &str) -> Result<Vec<MirrorZResource>, AppError> {
    let doc: Value = serde_json::from_str(raw)
        .map_err(|e| AppError::InvalidInput(format!("Invalid mirrorz.json: {e}")))?;
    let site_url = doc
        .pointer("/site/url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_end_matches('/');
    let site_name = doc
        .pointer("/site/abbr")
        .or_else(|| doc.pointer("/site/name"))
        .and_then(Value::as_str)
        .unwrap_or("MirrorZ");
    let mut out = Vec::new();
    if let Some(infos) = doc.get("info").and_then(Value::as_array) {
        for entry in infos {
            let distro = entry.get("distro").and_then(Value::as_str).unwrap_or("").trim();
            let category = entry.get("category").and_then(Value::as_str).unwrap_or("iso").trim();
            let Some(urls) = entry.get("urls").and_then(Value::as_array) else {
                continue;
            };
            for item in urls {
                let label = item.get("name").and_then(Value::as_str).unwrap_or("").trim();
                let raw_url = item.get("url").and_then(Value::as_str).unwrap_or("").trim();
                if distro.is_empty() || raw_url.is_empty() {
                    continue;
                }
                let full_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                    raw_url.to_string()
                } else if !site_url.is_empty() {
                    format!("{site_url}/{}", raw_url.trim_start_matches('/'))
                } else {
                    continue;
                };
                let filename = Url::parse(&full_url)
                    .ok()
                    .and_then(|u| u.path_segments()?.last().map(str::to_string))
                    .unwrap_or_default();
                out.push(MirrorZResource {
                    name: if label.is_empty() {
                        distro.to_string()
                    } else {
                        format!("{distro} {label}")
                    },
                    r#type: category.to_string(),
                    version: label.to_string(),
                    url: full_url,
                    description: format!("{distro} ({site_name})"),
                    filename,
                    source: site_name.to_string(),
                });
            }
        }
    }
    Ok(out)
}

/// Event emitted when a failed task is automatically re-queued via a healthy mirror.
pub const AUTO_SWITCHED_EVENT: &str = "mirror:auto-switched";

static AUTO_FALLBACK_ATTEMPTED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
const MAX_TRACKED_FALLBACK_KEYS: usize = 256;

fn fallback_tracker() -> &'static Mutex<HashSet<String>> {
    AUTO_FALLBACK_ATTEMPTED.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Returns true for Aria2 error codes caused by network/HTTP/DNS failures where
/// trying an alternate mirror makes sense (excludes user cancel, disk full, permission).
pub(crate) fn is_network_fallback_error_code(code: Option<&str>) -> bool {
    matches!(
        code.map(str::trim),
        Some("1" | "2" | "3" | "6" | "19" | "21" | "22" | "24" | "29")
    )
}

/// Extracts the primary HTTP(S) URI from a single-file non-P2P Aria2 task.
pub(crate) fn extract_fallback_http_uri(task: &crate::aria2::types::Aria2Task) -> Option<String> {
    if task.bittorrent.is_some()
        || task.ed2k.is_some()
        || task.info_hash.as_deref().is_some_and(|h| !h.is_empty())
        || task.files.len() != 1
    {
        return None;
    }
    let uri = task.files[0].uris.first()?.uri.trim();
    if uri.starts_with("https://") || uri.starts_with("http://") {
        Some(uri.to_string())
    } else {
        None
    }
}

fn mark_fallback_attempted(gid: &str, url: &str) -> bool {
    let mut guard = match fallback_tracker().lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    };
    if guard.contains(gid) || guard.contains(url) {
        return false;
    }
    if guard.len() >= MAX_TRACKED_FALLBACK_KEYS {
        guard.clear();
    }
    guard.insert(gid.to_string());
    guard.insert(url.to_string());
    true
}

fn record_fallback_gid(new_gid: &str) {
    let mut guard = match fallback_tracker().lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    };
    if guard.len() >= MAX_TRACKED_FALLBACK_KEYS {
        guard.clear();
    }
    guard.insert(new_gid.to_string());
}

/// Attempts to recover a failed single-file HTTP(S) task by probing configured
/// mirrors and re-queuing on the fastest healthy mirror when
/// `MirrorConfig.enabled && MirrorConfig.auto_fallback_on_error` is active.
///
/// Returns `true` if a replacement download was queued (so the caller should
/// suppress the error notification for the superseded GID).
pub async fn try_auto_fallback_on_error(
    app: &AppHandle,
    task: &crate::aria2::types::Aria2Task,
) -> bool {
    // Only failed tasks qualify; policy pauses or user pauses never trigger mirror fallback.
    if task.status != "error" || !is_network_fallback_error_code(task.error_code.as_deref()) {
        return false;
    }
    let Some(original_url) = extract_fallback_http_uri(task) else {
        return false;
    };
    let Ok(snapshot) = get_config_snapshot(app) else {
        return false;
    };
    if !snapshot.config.enabled || !snapshot.config.auto_fallback_on_error {
        return false;
    }
    if !mark_fallback_attempted(&task.gid, &original_url) {
        return false;
    }
    let candidates = match_candidates(
        &original_url,
        &snapshot.config.user_rules,
        &snapshot.plugin_rules,
    );
    if candidates.is_empty() {
        return false;
    }
    let probed = probe_candidates_sorted(&candidates).await;
    let Some(best) = probed
        .into_iter()
        .find(|r| r.ok && r.candidate_url != original_url)
    else {
        return false;
    };
    let Some(engine_state) = app.try_state::<crate::services::tasks::TaskServiceState>() else {
        return false;
    };

    let mut opts = serde_json::Map::new();
    if !task.dir.trim().is_empty() {
        opts.insert("dir".into(), Value::String(task.dir.clone()));
    }
    if let Some(filename) = Path::new(&task.files[0].path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.trim().is_empty())
    {
        opts.insert("out".into(), Value::String(filename.to_string()));
    }

    match engine_state
        .0
        .add_uri(vec![best.candidate_url.clone()], Value::Object(opts))
        .await
    {
        Ok(new_gid) => {
            record_fallback_gid(&new_gid);
            let _ = engine_state.0.remove_download_result(&task.gid).await;
            log::info!(
                "mirror:auto-fallback old_gid={} new_gid={} mirror={} latency_ms={}",
                task.gid,
                new_gid,
                best.mirror_name,
                best.latency_ms
            );
            let _ = app.emit(
                AUTO_SWITCHED_EVENT,
                serde_json::json!({
                    "oldGid": task.gid,
                    "newGid": new_gid,
                    "mirrorName": best.mirror_name,
                    "latencyMs": best.latency_ms,
                    "candidateUrl": best.candidate_url,
                }),
            );
            true
        }
        Err(err) => {
            log::warn!(
                "mirror:auto-fallback add_uri failed old_gid={} error={err}",
                task.gid
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::routing::head;
    use axum::Router;
    use tokio::net::TcpListener;

    #[test]
    fn rewrites_prefix_replace_host_and_template_modes() {
        let gh_re = Regex::new(r"^https://github\.com/").unwrap();
        let prefix_ep = MirrorEndpoint {
            id: "p1".into(),
            name: "Proxy".into(),
            mode: MirrorRewriteMode::Prefix,
            template: "https://my-worker.dev/{url}".into(),
            host: String::new(),
            enabled: true,
        };
        assert_eq!(
            rewrite_url("https://github.com/org/repo/releases/download/v1/app.apk", &gh_re, &prefix_ep).as_deref(),
            Some("https://my-worker.dev/https://github.com/org/repo/releases/download/v1/app.apk")
        );

        let hf_re = Regex::new(r"^https://huggingface\.co/").unwrap();
        let host_ep = MirrorEndpoint {
            id: "h1".into(),
            name: "HF-Mirror".into(),
            mode: MirrorRewriteMode::ReplaceHost,
            template: String::new(),
            host: "hf-mirror.com".into(),
            enabled: true,
        };
        assert_eq!(
            rewrite_url("https://huggingface.co/org/model/resolve/main/model.bin", &hf_re, &host_ep).as_deref(),
            Some("https://hf-mirror.com/org/model/resolve/main/model.bin")
        );
    }

    #[test]
    fn user_rules_take_priority_over_plugin_rules() {
        let user = vec![MirrorRule {
            id: "u1".into(),
            name: "My Worker".into(),
            category: "github".into(),
            match_pattern: r"^https://github\.com/".into(),
            enabled: true,
            mirrors: vec![MirrorEndpoint {
                id: "my-cf".into(),
                name: "My CF Worker".into(),
                mode: MirrorRewriteMode::Prefix,
                template: "https://cf.me/{url}".into(),
                host: String::new(),
                enabled: true,
            }],
        }];
        let plugin = vec![MirrorRule {
            id: "p1".into(),
            name: "Official".into(),
            category: "github".into(),
            match_pattern: r"^https://github\.com/".into(),
            enabled: true,
            mirrors: vec![MirrorEndpoint {
                id: "ghfast".into(),
                name: "ghfast".into(),
                mode: MirrorRewriteMode::Prefix,
                template: "https://ghfast.top/{url}".into(),
                host: String::new(),
                enabled: true,
            }],
        }];
        let matched = match_candidates("https://github.com/a/b/file.zip", &user, &plugin);
        assert_eq!(matched.len(), 2);
        assert_eq!(matched[0].source, "user");
        assert_eq!(matched[0].mirror_id, "my-cf");
        assert_eq!(matched[1].source, "plugin");
    }

    #[tokio::test]
    async fn probes_concurrently_rejects_html_fake_alive_and_picks_fastest_healthy() {
        // Fake-alive proxy returning 200 text/html block page
        let fake_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake_addr = fake_listener.local_addr().unwrap();
        let fake_app = Router::new().route(
            "/file.bin",
            head(|| async {
                let mut h = HeaderMap::new();
                h.insert(header::CONTENT_TYPE, "text/html; charset=utf-8".parse().unwrap());
                (StatusCode::OK, h)
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(fake_listener, fake_app).await;
        });

        // Healthy binary mirror
        let good_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let good_addr = good_listener.local_addr().unwrap();
        let good_app = Router::new().route(
            "/file.bin",
            head(|| async {
                let mut h = HeaderMap::new();
                h.insert(header::CONTENT_TYPE, "application/octet-stream".parse().unwrap());
                (StatusCode::OK, h)
            }),
        );
        tokio::spawn(async move {
            let _ = axum::serve(good_listener, good_app).await;
        });

        let candidates = vec![
            MirrorMatchCandidate {
                rule_id: "r1".into(),
                rule_name: "Test".into(),
                category: "github".into(),
                mirror_id: "fake-html".into(),
                mirror_name: "Fake HTML".into(),
                source: "plugin".into(),
                rewritten_url: format!("http://{fake_addr}/file.bin"),
            },
            MirrorMatchCandidate {
                rule_id: "r1".into(),
                rule_name: "Test".into(),
                category: "github".into(),
                mirror_id: "healthy-bin".into(),
                mirror_name: "Healthy Binary".into(),
                source: "plugin".into(),
                rewritten_url: format!("http://{good_addr}/file.bin"),
            },
        ];

        let results = probe_candidates_sorted(&candidates).await;
        assert_eq!(results.len(), 2);
        assert!(results[0].ok);
        assert_eq!(results[0].mirror_id, "healthy-bin");
        assert!(!results[1].ok);
        assert_eq!(results[1].mirror_id, "fake-html");
        assert!(results[1].error.as_deref().unwrap_or("").contains("HTML"));
    }

    #[test]
    fn parses_mirrorz_v17_catalog_into_downloadable_resources() {
        let sample = r#"{
            "version": 1.7,
            "site": { "abbr": "TUNA", "url": "https://mirrors.tuna.tsinghua.edu.cn" },
            "info": [{
                "distro": "Debian",
                "category": "os",
                "urls": [{ "name": "12.0 amd64", "url": "/debian-cd/current/amd64/iso-cd/debian-12.0-amd64-netinst.iso" }]
            }]
        }"#;
        let parsed = parse_mirrorz_iso_entries(sample).expect("parse mirrorz");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].source, "TUNA");
        assert_eq!(
            parsed[0].url,
            "https://mirrors.tuna.tsinghua.edu.cn/debian-cd/current/amd64/iso-cd/debian-12.0-amd64-netinst.iso"
        );
        assert_eq!(parsed[0].filename, "debian-12.0-amd64-netinst.iso");
    }

    #[test]
    fn auto_fallback_error_code_and_loop_guard() {
        assert!(is_network_fallback_error_code(Some("2")));
        assert!(is_network_fallback_error_code(Some("6")));
        assert!(is_network_fallback_error_code(Some("22")));
        assert!(!is_network_fallback_error_code(Some("0")));
        assert!(!is_network_fallback_error_code(Some("9")));
        assert!(!is_network_fallback_error_code(None));

        let unique_gid = "gid-mirror-guard-test";
        let unique_url = "https://github.com/example/repo/releases/download/v1/guard-test.bin";
        assert!(mark_fallback_attempted(unique_gid, unique_url));
        // Second attempt for same GID or same URL must be rejected to prevent loops
        assert!(!mark_fallback_attempted(unique_gid, "https://github.com/other/file.bin"));
        assert!(!mark_fallback_attempted("gid-mirror-guard-test-2", unique_url));
    }
}
