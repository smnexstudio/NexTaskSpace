//! The sync engine: which changes to send, and how received ones are written.
//! It knows nothing about the network; a transport only moves [`Change`]s.
//!
//! Every write already logs one `change_log` row per changed field. Devices
//! swap those rows. For each field the newest change wins, ordered by time,
//! then device id, then change id, so every device picks the same winner
//! whatever order the changes arrive in. Received rows are kept in this
//! device's `change_log` too, so they pass on to a third device.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::blob::BlobStore;
use crate::db::values::{json_to_sql, row_to_json};
use crate::db::{SyncTable, get_row, new_id};
use crate::error::{AppError, AppResult};

/// Changes sent in one message.
pub const BATCH: usize = 2000;
/// A change stamped further ahead than this is refused: the sending device's
/// clock is wrong, and its edits would win over everything for that long.
pub const MAX_AHEAD_MS: i64 = 24 * 60 * 60 * 1000;
/// Largest value accepted for one field.
const MAX_VALUE: usize = 1_000_000;

/// One `change_log` row as sent between devices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    pub table_name: String,
    pub row_id: String,
    pub field: String,
    pub value_json: String,
    pub ts: i64,
    pub device_id: String,
}

/// What writing a batch of received changes did.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Applied {
    /// Changes this device did not have yet.
    pub received: usize,
    /// Changes refused as invalid.
    pub refused: usize,
    /// Plain-words notes for renumbered keys and renamed labels.
    pub notes: Vec<String>,
    /// The newest change time received.
    pub newest: i64,
    /// Rows the received changes were for: (table, row id).
    pub rows: BTreeSet<(String, String)>,
}

