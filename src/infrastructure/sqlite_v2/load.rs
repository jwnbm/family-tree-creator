use std::path::Path;

use rusqlite::Connection;
use uuid::Uuid;

use crate::{
    application::RepositoryError,
    domain::{
        Event, EventLineDirection, EventParticipation, EventParticipationKey, Gender,
        IssueSeverity, LegacyDisplayMode, Media, Parentage, ParentageKind, Person, RgbColor,
        TreeDocument, Union, UnionKind, UnionParticipant, VisualGroup, VisualGroupMember,
        geometry::Point,
    },
};

use super::date_columns::read_date;

pub(super) fn snapshot(
    connection: &mut Connection,
    path: &Path,
) -> Result<TreeDocument, RepositoryError> {
    let transaction = connection
        .transaction()
        .map_err(|source| database(path, "begin load transaction", source))?;
    let document = load(&transaction, path)?;
    transaction
        .commit()
        .map_err(|source| database(path, "commit load transaction", source))?;
    Ok(document)
}

pub(crate) fn load(connection: &Connection, path: &Path) -> Result<TreeDocument, RepositoryError> {
    let mut document = TreeDocument::default();
    load_media(connection, path, &mut document)?;
    load_persons(connection, path, &mut document)?;
    load_unions(connection, path, &mut document)?;
    load_groups(connection, path, &mut document)?;
    load_events(connection, path, &mut document)?;
    load_parentages(connection, path, &mut document)?;
    load_union_participants(connection, path, &mut document)?;
    load_group_members(connection, path, &mut document)?;
    load_event_participations(connection, path, &mut document)?;
    if let Some(issue) = document
        .validate()
        .into_iter()
        .find(|issue| issue.severity == IssueSeverity::Error)
    {
        return Err(corrupt(
            path,
            "document",
            issue
                .entity_ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(":"),
            issue.message,
        ));
    }
    Ok(document)
}

