//! Client side of the LAN API: pairing, signed requests, remote task tracking.
//!
//! Peer records hold the private key used to sign requests, so the file is
//! written owner-only. All crypto stays in Rust; the frontend only passes
//! addresses and credentials through Tauri commands.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use ed25519_dalek::{Signer, SigningKey};
use rand_core::OsRng;
use reqwest::{
    header::{HeaderMap, CONTENT_TYPE},
    Client,
};
use serde::{Deserialize, Serialize};

use crate::api_auth::{signing_payload, AuthService, PendingPairData};
use crate::api_server::{HistoryStats, TaskChecksum};

pub const API_PORT: u16 = 6767;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LanDiagnosticCode {
    Ok,
    InvalidAddress,
    PermissionDenied,
    SubnetMismatch,
    PortUnreachable,
    ServiceUnreachable,
    ServiceNotConfigured,
    InvalidCredentials,
    FingerprintMismatch,
    Rejected,
    TimedOut,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanProbe {
    pub address: String,
    pub name: String,
    pub arch: String,
    pub device_id: String,
    pub fingerprint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_address: Option<String>,
    pub diagnostic: LanDiagnosticCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PreparedPeer {
    pub base_address: String,
    pub remote_id: String,
    pub my_id: String,
    pub name: String,
    pub arch: String,
    pub private_key_b64: String,
    pub fingerprint: String,
    pub inbound_id: String,
    pub ticket: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairFailure {
    pub diagnostic: LanDiagnosticCode,
    pub message: String,
}

impl std::fmt::Display for PairFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerView {
    pub id: String,
    pub name: String,
    pub note: String,
    pub arch: String,
    pub address: String,
    pub fingerprint: String,
    pub online: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairResult {
    pub id: String,
    pub name: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerStatus {
    pub id: String,
    pub name: String,
    pub online: bool,
    pub download_speed: u64,
    pub active_tasks: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerHistoryStats {
    pub id: String,
    pub online: bool,
    #[serde(flatten)]
    pub stats: HistoryStats,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTaskView {
    pub device_id: String,
    pub device_name: String,
    pub gid: String,
    pub url: String,
    pub filename: String,
    pub status: String,
    pub total_length: u64,
    pub completed_length: u64,
    pub download_speed: u64,
    pub online: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub files: Vec<RemoteTaskFileView>,
    #[serde(default)]
    pub seeder: bool,
    #[serde(default)]
    pub bittorrent: bool,
    #[serde(default)]
    pub ed2k: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTaskFileView {
    pub index: String,
    pub path: String,
    pub length: u64,
    pub completed_length: u64,
    pub selected: bool,
}

pub struct RemoteFileRequest {
    pub url: String,
    pub headers: Vec<String>,
    pub filename: String,
}

#[derive(Clone, Deserialize, Serialize)]
struct Peer {
    id: String,
    /// Device id this app uses when signing requests to that peer. Older
    /// records fall back to `id`, which is what the remote registered.
    #[serde(default)]
    my_id: String,
    name: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    arch: String,
    address: String,
    private_key: String,
    fingerprint: String,
    paired_at: u64,
    #[serde(default)]
    pending: bool,
    /// Id the peer registered here when it paired back. Unpairing revokes it
    /// so the peer can no longer call this host. Empty on one-way records.
    #[serde(default)]
    inbound_id: String,
    /// One-time ticket handed to the peer; discarded when the user cancels.
    #[serde(default)]
    ticket: String,
}

#[derive(Clone, Deserialize, Serialize)]
struct RemoteTask {
    device_id: String,
    gid: String,
    url: String,
    filename: String,
    created_at: u64,
}

#[derive(Default, Deserialize, Serialize)]
struct Store {
    #[serde(default)]
    peers: Vec<Peer>,
    #[serde(default)]
    tasks: Vec<RemoteTask>,
}

/// Groups stored peers that describe the same physical device. Pairing the
/// same host through another address or port leaves a second record behind, so
/// every read path collapses them by the host identity fingerprint.
fn peer_groups(store: &Store) -> Vec<Vec<&Peer>> {
    let mut groups: Vec<Vec<&Peer>> = Vec::new();
    let mut positions: HashMap<&str, usize> = HashMap::new();
    for peer in store.peers.iter().filter(|peer| !peer.pending) {
        if peer.fingerprint.is_empty() {
            groups.push(vec![peer]);
            continue;
        }
        match positions.get(peer.fingerprint.as_str()) {
            Some(index) => groups[*index].push(peer),
            None => {
                positions.insert(peer.fingerprint.as_str(), groups.len());
                groups.push(vec![peer]);
            }
        }
    }
    groups
}

fn file_lock() -> &'static Mutex<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    &LOCK
}

fn load_locked(path: &Path) -> Result<Store, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Store::default()),
        Err(err) => return Err(format!("cannot read LAN store: {err}")),
    };
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(Store::default());
    }
    serde_json::from_slice(&bytes).map_err(|err| format!("malformed LAN store: {err}"))
}

fn save_locked(path: &Path, store: &Store) -> Result<(), String> {
    let directory = path.parent().ok_or("invalid LAN store path")?;
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(store).map_err(|error| error.to_string())?;
    let temporary = path.with_extension("json.tmp");
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(|error| error.to_string())?;
        file.write_all(&bytes).map_err(|error| error.to_string())?;
    }
    #[cfg(not(unix))]
    std::fs::write(&temporary, &bytes).map_err(|error| error.to_string())?;
    std::fs::rename(temporary, path).map_err(|error| error.to_string())
}

fn read_store(path: &Path) -> Result<Store, String> {
    let _guard = file_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    load_locked(path)
}

/// Serializes a complete read -> modify -> save transaction under `file_lock()`
/// so concurrent edits never overwrite each other and malformed files are
/// preserved untouched with an explicit error.
fn update_store<T>(
    path: &Path,
    mutate: impl FnOnce(&mut Store) -> Result<T, String>,
) -> Result<T, String> {
    let _guard = file_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut store = load_locked(path)?;
    let result = mutate(&mut store)?;
    save_locked(path, &store)?;
    Ok(result)
}

#[cfg(test)]
fn load(path: &Path) -> Store {
    read_store(path).expect("valid LAN store in test")
}

#[cfg(test)]
fn save(path: &Path, store: &Store) -> Result<(), String> {
    let _guard = file_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    save_locked(path, store)
}

fn http_client(direct: bool) -> Result<Client, String> {
    let builder = Client::builder().timeout(Duration::from_secs(10));
    let builder = if direct { builder.no_proxy() } else { builder };
    builder.build().map_err(|error| error.to_string())
}

/// Devices are reached directly first (LAN, VPN overlays, public addresses),
/// then through the system proxy. This keeps local traffic off the proxy while
/// still letting a remote device work when the proxy is the only route.
async fn send_with_fallback<F>(
    address: &str,
    timeout: Duration,
    build: F,
) -> Result<reqwest::Response, String>
where
    F: Fn(Client) -> reqwest::RequestBuilder,
{
    match build(http_client(true)?).timeout(timeout).send().await {
        Ok(response) => Ok(response),
        Err(direct_error) => build(http_client(false)?)
            .timeout(timeout)
            .send()
            .await
            .map_err(|proxy_error| {
                format!("{address}: direct failed ({direct_error}); proxy failed ({proxy_error})")
            }),
    }
}

fn base_url(address: &str) -> String {
    let address = address.trim().trim_end_matches('/');
    let with_scheme = if address.starts_with("http://") || address.starts_with("https://") {
        address.to_string()
    } else if address.starts_with('[') {
        format!("http://{address}")
    } else if address.matches(':').count() > 1 {
        format!("http://[{address}]")
    } else {
        format!("http://{address}")
    };
    let Ok(mut url) = url::Url::parse(&with_scheme) else {
        return with_scheme;
    };
    if url.port().is_none() {
        let _ = url.set_port(Some(API_PORT));
    }
    url.to_string().trim_end_matches('/').to_string()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn signing_key(peer: &Peer) -> Result<SigningKey, String> {
    let bytes = STANDARD
        .decode(&peer.private_key)
        .map_err(|_| "stored private key is not valid base64".to_string())?;
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "stored private key has the wrong length".to_string())?;
    Ok(SigningKey::from_bytes(&bytes))
}

fn signed_headers(peer: &Peer, method: &str, path: &str, body: &[u8]) -> Result<HeaderMap, String> {
    let timestamp = unix_now() as i64;
    let payload = signing_payload(method, path, timestamp, body);
    let signature = signing_key(peer)?.sign(payload.as_bytes());
    let mut headers = HeaderMap::new();
    let device = if peer.my_id.is_empty() {
        &peer.id
    } else {
        &peer.my_id
    };
    headers.insert("x-rayload-device", device.parse().map_err(|_| "device id")?);
    headers.insert(
        "x-rayload-timestamp",
        timestamp.to_string().parse().map_err(|_| "timestamp")?,
    );
    headers.insert(
        "x-rayload-signature",
        STANDARD
            .encode(signature.to_bytes())
            .parse()
            .map_err(|_| "signature")?,
    );
    Ok(headers)
}

fn classify_pair_http_error(status: u16, body: &str) -> PairFailure {
    let message = error_message(body, status);
    let diagnostic = match status {
        401 if message.contains("LAN API credentials are not configured") => {
            LanDiagnosticCode::ServiceNotConfigured
        }
        401 => LanDiagnosticCode::InvalidCredentials,
        403 => LanDiagnosticCode::Rejected,
        408 | 504 => LanDiagnosticCode::TimedOut,
        _ => LanDiagnosticCode::ServiceUnreachable,
    };
    PairFailure {
        diagnostic,
        message,
    }
}

fn empty_probe(address: String, diagnostic: LanDiagnosticCode, detail: Option<String>) -> LanProbe {
    LanProbe {
        address,
        name: String::new(),
        arch: String::new(),
        device_id: String::new(),
        fingerprint: String::new(),
        local_address: None,
        diagnostic,
        detail,
    }
}

/// Probes reachability, subnet alignment, peer identity and optional admin credentials.
pub async fn probe(address: &str, username: Option<&str>, password: Option<&str>) -> LanProbe {
    let interfaces = crate::lan_discovery::local_interfaces();
    probe_with_interfaces(address, username, password, &interfaces).await
}

async fn probe_with_interfaces(
    address: &str,
    username: Option<&str>,
    password: Option<&str>,
    interfaces: &[crate::lan_discovery::LocalInterface],
) -> LanProbe {
    let trimmed = address.trim();
    if trimmed.is_empty() {
        return empty_probe(
            String::new(),
            LanDiagnosticCode::InvalidAddress,
            Some("address is empty".into()),
        );
    }
    let base = base_url(trimmed);
    let Ok(parsed) = url::Url::parse(&base) else {
        return empty_probe(
            base,
            LanDiagnosticCode::InvalidAddress,
            Some("address could not be parsed".into()),
        );
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return empty_probe(
            base,
            LanDiagnosticCode::InvalidAddress,
            Some("unsupported URL scheme".into()),
        );
    }
    let Some(host) = parsed.host_str().filter(|host| !host.is_empty()) else {
        return empty_probe(
            base,
            LanDiagnosticCode::InvalidAddress,
            Some("address has no host".into()),
        );
    };
    let port = parsed.port_or_known_default().unwrap_or(API_PORT);
    let connect_host = host.trim_start_matches('[').trim_end_matches(']');

    let mut local_address = None;
    let mut subnet_mismatch = false;
    if let Ok(ipv4) = connect_host.parse::<std::net::Ipv4Addr>() {
        if !ipv4.is_loopback() {
            let has_v4_mask = interfaces
                .iter()
                .any(|iface| matches!(iface.ip, std::net::IpAddr::V4(_)) && iface.ipv4_netmask.is_some());
            if let Some(local) = crate::lan_discovery::matching_local_ipv4(ipv4, interfaces) {
                local_address = Some(local.to_string());
            } else if has_v4_mask {
                subnet_mismatch = true;
            }
        }
    }

    match tokio::time::timeout(
        Duration::from_millis(1500),
        tokio::net::TcpStream::connect((connect_host, port)),
    )
    .await
    {
        Ok(Ok(_stream)) => {}
        Ok(Err(error)) => {
            let diagnostic = if subnet_mismatch {
                LanDiagnosticCode::SubnetMismatch
            } else {
                LanDiagnosticCode::PortUnreachable
            };
            let mut result = empty_probe(base, diagnostic, Some(error.to_string()));
            result.local_address = local_address;
            return result;
        }
        Err(_) => {
            let diagnostic = if subnet_mismatch {
                LanDiagnosticCode::SubnetMismatch
            } else {
                LanDiagnosticCode::PortUnreachable
            };
            let mut result = empty_probe(base, diagnostic, Some("TCP connection timed out".into()));
            result.local_address = local_address;
            return result;
        }
    }

    let ping_response = send_with_fallback(&base, Duration::from_secs(4), |http| {
        http.get(format!("{base}/api/v1/ping"))
    })
    .await;
    let ping_response = match ping_response {
        Ok(response) => response,
        Err(error) => {
            let mut result = empty_probe(base, LanDiagnosticCode::ServiceUnreachable, Some(error));
            result.local_address = local_address;
            return result;
        }
    };
    if !ping_response.status().is_success() {
        let status = ping_response.status().as_u16();
        let mut result = empty_probe(
            base,
            LanDiagnosticCode::ServiceUnreachable,
            Some(format!("ping returned HTTP {status}")),
        );
        result.local_address = local_address;
        return result;
    }
    let Ok(ping) = ping_response.json::<serde_json::Value>().await else {
        let mut result = empty_probe(
            base,
            LanDiagnosticCode::ServiceUnreachable,
            Some("device returned an invalid ping".into()),
        );
        result.local_address = local_address;
        return result;
    };

    let name = ping["name"].as_str().unwrap_or(connect_host).to_string();
    let arch = ping["arch"].as_str().unwrap_or_default().to_string();
    let device_id = ping["deviceId"].as_str().unwrap_or_default().to_string();
    let fingerprint = ping["fingerprint"].as_str().unwrap_or_default().to_string();

    let mut result = LanProbe {
        address: base.clone(),
        name,
        arch,
        device_id,
        fingerprint,
        local_address,
        diagnostic: LanDiagnosticCode::Ok,
        detail: None,
    };

    if let (Some(user), Some(pass)) = (
        username.map(str::trim).filter(|value| !value.is_empty()),
        password.filter(|value| !value.is_empty()),
    ) {
        let auth_response = send_with_fallback(&base, Duration::from_secs(4), |http| {
            http.get(format!("{base}/api/v1/status"))
                .basic_auth(user, Some(pass))
        })
        .await;
        match auth_response {
            Ok(response) => {
                let status = response.status();
                if !status.is_success() {
                    let body = response.text().await.unwrap_or_default();
                    let failure = classify_pair_http_error(status.as_u16(), &body);
                    result.diagnostic = failure.diagnostic;
                    result.detail = Some(failure.message);
                }
            }
            Err(error) => {
                result.diagnostic = LanDiagnosticCode::ServiceUnreachable;
                result.detail = Some(error);
            }
        }
    }

    result
}

/// Phase 1 of pairing: validates ping, sends `/api/v1/pair`, and verifies the
/// peer fingerprint without writing `peers.json`.
pub async fn pair_request(
    address: &str,
    username: &str,
    password: &str,
    self_name: &str,
    ticket: &str,
    identity: &str,
    expected_fingerprint: Option<&str>,
) -> Result<PreparedPeer, PairFailure> {
    let base = base_url(address);
    let ping_response = send_with_fallback(&base, Duration::from_secs(4), |http| {
        http.get(format!("{base}/api/v1/ping"))
    })
    .await
    .map_err(|error| PairFailure {
        diagnostic: LanDiagnosticCode::ServiceUnreachable,
        message: format!("device did not answer: {error}"),
    })?;
    let ping: serde_json::Value = ping_response.json().await.map_err(|error| PairFailure {
        diagnostic: LanDiagnosticCode::ServiceUnreachable,
        message: format!("device returned an invalid ping: {error}"),
    })?;
    let name = ping["name"].as_str().unwrap_or(address).to_string();
    // Check the selected host before posting credentials or issuing a reverse ticket.
    if let Some(expected) = expected_fingerprint.filter(|value| !value.is_empty()) {
        if ping["fingerprint"].as_str() != Some(expected) {
            return Err(PairFailure {
                diagnostic: LanDiagnosticCode::FingerprintMismatch,
                message: "device fingerprint changed before pairing".into(),
            });
        }
    }

    let key = SigningKey::generate(&mut OsRng);
    let my_id = uuid::Uuid::new_v4().to_string();
    let public_key = STANDARD.encode(key.verifying_key().to_bytes());
    // The receiver shows a 90s approval prompt, so allow a small buffer on top.
    let request_timeout = crate::api_auth::PAIR_TTL + Duration::from_secs(5);
    let direct = http_client(true).map_err(|message| PairFailure {
        diagnostic: LanDiagnosticCode::ServiceUnreachable,
        message,
    })?;
    let callback_port = crate::lan_discovery::current_api_port().to_string();
    let response = match direct
        .post(format!("{base}/api/v1/pair"))
        .basic_auth(username, Some(password))
        .header("x-rayload-device", &my_id)
        .header("x-rayload-name", self_name)
        .header("x-rayload-public-key", &public_key)
        .header("x-rayload-identity", identity)
        .header("x-rayload-arch", std::env::consts::ARCH)
        .header("x-rayload-ticket", ticket)
        .header(crate::api_auth::CALLBACK_PORT_HEADER, &callback_port)
        .timeout(request_timeout)
        .send()
        .await
    {
        Ok(response) => response,
        Err(direct_error) if direct_error.is_timeout() => {
            return Err(PairFailure {
                diagnostic: LanDiagnosticCode::TimedOut,
                message: direct_error.to_string(),
            });
        }
        Err(direct_error) => {
            let proxied = http_client(false).map_err(|message| PairFailure {
                diagnostic: LanDiagnosticCode::ServiceUnreachable,
                message,
            })?;
            proxied
                .post(format!("{base}/api/v1/pair"))
                .basic_auth(username, Some(password))
                .header("x-rayload-device", &my_id)
                .header("x-rayload-name", self_name)
                .header("x-rayload-public-key", &public_key)
                .header("x-rayload-identity", identity)
                .header("x-rayload-arch", std::env::consts::ARCH)
                .header("x-rayload-ticket", ticket)
                .header(crate::api_auth::CALLBACK_PORT_HEADER, &callback_port)
                .timeout(request_timeout)
                .send()
                .await
                .map_err(|proxy_error| PairFailure {
                    diagnostic: if proxy_error.is_timeout() {
                        LanDiagnosticCode::TimedOut
                    } else {
                        LanDiagnosticCode::ServiceUnreachable
                    },
                    message: format!(
                        "{base}: direct failed ({direct_error}); proxy failed ({proxy_error})"
                    ),
                })?
        }
    };
    let status = response.status();
    let body = response.text().await.map_err(|error| PairFailure {
        diagnostic: LanDiagnosticCode::ServiceUnreachable,
        message: error.to_string(),
    })?;
    if !status.is_success() {
        return Err(classify_pair_http_error(status.as_u16(), &body));
    }
    let value: serde_json::Value = serde_json::from_str(&body).map_err(|error| PairFailure {
        diagnostic: LanDiagnosticCode::ServiceUnreachable,
        message: error.to_string(),
    })?;
    let fingerprint = value["fingerprint"]
        .as_str()
        .ok_or_else(|| PairFailure {
            diagnostic: LanDiagnosticCode::ServiceUnreachable,
            message: "device did not return a fingerprint".into(),
        })?
        .to_string();
    if let Some(expected) = expected_fingerprint.filter(|value| !value.is_empty()) {
        if expected != fingerprint {
            return Err(PairFailure {
                diagnostic: LanDiagnosticCode::FingerprintMismatch,
                message: "paired device reported a different fingerprint".into(),
            });
        }
    }
    // Newer hosts publish a stable id on ping; older ones omit it, so keep the
    // id this device registered under.
    let remote_id = ping["deviceId"].as_str().unwrap_or(&my_id).to_string();
    // Id the peer signs its own requests with; only newer hosts report it.
    let inbound_id = value["deviceId"].as_str().unwrap_or_default().to_string();
    let arch = ping["arch"].as_str().unwrap_or_default().to_string();

    Ok(PreparedPeer {
        base_address: base,
        remote_id,
        my_id,
        name,
        arch,
        private_key_b64: STANDARD.encode(key.to_bytes()),
        fingerprint,
        inbound_id,
        ticket: ticket.to_string(),
    })
}

/// Phase 2 of pairing: persists a completed `PreparedPeer` into `peers.json`.
pub fn commit_peer(path: &Path, prepared: PreparedPeer) -> Result<PairResult, String> {
    update_store(path, |store| {
        // Merge by host identity fingerprint BEFORE replacing address records
        // so re-pairing the same device at the same address preserves its saved
        // note and tracked tasks, while a different device at that address
        // never inherits them.
        if !prepared.fingerprint.is_empty() {
            if let Some(index) = store
                .peers
                .iter()
                .position(|peer| peer.fingerprint == prepared.fingerprint)
            {
                let previous = store.peers[index].id.clone();
                {
                    let record = &mut store.peers[index];
                    record.id = prepared.remote_id.clone();
                    record.name = prepared.name.clone();
                    record.arch = prepared.arch.clone();
                    record.address = prepared.base_address.clone();
                    record.private_key = prepared.private_key_b64.clone();
                    record.my_id = prepared.my_id.clone();
                    record.pending = true;
                    record.paired_at = unix_now();
                    // Older hosts omit `deviceId`; keep whatever we already knew.
                    if !prepared.inbound_id.is_empty() {
                        record.inbound_id = prepared.inbound_id.clone();
                    }
                    record.ticket = prepared.ticket.clone();
                }
                let mut dropped = Vec::new();
                let mut kept = Vec::with_capacity(store.peers.len());
                for peer in std::mem::take(&mut store.peers) {
                    if peer.id == prepared.remote_id {
                        kept.push(peer);
                    } else if peer.fingerprint == prepared.fingerprint {
                        dropped.push(peer.id);
                    } else if peer.address == prepared.base_address {
                        // A different device previously occupied this address; drop
                        // its stale address record without migrating its tasks.
                        continue;
                    } else {
                        kept.push(peer);
                    }
                }
                store.peers = kept;
                for task in store.tasks.iter_mut() {
                    if task.device_id == previous || dropped.contains(&task.device_id) {
                        task.device_id = prepared.remote_id.clone();
                    }
                }
                return Ok(PairResult {
                    id: prepared.remote_id,
                    name: prepared.name,
                    fingerprint: prepared.fingerprint,
                });
            }
        }

        // Different device (or legacy record without fingerprint): drop any old
        // record at the same address without inheriting its note or tasks.
        store
            .peers
            .retain(|peer| peer.address != prepared.base_address);
        store.peers.push(Peer {
            id: prepared.remote_id.clone(),
            my_id: prepared.my_id,
            name: prepared.name.clone(),
            note: String::new(),
            arch: prepared.arch,
            address: prepared.base_address,
            private_key: prepared.private_key_b64,
            fingerprint: prepared.fingerprint.clone(),
            paired_at: unix_now(),
            pending: true,
            inbound_id: prepared.inbound_id,
            ticket: prepared.ticket,
        });
        Ok(PairResult {
            id: prepared.remote_id,
            name: prepared.name,
            fingerprint: prepared.fingerprint,
        })
    })
}

/// Pairs with a remote Rayload device. The returned fingerprint must be shown
/// to the user before the device is trusted.
pub async fn pair(
    path: &Path,
    address: &str,
    username: &str,
    password: &str,
    self_name: &str,
    ticket: &str,
    identity: &str,
) -> Result<PairResult, String> {
    let prepared = pair_request(address, username, password, self_name, ticket, identity, None)
        .await
        .map_err(|failure| failure.message)?;
    commit_peer(path, prepared)
}

/// Finishes an approved incoming pairing. The initiator's key is registered
/// here, then the one-time ticket is redeemed on the initiator so it trusts
/// this device in return. No password is sent in the reverse direction.
pub async fn complete_pair(
    path: &Path,
    data: &PendingPairData,
    auth: &AuthService,
) -> Result<String, String> {
    auth.pair_named(&data.device_id, &data.name, &data.public_key)
        .map_err(|error| error.as_str().to_string())?;
    if data.ticket.is_empty() {
        return Ok(String::new());
    }

    let key = SigningKey::generate(&mut OsRng);
    let my_id = uuid::Uuid::new_v4().to_string();
    let base = base_url(&data.address);
    let body = serde_json::to_vec(&serde_json::json!({
        "ticket": data.ticket,
        "deviceId": my_id,
        "name": auth.device_name(),
        "publicKey": STANDARD.encode(key.verifying_key().to_bytes()),
    }))
    .map_err(|error| error.to_string())?;
    let response = send_with_fallback(&base, Duration::from_secs(10), |http| {
        http.post(format!("{base}/api/v1/pair/redeem"))
            .header(CONTENT_TYPE, "application/json")
            .body(body.clone())
    })
    .await;
    let response = match response {
        Ok(response) => response,
        Err(error) => {
            auth.revoke(&data.device_id);
            return Err(error);
        }
    };
    let status = response.status();
    let text = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        auth.revoke(&data.device_id);
        return Err(error_message(&text, status.as_u16()));
    }
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if value["fingerprint"].as_str() != Some(data.fingerprint.as_str()) {
        auth.revoke(&data.device_id);
        return Err("paired device reported a different fingerprint".into());
    }

    update_store(path, |store| {
        let record = Peer {
            id: data.device_id.clone(),
            my_id: my_id.clone(),
            name: data.name.clone(),
            note: String::new(),
            arch: data.arch.clone(),
            address: base,
            private_key: STANDARD.encode(key.to_bytes()),
            fingerprint: data.fingerprint.clone(),
            paired_at: unix_now(),
            pending: false,
            inbound_id: data.device_id.clone(),
            ticket: String::new(),
        };
        let existing = store.peers.iter().position(|peer| {
            peer.id == data.device_id
                || (!data.fingerprint.is_empty() && peer.fingerprint == data.fingerprint)
        });
        if let Some(index) = existing {
            let previous = store.peers[index].id.clone();
            let note = std::mem::take(&mut store.peers[index].note);
            store.peers[index] = record;
            store.peers[index].note = note;
            // Keep the tasks this side already pushed under the fresh id.
            for task in store.tasks.iter_mut() {
                if task.device_id == previous {
                    task.device_id = data.device_id.clone();
                }
            }
        } else {
            store.peers.push(record);
        }
        Ok(())
    })?;
    // The initiator revokes this id when it removes us.
    Ok(my_id)
}

pub fn confirm(path: &Path, id: &str) -> Result<(), String> {
    update_store(path, |store| {
        let Some(peer) = store.peers.iter_mut().find(|peer| peer.id == id) else {
            return Err("device not found".into());
        };
        peer.pending = false;
        Ok(())
    })
}

/// Drops a device that asked to unpair. Missing records are fine, so a retry
/// stays harmless.
pub fn remove_device(path: &Path, id: &str) -> Result<(), String> {
    update_store(path, |store| {
        // The caller knows itself by the id it signs with, which is this side's
        // record id or the id it registered here.
        let removed: Vec<String> = store
            .peers
            .iter()
            .filter(|peer| peer.id == id || peer.my_id == id || peer.inbound_id == id)
            .map(|peer| peer.id.clone())
            .collect();
        store.peers.retain(|peer| !removed.contains(&peer.id));
        store
            .tasks
            .retain(|task| !removed.contains(&task.device_id));
        Ok(())
    })
}

/// Removes a device locally and revokes its inbound trust. Returns the record
/// to tell the remote about, if any.
pub fn forget(path: &Path, id: &str, auth: &AuthService) -> Result<(), String> {
    let removed = take_peer_records(path, id)?;
    for peer in &removed {
        if !peer.inbound_id.is_empty() {
            auth.revoke(&peer.inbound_id);
        }
        auth.discard_ticket(&peer.ticket);
    }
    if let Some(peer) = removed.into_iter().next() {
        // The local card is already gone; an offline peer must not block the
        // UI, so the remote cleanup runs in the background.
        tauri::async_runtime::spawn(async move {
            if let Err(error) = revoke_remote(&peer).await {
                log::debug!(target: "lan_api", "remote unpair failed: {error}");
            }
        });
    }
    Ok(())
}

/// Drops every stored address record of one device, plus its tracked tasks.
fn take_peer_records(path: &Path, id: &str) -> Result<Vec<Peer>, String> {
    update_store(path, |store| {
        // Removing a device is idempotent: a stale list entry, an already dropped
        // peer or an offline device must never turn into a "lan_" error in the UI.
        let fingerprint = store
            .peers
            .iter()
            .find(|peer| peer.id == id)
            .map(|peer| peer.fingerprint.clone())
            .unwrap_or_default();
        let removed: Vec<Peer> = store
            .peers
            .iter()
            .filter(|peer| {
                peer.id == id || (!fingerprint.is_empty() && peer.fingerprint == fingerprint)
            })
            .cloned()
            .collect();
        store
            .peers
            .retain(|peer| !removed.iter().any(|dropped| dropped.id == peer.id));
        // Tasks of the removed device go away even when the peer record is already
        // gone, so a half-finished removal still cleans up.
        store.tasks.retain(|task| {
            task.device_id != id && !removed.iter().any(|peer| peer.id == task.device_id)
        });
        Ok(removed)
    })
}

/// Asks the peer to drop this device from its own device list. Older hosts
/// have no such endpoint and answer 404, which is ignored.
async fn revoke_remote(peer: &Peer) -> Result<(), String> {
    let base = base_url(&peer.address);
    let device = if peer.my_id.is_empty() {
        &peer.id
    } else {
        &peer.my_id
    };
    let body = serde_json::to_vec(&serde_json::json!({ "deviceId": device }))
        .map_err(|error| error.to_string())?;
    let headers = signed_headers(peer, "POST", "/api/v1/pair/revoke", &body)?;
    let response = send_with_fallback(&base, Duration::from_secs(2), |http| {
        http.post(format!("{base}/api/v1/pair/revoke"))
            .headers(headers.clone())
            .header(CONTENT_TYPE, "application/json")
            .body(body.clone())
    })
    .await?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("unpair returned {}", response.status()))
    }
}

