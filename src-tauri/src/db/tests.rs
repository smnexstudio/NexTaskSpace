use serde_json::{Map, Value, json};

use super::*;
use crate::models::{SettingsPatch, Theme};

fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => panic!("not an object"),
    }
}

fn count(db: &Db, sql: &str) -> i64 {
    db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?))
        .unwrap()
}

fn new_project(db: &Db) -> String {
    db.write(&Actor::Me, |w| {
        w.insert(
            SyncTable::Projects,
            obj(json!({"key": "PG", "name": "Panelglass", "color": "#4B4FD8"})),
        )
    })
    .unwrap()
}

#[test]
fn migrations_create_every_table() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!(db.schema_version().unwrap(), 11);
    for t in SyncTable::ALL {
        let sql = format!("SELECT COUNT(*) FROM {}", t.name());
        assert_eq!(count(&db, &sql), 0, "{}", t.name());
    }
    for t in ["activity_log", "change_log", "settings"] {
        db.read(|c| {
            Ok(c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| {
                r.get::<_, i64>(0)
            })?)
        })
        .unwrap();
    }
    let fk: i64 = db
        .read(|c| Ok(c.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(fk, 1);
}

#[test]
fn device_id_is_stable_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    let first = Db::open(&path).unwrap().device_id().to_string();
    let second = Db::open(&path).unwrap().device_id().to_string();
    assert_eq!(first, second);
    assert_eq!(uuid::Uuid::parse_str(&first).unwrap().get_version_num(), 7);
}

#[test]
fn insert_logs_every_field_and_one_activity() {
    let db = Db::open_in_memory().unwrap();
    let id = new_project(&db);
    assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 7);

    let row = db
        .read(|c| get_row(c, SyncTable::Projects, &id))
        .unwrap()
        .unwrap();
    assert_eq!(row["key"], "PG");
    assert_eq!(row["device_id"], db.device_id());
    assert!(row["deleted_at"].is_null());

    // key, name, color, created_at, updated_at, device_id
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM change_log WHERE table_name = 'projects'"
        ),
        6
    );
    assert_eq!(
        count(&db, "SELECT COUNT(*) FROM change_log WHERE synced = 0"),
        6
    );
    let (actor, action, entity): (String, String, String) = db
        .read(|c| {
            Ok(
                c.query_row("SELECT actor, action, entity FROM activity_log", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?,
            )
        })
        .unwrap();
    assert_eq!(
        (actor.as_str(), action.as_str(), entity.as_str()),
        ("me", "create", "project")
    );
}

