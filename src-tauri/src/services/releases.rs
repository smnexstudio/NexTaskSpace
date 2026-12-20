//! Releases: a planned version of a project with its tickets, a due date,
//! a checklist and notes.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::{projects, tickets};
use crate::db::{SyncTable, Writer};
use crate::error::{AppError, AppResult};
use crate::models::{
    ChecklistItem, NewRelease, Release, ReleasePatch, ReleaseStatus, ReleaseWithStats,
};

const COLS: &str =
    "id, project_id, name, status, due_date, notes, checklist_json, shipped_at, created_at";

/// The checklist a new release starts with.
const DEFAULT_CHECKLIST: [&str; 3] = [
    "Every task done or moved out",
    "Release notes written",
    "Tested on a clean install",
];

fn map_release(r: &rusqlite::Row<'_>) -> rusqlite::Result<Release> {
    let checklist: String = r.get(6)?;
    Ok(Release {
        id: r.get(0)?,
        project_id: r.get(1)?,
        name: r.get(2)?,
        status: r.get(3)?,
        due_date: r.get(4)?,
        notes: r.get(5)?,
        checklist: serde_json::from_str(&checklist).unwrap_or_default(),
        shipped_at: r.get(7)?,
        created_at: r.get(8)?,
    })
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Release> {
    conn.query_row(
        &format!("SELECT {COLS} FROM releases WHERE id = ?1 AND deleted_at IS NULL"),
        [id],
        map_release,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("release".into()))
}

fn validate_name(n: &str) -> AppResult<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(AppError::validation("Release names are 1 to 60 characters"));
    }
    Ok(n.to_string())
}

fn validate_checklist(items: Vec<ChecklistItem>) -> AppResult<String> {
    if items.len() > 30 {
        return Err(AppError::validation("A checklist holds up to 30 items"));
    }
    let mut clean = Vec::with_capacity(items.len());
    for i in items {
        let text = i.text.trim();
        if text.is_empty() {
            continue;
        }
        if text.chars().count() > 120 {
            return Err(AppError::validation(
                "Keep checklist items to 120 characters or fewer",
            ));
        }
        clean.push(ChecklistItem {
            text: text.to_string(),
            done: i.done,
        });
    }
    Ok(serde_json::to_string(&clean).unwrap_or_else(|_| "[]".into()))
}

pub fn create(w: &Writer<'_>, input: NewRelease) -> AppResult<Release> {
    projects::get(w.conn(), &input.project_id)?;
    let checklist = DEFAULT_CHECKLIST
        .iter()
        .map(|t| ChecklistItem {
            text: (*t).to_string(),
            done: false,
        })
        .collect();
    let mut f = Map::new();
    f.insert("project_id".into(), Value::from(input.project_id.as_str()));
    f.insert("name".into(), Value::from(validate_name(&input.name)?));
    f.insert(
        "status".into(),
        Value::from(ReleaseStatus::Planned.as_str()),
    );
    f.insert(
        "due_date".into(),
        tickets::validate_date(input.due_date)?.map_or(Value::Null, Value::from),
    );
    f.insert("notes".into(), Value::from(""));
    f.insert(
        "checklist_json".into(),
        Value::from(validate_checklist(checklist)?),
    );
    let id = w.insert(SyncTable::Releases, f)?;
    get(w.conn(), &id)
}

pub fn update(w: &Writer<'_>, id: &str, p: ReleasePatch) -> AppResult<Release> {
    let current = get(w.conn(), id)?;
    let mut f = Map::new();
    if let Some(n) = p.name {
        f.insert("name".into(), Value::from(validate_name(&n)?));
    }
    if let Some(s) = p.status {
        f.insert("status".into(), Value::from(s.as_str()));
        if s == ReleaseStatus::Shipped && current.status != ReleaseStatus::Shipped {
            f.insert("shipped_at".into(), Value::from(w.now()));
        } else if s != ReleaseStatus::Shipped {
            f.insert("shipped_at".into(), Value::Null);
        }
    }
    if let Some(d) = p.due_date {
        f.insert(
            "due_date".into(),
            tickets::validate_date(Some(d))?.map_or(Value::Null, Value::from),
        );
    }
    if let Some(n) = p.notes {
        if n.chars().count() > 5000 {
            return Err(AppError::validation(
                "Keep release notes to 5000 characters or fewer",
            ));
        }
        f.insert("notes".into(), Value::from(n));
    }
    if let Some(c) = p.checklist {
        f.insert("checklist_json".into(), Value::from(validate_checklist(c)?));
    }
    w.update(SyncTable::Releases, id, f)?;
    get(w.conn(), id)
}

/// Deletes a release. Its tickets stay, without a release.
pub fn delete(w: &Writer<'_>, id: &str) -> AppResult<()> {
    get(w.conn(), id)?;
    let ids: Vec<String> = {
        let mut stmt = w
            .conn()
            .prepare("SELECT id FROM tickets WHERE release_id = ?1 AND deleted_at IS NULL")?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for t in ids {
        let mut f = Map::new();
        f.insert("release_id".into(), Value::Null);
        super::ticket_write::apply(w, &t, f)?;
    }
    w.soft_delete(SyncTable::Releases, id)
}

/// Checks a release can hold tickets of `project_id`.
pub fn check_for_project(conn: &Connection, release_id: &str, project_id: &str) -> AppResult<()> {
    let r = get(conn, release_id)?;
    if r.project_id == project_id {
        Ok(())
    } else {
        Err(AppError::validation(
            "That release belongs to another project",
        ))
    }
}

fn with_stats(conn: &Connection, release: Release) -> AppResult<ReleaseWithStats> {
    let (total, done, blocked, minutes_left) = conn.query_row(
        "SELECT COUNT(*),
                COALESCE(SUM(status = 'done'), 0),
                COALESCE(SUM(blocked = 1 AND status <> 'done'), 0),
                COALESCE(SUM(CASE WHEN status <> 'done' THEN estimate_minutes ELSE 0 END), 0)
         FROM tickets
         WHERE release_id = ?1 AND deleted_at IS NULL AND status <> 'cancelled'",
        [&release.id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(ReleaseWithStats {
        release,
        total,
        done,
        blocked,
        minutes_left,
    })
}

/// A project's releases with progress: unshipped ones by due date (undated
/// last), then shipped ones, newest first.
pub fn list(conn: &Connection, project_id: &str) -> AppResult<Vec<ReleaseWithStats>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM releases WHERE project_id = ?1 AND deleted_at IS NULL
         ORDER BY status = 'shipped',
                  CASE WHEN status = 'shipped' THEN -shipped_at END,
                  due_date IS NULL, due_date, created_at"
    ))?;
    let releases = stmt
        .query_map([project_id], map_release)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    releases.into_iter().map(|r| with_stats(conn, r)).collect()
}

/// The release to show on the Overview: the first one not shipped yet.
pub fn next(conn: &Connection, project_id: &str) -> AppResult<Option<ReleaseWithStats>> {
    Ok(list(conn, project_id)?
        .into_iter()
        .find(|r| r.release.status != ReleaseStatus::Shipped))
}
