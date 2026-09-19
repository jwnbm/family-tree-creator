use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, backup::Backup};
use tempfile::{Builder, TempPath};

use crate::{
    application::{DocumentRepository, RepositoryError},
    domain::TreeDocument,
};

use super::{SqliteDocumentRepository, load, schema};

pub(crate) fn backup_database(source: &Path, destination: &Path) -> Result<(), RepositoryError> {
    let source_connection =
        Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(
            |source_error| RepositoryError::Open {
                path: source.to_path_buf(),
                source: source_error,
            },
        )?;
    let mut destination_connection = SqliteDocumentRepository::open_connection(destination)?;
    let backup =
        Backup::new(&source_connection, &mut destination_connection).map_err(|source_error| {
            database_error(destination, "initialize database backup", source_error)
        })?;
    backup
        .run_to_completion(64, Duration::from_millis(1), None)
        .map_err(|source_error| {
            database_error(destination, "copy database backup", source_error)
        })?;
    drop(backup);
    drop(destination_connection);
    drop(source_connection);
    Ok(())
}

pub(crate) fn save_as(
    repository: &SqliteDocumentRepository,
    source: Option<&Path>,
    destination: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    if source.is_some_and(|source| same_path(source, destination)) {
        return repository.save(destination, document);
    }

    let temporary = temporary_database(destination)?;
    let temporary_path = temporary.to_path_buf();
    let result = (|| {
        if let Some(source) = source {
            backup_database(source, &temporary_path)?;
        }
        repository.initialize(&temporary_path)?;
        repository.save(&temporary_path, document)?;
        validate_temporary_database(&temporary_path, document)?;
        replace_database(
            &temporary_path,
            destination,
            |from, to| std::fs::rename(from, to),
            |path| std::fs::remove_file(path),
        )
    })();
    drop(temporary);
    result
}

fn temporary_database(destination: &Path) -> Result<TempPath, RepositoryError> {
    let directory = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Builder::new()
        .prefix(".family-tree-save-as-")
        .suffix(".sqlite")
        .tempfile_in(directory)
        .map(|file| file.into_temp_path())
        .map_err(|source| RepositoryError::Io {
            path: directory.to_path_buf(),
            source,
        })
}

fn validate_temporary_database(
    path: &Path,
    expected: &TreeDocument,
) -> Result<(), RepositoryError> {
    let mut connection = SqliteDocumentRepository::open_connection(path)?;
    SqliteDocumentRepository::migrate(&mut connection, path)?;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|source| database_error(path, "read migration version", source))?;
    if version != schema::expected_user_version() {
        return Err(RepositoryError::CorruptData {
            path: path.to_path_buf(),
            table: "schema",
            row_key: "user_version".into(),
            detail: format!(
                "expected {}, found {version}",
                schema::expected_user_version()
            ),
        });
    }
    foreign_key_check(&connection, path)?;
    let loaded = load::load(&connection, path)?;
    drop(connection);
    if loaded != *expected {
        return Err(RepositoryError::CorruptData {
            path: path.to_path_buf(),
            table: "document",
            row_key: "save_as_validation".into(),
            detail: "temporary database did not round-trip the current document".into(),
        });
    }
    Ok(())
}

