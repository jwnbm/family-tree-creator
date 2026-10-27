use std::collections::{BTreeMap, BTreeSet};

use family_tree_creator::{
    application::{DocumentRepository, RepositoryError},
    domain::{
        Event, EventLineDirection, EventParticipation, EventParticipationKey, Gender, Media,
        Parentage, ParentageKind, Person, RgbColor, TreeDocument, Union, UnionKind,
        UnionParticipant, VisualGroup, VisualGroupMember,
        date::{Calendar, DateQualifier, DateValue, HistoricalDate},
        geometry::Point,
    },
    infrastructure::sqlite_v2::SqliteDocumentRepository,
};
use rusqlite::Connection;
use tempfile::NamedTempFile;
use uuid::Uuid;

#[test]
fn save_and_load_round_trip_every_document_field() {
    let file = NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();
    let document = fixture();

    repository.save(file.path(), &document).unwrap();

    let metadata: i64 = Connection::open(file.path())
        .unwrap()
        .query_row("SELECT singleton FROM project_metadata", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(metadata, 1);
    assert_eq!(repository.load(file.path()).unwrap(), document);
}

#[test]
fn round_trips_the_complete_date_matrix_and_repeated_upserts() {
    for date in date_matrix() {
        assert_eq!(round_trip_date(date), date);
    }
}

#[test]
fn load_reports_contextual_corruption_for_invalid_uuid_enum_date_and_reference() {
    for (statement, table, row_key) in [
        (
            "UPDATE persons SET id = 'not-a-uuid' WHERE id = '00000000-0000-0000-0000-000000000001'",
            "persons",
            "not-a-uuid",
        ),
        (
            "UPDATE persons SET gender = 'not-a-gender' WHERE id = '00000000-0000-0000-0000-000000000001'",
            "persons",
            "00000000-0000-0000-0000-000000000001",
        ),
        (
            "UPDATE persons SET birth_qualifier = 'range', birth_precision = 'year', birth_start_year = 10, birth_end_year = 1 WHERE id = '00000000-0000-0000-0000-000000000001'",
            "persons",
            "00000000-0000-0000-0000-000000000001",
        ),
        (
            "UPDATE event_participations SET person_id = '00000000-0000-0000-0000-000000000099' WHERE event_id = '00000000-0000-0000-0000-000000000007' AND person_id = '00000000-0000-0000-0000-000000000001'",
            "event_participations",
            "00000000-0000-0000-0000-000000000007:00000000-0000-0000-0000-000000000099",
        ),
    ] {
        let file = NamedTempFile::new().unwrap();
        let repository = SqliteDocumentRepository::new();
        repository.save(file.path(), &fixture()).unwrap();
        let connection = Connection::open(file.path()).unwrap();
        connection
            .execute_batch("PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON;")
            .unwrap();
        connection.execute(statement, []).unwrap();

        match repository.load(file.path()).unwrap_err() {
            RepositoryError::CorruptData {
                table: actual_table,
                row_key: actual_row_key,
                ..
            } => {
                assert_eq!(actual_table, table);
                assert_eq!(actual_row_key, row_key);
            }
            error => panic!("expected corruption for {table}, got {error:?}"),
        }
    }
}

fn round_trip_date(date: HistoricalDate) -> HistoricalDate {
    let mut document = fixture();
    document.events.get_mut(&id(7)).unwrap().occurred = Some(date);
    let file = NamedTempFile::new().unwrap();
    let repository = SqliteDocumentRepository::new();
    repository.save(file.path(), &document).unwrap();
    repository.save(file.path(), &document).unwrap();
    assert_eq!(repository.load(file.path()).unwrap(), document);
    repository.load(file.path()).unwrap().events[&id(7)]
        .occurred
        .unwrap()
}

fn fixture() -> TreeDocument {
    let media_id = id(10);
    let person_one = id(1);
    let person_two = id(2);
    let person_three = id(3);
    let union_id = id(4);
    let parentage_id = id(5);
    let group_id = id(6);
    let event_id = id(7);

    TreeDocument {
        media: BTreeMap::from([(
            media_id,
            Media {
                id: media_id,
                filename: "portrait.bin".into(),
                mime_type: "application/octet-stream".into(),
                bytes: vec![0, 1, 127, 255].into(),
            },
        )]),
        persons: BTreeMap::from([
            (
                person_one,
                Person {
                    alive_confirmed_year: None,
                    id: person_one,
                    name: "Ada Byron".into(),
                    gender: Gender::Female,
                    birth: Some(
                        HistoricalDate::new(
                            DateQualifier::About,
                            DateValue::year(-1815),
                            None,
                            Calendar::ProlepticGregorian,
                        )
                        .unwrap(),
                    ),
                    death: None,
                    deceased: true,
                    memo: "deceased without a death date".into(),
                    position: Point { x: -12.5, y: 8.75 },
                    photo_id: Some(media_id),
                    writing_mode: Default::default(),
                    legacy_display_mode: Default::default(),
                    legacy_photo_scale: 1.0,
                    legacy_parent_edge_bend_percent: 50.0,
                    legacy_birth_date_raw: None,
                    legacy_death_date_raw: None,
                },
            ),
            (
                person_two,
                Person {
                    alive_confirmed_year: None,
                    id: person_two,
                    name: "Charles Babbage".into(),
                    gender: Gender::Male,
                    birth: Some(
                        HistoricalDate::new(
                            DateQualifier::Exact,
                            DateValue::year_month(1791, 12).unwrap(),
                            None,
                            Calendar::Unspecified,
                        )
                        .unwrap(),
                    ),
                    death: Some(
                        HistoricalDate::new(
                            DateQualifier::Exact,
                            DateValue::year(1871),
                            None,
                            Calendar::Unspecified,
                        )
                        .unwrap(),
                    ),
                    deceased: true,
                    memo: "partial death date".into(),
                    position: Point { x: 19.25, y: -3.5 },
                    photo_id: None,
                    writing_mode: Default::default(),
                    legacy_display_mode: Default::default(),
                    legacy_photo_scale: 1.0,
                    legacy_parent_edge_bend_percent: 50.0,
                    legacy_birth_date_raw: None,
                    legacy_death_date_raw: None,
                },
            ),
            (
                person_three,
                Person {
                    alive_confirmed_year: None,
                    id: person_three,
                    name: "Child".into(),
                    gender: Gender::NonBinary,
                    birth: Some(unknown_date()),
                    death: None,
                    deceased: false,
                    memo: String::new(),
                    position: Point { x: 1.0, y: 2.0 },
                    photo_id: None,
                    writing_mode: Default::default(),
                    legacy_display_mode: Default::default(),
                    legacy_photo_scale: 1.0,
                    legacy_parent_edge_bend_percent: 50.0,
                    legacy_birth_date_raw: None,
                    legacy_death_date_raw: None,
                },
            ),
        ]),
        unions: BTreeMap::from([(
            union_id,
            Union {
                id: union_id,
                kind: UnionKind::Custom("research partners".into()),
                started: Some(range(1830, 1832)),
                ended: Some(
                    HistoricalDate::new(
                        DateQualifier::After,
                        DateValue::year_month_day(1842, 2, 1).unwrap(),
                        None,
                        Calendar::ProlepticGregorian,
                    )
                    .unwrap(),
                ),
                ended_reason: "separated".into(),
                note: "union note".into(),
            },
        )]),
        parentages: BTreeMap::from([(
            parentage_id,
            Parentage {
                id: parentage_id,
                parent: person_one,
                child: person_three,
                kind: ParentageKind::Adoptive,
                valid_from: Some(
                    HistoricalDate::new(
                        DateQualifier::Before,
                        DateValue::year(1840),
                        None,
                        Calendar::Unspecified,
                    )
                    .unwrap(),
                ),
                valid_to: Some(
                    HistoricalDate::new(
                        DateQualifier::After,
                        DateValue::year_month(1850, 6).unwrap(),
                        None,
                        Calendar::Unspecified,
                    )
                    .unwrap(),
                ),
                note: "adoptive parentage".into(),
                union: Some(union_id),
            },
        )]),
        union_participants: BTreeSet::from([
            UnionParticipant {
                union: union_id,
                person: person_one,
            },
            UnionParticipant {
                union: union_id,
                person: person_two,
            },
        ]),
        visual_groups: BTreeMap::from([(
            group_id,
            VisualGroup {
                id: group_id,
                name: "Pioneers".into(),
                color: Some(RgbColor {
                    red: 12,
                    green: 34,
                    blue: 56,
                }),
            },
        )]),
        visual_group_members: BTreeSet::from([VisualGroupMember {
            group: group_id,
            person: person_one,
        }]),
        events: BTreeMap::from([(
            event_id,
            Event {
                id: event_id,
                name: "Analytical Engine".into(),
                occurred: Some(unknown_date()),
                legacy_date_raw: None,
                description: "event description".into(),
                position: Point { x: 33.0, y: 44.5 },
                color: RgbColor {
                    red: 200,
                    green: 100,
                    blue: 50,
                },
            },
        )]),
        event_participations: BTreeMap::from([
            participation(event_id, person_one, EventLineDirection::Line, "line"),
            participation(
                event_id,
                person_two,
                EventLineDirection::ArrowToPerson,
                "to person",
            ),
            participation(
                event_id,
                person_three,
                EventLineDirection::ArrowToEvent,
                "to event",
            ),
        ]),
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

fn unknown_date() -> HistoricalDate {
    HistoricalDate {
        qualifier: DateQualifier::Exact,
        precision: family_tree_creator::domain::date::DatePrecision::Year,
        start: None,
        end: None,
        calendar: Calendar::Unspecified,
    }
}

fn range(start: i32, end: i32) -> HistoricalDate {
    HistoricalDate::new(
        DateQualifier::Range,
        DateValue::year(start),
        Some(DateValue::year(end)),
        Calendar::ProlepticGregorian,
    )
    .unwrap()
}

fn date_matrix() -> Vec<HistoricalDate> {
    vec![
        HistoricalDate::new(
            DateQualifier::Exact,
            DateValue::year(-44),
            None,
            Calendar::Unspecified,
        )
        .unwrap(),
        HistoricalDate::new(
            DateQualifier::About,
            DateValue::year_month(-44, 3).unwrap(),
            None,
            Calendar::ProlepticGregorian,
        )
        .unwrap(),
        HistoricalDate::new(
            DateQualifier::Before,
            DateValue::year_month_day(1900, 1, 2).unwrap(),
            None,
            Calendar::Unspecified,
        )
        .unwrap(),
        HistoricalDate::new(
            DateQualifier::After,
            DateValue {
                year: 1700,
                month: Some(2),
                day: Some(29),
            },
            None,
            Calendar::Julian,
        )
        .unwrap(),
        HistoricalDate::new(
            DateQualifier::Range,
            DateValue::year(-44),
            Some(DateValue::year_month(-43, 3).unwrap()),
            Calendar::Julian,
        )
        .unwrap(),
        HistoricalDate::new(
            DateQualifier::Range,
            DateValue::year_month(1900, 1).unwrap(),
            Some(DateValue::year_month_day(1900, 1, 2).unwrap()),
            Calendar::ProlepticGregorian,
        )
        .unwrap(),
        unknown_date(),
        HistoricalDate {
            calendar: Calendar::Julian,
            ..unknown_date()
        },
        range(-44, -40),
    ]
}

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}
