//! Labels (per project, coloured from a fixed palette) and epics (per project).

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::projects::{self, validate_color};
use super::ticket_write;
use crate::db::{SyncTable, Writer};
use crate::error::{AppError, AppResult};
use crate::models::{Epic, EpicPatch, EpicStatus, EpicWithStats, Label, LabelWithCount};

/// The eight label colours.
pub const LABEL_COLORS: [&str; 8] = [
    "#4B4FD8", "#0F6E62", "#A8441A", "#0B5FBD", "#9A4D00", "#7A3FB0", "#BB2F0A", "#3A3A40",
];

fn validate_label_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 30 {
        return Err(AppError::validation("Label names are 1 to 30 characters"));
    }
    Ok(n.to_string())
}

fn validate_label_color(color: &str) -> AppResult<String> {
    let c = validate_color(color)?;
    if LABEL_COLORS.contains(&c.as_str()) {
        Ok(c)
    } else {
        Err(AppError::validation("Pick one of the eight label colours"))
    }
}

const LABEL_COLS: &str = "l.id, l.project_id, l.name, l.color";

fn map_label(r: &rusqlite::Row<'_>) -> rusqlite::Result<Label> {
    Ok(Label {
        id: r.get(0)?,
        project_id: r.get(1)?,
        name: r.get(2)?,
        color: r.get(3)?,
    })
}

/// Live labels of one project, or of every live project, by name.
pub fn list_labels(conn: &Connection, project_id: Option<&str>) -> AppResult<Vec<Label>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {LABEL_COLS} FROM labels l JOIN projects p ON p.id = l.project_id
         WHERE l.deleted_at IS NULL AND p.deleted_at IS NULL AND (?1 IS NULL OR l.project_id = ?1)
         ORDER BY l.name COLLATE NOCASE, p.key"
    ))?;
    let rows = stmt.query_map([project_id], map_label)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A project's labels with how many tickets (not deleted) carry each.
pub fn labels_with_counts(conn: &Connection, project_id: &str) -> AppResult<Vec<LabelWithCount>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {LABEL_COLS},
                (SELECT COUNT(*) FROM ticket_labels tl JOIN tickets t ON t.id = tl.ticket_id
                 WHERE tl.label_id = l.id AND tl.deleted_at IS NULL AND t.deleted_at IS NULL)
         FROM labels l WHERE l.deleted_at IS NULL AND l.project_id = ?1
         ORDER BY l.name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([project_id], |r| {
        Ok(LabelWithCount {
            label: map_label(r)?,
            tickets: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_label(conn: &Connection, id: &str) -> AppResult<Label> {
    conn.query_row(
        &format!("SELECT {LABEL_COLS} FROM labels l WHERE l.id = ?1 AND l.deleted_at IS NULL"),
        [id],
        map_label,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("label".into()))
}

/// The project's live label with this name, ignoring case.
pub fn find_by_name(conn: &Connection, project_id: &str, name: &str) -> AppResult<Option<Label>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {LABEL_COLS} FROM labels l
                 WHERE l.project_id = ?1 AND l.name = ?2 COLLATE NOCASE AND l.deleted_at IS NULL"
            ),
            [project_id, name.trim()],
            map_label,
        )
        .optional()?)
}

pub fn create_label(w: &Writer<'_>, project_id: &str, name: &str, color: &str) -> AppResult<Label> {
    projects::get(w.conn(), project_id)?;
    let name = validate_label_name(name)?;
    let color = validate_label_color(color)?;
    if find_by_name(w.conn(), project_id, &name)?.is_some() {
        return Err(AppError::Conflict(format!(
            "This project already has a label called {name}"
        )));
    }
    let mut f = Map::new();
    f.insert("project_id".into(), Value::from(project_id));
    f.insert("name".into(), Value::from(name));
    f.insert("color".into(), Value::from(color));
    let id = w.insert(SyncTable::Labels, f)?;
    get_label(w.conn(), &id)
}

/// The colour a new label in this project gets: the first unused one.
pub fn next_color(conn: &Connection, project_id: &str) -> AppResult<&'static str> {
    let used: Vec<String> = list_labels(conn, Some(project_id))?
        .into_iter()
        .map(|l| l.color)
        .collect();
    Ok(LABEL_COLORS
        .iter()
        .find(|c| !used.iter().any(|u| u == *c))
        .copied()
        .unwrap_or(LABEL_COLORS[used.len() % LABEL_COLORS.len()]))
}

