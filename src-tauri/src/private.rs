//! Keeps the person's files to themselves. On Linux and macOS a new file or
//! folder follows the umask, which often lets other users on the computer read
//! it; these make the data folder, backups and the backup key owner-only. On
//! Windows the user's AppData folder already belongs to their account alone.

use std::path::Path;

/// Makes a folder readable and writable by its owner only (mode 700).
pub fn folder(path: &Path) {
    #[cfg(unix)]
    set_mode(path, 0o700);
    #[cfg(not(unix))]
    let _ = path;
}

/// Makes a file readable and writable by its owner only (mode 600).
pub fn file(path: &Path) {
    #[cfg(unix)]
    set_mode(path, 0o600);
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)) {
        log::warn!("could not restrict {}: {e}", path.display());
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn folders_and_files_become_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("k");
        std::fs::write(&file, b"x").unwrap();
        super::folder(dir.path());
        super::file(&file);
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(dir.path()), 0o700);
        assert_eq!(mode(&file), 0o600);
    }
}
