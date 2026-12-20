//! Backups are zip files you own: a compacted copy of the database
//! (`nextaskspace.db`), a `manifest.json`, and optionally every attachment
//! under `attachments/<sha256>`. Restoring checks the file, shows a preview,
//! makes a safety backup, then swaps the data in.

pub mod export;
pub mod key;
pub mod seal;
pub mod transfer;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, ZipArchive, ZipWriter};

use crate::blob::BlobStore;
use crate::db::{Db, now_ms, settings};
use crate::error::{AppError, AppResult};
use crate::private;

pub const DB_ENTRY: &str = "nextaskspace.db";
pub const MANIFEST_ENTRY: &str = "manifest.json";
pub const PREFIX: &str = "NexTaskSpace-";
const LAST_BACKUP_KEY: &str = "last_backup_at";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackupKind {
    /// "Back up now".
    Manual,
    /// Made on the schedule; the only kind retention deletes.
    Auto,
    /// Made just before a restore.
    Safety,
}

impl BackupKind {
    fn suffix(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Auto => "auto",
            Self::Safety => "before-restore",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Manifest {
    pub app: String,
    pub app_version: String,
    pub schema_version: i64,
    pub device_id: String,
    pub created_at: i64,
    pub kind: BackupKind,
    pub projects: i64,
    pub tickets: i64,
    pub attachments: i64,
    pub includes_attachments: bool,
    /// The database and attachments are encrypted with the backup key. The
    /// manifest is not, so the list can show dates and counts without it.
    #[serde(default)]
    pub encrypted: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BackupInfo {
    pub file_name: String,
    pub path: String,
    pub size: i64,
    pub manifest: Manifest,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct RestorePreview {
    pub backup: BackupInfo,
    pub current_projects: i64,
    pub current_tickets: i64,
    /// Why this file can't be restored, if it can't.
    pub problem: Option<String>,
    /// The backup is encrypted and this computer's key doesn't open it: the
    /// person needs to give the key it was made with.
    pub needs_key: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct StorageInfo {
    pub db_bytes: i64,
    pub attachments_bytes: i64,
    pub attachments_count: i64,
    pub backups_bytes: i64,
    pub backups_count: i64,
    pub backup_dir: String,
    pub last_backup_at: Option<i64>,
}

/// Largest manifest read from a backup.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
/// Largest database restored from a backup.
pub const MAX_DB_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Largest attachment read from a backup or workspace zip.
pub const MAX_BLOB_BYTES: u64 = 64 * 1024 * 1024;

/// Reads at most `limit` bytes; a longer entry is refused rather than read
/// into memory, so a damaged or hostile zip can't exhaust memory or disk.
pub fn read_capped(r: impl Read, limit: u64, what: &str) -> AppResult<Vec<u8>> {
    let mut bytes = Vec::new();
    r.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(AppError::validation(format!(
            "The {what} in this file is too large"
        )));
    }
    Ok(bytes)
}

fn zip_err(e: zip::result::ZipError) -> AppError {
    match e {
        zip::result::ZipError::Io(io) => AppError::from(io),
        other => AppError::validation(format!("Not a readable backup file ({other})")),
    }
}

fn to_i64(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn count(db: &Db, sql: &str) -> AppResult<i64> {
    db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?))
}

/// Live attachment hashes (each blob once).
fn attachment_shas(db: &Db) -> AppResult<Vec<String>> {
    db.read(|c| {
        let mut stmt =
            c.prepare("SELECT DISTINCT sha256 FROM attachments WHERE deleted_at IS NULL")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })
}

/// Default folder: `<data dir>/backups`, unless Settings names another.
pub fn backup_dir(db: &Db, data_dir: &Path) -> AppResult<PathBuf> {
    let s = db.read(settings::load)?;
    Ok(s.backup_dir
        .filter(|d| !d.trim().is_empty())
        .map_or_else(|| data_dir.join("backups"), PathBuf::from))
}

fn file_name(kind: BackupKind, now_ms: i64) -> String {
    let stamp = chrono::DateTime::from_timestamp_millis(now_ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d-%H%M%S")
                .to_string()
        })
        .unwrap_or_else(|| now_ms.to_string());
    format!("{PREFIX}{stamp}-{}.zip", kind.suffix())
}

/// Writes a new backup into `dir` and returns it.
pub fn create(
    db: &Db,
    blobs: &dyn BlobStore,
    dir: &Path,
    kind: BackupKind,
    include_attachments: bool,
) -> AppResult<BackupInfo> {
    fs::create_dir_all(dir)?;
    let now = now_ms();
    let mut name = file_name(kind, now);
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = file_name(kind, now).replace(".zip", &format!("-{n}.zip"));
    }
    let final_path = dir.join(&name);
    let tmp_db = dir.join(format!(".{name}.db.tmp"));
    let tmp_zip = dir.join(format!(".{name}.tmp"));
    let _ = fs::remove_file(&tmp_db);

    // Encrypted unless the database is in memory (tests).
    let key = match db.key_file() {
        Some(file) => Some(key::load_or_create(file)?),
        None => None,
    };
    let result = (|| -> AppResult<()> {
        db.vacuum_into(&tmp_db)?;
        let shas = if include_attachments {
            attachment_shas(db)?
        } else {
            Vec::new()
        };
        let manifest = Manifest {
            encrypted: key.is_some(),
            app: "NexTaskSpace".into(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            schema_version: db.schema_version()?,
            device_id: db.device_id().to_string(),
            created_at: now,
            kind,
            projects: count(db, "SELECT COUNT(*) FROM projects WHERE deleted_at IS NULL")?,
            tickets: count(db, "SELECT COUNT(*) FROM tickets WHERE deleted_at IS NULL")?,
            attachments: i64::try_from(shas.len()).unwrap_or(0),
            includes_attachments: include_attachments,
        };
        let mut zip = ZipWriter::new(File::create(&tmp_zip)?);
        let deflate = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(true);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        // The manifest stays readable; the database and attachments are locked.
        let sealed = |o: SimpleFileOptions| match &key {
            Some(k) => o.with_aes_encryption(AesMode::Aes256, k),
            None => o,
        };
        zip.start_file(MANIFEST_ENTRY, deflate).map_err(zip_err)?;
        zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
        zip.start_file(DB_ENTRY, sealed(deflate)).map_err(zip_err)?;
        std::io::copy(&mut File::open(&tmp_db)?, &mut zip)?;
        for sha in &shas {
            match blobs.get(sha) {
                Ok(bytes) => {
                    // Images are already compressed.
                    zip.start_file(format!("attachments/{sha}"), sealed(stored))
                        .map_err(zip_err)?;
                    zip.write_all(&bytes)?;
                }
                Err(e) => log::warn!("backup: attachment {sha} skipped: {e}"),
            }
        }
        zip.finish().map_err(zip_err)?.sync_all()?;
        private::file(&tmp_zip);
        fs::rename(&tmp_zip, &final_path)?;
        Ok(())
    })();
    let _ = fs::remove_file(&tmp_db);
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp_zip);
        return Err(e);
    }
    db.write(&crate::models::Actor::System, |w| {
        settings::set_raw(
            w.conn(),
            LAST_BACKUP_KEY,
            &serde_json::Value::from(now),
            w.now(),
        )
    })?;
    log::info!("backup written: {}", final_path.display());
    read_info(&final_path)
}