/// Up to `limit` rows of this device's change log after `after`, leaving out
/// those that `exclude` made (it has them). Returns the rows, the position
/// reached, and whether more remain.
pub fn changes_after(
    conn: &Connection,
    after: i64,
    exclude: &str,
    limit: usize,
) -> AppResult<(Vec<Change>, i64, bool)> {
    let mut stmt = conn.prepare(
        "SELECT rowid, id, table_name, row_id, field, value_json, ts, device_id
         FROM change_log WHERE rowid > ?1 ORDER BY rowid LIMIT ?2",
    )?;
    let lim = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows: Vec<(i64, Change)> = stmt
        .query_map(params![after, lim], |r| {
            Ok((
                r.get(0)?,
                Change {
                    id: r.get(1)?,
                    table_name: r.get(2)?,
                    row_id: r.get(3)?,
                    field: r.get(4)?,
                    value_json: r.get(5)?,
                    ts: r.get(6)?,
                    device_id: r.get(7)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let more = rows.len() == limit;
    let last = rows.last().map_or(after, |(n, _)| *n);
    let out = rows
        .into_iter()
        .filter(|(_, c)| c.device_id != exclude)
        .map(|(_, c)| c)
        .collect();
    Ok((out, last, more))
}

/// The highest change log position.
pub fn top(conn: &Connection) -> AppResult<i64> {
    Ok(
        conn.query_row("SELECT COALESCE(MAX(rowid), 0) FROM change_log", [], |r| {
            r.get(0)
        })?,
    )
}

fn columns(conn: &Connection, table: SyncTable) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table.name()))?;
    let cols = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(cols)
}

/// Makes sure every field of every row has at least one change log row, so
/// another device can build the whole row. Data from before a field was
/// added (by a migration or an import) has none. Such rows are stamped with
/// the row's own `updated_at`, so they never beat a real later edit.
pub fn ensure_baseline(tx: &Transaction<'_>, device: &str) -> AppResult<usize> {
    let mut added = 0;
    for table in SyncTable::ALL {
        let cols: Vec<String> = columns(tx, table)?
            .into_iter()
            .filter(|c| c != "id")
            .collect();
        let have: HashSet<(String, String)> = {
            let mut stmt =
                tx.prepare("SELECT DISTINCT row_id, field FROM change_log WHERE table_name = ?1")?;
            stmt.query_map([table.name()], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        let rows: Vec<Map<String, Value>> = {
            let mut stmt = tx.prepare(&format!("SELECT * FROM {}", table.name()))?;
            stmt.query_map([], row_to_json)?
                .collect::<rusqlite::Result<_>>()?
        };
        for row in rows {
            let Some(id) = row.get("id").and_then(Value::as_str) else {
                continue;
            };
            let ts = row
                .get("updated_at")
                .or_else(|| row.get("created_at"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            for col in &cols {
                if have.contains(&(id.to_string(), col.clone())) {
                    continue;
                }
                let v = row.get(col).cloned().unwrap_or(Value::Null);
                tx.execute(
                    "INSERT INTO change_log (id, table_name, row_id, field, value_json, ts, device_id, synced)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
                    params![new_id(), table.name(), id, col, serde_json::to_string(&v)?, ts, device],
                )?;
                added += 1;
            }
        }
    }
    Ok(added)
}

/// The winning value of one field, from every change known for it.
fn winner(conn: &Connection, table: SyncTable, row: &str, field: &str) -> AppResult<Option<Value>> {
    let v: Option<String> = conn
        .query_row(
            "SELECT value_json FROM change_log WHERE table_name = ?1 AND row_id = ?2 AND field = ?3
             ORDER BY ts DESC, device_id DESC, id DESC LIMIT 1",
            params![table.name(), row, field],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match v {
        Some(s) => Some(serde_json::from_str(&s)?),
        None => None,
    })
}

/// SQLite stores booleans as integers: compare loosely.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(n), Value::Bool(x)) | (Value::Bool(x), Value::Number(n)) => {
            n.as_i64() == Some(i64::from(*x))
        }
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::String(s), Value::Object(_) | Value::Array(_)) => {
            serde_json::to_string(b).is_ok_and(|t| &t == s)
        }
        (Value::Object(_) | Value::Array(_), Value::String(s)) => {
            serde_json::to_string(a).is_ok_and(|t| &t == s)
        }
        _ => a == b,
    }
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64
}

/// Writes received changes. Runs in the caller's transaction; `local` is
/// this device, `now` the time for changes made here to settle a clash.
pub fn apply(
    tx: &Transaction<'_>,
    local: &str,
    now: i64,
    changes: &[Change],
) -> AppResult<Applied> {
    // Rows may arrive before the rows they point to; check at the end.
    tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    let mut out = Applied::default();
    let mut cols: HashMap<&'static str, Vec<String>> = HashMap::new();
    // Rows to write, in table order (parents first), with the fields that
    // changed (empty: every field).
    let mut touched: BTreeMap<(usize, String), BTreeSet<String>> = BTreeMap::new();

    for c in changes {
        let Some((idx, table)) = SyncTable::ALL
            .iter()
            .enumerate()
            .find(|(_, t)| t.name() == c.table_name)
            .map(|(i, t)| (i, *t))
        else {
            out.refused += 1;
            continue;
        };
        if !cols.contains_key(table.name()) {
            cols.insert(table.name(), columns(tx, table)?);
        }
        let known = &cols[table.name()];
        let ok = valid_id(&c.id)
            && valid_id(&c.row_id)
            && valid_id(&c.device_id)
            && c.field != "id"
            && known.contains(&c.field)
            && c.value_json.len() <= MAX_VALUE
            && serde_json::from_str::<Value>(&c.value_json).is_ok()
            && c.ts >= 0
            && c.ts <= now.saturating_add(MAX_AHEAD_MS);
        if !ok {
            out.refused += 1;
            continue;
        }
        let n = tx.execute(
            "INSERT OR IGNORE INTO change_log (id, table_name, row_id, field, value_json, ts, device_id, synced)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)",
            params![c.id, c.table_name, c.row_id, c.field, c.value_json, c.ts, c.device_id],
        )?;
        if n == 1 {
            out.received += 1;
            out.newest = out.newest.max(c.ts);
            out.rows.insert((c.table_name.clone(), c.row_id.clone()));
            touched
                .entry((idx, c.row_id.clone()))
                .or_default()
                .insert(c.field.clone());
        }
    }

    // Rows that could not be written last time.
    let pending: Vec<(String, String)> = {
        let mut stmt = tx.prepare("SELECT table_name, row_id FROM sync_pending")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    tx.execute("DELETE FROM sync_pending", [])?;
    for (t, r) in pending {
        if let Some(idx) = SyncTable::ALL.iter().position(|x| x.name() == t) {
            // Empty set: write the whole row.
            touched.entry((idx, r)).or_default().clear();
        }
    }

    for ((idx, row), fields) in &touched {
        let table = SyncTable::ALL[*idx];
        tx.execute_batch("SAVEPOINT sync_row")?;
        match apply_row(tx, table, row, fields, local, now, &mut out.notes) {
            Ok(()) => tx.execute_batch("RELEASE sync_row")?,
            Err(e) => {
                log::warn!("sync: could not write {} {row}: {e}", table.name());
                tx.execute_batch("ROLLBACK TO sync_row; RELEASE sync_row")?;
                set_pending(tx, table, row)?;
            }
        }
    }

    // A row whose parent has not arrived waits for a later sync instead of
    // blocking this one.
    let written: HashSet<(&str, &str)> = touched
        .keys()
        .map(|(i, r)| (SyncTable::ALL[*i].name(), r.as_str()))
        .collect();
    for _ in 0..8 {
        let broken: Vec<(String, i64)> = {
            let mut stmt = tx.prepare("PRAGMA foreign_key_check")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        if broken.is_empty() {
            break;
        }
        for (t, rowid) in broken {
            let Some(table) = SyncTable::from_name(&t) else {
                continue;
            };
            let id: Option<String> = tx
                .query_row(
                    &format!("SELECT id FROM {t} WHERE rowid = ?1"),
                    [rowid],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(id) = id else { continue };
            if !written.contains(&(table.name(), id.as_str())) {
                continue;
            }
            tx.execute(&format!("DELETE FROM {t} WHERE id = ?1"), [&id])?;
            set_pending(tx, table, &id)?;
        }
    }
    Ok(out)
}

fn set_pending(tx: &Transaction<'_>, table: SyncTable, row: &str) -> AppResult<()> {
    tx.execute(
        "INSERT OR IGNORE INTO sync_pending (table_name, row_id) VALUES (?1, ?2)",
        params![table.name(), row],
    )?;
    Ok(())
}

/// Logs a change this device makes while settling a clash, so the other
/// devices settle it the same way.
fn log_local(
    tx: &Transaction<'_>,
    table: SyncTable,
    row: &str,
    field: &str,
    value: &Value,
    local: &str,
    now: i64,
) -> AppResult<()> {
    tx.execute(
        "INSERT INTO change_log (id, table_name, row_id, field, value_json, ts, device_id, synced)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
        params![
            new_id(),
            table.name(),
            row,
            field,
            serde_json::to_string(value)?,
            now,
            local
        ],
    )?;
    Ok(())
}

fn set_field(
    tx: &Transaction<'_>,
    table: SyncTable,
    row: &str,
    field: &str,
    value: &Value,
    local: &str,
    now: i64,
) -> AppResult<()> {
    tx.execute(
        &format!("UPDATE {} SET {field} = ?1 WHERE id = ?2", table.name()),
        params![json_to_sql(value), row],
    )?;
    log_local(tx, table, row, field, value, local, now)
}

fn apply_row(
    tx: &Transaction<'_>,
    table: SyncTable,
    row: &str,
    fields: &BTreeSet<String>,
    local: &str,
    now: i64,
    notes: &mut Vec<String>,
) -> AppResult<()> {
    let cols = columns(tx, table)?;
    let current = get_row(tx, table, row)?;
    let wanted: Vec<&String> = cols
        .iter()
        .filter(|c| *c != "id" && (current.is_none() || fields.is_empty() || fields.contains(*c)))
        .collect();
    let mut winners = Map::new();
    for f in wanted {
        if let Some(v) = winner(tx, table, row, f)? {
            winners.insert(f.clone(), v);
        }
    }
    match current {
        Some(cur) => {
            let mut merged = cur.clone();
            merged.extend(winners);
            if !settle_clash(tx, table, row, &mut merged, local, now, notes)? {
                return Ok(());
            }
            let diff: Vec<(&String, &Value)> = merged
                .iter()
                .filter(|(k, v)| *k != "id" && cur.get(*k).is_none_or(|c| !same(c, v)))
                .collect();
            if diff.is_empty() {
                return Ok(());
            }
            let sets: Vec<String> = diff
                .iter()
                .enumerate()
                .map(|(i, (k, _))| format!("{k} = ?{}", i + 1))
                .collect();
            let mut vals: Vec<rusqlite::types::Value> =
                diff.iter().map(|(_, v)| json_to_sql(v)).collect();
            vals.push(rusqlite::types::Value::Text(row.to_string()));
            tx.execute(
                &format!(
                    "UPDATE {} SET {} WHERE id = ?{}",
                    table.name(),
                    sets.join(", "),
                    vals.len()
                ),
                rusqlite::params_from_iter(vals),
            )?;
        }
        None => {
            if winners.is_empty() {
                return Ok(());
            }
            let mut merged = winners;
            merged.insert("id".into(), Value::from(row));
            if !settle_clash(tx, table, row, &mut merged, local, now, notes)? {
                return Ok(());
            }
            let names: Vec<&String> = merged.keys().collect();
            let marks: Vec<String> = (1..=names.len()).map(|i| format!("?{i}")).collect();
            let vals: Vec<rusqlite::types::Value> = merged.values().map(json_to_sql).collect();
            tx.execute(
                &format!(
                    "INSERT INTO {} ({}) VALUES ({})",
                    table.name(),
                    names
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    marks.join(", ")
                ),
                rusqlite::params_from_iter(vals),
            )?;
        }
    }
    Ok(())
}

fn text<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).and_then(Value::as_str)
}

/// Another row that the row about to be written would clash with on a
/// unique rule.
fn clash_with(
    tx: &Transaction<'_>,
    table: SyncTable,
    row: &str,
    m: &Map<String, Value>,
) -> AppResult<Option<String>> {
    let q = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> AppResult<Option<String>> {
        Ok(tx.query_row(sql, p, |r| r.get(0)).optional()?)
    };
    Ok(match table {
        SyncTable::Projects => match text(m, "key") {
            Some(k) => q(
                "SELECT id FROM projects WHERE key = ?1 AND id <> ?2",
                &[&k, &row],
            )?,
            None => None,
        },
        SyncTable::Tickets => match (
            text(m, "project_id"),
            m.get("number").and_then(Value::as_i64),
        ) {
            (Some(p), Some(n)) => q(
                "SELECT id FROM tickets WHERE project_id = ?1 AND number = ?2 AND id <> ?3",
                &[&p, &n, &row],
            )?,
            _ => None,
        },
        SyncTable::Labels => {
            let live = m.get("deleted_at").is_none_or(Value::is_null);
            match (text(m, "project_id"), text(m, "name")) {
                (Some(p), Some(n)) if live => q(
                    "SELECT id FROM labels WHERE project_id = ?1 AND name = ?2 COLLATE NOCASE
                     AND deleted_at IS NULL AND id <> ?3",
                    &[&p, &n, &row],
                )?,
                _ => None,
            }
        }
        SyncTable::TicketLabels => match (text(m, "ticket_id"), text(m, "label_id")) {
            (Some(t), Some(l)) => q(
                "SELECT id FROM ticket_labels WHERE ticket_id = ?1 AND label_id = ?2 AND id <> ?3",
                &[&t, &l, &row],
            )?,
            _ => None,
        },
        SyncTable::TodayPlan => match (text(m, "date"), text(m, "ticket_id")) {
            (Some(d), Some(t)) => q(
                "SELECT id FROM today_plan WHERE date = ?1 AND ticket_id = ?2 AND id <> ?3",
                &[&d, &t, &row],
            )?,
            _ => None,
        },
        _ => None,
    })
}

fn key_free(tx: &Transaction<'_>, key: &str) -> AppResult<bool> {
    let taken: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM projects WHERE key = ?1)",
        [key],
        |r| r.get(0),
    )?;
    Ok(!taken)
}

/// A free project key like the given one: WEB → WEB2, then WEB3...
fn free_key(tx: &Transaction<'_>, key: &str) -> AppResult<String> {
    let base: String = key.chars().take(4).collect();
    for n in 2..=9 {
        let k = format!("{base}{n}");
        if key_free(tx, &k)? {
            return Ok(k);
        }
    }
    let base: String = key.chars().take(3).collect();
    for n in 10..=99 {
        let k = format!("{base}{n}");
        if key_free(tx, &k)? {
            return Ok(k);
        }
    }
    Err(AppError::Conflict(format!("No free key like {key}")))
}

fn free_label(tx: &Transaction<'_>, project: &str, name: &str) -> AppResult<String> {
    for n in 2..=99 {
        let candidate = format!("{name} {n}");
        let taken: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM labels WHERE project_id = ?1 AND name = ?2 COLLATE NOCASE
             AND deleted_at IS NULL)",
            params![project, candidate],
            |r| r.get(0),
        )?;
        if !taken {
            return Ok(candidate);
        }
    }
    Err(AppError::Conflict(format!(
        "No free label name like {name}"
    )))
}

