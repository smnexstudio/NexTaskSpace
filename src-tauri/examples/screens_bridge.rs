//! Answers the app's read-only commands from a data folder, one JSON request
//! per line on stdin, one JSON reply per line on stdout. The docs screenshot
//! script runs it as a child process and points the web UI at it, so pages
//! show a real workspace (the demo) without starting the desktop app.
//!
//!     cargo run --example screens_bridge -- "C:\path\to\demo-folder"
//!
//! Request: {"cmd": "list_tickets", "args": {"filter": {...}}}
//! Reply:   {"ok": <value>} or {"err": "<message>"}
//!
//! It never changes data: commands that write are answered with an error,
//! except get_today's weekly close, which the app itself runs on every open.
//! No network: stdin and stdout only.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use nextaskspace_lib::backup;
use nextaskspace_lib::db::{self, now_ms};
use nextaskspace_lib::error::{AppError, AppResult};
use nextaskspace_lib::models::{Actor, AppInfo, TicketFilter};
use nextaskspace_lib::services::{
    self, activity, detail, history, labels, notes, projects, query, releases, tickets, today,
};
use nextaskspace_lib::state::{AppPaths, AppState};
use nextaskspace_lib::sync::{LastSync, SyncDevice, SyncStatus};
use serde_json::{Value, json};

/// What Settings › Sync shows in the docs: two paired devices, one in reach.
fn demo_sync(now: i64) -> SyncStatus {
    let min = 60_000;
    SyncStatus {
        enabled: true,
        device_name: "STUDIO-DESK".into(),
        devices: vec![
            SyncDevice {
                id: "d-laptop".into(),
                own_name: "TRAVEL-LAPTOP".into(),
                renamed: false,
                name: "TRAVEL-LAPTOP".into(),
                platform: "windows".into(),
                online: true,
                paired_at: now - 9 * 24 * 60 * min,
                last_sync_at: Some(now - 2 * min),
                address: None,
                problem: None,
                clock_off_ms: None,
            },
            SyncDevice {
                id: "d-office".into(),
                own_name: "OFFICE-PC".into(),
                renamed: false,
                name: "OFFICE-PC".into(),
                platform: "windows".into(),
                online: false,
                paired_at: now - 30 * 24 * 60 * min,
                last_sync_at: Some(now - 26 * 60 * min),
                address: None,
                problem: None,
                clock_off_ms: None,
            },
        ],
        nearby: vec![],
        pairing: None,
        paired_with: None,
        last: Some(LastSync {
            at: now - 2 * min,
            device: "TRAVEL-LAPTOP".into(),
            received: 14,
            sent: 3,
            files: 1,
            notes: vec![],
            changes_at: now - 2 * min,
            changes_from: "TRAVEL-LAPTOP".into(),
            changes: vec![],
            more: 0,
            clashes: vec![],
        }),
        error: None,
        syncing: false,
        port: Some(23645),
        fixed_port: None,
        addresses: vec!["192.168.1.20:23645".into()],
    }
}
fn text(args: &Value, key: &str) -> AppResult<String> {
    args[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| AppError::validation(format!("missing {key}")))
}

