//! Process-wide state managed by Tauri.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::blob::{BlobStore, LocalFsBlobStore};
use crate::db::Db;
use crate::error::AppResult;
use crate::sync::SyncService;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    pub db_file: PathBuf,
    pub attachments_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: &Path, log_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            log_dir: log_dir.to_path_buf(),
            db_file: data_dir.join("nextaskspace.db"),
            attachments_dir: data_dir.join("attachments"),
        }
    }
}

pub struct AppState {
    pub paths: AppPaths,
    pub db: Arc<Db>,
    pub blobs: Arc<dyn BlobStore>,
    pub sync: Arc<SyncService>,
}

impl AppState {
    /// Creates the data folder and opens and migrates the database.
    pub fn init(paths: AppPaths) -> AppResult<Self> {
        std::fs::create_dir_all(&paths.data_dir)?;
        crate::private::folder(&paths.data_dir);
        let db = Arc::new(Db::open(&paths.db_file)?);
        let blobs: Arc<dyn BlobStore> = Arc::new(LocalFsBlobStore::new(&paths.attachments_dir)?);
        let sync = SyncService::new(Arc::clone(&db), Arc::clone(&blobs), paths.data_dir.clone());
        log::info!(
            "data dir {}, schema v{}, sync {}",
            paths.data_dir.display(),
            db.schema_version()?,
            if sync.is_enabled() { "on" } else { "off" }
        );
        Ok(Self {
            paths,
            db,
            blobs,
            sync,
        })
    }
}
