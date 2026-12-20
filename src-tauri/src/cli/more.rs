//! The rest of `ntscli-task`: projects, epics, releases, label management,
//! notes, History, activity and undo, capture, attachments, backups, exports
//! and settings. Everything the app does except delete, restore and import.

mod activity_cmds;
mod data_cmds;
mod notes_cmds;
mod projects_cmds;

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{
    Ctx, is_none_word, iso, json_text, lines, parse_yes_no, positional, project_id, take_all,
    take_flag, take_value, ticket_json,
};
use crate::backup::export::{self, ExportDateField, ExportFormat, ExportOptions, ExportStatus};
use crate::backup::{self, BackupKind, transfer};
use crate::blob::{BlobStore, LocalFsBlobStore};
use crate::db::{Db, settings};
use crate::error::{AppError, AppResult};
use crate::models::{
    ChecklistItem, Epic, EpicPatch, EpicStatus, NewNote, NewProject, NewRelease, Note, NoteKind,
    NotePatch, ProjectPatch, ProjectStatus, Release, ReleasePatch, ReleaseStatus, SettingsPatch,
};
use crate::services::detail::{self, NewAttachment};
use crate::services::{
    self, activity, capture, history, labels, notes, projects, releases, tickets, today,
};

/// Colour names for projects, labels and epics, in the app's order.
const COLOR_NAMES: [(&str, &str); 8] = [
    ("indigo", "#4B4FD8"),
    ("teal", "#0F6E62"),
    ("rust", "#A8441A"),
    ("blue", "#0B5FBD"),
    ("amber", "#9A4D00"),
    ("purple", "#7A3FB0"),
    ("red", "#BB2F0A"),
    ("graphite", "#3A3A40"),
];

/// Settings `settings set` leaves to the app: the app registers shortcuts
/// with Windows when they change.
const APP_ONLY_SETTINGS: [&str; 3] = ["quick_capture_shortcut", "note_shortcut", "shortcuts"];

/// A colour name (indigo, teal...) or #RRGGBB.
pub(super) fn color(s: &str) -> String {
    let lower = s.trim().to_ascii_lowercase();
    COLOR_NAMES
        .iter()
        .find(|(n, _)| *n == lower)
        .map_or_else(|| s.trim().to_string(), |(_, hex)| (*hex).to_string())
}

fn color_name(hex: &str) -> &str {
    COLOR_NAMES
        .iter()
        .find(|(_, h)| h.eq_ignore_ascii_case(hex))
        .map_or(hex, |(n, _)| n)
}

/// 1-based item numbers, as `--check 2` gives them.
fn numbers(flag: &str, values: &[String], len: usize) -> AppResult<Vec<usize>> {
    values
        .iter()
        .map(|v| {
            v.trim()
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=len).contains(n))
                .map(|n| n - 1)
                .ok_or_else(|| {
                    AppError::validation(format!("{flag} is an item number from 1 to {len}"))
                })
        })
        .collect()
}

