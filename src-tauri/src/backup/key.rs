//! The backup key. Backups are encrypted (AES-256, per zip entry) with a random
//! 256-bit key that is made on the first backup and kept in `backup.key` in the
//! data folder, readable by the owner only. Nobody types a passphrase.
//!
//! This protects a backup file that leaves the computer (a cloud folder, a USB
//! stick, an email) without the key. It does not protect against someone who
//! can read the whole data folder, since the key is there too. To restore on
//! another computer, the person needs the key, which Settings shows and copies.
//!
//! The key is 64 lowercase hex digits. It is also the password of the zip
//! entries, so any zip tool that reads AES-256 can open a backup with it.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::error::{AppError, AppResult};

/// The file in the data folder that holds the key.
pub const KEY_FILE: &str = "backup.key";

/// Hex digits in a key.
const LEN: usize = 64;

/// Reads a key the person typed or pasted: spaces and dashes are ignored,
/// capitals allowed. Returns the plain 64 lowercase hex digits.
pub fn normalize(input: &str) -> Option<String> {
    let k: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    (k.len() == LEN && k.bytes().all(|b| b.is_ascii_hexdigit())).then_some(k)
}

/// The key as shown to the person: eight groups of eight digits.
pub fn display(key: &str) -> String {
    key.as_bytes()
        .chunks(8)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// The key in `file`, if there is one.
pub fn load(file: &Path) -> AppResult<Option<String>> {
    match fs::read_to_string(file) {
        Ok(text) => normalize(&text).map(Some).ok_or_else(|| {
            AppError::validation(format!(
                "{} is damaged. Put the backup key back, or delete the file to start a new key (older backups then need the old key).",
                file.display()
            ))
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The key in `file`, made first if there is none.
pub fn load_or_create(file: &Path) -> AppResult<String> {
    if let Some(k) = load(file)? {
        return Ok(k);
    }
    let mut bytes = [0u8; LEN / 2];
    getrandom::fill(&mut bytes).map_err(|e| AppError::Internal(e.to_string()))?;
    let key = hex::encode(bytes);
    write_new(file, &key)?;
    log::info!("made a new backup key");
    Ok(key)
}

/// Keeps `key` as this computer's key if it has none yet, so backups made
/// after restoring on a new computer use the same key as the one restored.
pub fn adopt_if_missing(file: &Path, key: &str) -> AppResult<()> {
    if load(file)?.is_none() {
        write_new(file, key)?;
    }
    Ok(())
}

fn write_new(file: &Path, key: &str) -> AppResult<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)?;
    crate::private::file(file);
    f.write_all(key.as_bytes())?;
    f.write_all(b"\n")?;
    f.sync_all()?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_key_once_and_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(KEY_FILE);
        assert_eq!(load(&file).unwrap(), None);
        let a = load_or_create(&file).unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(load_or_create(&file).unwrap(), a);
        let other = dir.path().join("other.key");
        assert_ne!(load_or_create(&other).unwrap(), a, "keys are random");
    }

    #[test]
    fn reads_what_a_person_pastes() {
        let key = "0123456789abcdef".repeat(4);
        assert_eq!(normalize(&key).as_deref(), Some(key.as_str()));
        assert_eq!(normalize(&display(&key)).as_deref(), Some(key.as_str()));
        assert_eq!(
            normalize(&format!("  {}\n", display(&key).to_uppercase())).as_deref(),
            Some(key.as_str())
        );
        assert_eq!(normalize("abc"), None);
        assert_eq!(normalize(&"g".repeat(64)), None);
        assert_eq!(display(&key).len(), 64 + 7);
    }

    #[test]
    fn a_damaged_key_file_is_reported_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(KEY_FILE);
        std::fs::write(&file, "not a key").unwrap();
        assert!(load_or_create(&file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "not a key");
    }

    #[test]
    fn a_restored_key_is_adopted_only_when_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(KEY_FILE);
        let first = "a".repeat(64);
        adopt_if_missing(&file, &first).unwrap();
        assert_eq!(load(&file).unwrap().as_deref(), Some(first.as_str()));
        adopt_if_missing(&file, &"b".repeat(64)).unwrap();
        assert_eq!(load(&file).unwrap().as_deref(), Some(first.as_str()));
    }
}
