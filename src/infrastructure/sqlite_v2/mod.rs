mod backup;
mod date_columns;
mod legacy;
mod load;
mod media;
mod reconcile;
mod save;
mod schema;

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::{
    application::{DocumentRepository, RepositoryError},
    domain::TreeDocument,
};

pub(crate) use legacy::same_path;
pub use legacy::{ConversionReport, convert_legacy, is_legacy};
pub use media::import_media;

/// SQLite implementation of the document repository port.
#[derive(Debug, Default)]
pub struct SqliteDocumentRepository;

impl SqliteDocumentRepository {
    pub fn new() -> Self {
        Self
    }

    /// Opens a connection configured for the v2 persistence contract.
    fn open_connection(path: &Path) -> Result<Connection, RepositoryError> {
        Self::connect(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )
    }

    fn connect(path: &Path, flags: OpenFlags) -> Result<Connection, RepositoryError> {
        let connection =
            Connection::open_with_flags(path, flags).map_err(|source| RepositoryError::Open {
                path: path.to_path_buf(),
                source,
            })?;
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .map_err(|source| RepositoryError::Open {
                path: path.to_path_buf(),
                source,
            })?;
        Ok(connection)
    }

    fn open_existing(path: &Path) -> Result<Connection, RepositoryError> {
        Self::probe_version(path)?;
        let connection = Self::connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        schema::recognize(&connection, path)?;
        Ok(connection)
    }

    fn probe_version(path: &Path) -> Result<i64, RepositoryError> {
        // Immutable probing cannot create a file or recover an unrelated database's journal.
        let uri = legacy::immutable_read_uri(path)?;
        let probe = Self::connect(
            Path::new(&uri),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )
        .map_err(|error| match error {
            RepositoryError::Open { source, .. } => RepositoryError::Open {
                path: path.to_path_buf(),
                source,
            },
            other => other,
        })?;
        schema::recognize(&probe, path)
    }

    fn open_for_write(path: &Path) -> Result<Connection, RepositoryError> {
        match std::fs::metadata(path) {
            Ok(metadata) if metadata.len() > 0 => Self::open_existing(path),
            Ok(_) => Self::open_connection(path),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                Self::open_connection(path)
            }
            Err(source) => Err(RepositoryError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Creates or upgrades the database schema at `path`.
    pub fn initialize(&self, path: &Path) -> Result<(), RepositoryError> {
        let mut connection = Self::open_for_write(path)?;
        Self::migrate(&mut connection, path)
    }

    fn migrate(connection: &mut Connection, path: &Path) -> Result<(), RepositoryError> {
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|source| save::database(path, "read schema version", source))?;
        let backup_path = if version > 0 && version < schema::expected_user_version() {
            schema::recognize(connection, path)?;
            Some(backup::before_migration(connection, path, version)?)
        } else {
            None
        };
        schema::migrations()
            .to_latest(connection)
            .map_err(|source| match backup_path {
                Some(backup_path) => RepositoryError::Migration {
                    path: path.to_path_buf(),
                    backup_path,
                    source: Box::new(source),
                },
                None => RepositoryError::Schema {
                    path: path.to_path_buf(),
                    source,
                },
            })
    }
}

impl DocumentRepository for SqliteDocumentRepository {
    fn preview_load(&self, path: &Path) -> Result<Option<TreeDocument>, RepositoryError> {
        if Self::probe_version(path)? < schema::expected_user_version() {
            return Ok(None);
        }
        let mut connection = Self::connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        schema::recognize(&connection, path)?;
        load::snapshot(&mut connection, path).map(Some)
    }

    fn load(&self, path: &Path) -> Result<TreeDocument, RepositoryError> {
        let mut connection = Self::open_existing(path)?;
        Self::migrate(&mut connection, path)?;
        load::snapshot(&mut connection, path)
    }

    fn save(&self, path: &Path, document: &TreeDocument) -> Result<(), RepositoryError> {
        let mut connection = Self::open_for_write(path)?;
        Self::migrate(&mut connection, path)?;
        save::save(&mut connection, path, document, None)
    }

    fn save_edits(
        &self,
        current: &Path,
        save_as: Option<&Path>,
        expected: &TreeDocument,
        document: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        if let Some(destination) = save_as
            && !legacy::same_path(current, destination)
        {
            return backup::save_copy(self, Some(current), destination, document);
        }
        let mut connection = Self::open_existing(current)?;
        save::save(&mut connection, current, document, Some(expected))
    }

    fn save_as(
        &self,
        source: Option<&Path>,
        destination: &Path,
        document: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        match source {
            Some(current) if legacy::same_path(current, destination) => {
                self.save(current, document)
            }
            _ => backup::save_copy(self, source, destination, document),
        }
    }
}
