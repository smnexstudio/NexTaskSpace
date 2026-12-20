//! Reading the activity log and turning rows into one-line summaries.
//! Ticket changes come from `ticket_event` (one entry per change, grouped by
//! batch); everything else, and ticket changes from before history existed,
//! from `activity_log`.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::ticket_write::{self, EVENT_COLS, EventRow, map_event};
use super::undo::EVENT_PREFIX;
use crate::error::AppResult;
use crate::models::{ActivityEntry, ProjectStatus, TicketStatus};

/// Raw activity row.
pub struct Row {
    pub id: String,
    pub ts: i64,
    pub actor: String,
    pub action: String,
    pub entity: String,
    pub entity_id: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub undone_at: Option<i64>,
}

const COLS: &str = "id, ts, actor, action, entity, entity_id, before_json, after_json, undone_at";

fn map_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let parse = |s: Option<String>| s.and_then(|s| serde_json::from_str(&s).ok());
    Ok(Row {
        id: r.get(0)?,
        ts: r.get(1)?,
        actor: r.get(2)?,
        action: r.get(3)?,
        entity: r.get(4)?,
        entity_id: r.get(5)?,
        before: parse(r.get(6)?),
        after: parse(r.get(7)?),
        undone_at: r.get(8)?,
    })
}

pub fn get_row(conn: &Connection, id: &str) -> AppResult<Option<Row>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLS} FROM activity_log WHERE id = ?1"),
            [id],
            map_row,
        )
        .optional()?)
}

