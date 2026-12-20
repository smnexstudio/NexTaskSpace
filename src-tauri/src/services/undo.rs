//! Undo for changes made by agents from the activity log. Ticket changes
//! (ids `ev:<batch>:<ticket>`) are undone through their history events;
//! other entries, and ticket entries logged before history existed, are
//! reversed from the values the activity row recorded.

use serde_json::{Map, Value};

use super::{activity, ticket_write};
use crate::db::{SyncTable, Writer};
use crate::error::{AppError, AppResult};

const MANAGED: [&str; 5] = ["id", "created_at", "updated_at", "deleted_at", "device_id"];

fn table_for(entity: &str) -> Option<SyncTable> {
    Some(match entity {
        "ticket" => SyncTable::Tickets,
        "comment" => SyncTable::Comments,
        "today_plan" => SyncTable::TodayPlan,
        "ticket_label" => SyncTable::TicketLabels,
        _ => return None,
    })
}

/// Prefix of activity ids that stand for a batch of ticket history events.
pub const EVENT_PREFIX: &str = "ev:";

pub fn undo(w: &Writer<'_>, activity_id: &str) -> AppResult<()> {
    if let Some(rest) = activity_id.strip_prefix(EVENT_PREFIX) {
        let (batch, ticket) = rest
            .split_once(':')
            .ok_or_else(|| AppError::NotFound("activity".into()))?;
        let agent: bool = w.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM ticket_event WHERE batch_id = ?1 AND ticket_id = ?2 AND actor LIKE 'agent:%')",
            [batch, ticket],
            |r| r.get(0),
        )?;
        if !agent {
            return Err(AppError::Conflict(
                "Only changes made by agents can be undone here".into(),
            ));
        }
        return ticket_write::undo_batch(w, batch, ticket);
    }
    let row = activity::get_row(w.conn(), activity_id)?
        .ok_or_else(|| AppError::NotFound("activity".into()))?;
    if row.undone_at.is_some() {
        return Err(AppError::Conflict("That change was already undone".into()));
    }
    if !activity::undoable(&row) {
        return Err(AppError::Conflict(
            "Only changes made by agents can be undone here".into(),
        ));
    }
    let table = table_for(&row.entity)
        .ok_or_else(|| AppError::Conflict("That change can't be undone".into()))?;
    match (table, row.action.as_str()) {
        (SyncTable::Tickets, "create") => ticket_write::delete(w, &row.entity_id)?,
        (SyncTable::Tickets, "delete") => ticket_write::restore(w, &row.entity_id)?,
        (SyncTable::TicketLabels, "create" | "delete") => {
            let (ticket_id, label_id): (String, String) = w.conn().query_row(
                "SELECT ticket_id, label_id FROM ticket_labels WHERE id = ?1",
                [&row.entity_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let mut ids: Vec<String> = {
                let mut stmt = w.conn().prepare(
                    "SELECT label_id FROM ticket_labels WHERE ticket_id = ?1 AND deleted_at IS NULL",
                )?;
                stmt.query_map([&ticket_id], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?
            };
            ids.retain(|l| l != &label_id);
            if row.action == "delete" {
                ids.push(label_id);
            }
            ticket_write::set_labels(w, &ticket_id, &ids)?;
        }
        (_, "create") => w.soft_delete(table, &row.entity_id)?,
        (_, "delete") => w.restore_deleted(table, &row.entity_id)?,
        (_, "update" | "move") => {
            let before: Map<String, Value> = row
                .before
                .and_then(|v| match v {
                    Value::Object(m) => Some(m),
                    _ => None,
                })
                .unwrap_or_default()
                .into_iter()
                .filter(|(k, _)| !MANAGED.contains(&k.as_str()))
                .collect();
            if before.is_empty() {
            } else if table == SyncTable::Tickets {
                ticket_write::apply(w, &row.entity_id, before)?;
            } else {
                w.update_as("undo", table, &row.entity_id, before)?;
            }
        }
        _ => return Err(AppError::Conflict("That change can't be undone".into())),
    }
    w.conn().execute(
        "UPDATE activity_log SET undone_at = ?1 WHERE id = ?2",
        rusqlite::params![w.now(), activity_id],
    )?;
    Ok(())
}