fn project_key(tx: &Transaction<'_>, project: &str) -> AppResult<String> {
    Ok(tx
        .query_row("SELECT key FROM projects WHERE id = ?1", [project], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or_else(|| "?".into()))
}

/// Settles a unique clash between the row about to be written and one this
/// device has. The row with the higher id gives way (both devices agree on
/// that without talking): a project key or label name gets a free variant,
/// a task the next free number, and a duplicate label link or focus entry
/// is dropped. Returns false when the incoming row is dropped.
fn settle_clash(
    tx: &Transaction<'_>,
    table: SyncTable,
    row: &str,
    m: &mut Map<String, Value>,
    local: &str,
    now: i64,
    notes: &mut Vec<String>,
) -> AppResult<bool> {
    for _ in 0..5 {
        let Some(other) = clash_with(tx, table, row, m)? else {
            return Ok(true);
        };
        let incoming_gives_way = row > other.as_str();
        match table {
            SyncTable::TicketLabels | SyncTable::TodayPlan => {
                if incoming_gives_way {
                    return Ok(false);
                }
                tx.execute(
                    &format!("DELETE FROM {} WHERE id = ?1", table.name()),
                    [&other],
                )?;
            }
            SyncTable::Projects => {
                let old = text(m, "key").unwrap_or_default().to_string();
                let new = Value::from(free_key(tx, &old)?);
                if incoming_gives_way {
                    m.insert("key".into(), new.clone());
                    log_local(tx, table, row, "key", &new, local, now)?;
                } else {
                    set_field(tx, table, &other, "key", &new, local, now)?;
                }
                notes.push(format!(
                    "Two projects used the key {old}; one is now {}",
                    new.as_str().unwrap_or_default()
                ));
            }
            SyncTable::Tickets => {
                let project = text(m, "project_id").unwrap_or_default().to_string();
                let old = m.get("number").and_then(Value::as_i64).unwrap_or_default();
                let next: i64 = tx.query_row(
                    "SELECT COALESCE(MAX(number), 0) + 1 FROM tickets WHERE project_id = ?1",
                    [&project],
                    |r| r.get(0),
                )?;
                let new = Value::from(next);
                if incoming_gives_way {
                    m.insert("number".into(), new.clone());
                    log_local(tx, table, row, "number", &new, local, now)?;
                } else {
                    set_field(tx, table, &other, "number", &new, local, now)?;
                }
                let counter: Option<i64> = tx
                    .query_row(
                        "SELECT next_number FROM projects WHERE id = ?1",
                        [&project],
                        |r| r.get(0),
                    )
                    .optional()?;
                if counter.is_some_and(|c| c <= next) {
                    set_field(
                        tx,
                        SyncTable::Projects,
                        &project,
                        "next_number",
                        &Value::from(next + 1),
                        local,
                        now,
                    )?;
                }
                let key = project_key(tx, &project)?;
                notes.push(format!(
                    "{key}-{old} was made on two devices; one is now {key}-{next}"
                ));
            }
            SyncTable::Labels => {
                let project = text(m, "project_id").unwrap_or_default().to_string();
                let old = text(m, "name").unwrap_or_default().to_string();
                let new = Value::from(free_label(tx, &project, &old)?);
                if incoming_gives_way {
                    m.insert("name".into(), new.clone());
                    log_local(tx, table, row, "name", &new, local, now)?;
                } else {
                    set_field(tx, table, &other, "name", &new, local, now)?;
                }
                notes.push(format!(
                    "Two labels were named {old}; one is now {}",
                    new.as_str().unwrap_or_default()
                ));
            }
            _ => return Ok(true),
        }
    }
    Err(AppError::Conflict(format!(
        "{} {row} still clashes",
        table.name()
    )))
}

/// Attachment files this device does not have yet.
pub fn missing_blobs(conn: &Connection, blobs: &dyn BlobStore) -> AppResult<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT DISTINCT sha256 FROM attachments WHERE deleted_at IS NULL")?;
    let all: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for sha in all {
        if !blobs.exists(&sha).unwrap_or(true) {
            out.push(sha);
        }
    }
    Ok(out)
}

