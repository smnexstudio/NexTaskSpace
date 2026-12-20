//! Reading: projects, lists, one task, History, Today and labels.

use super::*;

/// `ntscli-task projects`
pub(super) fn projects(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    positional(&rest, &[])?;
    let list = db.read(|c| projects::list_with_stats(c, &services::local_today(), now_ms()))?;
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|p| {
                json!({
                    "key": p.project.key, "name": p.project.name,
                    "status": p.project.status.as_str(),
                    "open": p.open_count, "overdue": p.overdue_count,
                    "blocked": p.blocked_count, "inbox": p.inbox_count,
                    "health": p.health.as_str(), "health_reason": p.health_reason,
                })
            })
            .collect();
        return json_text(&v);
    }
    if list.is_empty() {
        return Ok("No projects.".into());
    }
    Ok(list
        .iter()
        .map(|p| {
            format!(
                "{:<6} {:<8} {} ({} open, {} overdue)",
                p.project.key,
                p.project.status.as_str(),
                p.project.name,
                p.open_count,
                p.overdue_count
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `ntscli-task list | search`
pub(super) fn list_or_search(ctx: &Ctx<'_>, cmd: &str, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let project = take_value(&mut rest, "--project")?;
    let statuses = take_all(&mut rest, "--status")?;
    let due = take_value(&mut rest, "--due")?;
    let limit = take_value(&mut rest, "--limit")?;
    let parked = take_flag(&mut rest, "--parked");
    let text = if cmd == "search" {
        Some(positional(&rest, &["\"<text>\""])?.remove(0))
    } else {
        positional(&rest, &[])?;
        None
    };
    let mut filter = TicketFilter {
        text: text.clone(),
        parked: Some(parked),
        ..Default::default()
    };
    if let Some(k) = project {
        filter.project_ids = Some(vec![project_id(db, &k)?]);
    }
    if let Some(d) = due {
        filter.due =
            Some(DueFilter::parse(&d).ok_or_else(|| {
                AppError::validation("--due is overdue, week, has_date or no_date")
            })?);
    }
    if let Some(n) = limit {
        let n: u32 = n
            .parse()
            .ok()
            .filter(|n| (1..=500).contains(n))
            .ok_or_else(|| AppError::validation("--limit is 1 to 500"))?;
        filter.limit = Some(n);
    } else if text.is_some() {
        filter.limit = Some(25);
    }
    filter.statuses = if !statuses.is_empty() {
        Some(
            statuses
                .iter()
                .map(|s| parse_status(s))
                .collect::<AppResult<_>>()?,
        )
    } else if text.is_some() {
        None
    } else {
        Some(OPEN.to_vec())
    };
    let mut found = db.read(|c| query::list(c, &filter))?;
    if text.is_none() {
        found.sort_by(|a, b| {
            a.project_key
                .cmp(&b.project_key)
                .then(a.number.cmp(&b.number))
        });
    }
    if as_json {
        return json_text(&found.iter().map(ticket_json).collect::<Vec<_>>());
    }
    Ok(lines(&found))
}

/// `ntscli-task show`
pub(super) fn show(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["<KEY>"])?;
    let d = db.read(|c| {
        let t = tickets::resolve(c, &p[0])?;
        detail::get_detail(c, &t.id)
    })?;
    let description = richtext::json_str_to_markdown(d.description_json.as_deref());
    if as_json {
        let mut v = ticket_json(&d.ticket);
        if let Value::Object(m) = &mut v {
            m.insert("description".into(), Value::from(description));
            m.insert(
                "epic".into(),
                d.epic
                    .as_ref()
                    .map_or(Value::Null, |e| Value::from(e.title.as_str())),
            );
            m.insert(
                "cancel_reason".into(),
                d.ticket
                    .cancel_reason
                    .clone()
                    .map_or(Value::Null, Value::from),
            );
            m.insert(
                    "comments".into(),
                    Value::Array(
                        d.comments
                            .iter()
                            .map(|c| {
                                json!({
                                    "author": if c.is_agent { c.author.clone() } else { "the person".into() },
                                    "is_agent": c.is_agent,
                                    "created_at": iso(c.created_at),
                                    "body": richtext::json_str_to_markdown(Some(&c.body_json)),
                                })
                            })
                            .collect(),
                    ),
                );
            m.insert(
                "attachments".into(),
                Value::Array(
                    d.attachments
                        .iter()
                        .map(|x| json!({ "filename": x.filename }))
                        .collect(),
                ),
            );
        }
        return json_text(&v);
    }
    let t = &d.ticket;
    let mut s = format!(
        "{} {}\n{} · {} · {} · {}",
        t.key,
        t.title,
        t.project_name,
        status_text(t),
        t.priority.as_str(),
        t.ticket_type.as_str()
    );
    if let Some(due) = &t.due_date {
        s.push_str(&format!("\nDue {due}"));
    }
    if !t.labels.is_empty() {
        let names: Vec<_> = t.labels.iter().map(|l| l.name.as_str()).collect();
        s.push_str(&format!("\nLabels: {}", names.join(", ")));
    }
    if let Some(r) = &t.cancel_reason {
        s.push_str(&format!("\nCancelled: {r}"));
    }
    if !description.trim().is_empty() {
        s.push_str(&format!("\n\n{}", description.trim_end()));
    }
    for (i, c) in d.comments.iter().enumerate() {
        let who = if c.is_agent { c.author.as_str() } else { "You" };
        s.push_str(&format!(
            "\n\n— [{}] {who}\n{}",
            i + 1,
            richtext::json_str_to_markdown(Some(&c.body_json)).trim_end()
        ));
    }
    Ok(s)
}

/// `ntscli-task history`
pub(super) fn history(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["<KEY>"])?;
    let events = db.read(|c| {
        let t = tickets::resolve(c, &p[0])?;
        ticket_history::list(c, &t.id)
    })?;
    if as_json {
        let v: Vec<Value> = events
            .iter()
            .map(|e| {
                json!({
                    "at": iso(e.at), "actor": e.actor, "field": e.field,
                    "old": e.old_text, "new": e.new_text,
                    "undo": e.undone_of.is_some(), "undone": e.undone,
                })
            })
            .collect();
        return json_text(&v);
    }
    if events.is_empty() {
        return Ok("No changes yet.".into());
    }
    Ok(events
        .iter()
        .map(|e| {
            let change = match (&e.old_text, &e.new_text) {
                (Some(o), Some(n)) => format!("{o} → {n}"),
                (None, Some(n)) => n.clone(),
                (Some(o), None) => format!("{o} → none"),
                (None, None) => String::new(),
            };
            format!("{}  {:<14} {:<12} {change}", iso(e.at), e.actor, e.field)
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `ntscli-task today`
pub(super) fn today(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    positional(&rest, &[])?;
    let date = services::local_today();
    db.write(&Actor::System, |w| today::rollover(w, &date))?;
    let v = db.read(|c| today::view(c, &date, now_ms()))?;
    if as_json {
        return json_text(&json!({
            "date": v.date,
            "focus": v.focus.iter().map(ticket_json).collect::<Vec<_>>(),
            "focus_max": v.focus_max,
            "planned_minutes": v.planned_minutes,
            "capacity_minutes": v.capacity_minutes,
            "in_progress": v.in_progress,
            "wip_limit": v.wip_limit,
            "due_soon": v.due.iter().map(ticket_json).collect::<Vec<_>>(),
            "overdue_count": v.overdue_count,
            "due_this_week_count": v.due_week_count,
            "suggestions": v.suggestions.iter().take(5).map(ticket_json).collect::<Vec<_>>(),
            "inbox_count": v.inbox_count,
        }));
    }
    let mut s = format!(
        "Today {} · {} of {} in progress · {} in Inbox\n\nFocus ({} of {}):\n{}",
        v.date,
        v.in_progress,
        v.wip_limit,
        v.inbox_count,
        v.focus.len(),
        v.focus_max,
        lines(&v.focus)
    );
    if !v.due.is_empty() {
        s.push_str(&format!("\n\nDue soon:\n{}", lines(&v.due)));
    }
    Ok(s)
}

/// `ntscli-task labels`
pub(super) fn labels(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["<PROJECT>"])?;
    let id = project_id(db, &p[0])?;
    let list = db.read(|c| labels::list_labels(c, Some(&id)))?;
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|l| json!({ "name": l.name, "color": l.color }))
            .collect();
        return json_text(&v);
    }
    if list.is_empty() {
        return Ok("No labels.".into());
    }
    Ok(list
        .iter()
        .map(|l| l.name.clone())
        .collect::<Vec<_>>()
        .join("\n"))
}