/// Reads a backup's manifest without extracting it.
pub fn read_info(path: &Path) -> AppResult<BackupInfo> {
    let file = File::open(path)?;
    let size = to_i64(file.metadata()?.len());
    let mut zip = ZipArchive::new(file).map_err(zip_err)?;
    let manifest: Manifest = {
        let mut entry = zip
            .by_name(MANIFEST_ENTRY)
            .map_err(|_| AppError::validation("This zip has no NexTaskSpace manifest"))?;
        let bytes = read_capped(&mut entry, MAX_MANIFEST_BYTES, "manifest")?;
        serde_json::from_slice(&bytes)
            .map_err(|_| AppError::validation("The backup's manifest is unreadable"))?
    };
    if zip.index_for_name(DB_ENTRY).is_none() {
        return Err(AppError::validation("This backup has no database in it"));
    }
    Ok(BackupInfo {
        file_name: path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string(),
        path: path.display().to_string(),
        size,
        manifest,
    })
}

/// Backups in `dir`, newest first. Unreadable files are skipped.
pub fn list(dir: &Path) -> AppResult<Vec<BackupInfo>> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<BackupInfo> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(".zip"))
        })
        .filter_map(|p| read_info(&p).ok())
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.manifest.created_at));
    Ok(out)
}

/// Deletes automatic backups beyond the newest `keep`. Manual and safety
/// backups are never deleted. Returns how many were removed.
pub fn prune(dir: &Path, keep: usize) -> AppResult<usize> {
    let autos: Vec<BackupInfo> = list(dir)?
        .into_iter()
        .filter(|b| b.manifest.kind == BackupKind::Auto)
        .collect();
    let mut removed = 0;
    for b in autos.iter().skip(keep) {
        match fs::remove_file(&b.path) {
            Ok(()) => removed += 1,
            Err(e) => log::warn!("could not remove old backup {}: {e}", b.path),
        }
    }
    Ok(removed)
}

