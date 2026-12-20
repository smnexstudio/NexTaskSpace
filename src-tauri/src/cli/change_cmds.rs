//! Changing tasks: add, edit, move, comment, label, plan, cancel and archive.

use super::*;

/// `ntscli-task add`
pub(super) fn add(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let kind = take_value(&mut rest, "--type")?;
    let priority = take_value(&mut rest, "--priority")?;
    let due = take_value(&mut rest, "--due")?;
    let status = take_value(&mut rest, "--status")?;
    let estimate = take_value(&mut rest, "--estimate")?;
    let description = take_value(&mut rest, "--description")?;
    let label_names = take_all(&mut rest, "--label")?;
    let p = positional(&rest, &["<PROJECT>", "\"<title>\""])?;
    let t = db
        .write(actor, |w| {
            let project = projects::get_by_key(w.conn(), &p[0].to_ascii_uppercase())?
                .ok_or_else(|| AppError::NotFound(format!("project {}", p[0])))?;
            if project.status == ProjectStatus::Archived {
                return Err(AppError::validation(format!(
                    "{} is archived",
                    project.name
                )));
            }
            let mut label_ids = Vec::new();
            for n in &label_names {
                let l = labels::find_by_name(w.conn(), &project.id, n)?
                    .ok_or_else(|| AppError::NotFound(format!("label {n} in {}", project.key)))?;
                label_ids.push(l.id);
            }
            tickets::create(
                w,
                NewTicket {
                    project_id: project.id.clone(),
                    title: p[1].clone(),
                    status: status.as_deref().map(parse_status).transpose()?,
                    ticket_type: kind.as_deref().map(parse_type).transpose()?,
                    priority: priority.as_deref().map(parse_priority).transpose()?,
                    estimate_minutes: estimate.as_deref().map(parse_minutes).transpose()?,
                    due_date: due.clone(),
                    description_json: description
                        .as_deref()
                        .and_then(richtext::markdown_to_json_str),
                    label_ids: (!label_ids.is_empty()).then_some(label_ids),
                    ..Default::default()
                },
            )
        })
        .map_err(|e| ctx.wip(e))?;
    ctx.done(&t, format!("Created {} {}", t.key, t.title))
}

/// `ntscli-task edit`
pub(super) fn edit(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let title = take_value(&mut rest, "--title")?;
    let priority = take_value(&mut rest, "--priority")?;
    let kind = take_value(&mut rest, "--type")?;
    let due = take_value(&mut rest, "--due")?;
    let estimate = take_value(&mut rest, "--estimate")?;
    let description = take_value(&mut rest, "--description")?;
    let blocked = take_value(&mut rest, "--blocked")?;
    let parked = take_value(&mut rest, "--parked")?;
    let epic = take_value(&mut rest, "--epic")?;
    let release = take_value(&mut rest, "--release")?;
    let to_project = take_value(&mut rest, "--project")?;
    let p = positional(&rest, &["<KEY>"])?;
    let mut patch = TicketPatch {
        title,
        priority: priority.as_deref().map(parse_priority).transpose()?,
        ticket_type: kind.as_deref().map(parse_type).transpose()?,
        due_date: due.map(|d| (!is_none_word(&d)).then_some(d)),
        estimate_minutes: match estimate {
            Some(e) if is_none_word(&e) => Some(None),
            Some(e) => Some(Some(parse_minutes(&e)?)),
            None => None,
        },
        description_json: description.map(|d| richtext::markdown_to_json_str(&d)),
        blocked: blocked
            .as_deref()
            .map(|b| parse_yes_no("--blocked", b))
            .transpose()?,
        parked: parked
            .as_deref()
            .map(|b| parse_yes_no("--parked", b))
            .transpose()?,
        ..Default::default()
    };
    let t = db.write(actor, |w| {
        let t = tickets::resolve(w.conn(), &p[0])?;
        if let Some(k) = &to_project {
            let target = projects::get_by_key(w.conn(), &k.to_ascii_uppercase())?
                .ok_or_else(|| AppError::NotFound(format!("project {k}")))?;
            patch.project_id = Some(target.id);
        }
        let pid = patch
            .project_id
            .clone()
            .unwrap_or_else(|| t.project_id.clone());
        if let Some(e) = &epic {
            patch.epic_id = Some(if is_none_word(e) {
                None
            } else {
                Some(more::find_epic(w.conn(), &pid, e)?.id)
            });
        }
        if let Some(r) = &release {
            patch.release_id = Some(if is_none_word(r) {
                None
            } else {
                Some(more::find_release(w.conn(), &pid, r)?.id)
            });
        }
        tickets::update(w, &t.id, patch)
    })?;
    ctx.done(&t, format!("Updated {} {}", t.key, t.title))
}

