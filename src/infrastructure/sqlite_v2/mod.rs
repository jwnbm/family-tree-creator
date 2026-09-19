mod backup;
mod date_columns;
mod legacy;
mod load;
mod media;
mod reconcile;
mod save;
mod schema;

use std::path::Path;

use rusqlite::Connection;

use crate::{
    application::{DocumentRepository, RepositoryError},
    domain::TreeDocument,
};

pub use legacy::{convert_legacy, ConversionReport};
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
        let connection = Connection::open(path).map_err(|source| RepositoryError::Open {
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

    /// Creates or upgrades the database schema at `path`.
    pub fn initialize(&self, path: &Path) -> Result<(), RepositoryError> {
        let mut connection = Self::open_connection(path)?;
        Self::migrate(&mut connection, path)
    }

    fn migrate(connection: &mut Connection, path: &Path) -> Result<(), RepositoryError> {
        schema::migrations()
            .to_latest(connection)
            .map_err(|source| RepositoryError::Schema {
                path: path.to_path_buf(),
                source,
            })
    }
}

impl DocumentRepository for SqliteDocumentRepository {
    fn load(&self, path: &Path) -> Result<TreeDocument, RepositoryError> {
        let mut connection = Self::open_connection(path)?;
        Self::migrate(&mut connection, path)?;
        load::load(&connection, path)
    }

    fn save(&self, path: &Path, document: &TreeDocument) -> Result<(), RepositoryError> {
        let mut connection = Self::open_connection(path)?;
        Self::migrate(&mut connection, path)?;
        save::save(&mut connection, path, document)
    }

    fn save_as(
        &self,
        source: Option<&Path>,
        destination: &Path,
        document: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        backup::save_as(self, source, destination, document)
    }
}
