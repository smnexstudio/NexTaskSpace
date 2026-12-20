//! Live refresh. Every write, from this app, an agent or the `ntscli-task`
//! CLI, appends rows to `change_log`. A background thread reads the highest
//! row and tells the main window which tickets changed and who changed them.
//!
//! Writes made in this process (the app) wake the thread at
//! once. Other processes (the `ntscli-task` CLI) cannot, so it also checks every
//! 500 ms. Nothing listens on a socket for this.

use std::collections::BTreeMap;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use ts_rs::TS;

use crate::desktop::{DATA_CHANGED, MAIN};
use crate::error::AppResult;
use crate::state::AppState;

pub const POLL: Duration = Duration::from_millis(500);

/// After a wake-up, wait this long so a burst of writes (a drag that
/// renumbers several cards) goes out as one event.
pub const SETTLE: Duration = Duration::from_millis(30);

/// Tables whose rows belong to one ticket, through their `ticket_id`.
const TICKET_CHILDREN: [&str; 6] = [
    "ticket_event",
    "ticket_revision",
    "comments",
    "attachments",
    "today_plan",
    "ticket_labels",
];

/// One ticket that changed, and who changed it last when history says.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct TicketChange {
    pub ticket_id: String,
    /// "user", "agent:<name>", "cli" or "system"; None when no history
    /// event came with the change.
    pub actor: Option<String>,
    pub at: i64,
}

/// Payload of `data-changed` from the watcher.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DataChanged {
    pub tickets: Vec<TicketChange>,
    /// Something that is not a ticket changed too (projects, labels,
    /// releases, notes...): refresh everything.
    pub other: bool,
    /// A note changed: desktop note windows need to follow.
    #[serde(skip)]
    #[ts(skip)]
    pub notes: bool,
}

/// Highest change_log row, the watcher's position.
pub fn max_seq(conn: &Connection) -> AppResult<i64> {
    Ok(
        conn.query_row("SELECT COALESCE(MAX(rowid), 0) FROM change_log", [], |r| {
            r.get(0)
        })?,
    )
}

