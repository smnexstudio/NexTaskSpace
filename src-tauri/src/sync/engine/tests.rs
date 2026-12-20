#![allow(clippy::unwrap_used)]

use std::net::{TcpListener, TcpStream};

use serde_json::{Value, json};

use super::*;
use crate::blob::LocalFsBlobStore;
use crate::db::Db;
use crate::models::Actor;
use crate::services::{projects, tickets};
use crate::sync::session::{self, Ctx};
use crate::sync::wire;

fn from<T: serde::de::DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}

fn project(db: &Db, key: &str) -> String {
    db.write(&Actor::Me, |w| {
        projects::create(
            w,
            from(json!({"key": key, "name": key, "color": "#4B4FD8"})),
        )
    })
    .unwrap()
    .project
    .id
}

fn ticket(db: &Db, project_id: &str, title: &str) -> String {
    db.write(&Actor::Me, |w| {
        tickets::create(w, from(json!({"project_id": project_id, "title": title})))
    })
    .unwrap()
    .id
}

fn update_ticket(db: &Db, id: &str, patch: Value) {
    db.write(&Actor::Me, |w| tickets::update(w, id, from(patch)))
        .unwrap();
}

fn field<T: rusqlite::types::FromSql>(db: &Db, sql: &str, id: &str) -> T {
    db.read(|c| Ok(c.query_row(sql, [id], |r| r.get(0))?))
        .unwrap()
}

/// Sends everything `from` has that `to` lacks; returns what was applied.
fn send(from: &Db, to: &Db) -> Applied {
    let (changes, _, _) = from
        .read(|c| changes_after(c, 0, to.device_id(), 100_000))
        .unwrap();
    let local = to.device_id().to_string();
    let a = to
        .sync_write(|tx, now| apply(tx, &local, now, &changes))
        .unwrap();
    to.observe_time(a.newest);
    a
}

/// Both ways until neither side has anything new to settle.
fn sync(a: &Db, b: &Db) {
    for _ in 0..4 {
        send(a, b);
        send(b, a);
    }
}

fn baseline(db: &Db) {
    let d = db.device_id().to_string();
    db.sync_write(|tx, _| ensure_baseline(tx, &d)).unwrap();
}

fn snapshot(db: &Db) -> Vec<String> {
    db.read(|c| {
        let mut out = Vec::new();
        for (t, sql) in [
            ("p", "SELECT id||'|'||key||'|'||name||'|'||next_number FROM projects ORDER BY id"),
            (
                "t",
                "SELECT id||'|'||number||'|'||title||'|'||priority||'|'||COALESCE(deleted_at,'-') FROM tickets ORDER BY id",
            ),
        ] {
            let mut st = c.prepare(sql)?;
            let rows: Vec<String> = st
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<_>>()?;
            out.extend(rows.into_iter().map(|r| format!("{t}:{r}")));
        }
        Ok(out)
    })
    .unwrap()
}

#[test]
fn new_rows_reach_the_other_device() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Fix the header");
    sync(&a, &b);
    assert_eq!(
        field::<String>(&b, "SELECT title FROM tickets WHERE id = ?1", &t),
        "Fix the header"
    );
    assert_eq!(snapshot(&a), snapshot(&b));
}

#[test]
fn edits_to_different_fields_merge() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Old");
    sync(&a, &b);
    update_ticket(&a, &t, json!({"title": "New title"}));
    update_ticket(&b, &t, json!({"priority": "urgent"}));
    sync(&a, &b);
    for db in [&a, &b] {
        assert_eq!(
            field::<String>(db, "SELECT title FROM tickets WHERE id = ?1", &t),
            "New title"
        );
        assert_eq!(
            field::<String>(db, "SELECT priority FROM tickets WHERE id = ?1", &t),
            "urgent"
        );
    }
}

#[test]
fn the_newest_edit_to_a_field_wins() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Old");
    sync(&a, &b);
    update_ticket(&a, &t, json!({"title": "From A"}));
    std::thread::sleep(std::time::Duration::from_millis(5));
    update_ticket(&b, &t, json!({"title": "From B, later"}));
    sync(&a, &b);
    for db in [&a, &b] {
        assert_eq!(
            field::<String>(db, "SELECT title FROM tickets WHERE id = ?1", &t),
            "From B, later"
        );
    }
}

