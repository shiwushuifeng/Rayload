//! UDP multicast discovery for Rayload devices on the same network.
//!
//! Beacons advertise only the device name, address and CPU architecture.
//! Credentials never leave the device here; callers verify the account with
//! an authenticated request before showing a peer as usable.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;

pub const DISCOVERY_PORT: u16 = 6768;
const BEACON_INTERVAL: Duration = Duration::from_secs(3);
const PEER_TTL: Duration = Duration::from_secs(12);
const MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 67, 67);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPeer {
    pub name: String,
    pub address: String,
    pub arch: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fingerprint: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addresses: Vec<String>,
}

struct Entry {
    peer: DiscoveredPeer,
    seen: Instant,
}

fn peers() -> &'static Mutex<Vec<Entry>> {
    static PEERS: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
    PEERS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Fresh peers seen during the last beacon window.
pub fn current() -> Vec<DiscoveredPeer> {
    let mut peers = peers()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    peers.retain(|entry| entry.seen.elapsed() <= PEER_TTL);
    peers.iter().map(|entry| entry.peer.clone()).collect()
}

static API_PORT_OVERRIDE: AtomicU16 = AtomicU16::new(crate::lan_client::API_PORT);

fn advertised_name() -> &'static Mutex<String> {
    static NAME: OnceLock<Mutex<String>> = OnceLock::new();
    NAME.get_or_init(|| Mutex::new(String::new()))
}

fn advertised_fingerprint() -> &'static Mutex<String> {
    static FINGERPRINT: OnceLock<Mutex<String>> = OnceLock::new();
    FINGERPRINT.get_or_init(|| Mutex::new(String::new()))
}

pub fn set_api_port(port: u16) {
    API_PORT_OVERRIDE.store(port, Ordering::SeqCst);
}

pub fn current_api_port() -> u16 {
    API_PORT_OVERRIDE.load(Ordering::SeqCst)
}

pub fn set_device_name(name: &str) {
    let clean: String = name.trim().chars().take(64).collect();
    *advertised_name()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = clean;
}

