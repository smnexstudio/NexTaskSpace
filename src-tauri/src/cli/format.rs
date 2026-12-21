//! How tickets are written back out: JSON and plain text lines.

use super::*;

pub(super) fn ticket_json(t: &TicketSummary) -> Value {
    json!({
        "key": t.key,
        "title": t.title,
        "project": t.project_key,
        "project_name": t.project_name,
        "status": t.status.as_str(),
        "column": t.board_column,
        "priority": t.priority.as_str(),
        "type": t.ticket_type.as_str(),
        "estimate_minutes": t.estimate_minutes,
        "due_date": t.due_date,
        "blocked": t.blocked,
        "parked": t.parked,
        "labels": t.labels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
        "updated_at": iso(t.updated_at),
    })
}

/// The status, with the board column when the task sits in a custom one.
pub(super) fn status_text(t: &TicketSummary) -> String {
    match &t.board_column {
        Some(c) => format!("{} · {c}", t.status.as_str()),
        None => t.status.as_str().to_string(),
    }
}

pub(super) fn line(t: &TicketSummary) -> String {
    let mut extra = Vec::new();
    if let Some(c) = &t.board_column {
        extra.push(format!("column {c}"));
    }
    if let Some(d) = &t.due_date {
        extra.push(format!("due {d}"));
    }
    if !t.labels.is_empty() {
        extra.push(
            t.labels
                .iter()
                .map(|l| format!("#{}", l.name))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    let extra = if extra.is_empty() {
        String::new()
    } else {
        format!("  ({})", extra.join(", "))
    };
    format!(
        "{:<9} {:<12} {:<7} {}{extra}",
        t.key,
        t.status.as_str(),
        t.priority.as_str(),
        t.title
    )
}

pub(super) fn lines(found: &[TicketSummary]) -> String {
    if found.is_empty() {
        return "No tasks.".into();
    }
    found.iter().map(line).collect::<Vec<_>>().join("\n")
}

pub(super) fn json_text(v: &impl serde::Serialize) -> AppResult<String> {
    Ok(serde_json::to_string_pretty(v)?)
}

/// Minutes as "1h 30m", "45m" or "0m".
pub(super) fn minutes_text(m: i64) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}
