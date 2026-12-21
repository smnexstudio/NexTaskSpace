#![allow(clippy::unwrap_used)]

use super::*;
use crate::models::{NewProject, SettingsPatch};

fn setup() -> Db {
    let db = Db::open_in_memory().unwrap();
    db.write(&Actor::Me, |w| {
        projects::create(
            w,
            NewProject {
                key: "PG".into(),
                name: "Panelglass".into(),
                color: "#4B4FD8".into(),
                description: None,
            },
        )
    })
    .unwrap();
    db
}

#[test]
fn data_folder_matches_the_app_on_each_system() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).into())
        }
    };
    let id = |p: &str| Some(PathBuf::from(p).join(APP_ID));
    assert_eq!(
        data_dir_for(
            "windows",
            env(&[("APPDATA", r"C:\Users\a\AppData\Roaming"), ("HOME", "/h")])
        ),
        id(r"C:\Users\a\AppData\Roaming")
    );
    assert_eq!(
        data_dir_for("macos", env(&[("HOME", "/Users/a")])),
        Some(PathBuf::from("/Users/a/Library/Application Support").join(APP_ID))
    );
    assert_eq!(
        data_dir_for("linux", env(&[("HOME", "/home/a")])),
        id("/home/a/.local/share")
    );
    assert_eq!(
        data_dir_for(
            "linux",
            env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/data")])
        ),
        id("/data")
    );
    // A relative or empty XDG_DATA_HOME is ignored, as the spec says.
    assert_eq!(
        data_dir_for(
            "linux",
            env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "rel")])
        ),
        id("/home/a/.local/share")
    );
    assert_eq!(
        data_dir_for("linux", env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "")])),
        id("/home/a/.local/share")
    );
    // NTS_DATA_DIR wins everywhere; nothing to go on gives None.
    assert_eq!(
        data_dir_for("linux", env(&[("HOME", "/home/a"), ("NTS_DATA_DIR", "/x")])),
        Some(PathBuf::from("/x"))
    );
    assert_eq!(data_dir_for("windows", env(&[])), None);
    assert_eq!(data_dir_for("linux", env(&[])), None);
}

