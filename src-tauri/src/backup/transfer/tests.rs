use super::*;
use crate::blob::LocalFsBlobStore;
use crate::models::{NewProject, NewTicket, TicketPatch};
use crate::services::{detail, tickets};

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    db: Db,
    blobs: LocalFsBlobStore,
}

fn env(name: &str, root: &Path) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let _ = name;
    let db = Db::open(&dir.path().join("live.db")).unwrap();
    let blobs = LocalFsBlobStore::new(dir.path().join("blobs")).unwrap();
    Env {
        root: root.to_path_buf(),
        _dir: dir,
        db,
        blobs,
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

fn retitle(db: &Db, id: &str, title: &str) {
    db.write(&Actor::Me, |w| {
        tickets::update(
            w,
            id,
            TicketPatch {
                title: Some(title.into()),
                ..Default::default()
            },
        )
    })
    .unwrap();
}

fn title(db: &Db, id: &str) -> String {
    db.read(|c| {
        Ok(
            c.query_row("SELECT title FROM tickets WHERE id = ?1", [id], |r| {
                r.get(0)
            })?,
        )
    })
    .unwrap()
}

fn live_tickets(db: &Db) -> i64 {
    db.read(|c| {
        Ok(c.query_row(
            "SELECT COUNT(*) FROM tickets WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?)
    })
    .unwrap()
}

fn counts<'a>(p: &'a ImportPlan, entity: &str) -> &'a EntityCounts {
    p.counts.iter().find(|c| c.entity == entity).unwrap()
}

/// A workspace with a project, two tickets, a label, a comment and an image.
fn seeded(root: &Path) -> (Env, String, String) {
    let e = env("src", root);
    let p = project(&e.db, "PG");
    let a = ticket(&e.db, &p, "First");
    let _b = ticket(&e.db, &p, "Second");
    retitle(&e.db, &a, "First, renamed");
    let sha = e.blobs.put(b"png bytes").unwrap();
    e.db.write(&Actor::Me, |w| {
        let l = labels::create_label(w, &p, "ui", "#4B4FD8")?;
        ticket_write::set_labels(w, &a, &[l.id])?;
        let body = crate::richtext::markdown_to_json_str("Looks good").unwrap();
        detail::add_comment(w, &a, &body, "me")?;
        detail::add_attachment(
            w,
            detail::NewAttachment {
                ticket_id: &a,
                sha256: &sha,
                filename: "a.png",
                mime: "image/png",
                size: 9,
                width: None,
                height: None,
            },
        )?;
        Ok(())
    })
    .unwrap();
    (e, p, a)
}

#[test]
fn export_then_import_into_an_empty_workspace() {
    let out = tempfile::tempdir().unwrap();
    let (src, _p, a) = seeded(out.path());
    let file = out.path().join("ws.json");
    let r = export_workspace(&src.db, &src.blobs, &file).unwrap();
    assert_eq!((r.tickets, r.images), (2, 1));
    assert!(out.path().join("ws.images.zip").exists());
    let json: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(json["format"], FORMAT);
    assert!(json["schema_version"].as_i64().unwrap() >= 6);
    assert!(json["history"].as_array().unwrap().len() >= 3);

    let dst = env("dst", &src.root);
    let first = plan(&dst.db, &dst.blobs, &file, ImportMode::Merge, None).unwrap();
    assert!(first.collisions.is_empty());
    assert_eq!(counts(&first, "Tasks").new, 2);
    assert_eq!(counts(&first, "Comments").new, 1);
    assert_eq!(first.missing_images, 0);
    // The dry run changed nothing.
    assert_eq!(live_tickets(&dst.db), 0);

    apply(
        &dst.db,
        &dst.blobs,
        &out.path().join("b"),
        &file,
        ImportMode::Merge,
        None,
        None,
    )
    .unwrap();
    assert_eq!(live_tickets(&dst.db), 2);
    assert_eq!(title(&dst.db, &a), "First, renamed");
    let sha = crate::blob::sha256_hex(b"png bytes");
    assert!(dst.blobs.exists(&sha).unwrap());
    // The ticket keeps its key, label and history, plus an "imported" event.
    let t = dst.db.read(|c| tickets::get(c, &a)).unwrap();
    assert_eq!(t.key, "PG-1");
    assert_eq!(t.labels.len(), 1);
    let h = dst
        .db
        .read(|c| crate::services::ticket_history::list(c, &a))
        .unwrap();
    assert!(h.iter().any(|e| e.field == "imported"));
    assert!(h.iter().any(|e| e.field == "title"));
    // The next ticket never reuses a key.
    let p2 = t.project_id.clone();
    let n = ticket(&dst.db, &p2, "Third");
    assert_eq!(dst.db.read(|c| tickets::get(c, &n)).unwrap().key, "PG-3");

    // Importing the same file again changes nothing.
    let again = plan(&dst.db, &dst.blobs, &file, ImportMode::Merge, None).unwrap();
    assert_eq!(counts(&again, "Tasks").new, 0);
    assert_eq!(counts(&again, "Tasks").updated, 0);
}

#[test]
fn a_locked_workspace_export_needs_its_passphrase_and_imports_with_it() {
    let out = tempfile::tempdir().unwrap();
    let (src, _p, a) = seeded(out.path());
    let file = out.path().join("ws.json");
    let pass = "correct horse battery";
    // Too short is refused, and nothing is written.
    assert!(export_workspace_with(&src.db, &src.blobs, &file, Some("short")).is_err());
    assert!(!out.path().join("ws.zip").exists());

    let r = export_workspace_with(&src.db, &src.blobs, &file, Some(pass)).unwrap();
    assert_eq!((r.tickets, r.images), (2, 1));
    let locked = out.path().join("ws.zip");
    assert_eq!(r.path, locked.display().to_string());
    assert!(r.images_path.is_none());
    assert!(!file.exists(), "no plain JSON is left beside it");
    assert!(!out.path().join("ws.images.zip").exists());
    assert!(is_zip(&locked).unwrap());
    // Nothing readable in the file.
    let raw = std::fs::read(&locked).unwrap();
    let has = |needle: &[u8]| raw.windows(needle.len()).any(|w| w == needle);
    assert!(!has(b"nextaskspace-workspace") && !has(b"png bytes") && !has(b"First"));

    let dst = env("dst", &src.root);
    let asked =
        |pass: Option<&str>| plan_with(&dst.db, &dst.blobs, &locked, ImportMode::Merge, None, pass);
    let why = |r: AppResult<ImportPlan>| match r {
        Err(AppError::Validation(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert!(why(asked(None)).contains("locked with a passphrase"));
    assert!(why(asked(Some(""))).contains("locked with a passphrase"));
    assert!(why(asked(Some("wrong passphrase"))).contains("doesn't open"));
    assert_eq!(live_tickets(&dst.db), 0);

    let p = asked(Some(pass)).unwrap();
    assert_eq!(counts(&p, "Tasks").new, 2);
    assert_eq!(p.missing_images, 0);
    assert_eq!(live_tickets(&dst.db), 0, "the dry run changed nothing");
    apply_with(
        &dst.db,
        &dst.blobs,
        &out.path().join("b"),
        &locked,
        ImportMode::Merge,
        None,
        None,
        Some(pass),
    )
    .unwrap();
    assert_eq!(live_tickets(&dst.db), 2);
    assert_eq!(title(&dst.db, &a), "First, renamed");
    assert!(
        dst.blobs
            .exists(&crate::blob::sha256_hex(b"png bytes"))
            .unwrap()
    );
}

#[test]
fn merge_keeps_the_newer_side() {
    let out = tempfile::tempdir().unwrap();
    let (src, _p, a) = seeded(out.path());
    let file = out.path().join("ws.json");
    export_workspace(&src.db, &src.blobs, &file).unwrap();
    let dst = env("dst", &src.root);
    apply(
        &dst.db,
        &dst.blobs,
        &out.path().join("b"),
        &file,
        ImportMode::Merge,
        None,
        None,
    )
    .unwrap();

    // Edited here after the export: the local edit is newer and stays.
    retitle(&dst.db, &a, "Local edit");
    let plan1 = plan(&dst.db, &dst.blobs, &file, ImportMode::Merge, None).unwrap();
    assert_eq!(counts(&plan1, "Tasks").updated, 0);
    apply(
        &dst.db,
        &dst.blobs,
        &out.path().join("b"),
        &file,
        ImportMode::Merge,
        None,
        None,
    )
    .unwrap();
    assert_eq!(title(&dst.db, &a), "Local edit");

    // Edited at the source later still: the file is newer and wins.
    std::thread::sleep(std::time::Duration::from_millis(5));
    retitle(&src.db, &a, "Source edit");
    export_workspace(&src.db, &src.blobs, &file).unwrap();
    let plan2 = plan(&dst.db, &dst.blobs, &file, ImportMode::Merge, None).unwrap();
    assert_eq!(counts(&plan2, "Tasks").updated, 1);
    apply(
        &dst.db,
        &dst.blobs,
        &out.path().join("b"),
        &file,
        ImportMode::Merge,
        None,
        None,
    )
    .unwrap();
    assert_eq!(title(&dst.db, &a), "Source edit");
}

#[test]
fn a_key_collision_stops_the_import() {
    let out = tempfile::tempdir().unwrap();
    let (src, _p, _a) = seeded(out.path());
    let file = out.path().join("ws.json");
    export_workspace(&src.db, &src.blobs, &file).unwrap();

    // A different workspace that also has a PG project.
    let dst = env("dst", &src.root);
    let p = project(&dst.db, "PG");
    ticket(&dst.db, &p, "Mine");
    let first = plan(&dst.db, &dst.blobs, &file, ImportMode::Merge, None).unwrap();
    assert!(!first.collisions.is_empty());
    assert!(first.collisions[0].contains("PG"));
    let err = apply(
        &dst.db,
        &dst.blobs,
        &out.path().join("b"),
        &file,
        ImportMode::Merge,
        None,
        None,
    )
    .unwrap_err();
    assert!(matches!(err, AppError::Conflict(_)));
    assert_eq!(live_tickets(&dst.db), 1);
}

#[test]
fn replace_needs_the_name_and_backs_up_first() {
    let out = tempfile::tempdir().unwrap();
    let (src, p, a) = seeded(out.path());
    let file = out.path().join("ws.json");
    export_workspace(&src.db, &src.blobs, &file).unwrap();

    // A ticket added after the export goes; an edited one goes back.
    let extra = ticket(&src.db, &p, "Added later");
    retitle(&src.db, &a, "Edited later");

    let plan1 = plan(&src.db, &src.blobs, &file, ImportMode::Replace, Some(&p)).unwrap();
    assert_eq!(plan1.confirm_text.as_deref(), Some("PG project"));
    assert_eq!(counts(&plan1, "Tasks").removed, 1);
    assert_eq!(counts(&plan1, "Tasks").updated, 1);

    let backups = out.path().join("b");
    let err = apply(
        &src.db,
        &src.blobs,
        &backups,
        &file,
        ImportMode::Replace,
        Some(&p),
        Some("PG"),
    )
    .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));
    assert!(!backups.exists());

    let done = apply(
        &src.db,
        &src.blobs,
        &backups,
        &file,
        ImportMode::Replace,
        Some(&p),
        Some("PG project"),
    )
    .unwrap();
    let backup = done.backup.unwrap();
    assert_eq!(backup.manifest.kind, BackupKind::Safety);
    assert_eq!(backup.manifest.tickets, 3);
    assert_eq!(title(&src.db, &a), "First, renamed");
    assert_eq!(live_tickets(&src.db), 2);
    // The removed ticket's key is not handed out again.
    let n = ticket(&src.db, &p, "New");
    assert_eq!(src.db.read(|c| tickets::get(c, &n)).unwrap().key, "PG-4");
    // Both sides of the replace are undoable history.
    let h = src
        .db
        .read(|c| crate::services::ticket_history::list(c, &extra))
        .unwrap();
    assert!(h.iter().any(|e| e.field == "deleted"));

    let whole = plan(&src.db, &src.blobs, &file, ImportMode::Replace, None).unwrap();
    assert_eq!(whole.confirm_text.as_deref(), Some(WORKSPACE_CONFIRM));
}

#[test]
fn rejects_other_files_and_newer_schemas() {
    let out = tempfile::tempdir().unwrap();
    let e = env("x", out.path());
    let f = out.path().join("x.json");
    std::fs::write(
        &f,
        r#"{"format":"other","schema_version":1,"exported_at":0}"#,
    )
    .unwrap();
    assert!(plan(&e.db, &e.blobs, &f, ImportMode::Merge, None).is_err());
    std::fs::write(
        &f,
        format!(r#"{{"format":"{FORMAT}","schema_version":999,"exported_at":0}}"#),
    )
    .unwrap();
    let err = plan(&e.db, &e.blobs, &f, ImportMode::Merge, None).unwrap_err();
    assert!(err.to_string().contains("newer"));
}
