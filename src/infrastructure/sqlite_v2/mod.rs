mod schema;

use std::path::Path;

use rusqlite::Connection;

use crate::application::RepositoryError;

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
        schema::migrations()
            .to_latest(&mut connection)
            .map_err(|source| RepositoryError::Schema {
                path: path.to_path_buf(),
                source,
            })
    }
}