#[test]
fn update_logs_only_changed_fields_with_before_and_after() {
    let db = Db::open_in_memory().unwrap();
    let id = new_project(&db);
    let before_changes = count(&db, "SELECT COUNT(*) FROM change_log");

    let changes = db
        .write(&Actor::Agent("Claude".into()), |w| {
            w.update(
                SyncTable::Projects,
                &id,
                obj(json!({"name": "Panelglass 2", "color": "#4B4FD8"})),
            )
        })
        .unwrap();
    assert_eq!(changes.after, obj(json!({"name": "Panelglass 2"})));
    assert_eq!(changes.before, obj(json!({"name": "Panelglass"})));
    // name + updated_at + device_id; color was unchanged.
    assert_eq!(
        count(&db, "SELECT COUNT(*) FROM change_log") - before_changes,
        3
    );

    let (actor, before, after): (String, String, String) = db
        .read(|c| {
            Ok(c.query_row(
                "SELECT actor, before_json, after_json FROM activity_log WHERE action = 'update'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        })
        .unwrap();
    assert_eq!(actor, "agent:Claude");
    assert_eq!(
        serde_json::from_str::<Value>(&before).unwrap(),
        json!({"name": "Panelglass"})
    );
    assert_eq!(
        serde_json::from_str::<Value>(&after).unwrap(),
        json!({"name": "Panelglass 2"})
    );
}

#[test]
fn no_op_update_writes_nothing() {
    let db = Db::open_in_memory().unwrap();
    let id = new_project(&db);
    let logs = count(&db, "SELECT COUNT(*) FROM change_log");
    let acts = count(&db, "SELECT COUNT(*) FROM activity_log");
    let changes = db
        .write(&Actor::Me, |w| {
            w.update(SyncTable::Projects, &id, obj(json!({"name": "Panelglass"})))
        })
        .unwrap();
    assert!(changes.is_empty());
    assert_eq!(count(&db, "SELECT COUNT(*) FROM change_log"), logs);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM activity_log"), acts);
}

#[test]
fn managed_columns_cannot_be_patched() {
    let db = Db::open_in_memory().unwrap();
    let id = new_project(&db);
    let changes = db
        .write(&Actor::Me, |w| {
            w.update(
                SyncTable::Projects,
                &id,
                obj(json!({"id": "x", "device_id": "evil", "deleted_at": 1})),
            )
        })
        .unwrap();
    assert!(changes.is_empty());
}

#[test]
fn unknown_and_unsafe_columns_are_rejected() {
    let db = Db::open_in_memory().unwrap();
    let id = new_project(&db);
    let r = db.write(&Actor::Me, |w| {
        w.update(SyncTable::Projects, &id, obj(json!({"nope": 1})))
    });
    assert!(matches!(r, Err(AppError::Internal(_))));
    let r = db.write(&Actor::Me, |w| {
        w.update(SyncTable::Projects, &id, obj(json!({"name = 'x'; --": 1})))
    });
    assert!(matches!(r, Err(AppError::Internal(_))));
}

#[test]
fn soft_delete_hides_row_from_updates_and_can_be_restored() {
    let db = Db::open_in_memory().unwrap();
    let id = new_project(&db);
    db.write(&Actor::Me, |w| w.soft_delete(SyncTable::Projects, &id))
        .unwrap();

    // Row still exists (no hard delete) but is marked deleted.
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM projects WHERE deleted_at IS NOT NULL"
        ),
        1
    );
    let r = db.write(&Actor::Me, |w| {
        w.update(SyncTable::Projects, &id, obj(json!({"name": "x"})))
    });
    assert!(matches!(r, Err(AppError::NotFound(_))));
    let r = db.write(&Actor::Me, |w| w.soft_delete(SyncTable::Projects, &id));
    assert!(matches!(r, Err(AppError::NotFound(_))));

    db.write(&Actor::Me, |w| w.restore_deleted(SyncTable::Projects, &id))
        .unwrap();
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM projects WHERE deleted_at IS NULL"
        ),
        1
    );
}

#[test]
fn failed_write_rolls_back_row_and_logs() {
    let db = Db::open_in_memory().unwrap();
    let r: AppResult<()> = db.write(&Actor::Me, |w| {
        w.insert(
            SyncTable::Projects,
            obj(json!({"key": "PG", "name": "Panelglass", "color": "#000"})),
        )?;
        Err(AppError::validation("stop"))
    });
    assert!(r.is_err());
    assert_eq!(count(&db, "SELECT COUNT(*) FROM projects"), 0);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM change_log"), 0);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM activity_log"), 0);
}

#[test]
fn ticket_numbers_are_unique_per_project() {
    let db = Db::open_in_memory().unwrap();
    let pid = new_project(&db);
    let ticket =
        |n: i64| obj(json!({"project_id": pid, "number": n, "title": "t", "status": "backlog"}));
    db.write(&Actor::Me, |w| w.insert(SyncTable::Tickets, ticket(1)))
        .unwrap();
    let dup = db.write(&Actor::Me, |w| w.insert(SyncTable::Tickets, ticket(1)));
    assert!(matches!(dup, Err(AppError::Db(_))));
}

#[test]
fn foreign_keys_are_enforced() {
    let db = Db::open_in_memory().unwrap();
    let r = db.write(&Actor::Me, |w| {
        w.insert(
            SyncTable::Tickets,
            obj(json!({"project_id": "missing", "number": 1, "title": "t"})),
        )
    });
    assert!(matches!(r, Err(AppError::Db(_))));
}

