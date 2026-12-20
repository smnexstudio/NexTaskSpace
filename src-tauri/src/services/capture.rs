//! Quick capture: one line of text becomes an Inbox ticket. A `KEY: title`
//! prefix picks the project; otherwise the picker's project, then the last
//! project used for a capture, then the first active project.

use serde_json::Value;

use super::{projects, tickets};
use crate::db::{Writer, settings};
use crate::error::{AppError, AppResult};
use crate::models::{NewTicket, ProjectStatus, TicketStatus, TicketSummary};

pub const LAST_PROJECT_KEY: &str = "quick_capture_project_id";

/// Splits `PG: Fix the login` into (`PG`, `Fix the login`). Returns no key
/// when the text before the colon can't be a project key.
pub fn parse_prefix(text: &str) -> (Option<String>, &str) {
    if let Some((head, rest)) = text.split_once(':') {
        let head = head.trim();
        if projects::validate_key(head).is_ok() && head.len() == head.trim().len() {
            return (Some(head.to_ascii_uppercase()), rest.trim());
        }
    }
    (None, text)
}

fn usable(w: &Writer<'_>, id: &str) -> AppResult<bool> {
    Ok(match projects::get(w.conn(), id) {
        Ok(p) => p.status != ProjectStatus::Archived,
        Err(AppError::NotFound(_)) => false,
        Err(e) => return Err(e),
    })
}

fn first_active(w: &Writer<'_>) -> AppResult<Option<String>> {
    use rusqlite::OptionalExtension;
    Ok(w.conn()
        .query_row(
            "SELECT id FROM projects WHERE status = 'active' AND deleted_at IS NULL ORDER BY created_at LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn capture(w: &Writer<'_>, text: &str, project_id: Option<&str>) -> AppResult<TicketSummary> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::validation("Type something to capture"));
    }
    let (key, rest) = parse_prefix(text);
    let mut chosen: Option<String> = None;
    let mut title = text;
    if let Some(k) = key
        && let Some(p) = projects::get_by_key(w.conn(), &k)?
    {
        if p.status == ProjectStatus::Archived {
            return Err(AppError::validation(format!(
                "{} is archived. Restore it before capturing into it.",
                p.name
            )));
        }
        chosen = Some(p.id);
        title = rest;
    }
    if title.is_empty() {
        return Err(AppError::validation("Add a title after the project key"));
    }
    if chosen.is_none()
        && let Some(id) = project_id.filter(|id| !id.is_empty())
    {
        if !usable(w, id)? {
            return Err(AppError::validation(
                "Pick another project: that one is archived or gone",
            ));
        }
        chosen = Some(id.to_string());
    }
    if chosen.is_none()
        && let Some(Value::String(id)) = settings::get_raw(w.conn(), LAST_PROJECT_KEY)?
        && usable(w, &id)?
    {
        chosen = Some(id);
    }
    if chosen.is_none() {
        chosen = first_active(w)?;
    }
    let Some(pid) = chosen else {
        return Err(AppError::validation(
            "Create a project first, then capture into it",
        ));
    };
    let t = tickets::create(
        w,
        NewTicket {
            project_id: pid.clone(),
            title: title.to_string(),
            status: Some(TicketStatus::Inbox),
            ..Default::default()
        },
    )?;
    settings::set_raw(w.conn(), LAST_PROJECT_KEY, &Value::from(pid), w.now())?;
    Ok(t)
}
