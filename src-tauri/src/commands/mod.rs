//! Tauri commands: a thin layer that validates input, calls the data layer
//! and maps errors. Rules live in the data and service layers.

pub mod agents;
pub mod backup;
pub mod data;
pub mod files;
pub mod notes;
pub mod sync;

use tauri::State;

use crate::db;
use crate::error::{AppError, AppResult};
use crate::models::{Actor, AppInfo, Settings, SettingsPatch};
use crate::state::AppState;

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppResult<AppInfo> {
    let backend = state.sync.backend_name().to_string();
    Ok(AppInfo {
        name: "NexTaskSpace".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        schema_version: state.db.schema_version()?,
        device_id: state.db.device_id().to_string(),
        data_dir: state.paths.data_dir.display().to_string(),
        log_dir: state.paths.log_dir.display().to_string(),
        sync_backend: backend,
        global_shortcuts: crate::desktop::global_shortcuts_work(),
    })
}

/// Opens Windows 11's snap layouts for this window (Win+Z), as hovering the
/// system Maximize button does. The main window draws its own title bar, so
/// its Maximize button asks for it. Elsewhere it does nothing.
#[tauri::command]
pub fn show_snap_layouts() {
    #[cfg(windows)]
    snap::open();
}

#[cfg(windows)]
mod snap {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_LWIN, VK_Z,
    };

    fn key(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    pub fn open() {
        let keys = [
            key(VK_LWIN, false),
            key(VK_Z, false),
            key(VK_Z, true),
            key(VK_LWIN, true),
        ];
        let size = i32::try_from(std::mem::size_of::<INPUT>()).unwrap_or(i32::MAX);
        // SAFETY: a fixed array of fully initialised keyboard inputs, with its
        // length and the size of one element.
        let sent = unsafe { SendInput(keys.len() as u32, keys.as_ptr(), size) };
        if sent as usize != keys.len() {
            log::warn!("snap layouts: sent {sent} of {} keys", keys.len());
        }
    }
}

/// Opens the app's own data or log folder in the system file manager. Only
/// these two folders: the page never passes a path.
#[tauri::command]
pub fn open_app_folder(state: State<'_, AppState>, which: String) -> AppResult<()> {
    let dir = match which.as_str() {
        "data" => &state.paths.data_dir,
        "logs" => &state.paths.log_dir,
        _ => return Err(AppError::validation("Unknown folder")),
    };
    std::fs::create_dir_all(dir)?;
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program).arg(dir).spawn()?;
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    state.db.read(db::settings::load)
}

#[tauri::command]
pub fn update_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> AppResult<Settings> {
    let before = state.db.read(db::settings::load)?;
    let capture = patch
        .quick_capture_shortcut
        .clone()
        .unwrap_or_else(|| before.quick_capture_shortcut.clone());
    let note = patch
        .note_shortcut
        .clone()
        .unwrap_or_else(|| before.note_shortcut.clone());
    let new_shortcuts =
        capture.trim() != before.quick_capture_shortcut || note.trim() != before.note_shortcut;
    let restore = || {
        let _ = crate::desktop::register_shortcuts(
            &app,
            &before.quick_capture_shortcut,
            &before.note_shortcut,
        );
    };
    // Register first: a shortcut another app owns is refused before it is saved.
    if new_shortcuts && let Err(e) = crate::desktop::register_shortcuts(&app, &capture, &note) {
        restore();
        return Err(e);
    }
    let settings = match state
        .db
        .write(&Actor::Me, |w| db::settings::update(w, patch))
    {
        Ok(s) => s,
        Err(e) => {
            if new_shortcuts {
                restore();
            }
            return Err(e);
        }
    };
    Ok(settings)
}
