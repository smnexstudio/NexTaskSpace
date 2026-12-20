//! Attachments, backups, exports and settings.

use super::*;

/// `ntscli-task attach`
pub(super) fn attach(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let p = positional(&rest, &["<KEY>", "<file>"])?;
    let path = PathBuf::from(&p[1]);
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::validation("That is not a file name"))?
        .to_string();
    let meta =
        std::fs::metadata(&path).map_err(|_| AppError::NotFound(format!("file {}", p[1])))?;
    let max = crate::commands::files::MAX_ATTACHMENT_BYTES;
    if !meta.is_file() {
        return Err(AppError::validation(format!("{} is not a file", p[1])));
    }
    if usize::try_from(meta.len()).unwrap_or(usize::MAX) > max {
        return Err(AppError::validation(format!(
            "Files over {} MB can't be attached",
            max / 1024 / 1024
        )));
    }
    let bytes = std::fs::read(&path)?;
    if bytes.is_empty() {
        return Err(AppError::validation("The file is empty"));
    }
    let t = db.read(|c| tickets::resolve(c, &p[0]))?;
    let store = blobs(ctx)?;
    let sha = store.put(&bytes)?;
    let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    let mime = crate::commands::files::mime_for(&filename);
    let a = db.write(actor, |w| {
        detail::add_attachment(
            w,
            NewAttachment {
                ticket_id: &t.id,
                sha256: &sha,
                filename: &filename,
                mime,
                size,
                width: None,
                height: None,
            },
        )
    })?;
    Ok(format!("Attached {} to {}", a.filename, t.key))
}

/// `ntscli-task backup`
pub(super) fn backup(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    positional(&rest, &[])?;
    let dir = backup::backup_dir(db, data_dir(ctx)?)?;
    let include = db.read(settings::load)?.backup_include_attachments;
    let info = backup::create(db, &blobs(ctx)?, &dir, BackupKind::Manual, include)?;
    if as_json {
        return json_text(&json!({ "path": info.path, "size": info.size }));
    }
    Ok(format!("Backed up to {}", info.path))
}

/// `ntscli-task backups`
pub(super) fn backups(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    positional(&rest, &[])?;
    let dir = backup::backup_dir(db, data_dir(ctx)?)?;
    let list = backup::list(&dir)?;
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|b| {
                json!({
                    "path": b.path, "size": b.size, "created_at": iso(b.manifest.created_at),
                    "tickets": b.manifest.tickets, "projects": b.manifest.projects,
                })
            })
            .collect();
        return json_text(&v);
    }
    if list.is_empty() {
        return Ok(format!("No backups in {}", dir.display()));
    }
    Ok(list
        .iter()
        .map(|b| {
            format!(
                "{}  {} tasks  {}",
                iso(b.manifest.created_at),
                b.manifest.tickets,
                b.path
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `ntscli-task export`
pub(super) fn export(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let format = take_value(&mut rest, "--format")?;
    let project = take_value(&mut rest, "--project")?;
    let status = take_value(&mut rest, "--status")?;
    let descriptions = take_flag(&mut rest, "--descriptions");
    let comments = take_flag(&mut rest, "--comments");
    let with_history = take_flag(&mut rest, "--history");
    let images = take_flag(&mut rest, "--images");
    let p = positional(&rest, &["<file>"])?;
    let path = PathBuf::from(&p[0]);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let format = match format.as_deref().map(str::to_ascii_lowercase).as_deref() {
        Some("json") => ExportFormat::Json,
        Some("csv") => ExportFormat::Csv,
        Some("markdown" | "md") => ExportFormat::Markdown,
        Some(other) => {
            return Err(AppError::validation(format!(
                "Unknown format {other}. Use json, csv or markdown."
            )));
        }
        None => match ext.as_str() {
            "csv" => ExportFormat::Csv,
            "md" | "zip" => ExportFormat::Markdown,
            _ => ExportFormat::Json,
        },
    };
    let status = match status.as_deref().map(str::to_ascii_lowercase).as_deref() {
        None | Some("any") => ExportStatus::Any,
        Some("open") => ExportStatus::Open,
        Some("done") => ExportStatus::Done,
        Some("cancelled") => ExportStatus::Cancelled,
        Some(other) => {
            return Err(AppError::validation(format!(
                "Unknown --status {other}. Use any, open, done or cancelled."
            )));
        }
    };
    let options = ExportOptions {
        format,
        project_id: project.map(|k| project_id(db, &k)).transpose()?,
        descriptions,
        comments,
        history: with_history,
        images,
        status,
        date_field: ExportDateField::All,
        from: None,
        to: None,
        passphrase: None,
    };
    let want = options.extension();
    if ext != want {
        return Err(AppError::validation(format!(
            "This export is a .{want} file. Name it something.{want}."
        )));
    }
    let store: Box<dyn BlobStore> = if images {
        Box::new(blobs(ctx)?)
    } else {
        Box::new(NoBlobs)
    };
    let n = export::export(db, &*store, &options, &path)?;
    Ok(format!("Exported {n} tasks to {}", path.display()))
}

/// `ntscli-task export-workspace`
pub(super) fn export_workspace(ctx: &Ctx<'_>, rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let as_json = ctx.as_json;
    let p = positional(&rest, &["<file.json>"])?;
    let r = transfer::export_workspace(db, &blobs(ctx)?, Path::new(&p[0]))?;
    if as_json {
        return json_text(&r);
    }
    let mut s = format!("Exported {} tasks to {}", r.tickets, r.path);
    if let Some(i) = &r.images_path {
        s.push_str(&format!("\nImages: {i}"));
    }
    Ok(s)
}

/// `ntscli-task settings`
pub(super) fn settings(ctx: &Ctx<'_>, mut rest: Vec<String>) -> AppResult<String> {
    let db: &Db = ctx.db;
    let actor = &ctx.actor;
    let as_json = ctx.as_json;
    let sub = if rest.is_empty() {
        String::new()
    } else {
        rest.remove(0)
    };
    match sub.as_str() {
        "" => {
            let s = db.read(settings::load)?;
            let v = serde_json::to_value(&s)?;
            if as_json {
                return json_text(&v);
            }
            let Value::Object(m) = v else {
                return Ok(String::new());
            };
            Ok(m.iter()
                .map(|(k, v)| format!("{k} = {v}"))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "set" => {
            let p = positional(&rest, &["<key>", "<value>"])?;
            let key = p[0].trim().replace('-', "_");
            let current = serde_json::to_value(db.read(settings::load)?)?;
            if current.get(&key).is_none() {
                return Err(AppError::validation(format!(
                    "Unknown setting {key}. See ntscli-task settings."
                )));
            }
            if APP_ONLY_SETTINGS.contains(&key.as_str()) {
                return Err(AppError::validation(
                    "Change shortcuts in the app, in Settings › Keyboard shortcuts.",
                ));
            }
            let value: Value =
                serde_json::from_str(&p[1]).unwrap_or_else(|_| Value::String(p[1].clone()));
            let mut m = Map::new();
            m.insert(key.clone(), value);
            let patch: SettingsPatch = serde_json::from_value(Value::Object(m))
                .map_err(|e| AppError::validation(format!("Bad value for {key}: {e}")))?;
            let s = db.write(actor, |w| settings::update(w, patch))?;
            let now = serde_json::to_value(&s)?;
            Ok(format!(
                "{key} = {}",
                now.get(&key).cloned().unwrap_or(Value::Null)
            ))
        }
        _ => Err(AppError::validation(
            "Use ntscli-task settings, or ntscli-task settings set <key> <value>.",
        )),
    }
}