fn answer(st: &AppState, dir: &Path, cmd: &str, args: &Value) -> AppResult<Value> {
    let db = &st.db;
    let v = |r: AppResult<Value>| r;
    let to = |x: Result<Value, serde_json::Error>| x.map_err(|e| AppError::Internal(e.to_string()));
    let date = services::local_today();
    v(match cmd {
        "app_info" => to(serde_json::to_value(AppInfo {
            name: "NexTaskSpace".into(),
            version: "1.0.0".into(),
            schema_version: db.schema_version()?,
            device_id: db.device_id().to_string(),
            data_dir: "C:\\Users\\you\\AppData\\Roaming\\com.smnexstudio.nextaskspace".into(),
            log_dir: "C:\\Users\\you\\AppData\\Local\\com.smnexstudio.nextaskspace\\logs".into(),
            sync_backend: "lan".into(),
            global_shortcuts: true,
        })),
        "get_settings" => to(serde_json::to_value(db.read(db::settings::load)?)),
        "list_projects" => to(serde_json::to_value(
            db.read(|c| projects::list_with_stats(c, &date, now_ms()))?,
        )),
        "list_tickets" => {
            let filter: TicketFilter = serde_json::from_value(args["filter"].clone())
                .map_err(|e| AppError::validation(e.to_string()))?;
            to(serde_json::to_value(db.read(|c| query::list(c, &filter))?))
        }
        "search_tickets" => {
            let t = text(args, "text")?;
            let limit = args["limit"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(20);
            to(serde_json::to_value(
                db.read(|c| tickets::search(c, &t, limit.min(100)))?,
            ))
        }
        "get_ticket" => to(serde_json::to_value(
            db.read(|c| detail::get_detail(c, &text(args, "id")?))?,
        )),
        "counts" => {
            let n = db.read(|c| {
                let one = |sql: &str| -> AppResult<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
                Ok(json!({
                    "inbox": one("SELECT COUNT(*) FROM tickets t JOIN projects p ON p.id = t.project_id
                                  WHERE t.status = 'inbox' AND t.parked = 0 AND t.deleted_at IS NULL AND p.deleted_at IS NULL")?,
                    "parked": one("SELECT COUNT(*) FROM tickets t JOIN projects p ON p.id = t.project_id
                                   WHERE t.parked = 1 AND t.deleted_at IS NULL AND p.deleted_at IS NULL")?,
                    "in_progress": tickets::in_progress_count(c)?,
                    "active_projects": projects::active_count(c)?,
                }))
            })?;
            Ok(n)
        }
        "list_labels" => {
            let p = args["projectId"].as_str().map(str::to_string);
            to(serde_json::to_value(
                db.read(|c| labels::list_labels(c, p.as_deref()))?,
            ))
        }
        "project_labels" => {
            to(serde_json::to_value(db.read(|c| {
                labels::labels_with_counts(c, &text(args, "projectId")?)
            })?))
        }
        "list_epics" => {
            to(serde_json::to_value(db.read(|c| {
                labels::list_epics(c, &text(args, "projectId")?)
            })?))
        }
        "list_epics_with_stats" => {
            to(serde_json::to_value(db.read(|c| {
                labels::epics_with_stats(c, &text(args, "projectId")?)
            })?))
        }
        "project_overview" => to(serde_json::to_value(db.read(|c| {
            services::overview::project_overview(c, &text(args, "projectId")?, &date)
        })?)),
        "list_releases" => to(serde_json::to_value(
            db.read(|c| releases::list(c, &text(args, "projectId")?))?,
        )),
        "list_history" => {
            let p = args["projectId"].as_str().map(str::to_string);
            to(serde_json::to_value(
                db.read(|c| history::list(c, p.as_deref()))?,
            ))
        }
        "get_today" => {
            db.write(&Actor::System, |w| {
                history::weekly_close(w, &date)?;
                today::rollover(w, &date)
            })?;
            to(serde_json::to_value(
                db.read(|c| today::view(c, &date, now_ms()))?,
            ))
        }
        "ticket_history" => {
            to(serde_json::to_value(db.read(|c| {
                services::ticket_history::list(c, &text(args, "ticketId")?)
            })?))
        }
        "ticket_revision" => {
            to(serde_json::to_value(db.read(|c| {
                services::ticket_write::revision_body(c, &text(args, "id")?)
            })?))
        }
        "recent_activity" => {
            let limit = args["limit"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(50);
            let agents = args["agentsOnly"].as_bool().unwrap_or(false);
            to(serde_json::to_value(
                db.read(|c| activity::recent(c, limit.min(500), agents))?,
            ))
        }
        "list_board_columns" => {
            to(serde_json::to_value(db.read(|c| {
                services::board_columns::get(c, &text(args, "projectId")?)
            })?))
        }
        "get_profile_picture" => to(serde_json::to_value(db.read(services::profile::get)?)),
        "list_notes" => to(serde_json::to_value(db.read(notes::list)?)),
        "get_note" => to(serde_json::to_value(
            db.read(|c| notes::get(c, &text(args, "id")?))?,
        )),
        "agent_setups" => to(serde_json::to_value(nextaskspace_lib::skill::setups())),
        "sync_status" => to(serde_json::to_value(demo_sync(now_ms()))),
        "list_backups" => to(serde_json::to_value(backup::list(&dir.join("backups"))?)),
        "storage_info" => {
            let mut v = serde_json::to_value(backup::storage(
                db,
                &st.paths.db_file,
                &st.paths.attachments_dir,
                &dir.join("backups"),
            )?)?;
            // Like app_info: a stand-in path, never the real folder.
            v["backup_dir"] = Value::from(
                "C:\\Users\\you\\AppData\\Roaming\\com.smnexstudio.nextaskspace\\backups",
            );
            Ok(v)
        }
        // Attachments, for the nts:// image URLs: hex bytes.
        "blob" => {
            let bytes = st.blobs.get(&text(args, "sha")?)?;
            Ok(Value::from(hex::encode(bytes)))
        }
        other => Err(AppError::validation(format!(
            "{other} is not answered here"
        ))),
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("Give the data folder")?;
    if !dir.join("nextaskspace.db").exists() {
        return Err(format!("no NexTaskSpace database in {}", dir.display()).into());
    }
    let st = AppState::init(AppPaths::new(&dir, &dir.join("logs")))?;
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        let req: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let cmd = req["cmd"].as_str().unwrap_or("");
        let reply = match answer(&st, &dir, cmd, &req["args"]) {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "err": e.to_string() }),
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}
