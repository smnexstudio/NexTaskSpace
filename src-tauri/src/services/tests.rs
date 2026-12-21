use std::sync::Arc;

use super::*;
use crate::db::Db;
use crate::error::AppError;
use crate::models::*;

pub fn me() -> Actor {
    Actor::Me
}

pub fn project(db: &Db, key: &str) -> Project {
    db.write(&me(), |w| {
        projects::create(
            w,
            NewProject {
                key: key.into(),
                name: format!("Project {key}"),
                color: "#4B4FD8".into(),
                description: None,
            },
        )
    })
    .unwrap()
    .project
}

pub fn ticket(db: &Db, project_id: &str, title: &str) -> TicketSummary {
    db.write(&me(), |w| {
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
}

pub fn move_to(
    db: &Db,
    id: &str,
    status: TicketStatus,
    confirm: bool,
) -> Result<TicketSummary, AppError> {
    db.write(&me(), |w| {
        tickets::move_ticket(
            w,
            MoveTicket {
                id: id.into(),
                status,
                position: None,
                confirm_over_wip: Some(confirm),
                reason: None,
                board_column_id: None,
            },
        )
    })
}

#[test]
fn keys_are_sequential_per_project() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let hc = project(&db, "HC");
    assert_eq!(ticket(&db, &pg.id, "a").key, "PG-1");
    assert_eq!(ticket(&db, &pg.id, "b").key, "PG-2");
    assert_eq!(ticket(&db, &hc.id, "c").key, "HC-1");
    assert_eq!(ticket(&db, &pg.id, "d").key, "PG-3");
}

#[test]
fn deleted_ticket_numbers_are_never_reused() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    ticket(&db, &pg.id, "a");
    let b = ticket(&db, &pg.id, "b");
    db.write(&me(), |w| tickets::delete(w, &b.id)).unwrap();
    assert_eq!(ticket(&db, &pg.id, "c").key, "PG-3");
    // The deleted key no longer resolves.
    assert!(db.read(|c| query::get_by_key(c, "PG-2")).unwrap().is_none());
}

#[test]
fn concurrent_creates_get_unique_numbers() {
    let db = Arc::new(Db::open_in_memory().unwrap());
    let pg = project(&db, "PG");
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let db = Arc::clone(&db);
            let pid = pg.id.clone();
            std::thread::spawn(move || {
                (0..10)
                    .map(|j| ticket(&db, &pid, &format!("t{i}-{j}")).number.unwrap())
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut all: Vec<i64> = handles
        .into_iter()
        .flat_map(|h| h.join().unwrap())
        .collect();
    all.sort_unstable();
    assert_eq!(all, (1..=80).collect::<Vec<_>>());
}

#[test]
fn moving_to_another_project_takes_a_new_key() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let hc = project(&db, "HC");
    let t = ticket(&db, &pg.id, "a");
    let moved = db
        .write(&me(), |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    project_id: Some(hc.id.clone()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(moved.key, "HC-1");
    assert_eq!(ticket(&db, &pg.id, "b").key, "PG-2");
}

#[test]
fn project_key_rules() {
    assert_eq!(projects::validate_key(" pg ").unwrap(), "PG");
    assert_eq!(projects::validate_key("ML2").unwrap(), "ML2");
    for bad in ["P", "TOOLONG", "1PG", "P-G", ""] {
        assert!(projects::validate_key(bad).is_err(), "{bad}");
    }
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let dup = db.write(&me(), |w| {
        projects::create(
            w,
            NewProject {
                key: "pg".into(),
                name: "x".into(),
                color: "#000000".into(),
                description: None,
            },
        )
    });
    assert!(matches!(dup, Err(AppError::Conflict(_))));
    // Deleted keys stay reserved.
    db.write(&me(), |w| projects::delete(w, &pg.id)).unwrap();
    let again = db.write(&me(), |w| {
        projects::create(
            w,
            NewProject {
                key: "PG".into(),
                name: "x".into(),
                color: "#000000".into(),
                description: None,
            },
        )
    });
    assert!(matches!(again, Err(AppError::Conflict(_))));
}

#[test]
fn project_cap_pauses_extra_projects_and_blocks_resume() {
    let db = Db::open_in_memory().unwrap();
    for k in ["AA", "BB", "CC"] {
        assert_eq!(project(&db, k).status, ProjectStatus::Active);
    }
    let created = db
        .write(&me(), |w| {
            projects::create(
                w,
                NewProject {
                    key: "DD".into(),
                    name: "D".into(),
                    color: "#000000".into(),
                    description: None,
                },
            )
        })
        .unwrap();
    assert!(created.paused_by_cap);
    assert_eq!(created.project.status, ProjectStatus::Paused);

    let resume = db.write(&me(), |w| {
        projects::set_status(w, &created.project.id, ProjectStatus::Active)
    });
    assert!(matches!(resume, Err(AppError::ProjectCap(_))));

    let aa = db.read(|c| projects::get_by_key(c, "AA")).unwrap().unwrap();
    db.write(&me(), |w| {
        projects::set_status(w, &aa.id, ProjectStatus::Paused)
    })
    .unwrap();
    let resumed = db
        .write(&me(), |w| {
            projects::set_status(w, &created.project.id, ProjectStatus::Active)
        })
        .unwrap();
    assert_eq!(resumed.status, ProjectStatus::Active);
}

#[test]
fn archived_projects_take_no_new_tickets() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    db.write(&me(), |w| {
        projects::set_status(w, &pg.id, ProjectStatus::Archived)
    })
    .unwrap();
    let r = db.write(&me(), |w| {
        tickets::create(
            w,
            NewTicket {
                project_id: pg.id.clone(),
                title: "x".into(),
                ..Default::default()
            },
        )
    });
    assert!(matches!(r, Err(AppError::Validation(_))));
}

#[test]
fn wip_limit_needs_confirmation_for_the_fourth() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let ts: Vec<_> = (0..5)
        .map(|i| ticket(&db, &pg.id, &format!("t{i}")))
        .collect();
    for t in &ts[..3] {
        move_to(&db, &t.id, TicketStatus::InProgress, false).unwrap();
    }
    let r = move_to(&db, &ts[3].id, TicketStatus::InProgress, false);
    assert!(matches!(
        r,
        Err(AppError::WipLimit {
            current: 3,
            limit: 3
        })
    ));
    // Unchanged after the refusal.
    assert_eq!(
        db.read(|c| tickets::get(c, &ts[3].id)).unwrap().status,
        TicketStatus::Backlog
    );
    move_to(&db, &ts[3].id, TicketStatus::InProgress, true).unwrap();
    assert_eq!(db.read(tickets::in_progress_count).unwrap(), 4);
    // Re-ordering within In progress is not a new move into it.
    move_to(&db, &ts[0].id, TicketStatus::InProgress, false).unwrap();
    // Parked tickets do not count.
    db.write(&me(), |w| {
        tickets::update(
            w,
            &ts[3].id,
            TicketPatch {
                parked: Some(true),
                ..Default::default()
            },
        )
    })
    .unwrap();
    assert_eq!(db.read(tickets::in_progress_count).unwrap(), 3);
}

#[test]
fn done_at_is_set_and_cleared() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let t = ticket(&db, &pg.id, "a");
    let done = move_to(&db, &t.id, TicketStatus::Done, false).unwrap();
    assert!(done.done_at.is_some());
    let back = move_to(&db, &t.id, TicketStatus::Todo, false).unwrap();
    assert!(back.done_at.is_none());
}

#[test]
fn validation_errors() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let mk = |t: NewTicket| db.write(&me(), |w| tickets::create(w, t));
    let base = || NewTicket {
        project_id: pg.id.clone(),
        title: "ok".into(),
        ..Default::default()
    };
    assert!(
        mk(NewTicket {
            title: "  ".into(),
            ..base()
        })
        .is_err()
    );
    assert!(
        mk(NewTicket {
            due_date: Some("31/12/2026".into()),
            ..base()
        })
        .is_err()
    );
    assert!(
        mk(NewTicket {
            estimate_minutes: Some(-5),
            ..base()
        })
        .is_err()
    );
    assert!(
        mk(NewTicket {
            description_json: Some("{not json".into()),
            ..base()
        })
        .is_err()
    );
    let t = mk(NewTicket {
        due_date: Some("2026-12-31".into()),
        estimate_minutes: Some(90),
        ..base()
    })
    .unwrap();
    assert_eq!(t.due_date.as_deref(), Some("2026-12-31"));
    // null clears, missing leaves alone.
    let cleared = db
        .write(&me(), |w| {
            tickets::update(
                w,
                &t.id,
                serde_json::from_value(serde_json::json!({"due_date": null})).unwrap(),
            )
        })
        .unwrap();
    assert!(cleared.due_date.is_none());
    assert_eq!(cleared.estimate_minutes, Some(90));
}