/// Applies a local change to every stored address of one physical device.
fn update_matching(path: &Path, id: &str, update: impl Fn(&mut Peer)) -> Result<(), String> {
    update_store(path, |store| {
        let Some(peer) = store.peers.iter().find(|peer| peer.id == id) else {
            return Err("device not found".into());
        };
        let fingerprint = peer.fingerprint.clone();
        let mut found = false;
        for peer in store.peers.iter_mut() {
            if peer.id == id || (!fingerprint.is_empty() && peer.fingerprint == fingerprint) {
                update(peer);
                found = true;
            }
        }
        if !found {
            return Err("device not found".into());
        }
        Ok(())
    })
}

/// Renames a paired device locally; the remote host is not modified.
pub fn rename(path: &Path, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("device name must not be empty".into());
    }
    let name: String = name.chars().take(64).collect();
    update_matching(path, id, |peer| peer.name = name.clone())
}

/// Sets a local note for a paired device; the remote host is not modified.
pub fn set_note(path: &Path, id: &str, note: &str) -> Result<(), String> {
    let note: String = note.trim().chars().take(120).collect();
    update_matching(path, id, |peer| peer.note = note.clone())
}

pub async fn devices(path: &Path) -> Result<Vec<PeerView>, String> {
    let store = read_store(path)?;
    let mut views = Vec::new();
    for group in peer_groups(&store) {
        let mut picked = group[0];
        let mut online = false;
        for peer in group.iter().copied() {
            online = send_with_fallback(&peer.address, Duration::from_millis(1500), |http| {
                http.get(format!("{}/api/v1/ping", peer.address))
            })
            .await
            .is_ok_and(|response| response.status().is_success());
            if online {
                picked = peer;
                break;
            }
        }
        views.push(PeerView {
            id: picked.id.clone(),
            name: picked.name.clone(),
            note: picked.note.clone(),
            arch: picked.arch.clone(),
            address: picked.address.clone(),
            fingerprint: picked.fingerprint.clone(),
            online,
        });
    }
    Ok(views)
}

