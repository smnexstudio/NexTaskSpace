//! SQLite access. One connection behind a mutex: this is a single-user desktop
//! app and the single-instance plugin guarantees one process owns the file.
//!
//! Every write goes through [`Db::write`], which hands out a [`Writer`]. The
//! writer applies the change, appends field-level rows to `change_log` (for sync)
//! and a row to `activity_log` (for the timeline and Undo) inside the same
//! IMMEDIATE transaction, so nothing can bypass the logs.

pub mod settings;
pub(crate) mod values;

use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Condvar, Mutex};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{Map, Value};

use crate::error::{AppError, AppResult};
use crate::models::Actor;
use values::{json_to_sql, row_to_json};

mod embedded {
    refinery::embed_migrations!("migrations");
}

/// Tables that sync between devices. The list is closed so table names in
/// generated SQL can never come from user input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTable {
    Projects,
    Epics,
    Tickets,
    Labels,
    TicketLabels,
    Comments,
    Attachments,
    TodayPlan,
    Releases,
    Notes,
    TicketEvents,
    TicketRevisions,
    BoardColumns,
}

impl SyncTable {
    pub const ALL: [SyncTable; 13] = [
        SyncTable::Projects,
        SyncTable::Epics,
        SyncTable::Tickets,
        SyncTable::Labels,
        SyncTable::TicketLabels,
        SyncTable::Comments,
        SyncTable::Attachments,
        SyncTable::TodayPlan,
        SyncTable::Releases,
        SyncTable::Notes,
        SyncTable::TicketEvents,
        SyncTable::TicketRevisions,
        SyncTable::BoardColumns,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SyncTable::Projects => "projects",
            SyncTable::Epics => "epics",
            SyncTable::Tickets => "tickets",
            SyncTable::Labels => "labels",
            SyncTable::TicketLabels => "ticket_labels",
            SyncTable::Comments => "comments",
            SyncTable::Attachments => "attachments",
            SyncTable::TodayPlan => "today_plan",
            SyncTable::Releases => "releases",
            SyncTable::Notes => "notes",
            SyncTable::TicketEvents => "ticket_event",
            SyncTable::TicketRevisions => "ticket_revision",
            SyncTable::BoardColumns => "board_columns",
        }
    }

    /// The table with this name, if it is one that syncs.
    pub fn from_name(name: &str) -> Option<SyncTable> {
        SyncTable::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Singular entity name used in `activity_log.entity`.
    pub fn entity(self) -> &'static str {
        match self {
            SyncTable::Projects => "project",
            SyncTable::Epics => "epic",
            SyncTable::Tickets => "ticket",
            SyncTable::Labels => "label",
            SyncTable::TicketLabels => "ticket_label",
            SyncTable::Comments => "comment",
            SyncTable::Attachments => "attachment",
            SyncTable::TodayPlan => "today_plan",
            SyncTable::Releases => "release",
            SyncTable::Notes => "note",
            SyncTable::TicketEvents => "ticket_event",
            SyncTable::TicketRevisions => "ticket_revision",
            SyncTable::BoardColumns => "board_column",
        }
    }
}

/// Columns the writer manages itself; callers may not set them in a patch.
const MANAGED: [&str; 4] = ["id", "updated_at", "device_id", "deleted_at"];

pub fn now_ms() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

fn check_ident(name: &str) -> AppResult<()> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(AppError::Internal(format!("invalid column name: {name}")))
    }
}

/// Applies pending migrations with foreign keys off, as SQLite requires for
/// rebuilding a table that others reference (a migration runs inside a
/// transaction, where the pragma has no effect), then checks every reference
/// still holds and turns foreign keys back on.
fn migrate(conn: &mut Connection) -> AppResult<()> {
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    let ran = embedded::migrations::runner().run(conn);
    let broken: Option<String> = conn
        .query_row("PRAGMA foreign_key_check", [], |r| r.get(0))
        .optional()?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    ran?;
    if let Some(table) = broken {
        return Err(AppError::Internal(format!(
            "migration left a broken reference in {table}"
        )));
    }
    Ok(())
}

