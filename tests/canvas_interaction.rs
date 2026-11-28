use family_tree_creator::{
    domain::geometry::{Point, Rect, Size},
    presentation::canvas::{
        Viewport,
        interaction::{CanvasInteraction, CanvasTarget},
    },
};
use uuid::Uuid;

fn viewport() -> Viewport {
    Viewport {
        pan: Point { x: 31.0, y: -72.0 },
        zoom: 0.8,
        size: Size {
            width: 800.0,
            height: 600.0,
        },
    }
}
fn close(a: Point, b: Point) {
    assert!((a.x - b.x).abs() < 0.001);
    assert!((a.y - b.y).abs() < 0.001);
}

#[test]
fn zoom_preserves_pointer_world_position_even_when_clamped() {
    let mut v = viewport();
    let pointer = Point { x: 235.0, y: 189.0 };
    let before = v.screen_to_world(pointer);
    for factor in [1.25, 100.0, 0.0001] {
        v.zoom_at(pointer, factor);
        close(v.screen_to_world(pointer), before);
        assert!((0.25..=3.0).contains(&v.zoom));
    }
    assert_eq!(v.zoom, 0.25);
    let before = v;
    v.zoom_at(pointer, f32::NAN);
    assert_eq!(v, before);
}
#[test]
fn fit_handles_empty_negative_and_degenerate_bounds() {
    let mut v = viewport();
    v.fit(None);
    assert_eq!(v.zoom, 1.0);
    assert_eq!(v.pan, Point::default());
    v.fit(Some(Rect {
        min: Point {
            x: -400.0,
            y: -300.0,
        },
        max: Point {
            x: -200.0,
            y: -100.0,
        },
    }));
    close(
        v.world_to_screen(Point {
            x: -300.0,
            y: -200.0,
        }),
        Point { x: 400.0, y: 300.0 },
    );
    let min = v.world_to_screen(Point {
        x: -400.0,
        y: -300.0,
    });
    assert!(min.x >= 24.0 && min.y >= 24.0);
    v.fit(Some(Rect {
        min: Point::default(),
        max: Point::default(),
    }));
    assert_eq!(v.zoom, 3.0);
}
#[test]
fn ctrl_selection_toggles_preserving_insertion_order_and_background_clears() {
    let mut state = CanvasInteraction::default();
    let a = Uuid::from_u128(1);
    let b = Uuid::from_u128(2);
    state.select(Some(CanvasTarget::Person(a)), false);
    state.select(Some(CanvasTarget::Person(b)), true);
    assert_eq!(state.selected_people(), &[a, b]);
    state.select(Some(CanvasTarget::Person(a)), true);
    assert_eq!(state.selected_people(), &[b]);
    state.select(Some(CanvasTarget::Person(a)), true);
    assert_eq!(state.selected_people(), &[b, a]);
    state.select(None, false);
    assert!(state.selected_people().is_empty());
    assert_eq!(state.target(), None);
}
#[test]
fn pan_is_incremental_and_cancellation_stops_movement() {
    let mut state = CanvasInteraction::default();
    let mut v = viewport();
    state.begin_pan(Point { x: 10.0, y: 20.0 });
    state.move_pointer(Point { x: 40.0, y: 70.0 }, &mut v);
    assert_eq!(v.pan, Point { x: 61.0, y: -22.0 });
    state.cancel();
    state.move_pointer(Point::default(), &mut v);
    assert_eq!(v.pan, Point { x: 61.0, y: -22.0 });
}
#[test]
fn grid_limits_and_snap_are_independent_of_visibility() {
    let mut state = CanvasInteraction::default();
    state.set_grid_size(1.0);
    assert_eq!(state.grid_size(), 10.0);
    state.set_grid_size(500.0);
    assert_eq!(state.grid_size(), 200.0);
    state.show_grid = false;
    state.snap = true;
    assert_eq!(
        state.snap_point(Point { x: -110.0, y: 99.0 }),
        Point { x: -200.0, y: 0.0 }
    );
    state.snap = false;
    assert_eq!(
        state.snap_point(Point { x: 1.0, y: 2.0 }),
        Point { x: 1.0, y: 2.0 }
    );
}

