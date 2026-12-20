//! History: closed tickets (Done or Cancelled) leave the board when their
//! week ends. Each Monday the weekly close moves the previous weeks' closed
//! tickets here; the person can also close the current week early.

use rusqlite::Connection;
use rusqlite::types::Value as SqlValue;
use serde_json::{Map, Value};

use super::{overview, query, today};
use crate::db::Writer;
use crate::error::AppResult;
use crate::models::{MoveTicket, TicketStatus, TicketSummary};

fn closed_ids(conn: &Connection, before: Option<i64>) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM tickets
         WHERE status IN ('done', 'cancelled') AND archived_at IS NULL AND deleted_at IS NULL
           AND (?1 IS NULL OR COALESCE(done_at, updated_at) < ?1)",
    )?;
    let rows = stmt.query_map([before], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn archive(w: &Writer<'_>, ids: &[String]) -> AppResult<usize> {
    for id in ids {
        let mut f = Map::new();
        f.insert("archived_at".into(), Value::from(w.now()));
        super::ticket_write::apply(w, id, f)?;
    }
    Ok(ids.len())
}

/// Start of the week holding `date` (Monday, local midnight), in Unix ms.
pub fn week_start_ms(date: &str) -> i64 {
    today::day_start_ms(&overview::week_start(date)).unwrap_or(0)
}

/// The weekly close: moves tickets closed before this week to History.
/// Safe to run any number of times.
pub fn weekly_close(w: &Writer<'_>, date: &str) -> AppResult<usize> {
    let ids = closed_ids(w.conn(), Some(week_start_ms(date)))?;
    let n = archive(w, &ids)?;
    if n > 0 {
        log::info!("weekly close moved {n} ticket(s) to History");
    }
    Ok(n)
}

/// "Close this week now": moves every closed ticket to History.
pub fn close_now(w: &Writer<'_>) -> AppResult<usize> {
    let ids = closed_ids(w.conn(), None)?;
    archive(w, &ids)
}

/// Moves one closed ticket to History now. Open tickets are refused:
/// History holds only Done and Cancelled work.
pub fn archive_one(w: &Writer<'_>, id: &str) -> AppResult<TicketSummary> {
    let t = super::tickets::get(w.conn(), id)?;
    if !t.status.is_closed() {
        return Err(crate::error::AppError::Conflict(format!(
            "{} is still open. Only Done or Cancelled tasks go to History.",
            t.key
        )));
    }
    if t.archived_at.is_none() {
        archive(w, std::slice::from_ref(&t.id))?;
    }
    super::tickets::get(w.conn(), id)
}

/// Tickets in History, newest first.
pub fn list(conn: &Connection, project_id: Option<&str>) -> AppResult<Vec<TicketSummary>> {
    match project_id {
        Some(p) => query::tickets_where(
            conn,
            "AND t.archived_at IS NOT NULL AND t.project_id = ? ORDER BY t.done_at DESC, t.updated_at DESC",
            &[SqlValue::Text(p.to_string())],
        ),
        None => query::tickets_where(
            conn,
            "AND t.archived_at IS NOT NULL ORDER BY t.done_at DESC, t.updated_at DESC",
            &[],
        ),
    }
}

/// Takes a ticket out of History and back to the Backlog.
pub fn reopen(w: &Writer<'_>, id: &str) -> AppResult<TicketSummary> {
    super::tickets::move_ticket(
        w,
        MoveTicket {
            id: id.to_string(),
            status: TicketStatus::Backlog,
            position: None,
            confirm_over_wip: None,
            reason: None,
            board_column_id: None,
        },
    )
}

/// One week of History (`week` is any date in it, YYYY-MM-DD) as Markdown:
/// done tickets, then cancelled ones with their reasons.
pub fn week_markdown(conn: &Connection, week: &str) -> AppResult<String> {
    let monday = overview::week_start(week);
    let start = week_start_ms(&monday);
    let end = today::day_start_ms(&today::add_days(&monday, 7)).unwrap_or(i64::MAX);
    let tickets: Vec<TicketSummary> = list(conn, None)?
        .into_iter()
        .filter(|t| t.done_at.is_some_and(|d| d >= start && d < end))
        .collect();
    let mut lines = vec![format!("# Week of {monday}")];
    for (status, heading) in [
        (TicketStatus::Done, "Done"),
        (TicketStatus::Cancelled, "Cancelled"),
    ] {
        let group: Vec<_> = tickets.iter().filter(|t| t.status == status).collect();
        if group.is_empty() {
            continue;
        }
        lines.push(String::new());
        lines.push(format!("## {heading} ({})", group.len()));
        lines.push(String::new());
        for t in group {
            let reason = t
                .cancel_reason
                .as_ref()
                .map(|r| format!(": {r}"))
                .unwrap_or_default();
            lines.push(format!(
                "- {} {} ({}){reason}",
                t.key, t.title, t.project_name
            ));
        }
    }
    if tickets.is_empty() {
        lines.push(String::new());
        lines.push("Nothing was closed this week.".into());
    }
    lines.push(String::new());
    Ok(lines.join("\n"))
}
