//! Exports with filters: which projects, what to include (descriptions,
//! comments, history, images), which statuses and which dates. Formats:
//! JSON, CSV (one row per ticket; comments and history in one cell each,
//! as Markdown with who wrote what) or Markdown files. With images, the
//! export is a zip that holds the image files the text links to.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::Path;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::seal;
use crate::blob::BlobStore;
use crate::db::{Db, now_ms, settings};
use crate::error::{AppError, AppResult};
use crate::models::{ActivityEntry, Comment, TicketStatus, TicketSummary};
use crate::richtext;
use crate::services::{activity, detail, labels, projects, query};

/// Link text for an image that was left out of the export.
const NOT_EXPORTED: &str = "(image not exported)";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExportFormat {
    Json,
    Csv,
    Markdown,
}

/// Which tickets by status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExportStatus {
    #[default]
    Any,
    /// Not done and not cancelled.
    Open,
    Done,
    Cancelled,
}

/// What the date range is checked against.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExportDateField {
    /// Changed, created or done in the range.
    #[default]
    All,
    /// Any change in the range (from its history), or last changed in it.
    Changed,
    Created,
    Done,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExportOptions {
    pub format: ExportFormat,
    /// One project; None for all.
    #[serde(default)]
    #[ts(optional)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub descriptions: bool,
    #[serde(default)]
    pub comments: bool,
    #[serde(default)]
    pub history: bool,
    #[serde(default)]
    pub images: bool,
    #[serde(default)]
    pub status: ExportStatus,
    #[serde(default)]
    pub date_field: ExportDateField,
    /// Start of the range, inclusive (ms). None: no start.
    #[serde(default)]
    #[ts(optional)]
    pub from: Option<i64>,
    /// End of the range, exclusive (ms). None: no end.
    #[serde(default)]
    #[ts(optional)]
    pub to: Option<i64>,
    /// Locks the export with this passphrase (AES-256 zip). None or empty:
    /// not locked.
    #[serde(default)]
    #[ts(optional)]
    pub passphrase: Option<String>,
}

// By hand, so a passphrase can never end up in a log line.
impl std::fmt::Debug for ExportOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExportOptions")
            .field("format", &self.format)
            .field("project_id", &self.project_id)
            .field(
                "locked",
                &self.passphrase.as_ref().is_some_and(|p| !p.is_empty()),
            )
            .finish_non_exhaustive()
    }
}

impl ExportOptions {
    /// The passphrase, if one was given.
    fn pass(&self) -> Option<&str> {
        self.passphrase.as_deref().filter(|p| !p.is_empty())
    }

    /// Markdown, anything with images, and anything locked is a zip.
    pub fn extension(&self) -> &'static str {
        match self.format {
            ExportFormat::Markdown => "zip",
            _ if self.images || self.pass().is_some() => "zip",
            ExportFormat::Json => "json",
            ExportFormat::Csv => "csv",
        }
    }
}

/// What an export with these options would hold.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ExportPreview {
    pub tickets: usize,
    pub projects: usize,
}

struct Data {
    projects: Vec<crate::models::ProjectWithStats>,
    labels: Vec<crate::models::Label>,
    epics: Vec<crate::models::Epic>,
    tickets: Vec<TicketSummary>,
    descriptions: HashMap<String, String>,
    comments: HashMap<String, Vec<Comment>>,
    history: HashMap<String, Vec<ActivityEntry>>,
    mimes: HashMap<String, String>,
    /// Your name, for your comments and changes.
    me: String,
}