#[test]
fn bound_callbacks_navigate_select_guard_and_reuse_buffered_scene() {
    use family_tree_creator::{
        application::{DocumentRepository, DocumentSession},
        domain::{DomainCommand, PersonDraft, TreeDocument},
        infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::{AppController, ContentUi, MainWindow, SelectionDecision},
    };
    use slint::{ComponentHandle, Model};
    let mut doc = TreeDocument::default();
    let a = doc
        .apply(DomainCommand::AddPerson(PersonDraft::named("A")))
        .unwrap()
        .created[0];
    let mut draft = PersonDraft::named("B");
    draft.position = Point { x: 250.0, y: 0.0 };
    let b = doc.apply(DomainCommand::AddPerson(draft)).unwrap().created[0];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("canvas.sqlite");
    let repo = SqliteDocumentRepository::new();
    repo.save(&path, &doc).unwrap();
    let controller = AppController::new(DocumentSession::open(repo, &path).unwrap())
        .with_settings_locations(family_tree_creator::application::SettingsLocations::new(
            None,
            dir.path().to_path_buf(),
        ));
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_canvas_resized(500.0, 300.0);
    let builds = controller.canvas_scene_builds();
    let changes = Box::pin(i_slint_core::model::ModelChangeListenerContainer::<Changes>::default());
    window
        .get_canvas_people()
        .model_tracker()
        .attach_peer(changes.as_ref().model_peer());
    let mut event = slint::language::PointerEvent::default();
    event.button = slint::language::PointerEventButton::Middle;
    event.kind = slint::language::PointerEventKind::Down;
    window.invoke_canvas_pointer(event, 400.0, 200.0);
    let mut event = slint::language::PointerEvent::default();
    event.kind = slint::language::PointerEventKind::Move;
    window.invoke_canvas_pointer(event, 420.0, 210.0);
    assert_eq!(controller.canvas_viewport().pan, Point { x: 20.0, y: 10.0 });
    assert_eq!(controller.canvas_scene_builds(), builds);
    assert_eq!(
        window
            .get_canvas_people()
            .iter()
            .find(|p| p.name == "A")
            .unwrap()
            .x,
        20.0
    );
    assert_eq!(changes.reset.get(), 0);
    assert_eq!(changes.structural.get(), 0);
    assert_eq!(changes.rows.get(), 2);
    window.invoke_canvas_cancelled();
    window.invoke_canvas_clicked(30.0, 20.0, false, 1);
    assert_eq!(controller.selected_person(), Some(a));
    controller.edit_person(|p| {
        p.name = "Draft".into();
        p.position_x = "invalid".into();
    });
    window.invoke_canvas_clicked(280.0, 20.0, false, 1);
    assert!(window.global::<ContentUi>().get_confirmation());
    assert_eq!(controller.canvas_selected_people(), vec![a]);
    assert!(
        controller
            .resolve_content_selection(SelectionDecision::Apply)
            .is_err()
    );
    assert_eq!(controller.selected_person(), Some(a));
    controller
        .resolve_content_selection(SelectionDecision::Cancel)
        .unwrap();
    assert_eq!(controller.editor().unwrap().name, "Draft");
    window.invoke_canvas_clicked(280.0, 20.0, false, 1);
    controller
        .resolve_content_selection(SelectionDecision::Discard)
        .unwrap();
    assert_eq!(controller.selected_person(), Some(b));
    window.invoke_canvas_clicked(30.0, 20.0, true, 1);
    assert_eq!(controller.canvas_selected_people(), vec![b, a]);
    window.invoke_canvas_clicked(30.0, 20.0, true, 1);
    assert_eq!(controller.canvas_selected_people(), vec![b]);
    controller.edit_person(|p| p.name = "Saved".into());
    window.invoke_canvas_clicked(30.0, 20.0, false, 1);
    controller
        .resolve_content_selection(SelectionDecision::Apply)
        .unwrap();
    assert_eq!(
        window
            .get_canvas_people()
            .iter()
            .find(|p| p.id == b.to_string())
            .unwrap()
            .name,
        "Saved"
    );
    assert_eq!(controller.canvas_selected_people(), vec![a]);
    window.invoke_canvas_clicked(280.0, 20.0, true, 1);
    let mut far_view = controller.canvas_viewport();
    far_view.pan.x = -10000.0;
    controller.set_canvas_viewport(far_view);
    assert_eq!(window.get_canvas_people().row_count(), 2);
    assert!(window.get_canvas_people().iter().all(|p| p.selected));
    assert!(controller.canvas_scene_builds() > builds);
    controller.set_canvas_viewport(Viewport {
        pan: Point { x: 20.0, y: 10.0 },
        zoom: 1.0,
        size: Size {
            width: 500.0,
            height: 300.0,
        },
    });
    let pointer = Point { x: 200.0, y: 150.0 };
    let before = controller.canvas_viewport().screen_to_world(pointer);
    window.invoke_canvas_wheel(200.0, 150.0, 0.0, 120.0, true);
    close(
        controller.canvas_viewport().screen_to_world(pointer),
        before,
    );
    window.invoke_canvas_clicked(450.0, 250.0, false, 1);
    assert!(controller.canvas_selected_people().is_empty());
    window.invoke_canvas_clicked(450.0, 250.0, false, 2);
    assert_ne!(controller.canvas_viewport().pan, Point { x: 20.0, y: 10.0 });
    controller.set_canvas_grid(false, 200.0, true);
    assert_eq!(
        window
            .global::<family_tree_creator::presentation::AppSettings>()
            .get_grid_size(),
        200.0
    );
    assert!(window.get_canvas_snap());
    // Dispatch backend events through the real TouchArea, including keyboard modifiers
    // and Slint's double-click detector. No direct callback invocation in this section.
    window.set_timeline_view(false);
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    window
        .window()
        .set_size(slint::LogicalSize::new(1200.0, 760.0));
    controller.set_canvas_viewport(Viewport {
        pan: Point { x: 50.0, y: 80.0 },
        zoom: 1.0,
        size: Size {
            width: 470.0,
            height: 658.0,
        },
    });
    let position = slint::LogicalPosition::new(700.0, 450.0);
    window
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Middle,
    });
    window.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(720.0, 460.0),
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position: slint::LogicalPosition::new(720.0, 460.0),
            button: PointerEventButton::Middle,
        });
    assert_eq!(controller.canvas_viewport().pan, Point { x: 70.0, y: 90.0 });
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerScrolled {
            position,
            delta_x: 0.0,
            delta_y: 120.0,
        });
    window.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert!((controller.canvas_viewport().zoom - 1.2214028).abs() < 0.001);
    for _ in 0..2 {
        window.window().dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window
            .window()
            .dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
    }
    assert!((controller.canvas_viewport().zoom - 1.2214028).abs() > 0.01);
    controller.set_canvas_viewport(Viewport {
        pan: Point { x: 50.0, y: 80.0 },
        zoom: 1.0,
        size: controller.canvas_viewport().size,
    });
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Middle,
    });
    let before = controller.canvas_viewport().pan;
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(false));
    window.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(710.0, 455.0),
    });
    assert_eq!(controller.canvas_viewport().pan, before);
    window.window().dispatch_event(WindowEvent::PointerExited);
    // A release can carry displacement without an intervening Move event.
    // Exercise the real TouchArea order: pointer Up then possible clicked callback.
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    controller.set_canvas_grid(false, 50.0, false);
    controller.set_canvas_viewport(Viewport {
        pan: Point { x: 50.0, y: 200.0 },
        zoom: 1.0,
        size: controller.canvas_viewport().size,
    });
    window.invoke_canvas_clicked(60.0, 210.0, false, 1);
    window.invoke_canvas_clicked(310.0, 210.0, true, 1);
    assert_eq!(controller.canvas_selected_people(), vec![a, b]);
    let projected = window
        .get_canvas_people()
        .iter()
        .find(|p| p.id == a.to_string())
        .unwrap();
    assert_eq!((projected.x, projected.y), (50.0, 200.0));
    let toolbar_height = 48.0 + 40.0;
    let down = slint::LogicalPosition::new(projected.x + 10.0, toolbar_height + projected.y + 10.0);
    let up = slint::LogicalPosition::new(down.x + 20.0, down.y + 20.0);
    window
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position: down });
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position: down,
        button: PointerEventButton::Left,
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position: up,
            button: PointerEventButton::Left,
        });
    assert_eq!(
        controller.canvas_selected_people(),
        vec![a, b],
        "displaced release must not collapse multi-selection"
    );
    assert_eq!(
        controller.relationship_document().persons[&a].position,
        Point { x: 20.0, y: 20.0 }
    );
    assert_eq!(
        controller.relationship_document().persons[&b].position,
        Point { x: 270.0, y: 20.0 }
    );
    canvas_hits_typed_relations_events_groups_and_guards_hidden_relation_drafts();
    canvas_draft_apply_is_atomic_and_warning_resumes(&window);
    bulk_selection_moves_together_and_hover_respects_visibility(&window);
}

