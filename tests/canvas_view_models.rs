use std::{
    io::Cursor,
    path::{Path, PathBuf},
    rc::Rc,
};

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{
        DomainCommand, EventDraft, EventLineDirection, Gender, LegacyDisplayMode, MediaDraft,
        ParentageKind, PersonDraft, TreeDocument, UnionKind,
        geometry::{Point, Rect, Size},
        layout::{EdgeKind, LayoutEngine, LayoutHints},
    },
    presentation::{
        AppController, FileDialogPort, MainWindow, RelationshipUi,
        canvas::{
            EdgeVm, SceneDetail, Viewport,
            view_model::{PhotoSource, edge_paths, photo_source, screen_rect, world_to_screen},
        },
    },
};
use slint::{ComponentHandle, Model};
use uuid::Uuid;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        min: Point { x, y },
        max: Point { x: x + w, y: y + h },
    }
}
fn viewport() -> Viewport {
    Viewport {
        pan: Point { x: 10.0, y: -20.0 },
        zoom: 2.0,
        size: Size {
            width: 500.0,
            height: 300.0,
        },
    }
}
fn edge(kind: EdgeKind, points: Vec<Point>) -> EdgeVm {
    EdgeVm {
        kind,
        points,
        bounds: rect(0.0, 0.0, 100.0, 100.0),
        selected: false,
        detail: SceneDetail::Near,
    }
}
fn event_edge(direction: EventLineDirection, points: Vec<Point>) -> EdgeVm {
    edge(
        EdgeKind::EventParticipation {
            event: Uuid::from_u128(1),
            person: Uuid::from_u128(2),
            direction,
        },
        points,
    )
}

#[test]
fn screen_conversion_applies_pan_after_zoom_and_scales_group_bounds() {
    assert_eq!(
        world_to_screen(Point { x: 12.0, y: 15.0 }, &viewport()),
        Point { x: 34.0, y: 10.0 }
    );
    assert_eq!(
        screen_rect(rect(-20.0, -52.0, 140.0, 102.0), &viewport()),
        rect(-30.0, -124.0, 280.0, 204.0)
    );
}

#[test]
fn parentage_path_preserves_orthogonal_bends() {
    let e = edge(
        EdgeKind::Parentage {
            id: Uuid::nil(),
            parent: Uuid::nil(),
            child: Uuid::nil(),
            kind: ParentageKind::Biological,
        },
        vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 0.0, y: 25.0 },
            Point { x: 100.0, y: 25.0 },
            Point { x: 100.0, y: 100.0 },
        ],
    );
    let paths = edge_paths(
        &e,
        &Viewport {
            zoom: 1.0,
            ..viewport()
        },
    );
    assert_eq!(
        paths.lines,
        vec![vec![
            Point { x: 10.0, y: -20.0 },
            Point { x: 10.0, y: 5.0 },
            Point { x: 110.0, y: 5.0 },
            Point { x: 110.0, y: 80.0 }
        ]]
    );
    assert!(paths.arrow.is_empty());
    assert_eq!(
        paths.commands(Point { x: 10.0, y: -20.0 }),
        "M 0 0 L 0 25 L 100 25 L 100 100"
    );
}

#[test]
fn union_has_two_separate_parallel_paths_at_every_zoom() {
    let e = edge(
        EdgeKind::Union {
            id: Uuid::nil(),
            first: Uuid::nil(),
            second: Uuid::nil(),
            kind: UnionKind::Marriage,
        },
        vec![Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 0.0 }],
    );
    let paths = edge_paths(&e, &viewport());
    assert_eq!(
        paths.lines,
        vec![
            vec![Point { x: 10.0, y: -22.0 }, Point { x: 210.0, y: -22.0 }],
            vec![Point { x: 10.0, y: -18.0 }, Point { x: 210.0, y: -18.0 }]
        ]
    );
    assert_eq!(
        paths.commands(Point { x: 10.0, y: -22.0 }),
        "M 0 0 L 200 0 M 0 4 L 200 4"
    );
}

