//! Sync between a person's own devices on the same network. Off until it is
//! turned on in Settings › Sync; while off, nothing touches the network.
//!
//! - [`engine`]: which changes to send and how received ones are written.
//!   It knows nothing about networks.
//! - [`wire`]: pairing (SPAKE2 with a one-time code) and the encrypted
//!   channel (Noise) over any byte stream.
//! - [`session`]: one exchange of changes and attachment files.
//! - [`service`]: the local-network transport: a listener, device discovery
//!   (mDNS) and a scheduler.
//!
//! Another transport (a shared folder, a phone app) reuses the engine and,
//! where it has a byte stream, the wire and session as they are.

pub mod engine;
pub mod service;
pub mod session;
pub mod summary;
pub mod wire;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use service::SyncService;

/// A paired device, for Settings › Sync.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SyncDevice {
    pub id: String,
    /// The name shown: the one given on this computer, else its own.
    pub name: String,
    /// The name the device gives itself.
    pub own_name: String,
    /// Renamed on this computer.
    pub renamed: bool,
    /// "windows", "macos", "linux", "android"...
    pub platform: String,
    /// Found on this network now.
    pub online: bool,
    pub paired_at: i64,
    pub last_sync_at: Option<i64>,
    /// Typed-in address, tried when discovery cannot find it.
    pub address: Option<String>,
    /// Why the last try to reach it failed, in plain words.
    pub problem: Option<String>,
    /// How far its clock is from this one (ms, + is ahead), when that is
    /// more than a minute.
    pub clock_off_ms: Option<i64>,
}

/// A device on this network that is not paired with this one.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct NearbyDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
    /// Showing a pairing code now (Add a device is open on it).
    pub pairing: bool,
}

/// The code this device shows while adding a device.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct PairingCode {
    pub code: String,
    pub expires_at: i64,
}

/// The last finished sync.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct LastSync {
    pub at: i64,
    pub device: String,
    pub received: u32,
    pub sent: u32,
    pub files: u32,
    /// Renumbered keys and renamed labels, in plain words.
    pub notes: Vec<String>,
    /// When the last sync that brought changes ran, and from which device.
    /// Syncs that bring nothing keep its list.
    pub changes_at: i64,
    pub changes_from: String,
    /// What that sync brought in, first [`summary::SHOWN`] items.
    pub changes: Vec<SyncItem>,
    /// Items left out of `changes`.
    pub more: u32,
    /// Tasks edited on both devices: one version lost and is in history.
    pub clashes: Vec<SyncClash>,
}

/// One thing a sync brought in, with what is needed to open it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SyncItem {
    /// task, note, epic, release or project.
    pub kind: String,
    pub id: String,
    pub project_id: Option<String>,
    /// "WEB-12 · Fix the header", a note title, a release name...
    pub label: String,
    pub deleted: bool,
}

/// A task whose fields both devices changed while apart.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SyncClash {
    pub task: SyncItem,
    /// Lower-case field names: "title", "description"...
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SyncStatus {
    pub enabled: bool,
    /// This computer's name, as other devices see it.
    pub device_name: String,
    pub devices: Vec<SyncDevice>,
    pub nearby: Vec<NearbyDevice>,
    pub pairing: Option<PairingCode>,
    /// Set once a device joined with the current code.
    pub paired_with: Option<String>,
    pub last: Option<LastSync>,
    pub error: Option<String>,
    /// A sync is running now.
    pub syncing: bool,
    /// The port this device listens on while sync is on.
    pub port: Option<u16>,
    /// The port set in Settings; None picks a free one each time.
    pub fixed_port: Option<u16>,
    /// This device's network addresses, to type in on another device.
    pub addresses: Vec<String>,
}

/// When joining: keep both computers' data, or take the other's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum JoinMode {
    Merge,
    Replace,
}
