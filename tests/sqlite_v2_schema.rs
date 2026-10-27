use std::error::Error;
use std::path::PathBuf;

use family_tree_creator::{
    application::RepositoryError, infrastructure::sqlite_v2::SqliteDocumentRepository,
};
use rusqlite::Connection;

#[test]
fn new_database_has_versioned_strict_schema_and_foreign_keys() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();

    repository.initialize(file.path()).unwrap();

    let connection = rusqlite::Connection::open(file.path()).unwrap();
    assert_eq!(
        connection
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        5
    );
    let strict: i64 = connection
        .query_row(
            "SELECT strict FROM pragma_table_list WHERE name = 'persons'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(strict, 1);
}

#[test]
fn migration_creates_the_complete_strict_relational_contract() {
    let file = tempfile::NamedTempFile::new().unwrap();
    SqliteDocumentRepository::new()
        .initialize(file.path())
        .unwrap();
    let connection = Connection::open(file.path()).unwrap();

    let expected_tables = [
        "project_metadata",
        "persons",
        "parentages",
        "unions",
        "union_participants",
        "visual_groups",
        "visual_group_members",
        "events",
        "event_participations",
        "media",
    ];
    for table in expected_tables {
        let strict: i64 = connection
            .query_row(
                "SELECT strict FROM pragma_table_list WHERE name = ?1",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(strict, 1, "{table} must be STRICT");
    }

    assert_table_columns(
        &connection,
        "project_metadata",
        &columns(&["singleton"], &[]),
    );
    assert_table_columns(
        &connection,
        "media",
        &columns(&["id", "filename", "mime_type", "data"], &[]),
    );
    assert_table_columns(
        &connection,
        "persons",
        &columns(
            &[
                "id",
                "name",
                "gender",
                "deceased",
                "alive_confirmed_year",
                "memo",
                "position_x",
                "position_y",
                "photo_id",
                "legacy_display_mode",
                "writing_mode",
                "legacy_photo_scale",
                "legacy_parent_edge_bend_percent",
                "legacy_birth_date_raw",
                "legacy_death_date_raw",
            ],
            &["birth", "death"],
        ),
    );
    assert_table_columns(
        &connection,
        "parentages",
        &columns(
            &[
                "id",
                "parent_id",
                "child_id",
                "kind",
                "custom_kind",
                "note",
                "union_id",
            ],
            &["valid_from", "valid_to"],
        ),
    );
    assert_table_columns(
        &connection,
        "unions",
        &columns(
            &["id", "kind", "custom_kind", "ended_reason", "note"],
            &["started", "ended"],
        ),
    );
    assert_table_columns(
        &connection,
        "union_participants",
        &columns(&["union_id", "person_id"], &[]),
    );
    assert_table_columns(
        &connection,
        "visual_groups",
        &columns(
            &["id", "name", "color_red", "color_green", "color_blue"],
            &[],
        ),
    );
    assert_table_columns(
        &connection,
        "visual_group_members",
        &columns(&["visual_group_id", "person_id"], &[]),
    );
    assert_table_columns(
        &connection,
        "events",
        &columns(
            &[
                "id",
                "name",
                "description",
                "legacy_date_raw",
                "position_x",
                "position_y",
                "color_red",
                "color_green",
                "color_blue",
            ],
            &["occurred"],
        ),
    );
    assert_table_columns(
        &connection,
        "event_participations",
        &columns(&["event_id", "person_id", "direction", "note"], &[]),
    );

    assert_fk_action(&connection, "persons", "photo_id", "media", "SET NULL");
    assert_fk_action(&connection, "parentages", "parent_id", "persons", "CASCADE");
    assert_fk_action(&connection, "parentages", "child_id", "persons", "CASCADE");
    assert_fk_action(&connection, "parentages", "union_id", "unions", "SET NULL");
    assert_fk_action(
        &connection,
        "union_participants",
        "union_id",
        "unions",
        "CASCADE",
    );
    assert_fk_action(
        &connection,
        "union_participants",
        "person_id",
        "persons",
        "CASCADE",
    );
    assert_fk_action(
        &connection,
        "visual_group_members",
        "visual_group_id",
        "visual_groups",
        "CASCADE",
    );
    assert_fk_action(
        &connection,
        "visual_group_members",
        "person_id",
        "persons",
        "CASCADE",
    );
    assert_fk_action(
        &connection,
        "event_participations",
        "event_id",
        "events",
        "CASCADE",
    );
    assert_fk_action(
        &connection,
        "event_participations",
        "person_id",
        "persons",
        "CASCADE",
    );

    assert_composite_primary_key(
        &connection,
        "union_participants",
        &["union_id", "person_id"],
    );
    assert_composite_primary_key(
        &connection,
        "visual_group_members",
        &["visual_group_id", "person_id"],
    );
    assert_composite_primary_key(
        &connection,
        "event_participations",
        &["event_id", "person_id"],
    );
    assert_index_columns(&connection, "idx_parentages_parent", &["parent_id"]);
    assert_index_columns(&connection, "idx_parentages_child", &["child_id"]);
    assert_index_columns(&connection, "idx_union_participants_person", &["person_id"]);
    assert_index_columns(
        &connection,
        "idx_visual_group_members_person",
        &["person_id"],
    );
    assert_index_columns(
        &connection,
        "idx_event_participations_person",
        &["person_id"],
    );
    let parentage_identity_unique: i64 = connection
        .query_row(
            "SELECT \"unique\" FROM pragma_index_list('parentages') WHERE name = 'ux_parentages_identity'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(parentage_identity_unique, 1);
    let parentage_identity_sql: String = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'index' AND name = 'ux_parentages_identity'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(
        parentage_identity_sql
            .contains("ON parentages(parent_id, child_id, kind, COALESCE(custom_kind, ''))")
    );
}

#[test]
fn every_date_prefix_enforces_canonical_lossless_states() {
    let file = tempfile::NamedTempFile::new().unwrap();
    SqliteDocumentRepository::new()
        .initialize(file.path())
        .unwrap();
    let connection = Connection::open(file.path()).unwrap();
    seed_date_owners(&connection);

    for (table, key_column, key_value, prefix) in date_owners() {
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_ok(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'unknown', precision = 'unknown', calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_ok(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'exact', precision = 'month', start_year = 1900, start_month = 2, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_err(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, precision = 'year', start_year = 1900, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_err(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'exact', start_year = 1900, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_err(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 0, qualifier = 'exact'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_err(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'exact', precision = 'year', start_year = 1900, end_year = 1901, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_ok(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'range', precision = 'month', start_year = 1900, end_year = 1901, end_month = 2, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_ok(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'range', precision = 'day', start_year = 1900, start_month = 2, end_year = 1901, end_month = 3, end_day = 4, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_err(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'range', precision = 'year', start_year = 1901, end_year = 1900, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_err(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'exact', precision = 'day', start_year = 1900, start_day = 3, calendar = 'unspecified'",
        );
        reset_date(&connection, table, key_column, key_value, prefix);
        assert_date_update_err(
            &connection,
            table,
            key_column,
            key_value,
            prefix,
            "present = 1, qualifier = 'exact', precision = 'day', start_year = 1900, start_month = 2, start_day = 30, calendar = 'proleptic_gregorian'",
        );
    }
}

#[test]
fn repository_errors_keep_database_and_corrupt_data_paths() {
    let path = PathBuf::from("C:/projects/history.sqlite");
    let database = RepositoryError::Database {
        path: path.clone(),
        operation: "prepare person query",
        source: rusqlite::Error::InvalidQuery,
    };
    assert!(database.to_string().contains("C:/projects/history.sqlite"));
    assert!(database.to_string().contains("prepare person query"));
    assert!(database.source().is_some());

    let corrupt = RepositoryError::CorruptData {
        path,
        table: "persons",
        row_key: "abc".to_owned(),
        detail: "invalid UUID".to_owned(),
    };
    assert!(corrupt.to_string().contains("C:/projects/history.sqlite"));
    assert!(corrupt.to_string().contains("persons row abc"));
}

fn assert_fk_action(connection: &Connection, table: &str, from: &str, target: &str, action: &str) {
    let found: i64 = connection
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM pragma_foreign_key_list('{table}') WHERE \"from\" = ?1 AND \"table\" = ?2 AND on_delete = ?3"
            ),
            [from, target, action],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        found, 1,
        "{table}.{from} must reference {target} ON DELETE {action}"
    );
}

fn columns(base: &[&str], date_prefixes: &[&str]) -> Vec<String> {
    let mut expected = base
        .iter()
        .map(|column| (*column).to_owned())
        .collect::<Vec<_>>();
    for prefix in date_prefixes {
        for suffix in [
            "present",
            "qualifier",
            "precision",
            "start_year",
            "start_month",
            "start_day",
            "end_year",
            "end_month",
            "end_day",
            "calendar",
        ] {
            expected.push(format!("{prefix}_{suffix}"));
        }
    }
    expected.sort();
    expected
}

fn assert_table_columns(connection: &Connection, table: &str, expected: &[String]) {
    let mut actual = connection
        .prepare(&format!(
            "SELECT name FROM pragma_table_info('{table}') ORDER BY cid"
        ))
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    actual.sort();
    assert_eq!(actual, expected, "{table} columns must match exactly");
}

fn assert_composite_primary_key(connection: &Connection, table: &str, columns: &[&str]) {
    let actual = connection
        .prepare(&format!(
            "SELECT name FROM pragma_table_info('{table}') WHERE pk > 0 ORDER BY pk"
        ))
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(actual, columns);
}

fn assert_index_columns(connection: &Connection, index: &str, columns: &[&str]) {
    let actual = connection
        .prepare(&format!(
            "SELECT name FROM pragma_index_info('{index}') ORDER BY seqno"
        ))
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(actual, columns, "{index} columns must be ordered");
}

fn date_owners() -> [(&'static str, &'static str, &'static str, &'static str); 7] {
    [
        ("persons", "id", "person-1", "birth"),
        ("persons", "id", "person-1", "death"),
        ("unions", "id", "union-1", "started"),
        ("unions", "id", "union-1", "ended"),
        ("parentages", "id", "parentage-1", "valid_from"),
        ("parentages", "id", "parentage-1", "valid_to"),
        ("events", "id", "event-1", "occurred"),
    ]
}

fn seed_date_owners(connection: &Connection) {
    connection
        .execute_batch(
            "
            INSERT INTO persons (id, name, gender, memo, position_x, position_y)
            VALUES ('person-1', 'One', 'unknown', '', 0, 0), ('person-2', 'Two', 'unknown', '', 0, 0);
            INSERT INTO unions (id, kind, custom_kind, ended_reason, note)
            VALUES ('union-1', 'marriage', NULL, '', '');
            INSERT INTO parentages (id, parent_id, child_id, kind, custom_kind, note, union_id)
            VALUES ('parentage-1', 'person-1', 'person-2', 'biological', NULL, '', 'union-1');
            INSERT INTO events (id, name, description, position_x, position_y, color_red, color_green, color_blue)
            VALUES ('event-1', 'Event', '', 0, 0, 0, 0, 0);
            ",
        )
        .unwrap();
}

fn reset_date(
    connection: &Connection,
    table: &str,
    key_column: &str,
    key_value: &str,
    prefix: &str,
) {
    connection
        .execute(
            &format!(
                "UPDATE {table} SET {prefix}_present = 0, {prefix}_qualifier = NULL, {prefix}_precision = NULL, {prefix}_start_year = NULL, {prefix}_start_month = NULL, {prefix}_start_day = NULL, {prefix}_end_year = NULL, {prefix}_end_month = NULL, {prefix}_end_day = NULL, {prefix}_calendar = NULL WHERE {key_column} = ?1"
            ),
            [key_value],
        )
        .unwrap();
}

fn assert_date_update_ok(
    connection: &Connection,
    table: &str,
    key_column: &str,
    key_value: &str,
    prefix: &str,
    values: &str,
) {
    let values = prefixed_date_assignments(prefix, values);
    connection
        .execute(
            &format!("UPDATE {table} SET {values} WHERE {key_column} = ?1"),
            [key_value],
        )
        .unwrap();
}

fn assert_date_update_err(
    connection: &Connection,
    table: &str,
    key_column: &str,
    key_value: &str,
    prefix: &str,
    values: &str,
) {
    let values = prefixed_date_assignments(prefix, values);
    assert!(
        connection
            .execute(
                &format!("UPDATE {table} SET {values} WHERE {key_column} = ?1"),
                [key_value],
            )
            .is_err()
    );
}

fn prefixed_date_assignments(prefix: &str, assignments: &str) -> String {
    assignments
        .split(", ")
        .map(|assignment| format!("{prefix}_{assignment}"))
        .collect::<Vec<_>>()
        .join(", ")
}
