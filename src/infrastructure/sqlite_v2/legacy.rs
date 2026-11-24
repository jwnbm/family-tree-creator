use std::{
    collections::{BTreeSet, HashMap},
    io,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use uuid::Uuid;

use crate::{
    application::{DocumentRepository, RepositoryError},
    core::tree::{
        Event, EventRelation, EventRelationType, Family, FamilyTree, Gender, ParentChild, Person,
        PersonDisplayMode, Spouse,
    },
    domain::{ConversionIssue, IssueSeverity, LegacyConversion, TreeDocument},
};

use super::{SqliteDocumentRepository, backup, import_media, load, schema};

/// The conversion outcome. Warnings are stable, loss-aware records suitable for display to users.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionReport {
    pub persons: usize,
    pub parentages: usize,
    pub unions: usize,
    pub union_participants: usize,
    pub visual_groups: usize,
    pub visual_group_members: usize,
    pub events: usize,
    pub event_participations: usize,
    pub media: usize,
    pub warnings: Vec<ConversionIssue>,
}

/// Inspect the legacy marker through an immutable connection: probing never creates a file,
/// recovers a journal, or mutates the legacy source.
pub fn is_legacy(path: &Path) -> Result<bool, RepositoryError> {
    let uri = immutable_read_uri(path)?;
    let connection = Connection::open_with_flags(
        &uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|source| RepositoryError::Open {
        path: path.into(),
        source,
    })?;
    let exists: bool = connection.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'tree_metadata')", [], |r| r.get(0))
        .map_err(|source| database(path, "inspect legacy schema", source))?;
    if !exists {
        return Ok(false);
    }
    let version: Option<i64> = connection
        .query_row(
            "SELECT schema_version FROM tree_metadata WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|source| database(path, "inspect legacy version", source))?;
    Ok(version == Some(1))
}

/// Converts a v1 SQLite project into a separate v2 SQLite project without mutating `source`.
pub fn convert_legacy(
    source: &Path,
    destination: &Path,
) -> Result<ConversionReport, RepositoryError> {
    if same_path(source, destination) {
        return Err(RepositoryError::SourceDestinationSame {
            source_path: source.to_path_buf(),
            destination: destination.to_path_buf(),
        });
    }

    let legacy = load_legacy_read_only(source)?;
    let (mut document, mut warnings) = LegacyConversion::from_tree(&legacy);
    import_photos(source, &legacy, &mut document, &mut warnings);
    sort_issues(&mut warnings);

    let temporary = backup::temporary_database(destination)?;
    let temporary_path = temporary.path().to_path_buf();
    let result = (|| {
        let repository = SqliteDocumentRepository::new();
        repository.initialize(&temporary_path)?;
        repository.save(&temporary_path, &document)?;
        validate_converted_database(&temporary_path, &document)?;
        backup::replace_database(temporary, destination)
    })();
    // `NamedTempFile` has been closed before validation and replacement. Any failed conversion
    // leaves its sibling temporary file eligible for deletion, never exposed as the destination.
    result.map(|()| report(&document, warnings))
}

fn validate_converted_database(
    path: &Path,
    expected: &TreeDocument,
) -> Result<(), RepositoryError> {
    let mut connection = SqliteDocumentRepository::open_connection(path)?;
    SqliteDocumentRepository::migrate(&mut connection, path)?;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|source| database(path, "read conversion migration version", source))?;
    if version != schema::expected_user_version() {
        return Err(corrupt(
            path,
            "schema",
            "user_version",
            format!(
                "expected {}, found {version}",
                schema::expected_user_version()
            ),
        ));
    }
    foreign_key_check(&connection, path)?;
    let loaded = load::load(&connection, path)?;
    drop(connection);
    if loaded != *expected || !same_counts(&loaded, expected) {
        return Err(corrupt(
            path,
            "document",
            "conversion_validation",
            "converted database did not exactly round-trip the legacy document",
        ));
    }
    if let Some(issue) = loaded
        .validate()
        .into_iter()
        .find(|issue| issue.severity == IssueSeverity::Error)
    {
        return Err(corrupt(path, "document", issue.code, issue.message));
    }
    Ok(())
}

