use family_tree_creator::domain::{
    DomainCommand, EventDraft, EventLineDirection, MediaDraft, ParentageKind, PersonDraft,
    TreeDocument, UnionDraft, VisualGroupDraft,
};

fn add_person(document: &mut TreeDocument, name: &str) -> uuid::Uuid {
    document
        .apply(DomainCommand::AddPerson(PersonDraft::named(name)))
        .unwrap()
        .created[0]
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
    assert!(document
        .union_participants
        .iter()
        .all(|participant| participant.person != parent));
    assert!(document
        .visual_group_members
        .iter()
        .all(|member| member.person != parent));
    assert!(document
        .event_participations
        .iter()
        .all(|participation| participation.person != parent));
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

    assert!(document
        .apply(DomainCommand::AddUnionParticipant { union, person })
        .is_err());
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

    assert!(document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person,
            direction: EventLineDirection::ArrowToPerson,
            note: "second".to_owned(),
        })
        .is_err());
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
