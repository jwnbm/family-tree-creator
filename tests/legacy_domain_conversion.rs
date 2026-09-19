use family_tree_creator::{
    core::tree::{
        Event, EventRelation, EventRelationType, Family, FamilyTree, Gender as LegacyGender,
        ParentChild, Person as LegacyPerson, PersonDisplayMode, Spouse,
    },
    domain::{
        date::{DateValue, HistoricalDate},
        EventLineDirection, LegacyConversion, Person, TreeDocument, Union, UnionKind,
        UnionParticipant, VisualGroupMember,
    },
};
use uuid::Uuid;

fn person(id: u128, name: &str, position: (f32, f32)) -> LegacyPerson {
    LegacyPerson {
        id: Uuid::from_u128(id),
        name: name.to_string(),
        gender: LegacyGender::Unknown,
        birth: None,
        memo: String::new(),
        position,
        deceased: false,
        death: None,
        photo_path: None,
        display_mode: PersonDisplayMode::NameOnly,
        photo_scale: 1.0,
        parent_edge_bend_percent: 50.0,
    }
}

fn full_fixture() -> FamilyTree {
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);
    let child = Uuid::from_u128(3);
    let family = Uuid::from_u128(4);
    let event = Uuid::from_u128(5);

    let mut first_person = person(1, "First", (12.5, -4.0));
    first_person.gender = LegacyGender::Female;
    first_person.birth = Some("+0000-03-15".to_string());
    let mut second_person = person(2, "Second", (9.0, 6.0));
    second_person.gender = LegacyGender::Male;
    second_person.deceased = true;
    second_person.death = Some("not-a-date".to_string());

    FamilyTree {
        persons: [
            (first, first_person),
            (second, second_person),
            (child, person(3, "Child", (4.0, 8.0))),
        ]
        .into_iter()
        .collect(),
        edges: vec![
            ParentChild {
                parent: first,
                child,
                kind: "biological".to_string(),
            },
            ParentChild {
                parent: second,
                child,
                kind: "adoptive".to_string(),
            },
        ],
        spouses: vec![Spouse {
            person1: second,
            person2: first,
            memo: "fixture union".to_string(),
        }],
        families: vec![Family {
            id: family,
            name: "Fixture family".to_string(),
            members: vec![first, second, child],
            color: Some((10, 20, 30)),
        }],
        events: [(
            event,
            Event {
                id: event,
                name: "BCE event".to_string(),
                date: Some("-0001-12-31".to_string()),
                description: "fixture event".to_string(),
                position: (100.0, 200.0),
                color: (7, 8, 9),
            },
        )]
        .into_iter()
        .collect(),
        event_relations: vec![
            EventRelation {
                event,
                person: first,
                relation_type: EventRelationType::ArrowToPerson,
                memo: "to person".to_string(),
            },
            EventRelation {
                event,
                person: second,
                relation_type: EventRelationType::ArrowToEvent,
                memo: "to event".to_string(),
            },
        ],
    }
}

#[test]
fn converts_full_legacy_fixture_without_losing_representable_values() {
    let legacy = full_fixture();
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);
    let family = Uuid::from_u128(4);
    let event = Uuid::from_u128(5);

    let (document, issues) = LegacyConversion::from_tree(&legacy);
    assert_eq!(document.persons.len(), legacy.persons.len());
    assert_eq!(document.unions.len(), legacy.spouses.len());
    assert!(issues
        .iter()
        .any(|issue| issue.code == "invalid_legacy_date"));

    assert_eq!(document.persons[&first].id, first);
    assert_eq!(document.persons[&first].position.x, 12.5);
    assert_eq!(document.persons[&first].position.y, -4.0);
    assert_eq!(
        document.persons[&first].birth.unwrap().start.unwrap().year,
        0
    );
    assert_eq!(document.events[&event].id, event);
    assert_eq!(document.events[&event].position.x, 100.0);
    assert_eq!(
        document.events[&event]
            .occurred
            .unwrap()
            .start
            .unwrap()
            .year,
        -1
    );
    assert_eq!(document.visual_groups[&family].id, family);
    assert_eq!(document.visual_groups[&family].color.unwrap().red, 10);
    assert_eq!(document.parentages.len(), 2);
    assert!(document.parentages.values().any(|parentage| matches!(
        parentage.kind,
        family_tree_creator::domain::ParentageKind::Biological
    )));
    assert!(document.parentages.values().any(|parentage| matches!(
        parentage.kind,
        family_tree_creator::domain::ParentageKind::Adoptive
    )));
    assert_eq!(document.union_participants.len(), 2);
    let union = document.unions.values().next().unwrap();
    let participants: Vec<_> = document
        .union_participants
        .iter()
        .filter(|participant| participant.union == union.id)
        .map(|participant| participant.person)
        .collect();
    assert_eq!(participants, vec![first, second]);
    assert!(document.event_participations.iter().any(|participation| {
        participation.person == first
            && participation.direction == EventLineDirection::ArrowToPerson
    }));
    assert!(document.event_participations.iter().any(|participation| {
        participation.person == second
            && participation.direction == EventLineDirection::ArrowToEvent
    }));
    assert!(issues.iter().any(|issue| {
        issue.entity == second && issue.field == "death" && issue.value == "not-a-date"
    }));

    let round_tripped = LegacyConversion::to_tree(&document).unwrap();
    assert_eq!(round_tripped.persons[&first].id, first);
    assert_eq!(round_tripped.persons[&first].position, (12.5, -4.0));
    assert_eq!(round_tripped.events[&event].id, event);
    assert_eq!(round_tripped.events[&event].position, (100.0, 200.0));
    assert_eq!(round_tripped.families[0].id, family);
    assert_eq!(round_tripped.spouses[0].person1, first);
    assert_eq!(round_tripped.spouses[0].person2, second);
}