#[test]
fn shortcut_settings_store_only_changes_and_are_checked() {
    let db = Db::open_in_memory().unwrap();
    let s = db.read(settings::load).unwrap();
    assert_eq!(s.note_shortcut, "Ctrl+Alt+N");
    assert!(s.shortcuts.is_empty());

    let mut map = std::collections::BTreeMap::new();
    map.insert("palette".to_string(), "Ctrl+P".to_string());
    let s = db
        .write(&Actor::Me, |w| {
            settings::update(
                w,
                SettingsPatch {
                    note_shortcut: Some("Ctrl+Alt+J".into()),
                    shortcuts: Some(map.clone()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(s.note_shortcut, "Ctrl+Alt+J");
    assert_eq!(db.read(settings::load).unwrap().shortcuts, map);

    let bad = |p: SettingsPatch| db.write(&Actor::Me, |w| settings::update(w, p));
    assert!(matches!(
        bad(SettingsPatch {
            note_shortcut: Some("  ".into()),
            ..Default::default()
        }),
        Err(AppError::Validation(_))
    ));
    let mut long = std::collections::BTreeMap::new();
    long.insert("palette".to_string(), "x".repeat(41));
    assert!(matches!(
        bad(SettingsPatch {
            shortcuts: Some(long),
            ..Default::default()
        }),
        Err(AppError::Validation(_))
    ));
}

#[test]
fn settings_defaults_update_and_validation() {
    let db = Db::open_in_memory().unwrap();
    let s = db.read(settings::load).unwrap();
    assert_eq!(s.wip_limit, 3);
    assert_eq!(s.active_project_cap, 3);
    assert_eq!(s.daily_capacity_minutes, 300);
    assert!(s.agents_can_change);
    assert_eq!(s.backup_retention, 10);

    let s = db
        .write(&Actor::Me, |w| {
            settings::update(
                w,
                SettingsPatch {
                    wip_limit: Some(4),
                    theme: Some(Theme::Dark),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(s.wip_limit, 4);
    assert_eq!(s.theme, Theme::Dark);
    assert_eq!(db.read(settings::load).unwrap().wip_limit, 4);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM activity_log WHERE entity = 'settings'"
        ),
        1
    );
    // Settings are local only.
    assert_eq!(count(&db, "SELECT COUNT(*) FROM change_log"), 0);

    let bad = |p: SettingsPatch| db.write(&Actor::Me, |w| settings::update(w, p));
    assert!(matches!(
        bad(SettingsPatch {
            wip_limit: Some(0),
            ..Default::default()
        }),
        Err(AppError::Validation(_))
    ));
    for n in [0, 1, 4, 11] {
        assert!(matches!(
            bad(SettingsPatch {
                backup_retention: Some(n),
                ..Default::default()
            }),
            Err(AppError::Validation(_))
        ));
    }
    // A rejected patch changes nothing.
    assert_eq!(db.read(settings::load).unwrap().wip_limit, 4);
}

#[test]
fn old_backup_retention_is_read_as_an_allowed_choice() {
    assert_eq!(settings::fit_retention(60), 10);
    assert_eq!(settings::fit_retention(10), 10);
    assert_eq!(settings::fit_retention(7), 5);
    assert_eq!(settings::fit_retention(4), 3);
    assert_eq!(settings::fit_retention(1), 2);
    let db = Db::open_in_memory().unwrap();
    db.read(|c| {
        settings::set_raw(c, "backup_retention", &serde_json::json!(60), 0)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(db.read(settings::load).unwrap().backup_retention, 10);
}

#[test]
fn invalid_stored_setting_falls_back_to_default() {
    let db = Db::open_in_memory().unwrap();
    db.read(|c| {
        c.execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES ('wip_limit', '\"lots\"', 0)",
            [],
        )?;
        Ok(())
    })
    .unwrap();
    assert_eq!(db.read(settings::load).unwrap().wip_limit, 3);
}

#[test]
fn v3_rebuilds_tickets_and_keeps_references() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    embedded::migrations::runner()
        .set_target(refinery::Target::Version(2))
        .run(&mut conn)
        .unwrap();
    conn.execute_batch(
        "INSERT INTO projects (id, key, name, color, status, next_number, created_at, updated_at, device_id)
           VALUES ('p', 'PG', 'P', '#000000', 'active', 2, 0, 0, 'd');
         INSERT INTO tickets (id, project_id, number, title, status, created_at, updated_at, done_at, device_id)
           VALUES ('t', 'p', 1, 'Kept', 'done', 0, 0, 5, 'd');
         INSERT INTO comments (id, ticket_id, body_json, author, created_at, updated_at, device_id)
           VALUES ('c', 't', '{}', 'me', 0, 0, 'd');",
    )
    .unwrap();
    migrate(&mut conn).unwrap();
    let (title, status, done_at, archived): (String, String, i64, Option<i64>) = conn
        .query_row(
            "SELECT title, status, done_at, archived_at FROM tickets WHERE id = 't'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        (title.as_str(), status.as_str(), done_at, archived),
        ("Kept", "done", 5, None)
    );
    let fk: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);
    // The comment still points at a live ticket, and cancelled is allowed.
    conn.execute("UPDATE tickets SET status = 'cancelled' WHERE id = 't'", [])
        .unwrap();
    let err = conn.execute(
        "INSERT INTO comments (id, ticket_id, body_json, author, created_at, updated_at, device_id)
         VALUES ('c2', 'missing', '{}', 'me', 0, 0, 'd')",
        [],
    );
    assert!(err.is_err(), "foreign keys are enforced again");
}

#[test]
fn v6_splits_global_labels_per_project() {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
    embedded::migrations::runner()
        .set_target(refinery::Target::Version(5))
        .run(&mut conn)
        .unwrap();
    conn.execute_batch(
        "INSERT INTO projects (id, key, name, color, created_at, updated_at, device_id) VALUES
           ('pa', 'AA', 'A', '#4B4FD8', 0, 0, 'd'),
           ('pb', 'BB', 'B', '#4B4FD8', 0, 0, 'd'),
           ('pc', 'CC', 'C', '#4B4FD8', 0, 0, 'd');
         UPDATE projects SET deleted_at = 1 WHERE id = 'pc';
         INSERT INTO tickets (id, project_id, number, title, created_at, updated_at, device_id) VALUES
           ('ta', 'pa', 1, 'a', 0, 0, 'd'),
           ('tb', 'pb', 1, 'b', 0, 0, 'd');
         INSERT INTO labels (id, name, color, created_at, updated_at, device_id) VALUES
           ('used', 'ui', '#0F6E62', 0, 0, 'd'),
           ('spare', 'later', '#7A3FB0', 0, 0, 'd');
         INSERT INTO ticket_labels (id, ticket_id, label_id, created_at, updated_at, device_id) VALUES
           ('la', 'ta', 'used', 0, 0, 'd'),
           ('lb', 'tb', 'used', 0, 0, 'd');",
    )
    .unwrap();
    migrate(&mut conn).unwrap();

    let labels: Vec<(String, String, String)> = {
        let mut stmt = conn
            .prepare("SELECT id, project_id, name FROM labels ORDER BY project_id, name")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    // "ui" in both projects that use it (A keeps the id); "later" in each
    // live project; nothing in the deleted one.
    let names: Vec<(&str, &str)> = labels
        .iter()
        .map(|(_, p, n)| (p.as_str(), n.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![("pa", "later"), ("pa", "ui"), ("pb", "later"), ("pb", "ui")]
    );
    assert!(labels.iter().any(|(id, p, _)| id == "used" && p == "pa"));
    let link = |t: &str| -> (String, String) {
        conn.query_row(
            "SELECT l.project_id, l.name FROM ticket_labels tl JOIN labels l ON l.id = tl.label_id
             WHERE tl.ticket_id = ?1",
            [t],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    assert_eq!(link("ta"), ("pa".into(), "ui".into()));
    assert_eq!(link("tb"), ("pb".into(), "ui".into()));
    let id_b: String = conn
        .query_row(
            "SELECT label_id FROM ticket_labels WHERE ticket_id = 'tb'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(id_b.len(), 36);
    // Names are unique per project, ignoring case.
    assert!(
        conn.execute(
            "INSERT INTO labels (id, project_id, name, color, created_at, updated_at, device_id)
             VALUES ('x', 'pa', 'UI', '#0F6E62', 0, 0, 'd')",
            [],
        )
        .is_err()
    );
}