/// When the last backup finished, if any.
pub fn last_backup_at(db: &Db) -> AppResult<Option<i64>> {
    Ok(db
        .read(|c| settings::get_raw(c, LAST_BACKUP_KEY))?
        .and_then(|v| v.as_i64()))
}

/// Makes an automatic backup when one is due. Returns it if one was made.
pub fn run_if_due(
    db: &Db,
    blobs: &dyn BlobStore,
    data_dir: &Path,
) -> AppResult<Option<BackupInfo>> {
    let s = db.read(settings::load)?;
    let due_after = i64::from(s.backup_interval_hours) * 3_600_000;
    if last_backup_at(db)?.is_some_and(|t| now_ms() - t < due_after) {
        return Ok(None);
    }
    let dir = backup_dir(db, data_dir)?;
    let info = create(
        db,
        blobs,
        &dir,
        BackupKind::Auto,
        s.backup_include_attachments,
    )?;
    let removed = prune(&dir, s.backup_retention as usize)?;
    if removed > 0 {
        log::info!("removed {removed} old automatic backup(s)");
    }
    Ok(Some(info))
}

/// What to say when an encrypted backup can't be opened with the keys at hand.
const NEEDS_KEY: &str = "This backup is encrypted with a key this computer doesn't have. Enter the backup key it was made with.";

/// The key that opens the backup: the one the person gave, else this
/// computer's. `Ok(None)` for a backup that isn't encrypted; a validation
/// error when no key opens it.
fn opening_key(
    db: &Db,
    zip: &mut ZipArchive<File>,
    manifest: &Manifest,
    given: Option<&str>,
) -> AppResult<Option<String>> {
    if !manifest.encrypted {
        return Ok(None);
    }
    let mut candidates: Vec<String> = Vec::new();
    if let Some(g) = given.filter(|g| !g.trim().is_empty()) {
        candidates.push(key::normalize(g).ok_or_else(|| {
            AppError::validation("That isn't a backup key: it has 64 letters and digits (0-9, a-f)")
        })?);
    } else if let Some(mine) = db.key_file().map(key::load).transpose()?.flatten() {
        candidates.push(mine);
    }
    for k in candidates {
        let opens = zip.by_name_decrypt(DB_ENTRY, k.as_bytes()).is_ok();
        if opens {
            return Ok(Some(k));
        }
    }
    Err(AppError::validation(
        if given.is_some_and(|g| !g.trim().is_empty()) {
            "That key doesn't open this backup."
        } else {
            NEEDS_KEY
        },
    ))
}

pub fn preview(db: &Db, path: &Path) -> AppResult<RestorePreview> {
    preview_with(db, path, None)
}

