use family_tree_creator::domain::{
    EventLineDirection, ParentageKind, UnionKind,
    geometry::{Point, Rect, Size},
    layout::{EdgeGeometry, EdgeKind, GroupGeometry, LayoutSnapshot, NodeGeometry, NodeId},
};
use family_tree_creator::presentation::canvas::{SceneBuilder, SceneDetail, Viewport};
use uuid::Uuid;

#[path = "support/large_fixture.rs"]
mod large_fixture;

#[test]
fn distributed_document_bounds_central_viewport_and_pan_reuses_index() {
    use family_tree_creator::domain::layout::{LayoutEngine, LayoutHints};
    let document = large_fixture::large_document(5000, 10000);
    assert_eq!(document.persons.len(), 5000);
    assert_eq!(document.parentages.len(), 10000);
    assert_eq!(document, large_fixture::large_document(5000, 10000));
    assert!(
        document.validate().is_empty(),
        "fixture must pass semantic document validation"
    );
    assert!(document.parentages.values().all(|r| r.parent < r.child));
    let layout = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    let builder = SceneBuilder::new(&layout);
    let mut viewport = large_fixture::central_viewport();
    let scene = builder.build(&viewport, &[]);
    assert!(!scene.nodes.is_empty());
    assert!(
        scene.nodes.len() <= 400,
        "{} visible nodes including buffer",
        scene.nodes.len()
    );
    assert_eq!(
        layout.persons[&id(2551)].rect.min,
        Point {
            x: 20000.0,
            y: 7500.0
        }
    );
    let builds = builder.index_rebuilds();
    viewport.pan.x += 120.0;
    assert!(builder.build(&viewport, &[]).nodes.len() <= 400);
    assert_eq!(builder.index_rebuilds(), builds);
}

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}
fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        min: Point { x, y },
        max: Point {
            x: x + width,
            y: y + height,
        },
    }
}
fn viewport() -> Viewport {
    Viewport {
        pan: Point::default(),
        zoom: 1.0,
        size: Size {
            width: 100.0,
            height: 100.0,
        },
    }
}
fn person(snapshot: &mut LayoutSnapshot, value: u128, bounds: Rect) {
    snapshot.persons.insert(
        id(value),
        NodeGeometry {
            id: NodeId::Person(id(value)),
            rect: bounds,
            vertical: None,
            generation: Some(0),
        },
    );
}
fn edge(kind: EdgeKind, points: Vec<Point>, bounds: Rect) -> EdgeGeometry {
    EdgeGeometry {
        kind,
        points,
        bounds,
        parentage_bend_fraction: None,
    }
}

#[test]
fn five_thousand_people_are_culled_with_buffer_and_unique_offscreen_selection() {
    let mut snapshot = LayoutSnapshot::default();
    for index in 0..5000 {
        person(
            &mut snapshot,
            index + 1,
            rect(
                (index % 100) as f32 * 100.0,
                (index / 100) as f32 * 100.0,
                30.0,
                30.0,
            ),
        );
    }
    let scene = SceneBuilder::new(&snapshot).build(&viewport(), &[id(5000), id(5000), id(1)]);
    assert_eq!(scene.nodes.len(), 10);
    assert!(scene.nodes.len() < 200);
    assert_eq!(
        scene.nodes.iter().map(|node| node.id).collect::<Vec<_>>(),
        vec![
            id(1),
            id(2),
            id(3),
            id(101),
            id(102),
            id(103),
            id(201),
            id(202),
            id(203),
            id(5000)
        ]
    );
    assert!(
        scene
            .nodes
            .iter()
            .find(|node| node.id == id(5000))
            .unwrap()
            .selected
    );
    assert!(
        scene
            .nodes
            .iter()
            .all(|node| node.detail == SceneDetail::Medium)
    );
}

#[test]
fn buffer_is_one_screen_width_on_each_side_in_world_coordinates() {
    let mut snapshot = LayoutSnapshot::default();
    for (index, x) in [(1, 50.0), (2, 99.0), (3, 200.0), (4, 201.0)] {
        person(&mut snapshot, index, rect(x, 100.0, 1.0, 1.0));
    }
    let viewport = Viewport {
        pan: Point {
            x: -200.0,
            y: -200.0,
        },
        zoom: 2.0,
        size: Size {
            width: 100.0,
            height: 50.0,
        },
    };
    let scene = SceneBuilder::new(&snapshot).build(&viewport, &[]);
    assert_eq!(
        scene.nodes.iter().map(|node| node.id).collect::<Vec<_>>(),
        vec![id(1), id(2), id(3)]
    );
}

