use family_tree_creator::domain::{
    DomainCommand, EventDraft, EventLineDirection, LegacyDisplayMode, ParentageKind, PersonDraft,
    TreeDocument, UnionDraft, VisualGroupDraft,
    geometry::{Point, Rect},
    layout::{EdgeKind, LayoutEngine, LayoutHints, snap_to_grid},
};

fn person(document: &mut TreeDocument, name: &str, x: f32, y: f32) -> uuid::Uuid {
    let mut draft = PersonDraft::named(name);
    draft.position = Point { x, y };
    document
        .apply(DomainCommand::AddPerson(draft))
        .unwrap()
        .created[0]
}

#[test]
fn common_writing_direction_overrides_mixed_people_without_mutating_document() {
    use family_tree_creator::domain::WritingMode;
    let mut document = TreeDocument::default();
    let horizontal = person(&mut document, "山田太郎", 0.0, 0.0);
    let vertical = person(&mut document, "山田花子", 200.0, 0.0);
    document.persons.get_mut(&vertical).unwrap().writing_mode = WritingMode::Vertical;
    let original = document.clone();
    for mode in [WritingMode::Vertical, WritingMode::Horizontal] {
        let hints = LayoutHints {
            name_writing_mode: Some(mode),
            ..LayoutHints::default()
        };
        let snapshot = LayoutEngine::compute(&document, &hints).unwrap();
        for id in [horizontal, vertical] {
            assert_eq!(
                snapshot.persons[&id].vertical.is_some(),
                mode == WritingMode::Vertical
            );
        }
        assert_eq!(document, original);
    }
    let legacy = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    assert!(!legacy.persons[&horizontal].vertical.is_some());
    assert!(legacy.persons[&vertical].vertical.is_some());
}

