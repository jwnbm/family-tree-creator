use family_tree_creator::{
    core::tree::{
        Event, EventRelation, EventRelationType, Family, FamilyTree, Gender as LegacyGender,
        ParentChild, Person as LegacyPerson, PersonDisplayMode, Spouse,
    },
    domain::{
        ConversionError, ConversionIssue, EventLineDirection, LegacyConversion, Media, Person,
        TreeDocument, Union, UnionKind, UnionParticipant, VisualGroupMember,
        date::{Calendar, DatePrecision, DateQualifier, DateValue, HistoricalDate},
    },
};
use uuid::Uuid;

#[test]
fn invalid_legacy_event_date_round_trips_exactly() {
    let mut tree = full_fixture();
    let id = *tree.events.keys().next().unwrap();
    tree.events.get_mut(&id).unwrap().date = Some("  circa spring / unknown 年  ".into());
    let (document, _) = LegacyConversion::from_tree(&tree);
    let restored = LegacyConversion::to_tree(&document).unwrap();
    assert_eq!(restored.events[&id].date, tree.events[&id].date);
}

#[test]
fn conflicting_event_dates_are_rejected_by_every_domain_gate() {
    use family_tree_creator::domain::{DomainCommand, DomainError, EventDraft};
    let (mut document, _) = LegacyConversion::from_tree(&full_fixture());
    let id = *document.events.keys().next().unwrap();
    document.events.get_mut(&id).unwrap().legacy_date_raw = Some("unparsed".into());
    assert!(document.events[&id].occurred.is_some());
    assert!(
        document
            .validate()
            .iter()
            .any(|issue| issue.code == "conflicting_legacy_date" && issue.entity_ids == vec![id])
    );
    assert!(LegacyConversion::to_tree(&document).is_err());
    let mut draft = EventDraft::named("Conflict");
    draft.occurred = document.events[&id].occurred;
    draft.legacy_date_raw = Some("unparsed".into());
    for command in [
        DomainCommand::AddEvent(draft.clone()),
        DomainCommand::UpdateEvent { id, draft },
    ] {
        let before = document.clone();
        assert!(matches!(
            document.apply(command),
            Err(DomainError::InvalidDate {
                field: "event.occurred",
                ..
            })
        ));
        assert_eq!(document, before);
    }
}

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

fn representable_document() -> TreeDocument {
    LegacyConversion::from_tree(&full_fixture()).0
}

#[test]
fn direct_legacy_conversion_reports_every_nonempty_photo_path_it_cannot_import() {
    // Break caught: the domain adapter drops photo paths while leaving photo_id empty.
    let mut legacy = FamilyTree::default();
    for (id, path) in [(1, Some("photos/portrait.png")), (2, Some("")), (3, None)] {
        let mut person = person(id, "Photo owner", (0.0, 0.0));
        person.photo_path = path.map(str::to_owned);
        legacy.persons.insert(person.id, person);
    }
    let (document, issues) = LegacyConversion::from_tree(&legacy);
    assert_eq!(
        issues,
        vec![ConversionIssue {
            code: "unsupported_legacy_photo".into(),
            entity: Uuid::from_u128(1),
            field: "photo_path".into(),
            value: "photos/portrait.png".into(),
        }]
    );
    assert!(
        document
            .persons
            .values()
            .all(|person| person.photo_id.is_none())
    );
    assert!(document.media.is_empty());
}

#[test]
fn reverse_conversion_preserves_presentation_and_invalid_person_dates() {
    // Break caught: compatibility values or invalid date text default away on legacy export.
    let id = Uuid::from_u128(1);
    let mut legacy = FamilyTree::default();
    let mut original = person(1, "Compatibility", (13.5, -2.5));
    original.birth = Some("unknown birth text".into());
    original.death = Some("invalid death text".into());
    original.deceased = true;
    original.display_mode = PersonDisplayMode::NameAndPhoto;
    original.photo_scale = 1.75;
    original.parent_edge_bend_percent = 32.0;
    legacy.persons.insert(id, original);
    let (document, _) = LegacyConversion::from_tree(&legacy);
    assert_eq!(document.persons[&id].birth, None);
    assert_eq!(document.persons[&id].death, None);
    assert_eq!(
        document.persons[&id].legacy_birth_date_raw.as_deref(),
        Some("unknown birth text")
    );
    assert_eq!(
        document.persons[&id].legacy_death_date_raw.as_deref(),
        Some("invalid death text")
    );
    let restored = LegacyConversion::to_tree(&document).unwrap();
    let person = &restored.persons[&id];
    assert_eq!(person.birth.as_deref(), Some("unknown birth text"));
    assert_eq!(person.death.as_deref(), Some("invalid death text"));
    assert!(person.deceased);
    assert_eq!(person.display_mode, PersonDisplayMode::NameAndPhoto);
    assert_eq!(person.photo_scale, 1.75);
    assert_eq!(person.parent_edge_bend_percent, 32.0);
}

