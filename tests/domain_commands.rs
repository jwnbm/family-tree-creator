use family_tree_creator::domain::{
    ChangeSet, DomainCommand, DomainError, EventDraft, EventLineDirection, MediaDraft,
    ParentageKind, PersonDraft, TreeDocument, UnionDraft, VisualGroupDraft,
};

fn add_person(document: &mut TreeDocument, name: &str) -> uuid::Uuid {
    document
        .apply(DomainCommand::AddPerson(PersonDraft::named(name)))
        .unwrap()
        .created[0]
}

fn assert_membership_change(change: &ChangeSet, owner: uuid::Uuid) {
    assert_eq!(change.updated, vec![owner]);
    assert!(change.created.is_empty());
    assert!(change.deleted.is_empty());
}

#[test]
fn add_person_returns_created_id_and_marks_one_entity_changed() {
    let mut document = TreeDocument::default();

    let change = document
        .apply(DomainCommand::AddPerson(PersonDraft::named("Ada")))
        .unwrap();

    assert_eq!(document.persons.len(), 1);
    assert_eq!(change.created.len(), 1);
    assert!(document.persons.contains_key(&change.created[0]));
}

#[test]
fn deleting_person_removes_all_owned_relations() {
    let mut document = TreeDocument::default();
    let parent = add_person(&mut document, "Parent");
    let child = add_person(&mut document, "Child");
    let media = document
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "parent.png",
            "image/png",
            vec![1, 2, 3],
        )))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::UpdatePerson {
            id: parent,
            draft: PersonDraft {
                photo_id: Some(media),
                ..PersonDraft::named("Parent")
            },
        })
        .unwrap();
    document
        .apply(DomainCommand::AddParentage {
            parent,
            child,
            kind: ParentageKind::Adoptive,
            note: String::new(),
            union: None,
        })
        .unwrap();
    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Partnership")))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddUnionParticipant {
            union,
            person: parent,
        })
        .unwrap();
    let group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Branch",
        )))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddVisualGroupMember {
            group,
            person: parent,
        })
        .unwrap();
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("Wedding")))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person: parent,
            direction: EventLineDirection::Line,
            note: String::new(),
        })
        .unwrap();

    let change = document.apply(DomainCommand::RemovePerson(parent)).unwrap();

    assert!(change.deleted.contains(&parent));
    assert!(!document.persons.contains_key(&parent));
    assert!(document.parentages.is_empty());
    assert!(
        document
            .union_participants
            .iter()
            .all(|participant| participant.person != parent)
    );
    assert!(
        document
            .visual_group_members
            .iter()
            .all(|member| member.person != parent)
    );
    assert!(
        document
            .event_participations
            .values()
            .all(|participation| participation.person != parent)
    );
}

#[test]
fn union_participant_rejects_the_same_person_twice_without_mutating_document() {
    let mut document = TreeDocument::default();
    let person = add_person(&mut document, "Ada");
    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Partnership")))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddUnionParticipant { union, person })
        .unwrap();

    assert!(
        document
            .apply(DomainCommand::AddUnionParticipant { union, person })
            .is_err()
    );
    assert_eq!(document.union_participants.len(), 1);
}

#[test]
fn visual_group_allows_a_person_to_belong_to_multiple_groups() {
    let mut document = TreeDocument::default();
    let person = add_person(&mut document, "Ada");
    let first_group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Maternal",
        )))
        .unwrap()
        .created[0];
    let second_group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Royal",
        )))
        .unwrap()
        .created[0];

    for group in [first_group, second_group] {
        document
            .apply(DomainCommand::AddVisualGroupMember { group, person })
            .unwrap();
    }

    assert_eq!(document.visual_group_members.len(), 2);
}

#[test]
fn event_participation_rejects_duplicate_person_for_event_without_mutation() {
    let mut document = TreeDocument::default();
    let person = add_person(&mut document, "Ada");
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("Coronation")))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person,
            direction: EventLineDirection::Line,
            note: "first".to_owned(),
        })
        .unwrap();

    assert!(
        document
            .apply(DomainCommand::AddEventParticipation {
                event,
                person,
                direction: EventLineDirection::ArrowToPerson,
                note: "second".to_owned(),
            })
            .is_err()
    );
    assert_eq!(document.event_participations.len(), 1);
}