#[test]
fn deletes_reach_the_other_device() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Gone soon");
    sync(&a, &b);
    a.write(&Actor::Me, |w| tickets::delete(w, &t)).unwrap();
    sync(&a, &b);
    let gone: Option<i64> = field(&b, "SELECT deleted_at FROM tickets WHERE id = ?1", &t);
    assert!(gone.is_some());
}

#[test]
fn a_project_key_clash_renames_one_the_same_way_on_both() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let pa = project(&a, "WEB");
    let pb = project(&b, "WEB");
    sync(&a, &b);
    assert_eq!(snapshot(&a), snapshot(&b));
    let keys: Vec<String> = [&pa, &pb]
        .iter()
        .map(|id| field::<String>(&a, "SELECT key FROM projects WHERE id = ?1", id))
        .collect();
    assert!(keys.contains(&"WEB".to_string()));
    assert!(keys.contains(&"WEB2".to_string()));
    // The one with the higher id gave way.
    let renamed = if pa > pb { &pa } else { &pb };
    assert_eq!(
        field::<String>(&a, "SELECT key FROM projects WHERE id = ?1", renamed),
        "WEB2"
    );
}

#[test]
fn a_task_number_clash_renumbers_the_same_way_on_both() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    sync(&a, &b);
    let ta = ticket(&a, &p, "Made on A");
    let tb = ticket(&b, &p, "Made on B");
    assert_eq!(
        field::<i64>(&a, "SELECT number FROM tickets WHERE id = ?1", &ta),
        1
    );
    assert_eq!(
        field::<i64>(&b, "SELECT number FROM tickets WHERE id = ?1", &tb),
        1
    );
    sync(&a, &b);
    assert_eq!(snapshot(&a), snapshot(&b));
    let mut numbers: Vec<i64> = [&ta, &tb]
        .iter()
        .map(|id| field::<i64>(&a, "SELECT number FROM tickets WHERE id = ?1", id))
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, vec![1, 2]);
    // New tasks carry on after both.
    let next = ticket(&b, &p, "After");
    assert_eq!(
        field::<i64>(&b, "SELECT number FROM tickets WHERE id = ?1", &next),
        3
    );
}

#[test]
fn a_third_device_gets_changes_through_a_second() {
    let (a, b, c) = (
        Db::open_in_memory().unwrap(),
        Db::open_in_memory().unwrap(),
        Db::open_in_memory().unwrap(),
    );
    let p = project(&a, "WEB");
    ticket(&a, &p, "Relayed");
    sync(&a, &b);
    sync(&b, &c);
    assert_eq!(snapshot(&a), snapshot(&c));
}

#[test]
fn baseline_covers_rows_made_before_the_change_log() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Older than sync");
    a.read(|c| {
        c.execute("DELETE FROM change_log", [])?;
        Ok(())
    })
    .unwrap();
    baseline(&a);
    // A second run adds nothing.
    let d = a.device_id().to_string();
    assert_eq!(a.sync_write(|tx, _| ensure_baseline(tx, &d)).unwrap(), 0);
    sync(&a, &b);
    assert_eq!(
        field::<String>(&b, "SELECT title FROM tickets WHERE id = ?1", &t),
        "Older than sync"
    );
}

#[test]
fn applying_twice_changes_nothing() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    ticket(&a, &p, "Once");
    sync(&a, &b);
    let before = snapshot(&b);
    let again = send(&a, &b);
    assert_eq!(again.received, 0);
    assert_eq!(snapshot(&b), before);
}

#[test]
fn bad_and_far_future_changes_are_refused() {
    let a = Db::open_in_memory().unwrap();
    let ok = |table: &str, field: &str, ts: i64| Change {
        id: new_id(),
        table_name: table.into(),
        row_id: new_id(),
        field: field.into(),
        value_json: "\"x\"".into(),
        ts,
        device_id: "other".into(),
    };
    let now = crate::db::now_ms();
    let bad = vec![
        ok("sqlite_master", "name", now),
        ok("tickets", "no_such_field", now),
        ok("tickets", "id", now),
        ok("tickets", "title", now + 2 * MAX_AHEAD_MS),
        Change {
            value_json: "{not json".into(),
            ..ok("tickets", "title", now)
        },
    ];
    let local = a.device_id().to_string();
    let r = a
        .sync_write(|tx, now| apply(tx, &local, now, &bad))
        .unwrap();
    assert_eq!(r.received, 0);
    assert_eq!(r.refused, bad.len());
    assert_eq!(
        field::<i64>(&a, "SELECT COUNT(*) FROM tickets WHERE ?1 = ?1", "x"),
        0
    );
}

