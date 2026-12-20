//! Tickets: key allocation, WIP limit, moves and edits.

use rusqlite::Connection;
use serde_json::{Map, Value};

use super::{projects, query, releases, ticket_write};
use crate::db::{SyncTable, Writer, settings};
use crate::error::{AppError, AppResult};
use crate::models::{
    MoveTicket, NewTicket, Priority, ProjectStatus, TicketPatch, TicketStatus, TicketSummary,
    TicketType,
};

const POSITION_STEP: f64 = 1024.0;
const MAX_ESTIMATE_MINUTES: i64 = 100 * 60;

fn validate_title(t: &str) -> AppResult<String> {
    let t = t.trim();
    if t.is_empty() {
        return Err(AppError::validation("A task needs a title"));
    }
    if t.chars().count() > 200 {
        return Err(AppError::validation("Titles can be at most 200 characters"));
    }
    Ok(t.to_string())
}

fn validate_estimate(m: Option<i64>) -> AppResult<Option<i64>> {
    match m {
        Some(v) if !(0..=MAX_ESTIMATE_MINUTES).contains(&v) => Err(AppError::validation(
            "Estimates must be between 0 and 100 hours",
        )),
        other => Ok(other),
    }
}

pub fn validate_date(d: Option<String>) -> AppResult<Option<String>> {
    match d.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        // Stored as YYYY-MM-DD, since dates are compared as text: 2026-1-5
        // becomes 2026-01-05.
        Some(s) => chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d")
            .map(|d| Some(d.format("%Y-%m-%d").to_string()))
            .map_err(|_| AppError::validation("Dates must look like 2026-12-31")),
    }
}

fn validate_description(d: Option<String>) -> AppResult<Option<String>> {
    match d {
        Some(s) if s.len() > 2_000_000 => Err(AppError::validation("The description is too long")),
        Some(s) => {
            serde_json::from_str::<Value>(&s)
                .map_err(|_| AppError::validation("The description is not a valid document"))?;
            Ok(Some(s))
        }
        None => Ok(None),
    }
}

/// A live ticket, or NotFound.
pub fn get(conn: &Connection, id: &str) -> AppResult<TicketSummary> {
    query::get(conn, id)?.ok_or_else(|| AppError::NotFound("task".into()))
}

/// Resolves a ticket id or display key (PG-45).
pub fn resolve(conn: &Connection, id_or_key: &str) -> AppResult<TicketSummary> {
    if let Some(t) = query::get_by_key(conn, id_or_key)? {
        return Ok(t);
    }
    get(conn, id_or_key)
}

/// Takes the project's next ticket number. Runs inside the caller's write
/// transaction, so two creates can never get the same number, and the
/// counter only goes up, so a number is never reused.
pub fn allocate_number(w: &Writer<'_>, project_id: &str) -> AppResult<i64> {
    let project = projects::get(w.conn(), project_id)?;
    if project.status == ProjectStatus::Archived {
        return Err(AppError::validation(format!(
            "{} is archived. Restore it before adding tasks.",
            project.name
        )));
    }
    let n = project.next_number;
    let mut patch = Map::new();
    patch.insert("next_number".into(), Value::from(n + 1));
    w.update_silent(SyncTable::Projects, project_id, patch)?;
    Ok(n)
}

fn end_position(conn: &Connection, status: TicketStatus) -> AppResult<f64> {
    let max: Option<f64> = conn.query_row(
        "SELECT MAX(position) FROM tickets WHERE status = ?1 AND deleted_at IS NULL",
        [status.as_str()],
        |r| r.get(0),
    )?;
    Ok(max.unwrap_or(0.0) + POSITION_STEP)
}

pub fn in_progress_count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM tickets t JOIN projects p ON p.id = t.project_id
         WHERE t.status = 'in_progress' AND t.parked = 0
           AND t.deleted_at IS NULL AND p.deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

fn check_epic(conn: &Connection, epic_id: &str, project_id: &str) -> AppResult<()> {
    let ok: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM epics WHERE id = ?1 AND project_id = ?2 AND deleted_at IS NULL)",
        [epic_id, project_id],
        |r| r.get(0),
    )?;
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("That epic belongs to another project"))
    }
}