pub struct Db {
    conn: Mutex<Connection>,
    device_id: String,
    /// Counts commits made through this `Db`, so the live-refresh watcher
    /// can wake as soon as one lands instead of waiting for its next check.
    commits: Mutex<u64>,
    committed: Condvar,
    /// The newest change time seen, from this device or a synced one. Writes
    /// are stamped after it, so a change made here always counts as newer
    /// than everything already known, even if another device's clock runs
    /// slightly ahead.
    clock: AtomicI64,
    /// Where this database's backup key is kept: beside the database file.
    /// None for a database in memory, whose backups are not encrypted.
    key_file: Option<std::path::PathBuf>,
}

impl Db {
    /// Opens (or creates) the database file, applies pragmas and migrations,
    /// and makes sure a device id exists.
    pub fn open(path: &Path) -> AppResult<Self> {
        let key_file = path
            .parent()
            .map(|dir| dir.join(crate::backup::key::KEY_FILE));
        Self::init(Connection::open(path)?, key_file)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?, None)
    }

    /// The backup key file, if this database has one.
    pub fn key_file(&self) -> Option<&Path> {
        self.key_file.as_deref()
    }

    fn init(mut conn: Connection, key_file: Option<std::path::PathBuf>) -> AppResult<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut conn)?;
        let device_id = settings::ensure_device_id(&conn)?;
        let newest: i64 =
            conn.query_row("SELECT COALESCE(MAX(ts), 0) FROM change_log", [], |r| {
                r.get(0)
            })?;
        Ok(Self {
            conn: Mutex::new(conn),
            device_id,
            commits: Mutex::new(0),
            committed: Condvar::new(),
            clock: AtomicI64::new(newest),
            key_file,
        })
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// The time for a new write: now, or just after the newest change seen.
    fn tick(&self) -> i64 {
        let now = now_ms();
        let seen = self.clock.load(Ordering::SeqCst);
        let t = if now > seen { now } else { seen + 1 };
        self.clock.fetch_max(t, Ordering::SeqCst);
        t
    }

    /// Notes a change time from another device.
    pub fn observe_time(&self, ts: i64) {
        self.clock.fetch_max(ts, Ordering::SeqCst);
    }

    /// Runs `f` in one IMMEDIATE transaction on the raw connection, for the
    /// sync layer, which writes received changes as they are (no new change
    /// or activity rows). Wakes the live-refresh watcher like any write.
    pub fn sync_write<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>, i64) -> AppResult<T>,
    ) -> AppResult<T> {
        let out = {
            let mut conn = self.conn.lock()?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let out = f(&tx, self.tick())?;
            tx.commit()?;
            out
        };
        if let Ok(mut n) = self.commits.lock() {
            *n = n.wrapping_add(1);
            self.committed.notify_all();
        }
        Ok(out)
    }

    /// Runs read-only work on the connection.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
        let conn = self.conn.lock()?;
        f(&conn)
    }

    /// Runs `f` inside one IMMEDIATE transaction. Commits if `f` returns Ok,
    /// rolls back otherwise.
    pub fn write<T>(
        &self,
        actor: &Actor,
        f: impl FnOnce(&Writer<'_>) -> AppResult<T>,
    ) -> AppResult<T> {
        let out = {
            let mut conn = self.conn.lock()?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let writer = Writer {
                tx,
                actor: actor.as_log_str(),
                device_id: &self.device_id,
                now: self.tick(),
                batch_id: new_id(),
            };
            let out = f(&writer)?;
            writer.tx.commit()?;
            out
        };
        // The connection is free again; wake the watcher.
        if let Ok(mut n) = self.commits.lock() {
            *n = n.wrapping_add(1);
            self.committed.notify_all();
        }
        Ok(out)
    }

    /// Number of commits made through this `Db` so far.
    pub fn commit_count(&self) -> u64 {
        self.commits.lock().map(|n| *n).unwrap_or(0)
    }

    /// Waits until a commit after `seen` lands, or `timeout` passes. Returns
    /// the commit count at return.
    pub fn wait_for_commit(&self, seen: u64, timeout: std::time::Duration) -> u64 {
        let Ok(guard) = self.commits.lock() else {
            std::thread::sleep(timeout);
            return seen;
        };
        match self
            .committed
            .wait_timeout_while(guard, timeout, |n| *n == seen)
        {
            Ok((n, _)) => *n,
            Err(_) => seen,
        }
    }

    /// Writes a consistent, compacted copy of the database to `dest`, which
    /// must not exist yet.
    pub fn vacuum_into(&self, dest: &Path) -> AppResult<()> {
        let conn = self.conn.lock()?;
        let dest = dest
            .to_str()
            .ok_or_else(|| AppError::validation("The backup folder path is not valid text"))?;
        conn.execute("VACUUM INTO ?1", [dest])?;
        Ok(())
    }

    /// Replaces the whole database with the one in `src`, then brings it up
    /// to the current schema and keeps this install's device id. The source
    /// is checked first; on a failed check nothing changes.
    pub fn restore_from(&self, src: &Path) -> AppResult<()> {
        let source = Connection::open_with_flags(src, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let check: String = source.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(AppError::validation(format!(
                "The backup's database is damaged ({check})"
            )));
        }
        let has_tables: bool = source.query_row(
            "SELECT COUNT(*) = 2 FROM sqlite_master WHERE type = 'table' AND name IN ('projects', 'tickets')",
            [],
            |r| r.get(0),
        )?;
        if !has_tables {
            return Err(AppError::validation(
                "That file is not a NexTaskSpace database",
            ));
        }
        let mut conn = self.conn.lock()?;
        {
            let backup = rusqlite::backup::Backup::new(&source, &mut conn)?;
            backup.run_to_completion(512, std::time::Duration::ZERO, None)?;
        }
        migrate(&mut conn)?;
        settings::set_raw(
            &conn,
            settings::DEVICE_ID_KEY,
            &serde_json::Value::from(self.device_id.as_str()),
            now_ms(),
        )?;
        Ok(())
    }

    /// Highest applied migration version; written into backup manifests.
    pub fn schema_version(&self) -> AppResult<i64> {
        self.read(|c| {
            let v: Option<i64> = c.query_row(
                "SELECT MAX(version) FROM refinery_schema_history",
                [],
                |r| r.get(0),
            )?;
            Ok(v.unwrap_or(0))
        })
    }
}

