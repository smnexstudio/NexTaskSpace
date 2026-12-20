//! Settings: one JSON value per key. Local only, never synced.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use super::{Writer, new_id, now_ms};
use crate::error::{AppError, AppResult};
use crate::models::{Settings, SettingsPatch};

pub const DEVICE_ID_KEY: &str = "device_id";
/// The choices for how many automatic backups to keep.
pub const BACKUP_RETENTIONS: [u32; 4] = [2, 3, 5, 10];

/// The allowed retention closest to `n` without going over it (at least 2).
/// Older versions allowed 1 to 365.
pub fn fit_retention(n: u32) -> u32 {
    BACKUP_RETENTIONS
        .iter()
        .rev()
        .copied()
        .find(|&r| r <= n)
        .unwrap_or(BACKUP_RETENTIONS[0])
}

/// Returns the stable device id, creating it on first run.
pub fn ensure_device_id(conn: &Connection) -> AppResult<String> {
    if let Some(Value::String(id)) = get_raw(conn, DEVICE_ID_KEY)? {
        return Ok(id);
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)",
        rusqlite::params![
            DEVICE_ID_KEY,
            Value::from(id.as_str()).to_string(),
            now_ms()
        ],
    )?;
    Ok(id)
}

pub fn get_raw(conn: &Connection, key: &str) -> AppResult<Option<Value>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            [key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(raw.map(|s| serde_json::from_str(&s)).transpose()?)
}

/// Stores one value without validation or activity logging, for values the
/// app keeps for itself (last rollover date, last capture project).
pub fn set_raw(conn: &Connection, key: &str, value: &Value, now: i64) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        rusqlite::params![key, value.to_string(), now],
    )?;
    Ok(())
}

/// Loads all settings, filling missing keys with defaults. A stored value
/// that no longer parses (for example after a downgrade) falls back to its
/// default instead of failing the whole load.
pub fn load(conn: &Connection) -> AppResult<Settings> {
    let defaults = Settings::default();
    let Value::Object(mut merged) = serde_json::to_value(&defaults)? else {
        return Err(AppError::Internal(
            "settings did not serialise to an object".into(),
        ));
    };
    let mut stmt = conn.prepare("SELECT key, value_json FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (key, raw) = row?;
        if !merged.contains_key(&key) {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            let mut candidate = merged.clone();
            candidate.insert(key.clone(), v.clone());
            if serde_json::from_value::<Settings>(Value::Object(candidate)).is_ok() {
                merged.insert(key, v);
            } else {
                log::warn!("ignoring invalid stored setting {key}");
            }
        }
    }
    let mut s: Settings = serde_json::from_value(Value::Object(merged))?;
    s.backup_retention = fit_retention(s.backup_retention);
    Ok(s)
}

/// Validates and stores a partial update; returns the full settings after it.
pub fn update(w: &Writer<'_>, patch: SettingsPatch) -> AppResult<Settings> {
    validate(&patch)?;
    let before = load(w.conn())?;
    let Value::Object(fields) = serde_json::to_value(&patch)? else {
        return Err(AppError::Internal(
            "patch did not serialise to an object".into(),
        ));
    };
    let Value::Object(before_map) = serde_json::to_value(&before)? else {
        return Err(AppError::Internal(
            "settings did not serialise to an object".into(),
        ));
    };
    let mut old = Map::new();
    let mut new = Map::new();
    for (key, value) in fields {
        if before_map.get(&key) == Some(&value) {
            continue;
        }
        w.conn().execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            rusqlite::params![key, value.to_string(), w.now()],
        )?;
        old.insert(
            key.clone(),
            before_map.get(&key).cloned().unwrap_or(Value::Null),
        );
        new.insert(key, value);
    }
    if !new.is_empty() {
        w.log_activity(
            "update",
            "settings",
            "settings",
            Some(&Value::Object(old)),
            Some(&Value::Object(new)),
        )?;
    }
    load(w.conn())
}

fn in_range(name: &str, v: Option<u32>, min: u32, max: u32) -> AppResult<()> {
    match v {
        Some(n) if !(min..=max).contains(&n) => Err(AppError::validation(format!(
            "{name} must be between {min} and {max}"
        ))),
        _ => Ok(()),
    }
}

fn validate(p: &SettingsPatch) -> AppResult<()> {
    in_range("WIP limit", p.wip_limit, 1, 20)?;
    in_range("Active project cap", p.active_project_cap, 1, 20)?;
    in_range("Daily capacity", p.daily_capacity_minutes, 30, 16 * 60)?;
    in_range("Focus tasks", p.today_focus_max, 1, 10)?;
    in_range("Backup interval", p.backup_interval_hours, 1, 24 * 30)?;
    if let Some(n) = p.backup_retention
        && !BACKUP_RETENTIONS.contains(&n)
    {
        return Err(AppError::validation("Keep the last 2, 3, 5 or 10 backups"));
    }
    if let Some(name) = &p.display_name {
        let len = name.trim().chars().count();
        if len == 0 || len > 60 {
            return Err(AppError::validation(
                "Display name must be 1 to 60 characters",
            ));
        }
    }
    for sc in [&p.quick_capture_shortcut, &p.note_shortcut]
        .into_iter()
        .flatten()
    {
        if sc.trim().is_empty() || sc.len() > 40 {
            return Err(AppError::validation(
                "Enter a shortcut such as Ctrl+Alt+Space",
            ));
        }
    }
    if let Some(map) = &p.shortcuts
        && (map.len() > 200
            || map
                .iter()
                .any(|(k, v)| k.is_empty() || k.len() > 60 || v.len() > 40))
    {
        return Err(AppError::validation("These shortcuts could not be saved"));
    }
    Ok(())
}