pub fn create(w: &Writer<'_>, input: NewTicket) -> AppResult<TicketSummary> {
    let title = validate_title(&input.title)?;
    let estimate = validate_estimate(input.estimate_minutes)?;
    let due = validate_date(input.due_date)?;
    let description = validate_description(input.description_json)?;
    let status = input.status.unwrap_or(TicketStatus::Backlog);
    if let Some(e) = &input.epic_id {
        check_epic(w.conn(), e, &input.project_id)?;
    }
    let column = input.board_column_id.filter(|c| !c.trim().is_empty());
    if let Some(c) = &column {
        super::board_columns::check(w.conn(), c, &input.project_id, status)?;
    }
    if status == TicketStatus::InProgress {
        check_wip(w.conn(), false)?;
    }
    let number = allocate_number(w, &input.project_id)?;
    let now = w.now();
    let mut f = Map::new();
    f.insert("project_id".into(), Value::from(input.project_id.as_str()));
    f.insert("number".into(), Value::from(number));
    f.insert("title".into(), Value::from(title));
    f.insert(
        "description_json".into(),
        description.map_or(Value::Null, Value::from),
    );
    f.insert("status".into(), Value::from(status.as_str()));
    f.insert(
        "priority".into(),
        Value::from(input.priority.unwrap_or(Priority::Medium).as_str()),
    );
    f.insert(
        "type".into(),
        Value::from(input.ticket_type.unwrap_or(TicketType::Task).as_str()),
    );
    f.insert(
        "estimate_minutes".into(),
        estimate.map_or(Value::Null, Value::from),
    );
    f.insert("due_date".into(), due.map_or(Value::Null, Value::from));
    f.insert(
        "epic_id".into(),
        input.epic_id.map_or(Value::Null, Value::from),
    );
    f.insert("parked".into(), Value::from(false));
    f.insert("blocked".into(), Value::from(false));
    f.insert(
        "position".into(),
        Value::from(end_position(w.conn(), status)?),
    );
    if status.is_closed() {
        f.insert("done_at".into(), Value::from(now));
    }
    if let Some(c) = column {
        f.insert("board_column_id".into(), Value::from(c));
    }
    let id = ticket_write::create(w, f)?;
    if let Some(label_ids) = input.label_ids {
        super::labels::check_labels(w.conn(), &input.project_id, &label_ids)?;
        ticket_write::set_labels(w, &id, &label_ids)?;
    }
    get(w.conn(), &id)
}

pub fn update(w: &Writer<'_>, id: &str, p: TicketPatch) -> AppResult<TicketSummary> {
    let current = get(w.conn(), id)?;
    let mut f = Map::new();
    if let Some(t) = p.title {
        f.insert("title".into(), Value::from(validate_title(&t)?));
    }
    if let Some(d) = p.description_json {
        f.insert(
            "description_json".into(),
            validate_description(d)?.map_or(Value::Null, Value::from),
        );
    }
    if let Some(pr) = p.priority {
        f.insert("priority".into(), Value::from(pr.as_str()));
    }
    if let Some(t) = p.ticket_type {
        f.insert("type".into(), Value::from(t.as_str()));
    }
    if let Some(e) = p.estimate_minutes {
        f.insert(
            "estimate_minutes".into(),
            validate_estimate(e)?.map_or(Value::Null, Value::from),
        );
    }
    if let Some(d) = p.due_date {
        f.insert(
            "due_date".into(),
            validate_date(d)?.map_or(Value::Null, Value::from),
        );
    }
    let epic_given = p.epic_id.is_some();
    let release_given = p.release_id.is_some();
    let target_project = p
        .project_id
        .clone()
        .filter(|pid| pid != &current.project_id);
    if let Some(e) = p.epic_id {
        if let Some(eid) = &e {
            check_epic(
                w.conn(),
                eid,
                target_project.as_deref().unwrap_or(&current.project_id),
            )?;
        }
        f.insert("epic_id".into(), e.map_or(Value::Null, Value::from));
    }
    if let Some(r) = p.release_id {
        if let Some(rid) = &r {
            releases::check_for_project(
                w.conn(),
                rid,
                target_project.as_deref().unwrap_or(&current.project_id),
            )?;
        }
        f.insert("release_id".into(), r.map_or(Value::Null, Value::from));
    }
    if let Some(parked) = p.parked {
        f.insert("parked".into(), Value::from(parked));
        // Unparking into a full WIP column is still allowed: parked tickets
        // keep their status, and the limit applies to new moves.
    }
    if let Some(b) = p.blocked {
        f.insert("blocked".into(), Value::from(b));
    }
    if let Some(r) = p.cancel_reason {
        if current.status != TicketStatus::Cancelled {
            return Err(AppError::validation(
                "Only a cancelled task has a cancel reason",
            ));
        }
        f.insert(
            "cancel_reason".into(),
            validate_reason(r)?.map_or(Value::Null, Value::from),
        );
    }
    if !f.is_empty() {
        ticket_write::apply(w, id, f)?;
    }
    if let Some(pid) = target_project {
        let number = allocate_number(w, &pid)?;
        let mut mv = Map::new();
        mv.insert("project_id".into(), Value::from(pid.as_str()));
        mv.insert("number".into(), Value::from(number));
        mv.insert("temp_key".into(), Value::Null);
        // Epics belong to one project.
        if !epic_given {
            mv.insert("epic_id".into(), Value::Null);
        }
        if !release_given {
            mv.insert("release_id".into(), Value::Null);
        }
        // Board columns belong to one project too.
        mv.insert("board_column_id".into(), Value::Null);
        ticket_write::apply(w, id, mv)?;
        super::labels::carry_to_project(w, id, &pid)?;
    }
    get(w.conn(), id)
}