/// Display key of a ticket, including deleted ones.
pub fn ticket_key(conn: &Connection, ticket_id: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT p.key || '-' || t.number FROM tickets t JOIN projects p ON p.id = t.project_id WHERE t.id = ?1",
            [ticket_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn ticket_of(conn: &Connection, entity: &str, entity_id: &str) -> AppResult<Option<String>> {
    let table = match entity {
        "ticket" => return Ok(Some(entity_id.to_string())),
        "comment" => "comments",
        "attachment" => "attachments",
        "today_plan" => "today_plan",
        "ticket_label" => "ticket_labels",
        _ => return Ok(None),
    };
    Ok(conn
        .query_row(
            &format!("SELECT ticket_id FROM {table} WHERE id = ?1"),
            [entity_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn str_field<'a>(v: &'a Option<Value>, k: &str) -> Option<&'a str> {
    v.as_ref().and_then(|v| v.get(k)).and_then(Value::as_str)
}

fn field_names(v: &Option<Value>) -> Vec<String> {
    let labels: &[(&str, &str)] = &[
        ("description_json", "description"),
        ("estimate_minutes", "estimate"),
        ("due_date", "due date"),
        ("epic_id", "epic"),
        ("body_json", "text"),
        ("type", "type"),
    ];
    v.as_ref()
        .and_then(Value::as_object)
        .map(|m: &Map<String, Value>| {
            m.keys()
                .filter(|k| !matches!(k.as_str(), "edited_at" | "position"))
                .map(|k| {
                    labels
                        .iter()
                        .find(|(f, _)| f == k)
                        .map_or_else(|| k.replace('_', " "), |(_, l)| (*l).to_string())
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn status_label(s: &str) -> &'static str {
    match TicketStatus::parse(s) {
        Some(TicketStatus::Inbox) => "Inbox",
        Some(TicketStatus::Backlog) => "Backlog",
        Some(TicketStatus::Todo) => "Ready",
        Some(TicketStatus::InProgress) => "In progress",
        Some(TicketStatus::Review) => "Review",
        Some(TicketStatus::Done) => "Done",
        Some(TicketStatus::Cancelled) => "Cancelled",
        None => "another status",
    }
}

/// Actions an agent made that Undo can reverse.
pub fn undoable(row: &Row) -> bool {
    row.actor.starts_with("agent:")
        && row.undone_at.is_none()
        && matches!(
            row.entity.as_str(),
            "ticket" | "comment" | "today_plan" | "ticket_label"
        )
        && matches!(row.action.as_str(), "create" | "update" | "move" | "delete")
}

pub fn summarize(conn: &Connection, row: &Row) -> AppResult<ActivityEntry> {
    let ticket_id = ticket_of(conn, &row.entity, &row.entity_id)?;
    let key = match &ticket_id {
        Some(id) => ticket_key(conn, id)?,
        None => None,
    };
    let k = key.clone().unwrap_or_else(|| "a task".into());
    let summary = match (row.entity.as_str(), row.action.as_str()) {
        ("ticket", "create") => match str_field(&row.after, "title") {
            Some(t) => format!("created {k} {t}"),
            None => format!("created {k}"),
        },
        ("ticket", "move") => match str_field(&row.after, "status") {
            Some(s) => format!("moved {k} to {}", status_label(s)),
            None => format!("reordered {k}"),
        },
        ("ticket", "change_project") => format!("moved a task to {k}"),
        ("ticket", "update") => {
            let fields = field_names(&row.after);
            if fields.is_empty() {
                format!("edited {k}")
            } else {
                format!("edited {k} ({})", fields.join(", "))
            }
        }
        ("ticket", "delete") => format!("deleted {k}"),
        ("ticket", "restore") => format!("restored {k}"),
        ("comment", "create") => format!("commented on {k}"),
        ("comment", "update") => format!("edited a comment on {k}"),
        ("comment", "delete") => format!("deleted a comment on {k}"),
        ("attachment", "create") => format!(
            "attached {} to {k}",
            str_field(&row.after, "filename").unwrap_or("a file")
        ),
        ("attachment", "delete") => format!("removed an attachment from {k}"),
        ("today_plan", "create") => format!("planned {k} for today"),
        ("today_plan", "delete") => format!("removed {k} from today"),
        ("today_plan", "restore") => format!("planned {k} for today"),
        ("ticket_label", "create" | "restore") => format!("added a label to {k}"),
        ("ticket_label", "delete") => format!("removed a label from {k}"),
        ("ticket" | "comment" | "today_plan" | "ticket_label", "undo") => {
            format!("undid an agent change on {k}")
        }
        ("project", action) => {
            let name: Option<String> = conn
                .query_row(
                    "SELECT name FROM projects WHERE id = ?1",
                    [&row.entity_id],
                    |r| r.get(0),
                )
                .optional()?;
            let name = name.unwrap_or_else(|| "a project".into());
            match action {
                "create" => format!("created project {name}"),
                "delete" => format!("deleted project {name}"),
                "set_status" => {
                    match str_field(&row.after, "status").and_then(ProjectStatus::parse) {
                        Some(ProjectStatus::Active) => format!("resumed {name}"),
                        Some(ProjectStatus::Paused) => format!("paused {name}"),
                        Some(ProjectStatus::Archived) => format!("archived {name}"),
                        None => format!("changed {name}"),
                    }
                }
                _ => format!("edited project {name}"),
            }
        }
        ("note", "create") => "added a note".to_string(),
        ("note", "archive") => "archived a note".to_string(),
        ("note", "restore") => "restored a note".to_string(),
        ("note", "delete") => "deleted a note".to_string(),
        ("note", _) => "changed a note".to_string(),
        ("settings", _) => format!("changed settings ({})", field_names(&row.after).join(", ")),
        (entity, action) => format!("{action} {}", entity.replace('_', " ")),
    };
    Ok(ActivityEntry {
        id: row.id.clone(),
        ts: row.ts,
        actor: row.actor.clone(),
        action: row.action.clone(),
        entity: row.entity.clone(),
        entity_id: row.entity_id.clone(),
        summary,
        ticket_key: key,
        can_undo: undoable(row),
        undone_at: row.undone_at,
    })
}

/// Display name of a history field.
pub fn field_label(field: &str) -> &'static str {
    match field {
        "title" => "title",
        "description" => "description",
        "status" => "status",
        "priority" => "priority",
        "type" => "type",
        "epic" => "epic",
        "release" => "release",
        "labels" => "labels",
        "due" => "due date",
        "estimate" => "estimate",
        "parked" => "parked",
        "blocked" => "blocked",
        "archived" => "History",
        "project" => "project",
        "cancel_reason" => "cancel reason",
        "comment" | "comment_edit" | "comment_delete" => "comment",
        "attachment" => "files",
        "today" => "Today",
        "created" => "created",
        "imported" => "imported",
        "deleted" => "deleted",
        _ => "a field",
    }
}

/// The actor as the activity log shows it ("me" for the person).
fn log_actor(event_actor: &str) -> String {
    if event_actor == "user" {
        "me".into()
    } else {
        event_actor.to_string()
    }
}

/// Events of one change to one ticket.
struct Group {
    batch: String,
    ticket_id: String,
    events: Vec<EventRow>,
}

/// Reads history events newest first and groups them by change, keeping at
/// most `limit` groups. Comments, files and Today are left out: their rows
/// in `activity_log` already show them.
fn event_groups(
    conn: &Connection,
    filter: &str,
    params: &[&dyn rusqlite::ToSql],
    limit: u32,
) -> AppResult<Vec<Group>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {EVENT_COLS} FROM ticket_event e
         WHERE e.deleted_at IS NULL
           AND e.field NOT IN ('comment', 'comment_edit', 'comment_delete', 'attachment', 'today')
           {filter}
         ORDER BY e.at DESC, e.id DESC LIMIT {}",
        u64::from(limit) * 8 + 8
    ))?;
    let rows = stmt
        .query_map(params, map_event)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut groups: Vec<Group> = Vec::new();
    for e in rows {
        match groups
            .iter_mut()
            .find(|g| g.batch == e.batch_id && g.ticket_id == e.ticket_id)
        {
            Some(g) => g.events.push(e),
            None => {
                if groups.len() == limit as usize {
                    continue;
                }
                groups.push(Group {
                    batch: e.batch_id.clone(),
                    ticket_id: e.ticket_id.clone(),
                    events: vec![e],
                });
            }
        }
    }
    Ok(groups)
}

fn summarize_group(conn: &Connection, g: &Group) -> AppResult<ActivityEntry> {
    let key = ticket_key(conn, &g.ticket_id)?;
    let k = key.clone().unwrap_or_else(|| "a task".into());
    let first = &g.events[0];
    let has = |f: &str| g.events.iter().any(|e| e.field == f);
    let fields: Vec<&str> = g
        .events
        .iter()
        .map(|e| e.field.as_str())
        .filter(|f| !matches!(*f, "cancel_reason" | "archived"))
        .collect();
    let (action, summary) = if has("created") {
        let title = g
            .events
            .iter()
            .find(|e| e.field == "created")
            .and_then(|e| e.new_value.get("title"))
            .and_then(Value::as_str);
        (
            "create",
            match title {
                Some(t) => format!("created {k} {t}"),
                None => format!("created {k}"),
            },
        )
    } else if has("deleted") {
        let restored = g
            .events
            .iter()
            .any(|e| e.field == "deleted" && e.new_value == Value::Bool(false));
        if restored {
            ("restore", format!("restored {k}"))
        } else {
            ("delete", format!("deleted {k}"))
        }
    } else if g.events.iter().all(|e| e.undone_of.is_some()) {
        ("undo", format!("undid a change on {k}"))
    } else if has("status") {
        let to = g
            .events
            .iter()
            .find(|e| e.field == "status")
            .and_then(|e| e.new_value.as_str())
            .map_or("another status", status_label);
        ("move", format!("moved {k} to {to}"))
    } else if fields.is_empty() && has("archived") {
        let back = g
            .events
            .iter()
            .any(|e| e.field == "archived" && e.new_value.is_null());
        if back {
            ("update", format!("took {k} out of History"))
        } else {
            ("archive", format!("moved {k} to History"))
        }
    } else if has("project") {
        ("change_project", format!("moved a task to {k}"))
    } else if fields.is_empty() && has("cancel_reason") {
        ("update", format!("changed why {k} was cancelled"))
    } else {
        let mut names: Vec<&str> = fields.iter().map(|f| field_label(f)).collect();
        names.dedup();
        (
            "update",
            if names.is_empty() {
                format!("edited {k}")
            } else {
                format!("edited {k} ({})", names.join(", "))
            },
        )
    };
    let agent = first.actor.starts_with("agent:");
    let mut pending = false;
    let mut undone_at: Option<i64> = None;
    if has("created") {
        let deleted: bool = conn
            .query_row(
                "SELECT deleted_at IS NOT NULL FROM tickets WHERE id = ?1",
                [&g.ticket_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(true);
        pending = !deleted;
    } else {
        for e in g
            .events
            .iter()
            .filter(|e| ticket_write::undoable_field(&e.field))
        {
            let by: Option<i64> = conn
                .query_row(
                    "SELECT MAX(at) FROM ticket_event WHERE undone_of = ?1 AND deleted_at IS NULL",
                    [&e.id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            match by {
                Some(at) => undone_at = Some(undone_at.map_or(at, |u| u.max(at))),
                None => pending = true,
            }
        }
    }
    let ts = g.events.iter().map(|e| e.at).max().unwrap_or(first.at);
    Ok(ActivityEntry {
        id: format!("{EVENT_PREFIX}{}:{}", g.batch, g.ticket_id),
        ts,
        actor: log_actor(&first.actor),
        action: action.into(),
        entity: "ticket".into(),
        entity_id: g.ticket_id.clone(),
        summary,
        ticket_key: key,
        can_undo: agent && action != "undo" && pending,
        undone_at: if pending { None } else { undone_at },
    })
}

/// Newest-first merge of activity rows and history groups.
fn merge(
    conn: &Connection,
    rows: &[Row],
    groups: &[Group],
    limit: u32,
) -> AppResult<Vec<ActivityEntry>> {
    let mut out = rows
        .iter()
        .map(|r| summarize(conn, r))
        .collect::<AppResult<Vec<_>>>()?;
    for g in groups {
        out.push(summarize_group(conn, g)?);
    }
    out.sort_by(|a, b| b.ts.cmp(&a.ts).then_with(|| b.id.cmp(&a.id)));
    out.truncate(limit as usize);
    Ok(out)
}

/// Recent activity, newest first. `agents_only` keeps rows written by agents.
pub fn recent(conn: &Connection, limit: u32, agents_only: bool) -> AppResult<Vec<ActivityEntry>> {
    let (filter, event_filter) = if agents_only {
        ("WHERE actor LIKE 'agent:%'", "AND e.actor LIKE 'agent:%'")
    } else {
        ("WHERE actor <> 'system'", "AND e.actor <> 'system'")
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM activity_log {filter} ORDER BY ts DESC, id DESC LIMIT ?1"
    ))?;
    let rows = stmt
        .query_map([limit], map_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let groups = event_groups(conn, event_filter, &[], limit)?;
    merge(conn, &rows, &groups, limit)
}

/// Recent changes to one project's tickets and their comments, newest first.
pub fn for_project(
    conn: &Connection,
    project_id: &str,
    limit: u32,
) -> AppResult<Vec<ActivityEntry>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM activity_log a WHERE a.actor <> 'system' AND (
           (a.entity = 'ticket' AND a.entity_id IN (SELECT id FROM tickets WHERE project_id = ?1))
           OR (a.entity = 'comment' AND a.entity_id IN
               (SELECT c.id FROM comments c JOIN tickets t ON t.id = c.ticket_id WHERE t.project_id = ?1)))
         ORDER BY a.ts DESC, a.id DESC LIMIT ?2"
    ))?;
    let rows = stmt
        .query_map(rusqlite::params![project_id, limit], map_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let groups = event_groups(
        conn,
        "AND e.actor <> 'system' AND e.ticket_id IN (SELECT id FROM tickets WHERE project_id = ?1)",
        &[&project_id],
        limit,
    )?;
    merge(conn, &rows, &groups, limit)
}

/// Timeline of one ticket: its own changes plus comments, attachments and
/// Today planning. Oldest first.
pub fn for_ticket(conn: &Connection, ticket_id: &str) -> AppResult<Vec<ActivityEntry>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM activity_log a WHERE
           (a.entity = 'ticket' AND a.entity_id = ?1)
           OR (a.entity = 'comment' AND a.entity_id IN (SELECT id FROM comments WHERE ticket_id = ?1))
           OR (a.entity = 'attachment' AND a.entity_id IN (SELECT id FROM attachments WHERE ticket_id = ?1))
           OR (a.entity = 'ticket_label' AND a.entity_id IN (SELECT id FROM ticket_labels WHERE ticket_id = ?1))
           OR (a.entity = 'today_plan' AND a.entity_id IN (SELECT id FROM today_plan WHERE ticket_id = ?1))
         ORDER BY a.ts DESC, a.id DESC LIMIT 500"
    ))?;
    let rows = stmt
        .query_map([ticket_id], map_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let groups = event_groups(conn, "AND e.ticket_id = ?1", &[&ticket_id], 500)?;
    let mut all = merge(conn, &rows, &groups, 500)?;
    all.reverse();
    Ok(all)
}