#[test]
fn lod_thresholds_are_exact_and_flow_into_all_models() {
    for (zoom, expected) in [
        (0.49, SceneDetail::Distant),
        (0.5, SceneDetail::Medium),
        (1.0, SceneDetail::Medium),
        (1.499, SceneDetail::Medium),
        (1.5, SceneDetail::Near),
        (1.6, SceneDetail::Near),
    ] {
        assert_eq!(SceneDetail::for_zoom(zoom), expected);
        let mut snapshot = LayoutSnapshot::default();
        person(&mut snapshot, 1, rect(0.0, 0.0, 30.0, 30.0));
        let scene = SceneBuilder::new(&snapshot).build(&Viewport { zoom, ..viewport() }, &[]);
        assert_eq!(scene.detail, expected);
        assert_eq!(scene.nodes[0].detail, expected);
    }
}

#[test]
fn relevant_edges_include_single_endpoints_crossings_and_offscreen_selection() {
    let mut snapshot = LayoutSnapshot::default();
    for (value, x) in [
        (1, 0.0),
        (2, 1000.0),
        (3, 2000.0),
        (4, 3000.0),
        (5, -1000.0),
        (6, 4000.0),
    ] {
        person(&mut snapshot, value, rect(x, 0.0, 30.0, 30.0));
    }
    for (value, a, b, x, width) in [
        (11, 1, 2, 15.0, 1000.0),
        (12, 3, 4, 2015.0, 1000.0),
        (13, 5, 2, -985.0, 2000.0),
        (14, 4, 6, 3015.0, 1000.0),
    ] {
        snapshot.edges.push(edge(
            EdgeKind::Parentage {
                id: id(value),
                parent: id(a),
                child: id(b),
                kind: ParentageKind::Biological,
            },
            vec![
                Point { x, y: 15.0 },
                Point {
                    x: x + width,
                    y: 15.0,
                },
            ],
            rect(x, 15.0, width, 0.0),
        ));
    }
    let scene = SceneBuilder::new(&snapshot).build(&viewport(), &[id(3)]);
    assert_eq!(
        scene.nodes.iter().map(|node| node.id).collect::<Vec<_>>(),
        vec![id(1), id(3)]
    );
    assert_eq!(scene.edges.len(), 3);
    assert_eq!(scene.edges[1].kind, snapshot.edges[1].kind);
    assert_eq!(scene.edges[2].points, snapshot.edges[2].points);
}

#[test]
fn huge_groups_and_visible_events_do_not_expand_the_person_model() {
    let mut snapshot = LayoutSnapshot::default();
    person(&mut snapshot, 1, rect(10000.0, 0.0, 30.0, 30.0));
    snapshot.events.insert(
        id(2),
        NodeGeometry {
            id: NodeId::Event(id(2)),
            rect: rect(0.0, 0.0, 120.0, 29.0),
            vertical: None,
            generation: None,
        },
    );
    snapshot.groups.insert(
        id(3),
        GroupGeometry {
            id: id(3),
            members: vec![id(1)],
            rect: rect(-10000.0, -10000.0, 30000.0, 30000.0),
            label_rect: rect(-9000.0, -9000.0, 100.0, 16.0),
        },
    );
    snapshot.edges.push(edge(
        EdgeKind::EventParticipation {
            event: id(2),
            person: id(1),
            direction: EventLineDirection::ArrowToEvent,
        },
        vec![
            Point { x: 120.0, y: 15.0 },
            Point {
                x: 10000.0,
                y: 15.0,
            },
        ],
        rect(120.0, 15.0, 9880.0, 0.0),
    ));
    let scene = SceneBuilder::new(&snapshot).build(&viewport(), &[]);
    assert!(scene.nodes.is_empty());
    assert_eq!(scene.events.len(), 1);
    assert_eq!(scene.groups.len(), 1);
    assert_eq!(
        scene.groups[0].label_rect,
        snapshot.groups[&id(3)].label_rect
    );
    assert_eq!(scene.edges.len(), 1);
}

