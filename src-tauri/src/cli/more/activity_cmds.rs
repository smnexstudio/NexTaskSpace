//! History, capture, activity and undo.

use super::*;

/// `ntscli-task closed`
pub(super) fn closed(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let project = take_value(&mut rest, "--project")?;
    positional(&rest, &[])?;
    let pid = project.map(|k| project_id(db, &k)).transpose()?;
    let list = db.read(|c| history::list(c, pid.as_deref()))?;
    if as_json {
        return json_text(&list.iter().map(ticket_json).collect::<Vec<_>>());
    }
    Ok(lines(&list))
}

/// `ntscli-task close-week`
pub(super) fn close_week(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    positional(&rest, &[])?;
    let n = db.write(actor, history::close_now)?;
    Ok(format!("Moved {n} closed tasks to History"))
}

/// `ntscli-task reopen`
pub(super) fn reopen(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["<KEY>"])?;
    let t = db.write(actor, |w| {
        let t = tickets::resolve(w.conn(), &p[0])?;
        history::reopen(w, &t.id)
    })?;
    if as_json {
        return json_text(&ticket_json(&t));
    }
    Ok(format!("Reopened {} in {}", t.key, t.status.as_str()))
}

/// `ntscli-task capture`
pub(super) fn capture(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let as_json = ctx.as_json;
    let project = take_value(&mut rest, "--project")?;
    let p = positional(&rest, &["\"<text>\""])?;
    let pid = project.map(|k| project_id(db, &k)).transpose()?;
    let t = db.write(actor, |w| capture::capture(w, &p[0], pid.as_deref()))?;
    if as_json {
        return json_text(&ticket_json(&t));
    }
    Ok(format!("Captured {} {} in the Inbox", t.key, t.title))
}

/// `ntscli-task activity`
pub(super) fn activity(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let agents = take_flag(&mut rest, "--agents");
    let limit = take_value(&mut rest, "--limit")?;
    positional(&rest, &[])?;
    let limit = match limit {
        Some(n) => n
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=500).contains(n))
            .ok_or_else(|| AppError::validation("--limit is 1 to 500"))?,
        None => 20,
    };
    let list = db.read(|c| activity::recent(c, limit, agents))?;
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|a| {
                json!({
                    "id": a.id, "at": iso(a.ts), "actor": a.actor,
                    "summary": a.summary, "ticket": a.ticket_key,
                    "can_undo": a.can_undo, "undone": a.undone_at.is_some(),
                })
            })
            .collect();
        return json_text(&v);
    }
    if list.is_empty() {
        return Ok("No activity.".into());
    }
    Ok(list
        .iter()
        .map(|a| {
            let mark = if a.undone_at.is_some() {
                "  (undone)"
            } else if a.can_undo {
                "  (can undo)"
            } else {
                ""
            };
            format!(
                "{}  {:<14} {}{mark}\n    id {}",
                iso(a.ts),
                a.actor,
                a.summary,
                a.id
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `ntscli-task undo`
pub(super) fn undo(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let p = positional(&rest, &["<activity id>"])?;
    db.write(actor, |w| crate::services::undo::undo(w, &p[0]))?;
    Ok("Undone".into())
}
