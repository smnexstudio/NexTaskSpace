//! Sync with the person's own devices on the same network. These may wait on
//! the network, so they run off the main thread (async commands).

use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;
use crate::sync::{JoinMode, SyncStatus};

#[tauri::command]
pub async fn sync_status(state: State<'_, AppState>) -> AppResult<SyncStatus> {
    state.sync.status()
}

#[tauri::command]
pub async fn sync_set_enabled(state: State<'_, AppState>, on: bool) -> AppResult<SyncStatus> {
    state.sync.set_enabled(on)?;
    state.sync.status()
}

#[tauri::command]
pub async fn sync_start_pairing(state: State<'_, AppState>) -> AppResult<SyncStatus> {
    state.sync.start_pairing()?;
    state.sync.status()
}

#[tauri::command]
pub async fn sync_cancel_pairing(state: State<'_, AppState>) -> AppResult<SyncStatus> {
    state.sync.cancel_pairing()?;
    state.sync.status()
}

#[tauri::command]
pub async fn sync_join(
    state: State<'_, AppState>,
    device_id: String,
    code: String,
    mode: JoinMode,
) -> AppResult<SyncStatus> {
    state.sync.join(&device_id, &code, mode)?;
    state.sync.status()
}

#[tauri::command]
pub async fn sync_remove_device(
    state: State<'_, AppState>,
    device_id: String,
) -> AppResult<SyncStatus> {
    state.sync.remove(&device_id)?;
    state.sync.status()
}

#[tauri::command]
pub async fn sync_now(state: State<'_, AppState>) -> AppResult<SyncStatus> {
    state.sync.sync_now()?;
    state.sync.status()
}

/// Pairs with a device showing a code, by the address it shows.
#[tauri::command]
pub async fn sync_join_address(
    state: State<'_, AppState>,
    address: String,
    code: String,
    mode: JoinMode,
) -> AppResult<SyncStatus> {
    state.sync.join_address(&address, &code, mode)?;
    state.sync.status()
}

/// Sets or clears (empty) the address a paired device is tried at.
#[tauri::command]
pub async fn sync_set_address(
    state: State<'_, AppState>,
    device_id: String,
    address: Option<String>,
) -> AppResult<SyncStatus> {
    state.sync.set_address(&device_id, address.as_deref())?;
    state.sync.status()
}

/// Listens on a fixed port (None: a free one each time).
#[tauri::command]
pub async fn sync_set_port(state: State<'_, AppState>, port: Option<u16>) -> AppResult<SyncStatus> {
    state.sync.set_port(port)?;
    state.sync.status()
}

/// Renames this computer as other devices see it (None: the system's name).
#[tauri::command]
pub async fn sync_set_device_name(
    state: State<'_, AppState>,
    name: Option<String>,
) -> AppResult<SyncStatus> {
    state.sync.set_device_name(name.as_deref())?;
    state.sync.status()
}

/// Names a paired device on this computer only (None: its own name).
#[tauri::command]
pub async fn sync_rename_device(
    state: State<'_, AppState>,
    device_id: String,
    name: Option<String>,
) -> AppResult<SyncStatus> {
    state.sync.rename_device(&device_id, name.as_deref())?;
    state.sync.status()
}

/// A plain-text report on sync, to copy when it does not work.
#[tauri::command]
pub async fn sync_diagnostics(state: State<'_, AppState>) -> AppResult<String> {
    state.sync.diagnostics()
}