#[test]
fn arrows_point_to_the_correct_event_endpoint_with_fixed_screen_size() {
    let points = vec![Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 0.0 }];
    let a = edge_paths(
        &event_edge(EventLineDirection::ArrowToPerson, points.clone()),
        &viewport(),
    );
    assert_eq!(
        a.arrow,
        vec![
            Point { x: 202.0, y: -24.0 },
            Point { x: 210.0, y: -20.0 },
            Point { x: 202.0, y: -16.0 }
        ]
    );
    let b = edge_paths(
        &event_edge(EventLineDirection::ArrowToEvent, points),
        &viewport(),
    );
    assert_eq!(
        b.arrow,
        vec![
            Point { x: 18.0, y: -16.0 },
            Point { x: 10.0, y: -20.0 },
            Point { x: 18.0, y: -24.0 }
        ]
    );
}

#[test]
fn vertical_and_coincident_event_arrows_are_finite() {
    let paths = edge_paths(
        &event_edge(
            EventLineDirection::ArrowToPerson,
            vec![Point::default(), Point { x: 0.0, y: 100.0 }],
        ),
        &viewport(),
    );
    assert_eq!(
        paths.arrow,
        vec![
            Point { x: 14.0, y: 172.0 },
            Point { x: 10.0, y: 180.0 },
            Point { x: 6.0, y: 172.0 }
        ]
    );
    let coincident = edge_paths(
        &event_edge(EventLineDirection::ArrowToPerson, vec![Point::default(); 2]),
        &viewport(),
    );
    assert!(coincident.arrow.is_empty());
}

#[test]
fn one_endpoint_edge_keeps_its_full_clipped_path_when_the_other_node_is_culled() {
    let mut document = TreeDocument::default();
    let person = with_person(&mut document, "Far", 10000.0, 0.0);
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("E")))
        .unwrap()
        .created[0];
    // Align the centers exactly: event has height 29, person has height 30.
    document.events.get_mut(&event).unwrap().position.y = 0.5;
    document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person,
            direction: EventLineDirection::ArrowToPerson,
            note: String::new(),
        })
        .unwrap();
    let layout = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    let scene = family_tree_creator::presentation::canvas::SceneBuilder::new(&layout)
        .build(&viewport(), &[]);
    assert!(scene.nodes.is_empty());
    assert_eq!(scene.events.len(), 1);
    assert_eq!(scene.edges.len(), 1);
    assert_eq!(
        scene.edges[0].points,
        vec![Point { x: 122.0, y: 15.0 }, Point { x: 9998.0, y: 15.0 }]
    );
    let paths = edge_paths(&scene.edges[0], &viewport());
    assert_eq!(
        paths.lines[0],
        vec![
            Point { x: 254.0, y: 10.0 },
            Point {
                x: 20006.0,
                y: 10.0
            }
        ]
    );
    assert_eq!(
        paths.arrow[1],
        Point {
            x: 20006.0,
            y: 10.0
        }
    );
}

#[test]
fn detail_boundaries_switch_photos_and_secondary_text_at_the_intended_zoom() {
    for (zoom, expected) in [
        (0.499, SceneDetail::Distant),
        (0.5, SceneDetail::Medium),
        (1.499, SceneDetail::Medium),
        (1.5, SceneDetail::Near),
    ] {
        assert_eq!(SceneDetail::for_zoom(zoom), expected);
    }
}

fn with_person(document: &mut TreeDocument, name: &str, x: f32, y: f32) -> Uuid {
    let mut draft = PersonDraft::named(name);
    draft.position = Point { x, y };
    document
        .apply(DomainCommand::AddPerson(draft))
        .unwrap()
        .created[0]
}

#[test]
fn event_clipping_handles_horizontal_vertical_and_coincident_nodes() {
    for (x, y, event_y, expected) in [
        (
            500.0,
            0.0,
            0.5,
            vec![Point { x: 122.0, y: 15.0 }, Point { x: 498.0, y: 15.0 }],
        ),
        (
            10.0,
            500.0,
            0.0,
            vec![Point { x: 60.0, y: 31.0 }, Point { x: 60.0, y: 498.0 }],
        ),
        (10.0, -0.5, 0.0, vec![Point { x: 60.0, y: 14.5 }; 2]),
    ] {
        let mut document = TreeDocument::default();
        let person = with_person(&mut document, "P", x, y);
        let event = document
            .apply(DomainCommand::AddEvent(EventDraft::named("E")))
            .unwrap()
            .created[0];
        document.events.get_mut(&event).unwrap().position.y = event_y;
        document
            .apply(DomainCommand::AddEventParticipation {
                event,
                person,
                direction: EventLineDirection::Line,
                note: String::new(),
            })
            .unwrap();
        let layout = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
        let actual = &layout.edges[0].points;
        assert_eq!(actual, &expected);
    }
}

