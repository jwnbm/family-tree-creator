use std::{fs, path::Path};

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession},
    domain::{DomainCommand, PersonDraft, TreeDocument},
    infrastructure::sqlite_v2::SqliteDocumentRepository,
};
use rusqlite::Connection;

#[test]
fn existing_open_rejects_missing_and_unrecognized_files_without_modification() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing.sqlite");
    assert!(DocumentSession::open(SqliteDocumentRepository::new(), &missing).is_err());
    assert!(!missing.exists());
    for (name, bytes) in [("empty", &b""[..]), ("text", &b"not a database"[..])] {
        let path = directory.path().join(name);
        fs::write(&path, bytes).unwrap();
        assert!(DocumentSession::open(SqliteDocumentRepository::new(), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    for version in [0, 1, 2, 3, 99] {
        let path = directory.path().join(format!("unrelated-{version}.sqlite"));
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE unrelated(value TEXT); INSERT INTO unrelated VALUES ('preserve');",
            )
            .unwrap();
        connection
            .pragma_update(None, "user_version", version)
            .unwrap();
        drop(connection);
        let before = fs::read(&path).unwrap();
        assert!(DocumentSession::open(SqliteDocumentRepository::new(), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn real_session_open_and_failed_saves_preserve_document_path_and_dirty_state() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("project.sqlite");
    let repository = SqliteDocumentRepository::new();
    let mut document = TreeDocument::default();
    document
        .apply(DomainCommand::AddPerson(PersonDraft::named("Original")))
        .unwrap();
    repository.save(&path, &document).unwrap();
    let mut session = DocumentSession::open(repository, &path).unwrap();
    assert_eq!(session.document(), &document);
    assert_eq!(session.path(), Some(path.as_path()));
    assert!(!session.is_dirty());
    session
        .apply(DomainCommand::AddPerson(PersonDraft::named("Unsaved")))
        .unwrap();
    let edited = session.document().clone();
    let connection = Connection::open(&path).unwrap();
    connection.execute_batch("CREATE TRIGGER fail_save BEFORE INSERT ON persons BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").unwrap();
    drop(connection);
    assert!(session.save().is_err());
    assert!(session.is_dirty());
    assert_eq!(session.path(), Some(path.as_path()));
    assert_eq!(session.document(), &edited);
    let absent_parent = directory.path().join("absent").join("destination.sqlite");
    assert!(session.save_as(&absent_parent).is_err());
    assert!(session.is_dirty());
    assert_eq!(session.path(), Some(path.as_path()));
    assert_eq!(session.document(), &edited);
    assert_eq!(
        SqliteDocumentRepository::new().load(&path).unwrap(),
        document
    );
}

fn create_populated_v1(path: &Path) {
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(include_str!("../migrations/0001_initial.sql"))
        .unwrap();
    connection.execute_batch("
        PRAGMA user_version = 1;
        INSERT INTO project_metadata VALUES (1);
        INSERT INTO media VALUES ('00000000-0000-0000-0000-000000000001', 'portrait.png', 'image/png', X'007FFF');
        INSERT INTO persons (id, name, gender, memo, position_x, position_y, photo_id, birth_present, birth_qualifier, birth_precision, birth_start_year, birth_calendar)
            VALUES ('00000000-0000-0000-0000-000000000002', 'Parent', 'unknown', 'memo', 1.5, -2, '00000000-0000-0000-0000-000000000001', 1, 'exact', 'year', 1800, 'unspecified');
        INSERT INTO persons (id, name, gender, memo, position_x, position_y)
            VALUES ('00000000-0000-0000-0000-000000000003', 'Child', 'female', '', 3, 4);
        INSERT INTO unions (id, kind, ended_reason, note) VALUES ('00000000-0000-0000-0000-000000000004', 'marriage', '', 'union note');
        INSERT INTO union_participants VALUES ('00000000-0000-0000-0000-000000000004', '00000000-0000-0000-0000-000000000002');
        INSERT INTO union_participants VALUES ('00000000-0000-0000-0000-000000000004', '00000000-0000-0000-0000-000000000003');
        INSERT INTO parentages (id, parent_id, child_id, kind, note, union_id) VALUES ('00000000-0000-0000-0000-000000000005', '00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-000000000003', 'biological', 'parentage note', '00000000-0000-0000-0000-000000000004');
        INSERT INTO visual_groups VALUES ('00000000-0000-0000-0000-000000000006', 'Group', 12, 34, 56);
        INSERT INTO visual_group_members VALUES ('00000000-0000-0000-0000-000000000006', '00000000-0000-0000-0000-000000000003');
        INSERT INTO events (id, name, description, position_x, position_y, color_red, color_green, color_blue) VALUES ('00000000-0000-0000-0000-000000000007', 'Event', 'description', -5, 6, 1, 2, 3);
        INSERT INTO event_participations VALUES ('00000000-0000-0000-0000-000000000007', '00000000-0000-0000-0000-000000000003', 'line', 'event note');
    ").unwrap();
}

fn snapshots(connection: &Connection) -> Vec<(String, Vec<Vec<rusqlite::types::Value>>)> {
    [
        "project_metadata",
        "media",
        "persons",
        "unions",
        "union_participants",
        "parentages",
        "visual_groups",
        "visual_group_members",
        "events",
        "event_participations",
    ]
    .into_iter()
    .map(|table| {
        let mut columns = connection
            .prepare(&format!(
                "SELECT name FROM pragma_table_info('{table}') ORDER BY cid"
            ))
            .unwrap();
        let columns = columns
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let sql = format!("SELECT {} FROM {table} ORDER BY rowid", columns.join(", "));
        let values = query_values(connection, &sql);
        (sql, values)
    })
    .collect()
}

fn query_values(connection: &Connection, sql: &str) -> Vec<Vec<rusqlite::types::Value>> {
    let mut statement = connection.prepare(sql).unwrap();
    let count = statement.column_count();
    statement
        .query_map([], |row| (0..count).map(|index| row.get(index)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn populated_v1_upgrade_retains_a_valid_original_version_backup() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("original.sqlite");
    create_populated_v1(&path);
    let original = Connection::open(&path).unwrap();
    let snapshot = snapshots(&original);
    drop(original);
    let repository = SqliteDocumentRepository::new();
    let loaded = repository.load(&path).unwrap();
    let siblings: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|entry| *entry != path)
        .collect();
    assert_eq!(siblings.len(), 1, "exactly one pre-migration backup");
    let backup = Connection::open(&siblings[0]).unwrap();
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        backup
            .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert!(query_values(&backup, "PRAGMA foreign_key_check").is_empty());
    let upgraded = Connection::open(&path).unwrap();
    assert_eq!(
        upgraded
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        5
    );
    for (sql, values) in snapshot {
        assert_eq!(query_values(&backup, &sql), values);
        assert_eq!(query_values(&upgraded, &sql), values);
    }
    for person in loaded.persons.values() {
        assert_eq!(person.legacy_photo_scale, 1.0);
        assert_eq!(person.legacy_parent_edge_bend_percent, 50.0);
        assert_eq!(
            person.legacy_display_mode,
            family_tree_creator::domain::LegacyDisplayMode::NameOnly
        );
        assert_eq!(person.legacy_birth_date_raw, None);
        assert_eq!(person.legacy_death_date_raw, None);
    }
    assert_eq!(loaded.events.values().next().unwrap().legacy_date_raw, None);
    drop(backup);
    drop(upgraded);
    assert_eq!(repository.load(&path).unwrap(), loaded);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
}

#[test]
fn media_buffers_are_shared_across_document_clone_and_session_apply() {
    use family_tree_creator::domain::MediaDraft;
    let mut session = DocumentSession::new(SqliteDocumentRepository::new());
    session
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "large.png",
            "image/png",
            vec![42; 8 * 1024 * 1024],
        )))
        .unwrap();
    let snapshot = session.document().clone();
    let media = snapshot.media.values().next().unwrap();
    assert_eq!(std::sync::Arc::strong_count(&media.bytes), 2);
    assert!(std::sync::Arc::ptr_eq(
        &media.bytes,
        &session.document().media[&media.id].bytes
    ));
    assert_eq!(
        media.bytes.as_ptr(),
        session.document().media[&media.id].bytes.as_ptr(),
        "document clone must share the blob allocation"
    );
    session
        .apply(DomainCommand::AddPerson(PersonDraft::named(
            "Edit beside photo",
        )))
        .unwrap();
    assert_eq!(
        media.bytes.as_ptr(),
        session.document().media[&media.id].bytes.as_ptr()
    );
    assert!(session.is_dirty());
    assert_eq!(session.path(), None);
    let small = family_tree_creator::domain::Media {
        id: media.id,
        filename: "raw.bin".into(),
        mime_type: "application/octet-stream".into(),
        bytes: vec![0, 127, 255].into(),
    };
    let json = serde_json::to_value(&small).unwrap();
    assert_eq!(json["bytes"], serde_json::json!([0, 127, 255]));
    assert_eq!(
        serde_json::from_value::<family_tree_creator::domain::Media>(json).unwrap(),
        small
    );
}

#[test]
fn failed_migration_retains_original_bytes_and_identifies_recovery_backup() {
    use std::error::Error;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broken-upgrade.sqlite");
    create_populated_v1(&path);
    let connection = Connection::open(&path).unwrap();
    // Still a recognized v1 schema, but migration 2 cannot add this existing column.
    connection
        .execute_batch("ALTER TABLE persons ADD COLUMN legacy_display_mode TEXT;")
        .unwrap();
    let original = snapshots(&connection);
    drop(connection);
    let bytes = fs::read(&path).unwrap();
    let error = SqliteDocumentRepository::new().load(&path).unwrap_err();
    let backup_path = match &error {
        family_tree_creator::application::RepositoryError::Migration {
            path: source_path,
            backup_path,
            ..
        } => {
            assert_eq!(source_path, &path);
            backup_path
        }
        other => panic!("expected recovery context: {other:?}"),
    };
    assert!(error.source().is_some());
    assert!(
        error
            .to_string()
            .contains(&backup_path.display().to_string())
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let backup = Connection::open(backup_path).unwrap();
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        1
    );
    for (sql, values) in original {
        assert_eq!(query_values(&backup, &sql), values);
    }
    drop(backup);
    // Closed Windows handles permit recovery by renaming the retained backup immediately.
    fs::rename(backup_path, directory.path().join("recovered.sqlite")).unwrap();
}

#[test]
fn v2_upgrade_preserves_compatibility_values_and_adds_event_default() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("version2.sqlite");
    create_populated_v1(&path);
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(include_str!("../migrations/0002_legacy_compat.sql"))
        .unwrap();
    connection.execute_batch("PRAGMA user_version = 2; UPDATE persons SET legacy_display_mode = 'name_and_photo', legacy_photo_scale = 1.75, legacy_parent_edge_bend_percent = 23, legacy_death_date_raw = ' unknown death '; ").unwrap();
    let snapshot = snapshots(&connection);
    drop(connection);
    let session = DocumentSession::open(SqliteDocumentRepository::new(), &path).unwrap();
    assert!(!session.is_dirty());
    assert_eq!(session.path(), Some(path.as_path()));
    let upgraded = Connection::open(&path).unwrap();
    assert_eq!(
        upgraded
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        5
    );
    for (sql, values) in snapshot {
        assert_eq!(query_values(&upgraded, &sql), values);
    }
    assert_eq!(
        session
            .document()
            .events
            .values()
            .next()
            .unwrap()
            .legacy_date_raw,
        None
    );
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
}

#[test]
fn version_specific_markers_are_required_before_migration_and_files_remain_untouched() {
    for (version, mutation) in [
        (
            1,
            "ALTER TABLE persons RENAME COLUMN birth_calendar TO wrong_calendar",
        ),
        (1, "DROP TABLE event_participations"),
        (2, ""), // V1 must not be accepted merely because user_version claims v2.
        (3, ""),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("unrecognized.sqlite");
        create_populated_v1(&path);
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch(mutation).unwrap();
        connection
            .pragma_update(None, "user_version", version)
            .unwrap();
        drop(connection);
        let before = fs::read(&path).unwrap();
        for suffix in ["-wal", "-shm", "-journal"] {
            fs::write(format!("{}{suffix}", path.display()), b"untouched sidecar").unwrap();
        }
        assert!(DocumentSession::open(SqliteDocumentRepository::new(), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        for suffix in ["-wal", "-shm", "-journal"] {
            assert_eq!(
                fs::read(format!("{}{suffix}", path.display())).unwrap(),
                b"untouched sidecar"
            );
        }
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 4);
    }
}

#[test]
fn event_date_conflicts_cannot_enter_sqlite_through_save_or_sql() {
    use family_tree_creator::domain::{
        EventDraft,
        date::{Calendar, DatePrecision, DateQualifier, HistoricalDate},
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("dates.sqlite");
    let repository = SqliteDocumentRepository::new();
    let mut document = TreeDocument::default();
    let mut draft = EventDraft::named("Raw date");
    draft.legacy_date_raw = Some("unparsed".into());
    document.apply(DomainCommand::AddEvent(draft)).unwrap();
    repository.save(&path, &document).unwrap();
    let baseline = document.clone();
    document.events.values_mut().next().unwrap().occurred = Some(HistoricalDate {
        qualifier: DateQualifier::Exact,
        precision: DatePrecision::Year,
        start: None,
        end: None,
        calendar: Calendar::Unspecified,
    });
    assert!(repository.save(&path, &document).is_err());
    assert_eq!(repository.load(&path).unwrap(), baseline);
    let connection = Connection::open(&path).unwrap();
    assert!(connection.execute_batch("UPDATE events SET occurred_present = 1, occurred_qualifier = 'unknown', occurred_precision = 'unknown', occurred_calendar = 'unspecified'").is_err());
}