/// Removes everything that syncs, before taking another device's data in
/// its place. Paired devices start over from the beginning.
pub fn clear_synced(tx: &Transaction<'_>) -> AppResult<()> {
    tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    for table in SyncTable::ALL.iter().rev() {
        tx.execute(&format!("DELETE FROM {}", table.name()), [])?;
    }
    tx.execute_batch(
        "DELETE FROM change_log; DELETE FROM sync_pending; DELETE FROM activity_log;
         UPDATE sync_peers SET cursor = 0;",
    )?;
    Ok(())
}

/// A paired device.
#[derive(Debug, Clone, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub key: [u8; 32],
    pub cursor: i64,
    pub paired_at: i64,
    pub last_sync_at: Option<i64>,
    /// Typed in, for networks where discovery cannot find it.
    pub address: Option<String>,
    /// A name given on this device, shown in place of `name`.
    pub alias: Option<String>,
}

/// A peer row as read: id, name, platform, key hex, cursor, paired, last
/// sync, address, alias.
type PeerRow = (
    String,
    String,
    String,
    String,
    i64,
    i64,
    Option<i64>,
    Option<String>,
    Option<String>,
);

fn map_peer(r: &rusqlite::Row<'_>) -> rusqlite::Result<PeerRow> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
        r.get(8)?,
    ))
}

