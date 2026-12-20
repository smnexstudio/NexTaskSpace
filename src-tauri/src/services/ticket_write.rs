//! The one way a ticket changes. Every create, edit, move, label change,
//! archive and delete of a ticket goes through this module, which writes
//! the row (and its change_log entries) and the `ticket_event` history rows
//! in the caller's transaction. UI commands and the CLI (ntscli-task) all reach
//! tickets through the services that call it; nothing else writes to the
//! `tickets` or `ticket_labels` tables.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::tickets;
use crate::db::{Changes, SyncTable, Writer};
use crate::error::{AppError, AppResult};
use crate::models::TicketStatus;

/// Edits by the same actor to the same field within this window become
/// one history event.
pub const MERGE_WINDOW_MS: i64 = 60_000;

/// History field for a ticket column. Columns without one (position,
/// done_at, number, temp_key) are bookkeeping and write no event.
fn field_of(column: &str) -> Option<&'static str> {
    Some(match column {
        "title" => "title",
        "description_json" => "description",
        "status" => "status",
        "priority" => "priority",
        "type" => "type",
        "epic_id" => "epic",
        "release_id" => "release",
        "due_date" => "due",
        "estimate_minutes" => "estimate",
        "parked" => "parked",
        "blocked" => "blocked",
        "archived_at" => "archived",
        "project_id" => "project",
        "cancel_reason" => "cancel_reason",
        _ => return None,
    })
}

/// The column a history field restores into on Undo.
fn column_of(field: &str) -> Option<&'static str> {
    Some(match field {
        "title" => "title",
        "description" => "description_json",
        "priority" => "priority",
        "type" => "type",
        "epic" => "epic_id",
        "release" => "release_id",
        "due" => "due_date",
        "estimate" => "estimate_minutes",
        "parked" => "parked",
        "blocked" => "blocked",
        "archived" => "archived_at",
        "cancel_reason" => "cancel_reason",
        _ => return None,
    })
}

/// History fields for a comment's edits and deletes. Their values are
/// `{"comment": id, "body": body_json}`; the Undo slot is per comment.
fn is_comment_change(field: &str) -> bool {
    matches!(field, "comment_edit" | "comment_delete")
}

/// Events that always stay one row each: comments, files and Today.
fn never_merges(field: &str) -> bool {
    is_comment_change(field) || matches!(field, "comment" | "attachment" | "today")
}

/// Fields a per-row Undo can restore.
pub fn undoable_field(field: &str) -> bool {
    field == "status" || field == "labels" || is_comment_change(field) || column_of(field).is_some()
}

/// The actor as history records it: `user`, `agent:<name>`, `cli` or `system`.
pub fn event_actor(w: &Writer<'_>) -> String {
    match w.actor() {
        "me" => "user".into(),
        other => other.to_string(),
    }
}

fn live_row(w: &Writer<'_>, id: &str) -> AppResult<Map<String, Value>> {
    w.get_row(SyncTable::Tickets, id)?
        .filter(|r| r.get("deleted_at").is_none_or(Value::is_null))
        .ok_or_else(|| AppError::NotFound("task".into()))
}

/// Booleans are stored as integers; history keeps them as JSON booleans.
fn normalize(field: &str, v: &Value) -> Value {
    match (field, v) {
        ("parked" | "blocked", Value::Number(n)) => Value::Bool(n.as_i64().unwrap_or(0) != 0),
        _ => v.clone(),
    }
}