#[test]
fn removing_media_clears_person_photo_reference_and_reports_update() {
    let mut document = TreeDocument::default();
    let media = document
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "ada.png",
            "image/png",
            vec![1, 2, 3],
        )))
        .unwrap()
        .created[0];
    let person = document
        .apply(DomainCommand::AddPerson(PersonDraft {
            photo_id: Some(media),
            ..PersonDraft::named("Ada")
        }))
        .unwrap()
        .created[0];

    let change = document.apply(DomainCommand::RemoveMedia(media)).unwrap();

    assert_eq!(change.deleted, vec![media]);
    assert_eq!(change.updated, vec![person]);
    assert_eq!(document.persons[&person].photo_id, None);
}

#[test]
fn membership_commands_report_their_owning_entity_as_updated() {
    let mut document = TreeDocument::default();
    let person = add_person(&mut document, "Ada");
    let unrelated_person = add_person(&mut document, "Bea");
    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Partnership")))
        .unwrap()
        .created[0];
    let group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Branch",
        )))
        .unwrap()
        .created[0];
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("Coronation")))
        .unwrap()
        .created[0];

    let change = document
        .apply(DomainCommand::AddUnionParticipant { union, person })
        .unwrap();
    assert_membership_change(&change, union);
    document
        .apply(DomainCommand::AddUnionParticipant {
            union,
            person: unrelated_person,
        })
        .unwrap();
    let change = document
        .apply(DomainCommand::RemoveUnionParticipant { union, person })
        .unwrap();
    assert_membership_change(&change, union);
    assert!(
        document
            .union_participants
            .iter()
            .all(|participant| participant.person != person)
    );
    assert!(
        document
            .union_participants
            .iter()
            .any(|participant| participant.person == unrelated_person)
    );

    let change = document
        .apply(DomainCommand::AddVisualGroupMember { group, person })
        .unwrap();
    assert_membership_change(&change, group);
    document
        .apply(DomainCommand::AddVisualGroupMember {
            group,
            person: unrelated_person,
        })
        .unwrap();
    let change = document
        .apply(DomainCommand::RemoveVisualGroupMember { group, person })
        .unwrap();
    assert_membership_change(&change, group);
    assert!(
        document
            .visual_group_members
            .iter()
            .all(|member| member.person != person)
    );
    assert!(
        document
            .visual_group_members
            .iter()
            .any(|member| member.person == unrelated_person)
    );

    let change = document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person,
            direction: EventLineDirection::Line,
            note: "first".to_owned(),
        })
        .unwrap();
    assert_membership_change(&change, event);
    document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person: unrelated_person,
            direction: EventLineDirection::Line,
            note: "unrelated".to_owned(),
        })
        .unwrap();
    let change = document
        .apply(DomainCommand::UpdateEventParticipation {
            event,
            person,
            direction: EventLineDirection::ArrowToPerson,
            note: "updated".to_owned(),
        })
        .unwrap();
    assert_membership_change(&change, event);
    let updated = document
        .event_participations
        .values()
        .find(|participation| participation.person == person)
        .unwrap();
    assert_eq!(updated.direction, EventLineDirection::ArrowToPerson);
    assert_eq!(updated.note, "updated");
    let change = document
        .apply(DomainCommand::RemoveEventParticipation { event, person })
        .unwrap();
    assert_membership_change(&change, event);
    assert!(
        document
            .event_participations
            .values()
            .all(|participation| participation.person != person)
    );
    assert!(
        document
            .event_participations
            .values()
            .any(|participation| participation.person == unrelated_person)
    );
}