pub fn check_wip(conn: &Connection, confirmed: bool) -> AppResult<()> {
    let limit = i64::from(settings::load(conn)?.wip_limit);
    let current = in_progress_count(conn)?;
    if current >= limit && !confirmed {
        return Err(AppError::WipLimit { current, limit });
    }
    Ok(())
}

/// Changes status (and board position). Moving a ticket into In progress
/// when the WIP limit is reached fails with `WipLimit` unless the person
/// confirmed; agents can never confirm.
pub fn move_ticket(w: &Writer<'_>, m: MoveTicket) -> AppResult<TicketSummary> {
    let current = get(w.conn(), &m.id)?;
    let mut f = status_patch(
        w,
        &current,
        m.status,
        m.reason,
        m.confirm_over_wip.unwrap_or(false),
    )?;
    if let Some(p) = m.position.filter(|p| p.is_finite()) {
        f.insert("position".into(), Value::from(p));
    }
    match m.board_column_id.as_deref().map(str::trim) {
        None => {}
        Some("") => {
            f.insert("board_column_id".into(), Value::Null);
        }
        Some(c) => {
            super::board_columns::check(w.conn(), c, &current.project_id, m.status)?;
            f.insert("board_column_id".into(), Value::from(c));
        }
    }
    ticket_write::apply(w, &m.id, f)?;
    get(w.conn(), &m.id)
}

/// The fields a status change writes: status, board position, when it
/// closed, History and the cancel reason. Checks the WIP limit when the
/// ticket enters In progress.
pub fn status_patch(
    w: &Writer<'_>,
    current: &TicketSummary,
    status: TicketStatus,
    reason: Option<String>,
    confirm_over_wip: bool,
) -> AppResult<Map<String, Value>> {
    if status == TicketStatus::InProgress && current.status != TicketStatus::InProgress {
        check_wip(w.conn(), confirm_over_wip)?;
    }
    let position = if status == current.status {
        current.position
    } else {
        end_position(w.conn(), status)?
    };
    let mut f = Map::new();
    f.insert("status".into(), Value::from(status.as_str()));
    f.insert("position".into(), Value::from(position));
    if status != current.status {
        // A custom column belongs to one stage; a new status starts in the
        // stage's own column.
        f.insert("board_column_id".into(), Value::Null);
    }
    if status.is_closed() {
        if status != current.status {
            f.insert("done_at".into(), Value::from(w.now()));
        }
    } else {
        // Reopened: it is no longer closed, so not in History either.
        f.insert("done_at".into(), Value::Null);
        f.insert("archived_at".into(), Value::Null);
    }
    if status == TicketStatus::Cancelled {
        let reason = validate_reason(reason)?;
        if reason.is_some() || current.status != TicketStatus::Cancelled {
            f.insert(
                "cancel_reason".into(),
                reason.map_or(Value::Null, Value::from),
            );
        }
    } else {
        f.insert("cancel_reason".into(), Value::Null);
    }
    Ok(f)
}

/// A cancel reason, trimmed: blank means none, and it can be up to 200
/// characters.
fn validate_reason(reason: Option<String>) -> AppResult<Option<String>> {
    let reason = reason
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty());
    if reason.as_ref().is_some_and(|r| r.chars().count() > 200) {
        return Err(AppError::validation(
            "Keep the reason to 200 characters or fewer",
        ));
    }
    Ok(reason)
}

pub fn delete(w: &Writer<'_>, id: &str) -> AppResult<()> {
    get(w.conn(), id)?;
    ticket_write::delete(w, id)
}

/// Search for the command palette: an exact key first, then title matches.
pub fn search(conn: &Connection, text: &str, limit: u32) -> AppResult<Vec<TicketSummary>> {
    let text = text.trim();
    let mut out = Vec::new();
    if let Some(t) = query::get_by_key(conn, text)? {
        out.push(t);
    }
    let like = format!("%{}%", query::escape_like(text));
    let more = query::tickets_where(
        conn,
        "AND (t.title LIKE ?1 ESCAPE '\\' OR (p.key || '-' || t.number) LIKE ?1 ESCAPE '\\') \
         ORDER BY CASE WHEN t.status IN ('done', 'cancelled') THEN 1 ELSE 0 END, t.updated_at DESC LIMIT ?2",
        &[
            rusqlite::types::Value::Text(like),
            rusqlite::types::Value::Integer(i64::from(limit)),
        ],
    )?;
    for t in more {
        if !out.iter().any(|o: &TicketSummary| o.id == t.id) {
            out.push(t);
        }
    }
    out.truncate(limit as usize);
    Ok(out)
}