#[test]
fn typed_and_raw_person_dates_conflict_in_validation_and_legacy_export() {
    // Break caught: choosing typed or raw dates silently would discard the other value.
    let id = Uuid::from_u128(1);
    let typed = HistoricalDate::exact(DateValue::year_month_day(1843, 1, 1).unwrap());
    for field in ["birth", "death"] {
        let mut document = representable_document();
        let person = document.persons.get_mut(&id).unwrap();
        if field == "birth" {
            person.birth = Some(typed);
            person.legacy_birth_date_raw = Some("raw birth".into());
        } else {
            person.death = Some(typed);
            person.legacy_death_date_raw = Some("raw death".into());
        }
        assert!(
            document
                .validate()
                .iter()
                .any(|issue| issue.code == "conflicting_legacy_date"
                    && issue.severity == family_tree_creator::domain::IssueSeverity::Error)
        );
        assert!(
            matches!(LegacyConversion::to_tree(&document), Err(ConversionError::Unsupported { entity: "person", id: actual_id, field: actual_field, .. }) if actual_id == id && actual_field == field)
        );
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
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == "invalid_legacy_date")
    );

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
    assert!(document.event_participations.values().any(|participation| {
        participation.person == first
            && participation.direction == EventLineDirection::ArrowToPerson
    }));
    assert!(document.event_participations.values().any(|participation| {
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
            alive_confirmed_year: None,
            id: first,
            name: "First".to_string(),
            gender: family_tree_creator::domain::Gender::NonBinary,
            birth: None,
            death: None,
            deceased: false,
            memo: String::new(),
            position: Default::default(),
            photo_id: None,
            writing_mode: Default::default(),
            legacy_display_mode: Default::default(),
            legacy_photo_scale: 1.0,
            legacy_parent_edge_bend_percent: 50.0,
            legacy_birth_date_raw: None,
            legacy_death_date_raw: None,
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
            alive_confirmed_year: None,
            id: second,
            name: "Second".to_string(),
            gender: family_tree_creator::domain::Gender::Unknown,
            birth: None,
            death: None,
            deceased: false,
            memo: String::new(),
            position: Default::default(),
            photo_id: None,
            writing_mode: Default::default(),
            legacy_display_mode: Default::default(),
            legacy_photo_scale: 1.0,
            legacy_parent_edge_bend_percent: 50.0,
            legacy_birth_date_raw: None,
            legacy_death_date_raw: None,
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

#[test]
fn import_reports_malformed_legacy_map_identities_in_stable_order() {
    let first = Uuid::from_u128(1);
    let event_id = Uuid::from_u128(3);
    let mut legacy = FamilyTree::default();
    legacy
        .persons
        .insert(Uuid::from_u128(20), person(1, "first", (0.0, 0.0)));
    legacy
        .persons
        .insert(Uuid::from_u128(10), person(1, "second", (1.0, 1.0)));
    legacy.events.insert(
        Uuid::from_u128(30),
        Event {
            id: event_id,
            name: "event".to_string(),
            date: None,
            description: String::new(),
            position: (0.0, 0.0),
            color: (1, 2, 3),
        },
    );

    let (document, issues) = LegacyConversion::from_tree(&legacy);
    assert_eq!(document.persons.len(), 1);
    assert_eq!(document.persons[&first].name, "second");
    assert_eq!(document.events.len(), 1);
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == "legacy_map_key_id_mismatch")
    );
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == "duplicate_legacy_embedded_id")
    );
    assert!(issues.windows(2).all(|pair| {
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

    let mut reordered = FamilyTree::default();
    reordered
        .persons
        .insert(Uuid::from_u128(10), person(1, "second", (1.0, 1.0)));
    reordered
        .persons
        .insert(Uuid::from_u128(20), person(1, "first", (0.0, 0.0)));
    reordered.events.insert(
        Uuid::from_u128(30),
        Event {
            id: event_id,
            name: "event".to_string(),
            date: None,
            description: String::new(),
            position: (0.0, 0.0),
            color: (1, 2, 3),
        },
    );
    let (reordered_document, reordered_issues) = LegacyConversion::from_tree(&reordered);
    assert_eq!(document.persons, reordered_document.persons);
    assert_eq!(document.events, reordered_document.events);
    assert_eq!(issues, reordered_issues);
}

#[test]
fn export_rejects_every_malformed_keyed_identity_and_collision() {
    let base = representable_document();
    let first = Uuid::from_u128(1);
    let mut malformed = Vec::new();

    let mut persons = base.clone();
    let person = persons.persons.remove(&first).unwrap();
    persons.persons.insert(Uuid::from_u128(101), person);
    malformed.push(persons);

    let mut parentages = base.clone();
    let (id, parentage) = parentages
        .parentages
        .iter()
        .next()
        .map(|(id, value)| (*id, value.clone()))
        .unwrap();
    parentages.parentages.remove(&id);
    parentages
        .parentages
        .insert(Uuid::from_u128(102), parentage);
    malformed.push(parentages);

    let mut unions = base.clone();
    let (id, union) = unions
        .unions
        .iter()
        .next()
        .map(|(id, value)| (*id, value.clone()))
        .unwrap();
    unions.unions.remove(&id);
    unions.unions.insert(Uuid::from_u128(103), union);
    malformed.push(unions);

    let mut groups = base.clone();
    let (id, group) = groups
        .visual_groups
        .iter()
        .next()
        .map(|(id, value)| (*id, value.clone()))
        .unwrap();
    groups.visual_groups.remove(&id);
    groups.visual_groups.insert(Uuid::from_u128(104), group);
    malformed.push(groups);

    let mut events = base.clone();
    let (id, event) = events
        .events
        .iter()
        .next()
        .map(|(id, value)| (*id, value.clone()))
        .unwrap();
    events.events.remove(&id);
    events.events.insert(Uuid::from_u128(105), event);
    malformed.push(events);

    let mut media = base.clone();
    media.media.insert(
        Uuid::from_u128(106),
        Media {
            id: Uuid::from_u128(107),
            filename: "photo.png".to_string(),
            mime_type: "image/png".to_string(),
            bytes: vec![].into(),
        },
    );
    malformed.push(media);

    for document in malformed {
        assert!(matches!(
            LegacyConversion::to_tree(&document),
            Err(ConversionError::KeyEmbeddedIdMismatch { .. })
        ));
    }

    let mut collision = base;
    let original = collision.persons[&first].clone();
    collision.persons.insert(Uuid::from_u128(108), original);
    assert!(matches!(
        LegacyConversion::to_tree(&collision),
        Err(ConversionError::EmbeddedIdCollision { .. })
    ));
}

#[test]
fn export_rejects_all_unrepresentable_domain_branches_and_malformed_dates() {
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);
    let child = Uuid::from_u128(3);
    let exact = HistoricalDate::exact(DateValue::year_month_day(1200, 1, 2).unwrap());
    let mut cases = Vec::new();

    let mut qualified = representable_document();
    qualified.persons.get_mut(&first).unwrap().birth = Some(
        HistoricalDate::new(
            DateQualifier::Before,
            DateValue::year(1200),
            None,
            Calendar::Unspecified,
        )
        .unwrap(),
    );
    cases.push(("qualified date", qualified));

    let mut ranged = representable_document();
    ranged.persons.get_mut(&first).unwrap().birth = Some(
        HistoricalDate::new(
            DateQualifier::Range,
            DateValue::year(1200),
            Some(DateValue::year(1201)),
            Calendar::Unspecified,
        )
        .unwrap(),
    );
    cases.push(("range date", ranged));

    let mut calendar = representable_document();
    calendar.persons.get_mut(&first).unwrap().birth = Some(
        HistoricalDate::new(
            DateQualifier::Exact,
            DateValue::year_month_day(1200, 1, 2).unwrap(),
            None,
            Calendar::ProlepticGregorian,
        )
        .unwrap(),
    );
    cases.push(("non-legacy calendar", calendar));

    let mut malformed_date = representable_document();
    malformed_date.persons.get_mut(&first).unwrap().birth = Some(HistoricalDate {
        qualifier: DateQualifier::Exact,
        precision: DatePrecision::Day,
        start: Some(DateValue {
            year: 1200,
            month: Some(13),
            day: Some(40),
        }),
        end: None,
        calendar: Calendar::Unspecified,
    });
    cases.push(("malformed public date value", malformed_date));

    let mut photo = representable_document();
    photo.persons.get_mut(&first).unwrap().photo_id = Some(Uuid::from_u128(20));
    cases.push(("photo id", photo));

    let mut media = representable_document();
    media.media.insert(
        Uuid::from_u128(21),
        Media {
            id: Uuid::from_u128(21),
            filename: "photo.png".to_string(),
            mime_type: "image/png".to_string(),
            bytes: vec![].into(),
        },
    );
    cases.push(("media", media));

    for field in ["valid_from", "valid_to", "note", "union"] {
        let mut parentage = representable_document();
        let item = parentage.parentages.values_mut().next().unwrap();
        match field {
            "valid_from" => item.valid_from = Some(exact),
            "valid_to" => item.valid_to = Some(exact),
            "note" => item.note = "note".to_string(),
            "union" => item.union = parentage.unions.keys().next().copied(),
            _ => unreachable!(),
        }
        cases.push((field, parentage));
    }

    for field in ["started", "ended", "ended_reason"] {
        let mut union = representable_document();
        let item = union.unions.values_mut().next().unwrap();
        match field {
            "started" => item.started = Some(exact),
            "ended" => item.ended = Some(exact),
            "ended_reason" => item.ended_reason = "reason".to_string(),
            _ => unreachable!(),
        }
        cases.push((field, union));
    }

    let mut one_participant = representable_document();
    let union_id = *one_participant.unions.keys().next().unwrap();
    one_participant
        .union_participants
        .retain(|participant| !(participant.union == union_id && participant.person == second));
    cases.push(("one participant", one_participant));

    let mut three_participants = representable_document();
    let union_id = *three_participants.unions.keys().next().unwrap();
    three_participants
        .union_participants
        .insert(UnionParticipant {
            union: union_id,
            person: child,
        });
    cases.push(("three participants", three_participants));

    let mut duplicate_pair = representable_document();
    let original_id = *duplicate_pair.unions.keys().next().unwrap();
    let mut duplicate = duplicate_pair.unions[&original_id].clone();
    duplicate.id = Uuid::from_u128(22);
    duplicate_pair
        .unions
        .insert(duplicate.id, duplicate.clone());
    duplicate_pair.union_participants.insert(UnionParticipant {
        union: duplicate.id,
        person: first,
    });
    duplicate_pair.union_participants.insert(UnionParticipant {
        union: duplicate.id,
        person: second,
    });
    cases.push(("duplicate spouse pair", duplicate_pair));

    let mut orphan_participant = representable_document();
    orphan_participant
        .union_participants
        .insert(UnionParticipant {
            union: Uuid::from_u128(23),
            person: first,
        });
    cases.push(("orphan union participant", orphan_participant));

    for (name, document) in cases {
        assert!(LegacyConversion::to_tree(&document).is_err(), "{name}");
    }
}

#[test]
fn legacy_export_rejects_julian_dates_without_relabeling_them() {
    let first = Uuid::from_u128(1);
    let mut document = representable_document();
    document.persons.get_mut(&first).unwrap().birth = Some(
        HistoricalDate::new(
            DateQualifier::Exact,
            DateValue {
                year: 1700,
                month: Some(2),
                day: Some(29),
            },
            None,
            Calendar::Julian,
        )
        .unwrap(),
    );

    assert!(matches!(
        LegacyConversion::to_tree(&document),
        Err(ConversionError::Unsupported { field: "birth", .. })
    ));
}
