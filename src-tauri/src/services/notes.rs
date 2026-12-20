//! Sticky notes. At most five live notes; archived ones are kept for 90 days
//! and can be restored when there is room. Typing and moving a note are
//! bookkeeping, not activity: they never show in the activity log.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::projects::validate_color;
use crate::db::{SyncTable, Writer};
use crate::error::{AppError, AppResult};
use crate::models::{ChecklistItem, NewNote, Note, NoteKind, NotePatch};

pub const MAX_NOTES: i64 = 5;
pub const ARCHIVE_DAYS: i64 = 90;
pub const DEFAULT_COLOR: &str = "#FBF0B8";

const COLS: &str = "id, title, kind, body, items_json, color, pinned, visible, archived_at, created_at, updated_at";

fn map_note(r: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    let items: String = r.get(4)?;
    Ok(Note {
        id: r.get(0)?,
        title: r.get(1)?,
        kind: r.get(2)?,
        body: r.get(3)?,
        items: serde_json::from_str(&items).unwrap_or_default(),
        color: r.get(5)?,
        pinned: r.get::<_, i64>(6)? != 0,
        visible: r.get::<_, i64>(7)? != 0,
        archived_at: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

/// Live notes oldest first, then archived ones newest first.
pub fn list(conn: &Connection) -> AppResult<Vec<Note>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM notes WHERE deleted_at IS NULL
         ORDER BY archived_at IS NOT NULL, -COALESCE(archived_at, 0), created_at"
    ))?;
    let rows = stmt.query_map([], map_note)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Note> {
    conn.query_row(
        &format!("SELECT {COLS} FROM notes WHERE id = ?1 AND deleted_at IS NULL"),
        [id],
        map_note,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("note".into()))
}

pub fn live_count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL AND archived_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

fn check_room(conn: &Connection) -> AppResult<()> {
    if live_count(conn)? >= MAX_NOTES {
        return Err(AppError::validation(
            "You have 5 notes. Archive or delete one to add another.",
        ));
    }
    Ok(())
}

fn validate_title(t: &str) -> AppResult<String> {
    let t = t.trim();
    if t.chars().count() > 80 {
        return Err(AppError::validation(
            "Keep note titles to 80 characters or fewer",
        ));
    }
    Ok(t.to_string())
}

fn validate_body(b: &str) -> AppResult<String> {
    if b.chars().count() > 5000 {
        return Err(AppError::validation("A note holds up to 5000 characters"));
    }
    Ok(b.to_string())
}

fn validate_items(items: Vec<ChecklistItem>) -> AppResult<String> {
    if items.len() > 50 {
        return Err(AppError::validation(
            "A checklist note holds up to 50 items",
        ));
    }
    if items.iter().any(|i| i.text.chars().count() > 200) {
        return Err(AppError::validation(
            "Keep checklist items to 200 characters or fewer",
        ));
    }
    Ok(serde_json::to_string(&items).unwrap_or_else(|_| "[]".into()))
}

pub fn create(w: &Writer<'_>, input: NewNote) -> AppResult<Note> {
    check_room(w.conn())?;
    let mut f = Map::new();
    f.insert(
        "title".into(),
        Value::from(validate_title(input.title.as_deref().unwrap_or(""))?),
    );
    f.insert(
        "kind".into(),
        Value::from(input.kind.unwrap_or(NoteKind::Text).as_str()),
    );
    f.insert("body".into(), Value::from(""));
    f.insert("items_json".into(), Value::from("[]"));
    f.insert(
        "color".into(),
        Value::from(validate_color(
            input.color.as_deref().unwrap_or(DEFAULT_COLOR),
        )?),
    );
    f.insert("pinned".into(), Value::from(false));
    // A new note stays in the Notes panel; Show on desktop puts it there.
    f.insert("visible".into(), Value::from(false));
    let id = w.insert(SyncTable::Notes, f)?;
    get(w.conn(), &id)
}

/// Lines of a text note become checklist items, and back.
fn lines_to_items(body: &str) -> Vec<ChecklistItem> {
    body.lines()
        .map(|l| {
            let l = l.trim();
            let (done, text) =
                if let Some(rest) = l.strip_prefix("- [x] ").or_else(|| l.strip_prefix("[x] ")) {
                    (true, rest)
                } else {
                    let rest = l
                        .strip_prefix("- [ ] ")
                        .or_else(|| l.strip_prefix("[ ] "))
                        .or_else(|| l.strip_prefix("- "))
                        .or_else(|| l.strip_prefix("* "))
                        .unwrap_or(l);
                    (false, rest)
                };
            ChecklistItem {
                text: text.trim().to_string(),
                done,
            }
        })
        .filter(|i| !i.text.is_empty())
        .collect()
}

fn items_to_lines(items: &[ChecklistItem]) -> String {
    items
        .iter()
        .map(|i| i.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn update(w: &Writer<'_>, id: &str, p: NotePatch) -> AppResult<Note> {
    let current = get(w.conn(), id)?;
    let mut f = Map::new();
    if let Some(t) = p.title {
        f.insert("title".into(), Value::from(validate_title(&t)?));
    }
    let mut body = p.body.map(|b| validate_body(&b)).transpose()?;
    let mut items = p.items;
    if let Some(k) = p.kind.filter(|k| *k != current.kind) {
        f.insert("kind".into(), Value::from(k.as_str()));
        match k {
            NoteKind::Checklist => {
                let source = body.take().unwrap_or_else(|| current.body.clone());
                items = Some(lines_to_items(&source));
                body = Some(String::new());
            }
            NoteKind::Text => {
                let source = items.take().unwrap_or_else(|| current.items.clone());
                body = Some(validate_body(&items_to_lines(&source))?);
                items = Some(Vec::new());
            }
        }
    }
    if let Some(b) = body {
        f.insert("body".into(), Value::from(b));
    }
    if let Some(i) = items {
        f.insert("items_json".into(), Value::from(validate_items(i)?));
    }
    if let Some(c) = p.color {
        f.insert("color".into(), Value::from(validate_color(&c)?));
    }
    if let Some(pin) = p.pinned {
        f.insert("pinned".into(), Value::from(pin));
    }
    if let Some(v) = p.visible {
        f.insert("visible".into(), Value::from(v));
    }
    w.update_silent(SyncTable::Notes, id, f)?;
    get(w.conn(), id)
}

pub fn archive(w: &Writer<'_>, id: &str) -> AppResult<Note> {
    get(w.conn(), id)?;
    let mut f = Map::new();
    f.insert("archived_at".into(), Value::from(w.now()));
    w.update_as("archive", SyncTable::Notes, id, f)?;
    get(w.conn(), id)
}

pub fn restore(w: &Writer<'_>, id: &str) -> AppResult<Note> {
    let n = get(w.conn(), id)?;
    if n.archived_at.is_none() {
        return Ok(n);
    }
    check_room(w.conn())?;
    let mut f = Map::new();
    f.insert("archived_at".into(), Value::Null);
    f.insert("visible".into(), Value::from(false));
    w.update_as("restore", SyncTable::Notes, id, f)?;
    get(w.conn(), id)
}

pub fn delete(w: &Writer<'_>, id: &str) -> AppResult<()> {
    get(w.conn(), id)?;
    w.soft_delete(SyncTable::Notes, id)
}

/// Shows or hides every live note on the desktop.
pub fn set_all_visible(w: &Writer<'_>, visible: bool) -> AppResult<()> {
    for n in list(w.conn())?
        .into_iter()
        .filter(|n| n.archived_at.is_none())
    {
        let mut f = Map::new();
        f.insert("visible".into(), Value::from(visible));
        w.update_silent(SyncTable::Notes, &n.id, f)?;
    }
    Ok(())
}

/// Removes notes archived more than 90 days ago.
pub fn purge_archived(w: &Writer<'_>) -> AppResult<usize> {
    let cutoff = w.now() - ARCHIVE_DAYS * 86_400_000;
    let ids: Vec<String> = {
        let mut stmt = w.conn().prepare(
            "SELECT id FROM notes WHERE deleted_at IS NULL AND archived_at IS NOT NULL AND archived_at < ?1",
        )?;
        let rows = stmt.query_map([cutoff], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for id in &ids {
        w.soft_delete(SyncTable::Notes, id)?;
    }
    Ok(ids.len())
}

/// Saved window position and size (physical pixels), if the note was moved.
pub fn geometry(conn: &Connection, id: &str) -> AppResult<Option<(i32, i32, u32, u32)>> {
    Ok(conn
        .query_row(
            "SELECT win_x, win_y, win_w, win_h FROM notes WHERE id = ?1",
            [id],
            |r| {
                Ok(match (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?) {
                    (Some(x), Some(y), Some(w), Some(h)) => Some((x, y, w, h)),
                    _ => None,
                })
            },
        )
        .optional()?
        .flatten())
}

/// Remembers where a note window is. Local to this computer, so not synced.
pub fn save_position(conn: &Connection, id: &str, x: i32, y: i32) -> AppResult<()> {
    conn.execute(
        "UPDATE notes SET win_x = ?2, win_y = ?3 WHERE id = ?1",
        rusqlite::params![id, x, y],
    )?;
    Ok(())
}

pub fn save_size(conn: &Connection, id: &str, w: u32, h: u32) -> AppResult<()> {
    conn.execute(
        "UPDATE notes SET win_w = ?2, win_h = ?3 WHERE id = ?1",
        rusqlite::params![id, w, h],
    )?;
    Ok(())
}
