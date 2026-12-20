//! The local-network transport. Runs only while sync is on:
//!
//! - a TCP listener on a free port, answering only private addresses
//!   (home or office networks, never the internet);
//! - mDNS, so devices on the same network find each other by name;
//! - a scheduler that syncs with each paired device it can see, soon after
//!   a change here and once a minute otherwise.

mod lifecycle;
mod names;
mod network;
mod pairing;
mod status;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde_json::Value;

use super::engine::{self, Peer};
use super::session::{self, Ctx, Tally};
use super::wire::{self, Intro, IntroKind, PROTOCOL};
use super::{JoinMode, LastSync, NearbyDevice, PairingCode, SyncDevice, SyncStatus, summary};
use crate::backup::{self, BackupKind};
use crate::blob::BlobStore;
use crate::db::{Db, now_ms, settings};
use crate::error::{AppError, AppResult};

const SERVICE_TYPE: &str = "_nextaskspace._tcp.local.";
const ENABLED_KEY: &str = "sync_enabled";
/// A fixed port to listen on (a number); unset picks a free one.
const PORT_KEY: &str = "sync_port";
/// Clocks further apart than this get a warning on the device row.
const CLOCK_WARN_MS: i64 = 60_000;
/// How long a pairing code works.
const CODE_LIFE_MS: i64 = 5 * 60 * 1000;
const TICK: Duration = Duration::from_secs(2);
/// Sync with each device at least this often while both are on.
const EVERY: Duration = Duration::from_secs(60);
const IO_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a new connection has to say who it is, before it is trusted with
/// anything. Short, so a stranger on the network can't hold a thread for long.
const INTRO_TIMEOUT: Duration = Duration::from_secs(10);
/// Connections answered at once. More are closed; the other device tries again.
const MAX_ANSWERS: usize = 8;
/// Wrong codes allowed before the code on show stops working.
const MAX_PAIR_TRIES: u8 = 5;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Told when the status changes; `true` when notes changed too.
pub type Notify = Box<dyn Fn(bool) + Send + Sync>;

/// A pairing that worked: the channel, the new key, and the other device's
/// id, name and platform.
type Paired = (wire::Channel<TcpStream>, [u8; 32], String, String, String);

struct Running {
    stop: Arc<AtomicBool>,
    port: u16,
    mdns: Option<ServiceDaemon>,
}

#[derive(Clone)]
struct Nearby {
    name: String,
    platform: String,
    addrs: Vec<SocketAddr>,
    pairing: bool,
    fullname: String,
}

#[derive(Default)]
struct Inner {
    run: Option<Running>,
    nearby: HashMap<String, Nearby>,
    /// Digits of the code on show, and when it stops working.
    pairing: Option<(String, i64)>,
    /// Tries against the code on show.
    tries: Tries,
    paired_with: Option<String>,
    last: Option<LastSync>,
    busy: HashSet<String>,
    /// This device's change log position after the last sync with each device.
    synced_top: HashMap<String, i64>,
    tried: HashMap<String, Instant>,
    error: Option<String>,
    force: bool,
    /// Why the last try to reach each device failed, in plain words.
    problems: HashMap<String, String>,
    /// Their clock minus this one (ms), from the last hello.
    clock_off: HashMap<String, i64>,
}

/// Where a sync with a paired device stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Connect,
    Secure,
    Exchange,
}

/// A failed sync in words a person can act on.
fn plain_problem(stage: Stage, e: &AppError) -> String {
    use std::io::ErrorKind;
    match (stage, e) {
        (Stage::Connect, AppError::Io(io)) => match io.kind() {
            ErrorKind::ConnectionRefused => {
                "It answered but refused the connection. Check that NexTaskSpace is open on it with sync on.".into()
            }
            ErrorKind::TimedOut | ErrorKind::WouldBlock => {
                "No answer. A firewall on it or on this computer may be blocking NexTaskSpace, or it is asleep.".into()
            }
            ErrorKind::AddrNotAvailable | ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => {
                "Its address can't be reached from this network. Check both are on the same Wi-Fi or network.".into()
            }
            _ => format!("Could not connect: {io}"),
        },
        (Stage::Connect, other) => other.to_string(),
        (Stage::Secure, _) => {
            "Connected, but the two couldn't verify each other. If it was reset or paired again, remove it here and pair again. Both also need the same version of NexTaskSpace.".into()
        }
        (Stage::Exchange, AppError::Io(_)) => {
            "The connection dropped during sync. It will try again in a minute.".into()
        }
        (Stage::Exchange, other) => format!("Sync stopped: {other}"),
    }
}

