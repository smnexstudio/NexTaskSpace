//! Attachments: uploads from the editor (raw bytes over IPC), files picked
//! from disk, saving a copy elsewhere, and the `nts://` protocol that serves
//! stored images to the webview.

use std::path::Path;

use tauri::http::{Request as HttpRequest, Response, StatusCode};
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager, Runtime, State};

use crate::error::{AppError, AppResult};
use crate::models::{Actor, Attachment};
use crate::services::detail::{self, NewAttachment};
use crate::services::tickets;
use crate::state::AppState;

/// Largest file accepted as an attachment.
pub const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;

/// Decodes `%XX` escapes; the frontend percent-encodes header values so
/// non-ASCII file names survive.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                #[allow(clippy::cast_possible_truncation)]
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn header(req: &Request<'_>, name: &str) -> Option<String> {
    req.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
}

/// Raster images open in the app. Everything else, SVG included (it can
/// carry script, for example from an imported workspace), is served as a
/// download; an `<img>` still shows an SVG.
pub fn shown_inline(mime: &str) -> bool {
    mime.starts_with("image/") && !mime.starts_with("image/svg")
}

/// MIME type from a file name, for files picked from disk.
pub fn mime_for(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" => "text/plain",
        "json" => "application/json",
        "csv" => "text/csv",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn store(
    state: &AppState,
    ticket_id: &str,
    filename: &str,
    mime: &str,
    bytes: &[u8],
    width: Option<i64>,
    height: Option<i64>,
) -> AppResult<Attachment> {
    if bytes.is_empty() {
        return Err(AppError::validation("The file is empty"));
    }
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(AppError::validation(format!(
            "Files over {} MB can't be attached",
            MAX_ATTACHMENT_BYTES / 1024 / 1024
        )));
    }
    // Check the ticket before writing the blob, so a bad id stores nothing.
    state.db.read(|c| tickets::get(c, ticket_id))?;
    let sha = state.blobs.put(bytes)?;
    let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    state.db.write(&Actor::Me, |w| {
        detail::add_attachment(
            w,
            NewAttachment {
                ticket_id,
                sha256: &sha,
                filename,
                mime,
                size,
                width,
                height,
            },
        )
    })
}

/// Raw upload. Body: the file bytes. Headers: `x-ticket-id`, `x-filename`,
/// `x-mime`, and optionally `x-width` / `x-height` for images.
#[tauri::command]
pub fn upload_attachment(
    state: State<'_, AppState>,
    request: Request<'_>,
) -> AppResult<Attachment> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::validation("Expected the file's bytes"));
    };
    let ticket_id =
        header(&request, "x-ticket-id").ok_or_else(|| AppError::validation("Missing task"))?;
    let filename = header(&request, "x-filename").unwrap_or_else(|| "file".into());
    let mime = header(&request, "x-mime").unwrap_or_else(|| mime_for(&filename).into());
    let dim = |k: &str| header(&request, k).and_then(|v| v.parse::<i64>().ok());
    store(
        &state,
        &ticket_id,
        &filename,
        &mime,
        bytes,
        dim("x-width"),
        dim("x-height"),
    )
}

/// Attaches a file chosen in the open dialog.
#[tauri::command]
pub fn attach_file(
    state: State<'_, AppState>,
    ticket_id: String,
    path: String,
) -> AppResult<Attachment> {
    let p = Path::new(&path);
    let meta = std::fs::metadata(p)?;
    if !meta.is_file() {
        return Err(AppError::validation("Choose a file, not a folder"));
    }
    if meta.len() > MAX_ATTACHMENT_BYTES as u64 {
        return Err(AppError::validation(format!(
            "Files over {} MB can't be attached",
            MAX_ATTACHMENT_BYTES / 1024 / 1024
        )));
    }
    let bytes = std::fs::read(p)?;
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    store(
        &state,
        &ticket_id,
        &name,
        mime_for(&name),
        &bytes,
        None,
        None,
    )
}

/// Writes a copy of an attachment to a path chosen in the save dialog.
#[tauri::command]
pub fn save_attachment(state: State<'_, AppState>, id: String, path: String) -> AppResult<()> {
    let a = state.db.read(|c| detail::get_attachment(c, &id))?;
    let bytes = state.blobs.get(&a.sha256)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

#[tauri::command]
pub fn delete_attachment(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state
        .db
        .write(&Actor::Me, |w| detail::delete_attachment(w, &id))
}

fn plain(status: StatusCode, msg: &str) -> Response<Vec<u8>> {
    let mut r = Response::new(msg.as_bytes().to_vec());
    *r.status_mut() = status;
    r
}

/// `nts://localhost/<sha256>` (on Windows `http://nts.localhost/<sha256>`):
/// serves a stored blob. Blobs are content-addressed, so responses never change.
pub fn serve<R: Runtime>(app: &AppHandle<R>, req: &HttpRequest<Vec<u8>>) -> Response<Vec<u8>> {
    let sha = req
        .uri()
        .path()
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("");
    let Some(state) = app.try_state::<AppState>() else {
        return plain(StatusCode::SERVICE_UNAVAILABLE, "starting");
    };
    let bytes = match state.blobs.get(sha) {
        Ok(b) => b,
        Err(AppError::NotFound(_) | AppError::Validation(_)) => {
            return plain(StatusCode::NOT_FOUND, "not found");
        }
        Err(e) => {
            log::warn!("serving blob {sha} failed: {e}");
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "error");
        }
    };
    let mime: String = state
        .db
        .read(|c| {
            Ok(c.query_row(
                "SELECT mime FROM attachments WHERE sha256 = ?1 ORDER BY deleted_at IS NOT NULL LIMIT 1",
                [sha],
                |r| r.get(0),
            )
            .ok())
        })
        .ok()
        .flatten()
        .unwrap_or_else(|| "application/octet-stream".into());
    let mut b = Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", mime.as_str())
        .header("Cache-Control", "public, max-age=31536000, immutable")
        .header("X-Content-Type-Options", "nosniff")
        .header(
            "Content-Security-Policy",
            "default-src 'none'; style-src 'unsafe-inline'",
        );
    if !shown_inline(&mime) {
        b = b.header("Content-Disposition", "attachment");
    }
    b.body(bytes)
        .unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR, "error"))
}

#[cfg(test)]
mod tests {

    #[test]
    fn only_raster_images_are_shown_inline() {
        assert!(super::shown_inline("image/png"));
        assert!(super::shown_inline("image/jpeg"));
        assert!(!super::shown_inline("image/svg+xml"));
        assert!(!super::shown_inline("application/pdf"));
        assert!(!super::shown_inline("text/html"));
    }
    use super::*;

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(percent_decode("caf%C3%A9%20menu.png"), "café menu.png");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
    }

    #[test]
    fn mime_from_extension() {
        assert_eq!(mime_for("Shot.PNG"), "image/png");
        assert_eq!(mime_for("notes"), "application/octet-stream");
    }
}
