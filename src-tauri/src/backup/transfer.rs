//! Workspace export and import.
//!
//! Export writes one JSON file (schema version, projects, epics, releases,
//! labels, tickets, their labels, comments, history, description
//! revisions, note metadata and attachment references) and, when tickets
//! have images, `<name>.images.zip` next to it.
//!
//! Import always starts with a dry run that counts what is new, updated and
//! skipped. Merge matches rows by id and the newer `updated_at` wins.
//! Replace makes the workspace (or one project) match the file, after an
//! automatic backup and a typed confirmation. A key collision (a ticket or
//! project key that already belongs to a different row here) stops the
//! import: keys are never reused or reassigned. Tickets go through
//! `ticket_write`, the same path as every other ticket change.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{BackupInfo, BackupKind, seal};
use crate::blob::BlobStore;
use crate::db::{Db, SyncTable, Writer, dump, now_ms};
use crate::error::{AppError, AppResult};
use crate::models::Actor;
use crate::services::{labels, projects, ticket_write};

pub const FORMAT: &str = "nextaskspace-workspace";

/// In a locked workspace export (a zip): the workspace, and the images under
/// `images/`.
const WORKSPACE_ENTRY: &str = "workspace.json";
const IMAGES_DIR: &str = "images/";
/// Largest workspace file read from a locked export.
const MAX_WORKSPACE_BYTES: u64 = 1024 * 1024 * 1024;
const NEEDS_PASSPHRASE: &str = "This export is locked with a passphrase. Enter it to continue.";
const WRONG_PASSPHRASE: &str = "That passphrase doesn't open this file.";
/// Typed to confirm replacing everything.
pub const WORKSPACE_CONFIRM: &str = "all projects";

