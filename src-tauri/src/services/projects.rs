//! Projects: key validation, the active-project cap and health.

use rusqlite::{Connection, OptionalExtension, Row};
use serde_json::{Map, Value, json};

use crate::db::{SyncTable, Writer, settings};
use crate::error::{AppError, AppResult};
use crate::models::{
    HealthLevel, NewProject, Project, ProjectCreated, ProjectPatch, ProjectStatus, ProjectWithStats,
};

const PROJECT_COLS: &str =
    "id, key, name, color, status, next_number, created_at, updated_at, description";

fn map_project(r: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        key: r.get(1)?,
        name: r.get(2)?,
        color: r.get(3)?,
        status: r.get(4)?,
        next_number: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        description: r.get(8)?,
    })
}

fn validate_description(d: &str) -> AppResult<String> {
    let d = d.trim();
    if d.chars().count() > 200 {
        return Err(AppError::validation(
            "Keep the description to 200 characters or fewer",
        ));
    }
    Ok(d.to_string())
}

pub fn validate_key(key: &str) -> AppResult<String> {
    let key = key.trim().to_ascii_uppercase();
    let ok = (2..=5).contains(&key.len())
        && key.starts_with(|c: char| c.is_ascii_uppercase())
        && key
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    if ok {
        Ok(key)
    } else {
        Err(AppError::validation(
            "A project key is 2 to 5 letters or digits and starts with a letter, for example PG",
        ))
    }
}

pub fn validate_color(color: &str) -> AppResult<String> {
    let c = color.trim();
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit());
    if ok {
        Ok(c.to_ascii_uppercase())
    } else {
        Err(AppError::validation("Colour must look like #4B4FD8"))
    }
}

fn validate_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(AppError::validation(
            "Project name must be 1 to 60 characters",
        ));
    }
    Ok(n.to_string())
}

/// A live (not deleted) project.
pub fn get(conn: &Connection, id: &str) -> AppResult<Project> {
    conn.query_row(
        &format!("SELECT {PROJECT_COLS} FROM projects WHERE id = ?1 AND deleted_at IS NULL"),
        [id],
        map_project,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("project".into()))
}

pub fn get_by_key(conn: &Connection, key: &str) -> AppResult<Option<Project>> {
    Ok(conn
        .query_row(
            &format!("SELECT {PROJECT_COLS} FROM projects WHERE key = ?1 AND deleted_at IS NULL"),
            [key.trim().to_ascii_uppercase()],
            map_project,
        )
        .optional()?)
}

pub fn active_count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM projects WHERE status = 'active' AND deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

pub fn create(w: &Writer<'_>, input: NewProject) -> AppResult<ProjectCreated> {
    let key = validate_key(&input.key)?;
    let name = validate_name(&input.name)?;
    let color = validate_color(&input.color)?;
    // Keys stay reserved after a project is deleted, so old ticket keys never
    // come back with a different meaning.
    let taken: bool = w.conn().query_row(
        "SELECT EXISTS (SELECT 1 FROM projects WHERE key = ?1)",
        [&key],
        |r| r.get(0),
    )?;
    if taken {
        return Err(AppError::Conflict(format!(
            "The key {key} is already used by another project"
        )));
    }
    let cap = i64::from(settings::load(w.conn())?.active_project_cap);
    let paused_by_cap = active_count(w.conn())? >= cap;
    let status = if paused_by_cap {
        ProjectStatus::Paused
    } else {
        ProjectStatus::Active
    };
    let description = validate_description(input.description.as_deref().unwrap_or(""))?;
    let fields = json!({
        "key": key, "name": name, "color": color, "description": description,
        "status": status.as_str(), "next_number": 1,
    });
    let id = w.insert(SyncTable::Projects, obj(fields))?;
    Ok(ProjectCreated {
        project: get(w.conn(), &id)?,
        paused_by_cap,
    })
}

pub fn update(w: &Writer<'_>, id: &str, patch: ProjectPatch) -> AppResult<Project> {
    get(w.conn(), id)?;
    let mut fields = Map::new();
    if let Some(n) = patch.name {
        fields.insert("name".into(), Value::from(validate_name(&n)?));
    }
    if let Some(c) = patch.color {
        fields.insert("color".into(), Value::from(validate_color(&c)?));
    }
    if let Some(d) = patch.description {
        fields.insert("description".into(), Value::from(validate_description(&d)?));
    }
    w.update(SyncTable::Projects, id, fields)?;
    get(w.conn(), id)
}