/// Ticket ids with a history event in [from, to).
fn changed_between(conn: &Connection, from: i64, to: i64) -> AppResult<HashSet<String>> {
    let mut stmt =
        conn.prepare("SELECT DISTINCT ticket_id FROM ticket_event WHERE at >= ?1 AND at < ?2")?;
    let rows = stmt.query_map([from, to], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The tickets the options select, in key order.
fn select(conn: &Connection, o: &ExportOptions) -> AppResult<Vec<TicketSummary>> {
    let all = query::tickets_where(conn, "ORDER BY p.key, t.number", &[])?;
    let (from, to) = (o.from.unwrap_or(i64::MIN), o.to.unwrap_or(i64::MAX));
    let ranged = o.from.is_some() || o.to.is_some();
    let in_range = |ms: i64| ms >= from && ms < to;
    let changed = if ranged
        && matches!(
            o.date_field,
            ExportDateField::All | ExportDateField::Changed
        ) {
        changed_between(conn, from, to)?
    } else {
        HashSet::new()
    };
    Ok(all
        .into_iter()
        .filter(|t| o.project_id.as_ref().is_none_or(|p| &t.project_id == p))
        .filter(|t| match o.status {
            ExportStatus::Any => true,
            ExportStatus::Open => !t.status.is_closed(),
            ExportStatus::Done => t.status == TicketStatus::Done,
            ExportStatus::Cancelled => t.status == TicketStatus::Cancelled,
        })
        .filter(|t| {
            if !ranged {
                return true;
            }
            let was_changed = || in_range(t.updated_at) || changed.contains(&t.id);
            let was_created = || in_range(t.created_at);
            let was_done = || t.done_at.is_some_and(in_range);
            match o.date_field {
                ExportDateField::All => was_changed() || was_created() || was_done(),
                ExportDateField::Changed => was_changed(),
                ExportDateField::Created => was_created(),
                ExportDateField::Done => was_done(),
            }
        })
        .collect())
}

/// How many tickets, from how many projects, an export would hold.
pub fn preview(db: &Db, o: &ExportOptions) -> AppResult<ExportPreview> {
    db.read(|c| {
        let t = select(c, o)?;
        let projects: HashSet<&str> = t.iter().map(|t| t.project_id.as_str()).collect();
        Ok(ExportPreview {
            tickets: t.len(),
            projects: projects.len(),
        })
    })
}

fn load(conn: &Connection, o: &ExportOptions) -> AppResult<Data> {
    let today = crate::services::local_today();
    let tickets = select(conn, o)?;
    let with_tickets: HashSet<&str> = tickets.iter().map(|t| t.project_id.as_str()).collect();
    let projects: Vec<_> = projects::list_with_stats(conn, &today, now_ms())?
        .into_iter()
        .filter(|p| with_tickets.contains(p.project.id.as_str()))
        .collect();
    let mut epics = Vec::new();
    let mut project_labels = Vec::new();
    for p in &projects {
        epics.extend(labels::list_epics(conn, &p.project.id)?);
        project_labels.extend(labels::list_labels(conn, Some(&p.project.id))?);
    }
    let ids: HashSet<&str> = tickets.iter().map(|t| t.id.as_str()).collect();
    let mut descriptions = HashMap::new();
    if o.descriptions {
        let mut stmt = conn.prepare(
            "SELECT id, description_json FROM tickets WHERE deleted_at IS NULL AND description_json IS NOT NULL",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, d) = row?;
            if ids.contains(id.as_str()) {
                descriptions.insert(id, d);
            }
        }
    }
    let mut comments = HashMap::new();
    let mut history = HashMap::new();
    for t in &tickets {
        if o.comments {
            let c = detail::list_comments(conn, &t.id)?;
            if !c.is_empty() {
                comments.insert(t.id.clone(), c);
            }
        }
        if o.history {
            let h = activity::for_ticket(conn, &t.id)?;
            if !h.is_empty() {
                history.insert(t.id.clone(), h);
            }
        }
    }
    let mut mimes = HashMap::new();
    {
        let mut stmt =
            conn.prepare("SELECT sha256, mime FROM attachments WHERE deleted_at IS NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (sha, mime) = row?;
            mimes.insert(sha, mime);
        }
    }
    let me = settings::load(conn)?.display_name;
    Ok(Data {
        projects,
        labels: project_labels,
        epics,
        tickets,
        descriptions,
        comments,
        history,
        mimes,
        me: if me.trim().is_empty() {
            "Me".into()
        } else {
            me
        },
    })
}

fn parse(json: Option<&String>) -> Value {
    json.and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null)
}

