use std::path::Path;

use rusqlite::{Connection, Transaction, TransactionBehavior, params_from_iter, types::Value};

use crate::{
    application::RepositoryError,
    domain::{
        EventLineDirection, Gender, IssueSeverity, LegacyDisplayMode, ParentageKind, TreeDocument,
        UnionKind,
    },
};

use super::{date_columns::bind_date, load, reconcile};

pub(crate) fn save(
    connection: &mut Connection,
    path: &Path,
    document: &TreeDocument,
    expected: Option<&TreeDocument>,
) -> Result<(), RepositoryError> {
    validate_document(path, document)?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|source| database(path, "begin save transaction", source))?;
    if let Some(expected) = expected
        && load::load(&transaction, path)? != *expected
    {
        return Err(RepositoryError::SaveConflict { path: path.into() });
    }
    reconcile::sync(&transaction, path, document)?;
    transaction
        .commit()
        .map_err(|source| database(path, "commit save transaction", source))
}

fn validate_document(path: &Path, document: &TreeDocument) -> Result<(), RepositoryError> {
    if let Some(issue) = document
        .validate()
        .into_iter()
        .find(|issue| issue.severity == IssueSeverity::Error)
    {
        return Err(RepositoryError::CorruptData {
            path: path.to_path_buf(),
            table: "document",
            row_key: issue
                .entity_ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(":"),
            detail: issue.message,
        });
    }
    Ok(())
}

pub(crate) fn insert_metadata(
    transaction: &Transaction<'_>,
    path: &Path,
) -> Result<(), RepositoryError> {
    execute(
        transaction,
        path,
        "upsert project metadata",
        "INSERT INTO project_metadata (singleton) VALUES (1) ON CONFLICT(singleton) DO NOTHING",
        vec![],
    )
}

pub(crate) fn insert_media(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    const SQL: &str = "INSERT INTO media (id, filename, mime_type, data) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(id) DO UPDATE SET filename = excluded.filename, mime_type = excluded.mime_type, data = excluded.data";
    for media in document.media.values() {
        transaction
            .execute(
                SQL,
                rusqlite::params![
                    media.id.to_string(),
                    &media.filename,
                    &media.mime_type,
                    media.bytes.as_ref()
                ],
            )
            .map_err(|source| database(path, "upsert media", source))?;
    }
    Ok(())
}

pub(crate) fn insert_persons(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    const SQL: &str = "INSERT INTO persons (id, name, gender, birth_present, birth_qualifier, birth_precision, birth_start_year, birth_start_month, birth_start_day, birth_end_year, birth_end_month, birth_end_day, birth_calendar, death_present, death_qualifier, death_precision, death_start_year, death_start_month, death_start_day, death_end_year, death_end_month, death_end_day, death_calendar, deceased, memo, position_x, position_y, photo_id, legacy_display_mode, legacy_photo_scale, legacy_parent_edge_bend_percent, legacy_birth_date_raw, legacy_death_date_raw, alive_confirmed_year, writing_mode) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35) ON CONFLICT(id) DO UPDATE SET name=excluded.name, gender=excluded.gender, birth_present=excluded.birth_present, birth_qualifier=excluded.birth_qualifier, birth_precision=excluded.birth_precision, birth_start_year=excluded.birth_start_year, birth_start_month=excluded.birth_start_month, birth_start_day=excluded.birth_start_day, birth_end_year=excluded.birth_end_year, birth_end_month=excluded.birth_end_month, birth_end_day=excluded.birth_end_day, birth_calendar=excluded.birth_calendar, death_present=excluded.death_present, death_qualifier=excluded.death_qualifier, death_precision=excluded.death_precision, death_start_year=excluded.death_start_year, death_start_month=excluded.death_start_month, death_start_day=excluded.death_start_day, death_end_year=excluded.death_end_year, death_end_month=excluded.death_end_month, death_end_day=excluded.death_end_day, death_calendar=excluded.death_calendar, deceased=excluded.deceased, memo=excluded.memo, position_x=excluded.position_x, position_y=excluded.position_y, photo_id=excluded.photo_id, legacy_display_mode=excluded.legacy_display_mode, legacy_photo_scale=excluded.legacy_photo_scale, legacy_parent_edge_bend_percent=excluded.legacy_parent_edge_bend_percent, legacy_birth_date_raw=excluded.legacy_birth_date_raw, legacy_death_date_raw=excluded.legacy_death_date_raw, alive_confirmed_year=excluded.alive_confirmed_year, writing_mode=excluded.writing_mode";
    for person in document.persons.values() {
        let mut values = vec![
            text(person.id),
            text(&person.name),
            text(gender_name(person.gender)),
        ];
        values.extend(bind_date(person.birth.as_ref()));
        values.extend(bind_date(person.death.as_ref()));
        values.extend([
            integer(person.deceased),
            text(&person.memo),
            real(person.position.x),
            real(person.position.y),
            optional_id(person.photo_id),
            text(legacy_display_mode(person.legacy_display_mode)),
            real(person.legacy_photo_scale),
            real(person.legacy_parent_edge_bend_percent),
            optional_text(person.legacy_birth_date_raw.as_deref()),
            optional_text(person.legacy_death_date_raw.as_deref()),
            person
                .alive_confirmed_year
                .map_or(Value::Null, |year| Value::Integer(i64::from(year))),
            text(match person.writing_mode {
                crate::domain::WritingMode::Horizontal => "horizontal",
                crate::domain::WritingMode::Vertical => "vertical",
            }),
        ]);
        execute(transaction, path, "upsert person", SQL, values)?;
    }
    Ok(())
}