#[test]
fn photo_fallback_and_lod_respect_blob_validity_and_display_mode() {
    let mut doc = TreeDocument::default();
    let person = with_person(&mut doc, "Photo", 0.0, 0.0);
    let mut p = doc.persons[&person].clone();
    p.legacy_display_mode = LegacyDisplayMode::NameAndPhoto;
    assert_eq!(
        photo_source(&p, &doc, SceneDetail::Distant),
        PhotoSource::Hidden
    );
    assert_eq!(
        photo_source(&p, &doc, SceneDetail::Medium),
        PhotoSource::Hidden
    );
    assert_eq!(
        photo_source(&p, &doc, SceneDetail::Near),
        PhotoSource::Placeholder(Gender::Unknown)
    );
    p.gender = Gender::Female;
    let invalid = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "broken.png",
            "image/png",
            [1, 2, 3],
        )))
        .unwrap()
        .created[0];
    p.photo_id = Some(invalid);
    assert_eq!(
        photo_source(&p, &doc, SceneDetail::Near),
        PhotoSource::Placeholder(Gender::Female)
    );
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(2, 3)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let valid = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "portrait.png",
            "image/png",
            bytes.into_inner(),
        )))
        .unwrap()
        .created[0];
    p.photo_id = Some(valid);
    assert_eq!(
        photo_source(&p, &doc, SceneDetail::Near),
        PhotoSource::Embedded(valid)
    );
    p.legacy_display_mode = LegacyDisplayMode::NameOnly;
    assert_eq!(
        photo_source(&p, &doc, SceneDetail::Near),
        PhotoSource::Hidden
    );
}

struct OpenDialogs(PathBuf);
impl FileDialogPort for OpenDialogs {
    fn pick_open(&self) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(Some(self.0.clone()))
    }
    fn pick_save(&self, _: Option<&Path>) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(None)
    }
}