pub fn current_device_name() -> String {
    advertised_name()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

pub fn set_fingerprint(fingerprint: &str) {
    *advertised_fingerprint()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = fingerprint.trim().to_string();
}

pub fn current_fingerprint() -> String {
    advertised_fingerprint()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

fn build_beacon_json(
    fallback_name: &str,
    address: &str,
    addresses: &[String],
) -> serde_json::Value {
    let live_name = current_device_name();
    let name = if live_name.is_empty() {
        fallback_name.to_string()
    } else {
        live_name
    };
    let fingerprint = current_fingerprint();
    serde_json::json!({
        "type": "rayload-lan",
        "version": 1,
        "name": name,
        "address": address,
        "addresses": addresses,
        "arch": std::env::consts::ARCH,
        "fingerprint": fingerprint,
    })
}

/// Starts the beacon listener once per process.
pub fn spawn(api_port: u16, name: String) {
    set_api_port(api_port);
    if current_device_name().is_empty() {
        set_device_name(&name);
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("rayload-lan-discovery".into())
        .spawn(move || run(&name))
        .ok();
}

/// Network interface address paired with an optional IPv4 subnet mask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalInterface {
    pub ip: IpAddr,
    pub ipv4_netmask: Option<Ipv4Addr>,
}

/// Every usable local interface, IPv4 first. Phones with Wi-Fi, VPN or a
/// hotspot can have several addresses at once, so callers must not assume one.
pub fn local_interfaces() -> Vec<LocalInterface> {
    let mut interfaces = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| {
            let ip = interface.ip();
            if ip.is_loopback() || ip.is_unspecified() {
                return None;
            }
            let ipv4_netmask = match interface.addr {
                if_addrs::IfAddr::V4(v4) => Some(v4.netmask),
                if_addrs::IfAddr::V6(_) => None,
            };
            Some(LocalInterface { ip, ipv4_netmask })
        })
        .collect::<Vec<_>>();
    interfaces.sort_by_key(|item| (item.ip.is_ipv6(), item.ip.to_string()));
    interfaces.dedup_by(|a, b| a.ip == b.ip && a.ipv4_netmask == b.ipv4_netmask);
    interfaces
}

/// Returns the first local IPv4 address whose subnet mask matches `target`.
pub fn matching_local_ipv4(target: Ipv4Addr, interfaces: &[LocalInterface]) -> Option<Ipv4Addr> {
    let target_bits = u32::from(target);
    interfaces.iter().find_map(|iface| match (iface.ip, iface.ipv4_netmask) {
        (IpAddr::V4(local), Some(mask)) => {
            let mask_bits = u32::from(mask);
            if mask_bits != 0 && (u32::from(local) & mask_bits) == (target_bits & mask_bits) {
                Some(local)
            } else {
                None
            }
        }
        _ => None,
    })
}

/// Every usable local address, IPv4 first. Phones with Wi-Fi, VPN or a
/// hotspot can have several addresses at once, so callers must not assume one.
pub fn local_addresses() -> Vec<IpAddr> {
    let mut addresses = local_interfaces()
        .into_iter()
        .map(|interface| interface.ip)
        .collect::<Vec<_>>();
    addresses.dedup();
    addresses
}

pub fn local_ipv4() -> Option<Ipv4Addr> {
    if let Some(address) = local_addresses()
        .into_iter()
        .find_map(|address| match address {
            IpAddr::V4(address) => Some(address),
            IpAddr::V6(_) => None,
        })
    {
        return Some(address);
    }
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect((MULTICAST_ADDR, DISCOVERY_PORT)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

fn run(name: &str) {
    let Ok(socket) = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) else {
        log::warn!("lan_discovery: could not bind UDP {DISCOVERY_PORT}");
        return;
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.join_multicast_v4(&MULTICAST_ADDR, &Ipv4Addr::UNSPECIFIED);
    let _ = socket.set_read_timeout(Some(Duration::from_secs(1)));

    let mut last_beacon = Instant::now() - BEACON_INTERVAL;
    let mut own_addresses = Vec::new();
    let mut buffer = [0u8; 2048];
    loop {
        if last_beacon.elapsed() >= BEACON_INTERVAL {
            let api_port = current_api_port();
            let addresses = local_addresses()
                .into_iter()
                .map(|ip| match ip {
                    IpAddr::V4(ip) => format!("http://{ip}:{api_port}"),
                    IpAddr::V6(ip) => format!("http://[{ip}]:{api_port}"),
                })
                .collect::<Vec<_>>();
            if let Some(address) = addresses.first() {
                own_addresses = addresses.clone();
                let beacon = build_beacon_json(name, address, &addresses);
                if let Ok(bytes) = serde_json::to_vec(&beacon) {
                    let target = SocketAddr::from((MULTICAST_ADDR, DISCOVERY_PORT));
                    let _ = socket.send_to(&bytes, target);
                    let broadcast = SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT));
                    let _ = socket.send_to(&bytes, broadcast);
                }
            }
            last_beacon = Instant::now();
        }

        let Ok((length, source)) = socket.recv_from(&mut buffer) else {
            continue;
        };
        let Ok(beacon) = serde_json::from_slice::<serde_json::Value>(&buffer[..length]) else {
            continue;
        };
        if beacon["type"] != "rayload-lan" || beacon["version"] != 1 {
            continue;
        }
        let (Some(name), Some(address)) = (beacon["name"].as_str(), beacon["address"].as_str())
        else {
            continue;
        };
        if own_addresses.iter().any(|own| own.as_str() == address)
            || (source.ip().is_loopback() && address.contains("127.0.0.1"))
        {
            continue;
        }
        let addresses = beacon["addresses"]
            .as_array()
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| value.as_str())
                    .collect::<Vec<_>>()
            })
            .filter(|values| !values.is_empty())
            .unwrap_or_else(|| vec![address]);
        let addresses = addresses
            .into_iter()
            .map(|value| value.trim_end_matches('/').to_string())
            .filter(|value| !own_addresses.iter().any(|own| own == value))
            .collect::<Vec<_>>();
        // One card per device: a host advertises every interface it has, but
        // the list shows a single entry and keeps the extras as fallbacks.
        let Some(primary) = addresses.first().cloned() else {
            continue;
        };
        let peer = DiscoveredPeer {
            name: name.chars().take(64).collect(),
            address: primary,
            arch: beacon["arch"].as_str().unwrap_or_default().to_string(),
            fingerprint: beacon["fingerprint"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            addresses: addresses.clone(),
        };
        let mut peers = peers()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Re-beaconing with a changed address set must still merge.
        peers.retain(|entry| {
            !entry
                .peer
                .addresses
                .iter()
                .any(|known| addresses.contains(known))
        });
        peers.push(Entry {
            peer,
            seen: Instant::now(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv6Addr;

    #[test]
    fn matching_local_ipv4_checks_subnet_masks() {
        let interfaces = vec![
            LocalInterface {
                ip: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
                ipv4_netmask: Some(Ipv4Addr::new(255, 255, 255, 0)),
            },
            LocalInterface {
                ip: IpAddr::V4(Ipv4Addr::new(10, 20, 3, 4)),
                ipv4_netmask: Some(Ipv4Addr::new(255, 255, 0, 0)),
            },
            LocalInterface {
                ip: IpAddr::V6(Ipv6Addr::LOCALHOST),
                ipv4_netmask: None,
            },
        ];

        assert_eq!(
            matching_local_ipv4(Ipv4Addr::new(192, 168, 1, 88), &interfaces),
            Some(Ipv4Addr::new(192, 168, 1, 20))
        );
        assert_eq!(
            matching_local_ipv4(Ipv4Addr::new(10, 20, 99, 1), &interfaces),
            Some(Ipv4Addr::new(10, 20, 3, 4))
        );
        assert_eq!(
            matching_local_ipv4(Ipv4Addr::new(192, 168, 2, 88), &interfaces),
            None
        );
        assert_eq!(
            matching_local_ipv4(
                Ipv4Addr::new(192, 168, 1, 88),
                &[LocalInterface {
                    ip: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
                    ipv4_netmask: None,
                }]
            ),
            None
        );
    }

    #[test]
    fn discovery_beacon_reflects_live_device_name_and_fingerprint() {
        let auth = crate::api_auth::AuthService::new("admin", "secret", crate::api_auth::HEARTBEAT_TTL);
        let fp = auth.fingerprint();
        set_device_name("Initial Name");
        set_fingerprint(&fp);

        let addrs = vec!["http://192.168.1.10:6767".to_string()];
        let first = build_beacon_json("Fallback", &addrs[0], &addrs);
        assert_eq!(first["name"], "Initial Name");
        assert_eq!(first["fingerprint"], fp);

        set_device_name("Renamed Desktop");
        let second = build_beacon_json("Fallback", &addrs[0], &addrs);
        assert_eq!(second["name"], "Renamed Desktop");
        assert_eq!(second["fingerprint"], fp);
    }
}
