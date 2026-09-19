use family_tree_creator::domain::date::*;
use family_tree_creator::domain::*;

fn person(doc: &mut TreeDocument) -> uuid::Uuid {
    doc.apply(DomainCommand::AddPerson(PersonDraft::named("Person")))
        .unwrap()
        .created[0]
}
fn invalid_date() -> HistoricalDate {
    HistoricalDate {
        qualifier: DateQualifier::Exact,
        precision: DatePrecision::Day,
        start: Some(DateValue {
            year: 2025,
            month: Some(2),
            day: Some(29),
        }),
        end: None,
        calendar: Calendar::Unspecified,
    }
}

#[test]
fn malformed_date_construction_is_lossless_and_non_panicking() {
    let raw = DateValue {
        year: 2020,
        month: None,
        day: Some(3),
    };
    assert_eq!(HistoricalDate::exact(raw).start, Some(raw));
    assert!(HistoricalDate::new(DateQualifier::About, raw, None, Calendar::Unspecified).is_err());
}

#[test]
fn malformed_dates_are_rejected_at_serde_boundary() {
    let json = serde_json::to_string(&invalid_date()).unwrap();
    assert!(serde_json::from_str::<HistoricalDate>(&json).is_err());
    assert!(serde_json::from_str::<DateValue>(r#"{"year":2000,"month":null,"day":2}"#).is_err());
}

#[test]
fn julian_dates_are_accepted_and_rejected_at_command_and_document_boundaries() {
    let valid_julian = HistoricalDate::new(
        DateQualifier::Exact,
        DateValue {
            year: 1700,
            month: Some(2),
            day: Some(29),
        },
        None,
        Calendar::Julian,
    )
    .unwrap();
    let invalid_julian = HistoricalDate {
        start: Some(DateValue {
            year: 1701,
            month: Some(2),
            day: Some(29),
        }),
        ..valid_julian
    };
    let julian_day_zero = HistoricalDate {
        start: Some(DateValue {
            year: 1700,
            month: Some(2),
            day: Some(0),
        }),
        ..valid_julian
    };

    let mut document = TreeDocument::default();
    let mut draft = PersonDraft::named("Julian");
    draft.birth = Some(valid_julian);
    let id = document
        .apply(DomainCommand::AddPerson(draft))
        .unwrap()
        .created[0];
    assert!(document.validate().is_empty());

    for invalid_date in [invalid_julian, julian_day_zero] {
        let mut invalid_draft = PersonDraft::named("Invalid Julian");
        invalid_draft.birth = Some(invalid_date);
        assert!(matches!(
            document.apply(DomainCommand::AddPerson(invalid_draft)),
            Err(DomainError::InvalidDate { .. })
        ));
    }
    document.persons.get_mut(&id).unwrap().birth = Some(julian_day_zero);
    assert!(
        document
            .validate()
            .iter()
            .any(|issue| issue.code == "invalid_date")
    );
}

#[test]
fn date_bearing_commands_reject_invalid_dates_atomically() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let child = person(&mut doc);
    let relation = doc
        .apply(DomainCommand::AddParentage {
            parent: p,
            child,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap()
        .created[0];
    let union = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("union")))
        .unwrap()
        .created[0];
    let event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("event")))
        .unwrap()
        .created[0];
    let mut commands = Vec::new();
    for birth in [true, false] {
        let mut draft = PersonDraft::named("invalid");
        if birth {
            draft.birth = Some(invalid_date());
        } else {
            draft.death = Some(invalid_date());
        }
        commands.push(DomainCommand::AddPerson(draft.clone()));
        commands.push(DomainCommand::UpdatePerson { id: p, draft });
    }
    for first in [true, false] {
        let mut draft = UnionDraft::named("invalid");
        if first {
            draft.started = Some(invalid_date());
        } else {
            draft.ended = Some(invalid_date());
        }
        commands.push(DomainCommand::AddUnion(draft.clone()));
        commands.push(DomainCommand::UpdateUnion { id: union, draft });
        commands.push(DomainCommand::UpdateParentage {
            id: relation,
            draft: ParentageDraft {
                kind: ParentageKind::Biological,
                valid_from: first.then(invalid_date),
                valid_to: (!first).then(invalid_date),
                note: String::new(),
                union: None,
            },
        });
    }
    let mut draft = EventDraft::named("invalid");
    draft.occurred = Some(invalid_date());
    commands.push(DomainCommand::AddEvent(draft.clone()));
    commands.push(DomainCommand::UpdateEvent { id: event, draft });
    for command in commands {
        let before = doc.clone();
        assert!(doc.apply(command.clone()).is_err(), "accepted {command:?}");
        assert_eq!(doc, before);
    }
}