#[test]
fn a_task_before_its_project_waits_and_then_lands() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Child first");
    let (changes, _, _) = a
        .read(|c| changes_after(c, 0, b.device_id(), 100_000))
        .unwrap();
    let (tasks, rest): (Vec<Change>, Vec<Change>) =
        changes.into_iter().partition(|c| c.table_name == "tickets");
    let local = b.device_id().to_string();
    b.sync_write(|tx, now| apply(tx, &local, now, &tasks))
        .unwrap();
    assert_eq!(
        field::<i64>(&b, "SELECT COUNT(*) FROM tickets WHERE id = ?1", &t),
        0
    );
    assert_eq!(
        field::<i64>(
            &b,
            "SELECT COUNT(*) FROM sync_pending WHERE row_id = ?1",
            &t
        ),
        1
    );
    b.sync_write(|tx, now| apply(tx, &local, now, &rest))
        .unwrap();
    assert_eq!(
        field::<String>(&b, "SELECT title FROM tickets WHERE id = ?1", &t),
        "Child first"
    );
}

#[test]
fn peers_are_saved_and_removed() {
    let a = Db::open_in_memory().unwrap();
    a.sync_write(|tx, now| save_peer(tx, "dev-2", "LAPTOP", "windows", &[7; 32], now))
        .unwrap();
    let p = a.read(|c| peer(c, "dev-2")).unwrap().unwrap();
    assert_eq!((p.name.as_str(), p.key, p.cursor), ("LAPTOP", [7; 32], 0));
    a.sync_write(|tx, _| set_cursor(tx, "dev-2", 42)).unwrap();
    assert_eq!(a.read(|c| peer(c, "dev-2")).unwrap().unwrap().cursor, 42);
    a.sync_write(|tx, _| remove_peer(tx, "dev-2")).unwrap();
    assert!(a.read(peers).unwrap().is_empty());
}

#[test]
fn a_full_session_over_tcp_converges_both_ways() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let blobs_a = LocalFsBlobStore::new(dir.path().join("a")).unwrap();
    let blobs_b = LocalFsBlobStore::new(dir.path().join("b")).unwrap();
    let p = project(&a, "WEB");
    ticket(&a, &p, "From A");
    let q = project(&b, "APP");
    ticket(&b, &q, "From B");
    let key = [9u8; 32];
    for (db, other) in [(&a, &b), (&b, &a)] {
        db.sync_write(|tx, now| save_peer(tx, other.device_id(), "x", "windows", &key, now))
            .unwrap();
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::scope(|s| {
        let server = s.spawn(|| {
            let (stream, _) = listener.accept().unwrap();
            let mut ch = wire::handshake(stream, &key, false).unwrap();
            session::hello(&mut ch, (b.device_id(), "B", "windows")).unwrap();
            let ctx = Ctx {
                db: &b,
                blobs: &blobs_b,
                peer: a.device_id(),
            };
            session::run_answer(&mut ch, &ctx).unwrap()
        });
        let stream = TcpStream::connect(addr).unwrap();
        let mut ch = wire::handshake(stream, &key, true).unwrap();
        let hi = session::hello(&mut ch, (a.device_id(), "A", "windows")).unwrap();
        assert_eq!(hi.device_id, b.device_id());
        assert!(hi.clock_off.is_some_and(|d| d.abs() < 5_000));
        let ctx = Ctx {
            db: &a,
            blobs: &blobs_a,
            peer: b.device_id(),
        };
        let tally = session::run_caller(&mut ch, &ctx).unwrap();
        let answered = server.join().unwrap();
        assert!(tally.received > 0 && tally.sent > 0);
        assert!(tally.rows.iter().any(|(t, _)| t == "tickets"));
        assert_eq!(answered.received, tally.sent);
    });
    assert_eq!(snapshot(&a), snapshot(&b));
    // The cursor moved, so a second round sends nothing new.
    assert!(a.read(|c| peer(c, b.device_id())).unwrap().unwrap().cursor > 0);
}

