//! Today: up to N focus tasks, a capacity bar, suggestions and the
//! end-of-day rollover of unfinished items.

use std::cmp::Ordering;
use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::{activity, projects, query, tickets};
use crate::db::{SyncTable, Writer, settings};
use crate::error::{AppError, AppResult};
use crate::models::{DueFilter, NextAction, TicketStatus, TicketSummary, TodayView};

const LAST_ROLLOVER_KEY: &str = "last_rollover_date";
/// Today lists this many of the latest agent changes.
const AGENT_ACTIVITY_SHOWN: u32 = 5;

pub(crate) fn add_days(date: &str, days: i64) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.checked_add_signed(chrono::Duration::days(days)))
        .map_or_else(|| date.to_string(), |d| d.format("%Y-%m-%d").to_string())
}

/// Local midnight at the start of a YYYY-MM-DD date, in Unix milliseconds.
pub(crate) fn day_start_ms(date: &str) -> Option<i64> {
    use chrono::TimeZone;
    let midnight = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(0, 0, 0)?;
    chrono::Local
        .from_local_datetime(&midnight)
        .earliest()
        .map(|d| d.timestamp_millis())
}

/// Tickets finished on a local date, whether or not they were in the focus
/// plan: moving a card to Done on the board counts too.
fn done_on(conn: &Connection, date: &str) -> AppResult<i64> {
    let (Some(start), Some(end)) = (day_start_ms(date), day_start_ms(&add_days(date, 1))) else {
        return Ok(0);
    };
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM tickets t JOIN projects p ON p.id = t.project_id
         WHERE t.status = 'done' AND t.done_at >= ?1 AND t.done_at < ?2
           AND t.deleted_at IS NULL AND p.deleted_at IS NULL",
        [start, end],
        |r| r.get(0),
    )?)
}

/// Ticket ids planned for a date, in order.
pub fn plan_ids(conn: &Connection, date: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT tp.ticket_id FROM today_plan tp JOIN tickets t ON t.id = tp.ticket_id
         JOIN projects p ON p.id = t.project_id
         WHERE tp.date = ?1 AND tp.deleted_at IS NULL AND t.deleted_at IS NULL AND p.deleted_at IS NULL
         ORDER BY tp.position, tp.created_at",
    )?;
    let ids = stmt
        .query_map([date], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(ids)
}

fn focus(conn: &Connection, date: &str) -> AppResult<Vec<TicketSummary>> {
    let ids = plan_ids(conn, date)?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(t) = query::get(conn, &id)? {
            out.push(t);
        }
    }
    Ok(out)
}

/// Adds a ticket to a day's focus list. Fails when the list is full.
pub fn plan_add(w: &Writer<'_>, date: &str, ticket_id: &str) -> AppResult<()> {
    if add_to_plan(w, date, ticket_id)? {
        super::ticket_write::today_changed(w, ticket_id, date, true)?;
    }
    Ok(())
}