/// The revision holding `body` for this ticket, made if there is none.
/// Revisions are reused by content, so editing a description back to an
/// earlier text points at the same revision.
fn revision_for(w: &Writer<'_>, ticket_id: &str, body: &Value, at: i64) -> AppResult<Value> {
    let Some(body) = body.as_str() else {
        return Ok(Value::Null);
    };
    let found: Option<String> = w
        .conn()
        .query_row(
            "SELECT id FROM ticket_revision WHERE ticket_id = ?1 AND body = ?2 AND deleted_at IS NULL
             ORDER BY at DESC LIMIT 1",
            [ticket_id, body],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = found {
        return Ok(Value::from(id));
    }
    let mut f = Map::new();
    f.insert("ticket_id".into(), Value::from(ticket_id));
    f.insert("body".into(), Value::from(body));
    f.insert("at".into(), Value::from(at));
    Ok(Value::from(w.insert_silent(SyncTable::TicketRevisions, f)?))
}

/// Text of a description revision; None for an empty description.
pub fn revision_body(conn: &Connection, id: &str) -> AppResult<Option<String>> {
    conn.query_row(
        "SELECT body FROM ticket_revision WHERE id = ?1",
        [id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("revision".into()))
}

struct Latest {
    id: String,
    actor: String,
    at: i64,
    old_value: Option<String>,
    undone_of: Option<String>,
    undone: bool,
}

fn latest_event(conn: &Connection, ticket_id: &str, field: &str) -> AppResult<Option<Latest>> {
    Ok(conn
        .query_row(
            "SELECT e.id, e.actor, e.at, e.old_value, e.undone_of,
                    EXISTS (SELECT 1 FROM ticket_event u WHERE u.undone_of = e.id AND u.deleted_at IS NULL)
             FROM ticket_event e
             WHERE e.ticket_id = ?1 AND e.field = ?2 AND e.deleted_at IS NULL
             ORDER BY e.at DESC, e.id DESC LIMIT 1",
            [ticket_id, field],
            |r| {
                Ok(Latest {
                    id: r.get(0)?,
                    actor: r.get(1)?,
                    at: r.get(2)?,
                    old_value: r.get(3)?,
                    undone_of: r.get(4)?,
                    undone: r.get(5)?,
                })
            },
        )
        .optional()?)
}

fn json_text(v: &Value) -> AppResult<Option<String>> {
    Ok(match v {
        Value::Null => None,
        v => Some(serde_json::to_string(v)?),
    })
}

/// Writes one history event, or folds it into the same actor's edit of the
/// same field from the last minute. Undo events never merge.
fn record(
    w: &Writer<'_>,
    ticket_id: &str,
    field: &str,
    old: &Value,
    new: &Value,
    undone_of: Option<&str>,
) -> AppResult<()> {
    let actor = event_actor(w);
    let new_text = json_text(new)?;
    if undone_of.is_none()
        && !never_merges(field)
        && let Some(last) = latest_event(w.conn(), ticket_id, field)?
        && last.actor == actor
        && w.now() - last.at <= MERGE_WINDOW_MS
        && last.undone_of.is_none()
        && !last.undone
    {
        if last.old_value == new_text {
            // Edited back to where it started: no change left to show.
            w.soft_delete_silent(SyncTable::TicketEvents, &last.id)?;
        } else {
            let mut f = Map::new();
            f.insert(
                "new_value".into(),
                new_text.map_or(Value::Null, Value::from),
            );
            f.insert("at".into(), Value::from(w.now()));
            w.update_silent(SyncTable::TicketEvents, &last.id, f)?;
        }
        return Ok(());
    }
    let mut f = Map::new();
    f.insert("ticket_id".into(), Value::from(ticket_id));
    f.insert("at".into(), Value::from(w.now()));
    f.insert("actor".into(), Value::from(actor));
    f.insert("field".into(), Value::from(field));
    f.insert(
        "old_value".into(),
        json_text(old)?.map_or(Value::Null, Value::from),
    );
    f.insert(
        "new_value".into(),
        new_text.map_or(Value::Null, Value::from),
    );
    f.insert("batch_id".into(), Value::from(w.batch_id()));
    f.insert(
        "undone_of".into(),
        undone_of.map_or(Value::Null, Value::from),
    );
    w.insert_silent(SyncTable::TicketEvents, f)?;
    Ok(())
}

/// Inserts a ticket row and its "created" event. Returns the new id.
pub fn create(w: &Writer<'_>, fields: Map<String, Value>) -> AppResult<String> {
    let title = fields.get("title").cloned().unwrap_or(Value::Null);
    let id = w.insert_silent(SyncTable::Tickets, fields)?;
    let mut created = Map::new();
    created.insert("title".into(), title);
    record(
        w,
        &id,
        "created",
        &Value::Null,
        &Value::Object(created),
        None,
    )?;
    Ok(id)
}

/// Inserts a ticket that came from an import file (keeping its id and
/// number) and records an "imported" event.
pub fn create_imported(w: &Writer<'_>, fields: Map<String, Value>) -> AppResult<String> {
    let title = fields.get("title").cloned().unwrap_or(Value::Null);
    let id = w.insert_silent(SyncTable::Tickets, fields)?;
    let mut imported = Map::new();
    imported.insert("title".into(), title);
    record(
        w,
        &id,
        "imported",
        &Value::Null,
        &Value::Object(imported),
        None,
    )?;
    Ok(id)
}

/// Changes fields of a live ticket and writes one event per changed field.
pub fn apply(w: &Writer<'_>, id: &str, patch: Map<String, Value>) -> AppResult<Changes> {
    apply_inner(w, id, patch, None)
}

/// `undo` is (field, event id): the event for that field records which
/// event it reverses.
fn apply_inner(
    w: &Writer<'_>,
    id: &str,
    patch: Map<String, Value>,
    undo: Option<(&str, &str)>,
) -> AppResult<Changes> {
    let before = live_row(w, id)?;
    let changes = w.update_silent(SyncTable::Tickets, id, patch)?;
    for (column, new) in &changes.after {
        let Some(field) = field_of(column) else {
            continue;
        };
        let old = changes.before.get(column).unwrap_or(&Value::Null);
        let (old, new) = if field == "description" {
            let since = before
                .get("updated_at")
                .and_then(Value::as_i64)
                .unwrap_or(w.now());
            (
                revision_for(w, id, old, since)?,
                revision_for(w, id, new, w.now())?,
            )
        } else {
            (normalize(field, old), normalize(field, new))
        };
        let undone_of = undo.filter(|(f, _)| *f == field).map(|(_, e)| e);
        record(w, id, field, &old, &new, undone_of)?;
    }
    Ok(changes)
}

/// Soft-deletes a ticket (only the person can) and records it.
pub fn delete(w: &Writer<'_>, id: &str) -> AppResult<()> {
    live_row(w, id)?;
    w.soft_delete_silent(SyncTable::Tickets, id)?;
    record(w, id, "deleted", &Value::Null, &Value::Bool(true), None)
}

/// Brings back a soft-deleted ticket (Undo of an agent's create is the
/// reverse: a delete by the person).
pub fn restore(w: &Writer<'_>, id: &str) -> AppResult<()> {
    w.restore_silent(SyncTable::Tickets, id)?;
    record(
        w,
        id,
        "deleted",
        &Value::Bool(true),
        &Value::Bool(false),
        None,
    )
}

/// Records a new comment on the ticket's history.
pub fn comment_added(w: &Writer<'_>, ticket_id: &str, comment_id: &str) -> AppResult<()> {
    record(
        w,
        ticket_id,
        "comment",
        &Value::Null,
        &Value::from(comment_id),
        None,
    )
}

fn comment_value(comment_id: &str, body: &str) -> Value {
    serde_json::json!({ "comment": comment_id, "body": body })
}

/// Records a comment's text changing from `old_body` to `new_body`.
pub fn comment_edited(
    w: &Writer<'_>,
    ticket_id: &str,
    comment_id: &str,
    old_body: &str,
    new_body: &str,
) -> AppResult<()> {
    if old_body == new_body {
        return Ok(());
    }
    record(
        w,
        ticket_id,
        "comment_edit",
        &comment_value(comment_id, old_body),
        &comment_value(comment_id, new_body),
        None,
    )
}

/// Records a deleted comment, keeping its text so Restore can bring it back.
pub fn comment_deleted(
    w: &Writer<'_>,
    ticket_id: &str,
    comment_id: &str,
    body: &str,
) -> AppResult<()> {
    record(
        w,
        ticket_id,
        "comment_delete",
        &comment_value(comment_id, body),
        &Value::Null,
        None,
    )
}

/// Records a file added to (`added`) or removed from the ticket.
pub fn attachment_changed(
    w: &Writer<'_>,
    ticket_id: &str,
    attachment_id: &str,
    filename: &str,
    added: bool,
) -> AppResult<()> {
    let v = serde_json::json!({ "id": attachment_id, "name": filename });
    let (old, new) = if added {
        (Value::Null, v)
    } else {
        (v, Value::Null)
    };
    record(w, ticket_id, "attachment", &old, &new, None)
}

/// Records the ticket put on (`added`) or taken off the focus list of `date`.
pub fn today_changed(w: &Writer<'_>, ticket_id: &str, date: &str, added: bool) -> AppResult<()> {
    let v = Value::from(date);
    let (old, new) = if added {
        (Value::Null, v)
    } else {
        (v, Value::Null)
    };
    record(w, ticket_id, "today", &old, &new, None)
}

/// The comment a comment edit or delete event is about.
pub fn comment_of(e: &EventRow) -> Option<&str> {
    [&e.old_value, &e.new_value]
        .into_iter()
        .find_map(|v| v.get("comment").and_then(Value::as_str))
}

/// The newest edit or delete event of one comment.
fn latest_comment_event(
    conn: &Connection,
    ticket_id: &str,
    comment_id: &str,
) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT e.id FROM ticket_event e
             WHERE e.ticket_id = ?1 AND e.field IN ('comment_edit', 'comment_delete')
               AND e.deleted_at IS NULL
               AND json_extract(COALESCE(e.old_value, e.new_value), '$.comment') = ?2
             ORDER BY e.at DESC, e.id DESC LIMIT 1",
            [ticket_id, comment_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// True when `e` is the newest change of its field (or, for comment edits
/// and deletes, of its comment).
fn is_latest(conn: &Connection, e: &EventRow) -> AppResult<bool> {
    if is_comment_change(&e.field) {
        let Some(comment) = comment_of(e) else {
            return Ok(false);
        };
        let latest = latest_comment_event(conn, &e.ticket_id, comment)?;
        return Ok(latest.as_deref() == Some(e.id.as_str()));
    }
    Ok(latest_event(conn, &e.ticket_id, &e.field)?.is_some_and(|l| l.id == e.id))
}

fn comment_live(conn: &Connection, id: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT body_json FROM comments WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

/// Undo of a comment edit (puts the old text back) or delete (brings the
/// comment back).
fn undo_comment(w: &Writer<'_>, e: &EventRow) -> AppResult<()> {
    let cant = || AppError::Conflict("That change can't be undone".into());
    let comment = comment_of(e).ok_or_else(cant)?.to_string();
    let old_body = e
        .old_value
        .get("body")
        .and_then(Value::as_str)
        .ok_or_else(cant)?
        .to_string();
    if e.field == "comment_delete" {
        if comment_live(w.conn(), &comment)?.is_some() {
            return Err(AppError::Conflict("That comment is already back".into()));
        }
        w.restore_silent(SyncTable::Comments, &comment)?;
        return record(
            w,
            &e.ticket_id,
            "comment_delete",
            &Value::Null,
            &comment_value(&comment, &old_body),
            Some(&e.id),
        );
    }
    let current = comment_live(w.conn(), &comment)?
        .ok_or_else(|| AppError::Conflict("That comment was deleted".into()))?;
    let mut f = Map::new();
    f.insert("body_json".into(), Value::from(old_body.as_str()));
    f.insert("edited_at".into(), Value::from(w.now()));
    w.update_silent(SyncTable::Comments, &comment, f)?;
    record(
        w,
        &e.ticket_id,
        "comment_edit",
        &comment_value(&comment, &current),
        &comment_value(&comment, &old_body),
        Some(&e.id),
    )
}

fn label_ids(conn: &Connection, ticket_id: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT label_id FROM ticket_labels WHERE ticket_id = ?1 AND deleted_at IS NULL ORDER BY label_id",
    )?;
    let rows = stmt.query_map([ticket_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Makes the ticket's labels exactly `wanted` and records one "labels"
/// event with the label ids before and after.
pub fn set_labels(w: &Writer<'_>, ticket_id: &str, wanted: &[String]) -> AppResult<()> {
    set_labels_inner(w, ticket_id, wanted, None)
}

fn set_labels_inner(
    w: &Writer<'_>,
    ticket_id: &str,
    wanted: &[String],
    undone_of: Option<&str>,
) -> AppResult<()> {
    live_row(w, ticket_id)?;
    let before = label_ids(w.conn(), ticket_id)?;
    let existing: Vec<(String, String, Option<i64>)> = {
        let mut stmt = w
            .conn()
            .prepare("SELECT id, label_id, deleted_at FROM ticket_labels WHERE ticket_id = ?1")?;
        stmt.query_map([ticket_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (link_id, label_id, deleted) in &existing {
        match (wanted.contains(label_id), deleted.is_some()) {
            (true, true) => w.restore_silent(SyncTable::TicketLabels, link_id)?,
            (false, false) => w.soft_delete_silent(SyncTable::TicketLabels, link_id)?,
            _ => {}
        }
    }
    let mut added = Vec::new();
    for label_id in wanted {
        if !existing.iter().any(|(_, l, _)| l == label_id) && !added.contains(label_id) {
            let mut f = Map::new();
            f.insert("ticket_id".into(), Value::from(ticket_id));
            f.insert("label_id".into(), Value::from(label_id.as_str()));
            w.insert_silent(SyncTable::TicketLabels, f)?;
            added.push(label_id.clone());
        }
    }
    let after = label_ids(w.conn(), ticket_id)?;
    if before != after {
        record(
            w,
            ticket_id,
            "labels",
            &Value::from(before),
            &Value::from(after),
            undone_of,
        )?;
    }
    Ok(())
}

/// One history event, as stored.
pub struct EventRow {
    pub id: String,
    pub ticket_id: String,
    pub at: i64,
    pub actor: String,
    pub field: String,
    pub old_value: Value,
    pub new_value: Value,
    pub batch_id: String,
    pub undone_of: Option<String>,
}

pub const EVENT_COLS: &str =
    "e.id, e.ticket_id, e.at, e.actor, e.field, e.old_value, e.new_value, e.batch_id, e.undone_of";

pub fn map_event(r: &rusqlite::Row<'_>) -> rusqlite::Result<EventRow> {
    let parse = |s: Option<String>| {
        s.and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null)
    };
    Ok(EventRow {
        id: r.get(0)?,
        ticket_id: r.get(1)?,
        at: r.get(2)?,
        actor: r.get(3)?,
        field: r.get(4)?,
        old_value: parse(r.get(5)?),
        new_value: parse(r.get(6)?),
        batch_id: r.get(7)?,
        undone_of: r.get(8)?,
    })
}

pub fn get_event(conn: &Connection, id: &str) -> AppResult<EventRow> {
    conn.query_row(
        &format!(
            "SELECT {EVENT_COLS} FROM ticket_event e WHERE e.id = ?1 AND e.deleted_at IS NULL"
        ),
        [id],
        map_event,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("history event".into()))
}

/// True when another event reverses this one.
pub fn is_undone(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM ticket_event WHERE undone_of = ?1 AND deleted_at IS NULL)",
        [id],
        |r| r.get(0),
    )?)
}

/// True when Undo can reverse this event now: an undoable field, not
/// undone yet, and still the latest change to that field.
pub fn can_undo(conn: &Connection, e: &EventRow) -> AppResult<bool> {
    if !undoable_field(&e.field) || is_undone(conn, &e.id)? {
        return Ok(false);
    }
    is_latest(conn, e)
}

/// Puts the field back to the value it had before the event. Writes a new
/// event whose `undone_of` points at it; nothing is removed. A rule the
/// restored value breaks (the WIP limit) rejects the undo.
pub fn undo_event(w: &Writer<'_>, event_id: &str) -> AppResult<()> {
    let e = get_event(w.conn(), event_id)?;
    if is_undone(w.conn(), &e.id)? {
        return Err(AppError::Conflict("That change was already undone".into()));
    }
    if !undoable_field(&e.field) {
        return Err(AppError::Conflict("That change can't be undone".into()));
    }
    if !is_latest(w.conn(), &e)? {
        return Err(AppError::Conflict(
            "That field changed again since. Undo the newer change first.".into(),
        ));
    }
    if is_comment_change(&e.field) {
        return undo_comment(w, &e);
    }
    let undo = Some((e.field.as_str(), e.id.as_str()));
    set_field(w, &e, &e.old_value, undo, "That change can't be undone")
}

/// Fields where a sync can overwrite one device's edit with another's, and
/// "Use this version" can put the lost value back.
pub fn restorable_field(field: &str) -> bool {
    field == "status" || field == "labels" || (field != "archived" && column_of(field).is_some())
}

/// "Use this version": sets the field back to the value this event wrote.
/// It is an ordinary edit, so it syncs and shows in history like one.
pub fn restore_event(w: &Writer<'_>, event_id: &str) -> AppResult<()> {
    let e = get_event(w.conn(), event_id)?;
    if !restorable_field(&e.field) {
        return Err(AppError::Conflict("That version can't be restored".into()));
    }
    set_field(w, &e, &e.new_value, None, "That version can't be restored")
}

/// Writes one history value (as events store it) back into the ticket.
fn set_field(
    w: &Writer<'_>,
    e: &EventRow,
    value: &Value,
    undo: Option<(&str, &str)>,
    cant: &str,
) -> AppResult<()> {
    let cant = || AppError::Conflict(cant.into());
    match e.field.as_str() {
        "labels" => {
            let ids: Vec<String> = value
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            // Labels deleted since then can't come back.
            let live: Vec<String> = ids
                .into_iter()
                .filter(|id| {
                    w.conn()
                        .query_row(
                            "SELECT EXISTS (SELECT 1 FROM labels WHERE id = ?1 AND deleted_at IS NULL)",
                            [id],
                            |r| r.get(0),
                        )
                        .unwrap_or(false)
                })
                .collect();
            set_labels_inner(w, &e.ticket_id, &live, undo.map(|(_, id)| id))
        }
        "status" => {
            let status = value
                .as_str()
                .and_then(TicketStatus::parse)
                .ok_or_else(cant)?;
            let current = tickets::get(w.conn(), &e.ticket_id)?;
            let patch = tickets::status_patch(w, &current, status, None, false)?;
            apply_inner(w, &e.ticket_id, patch, undo).map(|_| ())
        }
        "description" => {
            let body = match value.as_str() {
                Some(rev) => revision_body(w.conn(), rev)?,
                None => None,
            };
            let mut patch = Map::new();
            patch.insert(
                "description_json".into(),
                body.map_or(Value::Null, Value::from),
            );
            apply_inner(w, &e.ticket_id, patch, undo).map(|_| ())
        }
        field => {
            let column = column_of(field).ok_or_else(cant)?;
            let mut patch = Map::new();
            patch.insert(column.into(), value.clone());
            apply_inner(w, &e.ticket_id, patch, undo).map(|_| ())
        }
    }
}

/// Undo of one entry of the activity log: every event one change wrote to
/// one ticket. An agent's create is undone by deleting the ticket.
pub fn undo_batch(w: &Writer<'_>, batch_id: &str, ticket_id: &str) -> AppResult<()> {
    let events: Vec<EventRow> = {
        let mut stmt = w.conn().prepare(&format!(
            "SELECT {EVENT_COLS} FROM ticket_event e
             WHERE e.batch_id = ?1 AND e.ticket_id = ?2 AND e.deleted_at IS NULL
             ORDER BY e.at DESC, e.id DESC"
        ))?;
        stmt.query_map([batch_id, ticket_id], map_event)?
            .collect::<rusqlite::Result<_>>()?
    };
    if events.is_empty() {
        return Err(AppError::NotFound("activity".into()));
    }
    if events.iter().any(|e| e.field == "created") {
        if is_ticket_deleted(w.conn(), ticket_id)? {
            return Err(AppError::Conflict("That change was already undone".into()));
        }
        return delete(w, ticket_id);
    }
    let mut undone = 0;
    for e in &events {
        if undoable_field(&e.field) && !is_undone(w.conn(), &e.id)? {
            undo_event(w, &e.id)?;
            undone += 1;
        }
    }
    if undone == 0 {
        return Err(AppError::Conflict("That change was already undone".into()));
    }
    Ok(())
}

fn is_ticket_deleted(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(conn
        .query_row(
            "SELECT deleted_at IS NOT NULL FROM tickets WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(true))
}