#[test]
fn normalizes_spouse_identity_regardless_of_legacy_person_order() {
    let mut forward = full_fixture();
    let mut reverse = full_fixture();
    let spouse = &mut reverse.spouses[0];
    std::mem::swap(&mut spouse.person1, &mut spouse.person2);

    let (forward_document, _) = LegacyConversion::from_tree(&forward);
    let (reverse_document, _) = LegacyConversion::from_tree(&reverse);
    assert_eq!(
        forward_document.unions.keys().collect::<Vec<_>>(),
        reverse_document.unions.keys().collect::<Vec<_>>()
    );
    assert_eq!(
        forward_document.union_participants,
        reverse_document.union_participants
    );

    forward.spouses[0].person1 = Uuid::from_u128(1);
    forward.spouses[0].person2 = Uuid::from_u128(2);
    let (normalized_document, _) = LegacyConversion::from_tree(&forward);
    assert_eq!(
        normalized_document.unions.keys().collect::<Vec<_>>(),
        reverse_document.unions.keys().collect::<Vec<_>>()
    );
}

#[test]
fn reverse_conversion_rejects_new_domain_features_legacy_cannot_encode() {
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);
    let union_id = Uuid::from_u128(3);
    let mut document = TreeDocument::default();
    document.persons.insert(
        first,
        Person {
            id: first,
            name: "First".to_string(),
            gender: family_tree_creator::domain::Gender::NonBinary,
            birth: None,
            death: None,
            memo: String::new(),
            position: Default::default(),
            photo_id: None,
        },
    );
    assert!(LegacyConversion::to_tree(&document).is_err());

    document.persons.get_mut(&first).unwrap().gender = family_tree_creator::domain::Gender::Unknown;
    document.persons.get_mut(&first).unwrap().birth =
        Some(HistoricalDate::exact(DateValue::year(1200)));
    assert!(LegacyConversion::to_tree(&document).is_err());

    document.persons.get_mut(&first).unwrap().birth = None;
    document.persons.insert(
        second,
        Person {
            id: second,
            name: "Second".to_string(),
            gender: family_tree_creator::domain::Gender::Unknown,
            birth: None,
            death: None,
            memo: String::new(),
            position: Default::default(),
            photo_id: None,
        },
    );
    document.unions.insert(
        union_id,
        Union {
            id: union_id,
            kind: UnionKind::Partnership,
            started: None,
            ended: None,
            ended_reason: String::new(),
            note: String::new(),
        },
    );
    document.union_participants.insert(UnionParticipant {
        union: union_id,
        person: first,
    });
    document.union_participants.insert(UnionParticipant {
        union: union_id,
        person: second,
    });
    assert!(LegacyConversion::to_tree(&document).is_err());

    document.unions.get_mut(&union_id).unwrap().kind = UnionKind::Marriage;
    document.visual_group_members.insert(VisualGroupMember {
        group: Uuid::from_u128(4),
        person: first,
    });
    assert!(LegacyConversion::to_tree(&document).is_err());
}
