//! A project's board columns. Every project has one column per stage
//! (Ready, In progress, Review, Done this week); it can rename them and add
//! its own columns inside Ready, In progress or Review. A task in a custom
//! column keeps the stage as its status, so the WIP limit, Today, History
//! and the command line work as before.

use std::collections::HashMap;

use rusqlite::Connection;
use serde_json::{Map, Value};

use super::ticket_write;
use crate::db::{SyncTable, Writer};
use crate::error::{AppError, AppResult};
use crate::models::{BoardColumn, BoardSetup, SaveBoardSetup, TicketStatus};

/// Stages whose own column can be renamed.
const STAGES: [TicketStatus; 4] = [
    TicketStatus::Todo,
    TicketStatus::InProgress,
    TicketStatus::Review,
    TicketStatus::Done,
];
/// Stages that can hold custom columns.
const CUSTOM_STAGES: [TicketStatus; 3] = [
    TicketStatus::Todo,
    TicketStatus::InProgress,
    TicketStatus::Review,
];
const MAX_COLUMNS: usize = 12;
const MAX_NAME: usize = 40;

fn stage_order(s: TicketStatus) -> usize {
    STAGES.iter().position(|x| *x == s).unwrap_or(STAGES.len())
}

struct Row {
    id: String,
    stage: TicketStatus,
    name: String,
    builtin: bool,
    position: f64,
}

fn rows(conn: &Connection, project_id: &str) -> AppResult<Vec<Row>> {
    let mut stmt = conn.prepare(
        "SELECT id, stage, name, builtin, position FROM board_columns
         WHERE project_id = ?1 AND deleted_at IS NULL ORDER BY position, created_at",
    )?;
    let out = stmt
        .query_map([project_id], |r| {
            Ok(Row {
                id: r.get(0)?,
                stage: r.get(1)?,
                name: r.get(2)?,
                builtin: r.get::<_, i64>(3)? != 0,
                position: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(out)
}

/// The project's board: renamed stages and custom columns, in board order
/// (by stage, then the order the person chose).
pub fn get(conn: &Connection, project_id: &str) -> AppResult<BoardSetup> {
    let mut all = rows(conn, project_id)?;
    all.sort_by(|a, b| {
        stage_order(a.stage)
            .cmp(&stage_order(b.stage))
            .then(a.position.total_cmp(&b.position))
    });
    let mut setup = BoardSetup::default();
    for r in all {
        if r.builtin {
            setup
                .stage_names
                .insert(r.stage.as_str().to_string(), r.name);
        } else {
            setup.columns.push(BoardColumn {
                id: r.id,
                stage: r.stage,
                name: r.name,
            });
        }
    }
    Ok(setup)
}

/// Fails unless `column_id` is a live custom column of the project inside `stage`.
pub fn check(
    conn: &Connection,
    column_id: &str,
    project_id: &str,
    stage: TicketStatus,
) -> AppResult<()> {
    let ok: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM board_columns WHERE id = ?1 AND project_id = ?2
           AND stage = ?3 AND builtin = 0 AND deleted_at IS NULL)",
        [column_id, project_id, stage.as_str()],
        |r| r.get(0),
    )?;
    if ok {
        Ok(())
    } else {
        Err(AppError::validation(
            "That column is not on this project's board for that status",
        ))
    }
}

fn clean_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(AppError::validation("Give every column a name"));
    }
    if n.chars().count() > MAX_NAME {
        return Err(AppError::validation(format!(
            "Column names can be at most {MAX_NAME} characters"
        )));
    }
    Ok(n.to_string())
}

