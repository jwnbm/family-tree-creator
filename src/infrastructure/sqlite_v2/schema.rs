use rusqlite_migration::{M, Migrations};

pub(super) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("../../../migrations/0001_initial.sql")).foreign_key_check(),
        M::up(include_str!("../../../migrations/0002_legacy_compat.sql")).foreign_key_check(),
        M::up(include_str!(
            "../../../migrations/0003_event_legacy_date.sql"
        ))
        .foreign_key_check(),
        M::up(include_str!(
            "../../../migrations/0004_alive_confirmed_year.sql"
        ))
        .foreign_key_check(),
        M::up(include_str!(
            "../../../migrations/0005_person_writing_mode.sql"
        ))
        .foreign_key_check(),
    ])
}

pub(super) const fn expected_user_version() -> i64 {
    5
}

/// Recognize a project before any write-capable connection or migration is used.
pub(super) fn recognize(
    connection: &rusqlite::Connection,
    path: &std::path::Path,
) -> Result<i64, crate::application::RepositoryError> {
    use super::save::database;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|source| database(path, "read schema version", source))?;
    if !(1..=expected_user_version()).contains(&version) {
        return Err(crate::application::RepositoryError::InvalidPath {
            path: path.to_path_buf(),
            detail: "unrecognized or unsupported SQLite project schema",
        });
    }
    for query in [
        "SELECT singleton FROM project_metadata LIMIT 0",
        "SELECT id, filename, mime_type, data FROM media LIMIT 0",
        "SELECT id, name, gender, birth_present, death_present, deceased, memo, position_x, position_y, photo_id FROM persons LIMIT 0",
        "SELECT id, parent_id, child_id, kind, custom_kind, valid_from_present, valid_to_present, note, union_id FROM parentages LIMIT 0",
        "SELECT id, kind, custom_kind, started_present, ended_present, ended_reason, note FROM unions LIMIT 0",
        "SELECT union_id, person_id FROM union_participants LIMIT 0",
        "SELECT id, name, color_red, color_green, color_blue FROM visual_groups LIMIT 0",
        "SELECT visual_group_id, person_id FROM visual_group_members LIMIT 0",
        "SELECT id, name, occurred_present, description, position_x, position_y, color_red, color_green, color_blue FROM events LIMIT 0",
        "SELECT event_id, person_id, direction, note FROM event_participations LIMIT 0",
    ] {
        connection
            .prepare(query)
            .map_err(|source| database(path, "recognize project schema", source))?;
    }
    // All inline date components are required, even for an empty older project.
    for (table, prefixes) in [
        ("persons", &["birth", "death"][..]),
        ("parentages", &["valid_from", "valid_to"][..]),
        ("unions", &["started", "ended"][..]),
        ("events", &["occurred"][..]),
    ] {
        for prefix in prefixes {
            let columns = [
                "qualifier",
                "precision",
                "start_year",
                "start_month",
                "start_day",
                "end_year",
                "end_month",
                "end_day",
                "calendar",
            ]
            .map(|suffix| format!("{prefix}_{suffix}"))
            .join(", ");
            connection
                .prepare(&format!("SELECT {columns} FROM {table} LIMIT 0"))
                .map_err(|source| database(path, "recognize project dates", source))?;
        }
    }
    if version >= 2 {
        connection.prepare("SELECT legacy_display_mode, legacy_photo_scale, legacy_parent_edge_bend_percent, legacy_birth_date_raw, legacy_death_date_raw FROM persons LIMIT 0")
            .map_err(|source| database(path, "recognize compatibility schema", source))?;
    }
    if version >= 3 {
        connection
            .prepare("SELECT legacy_date_raw FROM events LIMIT 0")
            .map_err(|source| database(path, "recognize event compatibility schema", source))?;
    }
    if version >= 4 {
        connection
            .prepare("SELECT alive_confirmed_year FROM persons LIMIT 0")
            .map_err(|source| database(path, "recognize timeline schema", source))?;
    }
    if version >= 5 {
        connection
            .prepare("SELECT writing_mode FROM persons LIMIT 0")
            .map_err(|source| database(path, "recognize person writing schema", source))?;
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::super::SqliteDocumentRepository;

    #[test]
    fn repository_connection_enables_foreign_keys() {
        let connection =
            SqliteDocumentRepository::open_connection(std::path::Path::new(":memory:")).unwrap();
        let enabled: i64 = connection
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();

        assert_eq!(enabled, 1);
    }
}