/// Returns true when the remote device accepts the local admin credentials.
pub async fn accepts_credentials(address: &str, username: &str, password: &str) -> bool {
    let base = base_url(address);
    send_with_fallback(address, Duration::from_millis(1500), |http| {
        http.get(format!("{base}/api/v1/status"))
            .basic_auth(username, Some(password))
    })
    .await
    .is_ok_and(|response| response.status().is_success())
}

/// Reads the live counters of every paired device for the all-devices dashboard.
pub async fn device_statuses(path: &Path) -> Result<Vec<PeerStatus>, String> {
    let store = read_store(path)?;
    let mut views = Vec::new();
    for group in peer_groups(&store) {
        let answered = first_answering::<serde_json::Value>(
            &group,
            "/api/v1/status",
            Duration::from_millis(2500),
        )
        .await;
        views.push(match answered {
            Some((peer, value)) => PeerStatus {
                id: peer.id.clone(),
                name: peer.name.clone(),
                online: true,
                download_speed: value["downloadSpeed"].as_u64().unwrap_or(0),
                active_tasks: value["activeTasks"].as_u64().unwrap_or(0) as u32,
            },
            None => {
                let peer = group[0];
                PeerStatus {
                    id: peer.id.clone(),
                    name: peer.name.clone(),
                    online: false,
                    download_speed: 0,
                    active_tasks: 0,
                }
            }
        });
    }
    Ok(views)
}