pub fn update_label(
    w: &Writer<'_>,
    id: &str,
    name: Option<String>,
    color: Option<String>,
) -> AppResult<Label> {
    let current = get_label(w.conn(), id)?;
    let mut f = Map::new();
    if let Some(n) = name {
        let n = validate_label_name(&n)?;
        if find_by_name(w.conn(), &current.project_id, &n)?.is_some_and(|l| l.id != id) {
            return Err(AppError::Conflict(format!(
                "This project already has a label called {n}"
            )));
        }
        f.insert("name".into(), Value::from(n));
    }
    if let Some(c) = color {
        f.insert("color".into(), Value::from(validate_label_color(&c)?));
    }
    w.update(SyncTable::Labels, id, f)?;
    get_label(w.conn(), id)
}

/// Deletes a label (people only). Each ticket loses it through the history
/// path, so the change shows in its History.
pub fn delete_label(w: &Writer<'_>, id: &str) -> AppResult<()> {
    get_label(w.conn(), id)?;
    let tickets: Vec<String> = {
        let mut stmt = w.conn().prepare(
            "SELECT tl.ticket_id FROM ticket_labels tl JOIN tickets t ON t.id = tl.ticket_id
             WHERE tl.label_id = ?1 AND tl.deleted_at IS NULL AND t.deleted_at IS NULL",
        )?;
        stmt.query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    for t in tickets {
        let keep: Vec<String> = current_ids(w.conn(), &t)?
            .into_iter()
            .filter(|l| l != id)
            .collect();
        ticket_write::set_labels(w, &t, &keep)?;
    }
    w.soft_delete(SyncTable::Labels, id)
}

/// Checks every id names a live label of the project.
pub fn check_labels(conn: &Connection, project_id: &str, label_ids: &[String]) -> AppResult<()> {
    for id in label_ids {
        if get_label(conn, id)?.project_id != project_id {
            return Err(AppError::validation(
                "Labels belong to one project. Pick one of this project's labels.",
            ));
        }
    }
    Ok(())
}

fn current_ids(conn: &Connection, ticket_id: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT tl.label_id FROM ticket_labels tl JOIN labels l ON l.id = tl.label_id
         WHERE tl.ticket_id = ?1 AND tl.deleted_at IS NULL AND l.deleted_at IS NULL",
    )?;
    let rows = stmt.query_map([ticket_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Makes the ticket's labels exactly `label_ids` (all of its project).
pub fn set_ticket_labels(w: &Writer<'_>, ticket_id: &str, label_ids: &[String]) -> AppResult<()> {
    let t = super::tickets::get(w.conn(), ticket_id)?;
    check_labels(w.conn(), &t.project_id, label_ids)?;
    ticket_write::set_labels(w, ticket_id, label_ids)
}

/// Adds the project's label called `name` to the ticket. With `create`, a
/// missing label is made with the next free colour.
pub fn add_to_ticket(
    w: &Writer<'_>,
    ticket_id: &str,
    name: &str,
    create: bool,
) -> AppResult<Label> {
    let t = super::tickets::get(w.conn(), ticket_id)?;
    let label = match find_by_name(w.conn(), &t.project_id, name)? {
        Some(l) => l,
        None if create => {
            let color = next_color(w.conn(), &t.project_id)?;
            create_label(w, &t.project_id, name, color)?
        }
        None => {
            let names: Vec<String> = list_labels(w.conn(), Some(&t.project_id))?
                .into_iter()
                .map(|l| l.name)
                .collect();
            return Err(AppError::NotFound(if names.is_empty() {
                format!(
                    "label {}. {} has no labels yet",
                    name.trim(),
                    t.project_name
                )
            } else {
                format!(
                    "label {}. {} has: {}",
                    name.trim(),
                    t.project_name,
                    names.join(", ")
                )
            }));
        }
    };
    let mut ids = current_ids(w.conn(), ticket_id)?;
    if !ids.contains(&label.id) {
        ids.push(label.id.clone());
        ticket_write::set_labels(w, ticket_id, &ids)?;
    }
    Ok(label)
}

/// Takes the project's label called `name` off the ticket.
pub fn remove_from_ticket(w: &Writer<'_>, ticket_id: &str, name: &str) -> AppResult<()> {
    let t = super::tickets::get(w.conn(), ticket_id)?;
    let label = find_by_name(w.conn(), &t.project_id, name)?
        .ok_or_else(|| AppError::NotFound(format!("label {}", name.trim())))?;
    let ids: Vec<String> = current_ids(w.conn(), ticket_id)?
        .into_iter()
        .filter(|l| l != &label.id)
        .collect();
    ticket_write::set_labels(w, ticket_id, &ids)
}

/// When a ticket moves to another project its labels are swapped for the
/// target project's labels of the same name; others are dropped.
pub fn carry_to_project(w: &Writer<'_>, ticket_id: &str, project_id: &str) -> AppResult<()> {
    let mut ids = Vec::new();
    for id in current_ids(w.conn(), ticket_id)? {
        let l = get_label(w.conn(), &id)?;
        if let Some(same) = find_by_name(w.conn(), project_id, &l.name)? {
            ids.push(same.id);
        }
    }
    ticket_write::set_labels(w, ticket_id, &ids)
}

const EPIC_COLS: &str = "id, project_id, title, color, description, status";

fn map_epic(r: &rusqlite::Row<'_>) -> rusqlite::Result<Epic> {
    Ok(Epic {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        color: r.get(3)?,
        description: r.get(4)?,
        status: r.get(5)?,
    })
}

pub fn list_epics(conn: &Connection, project_id: &str) -> AppResult<Vec<Epic>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {EPIC_COLS} FROM epics
         WHERE project_id = ?1 AND deleted_at IS NULL ORDER BY title COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([project_id], map_epic)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_epic(conn: &Connection, id: &str) -> AppResult<Option<Epic>> {
    Ok(conn
        .query_row(
            &format!("SELECT {EPIC_COLS} FROM epics WHERE id = ?1 AND deleted_at IS NULL"),
            [id],
            map_epic,
        )
        .optional()?)
}

fn validate_epic_title(t: &str) -> AppResult<String> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > 80 {
        return Err(AppError::validation("Epic titles are 1 to 80 characters"));
    }
    Ok(t.to_string())
}

pub fn create_epic(w: &Writer<'_>, project_id: &str, title: &str, color: &str) -> AppResult<Epic> {
    projects::get(w.conn(), project_id)?;
    let mut f = Map::new();
    f.insert("project_id".into(), Value::from(project_id));
    f.insert("title".into(), Value::from(validate_epic_title(title)?));
    f.insert("color".into(), Value::from(validate_color(color)?));
    let id = w.insert(SyncTable::Epics, f)?;
    get_epic(w.conn(), &id)?.ok_or_else(|| AppError::NotFound("epic".into()))
}

pub fn update_epic(w: &Writer<'_>, id: &str, patch: EpicPatch) -> AppResult<Epic> {
    get_epic(w.conn(), id)?.ok_or_else(|| AppError::NotFound("epic".into()))?;
    let mut f = Map::new();
    if let Some(t) = patch.title {
        f.insert("title".into(), Value::from(validate_epic_title(&t)?));
    }
    if let Some(c) = patch.color {
        f.insert("color".into(), Value::from(validate_color(&c)?));
    }
    if let Some(d) = patch.description {
        let d = d.trim();
        if d.chars().count() > 300 {
            return Err(AppError::validation(
                "Keep the epic description to 300 characters or fewer",
            ));
        }
        f.insert("description".into(), Value::from(d));
    }
    if let Some(s) = patch.status {
        f.insert("status".into(), Value::from(s.as_str()));
    }
    w.update(SyncTable::Epics, id, f)?;
    get_epic(w.conn(), id)?.ok_or_else(|| AppError::NotFound("epic".into()))
}

/// Epics of a project with ticket counts, active ones first.
pub fn epics_with_stats(conn: &Connection, project_id: &str) -> AppResult<Vec<EpicWithStats>> {
    let epics = list_epics(conn, project_id)?;
    let mut stmt = conn.prepare(
        "SELECT COUNT(*),
                COALESCE(SUM(status = 'done'), 0),
                COALESCE(SUM(blocked = 1 AND status <> 'done'), 0),
                COALESCE(SUM(CASE WHEN status <> 'done' THEN estimate_minutes ELSE 0 END), 0)
         FROM tickets WHERE epic_id = ?1 AND deleted_at IS NULL AND status <> 'cancelled'",
    )?;
    let mut out = Vec::with_capacity(epics.len());
    for epic in epics {
        let (total, done, blocked, minutes_left) = stmt.query_row([&epic.id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        out.push(EpicWithStats {
            epic,
            total,
            done,
            blocked,
            minutes_left,
        });
    }
    out.sort_by_key(|e| e.epic.status == EpicStatus::Done);
    Ok(out)
}

pub fn delete_epic(w: &Writer<'_>, id: &str) -> AppResult<()> {
    get_epic(w.conn(), id)?.ok_or_else(|| AppError::NotFound("epic".into()))?;
    w.soft_delete(SyncTable::Epics, id)
}