/// Reads "192.168.1.20:23645" or "laptop.local:23645"; the port is needed.
pub fn parse_address(text: &str) -> AppResult<Vec<SocketAddr>> {
    use std::net::ToSocketAddrs;
    let text = text.trim();
    let bad = || {
        AppError::validation(
            "Type the address as shown on the other device, like 192.168.1.20:23645",
        )
    };
    let (host, port) = text.rsplit_once(':').ok_or_else(bad)?;
    if host.is_empty() || port.parse::<u16>().map_or(true, |p| p == 0) {
        return Err(bad());
    }
    let addrs: Vec<SocketAddr> = text
        .to_socket_addrs()
        .map_err(|_| AppError::validation("That address could not be found on this network"))?
        .filter(|a| is_private(a.ip()))
        .collect();
    if addrs.is_empty() {
        return Err(AppError::validation(
            "Sync only works inside a home or office network. Use the device's local address.",
        ));
    }
    Ok(addrs)
}

/// Network adapters that only reach virtual machines or containers on this
/// computer (WSL, Hyper-V, Docker, VirtualBox, VMware, libvirt), never
/// another device.
fn is_virtual_adapter(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // Windows names ("vEthernet (WSL)", "VirtualBox Host-Only Network").
    let anywhere = [
        "vethernet",
        "hyper-v",
        "virtualbox",
        "vmware",
        "docker",
        "wsl",
    ];
    // Linux interface names ("docker0", "virbr0", "veth1a2b", "br-3f2a").
    let first = [
        "vboxnet", "vmnet", "virbr", "veth", "br-", "podman", "cni", "flannel", "lxc", "lxd",
    ];
    anywhere.iter().any(|v| n.contains(v)) || first.iter().any(|v| n.starts_with(v))
}

/// Home routers mostly use 192.168.x.x, so those come first.
fn address_rank(ip: &IpAddr) -> u8 {
    match ip {
        IpAddr::V4(a) if a.octets()[0] == 192 => 0,
        IpAddr::V4(a) if a.octets()[0] == 10 => 1,
        _ => 2,
    }
}

/// This device's local network addresses (IPv4, private only), leaving out
/// virtual adapters.
fn local_ips() -> Vec<IpAddr> {
    let mut ips: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback() && i.is_oper_up() && !is_virtual_adapter(&i.name))
        .map(|i| i.ip())
        .filter(|ip| matches!(ip, IpAddr::V4(a) if a.is_private()))
        .collect();
    ips.sort_by_key(|ip| (address_rank(ip), *ip));
    ips.dedup();
    ips
}

/// The fixed port suggested in Settings: outside every system's range for
/// outgoing connections, and not used by well-known programs.
pub const SUGGESTED_PORT: u16 = 23645;

/// Ports a fixed sync port must stay off: they belong to the system or to
/// common programs, so taking one could stop those from starting later.
const TAKEN_PORTS: [(u16, &str); 22] = [
    (1433, "SQL Server"),
    (1521, "Oracle"),
    (1900, "UPnP"),
    (2049, "NFS"),
    (3000, "development servers"),
    (3306, "MySQL"),
    (3389, "Remote Desktop"),
    (5000, "development servers"),
    (5040, "Windows"),
    (5353, "device discovery (mDNS)"),
    (5355, "name lookup (LLMNR)"),
    (5357, "Windows network discovery"),
    (5432, "PostgreSQL"),
    (5900, "screen sharing (VNC)"),
    (6379, "Redis"),
    (7680, "Windows Update delivery"),
    (8000, "development servers"),
    (8080, "web servers"),
    (8443, "web servers"),
    (9000, "development servers"),
    (11211, "Memcached"),
    (27017, "MongoDB"),
];

/// Lowest port a fixed sync port may use. Below 1024 ports belong to the
/// system (and need admin rights on Linux).
const MIN_PORT: u16 = 1024;
/// Highest: above this, Windows (49152 and up) and Linux (32768 and up) hand
/// out ports for outgoing connections, and Windows reserves blocks of them for
/// Hyper-V and WSL, so a fixed port there may stop working after a restart.
const MAX_PORT: u16 = 32767;

