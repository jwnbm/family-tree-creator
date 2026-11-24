use crate::domain::{
    ChangeSet, DomainError, Event, EventDraft, EventId, EventLineDirection, EventParticipation,
    EventParticipationKey, MediaId, Parentage, ParentageDraft, ParentageId, ParentageKind, Person,
    PersonDraft, PersonId, TreeDocument, Union, UnionDraft, UnionId, UnionParticipant, VisualGroup,
    VisualGroupDraft, VisualGroupId, VisualGroupMember,
};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Media {
    pub id: MediaId,
    pub filename: String,
    pub mime_type: String,
    pub bytes: std::sync::Arc<[u8]>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MediaDraft {
    pub filename: String,
    pub mime_type: String,
    pub bytes: std::sync::Arc<[u8]>,
}

impl MediaDraft {
    pub fn new(
        filename: impl Into<String>,
        mime_type: impl Into<String>,
        bytes: impl Into<std::sync::Arc<[u8]>>,
    ) -> Self {
        Self {
            filename: filename.into(),
            mime_type: mime_type.into(),
            bytes: bytes.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DomainCommand {
    MoveEntities {
        positions: std::collections::BTreeMap<uuid::Uuid, crate::domain::geometry::Point>,
    },
    AddPerson(PersonDraft),
    UpdatePerson {
        id: PersonId,
        draft: PersonDraft,
    },
    RemovePerson(PersonId),
    AddParentage {
        parent: PersonId,
        child: PersonId,
        kind: ParentageKind,
        note: String,
        union: Option<UnionId>,
    },
    UpdateParentage {
        id: ParentageId,
        draft: ParentageDraft,
    },
    RemoveParentage(ParentageId),
    AddUnion(UnionDraft),
    UpdateUnion {
        id: UnionId,
        draft: UnionDraft,
    },
    RemoveUnion(UnionId),
    AddUnionParticipant {
        union: UnionId,
        person: PersonId,
    },
    RemoveUnionParticipant {
        union: UnionId,
        person: PersonId,
    },
    AddVisualGroup(VisualGroupDraft),
    UpdateVisualGroup {
        id: VisualGroupId,
        draft: VisualGroupDraft,
    },
    RemoveVisualGroup(VisualGroupId),
    AddVisualGroupMember {
        group: VisualGroupId,
        person: PersonId,
    },
    RemoveVisualGroupMember {
        group: VisualGroupId,
        person: PersonId,
    },
    AddEvent(EventDraft),
    UpdateEvent {
        id: EventId,
        draft: EventDraft,
    },
    RemoveEvent(EventId),
    AddEventParticipation {
        event: EventId,
        person: PersonId,
        direction: EventLineDirection,
        note: String,
    },
    UpdateEventParticipation {
        event: EventId,
        person: PersonId,
        direction: EventLineDirection,
        note: String,
    },
    RemoveEventParticipation {
        event: EventId,
        person: PersonId,
    },
    AddMedia(MediaDraft),
    UpdateMedia {
        id: MediaId,
        draft: MediaDraft,
    },
    RemoveMedia(MediaId),
    SavePersonWithPhoto {
        id: Option<PersonId>,
        draft: PersonDraft,
        photo: Media,
    },
}

pub fn apply(
    document: &mut TreeDocument,
    command: DomainCommand,
) -> Result<ChangeSet, DomainError> {
    match command {
        DomainCommand::MoveEntities { positions } => {
            for (&id, position) in &positions {
                if document.persons.contains_key(&id) && document.events.contains_key(&id) {
                    return Err(DomainError::AmbiguousEntityId { id });
                }
                if !document.persons.contains_key(&id) && !document.events.contains_key(&id) {
                    return Err(missing("movable entity", id));
                }
                if !position.x.is_finite() || !position.y.is_finite() {
                    return Err(DomainError::InvalidPosition { id });
                }
            }
            let mut changes = ChangeSet::default();
            for (id, position) in positions {
                let target = if let Some(person) = document.persons.get_mut(&id) {
                    &mut person.position
                } else {
                    &mut document
                        .events
                        .get_mut(&id)
                        .expect("validated event")
                        .position
                };
                if *target != position {
                    *target = position;
                    changes.updated.push(id);
                }
            }
            Ok(changes)
        }
        DomainCommand::AddPerson(draft) => save_person(document, None, draft, None),
        DomainCommand::UpdatePerson { id, draft } => save_person(document, Some(id), draft, None),
        DomainCommand::SavePersonWithPhoto { id, draft, photo } => {
            save_person(document, id, draft, Some(photo))
        }
        DomainCommand::RemovePerson(id) => remove_person(document, id),
        DomainCommand::AddParentage {
            parent,
            child,
            kind,
            note,
            union,
        } => {
            validate_parentage(document, parent, child, &kind, union, None)?;
            let id = uuid::Uuid::new_v4();
            document.parentages.insert(
                id,
                Parentage {
                    id,
                    parent,
                    child,
                    kind,
                    valid_from: None,
                    valid_to: None,
                    note,
                    union,
                },
            );
            Ok(created(id))
        }
        DomainCommand::UpdateParentage { id, draft } => {
            validate_dates(&[
                ("parentage.valid_from", draft.valid_from),
                ("parentage.valid_to", draft.valid_to),
            ])?;
            let existing = document
                .parentages
                .get(&id)
                .ok_or(missing("parentage", id))?;
            validate_parentage(
                document,
                existing.parent,
                existing.child,
                &draft.kind,
                draft.union,
                Some(id),
            )?;
            document.parentages.insert(
                id,
                Parentage {
                    id,
                    parent: existing.parent,
                    child: existing.child,
                    kind: draft.kind,
                    valid_from: draft.valid_from,
                    valid_to: draft.valid_to,
                    note: draft.note,
                    union: draft.union,
                },
            );
            Ok(updated(id))
        }
        DomainCommand::RemoveParentage(id) => {
            if document.parentages.remove(&id).is_none() {
                return Err(missing("parentage", id));
            }
            Ok(deleted(id))
        }
        DomainCommand::AddUnion(draft) => {
            validate_dates(&[
                ("union.started", draft.started),
                ("union.ended", draft.ended),
            ])?;
            let id = uuid::Uuid::new_v4();
            document.unions.insert(id, union(id, draft));
            Ok(created(id))
        }
        DomainCommand::UpdateUnion { id, draft } => {
            validate_dates(&[
                ("union.started", draft.started),
                ("union.ended", draft.ended),
            ])?;
            require_union(document, id)?;
            document.unions.insert(id, union(id, draft));
            Ok(updated(id))
        }
        DomainCommand::RemoveUnion(id) => remove_union(document, id),
        DomainCommand::AddUnionParticipant { union, person } => {
            require_union(document, union)?;
            require_person(document, person)?;
            let participant = UnionParticipant { union, person };
            if document.union_participants.contains(&participant) {
                return Err(duplicate("union participant"));
            }
            document.union_participants.insert(participant);
            Ok(updated(union))
        }
        DomainCommand::RemoveUnionParticipant { union, person } => {
            require_union(document, union)?;
            require_person(document, person)?;
            let participant = UnionParticipant { union, person };
            if !document.union_participants.remove(&participant) {
                return Err(missing("union participant", union));
            }
            Ok(updated(union))
        }
        DomainCommand::AddVisualGroup(draft) => {
            let id = uuid::Uuid::new_v4();
            document.visual_groups.insert(
                id,
                VisualGroup {
                    id,
                    name: draft.name,
                    color: draft.color,
                },
            );
            Ok(created(id))
        }
        DomainCommand::UpdateVisualGroup { id, draft } => {
            require_group(document, id)?;
            document.visual_groups.insert(
                id,
                VisualGroup {
                    id,
                    name: draft.name,
                    color: draft.color,
                },
            );
            Ok(updated(id))
        }
        DomainCommand::RemoveVisualGroup(id) => remove_group(document, id),
        DomainCommand::AddVisualGroupMember { group, person } => {
            require_group(document, group)?;
            require_person(document, person)?;
            let member = VisualGroupMember { group, person };
            if document.visual_group_members.contains(&member) {
                return Err(duplicate("visual group member"));
            }
            document.visual_group_members.insert(member);
            Ok(updated(group))
        }
        DomainCommand::RemoveVisualGroupMember { group, person } => {
            require_group(document, group)?;
            require_person(document, person)?;
            let member = VisualGroupMember { group, person };
            if !document.visual_group_members.remove(&member) {
                return Err(missing("visual group member", group));
            }
            Ok(updated(group))
        }
        DomainCommand::AddEvent(draft) => {
            validate_dates(&[("event.occurred", draft.occurred)])?;
            if draft.occurred.is_some() && draft.legacy_date_raw.is_some() {
                return Err(DomainError::InvalidDate {
                    field: "event.occurred",
                    detail: "typed and raw dates conflict",
                });
            }
            let id = uuid::Uuid::new_v4();
            document.events.insert(id, event(id, draft));
            Ok(created(id))
        }
        DomainCommand::UpdateEvent { id, draft } => {
            validate_dates(&[("event.occurred", draft.occurred)])?;
            if draft.occurred.is_some() && draft.legacy_date_raw.is_some() {
                return Err(DomainError::InvalidDate {
                    field: "event.occurred",
                    detail: "typed and raw dates conflict",
                });
            }
            require_event(document, id)?;
            document.events.insert(id, event(id, draft));
            Ok(updated(id))
        }
        DomainCommand::RemoveEvent(id) => remove_event(document, id),
        DomainCommand::AddEventParticipation {
            event,
            person,
            direction,
            note,
        } => {
            require_event(document, event)?;
            require_person(document, person)?;
            let participation = EventParticipation {
                event,
                person,
                direction,
                note,
            };
            if document
                .event_participations
                .contains_key(&participation.key())
            {
                return Err(duplicate("event participation"));
            }
            document
                .event_participations
                .insert(participation.key(), participation);
            Ok(updated(event))
        }
        DomainCommand::UpdateEventParticipation {
            event,
            person,
            direction,
            note,
        } => {
            require_event(document, event)?;
            require_person(document, person)?;
            let key = EventParticipationKey { event, person };
            if !document.event_participations.contains_key(&key) {
                return Err(missing("event participation", event));
            }
            document.event_participations.insert(
                key,
                EventParticipation {
                    event,
                    person,
                    direction,
                    note,
                },
            );
            Ok(updated(event))
        }
        DomainCommand::RemoveEventParticipation { event, person } => {
            require_event(document, event)?;
            require_person(document, person)?;
            let key = EventParticipationKey { event, person };
            if document.event_participations.remove(&key).is_none() {
                return Err(missing("event participation", event));
            }
            Ok(updated(event))
        }
        DomainCommand::AddMedia(draft) => {
            let id = uuid::Uuid::new_v4();
            document.media.insert(id, media(id, draft));
            Ok(created(id))
        }
        DomainCommand::UpdateMedia { id, draft } => {
            require_media(document, id)?;
            document.media.insert(id, media(id, draft));
            Ok(updated(id))
        }
        DomainCommand::RemoveMedia(id) => remove_media(document, id),
    }
}

fn save_person(
    document: &mut TreeDocument,
    id: Option<PersonId>,
    mut draft: PersonDraft,
    photo: Option<Media>,
) -> Result<ChangeSet, DomainError> {
    validate_dates(&[("person.birth", draft.birth), ("person.death", draft.death)])?;
    let (id, mut changes) = match id {
        Some(id) => {
            require_person(document, id)?;
            (id, updated(id))
        }
        None => {
            let id = uuid::Uuid::new_v4();
            (id, created(id))
        }
    };
    if let Some(mut photo) = photo {
        while document.media.contains_key(&photo.id) {
            photo.id = uuid::Uuid::new_v4();
        }
        draft.photo_id = Some(photo.id);
        changes.created.push(photo.id);
        document.media.insert(photo.id, photo);
    } else {
        require_optional_media(document, draft.photo_id)?;
    }
    document.persons.insert(id, person(id, draft));
    Ok(changes)
}

fn remove_person(document: &mut TreeDocument, id: PersonId) -> Result<ChangeSet, DomainError> {
    require_person(document, id)?;
    let mut owners = std::collections::BTreeSet::new();
    owners.extend(
        document
            .union_participants
            .iter()
            .filter(|p| p.person == id && document.unions.contains_key(&p.union))
            .map(|p| p.union),
    );
    owners.extend(
        document
            .visual_group_members
            .iter()
            .filter(|m| m.person == id && document.visual_groups.contains_key(&m.group))
            .map(|m| m.group),
    );
    owners.extend(
        document
            .event_participations
            .iter()
            .filter(|(key, _)| key.person == id && document.events.contains_key(&key.event))
            .map(|(key, _)| key.event),
    );
    let parentage_ids = document
        .parentages
        .iter()
        .filter_map(|(parentage_id, parentage)| {
            ((parentage.parent == id) || (parentage.child == id)).then_some(*parentage_id)
        })
        .collect::<Vec<_>>();
    document.persons.remove(&id);
    for parentage_id in &parentage_ids {
        document.parentages.remove(parentage_id);
    }
    document
        .union_participants
        .retain(|participant| participant.person != id);
    document
        .visual_group_members
        .retain(|member| member.person != id);
    document
        .event_participations
        .retain(|key, _| key.person != id);
    let mut change = deleted(id);
    change.deleted.extend(parentage_ids);
    change.updated = owners
        .into_iter()
        .filter(|owner| !change.deleted.contains(owner))
        .collect();
    Ok(change)
}

fn remove_union(document: &mut TreeDocument, id: UnionId) -> Result<ChangeSet, DomainError> {
    require_union(document, id)?;
    let changed_parentages = document
        .parentages
        .iter()
        .filter_map(|(parentage_id, parentage)| {
            (parentage.union == Some(id)).then_some(*parentage_id)
        })
        .collect::<Vec<_>>();
    document.unions.remove(&id);
    document
        .union_participants
        .retain(|participant| participant.union != id);
    for parentage_id in &changed_parentages {
        document
            .parentages
            .get_mut(parentage_id)
            .expect("known parentage")
            .union = None;
    }
    let mut change = deleted(id);
    change.updated.extend(changed_parentages);
    Ok(change)
}

fn remove_group(document: &mut TreeDocument, id: VisualGroupId) -> Result<ChangeSet, DomainError> {
    require_group(document, id)?;
    document.visual_groups.remove(&id);
    document
        .visual_group_members
        .retain(|member| member.group != id);
    Ok(deleted(id))
}

fn remove_event(document: &mut TreeDocument, id: EventId) -> Result<ChangeSet, DomainError> {
    require_event(document, id)?;
    document.events.remove(&id);
    document
        .event_participations
        .retain(|key, _| key.event != id);
    Ok(deleted(id))
}

fn remove_media(document: &mut TreeDocument, id: MediaId) -> Result<ChangeSet, DomainError> {
    require_media(document, id)?;
    let updated_people = document
        .persons
        .iter()
        .filter_map(|(person_id, person)| (person.photo_id == Some(id)).then_some(*person_id))
        .collect::<Vec<_>>();
    document.media.remove(&id);
    for person_id in &updated_people {
        document
            .persons
            .get_mut(person_id)
            .expect("known person")
            .photo_id = None;
    }
    let mut change = deleted(id);
    change.updated.extend(updated_people);
    Ok(change)
}

fn validate_parentage(
    document: &TreeDocument,
    parent: PersonId,
    child: PersonId,
    kind: &ParentageKind,
    union: Option<UnionId>,
    ignored: Option<ParentageId>,
) -> Result<(), DomainError> {
    document.check_parentage(parent, child)?;
    if let Some(union) = union {
        require_union(document, union)?;
    }
    if document.parentages.iter().any(|(id, relation)| {
        Some(*id) != ignored
            && relation.parent == parent
            && relation.child == child
            && relation.kind == *kind
    }) {
        return Err(duplicate("parentage"));
    }
    Ok(())
}

fn person(id: PersonId, draft: PersonDraft) -> Person {
    Person {
        id,
        name: draft.name,
        gender: draft.gender,
        birth: draft.birth,
        death: draft.death,
        deceased: draft.deceased,
        alive_confirmed_year: draft.alive_confirmed_year,
        memo: draft.memo,
        position: draft.position,
        photo_id: draft.photo_id,
        writing_mode: draft.writing_mode,
        legacy_display_mode: draft.legacy_display_mode,
        legacy_photo_scale: draft.legacy_photo_scale,
        legacy_parent_edge_bend_percent: draft.legacy_parent_edge_bend_percent,
        legacy_birth_date_raw: draft.legacy_birth_date_raw,
        legacy_death_date_raw: draft.legacy_death_date_raw,
    }
}
fn union(id: UnionId, draft: UnionDraft) -> Union {
    Union {
        id,
        kind: draft.kind,
        started: draft.started,
        ended: draft.ended,
        ended_reason: draft.ended_reason,
        note: draft.note,
    }
}
fn event(id: EventId, draft: EventDraft) -> Event {
    Event {
        id,
        name: draft.name,
        occurred: draft.occurred,
        legacy_date_raw: draft.legacy_date_raw,
        description: draft.description,
        position: draft.position,
        color: draft.color,
    }
}
fn media(id: MediaId, draft: MediaDraft) -> Media {
    Media {
        id,
        filename: draft.filename,
        mime_type: draft.mime_type,
        bytes: draft.bytes,
    }
}
fn created(id: uuid::Uuid) -> ChangeSet {
    ChangeSet {
        created: vec![id],
        ..ChangeSet::default()
    }
}
fn updated(id: uuid::Uuid) -> ChangeSet {
    ChangeSet {
        updated: vec![id],
        ..ChangeSet::default()
    }
}
fn deleted(id: uuid::Uuid) -> ChangeSet {
    ChangeSet {
        deleted: vec![id],
        ..ChangeSet::default()
    }
}
fn missing(entity: &'static str, id: uuid::Uuid) -> DomainError {
    DomainError::MissingEntity { entity, id }
}
fn duplicate(relation: &'static str) -> DomainError {
    DomainError::DuplicateRelation { relation }
}
fn require_person(document: &TreeDocument, id: PersonId) -> Result<(), DomainError> {
    document
        .persons
        .contains_key(&id)
        .then_some(())
        .ok_or(missing("person", id))
}
fn require_union(document: &TreeDocument, id: UnionId) -> Result<(), DomainError> {
    document
        .unions
        .contains_key(&id)
        .then_some(())
        .ok_or(missing("union", id))
}
fn require_group(document: &TreeDocument, id: VisualGroupId) -> Result<(), DomainError> {
    document
        .visual_groups
        .contains_key(&id)
        .then_some(())
        .ok_or(missing("visual group", id))
}
fn require_event(document: &TreeDocument, id: EventId) -> Result<(), DomainError> {
    document
        .events
        .contains_key(&id)
        .then_some(())
        .ok_or(missing("event", id))
}
fn require_media(document: &TreeDocument, id: MediaId) -> Result<(), DomainError> {
    document
        .media
        .contains_key(&id)
        .then_some(())
        .ok_or(missing("media", id))
}
fn require_optional_media(document: &TreeDocument, id: Option<MediaId>) -> Result<(), DomainError> {
    id.map_or(Ok(()), |media_id| require_media(document, media_id))
}

fn validate_dates(
    dates: &[(&'static str, Option<crate::domain::date::HistoricalDate>)],
) -> Result<(), DomainError> {
    for (field, date) in dates {
        if let Some(date) = date {
            date.validate()
                .map_err(|detail| DomainError::InvalidDate { field, detail })?;
        }
    }
    Ok(())
}
