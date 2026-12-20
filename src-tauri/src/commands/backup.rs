//! Backup, restore, export and storage. These touch files, so they run off
//! the main thread (async commands).

use std::path::{Path, PathBuf};

use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backup::export::{self, ExportOptions, ExportPreview};
use crate::backup::transfer::{self, ExportResult, ImportMode, ImportPlan};
use crate::backup::{self, BackupInfo, BackupKind, RestorePreview, StorageInfo};
use crate::db::{self, settings};
use crate::error::{AppError, AppResult};
use crate::models::Settings;
use crate::state::AppState;

fn dir(state: &AppState) -> AppResult<PathBuf> {
    backup::backup_dir(&state.db, &state.paths.data_dir)
}

#[tauri::command]
pub async fn backup_now(state: State<'_, AppState>) -> AppResult<BackupInfo> {
    let include = state.db.read(settings::load)?.backup_include_attachments;
    backup::create(
        &state.db,
        &*state.blobs,
        &dir(&state)?,
        BackupKind::Manual,
        include,
    )
}

#[tauri::command]
pub async fn list_backups(state: State<'_, AppState>) -> AppResult<Vec<BackupInfo>> {
    backup::list(&dir(&state)?)
}

#[tauri::command]
pub async fn preview_restore(
    state: State<'_, AppState>,
    path: String,
    key: Option<String>,
) -> AppResult<RestorePreview> {
    backup::preview_with(&state.db, Path::new(&path), key.as_deref())
}

/// The backup key, in groups of eight digits, to copy somewhere safe. Made
/// now if no backup has been made yet. Only the person can ask: agents have
/// no command that prints it.
#[tauri::command]
pub async fn backup_key(state: State<'_, AppState>) -> AppResult<String> {
    let file = state
        .db
        .key_file()
        .ok_or_else(|| AppError::Internal("no backup key file".into()))?;
    Ok(backup::key::display(&backup::key::load_or_create(file)?))
}

/// Returns the safety backup made before the restore.
#[tauri::command]
pub async fn restore_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    key: Option<String>,
) -> AppResult<BackupInfo> {
    let safety = backup::restore_with(
        &state.db,
        &*state.blobs,
        Path::new(&path),
        &dir(&state)?,
        key.as_deref(),
    )?;
    crate::desktop::notify_changed(&app);
    Ok(safety)
}

/// Writes an export with the chosen filters. Returns the ticket count.
#[tauri::command]
pub async fn export_data(
    state: State<'_, AppState>,
    options: ExportOptions,
    path: String,
) -> AppResult<usize> {
    export::export(&state.db, &*state.blobs, &options, Path::new(&path))
}

/// How many tickets an export with these filters would hold.
#[tauri::command]
pub async fn export_preview(
    state: State<'_, AppState>,
    options: ExportOptions,
) -> AppResult<ExportPreview> {
    export::preview(&state.db, &options)
}

/// Writes the workspace JSON (and its images zip next to it). With a
/// passphrase: one locked zip instead.
#[tauri::command]
pub async fn export_workspace(
    state: State<'_, AppState>,
    path: String,
    passphrase: Option<String>,
) -> AppResult<ExportResult> {
    transfer::export_workspace_with(
        &state.db,
        &*state.blobs,
        Path::new(&path),
        passphrase.as_deref(),
    )
}

/// Whether a workspace export is a zip, which is how locked ones are made, so
/// the page can ask for the passphrase before it plans the import.
#[tauri::command]
pub async fn workspace_is_locked(path: String) -> AppResult<bool> {
    transfer::is_zip(Path::new(&path))
}

/// Dry run of an import: counts and collisions. Changes nothing.
#[tauri::command]
pub async fn plan_import(
    state: State<'_, AppState>,
    path: String,
    mode: ImportMode,
    project_id: Option<String>,
    passphrase: Option<String>,
) -> AppResult<ImportPlan> {
    transfer::plan_with(
        &state.db,
        &*state.blobs,
        Path::new(&path),
        mode,
        project_id.as_deref(),
        passphrase.as_deref(),
    )
}

#[tauri::command]
pub async fn apply_import(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    mode: ImportMode,
    project_id: Option<String>,
    confirm: Option<String>,
    passphrase: Option<String>,
) -> AppResult<ImportPlan> {
    let out = transfer::apply_with(
        &state.db,
        &*state.blobs,
        &dir(&state)?,
        Path::new(&path),
        mode,
        project_id.as_deref(),
        confirm.as_deref(),
        passphrase.as_deref(),
    )?;
    crate::desktop::notify_changed(&app);
    Ok(out)
}

#[tauri::command]
pub async fn storage_info(state: State<'_, AppState>) -> AppResult<StorageInfo> {
    backup::storage(
        &state.db,
        &state.paths.db_file,
        &state.paths.attachments_dir,
        &dir(&state)?,
    )
}