#[test]
fn the_largest_attachment_syncs_over_tcp() {
    // A file at the attachment limit, which is what the app lets a person add.
    let size = crate::commands::files::MAX_ATTACHMENT_BYTES;
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let blobs_a = LocalFsBlobStore::new(dir.path().join("a")).unwrap();
    let blobs_b = LocalFsBlobStore::new(dir.path().join("b")).unwrap();
    let p = project(&b, "WEB");
    let t = ticket(&b, &p, "With a big file");
    let sha = blobs_b.put(&vec![7u8; size]).unwrap();
    b.write(&Actor::Me, |w| {
        crate::services::detail::add_attachment(
            w,
            crate::services::detail::NewAttachment {
                ticket_id: &t,
                sha256: &sha,
                filename: "big.bin",
                mime: "application/octet-stream",
                size: i64::try_from(size).unwrap(),
                width: None,
                height: None,
            },
        )
    })
    .unwrap();
    let key = [9u8; 32];
    for (db, other) in [(&a, &b), (&b, &a)] {
        db.sync_write(|tx, now| save_peer(tx, other.device_id(), "x", "windows", &key, now))
            .unwrap();
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::scope(|s| {
        let server = s.spawn(|| {
            let (stream, _) = listener.accept().unwrap();
            let mut ch = wire::handshake(stream, &key, false).unwrap();
            session::hello(&mut ch, (b.device_id(), "B", "windows")).unwrap();
            let ctx = Ctx {
                db: &b,
                blobs: &blobs_b,
                peer: a.device_id(),
            };
            session::run_answer(&mut ch, &ctx).unwrap();
        });
        let stream = TcpStream::connect(addr).unwrap();
        let mut ch = wire::handshake(stream, &key, true).unwrap();
        session::hello(&mut ch, (a.device_id(), "A", "windows")).unwrap();
        let ctx = Ctx {
            db: &a,
            blobs: &blobs_a,
            peer: b.device_id(),
        };
        let tally = session::run_caller(&mut ch, &ctx).unwrap();
        server.join().unwrap();
        assert_eq!(tally.files, 1, "the file arrived");
    });
    assert!(blobs_a.exists(&sha).unwrap());
    assert_eq!(blobs_a.get(&sha).unwrap().len(), size);
}

#[test]
fn compaction_keeps_every_winner_and_the_newest_row() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "First");
    for title in ["Second", "Third", "Fourth"] {
        update_ticket(&a, &t, json!({"title": title}));
    }
    let count = |db: &Db| field::<i64>(db, "SELECT COUNT(*) FROM change_log WHERE ?1 = ?1", "x");
    let top_before = a.read(top).unwrap();
    // Nothing is old enough yet.
    assert_eq!(a.sync_write(|tx, now| compact(tx, now)).unwrap(), 0);
    let before = count(&a);
    // As if a month and a day went by.
    let later = crate::db::now_ms() + KEEP_MS + 24 * 60 * 60 * 1000;
    let removed = a.sync_write(|tx, _| compact(tx, later)).unwrap();
    assert!(
        removed >= 3,
        "the three beaten titles go, removed {removed}"
    );
    assert_eq!(count(&a), before - i64::try_from(removed).unwrap());
    // The newest position stays, so positions are not reused.
    assert_eq!(a.read(top).unwrap(), top_before);
    let titles = field::<i64>(
        &a,
        "SELECT COUNT(*) FROM change_log WHERE row_id = ?1 AND field = 'title'",
        &t,
    );
    assert_eq!(titles, 1);
    // A device that was away the whole time still ends up the same.
    sync(&a, &b);
    assert_eq!(snapshot(&a), snapshot(&b));
    assert_eq!(
        field::<String>(&b, "SELECT title FROM tickets WHERE id = ?1", &t),
        "Fourth"
    );
}