#[test]
fn participation_payload_edits_change_document_equality() {
    let mut doc = TreeDocument::default();
    let person = person(&mut doc);
    let event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("event")))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddEventParticipation {
        event,
        person,
        direction: EventLineDirection::Line,
        note: String::new(),
    })
    .unwrap();
    for (direction, note) in [
        (EventLineDirection::Line, "changed"),
        (EventLineDirection::ArrowToEvent, "changed"),
    ] {
        let before = doc.clone();
        doc.apply(DomainCommand::UpdateEventParticipation {
            event,
            person,
            direction,
            note: note.into(),
        })
        .unwrap();
        assert_ne!(doc, before);
    }
}

#[test]
fn validation_checks_key_identity_duplicate_parentages_and_union_cardinality() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let child = person(&mut doc);
    let union = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("union")))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddUnionParticipant { union, person: p })
        .unwrap();
    assert!(
        doc.validate()
            .iter()
            .any(|i| i.code == "insufficient_union_membership" && i.entity_ids == vec![union])
    );
    doc.apply(DomainCommand::AddUnionParticipant {
        union,
        person: child,
    })
    .unwrap();
    assert!(
        !doc.validate()
            .iter()
            .any(|i| i.code == "insufficient_union_membership")
    );
    let r = doc
        .apply(DomainCommand::AddParentage {
            parent: p,
            child,
            kind: ParentageKind::Custom("custom".into()),
            note: String::new(),
            union: None,
        })
        .unwrap()
        .created[0];
    let mut duplicate = doc.parentages[&r].clone();
    duplicate.id = uuid::Uuid::new_v4();
    doc.parentages.insert(duplicate.id, duplicate);
    assert!(
        doc.validate()
            .iter()
            .any(|i| i.code == "duplicate_parentage" && i.entity_ids.contains(&r))
    );
    doc.persons.get_mut(&p).unwrap().id = uuid::Uuid::new_v4();
    assert!(
        doc.validate()
            .iter()
            .any(|i| i.code == "map_key_id_mismatch" && i.entity_ids.contains(&p))
    );
}

#[test]
fn removing_person_reports_surviving_membership_owners() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let other = person(&mut doc);
    let union = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("union")))
        .unwrap()
        .created[0];
    let group = doc
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "group",
        )))
        .unwrap()
        .created[0];
    let event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("event")))
        .unwrap()
        .created[0];
    for person in [p, other] {
        doc.apply(DomainCommand::AddUnionParticipant { union, person })
            .unwrap();
        doc.apply(DomainCommand::AddVisualGroupMember { group, person })
            .unwrap();
        doc.apply(DomainCommand::AddEventParticipation {
            event,
            person,
            direction: EventLineDirection::Line,
            note: String::new(),
        })
        .unwrap();
    }
    let unrelated_union = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("unrelated")))
        .unwrap()
        .created[0];
    let unrelated_group = doc
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "unrelated",
        )))
        .unwrap()
        .created[0];
    let unrelated_event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("unrelated")))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddUnionParticipant {
        union: unrelated_union,
        person: other,
    })
    .unwrap();
    doc.apply(DomainCommand::AddVisualGroupMember {
        group: unrelated_group,
        person: other,
    })
    .unwrap();
    doc.apply(DomainCommand::AddEventParticipation {
        event: unrelated_event,
        person: other,
        direction: EventLineDirection::Line,
        note: "untouched".into(),
    })
    .unwrap();
    let relation = doc
        .apply(DomainCommand::AddParentage {
            parent: p,
            child: other,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap()
        .created[0];
    let mut expected = vec![union, group, event];
    expected.sort();
    let result = doc.apply(DomainCommand::RemovePerson(p)).unwrap();
    assert_eq!(result.updated, expected);
    assert_eq!(result.deleted, vec![p, relation]);
    assert_eq!(doc.union_participants.len(), 2);
    assert_eq!(doc.visual_group_members.len(), 2);
    assert_eq!(doc.event_participations.len(), 2);
    assert_eq!(
        doc.event_participations[&EventParticipationKey {
            event: unrelated_event,
            person: other
        }]
            .note,
        "untouched"
    );
}

#[test]
fn legacy_deceased_without_death_date_survives_round_trip() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let mut tree = LegacyConversion::to_tree(&doc).unwrap();
    tree.persons.get_mut(&p).unwrap().deceased = true;
    let (imported, issues) = LegacyConversion::from_tree(&tree);
    assert!(issues.is_empty());
    let exported = LegacyConversion::to_tree(&imported).unwrap();
    assert!(exported.persons[&p].deceased);
    assert_eq!(exported.persons[&p].death, None);
}