/// Takes every task out of a custom column, back to its stage's own column.
fn empty_column(w: &Writer<'_>, column_id: &str) -> AppResult<()> {
    let ids: Vec<String> = {
        let mut stmt = w
            .conn()
            .prepare("SELECT id FROM tickets WHERE board_column_id = ?1 AND deleted_at IS NULL")?;
        stmt.query_map([column_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for id in ids {
        let mut f = Map::new();
        f.insert("board_column_id".into(), Value::Null);
        ticket_write::apply(w, &id, f)?;
    }
    Ok(())
}

/// Replaces the project's board setup. Columns left out are removed and
/// their tasks go back to their stage's own column; a column moved to
/// another stage does the same with its tasks, since their status is not
/// that stage.
pub fn save(w: &Writer<'_>, project_id: &str, input: SaveBoardSetup) -> AppResult<BoardSetup> {
    super::projects::get(w.conn(), project_id)?;
    if input.columns.len() > MAX_COLUMNS {
        return Err(AppError::validation(format!(
            "A board can have at most {MAX_COLUMNS} columns of its own"
        )));
    }
    // Stage names: the stage's own name or an empty one means no rename.
    let mut names: HashMap<TicketStatus, String> = HashMap::new();
    for (stage, name) in &input.stage_names {
        let s = TicketStatus::parse(stage)
            .filter(|s| STAGES.contains(s))
            .ok_or_else(|| AppError::validation("Only board columns can be renamed"))?;
        if !name.trim().is_empty() {
            names.insert(s, clean_name(name)?);
        }
    }
    let mut seen: Vec<String> = names.values().map(|n| n.to_lowercase()).collect();
    for c in &input.columns {
        if !CUSTOM_STAGES.contains(&c.stage) {
            return Err(AppError::validation(
                "Columns of your own go in Ready, In progress or Review",
            ));
        }
        let n = clean_name(&c.name)?.to_lowercase();
        if seen.contains(&n) {
            return Err(AppError::validation(format!(
                "There are two columns called {}",
                c.name.trim()
            )));
        }
        seen.push(n);
    }

    let existing = rows(w.conn(), project_id)?;
    // Renamed stages: one builtin row per stage.
    for stage in STAGES {
        let row = existing.iter().find(|r| r.builtin && r.stage == stage);
        match (row, names.get(&stage)) {
            (Some(r), Some(n)) if &r.name != n => {
                let mut f = Map::new();
                f.insert("name".into(), Value::from(n.as_str()));
                w.update_silent(SyncTable::BoardColumns, &r.id, f)?;
            }
            (Some(r), None) => w.soft_delete_silent(SyncTable::BoardColumns, &r.id)?,
            (None, Some(n)) => {
                let mut f = Map::new();
                f.insert("project_id".into(), Value::from(project_id));
                f.insert("stage".into(), Value::from(stage.as_str()));
                f.insert("name".into(), Value::from(n.as_str()));
                f.insert("builtin".into(), Value::from(1));
                w.insert_silent(SyncTable::BoardColumns, f)?;
            }
            _ => {}
        }
    }
    // Custom columns: removed, changed, then added, in the given order.
    let custom: Vec<&Row> = existing.iter().filter(|r| !r.builtin).collect();
    for r in &custom {
        if !input
            .columns
            .iter()
            .any(|c| c.id.as_deref() == Some(r.id.as_str()))
        {
            empty_column(w, &r.id)?;
            w.soft_delete_silent(SyncTable::BoardColumns, &r.id)?;
        }
    }
    for (i, c) in input.columns.iter().enumerate() {
        let position = (i + 1) as f64;
        let name = clean_name(&c.name)?;
        let known =
            c.id.as_deref()
                .and_then(|id| custom.iter().find(|r| r.id == id));
        match known {
            Some(r) => {
                if r.stage != c.stage {
                    empty_column(w, &r.id)?;
                }
                let mut f = Map::new();
                f.insert("name".into(), Value::from(name));
                f.insert("stage".into(), Value::from(c.stage.as_str()));
                f.insert("position".into(), Value::from(position));
                w.update_silent(SyncTable::BoardColumns, &r.id, f)?;
            }
            None if c.id.is_some() => {
                return Err(AppError::validation(
                    "A column changed elsewhere. Close the dialog and try again.",
                ));
            }
            None => {
                let mut f = Map::new();
                f.insert("project_id".into(), Value::from(project_id));
                f.insert("stage".into(), Value::from(c.stage.as_str()));
                f.insert("name".into(), Value::from(name));
                f.insert("builtin".into(), Value::from(0));
                f.insert("position".into(), Value::from(position));
                w.insert_silent(SyncTable::BoardColumns, f)?;
            }
        }
    }
    get(w.conn(), project_id)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::models::{BoardColumnInput, MoveTicket};
    use crate::services::tests::{me, move_to, project, ticket};
    use crate::services::{query, tickets};

    fn col(id: Option<&str>, stage: TicketStatus, name: &str) -> BoardColumnInput {
        BoardColumnInput {
            id: id.map(String::from),
            stage,
            name: name.into(),
        }
    }

    fn save_setup(db: &Db, pid: &str, input: SaveBoardSetup) -> AppResult<BoardSetup> {
        db.write(&me(), |w| save(w, pid, input))
    }

    fn move_into(
        db: &Db,
        id: &str,
        status: TicketStatus,
        column: &str,
    ) -> AppResult<TicketSummary> {
        db.write(&me(), |w| {
            tickets::move_ticket(
                w,
                MoveTicket {
                    id: id.into(),
                    status,
                    position: None,
                    confirm_over_wip: Some(true),
                    reason: None,
                    board_column_id: Some(column.into()),
                },
            )
        })
    }

    fn summary(db: &Db, id: &str) -> TicketSummary {
        db.read(|c| query::get(c, id)).unwrap().unwrap()
    }

    use crate::models::TicketSummary;

    #[test]
    fn columns_are_saved_renamed_and_ordered_by_stage() {
        let db = Db::open_in_memory().unwrap();
        let pg = project(&db, "PG");
        let mut names = std::collections::BTreeMap::new();
        names.insert("done".to_string(), "Shipped".to_string());
        let setup = save_setup(
            &db,
            &pg.id,
            SaveBoardSetup {
                stage_names: names,
                columns: vec![
                    col(None, TicketStatus::Review, "QA"),
                    col(None, TicketStatus::InProgress, "Build"),
                ],
            },
        )
        .unwrap();
        assert_eq!(
            setup.stage_names.get("done").map(String::as_str),
            Some("Shipped")
        );
        let order: Vec<&str> = setup.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(order, ["Build", "QA"]);
        // The rename can be taken back.
        let again = save_setup(
            &db,
            &pg.id,
            SaveBoardSetup {
                stage_names: Default::default(),
                columns: setup
                    .columns
                    .iter()
                    .map(|c| col(Some(&c.id), c.stage, &c.name))
                    .collect(),
            },
        )
        .unwrap();
        assert!(again.stage_names.is_empty());
        assert_eq!(again.columns.len(), 2);
    }

    #[test]
    fn bad_setups_are_refused() {
        let db = Db::open_in_memory().unwrap();
        let pg = project(&db, "PG");
        let bad = |columns: Vec<BoardColumnInput>| {
            save_setup(
                &db,
                &pg.id,
                SaveBoardSetup {
                    stage_names: Default::default(),
                    columns,
                },
            )
            .is_err()
        };
        assert!(bad(vec![col(None, TicketStatus::Done, "Later")]));
        assert!(bad(vec![col(None, TicketStatus::Backlog, "Ideas")]));
        assert!(bad(vec![
            col(None, TicketStatus::Todo, "Next"),
            col(None, TicketStatus::Review, "next"),
        ]));
        assert!(bad(vec![col(None, TicketStatus::Todo, "  ")]));
        assert!(bad(vec![col(None, TicketStatus::Todo, &"x".repeat(41))]));
        assert!(bad(vec![col(Some("gone"), TicketStatus::Todo, "Next")]));
        assert!(bad((0..13)
            .map(|i| col(None, TicketStatus::Todo, &format!("C{i}")))
            .collect()));
    }

    #[test]
    fn tasks_move_into_columns_and_back_out() {
        let db = Db::open_in_memory().unwrap();
        let pg = project(&db, "PG");
        let other = project(&db, "HC");
        let setup = save_setup(
            &db,
            &pg.id,
            SaveBoardSetup {
                stage_names: Default::default(),
                columns: vec![
                    col(None, TicketStatus::InProgress, "Build"),
                    col(None, TicketStatus::Review, "QA"),
                ],
            },
        )
        .unwrap();
        let build = setup.columns[0].id.clone();
        let qa = setup.columns[1].id.clone();
        let t = ticket(&db, &pg.id, "a");

        // A column must belong to the project and to the target status.
        assert!(move_into(&db, &t.id, TicketStatus::Review, &build).is_err());
        let x = ticket(&db, &other.id, "x");
        assert!(move_into(&db, &x.id, TicketStatus::InProgress, &build).is_err());

        let moved = move_into(&db, &t.id, TicketStatus::InProgress, &build).unwrap();
        assert_eq!(moved.board_column.as_deref(), Some("Build"));
        // A move that keeps the status keeps the column.
        db.write(&me(), |w| {
            tickets::move_ticket(
                w,
                MoveTicket {
                    id: t.id.clone(),
                    status: TicketStatus::InProgress,
                    position: Some(5.0),
                    confirm_over_wip: Some(true),
                    reason: None,
                    board_column_id: None,
                },
            )
        })
        .unwrap();
        assert_eq!(
            summary(&db, &t.id).board_column_id.as_deref(),
            Some(build.as_str())
        );
        // An empty column id is the stage's own column.
        move_into(&db, &t.id, TicketStatus::InProgress, "").unwrap();
        assert_eq!(summary(&db, &t.id).board_column_id, None);
        // A new status starts in the stage's own column.
        move_into(&db, &t.id, TicketStatus::Review, &qa).unwrap();
        move_to(&db, &t.id, TicketStatus::Done, true).unwrap();
        assert_eq!(summary(&db, &t.id).board_column_id, None);
    }

    #[test]
    fn removing_or_moving_a_column_sends_its_tasks_to_the_stage() {
        let db = Db::open_in_memory().unwrap();
        let pg = project(&db, "PG");
        let setup = save_setup(
            &db,
            &pg.id,
            SaveBoardSetup {
                stage_names: Default::default(),
                columns: vec![
                    col(None, TicketStatus::InProgress, "Build"),
                    col(None, TicketStatus::Todo, "Next"),
                ],
            },
        )
        .unwrap();
        let next = setup.columns[0].id.clone();
        let build = setup.columns[1].id.clone();
        let a = ticket(&db, &pg.id, "a");
        let b = ticket(&db, &pg.id, "b");
        move_into(&db, &a.id, TicketStatus::InProgress, &build).unwrap();
        move_into(&db, &b.id, TicketStatus::Todo, &next).unwrap();

        // Build moves to Review; Next is removed.
        save_setup(
            &db,
            &pg.id,
            SaveBoardSetup {
                stage_names: Default::default(),
                columns: vec![col(Some(&build), TicketStatus::Review, "Build")],
            },
        )
        .unwrap();
        let a = summary(&db, &a.id);
        let b = summary(&db, &b.id);
        assert_eq!(
            (a.status, a.board_column_id),
            (TicketStatus::InProgress, None)
        );
        assert_eq!((b.status, b.board_column_id), (TicketStatus::Todo, None));
        let now = db.read(|c| get(c, &pg.id)).unwrap();
        assert_eq!(now.columns.len(), 1);
        assert_eq!(now.columns[0].stage, TicketStatus::Review);
    }

    #[test]
    fn a_project_change_leaves_the_column() {
        let db = Db::open_in_memory().unwrap();
        let pg = project(&db, "PG");
        let hc = project(&db, "HC");
        let setup = save_setup(
            &db,
            &pg.id,
            SaveBoardSetup {
                stage_names: Default::default(),
                columns: vec![col(None, TicketStatus::Todo, "Next")],
            },
        )
        .unwrap();
        let t = ticket(&db, &pg.id, "a");
        move_into(&db, &t.id, TicketStatus::Todo, &setup.columns[0].id).unwrap();
        db.write(&me(), |w| {
            tickets::update(
                w,
                &t.id,
                crate::models::TicketPatch {
                    project_id: Some(hc.id.clone()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
        assert_eq!(summary(&db, &t.id).board_column_id, None);
    }
}