/// Queries every duplicate record of one device until one answers a signed GET.
async fn first_answering<'a, T: serde::de::DeserializeOwned>(
    group: &[&'a Peer],
    route: &str,
    timeout: Duration,
) -> Option<(&'a Peer, T)> {
    for peer in group.iter().copied() {
        let Ok(headers) = signed_headers(peer, "GET", route, b"") else {
            continue;
        };
        let Ok(response) = send_with_fallback(&peer.address, timeout, |http| {
            http.get(format!("{}{route}", peer.address))
                .headers(headers.clone())
        })
        .await
        else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(value) = response.json::<T>().await else {
            continue;
        };
        return Some((peer, value));
    }
    None
}

/// Reads compact historical aggregates from every paired device.
pub async fn device_history_stats(path: &Path) -> Result<Vec<PeerHistoryStats>, String> {
    let store = read_store(path)?;
    let mut views = Vec::new();
    for group in peer_groups(&store) {
        let answered = first_answering::<HistoryStats>(
            &group,
            "/api/v1/history-stats",
            Duration::from_millis(2500),
        )
        .await;
        views.push(match answered {
            Some((peer, stats)) => PeerHistoryStats {
                id: peer.id.clone(),
                online: true,
                stats,
            },
            None => {
                let peer = group[0];
                PeerHistoryStats {
                    id: peer.id.clone(),
                    online: false,
                    stats: HistoryStats::default(),
                }
            }
        });
    }
    Ok(views)
}