/// Says why a fixed port can't be used, or None when it can.
pub fn port_problem(p: u16) -> Option<String> {
    if !(MIN_PORT..=MAX_PORT).contains(&p) {
        return Some(format!(
            "Pick a port from {MIN_PORT} to {MAX_PORT}. Lower ones belong to the system; higher ones are \
             handed out by Windows and Linux for other connections. {SUGGESTED_PORT} is a good choice."
        ));
    }
    TAKEN_PORTS
        .iter()
        .find(|(n, _)| *n == p)
        .map(|(_, who)| format!("Port {p} is used by {who}. Pick another, like {SUGGESTED_PORT}."))
}

/// A port that could not be opened, in words.
fn bind_problem(p: u16, e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::AddrInUse => {
            format!("Port {p} is already used by another program. Pick another port.")
        }
        std::io::ErrorKind::PermissionDenied => format!(
            "Port {p} is reserved by the system (on Windows, often for Hyper-V or WSL). Pick another port."
        ),
        _ => format!("Port {p} can't be used ({e}). Pick another port."),
    }
}

/// A name for this computer, as typed in Settings.
const NAME_KEY: &str = "sync_device_name";
const MAX_NAME: usize = 40;

fn clean_name(name: &str) -> Option<String> {
    let n: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    (!n.is_empty()).then_some(n)
}

pub struct SyncService {
    db: Arc<Db>,
    blobs: Arc<dyn BlobStore>,
    data_dir: PathBuf,
    inner: Mutex<Inner>,
    notify: Mutex<Option<Notify>>,
}

/// This computer's name as other devices show it.
pub fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().chars().take(60).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "This computer".into())
}

pub fn platform() -> String {
    std::env::consts::OS.to_string()
}

/// Home and office networks only: private, link-local and loopback.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_loopback(),
        IpAddr::V6(a) => {
            let first = a.segments()[0];
            a.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

/// One of the connections being answered; frees its place when dropped.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    /// A place for one more connection, or None when `MAX_ANSWERS` are busy.
    fn take(active: &Arc<AtomicUsize>) -> Option<Self> {
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_ANSWERS {
            active.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Self(Arc::clone(active)))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Tries against the pairing code on show. A few wrong ones use the code up,
/// so a device on the network can't guess it, and one device pairs at a time
/// so each try is counted.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tries {
    misses: u8,
    busy: bool,
}

impl Tries {
    /// Starts a try. False when another is going on.
    fn begin(&mut self) -> bool {
        !std::mem::replace(&mut self.busy, true)
    }

    /// A try failed. True when the code is now used up.
    fn miss(&mut self) -> bool {
        self.busy = false;
        self.misses = self.misses.saturating_add(1);
        self.misses >= MAX_PAIR_TRIES
    }

    /// A try worked.
    fn done(&mut self) {
        self.busy = false;
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
        log::error!("sync: could not start {name}: {e}");
    }
}

fn connect(addrs: &[SocketAddr]) -> AppResult<TcpStream> {
    let mut last = None;
    for a in addrs {
        match TcpStream::connect_timeout(a, CONNECT_TIMEOUT) {
            Ok(s) => {
                s.set_read_timeout(Some(IO_TIMEOUT))?;
                s.set_write_timeout(Some(IO_TIMEOUT))?;
                s.set_nodelay(true)?;
                return Ok(s);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(match last {
        Some(e) => e.into(),
        None => AppError::validation("That device is not on this network right now"),
    })
}

fn code_digits(code: &str) -> String {
    code.chars().filter(char::is_ascii_digit).collect()
}

/// The first part of an id, enough to tell devices apart in a report.
fn short(id: &str) -> String {
    id.chars().take(8).collect()
}

impl SyncService {
    pub fn new(db: Arc<Db>, blobs: Arc<dyn BlobStore>, data_dir: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            db,
            blobs,
            data_dir,
            inner: Mutex::new(Inner::default()),
            notify: Mutex::new(None),
        })
    }

    pub fn set_notify(&self, f: Notify) {
        if let Ok(mut n) = self.notify.lock() {
            *n = Some(f);
        }
    }

    fn notify(&self, notes: bool) {
        if let Ok(n) = self.notify.lock()
            && let Some(f) = n.as_ref()
        {
            f(notes);
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> AppResult<T> {
        let mut g = self.inner.lock()?;
        Ok(f(&mut g))
    }

    pub fn is_enabled(&self) -> bool {
        self.db
            .read(|c| settings::get_raw(c, ENABLED_KEY))
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    fn running(&self) -> bool {
        self.with(|i| i.run.is_some()).unwrap_or(false)
    }
}
