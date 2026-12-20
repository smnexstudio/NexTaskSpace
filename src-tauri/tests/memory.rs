//! Memory stays bounded through long runs of writes, syncs and backups.
//!
//! A counting allocator tracks the live Rust heap; SQLite keeps its own heap,
//! read with `sqlite3_memory_used`. Each run warms up first (caches fill),
//! then is measured at three checkpoints. Live memory may move a little but
//! must not keep growing: a leak of a few hundred bytes per round shows up
//! as steady growth across the checkpoints and fails the test.
//!
//! Run alone: cargo test --test memory -- --nocapture

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use nextaskspace_lib::backup::{self, BackupKind};
use nextaskspace_lib::blob::LocalFsBlobStore;
use nextaskspace_lib::db::Db;
use nextaskspace_lib::models::{Actor, NewProject, NewTicket, TicketPatch};
use nextaskspace_lib::services::{detail, projects, tickets};
use nextaskspace_lib::sync::engine;
use serde_json::json;

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);

fn signed(n: usize) -> isize {
    isize::try_from(n).unwrap_or(isize::MAX)
}

// SAFETY: every call is passed straight to the system allocator; the
// counter only adds up sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(signed(l.size()), Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(signed(l.size()), Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(signed(l.size()), Ordering::Relaxed);
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        LIVE.fetch_add(signed(new) - signed(l.size()), Ordering::Relaxed);
        unsafe { System.realloc(p, l, new) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// The counter is process-wide: runs take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn rust_heap() -> isize {
    LIVE.load(Ordering::Relaxed)
}

fn sqlite_heap() -> isize {
    // SAFETY: a read-only counter in SQLite, safe from any thread.
    let used = unsafe { rusqlite::ffi::sqlite3_memory_used() };
    isize::try_from(used).unwrap_or(isize::MAX)
}

const KB: isize = 1024;
const MB: isize = 1024 * KB;

/// Runs `round` `warmup` times, then `per_step` times between each of three
/// checkpoints, and fails if live memory keeps growing.
fn bounded(
    name: &str,
    warmup: usize,
    per_step: usize,
    rust_slack: isize,
    mut round: impl FnMut(usize),
) {
    let mut i = 0;
    for _ in 0..warmup {
        round(i);
        i += 1;
    }
    let mut points = Vec::new();
    for _ in 0..3 {
        for _ in 0..per_step {
            round(i);
            i += 1;
        }
        points.push((rust_heap(), sqlite_heap()));
    }
    let (r0, s0) = points[0];
    let (r1, _) = points[1];
    let (r2, s2) = points[2];
    println!(
        "{name}: {i} rounds; Rust heap {} KB → {} KB → {} KB; SQLite heap {} KB → {} KB",
        r0 / KB,
        r1 / KB,
        r2 / KB,
        s0 / KB,
        s2 / KB
    );
    let grew = r2 - r0;
    assert!(
        grew <= rust_slack,
        "{name}: the Rust heap grew by {} KB over {} rounds after warm-up ({} bytes a round)",
        grew / KB,
        2 * per_step,
        grew / signed(2 * per_step)
    );
    // Steady growth in both halves is a leak even below the slack.
    let (first, second) = (r1 - r0, r2 - r1);
    assert!(
        !(first > 64 * KB && second > 64 * KB),
        "{name}: the Rust heap keeps growing (+{} KB, then +{} KB)",
        first / KB,
        second / KB
    );
    // SQLite's page cache is capped; the files grow, its memory must not.
    assert!(
        s2 - s0 <= 4 * MB,
        "{name}: SQLite memory grew by {} KB",
        (s2 - s0) / KB
    );
}

fn project(db: &Db, key: &str) -> String {
    db.write(&Actor::Me, |w| {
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
    .project
    .id
}

fn open(dir: &Path, name: &str) -> Db {
    Db::open(&dir.join(name)).unwrap()
}

#[test]
fn writes_keep_memory_bounded() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let db = open(dir.path(), "a.db");
    let pid = project(&db, "MEM");
    let doc = json!({"type": "doc", "content": [{"type": "paragraph",
        "content": [{"type": "text", "text": "A comment with some words in it"}]}]})
    .to_string();
    bounded("writes", 100, 200, 512 * KB, |i| {
        let t = db
            .write(&Actor::Me, |w| {
                tickets::create(
                    w,
                    NewTicket {
                        project_id: pid.clone(),
                        title: format!("Task number {i}"),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        db.write(&Actor::Me, |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    title: Some(format!("Task number {i}, renamed")),
                    ..Default::default()
                },
            )
        })
        .unwrap();
        db.write(&Actor::Me, |w| detail::add_comment(w, &t.id, &doc, "me"))
            .unwrap();
        let _ = db.read(|c| tickets::get(c, &t.id)).unwrap();
    });
}

#[test]
fn syncing_two_devices_keeps_memory_bounded() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let a = open(dir.path(), "a.db");
    let b = open(dir.path(), "b.db");
    let pid = project(&a, "SYN");
    let (mut from_a, mut from_b) = (0_i64, 0_i64);
    // Sends what `from` has written since `cursor` to `to`.
    let send = |from: &Db, to: &Db, cursor: &mut i64| loop {
        let (changes, next, more) = from
            .read(|c| engine::changes_after(c, *cursor, to.device_id(), 500))
            .unwrap();
        *cursor = next;
        let local = to.device_id().to_string();
        let applied = to
            .sync_write(|tx, now| engine::apply(tx, &local, now, &changes))
            .unwrap();
        to.observe_time(applied.newest);
        if !more {
            break;
        }
    };
    bounded("sync", 100, 200, 512 * KB, |i| {
        let t = a
            .write(&Actor::Me, |w| {
                tickets::create(
                    w,
                    NewTicket {
                        project_id: pid.clone(),
                        title: format!("Made on A {i}"),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        send(&a, &b, &mut from_a);
        b.write(&Actor::Me, |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    title: Some(format!("Edited on B {i}")),
                    ..Default::default()
                },
            )
        })
        .unwrap();
        send(&b, &a, &mut from_b);
    });
    // Both devices ended up with the same tasks.
    let count = |db: &Db| {
        db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM tickets", [], |r| r.get::<_, i64>(0))?))
            .unwrap()
    };
    assert_eq!(count(&a), count(&b));
}

#[test]
fn backups_keep_memory_bounded() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let db = open(dir.path(), "a.db");
    let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
    let pid = project(&db, "BAK");
    for i in 0..200 {
        db.write(&Actor::Me, |w| {
            tickets::create(
                w,
                NewTicket {
                    project_id: pid.clone(),
                    title: format!("Backed up {i}"),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    }
    let out = dir.path().join("backups");
    bounded("backups", 15, 25, 512 * KB, |_| {
        backup::create(&db, &blobs, &out, BackupKind::Auto, true).unwrap();
        backup::prune(&out, 3).unwrap();
    });
    assert_eq!(backup::list(&out).unwrap().len(), 3);
}