#[test]
fn an_edit_lost_to_another_device_is_marked_and_can_be_put_back() {
    use crate::services::{ticket_history, ticket_write};
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Old");
    sync(&a, &b);
    update_ticket(&a, &t, json!({"title": "From A", "priority": "high"}));
    std::thread::sleep(std::time::Duration::from_millis(5));
    update_ticket(&b, &t, json!({"title": "From B, later"}));
    // What B's sync brings in, as the summary sees it.
    let got = send(&a, &b);
    send(&b, &a);
    sync(&a, &b);

    for db in [&a, &b] {
        let events = db.read(|c| ticket_history::list(c, &t)).unwrap();
        let title = |v: &str| {
            events
                .iter()
                .find(|e| e.field == "title" && e.new_text.as_deref() == Some(v))
                .unwrap()
        };
        assert!(title("From A").lost, "A's title lost to B's later one");
        assert!(!title("From B, later").lost);
        // Fields only one device changed are not marked.
        assert!(
            events
                .iter()
                .filter(|e| e.field == "priority")
                .all(|e| !e.lost)
        );
    }

    // The note after B's sync names the task and the field.
    let clashes = b
        .read(|c| crate::sync::summary::clashes(c, &got.rows))
        .unwrap();
    assert_eq!(clashes.len(), 1);
    assert_eq!(clashes[0].task.id, t);
    assert_eq!(clashes[0].fields, vec!["title".to_string()]);
    let (items, more) = b
        .read(|c| crate::sync::summary::changes(c, &got.rows))
        .unwrap();
    assert_eq!(more, 0);
    assert!(
        items
            .iter()
            .any(|i| i.kind == "task" && i.id == t && i.label.ends_with("From B, later"))
    );

    // "Use this version" on A brings A's title back, and it syncs.
    let lost = a
        .read(|c| ticket_history::list(c, &t))
        .unwrap()
        .into_iter()
        .find(|e| e.lost)
        .unwrap();
    a.write(&Actor::Me, |w| ticket_write::restore_event(w, &lost.id))
        .unwrap();
    sync(&a, &b);
    for db in [&a, &b] {
        assert_eq!(
            field::<String>(db, "SELECT title FROM tickets WHERE id = ?1", &t),
            "From A"
        );
    }
}

#[test]
fn edits_made_one_after_another_are_not_marked_lost() {
    use crate::services::ticket_history;
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    let t = ticket(&a, &p, "Old");
    sync(&a, &b);
    update_ticket(&a, &t, json!({"title": "From A"}));
    sync(&a, &b);
    update_ticket(&b, &t, json!({"title": "Then B"}));
    sync(&a, &b);
    let events = a.read(|c| ticket_history::list(c, &t)).unwrap();
    assert!(events.iter().all(|e| !e.lost));
}

#[test]
fn summary_lists_tasks_and_projects_by_name() {
    let (a, b) = (Db::open_in_memory().unwrap(), Db::open_in_memory().unwrap());
    let p = project(&a, "WEB");
    ticket(&a, &p, "Fix the header");
    let got = send(&a, &b);
    let (items, _) = b
        .read(|c| crate::sync::summary::changes(c, &got.rows))
        .unwrap();
    assert!(
        items
            .iter()
            .any(|i| i.kind == "task" && i.label == "WEB-1 · Fix the header")
    );
    assert!(
        items
            .iter()
            .any(|i| i.kind == "project" && i.label == "WEB · WEB")
    );
}

#[test]
fn a_device_can_be_renamed_here_and_keeps_its_own_name() {
    let a = Db::open_in_memory().unwrap();
    a.sync_write(|tx, now| save_peer(tx, "dev-2", "fedora", "linux", &[7; 32], now))
        .unwrap();
    a.sync_write(|tx, _| set_alias(tx, "dev-2", Some("Kitchen laptop")))
        .unwrap();
    a.sync_write(|tx, _| set_peer_name(tx, "dev-2", "fedora-41"))
        .unwrap();
    // Pairing again keeps the name given here.
    a.sync_write(|tx, now| save_peer(tx, "dev-2", "fedora-41", "linux", &[8; 32], now))
        .unwrap();
    let p = a.read(|c| peer(c, "dev-2")).unwrap().unwrap();
    assert_eq!(
        (p.name.as_str(), p.alias.as_deref()),
        ("fedora-41", Some("Kitchen laptop"))
    );
    a.sync_write(|tx, _| set_alias(tx, "dev-2", None)).unwrap();
    assert_eq!(a.read(|c| peer(c, "dev-2")).unwrap().unwrap().alias, None);
}