/// Write handle given to the closure in [`Db::write`].
pub struct Writer<'a> {
    tx: Transaction<'a>,
    actor: String,
    device_id: &'a str,
    now: i64,
    batch_id: String,
}

impl Writer<'_> {
    /// The transaction's connection, for reads inside the write.
    pub fn conn(&self) -> &Connection {
        &self.tx
    }

    /// One timestamp for the whole transaction.
    pub fn now(&self) -> i64 {
        self.now
    }

    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// One id for the whole transaction, grouping the history events one
    /// change writes.
    pub fn batch_id(&self) -> &str {
        &self.batch_id
    }

    /// Reads one row as a JSON object, including soft-deleted rows.
    pub fn get_row(&self, table: SyncTable, id: &str) -> AppResult<Option<Map<String, Value>>> {
        get_row(&self.tx, table, id)
    }

    /// Inserts a row. Sets `id` (unless given), `created_at` (unless given),
    /// `updated_at` and `device_id`. Logs every field to `change_log` and a
    /// `create` activity. Returns the row id.
    pub fn insert(&self, table: SyncTable, fields: Map<String, Value>) -> AppResult<String> {
        let (id, after) = self.insert_row(table, fields)?;
        self.log_activity("create", table.entity(), &id, None, Some(&after))?;
        Ok(id)
    }

    /// Like [`Writer::insert`] but without an activity entry, for rows whose
    /// history is kept elsewhere (ticket events). Still logged to change_log.
    pub fn insert_silent(&self, table: SyncTable, fields: Map<String, Value>) -> AppResult<String> {
        Ok(self.insert_row(table, fields)?.0)
    }

    fn insert_row(
        &self,
        table: SyncTable,
        mut fields: Map<String, Value>,
    ) -> AppResult<(String, Value)> {
        let id = match fields.remove("id") {
            Some(Value::String(s)) if !s.is_empty() => s,
            _ => new_id(),
        };
        for k in MANAGED {
            fields.remove(k);
        }
        fields
            .entry("created_at")
            .or_insert_with(|| Value::from(self.now));
        fields.insert("updated_at".into(), Value::from(self.now));
        fields.insert("device_id".into(), Value::from(self.device_id));

        let mut cols = vec!["id".to_string()];
        let mut params: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Text(id.clone())];
        for (k, v) in &fields {
            check_ident(k)?;
            cols.push(k.clone());
            params.push(json_to_sql(v));
        }
        let placeholders = (1..=cols.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({placeholders})",
            table.name(),
            cols.join(", ")
        );
        self.tx.execute(&sql, rusqlite::params_from_iter(params))?;

        for (k, v) in &fields {
            self.append_change(table, &id, k, v)?;
        }
        Ok((id, Value::Object(fields)))
    }

    /// Updates the given fields of a live (not deleted) row and logs a
    /// `update` activity. See [`Writer::update_as`].
    pub fn update(
        &self,
        table: SyncTable,
        id: &str,
        patch: Map<String, Value>,
    ) -> AppResult<Changes> {
        self.update_as("update", table, id, patch)
    }

    /// Updates the given fields of a live row. Only fields whose value
    /// actually changes are written and logged. The activity row holds the
    /// before and after values of the changed fields, which is what Undo
    /// restores.
    pub fn update_as(
        &self,
        action: &str,
        table: SyncTable,
        id: &str,
        patch: Map<String, Value>,
    ) -> AppResult<Changes> {
        let before_row = self
            .get_row(table, id)?
            .filter(|r| r.get("deleted_at").is_none_or(Value::is_null))
            .ok_or_else(|| AppError::NotFound(format!("{} {id}", table.entity())))?;
        let changes = self.apply_patch(table, id, &before_row, patch)?;
        if !changes.is_empty() {
            self.log_activity(
                action,
                table.entity(),
                id,
                Some(&Value::Object(changes.before.clone())),
                Some(&Value::Object(changes.after.clone())),
            )?;
        }
        Ok(changes)
    }

    /// Like [`Writer::update`] but without an activity entry, for internal
    /// bookkeeping such as a project's ticket counter. Still logged to
    /// `change_log` so it syncs.
    pub fn update_silent(
        &self,
        table: SyncTable,
        id: &str,
        patch: Map<String, Value>,
    ) -> AppResult<Changes> {
        let before_row = self
            .get_row(table, id)?
            .ok_or_else(|| AppError::NotFound(format!("{} {id}", table.entity())))?;
        self.apply_patch(table, id, &before_row, patch)
    }

    /// Soft-deletes a row by setting `deleted_at`, and logs a `delete` activity.
    pub fn soft_delete(&self, table: SyncTable, id: &str) -> AppResult<()> {
        let before_row = self
            .get_row(table, id)?
            .filter(|r| r.get("deleted_at").is_none_or(Value::is_null))
            .ok_or_else(|| AppError::NotFound(format!("{} {id}", table.entity())))?;
        let mut patch = Map::new();
        patch.insert("deleted_at".into(), Value::from(self.now));
        self.write_fields(table, id, &patch)?;
        self.log_activity(
            "delete",
            table.entity(),
            id,
            Some(&Value::Object(before_row)),
            None,
        )?;
        Ok(())
    }

    /// Soft-deletes a live row without an activity entry. Logged to change_log.
    pub fn soft_delete_silent(&self, table: SyncTable, id: &str) -> AppResult<()> {
        self.get_row(table, id)?
            .filter(|r| r.get("deleted_at").is_none_or(Value::is_null))
            .ok_or_else(|| AppError::NotFound(format!("{} {id}", table.entity())))?;
        let mut patch = Map::new();
        patch.insert("deleted_at".into(), Value::from(self.now));
        self.write_fields(table, id, &patch)
    }

    /// Clears `deleted_at` without an activity entry. Logged to change_log.
    pub fn restore_silent(&self, table: SyncTable, id: &str) -> AppResult<()> {
        self.get_row(table, id)?
            .ok_or_else(|| AppError::NotFound(format!("{} {id}", table.entity())))?;
        let mut patch = Map::new();
        patch.insert("deleted_at".into(), Value::Null);
        self.write_fields(table, id, &patch)
    }

    /// Clears `deleted_at` on a soft-deleted row (Undo of a delete).
    pub fn restore_deleted(&self, table: SyncTable, id: &str) -> AppResult<()> {
        self.get_row(table, id)?
            .ok_or_else(|| AppError::NotFound(format!("{} {id}", table.entity())))?;
        let mut patch = Map::new();
        patch.insert("deleted_at".into(), Value::Null);
        self.write_fields(table, id, &patch)?;
        self.log_activity("restore", table.entity(), id, None, None)?;
        Ok(())
    }

    fn apply_patch(
        &self,
        table: SyncTable,
        id: &str,
        before_row: &Map<String, Value>,
        mut patch: Map<String, Value>,
    ) -> AppResult<Changes> {
        for k in MANAGED {
            patch.remove(k);
        }
        let mut changes = Changes::default();
        for (k, v) in patch {
            check_ident(&k)?;
            let old = before_row
                .get(&k)
                .ok_or_else(|| AppError::Internal(format!("unknown field {k}")))?;
            if !same_value(old, &v) {
                changes.before.insert(k.clone(), old.clone());
                changes.after.insert(k, v);
            }
        }
        if !changes.is_empty() {
            self.write_fields(table, id, &changes.after)?;
        }
        Ok(changes)
    }

    /// Writes fields plus `updated_at` and `device_id`, and logs each to change_log.
    fn write_fields(
        &self,
        table: SyncTable,
        id: &str,
        fields: &Map<String, Value>,
    ) -> AppResult<()> {
        let mut all = fields.clone();
        all.insert("updated_at".into(), Value::from(self.now));
        all.insert("device_id".into(), Value::from(self.device_id));
        let mut sets = Vec::with_capacity(all.len());
        let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(all.len() + 1);
        for (i, (k, v)) in all.iter().enumerate() {
            check_ident(k)?;
            sets.push(format!("{k} = ?{}", i + 1));
            params.push(json_to_sql(v));
        }
        params.push(rusqlite::types::Value::Text(id.to_string()));
        let sql = format!(
            "UPDATE {} SET {} WHERE id = ?{}",
            table.name(),
            sets.join(", "),
            params.len()
        );
        self.tx.execute(&sql, rusqlite::params_from_iter(params))?;
        for (k, v) in &all {
            self.append_change(table, id, k, v)?;
        }
        Ok(())
    }

    fn append_change(
        &self,
        table: SyncTable,
        row_id: &str,
        field: &str,
        value: &Value,
    ) -> AppResult<()> {
        self.tx.execute(
            "INSERT INTO change_log (id, table_name, row_id, field, value_json, ts, device_id, synced)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
            rusqlite::params![
                new_id(),
                table.name(),
                row_id,
                field,
                serde_json::to_string(value)?,
                self.now,
                self.device_id
            ],
        )?;
        Ok(())
    }

    /// Appends one activity row. Used directly for actions on local-only data
    /// such as settings.
    pub fn log_activity(
        &self,
        action: &str,
        entity: &str,
        entity_id: &str,
        before: Option<&Value>,
        after: Option<&Value>,
    ) -> AppResult<()> {
        let before = before.map(serde_json::to_string).transpose()?;
        let after = after.map(serde_json::to_string).transpose()?;
        self.tx.execute(
            "INSERT INTO activity_log (id, ts, actor, action, entity, entity_id, before_json, after_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![new_id(), self.now, self.actor, action, entity, entity_id, before, after],
        )?;
        Ok(())
    }
}