/// Sets the backup folder; `None` goes back to the default.
#[tauri::command]
pub fn set_backup_dir(state: State<'_, AppState>, path: Option<String>) -> AppResult<Settings> {
    let path = path.filter(|p| !p.trim().is_empty());
    if let Some(p) = &path {
        let p = Path::new(p);
        std::fs::create_dir_all(p)?;
        // Check it is writable before saving it.
        let probe = p.join(".nextaskspace-write-test");
        std::fs::write(&probe, b"ok")
            .map_err(|e| AppError::validation(format!("Can't write to that folder ({e})")))?;
        let _ = std::fs::remove_file(probe);
    }
    state.db.write(&crate::models::Actor::Me, |w| {
        settings::set_raw(
            w.conn(),
            "backup_dir",
            &path.clone().map_or(Value::Null, Value::from),
            w.now(),
        )?;
        db::settings::load(w.conn())
    })
}

/// Whether `path` is `root` or inside it, once links and `..` are resolved.
fn is_within(root: &Path, path: &Path) -> bool {
    match (root.canonicalize(), path.canonicalize()) {
        (Ok(root), Ok(path)) => path.starts_with(root),
        _ => false,
    }
}

/// Opens the file manager at a file (selected) or folder. Only the backup
/// folder and the data folder: the page lists backups and asks to show one,
/// and nothing else needs this.
#[tauri::command]
pub fn show_in_folder(state: State<'_, AppState>, path: String) -> AppResult<()> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err(AppError::NotFound("file".into()));
    }
    let backups = dir(&state)?;
    if !is_within(&backups, p) && !is_within(&state.paths.data_dir, p) {
        return Err(AppError::validation(
            "Only backups and the data folder can be shown",
        ));
    }
    #[cfg(windows)]
    let result = if p.is_dir() {
        std::process::Command::new("explorer").arg(p).spawn()
    } else {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", p.display()))
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg("-R").arg(p).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open")
        .arg(if p.is_dir() {
            p
        } else {
            p.parent().unwrap_or(p)
        })
        .spawn();
    result.map(|_| ()).map_err(AppError::from)
}

/// Every 10 minutes: runs the weekly close (closed tickets of past weeks go
/// to History) and an automatic backup if one is due. Once a day it also
/// trims the sync change log.
pub fn start_scheduler(app: AppHandle) {
    use tauri::Manager;
    let spawned = std::thread::Builder::new()
        .name("backup-scheduler".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(60));
            let mut compacted: Option<std::time::Instant> = None;
            loop {
                if let Some(state) = app.try_state::<AppState>() {
                    let date = crate::services::local_today();
                    match state.db.write(&crate::models::Actor::System, |w| {
                        crate::services::history::weekly_close(w, &date)
                    }) {
                        Ok(0) => {}
                        Ok(_) => crate::desktop::notify_changed(&app),
                        Err(e) => log::error!("weekly close failed: {e}"),
                    }
                    match state.db.write(&crate::models::Actor::System, |w| {
                        crate::services::notes::purge_archived(w)
                    }) {
                        Ok(0) => {}
                        Ok(n) => {
                            log::info!("removed {n} note(s) archived over 90 days ago");
                            crate::note_windows::sync(&app, None);
                        }
                        Err(e) => log::error!("note cleanup failed: {e}"),
                    }
                    match backup::run_if_due(&state.db, &*state.blobs, &state.paths.data_dir) {
                        Ok(Some(b)) => log::info!("automatic backup: {}", b.file_name),
                        Ok(None) => {}
                        Err(e) => log::error!("automatic backup failed: {e}"),
                    }
                    // Once a day: drop sync history that can never matter again.
                    if compacted
                        .is_none_or(|t: std::time::Instant| t.elapsed().as_secs() >= 24 * 3600)
                    {
                        compacted = Some(std::time::Instant::now());
                        match state
                            .db
                            .sync_write(|tx, now| crate::sync::engine::compact(tx, now))
                        {
                            Ok(0) => {}
                            Ok(n) => log::info!("removed {n} old change log rows"),
                            Err(e) => log::error!("change log cleanup failed: {e}"),
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(600));
            }
        });
    if let Err(e) = spawned {
        log::error!("could not start the backup scheduler: {e}");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::is_within;

    #[test]
    fn only_paths_inside_the_folder_count() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let file = root.path().join("a.zip");
        std::fs::write(&file, b"x").unwrap();
        let outside = other.path().join("b.zip");
        std::fs::write(&outside, b"x").unwrap();
        assert!(is_within(root.path(), &file));
        assert!(is_within(root.path(), root.path()));
        assert!(!is_within(root.path(), &outside));
        // `..` can't climb out.
        let sneaky = root
            .path()
            .join("..")
            .join(other.path().file_name().unwrap())
            .join("b.zip");
        assert!(!is_within(root.path(), &sneaky));
        assert!(!is_within(root.path(), &root.path().join("missing")));
    }
}