fn load_media(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let mut statement = connection
        .prepare("SELECT id, filename, mime_type, data FROM media ORDER BY id")
        .map_err(|source| database(path, "prepare media query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query media", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read media row", source))?
    {
        let key: String = row
            .get(0)
            .map_err(|source| database(path, "decode media key", source))?;
        let id = parse_id(path, "media", &key, &key)?;
        let media = Media {
            id,
            filename: field(row.get(1), path, "media", &key, "filename")?,
            mime_type: field(row.get(2), path, "media", &key, "mime type")?,
            bytes: field(row.get::<_, Vec<u8>>(3), path, "media", &key, "data")?.into(),
        };
        if document.media.insert(id, media).is_some() {
            return Err(corrupt(path, "media", key, "duplicate media ID"));
        }
    }
    Ok(())
}

fn load_persons(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let sql = "SELECT id, name, gender, birth_present, birth_qualifier, birth_precision, birth_start_year, birth_start_month, birth_start_day, birth_end_year, birth_end_month, birth_end_day, birth_calendar, death_present, death_qualifier, death_precision, death_start_year, death_start_month, death_start_day, death_end_year, death_end_month, death_end_day, death_calendar, deceased, memo, position_x, position_y, photo_id, legacy_display_mode, legacy_photo_scale, legacy_parent_edge_bend_percent, legacy_birth_date_raw, legacy_death_date_raw, alive_confirmed_year, writing_mode FROM persons ORDER BY id";
    let mut statement = connection
        .prepare(sql)
        .map_err(|source| database(path, "prepare persons query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query persons", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read person row", source))?
    {
        let key: String = row
            .get(0)
            .map_err(|source| database(path, "decode person key", source))?;
        let id = parse_id(path, "persons", &key, &key)?;
        let photo_text: Option<String> = field(row.get(27), path, "persons", &key, "photo id")?;
        let photo_id = photo_text
            .as_deref()
            .map(|value| parse_id(path, "persons", &key, value))
            .transpose()?;
        if let Some(photo) = photo_id.filter(|photo| !document.media.contains_key(photo)) {
            return Err(corrupt(
                path,
                "persons",
                key,
                format!("photo references missing media {photo}"),
            ));
        }
        let person = Person {
            writing_mode: match field::<String>(row.get(34), path, "persons", &key, "writing mode")?
                .as_str()
            {
                "horizontal" => crate::domain::WritingMode::Horizontal,
                "vertical" => crate::domain::WritingMode::Vertical,
                _ => return Err(corrupt(path, "persons", &key, "invalid writing mode")),
            },
            alive_confirmed_year: field(
                row.get(33),
                path,
                "persons",
                &key,
                "confirmed alive year",
            )?,
            id,
            name: field(row.get(1), path, "persons", &key, "name")?,
            gender: parse_gender(
                path,
                &key,
                &field::<String>(row.get(2), path, "persons", &key, "gender")?,
            )?,
            birth: date(row, 3, path, "persons", &key)?,
            death: date(row, 13, path, "persons", &key)?,
            deceased: parse_bool(
                path,
                "persons",
                &key,
                field(row.get(23), path, "persons", &key, "deceased")?,
            )?,
            memo: field(row.get(24), path, "persons", &key, "memo")?,
            position: Point {
                x: field(row.get(25), path, "persons", &key, "position x")?,
                y: field(row.get(26), path, "persons", &key, "position y")?,
            },
            photo_id,
            legacy_display_mode: parse_legacy_display_mode(
                path,
                &key,
                &field::<String>(row.get(28), path, "persons", &key, "legacy display mode")?,
            )?,
            legacy_photo_scale: field(row.get(29), path, "persons", &key, "legacy photo scale")?,
            legacy_parent_edge_bend_percent: field(
                row.get(30),
                path,
                "persons",
                &key,
                "legacy parent edge bend percent",
            )?,
            legacy_birth_date_raw: field(
                row.get(31),
                path,
                "persons",
                &key,
                "legacy raw birth date",
            )?,
            legacy_death_date_raw: field(
                row.get(32),
                path,
                "persons",
                &key,
                "legacy raw death date",
            )?,
        };
        if document.persons.insert(id, person).is_some() {
            return Err(corrupt(path, "persons", key, "duplicate person ID"));
        }
    }
    Ok(())
}

fn load_unions(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let sql = "SELECT id, kind, custom_kind, started_present, started_qualifier, started_precision, started_start_year, started_start_month, started_start_day, started_end_year, started_end_month, started_end_day, started_calendar, ended_present, ended_qualifier, ended_precision, ended_start_year, ended_start_month, ended_start_day, ended_end_year, ended_end_month, ended_end_day, ended_calendar, ended_reason, note FROM unions ORDER BY id";
    let mut statement = connection
        .prepare(sql)
        .map_err(|source| database(path, "prepare unions query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query unions", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read union row", source))?
    {
        let key: String = field(row.get(0), path, "unions", "<unknown>", "id")?;
        let id = parse_id(path, "unions", &key, &key)?;
        let kind = parse_union_kind(
            path,
            &key,
            &field::<String>(row.get(1), path, "unions", &key, "kind")?,
            field(row.get(2), path, "unions", &key, "custom kind")?,
        )?;
        let union = Union {
            id,
            kind,
            started: date(row, 3, path, "unions", &key)?,
            ended: date(row, 13, path, "unions", &key)?,
            ended_reason: field(row.get(23), path, "unions", &key, "ended reason")?,
            note: field(row.get(24), path, "unions", &key, "note")?,
        };
        if document.unions.insert(id, union).is_some() {
            return Err(corrupt(path, "unions", key, "duplicate union ID"));
        }
    }
    Ok(())
}

fn load_groups(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let mut statement = connection
        .prepare(
            "SELECT id, name, color_red, color_green, color_blue FROM visual_groups ORDER BY id",
        )
        .map_err(|source| database(path, "prepare visual groups query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query visual groups", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read visual group row", source))?
    {
        let key: String = field(row.get(0), path, "visual_groups", "<unknown>", "id")?;
        let id = parse_id(path, "visual_groups", &key, &key)?;
        let red: Option<u8> = field(row.get(2), path, "visual_groups", &key, "color red")?;
        let green: Option<u8> = field(row.get(3), path, "visual_groups", &key, "color green")?;
        let blue: Option<u8> = field(row.get(4), path, "visual_groups", &key, "color blue")?;
        let color = match (red, green, blue) {
            (None, None, None) => None,
            (Some(red), Some(green), Some(blue)) => Some(RgbColor { red, green, blue }),
            _ => {
                return Err(corrupt(
                    path,
                    "visual_groups",
                    key,
                    "partial color components",
                ));
            }
        };
        if document
            .visual_groups
            .insert(
                id,
                VisualGroup {
                    id,
                    name: field(row.get(1), path, "visual_groups", &key, "name")?,
                    color,
                },
            )
            .is_some()
        {
            return Err(corrupt(
                path,
                "visual_groups",
                key,
                "duplicate visual group ID",
            ));
        }
    }
    Ok(())
}

fn load_events(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let sql = "SELECT id, name, occurred_present, occurred_qualifier, occurred_precision, occurred_start_year, occurred_start_month, occurred_start_day, occurred_end_year, occurred_end_month, occurred_end_day, occurred_calendar, description, position_x, position_y, color_red, color_green, color_blue, legacy_date_raw FROM events ORDER BY id";
    let mut statement = connection
        .prepare(sql)
        .map_err(|source| database(path, "prepare events query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query events", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read event row", source))?
    {
        let key: String = field(row.get(0), path, "events", "<unknown>", "id")?;
        let id = parse_id(path, "events", &key, &key)?;
        let event = Event {
            id,
            name: field(row.get(1), path, "events", &key, "name")?,
            occurred: date(row, 2, path, "events", &key)?,
            legacy_date_raw: field(row.get(18), path, "events", &key, "legacy raw date")?,
            description: field(row.get(12), path, "events", &key, "description")?,
            position: Point {
                x: field(row.get(13), path, "events", &key, "position x")?,
                y: field(row.get(14), path, "events", &key, "position y")?,
            },
            color: RgbColor {
                red: field(row.get(15), path, "events", &key, "color red")?,
                green: field(row.get(16), path, "events", &key, "color green")?,
                blue: field(row.get(17), path, "events", &key, "color blue")?,
            },
        };
        if document.events.insert(id, event).is_some() {
            return Err(corrupt(path, "events", key, "duplicate event ID"));
        }
    }
    Ok(())
}

fn load_parentages(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let sql = "SELECT id, parent_id, child_id, kind, custom_kind, valid_from_present, valid_from_qualifier, valid_from_precision, valid_from_start_year, valid_from_start_month, valid_from_start_day, valid_from_end_year, valid_from_end_month, valid_from_end_day, valid_from_calendar, valid_to_present, valid_to_qualifier, valid_to_precision, valid_to_start_year, valid_to_start_month, valid_to_start_day, valid_to_end_year, valid_to_end_month, valid_to_end_day, valid_to_calendar, note, union_id FROM parentages ORDER BY id";
    let mut statement = connection
        .prepare(sql)
        .map_err(|source| database(path, "prepare parentages query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query parentages", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read parentage row", source))?
    {
        let key: String = field(row.get(0), path, "parentages", "<unknown>", "id")?;
        let id = parse_id(path, "parentages", &key, &key)?;
        let parent = parse_id(
            path,
            "parentages",
            &key,
            &field::<String>(row.get(1), path, "parentages", &key, "parent id")?,
        )?;
        let child = parse_id(
            path,
            "parentages",
            &key,
            &field::<String>(row.get(2), path, "parentages", &key, "child id")?,
        )?;
        let union_text: Option<String> = field(row.get(26), path, "parentages", &key, "union id")?;
        let union = union_text
            .as_deref()
            .map(|value| parse_id(path, "parentages", &key, value))
            .transpose()?;
        if !document.persons.contains_key(&parent) || !document.persons.contains_key(&child) {
            return Err(corrupt(
                path,
                "parentages",
                key,
                "parentage references missing person",
            ));
        }
        if union.is_some_and(|value| !document.unions.contains_key(&value)) {
            return Err(corrupt(
                path,
                "parentages",
                key,
                "parentage references missing union",
            ));
        }
        let parentage = Parentage {
            id,
            parent,
            child,
            kind: parse_parentage_kind(
                path,
                &key,
                &field::<String>(row.get(3), path, "parentages", &key, "kind")?,
                field(row.get(4), path, "parentages", &key, "custom kind")?,
            )?,
            valid_from: date(row, 5, path, "parentages", &key)?,
            valid_to: date(row, 15, path, "parentages", &key)?,
            note: field(row.get(25), path, "parentages", &key, "note")?,
            union,
        };
        if document.parentages.insert(id, parentage).is_some() {
            return Err(corrupt(path, "parentages", key, "duplicate parentage ID"));
        }
    }
    Ok(())
}

fn load_union_participants(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let mut statement = connection
        .prepare("SELECT union_id, person_id FROM union_participants ORDER BY union_id, person_id")
        .map_err(|source| database(path, "prepare union participants query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query union participants", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read union participant row", source))?
    {
        let union_text: String = field(
            row.get(0),
            path,
            "union_participants",
            "<unknown>",
            "union id",
        )?;
        let person_text: String = field(
            row.get(1),
            path,
            "union_participants",
            &union_text,
            "person id",
        )?;
        let key = format!("{union_text}:{person_text}");
        let union = parse_id(path, "union_participants", &key, &union_text)?;
        let person = parse_id(path, "union_participants", &key, &person_text)?;
        if !document.unions.contains_key(&union) || !document.persons.contains_key(&person) {
            return Err(corrupt(
                path,
                "union_participants",
                key,
                "participant references missing owner",
            ));
        }
        if !document
            .union_participants
            .insert(UnionParticipant { union, person })
        {
            return Err(corrupt(
                path,
                "union_participants",
                key,
                "duplicate participant",
            ));
        }
    }
    Ok(())
}
fn load_group_members(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let mut statement = connection.prepare("SELECT visual_group_id, person_id FROM visual_group_members ORDER BY visual_group_id, person_id").map_err(|source| database(path, "prepare visual group members query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query visual group members", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read visual group member row", source))?
    {
        let group_text: String = field(
            row.get(0),
            path,
            "visual_group_members",
            "<unknown>",
            "group id",
        )?;
        let person_text: String = field(
            row.get(1),
            path,
            "visual_group_members",
            &group_text,
            "person id",
        )?;
        let key = format!("{group_text}:{person_text}");
        let group = parse_id(path, "visual_group_members", &key, &group_text)?;
        let person = parse_id(path, "visual_group_members", &key, &person_text)?;
        if !document.visual_groups.contains_key(&group) || !document.persons.contains_key(&person) {
            return Err(corrupt(
                path,
                "visual_group_members",
                key,
                "member references missing owner",
            ));
        }
        if !document
            .visual_group_members
            .insert(VisualGroupMember { group, person })
        {
            return Err(corrupt(
                path,
                "visual_group_members",
                key,
                "duplicate member",
            ));
        }
    }
    Ok(())
}
fn load_event_participations(
    connection: &Connection,
    path: &Path,
    document: &mut TreeDocument,
) -> Result<(), RepositoryError> {
    let mut statement = connection.prepare("SELECT event_id, person_id, direction, note FROM event_participations ORDER BY event_id, person_id").map_err(|source| database(path, "prepare event participations query", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "query event participations", source))?;
    while let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read event participation row", source))?
    {
        let event_text: String = field(
            row.get(0),
            path,
            "event_participations",
            "<unknown>",
            "event id",
        )?;
        let person_text: String = field(
            row.get(1),
            path,
            "event_participations",
            &event_text,
            "person id",
        )?;
        let key = format!("{event_text}:{person_text}");
        let event = parse_id(path, "event_participations", &key, &event_text)?;
        let person = parse_id(path, "event_participations", &key, &person_text)?;
        if !document.events.contains_key(&event) || !document.persons.contains_key(&person) {
            return Err(corrupt(
                path,
                "event_participations",
                key,
                "participation references missing owner",
            ));
        }
        let participation = EventParticipation {
            event,
            person,
            direction: parse_direction(
                path,
                &key,
                &field::<String>(row.get(2), path, "event_participations", &key, "direction")?,
            )?,
            note: field(row.get(3), path, "event_participations", &key, "note")?,
        };
        if document
            .event_participations
            .insert(EventParticipationKey { event, person }, participation)
            .is_some()
        {
            return Err(corrupt(
                path,
                "event_participations",
                key,
                "duplicate participation",
            ));
        }
    }
    Ok(())
}

fn date(
    row: &rusqlite::Row<'_>,
    offset: usize,
    path: &Path,
    table: &'static str,
    key: &str,
) -> Result<Option<crate::domain::date::HistoricalDate>, RepositoryError> {
    read_date(row, offset).map_err(|source| corrupt(path, table, key, source.to_string()))
}
fn field<T: rusqlite::types::FromSql>(
    value: rusqlite::Result<T>,
    path: &Path,
    table: &'static str,
    key: &str,
    name: &str,
) -> Result<T, RepositoryError> {
    value.map_err(|source| corrupt(path, table, key, format!("invalid {name}: {source}")))
}
fn parse_id(
    path: &Path,
    table: &'static str,
    key: &str,
    value: &str,
) -> Result<Uuid, RepositoryError> {
    value
        .parse()
        .map_err(|source| corrupt(path, table, key, format!("invalid UUID {value}: {source}")))
}
fn parse_bool(
    path: &Path,
    table: &'static str,
    key: &str,
    value: i64,
) -> Result<bool, RepositoryError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(corrupt(path, table, key, "boolean must be 0 or 1")),
    }
}
fn parse_gender(path: &Path, key: &str, value: &str) -> Result<Gender, RepositoryError> {
    match value {
        "male" => Ok(Gender::Male),
        "female" => Ok(Gender::Female),
        "non_binary" => Ok(Gender::NonBinary),
        "unknown" => Ok(Gender::Unknown),
        _ => Err(corrupt(path, "persons", key, "invalid gender")),
    }
}
fn parse_legacy_display_mode(
    path: &Path,
    key: &str,
    value: &str,
) -> Result<LegacyDisplayMode, RepositoryError> {
    match value {
        "name_only" => Ok(LegacyDisplayMode::NameOnly),
        "name_and_photo" => Ok(LegacyDisplayMode::NameAndPhoto),
        _ => Err(corrupt(path, "persons", key, "invalid legacy display mode")),
    }
}
fn parse_union_kind(
    path: &Path,
    key: &str,
    value: &str,
    custom: Option<String>,
) -> Result<UnionKind, RepositoryError> {
    match (value, custom) {
        ("marriage", None) => Ok(UnionKind::Marriage),
        ("partnership", None) => Ok(UnionKind::Partnership),
        ("custom", Some(value)) => Ok(UnionKind::Custom(value)),
        _ => Err(corrupt(
            path,
            "unions",
            key,
            "invalid union kind/custom kind",
        )),
    }
}
fn parse_parentage_kind(
    path: &Path,
    key: &str,
    value: &str,
    custom: Option<String>,
) -> Result<ParentageKind, RepositoryError> {
    match (value, custom) {
        ("biological", None) => Ok(ParentageKind::Biological),
        ("adoptive", None) => Ok(ParentageKind::Adoptive),
        ("foster", None) => Ok(ParentageKind::Foster),
        ("step", None) => Ok(ParentageKind::Step),
        ("guardian", None) => Ok(ParentageKind::Guardian),
        ("unknown", None) => Ok(ParentageKind::Unknown),
        ("custom", Some(value)) => Ok(ParentageKind::Custom(value)),
        _ => Err(corrupt(
            path,
            "parentages",
            key,
            "invalid parentage kind/custom kind",
        )),
    }
}
fn parse_direction(
    path: &Path,
    key: &str,
    value: &str,
) -> Result<EventLineDirection, RepositoryError> {
    match value {
        "line" => Ok(EventLineDirection::Line),
        "arrow_to_person" => Ok(EventLineDirection::ArrowToPerson),
        "arrow_to_event" => Ok(EventLineDirection::ArrowToEvent),
        _ => Err(corrupt(
            path,
            "event_participations",
            key,
            "invalid direction",
        )),
    }
}
fn database(path: &Path, operation: &'static str, source: rusqlite::Error) -> RepositoryError {
    RepositoryError::Database {
        path: path.to_path_buf(),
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
        path: path.to_path_buf(),
        table,
        row_key: row_key.into(),
        detail: detail.into(),
    }
}
