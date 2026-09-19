use rusqlite_migration::{Migrations, M};

pub(super) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("../../../migrations/0001_initial.sql")).foreign_key_check(),
        M::up(include_str!("../../../migrations/0002_legacy_compat.sql")).foreign_key_check(),
    ])
}

pub(super) const fn expected_user_version() -> i64 {
    2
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