/// Returns false when the ticket was already on the list.
fn add_to_plan(w: &Writer<'_>, date: &str, ticket_id: &str) -> AppResult<bool> {
    let t = tickets::get(w.conn(), ticket_id)?;
    if t.parked {
        return Err(AppError::validation(format!(
            "{} is parked. Unpark it first.",
            t.key
        )));
    }
    let ids = plan_ids(w.conn(), date)?;
    if ids.iter().any(|i| i == ticket_id) {
        return Ok(false);
    }
    let max = settings::load(w.conn())?.today_focus_max;
    if ids.len() >= max as usize {
        return Err(AppError::Conflict(format!(
            "Today's focus is full ({max} of {max}). Remove one first."
        )));
    }
    let next_pos: f64 = w.conn().query_row(
        "SELECT COALESCE(MAX(position), 0) + 1 FROM today_plan WHERE date = ?1 AND deleted_at IS NULL",
        [date],
        |r| r.get(0),
    )?;
    // The (date, ticket) pair is unique: bring back a removed row instead.
    let old: Option<String> = w
        .conn()
        .query_row(
            "SELECT id FROM today_plan WHERE date = ?1 AND ticket_id = ?2",
            [date, ticket_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = old {
        w.restore_deleted(SyncTable::TodayPlan, &id)?;
        let mut f = Map::new();
        f.insert("position".into(), Value::from(next_pos));
        w.update_silent(SyncTable::TodayPlan, &id, f)?;
    } else {
        let mut f = Map::new();
        f.insert("date".into(), Value::from(date));
        f.insert("ticket_id".into(), Value::from(ticket_id));
        f.insert("position".into(), Value::from(next_pos));
        w.insert(SyncTable::TodayPlan, f)?;
    }
    Ok(true)
}

pub fn plan_remove(w: &Writer<'_>, date: &str, ticket_id: &str) -> AppResult<()> {
    let id: Option<String> = w
        .conn()
        .query_row(
            "SELECT id FROM today_plan WHERE date = ?1 AND ticket_id = ?2 AND deleted_at IS NULL",
            [date, ticket_id],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(id) => {
            w.soft_delete(SyncTable::TodayPlan, &id)?;
            super::ticket_write::today_changed(w, ticket_id, date, false)
        }
        None => Ok(()),
    }
}

pub fn plan_reorder(w: &Writer<'_>, date: &str, ticket_ids: &[String]) -> AppResult<()> {
    for (i, tid) in ticket_ids.iter().enumerate() {
        let id: Option<String> = w
            .conn()
            .query_row(
                "SELECT id FROM today_plan WHERE date = ?1 AND ticket_id = ?2 AND deleted_at IS NULL",
                [date, tid.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = id {
            let mut f = Map::new();
            #[allow(clippy::cast_precision_loss)]
            f.insert("position".into(), Value::from((i + 1) as f64));
            w.update_silent(SyncTable::TodayPlan, &id, f)?;
        }
    }
    Ok(())
}

/// On the first look at a new day, carries unfinished focus items from the
/// most recent earlier plan into today, up to the focus maximum. Runs once
/// per day. Returns how many items were carried over.
pub fn rollover(w: &Writer<'_>, today: &str) -> AppResult<usize> {
    let last = settings::get_raw(w.conn(), LAST_ROLLOVER_KEY)?;
    if last.as_ref().and_then(Value::as_str) == Some(today) {
        return Ok(0);
    }
    let prev: Option<String> = w.conn().query_row(
        "SELECT MAX(date) FROM today_plan WHERE date < ?1 AND deleted_at IS NULL",
        [today],
        |r| r.get(0),
    )?;
    let mut carried = 0;
    if let Some(prev) = prev {
        let max = settings::load(w.conn())?.today_focus_max as usize;
        let existing = plan_ids(w.conn(), today)?;
        let mut room = max.saturating_sub(existing.len());
        for t in focus(w.conn(), &prev)? {
            if room == 0 {
                break;
            }
            if t.status.is_closed() || t.parked || existing.contains(&t.id) {
                continue;
            }
            // Carried over, not a change by anyone: no history event.
            add_to_plan(w, today, &t.id)?;
            room -= 1;
            carried += 1;
        }
    }
    settings::set_raw(w.conn(), LAST_ROLLOVER_KEY, &Value::from(today), w.now())?;
    if carried > 0 {
        log::info!("rolled {carried} unfinished focus item(s) over to {today}");
    }
    Ok(carried)
}

fn status_rank(s: TicketStatus) -> u8 {
    match s {
        TicketStatus::InProgress => 0,
        TicketStatus::Review => 1,
        TicketStatus::Todo => 2,
        TicketStatus::Backlog => 3,
        TicketStatus::Inbox => 4,
        TicketStatus::Done | TicketStatus::Cancelled => 5,
    }
}

/// Suggestion order: overdue, then due within 3 days, then priority, then
/// status (in progress before ready before backlog), then oldest first.
pub fn rank(a: &TicketSummary, b: &TicketSummary, today: &str) -> Ordering {
    let soon = add_days(today, 3);
    let bucket = |t: &TicketSummary| match t.due_date.as_deref() {
        Some(d) if d < today => 0,
        Some(d) if d <= soon.as_str() => 1,
        _ => 2,
    };
    bucket(a)
        .cmp(&bucket(b))
        .then_with(
            || match (bucket(a), a.due_date.as_ref(), b.due_date.as_ref()) {
                (0 | 1, Some(x), Some(y)) => x.cmp(y),
                _ => Ordering::Equal,
            },
        )
        .then_with(|| a.priority.rank().cmp(&b.priority.rank()))
        .then_with(|| status_rank(a.status).cmp(&status_rank(b.status)))
        .then_with(|| a.created_at.cmp(&b.created_at))
}

/// Open, unparked tickets that are overdue or due this week, in active
/// projects or in one project.
pub fn due_count(
    conn: &Connection,
    today: &str,
    due: DueFilter,
    project_id: Option<&str>,
) -> AppResult<i64> {
    let f = crate::models::TicketFilter {
        due: Some(due),
        active_projects_only: Some(project_id.is_none()),
        project_ids: project_id.map(|p| vec![p.to_string()]),
        ..Default::default()
    };
    Ok(i64::try_from(query::list_on(conn, &f, today)?.len()).unwrap_or(i64::MAX))
}

/// Open, unparked tickets in active projects.
fn candidates(conn: &Connection) -> AppResult<Vec<TicketSummary>> {
    query::tickets_where(
        conn,
        "AND p.status = 'active' AND t.parked = 0 AND t.status IN ('backlog', 'todo', 'in_progress', 'review')",
        &[],
    )
}

pub fn view(conn: &Connection, today: &str, now_ms: i64) -> AppResult<TodayView> {
    let s = settings::load(conn)?;
    let focus = focus(conn, today)?;
    let in_focus: Vec<&str> = focus.iter().map(|t| t.id.as_str()).collect();
    let planned: i64 = focus.iter().filter_map(|t| t.estimate_minutes).sum();
    let done_today = done_on(conn, today)?;

    let mut open = candidates(conn)?;
    open.sort_by(|a, b| rank(a, b, today));

    let soon = add_days(today, 3);
    let due: Vec<TicketSummary> = open
        .iter()
        .filter(|t| !in_focus.contains(&t.id.as_str()))
        .filter(|t| t.due_date.as_deref().is_some_and(|d| d <= soon.as_str()))
        .take(8)
        .cloned()
        .collect();
    let suggestions: Vec<TicketSummary> = open
        .iter()
        .filter(|t| !in_focus.contains(&t.id.as_str()))
        .take(10)
        .cloned()
        .collect();

    let stats = projects::list_with_stats(conn, today, now_ms)?;
    let mut first_by_project: HashMap<&str, &TicketSummary> = HashMap::new();
    for t in &open {
        first_by_project.entry(t.project_id.as_str()).or_insert(t);
    }
    let next_actions = stats
        .into_iter()
        .filter(|p| p.project.status == crate::models::ProjectStatus::Active)
        .map(|p| NextAction {
            ticket: first_by_project
                .get(p.project.id.as_str())
                .map(|t| (*t).clone()),
            project: p,
        })
        .collect();

    let inbox = query::tickets_where(
        conn,
        "AND t.status = 'inbox' AND t.parked = 0 ORDER BY t.created_at DESC LIMIT 3",
        &[],
    )?;
    let inbox_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tickets t JOIN projects p ON p.id = t.project_id
         WHERE t.status = 'inbox' AND t.parked = 0 AND t.deleted_at IS NULL AND p.deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;

    Ok(TodayView {
        date: today.to_string(),
        focus_max: s.today_focus_max,
        planned_minutes: planned,
        capacity_minutes: i64::from(s.daily_capacity_minutes),
        done_today,
        in_progress: tickets::in_progress_count(conn)?,
        wip_limit: s.wip_limit,
        active_projects: projects::active_count(conn)?,
        active_project_cap: s.active_project_cap,
        due,
        overdue_count: due_count(conn, today, DueFilter::Overdue, None)?,
        due_week_count: due_count(conn, today, DueFilter::Week, None)?,
        suggestions,
        next_actions,
        inbox,
        inbox_count,
        agent_activity: activity::recent(conn, AGENT_ACTIVITY_SHOWN, true)?,
        focus,
    })
}
