//! A passphrase for an export. A protected export is a zip whose files are
//! encrypted with AES-256, the standard zip encryption that 7-Zip, WinZip and
//! similar tools open with the passphrase. (Windows' own "Extract all" can't.)
//!
//! The zip format turns the passphrase into a key with PBKDF2-SHA1 and only
//! 1000 rounds, so a short or common passphrase can be guessed by a program
//! that tries many. A long one, such as four unrelated words, is out of reach.

use zip::AesMode;
use zip::write::{FileOptions, SimpleFileOptions};

use crate::error::{AppError, AppResult};

/// The shortest passphrase accepted.
pub const MIN_PASSPHRASE: usize = 8;
/// The longest passphrase accepted.
pub const MAX_PASSPHRASE: usize = 200;

/// Checks a passphrase the person chose. An empty one means none.
pub fn check(pass: Option<&str>) -> AppResult<Option<&str>> {
    let Some(p) = pass.filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    let n = p.chars().count();
    if n < MIN_PASSPHRASE {
        return Err(AppError::validation(format!(
            "A passphrase needs at least {MIN_PASSPHRASE} characters"
        )));
    }
    if n > MAX_PASSPHRASE {
        return Err(AppError::validation(format!(
            "A passphrase can have at most {MAX_PASSPHRASE} characters"
        )));
    }
    Ok(Some(p))
}

/// File options that lock the file with `pass`, if there is one.
pub fn lock(options: SimpleFileOptions, pass: Option<&str>) -> FileOptions<'_, ()> {
    match pass {
        Some(p) => options.with_aes_encryption(AesMode::Aes256, p),
        None => options,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn passphrases_are_checked() {
        assert_eq!(check(None).unwrap(), None);
        assert_eq!(check(Some("")).unwrap(), None);
        assert!(check(Some("short")).is_err());
        assert_eq!(check(Some("long enough")).unwrap(), Some("long enough"));
        // Characters are counted, not bytes.
        assert_eq!(check(Some("ééééééée")).unwrap(), Some("ééééééée"));
        assert!(check(Some(&"x".repeat(201))).is_err());
    }
}
