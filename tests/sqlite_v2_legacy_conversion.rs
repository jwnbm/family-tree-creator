use std::{
    fs,
    path::{Path, PathBuf},
};

use family_tree_creator::{
    application::DocumentRepository,
    domain::{EventLineDirection, ParentageKind},
    infrastructure::sqlite_v2::{convert_legacy, SqliteDocumentRepository},
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;
use uuid::Uuid;

const ADA: Uuid = Uuid::from_u128(1);
const BABBAGE: Uuid = Uuid::from_u128(2);
const CHILD: Uuid = Uuid::from_u128(3);
const EVENT: Uuid = Uuid::from_u128(0x20);

#[test]
fn converts_a_read_only_legacy_project_without_losing_supported_data() {
    // Break caught: using the v1 repository would initialize/write the source; skipping the
    // domain adapter would lose spouse normalization, dates, directions, and relationship data.
    let directory = tempdir().unwrap();
    let source = create_legacy_project(directory.path());
    let destination = directory.path().join("converted.sqlite");
    let source_hash = sha256(&source);

    let report = convert_legacy(&source, &destination).unwrap();

    assert_eq!(sha256(&source), source_hash);
    assert_eq!(report.persons, 3);
    assert_eq!(report.parentages, 1);
    assert_eq!(report.unions, 1);
    assert_eq!(report.union_participants, 2);
    assert_eq!(report.visual_groups, 1);
    assert_eq!(report.visual_group_members, 2);
    assert_eq!(report.events, 1);
    assert_eq!(report.event_participations, 3);
    assert_eq!(report.media, 1);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.code == "missing_photo"));
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.code == "unreadable_photo"));
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.code == "invalid_legacy_date"));
    assert!(report.warnings.windows(2).all(|pair| {
        (
            pair[0].entity,
            &pair[0].field,
            &pair[0].code,
            &pair[0].value,
        ) <= (
            pair[1].entity,
            &pair[1].field,
            &pair[1].code,
            &pair[1].value,
        )
    }));

    let document = SqliteDocumentRepository::new().load(&destination).unwrap();
    assert_eq!(document.persons[&ADA].position.x, 11.5);
    assert!(document.persons[&ADA].deceased);
    assert_eq!(
        document.persons[&ADA].legacy_display_mode,
        family_tree_creator::domain::LegacyDisplayMode::NameAndPhoto
    );
    assert_eq!(document.persons[&ADA].legacy_photo_scale, 1.25);
    assert_eq!(document.persons[&ADA].legacy_parent_edge_bend_percent, 40.0);
    assert!(document.persons[&ADA].photo_id.is_some());
    assert_eq!(document.persons[&BABBAGE].photo_id, None);
    assert_eq!(
        document.persons[&CHILD].legacy_birth_date_raw.as_deref(),
        Some("not-a-date")
    );
    assert_eq!(
        document.parentages.values().next().unwrap().kind,
        ParentageKind::Adoptive
    );
    assert_eq!(document.unions.len(), 1);
    assert_eq!(
        document
            .union_participants
            .iter()
            .map(|participant| participant.person)
            .collect::<Vec<_>>(),
        vec![ADA, BABBAGE]
    );
    assert_eq!(
        document.event_participations[&family_tree_creator::domain::EventParticipationKey {
            event: EVENT,
            person: BABBAGE
        }]
            .direction,
        EventLineDirection::ArrowToPerson
    );
    assert_eq!(
        document.event_participations[&family_tree_creator::domain::EventParticipationKey {
            event: EVENT,
            person: CHILD
        }]
            .direction,
        EventLineDirection::ArrowToEvent
    );
    assert!(document
        .validate()
        .iter()
        .all(|issue| issue.severity != family_tree_creator::domain::IssueSeverity::Error));
    let connection = rusqlite::Connection::open(&destination).unwrap();
    assert_eq!(
        connection
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert!(connection
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query([])
        .unwrap()
        .next()
        .unwrap()
        .is_none());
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
    let absent = directory.path().join("absent.sqlite");

    assert!(convert_legacy(&source, &absent).is_err());
    assert!(!absent.exists());
    assert_eq!(sha256(&source), source_hash);

    let existing = directory.path().join("existing.sqlite");
    fs::write(&existing, b"existing destination bytes").unwrap();
    assert!(convert_legacy(&source, &existing).is_err());
    assert_eq!(fs::read(existing).unwrap(), b"existing destination bytes");
    assert_eq!(sha256(&source), source_hash);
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

fn one_pixel_png() -> &'static [u8] {
    &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]
}