fn same_counts(left: &TreeDocument, right: &TreeDocument) -> bool {
    left.persons.len() == right.persons.len()
        && left.parentages.len() == right.parentages.len()
        && left.unions.len() == right.unions.len()
        && left.union_participants.len() == right.union_participants.len()
        && left.visual_groups.len() == right.visual_groups.len()
        && left.visual_group_members.len() == right.visual_group_members.len()
        && left.events.len() == right.events.len()
        && left.event_participations.len() == right.event_participations.len()
        && left.media.len() == right.media.len()
}

fn foreign_key_check(connection: &Connection, path: &Path) -> Result<(), RepositoryError> {
    let mut statement = connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(|source| database(path, "prepare conversion foreign key check", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "run conversion foreign key check", source))?;
    if let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read conversion foreign key check", source))?
    {
        let table: String = row
            .get(0)
            .map_err(|source| database(path, "read conversion foreign key table", source))?;
        let rowid: i64 = row
            .get(1)
            .map_err(|source| database(path, "read conversion foreign key rowid", source))?;
        let parent: String = row
            .get(2)
            .map_err(|source| database(path, "read conversion foreign key parent", source))?;
        let fkid: i64 = row
            .get(3)
            .map_err(|source| database(path, "read conversion foreign key id", source))?;
        return Err(RepositoryError::IntegrityCheck {
            path: path.into(),
            detail: format!("table={table}, rowid={rowid}, parent={parent}, fkid={fkid}"),
        });
    }
    Ok(())
}

fn import_photos(
    source: &Path,
    legacy: &FamilyTree,
    document: &mut TreeDocument,
    warnings: &mut Vec<ConversionIssue>,
) {
    let mut people: Vec<_> = legacy.persons.values().collect();
    let mut imported = HashMap::new();
    people.sort_unstable_by_key(|person| person.id);
    for person in people {
        let Some(photo_path) = person.photo_path.as_deref().filter(|path| !path.is_empty()) else {
            continue;
        };
        // This layer owns file import, so replace the adapter's generic loss report with
        // the actual outcome (including a cached successful import) for this reference.
        warnings.retain(|issue| {
            !(issue.code == "unsupported_legacy_photo"
                && issue.entity == person.id
                && issue.field == "photo_path"
                && issue.value == photo_path)
        });
        let resolved = resolve_photo_path(source, photo_path);
        let cache_key = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());
        if let Some(id) = imported.get(&cache_key) {
            if let Some(converted) = document.persons.get_mut(&person.id) {
                converted.photo_id = Some(*id);
            }
            continue;
        }
        match import_media(&resolved) {
            Ok(media) => {
                let id = media.id;
                document.media.insert(id, media);
                imported.insert(cache_key, id);
                if let Some(converted) = document.persons.get_mut(&person.id) {
                    converted.photo_id = Some(id);
                }
            }
            Err(error) => warnings.push(photo_issue(person.id, photo_path, &error)),
        }
    }
}

fn resolve_photo_path(source: &Path, photo_path: &str) -> PathBuf {
    let path = Path::new(photo_path);
    if path.is_absolute() {
        path.into()
    } else {
        source.parent().unwrap_or_else(|| Path::new(".")).join(path)
    }
}

fn photo_issue(entity: Uuid, original_path: &str, error: &RepositoryError) -> ConversionIssue {
    let code = match error {
        RepositoryError::Io { source, .. } if source.kind() == io::ErrorKind::NotFound => {
            "missing_photo"
        }
        _ => "unreadable_photo",
    };
    ConversionIssue {
        code: code.into(),
        entity,
        field: "photo_path".into(),
        value: original_path.into(),
    }
}

fn report(document: &TreeDocument, warnings: Vec<ConversionIssue>) -> ConversionReport {
    ConversionReport {
        persons: document.persons.len(),
        parentages: document.parentages.len(),
        unions: document.unions.len(),
        union_participants: document.union_participants.len(),
        visual_groups: document.visual_groups.len(),
        visual_group_members: document.visual_group_members.len(),
        events: document.events.len(),
        event_participations: document.event_participations.len(),
        media: document.media.len(),
        warnings,
    }
}

fn sort_issues(issues: &mut [ConversionIssue]) {
    issues.sort_by(|left, right| {
        (left.entity, &left.field, &left.code, &left.value).cmp(&(
            right.entity,
            &right.field,
            &right.code,
            &right.value,
        ))
    });
}

