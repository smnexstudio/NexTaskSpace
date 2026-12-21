//! Reports: what got done week by week, how the Today plan went, where the
//! time went and what has been open too long. Worked out from the tickets
//! and the plan, so there is nothing extra to store or sync.

use std::collections::HashMap;

use rusqlite::Connection;
use rusqlite::types::Value as SqlValue;

use super::calendar::{local_date, plan_days};
use super::overview::week_start;
use super::query;
use super::today::{add_days, day_start_ms};
use crate::error::{AppError, AppResult};
use crate::models::{ReportShare, ReportView, ReportWeek, TicketType};

/// Open tasks older than this many days count as old.
const OLD_DAYS: i64 = 90;
/// The plan hit rate looks back this many days, today included.
const PLAN_DAYS: i64 = 28;

/// One ticket, with what the reports need.
struct Row {
    project_id: String,
    project_name: String,
    project_color: String,
    ticket_type: TicketType,
    epic_id: Option<String>,
    epic_title: Option<String>,
    epic_color: Option<String>,
    estimate: i64,
    due_date: Option<String>,
    status: String,
    parked: bool,
    created_at: i64,
    done_at: Option<i64>,
}

fn rows(conn: &Connection, project_id: Option<&str>) -> AppResult<Vec<Row>> {
    let mut params = Vec::new();
    let only = match project_id {
        Some(id) => {
            params.push(SqlValue::Text(id.to_string()));
            "AND t.project_id = ?"
        }
        None => "",
    };
    let sql = format!(
        "SELECT t.project_id, p.name, p.color, t.type, t.epic_id, e.title, e.color,
                t.estimate_minutes, t.due_date, t.status, t.parked, t.created_at, t.done_at
         FROM tickets t JOIN projects p ON p.id = t.project_id
         LEFT JOIN epics e ON e.id = t.epic_id AND e.deleted_at IS NULL
         WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL {only}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let out = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok(Row {
                project_id: r.get(0)?,
                project_name: r.get(1)?,
                project_color: r.get(2)?,
                ticket_type: r.get(3)?,
                epic_id: r.get(4)?,
                epic_title: r.get(5)?,
                epic_color: r.get(6)?,
                estimate: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                due_date: r.get(8)?,
                status: r.get(9)?,
                parked: r.get::<_, i64>(10)? != 0,
                created_at: r.get(11)?,
                done_at: r.get(12)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(out)
}

fn is_open(status: &str) -> bool {
    !matches!(status, "done" | "cancelled" | "inbox")
}

/// Adds a done task to its slice, keyed by id.
fn add_share(
    shares: &mut HashMap<String, ReportShare>,
    id: &str,
    name: &str,
    color: Option<&str>,
    minutes: i64,
) {
    let s = shares.entry(id.to_string()).or_insert_with(|| ReportShare {
        id: id.to_string(),
        name: name.to_string(),
        color: color.map(str::to_string),
        tasks: 0,
        minutes: 0,
    });
    s.tasks += 1;
    s.minutes += minutes;
}

/// Most time first, then most tasks, then by name.
fn sorted(shares: HashMap<String, ReportShare>) -> Vec<ReportShare> {
    let mut v: Vec<ReportShare> = shares.into_values().collect();
    v.sort_by(|a, b| {
        b.minutes
            .cmp(&a.minutes)
            .then(b.tasks.cmp(&a.tasks))
            .then(a.name.cmp(&b.name))
    });
    v
}

pub fn view(
    conn: &Connection,
    weeks: u32,
    project_id: Option<&str>,
    today: &str,
    now_ms: i64,
) -> AppResult<ReportView> {
    if !(1..=104).contains(&weeks) {
        return Err(AppError::validation("A report covers 1 to 104 weeks"));
    }
    let this_week = week_start(today);
    let first = add_days(&this_week, -7 * (i64::from(weeks) - 1));
    let starts: Vec<String> = (0..i64::from(weeks))
        .map(|i| add_days(&first, 7 * i))
        .collect();
    // Week i runs from bounds[i] to bounds[i + 1], in local time.
    let bounds: Vec<i64> = starts
        .iter()
        .chain(std::iter::once(&add_days(&this_week, 7)))
        .map(|d| day_start_ms(d).unwrap_or(0))
        .collect();
    let week_of = |ms: i64| -> Option<usize> {
        (0..starts.len()).find(|&i| ms >= bounds[i] && ms < bounds[i + 1])
    };

    let all = rows(conn, project_id)?;
    let mut out: Vec<ReportWeek> = starts
        .iter()
        .map(|s| ReportWeek {
            start: s.clone(),
            created: 0,
            done: 0,
            done_with_due: 0,
            done_on_time: 0,
            planned: 0,
            planned_done: 0,
            open_at_end: 0,
        })
        .collect();
    let (mut by_project, mut by_type, mut by_epic) =
        (HashMap::new(), HashMap::new(), HashMap::new());

    for r in &all {
        if let Some(i) = week_of(r.created_at) {
            out[i].created += 1;
        }
        let closed_at = if matches!(r.status.as_str(), "done" | "cancelled") {
            r.done_at
        } else {
            None
        };
        // Open at the end of each week: created before it, not closed by it.
        if r.status != "inbox" {
            for (i, w) in out.iter_mut().enumerate() {
                let end = if i + 1 == starts.len() {
                    now_ms
                } else {
                    bounds[i + 1]
                };
                if r.created_at < end && closed_at.is_none_or(|c| c >= end) {
                    w.open_at_end += 1;
                }
            }
        }
        if r.status != "done" {
            continue;
        }
        let Some(i) = r.done_at.and_then(week_of) else {
            continue;
        };
        out[i].done += 1;
        if let Some(due) = &r.due_date {
            out[i].done_with_due += 1;
            if r.done_at.and_then(local_date).is_some_and(|d| d <= *due) {
                out[i].done_on_time += 1;
            }
        }
        add_share(
            &mut by_project,
            &r.project_id,
            &r.project_name,
            Some(&r.project_color),
            r.estimate,
        );
        add_share(
            &mut by_type,
            r.ticket_type.as_str(),
            r.ticket_type.as_str(),
            None,
            r.estimate,
        );
        match (&r.epic_id, &r.epic_title) {
            (Some(id), Some(title)) => {
                add_share(&mut by_epic, id, title, r.epic_color.as_deref(), r.estimate);
            }
            _ => add_share(&mut by_epic, "", "No epic", None, r.estimate),
        }
    }

    for d in plan_days(conn, &first, today, project_id)? {
        if let Some(i) = starts.iter().rposition(|s| s.as_str() <= d.date.as_str()) {
            out[i].planned += d.planned;
            out[i].planned_done += d.done;
        }
    }

    let old_before = day_start_ms(&add_days(today, -OLD_DAYS)).unwrap_or(0);
    let open: Vec<&Row> = all.iter().filter(|r| is_open(&r.status)).collect();
    let old: Vec<&&Row> = open.iter().filter(|r| r.created_at < old_before).collect();

    let mut params = Vec::new();
    let only = match project_id {
        Some(id) => {
            params.push(SqlValue::Text(id.to_string()));
            "AND t.project_id = ?"
        }
        None => "",
    };
    let oldest = query::tickets_where(
        conn,
        &format!(
            "{only} AND t.status IN ('backlog', 'todo', 'in_progress', 'review') \
             ORDER BY t.created_at LIMIT 5"
        ),
        &params,
    )?;

    Ok(ReportView {
        today: today.to_string(),
        plan_days: plan_days(conn, &add_days(today, 1 - PLAN_DAYS), today, project_id)?,
        weeks: out,
        by_project: sorted(by_project),
        by_type: sorted(by_type),
        by_epic: sorted(by_epic),
        open_count: i64::try_from(open.len()).unwrap_or(i64::MAX),
        parked_count: i64::try_from(open.iter().filter(|r| r.parked).count()).unwrap_or(i64::MAX),
        inbox_count: i64::try_from(all.iter().filter(|r| r.status == "inbox").count())
            .unwrap_or(i64::MAX),
        old_count: i64::try_from(old.len()).unwrap_or(i64::MAX),
        old_parked: i64::try_from(old.iter().filter(|r| r.parked).count()).unwrap_or(i64::MAX),
        oldest,
    })
}
