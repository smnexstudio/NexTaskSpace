//! Sticky-note windows: one small frameless window per visible note. A note
//! sits at desktop level (under the windows you open) unless it is pinned,
//! which keeps it above every window.

use tauri::menu::MenuItem;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewUrl,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::desktop::MAIN;
use crate::error::AppResult;
use crate::models::{Actor, NewNote, Note, NotePatch};
use crate::services::notes;
use crate::state::AppState;

const PREFIX: &str = "note-";
/// Sent to a note window with the note after it changed elsewhere.
pub const NOTE_UPDATED: &str = "note-updated";
/// Sent to the main window when any note changed.
pub const NOTES_CHANGED: &str = "notes-changed";

/// The tray's "3 of 5 notes on the desktop" line, kept to update its text.
pub struct NotesTrayLine<R: Runtime>(pub MenuItem<R>);

pub fn label(id: &str) -> String {
    format!("{PREFIX}{id}")
}

fn note_id(label: &str) -> Option<&str> {
    label.strip_prefix(PREFIX)
}

fn open<R: Runtime>(app: &AppHandle<R>, n: &Note, index: usize, focus: bool) {
    let state = app.state::<AppState>();
    let geometry = state.db.read(|c| notes::geometry(c, &n.id)).ok().flatten();
    let offset = 32.0 * index as f64;
    let built = WebviewWindowBuilder::new(
        app,
        label(&n.id),
        WebviewUrl::App(format!("index.html?window=note&id={}", n.id).into()),
    )
    .title(if n.title.is_empty() { "Note" } else { &n.title })
    .inner_size(280.0, 250.0)
    .min_inner_size(200.0, 140.0)
    .position(80.0 + offset, 80.0 + offset)
    .decorations(false)
    .skip_taskbar(true)
    .maximizable(false)
    .minimizable(false)
    .always_on_top(n.pinned)
    .always_on_bottom(!n.pinned)
    .visible(false)
    .focused(focus)
    .disable_drag_drop_handler()
    .build();
    match built {
        Ok(w) => {
            if let Some((x, y, width, height)) = geometry {
                let _ = w.set_position(PhysicalPosition::new(x, y));
                let _ = w.set_size(PhysicalSize::new(width, height));
            }
            let _ = w.show();
            if focus {
                let _ = w.set_focus();
            }
        }
        Err(e) => log::error!("could not open note window: {e}"),
    }
}

/// Opens, updates or closes every note window to match the database, and
/// updates the tray line. `focus` gives keyboard focus to that note.
///
/// The work runs later on the event loop, see [`crate::desktop::later`]:
/// a window cannot be built while a command from a webview is still being
/// handled.
pub fn sync<R: Runtime>(app: &AppHandle<R>, focus: Option<&str>) {
    let focus = focus.map(str::to_string);
    crate::desktop::later(app, move |h| sync_now(h, focus.as_deref()));
}

fn sync_now<R: Runtime>(app: &AppHandle<R>, focus: Option<&str>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let all = match state.db.read(notes::list) {
        Ok(n) => n,
        Err(e) => {
            log::error!("could not list notes: {e}");
            return;
        }
    };
    let shown: Vec<&Note> = all
        .iter()
        .filter(|n| n.archived_at.is_none() && n.visible)
        .collect();
    // Close windows of notes that are hidden, archived or gone.
    for (l, w) in app.webview_windows() {
        if let Some(id) = note_id(&l)
            && !shown.iter().any(|n| n.id == id)
        {
            let _ = w.destroy();
        }
    }
    for (i, n) in shown.iter().enumerate() {
        let wants_focus = focus == Some(n.id.as_str());
        match app.get_webview_window(&label(&n.id)) {
            Some(w) => {
                let _ = w.set_always_on_bottom(!n.pinned);
                let _ = w.set_always_on_top(n.pinned);
                let _ = w.set_title(if n.title.is_empty() { "Note" } else { &n.title });
                let _ = w.emit_to(label(&n.id), NOTE_UPDATED, n);
                if wants_focus {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            None => open(app, n, i, wants_focus),
        }
    }
    if let Some(line) = app.try_state::<NotesTrayLine<R>>() {
        let live = all.iter().filter(|n| n.archived_at.is_none()).count();
        let _ = line
            .0
            .set_text(format!("{} of {live} notes on the desktop", shown.len()));
    }
    let _ = app.emit_to(MAIN, NOTES_CHANGED, ());
}

/// Tray and shortcut: a new note in the Notes panel (notes are not put on
/// the desktop until asked), or the panel alone when all five are used.
pub fn new_note<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let made = state
        .db
        .write(&Actor::Me, |w| notes::create(w, NewNote::default()));
    let focus = match made {
        Ok(n) => {
            sync(app, None);
            Some(n.id)
        }
        Err(e) => {
            log::info!("new note refused: {e}");
            None
        }
    };
    crate::desktop::show_main(app);
    let _ = app.emit_to(MAIN, "open-notes", focus);
}

pub fn set_all_visible<R: Runtime>(app: &AppHandle<R>, visible: bool) -> AppResult<()> {
    let state = app.state::<AppState>();
    state
        .db
        .write(&Actor::Me, |w| notes::set_all_visible(w, visible))?;
    sync(app, None);
    Ok(())
}

/// Remembers where a note window was moved or resized to. Closing it
/// (Alt+F4) hides the note instead of losing it.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let Some(id) = note_id(window.label()) else {
        return;
    };
    let app = window.app_handle();
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let saved = match event {
        WindowEvent::Moved(p) => state.db.read(|c| notes::save_position(c, id, p.x, p.y)),
        WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => state
            .db
            .read(|c| notes::save_size(c, id, s.width, s.height)),
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let hidden = state.db.write(&Actor::Me, |w| {
                notes::update(
                    w,
                    id,
                    NotePatch {
                        visible: Some(false),
                        ..Default::default()
                    },
                )
            });
            sync(app, None);
            hidden.map(|_| ())
        }
        _ => Ok(()),
    };
    if let Err(e) = saved {
        log::warn!("note window: {e}");
    }
}