fn load_legacy_read_only(path: &Path) -> Result<FamilyTree, RepositoryError> {
    let uri = immutable_read_uri(path)?;
    let connection = Connection::open_with_flags(
        &uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|source| RepositoryError::Open {
        path: path.into(),
        source,
    })?;
    let metadata: Option<i64> = connection
        .query_row(
            "SELECT schema_version FROM tree_metadata WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|source| database(path, "read legacy metadata", source))?;
    if metadata != Some(1) {
        return Err(corrupt(
            path,
            "tree_metadata",
            "1",
            format!("expected legacy schema version 1, found {:?}", metadata),
        ));
    }
    let persons = load_persons(&connection, path)?;
    let edges = load_edges(&connection, path)?;
    let spouses = load_spouses(&connection, path)?;
    let families = load_families(&connection, path)?;
    let events = load_events(&connection, path)?;
    let event_relations = load_event_relations(&connection, path)?;
    reject_duplicate_relations(path, &spouses, &event_relations)?;
    drop(connection);
    Ok(FamilyTree {
        persons,
        edges,
        spouses,
        families,
        events,
        event_relations,
    })
}

fn reject_duplicate_relations(
    path: &Path,
    spouses: &[Spouse],
    relations: &[EventRelation],
) -> Result<(), RepositoryError> {
    let mut spouse_pairs = BTreeSet::new();
    for spouse in spouses {
        let pair = if spouse.person1 <= spouse.person2 {
            (spouse.person1, spouse.person2)
        } else {
            (spouse.person2, spouse.person1)
        };
        if !spouse_pairs.insert(pair) {
            return Err(corrupt(
                path,
                "spouses",
                format!("{}:{}", pair.0, pair.1),
                "duplicate legacy spouse relation",
            ));
        }
    }
    let mut event_people = BTreeSet::new();
    for relation in relations {
        if !event_people.insert((relation.event, relation.person)) {
            return Err(corrupt(
                path,
                "event_relations",
                format!("{}:{}", relation.event, relation.person),
                "duplicate legacy event relation",
            ));
        }
    }
    Ok(())
}

pub(super) fn immutable_read_uri(path: &Path) -> Result<String, RepositoryError> {
    #[cfg(windows)]
    if path.to_str().is_none() {
        return Err(RepositoryError::InvalidPath {
            path: path.into(),
            detail: "SQLite URI paths must contain valid Unicode on Windows",
        });
    }
    let absolute = path.canonicalize().map_err(|source| RepositoryError::Io {
        path: path.into(),
        source,
    })?;
    immutable_uri_for_absolute(&absolute)
}

fn immutable_uri_for_absolute(absolute: &Path) -> Result<String, RepositoryError> {
    let path = sqlite_uri_path(absolute)?;
    let mut encoded = String::new();
    for byte in path {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    // Empty URI authority: a UNC path begins with // and therefore needs four slashes.
    // SQLite rejects non-local URI authorities; the server belongs to the path instead.
    Ok(format!("file://{encoded}?mode=ro&immutable=1"))
}

#[cfg(unix)]
fn sqlite_uri_path(path: &Path) -> Result<Vec<u8>, RepositoryError> {
    use std::os::unix::ffi::OsStrExt;
    if !path.is_absolute() {
        return Err(RepositoryError::InvalidPath {
            path: path.into(),
            detail: "expected an absolute SQLite URI path",
        });
    }
    Ok(path.as_os_str().as_bytes().to_vec())
}

#[cfg(windows)]
fn sqlite_uri_path(path: &Path) -> Result<Vec<u8>, RepositoryError> {
    use std::path::{Component, Prefix};
    let invalid = |detail| RepositoryError::InvalidPath {
        path: path.into(),
        detail,
    };
    let text = path
        .to_str()
        .ok_or_else(|| invalid("SQLite URI paths must contain valid Unicode on Windows"))?;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(invalid("expected an absolute drive or UNC path"));
    };
    if !path.is_absolute() {
        return Err(invalid("expected an absolute drive or UNC path"));
    }
    let root = match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => format!("/{}:", char::from(drive)),
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            let server = server
                .to_str()
                .ok_or_else(|| invalid("invalid Unicode UNC server"))?;
            let share = share
                .to_str()
                .ok_or_else(|| invalid("invalid Unicode UNC share"))?;
            format!("//{server}/{share}")
        }
        _ => return Err(invalid("unsupported Windows path prefix for SQLite URI")),
    };
    let prefix_text = prefix
        .as_os_str()
        .to_str()
        .ok_or_else(|| invalid("invalid Unicode path prefix"))?;
    let remainder = text[prefix_text.len()..].replace('\\', "/");
    Ok(format!("{root}{remainder}").into_bytes())
}