#[test]
fn empty_or_invalid_viewport_keeps_only_selected_nodes_and_incident_edges() {
    let mut snapshot = LayoutSnapshot::default();
    person(&mut snapshot, 1, rect(0.0, 0.0, 30.0, 30.0));
    person(&mut snapshot, 2, rect(1000.0, 0.0, 30.0, 30.0));
    snapshot.edges.push(edge(
        EdgeKind::Union {
            id: id(3),
            first: id(1),
            second: id(2),
            kind: UnionKind::Marriage,
        },
        vec![Point { x: 15.0, y: 15.0 }, Point { x: 1015.0, y: 15.0 }],
        rect(15.0, 15.0, 1000.0, 0.0),
    ));
    for viewport in [
        Viewport {
            size: Size::default(),
            ..viewport()
        },
        Viewport {
            zoom: 0.0,
            ..viewport()
        },
        Viewport {
            zoom: f32::NAN,
            ..viewport()
        },
    ] {
        let builder = SceneBuilder::new(&snapshot);
        assert!(builder.build(&viewport, &[]).nodes.is_empty());
        assert!(builder.build(&viewport, &[]).edges.is_empty());
        let scene = builder.build(&viewport, &[id(2), id(999)]);
        assert_eq!(scene.nodes.len(), 1);
        assert_eq!(scene.nodes[0].id, id(2));
        assert_eq!(scene.edges.len(), 1);
    }
}

#[test]
fn incremental_move_updates_node_incident_path_and_group_without_stale_bounds() {
    let mut snapshot = LayoutSnapshot::default();
    person(&mut snapshot, 1, rect(1000.0, 1000.0, 30.0, 30.0));
    person(&mut snapshot, 2, rect(2000.0, 1000.0, 30.0, 30.0));
    snapshot.edges.push(edge(
        EdgeKind::Union {
            id: id(3),
            first: id(1),
            second: id(2),
            kind: UnionKind::Marriage,
        },
        vec![
            Point {
                x: 1015.0,
                y: 1015.0,
            },
            Point {
                x: 1515.0,
                y: 1015.0,
            },
            Point {
                x: 1515.0,
                y: 1015.0,
            },
            Point {
                x: 2015.0,
                y: 1015.0,
            },
        ],
        rect(1015.0, 1015.0, 1000.0, 0.0),
    ));
    snapshot.groups.insert(
        id(4),
        GroupGeometry {
            id: id(4),
            members: vec![id(1)],
            rect: rect(980.0, 948.0, 70.0, 102.0),
            label_rect: rect(1000.0, 952.0, 80.0, 16.0),
        },
    );
    let mut builder = SceneBuilder::new(&snapshot);
    assert_eq!(builder.index_rebuilds(), 1);
    assert!(builder.build(&viewport(), &[]).nodes.is_empty());
    builder.update_entity(id(1), rect(0.0, 0.0, 30.0, 30.0));
    let scene = builder.build(&viewport(), &[]);
    assert_eq!(scene.nodes.len(), 1);
    assert_eq!(scene.nodes[0].rect, rect(0.0, 0.0, 30.0, 30.0));
    assert_eq!(
        scene.edges[0].points,
        vec![
            Point { x: 15.0, y: 15.0 },
            Point { x: 1015.0, y: 15.0 },
            Point {
                x: 1015.0,
                y: 1015.0
            },
            Point {
                x: 2015.0,
                y: 1015.0
            }
        ]
    );
    assert_eq!(scene.groups[0].rect, rect(-20.0, -52.0, 70.0, 102.0));
    assert_eq!(scene.groups[0].label_rect, rect(0.0, -48.0, 80.0, 16.0));
    builder.update_entity(id(1), rect(5000.0, 5000.0, 30.0, 30.0));
    let scene = builder.build(&viewport(), &[]);
    assert!(scene.nodes.is_empty());
    assert!(scene.edges.is_empty());
    assert!(scene.groups.is_empty());
    assert_eq!(builder.index_rebuilds(), 1);
    builder.rebuild(&snapshot);
    assert_eq!(builder.index_rebuilds(), 2);
    assert_eq!(
        builder.build(&viewport(), &[id(1)]).nodes[0].rect,
        rect(1000.0, 1000.0, 30.0, 30.0)
    );
}

