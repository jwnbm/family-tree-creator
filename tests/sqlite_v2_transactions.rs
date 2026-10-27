use std::collections::{BTreeMap, BTreeSet};

use family_tree_creator::{
    application::{DocumentRepository, RepositoryError},
    domain::{
        Event, EventLineDirection, EventParticipation, EventParticipationKey, Gender, Parentage,
        ParentageKind, Person, RgbColor, TreeDocument, Union, UnionKind, UnionParticipant,
        VisualGroup, VisualGroupMember, geometry::Point,
    },
    infrastructure::sqlite_v2::SqliteDocumentRepository,
};
use rusqlite::Connection;
use tempfile::NamedTempFile;
use uuid::Uuid;

#[test]
fn parentage_identity_replacement_and_swap_are_atomic() {
    let file = NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();
    let mut document = fixture();
    let first = *document.parentages.keys().next().unwrap();
    let mut second = document.parentages[&first].clone();
    second.id = id(90);
    second.kind = ParentageKind::Adoptive;
    document.parentages.insert(second.id, second);
    let mut unchanged = document.parentages[&first].clone();
    unchanged.id = id(92);
    unchanged.kind = ParentageKind::Custom("unchanged".into());
    document.parentages.insert(unchanged.id, unchanged);
    repository.save(file.path(), &document).unwrap();
    let connection = Connection::open(file.path()).unwrap();
    connection
        .execute(
            "UPDATE parentages SET rowid = 500 WHERE id = ?1",
            [id(92).to_string()],
        )
        .unwrap();
    let mut replacement = document.parentages.remove(&first).unwrap();
    replacement.id = id(91);
    document.parentages.insert(replacement.id, replacement);
    repository.save(file.path(), &document).unwrap();
    let first_kind = document.parentages[&id(91)].kind.clone();
    let second_kind = document.parentages[&id(90)].kind.clone();
    document.parentages.get_mut(&id(91)).unwrap().kind = second_kind;
    document.parentages.get_mut(&id(90)).unwrap().kind = first_kind;
    repository.save(file.path(), &document).unwrap();
    assert_eq!(repository.load(file.path()).unwrap(), document);
    assert_eq!(
        connection
            .query_row(
                "SELECT rowid FROM parentages WHERE id = ?1",
                [id(92).to_string()],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        500
    );
    connection.execute_batch("CREATE TRIGGER fail_parentage_insert BEFORE INSERT ON parentages BEGIN SELECT RAISE(ABORT, 'after early deletion'); END;").unwrap();
    let mut failing = document.clone();
    failing.parentages.get_mut(&id(91)).unwrap().kind = ParentageKind::Foster;
    assert!(repository.save(file.path(), &failing).is_err());
    assert_eq!(repository.load(file.path()).unwrap(), document);
    assert_eq!(
        connection
            .query_row(
                "SELECT rowid FROM parentages WHERE id = ?1",
                [id(92).to_string()],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        500
    );
}

#[test]
fn deleting_a_person_reconciles_its_dependents_without_touching_other_rows() {
    // Break caught: removing missing keys from neither owner nor relation tables leaves stale data.
    let file = NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();
    let original = fixture();
    repository.save(file.path(), &original).unwrap();

    let connection = Connection::open(file.path()).unwrap();
    let untouched_rowid = person_rowid(&connection, id(2));

    let mut edited = original.clone();
    edited.persons.remove(&id(1));
    edited.unions.clear();
    edited.parentages.clear();
    edited.union_participants.clear();
    edited
        .visual_group_members
        .retain(|member| member.person != id(1));
    edited
        .event_participations
        .retain(|key, _| key.person != id(1));

    repository.save(file.path(), &edited).unwrap();

    assert_eq!(repository.load(file.path()).unwrap(), edited);
    assert_eq!(person_rowid(&connection, id(2)), untouched_rowid);
    assert_eq!(count(&connection, "persons"), 1);
    assert_eq!(count(&connection, "parentages"), 0);
    assert_eq!(count(&connection, "unions"), 0);
    assert_eq!(count(&connection, "union_participants"), 0);
    assert_eq!(count(&connection, "visual_group_members"), 1);
    assert_eq!(count(&connection, "event_participations"), 1);
    assert_eq!(
        connection
            .query_row(
                "SELECT note FROM event_participations WHERE event_id = ?1 AND person_id = ?2",
                [id(4).to_string(), id(2).to_string()],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
        "untouched event payload"
    );
}

#[test]
fn editing_one_person_keeps_unrelated_person_rowids_stable() {
    // Break caught: replacing owner tables to save a single edit reallocates untouched rowids.
    let file = NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();
    let mut edited = fixture();
    repository.save(file.path(), &edited).unwrap();
    let connection = Connection::open(file.path()).unwrap();
    let before = person_rowid(&connection, id(2));

    edited.persons.get_mut(&id(1)).unwrap().name = "Edited name".into();
    repository.save(file.path(), &edited).unwrap();

    assert_eq!(person_rowid(&connection, id(2)), before);
    assert_eq!(repository.load(file.path()).unwrap(), edited);
}

#[test]
fn relation_changes_update_payloads_remove_missing_rows_and_insert_new_owners() {
    // Break caught: relation sync that only inserts cannot remove stale links or update their payload.
    let file = NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();
    let mut edited = fixture();
    repository.save(file.path(), &edited).unwrap();

    let person_three = id(7);
    edited
        .persons
        .insert(person_three, person(person_three, "New person"));
    edited
        .visual_group_members
        .retain(|member| member.person != id(1));
    edited
        .event_participations
        .retain(|key, _| key.person != id(1));
    edited.event_participations.insert(
        EventParticipationKey {
            event: id(4),
            person: id(2),
        },
        EventParticipation {
            event: id(4),
            person: id(2),
            direction: EventLineDirection::ArrowToPerson,
            note: "updated payload".into(),
        },
    );
    edited.event_participations.insert(
        EventParticipationKey {
            event: id(4),
            person: person_three,
        },
        EventParticipation {
            event: id(4),
            person: person_three,
            direction: EventLineDirection::Line,
            note: "new relation".into(),
        },
    );

    repository.save(file.path(), &edited).unwrap();

    let connection = Connection::open(file.path()).unwrap();
    assert_eq!(repository.load(file.path()).unwrap(), edited);
    assert_eq!(count(&connection, "persons"), 3);
    assert_eq!(count(&connection, "visual_group_members"), 1);
    assert_eq!(count(&connection, "event_participations"), 2);
    assert_eq!(
        connection
            .query_row(
                "SELECT direction || ':' || note FROM event_participations WHERE event_id = ?1 AND person_id = ?2",
                [id(4).to_string(), id(2).to_string()],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
        "arrow_to_person:updated payload"
    );
}

#[test]
fn database_trigger_failure_after_relation_upserts_rolls_back_owners_and_relations() {
    // Break caught: committing partial upserts after a later save error loses the last valid document.
    let file = NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();
    let baseline = fixture();
    repository.save(file.path(), &baseline).unwrap();
    let mut failed_save = baseline.clone();
    failed_save.persons.get_mut(&id(2)).unwrap().name = "Must not persist".into();
    let person_three = id(7);
    failed_save
        .persons
        .insert(person_three, person(person_three, "New but rolled back"));
    failed_save.event_participations.insert(
        EventParticipationKey {
            event: id(4),
            person: person_three,
        },
        EventParticipation {
            event: id(4),
            person: person_three,
            direction: EventLineDirection::Line,
            note: "new relation but rolled back".into(),
        },
    );
    failed_save
        .event_participations
        .get_mut(&EventParticipationKey {
            event: id(4),
            person: id(2),
        })
        .unwrap()
        .note = "changed relation but rolled back".into();

    {
        let setup = Connection::open(file.path()).unwrap();
        setup
            .execute_batch(
                "
                CREATE TRIGGER abort_changed_event_participation
                BEFORE UPDATE OF note ON event_participations
                WHEN NEW.note = 'changed relation but rolled back'
                BEGIN
                    SELECT RAISE(ABORT, 'injected rollback failure');
                END;
                ",
            )
            .unwrap();
    }

    let result = repository.save(file.path(), &failed_save);
    Connection::open(file.path())
        .unwrap()
        .execute_batch("DROP TRIGGER abort_changed_event_participation")
        .unwrap();

    assert!(matches!(
        result,
        Err(RepositoryError::Database {
            operation: "upsert event participation",
            ..
        })
    ));
    assert_eq!(repository.load(file.path()).unwrap(), baseline);
    let connection = Connection::open(file.path()).unwrap();
    assert_eq!(count(&connection, "persons"), 2);
    assert_eq!(count(&connection, "event_participations"), 2);
}

fn fixture() -> TreeDocument {
    let person_one = id(1);
    let person_two = id(2);
    let union = id(3);
    let event = id(4);
    let group = id(5);

    TreeDocument {
        media: BTreeMap::new(),
        persons: BTreeMap::from([
            (person_one, person(person_one, "Remove me")),
            (person_two, person(person_two, "Keep me")),
        ]),
        unions: BTreeMap::from([(
            union,
            Union {
                id: union,
                kind: UnionKind::Marriage,
                started: None,
                ended: None,
                ended_reason: String::new(),
                note: "removed with its missing participant".into(),
            },
        )]),
        parentages: BTreeMap::from([(
            id(6),
            Parentage {
                id: id(6),
                parent: person_one,
                child: person_two,
                kind: ParentageKind::Biological,
                valid_from: None,
                valid_to: None,
                note: "removed with parent".into(),
                union: Some(union),
            },
        )]),
        union_participants: BTreeSet::from([
            UnionParticipant {
                union,
                person: person_one,
            },
            UnionParticipant {
                union,
                person: person_two,
            },
        ]),
        visual_groups: BTreeMap::from([(
            group,
            VisualGroup {
                id: group,
                name: "Keep group".into(),
                color: Some(RgbColor {
                    red: 1,
                    green: 2,
                    blue: 3,
                }),
            },
        )]),
        visual_group_members: BTreeSet::from([
            VisualGroupMember {
                group,
                person: person_one,
            },
            VisualGroupMember {
                group,
                person: person_two,
            },
        ]),
        events: BTreeMap::from([(
            event,
            Event {
                id: event,
                name: "Keep event".into(),
                occurred: None,
                legacy_date_raw: None,
                description: String::new(),
                position: Point { x: 0.0, y: 0.0 },
                color: RgbColor {
                    red: 4,
                    green: 5,
                    blue: 6,
                },
            },
        )]),
        event_participations: BTreeMap::from([
            participation(
                event,
                person_one,
                EventLineDirection::Line,
                "remove payload",
            ),
            participation(
                event,
                person_two,
                EventLineDirection::ArrowToEvent,
                "untouched event payload",
            ),
        ]),
    }
}

fn person(id: Uuid, name: &str) -> Person {
    Person {
        alive_confirmed_year: None,
        id,
        name: name.into(),
        gender: Gender::Unknown,
        birth: None,
        death: None,
        deceased: false,
        memo: String::new(),
        position: Point { x: 0.0, y: 0.0 },
        photo_id: None,
        writing_mode: Default::default(),
        legacy_display_mode: Default::default(),
        legacy_photo_scale: 1.0,
        legacy_parent_edge_bend_percent: 50.0,
        legacy_birth_date_raw: None,
        legacy_death_date_raw: None,
    }
}

fn participation(
    event: Uuid,
    person: Uuid,
    direction: EventLineDirection,
    note: &str,
) -> (EventParticipationKey, EventParticipation) {
    let participation = EventParticipation {
        event,
        person,
        direction,
        note: note.into(),
    };
    (participation.key(), participation)
}

fn person_rowid(connection: &Connection, id: Uuid) -> i64 {
    connection
        .query_row(
            "SELECT rowid FROM persons WHERE id = ?1",
            [id.to_string()],
            |row| row.get(0),
        )
        .unwrap()
}

fn count(connection: &Connection, table: &str) -> i64 {
    connection
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
}

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}