#[test]
fn bound_window_renders_culled_scene_and_updates_after_edit_resize_and_new() {
    let mut doc = TreeDocument::default();
    let visible = with_person(&mut doc, "Visible", 0.0, 0.0);
    let far = with_person(&mut doc, "Far", 10000.0, 0.0);
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(64, 48)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let photo = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "photo.png",
            "image/png",
            bytes.into_inner(),
        )))
        .unwrap()
        .created[0];
    let invalid_photo = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "broken.png",
            "image/png",
            [1, 2, 3],
        )))
        .unwrap()
        .created[0];
    doc.persons.get_mut(&visible).unwrap().photo_id = Some(photo);
    doc.persons.get_mut(&visible).unwrap().legacy_display_mode = LegacyDisplayMode::NameAndPhoto;
    doc.persons.get_mut(&visible).unwrap().legacy_birth_date_raw = Some("1900".into());
    let parentage = doc
        .apply(DomainCommand::AddParentage {
            parent: visible,
            child: far,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap()
        .created[0];
    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("canvas.sqlite");
    let repository =
        family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository::new();
    repository.save(&project, &doc).unwrap();
    let controller = AppController::new(DocumentSession::open(repository, &project).unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_canvas_resized(500.0, 300.0);
    assert_eq!(window.get_canvas_people().row_count(), 1);
    assert_eq!(window.get_canvas_edges().row_count(), 1);
    let edge = window.get_canvas_edges().row_data(0).unwrap();
    assert!(!edge.commands.is_empty()); // Offscreen endpoint must not drop the line.
    assert_eq!(
        window.get_canvas_people().row_data(0).unwrap().name,
        "Visible"
    );
    assert!(!window.get_canvas_people().row_data(0).unwrap().show_photo);
    assert_eq!(
        window.get_canvas_people().row_data(0).unwrap().dates,
        "1900"
    );
    assert!(controller.set_canvas_viewport(viewport()));
    let near = window.get_canvas_people().row_data(0).unwrap();
    assert_eq!(near.x, 10.0);
    assert_eq!(near.y, -20.0);
    assert_eq!(near.w, 128.0);
    assert_eq!(near.h, 156.0);
    assert!(near.show_photo && near.has_photo);
    assert_eq!(near.photo.size().width, 64);
    assert_eq!(near.photo.size().height, 48);
    assert!(controller.set_canvas_viewport(Viewport {
        zoom: 0.4,
        ..viewport()
    }));
    let distant = window.get_canvas_people().row_data(0).unwrap();
    assert!(distant.dates.is_empty());
    assert!(!distant.show_photo);
    assert_eq!(distant.detail, 0);
    assert!(!controller.set_canvas_viewport(Viewport {
        zoom: f32::NAN,
        ..viewport()
    }));
    assert_eq!(window.get_canvas_people().row_data(0).unwrap().detail, 0);
    controller.set_canvas_viewport(viewport());
    controller.select_person(visible).unwrap();
    controller.edit_person(|p| p.name = "Edited".into());
    controller.apply_person().unwrap();
    assert_eq!(
        window.get_canvas_people().row_data(0).unwrap().name,
        "Edited"
    );
    assert!(window.get_canvas_people().row_data(0).unwrap().selected);
    controller.edit_person(|p| p.photo_id = invalid_photo.to_string());
    controller.apply_person().unwrap();
    let fallback = window.get_canvas_people().row_data(0).unwrap();
    assert!(fallback.show_photo && !fallback.has_photo);
    assert_eq!(fallback.photo.size().width, 0);
    controller.edit_person(|person| {
        person.name = "Invalid draft".into();
        person.position_x = "invalid".into();
    });
    window.invoke_person_applied();
    assert_eq!(
        window.get_canvas_people().row_data(0).unwrap().name,
        "Edited"
    );
    assert_eq!(controller.editor().unwrap().name, "Invalid draft");
    assert!(window.get_people_issues().row_count() > 0);
    controller.discard_person();
    window
        .global::<RelationshipUi>()
        .invoke_parentage_selected(parentage.to_string().into());
    assert!(window.get_canvas_edges().row_data(0).unwrap().selected);
    controller.new_group().unwrap();
    controller.edit_group(|group| group.name = "Group".into());
    let group = controller.apply_group().unwrap();
    controller.add_group_member(group, visible).unwrap();
    assert_eq!(window.get_canvas_groups().row_count(), 1);
    assert_eq!(
        window.get_canvas_groups().row_data(0).unwrap().name,
        "Group"
    );
    assert!(window.get_canvas_groups().row_data(0).unwrap().selected);
    let bounds = window.get_canvas_groups().row_data(0).unwrap();
    assert_eq!(
        (bounds.x, bounds.y, bounds.w, bounds.h),
        (-30.0, -124.0, 280.0, 324.0)
    );
    assert_eq!(
        (
            bounds.label_x,
            bounds.label_y,
            bounds.label_w,
            bounds.label_h
        ),
        (10.0, -116.0, 200.0, 32.0)
    );
    controller.new_event().unwrap();
    controller.edit_event(|event| {
        event.name = "Event".into();
        event.position_y = "200".into();
    });
    let event = controller.apply_event().unwrap();
    assert_eq!(window.get_canvas_events().row_count(), 1);
    assert!(window.get_canvas_events().row_data(0).unwrap().selected);
    controller
        .add_event_participation(
            event,
            visible,
            EventLineDirection::ArrowToEvent,
            "Note".into(),
        )
        .unwrap();
    assert_eq!(window.get_canvas_edges().row_count(), 2);
    assert!(
        window
            .get_canvas_edges()
            .iter()
            .any(|edge| edge.kind == 2 && edge.label == "Note")
    );
    controller.delete_event(event).unwrap();
    controller.delete_group(group).unwrap();
    assert_eq!(window.get_canvas_events().row_count(), 0);
    assert_eq!(window.get_canvas_groups().row_count(), 0);
    window.invoke_canvas_resized(20000.0, 300.0);
    assert_eq!(window.get_canvas_people().row_count(), 2);
    controller.new_file();
    controller.resolve_file_action(family_tree_creator::presentation::FileDecision::Discard);
    assert_eq!(window.get_canvas_people().row_count(), 0);
    assert_eq!(window.get_canvas_edges().row_count(), 0);
    controller.set_file_dialogs(Rc::new(OpenDialogs(project)));
    assert_eq!(
        controller.open_file(),
        family_tree_creator::presentation::FileOutcome::Completed
    );
    assert_eq!(window.get_canvas_people().row_count(), 2);
    assert_eq!(window.get_canvas_edges().row_count(), 1);
    assert!(
        window
            .get_canvas_people()
            .iter()
            .any(|person| person.name == "Visible")
    );
}