#[test]
fn filters_and_search() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let hc = project(&db, "HC");
    let a = ticket(&db, &pg.id, "Wire bubble detection");
    let b = ticket(&db, &hc.id, "Fix streak reset");
    let c = ticket(&db, &pg.id, "Export PDF");
    db.write(&me(), |w| {
        tickets::update(
            w,
            &c.id,
            TicketPatch {
                parked: Some(true),
                ..Default::default()
            },
        )
    })
    .unwrap();
    let label = db
        .write(&me(), |w| {
            labels::create_label(w, &b.project_id, "ml", "#0B5FBD")
        })
        .unwrap();
    db.write(&me(), |w| {
        labels::set_ticket_labels(w, &b.id, std::slice::from_ref(&label.id))
    })
    .unwrap();

    let all = db
        .read(|c| query::list(c, &TicketFilter::default()))
        .unwrap();
    assert_eq!(all.len(), 2, "parked tickets are hidden by default");
    let parked = db
        .read(|c| {
            query::list(
                c,
                &TicketFilter {
                    parked: Some(true),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(parked[0].id, c.id);
    let by_label = db
        .read(|c| {
            query::list(
                c,
                &TicketFilter {
                    label_ids: Some(vec![label.id.clone()]),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(by_label.len(), 1);
    assert_eq!(by_label[0].labels, vec![label.clone()]);
    let by_project = db
        .read(|c| {
            query::list(
                c,
                &TicketFilter {
                    project_ids: Some(vec![pg.id.clone()]),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(
        by_project.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
        vec![a.id.clone()]
    );

    // Paused projects drop off the all-projects board.
    db.write(&me(), |w| {
        projects::set_status(w, &hc.id, ProjectStatus::Paused)
    })
    .unwrap();
    let active = db
        .read(|c| {
            query::list(
                c,
                &TicketFilter {
                    active_projects_only: Some(true),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(active.len(), 1);

    let found = db.read(|c| tickets::search(c, "hc-1", 10)).unwrap();
    assert_eq!(found[0].id, b.id);
    let found = db.read(|c| tickets::search(c, "bubble", 10)).unwrap();
    assert_eq!(found[0].id, a.id);
    // LIKE wildcards in the query are literal.
    assert!(db.read(|c| tickets::search(c, "%", 10)).unwrap().is_empty());
}

#[test]
fn labels_can_be_removed_and_re_added() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let t = ticket(&db, &pg.id, "a");
    let l1 = db
        .write(&me(), |w| {
            labels::create_label(w, &pg.id, "studio", "#4B4FD8")
        })
        .unwrap();
    let l2 = db
        .write(&me(), |w| labels::create_label(w, &pg.id, "ml", "#0F6E62"))
        .unwrap();
    let set = |ids: Vec<String>| {
        db.write(&me(), |w| labels::set_ticket_labels(w, &t.id, &ids))
            .unwrap()
    };
    set(vec![l1.id.clone(), l2.id.clone()]);
    set(vec![l2.id.clone()]);
    set(vec![l1.id.clone(), l2.id.clone()]);
    let got = db.read(|c| tickets::get(c, &t.id)).unwrap();
    assert_eq!(got.labels.len(), 2);
    let dup = db.write(&me(), |w| {
        labels::create_label(w, &pg.id, "Studio", "#0F6E62")
    });
    assert!(matches!(dup, Err(AppError::Conflict(_))));
}

#[test]
fn health_levels() {
    assert_eq!(projects::health(0, 0, 10, 0).0, HealthLevel::Good);
    assert_eq!(projects::health(1, 0, 10, 0).0, HealthLevel::Watch);
    assert_eq!(projects::health(0, 2, 10, 0).0, HealthLevel::Watch);
    assert_eq!(projects::health(0, 0, 10, 7).0, HealthLevel::Watch);
    assert_eq!(projects::health(1, 4, 10, 0).0, HealthLevel::AtRisk);
    assert_eq!(projects::health(0, 0, 0, 14).0, HealthLevel::AtRisk);
}

#[test]
fn project_stats_count_correctly() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let a = ticket(&db, &pg.id, "a");
    ticket(&db, &pg.id, "b");
    db.write(&me(), |w| {
        tickets::update(
            w,
            &a.id,
            TicketPatch {
                due_date: Some(Some("2020-01-01".into())),
                blocked: Some(true),
                ..Default::default()
            },
        )
    })
    .unwrap();
    let stats = db
        .read(|c| projects::list_with_stats(c, "2026-12-06", crate::db::now_ms()))
        .unwrap();
    let s = &stats[0];
    assert_eq!((s.open_count, s.overdue_count, s.blocked_count), (2, 1, 1));
    assert_eq!(s.health, HealthLevel::AtRisk);
}

// ---- today ----

fn full(
    db: &Db,
    pid: &str,
    title: &str,
    due: Option<&str>,
    prio: Priority,
    status: TicketStatus,
) -> TicketSummary {
    db.write(&me(), |w| {
        tickets::create(
            w,
            NewTicket {
                project_id: pid.into(),
                title: title.into(),
                due_date: due.map(Into::into),
                priority: Some(prio),
                status: Some(status),
                ..Default::default()
            },
        )
    })
    .unwrap()
}

#[test]
fn plan_add_caps_focus_and_is_idempotent() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let ids: Vec<String> = (0..4)
        .map(|i| ticket(&db, &p.id, &format!("T{i}")).id)
        .collect();
    for id in &ids[..3] {
        db.write(&me(), |w| today::plan_add(w, "2026-12-06", id))
            .unwrap();
    }
    // Adding again is a no-op.
    db.write(&me(), |w| today::plan_add(w, "2026-12-06", &ids[0]))
        .unwrap();
    let err = db
        .write(&me(), |w| today::plan_add(w, "2026-12-06", &ids[3]))
        .unwrap_err();
    assert!(matches!(err, AppError::Conflict(_)));
    let v = db
        .read(|c| today::view(c, "2026-12-06", crate::db::now_ms()))
        .unwrap();
    assert_eq!(v.focus.len(), 3);
    assert_eq!(v.focus[0].id, ids[0]);

    // Remove then add back restores the row (unique date+ticket).
    db.write(&me(), |w| today::plan_remove(w, "2026-12-06", &ids[0]))
        .unwrap();
    db.write(&me(), |w| today::plan_add(w, "2026-12-06", &ids[3]))
        .unwrap();
    db.write(&me(), |w| today::plan_remove(w, "2026-12-06", &ids[3]))
        .unwrap();
    db.write(&me(), |w| today::plan_add(w, "2026-12-06", &ids[0]))
        .unwrap();
    let v = db
        .read(|c| today::view(c, "2026-12-06", crate::db::now_ms()))
        .unwrap();
    assert_eq!(v.focus.last().unwrap().id, ids[0]);

    // Reorder.
    let order: Vec<String> = v.focus.iter().rev().map(|t| t.id.clone()).collect();
    db.write(&me(), |w| today::plan_reorder(w, "2026-12-06", &order))
        .unwrap();
    let v = db
        .read(|c| today::view(c, "2026-12-06", crate::db::now_ms()))
        .unwrap();
    let got: Vec<String> = v.focus.iter().map(|t| t.id.clone()).collect();
    assert_eq!(got, order);
}

#[test]
fn done_today_counts_tickets_finished_outside_focus() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let a = ticket(&db, &p.id, "Planned");
    let b = ticket(&db, &p.id, "Board only");
    let today = super::local_today();
    db.write(&me(), |w| today::plan_add(w, &today, &a.id))
        .unwrap();
    move_to(&db, &b.id, TicketStatus::Done, false).unwrap();
    let v = db
        .read(|c| today::view(c, &today, crate::db::now_ms()))
        .unwrap();
    assert_eq!(v.done_today, 1);
    // A ticket finished today does not count for another day.
    let v = db
        .read(|c| today::view(c, "2020-01-01", crate::db::now_ms()))
        .unwrap();
    assert_eq!(v.done_today, 0);
}

#[test]
fn rollover_carries_unfinished_once() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let a = ticket(&db, &p.id, "A");
    let b = ticket(&db, &p.id, "B");
    for id in [&a.id, &b.id] {
        db.write(&me(), |w| today::plan_add(w, "2026-12-05", id))
            .unwrap();
    }
    move_to(&db, &b.id, TicketStatus::Done, false).unwrap();
    let n = db
        .write(&Actor::System, |w| today::rollover(w, "2026-12-06"))
        .unwrap();
    assert_eq!(n, 1);
    let v = db
        .read(|c| today::view(c, "2026-12-06", crate::db::now_ms()))
        .unwrap();
    assert_eq!(v.focus.len(), 1);
    assert_eq!(v.focus[0].id, a.id);
    // Second run the same day does nothing, even after removing the item.
    db.write(&me(), |w| today::plan_remove(w, "2026-12-06", &a.id))
        .unwrap();
    let n = db
        .write(&Actor::System, |w| today::rollover(w, "2026-12-06"))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn suggestions_rank_overdue_then_priority() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let low = full(&db, &p.id, "low", None, Priority::Low, TicketStatus::Todo);
    let urgent = full(
        &db,
        &p.id,
        "urgent",
        None,
        Priority::Urgent,
        TicketStatus::Backlog,
    );
    let soon = full(
        &db,
        &p.id,
        "soon",
        Some("2026-12-08"),
        Priority::Low,
        TicketStatus::Todo,
    );
    let late = full(
        &db,
        &p.id,
        "late",
        Some("2026-12-01"),
        Priority::Low,
        TicketStatus::Todo,
    );
    let inbox = full(
        &db,
        &p.id,
        "inbox",
        None,
        Priority::Urgent,
        TicketStatus::Inbox,
    );
    let v = db
        .read(|c| today::view(c, "2026-12-06", crate::db::now_ms()))
        .unwrap();
    let ids: Vec<&str> = v.suggestions.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            late.id.as_str(),
            soon.id.as_str(),
            urgent.id.as_str(),
            low.id.as_str()
        ]
    );
    assert_eq!(v.due.len(), 2);
    assert_eq!(v.inbox_count, 1);
    assert_eq!(v.inbox[0].id, inbox.id);
    assert_eq!(v.next_actions.len(), 1);
    assert_eq!(v.next_actions[0].ticket.as_ref().unwrap().id, late.id);
}

#[test]
fn activity_summaries_and_undo_flag() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let agent = Actor::Agent("Claude".into());
    let t = db
        .write(&agent, |w| {
            tickets::create(
                w,
                NewTicket {
                    project_id: p.id.clone(),
                    title: "Fix login".into(),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let recent = db.read(|c| activity::recent(c, 10, true)).unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].summary, format!("created {} Fix login", t.key));
    move_to(&db, &t.id, TicketStatus::InProgress, false).unwrap();
    let timeline = db.read(|c| activity::for_ticket(c, &t.id)).unwrap();
    assert_eq!(
        timeline.last().unwrap().summary,
        format!("moved {} to In progress", t.key)
    );
    assert!(!timeline.last().unwrap().can_undo);
}

// ---- quick capture ----

#[test]
fn capture_prefix_and_last_used_project() {
    let db = Db::open_in_memory().unwrap();
    let a = project(&db, "PG");
    let b = project(&db, "HC");
    assert_eq!(
        capture::parse_prefix("pg: Fix it"),
        (Some("PG".into()), "Fix it")
    );
    assert_eq!(capture::parse_prefix("Buy oat milk: later").0, None);
    assert_eq!(capture::parse_prefix("at 10:30 call").0, None);

    // Prefix wins over the picker.
    let t = db
        .write(&me(), |w| {
            capture::capture(w, "hc: Streak bug", Some(&a.id))
        })
        .unwrap();
    assert_eq!(t.project_id, b.id);
    assert_eq!(t.title, "Streak bug");
    assert_eq!(t.status, TicketStatus::Inbox);
    // No prefix and no picker: the last used project.
    let t = db
        .write(&me(), |w| capture::capture(w, "Another idea", None))
        .unwrap();
    assert_eq!(t.project_id, b.id);
    // Unknown key: the whole text is the title.
    let t = db
        .write(&me(), |w| capture::capture(w, "ZZ: odd", Some(&a.id)))
        .unwrap();
    assert_eq!(
        (t.project_id.as_str(), t.title.as_str()),
        (a.id.as_str(), "ZZ: odd")
    );
    let s = db.read(crate::db::settings::load).unwrap();
    assert_eq!(s.quick_capture_project_id.as_deref(), Some(a.id.as_str()));

    assert!(matches!(
        db.write(&me(), |w| capture::capture(w, "PG:  ", None)),
        Err(AppError::Validation(_))
    ));
    assert!(matches!(
        db.write(&me(), |w| capture::capture(w, "   ", None)),
        Err(AppError::Validation(_))
    ));
}

#[test]
fn capture_needs_a_project() {
    let db = Db::open_in_memory().unwrap();
    assert!(matches!(
        db.write(&me(), |w| capture::capture(w, "idea", None)),
        Err(AppError::Validation(_))
    ));
}

#[test]
fn epics_track_progress_and_status() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let epic = db
        .write(&me(), |w| {
            labels::create_epic(w, &pg.id, "Studio mode", "#4B4FD8")
        })
        .unwrap();
    assert_eq!(epic.status, EpicStatus::Active);
    let a = ticket(&db, &pg.id, "a");
    let b = ticket(&db, &pg.id, "b");
    for (id, est, blocked) in [(&a.id, 60, false), (&b.id, 90, true)] {
        db.write(&me(), |w| {
            tickets::update(
                w,
                id,
                TicketPatch {
                    epic_id: Some(Some(epic.id.clone())),
                    estimate_minutes: Some(Some(est)),
                    blocked: Some(blocked),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    }
    move_to(&db, &a.id, TicketStatus::Done, false).unwrap();
    let stats = db.read(|c| labels::epics_with_stats(c, &pg.id)).unwrap();
    assert_eq!(stats.len(), 1);
    assert_eq!((stats[0].total, stats[0].done, stats[0].blocked), (2, 1, 1));
    assert_eq!(stats[0].minutes_left, 90);

    let done = db
        .write(&me(), |w| {
            labels::update_epic(
                w,
                &epic.id,
                EpicPatch {
                    status: Some(EpicStatus::Done),
                    description: Some("  Edit bubbles  ".into()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(done.status, EpicStatus::Done);
    assert_eq!(done.description, "Edit bubbles");
}

#[test]
fn overview_counts_and_next_action() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let other = project(&db, "OT");
    let a = ticket(&db, &pg.id, "Ready one");
    let b = ticket(&db, &pg.id, "Blocked one");
    let c = ticket(&db, &pg.id, "Urgent one");
    ticket(&db, &other.id, "Elsewhere");
    move_to(&db, &a.id, TicketStatus::Todo, false).unwrap();
    db.write(&me(), |w| {
        tickets::update(
            w,
            &b.id,
            TicketPatch {
                blocked: Some(true),
                priority: Some(Priority::Urgent),
                ..Default::default()
            },
        )
    })
    .unwrap();
    db.write(&me(), |w| {
        tickets::update(
            w,
            &c.id,
            TicketPatch {
                priority: Some(Priority::Urgent),
                ..Default::default()
            },
        )
    })
    .unwrap();
    let today = super::local_today();
    let o = db
        .read(|conn| overview::project_overview(conn, &pg.id, &today))
        .unwrap();
    assert_eq!(o.ready, 1);
    assert_eq!(o.blocked, 1);
    assert_eq!(o.blocked_example.as_deref(), Some(b.key.as_str()));
    // Blocked tickets are never the next action.
    assert_eq!(o.next_action.unwrap().id, c.id);
    assert!(
        o.activity
            .iter()
            .all(|e| e.ticket_key.as_deref() != Some("OT-1"))
    );
    assert_eq!(overview::week_start("2026-12-06"), "2026-11-30");
    assert_eq!(overview::week_start("2026-11-30"), "2026-11-30");
}

#[test]
fn releases_hold_tickets_of_their_project() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let other = project(&db, "OT");
    let r = db
        .write(&me(), |w| {
            releases::create(
                w,
                NewRelease {
                    project_id: pg.id.clone(),
                    name: " 1.2 ".into(),
                    due_date: Some("2026-12-20".into()),
                },
            )
        })
        .unwrap();
    assert_eq!((r.name.as_str(), r.status), ("1.2", ReleaseStatus::Planned));
    assert_eq!(r.checklist.len(), 3);

    let a = ticket(&db, &pg.id, "a");
    let b = ticket(&db, &pg.id, "b");
    let c = ticket(&db, &pg.id, "c");
    for id in [&a.id, &b.id, &c.id] {
        db.write(&me(), |w| {
            tickets::update(
                w,
                id,
                TicketPatch {
                    release_id: Some(Some(r.id.clone())),
                    estimate_minutes: Some(Some(30)),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    }
    move_to(&db, &a.id, TicketStatus::Done, false).unwrap();
    db.write(&me(), |w| {
        tickets::move_ticket(
            w,
            MoveTicket {
                id: c.id.clone(),
                status: TicketStatus::Cancelled,
                position: None,
                confirm_over_wip: None,
                reason: Some("Not needed".into()),
                board_column_id: None,
            },
        )
    })
    .unwrap();
    let list = db.read(|c| releases::list(c, &pg.id)).unwrap();
    assert_eq!(
        (list[0].total, list[0].done, list[0].minutes_left),
        (2, 1, 30)
    );
    let ov = db
        .read(|c| overview::project_overview(c, &pg.id, "2026-12-06"))
        .unwrap();
    assert_eq!(ov.next_release.unwrap().release.id, r.id);

    // A ticket of another project cannot join.
    let stranger = ticket(&db, &other.id, "x");
    let err = db
        .write(&me(), |w| {
            tickets::update(
                w,
                &stranger.id,
                TicketPatch {
                    release_id: Some(Some(r.id.clone())),
                    ..Default::default()
                },
            )
        })
        .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));

    // Moving a ticket to another project drops its release.
    let moved = db
        .write(&me(), |w| {
            tickets::update(
                w,
                &b.id,
                TicketPatch {
                    project_id: Some(other.id.clone()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(moved.release_id, None);

    let shipped = db
        .write(&me(), |w| {
            releases::update(
                w,
                &r.id,
                ReleasePatch {
                    status: Some(ReleaseStatus::Shipped),
                    checklist: Some(vec![ChecklistItem {
                        text: "  Notes  ".into(),
                        done: true,
                    }]),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert!(shipped.shipped_at.is_some());
    assert_eq!(shipped.checklist[0].text, "Notes");

    db.write(&me(), |w| releases::delete(w, &r.id)).unwrap();
    let a2 = db.read(|c| tickets::get(c, &a.id)).unwrap();
    assert_eq!(a2.release_id, None);
}

#[test]
fn cancelled_tickets_keep_a_reason_and_reopen_clean() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let t = ticket(&db, &pg.id, "a");
    let cancel = |reason: Option<&str>| {
        db.write(&me(), |w| {
            tickets::move_ticket(
                w,
                MoveTicket {
                    id: t.id.clone(),
                    status: TicketStatus::Cancelled,
                    position: None,
                    confirm_over_wip: None,
                    reason: reason.map(str::to_string),
                    board_column_id: None,
                },
            )
        })
        .unwrap()
    };
    let c = cancel(Some("  Duplicate of PG-2 "));
    assert_eq!(c.status, TicketStatus::Cancelled);
    assert_eq!(c.cancel_reason.as_deref(), Some("Duplicate of PG-2"));
    assert!(c.done_at.is_some());
    // Not open any more: the project's open count leaves it out.
    let p = db
        .read(|c| projects::list_with_stats(c, "2026-12-06", 0))
        .unwrap();
    assert_eq!(p[0].open_count, 0);

    let back = move_to(&db, &t.id, TicketStatus::Todo, false).unwrap();
    assert_eq!((back.done_at, back.cancel_reason), (None, None));
}

#[test]
fn the_cancel_reason_can_be_edited_logged_and_undone() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let t = ticket(&db, &pg.id, "a");
    let set = |reason: Option<&str>| {
        db.write(&me(), |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    cancel_reason: Some(reason.map(str::to_string)),
                    ..Default::default()
                },
            )
        })
    };
    // An open task has no reason to edit.
    assert!(set(Some("Not needed")).is_err());

    move_to(&db, &t.id, TicketStatus::Cancelled, false).unwrap();
    let c = set(Some("  Replaced by PG-2 ")).unwrap();
    assert_eq!(c.cancel_reason.as_deref(), Some("Replaced by PG-2"));
    assert!(set(Some(&"x".repeat(201))).is_err());
    // Blank clears it.
    assert_eq!(set(Some("   ")).unwrap().cancel_reason, None);
    // An agent changes it: Agent activity names the change, and undoing it
    // puts the previous reason back.
    let c = db
        .write(&Actor::Agent("Claude".into()), |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    cancel_reason: Some(Some("Replaced by PG-3".into())),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(c.cancel_reason.as_deref(), Some("Replaced by PG-3"));
    let recent = db.read(|c| activity::recent(c, 5, true)).unwrap();
    assert_eq!(recent[0].summary, "changed why PG-1 was cancelled");
    assert!(recent[0].can_undo);
    db.write(&me(), |w| undo::undo(w, &recent[0].id)).unwrap();
    let back = db.read(|c| tickets::get(c, &t.id)).unwrap();
    assert_eq!(back.cancel_reason, None);
    assert_eq!(back.status, TicketStatus::Cancelled);
}

#[test]
fn weekly_close_moves_past_weeks_to_history() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let old = ticket(&db, &pg.id, "old");
    let new = ticket(&db, &pg.id, "new");
    let open = ticket(&db, &pg.id, "open");
    move_to(&db, &old.id, TicketStatus::Done, false).unwrap();
    move_to(&db, &new.id, TicketStatus::Done, false).unwrap();
    // `old` closed last week; `new` this week (2026-12-07 is a Monday).
    let monday = history::week_start_ms("2026-12-09");
    db.write(&me(), |w| {
        w.conn().execute(
            "UPDATE tickets SET done_at = ?1 WHERE id = ?2",
            rusqlite::params![monday - 1000, old.id],
        )?;
        w.conn().execute(
            "UPDATE tickets SET done_at = ?1 WHERE id = ?2",
            rusqlite::params![monday + 1000, new.id],
        )?;
        Ok(())
    })
    .unwrap();

    let n = db
        .write(&me(), |w| history::weekly_close(w, "2026-12-09"))
        .unwrap();
    assert_eq!(n, 1);
    let md = db
        .read(|c| history::week_markdown(c, "2026-11-30"))
        .unwrap();
    assert!(md.starts_with("# Week of 2026-11-30"), "{md}");
    assert!(
        md.contains("## Done (1)") && md.contains("PG-1 old"),
        "{md}"
    );
    // Idempotent.
    let again = db
        .write(&me(), |w| history::weekly_close(w, "2026-12-09"))
        .unwrap();
    assert_eq!(again, 0);

    let hist = db.read(|c| history::list(c, Some(&pg.id))).unwrap();
    assert_eq!(
        hist.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
        ["old"]
    );
    // The board no longer shows it.
    let board = db
        .read(|c| {
            query::list(
                c,
                &TicketFilter {
                    project_ids: Some(vec![pg.id.clone()]),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let titles: Vec<_> = board.iter().map(|t| t.title.as_str()).collect();
    assert!(!titles.contains(&"old") && titles.contains(&"new") && titles.contains(&"open"));

    // Close this week now takes the rest; open tickets stay.
    assert_eq!(db.write(&me(), history::close_now).unwrap(), 1);
    let _ = open;

    // Reopen brings it back to the Backlog, out of History.
    let r = db.write(&me(), |w| history::reopen(w, &old.id)).unwrap();
    assert_eq!(
        (r.status, r.archived_at, r.done_at),
        (TicketStatus::Backlog, None, None)
    );
    assert_eq!(db.read(|c| history::list(c, None)).unwrap().len(), 1);
}

#[test]
fn new_notes_stay_off_the_desktop() {
    let db = Db::open_in_memory().unwrap();
    let n = db
        .write(&me(), |w| notes::create(w, NewNote::default()))
        .unwrap();
    assert!(!n.visible);
    let shown = db
        .write(&me(), |w| {
            notes::update(
                w,
                &n.id,
                NotePatch {
                    visible: Some(true),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert!(shown.visible);
}

#[test]
fn notes_cap_at_five_and_archive_frees_a_slot() {
    let db = Db::open_in_memory().unwrap();
    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(
            db.write(&me(), |w| notes::create(w, NewNote::default()))
                .unwrap()
                .id,
        );
    }
    let err = db
        .write(&me(), |w| notes::create(w, NewNote::default()))
        .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));

    let a = db.write(&me(), |w| notes::archive(w, &ids[0])).unwrap();
    assert!(a.archived_at.is_some());
    db.write(&me(), |w| notes::create(w, NewNote::default()))
        .unwrap();
    // Full again: restoring needs room.
    assert!(db.write(&me(), |w| notes::restore(w, &ids[0])).is_err());
    db.write(&me(), |w| notes::delete(w, &ids[1])).unwrap();
    let r = db.write(&me(), |w| notes::restore(w, &ids[0])).unwrap();
    // Restored notes come back to the panel, not the desktop.
    assert_eq!((r.archived_at, r.visible), (None, false));
    assert_eq!(db.read(notes::live_count).unwrap(), 5);
}

#[test]
fn note_kind_switch_keeps_the_lines() {
    let db = Db::open_in_memory().unwrap();
    let n = db
        .write(&me(), |w| notes::create(w, NewNote::default()))
        .unwrap();
    let n = db
        .write(&me(), |w| {
            notes::update(
                w,
                &n.id,
                NotePatch {
                    body: Some("- Push branch\n\n- [x] Reply to review\nBack up".into()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let c = db
        .write(&me(), |w| {
            notes::update(
                w,
                &n.id,
                NotePatch {
                    kind: Some(NoteKind::Checklist),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let texts: Vec<_> = c.items.iter().map(|i| (i.text.as_str(), i.done)).collect();
    assert_eq!(
        texts,
        [
            ("Push branch", false),
            ("Reply to review", true),
            ("Back up", false)
        ]
    );
    assert_eq!(c.body, "");
    let t = db
        .write(&me(), |w| {
            notes::update(
                w,
                &n.id,
                NotePatch {
                    kind: Some(NoteKind::Text),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(t.body, "Push branch\nReply to review\nBack up");
    // Typing is not activity.
    let edits: i64 = db
        .read(|c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM activity_log WHERE entity = 'note' AND action = 'update'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(edits, 0);
}

#[test]
fn archived_notes_are_removed_after_90_days() {
    let db = Db::open_in_memory().unwrap();
    let n = db
        .write(&me(), |w| notes::create(w, NewNote::default()))
        .unwrap();
    db.write(&me(), |w| notes::archive(w, &n.id)).unwrap();
    assert_eq!(db.write(&me(), notes::purge_archived).unwrap(), 0);
    db.write(&me(), |w| {
        w.conn().execute(
            "UPDATE notes SET archived_at = archived_at - 91 * 86400000",
            [],
        )?;
        Ok(())
    })
    .unwrap();
    assert_eq!(db.write(&me(), notes::purge_archived).unwrap(), 1);
    assert!(db.read(notes::list).unwrap().is_empty());
}

// ---- per-ticket history ----

fn events(db: &Db, ticket_id: &str) -> Vec<TicketEvent> {
    db.read(|c| ticket_history::list(c, ticket_id)).unwrap()
}

fn event_count(db: &Db) -> i64 {
    db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM ticket_event", [], |r| r.get(0))?))
        .unwrap()
}

/// Moves every event back two minutes, out of the merge window.
fn age_events(db: &Db) {
    db.read(|c| {
        c.execute("UPDATE ticket_event SET at = at - 120000", [])?;
        Ok(())
    })
    .unwrap();
}

fn rename(db: &Db, actor: &Actor, id: &str, title: &str) {
    db.write(actor, |w| {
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

#[test]
fn history_undo_of_a_status_change() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "Fix login");
    move_to(&db, &t.id, TicketStatus::Review, false).unwrap();
    let h = events(&db, &t.id);
    let status = h.iter().find(|e| e.field == "status").unwrap();
    assert_eq!(status.old_text.as_deref(), Some("Backlog"));
    assert_eq!(status.new_text.as_deref(), Some("Review"));
    assert_eq!(status.actor, "user");
    assert!(status.can_undo);
    let before = event_count(&db);

    db.write(&me(), |w| ticket_write::undo_event(w, &status.id))
        .unwrap();
    let now = db.read(|c| tickets::get(c, &t.id)).unwrap();
    assert_eq!(now.status, TicketStatus::Backlog);
    // Undo adds an event and removes none.
    assert_eq!(event_count(&db), before + 1);
    let h = events(&db, &t.id);
    let undo = h
        .iter()
        .find(|e| e.undone_of.as_deref() == Some(&status.id))
        .unwrap();
    assert_eq!(undo.new_text.as_deref(), Some("Backlog"));
    let original = h.iter().find(|e| e.id == status.id).unwrap();
    assert!(original.undone && !original.can_undo);
    assert!(
        db.write(&me(), |w| ticket_write::undo_event(w, &status.id))
            .is_err()
    );
}

#[test]
fn history_only_the_latest_change_of_a_field_can_be_undone() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "Fix login");
    move_to(&db, &t.id, TicketStatus::Todo, false).unwrap();
    age_events(&db);
    move_to(&db, &t.id, TicketStatus::Review, false).unwrap();
    let h = events(&db, &t.id);
    let older = h.iter().rev().find(|e| e.field == "status").unwrap();
    assert!(!older.can_undo);
    let err = db
        .write(&me(), |w| ticket_write::undo_event(w, &older.id))
        .unwrap_err();
    assert!(matches!(err, AppError::Conflict(_)));
}

#[test]
fn history_merges_edits_within_a_minute() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "One");
    rename(&db, &me(), &t.id, "Two");
    rename(&db, &me(), &t.id, "Three");
    let titles: Vec<_> = events(&db, &t.id)
        .into_iter()
        .filter(|e| e.field == "title")
        .collect();
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].old_text.as_deref(), Some("One"));
    assert_eq!(titles[0].new_text.as_deref(), Some("Three"));

    // Another actor never merges into the person's event.
    rename(&db, &Actor::Agent("Claude".into()), &t.id, "Four");
    // After the window a new event starts.
    db.read(|c| {
        c.execute("UPDATE ticket_event SET at = at - 120000", [])?;
        Ok(())
    })
    .unwrap();
    rename(&db, &Actor::Agent("Claude".into()), &t.id, "Five");
    let titles: Vec<_> = events(&db, &t.id)
        .into_iter()
        .filter(|e| e.field == "title")
        .collect();
    assert_eq!(titles.len(), 3);

    // Edited back to the start within the window: the event goes away.
    let u = ticket(&db, &p.id, "Alpha");
    rename(&db, &me(), &u.id, "Beta");
    rename(&db, &me(), &u.id, "Alpha");
    assert!(events(&db, &u.id).iter().all(|e| e.field != "title"));
}

#[test]
fn history_shows_the_agent_as_actor() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "Fix login");
    db.write(&Actor::Agent("Claude".into()), |w| {
        tickets::update(
            w,
            &t.id,
            TicketPatch {
                priority: Some(Priority::Urgent),
                ..Default::default()
            },
        )
    })
    .unwrap();
    let e = events(&db, &t.id)
        .into_iter()
        .find(|e| e.field == "priority")
        .unwrap();
    assert_eq!(e.actor, "agent:Claude");
    assert_eq!(e.new_text.as_deref(), Some("Urgent"));
    let log = db.read(|c| activity::recent(c, 5, true)).unwrap();
    assert_eq!(log[0].summary, format!("edited {} (priority)", t.key));
    assert!(log[0].can_undo);
    db.write(&me(), |w| undo::undo(w, &log[0].id)).unwrap();
    let now = db.read(|c| tickets::get(c, &t.id)).unwrap();
    assert_eq!(now.priority, Priority::Medium);
    let log = db.read(|c| activity::recent(c, 5, true)).unwrap();
    assert!(!log[0].can_undo && log[0].undone_at.is_some());
}

#[test]
fn history_rejected_change_writes_no_event() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let ids: Vec<String> = (0..4)
        .map(|i| ticket(&db, &p.id, &format!("T{i}")).id)
        .collect();
    for id in &ids[..3] {
        move_to(&db, id, TicketStatus::InProgress, false).unwrap();
    }
    let before = event_count(&db);
    let err = move_to(&db, &ids[3], TicketStatus::InProgress, false).unwrap_err();
    assert!(matches!(err, AppError::WipLimit { .. }));
    assert_eq!(event_count(&db), before);

    // An undo that would break the limit is refused the same way.
    age_events(&db);
    move_to(&db, &ids[0], TicketStatus::Review, false).unwrap();
    move_to(&db, &ids[3], TicketStatus::InProgress, false).unwrap();
    let back = events(&db, &ids[0])
        .into_iter()
        .find(|e| e.field == "status")
        .unwrap();
    let before = event_count(&db);
    let err = db
        .write(&me(), |w| ticket_write::undo_event(w, &back.id))
        .unwrap_err();
    assert!(matches!(err, AppError::WipLimit { .. }));
    assert_eq!(event_count(&db), before);
}

#[test]
fn history_keeps_description_revisions_and_labels() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "Docs");
    let doc = |text: &str| crate::richtext::markdown_to_json_str(text);
    let set = |d: Option<String>| {
        db.write(&me(), |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    description_json: Some(d),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    };
    set(doc("First"));
    db.read(|c| {
        c.execute("UPDATE ticket_event SET at = at - 120000", [])?;
        Ok(())
    })
    .unwrap();
    set(doc("Second"));
    let d = events(&db, &t.id)
        .into_iter()
        .find(|e| e.field == "description")
        .unwrap();
    let old = db
        .read(|c| ticket_write::revision_body(c, d.old_revision.as_ref().unwrap()))
        .unwrap();
    let new = db
        .read(|c| ticket_write::revision_body(c, d.new_revision.as_ref().unwrap()))
        .unwrap();
    assert_eq!(old, doc("First"));
    assert_eq!(new, doc("Second"));
    db.write(&me(), |w| ticket_write::undo_event(w, &d.id))
        .unwrap();
    let body = db
        .read(|c| detail::get_detail(c, &t.id))
        .unwrap()
        .description_json;
    assert_eq!(body, doc("First"));

    let a = db
        .write(&me(), |w| labels::create_label(w, &p.id, "ui", "#4B4FD8"))
        .unwrap();
    db.write(&me(), |w| {
        labels::set_ticket_labels(w, &t.id, std::slice::from_ref(&a.id))
    })
    .unwrap();
    let e = events(&db, &t.id)
        .into_iter()
        .find(|e| e.field == "labels")
        .unwrap();
    assert_eq!(e.old_text, None);
    assert_eq!(e.new_text.as_deref(), Some("ui"));
    // Deleting a label takes it off tickets through history.
    db.write(&me(), |w| labels::delete_label(w, &a.id)).unwrap();
    let after = db.read(|c| tickets::get(c, &t.id)).unwrap();
    assert!(after.labels.is_empty());
}

// ---- due dates ----

fn set_due(db: &Db, id: &str, due: Option<&str>) {
    db.write(&me(), |w| {
        tickets::update(
            w,
            id,
            TicketPatch {
                due_date: Some(due.map(String::from)),
                ..Default::default()
            },
        )
    })
    .unwrap();
}

#[test]
fn due_filters_count_open_tickets_only() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    // Wednesday 9 December 2026; the week ends Sunday the 13th.
    let today = "2026-12-09";
    let late = ticket(&db, &p.id, "Late");
    let soon = ticket(&db, &p.id, "Soon");
    let sunday = ticket(&db, &p.id, "Sunday");
    let next_week = ticket(&db, &p.id, "Next week");
    let closed = ticket(&db, &p.id, "Closed late");
    ticket(&db, &p.id, "No date");
    set_due(&db, &late.id, Some("2026-12-01"));
    set_due(&db, &soon.id, Some("2026-12-09"));
    set_due(&db, &sunday.id, Some("2026-12-13"));
    set_due(&db, &next_week.id, Some("2026-12-14"));
    set_due(&db, &closed.id, Some("2026-12-02"));
    move_to(&db, &closed.id, TicketStatus::Done, false).unwrap();

    let keys = |due: DueFilter| -> Vec<String> {
        let f = TicketFilter {
            due: Some(due),
            ..Default::default()
        };
        let mut v: Vec<String> = db
            .read(|c| query::list_on(c, &f, today))
            .unwrap()
            .into_iter()
            .map(|t| t.title)
            .collect();
        v.sort();
        v
    };
    assert_eq!(keys(DueFilter::Overdue), vec!["Late"]);
    assert_eq!(keys(DueFilter::Week), vec!["Soon", "Sunday"]);
    assert_eq!(keys(DueFilter::NoDate), vec!["No date"]);
    assert_eq!(keys(DueFilter::HasDate).len(), 5);

    let v = db.read(|c| today::view(c, today, 0)).unwrap();
    assert_eq!((v.overdue_count, v.due_week_count), (1, 2));
    // Overdue tickets are suggested, never put into focus by themselves.
    assert!(v.focus.is_empty());
    db.write(&me(), |w| today::rollover(w, today)).unwrap();
    assert!(
        db.read(|c| today::view(c, today, 0))
            .unwrap()
            .focus
            .is_empty()
    );

    let o = db
        .read(|c| overview::project_overview(c, &p.id, today))
        .unwrap();
    assert_eq!((o.overdue, o.due_this_week), (1, 2));

    // Paused projects leave the Today counts.
    db.write(&me(), |w| {
        projects::set_status(w, &p.id, ProjectStatus::Paused)
    })
    .unwrap();
    let v = db.read(|c| today::view(c, today, 0)).unwrap();
    assert_eq!((v.overdue_count, v.due_week_count), (0, 0));
}

#[test]
fn due_changes_write_history() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "Ship");
    set_due(&db, &t.id, Some("2026-12-24"));
    let e = events(&db, &t.id)
        .into_iter()
        .find(|e| e.field == "due")
        .unwrap();
    assert_eq!(e.field_label, "Due date");
    assert_eq!(e.old_text, None);
    assert_eq!(e.new_text.as_deref(), Some("2026-12-24"));
    let err = db
        .write(&me(), |w| {
            tickets::update(
                w,
                &t.id,
                TicketPatch {
                    due_date: Some(Some("24/12/2026".into())),
                    ..Default::default()
                },
            )
        })
        .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));
}

// ---- labels per project ----

#[test]
fn labels_belong_to_one_project() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let hc = project(&db, "HC");
    let t = ticket(&db, &pg.id, "a");
    let other = db
        .write(&me(), |w| labels::create_label(w, &hc.id, "ui", "#4B4FD8"))
        .unwrap();
    // The same name is fine in another project, not twice in one.
    let mine = db
        .write(&me(), |w| labels::create_label(w, &pg.id, "UI", "#0F6E62"))
        .unwrap();
    assert!(matches!(
        db.write(&me(), |w| labels::create_label(w, &pg.id, "ui", "#0F6E62")),
        Err(AppError::Conflict(_))
    ));
    // Only the eight palette colours.
    assert!(matches!(
        db.write(&me(), |w| labels::create_label(w, &pg.id, "odd", "#123456")),
        Err(AppError::Validation(_))
    ));
    // A label of another project can't go on this ticket.
    assert!(
        db.write(&me(), |w| labels::set_ticket_labels(
            w,
            &t.id,
            std::slice::from_ref(&other.id)
        ))
        .is_err()
    );
    db.write(&me(), |w| labels::add_to_ticket(w, &t.id, "ui", false))
        .unwrap();
    let got = db.read(|c| tickets::get(c, &t.id)).unwrap();
    assert_eq!(got.labels[0].id, mine.id);
    assert!(
        db.write(&me(), |w| labels::add_to_ticket(w, &t.id, "missing", false))
            .is_err()
    );
    let made = db
        .write(&me(), |w| labels::add_to_ticket(w, &t.id, "new", true))
        .unwrap();
    assert!(labels::LABEL_COLORS.contains(&made.color.as_str()));
    assert_eq!(made.project_id, pg.id);

    // Moving the ticket keeps labels whose name exists in the new project.
    db.write(&me(), |w| {
        tickets::update(
            w,
            &t.id,
            TicketPatch {
                project_id: Some(hc.id.clone()),
                ..Default::default()
            },
        )
    })
    .unwrap();
    let moved = db.read(|c| tickets::get(c, &t.id)).unwrap();
    assert_eq!(moved.labels.len(), 1);
    assert_eq!(moved.labels[0].id, other.id);

    let counts = db.read(|c| labels::labels_with_counts(c, &hc.id)).unwrap();
    assert_eq!(counts[0].tickets, 1);
}

#[test]
fn deleting_a_label_writes_history() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let t = ticket(&db, &pg.id, "a");
    let l = db
        .write(&me(), |w| labels::create_label(w, &pg.id, "ui", "#4B4FD8"))
        .unwrap();
    db.write(&me(), |w| labels::add_to_ticket(w, &t.id, "ui", false))
        .unwrap();
    age_events(&db);
    db.write(&me(), |w| labels::delete_label(w, &l.id)).unwrap();
    let e = events(&db, &t.id)
        .into_iter()
        .find(|e| e.field == "labels")
        .unwrap();
    assert_eq!(e.old_text.as_deref(), Some("ui"));
    assert_eq!(e.new_text, None);
    assert!(
        db.read(|c| tickets::get(c, &t.id))
            .unwrap()
            .labels
            .is_empty()
    );
}

#[test]
fn history_tracks_comment_edits_and_deletes() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "Fix login");
    let doc = |text: &str| crate::richtext::markdown_to_json_str(text).unwrap();
    let c = db
        .write(&me(), |w| {
            detail::add_comment(w, &t.id, &doc("Try the token"), "me")
        })
        .unwrap();
    let added = events(&db, &t.id)
        .into_iter()
        .find(|e| e.field == "comment")
        .unwrap();
    assert_eq!(added.new_body.as_deref(), Some("Try the token"));

    db.write(&me(), |w| {
        detail::edit_comment(w, &c.id, &doc("Try the new token"))
    })
    .unwrap();
    db.write(&me(), |w| {
        detail::edit_comment(w, &c.id, &doc("Try the newer token"))
    })
    .unwrap();
    // Comment edits never merge: each one keeps its own before and after.
    let edits: Vec<_> = events(&db, &t.id)
        .into_iter()
        .filter(|e| e.field == "comment_edit")
        .collect();
    assert_eq!(edits.len(), 2);
    assert_eq!(edits[0].old_body.as_deref(), Some("Try the new token"));
    assert_eq!(edits[0].new_body.as_deref(), Some("Try the newer token"));
    assert!(edits[0].can_undo && !edits[1].can_undo);

    // Undo of the newest edit puts the earlier text back.
    db.write(&me(), |w| ticket_write::undo_event(w, &edits[0].id))
        .unwrap();
    let now = db.read(|c2| detail::get_comment(c2, &c.id)).unwrap();
    assert_eq!(
        crate::richtext::json_str_to_markdown(Some(&now.body_json)),
        "Try the new token"
    );

    // Delete keeps the text; Restore brings the comment back.
    db.write(&me(), |w| detail::delete_comment(w, &c.id))
        .unwrap();
    let del = events(&db, &t.id)
        .into_iter()
        .find(|e| e.field == "comment_delete")
        .unwrap();
    assert_eq!(del.old_body.as_deref(), Some("Try the new token"));
    assert!(del.can_undo);
    assert!(
        db.read(|c2| detail::list_comments(c2, &t.id))
            .unwrap()
            .is_empty()
    );
    db.write(&me(), |w| ticket_write::undo_event(w, &del.id))
        .unwrap();
    assert_eq!(
        db.read(|c2| detail::list_comments(c2, &t.id))
            .unwrap()
            .len(),
        1
    );
    assert!(
        db.write(&me(), |w| ticket_write::undo_event(w, &del.id))
            .is_err()
    );

    // Comment rows stay out of the grouped activity log.
    let log = db.read(|c2| activity::recent(c2, 20, false)).unwrap();
    assert!(log.iter().all(|e| !e.summary.contains("(comment)")));
}

#[test]
fn history_tracks_files_and_today() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let t = ticket(&db, &p.id, "Fix login");
    let a = db
        .write(&me(), |w| {
            detail::add_attachment(
                w,
                detail::NewAttachment {
                    ticket_id: &t.id,
                    sha256: "abc",
                    filename: "trace.log",
                    mime: "text/plain",
                    size: 4,
                    width: None,
                    height: None,
                },
            )
        })
        .unwrap();
    db.write(&me(), |w| detail::delete_attachment(w, &a.id))
        .unwrap();
    let files: Vec<_> = events(&db, &t.id)
        .into_iter()
        .filter(|e| e.field == "attachment")
        .collect();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].old_text.as_deref(), Some("trace.log"));
    assert_eq!(files[0].new_text, None);
    assert_eq!(files[1].new_text.as_deref(), Some("trace.log"));
    assert!(files.iter().all(|e| !e.can_undo));

    db.write(&me(), |w| today::plan_add(w, "2026-12-06", &t.id))
        .unwrap();
    // Adding again changes nothing and records nothing.
    db.write(&me(), |w| today::plan_add(w, "2026-12-06", &t.id))
        .unwrap();
    db.write(&me(), |w| today::plan_remove(w, "2026-12-06", &t.id))
        .unwrap();
    let today: Vec<_> = events(&db, &t.id)
        .into_iter()
        .filter(|e| e.field == "today")
        .collect();
    assert_eq!(today.len(), 2);
    assert_eq!(today[0].old_text.as_deref(), Some("2026-12-06"));
    assert_eq!(today[1].new_text.as_deref(), Some("2026-12-06"));
}

// ---- Helpers: small pure functions the services build on ----

#[test]
fn dates_add_days_and_find_week_bounds() {
    assert_eq!(today::add_days("2026-12-31", 1), "2027-01-01");
    assert_eq!(today::add_days("2024-03-01", -1), "2024-02-29");
    assert_eq!(today::add_days("2026-01-10", 0), "2026-01-10");
    // A date it can't read comes back unchanged instead of failing.
    assert_eq!(today::add_days("not a date", 3), "not a date");

    // Weeks run Monday to Sunday.
    assert_eq!(overview::week_start("2026-12-16"), "2026-12-14");
    assert_eq!(query::week_end("2026-12-16"), "2026-12-20");
    assert_eq!(query::week_end("2026-12-20"), "2026-12-20");
    assert_eq!(query::week_end("2026-12-21"), "2026-12-27");
}

#[test]
fn day_start_is_local_midnight() {
    let start = today::day_start_ms("2026-06-15").unwrap();
    let next = today::day_start_ms("2026-06-16").unwrap();
    // One day apart, give or take a daylight-saving hour.
    assert!((next - start - 86_400_000).abs() <= 3_600_000);
    assert_eq!(today::day_start_ms("2026-13-40"), None);
    assert_eq!(today::day_start_ms(""), None);
}

#[test]
fn like_patterns_escape_wildcards() {
    assert_eq!(query::escape_like("50%_off"), "50\\%\\_off");
    assert_eq!(query::escape_like("a\\b"), "a\\\\b");
    assert_eq!(query::escape_like("plain"), "plain");
}

#[test]
fn search_treats_percent_and_underscore_as_text() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    ticket(&db, &p.id, "Give 50% off");
    ticket(&db, &p.id, "Give 500 off");
    let found = db
        .read(|c| {
            query::list(
                c,
                &TicketFilter {
                    text: Some("50%".into()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    assert_eq!(found.len(), 1, "% must not match any text");
    assert_eq!(found[0].title, "Give 50% off");
}

#[test]
fn colours_must_be_six_digit_hex() {
    assert_eq!(projects::validate_color(" #4b4fd8 ").unwrap(), "#4B4FD8");
    for bad in ["4B4FD8", "#4B4FD", "#4B4FD88", "#GGGGGG", "", "#4B4F D8"] {
        assert!(projects::validate_color(bad).is_err(), "{bad} should fail");
    }
}

#[test]
fn due_dates_must_be_real_dates() {
    assert_eq!(tickets::validate_date(None).unwrap(), None);
    assert_eq!(tickets::validate_date(Some("  ".into())).unwrap(), None);
    assert_eq!(
        tickets::validate_date(Some(" 2026-12-31 ".into())).unwrap(),
        Some("2026-12-31".into())
    );
    assert_eq!(
        tickets::validate_date(Some("2026-1-5".into())).unwrap(),
        Some("2026-01-05".into()),
        "stored padded, as dates compare as text"
    );
    for bad in ["2026-02-30", "31/12/2026", "tomorrow"] {
        assert!(tickets::validate_date(Some(bad.into())).is_err(), "{bad}");
    }
}

#[test]
fn new_labels_get_the_first_unused_colour() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let first = db.read(|c| labels::next_color(c, &p.id)).unwrap();
    assert_eq!(first, labels::LABEL_COLORS[0]);
    db.write(&me(), |w| labels::create_label(w, &p.id, "one", first))
        .unwrap();
    let second = db.read(|c| labels::next_color(c, &p.id)).unwrap();
    assert_ne!(second, first);
    assert!(labels::LABEL_COLORS.contains(&second));
}

#[test]
fn empty_documents_have_no_text_or_media() {
    use serde_json::json;
    let empty = json!({"type": "doc", "content": [{"type": "paragraph"}]});
    let spaces = json!({"type": "doc", "content": [{"type": "paragraph",
        "content": [{"type": "text", "text": "   "}]}]});
    let text = json!({"type": "doc", "content": [{"type": "paragraph",
        "content": [{"type": "text", "text": "hi"}]}]});
    let image = json!({"type": "doc", "content": [{"type": "image"}]});
    assert!(detail::is_empty_doc(&empty));
    assert!(detail::is_empty_doc(&spaces));
    assert!(detail::is_empty_doc(&json!({})));
    assert!(!detail::is_empty_doc(&text));
    assert!(!detail::is_empty_doc(&image));
}

#[test]
fn status_labels_use_the_words_on_screen() {
    assert_eq!(activity::status_label("todo"), "Ready");
    assert_eq!(activity::status_label("in_progress"), "In progress");
    assert_eq!(activity::status_label("done"), "Done");
    assert_eq!(activity::status_label("nonsense"), "another status");
}

#[test]
fn undo_and_restore_cover_the_right_fields() {
    for f in ["status", "labels", "title", "priority", "due"] {
        assert!(ticket_write::undoable_field(f), "{f} should be undoable");
        assert!(
            ticket_write::restorable_field(f),
            "{f} should be restorable"
        );
    }
    assert!(!ticket_write::restorable_field("archived"));
    assert!(!ticket_write::undoable_field("attachment"));
    assert!(!ticket_write::restorable_field("made_up"));
}

#[test]
fn suggestions_rank_overdue_then_soon_then_priority() {
    let db = Db::open_in_memory().unwrap();
    let p = project(&db, "PG");
    let base = ticket(&db, &p.id, "base");
    let make = |title: &str, due: Option<&str>, prio: Priority, created: i64| TicketSummary {
        title: title.into(),
        due_date: due.map(Into::into),
        priority: prio,
        created_at: created,
        ..base.clone()
    };
    let today = "2026-12-16";
    let mut list = [
        make("later urgent", None, Priority::Urgent, 1),
        make("soon low", Some("2026-12-18"), Priority::Low, 2),
        make("overdue", Some("2026-12-10"), Priority::Low, 3),
        make("later high old", None, Priority::High, 4),
        make("later high new", None, Priority::High, 5),
        make("far future", Some("2027-03-01"), Priority::Medium, 6),
    ];
    list.sort_by(|a, b| today::rank(a, b, today));
    let order: Vec<&str> = list.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(
        order,
        [
            "overdue",
            "soon low",
            "later urgent",
            "later high old",
            "later high new",
            "far future"
        ]
    );
}

fn due_on(db: &Db, id: &str, due: &str) {
    set_due(db, id, Some(due));
}

#[test]
fn due_from_and_due_to_narrow_the_list() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let early = ticket(&db, &pg.id, "early");
    let mid = ticket(&db, &pg.id, "mid");
    let late = ticket(&db, &pg.id, "late");
    ticket(&db, &pg.id, "no date");
    due_on(&db, &early.id, "2026-12-01");
    due_on(&db, &mid.id, "2026-12-15");
    due_on(&db, &late.id, "2026-12-31");
    let keys = |from: Option<&str>, to: Option<&str>| -> Vec<String> {
        db.read(|c| {
            query::list(
                c,
                &TicketFilter {
                    due_from: from.map(Into::into),
                    due_to: to.map(Into::into),
                    ..Default::default()
                },
            )
        })
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect()
    };
    assert_eq!(keys(Some("2026-12-10"), Some("2026-12-20")), vec!["mid"]);
    assert_eq!(keys(Some("2026-12-15"), None), vec!["mid", "late"]);
    assert_eq!(keys(None, Some("2026-12-15")), vec!["early", "mid"]);
}

#[test]
fn calendar_places_tasks_releases_and_plans() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let today = local_today();
    let (from, to) = (today::add_days(&today, -3), today::add_days(&today, 10));

    let soon = ticket(&db, &pg.id, "due soon");
    due_on(&db, &soon.id, &today::add_days(&today, 2));
    let outside = ticket(&db, &pg.id, "due later");
    due_on(&db, &outside.id, &today::add_days(&today, 40));
    let late = ticket(&db, &pg.id, "overdue");
    due_on(&db, &late.id, &today::add_days(&today, -1));
    let parked = ticket(&db, &pg.id, "parked");
    due_on(&db, &parked.id, &today::add_days(&today, 1));
    db.write(&me(), |w| {
        tickets::update(
            w,
            &parked.id,
            TicketPatch {
                parked: Some(true),
                ..Default::default()
            },
        )
    })
    .unwrap();
    ticket(&db, &pg.id, "someday");
    let finished = ticket(&db, &pg.id, "finished");
    db.write(&me(), |w| today::plan_add(w, &today, &finished.id))
        .unwrap();
    move_to(&db, &finished.id, TicketStatus::Done, true).unwrap();
    db.write(&me(), |w| {
        releases::create(
            w,
            NewRelease {
                project_id: pg.id.clone(),
                name: "1.0".into(),
                due_date: Some(today::add_days(&today, 5)),
            },
        )
    })
    .unwrap();

    let v = db
        .read(|c| calendar::view(c, &from, &to, None, &today))
        .unwrap();
    let titles = |l: &[TicketSummary]| l.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(&v.due), vec!["overdue", "due soon"]);
    assert_eq!(titles(&v.overdue), vec!["overdue"]);
    assert_eq!(titles(&v.done), vec!["finished"]);
    assert!(titles(&v.no_date).contains(&"someday".to_string()));
    assert!(!titles(&v.no_date).contains(&"parked".to_string()));
    assert_eq!(v.releases.len(), 1);
    assert_eq!(v.releases[0].date, today::add_days(&today, 5));
    assert!(!v.releases[0].shipped);
    assert_eq!(
        v.plan_days,
        vec![PlanDay {
            date: today.clone(),
            planned: 1,
            done: 1
        }]
    );

    // One project only, and range checks.
    let other = project(&db, "HC");
    let none = db
        .read(|c| calendar::view(c, &from, &to, Some(&other.id), &today))
        .unwrap();
    assert!(none.due.is_empty() && none.overdue.is_empty() && none.releases.is_empty());
    assert!(
        db.read(|c| calendar::view(c, &to, &from, None, &today))
            .is_err()
    );
    assert!(
        db.read(|c| calendar::view(c, "2026-01-01", "2026-12-31", None, &today))
            .is_err()
    );
    assert!(
        db.read(|c| calendar::view(c, "1 Dec", &to, None, &today))
            .is_err()
    );
}

#[test]
fn report_counts_weeks_shares_and_old_tasks() {
    let db = Db::open_in_memory().unwrap();
    let pg = project(&db, "PG");
    let hc = project(&db, "HC");
    let today = local_today();

    let on_time = ticket(&db, &pg.id, "on time");
    due_on(&db, &on_time.id, &today);
    db.write(&me(), |w| {
        tickets::update(
            w,
            &on_time.id,
            TicketPatch {
                estimate_minutes: Some(Some(90)),
                ..Default::default()
            },
        )
    })
    .unwrap();
    move_to(&db, &on_time.id, TicketStatus::Done, true).unwrap();
    let late = ticket(&db, &pg.id, "late");
    due_on(&db, &late.id, &today::add_days(&today, -1));
    move_to(&db, &late.id, TicketStatus::Done, true).unwrap();
    let other = ticket(&db, &hc.id, "other project");
    move_to(&db, &other.id, TicketStatus::Done, true).unwrap();
    let dropped = ticket(&db, &hc.id, "dropped");
    move_to(&db, &dropped.id, TicketStatus::Cancelled, true).unwrap();
    ticket(&db, &pg.id, "still open");

    let v = db
        .read(|c| reports::view(c, 4, None, &today, crate::db::now_ms()))
        .unwrap();
    assert_eq!(v.weeks.len(), 4);
    let week = v.weeks.last().unwrap();
    assert_eq!(week.start, overview::week_start(&today));
    assert_eq!(week.created, 5);
    assert_eq!(week.done, 3);
    assert_eq!((week.done_with_due, week.done_on_time), (2, 1));
    assert_eq!(week.open_at_end, 1);
    assert_eq!(v.open_count, 1);
    assert_eq!(v.by_project[0].name, "Project PG");
    assert_eq!((v.by_project[0].tasks, v.by_project[0].minutes), (2, 90));
    assert_eq!(v.by_project[1].tasks, 1);
    assert_eq!(
        v.by_epic,
        vec![ReportShare {
            id: String::new(),
            name: "No epic".into(),
            color: None,
            tasks: 3,
            minutes: 90,
        }]
    );
    assert_eq!(v.oldest.len(), 1);
    assert_eq!(v.old_count, 0);

    let one = db
        .read(|c| reports::view(c, 4, Some(&hc.id), &today, crate::db::now_ms()))
        .unwrap();
    assert_eq!(one.weeks.last().unwrap().done, 1);
    assert!(db.read(|c| reports::view(c, 0, None, &today, 0)).is_err());
}
