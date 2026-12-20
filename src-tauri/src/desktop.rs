//! Desktop integration: the tray icon, the quick-capture window, the global
//! shortcut, and closing the main window to the tray.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::db::settings;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const MAIN: &str = "main";
/// Sent to the main window when it is asked to close with unsaved edits.
pub const CLOSE_REQUESTED: &str = "close-requested";

/// Set by the main window while a ticket has unsaved edits, so closing the
/// app asks first.
#[derive(Default)]
pub struct Unsaved(pub std::sync::atomic::AtomicBool);
pub const CAPTURE: &str = "capture";
/// Sent to the main window after a write it did not make itself.
pub const DATA_CHANGED: &str = "data-changed";

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Tells the main window to reload its data.
pub fn notify_changed<R: Runtime>(app: &AppHandle<R>) {
    if let Err(e) = app.emit_to(MAIN, DATA_CHANGED, ()) {
        log::warn!("could not notify the main window: {e}");
    }
}

/// Runs `f` on the main thread once the current event has been handled.
///
/// On Windows a command from a webview is handled inside WebView2's
/// message handler, and a new webview cannot finish being created until
/// that handler returns: building one there waits forever (the window still
/// paints, but the command never answers). `run_on_main_thread` called on
/// the main thread runs `f` at once, still inside the handler, so the call
/// is posted from another thread instead, which queues it on the event loop.
pub fn later<R: Runtime>(app: &AppHandle<R>, f: impl FnOnce(&AppHandle<R>) + Send + 'static) {
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("ui-later".into())
        .spawn(move || {
            let inner = handle.clone();
            if let Err(e) = handle.run_on_main_thread(move || f(&inner)) {
                log::error!("could not queue window work: {e}");
            }
        });
    if let Err(e) = spawned {
        log::error!("could not queue window work: {e}");
    }
}

/// Shows the quick-capture window, creating it on first use (on the event
/// loop, see [`later`]).
pub fn open_capture<R: Runtime>(app: &AppHandle<R>) {
    later(app, open_capture_now);
}

fn open_capture_now<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(CAPTURE) {
        let _ = w.center();
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("capture-shown", ());
        return;
    }
    let built = WebviewWindowBuilder::new(
        app,
        CAPTURE,
        WebviewUrl::App("index.html?window=capture".into()),
    )
    .title("Quick capture")
    .inner_size(520.0, 132.0)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .center()
    .focused(true)
    .disable_drag_drop_handler()
    .build();
    if let Err(e) = built {
        log::error!("could not open quick capture: {e}");
    }
}

pub fn hide_capture<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(CAPTURE) {
        let _ = w.hide();
    }
}

/// The tray's New note item, kept to show the note shortcut beside it.
pub struct TrayNewNote<R: Runtime>(pub MenuItem<R>);

fn parse_shortcut(text: &str, example: &str) -> AppResult<Shortcut> {
    text.trim()
        .parse()
        .map_err(|_| AppError::validation(format!("{text} is not a shortcut. Try {example}.")))
}

/// Whether shortcuts that work from any app can work here. A Linux Wayland
/// session gives apps no way to take keys pressed in other apps.
pub fn global_shortcuts_work() -> bool {
    #[cfg(target_os = "linux")]
    {
        !is_wayland(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code))]
fn is_wayland(session_type: Option<&str>, wayland_display: Option<&str>) -> bool {
    session_type.is_some_and(|t| t.trim().eq_ignore_ascii_case("wayland"))
        || wayland_display.is_some_and(|d| !d.trim().is_empty())
}

