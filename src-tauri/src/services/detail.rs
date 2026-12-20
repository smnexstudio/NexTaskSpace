//! Ticket detail, comments and attachments.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::{labels, tickets};
use crate::db::{SyncTable, Writer};
use crate::error::{AppError, AppResult};
use crate::models::{Attachment, Comment, TicketDetail};

pub fn get_detail(conn: &Connection, id_or_key: &str) -> AppResult<TicketDetail> {
    let ticket = tickets::resolve(conn, id_or_key)?;
    let (description_json, epic_id): (Option<String>, Option<String>) = conn.query_row(
        "SELECT description_json, epic_id FROM tickets WHERE id = ?1",
        [&ticket.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let epic = match epic_id {
        Some(e) => labels::get_epic(conn, &e)?,
        None => None,
    };
    Ok(TicketDetail {
        comments: list_comments(conn, &ticket.id)?,
        attachments: list_attachments(conn, &ticket.id)?,
        description_json,
        epic,
        ticket,
    })
}

fn map_comment(r: &rusqlite::Row<'_>) -> rusqlite::Result<Comment> {
    let author: String = r.get(3)?;
    Ok(Comment {
        id: r.get(0)?,
        ticket_id: r.get(1)?,
        body_json: r.get(2)?,
        is_agent: author != "me",
        author,
        created_at: r.get(4)?,
        edited_at: r.get(5)?,
    })
}

pub fn list_comments(conn: &Connection, ticket_id: &str) -> AppResult<Vec<Comment>> {
    let mut stmt = conn.prepare(
        "SELECT id, ticket_id, body_json, author, created_at, edited_at FROM comments
         WHERE ticket_id = ?1 AND deleted_at IS NULL ORDER BY created_at",
    )?;
    let rows = stmt.query_map([ticket_id], map_comment)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_comment(conn: &Connection, id: &str) -> AppResult<Comment> {
    conn.query_row(
        "SELECT id, ticket_id, body_json, author, created_at, edited_at FROM comments
         WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        map_comment,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("comment".into()))
}

fn validate_body(body: &str) -> AppResult<()> {
    if body.len() > 1_000_000 {
        return Err(AppError::validation("The comment is too long"));
    }
    let v: Value = serde_json::from_str(body)
        .map_err(|_| AppError::validation("The comment is not a valid document"))?;
    if is_empty_doc(&v) {
        return Err(AppError::validation("Write something first"));
    }
    Ok(())
}

/// True for a TipTap document with no text, images or other content.
pub fn is_empty_doc(v: &Value) -> bool {
    fn has_content(v: &Value) -> bool {
        match v.get("type").and_then(Value::as_str) {
            Some("text") => v
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| !t.trim().is_empty()),
            Some("image" | "table" | "horizontalRule" | "codeBlock") => true,
            _ => v
                .get("content")
                .and_then(Value::as_array)
                .is_some_and(|c| c.iter().any(has_content)),
        }
    }
    !has_content(v)
}

/// `author` is "me" or an agent's name.
pub fn add_comment(
    w: &Writer<'_>,
    ticket_id: &str,
    body_json: &str,
    author: &str,
) -> AppResult<Comment> {
    tickets::get(w.conn(), ticket_id)?;
    validate_body(body_json)?;
    let mut f = Map::new();
    f.insert("ticket_id".into(), Value::from(ticket_id));
    f.insert("body_json".into(), Value::from(body_json));
    f.insert("author".into(), Value::from(author));
    let id = w.insert(SyncTable::Comments, f)?;
    super::ticket_write::comment_added(w, ticket_id, &id)?;
    get_comment(w.conn(), &id)
}

pub fn edit_comment(w: &Writer<'_>, id: &str, body_json: &str) -> AppResult<Comment> {
    let c = get_comment(w.conn(), id)?;
    if c.is_agent {
        return Err(AppError::validation("Agent comments can't be edited"));
    }
    validate_body(body_json)?;
    let old = comment_body(w.conn(), id)?;
    let mut f = Map::new();
    f.insert("body_json".into(), Value::from(body_json));
    f.insert("edited_at".into(), Value::from(w.now()));
    w.update(SyncTable::Comments, id, f)?;
    super::ticket_write::comment_edited(w, &c.ticket_id, id, &old, body_json)?;
    get_comment(w.conn(), id)
}

fn comment_body(conn: &Connection, id: &str) -> AppResult<String> {
    Ok(
        conn.query_row("SELECT body_json FROM comments WHERE id = ?1", [id], |r| {
            r.get(0)
        })?,
    )
}

pub fn delete_comment(w: &Writer<'_>, id: &str) -> AppResult<()> {
    let c = get_comment(w.conn(), id)?;
    if c.is_agent {
        return Err(AppError::validation("Agent comments can't be deleted"));
    }
    let body = comment_body(w.conn(), id)?;
    w.soft_delete(SyncTable::Comments, id)?;
    super::ticket_write::comment_deleted(w, &c.ticket_id, id, &body)
}

fn map_attachment(r: &rusqlite::Row<'_>) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: r.get(0)?,
        ticket_id: r.get(1)?,
        sha256: r.get(2)?,
        filename: r.get(3)?,
        mime: r.get(4)?,
        size: r.get(5)?,
        width: r.get(6)?,
        height: r.get(7)?,
        created_at: r.get(8)?,
    })
}