fn md(json: Option<&String>, url: &dyn Fn(&str) -> String) -> String {
    match parse(json) {
        Value::Null => String::new(),
        v => richtext::to_markdown(&v, url),
    }
}

/// Who wrote a comment.
fn comment_author(d: &Data, c: &Comment) -> String {
    if c.is_agent {
        format!("{} (agent)", c.author)
    } else {
        d.me.clone()
    }
}

/// Who made a change, from an activity actor.
fn actor_name(d: &Data, actor: &str) -> String {
    match actor {
        "me" | "user" => d.me.clone(),
        "cli" => "wb (command line)".into(),
        "system" => "System".into(),
        a => match a.strip_prefix("agent:") {
            Some(name) => format!("{name} (agent)"),
            None => a.to_string(),
        },
    }
}

/// A ticket's comments as Markdown: who, when, then the text with its
/// tables, code and image links.
fn comments_md(d: &Data, id: &str, url: &dyn Fn(&str) -> String, heading: &str) -> Vec<String> {
    d.comments
        .get(id)
        .map(|cs| {
            cs.iter()
                .map(|c| {
                    let edited = c
                        .edited_at
                        .map(|e| format!(" (edited {})", iso(e)))
                        .unwrap_or_default();
                    format!(
                        "{heading}{}, {}{edited}\n\n{}",
                        comment_author(d, c),
                        iso(c.created_at),
                        md(Some(&c.body_json), url)
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A ticket's history, oldest first: "when · who · what".
fn history_lines(d: &Data, id: &str) -> Vec<String> {
    d.history
        .get(id)
        .map(|h| {
            h.iter()
                .map(|e| {
                    format!(
                        "{} · {} · {}{}",
                        iso(e.ts),
                        actor_name(d, &e.actor),
                        e.summary,
                        if e.undone_at.is_some() {
                            " (undone)"
                        } else {
                            ""
                        }
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Image hashes the exported text links to.
fn used_images(d: &Data) -> Vec<String> {
    let mut used = Vec::new();
    let mut scan = |s: &str| {
        for (i, _) in s.match_indices("\"sha256\":\"") {
            let start = i + 10;
            if let Some(sha) = s.get(start..start + 64) {
                used.push(sha.to_string());
            }
        }
    };
    for doc in d.descriptions.values() {
        scan(doc);
    }
    for cs in d.comments.values() {
        for c in cs {
            scan(&c.body_json);
        }
    }
    used.sort();
    used.dedup();
    used
}

fn image_url(d: &Data, prefix: &str, sha: &str) -> String {
    let ext = d.mimes.get(sha).map_or("bin", |m| ext_for(m));
    format!("{prefix}{sha}.{ext}")
}

fn zip_err(e: zip::result::ZipError) -> AppError {
    AppError::Internal(format!("zip: {e}"))
}

/// Adds the linked images to a zip under `folder`.
fn add_images(
    zip: &mut ZipWriter<File>,
    d: &Data,
    blobs: &dyn BlobStore,
    folder: &str,
    pass: Option<&str>,
) -> AppResult<()> {
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for sha in used_images(d) {
        if let Ok(bytes) = blobs.get(&sha) {
            zip.start_file(image_url(d, folder, &sha), seal::lock(stored, pass))
                .map_err(zip_err)?;
            zip.write_all(&bytes)?;
        }
    }
    Ok(())
}

/// Writes an export to `dest`. Returns the number of tickets written.
pub fn export(db: &Db, blobs: &dyn BlobStore, o: &ExportOptions, dest: &Path) -> AppResult<usize> {
    seal::check(o.passphrase.as_deref())?;
    let data = db.read(|c| load(c, o))?;
    let tmp = dest.with_extension(format!("{}.tmp", o.extension()));
    let result = write(&data, o, blobs, &tmp);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, dest)?;
    log::info!(
        "exported {} tasks as {:?} to {}",
        data.tickets.len(),
        o.format,
        dest.display()
    );
    Ok(data.tickets.len())
}

fn write(d: &Data, o: &ExportOptions, blobs: &dyn BlobStore, path: &Path) -> AppResult<()> {
    if o.format == ExportFormat::Markdown {
        return write_markdown(d, o, blobs, path);
    }
    let (name, folder) = match o.format {
        ExportFormat::Json => ("tickets.json", "attachments/"),
        _ => ("tickets.csv", "images/"),
    };
    let url = |sha: &str| {
        if o.images {
            image_url(d, folder, sha)
        } else {
            NOT_EXPORTED.to_string()
        }
    };
    let main = match o.format {
        ExportFormat::Json => json_bytes(d, o, &url)?,
        _ => csv_bytes(d, o, &url),
    };
    if o.images || o.pass().is_some() {
        let pass = o.pass();
        let mut zip = ZipWriter::new(File::create(path)?);
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(name, seal::lock(deflate, pass))
            .map_err(zip_err)?;
        zip.write_all(&main)?;
        if o.images {
            add_images(&mut zip, d, blobs, folder, pass)?;
        }
        zip.finish().map_err(zip_err)?.sync_all()?;
    } else {
        let mut f = File::create(path)?;
        f.write_all(&main)?;
        f.sync_all()?;
    }
    Ok(())
}

fn json_bytes(d: &Data, o: &ExportOptions, url: &dyn Fn(&str) -> String) -> AppResult<Vec<u8>> {
    let tickets: Vec<Value> = d
        .tickets
        .iter()
        .map(|t| {
            let mut v = serde_json::to_value(t).unwrap_or(Value::Null);
            if let Value::Object(m) = &mut v {
                if o.descriptions {
                    let desc = d.descriptions.get(&t.id);
                    m.insert("description_markdown".into(), Value::from(md(desc, url)));
                    m.insert("description_json".into(), parse(desc));
                }
                if o.comments {
                    let comments: Vec<Value> = d
                        .comments
                        .get(&t.id)
                        .map(|cs| {
                            cs.iter()
                                .map(|c| {
                                    json!({
                                        "author": comment_author(d, c), "is_agent": c.is_agent,
                                        "created_at": c.created_at, "edited_at": c.edited_at,
                                        "body_markdown": md(Some(&c.body_json), url),
                                        "body_json": parse(Some(&c.body_json)),
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    m.insert("comments".into(), Value::Array(comments));
                }
                if o.history {
                    let h: Vec<Value> = d
                        .history
                        .get(&t.id)
                        .map(|h| {
                            h.iter()
                                .map(|e| {
                                    json!({
                                        "at": e.ts, "who": actor_name(d, &e.actor),
                                        "what": e.summary, "undone_at": e.undone_at,
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    m.insert("history".into(), Value::Array(h));
                }
            }
            v
        })
        .collect();
    let doc = json!({
        "format": "nextaskspace-export",
        "version": 2,
        "app_version": env!("CARGO_PKG_VERSION"),
        "exported_at": now_ms(),
        "filters": o,
        "projects": d.projects.iter().map(|p| &p.project).collect::<Vec<_>>(),
        "labels": d.labels,
        "epics": d.epics,
        "tickets": tickets,
    });
    Ok(serde_json::to_vec_pretty(&doc)?)
}

/// RFC 4180 field; cells that a spreadsheet would run as a formula get a
/// leading apostrophe.
fn csv_field(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn csv_bytes(d: &Data, o: &ExportOptions, url: &dyn Fn(&str) -> String) -> Vec<u8> {
    let epic_title: HashMap<&str, &str> = d
        .epics
        .iter()
        .map(|e| (e.id.as_str(), e.title.as_str()))
        .collect();
    let mut head = String::from(
        "Key,Title,Project,Status,Priority,Type,Epic,Labels,Estimate (min),Due,Blocked,Parked,Created,Updated,Done",
    );
    if o.descriptions {
        head.push_str(",Description");
    }
    if o.comments {
        head.push_str(",Comments");
    }
    if o.history {
        head.push_str(",History");
    }
    let mut out = head + "\r\n";
    for t in &d.tickets {
        let labels: Vec<&str> = t.labels.iter().map(|l| l.name.as_str()).collect();
        let mut row = vec![
            t.key.clone(),
            t.title.clone(),
            t.project_name.clone(),
            t.status.as_str().to_string(),
            t.priority.as_str().to_string(),
            t.ticket_type.as_str().to_string(),
            t.epic_id
                .as_deref()
                .and_then(|e| epic_title.get(e))
                .map(ToString::to_string)
                .unwrap_or_default(),
            labels.join("; "),
            t.estimate_minutes
                .map(|m| m.to_string())
                .unwrap_or_default(),
            t.due_date.clone().unwrap_or_default(),
            if t.blocked { "yes" } else { "no" }.into(),
            if t.parked { "yes" } else { "no" }.into(),
            iso(t.created_at),
            iso(t.updated_at),
            t.done_at.map(iso).unwrap_or_default(),
        ];
        if o.descriptions {
            row.push(md(d.descriptions.get(&t.id), url));
        }
        if o.comments {
            row.push(comments_md(d, &t.id, url, "").join("\n\n---\n\n"));
        }
        if o.history {
            row.push(history_lines(d, &t.id).join("\n"));
        }
        let cells: Vec<String> = row.iter().map(|c| csv_field(c)).collect();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    // A BOM so Excel reads UTF-8.
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend_from_slice(out.as_bytes());
    bytes
}

fn ext_for(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        _ => "bin",
    }
}

/// A file or folder name safe on Windows, macOS and Linux.
fn safe_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '-'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    cleaned.trim().trim_end_matches('.').to_string()
}

fn write_markdown(
    d: &Data,
    o: &ExportOptions,
    blobs: &dyn BlobStore,
    path: &Path,
) -> AppResult<()> {
    let mut zip = ZipWriter::new(File::create(path)?);
    let pass = o.pass();
    let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let locked = seal::lock(deflate, pass);
    let url = |sha: &str| {
        if o.images {
            image_url(d, "../attachments/", sha)
        } else {
            NOT_EXPORTED.to_string()
        }
    };

    let mut index = String::from("# NexTaskSpace export\n\n");
    for p in &d.projects {
        let pr = &p.project;
        let folder = safe_name(&format!("{} {}", pr.key, pr.name));
        let tickets: Vec<&TicketSummary> =
            d.tickets.iter().filter(|t| t.project_id == pr.id).collect();
        index.push_str(&format!(
            "## {} ({}, {})\n\n",
            pr.name,
            pr.key,
            pr.status.as_str()
        ));
        for t in tickets {
            let file = format!("{}.md", safe_name(&format!("{} {}", t.key, t.title)));
            index.push_str(&format!(
                "- [{} {}](<{folder}/{file}>) · {}\n",
                t.key,
                t.title.replace(['[', ']'], ""),
                t.status.as_str()
            ));
            let mut body = format!("# {} {}\n\n", t.key, t.title);
            body.push_str(&format!(
                "- Status: {}\n- Priority: {}\n- Type: {}\n",
                t.status.as_str(),
                t.priority.as_str(),
                t.ticket_type.as_str()
            ));
            if let Some(due) = &t.due_date {
                body.push_str(&format!("- Due: {due}\n"));
            }
            if !t.labels.is_empty() {
                let l: Vec<&str> = t.labels.iter().map(|l| l.name.as_str()).collect();
                body.push_str(&format!("- Labels: {}\n", l.join(", ")));
            }
            body.push_str(&format!("- Created: {}\n", iso(t.created_at)));
            if let Some(done) = t.done_at {
                body.push_str(&format!("- Done: {}\n", iso(done)));
            }
            let text = md(d.descriptions.get(&t.id), &url);
            if !text.is_empty() {
                body.push_str("\n## Description\n\n");
                body.push_str(&text);
                body.push('\n');
            }
            let comments = comments_md(d, &t.id, &url, "### ");
            if !comments.is_empty() {
                body.push_str("\n## Comments\n");
                for c in comments {
                    body.push('\n');
                    body.push_str(&c);
                    body.push('\n');
                }
            }
            let history = history_lines(d, &t.id);
            if !history.is_empty() {
                body.push_str("\n## History\n\n");
                for h in history {
                    body.push_str(&format!("- {h}\n"));
                }
            }
            zip.start_file(format!("{folder}/{file}"), locked)
                .map_err(zip_err)?;
            zip.write_all(body.as_bytes())?;
        }
        index.push('\n');
    }
    zip.start_file("README.md", locked).map_err(zip_err)?;
    zip.write_all(index.as_bytes())?;
    if o.images {
        add_images(&mut zip, d, blobs, "attachments/", pass)?;
    }
    zip.finish().map_err(zip_err)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::blob::LocalFsBlobStore;
    use crate::models::{Actor, NewProject, NewTicket, TicketPatch};
    use crate::services::{detail, tickets};
    use std::io::Read;

    fn opts(format: ExportFormat) -> ExportOptions {
        ExportOptions {
            format,
            project_id: None,
            descriptions: true,
            comments: true,
            history: false,
            images: false,
            status: ExportStatus::Any,
            date_field: ExportDateField::All,
            from: None,
            to: None,
            passphrase: None,
        }
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        db: Db,
        blobs: LocalFsBlobStore,
        path: std::path::PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("x.db")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("b")).unwrap();
        let path = dir.path().to_path_buf();
        Fixture {
            _dir: dir,
            db,
            blobs,
            path,
        }
    }

    fn project(db: &Db, key: &str) -> String {
        db.write(&Actor::Me, |w| {
            projects::create(
                w,
                NewProject {
                    key: key.into(),
                    name: format!("{key} project"),
                    color: "#4B4FD8".into(),
                    description: None,
                },
            )
        })
        .unwrap()
        .project
        .id
    }

    fn ticket(db: &Db, project_id: &str, title: &str) -> String {
        db.write(&Actor::Me, |w| {
            tickets::create(
                w,
                NewTicket {
                    project_id: project_id.into(),
                    title: title.into(),
                    ..Default::default()
                },
            )
        })
        .unwrap()
        .id
    }

    /// Sets the dates directly, for date-filter tests.
    fn dates(db: &Db, id: &str, created: i64, updated: i64, done: Option<i64>) {
        db.read(|c| {
            c.execute(
                "UPDATE tickets SET created_at = ?2, updated_at = ?3, done_at = ?4 WHERE id = ?1",
                rusqlite::params![id, created, updated, done],
            )?;
            c.execute("DELETE FROM ticket_event WHERE ticket_id = ?1", [id])?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn csv_quotes_and_defuses_formulas() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("=SUM(A1)"), "'=SUM(A1)");
    }

    #[test]
    fn a_passphrase_locks_every_format_into_a_zip() {
        let f = fixture();
        let p = project(&f.db, "PG");
        ticket(&f.db, &p, "Locked export");
        let pass = "correct horse battery";
        // Short passphrases are refused before anything is written.
        let mut o = opts(ExportFormat::Json);
        o.passphrase = Some("short".into());
        let dest = f.path.join("locked.zip");
        assert!(export(&f.db, &f.blobs, &o, &dest).is_err());
        assert!(!dest.exists());

        for format in [
            ExportFormat::Json,
            ExportFormat::Csv,
            ExportFormat::Markdown,
        ] {
            let mut o = opts(format);
            o.passphrase = Some(pass.into());
            assert_eq!(o.extension(), "zip", "{format:?} is a zip when locked");
            let n = export(&f.db, &f.blobs, &o, &dest).unwrap();
            assert!(n > 0);
            let mut z = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
            assert!(!z.is_empty());
            for i in 0..z.len() {
                let name = z.name_for_index(i).unwrap().to_string();
                assert!(z.by_index(i).is_err(), "{name} needs the passphrase");
                assert!(
                    z.by_index_decrypt(i, b"wrong passphrase").is_err(),
                    "{name} refuses a wrong one"
                );
                let mut text = Vec::new();
                z.by_index_decrypt(i, pass.as_bytes())
                    .unwrap()
                    .read_to_end(&mut text)
                    .unwrap();
                assert!(!text.is_empty());
            }
        }
        // Without a passphrase nothing changes: still a plain file.
        let mut plain = opts(ExportFormat::Csv);
        plain.passphrase = Some(String::new());
        assert_eq!(plain.extension(), "csv");
        // The passphrase never shows in the debug text.
        let mut o = opts(ExportFormat::Json);
        o.passphrase = Some(pass.into());
        assert!(!format!("{o:?}").contains(pass));
    }

    #[test]
    fn exports_all_three_formats() {
        let f = fixture();
        let p = project(&f.db, "PG");
        let t = ticket(&f.db, &p, "Export, \"quoted\"");
        let desc = richtext::from_markdown("Some **bold** text").to_string();
        f.db.write(&Actor::Me, |w| {
            tickets::update(
                w,
                &t,
                TicketPatch {
                    description_json: Some(Some(desc.clone())),
                    ..Default::default()
                },
            )
        })
        .unwrap();

        let json_path = f.path.join("e.json");
        assert_eq!(
            export(&f.db, &f.blobs, &opts(ExportFormat::Json), &json_path).unwrap(),
            1
        );
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
        assert_eq!(
            v["tickets"][0]["description_markdown"],
            "Some **bold** text"
        );
        assert_eq!(v["projects"][0]["key"], "PG");

        let csv_path = f.path.join("e.csv");
        export(&f.db, &f.blobs, &opts(ExportFormat::Csv), &csv_path).unwrap();
        let csv = std::fs::read_to_string(&csv_path).unwrap();
        assert!(
            csv.contains("PG-1,\"Export, \"\"quoted\"\"\",PG project,backlog"),
            "{csv}"
        );

        let md_path = f.path.join("e.zip");
        export(&f.db, &f.blobs, &opts(ExportFormat::Markdown), &md_path).unwrap();
        let mut z = zip::ZipArchive::new(File::open(&md_path).unwrap()).unwrap();
        let names: Vec<String> = (0..z.len())
            .map(|i| z.by_index(i).unwrap().name().to_string())
            .collect();
        assert!(names.contains(&"README.md".to_string()));
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("PG PG project/PG-1 Export, -quoted-")),
            "{names:?}"
        );
    }

    #[test]
    fn filters_by_project_status_and_dates() {
        let f = fixture();
        let a = project(&f.db, "AA");
        let b = project(&f.db, "BB");
        let day = 86_400_000;
        // AA-1 created day 1, changed day 5. AA-2 created and done day 10.
        // BB-1 created day 1, untouched since.
        let a1 = ticket(&f.db, &a, "Old");
        let a2 = ticket(&f.db, &a, "Done");
        let b1 = ticket(&f.db, &b, "Other");
        f.db.read(|c| {
            c.execute("UPDATE tickets SET status = 'done' WHERE id = ?1", [&a2])?;
            Ok(())
        })
        .unwrap();
        dates(&f.db, &a1, day, 5 * day, None);
        dates(&f.db, &a2, 10 * day, 10 * day, Some(10 * day));
        dates(&f.db, &b1, day, day, None);
        let keys = |o: &ExportOptions| -> Vec<String> {
            f.db.read(|c| select(c, o))
                .unwrap()
                .into_iter()
                .map(|t| t.key)
                .collect()
        };

        let mut o = opts(ExportFormat::Csv);
        assert_eq!(keys(&o), ["AA-1", "AA-2", "BB-1"]);
        o.project_id = Some(a.clone());
        assert_eq!(keys(&o), ["AA-1", "AA-2"]);
        o.status = ExportStatus::Open;
        assert_eq!(keys(&o), ["AA-1"]);
        o.status = ExportStatus::Done;
        assert_eq!(keys(&o), ["AA-2"]);

        // Day 5 only: AA-1 changed that day.
        let mut o = opts(ExportFormat::Csv);
        (o.from, o.to) = (Some(5 * day), Some(6 * day));
        assert_eq!(keys(&o), ["AA-1"]);
        o.date_field = ExportDateField::Created;
        assert!(keys(&o).is_empty());
        // Day 1 to 2: created that day (All and Created), nothing done.
        (o.from, o.to) = (Some(day), Some(2 * day));
        assert_eq!(keys(&o), ["AA-1", "BB-1"]);
        o.date_field = ExportDateField::Done;
        assert!(keys(&o).is_empty());
        o.date_field = ExportDateField::All;
        assert_eq!(keys(&o), ["AA-1", "BB-1"]);
        // Any change recorded in history counts as Changed, not only the latest.
        f.db.read(|c| {
            c.execute(
                "INSERT INTO ticket_event (id, ticket_id, at, actor, field, batch_id, created_at, updated_at, device_id) VALUES ('e1', ?1, ?2, 'user', 'title', 'b1', ?2, ?2, 'd')",
                rusqlite::params![a2, 3 * day],
            )?;
            Ok(())
        })
        .unwrap();
        o.date_field = ExportDateField::Changed;
        (o.from, o.to) = (Some(3 * day), Some(4 * day));
        assert_eq!(keys(&o), ["AA-2"]);

        let p = preview(&f.db, &opts(ExportFormat::Json)).unwrap();
        assert_eq!((p.tickets, p.projects), (3, 2));
    }

    #[test]
    fn csv_puts_comments_with_authors_and_rich_text_in_one_cell() {
        let f = fixture();
        let p = project(&f.db, "PG");
        let t = ticket(&f.db, &p, "Rich");
        let sha = f.blobs.put(b"\x89PNG fake").unwrap();
        f.db.write(&Actor::Me, |w| {
            detail::add_attachment(
                w,
                detail::NewAttachment {
                    ticket_id: &t,
                    sha256: &sha,
                    filename: "shot.png",
                    mime: "image/png",
                    size: 9,
                    width: None,
                    height: None,
                },
            )?;
            let body = richtext::from_markdown(&format!(
                "| A | B |\n|---|---|\n| 1 | 2 |\n\n```\ncode()\n```\n\n![shot](attachments/{sha})"
            ))
            .to_string();
            detail::add_comment(w, &t, &body, "me")?;
            detail::add_comment(
                w,
                &t,
                &richtext::from_markdown("Agent note").to_string(),
                "Claude",
            )
        })
        .unwrap();
        let mut o = opts(ExportFormat::Csv);
        o.history = true;

        // Without images: one CSV, the image link says it was left out.
        let csv_path = f.path.join("c.csv");
        export(&f.db, &f.blobs, &o, &csv_path).unwrap();
        let csv = std::fs::read_to_string(&csv_path).unwrap();
        assert!(csv.contains(",Description,Comments,History\r\n"), "{csv}");
        assert!(csv.contains("| A | B |"), "{csv}");
        assert!(csv.contains("code()"), "{csv}");
        assert!(csv.contains("(agent)"), "{csv}");
        assert!(csv.contains(NOT_EXPORTED), "{csv}");

        // With images: a zip with the CSV and the image it links to.
        o.images = true;
        assert_eq!(o.extension(), "zip");
        let zip_path = f.path.join("c.zip");
        export(&f.db, &f.blobs, &o, &zip_path).unwrap();
        let mut z = zip::ZipArchive::new(File::open(&zip_path).unwrap()).unwrap();
        let img = format!("images/{sha}.png");
        assert!(z.by_name(&img).is_ok());
        let mut inner = String::new();
        std::io::Read::read_to_string(&mut z.by_name("tickets.csv").unwrap(), &mut inner).unwrap();
        assert!(inner.contains(&img), "{inner}");
    }
}