#[test]
fn typed_node_identity_keeps_colliding_event_and_person_distinct() {
    let mut snapshot = LayoutSnapshot::default();
    person(&mut snapshot, 1, rect(0.0, 0.0, 30.0, 30.0));
    snapshot.events.insert(
        id(1),
        NodeGeometry {
            id: NodeId::Event(id(1)),
            rect: rect(1000.0, 0.0, 120.0, 29.0),
            vertical: None,
            generation: None,
        },
    );
    let mut builder = SceneBuilder::new(&snapshot);
    builder.update_entity(id(1), rect(10.0, 10.0, 30.0, 30.0));
    builder.update_node(NodeId::Event(id(1)), rect(2000.0, 0.0, 120.0, 29.0));
    let scene = builder.build(&viewport(), &[id(1)]);
    assert_eq!(scene.nodes.len(), 1);
    assert_eq!(scene.events.len(), 1);
    assert_eq!(scene.nodes[0].rect.min, Point { x: 10.0, y: 10.0 });
    assert_eq!(scene.events[0].rect.min, Point { x: 2000.0, y: 0.0 });
}

#[test]
fn aligned_parentage_preserves_configured_bend_after_move() {
    use family_tree_creator::domain::{
        DomainCommand, PersonDraft, TreeDocument,
        layout::{LayoutEngine, LayoutHints},
    };
    let mut document = TreeDocument::default();
    let parent = document
        .apply(DomainCommand::AddPerson(PersonDraft::named("Parent")))
        .unwrap()
        .created[0];
    let mut draft = PersonDraft::named("Child");
    draft.position = Point { x: 200.0, y: 30.0 };
    let child = document
        .apply(DomainCommand::AddPerson(draft))
        .unwrap()
        .created[0];
    document
        .persons
        .get_mut(&child)
        .unwrap()
        .legacy_parent_edge_bend_percent = 25.0;
    document
        .apply(DomainCommand::AddParentage {
            parent,
            child,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap();
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    let mut builder = SceneBuilder::new(&snapshot);
    builder.update_entity(child, rect(200.0, 130.0, 100.0, 30.0));
    let scene = builder.build(&viewport(), &[child]);
    assert_eq!(
        scene.edges[0].points,
        vec![
            Point { x: 50.0, y: 30.0 },
            Point { x: 50.0, y: 55.0 },
            Point { x: 250.0, y: 55.0 },
            Point { x: 250.0, y: 130.0 }
        ]
    );
    assert_eq!(scene.edges[0].bounds, rect(50.0, 30.0, 200.0, 100.0));
}

#[test]
fn event_move_reclips_both_endpoints_and_updates_spatial_bounds() {
    let mut snapshot = LayoutSnapshot::default();
    person(&mut snapshot, 1, rect(1000.0, 0.0, 100.0, 30.0));
    snapshot.events.insert(
        id(2),
        NodeGeometry {
            id: NodeId::Event(id(2)),
            rect: rect(2000.0, 0.0, 100.0, 30.0),
            vertical: None,
            generation: None,
        },
    );
    snapshot.edges.push(edge(
        EdgeKind::EventParticipation {
            event: id(2),
            person: id(1),
            direction: EventLineDirection::ArrowToPerson,
        },
        vec![Point { x: 1998.0, y: 15.0 }, Point { x: 1102.0, y: 15.0 }],
        rect(1102.0, 15.0, 896.0, 0.0),
    ));
    let mut builder = SceneBuilder::new(&snapshot);
    builder.update_entity(id(2), rect(0.0, 0.0, 100.0, 30.0));
    let scene = builder.build(&viewport(), &[]);
    assert_eq!(scene.events.len(), 1);
    assert_eq!(
        scene.edges[0].points,
        vec![Point { x: 102.0, y: 15.0 }, Point { x: 998.0, y: 15.0 }]
    );
    assert_eq!(scene.edges[0].bounds, rect(102.0, 15.0, 896.0, 0.0));
    builder.update_entity(id(2), rect(1000.0, 0.0, 100.0, 30.0));
    let coincident = builder.build(&viewport(), &[id(2)]);
    assert_eq!(
        coincident.edges[0].points,
        vec![Point { x: 1050.0, y: 15.0 }; 2]
    );
    assert_eq!(coincident.edges[0].bounds, rect(1050.0, 15.0, 0.0, 0.0));
}

fn offscreen_relations() -> LayoutSnapshot {
    let mut snapshot = LayoutSnapshot::default();
    for value in 1..=4 {
        person(
            &mut snapshot,
            value,
            rect(value as f32 * 1000.0, 1000.0, 30.0, 30.0),
        );
    }
    snapshot.edges.push(edge(
        EdgeKind::Parentage {
            id: id(11),
            parent: id(1),
            child: id(2),
            kind: ParentageKind::Biological,
        },
        vec![
            Point {
                x: 1015.0,
                y: 1030.0,
            },
            Point {
                x: 2015.0,
                y: 1000.0,
            },
        ],
        rect(1015.0, 1000.0, 1000.0, 30.0),
    ));
    for (first, second) in [(1, 2), (2, 3), (3, 4)] {
        snapshot.edges.push(edge(
            EdgeKind::Union {
                id: id(12),
                first: id(first),
                second: id(second),
                kind: UnionKind::Marriage,
            },
            vec![
                Point {
                    x: first as f32 * 1000.0 + 15.0,
                    y: 1015.0,
                },
                Point {
                    x: second as f32 * 1000.0 + 15.0,
                    y: 1015.0,
                },
            ],
            rect(first as f32 * 1000.0 + 15.0, 1015.0, 1000.0, 0.0),
        ));
    }
    snapshot.edges.push(edge(
        EdgeKind::Parentage {
            id: id(13),
            parent: id(1),
            child: id(2),
            kind: ParentageKind::Adoptive,
        },
        vec![
            Point {
                x: 1015.0,
                y: 1030.0,
            },
            Point {
                x: 2015.0,
                y: 1000.0,
            },
        ],
        rect(1015.0, 1000.0, 1000.0, 30.0),
    ));
    snapshot
}

#[test]
fn selected_offscreen_parentage_retains_only_its_identity_and_geometry() {
    let snapshot = offscreen_relations();
    let builder = SceneBuilder::new(&snapshot);
    for viewport in [viewport(), Viewport::default()] {
        let scene = builder.build(&viewport, &[id(11), id(11), id(999)]);
        assert!(scene.nodes.is_empty());
        assert!(scene.events.is_empty());
        assert_eq!(scene.edges.len(), 1);
        assert_eq!(scene.edges[0].kind, snapshot.edges[0].kind);
        assert_eq!(scene.edges[0].points, snapshot.edges[0].points);
        assert!(scene.edges[0].selected);
    }
}

#[test]
fn selected_offscreen_union_retains_all_segments_without_endpoint_nodes() {
    let snapshot = offscreen_relations();
    let builder = SceneBuilder::new(&snapshot);
    for viewport in [viewport(), Viewport::default()] {
        let scene = builder.build(&viewport, &[id(12), id(12)]);
        assert!(scene.nodes.is_empty());
        assert_eq!(scene.edges.len(), 3);
        assert!(scene.edges.iter().all(|edge| edge.selected));
        assert_eq!(
            scene
                .edges
                .iter()
                .map(|edge| edge.kind.clone())
                .collect::<Vec<_>>(),
            snapshot.edges[1..4]
                .iter()
                .map(|edge| edge.kind.clone())
                .collect::<Vec<_>>()
        );
        let combined = builder.build(&viewport, &[id(12), id(11)]);
        assert!(combined.nodes.is_empty());
        assert_eq!(combined.edges.len(), 4);
        assert!(combined.edges.iter().all(|edge| edge.selected));
        assert_eq!(combined.edges[0].kind, snapshot.edges[0].kind);
    }
}

#[test]
fn edge_selection_distinguishes_relation_ids_from_endpoint_selection() {
    let snapshot = offscreen_relations();
    let mut builder = SceneBuilder::new(&snapshot);
    let scene = builder.build(
        &Viewport {
            pan: Point {
                x: -1000.0,
                y: -1000.0,
            },
            ..viewport()
        },
        &[id(12)],
    );
    assert_eq!(scene.nodes.len(), 1);
    assert_eq!(scene.edges.len(), 5);
    assert_eq!(
        scene
            .edges
            .iter()
            .map(|edge| edge.selected)
            .collect::<Vec<_>>(),
        vec![false, true, true, true, false]
    );
    let endpoint_selected = builder.build(&Viewport::default(), &[id(1)]);
    assert_eq!(endpoint_selected.nodes.len(), 1);
    assert_eq!(endpoint_selected.edges.len(), 3);
    assert!(endpoint_selected.edges.iter().all(|edge| !edge.selected));
    builder.rebuild(&LayoutSnapshot::default());
    assert!(
        builder
            .build(&viewport(), &[id(11), id(12)])
            .edges
            .is_empty()
    );
}