fn cli(db: &Db, line: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = line.iter().map(|s| (*s).to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_with(db, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn add_list_show_and_history_actor() {
    let db = setup();
    let pg = db.read(|c| projects::get_by_key(c, "PG")).unwrap().unwrap();
    db.write(&Actor::Me, |w| {
        labels::create_label(w, &pg.id, "ui", "#4B4FD8")
    })
    .unwrap();
    let (code, out, _) = cli(
        &db,
        &[
            "add",
            "pg",
            "Wire bubbles",
            "--type",
            "bug",
            "--priority",
            "high",
            "--label",
            "ui",
            "--due",
            "2026-12-24",
        ],
    );
    assert_eq!(code, EXIT_OK);
    assert_eq!(out.trim(), "Created PG-1 Wire bubbles");
    let (_, out, _) = cli(&db, &["list", "--project", "PG"]);
    assert!(out.contains("PG-1") && out.contains("due 2026-12-24") && out.contains("#ui"));
    let (_, out, _) = cli(&db, &["list", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v[0]["key"], "PG-1");
    assert_eq!(v[0]["type"], "bug");
    let (_, out, _) = cli(&db, &["show", "PG-1", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["priority"], "high");

    assert_eq!(cli(&db, &["comment", "PG-1", "Looks **good**"]).0, EXIT_OK);
    assert_eq!(cli(&db, &["label", "PG-1", "remove", "ui"]).0, EXIT_OK);
    let t = db.read(|c| tickets::resolve(c, "PG-1")).unwrap();
    let events = db.read(|c| ticket_history::list(c, &t.id)).unwrap();
    assert!(!events.is_empty());
    assert!(events.iter().all(|e| e.actor == "cli"));
    assert!(events.iter().any(|e| e.field == "comment"));
    let (_, out, _) = cli(&db, &["show", "PG-1"]);
    assert!(out.contains("Looks **good**"));
    let (code, out, _) = cli(&db, &["history", "PG-1", "--json"]);
    assert_eq!(code, EXIT_OK);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(
        v.as_array()
            .unwrap()
            .iter()
            .any(|e| e["field"] == "comment")
    );
}

#[test]
fn agents_are_named_and_can_be_undone_in_the_app() {
    let db = setup();
    let (code, out, err) = cli(
        &db,
        &[
            "add",
            "PG",
            "Login fails",
            "--description",
            "On **Safari**",
            "--estimate",
            "90",
            "--status",
            "ready",
            "--agent",
            "Claude",
            "--json",
        ],
    );
    assert_eq!(code, EXIT_OK, "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["key"], "PG-1");
    assert_eq!(v["estimate_minutes"], 90);
    assert_eq!(
        cli(&db, &["comment", "PG-1", "Found it", "--agent", "Claude"]).0,
        EXIT_OK
    );
    assert_eq!(
        cli(
            &db,
            &[
                "edit",
                "PG-1",
                "--priority",
                "urgent",
                "--due",
                "2026-12-24",
                "--agent",
                "Claude"
            ]
        )
        .0,
        EXIT_OK
    );
    assert_eq!(
        cli(&db, &["edit", "PG-1", "--due", "none", "--agent", "Claude"]).0,
        EXIT_OK
    );
    assert_eq!(
        cli(&db, &["plan", "add", "PG-1", "--agent", "Claude"]).0,
        EXIT_OK
    );

    let (_, out, _) = cli(&db, &["show", "PG-1", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["priority"], "urgent");
    assert!(v["due_date"].is_null());
    assert!(v["description"].as_str().unwrap().contains("**Safari**"));
    assert_eq!(v["comments"][0]["author"], "Claude");
    assert_eq!(v["comments"][0]["is_agent"], true);

    let t = db.read(|c| tickets::resolve(c, "PG-1")).unwrap();
    let events = db.read(|c| ticket_history::list(c, &t.id)).unwrap();
    assert!(
        events.iter().all(|e| e.actor == "agent:Claude"),
        "{events:?}"
    );
    let agent_rows = db
        .read(|c| services::activity::recent(c, 50, true))
        .unwrap();
    assert!(!agent_rows.is_empty());
    assert!(agent_rows.iter().any(|a| a.can_undo));

    let (_, out, _) = cli(&db, &["today", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["focus"][0]["key"], "PG-1");
    let (_, out, _) = cli(&db, &["search", "login", "--json"]);
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap()[0]["key"],
        "PG-1"
    );
    let (_, out, _) = cli(&db, &["projects", "--json"]);
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()[0]["key"], "PG");
}

#[test]
fn read_only_refuses_agent_changes_but_not_reads_or_the_person() {
    let db = setup();
    cli(&db, &["add", "PG", "Keep"]);
    db.write(&Actor::Me, |w| {
        settings::update(
            w,
            SettingsPatch {
                agents_can_change: Some(false),
                ..Default::default()
            },
        )
    })
    .unwrap();
    let (code, _, err) = cli(&db, &["move", "PG-1", "review", "--agent", "Claude"]);
    assert_eq!(code, EXIT_RULE);
    assert!(err.contains("read only for agents"));
    assert_eq!(
        cli(&db, &["comment", "PG-1", "hi", "--agent", "Claude"]).0,
        EXIT_RULE
    );
    assert_eq!(cli(&db, &["show", "PG-1", "--agent", "Claude"]).0, EXIT_OK);
    assert_eq!(cli(&db, &["move", "PG-1", "review"]).0, EXIT_OK);
}

#[test]
fn rules_exit_with_two() {
    let db = setup();
    for i in 0..4 {
        cli(&db, &["add", "PG", &format!("T{i}")]);
    }
    for i in 1..=3 {
        assert_eq!(
            cli(&db, &["move", &format!("PG-{i}"), "in progress"]).0,
            EXIT_OK
        );
    }
    let (code, _, err) = cli(&db, &["move", "PG-4", "in_progress"]);
    assert_eq!(code, EXIT_RULE);
    assert!(err.contains("WIP limit"));
    let (code, _, err) = cli(&db, &["move", "PG-4", "in_progress", "--agent", "Claude"]);
    assert_eq!(code, EXIT_RULE);
    assert!(err.contains("Agents can't go over the WIP limit"));
    // History holds closed tickets only.
    assert_eq!(cli(&db, &["archive", "PG-4"]).0, EXIT_RULE);
    let (code, out, _) = cli(&db, &["cancel", "PG-4", "--reason", "Not needed"]);
    assert_eq!(code, EXIT_OK, "{out}");
    assert_eq!(cli(&db, &["archive", "PG-4"]).0, EXIT_OK);
    let t = db.read(|c| tickets::resolve(c, "PG-4")).unwrap();
    assert!(t.archived_at.is_some());
    assert_eq!(t.cancel_reason.as_deref(), Some("Not needed"));
}

#[test]
fn errors_exit_with_one_and_there_is_no_delete() {
    let db = setup();
    cli(&db, &["add", "PG", "Keep me"]);
    assert_eq!(cli(&db, &["delete", "PG-1"]).0, EXIT_ERROR);
    assert_eq!(
        cli(&db, &["delete", "PG-1", "--agent", "Claude"]).0,
        EXIT_ERROR
    );
    assert!(db.read(|c| tickets::resolve(c, "PG-1")).is_ok());
    assert_eq!(cli(&db, &["show", "PG-99"]).0, EXIT_ERROR);
    assert_eq!(cli(&db, &["add", "PG", "x", "--due", "soon"]).0, EXIT_ERROR);
    assert_eq!(
        cli(&db, &["add", "PG", "x", "--label", "nope"]).0,
        EXIT_ERROR
    );
    assert_eq!(
        cli(&db, &["edit", "PG-1", "--estimate", "lots"]).0,
        EXIT_ERROR
    );
    assert_eq!(cli(&db, &["list", "--bogus"]).0, EXIT_ERROR);
    assert_eq!(cli(&db, &["frobnicate"]).0, EXIT_ERROR);
    assert_eq!(cli(&db, &["show", "PG-1", "--agent", ""]).0, EXIT_ERROR);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(run(&["--help".into()], &mut out, &mut err), EXIT_OK);
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("no delete command")
    );
}

#[test]
fn version_needs_no_database() {
    let want = format!("ntscli-task {}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V", "version"] {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let args = vec![flag.to_string(), "--data-dir".into(), "/no/such/dir".into()];
        assert_eq!(run(&args, &mut out, &mut err), EXIT_OK, "{flag}");
        assert_eq!(String::from_utf8(out).unwrap(), want, "{flag}");
    }
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args = vec!["--version".to_string(), "--json".into()];
    assert_eq!(run(&args, &mut out, &mut err), EXIT_OK);
    let v: Value = serde_json::from_str(&String::from_utf8(out).unwrap()).unwrap();
    assert_eq!(v["name"], "ntscli-task");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn skill_init_writes_into_the_project_without_a_database() {
    let dir = tempfile::tempdir().unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &[
            "skill".into(),
            "init".into(),
            "--dir".into(),
            dir.path().display().to_string(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(code, EXIT_OK, "{}", String::from_utf8_lossy(&err));
    assert!(String::from_utf8(out).unwrap().starts_with("Installed"));
    assert!(
        dir.path()
            .join(".claude/skills/nextaskspace/SKILL.md")
            .is_file()
    );
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(
        run(&["skill".into(), "show".into()], &mut out, &mut err),
        EXIT_OK
    );
    let shown = String::from_utf8(out).unwrap();
    assert!(shown.contains("--agent \"Agent\""));
    assert!(!shown.contains("name: nextaskspace"));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args: Vec<String> = ["skill", "show", "--for", "claude"]
        .map(String::from)
        .to_vec();
    assert_eq!(run(&args, &mut out, &mut err), EXIT_OK);
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("name: nextaskspace")
    );
}

#[test]
fn skill_init_for_another_agent_writes_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().display().to_string();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args: Vec<String> = ["skill", "init", "--for", "gemini", "--dir", path.as_str()]
        .map(String::from)
        .to_vec();
    assert_eq!(
        run(&args, &mut out, &mut err),
        EXIT_OK,
        "{}",
        String::from_utf8_lossy(&err)
    );
    let said = String::from_utf8(out).unwrap();
    assert!(
        said.starts_with("Added the NexTaskSpace section to"),
        "{said}"
    );
    assert!(said.contains("Gemini CLI in this project"));
    let text = std::fs::read_to_string(dir.path().join("GEMINI.md")).unwrap();
    assert!(text.contains("--agent \"Gemini\""));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args: Vec<String> = ["skill", "init", "--for", "clippy", "--dir", path.as_str()]
        .map(String::from)
        .to_vec();
    assert_eq!(run(&args, &mut out, &mut err), EXIT_ERROR);
    assert!(String::from_utf8(err).unwrap().contains("codex, gemini"));
}

/// Runs `skill init --dir <dir>` with `answers` typed at the terminal.
fn init_asking(dir: &Path, answers: &str) -> (i32, String, String) {
    let args: Vec<String> = ["skill", "init", "--dir", &dir.display().to_string()]
        .map(String::from)
        .to_vec();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut input = std::io::Cursor::new(answers.as_bytes().to_vec());
    let code = run_asking(&args, &mut out, &mut err, Some(&mut input));
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn skill_init_asks_which_agent_in_a_terminal() {
    let dir = tempfile::tempdir().unwrap();
    // By number, after a wrong answer.
    let (code, out, err) = init_asking(dir.path(), "9\n4\n");
    assert_eq!(code, EXIT_OK, "{err}");
    assert!(out.contains("  1) Claude Code"), "{out}");
    assert!(out.contains("  7) Other"), "{out}");
    assert!(out.contains("Type a number from 1 to 7."), "{out}");
    assert!(dir.path().join(".cursor/rules/nextaskspace.mdc").is_file());
    // By --for name.
    let (code, _, err) = init_asking(dir.path(), "Qwen\n");
    assert_eq!(code, EXIT_OK, "{err}");
    assert!(dir.path().join("QWEN.md").is_file());
    // Enter takes the default, Claude Code.
    let (code, out, err) = init_asking(dir.path(), "\n");
    assert_eq!(code, EXIT_OK, "{err}");
    assert!(out.contains("Claude Code in this project"), "{out}");
    // Other asks for a name, refuses a quote, and prints the skill with it.
    let (code, out, err) = init_asking(dir.path(), "7\nWind\"surf\nWindsurf\n");
    assert_eq!(code, EXIT_OK, "{err}");
    assert!(out.contains("can't have quotes"), "{out}");
    assert!(out.contains("--agent \"Windsurf\""), "{out}");
    assert!(
        out.contains("ntscli-task skill show --name \"Windsurf\""),
        "{out}"
    );
    assert!(!dir.path().join("AGENTS.md").exists());
    // No answer sets nothing up.
    let empty = tempfile::tempdir().unwrap();
    let (code, _, err) = init_asking(empty.path(), "");
    assert_eq!(code, EXIT_ERROR);
    assert!(err.contains("nothing was set up"), "{err}");
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
}

#[test]
fn skill_show_takes_another_agents_name() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args: Vec<String> = ["skill", "show", "--name", "Aider"]
        .map(String::from)
        .to_vec();
    assert_eq!(run(&args, &mut out, &mut err), EXIT_OK);
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("--agent \"Aider\"")
    );
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let args: Vec<String> = ["skill", "show", "--for", "codex", "--name", "Aider"]
        .map(String::from)
        .to_vec();
    assert_eq!(run(&args, &mut out, &mut err), EXIT_ERROR);
}

#[test]
fn opens_the_database_file_in_a_data_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let missing = run(
        &[
            "list".into(),
            "--data-dir".into(),
            dir.path().display().to_string(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(missing, EXIT_ERROR);
    drop(Db::open(&dir.path().join("nextaskspace.db")).unwrap());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(
        &[
            "list".into(),
            "--data-dir".into(),
            dir.path().display().to_string(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(code, EXIT_OK, "{}", String::from_utf8_lossy(&err));
    assert_eq!(String::from_utf8(out).unwrap().trim(), "No tasks.");
}

fn cli_in(db: &Db, dir: &std::path::Path, line: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = line.iter().map(|s| (*s).to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_in(db, dir, &args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn ok(r: (i32, String, String)) -> String {
    assert_eq!(r.0, EXIT_OK, "{}", r.2);
    r.1
}

#[test]
fn projects_labels_epics_and_releases() {
    let db = setup();
    assert!(
        ok(cli(
            &db,
            &[
                "project",
                "add",
                "ab",
                "Abacus",
                "--color",
                "teal",
                "--description",
                "Counting"
            ]
        ))
        .contains("Created project AB")
    );
    ok(cli(&db, &["project", "edit", "AB", "--name", "Abacus 2"]));
    assert!(ok(cli(&db, &["project", "pause", "AB"])).contains("paused"));
    ok(cli(&db, &["project", "activate", "AB"]));
    assert_eq!(cli(&db, &["project", "delete", "AB"]).0, EXIT_ERROR);

    ok(cli(&db, &["label", "create", "PG", "ui"]));
    ok(cli(&db, &["label", "rename", "PG", "ui", "frontend"]));
    assert!(ok(cli(&db, &["label", "color", "PG", "frontend", "red"])).contains("red"));
    ok(cli(&db, &["add", "PG", "Wire it", "--label", "frontend"]));

    ok(cli(
        &db,
        &["epic", "add", "PG", "Launch", "--description", "Ship v1"],
    ));
    ok(cli(
        &db,
        &["release", "add", "PG", "1.0", "--due", "2026-12-31"],
    ));
    ok(cli(
        &db,
        &["edit", "PG-1", "--epic", "launch", "--release", "1.0"],
    ));
    let (_, out, _) = cli(&db, &["epics", "PG", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v[0]["total"], 1);
    assert_eq!(v[0]["description"], "Ship v1");
    let out = ok(cli(&db, &["release", "show", "PG", "1.0"]));
    assert!(
        out.contains("PG-1") && out.contains("due 2026-12-31"),
        "{out}"
    );
    let out = ok(cli(
        &db,
        &[
            "release",
            "edit",
            "PG",
            "1.0",
            "--check",
            "1",
            "--add-check",
            "Tell people",
            "--notes",
            "First",
            "--json",
        ],
    ));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["checklist"][0]["done"], true);
    assert_eq!(
        v["checklist"].as_array().unwrap().last().unwrap()["text"],
        "Tell people"
    );
    assert!(ok(cli(&db, &["release", "ship", "PG", "1.0"])).contains("shipped"));
    ok(cli(&db, &["epic", "done", "PG", "Launch"]));
    ok(cli(
        &db,
        &["edit", "PG-1", "--epic", "none", "--release", "none"],
    ));
    let (_, out, _) = cli(&db, &["show", "PG-1", "--json"]);
    assert!(serde_json::from_str::<Value>(&out).unwrap()["epic"].is_null());

    // Moving to another project gives a new key there.
    let out = ok(cli(&db, &["edit", "PG-1", "--project", "AB"]));
    assert!(out.contains("AB-1"), "{out}");
}

#[test]
fn capture_history_reopen_plan_and_comments() {
    let db = setup();
    assert!(ok(cli(&db, &["capture", "PG: Fix the thing"])).contains("Inbox"));
    ok(cli(&db, &["add", "PG", "Two", "--status", "ready"]));
    ok(cli(&db, &["add", "PG", "Three", "--status", "ready"]));
    ok(cli(&db, &["plan", "add", "PG-2"]));
    ok(cli(&db, &["plan", "add", "PG-3"]));
    ok(cli(&db, &["plan", "reorder", "PG-3", "PG-2"]));
    let (_, out, _) = cli(&db, &["today", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["focus"][0]["key"], "PG-3");

    ok(cli(&db, &["comment", "PG-2", "first"]));
    ok(cli(&db, &["comment-edit", "PG-2", "1", "first, edited"]));
    assert!(ok(cli(&db, &["show", "PG-2"])).contains("[1] You\nfirst, edited"));
    assert_eq!(cli(&db, &["comment-edit", "PG-2", "2", "x"]).0, EXIT_ERROR);
    assert_eq!(
        cli(
            &db,
            &["comment-edit", "PG-2", "1", "x", "--agent", "Claude"]
        )
        .0,
        EXIT_RULE
    );

    ok(cli(&db, &["move", "PG-2", "done"]));
    assert!(ok(cli(&db, &["close-week"])).contains("Moved 1"));
    assert!(ok(cli(&db, &["closed"])).contains("PG-2"));
    assert!(ok(cli(&db, &["reopen", "PG-2"])).contains("backlog"));
    assert_eq!(ok(cli(&db, &["closed"])).trim(), "No tasks.");
}

#[test]
fn activity_and_undo_are_for_the_person() {
    let db = setup();
    ok(cli(&db, &["add", "PG", "Agent made", "--agent", "Claude"]));
    ok(cli(
        &db,
        &["edit", "PG-1", "--priority", "urgent", "--agent", "Claude"],
    ));
    let out = ok(cli(&db, &["activity", "--agents", "--json"]));
    let v: Value = serde_json::from_str(&out).unwrap();
    let edit = v
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["can_undo"] == true && a["summary"].as_str().unwrap().contains("riority"))
        .unwrap_or_else(|| panic!("{out}"));
    let id = edit["id"].as_str().unwrap();
    assert_eq!(cli(&db, &["undo", id, "--agent", "Claude"]).0, EXIT_RULE);
    ok(cli(&db, &["undo", id]));
    let (_, out, _) = cli(&db, &["show", "PG-1", "--json"]);
    assert_ne!(
        serde_json::from_str::<Value>(&out).unwrap()["priority"],
        "urgent"
    );
}

#[test]
fn notes_from_the_command_line() {
    let db = setup();
    let out = ok(cli(
        &db,
        &[
            "note",
            "add",
            "Shopping",
            "--checklist",
            "--add-item",
            "Milk",
            "--add-item",
            "Eggs",
            "--json",
        ],
    ));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["kind"], "checklist");
    assert_eq!(v["items"].as_array().unwrap().len(), 2);
    let id = v["id"].as_str().unwrap()[..8].to_string();
    let out = ok(cli(
        &db,
        &[
            "note", "edit", &id, "--check", "2", "--show", "yes", "--pin", "yes",
        ],
    ));
    assert!(
        out.contains("[x] Eggs") && out.contains("on desktop") && out.contains("pinned"),
        "{out}"
    );
    ok(cli(&db, &["note", "add", "Ideas", "--text", "one\ntwo"]));
    let out = ok(cli(&db, &["note", "edit", "ideas", "--kind", "checklist"]));
    assert!(out.contains("1. [ ] one"), "{out}");
    ok(cli(&db, &["note", "archive", "shopping"]));
    assert!(ok(cli(&db, &["notes"])).contains("archived"));
    ok(cli(&db, &["note", "restore", "Shopping"]));
    assert_eq!(cli(&db, &["note", "delete", "Shopping"]).0, EXIT_ERROR);
    // Reading notes is fine when agents are read only; changing is not.
    db.write(&Actor::Me, |w| {
        settings::update(
            w,
            SettingsPatch {
                agents_can_change: Some(false),
                ..Default::default()
            },
        )
    })
    .unwrap();
    ok(cli(&db, &["note", "show", "Ideas", "--agent", "Claude"]));
    assert_eq!(
        cli(&db, &["note", "add", "x", "--agent", "Claude"]).0,
        EXIT_RULE
    );
}

#[test]
fn files_backups_exports_and_settings() {
    let db = setup();
    let dir = tempfile::tempdir().unwrap();
    ok(cli(&db, &["add", "PG", "With a file"]));
    let file = dir.path().join("log.txt");
    std::fs::write(&file, "hello").unwrap();
    let f = file.display().to_string();
    assert!(ok(cli_in(&db, dir.path(), &["attach", "PG-1", &f])).contains("Attached log.txt"));
    let (_, out, _) = cli(&db, &["show", "PG-1", "--json"]);
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap()["attachments"][0]["filename"],
        "log.txt"
    );
    // Without the data folder there is nowhere to keep the file.
    assert_eq!(cli(&db, &["attach", "PG-1", &f]).0, EXIT_ERROR);

    let backups = dir.path().join("bk");
    ok(cli(
        &db,
        &[
            "settings",
            "set",
            "backup_dir",
            &backups.display().to_string(),
        ],
    ));
    assert!(ok(cli_in(&db, dir.path(), &["backup"])).contains("Backed up"));
    assert!(ok(cli_in(&db, dir.path(), &["backups"])).contains("1 tasks"));

    let csv = dir.path().join("out.csv");
    assert!(
        ok(cli_in(
            &db,
            dir.path(),
            &["export", &csv.display().to_string(), "--comments"]
        ))
        .contains("Exported 1")
    );
    assert!(
        std::fs::read_to_string(&csv)
            .unwrap()
            .contains("With a file")
    );
    assert_eq!(
        cli_in(
            &db,
            dir.path(),
            &["export", &csv.display().to_string(), "--format", "json"]
        )
        .0,
        EXIT_ERROR
    );
    let ws = dir.path().join("ws.json");
    ok(cli_in(
        &db,
        dir.path(),
        &["export-workspace", &ws.display().to_string()],
    ));
    assert!(ws.is_file());

    assert!(ok(cli(&db, &["settings"])).contains("wip_limit = 3"));
    assert_eq!(
        ok(cli(&db, &["settings", "set", "wip-limit", "4"])).trim(),
        "wip_limit = 4"
    );
    assert_eq!(
        cli(&db, &["settings", "set", "wip_limit", "lots"]).0,
        EXIT_ERROR
    );
    assert_eq!(cli(&db, &["settings", "set", "nope", "1"]).0, EXIT_ERROR);
    assert_eq!(
        cli(&db, &["settings", "set", "note_shortcut", "Ctrl+N"]).0,
        EXIT_ERROR
    );
    assert_eq!(
        cli(
            &db,
            &["settings", "set", "wip_limit", "9", "--agent", "Claude"]
        )
        .0,
        EXIT_RULE
    );
    ok(cli(&db, &["settings", "--agent", "Claude"]));
}

// ---- Argument helpers ----

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn flags_and_values_are_taken_out_of_the_arguments() {
    let mut a = argv(&["PG-1", "--label", "ui", "--yes", "--label", "bug"]);
    assert_eq!(take_all(&mut a, "--label").unwrap(), ["ui", "bug"]);
    assert!(take_flag(&mut a, "--yes"));
    assert!(!take_flag(&mut a, "--yes"));
    assert_eq!(a, ["PG-1"]);
    assert_eq!(take_value(&mut a, "--missing").unwrap(), None);

    let mut dangling = argv(&["--title"]);
    assert!(take_value(&mut dangling, "--title").is_err());
}

#[test]
fn positionals_must_match_and_unknown_options_are_named() {
    assert_eq!(
        positional(&argv(&["PG-1", "done"]), &["KEY", "STATUS"]).unwrap(),
        ["PG-1", "done"]
    );
    let err = positional(&argv(&["PG-1"]), &["KEY", "STATUS"]).unwrap_err();
    assert!(err.to_string().contains("Expected KEY STATUS"), "{err}");
    let err = positional(&argv(&["PG-1", "--colour"]), &["KEY"]).unwrap_err();
    assert!(err.to_string().contains("Unknown option --colour"), "{err}");
}

#[test]
fn words_people_type_are_understood() {
    assert_eq!(parse_status("Ready").unwrap(), TicketStatus::Todo);
    assert_eq!(
        parse_status("in progress").unwrap(),
        TicketStatus::InProgress
    );
    assert_eq!(parse_status("doing").unwrap(), TicketStatus::InProgress);
    assert!(parse_status("finished").is_err());
    assert_eq!(parse_priority("HIGH").unwrap(), Priority::High);
    assert!(parse_type("epic").is_err());

    for yes in ["yes", "TRUE", "on", "1"] {
        assert!(parse_yes_no("--pin", yes).unwrap());
    }
    for no in ["no", "False", "off", "0"] {
        assert!(!parse_yes_no("--pin", no).unwrap());
    }
    assert!(parse_yes_no("--pin", "maybe").is_err());

    assert_eq!(parse_minutes(" 90 ").unwrap(), 90);
    assert!(parse_minutes("-5").is_err());
    assert!(parse_minutes("1h").is_err());

    for none in ["", " none ", "NULL", "clear"] {
        assert!(is_none_word(none), "{none:?}");
    }
    assert!(!is_none_word("nothing"));
}

#[test]
fn status_text_names_the_board_column() {
    let db = setup();
    let t = db
        .write(&Actor::Me, |w| {
            crate::services::tickets::create(
                w,
                crate::models::NewTicket {
                    project_id: crate::services::projects::get_by_key(w.conn(), "PG")?
                        .map(|p| p.id)
                        .unwrap_or_default(),
                    title: "Board column".into(),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(status_text(&t), t.status.as_str());
    let with_column = TicketSummary {
        board_column: Some("Waiting".into()),
        ..t
    };
    assert_eq!(
        status_text(&with_column),
        format!("{} · Waiting", with_column.status.as_str())
    );
}

#[test]
fn report_and_due_range() {
    let db = setup();
    cli(&db, &["add", "PG", "Early", "--due", "2026-12-01"]);
    cli(&db, &["add", "PG", "Late", "--due", "2026-12-31"]);
    cli(&db, &["add", "PG", "Shipped"]);
    cli(&db, &["move", "PG-3", "done"]);

    let (code, out, _) = cli(
        &db,
        &["list", "--due-from", "2026-12-15", "--due-to", "2026-12-31"],
    );
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("PG-2") && !out.contains("PG-1"), "{out}");
    let (code, _, err) = cli(&db, &["list", "--due-from", "15 Dec"]);
    assert_ne!(code, EXIT_OK);
    assert!(err.contains("--due-from"), "{err}");

    let (code, out, _) = cli(&db, &["report", "--weeks", "4"]);
    assert_eq!(code, EXIT_OK);
    assert!(
        out.starts_with("Last 4 weeks, all projects\nDone 1, created 3"),
        "{out}"
    );
    let (_, out, _) = cli(&db, &["report", "--project", "pg", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["weeks"].as_array().unwrap().len(), 12);
    assert_eq!(v["done"], 1);
    assert_eq!(v["open_count"], 2);
    assert_eq!(v["oldest"][0]["key"], "PG-1");
    let (code, _, _) = cli(&db, &["report", "--weeks", "0"]);
    assert_ne!(code, EXIT_OK);
}