pub async fn handoff(
    path: &Path,
    device_id: &str,
    url: &str,
    filename: Option<String>,
) -> Result<RemoteTaskView, String> {
    let store = read_store(path)?;
    let peer = store
        .peers
        .iter()
        .find(|peer| peer.id == device_id && !peer.pending)
        .cloned()
        .ok_or("device is not paired")?;
    let body = serde_json::to_vec(&serde_json::json!({
        "url": url,
        "filename": filename,
    }))
    .map_err(|error| error.to_string())?;
    let headers = signed_headers(&peer, "POST", "/api/v1/handoff", &body)?;
    let response = send_with_fallback(&peer.address, Duration::from_secs(10), |http| {
        http.post(format!("{}/api/v1/handoff", peer.address))
            .headers(headers.clone())
            .header(CONTENT_TYPE, "application/json")
            .body(body.clone())
    })
    .await?;
    let status = response.status();
    let text = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(error_message(&text, status.as_u16()));
    }
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let gid = value["gid"]
        .as_str()
        .ok_or("device did not return a gid")?
        .to_string();
    let filename = filename.unwrap_or_default();

    update_store(path, |store| {
        store.tasks.push(RemoteTask {
            device_id: peer.id.clone(),
            gid: gid.clone(),
            url: url.to_string(),
            filename: filename.clone(),
            created_at: unix_now(),
        });
        Ok(())
    })?;

    Ok(RemoteTaskView {
        device_id: peer.id,
        device_name: peer.name,
        gid,
        url: url.to_string(),
        filename,
        status: "waiting".into(),
        total_length: 0,
        completed_length: 0,
        download_speed: 0,
        online: true,
        error: None,
        ..Default::default()
    })
}

pub async fn remote_tasks(path: &Path) -> Result<Vec<RemoteTaskView>, String> {
    let store = read_store(path)?;
    let mut views = Vec::new();
    for task in &store.tasks {
        let Some(peer) = store.peers.iter().find(|peer| peer.id == task.device_id) else {
            continue;
        };
        let route = format!("/api/v1/tasks/{}", task.gid);
        let offline = |error: String| RemoteTaskView {
            device_id: task.device_id.clone(),
            device_name: peer.name.clone(),
            gid: task.gid.clone(),
            url: task.url.clone(),
            filename: task.filename.clone(),
            status: "error".into(),
            total_length: 0,
            completed_length: 0,
            download_speed: 0,
            online: false,
            error: Some(error),
            ..Default::default()
        };
        let Ok(headers) = signed_headers(peer, "GET", &route, b"") else {
            views.push(offline("stored key is invalid".into()));
            continue;
        };
        match send_with_fallback(&peer.address, Duration::from_secs(10), |http| {
            http.get(format!("{}{route}", peer.address))
                .headers(headers.clone())
        })
        .await
        {
            Ok(response) if response.status().is_success() => {
                let Ok(value) = response.json::<serde_json::Value>().await else {
                    views.push(offline("invalid task response".into()));
                    continue;
                };
                views.push(RemoteTaskView {
                    device_id: task.device_id.clone(),
                    device_name: peer.name.clone(),
                    gid: task.gid.clone(),
                    url: task.url.clone(),
                    filename: value["filename"]
                        .as_str()
                        .filter(|name| !name.is_empty())
                        .unwrap_or(&task.filename)
                        .to_string(),
                    status: value["status"].as_str().unwrap_or("unknown").to_string(),
                    total_length: value["totalLength"].as_u64().unwrap_or(0),
                    completed_length: value["completedLength"].as_u64().unwrap_or(0),
                    download_speed: value["downloadSpeed"].as_u64().unwrap_or(0),
                    online: true,
                    error: None,
                    dir: value["dir"].as_str().unwrap_or_default().to_string(),
                    files: value["files"]
                        .as_array()
                        .map(|files| {
                            files
                                .iter()
                                .map(|file| RemoteTaskFileView {
                                    index: file["index"].as_str().unwrap_or_default().to_string(),
                                    path: file["path"].as_str().unwrap_or_default().to_string(),
                                    length: file["length"].as_u64().unwrap_or(0),
                                    completed_length: file["completedLength"].as_u64().unwrap_or(0),
                                    selected: file["selected"].as_bool().unwrap_or(true),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    seeder: value["seeder"].as_bool().unwrap_or(false),
                    bittorrent: value["bittorrent"].as_bool().unwrap_or(false),
                    ed2k: value["ed2k"].as_bool().unwrap_or(false),
                });
            }
            Ok(response) => views.push(offline(format!(
                "device returned HTTP {}",
                response.status()
            ))),
            Err(error) => views.push(offline(error.to_string())),
        }
    }
    Ok(views)
}

pub async fn remote_action(
    path: &Path,
    device_id: &str,
    gid: &str,
    action: &str,
) -> Result<(), String> {
    if !matches!(action, "pause" | "unpause" | "remove" | "stop-seeding") {
        return Err("unknown task action".into());
    }
    let store = read_store(path)?;
    let peer = store
        .peers
        .iter()
        .find(|peer| peer.id == device_id)
        .cloned()
        .ok_or("device is not paired")?;
    if action == "remove" {
        update_store(path, |store| {
            store
                .tasks
                .retain(|task| !(task.device_id == device_id && task.gid == gid));
            Ok(())
        })?;
    }
    let route = format!("/api/v1/tasks/{gid}/{action}");
    let headers = signed_headers(&peer, "POST", &route, b"")?;
    let response = send_with_fallback(&peer.address, Duration::from_secs(10), |http| {
        http.post(format!("{}{route}", peer.address))
            .headers(headers.clone())
    })
    .await;
    // Removing an offline peer must not leave a card the user cannot dismiss.
    let Ok(response) = response else {
        return if action == "remove" {
            Ok(())
        } else {
            Err("device is offline".into())
        };
    };
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        if action != "remove" {
            return Err(error_message(&text, status));
        }
    }
    if action == "stop-seeding" {
        update_store(path, |store| {
            store
                .tasks
                .retain(|task| !(task.device_id == device_id && task.gid == gid));
            Ok(())
        })?;
    }
    Ok(())
}

/// Builds a signed request Aria2 can use to pull one completed file.
pub fn remote_file_request(
    path: &Path,
    device_id: &str,
    gid: &str,
) -> Result<RemoteFileRequest, String> {
    let store = read_store(path)?;
    let peer = store
        .peers
        .iter()
        .find(|peer| peer.id == device_id)
        .cloned()
        .ok_or("device is not paired")?;
    let task = store
        .tasks
        .iter()
        .find(|task| task.device_id == device_id && task.gid == gid)
        .ok_or("remote task is not tracked")?;
    let route = format!("/api/v1/tasks/{gid}/file");
    let headers = signed_headers(&peer, "GET", &route, b"")?;
    let headers = headers
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| format!("{}: {value}", name.as_str()))
        })
        .collect();
    Ok(RemoteFileRequest {
        url: format!("{}{route}", peer.address),
        headers,
        filename: task.filename.clone(),
    })
}