/// Replaces both shortcuts that work from any app: quick capture and a new
/// note. Fails with a validation error when one isn't a shortcut, both are
/// the same, or another app already owns one. Where they can't work
/// (Wayland) they are still checked, then left unregistered.
pub fn register_shortcuts<R: Runtime>(
    app: &AppHandle<R>,
    capture: &str,
    note: &str,
) -> AppResult<()> {
    let capture_sc = parse_shortcut(capture, "Ctrl+Alt+Space")?;
    let note_sc = parse_shortcut(note, "Ctrl+Alt+N")?;
    if capture_sc == note_sc {
        return Err(AppError::validation(
            "Quick capture and New note need different shortcuts",
        ));
    }
    if !global_shortcuts_work() {
        return Ok(());
    }
    let gs = app.global_shortcut();
    gs.unregister_all()
        .map_err(|e| AppError::Internal(format!("could not clear shortcuts: {e}")))?;
    let taken = |text: &str, e: tauri_plugin_global_shortcut::Error| {
        AppError::validation(format!(
            "{text} could not be registered. Another app may be using it. ({e})"
        ))
    };
    gs.on_shortcut(capture_sc, |app, _sc, event| {
        if event.state == ShortcutState::Pressed {
            open_capture(app);
        }
    })
    .map_err(|e| taken(capture, e))?;
    gs.on_shortcut(note_sc, |app, _sc, event| {
        if event.state == ShortcutState::Pressed {
            crate::note_windows::new_note(app);
        }
    })
    .map_err(|e| taken(note, e))?;
    if let Some(item) = app.try_state::<TrayNewNote<R>>() {
        let _ = item.0.set_accelerator(Some(note.trim()));
    }
    Ok(())
}

pub fn setup_tray<R: Runtime>(app: &AppHandle<R>, note_shortcut: &str) -> tauri::Result<()> {
    let keys = global_shortcuts_work().then_some(note_shortcut);
    let new_note = MenuItem::with_id(app, "new_note", "New note", true, keys)?;
    let show_notes = MenuItem::with_id(app, "show_notes", "Show all notes", true, None::<&str>)?;
    let hide_notes = MenuItem::with_id(app, "hide_notes", "Hide all notes", true, None::<&str>)?;
    let notes_line = MenuItem::with_id(app, "notes_line", "No notes yet", false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let open = MenuItem::with_id(app, "open", "Open NexTaskSpace", true, None::<&str>)?;
    let capture = MenuItem::with_id(app, "capture", "Quick capture", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit NexTaskSpace", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &new_note,
            &show_notes,
            &hide_notes,
            &notes_line,
            &sep1,
            &open,
            &capture,
            &sep2,
            &quit,
        ],
    )?;
    app.manage(TrayNewNote(new_note.clone()));
    app.manage(crate::note_windows::NotesTrayLine(notes_line));
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("NexTaskSpace")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "capture" => open_capture(app),
            "new_note" => crate::note_windows::new_note(app),
            "show_notes" | "hide_notes" => {
                let show = event.id().as_ref() == "show_notes";
                if let Err(e) = crate::note_windows::set_all_visible(app, show) {
                    log::error!("could not change notes: {e}");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Main window: closing hides to the tray when that setting is on.
/// Capture window: hides when it loses focus.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    match (window.label(), event) {
        (MAIN, WindowEvent::CloseRequested { api, .. }) => {
            let to_tray = window
                .app_handle()
                .try_state::<AppState>()
                .and_then(|s| s.db.read(settings::load).ok())
                .is_some_and(|s| s.minimize_to_tray);
            let unsaved = window
                .app_handle()
                .try_state::<Unsaved>()
                .is_some_and(|u| u.0.load(std::sync::atomic::Ordering::SeqCst));
            if to_tray {
                // Hidden, not closed: unsaved edits stay where they are.
                api.prevent_close();
                let _ = window.hide();
            } else if unsaved {
                api.prevent_close();
                let _ = window.emit_to(MAIN, CLOSE_REQUESTED, ());
            } else {
                window.app_handle().exit(0);
            }
        }
        (CAPTURE, WindowEvent::Focused(false)) => {
            let _ = window.hide();
        }
        _ => crate::note_windows::on_window_event(window, event),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_typical_shortcuts_parse() {
        for s in [
            "Ctrl+Alt+Space",
            "ctrl+shift+k",
            "Alt+Shift+N",
            "CommandOrControl+Alt+I",
        ] {
            assert!(s.parse::<Shortcut>().is_ok(), "{s} should parse");
        }
        assert!("Ctrl+".parse::<Shortcut>().is_err());
        assert!("hello world".parse::<Shortcut>().is_err());
    }

    #[test]
    fn wayland_is_detected_from_either_variable() {
        assert!(is_wayland(Some("wayland"), None));
        assert!(is_wayland(Some("x11"), Some("wayland-0")));
        assert!(!is_wayland(Some("x11"), None));
        assert!(!is_wayland(Some("x11"), Some("")));
        assert!(!is_wayland(None, None));
    }
}
