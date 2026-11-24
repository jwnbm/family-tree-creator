use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::domain::TreeDocument;

/// Persistence boundary for the current, domain-native project format.
pub trait DocumentRepository {
    fn load(&self, path: &Path) -> Result<TreeDocument, RepositoryError>;
    /// Return `None` if loading would write to a project the user can still decline to open.
    fn preview_load(&self, path: &Path) -> Result<Option<TreeDocument>, RepositoryError> {
        self.load(path).map(Some)
    }
    fn save(&self, path: &Path, document: &TreeDocument) -> Result<(), RepositoryError>;
    fn save_as(
        &self,
        source: Option<&Path>,
        destination: &Path,
        document: &TreeDocument,
    ) -> Result<(), RepositoryError>;

    /// Single-writer repositories can use ordinary saves. Shared stores must compare the
    /// expected snapshot atomically when writing back to the current file.
    fn save_edits(
        &self,
        current: &Path,
        save_as: Option<&Path>,
        _expected: &TreeDocument,
        document: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        match save_as {
            Some(destination) => self.save_as(Some(current), destination, document),
            None => self.save(current, document),
        }
    }
}

/// An error at the persistence boundary, preserving the affected file and source context.
#[derive(Debug, Error)]
pub enum RepositoryError {
    #[error("project at {path} has changed since it was opened or saved")]
    SaveConflict { path: PathBuf },
    #[error("could not open SQLite project at {path}: {source}")]
    Open {
        path: PathBuf,
        #[source]
        source: rusqlite::Error,
    },
    #[error("could not migrate SQLite schema at {path}: {source}")]
    Schema {
        path: PathBuf,
        #[source]
        source: rusqlite_migration::Error,
    },
    #[error(
        "could not migrate SQLite project at {path}; original backup retained at {backup_path}: {source}"
    )]
    Migration {
        path: PathBuf,
        backup_path: PathBuf,
        #[source]
        source: Box<rusqlite_migration::Error>,
    },
    #[error("SQLite {operation} failed at {path}: {source}")]
    Database {
        path: PathBuf,
        operation: &'static str,
        #[source]
        source: rusqlite::Error,
    },
    #[error("corrupt {table} row {row_key} in {path}: {detail}")]
    CorruptData {
        path: PathBuf,
        table: &'static str,
        row_key: String,
        detail: String,
    },
    #[error("foreign-key integrity check failed at {path}: {detail}")]
    IntegrityCheck { path: PathBuf, detail: String },
    #[error("I/O failed at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid project path {path}: {detail}")]
    InvalidPath { path: PathBuf, detail: &'static str },
    #[error(
        "legacy conversion source {source_path} and destination {destination} refer to the same file"
    )]
    SourceDestinationSame {
        source_path: PathBuf,
        destination: PathBuf,
    },
    #[error("could not decode imported image at {path}: {source}")]
    Image {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },
    #[error("imported media has no valid UTF-8 file name at {path}")]
    InvalidMediaFilename { path: PathBuf },
    #[error("unsupported imported image format at {path}: {format}")]
    UnsupportedImageFormat { path: PathBuf, format: String },
}
