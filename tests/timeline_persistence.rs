use family_tree_creator::{
    application::DocumentRepository,
    domain::{DomainCommand, PersonDraft, TreeDocument},
    infrastructure::sqlite_v2::SqliteDocumentRepository,
};

#[test]
fn confirmed_alive_year_round_trips_and_can_be_cleared() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("timeline.sqlite");
    let mut document = TreeDocument::default();
    let mut draft = PersonDraft::named("Confirmed alive");
    draft.alive_confirmed_year = Some(2020);
    let id = document
        .apply(DomainCommand::AddPerson(draft))
        .unwrap()
        .created[0];
    let repository = SqliteDocumentRepository;
    repository.save(&path, &document).unwrap();
    assert_eq!(
        repository.load(&path).unwrap().persons[&id].alive_confirmed_year,
        Some(2020)
    );
    document.persons.get_mut(&id).unwrap().alive_confirmed_year = None;
    repository.save(&path, &document).unwrap();
    assert_eq!(
        repository.load(&path).unwrap().persons[&id].alive_confirmed_year,
        None
    );
}

#[test]
fn version_three_project_migrates_without_inventing_alive_confirmation() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("previous.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch(include_str!("../migrations/0001_initial.sql"))
        .unwrap();
    connection
        .execute_batch(include_str!("../migrations/0002_legacy_compat.sql"))
        .unwrap();
    connection
        .execute_batch(include_str!("../migrations/0003_event_legacy_date.sql"))
        .unwrap();
    connection.execute_batch("PRAGMA user_version=3").unwrap();
    connection.execute_batch("INSERT INTO persons(id,name,gender,memo,position_x,position_y) VALUES('00000000-0000-0000-0000-000000000001','Previous person','unknown','',0,0)").unwrap();
    drop(connection);
    let document = SqliteDocumentRepository.load(&path).unwrap();
    assert_eq!(document.persons.len(), 1);
    assert_eq!(
        document
            .persons
            .values()
            .next()
            .unwrap()
            .alive_confirmed_year,
        None
    );
    let connection = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        connection
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
            .unwrap(),
        4
    );
    assert!(
        directory.path().read_dir().unwrap().count() > 1,
        "migration must keep a backup"
    );
}