fn bulk_selection_moves_together_and_hover_respects_visibility(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::{
        application::DocumentSession,
        domain::{DomainCommand, EventDraft, PersonDraft, TreeDocument, VisualGroupDraft},
        infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::{AppController, HistoryAction},
    };
    use slint::{ComponentHandle, Model};

    let mut document = TreeDocument::default();
    let mut add = |command| document.apply(command).unwrap().created[0];
    let mut person = PersonDraft::named("Member");
    person.position = Point { x: 100.0, y: 100.0 };
    person.memo = "Person memo".into();
    let member = add(DomainCommand::AddPerson(person));
    let mut person = PersonDraft::named("Other");
    person.position = Point {
        x: 9000.0,
        y: 100.0,
    };
    let other = add(DomainCommand::AddPerson(person));
    let mut event = EventDraft::named("Meeting");
    event.position = Point { x: 280.0, y: 200.0 };
    let event = add(DomainCommand::AddEvent(event));
    let group = add(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
        "Family",
    )));
    document
        .apply(DomainCommand::AddVisualGroupMember {
            group,
            person: member,
        })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bulk.sqlite");
    let repository = SqliteDocumentRepository::new();
    use family_tree_creator::application::DocumentRepository;
    repository.save(&path, &document).unwrap();
    let controller = AppController::new(DocumentSession::open(repository, &path).unwrap())
        .with_settings_locations(family_tree_creator::application::SettingsLocations::new(
            None,
            dir.path().to_path_buf(),
        ));
    controller.bind(window);
    controller.set_canvas_grid(true, 25.0, false);
    controller.set_canvas_viewport(Viewport {
        size: Size {
            width: 550.0,
            height: 400.0,
        },
        ..Viewport::default()
    });

    let hover = window.invoke_canvas_hovered(105.0, 105.0);
    assert!(hover.contains("Member") && hover.contains("Person memo"));
    assert!(
        window
            .invoke_canvas_hovered(285.0, 205.0)
            .contains("Meeting")
    );
    window.invoke_canvas_layers_changed(true, true, true, false);
    assert!(window.invoke_canvas_hovered(285.0, 205.0).is_empty());
    window.invoke_canvas_layers_changed(true, true, true, true);

    let region = window.get_canvas_groups().row_data(0).unwrap();
    window.invoke_canvas_clicked(region.label_x + 2.0, region.label_y + 2.0, false, 1);
    assert_eq!(controller.selected_group(), Some(group));
    window.invoke_canvas_select_group();
    assert_eq!(controller.canvas_selected_people(), vec![member]);
    window.invoke_canvas_nudge(1, 0);
    assert_eq!(
        controller.relationship_document().persons[&member]
            .position
            .x,
        101.0
    );
    controller.request_history(HistoryAction::Undo).unwrap();
    assert_eq!(controller.relationship_document(), document);

    use slint::platform::{Key, PointerEventButton, WindowEvent};
    let point = slint::LogicalPosition::new(430.0, 360.0);
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position: point,
        button: PointerEventButton::Left,
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position: point,
            button: PointerEventButton::Left,
        });
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "a".into() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: "a".into() });
    window.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    assert_eq!(controller.canvas_selected_people().len(), 2);
    assert_eq!(window.get_canvas_people().row_count(), 1);
    assert!(window.get_canvas_events().row_data(0).unwrap().selected);
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::UpArrow.into(),
    });
    let moved = controller.relationship_document();
    assert_eq!(moved.persons[&member].position.y, 99.0);
    assert_eq!(moved.persons[&other].position.y, 99.0);
    assert_eq!(moved.events[&event].position.y, 199.0);
    controller.request_history(HistoryAction::Undo).unwrap();
    assert_eq!(controller.relationship_document(), document);
}

