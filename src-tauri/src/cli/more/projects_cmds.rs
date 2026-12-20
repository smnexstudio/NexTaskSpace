//! Projects, epics and releases.

use super::*;

/// `ntscli-task project`
pub(super) fn project(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let as_json = ctx.as_json;
    let sub = if rest.is_empty() {
        String::new()
    } else {
        rest.remove(0)
    };
    match sub.as_str() {
        "add" => {
            let c = take_value(&mut rest, "--color")?;
            let description = take_value(&mut rest, "--description")?;
            let p = positional(&rest, &["<KEY>", "\"<name>\""])?;
            let made = db.write(actor, |w| {
                let n =
                    projects::list_with_stats(w.conn(), &services::local_today(), w.now())?.len();
                projects::create(
                    w,
                    NewProject {
                        key: p[0].clone(),
                        name: p[1].clone(),
                        color: c.as_deref().map_or_else(
                            || COLOR_NAMES[n % COLOR_NAMES.len()].1.to_string(),
                            color,
                        ),
                        description: description.clone(),
                    },
                )
            })?;
            if as_json {
                return json_text(&json!({
                    "key": made.project.key, "name": made.project.name,
                    "status": made.project.status.as_str(),
                    "paused_by_cap": made.paused_by_cap,
                }));
            }
            let mut s = format!("Created project {} {}", made.project.key, made.project.name);
            if made.paused_by_cap {
                s.push_str(
                        "\nIt starts paused: the active-project limit is reached. Pause another project, then ntscli-task project activate.",
                    );
            }
            Ok(s)
        }
        "edit" => {
            let name = take_value(&mut rest, "--name")?;
            let c = take_value(&mut rest, "--color")?;
            let description = take_value(&mut rest, "--description")?;
            let p = positional(&rest, &["<KEY>"])?;
            let id = project_id(db, &p[0])?;
            let pr = db.write(actor, |w| {
                projects::update(
                    w,
                    &id,
                    ProjectPatch {
                        name: name.clone(),
                        description: description.clone(),
                        color: c.as_deref().map(color),
                    },
                )
            })?;
            Ok(format!("Updated project {} {}", pr.key, pr.name))
        }
        "pause" | "activate" | "archive" | "restore" => {
            let p = positional(&rest, &["<KEY>"])?;
            let id = project_id(db, &p[0])?;
            let status = match sub.as_str() {
                "pause" => ProjectStatus::Paused,
                "archive" => ProjectStatus::Archived,
                _ => ProjectStatus::Active,
            };
            let pr = db.write(actor, |w| projects::set_status(w, &id, status))?;
            Ok(format!("{} is {}", pr.key, pr.status.as_str()))
        }
        "delete" | "rm" | "remove" => Err(no_delete("projects")),
        _ => Err(AppError::validation(
            "Use ntscli-task project add, edit, pause, activate, archive or restore.",
        )),
    }
}