#[test]
fn legacy_export_rejects_reserved_custom_parentage_labels() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let child = person(&mut doc);
    for label in [
        "biological",
        "adoptive",
        "foster",
        "step",
        "guardian",
        "unknown",
    ] {
        let r = doc
            .apply(DomainCommand::AddParentage {
                parent: p,
                child,
                kind: ParentageKind::Custom(label.into()),
                note: String::new(),
                union: None,
            })
            .unwrap()
            .created[0];
        assert!(
            matches!(LegacyConversion::to_tree(&doc), Err(ConversionError::Unsupported { id, field: "kind", .. }) if id == r),
            "accepted {label}"
        );
        doc.apply(DomainCommand::RemoveParentage(r)).unwrap();
    }
}

#[test]
fn every_keyed_entity_and_date_field_is_validated_deterministically() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let child = person(&mut doc);
    let r = doc
        .apply(DomainCommand::AddParentage {
            parent: p,
            child,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap()
        .created[0];
    let u = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("u")))
        .unwrap()
        .created[0];
    let e = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("e")))
        .unwrap()
        .created[0];
    let g = doc
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named("g")))
        .unwrap()
        .created[0];
    let m = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "m",
            "image/png",
            vec![],
        )))
        .unwrap()
        .created[0];
    doc.persons.get_mut(&p).unwrap().birth = Some(invalid_date());
    doc.persons.get_mut(&p).unwrap().death = Some(invalid_date());
    doc.parentages.get_mut(&r).unwrap().valid_from = Some(invalid_date());
    doc.parentages.get_mut(&r).unwrap().valid_to = Some(invalid_date());
    doc.unions.get_mut(&u).unwrap().started = Some(invalid_date());
    doc.unions.get_mut(&u).unwrap().ended = Some(invalid_date());
    doc.events.get_mut(&e).unwrap().occurred = Some(invalid_date());
    doc.persons.get_mut(&p).unwrap().id = uuid::Uuid::nil();
    doc.parentages.get_mut(&r).unwrap().id = uuid::Uuid::nil();
    doc.unions.get_mut(&u).unwrap().id = uuid::Uuid::nil();
    doc.events.get_mut(&e).unwrap().id = uuid::Uuid::nil();
    doc.visual_groups.get_mut(&g).unwrap().id = uuid::Uuid::nil();
    doc.media.get_mut(&m).unwrap().id = uuid::Uuid::nil();
    let issues = doc.validate();
    assert_eq!(
        issues.iter().filter(|i| i.code == "invalid_date").count(),
        7
    );
    for id in [p, r, u, e, g, m] {
        assert!(issues.iter().any(
            |i| i.code == "map_key_id_mismatch" && i.entity_ids == vec![id, uuid::Uuid::nil()]
        ));
    }
    assert!(
        issues
            .iter()
            .filter(|i| i.code == "invalid_date")
            .all(|i| i.severity == IssueSeverity::Error)
    );
    assert_eq!(issues, doc.validate());
}