/// Like `preview`, opening an encrypted backup with `given` (a key the person
/// typed) instead of this computer's key.
pub fn preview_with(db: &Db, path: &Path, given: Option<&str>) -> AppResult<RestorePreview> {
    let backup = read_info(path)?;
    let current = db.schema_version()?;
    let mut needs_key = false;
    let problem = if backup.manifest.app != "NexTaskSpace" {
        Some("This backup was not made by NexTaskSpace.".to_string())
    } else if backup.manifest.schema_version > current {
        Some(format!(
            "This backup is from a newer version of NexTaskSpace ({}). Update the app first.",
            backup.manifest.app_version
        ))
    } else {
        let mut zip = ZipArchive::new(File::open(path)?).map_err(zip_err)?;
        match opening_key(db, &mut zip, &backup.manifest, given) {
            Ok(_) => None,
            Err(AppError::Validation(why)) => {
                needs_key = true;
                Some(why)
            }
            Err(e) => return Err(e),
        }
    };
    Ok(RestorePreview {
        backup,
        current_projects: count(db, "SELECT COUNT(*) FROM projects WHERE deleted_at IS NULL")?,
        current_tickets: count(db, "SELECT COUNT(*) FROM tickets WHERE deleted_at IS NULL")?,
        problem,
        needs_key,
    })
}

/// Replaces all data with the backup's. A safety backup of the current data
/// is written to `safety_dir` first and returned.
pub fn restore(
    db: &Db,
    blobs: &dyn BlobStore,
    path: &Path,
    safety_dir: &Path,
) -> AppResult<BackupInfo> {
    restore_with(db, blobs, path, safety_dir, None)
}

/// Like `restore`, opening an encrypted backup with `given` (a key the person
/// typed) instead of this computer's key. A key that worked becomes this
/// computer's key if it has none yet.
pub fn restore_with(
    db: &Db,
    blobs: &dyn BlobStore,
    path: &Path,
    safety_dir: &Path,
    given: Option<&str>,
) -> AppResult<BackupInfo> {
    let p = preview_with(db, path, given)?;
    if let Some(problem) = p.problem {
        return Err(AppError::validation(problem));
    }
    let mut zip = ZipArchive::new(File::open(path)?).map_err(zip_err)?;
    let opening = opening_key(db, &mut zip, &p.backup.manifest, given)?;
    // Before the safety backup, which would otherwise make a new key here.
    if let (Some(k), Some(file)) = (&opening, db.key_file())
        && let Err(e) = key::adopt_if_missing(file, k)
    {
        log::warn!("restore: could not keep the backup key: {e}");
    }
    let safety = create(db, blobs, safety_dir, BackupKind::Safety, true)?;
    let tmp = safety_dir.join(format!(".restore-{}.db.tmp", now_ms()));
    {
        let mut entry = match &opening {
            Some(k) => zip.by_name_decrypt(DB_ENTRY, k.as_bytes()),
            None => zip.by_name(DB_ENTRY),
        }
        .map_err(zip_err)?;
        let mut out = File::create(&tmp)?;
        private::file(&tmp);
        let copied = std::io::copy(&mut (&mut entry).take(MAX_DB_BYTES + 1), &mut out)?;
        out.sync_all()?;
        if copied > MAX_DB_BYTES {
            drop(out);
            let _ = fs::remove_file(&tmp);
            return Err(AppError::validation(
                "The database in this backup is too large",
            ));
        }
    }
    let swapped = db.restore_from(&tmp);
    let _ = fs::remove_file(&tmp);
    swapped?;
    // Attachments: the store is content-addressed, so existing files are kept.
    for i in 0..zip.len() {
        let name = match zip.name_for_index(i) {
            Some(n) => n.to_string(),
            None => continue,
        };
        let Some(sha) = name.strip_prefix("attachments/").map(str::to_string) else {
            continue;
        };
        if blobs.exists(&sha).unwrap_or(false) {
            continue;
        }
        let entry = match &opening {
            Some(k) => zip.by_index_decrypt(i, k.as_bytes()),
            None => zip.by_index(i),
        };
        let mut entry = entry.map_err(zip_err)?;
        let bytes = match read_capped(&mut entry, MAX_BLOB_BYTES, "attachment") {
            Ok(b) => b,
            Err(e) => {
                log::warn!("restore: skipped attachment {sha}: {e}");
                continue;
            }
        };
        let stored = blobs.put(&bytes)?;
        if stored != sha {
            log::warn!("restore: attachment {sha} did not match its contents; kept as {stored}");
        }
    }
    log::info!("restored from {}", path.display());
    Ok(safety)
}