/// `ntscli-task move`
pub(super) fn move_ticket(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let reason = take_value(&mut rest, "--reason")?;
    let p = positional(&rest, &["<KEY>", "<status>"])?;
    let status = parse_status(&p[1])?;
    let t = db
        .write(actor, |w| {
            let t = tickets::resolve(w.conn(), &p[0])?;
            tickets::move_ticket(
                w,
                MoveTicket {
                    id: t.id,
                    status,
                    position: None,
                    // ntscli-task can't go over the WIP limit; the app asks the person.
                    confirm_over_wip: Some(false),
                    reason: reason.clone(),
                    board_column_id: None,
                },
            )
        })
        .map_err(|e| ctx.wip(e))?;
    ctx.done(&t, format!("Moved {} to {}", t.key, t.status.as_str()))
}

/// `ntscli-task comment`
pub(super) fn comment(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let author = ctx.author.as_str();
    let p = positional(&rest, &["<KEY>", "\"<text>\""])?;
    let body = richtext::markdown_to_json_str(&p[1])
        .ok_or_else(|| AppError::validation("The comment is empty"))?;
    let t = db.write(actor, |w| {
        let t = tickets::resolve(w.conn(), &p[0])?;
        detail::add_comment(w, &t.id, &body, author)?;
        tickets::get(w.conn(), &t.id)
    })?;
    ctx.done(&t, format!("Commented on {}", t.key))
}

/// `ntscli-task label`
pub(super) fn label(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let create = take_flag(&mut rest, "--create");
    let p = positional(&rest, &["<KEY>", "add|remove", "<name>"])?;
    let t = db.write(actor, |w| {
        let t = tickets::resolve(w.conn(), &p[0])?;
        match p[1].as_str() {
            "add" => {
                labels::add_to_ticket(w, &t.id, &p[2], create)?;
            }
            "remove" => labels::remove_from_ticket(w, &t.id, &p[2])?,
            other => {
                return Err(AppError::validation(format!(
                    "Use add or remove, not {other}"
                )));
            }
        }
        tickets::get(w.conn(), &t.id)
    })?;
    let names: Vec<_> = t.labels.iter().map(|l| l.name.as_str()).collect();
    let names = if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    };
    ctx.done(&t, format!("{} labels: {names}", t.key))
}

/// `ntscli-task plan`
pub(super) fn plan(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["add|remove", "<KEY>"])?;
    let date = services::local_today();
    let adding = match p[0].as_str() {
        "add" => true,
        "remove" => false,
        other => {
            return Err(AppError::validation(format!(
                "Use plan add or plan remove, not {other}"
            )));
        }
    };
    let t = db.write(actor, |w| {
        let t = tickets::resolve(w.conn(), &p[1])?;
        if adding {
            today::plan_add(w, &date, &t.id)?;
        } else {
            today::plan_remove(w, &date, &t.id)?;
        }
        Ok(t)
    })?;
    let n = db.read(|c| today::plan_ids(c, &date))?.len();
    if as_json {
        return json_text(&json!({ "date": date, "ticket": t.key, "focus_count": n }));
    }
    Ok(format!(
        "{} {} {} today's focus ({n} planned)",
        if adding { "Added" } else { "Removed" },
        t.key,
        if adding { "to" } else { "from" }
    ))
}

/// `ntscli-task cancel`
pub(super) fn cancel(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let reason = take_value(&mut rest, "--reason")?;
    let p = positional(&rest, &["<KEY>"])?;
    let t = db.write(actor, |w| {
        let t = tickets::resolve(w.conn(), &p[0])?;
        tickets::move_ticket(
            w,
            MoveTicket {
                id: t.id,
                status: TicketStatus::Cancelled,
                position: None,
                confirm_over_wip: Some(false),
                reason: reason.clone(),
                board_column_id: None,
            },
        )
    })?;
    ctx.done(&t, format!("Cancelled {}", t.key))
}

/// `ntscli-task archive`
pub(super) fn archive(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let p = positional(&rest, &["<KEY>"])?;
    let t = db.write(actor, |w| {
        let t = tickets::resolve(w.conn(), &p[0])?;
        history::archive_one(w, &t.id)
    })?;
    ctx.done(&t, format!("Moved {} to History", t.key))
}