/// The fields an update changed, with their old and new values.
#[derive(Debug, Default, Clone)]
pub struct Changes {
    pub before: Map<String, Value>,
    pub after: Map<String, Value>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.after.is_empty()
    }
}

/// SQLite stores booleans as integers and JSON as text, so compare loosely.
fn same_value(stored: &Value, new: &Value) -> bool {
    match (stored, new) {
        (Value::Number(a), Value::Bool(b)) => a.as_i64() == Some(i64::from(*b)),
        (Value::String(a), Value::Object(_) | Value::Array(_)) => {
            serde_json::to_string(new).is_ok_and(|s| &s == a)
        }
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => stored == new,
    }
}

/// Every row of a table that is not deleted, as JSON objects (export).
pub fn dump(conn: &Connection, table: SyncTable) -> AppResult<Vec<Map<String, Value>>> {
    let sql = format!(
        "SELECT * FROM {} WHERE deleted_at IS NULL ORDER BY rowid",
        table.name()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_json)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn get_row(
    conn: &Connection,
    table: SyncTable,
    id: &str,
) -> AppResult<Option<Map<String, Value>>> {
    let sql = format!("SELECT * FROM {} WHERE id = ?1", table.name());
    let mut stmt = conn.prepare(&sql)?;
    let row = stmt.query_row([id], row_to_json).optional()?;
    Ok(row)
}

#[cfg(test)]
mod tests;