/// `ntscli-task epics`
pub(super) fn epics(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["<PROJECT>"])?;
    let id = project_id(db, &p[0])?;
    let list = db.read(|c| labels::epics_with_stats(c, &id))?;
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|e| {
                json!({
                    "title": e.epic.title, "status": e.epic.status.as_str(),
                    "description": e.epic.description, "color": color_name(&e.epic.color),
                    "total": e.total, "done": e.done, "blocked": e.blocked,
                    "minutes_left": e.minutes_left,
                })
            })
            .collect();
        return json_text(&v);
    }
    if list.is_empty() {
        return Ok("No epics.".into());
    }
    Ok(list
        .iter()
        .map(|e| {
            format!(
                "{:<7} {}/{} done  {}",
                e.epic.status.as_str(),
                e.done,
                e.total,
                e.epic.title
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `ntscli-task epic`
pub(super) fn epic(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let sub = if rest.is_empty() {
        String::new()
    } else {
        rest.remove(0)
    };
    let title = take_value(&mut rest, "--title")?;
    let c = take_value(&mut rest, "--color")?;
    let description = take_value(&mut rest, "--description")?;
    let status = take_value(&mut rest, "--status")?;
    match sub.as_str() {
        "add" => {
            let p = positional(&rest, &["<PROJECT>", "\"<title>\""])?;
            let pid = project_id(db, &p[0])?;
            let e = db.write(actor, |w| {
                let n = labels::list_epics(w.conn(), &pid)?.len();
                let col = c
                    .as_deref()
                    .map_or_else(|| COLOR_NAMES[n % COLOR_NAMES.len()].1.to_string(), color);
                let e = labels::create_epic(w, &pid, &p[1], &col)?;
                if description.is_some() {
                    return labels::update_epic(
                        w,
                        &e.id,
                        EpicPatch {
                            description: description.clone(),
                            ..Default::default()
                        },
                    );
                }
                Ok(e)
            })?;
            Ok(format!("Created epic {}", e.title))
        }
        "edit" | "done" | "reopen" => {
            let p = positional(&rest, &["<PROJECT>", "\"<epic>\""])?;
            let pid = project_id(db, &p[0])?;
            let status = match sub.as_str() {
                "done" => Some(EpicStatus::Done),
                "reopen" => Some(EpicStatus::Active),
                _ => status.as_deref().map(parse_epic_status).transpose()?,
            };
            let e = db.write(actor, |w| {
                let e = find_epic(w.conn(), &pid, &p[1])?;
                labels::update_epic(
                    w,
                    &e.id,
                    EpicPatch {
                        title: title.clone(),
                        color: c.as_deref().map(color),
                        description: description.clone(),
                        status,
                    },
                )
            })?;
            Ok(format!("Updated epic {} ({})", e.title, e.status.as_str()))
        }
        "delete" | "rm" | "remove" => Err(no_delete("epics")),
        _ => Err(AppError::validation(
            "Use ntscli-task epic add, edit, done or reopen.",
        )),
    }
}

/// `ntscli-task releases`
pub(super) fn releases(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["<PROJECT>"])?;
    let id = project_id(db, &p[0])?;
    let list = db.read(|c| releases::list(c, &id))?;
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|r| {
                let mut v = release_json(&r.release);
                if let Value::Object(m) = &mut v {
                    m.insert("total".into(), r.total.into());
                    m.insert("done".into(), r.done.into());
                    m.insert("blocked".into(), r.blocked.into());
                }
                v
            })
            .collect();
        return json_text(&v);
    }
    if list.is_empty() {
        return Ok("No releases.".into());
    }
    Ok(list
        .iter()
        .map(|r| {
            let due = r
                .release
                .due_date
                .as_deref()
                .map(|d| format!(", due {d}"))
                .unwrap_or_default();
            format!(
                "{:<11} {}/{} done{due}  {}",
                r.release.status.as_str(),
                r.done,
                r.total,
                r.release.name
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `ntscli-task release`
pub(super) fn release(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let as_json = ctx.as_json;
    let sub = if rest.is_empty() {
        String::new()
    } else {
        rest.remove(0)
    };
    let name = take_value(&mut rest, "--name")?;
    let due = take_value(&mut rest, "--due")?;
    let status = take_value(&mut rest, "--status")?;
    let notes_text = take_value(&mut rest, "--notes")?;
    let add_checks = take_all(&mut rest, "--add-check")?;
    let checks = take_all(&mut rest, "--check")?;
    let unchecks = take_all(&mut rest, "--uncheck")?;
    match sub.as_str() {
        "show" => {
            let p = positional(&rest, &["<PROJECT>", "\"<release>\""])?;
            let pid = project_id(db, &p[0])?;
            let (r, tix) = db.read(|c| {
                let r = find_release(c, &pid, &p[1])?;
                let tix = crate::services::query::list(
                    c,
                    &crate::models::TicketFilter {
                        project_ids: Some(vec![pid.clone()]),
                        ..Default::default()
                    },
                )?
                .into_iter()
                .filter(|t| t.release_id.as_deref() == Some(r.id.as_str()))
                .collect::<Vec<_>>();
                Ok((r, tix))
            })?;
            if as_json {
                let mut v = release_json(&r);
                if let Value::Object(m) = &mut v {
                    m.insert(
                        "tickets".into(),
                        Value::Array(tix.iter().map(ticket_json).collect()),
                    );
                }
                return json_text(&v);
            }
            let mut s = format!("{} · {}", r.name, r.status.as_str());
            if let Some(d) = &r.due_date {
                s.push_str(&format!(" · due {d}"));
            }
            if !r.checklist.is_empty() {
                s.push_str(&format!(
                    "\n\nChecklist:\n{}",
                    checklist_lines(&r.checklist)
                ));
            }
            if !r.notes.trim().is_empty() {
                s.push_str(&format!("\n\nNotes:\n{}", r.notes.trim_end()));
            }
            s.push_str(&format!("\n\nTasks:\n{}", lines(&tix)));
            Ok(s)
        }
        "add" => {
            let p = positional(&rest, &["<PROJECT>", "\"<name>\""])?;
            let pid = project_id(db, &p[0])?;
            let r = db.write(actor, |w| {
                releases::create(
                    w,
                    NewRelease {
                        project_id: pid.clone(),
                        name: p[1].clone(),
                        due_date: due.clone(),
                    },
                )
            })?;
            Ok(format!("Created release {}", r.name))
        }
        "edit" | "ship" => {
            let p = positional(&rest, &["<PROJECT>", "\"<release>\""])?;
            let pid = project_id(db, &p[0])?;
            let status = if sub == "ship" {
                Some(ReleaseStatus::Shipped)
            } else {
                status.as_deref().map(parse_release_status).transpose()?
            };
            let r = db.write(actor, |w| {
                let r = find_release(w.conn(), &pid, &p[1])?;
                let checklist = if checks.is_empty() && unchecks.is_empty() && add_checks.is_empty()
                {
                    None
                } else {
                    let mut list = r.checklist.clone();
                    for i in numbers("--check", &checks, list.len())? {
                        list[i].done = true;
                    }
                    for i in numbers("--uncheck", &unchecks, list.len())? {
                        list[i].done = false;
                    }
                    list.extend(add_checks.iter().map(|t| ChecklistItem {
                        text: t.trim().to_string(),
                        done: false,
                    }));
                    Some(list)
                };
                releases::update(
                    w,
                    &r.id,
                    ReleasePatch {
                        name: name.clone(),
                        status,
                        due_date: due.as_deref().map(|d| {
                            if is_none_word(d) {
                                String::new()
                            } else {
                                d.to_string()
                            }
                        }),
                        notes: notes_text.clone(),
                        checklist,
                    },
                )
            })?;
            if as_json {
                return json_text(&release_json(&r));
            }
            Ok(format!(
                "Updated release {} ({})",
                r.name,
                r.status.as_str()
            ))
        }
        "delete" | "rm" | "remove" => Err(no_delete("releases")),
        _ => Err(AppError::validation(
            "Use ntscli-task release show, add, edit or ship.",
        )),
    }
}
