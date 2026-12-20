//! Sticky notes.

use super::*;

/// `ntscli-task notes`
pub(super) fn notes(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    positional(&rest, &[])?;
    let list = db.read(notes::list)?;
    if as_json {
        return json_text(&list.iter().map(note_json).collect::<Vec<_>>());
    }
    if list.is_empty() {
        return Ok("No notes.".into());
    }
    Ok(list.iter().map(note_line).collect::<Vec<_>>().join("\n"))
}

/// `ntscli-task note`
pub(super) fn note(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let as_json = ctx.as_json;
    let sub = if rest.is_empty() {
        String::new()
    } else {
        rest.remove(0)
    };
    let title = take_value(&mut rest, "--title")?;
    let text = take_value(&mut rest, "--text")?;
    let c = take_value(&mut rest, "--color")?;
    let pin = take_value(&mut rest, "--pin")?;
    let show = take_value(&mut rest, "--show")?;
    let checklist = take_flag(&mut rest, "--checklist");
    let kind = take_value(&mut rest, "--kind")?;
    let add_items = take_all(&mut rest, "--add-item")?;
    let checks = take_all(&mut rest, "--check")?;
    let unchecks = take_all(&mut rest, "--uncheck")?;
    let kind = match kind.as_deref() {
        None if checklist => Some(NoteKind::Checklist),
        None => None,
        Some(k) => Some(
            NoteKind::parse(&k.to_ascii_lowercase())
                .ok_or_else(|| AppError::validation("--kind is text or checklist"))?,
        ),
    };
    let note = match sub.as_str() {
        "show" => {
            let p = positional(&rest, &["<note>"])?;
            let n = db.read(|c| find_note(c, &p[0]))?;
            return if as_json {
                json_text(&note_json(&n))
            } else {
                Ok(note_text(&n))
            };
        }
        "add" => {
            let p = positional(&rest, &["\"<title>\""])?;
            db.write(actor, |w| {
                let n = notes::create(
                    w,
                    NewNote {
                        kind,
                        title: Some(p[0].clone()),
                        color: c.clone(),
                    },
                )?;
                let patch =
                    note_patch(&n, None, &text, &add_items, &checks, &unchecks, &pin, &show)?;
                notes::update(w, &n.id, patch)
            })?
        }
        "edit" => {
            let p = positional(&rest, &["<note>"])?;
            db.write(actor, |w| {
                let n = find_note(w.conn(), &p[0])?;
                let mut patch =
                    note_patch(&n, kind, &text, &add_items, &checks, &unchecks, &pin, &show)?;
                patch.title = title.clone();
                patch.color = c.clone();
                notes::update(w, &n.id, patch)
            })?
        }
        "archive" | "restore" => {
            let p = positional(&rest, &["<note>"])?;
            db.write(actor, |w| {
                let n = find_note(w.conn(), &p[0])?;
                if sub == "archive" {
                    notes::archive(w, &n.id)
                } else {
                    notes::restore(w, &n.id)
                }
            })?
        }
        "delete" | "rm" | "remove" => return Err(no_delete("notes")),
        _ => {
            return Err(AppError::validation(
                "Use ntscli-task note show, add, edit, archive or restore.",
            ));
        }
    };
    if as_json {
        return json_text(&note_json(&note));
    }
    Ok(note_text(&note))
}

/// A note by its short id (the first characters `notes` shows), full id or title.
pub(super) fn find_note(conn: &rusqlite::Connection, r: &str) -> AppResult<Note> {
    let r = r.trim();
    let all = notes::list(conn)?;
    if let Some(n) = all.iter().find(|n| n.id == r) {
        return Ok(n.clone());
    }
    let lower = r.to_ascii_lowercase();
    let by_id: Vec<&Note> = if r.len() >= 4 {
        all.iter()
            .filter(|n| n.id.to_ascii_lowercase().starts_with(&lower))
            .collect()
    } else {
        Vec::new()
    };
    let found: Vec<&Note> = if by_id.is_empty() {
        all.iter()
            .filter(|n| !r.is_empty() && n.title.eq_ignore_ascii_case(r))
            .collect()
    } else {
        by_id
    };
    match found.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(AppError::NotFound(format!("note {r}"))),
        _ => Err(AppError::validation(format!(
            "More than one note matches {r}. Use the id from ntscli-task notes."
        ))),
    }
}

