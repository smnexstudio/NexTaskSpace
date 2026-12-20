//! The project Overview page: status counts, the next action, epic
//! progress and recent activity, in one read.

use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use rusqlite::types::Value as SqlValue;

use super::{activity, labels, projects, query, releases, tickets, today};
use crate::db::settings;
use crate::error::AppResult;
use crate::models::{DueFilter, ProjectOverview};

/// Monday of the week holding `date` (YYYY-MM-DD).
pub fn week_start(date: &str) -> String {
    NaiveDate::parse_from_str(date, "%Y-%m-%d").map_or_else(
        |_| date.to_string(),
        |d| {
            let back = i64::from(d.weekday().num_days_from_monday());
            today::add_days(date, -back)
        },
    )
}

pub fn project_overview(
    conn: &Connection,
    project_id: &str,
    date: &str,
) -> AppResult<ProjectOverview> {
    projects::get(conn, project_id)?;
    let s = settings::load(conn)?;
    let count = |extra: &str| -> AppResult<i64> {
        Ok(conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM tickets WHERE project_id = ?1 AND deleted_at IS NULL AND parked = 0 {extra}"
            ),
            [project_id],
            |r| r.get(0),
        )?)
    };
    let in_progress = count("AND status = 'in_progress'")?;
    let ready = count("AND status = 'todo'")?;
    let ready_minutes: i64 = conn.query_row(
        "SELECT COALESCE(SUM(estimate_minutes), 0) FROM tickets
         WHERE project_id = ?1 AND deleted_at IS NULL AND parked = 0 AND status = 'todo'",
        [project_id],
        |r| r.get(0),
    )?;
    let open = "AND status IN ('backlog', 'todo', 'in_progress', 'review')";
    let blocked = count(&format!("AND blocked = 1 {open}"))?;
    let since = today::day_start_ms(&week_start(date)).unwrap_or(0);
    let done_this_week: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tickets WHERE project_id = ?1 AND deleted_at IS NULL
         AND status = 'done' AND done_at >= ?2",
        rusqlite::params![project_id, since],
        |r| r.get(0),
    )?;

    let mut open_tickets = query::tickets_where(
        conn,
        "AND t.project_id = ? AND t.parked = 0 AND t.status IN ('backlog', 'todo', 'in_progress', 'review')",
        &[SqlValue::Text(project_id.to_string())],
    )?;
    let blocked_example = open_tickets
        .iter()
        .find(|t| t.blocked)
        .map(|t| t.key.clone());
    open_tickets.retain(|t| !t.blocked);
    open_tickets.sort_by(|a, b| today::rank(a, b, date));

    Ok(ProjectOverview {
        in_progress,
        global_in_progress: tickets::in_progress_count(conn)?,
        wip_limit: s.wip_limit,
        ready,
        ready_minutes,
        blocked,
        blocked_example,
        done_this_week,
        overdue: today::due_count(conn, date, DueFilter::Overdue, Some(project_id))?,
        due_this_week: today::due_count(conn, date, DueFilter::Week, Some(project_id))?,
        next_action: open_tickets.into_iter().next(),
        epics: labels::epics_with_stats(conn, project_id)?,
        next_release: releases::next(conn, project_id)?,
        activity: activity::for_project(conn, project_id, 8)?,
    })
}
