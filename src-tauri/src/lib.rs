//! NexTaskSpace: personal, offline-first, multi-project task tracker.

pub mod backup;
pub mod blob;
pub mod cli;
pub mod commands;
pub mod db;
pub mod desktop;
pub mod error;
pub mod live;
pub mod models;
pub mod note_windows;
pub mod private;
pub mod richtext;
pub mod services;
pub mod skill;
pub mod state;
pub mod sync;

use tauri::Manager;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

use state::{AppPaths, AppState};

/// `--data-dir DIR` (or `--data-dir=DIR`) opens another workspace, such as a
/// demo, in place of the usual data folder. Only one copy of the app runs at
/// a time, so quit the app before starting it with another folder.
pub fn data_dir_arg(args: impl IntoIterator<Item = String>) -> Option<std::path::PathBuf> {
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        if a == "--data-dir" {
            return args.next().filter(|d| !d.trim().is_empty()).map(Into::into);
        }
        if let Some(d) = a.strip_prefix("--data-dir=") {
            return (!d.trim().is_empty()).then(|| d.into());
        }
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        // Must be registered first: a second launch focuses the running app
        // instead of opening the database a second time.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            desktop::show_main(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .clear_targets()
                .target(Target::new(TargetKind::LogDir {
                    file_name: Some("nextaskspace".into()),
                }))
                .target(Target::new(TargetKind::Stdout))
                .max_file_size(5_000_000)
                .rotation_strategy(RotationStrategy::KeepSome(5))
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // Stored images for the editor: <img src="http://nts.localhost/<sha256>">.
        .register_uri_scheme_protocol("nts", |ctx, req| {
            commands::files::serve(ctx.app_handle(), &req)
        })
        .setup(|app| {
            let other_dir = data_dir_arg(std::env::args().skip(1));
            let data_dir = match &other_dir {
                Some(dir) => dir.clone(),
                None => app.path().app_data_dir()?,
            };
            let log_dir = app.path().app_log_dir()?;
            if let Some(dir) = &other_dir {
                log::info!("using the data folder {}", dir.display());
                // Say which workspace this is, so a demo is never mistaken
                // for the real one.
                if let Some(w) = app.get_webview_window("main") {
                    let name = dir.file_name().map_or_else(
                        || dir.display().to_string(),
                        |n| n.to_string_lossy().into_owned(),
                    );
                    let _ = w.set_title(&format!("NexTaskSpace ({name})"));
                }
            }
            let state = AppState::init(AppPaths::new(&data_dir, &log_dir)).map_err(|e| {
                log::error!("startup failed: {e}");
                Box::new(e) as Box<dyn std::error::Error>
            })?;
            let (capture, note) = state
                .db
                .read(db::settings::load)
                .map(|s| (s.quick_capture_shortcut, s.note_shortcut))
                .unwrap_or_else(|_| ("Ctrl+Alt+Space".into(), "Ctrl+Alt+N".into()));
            let sync = std::sync::Arc::clone(&state.sync);
            app.manage(state);
            app.manage(desktop::Unsaved::default());
            desktop::setup_tray(app.handle(), &note)?;
            if let Err(e) = desktop::register_shortcuts(app.handle(), &capture, &note) {
                log::warn!("global shortcuts not registered: {e}");
            }
            commands::backup::start_scheduler(app.handle().clone());
            live::start(app.handle().clone());
            note_windows::sync(app.handle(), None);
            let handle = app.handle().clone();
            sync.set_notify(Box::new(move |notes| {
                // Notes that came from another device: refresh open note windows.
                if notes {
                    note_windows::sync(&handle, None);
                }
                if let Err(e) = tauri::Emitter::emit(&handle, "sync-changed", ()) {
                    log::warn!("sync: {e}");
                }
            }));
            sync.start_if_enabled();
            Ok(())
        })
        .on_window_event(desktop::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::open_app_folder,
            commands::show_snap_layouts,
            commands::get_settings,
            commands::update_settings,
            commands::data::list_projects,
            commands::data::create_project,
            commands::data::update_project,
            commands::data::set_project_status,
            commands::data::delete_project,
            commands::data::list_tickets,
            commands::data::search_tickets,
            commands::data::get_ticket,
            commands::data::add_comment,
            commands::data::edit_comment,
            commands::data::delete_comment,
            commands::data::create_ticket,
            commands::data::update_ticket,
            commands::data::move_ticket,
            commands::data::delete_ticket,
            commands::data::counts,
            commands::data::list_labels,
            commands::data::project_labels,
            commands::data::create_label,
            commands::data::update_label,
            commands::data::delete_label,
            commands::data::set_ticket_labels,
            commands::data::list_epics,
            commands::data::create_epic,
            commands::data::update_epic,
            commands::data::list_epics_with_stats,
            commands::data::project_overview,
            commands::data::delete_epic,
            commands::data::list_releases,
            commands::data::create_release,
            commands::data::update_release,
            commands::data::delete_release,
            commands::data::list_history,
            commands::data::close_week_now,
            commands::data::reopen_ticket,
            commands::data::export_history_week,
            commands::data::set_unsaved,
            commands::data::quit_app,
            commands::notes::list_notes,
            commands::notes::get_note,
            commands::notes::create_note,
            commands::notes::update_note,
            commands::notes::archive_note,
            commands::notes::restore_note,
            commands::notes::delete_note,
            commands::notes::show_all_notes,
            commands::notes::hide_all_notes,
            commands::data::calendar,
            commands::data::report,
            commands::data::get_today,
            commands::data::plan_add,
            commands::data::plan_remove,
            commands::data::plan_reorder,
            commands::data::ticket_history,
            commands::data::ticket_revision,
            commands::data::undo_ticket_event,
            commands::data::restore_ticket_event,
            commands::data::recent_activity,
            commands::data::capture_ticket,
            commands::data::open_capture,
            commands::data::close_capture,
            commands::data::list_board_columns,
            commands::data::save_board_columns,
            commands::data::get_profile_picture,
            commands::data::set_profile_picture,
            commands::agents::undo_activity,
            commands::agents::agent_setups,
            commands::backup::backup_now,
            commands::backup::list_backups,
            commands::backup::preview_restore,
            commands::backup::backup_key,
            commands::backup::workspace_is_locked,
            commands::backup::restore_backup,
            commands::backup::export_data,
            commands::backup::export_preview,
            commands::backup::export_workspace,
            commands::backup::plan_import,
            commands::backup::apply_import,
            commands::backup::storage_info,
            commands::backup::set_backup_dir,
            commands::backup::show_in_folder,
            commands::files::upload_attachment,
            commands::files::attach_file,
            commands::files::save_attachment,
            commands::files::delete_attachment,
            commands::sync::sync_status,
            commands::sync::sync_set_enabled,
            commands::sync::sync_start_pairing,
            commands::sync::sync_cancel_pairing,
            commands::sync::sync_join,
            commands::sync::sync_remove_device,
            commands::sync::sync_now,
            commands::sync::sync_join_address,
            commands::sync::sync_set_address,
            commands::sync::sync_set_port,
            commands::sync::sync_diagnostics,
            commands::sync::sync_set_device_name,
            commands::sync::sync_rename_device,
        ])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        log::error!("NexTaskSpace stopped with an error: {e}");
        eprintln!("NexTaskSpace stopped with an error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::data_dir_arg;
    use std::path::PathBuf;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn data_dir_comes_from_the_launch_arguments() {
        assert_eq!(data_dir_arg(args(&[])), None);
        assert_eq!(
            data_dir_arg(args(&["--data-dir", "C:/demo"])),
            Some(PathBuf::from("C:/demo"))
        );
        assert_eq!(
            data_dir_arg(args(&["x", "--data-dir=C:/demo"])),
            Some(PathBuf::from("C:/demo"))
        );
        assert_eq!(data_dir_arg(args(&["--data-dir"])), None);
        assert_eq!(data_dir_arg(args(&["--data-dir="])), None);
    }
}