fn parentage(document: &mut TreeDocument, parent: uuid::Uuid, child: uuid::Uuid) -> uuid::Uuid {
    document
        .apply(DomainCommand::AddParentage {
            parent,
            child,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap()
        .created[0]
}

#[test]
fn single_person_preserves_manual_position_and_name_size() {
    let mut document = TreeDocument::default();
    let id = person(&mut document, "Solo", 50.0, 75.0);
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    assert_eq!(snapshot.persons.len(), 1);
    assert_eq!(snapshot.person(id).unwrap().generation, Some(0));
    assert_eq!(
        snapshot.person(id).unwrap().rect,
        Rect {
            min: Point { x: 50.0, y: 75.0 },
            max: Point { x: 150.0, y: 105.0 },
        }
    );
    assert_eq!(document.persons[&id].position, Point { x: 50.0, y: 75.0 });
}

#[test]
fn parent_child_and_multiple_generations_use_ancestry_only() {
    let mut document = TreeDocument::default();
    let gp = person(&mut document, "GP", 0.0, 0.0);
    let p = person(&mut document, "P", 0.0, 100.0);
    let c = person(&mut document, "C", 0.0, 200.0);
    parentage(&mut document, gp, p);
    parentage(&mut document, p, c);
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    assert_eq!(snapshot.person(gp).unwrap().generation, Some(0));
    assert_eq!(snapshot.person(p).unwrap().generation, Some(1));
    assert_eq!(snapshot.person(c).unwrap().generation, Some(2));
    assert!(snapshot.person(gp).unwrap().rect.min.y < snapshot.person(p).unwrap().rect.min.y);
    assert!(snapshot.person(p).unwrap().rect.min.y < snapshot.person(c).unwrap().rect.min.y);
}

#[test]
fn photo_dimensions_and_scale_preserve_legacy_geometry() {
    let mut document = TreeDocument::default();
    let id = person(&mut document, "Photo Person", 20.0, 30.0);
    let p = document.persons.get_mut(&id).unwrap();
    p.legacy_display_mode = LegacyDisplayMode::NameAndPhoto;
    p.legacy_photo_scale = 0.5;
    let mut hints = LayoutHints::default();
    hints.photo_dimensions.insert(id, (200, 100));
    let snapshot = LayoutEngine::compute(&document, &hints).unwrap();
    assert_eq!(
        snapshot.person(id).unwrap().rect,
        Rect {
            min: Point { x: 20.0, y: 30.0 },
            max: Point { x: 120.0, y: 110.0 },
        }
    );
    hints.photo_dimensions.clear();
    let snapshot = LayoutEngine::compute(&document, &hints).unwrap();
    assert_eq!(
        snapshot.person(id).unwrap().rect.max,
        Point { x: 188.0, y: 120.0 }
    );
}

#[test]
fn unicode_and_measured_text_widths_respect_node_limits() {
    let mut document = TreeDocument::default();
    let short = person(&mut document, "日本語", 0.0, 0.0);
    let long = person(&mut document, &"長".repeat(30), 0.0, 0.0);
    let mut hints = LayoutHints::default();
    hints.person_text_widths.insert(short, 180.0);
    let snapshot = LayoutEngine::compute(&document, &hints).unwrap();
    assert_eq!(snapshot.person(short).unwrap().rect.max.x, 180.0);
    assert_eq!(snapshot.person(long).unwrap().rect.max.x, 250.0);
    hints.person_text_widths.clear();
    assert_eq!(
        LayoutEngine::compute(&document, &hints)
            .unwrap()
            .person(short)
            .unwrap()
            .rect
            .max
            .x,
        100.0
    );
}

#[test]
fn event_size_and_world_position_match_legacy_at_unit_zoom() {
    let mut document = TreeDocument::default();
    for (name, expected_width) in [
        ("", 137.0),
        ("Test", 120.0),
        ("Test Event", 150.0),
        (
            "This is a very long event name that should be truncated",
            250.0,
        ),
        ("イベント", 120.0),
    ] {
        let mut draft = EventDraft::named(name);
        draft.position = Point { x: 100.0, y: 200.0 };
        let id = document
            .apply(DomainCommand::AddEvent(draft))
            .unwrap()
            .created[0];
        let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
        assert_eq!(
            snapshot.event(id).unwrap().rect,
            Rect {
                min: Point { x: 100.0, y: 200.0 },
                max: Point {
                    x: 100.0 + expected_width,
                    y: 229.0
                },
            }
        );
    }
}

#[test]
fn grid_snap_rounds_positive_negative_and_half_cells() {
    assert_eq!(
        snap_to_grid(Point { x: 123.4, y: 567.8 }, 50.0),
        Point { x: 100.0, y: 550.0 }
    );
    assert_eq!(
        snap_to_grid(Point { x: -25.0, y: 25.0 }, 50.0),
        Point { x: -50.0, y: 50.0 }
    );
}

#[test]
fn pedigree_collapse_keeps_one_node_per_person_and_all_parentages() {
    let mut document = TreeDocument::default();
    let ancestor = person(&mut document, "Ancestor", 0.0, 0.0);
    let left = person(&mut document, "Left", 0.0, 100.0);
    let right = person(&mut document, "Right", 200.0, 100.0);
    let child = person(&mut document, "Child", 100.0, 200.0);
    for (p, c) in [
        (ancestor, left),
        (ancestor, right),
        (left, child),
        (right, child),
    ] {
        parentage(&mut document, p, c);
    }
    let before = document.clone();
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    assert_eq!(snapshot.persons.len(), 4);
    assert_eq!(snapshot.edges.len(), 4);
    assert_eq!(snapshot.person(child).unwrap().generation, Some(2));
    assert_eq!(
        snapshot,
        LayoutEngine::compute(&document, &LayoutHints::default()).unwrap()
    );
    assert_eq!(document, before);
}

#[test]
fn generations_choose_shortest_root_path_and_include_disconnected_people() {
    let mut document = TreeDocument::default();
    let root = person(&mut document, "Root", 0.0, 0.0);
    let middle = person(&mut document, "Middle", 0.0, 100.0);
    let child = person(&mut document, "Child", 0.0, 200.0);
    let disconnected = person(&mut document, "Disconnected", 100.0, 0.0);
    parentage(&mut document, root, middle);
    parentage(&mut document, middle, child);
    parentage(&mut document, root, child);
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    assert_eq!(snapshot.person(child).unwrap().generation, Some(1));
    assert_eq!(snapshot.person(disconnected).unwrap().generation, Some(0));
}

#[test]
fn snapshot_exposes_distinct_typed_edges_and_padded_group_bounds() {
    let mut document = TreeDocument::default();
    let p = person(&mut document, "Parent", 0.0, 0.0);
    let c = person(&mut document, "Child", 200.0, 100.0);
    document
        .persons
        .get_mut(&c)
        .unwrap()
        .legacy_parent_edge_bend_percent = 25.0;
    let relation = parentage(&mut document, p, c);
    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Union")))
        .unwrap()
        .created[0];
    for id in [p, c] {
        document
            .apply(DomainCommand::AddUnionParticipant { union, person: id })
            .unwrap();
    }
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("Event")))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person: c,
            direction: EventLineDirection::ArrowToPerson,
            note: String::new(),
        })
        .unwrap();
    let group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Group",
        )))
        .unwrap()
        .created[0];
    let empty_group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Empty",
        )))
        .unwrap()
        .created[0];
    for id in [p, c] {
        document
            .apply(DomainCommand::AddVisualGroupMember { group, person: id })
            .unwrap();
    }
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    assert_eq!(snapshot.edges.len(), 3);
    let edge = snapshot
        .edges
        .iter()
        .find(|e| matches!(e.kind, EdgeKind::Parentage { .. }))
        .unwrap();
    assert_eq!(
        edge.kind,
        EdgeKind::Parentage {
            id: relation,
            parent: p,
            child: c,
            kind: ParentageKind::Biological
        }
    );
    assert_eq!(
        edge.points,
        vec![
            Point { x: 50.0, y: 30.0 },
            Point { x: 50.0, y: 47.5 },
            Point { x: 250.0, y: 47.5 },
            Point { x: 250.0, y: 100.0 }
        ]
    );
    assert_eq!(
        edge.bounds,
        Rect {
            min: Point { x: 50.0, y: 30.0 },
            max: Point { x: 250.0, y: 100.0 }
        }
    );
    assert!(
        snapshot
            .edges
            .iter()
            .any(|e| matches!(e.kind, EdgeKind::Union { id, .. } if id == union))
    );
    let union_edge = snapshot
        .edges
        .iter()
        .find(|e| matches!(e.kind, EdgeKind::Union { .. }))
        .unwrap();
    let forward = vec![
        Point { x: 50.0, y: 15.0 },
        Point { x: 150.0, y: 15.0 },
        Point { x: 150.0, y: 115.0 },
        Point { x: 250.0, y: 115.0 },
    ];
    let reverse: Vec<_> = forward.iter().rev().copied().collect();
    assert!(union_edge.points == forward || union_edge.points == reverse);
    assert!(snapshot.edges.iter().any(|e| matches!(
        e.kind,
        EdgeKind::EventParticipation {
            direction: EventLineDirection::ArrowToPerson,
            ..
        }
    )));
    assert_eq!(
        snapshot.groups[&group].rect,
        Rect {
            min: Point { x: -20.0, y: -52.0 },
            max: Point { x: 320.0, y: 150.0 }
        }
    );
    assert!(!snapshot.groups.contains_key(&empty_group));
    assert_eq!(
        snapshot.groups[&group].label_rect,
        Rect {
            min: Point { x: 0.0, y: -48.0 },
            max: Point { x: 300.0, y: -32.0 },
        }
    );
}

#[test]
fn empty_document_has_empty_geometry() {
    let snapshot =
        LayoutEngine::compute(&TreeDocument::default(), &LayoutHints::default()).unwrap();
    assert!(snapshot.persons.is_empty());
    assert!(snapshot.events.is_empty());
    assert!(snapshot.edges.is_empty());
    assert!(snapshot.groups.is_empty());
}

#[test]
fn malformed_ancestry_returns_errors_instead_of_looping() {
    let mut document = TreeDocument::default();
    let p = person(&mut document, "Parent", 0.0, 0.0);
    let c = person(&mut document, "Child", 0.0, 100.0);
    let id = parentage(&mut document, p, c);
    let mut reverse = document.parentages[&id].clone();
    reverse.id = uuid::Uuid::new_v4();
    reverse.parent = c;
    reverse.child = p;
    document.parentages.insert(reverse.id, reverse);
    assert!(LayoutEngine::compute(&document, &LayoutHints::default()).is_err());
    document.persons.remove(&c);
    assert!(LayoutEngine::compute(&document, &LayoutHints::default()).is_err());
}