fn foreign_key_check(connection: &Connection, path: &Path) -> Result<(), RepositoryError> {
    let mut statement = connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(|source| database_error(path, "prepare foreign key check", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database_error(path, "run foreign key check", source))?;
    if let Some(row) = rows
        .next()
        .map_err(|source| database_error(path, "read foreign key check", source))?
    {
        let table: String = row
            .get(0)
            .map_err(|source| database_error(path, "read foreign key table", source))?;
        let rowid: i64 = row
            .get(1)
            .map_err(|source| database_error(path, "read foreign key rowid", source))?;
        let parent: String = row
            .get(2)
            .map_err(|source| database_error(path, "read foreign key parent", source))?;
        let fkid: i64 = row
            .get(3)
            .map_err(|source| database_error(path, "read foreign key id", source))?;
        return Err(RepositoryError::IntegrityCheck {
            path: path.to_path_buf(),
            detail: format!("table={table}, rowid={rowid}, parent={parent}, fkid={fkid}"),
        });
    }
    Ok(())
}

pub(crate) fn replace_database<F, G>(
    temporary: &Path,
    destination: &Path,
    mut rename: F,
    mut remove_file: G,
) -> Result<(), RepositoryError>
where
    F: FnMut(&Path, &Path) -> io::Result<()>,
    G: FnMut(&Path) -> io::Result<()>,
{
    if !destination.exists() {
        return rename(temporary, destination).map_err(|source| RepositoryError::Io {
            path: destination.to_path_buf(),
            source,
        });
    }
    let backup = unique_backup_path(destination)?;
    rename(destination, &backup).map_err(|source| RepositoryError::Io {
        path: destination.to_path_buf(),
        source,
    })?;
    if let Err(source) = rename(temporary, destination) {
        let restore = rename(&backup, destination);
        if let Err(restore_error) = restore {
            return Err(RepositoryError::Io {
                path: backup,
                source: io::Error::new(
                    restore_error.kind(),
                    format!("replacement failed: {source}; restoration failed: {restore_error}"),
                ),
            });
        }
        return Err(RepositoryError::Io {
            path: destination.to_path_buf(),
            source,
        });
    }
    // The destination is committed. Retaining a unique backup is recoverable, while returning
    // an error here would incorrectly report the completed save-as as failed.
    let _ = remove_file(&backup);
    Ok(())
}

fn unique_backup_path(destination: &Path) -> Result<PathBuf, RepositoryError> {
    let directory = destination.parent().unwrap_or_else(|| Path::new("."));
    let name = destination.file_name().ok_or_else(|| RepositoryError::Io {
        path: destination.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidInput, "destination has no file name"),
    })?;
    for _ in 0..16 {
        let candidate = directory.join(format!(
            ".{}.{}.backup",
            name.to_string_lossy(),
            uuid::Uuid::new_v4()
        ));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(RepositoryError::Io {
        path: destination.to_path_buf(),
        source: io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate unique backup path",
        ),
    })
}

fn same_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn database_error(
    path: &Path,
    operation: &'static str,
    source: rusqlite::Error,
) -> RepositoryError {
    RepositoryError::Database {
        path: path.to_path_buf(),
        operation,
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use super::replace_database;
    use tempfile::tempdir;

    #[test]
    fn failed_replacement_restores_the_existing_destination_byte_for_byte() {
        // Break caught: a failed second rename can otherwise discard the destination.
        let directory = tempdir().unwrap();
        let temporary = directory.path().join("temporary.sqlite");
        let destination = directory.path().join("destination.sqlite");
        let original = b"original destination bytes";
        fs::write(&temporary, b"new database bytes").unwrap();
        fs::write(&destination, original).unwrap();
        let mut calls = 0;

        let error = replace_database(
            &temporary,
            &destination,
            |from, to| {
                calls += 1;
                if calls == 2 {
                    return Err(io::Error::other("injected destination replacement failure"));
                }
                fs::rename(from, to)
            },
            |path| fs::remove_file(path),
        )
        .unwrap_err();

        assert!(matches!(
            error,
            crate::application::RepositoryError::Io { .. }
        ));
        assert_eq!(fs::read(&destination).unwrap(), original);
        assert_eq!(fs::read(&temporary).unwrap(), b"new database bytes");
    }

    #[test]
    fn cleanup_failure_after_committed_replacement_keeps_recoverable_backup_and_returns_ok() {
        // Break caught: an already committed replacement must not be reported as a failed save.
        let directory = tempdir().unwrap();
        let temporary = directory.path().join("temporary.sqlite");
        let destination = directory.path().join("destination.sqlite");
        let original = b"original destination bytes";
        let replacement = b"new database bytes";
        fs::write(&temporary, replacement).unwrap();
        fs::write(&destination, original).unwrap();

        replace_database(
            &temporary,
            &destination,
            |from, to| fs::rename(from, to),
            |_| Err(io::Error::other("injected backup cleanup failure")),
        )
        .unwrap();

        assert_eq!(fs::read(&destination).unwrap(), replacement);
        let backups = fs::read_dir(directory.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "backup")
            })
            .collect::<Vec<_>>();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0]).unwrap(), original);
    }
}