pub async fn remote_checksum(
    path: &Path,
    device_id: &str,
    gid: &str,
) -> Result<TaskChecksum, String> {
    let store = read_store(path)?;
    let peer = store
        .peers
        .iter()
        .find(|peer| peer.id == device_id)
        .cloned()
        .ok_or("device is not paired")?;
    let route = format!("/api/v1/tasks/{gid}/checksum");
    let headers = signed_headers(&peer, "GET", &route, b"")?;
    let response = send_with_fallback(&peer.address, Duration::from_secs(300), |http| {
        http.get(format!("{}{route}", peer.address))
            .headers(headers.clone())
    })
    .await?;
    let status = response.status();
    let text = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(error_message(&text, status.as_u16()));
    }
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

fn error_message(body: &str, status: u16) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("device returned HTTP {status}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;

    #[test]
    fn base_url_adds_scheme_and_port_once() {
        assert_eq!(base_url("192.168.1.5"), "http://192.168.1.5:6767");
        assert_eq!(base_url("192.168.1.5:7000"), "http://192.168.1.5:7000");
        assert_eq!(base_url("http://nas.local/"), "http://nas.local:6767");
        assert_eq!(base_url("http://nas.local:6767"), "http://nas.local:6767");
        assert_eq!(base_url("[fe80::1]"), "http://[fe80::1]:6767");
        assert_eq!(base_url("[fe80::1]:7000"), "http://[fe80::1]:7000");
        assert_eq!(base_url("fe80::1"), "http://[fe80::1]:6767");
        assert_eq!(
            base_url("http://[2001:db8::5]"),
            "http://[2001:db8::5]:6767"
        );
    }

    #[test]
    fn pending_devices_are_persisted_and_can_be_confirmed() {
        let directory = std::env::temp_dir().join(format!("rayload-peers-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("peers.json");
        let mut store = Store::default();
        store.peers.push(Peer {
            id: "p1".into(),
            my_id: String::new(),
            name: "NAS".into(),
            note: String::new(),
            arch: "x86_64".into(),
            address: "http://127.0.0.1:6767".into(),
            private_key: STANDARD.encode([7u8; 32]),
            fingerprint: "aa:bb".into(),
            paired_at: 1,
            pending: true,
            inbound_id: String::new(),
            ticket: String::new(),
        });
        save(&path, &store).unwrap();

        assert!(load(&path).peers[0].pending);
        confirm(&path, "p1").unwrap();
        assert!(!load(&path).peers[0].pending);
        rename(&path, "p1", "Living room NAS").unwrap();
        assert_eq!(load(&path).peers[0].name, "Living room NAS");
        take_peer_records(&path, "p1").unwrap();
        assert!(load(&path).peers.is_empty());
    }

    #[test]
    fn unpairing_by_the_callers_own_id_drops_the_card() {
        let directory =
            std::env::temp_dir().join(format!("rayload-peers-unpair-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("peers.json");
        let mut store = Store::default();
        let mut record = peer("remote-fingerprint", "http://192.168.1.5:6767", "aa:bb");
        record.my_id = "local-id".into();
        record.inbound_id = "remote-signing-id".into();
        store.peers.push(record);
        store.tasks.push(RemoteTask {
            device_id: "remote-fingerprint".into(),
            gid: "g1".into(),
            url: "http://example.com/a".into(),
            filename: "a".into(),
            created_at: 1,
        });
        save(&path, &store).unwrap();

        remove_device(&path, "remote-signing-id").unwrap();

        let cleared = load(&path);
        assert!(cleared.peers.is_empty());
        assert!(cleared.tasks.is_empty());
    }

    fn peer(id: &str, address: &str, fingerprint: &str) -> Peer {
        Peer {
            id: id.into(),
            my_id: String::new(),
            name: "Tablet".into(),
            note: String::new(),
            arch: "aarch64".into(),
            address: address.into(),
            private_key: STANDARD.encode([9u8; 32]),
            fingerprint: fingerprint.into(),
            paired_at: 1,
            pending: false,
            inbound_id: String::new(),
            ticket: String::new(),
        }
    }

    #[test]
    fn signed_headers_identify_this_side_of_the_pair() {
        let mut record = peer("remote-id", "http://127.0.0.1:6767", "aa:bb");
        let headers = signed_headers(&record, "GET", "/api/v1/status", b"").unwrap();
        assert_eq!(headers["x-rayload-device"], "remote-id");

        record.my_id = "local-id".into();
        let headers = signed_headers(&record, "GET", "/api/v1/status", b"").unwrap();
        assert_eq!(headers["x-rayload-device"], "local-id");
    }

    #[test]
    fn one_device_reached_over_several_addresses_is_one_group() {
        let mut store = Store::default();
        store
            .peers
            .push(peer("a", "http://192.168.1.5:6767", "aa:bb"));
        store
            .peers
            .push(peer("b", "http://[fc00::5]:6767", "aa:bb"));
        store
            .peers
            .push(peer("c", "http://192.168.1.6:6767", "cc:dd"));
        store.peers.push(peer("d", "http://192.168.1.7:6767", ""));

        let groups = peer_groups(&store);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].len(), 2);
        assert_eq!(groups[1].len(), 1);
        assert_eq!(groups[2].len(), 1);
    }

    #[test]
    fn forget_rename_and_note_touch_every_address_of_a_device() {
        let directory =
            std::env::temp_dir().join(format!("rayload-peers-dup-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("peers.json");
        let mut store = Store::default();
        store
            .peers
            .push(peer("a", "http://192.168.1.5:6767", "aa:bb"));
        store
            .peers
            .push(peer("b", "http://[fc00::5]:6767", "aa:bb"));
        store.tasks.push(RemoteTask {
            device_id: "b".into(),
            gid: "g1".into(),
            url: "http://example.com/a".into(),
            filename: "a".into(),
            created_at: 1,
        });
        save(&path, &store).unwrap();

        rename(&path, "a", "Desk tablet").unwrap();
        let renamed = load(&path);
        assert!(renamed.peers.iter().all(|peer| peer.name == "Desk tablet"));

        set_note(&path, "a", "Bedroom").unwrap();
        let noted = load(&path);
        assert!(noted.peers.iter().all(|peer| peer.note == "Bedroom"));

        let removed = take_peer_records(&path, "a").unwrap();
        assert_eq!(removed.len(), 2);
        let cleared = load(&path);
        assert!(cleared.peers.is_empty());
        assert!(cleared.tasks.is_empty());
    }

    /// Two real HTTP hosts: pair both ways, push a task, unpair, then pair again.
    struct TestHost {
        auth: Arc<AuthService>,
        store: PathBuf,
        received: Arc<Mutex<Vec<String>>>,
        /// Address the peer can be reached at; the test uses ephemeral ports,
        /// while a real host derives `ip:6767` from the request itself.
        reverse_address: Arc<Mutex<Option<String>>>,
    }

    impl crate::api_server::Backend for TestHost {
        fn status(&self) -> crate::api_server::BackendFuture<crate::api_server::DeviceStatus> {
            Box::pin(async {
                Ok(crate::api_server::DeviceStatus {
                    download_speed: 7,
                    active_tasks: 1,
                })
            })
        }

        fn handoff(
            &self,
            request: crate::api_server::HandoffRequest,
        ) -> crate::api_server::BackendFuture<crate::api_server::HandoffResult> {
            self.received.lock().unwrap().push(request.url);
            Box::pin(async { Ok(crate::api_server::HandoffResult { gid: "g1".into() }) })
        }

        fn task(
            &self,
            gid: String,
        ) -> crate::api_server::BackendFuture<crate::api_server::HandoffTask> {
            Box::pin(async move {
                Ok(crate::api_server::HandoffTask {
                    gid,
                    status: "active".into(),
                    total_length: 10,
                    completed_length: 5,
                    download_speed: 1,
                    filename: "a.bin".into(),
                    ..Default::default()
                })
            })
        }

        fn task_action(
            &self,
            _gid: String,
            _action: crate::api_server::TaskAction,
        ) -> crate::api_server::BackendFuture<()> {
            Box::pin(async { Ok(()) })
        }

        fn requires_pair_approval(&self) -> bool {
            true
        }

        // Stands in for the user tapping "Allow".
        fn notify_pair_request(&self, request: &crate::api_auth::PairingRequestView) {
            let auth = Arc::clone(&self.auth);
            let id = request.id.clone();
            tokio::spawn(async move {
                let _ = auth.resolve_pair(&id, true);
            });
        }

        fn complete_pair(
            &self,
            data: crate::api_auth::PendingPairData,
        ) -> crate::api_server::BackendFuture<String> {
            let auth = Arc::clone(&self.auth);
            let store = self.store.clone();
            let reverse = self.reverse_address.lock().unwrap().clone();
            Box::pin(async move {
                let mut data = data;
                if let Some(address) = reverse {
                    data.address = address;
                }
                complete_pair(&store, &data, &auth).await
            })
        }

        fn forget_device(&self, device_id: &str) -> crate::api_server::BackendFuture<()> {
            let store = self.store.clone();
            let id = device_id.to_string();
            Box::pin(async move { remove_device(&store, &id) })
        }
    }

    async fn spawn_host(store: PathBuf, name: &str) -> (String, Arc<AuthService>, Arc<TestHost>) {
        let auth = Arc::new(AuthService::new(
            "admin",
            "secret",
            crate::api_auth::HEARTBEAT_TTL,
        ));
        auth.set_device_name(name);
        let host = Arc::new(TestHost {
            auth: Arc::clone(&auth),
            store,
            received: Arc::new(Mutex::new(Vec::new())),
            reverse_address: Arc::new(Mutex::new(None)),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let backend: Arc<dyn crate::api_server::Backend> = host.clone();
        tokio::spawn(async move {
            let _ = crate::api_server::serve(listener, backend, auth).await;
        });
        (format!("127.0.0.1:{port}"), host.auth.clone(), host)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn pairing_handoff_unpair_and_repair_round_trip() {
        let directory =
            std::env::temp_dir().join(format!("rayload-pair-roundtrip-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let store_a = directory.join("a.json");
        let store_b = directory.join("b.json");
        let (address_b, auth_b, host_b) = spawn_host(store_b.clone(), "Tablet B").await;
        let (address_a, auth_a, _host_a) = spawn_host(store_a.clone(), "Desk A").await;
        *host_b.reverse_address.lock().unwrap() = Some(address_a.clone());

        // Pair A -> B, with A's user trusting the fingerprint B published.
        let ticket = auth_a.create_ticket();
        let paired = pair(
            &store_a,
            &address_b,
            "admin",
            "secret",
            "Desk A",
            &ticket,
            &auth_a.server_public_key(),
        )
        .await
        .unwrap();
        assert_eq!(paired.fingerprint, auth_b.fingerprint());
        confirm(&store_a, &paired.id).unwrap();

        assert_eq!(devices(&store_a).await.unwrap().len(), 1);
        assert_eq!(devices(&store_b).await.unwrap().len(), 1);

        // A pushes a task to B.
        let task = handoff(&store_a, &paired.id, "http://example.com/a.bin", None)
            .await
            .unwrap();
        assert_eq!(task.device_id, paired.id);
        assert_eq!(
            host_b.received.lock().unwrap().as_slice(),
            ["http://example.com/a.bin"]
        );

        // Cancelling/removing drops both cards and revokes both keys.
        let signed = load(&store_a).peers[0].clone();
        forget(&store_a, &paired.id, &auth_a).unwrap();
        assert!(devices(&store_a).await.unwrap().is_empty());
        let headers = signed_headers(&signed, "GET", "/api/v1/status", b"").unwrap();
        let mut revoked = false;
        for _ in 0..80 {
            let status = reqwest::Client::new()
                .get(format!("http://{address_b}/api/v1/status"))
                .headers(headers.clone())
                .send()
                .await
                .unwrap()
                .status();
            if status == reqwest::StatusCode::UNAUTHORIZED {
                revoked = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(revoked, "B kept trusting A after the unpair");
        assert!(devices(&store_b).await.unwrap().is_empty());

        // Pairing again after the unpair still works.
        let ticket = auth_a.create_ticket();
        let again = pair(
            &store_a,
            &address_b,
            "admin",
            "secret",
            "Desk A",
            &ticket,
            &auth_a.server_public_key(),
        )
        .await
        .unwrap();
        confirm(&store_a, &again.id).unwrap();
        assert_eq!(devices(&store_a).await.unwrap().len(), 1);
        assert_eq!(devices(&store_b).await.unwrap().len(), 1);
        handoff(&store_a, &again.id, "http://example.com/b.bin", None)
            .await
            .unwrap();
        let _ = (address_a, host_b);
    }

    #[test]
    fn pair_http_error_classification_maps_diagnostics() {
        assert_eq!(
            classify_pair_http_error(401, r#"{"error":"LAN API credentials are not configured"}"#)
                .diagnostic,
            LanDiagnosticCode::ServiceNotConfigured
        );
        assert_eq!(
            classify_pair_http_error(401, r#"{"error":"invalid username or password"}"#)
                .diagnostic,
            LanDiagnosticCode::InvalidCredentials
        );
        assert_eq!(
            classify_pair_http_error(403, r#"{"error":"pairing request was not approved"}"#)
                .diagnostic,
            LanDiagnosticCode::Rejected
        );
        assert_eq!(
            classify_pair_http_error(504, "gateway timeout").diagnostic,
            LanDiagnosticCode::TimedOut
        );
    }

    #[tokio::test]
    async fn probe_classifies_invalid_address_and_subnet_mismatch() {
        let empty = probe_with_interfaces("", None, None, &[]).await;
        assert_eq!(empty.diagnostic, LanDiagnosticCode::InvalidAddress);

        let iface = vec![crate::lan_discovery::LocalInterface {
            ip: std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 10, 5)),
            ipv4_netmask: Some(std::net::Ipv4Addr::new(255, 255, 255, 0)),
        }];
        // A broadcast destination cannot accept a TCP connection. A random
        // off-subnet host may actually be reachable through a gateway.
        let mismatched = probe_with_interfaces("255.255.255.255:65530", None, None, &iface).await;
        assert_eq!(mismatched.diagnostic, LanDiagnosticCode::SubnetMismatch);

        let same_subnet = probe_with_interfaces("127.0.0.1:65530", None, None, &iface).await;
        assert_eq!(same_subnet.diagnostic, LanDiagnosticCode::PortUnreachable);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn probe_and_pair_request_detect_credentials_and_fingerprint_mismatch() {
        let directory = std::env::temp_dir().join(format!(
            "rayload-probe-pair-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let store = directory.join("host.json");
        let (address, auth, host) = spawn_host(directory.join("peer.json"), "Peer Host").await;
        let (local_address, local_auth, _local) = spawn_host(store.clone(), "Local").await;
        *host.reverse_address.lock().unwrap() = Some(local_address);

        let ok_ping = probe(&address, None, None).await;
        assert_eq!(ok_ping.diagnostic, LanDiagnosticCode::Ok);
        assert_eq!(ok_ping.name, "Peer Host");
        assert_eq!(ok_ping.fingerprint, auth.fingerprint());

        let bad_creds = probe(&address, Some("admin"), Some("wrong")).await;
        assert_eq!(bad_creds.diagnostic, LanDiagnosticCode::InvalidCredentials);

        let ok_creds = probe(&address, Some("admin"), Some("secret")).await;
        assert_eq!(ok_creds.diagnostic, LanDiagnosticCode::Ok);

        auth.set_credentials("", "");
        let unconfigured = probe(&address, Some("admin"), Some("secret")).await;
        assert_eq!(
            unconfigured.diagnostic,
            LanDiagnosticCode::ServiceNotConfigured
        );

        auth.set_credentials("admin", "secret");
        let mismatch = pair_request(
            &address,
            "admin",
            "secret",
            "Local",
            &local_auth.create_ticket(),
            &local_auth.server_public_key(),
            Some("00:11:22"),
        )
        .await
        .unwrap_err();
        assert_eq!(mismatch.diagnostic, LanDiagnosticCode::FingerprintMismatch);
        assert!(auth.devices().is_empty());
        assert!(local_auth.devices().is_empty());
        assert!(
            !store.exists(),
            "pair_request must not persist peers before commit_peer"
        );
    }

    #[test]
    fn concurrent_store_updates_preserve_notes_devices_and_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peers.json");
        let mut initial = Store::default();
        initial.peers.push(peer("p1", "http://192.168.1.10:6767", "fp-1"));
        save(&path, &initial).unwrap();

        let p_note = path.clone();
        let p_device = path.clone();
        let p_task = path.clone();

        let t1 = std::thread::spawn(move || {
            for i in 0..20 {
                set_note(&p_note, "p1", &format!("Note-{i}")).unwrap();
            }
        });
        let t2 = std::thread::spawn(move || {
            for i in 0..20 {
                commit_peer(
                    &p_device,
                    PreparedPeer {
                        base_address: format!("http://192.168.1.{}:6767", 20 + i),
                        remote_id: format!("dev-{i}"),
                        my_id: format!("my-{i}"),
                        name: format!("Device {i}"),
                        arch: "x86_64".into(),
                        private_key_b64: "key".into(),
                        fingerprint: format!("fp-dev-{i}"),
                        inbound_id: String::new(),
                        ticket: String::new(),
                    },
                )
                .unwrap();
            }
        });
        let t3 = std::thread::spawn(move || {
            for i in 0..20 {
                update_store(&p_task, |store| {
                    store.tasks.push(RemoteTask {
                        device_id: "p1".into(),
                        gid: format!("gid-{i}"),
                        url: format!("https://example.com/{i}.bin"),
                        filename: format!("{i}.bin"),
                        created_at: i,
                    });
                    Ok(())
                })
                .unwrap();
            }
        });

        t1.join().unwrap();
        t2.join().unwrap();
        t3.join().unwrap();

        let reloaded = load(&path);
        assert_eq!(reloaded.peers.len(), 21);
        let p1 = reloaded.peers.iter().find(|p| p.id == "p1").unwrap();
        assert_eq!(p1.note, "Note-19");
        assert_eq!(reloaded.tasks.len(), 20);
    }

    #[test]
    fn malformed_peers_file_is_preserved_and_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peers.json");
        let corrupted = b"{ not valid json !!!";
        std::fs::write(&path, corrupted).unwrap();

        assert!(read_store(&path).is_err());
        assert!(set_note(&path, "p1", "test").is_err());
        assert_eq!(
            std::fs::read(&path).unwrap(),
            corrupted,
            "malformed peers.json must never be overwritten"
        );
    }

    #[test]
    fn repairing_same_address_and_fingerprint_preserves_note_and_tasks_without_leaking_to_other_device() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peers.json");
        let mut initial = Store::default();
        let mut first = peer("old-id", "http://192.168.1.50:6767", "fp-same");
        first.note = "Living room PC".into();
        initial.peers.push(first);
        initial.tasks.push(RemoteTask {
            device_id: "old-id".into(),
            gid: "g1".into(),
            url: "https://example.com/a.iso".into(),
            filename: "a.iso".into(),
            created_at: 1,
        });
        save(&path, &initial).unwrap();

        // Re-pair the SAME device at the SAME address and fingerprint.
        commit_peer(
            &path,
            PreparedPeer {
                base_address: "http://192.168.1.50:6767".into(),
                remote_id: "new-id".into(),
                my_id: "my-new".into(),
                name: "Living Room".into(),
                arch: "x86_64".into(),
                private_key_b64: "k2".into(),
                fingerprint: "fp-same".into(),
                inbound_id: "in-2".into(),
                ticket: String::new(),
            },
        )
        .unwrap();

        let after_same = load(&path);
        assert_eq!(after_same.peers.len(), 1);
        assert_eq!(after_same.peers[0].id, "new-id");
        assert_eq!(after_same.peers[0].note, "Living room PC");
        assert_eq!(after_same.tasks.len(), 1);
        assert_eq!(after_same.tasks[0].device_id, "new-id");

        // Now pair a DIFFERENT device (different fingerprint) at the same address.
        commit_peer(
            &path,
            PreparedPeer {
                base_address: "http://192.168.1.50:6767".into(),
                remote_id: "other-dev".into(),
                my_id: "my-other".into(),
                name: "Different PC".into(),
                arch: "arm64".into(),
                private_key_b64: "k3".into(),
                fingerprint: "fp-different".into(),
                inbound_id: String::new(),
                ticket: String::new(),
            },
        )
        .unwrap();

        let after_other = load(&path);
        let other = after_other
            .peers
            .iter()
            .find(|p| p.id == "other-dev")
            .unwrap();
        assert!(
            other.note.is_empty(),
            "note must not leak to a different device at the same address"
        );
        assert!(
            after_other.tasks.iter().all(|t| t.device_id != "other-dev"),
            "tasks must not leak to a different device at the same address"
        );
    }

    #[tokio::test]
    async fn pairing_callback_uses_carried_custom_port_without_address_substitution() {
        use std::sync::Arc;
        use tokio::net::TcpListener;
        use tokio::sync::watch;
        use crate::api_auth::HEARTBEAT_TTL;
        use crate::api_server::{
            serve_with_shutdown, Backend, BackendFuture, DeviceStatus, HandoffRequest,
            HandoffResult, HandoffTask, TaskAction,
        };

        let dir = tempfile::tempdir().unwrap();
        let store_a = dir.path().join("peers-a.json");
        let store_b = dir.path().join("peers-b.json");

        let auth_a = Arc::new(AuthService::new("a-user", "a-pass", HEARTBEAT_TTL));
        auth_a.set_device_name("Initiator Custom");
        let auth_b = Arc::new(AuthService::new("b-user", "b-pass", HEARTBEAT_TTL));
        auth_b.set_device_name("Receiver Custom");

        let listener_a = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port_a = listener_a.local_addr().unwrap().port();
        let listener_b = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port_b = listener_b.local_addr().unwrap().port();
        assert_ne!(port_a, API_PORT);
        assert_ne!(port_b, API_PORT);

        struct DirectCallbackBackend {
            store: std::path::PathBuf,
            auth: Arc<AuthService>,
        }
        impl Backend for DirectCallbackBackend {
            fn status(&self) -> BackendFuture<DeviceStatus> {
                Box::pin(async {
                    Ok(DeviceStatus {
                        download_speed: 0,
                        active_tasks: 0,
                    })
                })
            }
            fn handoff(&self, _: HandoffRequest) -> BackendFuture<HandoffResult> {
                Box::pin(async { Err("unused".into()) })
            }
            fn task(&self, _: String) -> BackendFuture<HandoffTask> {
                Box::pin(async { Err("unused".into()) })
            }
            fn task_action(&self, _: String, _: TaskAction) -> BackendFuture<()> {
                Box::pin(async { Ok(()) })
            }
            fn complete_pair(&self, data: PendingPairData) -> BackendFuture<String> {
                let store = self.store.clone();
                let auth = Arc::clone(&self.auth);
                // Intentionally do NOT substitute `data.address` — it must already
                // carry the observed peer IP and initiator's custom listening port.
                Box::pin(async move { complete_pair(&store, &data, &auth).await })
            }
        }

        let (stop_a, rx_a) = watch::channel(false);
        let (stop_b, rx_b) = watch::channel(false);
        tokio::spawn(serve_with_shutdown(
            listener_a,
            Arc::new(DirectCallbackBackend {
                store: store_a.clone(),
                auth: Arc::clone(&auth_a),
            }),
            Arc::clone(&auth_a),
            None,
            rx_a,
        ));
        tokio::spawn(serve_with_shutdown(
            listener_b,
            Arc::new(DirectCallbackBackend {
                store: store_b.clone(),
                auth: Arc::clone(&auth_b),
            }),
            Arc::clone(&auth_b),
            None,
            rx_b,
        ));

        let prev_port = crate::lan_discovery::current_api_port();
        crate::lan_discovery::set_api_port(port_a);
        let ticket = auth_a.create_ticket();
        let paired = pair(
            &store_a,
            &format!("127.0.0.1:{port_b}"),
            "b-user",
            "b-pass",
            "Initiator Custom",
            &ticket,
            &auth_a.server_public_key(),
        )
        .await
        .expect("pair across custom ports succeeds without address substitution");
        crate::lan_discovery::set_api_port(prev_port);

        confirm(&store_a, &paired.id).unwrap();

        // Both sides now have each other online via their respective custom ports!
        let devs_a = devices(&store_a).await.unwrap();
        let devs_b = devices(&store_b).await.unwrap();
        assert_eq!(devs_a.len(), 1);
        assert!(devs_a[0].online);
        assert_eq!(devs_b.len(), 1);
        assert!(devs_b[0].online);
        assert_eq!(devs_b[0].address, format!("http://127.0.0.1:{port_a}"));

        let _ = stop_a.send(true);
        let _ = stop_b.send(true);
    }
}
