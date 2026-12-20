//! Content-addressed file storage for attachments. Files are keyed by the
//! SHA-256 of their bytes, so the same image is never stored twice.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

pub trait BlobStore: Send + Sync {
    /// Stores the bytes and returns their lowercase hex SHA-256.
    fn put(&self, bytes: &[u8]) -> AppResult<String>;
    fn get(&self, sha256: &str) -> AppResult<Vec<u8>>;
    fn exists(&self, sha256: &str) -> AppResult<bool>;
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn check_sha(sha256: &str) -> AppResult<()> {
    let ok = sha256.len() == 64
        && sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("not a valid SHA-256 hash"))
    }
}

/// Files under `<root>/<first two hex chars>/<sha256>`.
pub struct LocalFsBlobStore {
    root: PathBuf,
}

impl LocalFsBlobStore {
    pub fn new(root: impl Into<PathBuf>) -> AppResult<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn path_for(&self, sha256: &str) -> PathBuf {
        self.root.join(&sha256[..2]).join(sha256)
    }
}

impl BlobStore for LocalFsBlobStore {
    fn put(&self, bytes: &[u8]) -> AppResult<String> {
        let sha = sha256_hex(bytes);
        let path = self.path_for(&sha);
        if path.exists() {
            return Ok(sha);
        }
        let dir = path
            .parent()
            .ok_or_else(|| AppError::Internal("attachment path has no parent".into()))?;
        fs::create_dir_all(dir)?;
        // Write to a temp file and rename, so a crash never leaves a partial
        // file under the final name.
        let tmp = dir.join(format!("{sha}.tmp"));
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &path)?;
        Ok(sha)
    }

    fn get(&self, sha256: &str) -> AppResult<Vec<u8>> {
        check_sha(sha256)?;
        let path = self.path_for(sha256);
        if !path.exists() {
            return Err(AppError::NotFound(format!("attachment {sha256}")));
        }
        Ok(fs::read(path)?)
    }

    fn exists(&self, sha256: &str) -> AppResult<bool> {
        check_sha(sha256)?;
        Ok(self.path_for(sha256).exists())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_get_exists_and_dedupe() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalFsBlobStore::new(dir.path().join("attachments")).unwrap();
        let sha = store.put(b"hello").unwrap();
        assert_eq!(
            sha,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert!(store.exists(&sha).unwrap());
        assert_eq!(store.get(&sha).unwrap(), b"hello");
        assert!(dir.path().join("attachments/2c").join(&sha).is_file());

        // Same bytes: same hash, still one file.
        assert_eq!(store.put(b"hello").unwrap(), sha);
        let files = fs::read_dir(dir.path().join("attachments/2c"))
            .unwrap()
            .count();
        assert_eq!(files, 1);
    }

    #[test]
    fn rejects_bad_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalFsBlobStore::new(dir.path()).unwrap();
        assert!(store.get("../../etc/passwd").is_err());
        assert!(store.exists("ABC").is_err());
        let missing = "0".repeat(64);
        assert!(!store.exists(&missing).unwrap());
        assert!(matches!(store.get(&missing), Err(AppError::NotFound(_))));
    }
}
