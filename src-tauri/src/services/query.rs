//! Shared SELECT helpers for tickets.

use std::collections::HashMap;

use rusqlite::types::{FromSql, FromSqlError, ToSqlOutput, Value as SqlValue};
use rusqlite::{Connection, Row, ToSql};

use crate::error::AppResult;
use crate::models::{
    DueFilter, EpicStatus, Label, NoteKind, Priority, ProjectStatus, ReleaseStatus, TicketFilter,
    TicketStatus, TicketSummary, TicketType,
};

macro_rules! sql_enum {
    ($t:ty) => {
        impl FromSql for $t {
            fn column_result(
                v: rusqlite::types::ValueRef<'_>,
            ) -> rusqlite::types::FromSqlResult<Self> {
                let s = v.as_str()?;
                <$t>::parse(s)
                    .ok_or_else(|| FromSqlError::Other(format!("unknown value {s}").into()))
            }
        }
        impl ToSql for $t {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(ToSqlOutput::from(self.as_str()))
            }
        }
    };
}
sql_enum!(TicketStatus);
sql_enum!(Priority);
sql_enum!(TicketType);
sql_enum!(ProjectStatus);
sql_enum!(EpicStatus);
sql_enum!(ReleaseStatus);
sql_enum!(NoteKind);

pub const TICKET_COLS: &str = "t.id, t.number, t.temp_key, t.project_id, p.key, p.name, p.color, p.status, \
     t.title, t.status, t.priority, t.type, t.estimate_minutes, t.due_date, t.epic_id, \
     t.parked, t.blocked, t.position, t.created_at, t.updated_at, t.done_at, \n     t.release_id, t.cancel_reason, t.archived_at, t.board_column_id, bc.name";

/// Live tickets in live projects, with their custom board column if any.
pub const TICKET_FROM: &str = "FROM tickets t JOIN projects p ON p.id = t.project_id \
     LEFT JOIN board_columns bc ON bc.id = t.board_column_id AND bc.deleted_at IS NULL \
     WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL";

pub fn map_ticket(r: &Row<'_>) -> rusqlite::Result<TicketSummary> {
    let number: Option<i64> = r.get(1)?;
    let temp_key: Option<String> = r.get(2)?;
    let project_key: String = r.get(4)?;
    let key = match (number, temp_key) {
        (Some(n), _) => format!("{project_key}-{n}"),
        (None, Some(t)) => t,
        (None, None) => format!("{project_key}-?"),
    };
    Ok(TicketSummary {
        id: r.get(0)?,
        key,
        number,
        project_id: r.get(3)?,
        project_key,
        project_name: r.get(5)?,
        project_color: r.get(6)?,
        project_status: r.get(7)?,
        title: r.get(8)?,
        status: r.get(9)?,
        priority: r.get(10)?,
        ticket_type: r.get(11)?,
        estimate_minutes: r.get(12)?,
        due_date: r.get(13)?,
        epic_id: r.get(14)?,
        parked: r.get::<_, i64>(15)? != 0,
        blocked: r.get::<_, i64>(16)? != 0,
        position: r.get(17)?,
        created_at: r.get(18)?,
        updated_at: r.get(19)?,
        done_at: r.get(20)?,
        release_id: r.get(21)?,
        cancel_reason: r.get(22)?,
        archived_at: r.get(23)?,
        board_column_id: r.get(24)?,
        board_column: r.get(25)?,
        labels: Vec::new(),
    })
}

/// Runs a ticket query (`extra` is appended after TICKET_FROM) and fills labels.
pub fn tickets_where(
    conn: &Connection,
    extra: &str,
    params: &[SqlValue],
) -> AppResult<Vec<TicketSummary>> {
    let sql = format!("SELECT {TICKET_COLS} {TICKET_FROM} {extra}");
    let mut stmt = conn.prepare(&sql)?;
    let mut out = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), map_ticket)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    fill_labels(conn, &mut out)?;
    Ok(out)
}

pub fn fill_labels(conn: &Connection, tickets: &mut [TicketSummary]) -> AppResult<()> {
    if tickets.is_empty() {
        return Ok(());
    }
    let mut by_ticket: HashMap<String, Vec<Label>> = HashMap::new();
    for chunk in tickets.chunks(500) {
        let marks = vec!["?"; chunk.len()].join(",");
        let sql = format!(
            "SELECT tl.ticket_id, l.id, l.project_id, l.name, l.color FROM ticket_labels tl \
             JOIN labels l ON l.id = tl.label_id \
             WHERE tl.deleted_at IS NULL AND l.deleted_at IS NULL AND tl.ticket_id IN ({marks}) \
             ORDER BY l.name"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(
            rusqlite::params_from_iter(chunk.iter().map(|t| t.id.as_str())),
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Label {
                        id: r.get(1)?,
                        project_id: r.get(2)?,
                        name: r.get(3)?,
                        color: r.get(4)?,
                    },
                ))
            },
        )?;
        for row in rows {
            let (tid, label) = row?;
            by_ticket.entry(tid).or_default().push(label);
        }
    }
    for t in tickets.iter_mut() {
        if let Some(labels) = by_ticket.remove(&t.id) {
            t.labels = labels;
        }
    }
    Ok(())
}

fn push_in(
    clauses: &mut Vec<String>,
    params: &mut Vec<SqlValue>,
    column: &str,
    values: Vec<String>,
) {
    if values.is_empty() {
        return;
    }
    let marks = vec!["?"; values.len()].join(",");
    clauses.push(format!("{column} IN ({marks})"));
    params.extend(values.into_iter().map(SqlValue::Text));
}