pub(crate) fn insert_unions(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    const SQL: &str = "INSERT INTO unions (id, kind, custom_kind, started_present, started_qualifier, started_precision, started_start_year, started_start_month, started_start_day, started_end_year, started_end_month, started_end_day, started_calendar, ended_present, ended_qualifier, ended_precision, ended_start_year, ended_start_month, ended_start_day, ended_end_year, ended_end_month, ended_end_day, ended_calendar, ended_reason, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25) ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, custom_kind=excluded.custom_kind, started_present=excluded.started_present, started_qualifier=excluded.started_qualifier, started_precision=excluded.started_precision, started_start_year=excluded.started_start_year, started_start_month=excluded.started_start_month, started_start_day=excluded.started_start_day, started_end_year=excluded.started_end_year, started_end_month=excluded.started_end_month, started_end_day=excluded.started_end_day, started_calendar=excluded.started_calendar, ended_present=excluded.ended_present, ended_qualifier=excluded.ended_qualifier, ended_precision=excluded.ended_precision, ended_start_year=excluded.ended_start_year, ended_start_month=excluded.ended_start_month, ended_start_day=excluded.ended_start_day, ended_end_year=excluded.ended_end_year, ended_end_month=excluded.ended_end_month, ended_end_day=excluded.ended_end_day, ended_calendar=excluded.ended_calendar, ended_reason=excluded.ended_reason, note=excluded.note";
    for union in document.unions.values() {
        let (kind, custom) = union_kind(&union.kind);
        let mut values = vec![text(union.id), text(kind), optional_text(custom)];
        values.extend(bind_date(union.started.as_ref()));
        values.extend(bind_date(union.ended.as_ref()));
        values.extend([text(&union.ended_reason), text(&union.note)]);
        execute(transaction, path, "upsert union", SQL, values)?;
    }
    Ok(())
}

