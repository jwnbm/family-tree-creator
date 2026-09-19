use std::{collections::BTreeSet, path::Path};

use rusqlite::Transaction;

use crate::{application::RepositoryError, domain::TreeDocument};

use super::save::{
    database, insert_event_participations, insert_events, insert_group_members, insert_groups,
    insert_media, insert_metadata, insert_parentages, insert_persons, insert_union_participants,
    insert_unions,
};

pub(super) fn sync(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    delete_changed_parentages(transaction, path, document)?;
    // Owners must exist before payload-bearing and link relations can reference them.
    sync_metadata(transaction, path)?;
    sync_media(transaction, path, document)?;
    sync_persons(transaction, path, document)?;
    sync_unions(transaction, path, document)?;
    sync_visual_groups(transaction, path, document)?;
    sync_events(transaction, path, document)?;
    sync_parentages(transaction, path, document)?;
    sync_union_participants(transaction, path, document)?;
    sync_visual_group_members(transaction, path, document)?;
    sync_event_participations(transaction, path, document)?;

    // Delete dependent relation rows before their owners, so every removal is explicit and scoped.
    delete_missing_pairs(
        transaction,
        path,
        "event_participations",
        "event_id",
        "person_id",
        document
            .event_participations
            .values()
            .map(|value| (value.event.to_string(), value.person.to_string()))
            .collect(),
    )?;
    delete_missing_pairs(
        transaction,
        path,
        "visual_group_members",
        "visual_group_id",
        "person_id",
        document
            .visual_group_members
            .iter()
            .map(|value| (value.group.to_string(), value.person.to_string()))
            .collect(),
    )?;
    delete_missing_pairs(
        transaction,
        path,
        "union_participants",
        "union_id",
        "person_id",
        document
            .union_participants
            .iter()
            .map(|value| (value.union.to_string(), value.person.to_string()))
            .collect(),
    )?;
    delete_missing_ids(
        transaction,
        path,
        "parentages",
        document
            .parentages
            .keys()
            .map(ToString::to_string)
            .collect(),
    )?;

    // Once the references above are gone, owner rows can be reconciled safely.
    delete_missing_ids(
        transaction,
        path,
        "events",
        document.events.keys().map(ToString::to_string).collect(),
    )?;
    delete_missing_ids(
        transaction,
        path,
        "visual_groups",
        document
            .visual_groups
            .keys()
            .map(ToString::to_string)
            .collect(),
    )?;
    delete_missing_ids(
        transaction,
        path,
        "unions",
        document.unions.keys().map(ToString::to_string).collect(),
    )?;
    delete_missing_ids(
        transaction,
        path,
        "persons",
        document.persons.keys().map(ToString::to_string).collect(),
    )?;
    delete_missing_ids(
        transaction,
        path,
        "media",
        document.media.keys().map(ToString::to_string).collect(),
    )?;

    foreign_key_check(transaction, path)
}

fn delete_changed_parentages(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    let desired = document
        .parentages
        .values()
        .map(|parentage| {
            let (kind, custom) = super::save::parentage_kind(&parentage.kind);
            (
                parentage.id.to_string(),
                (
                    parentage.parent.to_string(),
                    parentage.child.to_string(),
                    kind.to_owned(),
                    custom.map(str::to_owned),
                ),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut query = transaction
        .prepare("SELECT id, parent_id, child_id, kind, custom_kind FROM parentages")
        .map_err(|source| database(path, "prepare parentage identities", source))?;
    let rows = query
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ),
            ))
        })
        .map_err(|source| database(path, "query parentage identities", source))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|source| database(path, "read parentage identities", source))?;
    drop(query);
    for (id, identity) in rows {
        if desired.get(&id) != Some(&identity) {
            transaction
                .execute("DELETE FROM parentages WHERE id = ?1", [&id])
                .map_err(|source| database(path, "delete changed parentage identity", source))?;
        }
    }
    Ok(())
}

fn sync_metadata(transaction: &Transaction<'_>, path: &Path) -> Result<(), RepositoryError> {
    insert_metadata(transaction, path)
}

fn sync_media(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_media(transaction, path, document)
}

fn sync_persons(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_persons(transaction, path, document)
}

fn sync_unions(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_unions(transaction, path, document)
}