#[cfg(not(any(unix, windows)))]
fn sqlite_uri_path(path: &Path) -> Result<Vec<u8>, RepositoryError> {
    Err(RepositoryError::InvalidPath {
        path: path.into(),
        detail: "SQLite URI conversion is unsupported on this platform",
    })
}

fn load_persons(
    connection: &Connection,
    path: &Path,
) -> Result<HashMap<Uuid, Person>, RepositoryError> {
    let mut statement = connection.prepare("SELECT id, name, gender, birth, memo, position_x, position_y, deceased, death, photo_path, display_mode, photo_scale, parent_edge_bend_percent FROM persons ORDER BY id").map_err(|source| database(path, "prepare legacy persons", source))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get(1)?,
                row.get::<_, i64>(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get::<_, i64>(7)?,
                row.get(8)?,
                row.get(9)?,
                row.get::<_, i64>(10)?,
                row.get(11)?,
                row.get(12)?,
            ))
        })
        .map_err(|source| database(path, "query legacy persons", source))?;
    let mut persons = HashMap::new();
    for row in rows {
        let (
            text,
            name,
            gender_value,
            birth,
            memo,
            x,
            y,
            deceased,
            death,
            photo_path,
            display_mode_value,
            photo_scale,
            bend,
        ) = row.map_err(|source| database(path, "read legacy person", source))?;
        let id = id(path, "persons", &text, &text)?;
        let person = Person {
            id,
            name,
            gender: gender(path, &text, gender_value)?,
            birth,
            memo,
            position: (x, y),
            deceased: boolean(path, "persons", &text, "deceased", deceased)?,
            death,
            photo_path,
            display_mode: display_mode(path, &text, display_mode_value)?,
            photo_scale,
            parent_edge_bend_percent: bend,
        };
        if persons.insert(id, person).is_some() {
            return Err(corrupt(path, "persons", text, "duplicate ID"));
        }
    }
    Ok(persons)
}

fn load_edges(connection: &Connection, path: &Path) -> Result<Vec<ParentChild>, RepositoryError> {
    let mut statement = connection.prepare("SELECT parent_id, child_id, kind FROM parent_child_edges ORDER BY parent_id, child_id, kind").map_err(|source| database(path, "prepare legacy parentage", source))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
            ))
        })
        .map_err(|source| database(path, "query legacy parentage", source))?;
    rows.map(|row| {
        let (parent, child, kind) =
            row.map_err(|source| database(path, "read legacy parentage", source))?;
        Ok(ParentChild {
            parent: id(path, "parent_child_edges", &parent, &parent)?,
            child: id(path, "parent_child_edges", &parent, &child)?,
            kind,
        })
    })
    .collect()
}

fn load_spouses(connection: &Connection, path: &Path) -> Result<Vec<Spouse>, RepositoryError> {
    let mut statement = connection.prepare("SELECT person1_id, person2_id, memo FROM spouses ORDER BY person1_id, person2_id, memo").map_err(|source| database(path, "prepare legacy spouses", source))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
            ))
        })
        .map_err(|source| database(path, "query legacy spouses", source))?;
    rows.map(|row| {
        let (first, second, memo) =
            row.map_err(|source| database(path, "read legacy spouse", source))?;
        Ok(Spouse {
            person1: id(path, "spouses", &first, &first)?,
            person2: id(path, "spouses", &first, &second)?,
            memo,
        })
    })
    .collect()
}

fn load_families(connection: &Connection, path: &Path) -> Result<Vec<Family>, RepositoryError> {
    let mut statement = connection
        .prepare("SELECT id, name, color_r, color_g, color_b FROM families ORDER BY id")
        .map_err(|source| database(path, "prepare legacy families", source))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<i64>>(4)?,
            ))
        })
        .map_err(|source| database(path, "query legacy families", source))?;
    let mut families = Vec::new();
    for row in rows {
        let (text, name, red, green, blue) =
            row.map_err(|source| database(path, "read legacy family", source))?;
        let color = color(path, "families", &text, red, green, blue)?;
        families.push(Family {
            id: id(path, "families", &text, &text)?,
            name,
            members: Vec::new(),
            color,
        });
    }
    let mut indexes = HashMap::new();
    for (index, family) in families.iter().enumerate() {
        indexes.insert(family.id, index);
    }
    let mut statement = connection
        .prepare("SELECT family_id, person_id FROM family_members ORDER BY family_id, person_id")
        .map_err(|source| database(path, "prepare legacy family members", source))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|source| database(path, "query legacy family members", source))?;
    for row in rows {
        let (family, person) =
            row.map_err(|source| database(path, "read legacy family member", source))?;
        let family = id(path, "family_members", &family, &family)?;
        let person = id(path, "family_members", &family.to_string(), &person)?;
        let Some(index) = indexes.get(&family) else {
            return Err(corrupt(
                path,
                "family_members",
                family.to_string(),
                "references unknown family",
            ));
        };
        families[*index].members.push(person);
    }
    Ok(families)
}