pub fn set_status(w: &Writer<'_>, id: &str, status: ProjectStatus) -> AppResult<Project> {
    let current = get(w.conn(), id)?;
    if current.status == status {
        return Ok(current);
    }
    if status == ProjectStatus::Active {
        let cap = settings::load(w.conn())?.active_project_cap;
        let active = active_count(w.conn())?;
        if active >= i64::from(cap) {
            return Err(AppError::ProjectCap(format!(
                "{active} of {cap} projects are active. Pause one first, or raise the cap in Settings."
            )));
        }
    }
    let mut fields = Map::new();
    fields.insert("status".into(), Value::from(status.as_str()));
    w.update_as("set_status", SyncTable::Projects, id, fields)?;
    get(w.conn(), id)
}

/// Soft-deletes the project and its tickets.
pub fn delete(w: &Writer<'_>, id: &str) -> AppResult<()> {
    get(w.conn(), id)?;
    let ticket_ids: Vec<String> = {
        let mut stmt = w
            .conn()
            .prepare("SELECT id FROM tickets WHERE project_id = ?1 AND deleted_at IS NULL")?;
        stmt.query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    for tid in ticket_ids {
        super::ticket_write::delete(w, &tid)?;
    }
    w.soft_delete(SyncTable::Projects, id)
}

/// Health from overdue tickets, days since activity and the blocked share.
pub fn health(overdue: i64, blocked: i64, open: i64, days: i64) -> (HealthLevel, String) {
    #[allow(clippy::cast_precision_loss)]
    let share = if open > 0 {
        blocked as f64 / open as f64
    } else {
        0.0
    };
    let pct = (share * 100.0).round();
    if (overdue > 0 && share > 0.30) || days >= 14 {
        let why = if days >= 14 {
            format!("No activity for {days} days")
        } else {
            format!("{overdue} overdue, {pct}% blocked")
        };
        return (HealthLevel::AtRisk, why);
    }
    if overdue > 0 {
        return (HealthLevel::Watch, format!("{overdue} overdue"));
    }
    if share > 0.15 {
        return (HealthLevel::Watch, format!("{pct}% of open tasks blocked"));
    }
    if days >= 7 {
        return (HealthLevel::Watch, format!("No activity for {days} days"));
    }
    (HealthLevel::Good, "On track".into())
}

/// All live projects with counts and health. `today` is YYYY-MM-DD.
pub fn list_with_stats(
    conn: &Connection,
    today: &str,
    now_ms: i64,
) -> AppResult<Vec<ProjectWithStats>> {
    let sql = format!(
        "SELECT {PROJECT_COLS},
           (SELECT COUNT(*) FROM tickets t WHERE t.project_id = p.id AND t.deleted_at IS NULL
              AND t.parked = 0 AND t.status NOT IN ('done', 'cancelled', 'inbox')),
           (SELECT COUNT(*) FROM tickets t WHERE t.project_id = p.id AND t.deleted_at IS NULL
              AND t.parked = 0 AND t.status NOT IN ('done', 'cancelled') AND t.due_date IS NOT NULL AND t.due_date < ?1),
           (SELECT COUNT(*) FROM tickets t WHERE t.project_id = p.id AND t.deleted_at IS NULL
              AND t.parked = 0 AND t.status NOT IN ('done', 'cancelled', 'inbox') AND t.blocked = 1),
           (SELECT COUNT(*) FROM tickets t WHERE t.project_id = p.id AND t.deleted_at IS NULL
              AND t.parked = 0 AND t.status = 'inbox'),
           (SELECT COUNT(*) FROM tickets t WHERE t.project_id = p.id AND t.deleted_at IS NULL
              AND t.parked = 1),
           MAX(p.updated_at, COALESCE((SELECT MAX(t.updated_at) FROM tickets t
              WHERE t.project_id = p.id AND t.deleted_at IS NULL), 0))
         FROM projects p WHERE p.deleted_at IS NULL
         ORDER BY CASE p.status WHEN 'active' THEN 0 WHEN 'paused' THEN 1 ELSE 2 END, p.created_at"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([today], |r| {
        let project = map_project(r)?;
        let last: i64 = r.get(14)?;
        Ok((
            project,
            r.get(9)?,
            r.get(10)?,
            r.get(11)?,
            r.get(12)?,
            r.get(13)?,
            last,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (project, open, overdue, blocked, inbox, parked, last): (
            Project,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = row?;
        let days = ((now_ms - last).max(0)) / 86_400_000;
        let (health, health_reason) = health(overdue, blocked, open, days);
        out.push(ProjectWithStats {
            project,
            open_count: open,
            overdue_count: overdue,
            blocked_count: blocked,
            inbox_count: inbox,
            parked_count: parked,
            days_since_activity: days,
            health,
            health_reason,
        });
    }
    Ok(out)
}

pub fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}
