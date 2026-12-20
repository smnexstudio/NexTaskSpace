//! What a sync changed, in words: the tasks, notes, epics, releases and
//! projects another device sent, and the task fields both devices edited.

use std::collections::{BTreeSet, HashSet};

use rusqlite::{Connection, OptionalExtension};

use super::{SyncClash, SyncItem};
use crate::error::AppResult;
use crate::services::ticket_history;

/// Items listed after a sync; the rest are counted.
pub const SHOWN: usize = 30;

/// Tables whose rows belong to one task.
const TASK_PARTS: [&str; 5] = [
    "ticket_event",
    "ticket_revision",
    "comments",
    "attachments",
    "ticket_labels",
];

fn one(
    conn: &Connection,
    sql: &str,
    id: &str,
) -> AppResult<Option<(String, Option<String>, bool)>> {
    Ok(conn
        .query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?)
}

fn task_key_and_title(
    conn: &Connection,
    id: &str,
) -> AppResult<Option<(String, Option<String>, bool)>> {
    one(
        conn,
        "SELECT COALESCE(p.key || '-' || t.number, t.temp_key, p.key) || ' · ' || t.title,
                t.project_id, t.deleted_at IS NOT NULL
         FROM tickets t JOIN projects p ON p.id = t.project_id WHERE t.id = ?1",
        id,
    )
}

/// The tasks the rows touched, in a steady order.
fn tasks_of(conn: &Connection, rows: &BTreeSet<(String, String)>) -> AppResult<Vec<String>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (table, id) in rows {
        let task = if table == "tickets" {
            Some(id.clone())
        } else if TASK_PARTS.contains(&table.as_str()) {
            conn.query_row(
                &format!("SELECT ticket_id FROM {table} WHERE id = ?1"),
                [id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        } else {
            None
        };
        if let Some(t) = task
            && seen.insert(t.clone())
        {
            out.push(t);
        }
    }
    Ok(out)
}

/// Readable list of what came in, at most [`SHOWN`] items, and how many
/// more there were.
pub fn changes(
    conn: &Connection,
    rows: &BTreeSet<(String, String)>,
) -> AppResult<(Vec<SyncItem>, u32)> {
    let mut items = Vec::new();
    for id in tasks_of(conn, rows)? {
        if let Some((label, project_id, deleted)) = task_key_and_title(conn, &id)? {
            items.push(SyncItem {
                kind: "task".into(),
                id,
                project_id,
                label,
                deleted,
            });
        }
    }
    let others: [(&str, &str, &str); 4] = [
        (
            "notes",
            "note",
            "SELECT CASE WHEN title = '' THEN 'Untitled note' ELSE title END, NULL, deleted_at IS NOT NULL
             FROM notes WHERE id = ?1",
        ),
        (
            "epics",
            "epic",
            "SELECT title, project_id, deleted_at IS NOT NULL FROM epics WHERE id = ?1",
        ),
        (
            "releases",
            "release",
            "SELECT name, project_id, deleted_at IS NOT NULL FROM releases WHERE id = ?1",
        ),
        (
            "projects",
            "project",
            "SELECT key || ' · ' || name, id, deleted_at IS NOT NULL FROM projects WHERE id = ?1",
        ),
    ];
    for (table, kind, sql) in others {
        for (_, id) in rows.iter().filter(|(t, _)| t == table) {
            if let Some((label, project_id, deleted)) = one(conn, sql, id)? {
                items.push(SyncItem {
                    kind: kind.into(),
                    id: id.clone(),
                    project_id,
                    label,
                    deleted,
                });
            }
        }
    }
    let more = u32::try_from(items.len().saturating_sub(SHOWN)).unwrap_or(u32::MAX);
    items.truncate(SHOWN);
    Ok((items, more))
}

/// Task fields this sync found edited on both devices: one side's value
/// lost, and is kept in the task's history.
pub fn clashes(conn: &Connection, rows: &BTreeSet<(String, String)>) -> AppResult<Vec<SyncClash>> {
    let events: HashSet<&str> = rows
        .iter()
        .filter(|(t, _)| t == "ticket_event")
        .map(|(_, id)| id.as_str())
        .collect();
    if events.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for id in tasks_of(conn, rows)? {
        let mut fields: Vec<String> = Vec::new();
        for (e, replaced_by) in ticket_history::list_with_replacements(conn, &id)? {
            let Some(by) = replaced_by else { continue };
            // Only clashes this sync brought in, not old ones.
            if (events.contains(e.id.as_str()) || events.contains(by.as_str()))
                && !fields.contains(&e.field_label)
            {
                fields.push(e.field_label);
            }
        }
        if fields.is_empty() {
            continue;
        }
        if let Some((label, project_id, deleted)) = task_key_and_title(conn, &id)?
            && !deleted
        {
            out.push(SyncClash {
                task: SyncItem {
                    kind: "task".into(),
                    id,
                    project_id,
                    label,
                    deleted,
                },
                fields: fields.into_iter().map(|f| f.to_lowercase()).collect(),
            });
        }
    }
    Ok(out)
}