#[test]
fn membership_removal_validates_existing_endpoints_before_relation_lookup() {
    let mut document = TreeDocument::default();
    let person = add_person(&mut document, "Ada");
    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Partnership")))
        .unwrap()
        .created[0];
    let group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Branch",
        )))
        .unwrap()
        .created[0];
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("Coronation")))
        .unwrap()
        .created[0];
    let missing_person = uuid::Uuid::new_v4();

    for error in [
        document
            .apply(DomainCommand::RemoveUnionParticipant {
                union,
                person: missing_person,
            })
            .unwrap_err(),
        document
            .apply(DomainCommand::RemoveVisualGroupMember {
                group,
                person: missing_person,
            })
            .unwrap_err(),
        document
            .apply(DomainCommand::RemoveEventParticipation {
                event,
                person: missing_person,
            })
            .unwrap_err(),
    ] {
        assert_eq!(
            error,
            DomainError::MissingEntity {
                entity: "person",
                id: missing_person,
            }
        );
    }

    assert!(document.persons.contains_key(&person));
    assert!(document.union_participants.is_empty());
    assert!(document.visual_group_members.is_empty());
    assert!(document.event_participations.is_empty());
}

#[test]
fn membership_removal_rejects_missing_owner_before_relation_lookup() {
    let mut document = TreeDocument::default();
    let person = add_person(&mut document, "Ada");
    let missing_owner = uuid::Uuid::new_v4();

    assert_eq!(
        document
            .apply(DomainCommand::RemoveUnionParticipant {
                union: missing_owner,
                person,
            })
            .unwrap_err(),
        DomainError::MissingEntity {
            entity: "union",
            id: missing_owner,
        }
    );
    assert_eq!(
        document
            .apply(DomainCommand::RemoveVisualGroupMember {
                group: missing_owner,
                person,
            })
            .unwrap_err(),
        DomainError::MissingEntity {
            entity: "visual group",
            id: missing_owner,
        }
    );
    assert_eq!(
        document
            .apply(DomainCommand::RemoveEventParticipation {
                event: missing_owner,
                person,
            })
            .unwrap_err(),
        DomainError::MissingEntity {
            entity: "event",
            id: missing_owner,
        }
    );
}

#[test]
fn parentage_commands_reject_self_and_duplicates_before_mutation() {
    let mut document = TreeDocument::default();
    let parent = add_person(&mut document, "Parent");
    let child = add_person(&mut document, "Child");

    assert_eq!(
        document
            .apply(DomainCommand::AddParentage {
                parent,
                child: parent,
                kind: ParentageKind::Biological,
                note: String::new(),
                union: None,
            })
            .unwrap_err(),
        DomainError::SelfParentage { person: parent }
    );
    let created = document
        .apply(DomainCommand::AddParentage {
            parent,
            child,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap();
    assert_eq!(created.created.len(), 1);
    assert_eq!(
        document
            .apply(DomainCommand::AddParentage {
                parent,
                child,
                kind: ParentageKind::Biological,
                note: String::new(),
                union: None,
            })
            .unwrap_err(),
        DomainError::DuplicateRelation {
            relation: "parentage"
        }
    );
    assert_eq!(document.parentages.len(), 1);
}

#[test]
fn removing_owner_entities_cascades_their_memberships() {
    let mut document = TreeDocument::default();
    let person = add_person(&mut document, "Ada");
    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Partnership")))
        .unwrap()
        .created[0];
    let group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Branch",
        )))
        .unwrap()
        .created[0];
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("Coronation")))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddUnionParticipant { union, person })
        .unwrap();
    document
        .apply(DomainCommand::AddVisualGroupMember { group, person })
        .unwrap();
    document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person,
            direction: EventLineDirection::Line,
            note: String::new(),
        })
        .unwrap();

    assert_eq!(
        document
            .apply(DomainCommand::RemoveUnion(union))
            .unwrap()
            .deleted,
        vec![union]
    );
    assert_eq!(
        document
            .apply(DomainCommand::RemoveVisualGroup(group))
            .unwrap()
            .deleted,
        vec![group]
    );
    assert_eq!(
        document
            .apply(DomainCommand::RemoveEvent(event))
            .unwrap()
            .deleted,
        vec![event]
    );
    assert!(document.union_participants.is_empty());
    assert!(document.visual_group_members.is_empty());
    assert!(document.event_participations.is_empty());
}