fn ticket_of(conn: &Connection, table: &str, row_id: &str) -> AppResult<Option<String>> {
    if table == "tickets" {
        return Ok(Some(row_id.to_string()));
    }
    if !TICKET_CHILDREN.contains(&table) {
        return Ok(None);
    }
    Ok(conn
        .query_row(
            &format!("SELECT ticket_id FROM {table} WHERE id = ?1"),
            [row_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// What changed after `seq`, and the new position.
pub fn changes_since(conn: &Connection, seq: i64) -> AppResult<(i64, DataChanged)> {
    let rows: Vec<(i64, String, String, i64)> = {
        let mut stmt = conn.prepare(
            "SELECT rowid, table_name, row_id, ts FROM change_log WHERE rowid > ?1 ORDER BY rowid",
        )?;
        stmt.query_map([seq], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut out = DataChanged::default();
    let mut last = seq;
    let mut by_ticket: BTreeMap<String, TicketChange> = BTreeMap::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for (rowid, table, row_id, ts) in rows {
        last = last.max(rowid);
        // A row logs one change_log line per field; look each row up once.
        if seen.iter().any(|(t, r)| t == &table && r == &row_id) {
            continue;
        }
        seen.push((table.clone(), row_id.clone()));
        if table == "notes" {
            out.notes = true;
        }
        let Some(ticket) = ticket_of(conn, &table, &row_id)? else {
            out.other = true;
            continue;
        };
        let actor: Option<String> = if table == "ticket_event" {
            conn.query_row(
                "SELECT actor FROM ticket_event WHERE id = ?1",
                [&row_id],
                |r| r.get(0),
            )
            .optional()?
        } else {
            None
        };
        let entry = by_ticket.entry(ticket.clone()).or_insert(TicketChange {
            ticket_id: ticket,
            actor: None,
            at: ts,
        });
        entry.at = entry.at.max(ts);
        if actor.is_some() {
            entry.actor = actor;
        }
    }
    out.tickets = by_ticket.into_values().collect();
    Ok((last, out))
}

/// Starts the watcher thread.
pub fn start<R: Runtime>(app: AppHandle<R>) {
    let spawned = std::thread::Builder::new()
        .name("live-refresh".into())
        .spawn(move || {
            let mut seq: Option<i64> = None;
            let mut commits: Option<u64> = None;
            loop {
                let Some(state) = app.try_state::<AppState>() else {
                    std::thread::sleep(POLL);
                    continue;
                };
                let seen = *commits.get_or_insert_with(|| state.db.commit_count());
                let now = state.db.wait_for_commit(seen, POLL);
                // No commit in this process: what changed came from the CLI.
                let external = now == seen;
                if now != seen {
                    std::thread::sleep(SETTLE);
                }
                commits = Some(state.db.commit_count());
                let step = state.db.read(|c| {
                    let top = max_seq(c)?;
                    match seq {
                        None => Ok((top, None)),
                        Some(s) if top == s => Ok((s, None)),
                        // Rows were removed (a restore): start over quietly.
                        Some(s) if top < s => Ok((
                            top,
                            Some(DataChanged {
                                other: true,
                                ..Default::default()
                            }),
                        )),
                        Some(s) => changes_since(c, s).map(|(n, d)| (n, Some(d))),
                    }
                });
                match step {
                    Ok((next, change)) => {
                        seq = Some(next);
                        if let Some(d) = change {
                            // The app syncs note windows itself after its own
                            // writes; doing it here too would reset a note
                            // while the person types in it.
                            if d.notes && external {
                                crate::note_windows::sync(&app, None);
                            }
                            if let Err(e) = app.emit_to(MAIN, DATA_CHANGED, &d) {
                                log::warn!("live refresh: {e}");
                            }
                        }
                    }
                    Err(e) => log::warn!("live refresh: {e}"),
                }
            }
        });
    if let Err(e) = spawned {
        log::error!("could not start live refresh: {e}");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::models::{Actor, NewProject, NewTicket, TicketPatch};
    use crate::services::{projects, tickets};

    #[test]
    fn a_commit_wakes_the_watcher_early() {
        use std::sync::Arc;
        use std::time::Instant;
        let db = Arc::new(Db::open_in_memory().unwrap());

        // Nothing written: waits the whole timeout.
        let seen = db.commit_count();
        let start = Instant::now();
        assert_eq!(db.wait_for_commit(seen, Duration::from_millis(60)), seen);
        assert!(start.elapsed() >= Duration::from_millis(50));

        // A write on another thread ends the wait well before a long timeout.
        let writer = Arc::clone(&db);
        let h = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            writer
                .write(&Actor::Me, |w| {
                    projects::create(
                        w,
                        NewProject {
                            key: "PG".into(),
                            name: "P".into(),
                            color: "#4B4FD8".into(),
                            description: None,
                        },
                    )
                })
                .unwrap();
        });
        let start = Instant::now();
        let now = db.wait_for_commit(seen, Duration::from_secs(10));
        h.join().unwrap();
        assert!(now > seen);
        assert!(start.elapsed() < Duration::from_secs(5));

        // A failed write rolls back and does not count.
        let before = db.commit_count();
        let failed: crate::error::AppResult<()> = db.write(&Actor::Me, |_| {
            Err(crate::error::AppError::validation("no"))
        });
        assert!(failed.is_err());
        assert_eq!(db.commit_count(), before);
    }

    #[test]
    fn reports_changed_tickets_and_the_actor() {
        let db = Db::open_in_memory().unwrap();
        let p = db
            .write(&Actor::Me, |w| {
                projects::create(
                    w,
                    NewProject {
                        key: "PG".into(),
                        name: "P".into(),
                        color: "#4B4FD8".into(),
                        description: None,
                    },
                )
            })
            .unwrap()
            .project;
        let t = db
            .write(&Actor::Me, |w| {
                tickets::create(
                    w,
                    NewTicket {
                        project_id: p.id.clone(),
                        title: "A".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let seq = db.read(max_seq).unwrap();
        let (_, none) = db.read(|c| changes_since(c, seq)).unwrap();
        assert_eq!(none, DataChanged::default());

        db.write(&Actor::Agent("Claude".into()), |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    title: Some("B".into()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
        let (next, d) = db.read(|c| changes_since(c, seq)).unwrap();
        assert!(next > seq);
        assert!(!d.other);
        assert_eq!(d.tickets.len(), 1);
        assert_eq!(d.tickets[0].ticket_id, t.id);
        assert_eq!(d.tickets[0].actor.as_deref(), Some("agent:Claude"));

        // A project change is "other".
        db.write(&Actor::Me, |w| {
            projects::set_status(w, &p.id, crate::models::ProjectStatus::Paused)
        })
        .unwrap();
        let (_, d) = db.read(|c| changes_since(c, next)).unwrap();
        assert!(d.other);
    }
}