fn load_events(
    connection: &Connection,
    path: &Path,
) -> Result<HashMap<Uuid, Event>, RepositoryError> {
    let mut statement = connection.prepare("SELECT id, name, date, description, position_x, position_y, color_r, color_g, color_b FROM events ORDER BY id").map_err(|source| database(path, "prepare legacy events", source))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
            ))
        })
        .map_err(|source| database(path, "query legacy events", source))?;
    let mut events = HashMap::new();
    for row in rows {
        let (text, name, date, description, x, y, red, green, blue) =
            row.map_err(|source| database(path, "read legacy event", source))?;
        let id = id(path, "events", &text, &text)?;
        let event = Event {
            id,
            name,
            date,
            description,
            position: (x, y),
            color: (red, green, blue),
        };
        if events.insert(id, event).is_some() {
            return Err(corrupt(path, "events", text, "duplicate ID"));
        }
    }
    Ok(events)
}

fn load_event_relations(
    connection: &Connection,
    path: &Path,
) -> Result<Vec<EventRelation>, RepositoryError> {
    let mut statement = connection.prepare("SELECT event_id, person_id, relation_type, memo FROM event_relations ORDER BY event_id, person_id, relation_type, memo").map_err(|source| database(path, "prepare legacy event relations", source))?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get(3)?,
            ))
        })
        .map_err(|source| database(path, "query legacy event relations", source))?;
    rows.map(|row| {
        let (event, person, relation_type_value, memo) =
            row.map_err(|source| database(path, "read legacy event relation", source))?;
        Ok(EventRelation {
            event: id(path, "event_relations", &event, &event)?,
            person: id(path, "event_relations", &event, &person)?,
            relation_type: relation_type(path, &event, relation_type_value)?,
            memo,
        })
    })
    .collect()
}

fn id(
    path: &Path,
    table: &'static str,
    row_key: &str,
    value: &str,
) -> Result<Uuid, RepositoryError> {
    value.parse().map_err(|error| {
        corrupt(
            path,
            table,
            row_key,
            format!("invalid UUID {value}: {error}"),
        )
    })
}
fn boolean(
    path: &Path,
    table: &'static str,
    row_key: &str,
    field: &str,
    value: i64,
) -> Result<bool, RepositoryError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(corrupt(
            path,
            table,
            row_key,
            format!("{field} must be 0 or 1"),
        )),
    }
}
fn gender(path: &Path, row_key: &str, value: i64) -> Result<Gender, RepositoryError> {
    match value {
        0 => Ok(Gender::Male),
        1 => Ok(Gender::Female),
        2 => Ok(Gender::Unknown),
        _ => Err(corrupt(path, "persons", row_key, "invalid gender")),
    }
}
fn display_mode(
    path: &Path,
    row_key: &str,
    value: i64,
) -> Result<PersonDisplayMode, RepositoryError> {
    match value {
        0 => Ok(PersonDisplayMode::NameOnly),
        1 => Ok(PersonDisplayMode::NameAndPhoto),
        _ => Err(corrupt(path, "persons", row_key, "invalid display mode")),
    }
}
fn relation_type(
    path: &Path,
    row_key: &str,
    value: i64,
) -> Result<EventRelationType, RepositoryError> {
    match value {
        0 => Ok(EventRelationType::Line),
        1 => Ok(EventRelationType::ArrowToPerson),
        2 => Ok(EventRelationType::ArrowToEvent),
        _ => Err(corrupt(
            path,
            "event_relations",
            row_key,
            "invalid relation type",
        )),
    }
}
fn color(
    path: &Path,
    table: &'static str,
    row_key: &str,
    red: Option<i64>,
    green: Option<i64>,
    blue: Option<i64>,
) -> Result<Option<(u8, u8, u8)>, RepositoryError> {
    match (red, green, blue) {
        (None, None, None) => Ok(None),
        (Some(red), Some(green), Some(blue)) => Ok(Some((
            u8::try_from(red).map_err(|_| corrupt(path, table, row_key, "invalid red color"))?,
            u8::try_from(green)
                .map_err(|_| corrupt(path, table, row_key, "invalid green color"))?,
            u8::try_from(blue).map_err(|_| corrupt(path, table, row_key, "invalid blue color"))?,
        ))),
        _ => Err(corrupt(path, table, row_key, "partial color")),
    }
}
pub(crate) fn same_path(left: &Path, right: &Path) -> bool {
    left == right
        || matches!((file_identity(left), file_identity(right)), (Some(left), Some(right)) if left == right)
        || matches!((left.canonicalize(), right.canonicalize()), (Ok(left), Ok(right)) if left == right)
}