const ATT_COLS: &str = "id, ticket_id, sha256, filename, mime, size, width, height, created_at";

pub fn list_attachments(conn: &Connection, ticket_id: &str) -> AppResult<Vec<Attachment>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {ATT_COLS} FROM attachments WHERE ticket_id = ?1 AND deleted_at IS NULL ORDER BY created_at"
    ))?;
    let rows = stmt.query_map([ticket_id], map_attachment)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_attachment(conn: &Connection, id: &str) -> AppResult<Attachment> {
    conn.query_row(
        &format!("SELECT {ATT_COLS} FROM attachments WHERE id = ?1 AND deleted_at IS NULL"),
        [id],
        map_attachment,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("attachment".into()))
}

pub struct NewAttachment<'a> {
    pub ticket_id: &'a str,
    pub sha256: &'a str,
    pub filename: &'a str,
    pub mime: &'a str,
    pub size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Records an attachment whose bytes are already in the blob store. The same
/// file attached twice to one ticket is recorded once.
pub fn add_attachment(w: &Writer<'_>, a: NewAttachment<'_>) -> AppResult<Attachment> {
    tickets::get(w.conn(), a.ticket_id)?;
    let existing: Option<String> = w
        .conn()
        .query_row(
            "SELECT id FROM attachments WHERE ticket_id = ?1 AND sha256 = ?2 AND deleted_at IS NULL",
            [a.ticket_id, a.sha256],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return get_attachment(w.conn(), &id);
    }
    let name: String = a
        .filename
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .take(120)
        .collect();
    let mut f = Map::new();
    f.insert("ticket_id".into(), Value::from(a.ticket_id));
    f.insert("sha256".into(), Value::from(a.sha256));
    f.insert(
        "filename".into(),
        Value::from(if name.trim().is_empty() {
            "file".to_string()
        } else {
            name
        }),
    );
    f.insert("mime".into(), Value::from(a.mime));
    f.insert("size".into(), Value::from(a.size));
    f.insert("width".into(), a.width.map_or(Value::Null, Value::from));
    f.insert("height".into(), a.height.map_or(Value::Null, Value::from));
    let id = w.insert(SyncTable::Attachments, f)?;
    let att = get_attachment(w.conn(), &id)?;
    super::ticket_write::attachment_changed(w, a.ticket_id, &id, &att.filename, true)?;
    Ok(att)
}

pub fn delete_attachment(w: &Writer<'_>, id: &str) -> AppResult<()> {
    let a = get_attachment(w.conn(), id)?;
    w.soft_delete(SyncTable::Attachments, id)?;
    super::ticket_write::attachment_changed(w, &a.ticket_id, id, &a.filename, false)
}