#[derive(Default)]
struct Changes {
    rows: std::cell::Cell<usize>,
    structural: std::cell::Cell<usize>,
    reset: std::cell::Cell<usize>,
}
impl i_slint_core::model::ModelChangeListener for Changes {
    fn row_changed(self: std::pin::Pin<&Self>, _: usize) {
        self.rows.set(self.rows.get() + 1);
    }
    fn row_added(self: std::pin::Pin<&Self>, _: usize, _: usize) {
        self.structural.set(self.structural.get() + 1);
    }
    fn row_removed(self: std::pin::Pin<&Self>, _: usize, _: usize) {
        self.structural.set(self.structural.get() + 1);
    }
    fn reset(self: std::pin::Pin<&Self>) {
        self.reset.set(self.reset.get() + 1);
    }
}

fn canvas_hits_typed_relations_events_groups_and_guards_hidden_relation_drafts() {
    use family_tree_creator::{
        application::{DocumentRepository, DocumentSession},
        domain::{
            DomainCommand, EventDraft, EventLineDirection, ParentageKind, PersonDraft,
            TreeDocument, UnionKind, VisualGroupDraft,
        },
        infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::{AppController, ContentUi, MainWindow, RelationshipUi, SelectionDecision},
    };
    use slint::{ComponentHandle, Model};
    let mut doc = TreeDocument::default();
    let mut person = |name: &str, x: f32, y: f32| {
        let mut draft = PersonDraft::named(name);
        draft.position = Point { x, y };
        doc.apply(DomainCommand::AddPerson(draft)).unwrap().created[0]
    };
    let a = person("A", 0.0, 0.0);
    let b = person("B", 250.0, 200.0);
    let c = person("C", 500.0, 0.0);
    let parentage = doc
        .apply(DomainCommand::AddParentage {
            parent: a,
            child: b,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap()
        .created[0];
    let mut union_draft = family_tree_creator::domain::UnionDraft::named("");
    union_draft.kind = UnionKind::Marriage;
    let union = doc
        .apply(DomainCommand::AddUnion(union_draft))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddUnionParticipant { union, person: a })
        .unwrap();
    doc.apply(DomainCommand::AddUnionParticipant { union, person: c })
        .unwrap();
    let mut event = EventDraft::named("Event");
    event.position = Point { x: 0.0, y: 400.0 };
    let event = doc.apply(DomainCommand::AddEvent(event)).unwrap().created[0];
    doc.apply(DomainCommand::AddEventParticipation {
        event,
        person: b,
        direction: EventLineDirection::Line,
        note: String::new(),
    })
    .unwrap();
    let group = doc
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Group",
        )))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddVisualGroupMember { group, person: a })
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("relations.sqlite");
    let repo = SqliteDocumentRepository::new();
    repo.save(&path, &doc).unwrap();
    let controller = AppController::new(DocumentSession::open(repo, &path).unwrap())
        .with_settings_locations(family_tree_creator::application::SettingsLocations::new(
            None,
            dir.path().to_path_buf(),
        ));
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_canvas_resized(800.0, 600.0);
    window.invoke_canvas_clicked(175.0, 115.0, false, 1);
    assert_eq!(
        window.global::<RelationshipUi>().get_parentage_form().id,
        parentage.to_string()
    );
    assert!(
        window
            .get_canvas_edges()
            .iter()
            .any(|edge| edge.kind == 0 && edge.selected)
    );
    let mut form = window.global::<RelationshipUi>().get_parentage_form();
    form.note = "Draft".into();
    window.global::<RelationshipUi>().set_parentage_form(form);
    window.invoke_canvas_clicked(510.0, 10.0, false, 1);
    assert!(window.global::<ContentUi>().get_confirmation());
    controller
        .resolve_content_selection(SelectionDecision::Cancel)
        .unwrap();
    assert_eq!(
        window.global::<RelationshipUi>().get_parentage_form().note,
        "Draft"
    );
    window.invoke_canvas_clicked(510.0, 10.0, false, 1);
    controller
        .resolve_content_selection(SelectionDecision::Discard)
        .unwrap();
    assert_eq!(controller.selected_person(), Some(c));
    window.invoke_canvas_clicked(175.0, 15.0, false, 1);
    assert_eq!(
        window.global::<RelationshipUi>().get_union_form().id,
        union.to_string()
    );
    let mut far = controller.canvas_viewport();
    far.pan.x = -10000.0;
    controller.set_canvas_viewport(far);
    assert!(
        window
            .get_canvas_edges()
            .iter()
            .any(|edge| edge.kind == 1 && edge.selected)
    );
    controller.set_canvas_viewport(Viewport {
        pan: Point::default(),
        zoom: 1.0,
        size: Size {
            width: 800.0,
            height: 600.0,
        },
    });
    window.invoke_canvas_clicked(20.0, 410.0, false, 1);
    assert_eq!(controller.selected_event(), Some(event));
    assert!(window.get_canvas_events().iter().any(|row| row.selected));
    let event_node = window.get_canvas_events().row_data(0).unwrap();
    let person_node = window
        .get_canvas_people()
        .iter()
        .find(|row| row.name == "B")
        .unwrap();
    window.invoke_canvas_clicked(
        (event_node.x + event_node.w / 2.0 + person_node.x + person_node.w / 2.0) / 2.0,
        (event_node.y + event_node.h / 2.0 + person_node.y + person_node.h / 2.0) / 2.0,
        false,
        1,
    );
    assert!(
        window
            .get_canvas_edges()
            .iter()
            .any(|row| row.kind == 2 && row.selected)
    );
    let group_row = window.get_canvas_groups().row_data(0).unwrap();
    window.invoke_canvas_clicked(group_row.label_x + 2.0, group_row.label_y + 2.0, false, 1);
    assert_eq!(controller.selected_group(), Some(group));
    assert!(window.get_canvas_groups().row_data(0).unwrap().selected);
    window.invoke_canvas_clicked(750.0, 550.0, false, 1);
    assert!(!window.get_canvas_people().iter().any(|row| row.selected));
    assert!(!window.get_canvas_groups().iter().any(|row| row.selected));
    assert!(!window.get_canvas_events().iter().any(|row| row.selected));
    assert!(!window.get_canvas_edges().iter().any(|row| row.selected));
}