fn checklist_lines(items: &[ChecklistItem]) -> String {
    items
        .iter()
        .enumerate()
        .map(|(i, c)| {
            format!(
                "  {}. [{}] {}",
                i + 1,
                if c.done { "x" } else { " " },
                c.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An epic of the project by title (case ignored) or id.
pub(super) fn find_epic(conn: &rusqlite::Connection, project_id: &str, r: &str) -> AppResult<Epic> {
    let r = r.trim();
    labels::list_epics(conn, project_id)?
        .into_iter()
        .find(|e| e.id == r || e.title.eq_ignore_ascii_case(r))
        .ok_or_else(|| AppError::NotFound(format!("epic {r}")))
}

/// A release of the project by name (case ignored) or id.
pub(super) fn find_release(
    conn: &rusqlite::Connection,
    project_id: &str,
    r: &str,
) -> AppResult<Release> {
    let r = r.trim();
    releases::list(conn, project_id)?
        .into_iter()
        .map(|s| s.release)
        .find(|x| x.id == r || x.name.eq_ignore_ascii_case(r))
        .ok_or_else(|| AppError::NotFound(format!("release {r}")))
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn release_json(r: &Release) -> Value {
    json!({
        "name": r.name, "status": r.status.as_str(), "due_date": r.due_date,
        "notes": r.notes, "checklist": r.checklist,
        "shipped_at": r.shipped_at.map(iso),
    })
}

fn parse_release_status(s: &str) -> AppResult<ReleaseStatus> {
    let norm = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    ReleaseStatus::parse(&norm).ok_or_else(|| {
        AppError::validation(format!(
            "Unknown release status {s}. Use planned, in_progress or shipped."
        ))
    })
}

fn parse_epic_status(s: &str) -> AppResult<EpicStatus> {
    EpicStatus::parse(&s.trim().to_ascii_lowercase()).ok_or_else(|| {
        AppError::validation(format!("Unknown epic status {s}. Use active or done."))
    })
}

fn data_dir<'c>(ctx: &'c Ctx<'_>) -> AppResult<&'c Path> {
    ctx.data_dir
        .as_deref()
        .ok_or_else(|| AppError::validation("This command needs the data folder. Use --data-dir."))
}

fn blobs(ctx: &Ctx<'_>) -> AppResult<LocalFsBlobStore> {
    LocalFsBlobStore::new(data_dir(ctx)?.join("attachments"))
}

/// Who may not run a command at all: agents can't undo (undoing a create
/// deletes), change settings or edit comments.
pub(super) fn person_only(cmd: &str, rest: &[String]) -> Option<&'static str> {
    match cmd {
        "undo" => Some("Only the person can undo. Ask them, or change the task back yourself."),
        "comment-edit" => Some("Agents can't edit comments. Add a new comment instead."),
        "settings" if rest.first().is_some_and(|s| s == "set") => Some(
            "Only the person can change settings, in the app or with ntscli-task without --agent.",
        ),
        _ => None,
    }
}

/// Runs the commands that `cli::dispatch` hands over.
pub(super) fn dispatch(ctx: &Ctx<'_>, cmd: &str, rest: Vec<String>) -> AppResult<String> {
    match cmd {
        // ---- projects ----
        "project" => projects_cmds::project(ctx, rest),

        // ---- epics ----
        "epics" => projects_cmds::epics(ctx, rest),
        "epic" => projects_cmds::epic(ctx, rest),

        // ---- releases ----
        "releases" => projects_cmds::releases(ctx, rest),
        "release" => projects_cmds::release(ctx, rest),

        // ---- History ----
        "closed" => activity_cmds::closed(ctx, rest),
        "close-week" => activity_cmds::close_week(ctx, rest),
        "reopen" => activity_cmds::reopen(ctx, rest),

        // ---- capture ----
        "capture" => activity_cmds::capture(ctx, rest),

        // ---- activity and undo ----
        "activity" => activity_cmds::activity(ctx, rest),
        "undo" => activity_cmds::undo(ctx, rest),

        // ---- notes ----
        "notes" => notes_cmds::notes(ctx, rest),
        "note" => notes_cmds::note(ctx, rest),

        // ---- attachments ----
        "attach" => data_cmds::attach(ctx, rest),

        // ---- backups and exports ----
        "backup" => data_cmds::backup(ctx, rest),
        "backups" => data_cmds::backups(ctx, rest),
        "export" => data_cmds::export(ctx, rest),
        "export-workspace" => data_cmds::export_workspace(ctx, rest),

        // ---- settings ----
        "settings" => data_cmds::settings(ctx, rest),

        "delete" | "rm" | "remove" => Err(no_delete("tasks")),
        other => Err(AppError::validation(format!(
            "Unknown command {other}. See ntscli-task --help."
        ))),
    }
}

fn no_delete(what: &str) -> AppError {
    AppError::validation(format!(
        "ntscli-task can't delete {what}. Cancel, archive or pause instead, or delete in the app."
    ))
}

/// Exports without images read no files.
struct NoBlobs;

impl BlobStore for NoBlobs {
    fn put(&self, _: &[u8]) -> AppResult<String> {
        Err(AppError::Internal("no blob store".into()))
    }
    fn get(&self, _: &str) -> AppResult<Vec<u8>> {
        Err(AppError::NotFound("image".into()))
    }
    fn exists(&self, _: &str) -> AppResult<bool> {
        Ok(false)
    }
}

/// `plan reorder KEY...`: today's focus in this order.
pub(super) fn plan_reorder(ctx: &Ctx<'_>, keys: &[String]) -> AppResult<String> {
    if keys.is_empty() {
        return Err(AppError::validation("Name the tasks in the order you want"));
    }
    let date = services::local_today();
    let ids = ctx.db.read(|c| {
        keys.iter()
            .map(|k| tickets::resolve(c, k).map(|t| t.id))
            .collect::<AppResult<Vec<_>>>()
    })?;
    ctx.db
        .write(&ctx.actor, |w| today::plan_reorder(w, &date, &ids))?;
    Ok(format!("Today's focus: {}", keys.join(", ")))
}

/// `label create|rename|color PROJECT NAME ...`.
pub(super) fn manage_label(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let sub = rest.remove(0);
    let c = take_value(&mut rest, "--color")?;
    match sub.as_str() {
        "create" => {
            let p = positional(&rest, &["<PROJECT>", "<name>"])?;
            let pid = project_id(ctx.db, &p[0])?;
            let l = ctx.db.write(&ctx.actor, |w| {
                let col = match &c {
                    Some(c) => color(c),
                    None => labels::next_color(w.conn(), &pid)?.to_string(),
                };
                labels::create_label(w, &pid, &p[1], &col)
            })?;
            Ok(format!(
                "Created label {} ({})",
                l.name,
                color_name(&l.color)
            ))
        }
        "rename" | "color" => {
            let p = positional(&rest, &["<PROJECT>", "<name>", "<new>"])?;
            let pid = project_id(ctx.db, &p[0])?;
            let l = ctx.db.write(&ctx.actor, |w| {
                let l = labels::find_by_name(w.conn(), &pid, &p[1])?
                    .ok_or_else(|| AppError::NotFound(format!("label {}", p[1])))?;
                if sub == "rename" {
                    labels::update_label(w, &l.id, Some(p[2].clone()), None)
                } else {
                    labels::update_label(w, &l.id, None, Some(color(&p[2])))
                }
            })?;
            Ok(format!("Label {} ({})", l.name, color_name(&l.color)))
        }
        _ => unreachable!("manage_label is called for create, rename and color"),
    }
}

/// `comment-edit KEY N "text"`: the person's own comment, numbered as `show` lists them.
pub(super) fn edit_comment(ctx: &Ctx<'_>, rest: &[String]) -> AppResult<String> {
    let p = positional(rest, &["<KEY>", "<n>", "\"<text>\""])?;
    let body = crate::richtext::markdown_to_json_str(&p[2])
        .ok_or_else(|| AppError::validation("The comment is empty"))?;
    let t = ctx.db.write(&ctx.actor, |w| {
        let t = tickets::resolve(w.conn(), &p[0])?;
        let all = detail::list_comments(w.conn(), &t.id)?;
        let i = numbers("<n>", std::slice::from_ref(&p[1]), all.len())?[0];
        detail::edit_comment(w, &all[i].id, &body)?;
        Ok(t)
    })?;
    Ok(format!("Edited comment {} on {}", p[1], t.key))
}
