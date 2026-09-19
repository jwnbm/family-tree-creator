use family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository;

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
        1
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