fn to_peer(t: PeerRow) -> Option<Peer> {
    let bytes = hex::decode(&t.3).ok()?;
    let key: [u8; 32] = bytes.try_into().ok()?;
    Some(Peer {
        id: t.0,
        name: t.1,
        platform: t.2,
        key,
        cursor: t.4,
        paired_at: t.5,
        last_sync_at: t.6,
        address: t.7,
        alias: t.8,
    })
}

const PEER_COLS: &str =
    "id, name, platform, key_hex, cursor, paired_at, last_sync_at, address, alias";

pub fn peers(conn: &Connection) -> AppResult<Vec<Peer>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {PEER_COLS} FROM sync_peers ORDER BY paired_at"
    ))?;
    let rows: Vec<_> = stmt
        .query_map([], map_peer)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows.into_iter().filter_map(to_peer).collect())
}

pub fn peer(conn: &Connection, id: &str) -> AppResult<Option<Peer>> {
    let row = conn
        .query_row(
            &format!("SELECT {PEER_COLS} FROM sync_peers WHERE id = ?1"),
            [id],
            map_peer,
        )
        .optional()?;
    Ok(row.and_then(to_peer))
}

/// Adds a paired device, or replaces its key if it pairs again.
pub fn save_peer(
    conn: &Connection,
    id: &str,
    name: &str,
    platform: &str,
    key: &[u8; 32],
    now: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO sync_peers (id, name, platform, key_hex, cursor, paired_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, platform = excluded.platform,
             key_hex = excluded.key_hex, paired_at = excluded.paired_at",
        params![id, name, platform, hex::encode(key), now],
    )?;
    Ok(())
}