/// Columns the importer never copies over.
const SKIP: [&str; 4] = ["updated_at", "device_id", "deleted_at", "created_at"];

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WorkspaceFile {
    pub format: String,
    pub schema_version: i64,
    pub exported_at: i64,
    #[serde(default)]
    pub projects: Vec<Map<String, Value>>,
    #[serde(default)]
    pub epics: Vec<Map<String, Value>>,
    #[serde(default)]
    pub releases: Vec<Map<String, Value>>,
    #[serde(default)]
    pub labels: Vec<Map<String, Value>>,
    /// Custom board columns and renamed stage columns.
    #[serde(default)]
    pub board_columns: Vec<Map<String, Value>>,
    #[serde(default)]
    pub tickets: Vec<Map<String, Value>>,
    #[serde(default)]
    pub ticket_labels: Vec<Map<String, Value>>,
    #[serde(default)]
    pub comments: Vec<Map<String, Value>>,
    #[serde(default)]
    pub history: Vec<Map<String, Value>>,
    #[serde(default)]
    pub revisions: Vec<Map<String, Value>>,
    /// Title, kind, colour and dates only. Not imported.
    #[serde(default)]
    pub notes: Vec<Map<String, Value>>,
    /// References; the bytes are in the images zip, named by sha256.
    #[serde(default)]
    pub attachments: Vec<Map<String, Value>>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ExportResult {
    pub path: String,
    pub tickets: u32,
    pub images: u32,
    /// The images zip written next to the JSON file, if any.
    pub images_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportMode {
    Merge,
    Replace,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EntityCounts {
    pub entity: String,
    pub new: u32,
    pub updated: u32,
    pub skipped: u32,
    /// Replace only: rows here that the file does not have.
    pub removed: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ImportPlan {
    pub mode: ImportMode,
    /// Replace of one project; None for the whole workspace.
    pub project_id: Option<String>,
    pub schema_version: i64,
    pub exported_at: i64,
    pub counts: Vec<EntityCounts>,
    /// Keys that belong to a different row here. Any collision stops the import.
    pub collisions: Vec<String>,
    /// What Replace needs typed to go ahead.
    pub confirm_text: Option<String>,
    /// Projects in the file, for choosing what Replace covers.
    pub file_projects: Vec<FileProject>,
    pub notes_skipped: u32,
    /// Images referenced by the file that are neither here nor in its zip.
    pub missing_images: u32,
    /// Tickets in progress once imported, and the WIP limit. Over the limit
    /// is shown as a warning: applying is the person's confirmation.
    pub in_progress_after: i64,
    pub wip_limit: i64,
    /// Set by apply: the backup made before Replace.
    pub backup: Option<BackupInfo>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FileProject {
    pub id: String,
    pub key: String,
    pub name: String,
}

fn images_path(json: &Path) -> PathBuf {
    let stem = json
        .file_stem()
        .map_or_else(|| "export".into(), |s| s.to_string_lossy().into_owned());
    json.with_file_name(format!("{stem}.images.zip"))
}

fn note_metadata(mut n: Map<String, Value>) -> Map<String, Value> {
    for k in [
        "body",
        "items_json",
        "win_x",
        "win_y",
        "win_w",
        "win_h",
        "device_id",
    ] {
        n.remove(k);
    }
    n
}

/// Writes the workspace to `dest` (JSON) and its images next to it.
pub fn export_workspace(db: &Db, blobs: &dyn BlobStore, dest: &Path) -> AppResult<ExportResult> {
    export_workspace_with(db, blobs, dest, None)
}

/// Like `export_workspace`. With a passphrase, everything goes into one
/// locked zip instead (`dest` with the extension `.zip`).
pub fn export_workspace_with(
    db: &Db,
    blobs: &dyn BlobStore,
    dest: &Path,
    passphrase: Option<&str>,
) -> AppResult<ExportResult> {
    let pass = seal::check(passphrase)?;
    let schema_version = db.schema_version()?;
    let mut file = db.read(|c| {
        let ticket_labels = {
            let mut stmt = c.prepare(
                "SELECT tl.ticket_id, tl.label_id FROM ticket_labels tl
                 JOIN labels l ON l.id = tl.label_id
                 WHERE tl.deleted_at IS NULL AND l.deleted_at IS NULL ORDER BY tl.rowid",
            )?;
            let rows = stmt.query_map([], |r| {
                let mut m = Map::new();
                m.insert("ticket_id".into(), Value::from(r.get::<_, String>(0)?));
                m.insert("label_id".into(), Value::from(r.get::<_, String>(1)?));
                Ok(m)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(WorkspaceFile {
            format: FORMAT.into(),
            schema_version,
            exported_at: now_ms(),
            projects: dump(c, SyncTable::Projects)?,
            epics: dump(c, SyncTable::Epics)?,
            releases: dump(c, SyncTable::Releases)?,
            labels: dump(c, SyncTable::Labels)?,
            board_columns: dump(c, SyncTable::BoardColumns)?,
            tickets: dump(c, SyncTable::Tickets)?,
            ticket_labels,
            comments: dump(c, SyncTable::Comments)?,
            history: dump(c, SyncTable::TicketEvents)?,
            revisions: dump(c, SyncTable::TicketRevisions)?,
            notes: dump(c, SyncTable::Notes)?
                .into_iter()
                .map(note_metadata)
                .collect(),
            attachments: dump(c, SyncTable::Attachments)?,
        })
    })?;
    // Rows of deleted tickets and projects stay out.
    let live: HashSet<String> = file
        .tickets
        .iter()
        .filter_map(|t| t.get("id").and_then(Value::as_str).map(String::from))
        .collect();
    let keep = |m: &Map<String, Value>| {
        m.get("ticket_id")
            .and_then(Value::as_str)
            .is_some_and(|t| live.contains(t))
    };
    file.ticket_labels.retain(keep);
    file.comments.retain(keep);
    file.history.retain(keep);
    file.revisions.retain(keep);
    file.attachments.retain(keep);
    let mut images = 0;
    for a in &mut file.attachments {
        let sha = a
            .get("sha256")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        a.insert("file".into(), Value::from(sha));
    }

    if let Some(pass) = pass {
        return write_locked(&file, blobs, dest, pass);
    }
    let tmp = dest.with_extension("json.tmp");
    serde_json::to_writer_pretty(File::create(&tmp)?, &file)?;
    std::fs::rename(&tmp, dest)?;

    let mut images_written = None;
    let shas: Vec<String> = file
        .attachments
        .iter()
        .filter_map(|a| a.get("sha256").and_then(Value::as_str).map(String::from))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if !shas.is_empty() {
        let zpath = images_path(dest);
        let ztmp = zpath.with_extension("zip.tmp");
        let mut zip = ZipWriter::new(File::create(&ztmp)?);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for sha in &shas {
            match blobs.get(sha) {
                Ok(bytes) => {
                    zip.start_file(sha.as_str(), opts)
                        .map_err(|e| AppError::Internal(e.to_string()))?;
                    zip.write_all(&bytes)?;
                    images += 1;
                }
                Err(e) => log::warn!("export: image {sha} is missing: {e}"),
            }
        }
        zip.finish()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        std::fs::rename(&ztmp, &zpath)?;
        images_written = Some(zpath.display().to_string());
    }
    log::info!(
        "exported the workspace ({} tasks, {images} images) to {}",
        file.tickets.len(),
        dest.display()
    );
    Ok(ExportResult {
        path: dest.display().to_string(),
        tickets: u32::try_from(file.tickets.len()).unwrap_or(u32::MAX),
        images,
        images_path: images_written,
    })
}

/// Writes the workspace and its images into one zip, all locked with `pass`.
fn write_locked(
    file: &WorkspaceFile,
    blobs: &dyn BlobStore,
    dest: &Path,
    pass: &str,
) -> AppResult<ExportResult> {
    let zpath = dest.with_extension("zip");
    let tmp = zpath.with_extension("zip.tmp");
    let zerr = |e: zip::result::ZipError| AppError::Internal(format!("zip: {e}"));
    let result = (|| -> AppResult<u32> {
        let mut zip = ZipWriter::new(File::create(&tmp)?);
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(WORKSPACE_ENTRY, seal::lock(deflate, Some(pass)))
            .map_err(zerr)?;
        zip.write_all(&serde_json::to_vec_pretty(file)?)?;
        let shas: std::collections::BTreeSet<&str> = file
            .attachments
            .iter()
            .filter_map(|a| a.get("sha256").and_then(Value::as_str))
            .collect();
        let mut images = 0;
        for sha in shas {
            match blobs.get(sha) {
                Ok(bytes) => {
                    zip.start_file(format!("{IMAGES_DIR}{sha}"), seal::lock(stored, Some(pass)))
                        .map_err(zerr)?;
                    zip.write_all(&bytes)?;
                    images += 1;
                }
                Err(e) => log::warn!("export: image {sha} is missing: {e}"),
            }
        }
        zip.finish().map_err(zerr)?.sync_all()?;
        Ok(images)
    })();
    let images = match result {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    std::fs::rename(&tmp, &zpath)?;
    log::info!(
        "exported the workspace ({} tasks, {images} images), locked, to {}",
        file.tickets.len(),
        zpath.display()
    );
    Ok(ExportResult {
        path: zpath.display().to_string(),
        tickets: u32::try_from(file.tickets.len()).unwrap_or(u32::MAX),
        images,
        images_path: None,
    })
}

/// Whether `path` is a zip (a locked export) rather than a JSON file.
pub fn is_zip(path: &Path) -> AppResult<bool> {
    let mut head = [0u8; 2];
    let n = File::open(path)?.read(&mut head)?;
    Ok(n == 2 && &head == b"PK")
}

/// Reads the workspace out of a locked export.
fn read_locked(path: &Path, pass: Option<&str>) -> AppResult<String> {
    use zip::result::ZipError;
    let not_ours = || AppError::validation("That is not a NexTaskSpace workspace export");
    let mut zip = ZipArchive::new(File::open(path)?).map_err(|_| not_ours())?;
    let entry = match pass {
        Some(p) => zip.by_name_decrypt(WORKSPACE_ENTRY, p.as_bytes()),
        None => zip.by_name(WORKSPACE_ENTRY),
    };
    let entry = entry.map_err(|e| match e {
        ZipError::InvalidPassword => AppError::validation(WRONG_PASSPHRASE),
        ZipError::UnsupportedArchive(m) if m == ZipError::PASSWORD_REQUIRED => {
            AppError::validation(NEEDS_PASSPHRASE)
        }
        ZipError::Io(io) => AppError::from(io),
        _ => not_ours(),
    })?;
    let bytes = super::read_capped(entry, MAX_WORKSPACE_BYTES, "workspace file")?;
    String::from_utf8(bytes).map_err(|_| not_ours())
}

/// Reads and checks an export file.
pub fn read_file(path: &Path, current_schema: i64) -> AppResult<WorkspaceFile> {
    read_file_with(path, current_schema, None)
}

/// Like `read_file`, opening a locked export with `pass`.
pub fn read_file_with(
    path: &Path,
    current_schema: i64,
    pass: Option<&str>,
) -> AppResult<WorkspaceFile> {
    let pass = pass.filter(|p| !p.is_empty());
    let text = if is_zip(path)? {
        read_locked(path, pass)?
    } else {
        let mut text = String::new();
        File::open(path)?.read_to_string(&mut text)?;
        text
    };
    let file: WorkspaceFile = serde_json::from_str(&text)
        .map_err(|e| AppError::validation(format!("That is not a NexTaskSpace export ({e})")))?;
    if file.format != FORMAT {
        return Err(AppError::validation(
            "That is not a NexTaskSpace workspace export",
        ));
    }
    if file.schema_version > current_schema {
        return Err(AppError::validation(format!(
            "The file is from a newer NexTaskSpace (schema {}, this app has {current_schema}). Update the app first.",
            file.schema_version
        )));
    }
    Ok(file)
}

fn s<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn n(m: &Map<String, Value>, k: &str) -> i64 {
    m.get(k).and_then(Value::as_i64).unwrap_or(0)
}

/// Loose equality for copied columns (SQLite keeps booleans as 0/1).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Bool(y)) | (Value::Bool(y), Value::Number(x)) => {
            x.as_i64() == Some(i64::from(*y))
        }
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

/// Fields of `incoming` that differ from `existing`, without bookkeeping.
fn diff(
    existing: &Map<String, Value>,
    incoming: &Map<String, Value>,
    skip: &[&str],
) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in incoming {
        if k == "id" || SKIP.contains(&k.as_str()) || skip.contains(&k.as_str()) {
            continue;
        }
        let Some(old) = existing.get(k) else {
            continue;
        };
        if !same(old, v) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// Columns of a file row this database has, for inserting.
fn insertable(
    w: &Writer<'_>,
    table: SyncTable,
    row: &Map<String, Value>,
) -> AppResult<Map<String, Value>> {
    let cols: HashSet<String> = {
        let mut stmt = w.conn().prepare(&format!(
            "SELECT name FROM pragma_table_info('{}')",
            table.name()
        ))?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    Ok(row
        .iter()
        .filter(|(k, _)| {
            cols.contains(k.as_str())
                && !["updated_at", "device_id", "deleted_at"].contains(&k.as_str())
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect())
}

enum Outcome {
    New,
    Updated,
    Skipped,
}

#[derive(Default)]
struct Ran {
    counts: Vec<EntityCounts>,
    collisions: Vec<String>,
    missing_images: u32,
    in_progress: i64,
}

struct Ctx<'a> {
    mode: ImportMode,
    scope: Option<&'a str>,
    save_images: bool,
    /// Where the images are named inside the images zip: `images/` in a
    /// locked export, nothing in the zip next to a JSON file.
    image_prefix: &'a str,
    /// Opens the images of a locked export.
    passphrase: Option<&'a str>,
}

impl Ctx<'_> {
    /// Merge: the newer row wins. Replace: the file wins.
    fn wins(&self, existing: &Map<String, Value>, incoming: &Map<String, Value>) -> bool {
        match self.mode {
            ImportMode::Replace => true,
            ImportMode::Merge => n(incoming, "updated_at") > n(existing, "updated_at"),
        }
    }
}

fn count<'m>(
    counts: &'m mut BTreeMap<&'static str, EntityCounts>,
    entity: &'static str,
) -> &'m mut EntityCounts {
    counts.entry(entity).or_insert_with(|| EntityCounts {
        entity: entity.into(),
        ..Default::default()
    })
}

fn bump(c: &mut EntityCounts, o: &Outcome) {
    match o {
        Outcome::New => c.new += 1,
        Outcome::Updated => c.updated += 1,
        Outcome::Skipped => c.skipped += 1,
    }
}

/// Inserts, updates or skips one row of a plain table.
fn upsert(
    w: &Writer<'_>,
    ctx: &Ctx<'_>,
    table: SyncTable,
    row: &Map<String, Value>,
    skip: &[&str],
) -> AppResult<Outcome> {
    let id = s(row, "id");
    match w.get_row(table, id)? {
        None => {
            {
                w.insert(table, insertable(w, table, row)?)?;
            }
            Ok(Outcome::New)
        }
        Some(existing) => {
            let deleted = existing.get("deleted_at").is_some_and(|v| !v.is_null());
            if !ctx.wins(&existing, row) {
                return Ok(Outcome::Skipped);
            }
            let patch = diff(&existing, row, skip);
            if patch.is_empty() && !deleted {
                return Ok(Outcome::Skipped);
            }
            {
                if deleted {
                    w.restore_deleted(table, id)?;
                }
                if !patch.is_empty() {
                    w.update(table, id, patch)?;
                }
            }
            Ok(Outcome::Updated)
        }
    }
}

/// The plan for importing `file`; with `apply`, also makes the changes.
fn run(
    w: &Writer<'_>,
    file: &WorkspaceFile,
    blobs: &dyn BlobStore,
    images: Option<&Path>,
    ctx: &Ctx<'_>,
) -> AppResult<Ran> {
    let in_scope = |project_id: &str| ctx.scope.is_none_or(|p| p == project_id);
    let projects_in: Vec<&Map<String, Value>> = file
        .projects
        .iter()
        .filter(|p| in_scope(s(p, "id")))
        .collect();
    let tickets_in: Vec<&Map<String, Value>> = file
        .tickets
        .iter()
        .filter(|t| in_scope(s(t, "project_id")))
        .collect();
    let ticket_ids: HashSet<&str> = tickets_in.iter().map(|t| s(t, "id")).collect();
    let project_key: HashMap<&str, &str> = file
        .projects
        .iter()
        .map(|p| (s(p, "id"), s(p, "key")))
        .collect();
    let mut collisions = Vec::new();

    // ---- collisions: keys that belong to a different row here ----
    for p in &projects_in {
        let here: Option<String> = w
            .conn()
            .query_row(
                "SELECT id FROM projects WHERE key = ?1",
                [s(p, "key")],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(other) = here.filter(|h| h != s(p, "id")) {
            let _ = other;
            collisions.push(format!(
                "Project key {} belongs to a different project here",
                s(p, "key")
            ));
        }
    }
    for t in &tickets_in {
        let key = format!(
            "{}-{}",
            project_key.get(s(t, "project_id")).copied().unwrap_or("?"),
            n(t, "number")
        );
        let here: Option<String> = w
            .conn()
            .query_row(
                "SELECT id FROM tickets WHERE project_id = ?1 AND number = ?2",
                rusqlite::params![s(t, "project_id"), n(t, "number")],
                |r| r.get(0),
            )
            .optional()?;
        if here.as_deref().is_some_and(|h| h != s(t, "id")) {
            collisions.push(format!("{key}: a different task already has this key here"));
            continue;
        }
        let same_id: Option<(String, Option<i64>)> = w
            .conn()
            .query_row(
                "SELECT project_id, number FROM tickets WHERE id = ?1",
                [s(t, "id")],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((pid, num)) = same_id
            && (pid != s(t, "project_id") || num != Some(n(t, "number")))
        {
            collisions.push(format!("{key}: this task has a different key here"));
        }
    }
    for l in file.labels.iter().filter(|l| in_scope(s(l, "project_id"))) {
        let here: Option<String> = w
            .conn()
            .query_row(
                "SELECT id FROM labels WHERE project_id = ?1 AND name = ?2 COLLATE NOCASE AND deleted_at IS NULL",
                [s(l, "project_id"), s(l, "name")],
                |r| r.get(0),
            )
            .optional()?;
        if here.as_deref().is_some_and(|h| h != s(l, "id")) {
            collisions.push(format!(
                "Label {} in {} is a different label here",
                s(l, "name"),
                project_key.get(s(l, "project_id")).copied().unwrap_or("?")
            ));
        }
    }
    if !collisions.is_empty() {
        return Ok(Ran {
            collisions,
            ..Ran::default()
        });
    }

    let mut counts: BTreeMap<&'static str, EntityCounts> = BTreeMap::new();

    // ---- plain tables, parents first ----
    for p in &projects_in {
        let o = upsert(w, ctx, SyncTable::Projects, p, &["next_number"])?;
        bump(count(&mut counts, "Projects"), &o);
    }
    for (entity, table, rows) in [
        ("Epics", SyncTable::Epics, &file.epics),
        ("Releases", SyncTable::Releases, &file.releases),
        ("Labels", SyncTable::Labels, &file.labels),
        (
            "Board columns",
            SyncTable::BoardColumns,
            &file.board_columns,
        ),
    ] {
        for r in rows.iter().filter(|r| in_scope(s(r, "project_id"))) {
            let o = upsert(w, ctx, table, r, &[])?;
            bump(count(&mut counts, entity), &o);
        }
    }

    // ---- tickets, through the one mutation path ----
    let mut touched_tickets: Vec<&str> = Vec::new();
    for t in &tickets_in {
        let id = s(t, "id");
        let o = match w.get_row(SyncTable::Tickets, id)? {
            None => {
                {
                    ticket_write::create_imported(w, insertable(w, SyncTable::Tickets, t)?)?;
                }
                Outcome::New
            }
            Some(existing) => {
                let deleted = existing.get("deleted_at").is_some_and(|v| !v.is_null());
                let patch = diff(&existing, t, &["number", "temp_key", "project_id"]);
                if !ctx.wins(&existing, t) || (patch.is_empty() && !deleted) {
                    Outcome::Skipped
                } else {
                    {
                        if deleted {
                            ticket_write::restore(w, id)?;
                        }
                        if !patch.is_empty() {
                            ticket_write::apply(w, id, patch)?;
                        }
                    }
                    Outcome::Updated
                }
            }
        };
        if !matches!(o, Outcome::Skipped) || ctx.mode == ImportMode::Replace {
            touched_tickets.push(id);
        }
        bump(count(&mut counts, "Tasks"), &o);
    }
    // Labels of new and updated tickets (with Replace, all of them) follow the file.
    {
        for id in &touched_tickets {
            let wanted: Vec<String> = file
                .ticket_labels
                .iter()
                .filter(|tl| s(tl, "ticket_id") == *id)
                .map(|tl| s(tl, "label_id").to_string())
                .filter(|l| labels::get_label(w.conn(), l).is_ok())
                .collect();
            ticket_write::set_labels(w, id, &wanted)?;
        }
    }

    // ---- rows that belong to tickets ----
    for c in file
        .comments
        .iter()
        .filter(|c| ticket_ids.contains(s(c, "ticket_id")))
    {
        let o = upsert(w, ctx, SyncTable::Comments, c, &["ticket_id"])?;
        bump(count(&mut counts, "Comments"), &o);
    }
    let mut missing_images = 0;
    let zip_bytes = images
        .filter(|p| p.exists())
        .map(std::fs::read)
        .transpose()?;
    let mut zip = match zip_bytes {
        Some(b) => Some(
            ZipArchive::new(std::io::Cursor::new(b))
                .map_err(|e| AppError::validation(format!("The images zip can't be read ({e})")))?,
        ),
        None => None,
    };
    for a in file
        .attachments
        .iter()
        .filter(|a| ticket_ids.contains(s(a, "ticket_id")))
    {
        let sha = s(a, "sha256");
        if !blobs.exists(sha)? {
            let bytes = zip.as_mut().and_then(|z| {
                let name = format!("{}{sha}", ctx.image_prefix);
                let f = match ctx.passphrase {
                    Some(p) => z.by_name_decrypt(&name, p.as_bytes()),
                    None => z.by_name(&name),
                }
                .ok()?;
                super::read_capped(f, super::MAX_BLOB_BYTES, "image").ok()
            });
            match bytes {
                Some(b) if ctx.save_images => {
                    blobs.put(&b)?;
                }
                Some(_) => {}
                None => missing_images += 1,
            }
        }
        let mut row = a.clone();
        row.remove("file");
        let o = upsert(
            w,
            ctx,
            SyncTable::Attachments,
            &row,
            &["ticket_id", "sha256"],
        )?;
        bump(count(&mut counts, "Attachments"), &o);
    }
    // History and revisions are records: added when missing, never changed.
    let mut revisions: Vec<&Map<String, Value>> = file
        .revisions
        .iter()
        .filter(|r| ticket_ids.contains(s(r, "ticket_id")))
        .collect();
    revisions.sort_by_key(|r| n(r, "at"));
    for r in revisions {
        let o = if w.get_row(SyncTable::TicketRevisions, s(r, "id"))?.is_some() {
            Outcome::Skipped
        } else {
            {
                w.insert_silent(
                    SyncTable::TicketRevisions,
                    insertable(w, SyncTable::TicketRevisions, r)?,
                )?;
            }
            Outcome::New
        };
        bump(count(&mut counts, "Description revisions"), &o);
    }
    let mut history: Vec<&Map<String, Value>> = file
        .history
        .iter()
        .filter(|h| ticket_ids.contains(s(h, "ticket_id")))
        .collect();
    history.sort_by_key(|h| n(h, "at"));
    let mut known: HashSet<String> = HashSet::new();
    for h in history {
        let o = if w.get_row(SyncTable::TicketEvents, s(h, "id"))?.is_some() {
            Outcome::Skipped
        } else {
            {
                let mut row = insertable(w, SyncTable::TicketEvents, h)?;
                // An undo whose original is not here keeps its text, not the link.
                let undone_of = s(h, "undone_of");
                if !undone_of.is_empty()
                    && !known.contains(undone_of)
                    && w.get_row(SyncTable::TicketEvents, undone_of)?.is_none()
                {
                    row.insert("undone_of".into(), Value::Null);
                }
                w.insert_silent(SyncTable::TicketEvents, row)?;
            }
            Outcome::New
        };
        known.insert(s(h, "id").to_string());
        bump(count(&mut counts, "History events"), &o);
    }

    // ---- Replace: what the file does not have goes ----
    if ctx.mode == ImportMode::Replace {
        let file_ids = |rows: &Vec<Map<String, Value>>| -> HashSet<String> {
            rows.iter().map(|r| s(r, "id").to_string()).collect()
        };
        let scope_sql = if ctx.scope.is_some() {
            "AND project_id = ?1"
        } else {
            "AND ?1 IS NULL"
        };
        let live = |table: &str, col_scope: &str| -> AppResult<Vec<String>> {
            let sql = format!("SELECT id FROM {table} WHERE deleted_at IS NULL {col_scope}");
            let mut stmt = w.conn().prepare(&sql)?;
            let rows = stmt.query_map([ctx.scope], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        let keep_t = file_ids(&file.tickets);
        for id in live("tickets", scope_sql)?
            .into_iter()
            .filter(|i| !keep_t.contains(i))
        {
            count(&mut counts, "Tasks").removed += 1;
            {
                ticket_write::delete(w, &id)?;
            }
        }
        for (entity, table, rows) in [
            ("Epics", "epics", &file.epics),
            ("Releases", "releases", &file.releases),
            ("Labels", "labels", &file.labels),
        ] {
            let keep = file_ids(rows);
            for id in live(table, scope_sql)?
                .into_iter()
                .filter(|i| !keep.contains(i))
            {
                count(&mut counts, entity).removed += 1;
                {
                    match table {
                        "labels" => labels::delete_label(w, &id)?,
                        "epics" => crate::services::labels::delete_epic(w, &id)?,
                        _ => crate::services::releases::delete(w, &id)?,
                    }
                }
            }
        }
        let keep = file_ids(&file.board_columns);
        for id in live("board_columns", scope_sql)?
            .into_iter()
            .filter(|i| !keep.contains(i))
        {
            count(&mut counts, "Board columns").removed += 1;
            w.soft_delete_silent(SyncTable::BoardColumns, &id)?;
        }
        if ctx.scope.is_none() {
            let keep = file_ids(&file.projects);
            for id in live("projects", "AND ?1 IS NULL")?
                .into_iter()
                .filter(|i| !keep.contains(i))
            {
                count(&mut counts, "Projects").removed += 1;
                {
                    projects::delete(w, &id)?;
                }
            }
        }
    }

    // Keys are never reused: each project's counter stays past its highest number.
    {
        for p in &projects_in {
            let pid = s(p, "id");
            let top: i64 = w.conn().query_row(
                "SELECT COALESCE(MAX(number), 0) FROM tickets WHERE project_id = ?1",
                [pid],
                |r| r.get(0),
            )?;
            let current = projects::get(w.conn(), pid)
                .map(|x| x.next_number)
                .unwrap_or(1);
            let next = current.max(top + 1).max(n(p, "next_number"));
            if next != current {
                let mut f = Map::new();
                f.insert("next_number".into(), Value::from(next));
                w.update_silent(SyncTable::Projects, pid, f)?;
            }
        }
    }

    let order = [
        "Projects",
        "Epics",
        "Releases",
        "Labels",
        "Board columns",
        "Tasks",
        "Comments",
        "Attachments",
        "Description revisions",
        "History events",
    ];
    let mut out: Vec<EntityCounts> = Vec::new();
    for e in order {
        if let Some(c) = counts.remove(e) {
            out.push(c);
        }
    }
    let in_progress = crate::services::tickets::in_progress_count(w.conn())?;
    Ok(Ran {
        counts: out,
        collisions: Vec::new(),
        missing_images,
        in_progress,
    })
}

fn confirm_text(file: &WorkspaceFile, mode: ImportMode, scope: Option<&str>) -> Option<String> {
    match (mode, scope) {
        (ImportMode::Merge, _) => None,
        (ImportMode::Replace, None) => Some(WORKSPACE_CONFIRM.into()),
        (ImportMode::Replace, Some(p)) => file
            .projects
            .iter()
            .find(|x| s(x, "id") == p)
            .map(|x| s(x, "name").to_string()),
    }
}

fn plan_from(
    file: &WorkspaceFile,
    mode: ImportMode,
    scope: Option<&str>,
    ran: Ran,
    wip_limit: i64,
) -> ImportPlan {
    ImportPlan {
        mode,
        project_id: scope.map(String::from),
        schema_version: file.schema_version,
        exported_at: file.exported_at,
        counts: ran.counts,
        collisions: ran.collisions,
        confirm_text: confirm_text(file, mode, scope),
        file_projects: file
            .projects
            .iter()
            .map(|p| FileProject {
                id: s(p, "id").into(),
                key: s(p, "key").into(),
                name: s(p, "name").into(),
            })
            .collect(),
        notes_skipped: u32::try_from(file.notes.len()).unwrap_or(u32::MAX),
        missing_images: ran.missing_images,
        in_progress_after: ran.in_progress,
        wip_limit,
        backup: None,
    }
}

fn check_scope(file: &WorkspaceFile, scope: Option<&str>) -> AppResult<()> {
    if let Some(p) = scope
        && !file.projects.iter().any(|x| s(x, "id") == p)
    {
        return Err(AppError::validation("That project is not in the file"));
    }
    Ok(())
}

const ROLLBACK: &str = "import dry run";

/// Runs the import in one transaction. A dry run, or one that stops on
/// collisions, is rolled back, so the plan counts exactly what applying does.
#[allow(clippy::too_many_arguments)]
fn execute(
    db: &Db,
    blobs: &dyn BlobStore,
    path: &Path,
    file: &WorkspaceFile,
    mode: ImportMode,
    scope: Option<&str>,
    commit: bool,
    pass: Option<&str>,
) -> AppResult<Ran> {
    // A locked export holds its images; a JSON file has them in a zip beside it.
    let (images, image_prefix) = if is_zip(path)? {
        (path.to_path_buf(), IMAGES_DIR)
    } else {
        (images_path(path), "")
    };
    let ctx = Ctx {
        mode,
        scope,
        save_images: commit,
        image_prefix,
        passphrase: pass,
    };
    let mut out = None;
    let r = db.write(&Actor::Me, |w| {
        let ran = run(w, file, blobs, Some(&images), &ctx)?;
        let keep = commit && ran.collisions.is_empty();
        out = Some(ran);
        if keep {
            Ok(())
        } else {
            Err(AppError::Internal(ROLLBACK.into()))
        }
    });
    match r {
        Ok(()) => {}
        Err(AppError::Internal(m)) if m == ROLLBACK => {}
        Err(e) => return Err(e),
    }
    out.ok_or_else(|| AppError::Internal("the import did not run".into()))
}

fn wip_limit(db: &Db) -> AppResult<i64> {
    db.read(|c| Ok(i64::from(crate::db::settings::load(c)?.wip_limit)))
}

/// Dry run: what an import would do. Changes nothing.
pub fn plan(
    db: &Db,
    blobs: &dyn BlobStore,
    path: &Path,
    mode: ImportMode,
    scope: Option<&str>,
) -> AppResult<ImportPlan> {
    plan_with(db, blobs, path, mode, scope, None)
}

/// Like `plan`, opening a locked export with `pass`.
pub fn plan_with(
    db: &Db,
    blobs: &dyn BlobStore,
    path: &Path,
    mode: ImportMode,
    scope: Option<&str>,
    pass: Option<&str>,
) -> AppResult<ImportPlan> {
    let pass = pass.filter(|p| !p.is_empty());
    let file = read_file_with(path, db.schema_version()?, pass)?;
    check_scope(&file, scope)?;
    let ran = execute(db, blobs, path, &file, mode, scope, false, pass)?;
    Ok(plan_from(&file, mode, scope, ran, wip_limit(db)?))
}

/// Applies an import after checking it again. Replace needs `confirm` to
/// match the plan's confirm text and makes a backup first.
pub fn apply(
    db: &Db,
    blobs: &dyn BlobStore,
    backup_dir: &Path,
    path: &Path,
    mode: ImportMode,
    scope: Option<&str>,
    confirm: Option<&str>,
) -> AppResult<ImportPlan> {
    apply_with(db, blobs, backup_dir, path, mode, scope, confirm, None)
}

/// Like `apply`, opening a locked export with `pass`.
#[allow(clippy::too_many_arguments)]
pub fn apply_with(
    db: &Db,
    blobs: &dyn BlobStore,
    backup_dir: &Path,
    path: &Path,
    mode: ImportMode,
    scope: Option<&str>,
    confirm: Option<&str>,
    pass: Option<&str>,
) -> AppResult<ImportPlan> {
    let pass = pass.filter(|p| !p.is_empty());
    let file = read_file_with(path, db.schema_version()?, pass)?;
    check_scope(&file, scope)?;
    if let Some(want) = confirm_text(&file, mode, scope)
        && confirm.map(str::trim) != Some(want.as_str())
    {
        return Err(AppError::validation(format!("Type {want} to replace")));
    }
    let dry = execute(db, blobs, path, &file, mode, scope, false, pass)?;
    if !dry.collisions.is_empty() {
        return Err(AppError::Conflict(format!(
            "The import stopped: {}",
            dry.collisions.join("; ")
        )));
    }
    let backup = if mode == ImportMode::Replace {
        Some(super::create(
            db,
            blobs,
            backup_dir,
            BackupKind::Safety,
            true,
        )?)
    } else {
        None
    };
    let ran = execute(db, blobs, path, &file, mode, scope, true, pass)?;
    log::info!("imported {} ({mode:?})", path.display());
    let mut p = plan_from(&file, mode, scope, ran, wip_limit(db)?);
    p.backup = backup;
    Ok(p)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