pub(super) fn note_line(n: &Note) -> String {
    let mut flags = Vec::new();
    if n.archived_at.is_some() {
        flags.push("archived");
    } else if n.visible {
        flags.push("on desktop");
    }
    if n.pinned {
        flags.push("pinned");
    }
    let title = if n.title.is_empty() {
        "(no title)"
    } else {
        &n.title
    };
    let flags = if flags.is_empty() {
        String::new()
    } else {
        format!("  ({})", flags.join(", "))
    };
    format!("{}  {:<9} {title}{flags}", short(&n.id), n.kind.as_str())
}

pub(super) fn note_text(n: &Note) -> String {
    let mut s = note_line(n);
    match n.kind {
        NoteKind::Text if !n.body.trim().is_empty() => {
            s.push_str(&format!("\n\n{}", n.body.trim_end()));
        }
        NoteKind::Checklist if !n.items.is_empty() => {
            s.push_str(&format!("\n\n{}", checklist_lines(&n.items)));
        }
        _ => {}
    }
    s
}

pub(super) fn note_json(n: &Note) -> Value {
    json!({
        "id": n.id, "title": n.title, "kind": n.kind.as_str(), "body": n.body,
        "items": n.items, "color": n.color, "pinned": n.pinned,
        "on_desktop": n.visible, "archived": n.archived_at.is_some(),
        "updated_at": iso(n.updated_at),
    })
}

/// Body, items, pin and desktop changes to a note, from the flags.
#[allow(clippy::too_many_arguments)]
pub(super) fn note_patch(
    n: &Note,
    kind: Option<NoteKind>,
    text: &Option<String>,
    add_items: &[String],
    checks: &[String],
    unchecks: &[String],
    pin: &Option<String>,
    show: &Option<String>,
) -> AppResult<NotePatch> {
    let target = kind.unwrap_or(n.kind);
    let mut patch = NotePatch {
        kind: kind.filter(|k| *k != n.kind),
        pinned: pin
            .as_deref()
            .map(|v| parse_yes_no("--pin", v))
            .transpose()?,
        visible: show
            .as_deref()
            .map(|v| parse_yes_no("--show", v))
            .transpose()?,
        ..Default::default()
    };
    match target {
        NoteKind::Text => {
            if !add_items.is_empty() || !checks.is_empty() || !unchecks.is_empty() {
                return Err(AppError::validation(
                    "--add-item, --check and --uncheck are for checklist notes",
                ));
            }
            patch.body = text.clone();
        }
        NoteKind::Checklist => {
            let mut items = match text {
                Some(t) => t
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(|l| ChecklistItem {
                        text: l.to_string(),
                        done: false,
                    })
                    .collect(),
                None if target == n.kind => n.items.clone(),
                // Switching kind: the service turns lines into items first.
                None => Vec::new(),
            };
            let touched = text.is_some()
                || !add_items.is_empty()
                || !checks.is_empty()
                || !unchecks.is_empty();
            if touched {
                if text.is_none() && target != n.kind {
                    items = n
                        .body
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(|l| ChecklistItem {
                            text: l.to_string(),
                            done: false,
                        })
                        .collect();
                }
                items.extend(add_items.iter().map(|t| ChecklistItem {
                    text: t.trim().to_string(),
                    done: false,
                }));
                for i in numbers("--check", checks, items.len())? {
                    items[i].done = true;
                }
                for i in numbers("--uncheck", unchecks, items.len())? {
                    items[i].done = false;
                }
                patch.items = Some(items);
            }
        }
    }
    Ok(patch)
}
