use std::{
    fs,
    path::{Path, PathBuf},
};

use family_tree_creator::{
    application::{DocumentRepository, RepositoryError},
    domain::{
        ConversionIssue, Event, EventLineDirection, EventParticipation, EventParticipationKey,
        Gender, LegacyConversion, LegacyDisplayMode, ParentageKind, Person, RgbColor, UnionKind,
        VisualGroup, VisualGroupMember,
        date::{Calendar, DatePrecision, DateQualifier, DateValue, HistoricalDate},
        geometry::Point,
    },
    infrastructure::sqlite_v2::{SqliteDocumentRepository, convert_legacy},
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use uuid::Uuid;
#[path = "support/legacy_sqlite.rs"]
mod legacy_sqlite;

const ADA: Uuid = Uuid::from_u128(1);
const BABBAGE: Uuid = Uuid::from_u128(2);
const CHILD: Uuid = Uuid::from_u128(3);
const GROUP: Uuid = Uuid::from_u128(0x10);
const EVENT: Uuid = Uuid::from_u128(0x20);

#[test]
fn invalid_event_date_survives_conversion_reopen_and_reconciliation() {
    let directory = tempdir().unwrap();
    let source = create_legacy_project(directory.path());
    let raw = "  circa spring / unknown 年  ";
    let connection = rusqlite::Connection::open(&source).unwrap();
    connection
        .execute(
            "UPDATE events SET date = ?1 WHERE id = ?2",
            [raw, &EVENT.to_string()],
        )
        .unwrap();
    drop(connection);
    let destination = directory.path().join("converted.sqlite");
    let report = convert_legacy(&source, &destination).unwrap();
    assert!(
        report
            .warnings
            .contains(&warning(EVENT, "invalid_legacy_date", "date", raw))
    );
    let repository = SqliteDocumentRepository::new();
    let mut document = repository.load(&destination).unwrap();
    assert_eq!(document.events[&EVENT].occurred, None);
    assert_eq!(
        document.events[&EVENT].legacy_date_raw.as_deref(),
        Some(raw)
    );
    document.media.clear();
    for person in document.persons.values_mut() {
        person.photo_id = None;
    }
    assert_eq!(
        LegacyConversion::to_tree(&document).unwrap().events[&EVENT]
            .date
            .as_deref(),
        Some(raw)
    );
    for raw in [Some(""), Some(" another raw date "), None] {
        document.events.get_mut(&EVENT).unwrap().legacy_date_raw = raw.map(str::to_owned);
        repository.save(&destination, &document).unwrap();
        assert_eq!(repository.load(&destination).unwrap(), document);
    }
}

#[test]
fn converts_a_read_only_legacy_project_without_losing_supported_data() {
    // Break caught: using the v1 repository would initialize/write the source; skipping the
    // domain adapter would lose spouse normalization, dates, directions, and relationship data.
    let directory = tempdir().unwrap();
    let source = create_legacy_project(directory.path());
    let destination = directory.path().join("converted.sqlite");
    let source_hash = sha256(&source);
    let source_before = source_snapshot(&source);

    let report = convert_legacy(&source, &destination).unwrap();

    assert_eq!(sha256(&source), source_hash);
    assert_eq!(source_snapshot(&source), source_before);
    assert_eq!(report.persons, 3);
    assert_eq!(report.parentages, 1);
    assert_eq!(report.unions, 1);
    assert_eq!(report.union_participants, 2);
    assert_eq!(report.visual_groups, 1);
    assert_eq!(report.visual_group_members, 2);
    assert_eq!(report.events, 1);
    assert_eq!(report.event_participations, 3);
    assert_eq!(report.media, 1);
    assert_eq!(
        report.warnings,
        vec![
            warning(BABBAGE, "missing_photo", "photo_path", "photos/missing.png"),
            warning(CHILD, "invalid_legacy_date", "birth", "not-a-date"),
            warning(CHILD, "invalid_legacy_date", "death", "not-a-death"),
            warning(
                CHILD,
                "unreadable_photo",
                "photo_path",
                "photos/unreadable.png"
            ),
        ]
    );

    let document = SqliteDocumentRepository::new().load(&destination).unwrap();
    assert_eq!(document.persons.len(), 3);
    assert_eq!(document.media.len(), 1);
    let media = document.media.values().next().unwrap();
    assert_eq!(document.media.get(&media.id), Some(media));
    assert_eq!(media.filename, "readable.png");
    assert_eq!(media.mime_type, "image/png");
    assert_eq!(media.bytes.as_ref(), one_pixel_png());
    for expected in [
        Person {
            alive_confirmed_year: None,
            id: ADA,
            name: "Ada".into(),
            gender: Gender::Female,
            birth: Some(exact_date(-44, 3, 15)),
            death: Some(exact_date(1, 1, 1)),
            deceased: true,
            memo: "memo Ada".into(),
            position: Point { x: 11.5, y: -2.0 },
            photo_id: Some(media.id),
            writing_mode: Default::default(),
            legacy_display_mode: LegacyDisplayMode::NameAndPhoto,
            legacy_photo_scale: 1.25,
            legacy_parent_edge_bend_percent: 40.0,
            legacy_birth_date_raw: None,
            legacy_death_date_raw: None,
        },
        Person {
            alive_confirmed_year: None,
            id: BABBAGE,
            name: "Babbage".into(),
            gender: Gender::Male,
            birth: Some(exact_date(1815, 12, 10)),
            death: None,
            deceased: false,
            memo: "memo Babbage".into(),
            position: Point { x: 5.0, y: 8.5 },
            photo_id: None,
            writing_mode: Default::default(),
            legacy_display_mode: LegacyDisplayMode::NameOnly,
            legacy_photo_scale: 1.0,
            legacy_parent_edge_bend_percent: 50.0,
            legacy_birth_date_raw: None,
            legacy_death_date_raw: None,
        },
        Person {
            alive_confirmed_year: None,
            id: CHILD,
            name: "Child".into(),
            gender: Gender::Unknown,
            birth: None,
            death: None,
            deceased: false,
            memo: "memo Child".into(),
            position: Point { x: 20.0, y: 30.0 },
            photo_id: None,
            writing_mode: Default::default(),
            legacy_display_mode: LegacyDisplayMode::NameOnly,
            legacy_photo_scale: 1.0,
            legacy_parent_edge_bend_percent: 50.0,
            legacy_birth_date_raw: Some("not-a-date".into()),
            legacy_death_date_raw: Some("not-a-death".into()),
        },
    ] {
        assert_eq!(document.persons[&expected.id], expected);
    }

    assert_eq!(document.parentages.len(), 1);
    let parentage = document.parentages.values().next().unwrap();
    assert_eq!(document.parentages.get(&parentage.id), Some(parentage));
    assert_eq!((parentage.parent, parentage.child), (ADA, CHILD));
    assert_eq!(parentage.kind, ParentageKind::Adoptive);
    assert_eq!(
        (parentage.valid_from, parentage.valid_to, parentage.union),
        (None, None, None)
    );
    assert!(parentage.note.is_empty());
    assert_eq!(document.unions.len(), 1);
    let union = document.unions.values().next().unwrap();
    assert_eq!(document.unions.get(&union.id), Some(union));
    assert_eq!(union.kind, UnionKind::Marriage);
    assert_eq!(union.note, "married");
    assert_eq!((union.started, union.ended), (None, None));
    assert!(union.ended_reason.is_empty());
    assert_eq!(
        document
            .union_participants
            .iter()
            .map(|participant| (participant.union, participant.person))
            .collect::<Vec<_>>(),
        vec![(union.id, ADA), (union.id, BABBAGE)]
    );
    assert_eq!(document.visual_groups.len(), 1);
    assert_eq!(
        document.visual_groups[&GROUP],
        VisualGroup {
            id: GROUP,
            name: "Pioneers".into(),
            color: Some(RgbColor {
                red: 7,
                green: 8,
                blue: 9
            }),
        }
    );
    assert_eq!(
        document.visual_group_members,
        [
            VisualGroupMember {
                group: GROUP,
                person: ADA
            },
            VisualGroupMember {
                group: GROUP,
                person: CHILD
            },
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(document.events.len(), 1);
    assert_eq!(
        document.events[&EVENT],
        Event {
            id: EVENT,
            name: "Invention".into(),
            occurred: Some(exact_date(1843, 1, 1)),
            legacy_date_raw: None,
            description: "event memo".into(),
            position: Point { x: 12.0, y: 13.0 },
            color: RgbColor {
                red: 1,
                green: 2,
                blue: 3
            },
        }
    );
    assert_eq!(document.event_participations.len(), 3);
    for (person, direction, note) in [
        (ADA, EventLineDirection::Line, "line"),
        (BABBAGE, EventLineDirection::ArrowToPerson, "to person"),
        (CHILD, EventLineDirection::ArrowToEvent, "to event"),
    ] {
        assert_eq!(
            document.event_participations[&EventParticipationKey {
                event: EVENT,
                person
            }],
            EventParticipation {
                event: EVENT,
                person,
                direction,
                note: note.into(),
            }
        );
    }

    // Export supports presentation/raw-date compatibility, but cannot export embedded media.
    let mut exportable = document.clone();
    exportable.media.clear();
    for person in exportable.persons.values_mut() {
        person.photo_id = None;
    }
    let restored = LegacyConversion::to_tree(&exportable).unwrap();
    assert_eq!(restored.persons[&ADA].birth.as_deref(), Some("-0044-03-15"));
    assert_eq!(restored.persons[&ADA].death.as_deref(), Some("0001-01-01"));
    assert_eq!(
        restored.persons[&CHILD].birth.as_deref(),
        Some("not-a-date")
    );
    assert_eq!(
        restored.persons[&CHILD].death.as_deref(),
        Some("not-a-death")
    );
    for (id, mode, scale, bend) in [
        (
            ADA,
            family_tree_creator::core::tree::PersonDisplayMode::NameAndPhoto,
            1.25,
            40.0,
        ),
        (
            BABBAGE,
            family_tree_creator::core::tree::PersonDisplayMode::NameOnly,
            1.0,
            50.0,
        ),
        (
            CHILD,
            family_tree_creator::core::tree::PersonDisplayMode::NameOnly,
            1.0,
            50.0,
        ),
    ] {
        let person = &restored.persons[&id];
        assert_eq!(
            (
                person.display_mode,
                person.photo_scale,
                person.parent_edge_bend_percent
            ),
            (mode, scale, bend)
        );
    }
    assert!(
        document
            .validate()
            .iter()
            .all(|issue| issue.severity != family_tree_creator::domain::IssueSeverity::Error)
    );
    let connection = rusqlite::Connection::open(&destination).unwrap();
    assert_eq!(
        connection
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        5
    );
    assert!(
        connection
            .prepare("PRAGMA foreign_key_check")
            .unwrap()
            .query([])
            .unwrap()
            .next()
            .unwrap()
            .is_none()
    );
}

#[test]
fn converts_a_source_under_unicode_and_uri_metacharacters() {
    // Break caught: unescaped URI characters truncate or redirect the source filename.
    let directory = tempdir().unwrap();
    let project = directory.path().join("family # % & = + 日本");
    fs::create_dir(&project).unwrap();
    let source = create_legacy_project(&project);
    let before = source_snapshot(&source);
    let destination = project.join("converted.sqlite");
    let report = convert_legacy(&source, &destination).unwrap();
    assert_eq!(report.persons, 3);
    assert_eq!(
        SqliteDocumentRepository::new()
            .load(&destination)
            .unwrap()
            .persons[&ADA]
            .name,
        "Ada"
    );
    assert_eq!(source_snapshot(&source), before);
}

#[test]
fn failed_conversion_never_creates_or_overwrites_a_destination() {
    // Break caught: writing the destination before the whole legacy source and temporary v2 DB
    // have passed validation can destroy an existing user project.
    let directory = tempdir().unwrap();
    let source = create_legacy_project(directory.path());
    rusqlite::Connection::open(&source)
        .unwrap()
        .execute_batch("DROP TABLE event_relations;")
        .unwrap();
    let source_hash = sha256(&source);
    let source_before = source_snapshot(&source);
    let absent = directory.path().join("absent.sqlite");

    assert!(convert_legacy(&source, &absent).is_err());
    assert!(!absent.exists());
    assert_eq!(sha256(&source), source_hash);
    assert_eq!(source_snapshot(&source), source_before);

    let existing = directory.path().join("existing.sqlite");
    fs::write(&existing, b"existing destination bytes").unwrap();
    assert!(convert_legacy(&source, &existing).is_err());
    assert_eq!(fs::read(existing).unwrap(), b"existing destination bytes");
    assert_eq!(sha256(&source), source_hash);
    assert_eq!(source_snapshot(&source), source_before);
}

#[test]
fn rejects_hard_link_source_destination_aliases_before_writing() {
    // Break caught: canonical names differ for hard links to the same legacy file.
    let directory = tempdir().unwrap();
    let source = create_legacy_project(directory.path());
    let alias = directory.path().join("hard-link.sqlite");
    if let Err(error) = fs::hard_link(&source, &alias) {
        if error.kind() == std::io::ErrorKind::Unsupported {
            eprintln!("SKIP: test filesystem does not support hard links: {error}");
            return;
        }
        panic!("hard-link setup failed: {error}");
    }
    let before = source_snapshot(&source);
    assert!(matches!(
        convert_legacy(&source, &alias),
        Err(RepositoryError::SourceDestinationSame { .. })
    ));
    assert_eq!(source_snapshot(&source), before);
    assert_eq!(fs::read(&alias).unwrap(), fs::read(&source).unwrap());
    assert!(!directory.path().join("hard-link.sqlite.bak").exists());
}

#[test]
fn fixture_schema_matches_the_frozen_v1_contract() {
    // Break caught: a simplified fixture can allow inputs the real v1 schema rejects.
    let directory = tempdir().unwrap();
    let fixture = create_legacy_project(directory.path());
    let production = directory.path().join("production.sqlite");
    legacy_sqlite::create_empty(&production).unwrap();
    let fixture = rusqlite::Connection::open(fixture).unwrap();
    let production = rusqlite::Connection::open(production).unwrap();
    let tables = "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name";
    assert_eq!(
        query_values(&fixture, tables),
        query_values(&production, tables)
    );
    for table in [
        "tree_metadata",
        "persons",
        "parent_child_edges",
        "spouses",
        "families",
        "family_members",
        "events",
        "event_relations",
    ] {
        for pragma in ["table_info", "foreign_key_list", "index_list"] {
            let sql = format!("PRAGMA {pragma}('{table}')");
            assert_eq!(
                query_values(&fixture, &sql),
                query_values(&production, &sql),
                "{sql}"
            );
        }
        // sqlite_master includes CHECK clauses, which table_info does not expose.
        let ddl = |connection: &rusqlite::Connection| {
            let sql: String = connection
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            sql.replace("IF NOT EXISTS", "")
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        };
        assert_eq!(
            ddl(&fixture),
            ddl(&production),
            "table constraints: {table}"
        );
    }
    let indexes = "SELECT name, tbl_name FROM sqlite_master WHERE type = 'index' ORDER BY name";
    assert_eq!(
        query_values(&fixture, indexes),
        query_values(&production, indexes)
    );
    for row in query_values(&production, indexes) {
        let rusqlite::types::Value::Text(name) = &row[0] else {
            panic!("index name must be text")
        };
        let sql = format!("PRAGMA index_info('{name}')");
        assert_eq!(
            query_values(&fixture, &sql),
            query_values(&production, &sql),
            "ordered index columns: {name}"
        );
    }
}

#[test]
fn immutable_source_preserves_existing_sidecars_on_success_and_failure() {
    // Break caught: normal read-only SQLite opens may touch WAL/SHM or recover journals.
    for fail in [false, true] {
        let directory = tempdir().unwrap();
        let source = create_legacy_project(directory.path());
        if fail {
            rusqlite::Connection::open(&source)
                .unwrap()
                .execute_batch("DROP TABLE event_relations")
                .unwrap();
        }
        // Closed legacy DB plus opaque sidecars: immutable reads must not inspect or alter them.
        for suffix in ["-wal", "-shm", "-journal"] {
            fs::write(
                sidecar_path(&source, suffix),
                format!("preserve existing {suffix} bytes"),
            )
            .unwrap();
        }
        let before = source_snapshot(&source);
        let destination = directory.path().join("converted.sqlite");
        assert_eq!(convert_legacy(&source, &destination).is_err(), fail);
        assert_eq!(source_snapshot(&source), before);
        assert_eq!(destination.exists(), !fail);
    }
}

#[test]
fn duplicate_legacy_relations_reject_without_publishing_or_replacing() {
    // Break caught: collecting duplicate v1 rows into v2 keyed maps silently drops data.
    for (table, insertion) in [
        (
            "spouses",
            "INSERT INTO spouses SELECT person1_id, person2_id, 'duplicate' FROM spouses LIMIT 1",
        ),
        (
            "spouses",
            "INSERT INTO spouses SELECT person2_id, person1_id, 'reversed duplicate' FROM spouses LIMIT 1",
        ),
        (
            "event_relations",
            "INSERT INTO event_relations SELECT event_id, person_id, 2, 'duplicate' FROM event_relations LIMIT 1",
        ),
    ] {
        let directory = tempdir().unwrap();
        let source = create_legacy_project(directory.path());
        let connection = rusqlite::Connection::open(&source).unwrap();
        connection
            .execute_batch("PRAGMA foreign_keys = ON")
            .unwrap();
        connection.execute_batch(insertion).unwrap();
        assert!(query_values(&connection, "PRAGMA foreign_key_check").is_empty());
        drop(connection);
        let before = source_snapshot(&source);
        for existing in [false, true] {
            let destination = directory.path().join("destination.sqlite");
            if existing {
                fs::write(&destination, b"existing destination bytes").unwrap();
            }
            let error = convert_legacy(&source, &destination).unwrap_err();
            assert!(
                matches!(error, RepositoryError::CorruptData { table: actual, .. } if actual == table),
                "{error:?}"
            );
            assert_eq!(source_snapshot(&source), before);
            if existing {
                assert_eq!(
                    fs::read(&destination).unwrap(),
                    b"existing destination bytes"
                );
            } else {
                assert!(!destination.exists());
            }
        }
    }
}

#[test]
fn shared_resolved_photo_is_imported_once_with_exact_content() {
    // Break caught: importing each reference separately creates duplicate Media records.
    let directory = tempdir().unwrap();
    let source = create_legacy_project(directory.path());
    let connection = rusqlite::Connection::open(&source).unwrap();
    connection
        .execute(
            "UPDATE persons SET photo_path = 'photos/./readable.png' WHERE id = ?1",
            [BABBAGE.to_string()],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE persons SET photo_path = NULL WHERE id = ?1",
            [CHILD.to_string()],
        )
        .unwrap();
    drop(connection);
    let before = source_snapshot(&source);
    let destination = directory.path().join("converted.sqlite");
    let report = convert_legacy(&source, &destination).unwrap();
    let document = SqliteDocumentRepository::new().load(&destination).unwrap();
    let photo_id = document.persons[&ADA].photo_id.unwrap();
    assert_eq!(document.persons[&BABBAGE].photo_id, Some(photo_id));
    assert_eq!(report.media, 1);
    assert_eq!(document.media.len(), 1);
    assert_eq!(document.media[&photo_id].bytes.as_ref(), one_pixel_png());
    assert_eq!(document.media[&photo_id].mime_type, "image/png");
    assert_eq!(
        report.warnings,
        vec![
            warning(CHILD, "invalid_legacy_date", "birth", "not-a-date"),
            warning(CHILD, "invalid_legacy_date", "death", "not-a-death"),
        ]
    );
    assert_eq!(source_snapshot(&source), before);
}

fn query_values(connection: &rusqlite::Connection, sql: &str) -> Vec<Vec<rusqlite::types::Value>> {
    let mut statement = connection.prepare(sql).unwrap();
    let columns = statement.column_count();
    statement
        .query_map([], |row| {
            (0..columns).map(|column| row.get(column)).collect()
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[derive(Debug, PartialEq)]
struct FileSnapshot {
    bytes: Vec<u8>,
    length: u64,
    modified: Option<std::time::SystemTime>,
    created: Option<std::time::SystemTime>,
    readonly: bool,
}

fn sidecar_path(source: &Path, suffix: &str) -> PathBuf {
    let mut name = source.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

fn source_snapshot(source: &Path) -> Vec<Option<FileSnapshot>> {
    ["", "-wal", "-shm", "-journal"]
        .iter()
        .map(|suffix| {
            let path = sidecar_path(source, suffix);
            match fs::metadata(&path) {
                Ok(metadata) => Some(FileSnapshot {
                    bytes: fs::read(path).unwrap(),
                    length: metadata.len(),
                    modified: metadata.modified().ok(),
                    created: metadata.created().ok(),
                    readonly: metadata.permissions().readonly(),
                }),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => panic!("snapshot failed for {}: {error}", path.display()),
            }
        })
        .collect()
}

#[test]
fn rejects_canonical_source_destination_aliases_before_writing() {
    // Break caught: treating a spelling alias as a separate destination would overwrite the
    // read-only legacy source once the temporary conversion succeeds.
    let directory = tempdir().unwrap();
    let source = create_legacy_project(directory.path());
    let alias = directory.path().join(".").join("legacy.sqlite");
    let source_hash = sha256(&source);

    assert!(convert_legacy(&source, &alias).is_err());
    assert_eq!(sha256(&source), source_hash);
}

fn create_legacy_project(directory: &Path) -> PathBuf {
    let source = directory.join("legacy.sqlite");
    let connection = rusqlite::Connection::open(&source).unwrap();
    connection
        .execute_batch(include_str!("fixtures/legacy_v1.sql"))
        .unwrap();
    drop(connection);
    let photos = directory.join("photos");
    fs::create_dir(&photos).unwrap();
    fs::write(photos.join("readable.png"), one_pixel_png()).unwrap();
    fs::write(photos.join("unreadable.png"), b"not an image").unwrap();
    source
}

fn sha256(path: &Path) -> Vec<u8> {
    Sha256::digest(fs::read(path).unwrap()).to_vec()
}

fn exact_date(year: i32, month: u32, day: u32) -> HistoricalDate {
    HistoricalDate {
        qualifier: DateQualifier::Exact,
        precision: DatePrecision::Day,
        start: Some(DateValue {
            year,
            month: Some(month),
            day: Some(day),
        }),
        end: None,
        calendar: Calendar::Unspecified,
    }
}

fn warning(entity: Uuid, code: &str, field: &str, value: &str) -> ConversionIssue {
    ConversionIssue {
        code: code.into(),
        entity,
        field: field.into(),
        value: value.into(),
    }
}

fn one_pixel_png() -> &'static [u8] {
    &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]
}
