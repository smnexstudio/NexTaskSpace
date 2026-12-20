//! The person's profile picture: a small image the app resized before
//! saving, kept in the settings table so backups carry it.

use rusqlite::Connection;
use serde_json::Value;

use crate::db::settings;
use crate::error::{AppError, AppResult};

pub const PICTURE_KEY: &str = "profile_picture";
/// The app saves a 128px image, a few KB; this leaves room and no more.
pub const MAX_PICTURE_CHARS: usize = 300_000;
const PREFIXES: [&str; 3] = [
    "data:image/png;base64,",
    "data:image/jpeg;base64,",
    "data:image/webp;base64,",
];

pub fn get(conn: &Connection) -> AppResult<Option<String>> {
    Ok(match settings::get_raw(conn, PICTURE_KEY)? {
        Some(Value::String(s)) if valid(&s) => Some(s),
        _ => None,
    })
}

fn valid(data_url: &str) -> bool {
    data_url.len() <= MAX_PICTURE_CHARS
        && PREFIXES.iter().any(|p| {
            data_url.strip_prefix(p).is_some_and(|b| {
                !b.is_empty()
                    && b.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
            })
        })
}

/// Saves the picture, or removes it with `None`.
pub fn set(conn: &Connection, data_url: Option<&str>, now: i64) -> AppResult<()> {
    match data_url {
        None => {
            conn.execute("DELETE FROM settings WHERE key = ?1", [PICTURE_KEY])?;
            Ok(())
        }
        Some(s) if valid(s) => settings::set_raw(conn, PICTURE_KEY, &Value::from(s), now),
        Some(s) if s.len() > MAX_PICTURE_CHARS => Err(AppError::Validation(
            "That picture is too large. Choose a smaller one.".into(),
        )),
        Some(_) => Err(AppError::Validation(
            "Choose a PNG, JPEG or WebP picture.".into(),
        )),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::models::Actor;

    #[test]
    fn a_picture_is_saved_checked_and_removed() {
        let db = Db::open_in_memory().unwrap();
        db.write(&Actor::Me, |w| {
            let c = w.conn();
            assert_eq!(get(c)?, None);
            set(c, Some("data:image/png;base64,iVBORw0KGgo="), 1)?;
            assert_eq!(
                get(c)?.as_deref(),
                Some("data:image/png;base64,iVBORw0KGgo=")
            );
            assert!(set(c, Some("data:text/html;base64,PGI+"), 2).is_err());
            assert!(set(c, Some("data:image/png;base64,<script>"), 2).is_err());
            let big = format!("data:image/png;base64,{}", "A".repeat(MAX_PICTURE_CHARS));
            assert!(set(c, Some(&big), 2).is_err());
            assert!(get(c)?.is_some());
            set(c, None, 3)?;
            assert_eq!(get(c)?, None);
            Ok(())
        })
        .unwrap();
    }
}