pub fn remove_peer(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM sync_peers WHERE id = ?1", [id])?;
    Ok(())
}

pub fn set_cursor(conn: &Connection, id: &str, cursor: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE sync_peers SET cursor = ?1 WHERE id = ?2",
        params![cursor, id],
    )?;
    Ok(())
}

pub fn set_synced(conn: &Connection, id: &str, now: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE sync_peers SET last_sync_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    Ok(())
}

pub fn set_alias(conn: &Connection, id: &str, alias: Option<&str>) -> AppResult<()> {
    conn.execute(
        "UPDATE sync_peers SET alias = ?1 WHERE id = ?2",
        params![alias, id],
    )?;
    Ok(())
}

/// The name a paired device gives itself, as its latest hello says.
pub fn set_peer_name(conn: &Connection, id: &str, name: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE sync_peers SET name = ?1 WHERE id = ?2",
        params![name, id],
    )?;
    Ok(())
}

pub fn set_address(conn: &Connection, id: &str, address: Option<&str>) -> AppResult<()> {
    conn.execute(
        "UPDATE sync_peers SET address = ?1 WHERE id = ?2",
        params![address, id],
    )?;
    Ok(())
}

/// Change log rows older than this can go once a newer change to the same
/// field exists.
pub const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// Rows removed per statement, so a big first run does not hold the
/// database for long.
const COMPACT_STEP: i64 = 5000;

