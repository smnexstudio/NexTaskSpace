//! The per-ticket History tab: each event with readable old and new values.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use super::activity::{field_label, status_label};
use super::ticket_write::{self, EVENT_COLS, EventRow, map_event};
use crate::error::AppResult;
use crate::models::TicketEvent;

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

fn name_of(conn: &Connection, sql: &str, id: &str) -> AppResult<Option<String>> {
    Ok(conn.query_row(sql, [id], |r| r.get(0)).optional()?)
}

fn minutes(m: i64) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// The first non-blank line, cut to 80 characters.
fn first_line(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut short: String = line.chars().take(80).collect();
    if line.chars().count() > 80 {
        short.push('…');
    }
    short
}

/// Full text (as markdown) of a description or comment value, for the
/// inline diff. None for other fields and for an empty value.
fn body(conn: &Connection, field: &str, v: &Value) -> AppResult<Option<String>> {
    let json = match field {
        "description" => match v.as_str() {
            Some(rev) => ticket_write::revision_body(conn, rev)?,
            None => None,
        },
        "comment_edit" | "comment_delete" => {
            v.get("body").and_then(Value::as_str).map(String::from)
        }
        "comment" => match v.as_str() {
            Some(id) => name_of(conn, "SELECT body_json FROM comments WHERE id = ?1", id)?,
            None => None,
        },
        _ => return Ok(None),
    };
    Ok(json.map(|j| crate::richtext::json_str_to_markdown(Some(&j))))
}

/// Readable text for one stored value; None shows as "none".
fn display(conn: &Connection, field: &str, v: &Value) -> AppResult<Option<String>> {
    if v.is_null() {
        return Ok(match field {
            "archived" => Some("Board".into()),
            _ => None,
        });
    }
    let s = v.as_str().unwrap_or_default();
    Ok(match field {
        "status" => Some(status_label(s).to_string()),
        "priority" | "type" => Some(capitalized(s)),
        "epic" => name_of(conn, "SELECT title FROM epics WHERE id = ?1", s)?,
        "release" => name_of(conn, "SELECT name FROM releases WHERE id = ?1", s)?,
        "project" => name_of(
            conn,
            "SELECT key || ' · ' || name FROM projects WHERE id = ?1",
            s,
        )?,
        "labels" => {
            let mut names = Vec::new();
            for id in v.as_array().into_iter().flatten().filter_map(Value::as_str) {
                if let Some(n) = name_of(conn, "SELECT name FROM labels WHERE id = ?1", id)? {
                    names.push(n);
                }
            }
            names.sort_by_key(|n| n.to_lowercase());
            (!names.is_empty()).then(|| names.join(", "))
        }
        "estimate" => v.as_i64().map(minutes),
        "parked" | "blocked" => Some(
            if v.as_bool() == Some(true) {
                "Yes"
            } else {
                "No"
            }
            .into(),
        ),
        "archived" => Some("History".into()),
        "created" | "imported" => v.get("title").and_then(Value::as_str).map(String::from),
        "comment" => {
            let body: Option<String> =
                name_of(conn, "SELECT body_json FROM comments WHERE id = ?1", s)?;
            body.map(|b| first_line(&crate::richtext::json_str_to_markdown(Some(&b))))
        }
        "comment_edit" | "comment_delete" => v
            .get("body")
            .and_then(Value::as_str)
            .map(|b| first_line(&crate::richtext::json_str_to_markdown(Some(b)))),
        "attachment" => v.get("name").and_then(Value::as_str).map(String::from),
        "deleted" | "description" => None,
        _ => match v {
            Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        },
    })
}

fn to_dto(conn: &Connection, e: &EventRow) -> AppResult<TicketEvent> {
    let description = e.field == "description";
    Ok(TicketEvent {
        id: e.id.clone(),
        ticket_id: e.ticket_id.clone(),
        at: e.at,
        actor: e.actor.clone(),
        field: e.field.clone(),
        field_label: capitalized(field_label(&e.field)),
        batch_id: e.batch_id.clone(),
        old_text: display(conn, &e.field, &e.old_value)?,
        new_text: display(conn, &e.field, &e.new_value)?,
        old_revision: description
            .then(|| e.old_value.as_str().map(String::from))
            .flatten(),
        new_revision: description
            .then(|| e.new_value.as_str().map(String::from))
            .flatten(),
        old_body: body(conn, &e.field, &e.old_value)?,
        new_body: body(conn, &e.field, &e.new_value)?,
        undone_of: e.undone_of.clone(),
        undone: ticket_write::is_undone(conn, &e.id)?,
        can_undo: ticket_write::can_undo(conn, e)?,
        lost: false,
    })
}

/// A value as two devices can compare it. Description events point at
/// revisions, and each device makes its own revision ids, so they compare
/// by text; label sets compare in any order.
fn comparable(conn: &Connection, field: &str, v: &Value) -> AppResult<Value> {
    Ok(match (field, v) {
        ("description", Value::String(rev)) => ticket_write::revision_body(conn, rev)
            .ok()
            .flatten()
            .map_or(Value::Null, Value::from),
        ("labels", Value::Array(ids)) => {
            let mut ids: Vec<&str> = ids.iter().filter_map(Value::as_str).collect();
            ids.sort_unstable();
            Value::from(ids)
        }
        (_, Value::Array(a)) if a.is_empty() => Value::Null,
        _ => v.clone(),
    })
}

/// True when `newer`, written on another device, replaced `e` without
/// starting from its value: two devices changed the field while apart, and
/// sync kept the later one.
fn was_lost(
    conn: &Connection,
    e: &EventRow,
    device: &str,
    newer: &(EventRow, String),
) -> AppResult<bool> {
    let (n, n_device) = newer;
    if !ticket_write::restorable_field(&e.field) || n_device == device || n.undone_of.is_some() {
        return Ok(false);
    }
    Ok(
        comparable(conn, &e.field, &n.old_value)? != comparable(conn, &e.field, &e.new_value)?
            && comparable(conn, &e.field, &n.new_value)?
                != comparable(conn, &e.field, &e.new_value)?,
    )
}

/// Every history event of a ticket, newest first.
pub fn list(conn: &Connection, ticket_id: &str) -> AppResult<Vec<TicketEvent>> {
    Ok(list_with_replacements(conn, ticket_id)?
        .into_iter()
        .map(|(e, _)| e)
        .collect())
}

/// Every history event, newest first, each with the id of the event from
/// another device that replaced it during sync (set when `lost`).
pub fn list_with_replacements(
    conn: &Connection,
    ticket_id: &str,
) -> AppResult<Vec<(TicketEvent, Option<String>)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {EVENT_COLS}, e.device_id FROM ticket_event e
         WHERE e.ticket_id = ?1 AND e.deleted_at IS NULL
         ORDER BY e.at DESC, e.id DESC LIMIT 2000"
    ))?;
    let rows = stmt
        .query_map([ticket_id], |r| Ok((map_event(r)?, r.get::<_, String>(9)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // The next change to the same field, walking from newest to oldest.
    let mut newer: HashMap<&str, &(EventRow, String)> = HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        let (e, device) = row;
        let mut dto = to_dto(conn, e)?;
        let mut by = None;
        if let Some(n) = newer.get(e.field.as_str())
            && was_lost(conn, e, device, n)?
        {
            dto.lost = true;
            by = Some(n.0.id.clone());
        }
        newer.insert(e.field.as_str(), row);
        out.push((dto, by));
    }
    Ok(out)
}