pub(crate) fn insert_groups(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    const SQL: &str = "INSERT INTO visual_groups (id, name, color_red, color_green, color_blue) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(id) DO UPDATE SET name=excluded.name, color_red=excluded.color_red, color_green=excluded.color_green, color_blue=excluded.color_blue";
    for group in document.visual_groups.values() {
        let color = group.color;
        execute(
            transaction,
            path,
            "upsert visual group",
            SQL,
            vec![
                text(group.id),
                text(&group.name),
                optional_color(color.map(|color| color.red)),
                optional_color(color.map(|color| color.green)),
                optional_color(color.map(|color| color.blue)),
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn insert_events(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    const SQL: &str = "INSERT INTO events (id, name, occurred_present, occurred_qualifier, occurred_precision, occurred_start_year, occurred_start_month, occurred_start_day, occurred_end_year, occurred_end_month, occurred_end_day, occurred_calendar, description, position_x, position_y, color_red, color_green, color_blue, legacy_date_raw) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19) ON CONFLICT(id) DO UPDATE SET name=excluded.name, occurred_present=excluded.occurred_present, occurred_qualifier=excluded.occurred_qualifier, occurred_precision=excluded.occurred_precision, occurred_start_year=excluded.occurred_start_year, occurred_start_month=excluded.occurred_start_month, occurred_start_day=excluded.occurred_start_day, occurred_end_year=excluded.occurred_end_year, occurred_end_month=excluded.occurred_end_month, occurred_end_day=excluded.occurred_end_day, occurred_calendar=excluded.occurred_calendar, description=excluded.description, position_x=excluded.position_x, position_y=excluded.position_y, color_red=excluded.color_red, color_green=excluded.color_green, color_blue=excluded.color_blue, legacy_date_raw=excluded.legacy_date_raw";
    for event in document.events.values() {
        let mut values = vec![text(event.id), text(&event.name)];
        values.extend(bind_date(event.occurred.as_ref()));
        values.extend([
            text(&event.description),
            real(event.position.x),
            real(event.position.y),
            integer(event.color.red),
            integer(event.color.green),
            integer(event.color.blue),
        ]);
        values.push(optional_text(event.legacy_date_raw.as_deref()));
        execute(transaction, path, "upsert event", SQL, values)?;
    }
    Ok(())
}

pub(crate) fn insert_parentages(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    const SQL: &str = "INSERT INTO parentages (id, parent_id, child_id, kind, custom_kind, valid_from_present, valid_from_qualifier, valid_from_precision, valid_from_start_year, valid_from_start_month, valid_from_start_day, valid_from_end_year, valid_from_end_month, valid_from_end_day, valid_from_calendar, valid_to_present, valid_to_qualifier, valid_to_precision, valid_to_start_year, valid_to_start_month, valid_to_start_day, valid_to_end_year, valid_to_end_month, valid_to_end_day, valid_to_calendar, note, union_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27) ON CONFLICT(id) DO UPDATE SET parent_id=excluded.parent_id, child_id=excluded.child_id, kind=excluded.kind, custom_kind=excluded.custom_kind, valid_from_present=excluded.valid_from_present, valid_from_qualifier=excluded.valid_from_qualifier, valid_from_precision=excluded.valid_from_precision, valid_from_start_year=excluded.valid_from_start_year, valid_from_start_month=excluded.valid_from_start_month, valid_from_start_day=excluded.valid_from_start_day, valid_from_end_year=excluded.valid_from_end_year, valid_from_end_month=excluded.valid_from_end_month, valid_from_end_day=excluded.valid_from_end_day, valid_from_calendar=excluded.valid_from_calendar, valid_to_present=excluded.valid_to_present, valid_to_qualifier=excluded.valid_to_qualifier, valid_to_precision=excluded.valid_to_precision, valid_to_start_year=excluded.valid_to_start_year, valid_to_start_month=excluded.valid_to_start_month, valid_to_start_day=excluded.valid_to_start_day, valid_to_end_year=excluded.valid_to_end_year, valid_to_end_month=excluded.valid_to_end_month, valid_to_end_day=excluded.valid_to_end_day, valid_to_calendar=excluded.valid_to_calendar, note=excluded.note, union_id=excluded.union_id";
    for parentage in document.parentages.values() {
        let (kind, custom) = parentage_kind(&parentage.kind);
        let mut values = vec![
            text(parentage.id),
            text(parentage.parent),
            text(parentage.child),
            text(kind),
            optional_text(custom),
        ];
        values.extend(bind_date(parentage.valid_from.as_ref()));
        values.extend(bind_date(parentage.valid_to.as_ref()));
        values.extend([text(&parentage.note), optional_id(parentage.union)]);
        execute(transaction, path, "upsert parentage", SQL, values)?;
    }
    Ok(())
}

pub(crate) fn insert_union_participants(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    for participant in &document.union_participants {
        execute(
            transaction,
            path,
            "upsert union participant",
            "INSERT INTO union_participants (union_id, person_id) VALUES (?1, ?2) ON CONFLICT(union_id, person_id) DO NOTHING",
            vec![text(participant.union), text(participant.person)],
        )?;
    }
    Ok(())
}
pub(crate) fn insert_group_members(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    for member in &document.visual_group_members {
        execute(
            transaction,
            path,
            "upsert visual group member",
            "INSERT INTO visual_group_members (visual_group_id, person_id) VALUES (?1, ?2) ON CONFLICT(visual_group_id, person_id) DO NOTHING",
            vec![text(member.group), text(member.person)],
        )?;
    }
    Ok(())
}
pub(crate) fn insert_event_participations(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    for participation in document.event_participations.values() {
        execute(
            transaction,
            path,
            "upsert event participation",
            "INSERT INTO event_participations (event_id, person_id, direction, note) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(event_id, person_id) DO UPDATE SET direction=excluded.direction, note=excluded.note",
            vec![
                text(participation.event),
                text(participation.person),
                text(direction_name(participation.direction)),
                text(&participation.note),
            ],
        )?;
    }
    Ok(())
}

fn execute(
    transaction: &Transaction<'_>,
    path: &Path,
    operation: &'static str,
    sql: &str,
    values: Vec<Value>,
) -> Result<(), RepositoryError> {
    transaction
        .prepare_cached(sql)
        .map_err(|source| database(path, "prepare upsert statement", source))?
        .execute(params_from_iter(values))
        .map(|_| ())
        .map_err(|source| database(path, operation, source))
}
pub(crate) fn database(
    path: &Path,
    operation: &'static str,
    source: rusqlite::Error,
) -> RepositoryError {
    RepositoryError::Database {
        path: path.to_path_buf(),
        operation,
        source,
    }
}
fn text(value: impl ToString) -> Value {
    Value::Text(value.to_string())
}
fn integer(value: impl Into<i64>) -> Value {
    Value::Integer(value.into())
}
fn real(value: f32) -> Value {
    Value::Real(value.into())
}
fn optional_id(value: Option<uuid::Uuid>) -> Value {
    value.map_or(Value::Null, text)
}
fn optional_text(value: Option<&str>) -> Value {
    value.map_or(Value::Null, text)
}
fn optional_color(value: Option<u8>) -> Value {
    value.map_or(Value::Null, integer)
}
fn gender_name(value: Gender) -> &'static str {
    match value {
        Gender::Male => "male",
        Gender::Female => "female",
        Gender::NonBinary => "non_binary",
        Gender::Unknown => "unknown",
    }
}
fn legacy_display_mode(value: LegacyDisplayMode) -> &'static str {
    match value {
        LegacyDisplayMode::NameOnly => "name_only",
        LegacyDisplayMode::NameAndPhoto => "name_and_photo",
    }
}
fn union_kind(value: &UnionKind) -> (&str, Option<&str>) {
    match value {
        UnionKind::Marriage => ("marriage", None),
        UnionKind::Partnership => ("partnership", None),
        UnionKind::Custom(value) => ("custom", Some(value)),
    }
}
pub(super) fn parentage_kind(value: &ParentageKind) -> (&str, Option<&str>) {
    match value {
        ParentageKind::Biological => ("biological", None),
        ParentageKind::Adoptive => ("adoptive", None),
        ParentageKind::Foster => ("foster", None),
        ParentageKind::Step => ("step", None),
        ParentageKind::Guardian => ("guardian", None),
        ParentageKind::Unknown => ("unknown", None),
        ParentageKind::Custom(value) => ("custom", Some(value)),
    }
}
fn direction_name(value: EventLineDirection) -> &'static str {
    match value {
        EventLineDirection::Line => "line",
        EventLineDirection::ArrowToPerson => "arrow_to_person",
        EventLineDirection::ArrowToEvent => "arrow_to_event",
    }
}