/// Removes change log rows that can never win again: older than `KEEP_MS`
/// and beaten by a newer change to the same field. The winner of every
/// field stays, so any device, however long it was away, still ends up
/// with the same data. The newest row is never removed, so positions
/// (rowids) are not reused and every device's place in this log stays
/// right. Returns the rows removed.
pub fn compact(conn: &Connection, now: i64) -> AppResult<usize> {
    let cutoff = now - KEEP_MS;
    let mut removed = 0;
    loop {
        let n = conn.execute(
            "DELETE FROM change_log WHERE rowid IN (
                 SELECT c.rowid FROM change_log c
                 WHERE c.ts < ?1
                   AND c.rowid < (SELECT MAX(rowid) FROM change_log)
                   AND EXISTS (
                       SELECT 1 FROM change_log n
                       WHERE n.table_name = c.table_name AND n.row_id = c.row_id
                         AND n.field = c.field
                         AND (n.ts > c.ts
                              OR (n.ts = c.ts AND (n.device_id > c.device_id
                                  OR (n.device_id = c.device_id AND n.id > c.id)))))
                 LIMIT ?2)",
            params![cutoff, COMPACT_STEP],
        )?;
        removed += n;
        if i64::try_from(n).unwrap_or(0) < COMPACT_STEP {
            return Ok(removed);
        }
    }
}

#[cfg(test)]
mod tests;