fn sync_visual_groups(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_groups(transaction, path, document)
}

fn sync_events(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_events(transaction, path, document)
}

fn sync_parentages(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_parentages(transaction, path, document)
}

fn sync_union_participants(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_union_participants(transaction, path, document)
}

fn sync_visual_group_members(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_group_members(transaction, path, document)
}

fn sync_event_participations(
    transaction: &Transaction<'_>,
    path: &Path,
    document: &TreeDocument,
) -> Result<(), RepositoryError> {
    insert_event_participations(transaction, path, document)
}

fn delete_missing_ids(
    transaction: &Transaction<'_>,
    path: &Path,
    table: &'static str,
    desired: BTreeSet<String>,
) -> Result<(), RepositoryError> {
    let existing = existing_ids(transaction, path, table)?;
    let sql = format!("DELETE FROM {table} WHERE id = ?1");
    let mut statement = transaction
        .prepare(&sql)
        .map_err(|source| database(path, "prepare delete missing owner", source))?;
    for key in existing.difference(&desired) {
        statement
            .execute([key])
            .map_err(|source| database(path, "delete missing owner", source))?;
    }
    Ok(())
}

fn existing_ids(
    transaction: &Transaction<'_>,
    path: &Path,
    table: &'static str,
) -> Result<BTreeSet<String>, RepositoryError> {
    let sql = format!("SELECT id FROM {table} ORDER BY id");
    let mut statement = transaction
        .prepare(&sql)
        .map_err(|source| database(path, "prepare existing owner keys", source))?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|source| database(path, "query existing owner keys", source))?;
    rows.collect::<Result<BTreeSet<_>, _>>()
        .map_err(|source| database(path, "read existing owner keys", source))
}

fn delete_missing_pairs(
    transaction: &Transaction<'_>,
    path: &Path,
    table: &'static str,
    first: &'static str,
    second: &'static str,
    desired: BTreeSet<(String, String)>,
) -> Result<(), RepositoryError> {
    let existing = existing_pairs(transaction, path, table, first, second)?;
    let sql = format!("DELETE FROM {table} WHERE {first} = ?1 AND {second} = ?2");
    let mut statement = transaction
        .prepare(&sql)
        .map_err(|source| database(path, "prepare delete missing relation", source))?;
    for (left, right) in existing.difference(&desired) {
        statement
            .execute([left, right])
            .map_err(|source| database(path, "delete missing relation", source))?;
    }
    Ok(())
}

fn existing_pairs(
    transaction: &Transaction<'_>,
    path: &Path,
    table: &'static str,
    first: &'static str,
    second: &'static str,
) -> Result<BTreeSet<(String, String)>, RepositoryError> {
    let sql = format!("SELECT {first}, {second} FROM {table} ORDER BY {first}, {second}");
    let mut statement = transaction
        .prepare(&sql)
        .map_err(|source| database(path, "prepare existing relation keys", source))?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|source| database(path, "query existing relation keys", source))?;
    rows.collect::<Result<BTreeSet<_>, _>>()
        .map_err(|source| database(path, "read existing relation keys", source))
}

fn foreign_key_check(transaction: &Transaction<'_>, path: &Path) -> Result<(), RepositoryError> {
    let mut statement = transaction
        .prepare("PRAGMA foreign_key_check")
        .map_err(|source| database(path, "prepare foreign key check", source))?;
    let mut rows = statement
        .query([])
        .map_err(|source| database(path, "run foreign key check", source))?;
    if let Some(row) = rows
        .next()
        .map_err(|source| database(path, "read foreign key check", source))?
    {
        let table: String = row
            .get(0)
            .map_err(|source| database(path, "read foreign key table", source))?;
        let rowid: i64 = row
            .get(1)
            .map_err(|source| database(path, "read foreign key rowid", source))?;
        let parent: String = row
            .get(2)
            .map_err(|source| database(path, "read foreign key parent", source))?;
        let fkid: i64 = row
            .get(3)
            .map_err(|source| database(path, "read foreign key id", source))?;
        return Err(RepositoryError::IntegrityCheck {
            path: path.to_path_buf(),
            detail: format!("table={table}, rowid={rowid}, parent={parent}, fkid={fkid}"),
        });
    }
    Ok(())
}