fn canvas_draft_apply_is_atomic_and_warning_resumes(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::{
        application::{DocumentRepository, DocumentSession},
        domain::{DomainCommand, PersonDraft, TreeDocument},
        infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::{
            AppController, ContentUi, DateKind, ParentageForm, RelationshipUi, SelectionDecision,
        },
    };
    use slint::ComponentHandle;
    let mut doc = TreeDocument::default();
    let mut ids = vec![];
    for (name, x, y) in [("A", 0.0, 0.0), ("B", 250.0, 200.0), ("C", 500.0, 0.0)] {
        let mut p = PersonDraft::named(name);
        p.position = Point { x, y };
        ids.push(doc.apply(DomainCommand::AddPerson(p)).unwrap().created[0]);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("atomic.sqlite");
    let repo = SqliteDocumentRepository::new();
    repo.save(&path, &doc).unwrap();
    let controller = AppController::new(DocumentSession::open(repo, &path).unwrap())
        .with_settings_locations(family_tree_creator::application::SettingsLocations::new(
            None,
            dir.path().to_path_buf(),
        ));
    controller.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);
    window.invoke_canvas_resized(800.0, 600.0);
    for id in &ids[..2] {
        controller.select_person(*id).unwrap();
        controller.edit_person(|p| {
            p.birth.kind = DateKind::Exact;
            p.birth.year = "2000".into();
        });
        controller.apply_person().unwrap();
    }
    window.invoke_person_selected(ids[0].to_string().into());
    controller.edit_person_name("Draft");
    ui.invoke_parentage_new(1);
    let invalid = ParentageForm {
        direction: 1,
        target_id: Uuid::nil().to_string().into(),
        ..Default::default()
    };
    ui.set_parentage_form(invalid.clone());
    ui.invoke_draft_edited();
    window.invoke_canvas_clicked(510.0, 10.0, false, 1);
    let before = controller.relationship_document();
    let person_draft = controller.editor().unwrap();
    assert!(!window.get_inspector_actions_enabled());
    // These are the bound inspector action callbacks, not the decision buttons.
    window.invoke_person_applied();
    assert_eq!(controller.relationship_document(), before);
    window.invoke_person_discarded();
    assert_eq!(controller.editor().unwrap(), person_draft);
    assert_eq!(ui.get_parentage_form(), invalid);
    window.invoke_person_delete_requested();
    assert!(!window.get_delete_confirmation());
    window.invoke_person_delete_confirmed();
    assert_eq!(controller.relationship_document(), before);
    assert_eq!(controller.editor().unwrap(), person_draft);
    assert!(window.global::<ContentUi>().get_confirmation());
    assert!(
        controller
            .resolve_content_selection(SelectionDecision::Apply)
            .is_err()
    );
    assert_eq!(
        controller.relationship_document().persons[&ids[0]].name,
        "A"
    );
    assert_eq!(controller.editor().unwrap().name, "Draft");
    assert_eq!(controller.selected_person(), Some(ids[0]));
    let mut valid = invalid;
    valid.target_id = ids[1].to_string().into();
    ui.set_parentage_form(valid.clone());
    ui.invoke_draft_edited();
    window.global::<ContentUi>().invoke_selection_resolved(0);
    assert!(ui.get_confirmation());
    assert!(window.global::<ContentUi>().get_confirmation());
    assert!(window.get_relationship_warning_visible());
    assert!(!window.get_inspector_actions_enabled());
    window.invoke_person_applied();
    window.invoke_person_discarded();
    window.invoke_person_delete_requested();
    window.invoke_person_delete_confirmed();
    ui.invoke_parentage_save();
    assert_eq!(controller.relationship_document(), before);
    assert_eq!(controller.editor().unwrap(), person_draft);
    assert_eq!(ui.get_parentage_form(), valid);
    assert!(ui.get_confirmation());
    assert!(window.global::<ContentUi>().get_confirmation());
    assert_eq!(
        controller.relationship_document().persons[&ids[0]].name,
        "A"
    );
    ui.invoke_cancel();
    assert!(!ui.get_confirmation());
    assert!(window.global::<ContentUi>().get_confirmation());
    assert_eq!(ui.get_parentage_form(), valid);
    assert!(!window.get_inspector_actions_enabled());
    window.global::<ContentUi>().invoke_selection_resolved(2);
    assert!(window.get_inspector_actions_enabled());
    assert_eq!(controller.selected_person(), Some(ids[0]));
    assert_eq!(controller.relationship_document(), before);
    assert_eq!(controller.editor().unwrap(), person_draft);
    assert_eq!(ui.get_parentage_form(), valid);
    window.invoke_canvas_clicked(510.0, 10.0, false, 1);
    assert!(!window.get_inspector_actions_enabled());
    window.global::<ContentUi>().invoke_selection_resolved(0);
    assert!(ui.get_confirmation());
    ui.invoke_confirm();
    assert!(!window.global::<ContentUi>().get_confirmation());
    assert_eq!(controller.selected_person(), Some(ids[2]));
    assert_eq!(controller.canvas_selected_people(), vec![ids[2]]);
    assert_eq!(
        controller.relationship_document().persons[&ids[0]].name,
        "Draft"
    );
    assert_eq!(controller.relationship_document().parentages.len(), 1);
    assert!(window.get_inspector_actions_enabled());
    controller.edit_person_name("After");
    window.invoke_person_applied();
    assert_eq!(
        controller.relationship_document().persons[&ids[2]].name,
        "After"
    );
}