/// Tickets matching a filter, ordered for boards (status column, position).
pub fn list(conn: &Connection, f: &TicketFilter) -> AppResult<Vec<TicketSummary>> {
    list_on(conn, f, &super::local_today())
}

/// Last day (Sunday) of the week holding `today`.
pub fn week_end(today: &str) -> String {
    super::today::add_days(&super::overview::week_start(today), 6)
}

/// [`list`] with "today" given, for due-date filters.
pub fn list_on(conn: &Connection, f: &TicketFilter, today: &str) -> AppResult<Vec<TicketSummary>> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();

    clauses.push(if f.parked.unwrap_or(false) {
        "t.parked = 1".into()
    } else {
        "t.parked = 0".into()
    });
    if f.active_projects_only.unwrap_or(false) {
        clauses.push("p.status = 'active'".into());
    }
    if let Some(ids) = &f.project_ids {
        push_in(&mut clauses, &mut params, "t.project_id", ids.clone());
    }
    if let Some(s) = &f.statuses {
        let v = s.iter().map(|x| x.as_str().to_string()).collect();
        push_in(&mut clauses, &mut params, "t.status", v);
    }
    if let Some(p) = &f.priorities {
        let v = p.iter().map(|x| x.as_str().to_string()).collect();
        push_in(&mut clauses, &mut params, "t.priority", v);
    }
    if let Some(t) = &f.types {
        let v = t.iter().map(|x| x.as_str().to_string()).collect();
        push_in(&mut clauses, &mut params, "t.type", v);
    }
    if let Some(e) = f.epic_ids.as_ref().filter(|e| !e.is_empty()) {
        push_in(&mut clauses, &mut params, "t.epic_id", e.clone());
    }
    if let Some(r) = f.release_ids.as_ref().filter(|r| !r.is_empty()) {
        push_in(&mut clauses, &mut params, "t.release_id", r.clone());
    }
    clauses.push(if f.archived.unwrap_or(false) {
        "t.archived_at IS NOT NULL".into()
    } else {
        "t.archived_at IS NULL".into()
    });
    if let Some(labels) = f.label_ids.as_ref().filter(|l| !l.is_empty()) {
        let marks = vec!["?"; labels.len()].join(",");
        clauses.push(format!(
            "EXISTS (SELECT 1 FROM ticket_labels tl WHERE tl.ticket_id = t.id \
             AND tl.deleted_at IS NULL AND tl.label_id IN ({marks}))"
        ));
        params.extend(labels.iter().map(|l| SqlValue::Text(l.clone())));
    }
    if let Some(since) = f.done_since {
        clauses.push("(t.status NOT IN ('done', 'cancelled') OR t.done_at >= ?)".into());
        params.push(SqlValue::Integer(since));
    }
    if let Some(text) = f.text.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let like = format!("%{}%", escape_like(text));
        clauses.push(
            "(t.title LIKE ? ESCAPE '\\' OR (p.key || '-' || t.number) LIKE ? ESCAPE '\\')".into(),
        );
        params.push(SqlValue::Text(like.clone()));
        params.push(SqlValue::Text(like));
    }
    match f.due {
        Some(DueFilter::Overdue) => {
            clauses.push(
                "t.due_date IS NOT NULL AND t.due_date < ? AND t.status NOT IN ('done', 'cancelled')"
                    .into(),
            );
            params.push(SqlValue::Text(today.to_string()));
        }
        Some(DueFilter::Week) => {
            clauses.push(
                "t.due_date >= ? AND t.due_date <= ? AND t.status NOT IN ('done', 'cancelled')"
                    .into(),
            );
            params.push(SqlValue::Text(today.to_string()));
            params.push(SqlValue::Text(week_end(today)));
        }
        Some(DueFilter::HasDate) => clauses.push("t.due_date IS NOT NULL".into()),
        Some(DueFilter::NoDate) => clauses.push("t.due_date IS NULL".into()),
        None => {}
    }
    if let Some(from) = f.due_from.as_deref().filter(|d| !d.is_empty()) {
        clauses.push("t.due_date >= ?".into());
        params.push(SqlValue::Text(from.to_string()));
    }
    if let Some(to) = f.due_to.as_deref().filter(|d| !d.is_empty()) {
        clauses.push("t.due_date IS NOT NULL AND t.due_date <= ?".into());
        params.push(SqlValue::Text(to.to_string()));
    }
    let limit = f.limit.unwrap_or(2000).min(5000);
    let extra = format!(
        "AND {} ORDER BY t.position, t.created_at LIMIT {limit}",
        clauses.join(" AND ")
    );
    tickets_where(conn, &extra, &params)
}

pub fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<TicketSummary>> {
    Ok(
        tickets_where(conn, "AND t.id = ?", &[SqlValue::Text(id.to_string())])?
            .into_iter()
            .next(),
    )
}

/// Finds a live ticket by display key such as `PG-45` (case-insensitive).
pub fn get_by_key(conn: &Connection, key: &str) -> AppResult<Option<TicketSummary>> {
    let key = key.trim().to_ascii_uppercase();
    let Some((pk, n)) = key.rsplit_once('-') else {
        return Ok(None);
    };
    let Ok(n) = n.parse::<i64>() else {
        return Ok(None);
    };
    Ok(tickets_where(
        conn,
        "AND p.key = ? AND t.number = ?",
        &[SqlValue::Text(pk.to_string()), SqlValue::Integer(n)],
    )?
    .into_iter()
    .next())
}
