//! Commands for sticky notes. Every write updates the note windows to match.

use tauri::{AppHandle, State};

use crate::error::AppResult;
use crate::models::{Actor, NewNote, Note, NotePatch};
use crate::note_windows;
use crate::services::notes;
use crate::state::AppState;

#[tauri::command]
pub fn list_notes(state: State<'_, AppState>) -> AppResult<Vec<Note>> {
    state.db.read(notes::list)
}

#[tauri::command]
pub fn get_note(state: State<'_, AppState>, id: String) -> AppResult<Note> {
    state.db.read(|c| notes::get(c, &id))
}

#[tauri::command]
pub fn create_note(app: AppHandle, state: State<'_, AppState>, input: NewNote) -> AppResult<Note> {
    let n = state.db.write(&Actor::Me, |w| notes::create(w, input))?;
    note_windows::sync(&app, Some(&n.id));
    Ok(n)
}

#[tauri::command]
pub fn update_note(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    patch: NotePatch,
) -> AppResult<Note> {
    let n = state
        .db
        .write(&Actor::Me, |w| notes::update(w, &id, patch))?;
    note_windows::sync(&app, None);
    Ok(n)
}

#[tauri::command]
pub fn archive_note(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<Note> {
    let n = state.db.write(&Actor::Me, |w| notes::archive(w, &id))?;
    note_windows::sync(&app, None);
    Ok(n)
}

#[tauri::command]
pub fn restore_note(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<Note> {
    let n = state.db.write(&Actor::Me, |w| notes::restore(w, &id))?;
    note_windows::sync(&app, None);
    Ok(n)
}

#[tauri::command]
pub fn delete_note(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.db.write(&Actor::Me, |w| notes::delete(w, &id))?;
    note_windows::sync(&app, None);
    Ok(())
}

#[tauri::command]
pub fn show_all_notes(app: AppHandle) -> AppResult<()> {
    note_windows::set_all_visible(&app, true)
}

#[tauri::command]
pub fn hide_all_notes(app: AppHandle) -> AppResult<()> {
    note_windows::set_all_visible(&app, false)
}