#[cfg(unix)]
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;

    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };

    // Rust 1.92's MetadataExt volume/file-index accessors are still unstable.
    // Query the same stable Windows metadata through a live, read-only file handle.
    let file = std::fs::File::open(path).ok()?;
    let mut information = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: file owns a valid handle for the duration of the call; information points
    // to writable, correctly aligned storage and is only read after API success.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), information.as_mut_ptr()) } == 0 {
        return None;
    }
    // SAFETY: the successful call initialized the complete structure.
    let information = unsafe { information.assume_init() };
    Some((
        u64::from(information.dwVolumeSerialNumber),
        (u64::from(information.nFileIndexHigh) << 32) | u64::from(information.nFileIndexLow),
    ))
}

#[cfg(not(any(unix, windows)))]
fn file_identity(_path: &Path) -> Option<(u64, u64)> {
    None
}
fn database(path: &Path, operation: &'static str, source: rusqlite::Error) -> RepositoryError {
    RepositoryError::Database {
        path: path.into(),
        operation,
        source,
    }
}
fn corrupt(
    path: &Path,
    table: &'static str,
    row_key: impl Into<String>,
    detail: impl Into<String>,
) -> RepositoryError {
    RepositoryError::CorruptData {
        path: path.into(),
        table,
        row_key: row_key.into(),
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn immutable_uri_preserves_windows_drive_and_unc_roots() {
        // Break caught: removing the extended prefix from UNC paths loses the network root.
        for (path, expected) in [
            (
                r"\\?\UNC\server\share name\family #?%&=+.sqlite",
                "file:////server/share%20name/family%20%23%3F%25%26%3D%2B.sqlite?mode=ro&immutable=1",
            ),
            (
                r"C:\family trees\日本 #?%.sqlite",
                "file:///C:/family%20trees/%E6%97%A5%E6%9C%AC%20%23%3F%25.sqlite?mode=ro&immutable=1",
            ),
            (
                r"\\?\C:\family trees\日本 #?%.sqlite",
                "file:///C:/family%20trees/%E6%97%A5%E6%9C%AC%20%23%3F%25.sqlite?mode=ro&immutable=1",
            ),
            (
                r"\\server\share name\family #?%.sqlite",
                "file:////server/share%20name/family%20%23%3F%25.sqlite?mode=ro&immutable=1",
            ),
        ] {
            assert_eq!(
                immutable_uri_for_absolute(Path::new(path)).unwrap(),
                expected,
                "{path}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn immutable_uri_rejects_unpaired_windows_surrogates() {
        // Break caught: lossy UTF-16 conversion can open a different file name.
        use std::os::windows::ffi::OsStringExt;
        let path = PathBuf::from(std::ffi::OsString::from_wide(&[
            b'C' as u16,
            b':' as u16,
            b'\\' as u16,
            0xD800,
        ]));
        for result in [immutable_uri_for_absolute(&path), immutable_read_uri(&path)] {
            assert!(
                matches!(result, Err(RepositoryError::InvalidPath { path: actual, .. }) if actual == path)
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn immutable_uri_preserves_literal_unix_backslashes_and_non_utf8_bytes() {
        // Break caught: Unix backslashes are filename bytes, and non-UTF8 names are valid.
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(
            b"/tmp/tree\\name \xff#?%&=+.sqlite",
        ));
        assert_eq!(
            immutable_uri_for_absolute(path).unwrap(),
            "file:///tmp/tree%5Cname%20%FF%23%3F%25%26%3D%2B.sqlite?mode=ro&immutable=1"
        );
    }
}