fn dir_size(dir: &Path) -> (i64, i64) {
    let mut bytes = 0u64;
    let mut files = 0i64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries.filter_map(Result::ok) {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => {
                    bytes += m.len();
                    files += 1;
                }
                Err(_) => {}
            }
        }
    }
    (to_i64(bytes), files)
}

pub fn storage(
    db: &Db,
    db_file: &Path,
    attachments_dir: &Path,
    backups: &Path,
) -> AppResult<StorageInfo> {
    let file_len = |p: &Path| fs::metadata(p).map(|m| to_i64(m.len())).unwrap_or(0);
    let wal = db_file.with_extension("db-wal");
    let (attachments_bytes, attachments_count) = dir_size(attachments_dir);
    let list = list(backups)?;
    Ok(StorageInfo {
        db_bytes: file_len(db_file) + file_len(&wal),
        attachments_bytes,
        attachments_count,
        backups_bytes: list.iter().map(|b| b.size).sum(),
        backups_count: i64::try_from(list.len()).unwrap_or(0),
        backup_dir: backups.display().to_string(),
        last_backup_at: last_backup_at(db)?,
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn zip_entries_are_read_with_a_cap() {
        assert_eq!(read_capped(&b"abcd"[..], 4, "x").unwrap(), b"abcd");
        let err = read_capped(&b"abcde"[..], 4, "manifest").unwrap_err();
        assert!(
            err.to_string()
                .contains("manifest in this file is too large"),
            "{err}"
        );
    }
    use super::*;
    use crate::blob::LocalFsBlobStore;
    use crate::models::{Actor, NewProject, NewTicket};
    use crate::services::{projects, tickets};

    fn seed(db: &Db, key: &str, n: usize) {
        let p = db
            .write(&Actor::Me, |w| {
                projects::create(
                    w,
                    NewProject {
                        key: key.into(),
                        name: key.into(),
                        color: "#4B4FD8".into(),
                        description: None,
                    },
                )
            })
            .unwrap()
            .project;
        for i in 0..n {
            db.write(&Actor::Me, |w| {
                tickets::create(
                    w,
                    NewTicket {
                        project_id: p.id.clone(),
                        title: format!("T{i}"),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        }
    }

    #[test]
    fn backup_restore_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("live.db")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        seed(&db, "PG", 3);
        let sha = blobs.put(b"image bytes").unwrap();
        db.write(&Actor::Me, |w| {
            let t: String = w
                .conn()
                .query_row("SELECT id FROM tickets LIMIT 1", [], |r| r.get(0))?;
            crate::services::detail::add_attachment(
                w,
                crate::services::detail::NewAttachment {
                    ticket_id: &t,
                    sha256: &sha,
                    filename: "a.png",
                    mime: "image/png",
                    size: 11,
                    width: None,
                    height: None,
                },
            )
        })
        .unwrap();

        let backups = dir.path().join("backups");
        let info = create(&db, &blobs, &backups, BackupKind::Manual, true).unwrap();
        assert_eq!(info.manifest.tickets, 3);
        assert_eq!(info.manifest.attachments, 1);
        assert!(last_backup_at(&db).unwrap().is_some());

        // Change the data, lose the blob, then restore.
        seed(&db, "HC", 2);
        fs::remove_dir_all(dir.path().join("blobs")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        let device = db.device_id().to_string();
        let p = preview(&db, Path::new(&info.path)).unwrap();
        assert_eq!((p.current_tickets, p.backup.manifest.tickets), (5, 3));
        assert!(p.problem.is_none());

        let safety = restore(&db, &blobs, Path::new(&info.path), &backups).unwrap();
        assert_eq!(safety.manifest.kind, BackupKind::Safety);
        assert_eq!(safety.manifest.tickets, 5);
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM tickets WHERE deleted_at IS NULL").unwrap(),
            3
        );
        assert!(blobs.exists(&sha).unwrap());
        // The install keeps its own device id.
        let stored = db
            .read(|c| settings::get_raw(c, settings::DEVICE_ID_KEY))
            .unwrap();
        assert_eq!(
            stored.and_then(|v| v.as_str().map(String::from)),
            Some(device)
        );
        // Still writable after the swap, with numbering intact.
        seed(&db, "ZZ", 1);
        assert_eq!(list(&backups).unwrap().len(), 2);
    }

    /// A second computer: its own folder, database and (no) key.
    fn other_computer() -> (tempfile::TempDir, Db, LocalFsBlobStore) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("live.db")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        (dir, db, blobs)
    }

    #[test]
    fn backups_are_encrypted_and_only_the_manifest_is_readable() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("live.db")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        seed(&db, "PG", 2);
        blobs.put(b"secret picture bytes").unwrap();
        let info = create(&db, &blobs, &dir.path().join("b"), BackupKind::Manual, true).unwrap();
        assert!(info.manifest.encrypted);

        // The key file exists beside the database.
        let key = key::load(&dir.path().join(key::KEY_FILE)).unwrap().unwrap();
        // Nothing readable in the file: not the SQLite header, not a table name.
        let raw = fs::read(&info.path).unwrap();
        let has = |needle: &[u8]| raw.windows(needle.len()).any(|w| w == needle);
        assert!(!has(b"SQLite format 3"));
        assert!(!has(b"CREATE TABLE"));
        // The list still works without the key; the database needs it.
        assert_eq!(list(&dir.path().join("b")).unwrap().len(), 1);
        let mut zip = ZipArchive::new(File::open(&info.path).unwrap()).unwrap();
        assert!(zip.by_name(DB_ENTRY).is_err(), "no password, no database");
        assert!(zip.by_name_decrypt(DB_ENTRY, b"wrong").is_err());
        let mut head = [0u8; 15];
        zip.by_name_decrypt(DB_ENTRY, key.as_bytes())
            .unwrap()
            .read_exact(&mut head)
            .unwrap();
        assert_eq!(&head, b"SQLite format 3");
    }

    #[test]
    fn restoring_on_another_computer_needs_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("live.db")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        seed(&db, "PG", 3);
        let sha = blobs.put(b"kept picture").unwrap();
        db.write(&Actor::Me, |w| {
            let t: String = w
                .conn()
                .query_row("SELECT id FROM tickets LIMIT 1", [], |r| r.get(0))?;
            crate::services::detail::add_attachment(
                w,
                crate::services::detail::NewAttachment {
                    ticket_id: &t,
                    sha256: &sha,
                    filename: "a.png",
                    mime: "image/png",
                    size: 12,
                    width: None,
                    height: None,
                },
            )
        })
        .unwrap();
        let info = create(&db, &blobs, &dir.path().join("b"), BackupKind::Manual, true).unwrap();
        let key = key::load(&dir.path().join(key::KEY_FILE)).unwrap().unwrap();
        let path = Path::new(&info.path);

        let (dir2, db2, blobs2) = other_computer();
        // No key here: the preview says so and a restore is refused.
        let p = preview(&db2, path).unwrap();
        assert!(p.needs_key);
        assert!(p.problem.unwrap().contains("backup key"));
        let safety = dir2.path().join("safety");
        assert!(matches!(
            restore(&db2, &blobs2, path, &safety),
            Err(AppError::Validation(_))
        ));
        // Nothing was changed, and no key was made by trying.
        assert_eq!(count(&db2, "SELECT COUNT(*) FROM tickets").unwrap(), 0);
        assert!(
            key::load(&dir2.path().join(key::KEY_FILE))
                .unwrap()
                .is_none()
        );

        // A wrong key is refused; a mistyped one says it isn't a key.
        let wrong = "0".repeat(64);
        let p = preview_with(&db2, path, Some(&wrong)).unwrap();
        assert!(p.needs_key);
        assert!(p.problem.unwrap().contains("doesn't open"));
        let p = preview_with(&db2, path, Some("abc")).unwrap();
        assert!(p.needs_key);
        assert!(p.problem.unwrap().contains("isn't a backup key"));

        // The right key, as pasted with dashes and capitals, restores everything.
        let pasted = key::display(&key).to_uppercase();
        restore_with(&db2, &blobs2, path, &safety, Some(&pasted)).unwrap();
        assert_eq!(
            count(
                &db2,
                "SELECT COUNT(*) FROM tickets WHERE deleted_at IS NULL"
            )
            .unwrap(),
            3
        );
        assert!(blobs2.exists(&sha).unwrap());
        // This computer keeps that key, so its next backups match.
        assert_eq!(
            key::load(&dir2.path().join(key::KEY_FILE))
                .unwrap()
                .as_deref(),
            Some(key.as_str())
        );
        let again = create(
            &db2,
            &blobs2,
            &dir2.path().join("b"),
            BackupKind::Manual,
            false,
        )
        .unwrap();
        assert!(
            preview(&db2, Path::new(&again.path))
                .unwrap()
                .problem
                .is_none()
        );
    }

    #[test]
    fn older_unencrypted_backups_still_restore() {
        // A backup in memory-database mode is not encrypted; one made before
        // encryption existed looks the same (no `encrypted` in its manifest).
        let db = Db::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        seed(&db, "PG", 2);
        let info = create(
            &db,
            &blobs,
            &dir.path().join("b"),
            BackupKind::Manual,
            false,
        )
        .unwrap();
        assert!(!info.manifest.encrypted);
        let old: Manifest = serde_json::from_str(
            r#"{"app":"NexTaskSpace","app_version":"1.0.0","schema_version":1,"device_id":"d","created_at":1,"kind":"manual","projects":1,"tickets":2,"attachments":0,"includes_attachments":false}"#,
        )
        .unwrap();
        assert!(!old.encrypted);
        let p = preview(&db, Path::new(&info.path)).unwrap();
        assert!(!p.needs_key && p.problem.is_none());
        restore(&db, &blobs, Path::new(&info.path), &dir.path().join("b")).unwrap();
    }

    #[test]
    fn prune_keeps_manual_and_newest_auto() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("live.db")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        let backups = dir.path().join("b");
        create(&db, &blobs, &backups, BackupKind::Manual, false).unwrap();
        for _ in 0..4 {
            create(&db, &blobs, &backups, BackupKind::Auto, false).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(prune(&backups, 2).unwrap(), 2);
        let left = list(&backups).unwrap();
        assert_eq!(left.len(), 3);
        assert_eq!(
            left.iter()
                .filter(|b| b.manifest.kind == BackupKind::Manual)
                .count(),
            1
        );
    }

    #[test]
    fn rejects_files_that_are_not_backups() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("live.db")).unwrap();
        let junk = dir.path().join("NexTaskSpace-junk.zip");
        fs::write(&junk, b"not a zip").unwrap();
        assert!(matches!(preview(&db, &junk), Err(AppError::Validation(_))));
        assert!(list(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn newer_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("live.db")).unwrap();
        let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
        let info = create(&db, &blobs, dir.path(), BackupKind::Manual, false).unwrap();
        // Rewrite the manifest with a future schema.
        let mut m = info.manifest.clone();
        m.schema_version += 1;
        let path = dir.path().join("NexTaskSpace-future.zip");
        let mut src = ZipArchive::new(File::open(&info.path).unwrap()).unwrap();
        let mut out = ZipWriter::new(File::create(&path).unwrap());
        out.start_file(MANIFEST_ENTRY, SimpleFileOptions::default())
            .unwrap();
        out.write_all(serde_json::to_string(&m).unwrap().as_bytes())
            .unwrap();
        let at = src.index_for_name(DB_ENTRY).unwrap();
        out.raw_copy_file(src.by_index_raw(at).unwrap()).unwrap();
        out.finish().unwrap();
        let p = preview(&db, &path).unwrap();
        assert!(p.problem.is_some());
        assert!(matches!(
            restore(&db, &blobs, &path, dir.path()),
            Err(AppError::Validation(_))
        ));
    }
}
