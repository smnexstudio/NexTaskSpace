//! The Calendar: open tasks on their due dates, tasks done in the range,
//! releases, and how each day's Today plan went.

use std::collections::BTreeMap;

use chrono::{NaiveDate, TimeZone};
use rusqlite::Connection;
use rusqlite::types::Value as SqlValue;

use super::query;
use super::today::{add_days, day_start_ms, rank};
use crate::db::settings;
use crate::error::{AppError, AppResult};
use crate::models::{CalendarRelease, CalendarView, PlanDay, TicketSummary};

/// The most days one request may cover (a month view shows at most 42).
const MAX_DAYS: i64 = 100;

/// Checks a YYYY-MM-DD date.
pub fn parse_date(date: &str, what: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| AppError::validation(format!("{what} is a date like 2026-12-31")))
}

/// The local date of a Unix time in milliseconds, as YYYY-MM-DD.
pub fn local_date(ms: i64) -> Option<String> {
    chrono::Local
        .timestamp_millis_opt(ms)
        .earliest()
        .map(|d| d.date_naive().format("%Y-%m-%d").to_string())
}

/// SQL that keeps one project's rows, or those of active projects.
fn scope(project_id: Option<&str>, params: &mut Vec<SqlValue>) -> String {
    match project_id {
        Some(id) => {
            params.push(SqlValue::Text(id.to_string()));
            "AND t.project_id = ?".into()
        }
        None => "AND p.status = 'active'".into(),
    }
}

/// How each day's Today plan went, from `from` to `to`, for the days that
/// had one. A planned task counts as done when it was finished that day.
pub fn plan_days(
    conn: &Connection,
    from: &str,
    to: &str,
    project_id: Option<&str>,
) -> AppResult<Vec<PlanDay>> {
    let mut params = vec![
        SqlValue::Text(from.to_string()),
        SqlValue::Text(to.to_string()),
    ];
    let only = match project_id {
        Some(id) => {
            params.push(SqlValue::Text(id.to_string()));
            "AND t.project_id = ?"
        }
        None => "",
    };
    let sql = format!(
        "SELECT tp.date, t.status, t.done_at FROM today_plan tp
         JOIN tickets t ON t.id = tp.ticket_id JOIN projects p ON p.id = t.project_id
         WHERE tp.date >= ? AND tp.date <= ? AND tp.deleted_at IS NULL
           AND t.deleted_at IS NULL AND p.deleted_at IS NULL {only}
         ORDER BY tp.date"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut days: BTreeMap<String, PlanDay> = BTreeMap::new();
    for (date, status, done_at) in rows {
        let done =
            status == "done" && done_at.and_then(local_date).as_deref() == Some(date.as_str());
        let day = days.entry(date.clone()).or_insert(PlanDay {
            date,
            planned: 0,
            done: 0,
        });
        day.planned += 1;
        day.done += i64::from(done);
    }
    Ok(days.into_values().collect())
}

/// Releases due in the range (not yet shipped) or shipped in it.
fn releases(
    conn: &Connection,
    from: &str,
    to: &str,
    project_id: Option<&str>,
) -> AppResult<Vec<CalendarRelease>> {
    let (Some(start), Some(end)) = (day_start_ms(from), day_start_ms(&add_days(to, 1))) else {
        return Ok(Vec::new());
    };
    let mut params = vec![
        SqlValue::Text(from.to_string()),
        SqlValue::Text(to.to_string()),
        SqlValue::Integer(start),
        SqlValue::Integer(end),
    ];
    let only = scope(project_id, &mut params).replace("t.project_id", "r.project_id");
    let sql = format!(
        "SELECT r.id, r.project_id, p.key, p.color, r.name, r.status, r.due_date, r.shipped_at
         FROM releases r JOIN projects p ON p.id = r.project_id
         WHERE r.deleted_at IS NULL AND p.deleted_at IS NULL
           AND ((r.status != 'shipped' AND r.due_date >= ? AND r.due_date <= ?)
             OR (r.status = 'shipped' AND r.shipped_at >= ? AND r.shipped_at < ?))
           {only}
         ORDER BY r.name"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            let status: crate::models::ReleaseStatus = r.get(5)?;
            let due: Option<String> = r.get(6)?;
            let shipped_at: Option<i64> = r.get(7)?;
            Ok((
                CalendarRelease {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    project_key: r.get(2)?,
                    project_color: r.get(3)?,
                    name: r.get(4)?,
                    status,
                    date: String::new(),
                    shipped: status == crate::models::ReleaseStatus::Shipped,
                },
                due,
                shipped_at,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(mut rel, due, shipped_at)| {
            rel.date = if rel.shipped {
                shipped_at.and_then(local_date)?
            } else {
                due?
            };
            Some(rel)
        })
        .collect())
}

/// Open (not done or cancelled), unparked tasks not in History.
const OPEN: &str =
    "AND t.status NOT IN ('done', 'cancelled') AND t.parked = 0 AND t.archived_at IS NULL";

pub fn view(
    conn: &Connection,
    from: &str,
    to: &str,
    project_id: Option<&str>,
    today: &str,
) -> AppResult<CalendarView> {
    let (f, t) = (parse_date(from, "from")?, parse_date(to, "to")?);
    let days = (t - f).num_days();
    if days < 0 {
        return Err(AppError::validation("The range ends before it starts"));
    }
    if days >= MAX_DAYS {
        return Err(AppError::validation(format!(
            "A calendar range is at most {MAX_DAYS} days"
        )));
    }

    let mut params = Vec::new();
    let only = scope(project_id, &mut params);
    let with = |extra: &[SqlValue]| {
        let mut p = params.clone();
        p.extend_from_slice(extra);
        p
    };

    let due = query::tickets_where(
        conn,
        &format!(
            "{only} {OPEN} AND t.due_date >= ? AND t.due_date <= ? ORDER BY t.due_date, t.position"
        ),
        &with(&[SqlValue::Text(from.into()), SqlValue::Text(to.into())]),
    )?;
    let overdue = query::tickets_where(
        conn,
        &format!(
            "{only} {OPEN} AND t.due_date IS NOT NULL AND t.due_date < ? ORDER BY t.due_date, t.position"
        ),
        &with(&[SqlValue::Text(today.into())]),
    )?;
    let done = match (day_start_ms(from), day_start_ms(&add_days(to, 1))) {
        (Some(start), Some(end)) => query::tickets_where(
            conn,
            &format!(
                "{only} AND t.status = 'done' AND t.done_at >= ? AND t.done_at < ? ORDER BY t.done_at"
            ),
            &with(&[SqlValue::Integer(start), SqlValue::Integer(end)]),
        )?,
        _ => Vec::new(),
    };
    let mut no_date: Vec<TicketSummary> = query::tickets_where(
        conn,
        &format!("{only} {OPEN} AND t.status != 'inbox' AND t.due_date IS NULL"),
        &params,
    )?;
    no_date.sort_by(|a, b| rank(a, b, today));
    let no_date_count = i64::try_from(no_date.len()).unwrap_or(i64::MAX);

    let last_planned = if to < today { to } else { today };
    let plan_days = if from <= last_planned {
        plan_days(conn, from, last_planned, project_id)?
    } else {
        Vec::new()
    };

    Ok(CalendarView {
        from: from.to_string(),
        to: to.to_string(),
        today: today.to_string(),
        due,
        done,
        overdue,
        no_date,
        no_date_count,
        releases: releases(conn, from, to, project_id)?,
        plan_days,
        capacity_minutes: i64::from(settings::load(conn)?.daily_capacity_minutes),
    })
}