#[test]
fn duplicate_parentage_validation_uses_typed_kind_and_custom_label() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let child = person(&mut doc);
    for kind in [
        ParentageKind::Biological,
        ParentageKind::Custom("biological".into()),
        ParentageKind::Custom("other".into()),
    ] {
        doc.apply(DomainCommand::AddParentage {
            parent: p,
            child,
            kind,
            note: String::new(),
            union: None,
        })
        .unwrap();
    }
    assert!(
        !doc.validate()
            .iter()
            .any(|i| i.code == "duplicate_parentage")
    );
    let first = doc
        .parentages
        .values()
        .find(|p| p.kind == ParentageKind::Custom("other".into()))
        .unwrap()
        .clone();
    let mut second = first.clone();
    second.id = uuid::Uuid::new_v4();
    second.note = "different metadata is still the same relationship".into();
    let mut ids = vec![first.id, second.id];
    ids.sort();
    doc.parentages.insert(second.id, second);
    let duplicates: Vec<_> = doc
        .validate()
        .into_iter()
        .filter(|i| i.code == "duplicate_parentage")
        .collect();
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].entity_ids, ids);
    assert_eq!(duplicates[0].severity, IssueSeverity::Error);
}

#[test]
fn participation_key_mismatch_is_reported_and_cannot_be_exported_silently() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let other = person(&mut doc);
    let event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("event")))
        .unwrap()
        .created[0];
    let key = EventParticipationKey { event, person: p };
    doc.event_participations.insert(
        key,
        EventParticipation {
            event,
            person: other,
            direction: EventLineDirection::Line,
            note: String::new(),
        },
    );
    assert!(
        doc.validate().iter().any(
            |i| i.code == "map_key_id_mismatch" && i.entity_ids == vec![event, p, event, other]
        )
    );
    assert!(LegacyConversion::to_tree(&doc).is_err());
}

#[test]
fn deceased_is_independent_of_death_date_in_commands_serde_and_legacy() {
    let mut doc = TreeDocument::default();
    let draft = PersonDraft {
        deceased: true,
        ..PersonDraft::named("deceased")
    };
    let p = doc.apply(DomainCommand::AddPerson(draft)).unwrap().created[0];
    assert!(doc.persons[&p].deceased);
    let draft = PersonDraft {
        death: Some(HistoricalDate::exact(
            DateValue::year_month_day(2000, 1, 1).unwrap(),
        )),
        ..PersonDraft::named("date only")
    };
    doc.apply(DomainCommand::UpdatePerson { id: p, draft })
        .unwrap();
    assert!(!doc.persons[&p].deceased);
    let tree = LegacyConversion::to_tree(&doc).unwrap();
    assert!(!tree.persons[&p].deceased);
    let (imported, issues) = LegacyConversion::from_tree(&tree);
    assert!(issues.is_empty());
    assert_eq!(imported, doc);
    let mut json = serde_json::to_value(&doc.persons[&p]).unwrap();
    json.as_object_mut().unwrap().remove("deceased");
    assert!(!serde_json::from_value::<Person>(json).unwrap().deceased);
}

#[test]
fn owner_updates_are_deduplicated_and_exclude_deleted_ids() {
    let mut doc = TreeDocument::default();
    let p = person(&mut doc);
    let u = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("u")))
        .unwrap()
        .created[0];
    let group = VisualGroup {
        id: u,
        name: "same UUID across collections".into(),
        color: None,
    };
    doc.visual_groups.insert(u, group);
    let event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("e")))
        .unwrap()
        .created[0];
    let mut event_value = doc.events.remove(&event).unwrap();
    event_value.id = p;
    doc.events.insert(p, event_value);
    doc.apply(DomainCommand::AddUnionParticipant {
        union: u,
        person: p,
    })
    .unwrap();
    doc.apply(DomainCommand::AddVisualGroupMember {
        group: u,
        person: p,
    })
    .unwrap();
    doc.apply(DomainCommand::AddEventParticipation {
        event: p,
        person: p,
        direction: EventLineDirection::Line,
        note: String::new(),
    })
    .unwrap();
    let changes = doc.apply(DomainCommand::RemovePerson(p)).unwrap();
    assert_eq!(changes.updated, vec![u]);
    assert_eq!(changes.deleted, vec![p]);
}
