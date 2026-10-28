use family_tree_creator::{
    domain::{DomainCommand, EventDraft, PersonDraft, TreeDocument, geometry::Point},
    presentation::canvas::interaction::CanvasInteraction,
};
use std::collections::BTreeMap;
use uuid::Uuid;

#[test]
fn drag_uses_zoom_and_snaps_anchor_preserving_offsets() {
    let a = Uuid::from_u128(1);
    let b = Uuid::from_u128(2);
    let original = BTreeMap::from([
        (a, Point { x: 13.0, y: 17.0 }),
        (b, Point { x: 91.0, y: 123.0 }),
    ]);
    let mut interaction = CanvasInteraction::default();
    interaction.snap = true;
    assert!(interaction.begin_drag(a, Point { x: 10.0, y: 20.0 }, 2.0, original));
    let preview = interaction
        .preview_drag(Point { x: 70.0, y: 80.0 })
        .unwrap();
    assert_eq!(preview[&a], Point { x: 43.0, y: 47.0 });
    assert_eq!(preview[&b], Point { x: 121.0, y: 153.0 });
    let DomainCommand::MoveEntities { positions } = interaction.finish_drag().unwrap() else {
        panic!("move command required")
    };
    assert_eq!(positions[&a], Point { x: 50.0, y: 50.0 });
    assert_eq!(positions[&b], Point { x: 128.0, y: 156.0 });
    assert!(interaction.finish_drag().is_none());
}

#[test]
fn click_and_cancel_never_create_move_commands() {
    let a = Uuid::from_u128(1);
    let original = BTreeMap::from([(a, Point { x: -15.0, y: 20.0 })]);
    let mut interaction = CanvasInteraction::default();
    interaction.snap = true;
    interaction.begin_drag(a, Point::default(), 0.5, original.clone());
    assert!(interaction.preview_drag(Point { x: 2.0, y: 1.0 }).is_none());
    assert!(interaction.finish_drag().is_none());
    interaction.begin_drag(a, Point::default(), 0.5, original.clone());
    interaction
        .preview_drag(Point { x: 30.0, y: 10.0 })
        .unwrap();
    assert_eq!(interaction.cancel_drag(), Some(original));
    assert!(interaction.finish_drag().is_none());
}

#[test]
fn move_validates_all_positions_and_ids_before_mutation() {
    let mut document = TreeDocument::default();
    let person = document
        .apply(DomainCommand::AddPerson(PersonDraft::named("A")))
        .unwrap()
        .created[0];
    let event = document
        .apply(DomainCommand::AddEvent(EventDraft::named("E")))
        .unwrap()
        .created[0];
    let before = document.clone();
    let first = person.min(event);
    let last = person.max(event);
    // Invalid entries deliberately sort after a valid move to expose partial mutation.
    for bad in [
        (Uuid::from_u128(u128::MAX), Point::default()),
        (
            last,
            Point {
                x: f32::NAN,
                y: 0.0,
            },
        ),
        (
            last,
            Point {
                x: 0.0,
                y: f32::INFINITY,
            },
        ),
    ] {
        let positions = BTreeMap::from([(first, Point { x: 30.0, y: 40.0 }), bad]);
        assert!(
            document
                .apply(DomainCommand::MoveEntities { positions })
                .is_err()
        );
        assert_eq!(document, before);
    }
    let change = document
        .apply(DomainCommand::MoveEntities {
            positions: BTreeMap::from([
                (person, Point { x: 30.0, y: 40.0 }),
                (event, Point { x: -70.0, y: 80.0 }),
            ]),
        })
        .unwrap();
    assert_eq!(change.updated.len(), 2);
    assert_eq!(
        document.persons[&person].position,
        Point { x: 30.0, y: 40.0 }
    );
    assert_eq!(
        document.events[&event].position,
        Point { x: -70.0, y: 80.0 }
    );
    document.apply(DomainCommand::RemoveEvent(event)).unwrap();
    let before = document.clone();
    assert!(
        document
            .apply(DomainCommand::MoveEntities {
                positions: BTreeMap::from([(person, Point::default()), (event, Point::default())])
            })
            .is_err()
    );
    assert_eq!(document, before);
}

#[test]
fn ambiguous_person_event_id_cannot_move_either_entity() {
    let mut document = TreeDocument::default();
    let person = document
        .apply(DomainCommand::AddPerson(PersonDraft::named("A")))
        .unwrap()
        .created[0];
    let event_id = document
        .apply(DomainCommand::AddEvent(EventDraft::named("E")))
        .unwrap()
        .created[0];
    let mut event = document.events.remove(&event_id).unwrap();
    event.id = person;
    document.events.insert(person, event);
    let valid = Uuid::from_u128(1);
    let mut other = document.persons[&person].clone();
    other.id = valid;
    document.persons.insert(valid, other);
    let before = document.clone();
    let result = document.apply(DomainCommand::MoveEntities {
        positions: BTreeMap::from([
            (valid, Point { x: 11.0, y: 22.0 }),
            (person, Point { x: 100.0, y: 200.0 }),
        ]),
    });
    assert!(
        matches!(result, Err(family_tree_creator::domain::DomainError::AmbiguousEntityId { id }) if id == person)
    );
    assert_eq!(document, before);
}

#[test]
fn bound_node_drag_previews_commits_cancels_and_preserves_draft() {
    use family_tree_creator::{
        application::{DocumentRepository, DocumentSession},
        infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::{
            AppController, ContentUi, HistoryAction, HistoryOutcome, MainWindow, SelectionDecision,
        },
    };
    use slint::{
        ComponentHandle, Model,
        language::{PointerEvent, PointerEventButton as Button, PointerEventKind as Kind},
    };
    let mut document = TreeDocument::default();
    let person = document
        .apply(DomainCommand::AddPerson(PersonDraft::named("A")))
        .unwrap()
        .created[0];
    let mut second = PersonDraft::named("B");
    second.position = Point { x: 300.0, y: 0.0 };
    let b = document
        .apply(DomainCommand::AddPerson(second))
        .unwrap()
        .created[0];
    let mut event = EventDraft::named("E");
    event.position = Point { x: 500.0, y: 200.0 };
    let event = document
        .apply(DomainCommand::AddEvent(event))
        .unwrap()
        .created[0];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("drag.sqlite");
    let repo = SqliteDocumentRepository::new();
    repo.save(&path, &document).unwrap();
    let controller = AppController::new(DocumentSession::open(repo, &path).unwrap())
        .with_settings_locations(family_tree_creator::application::SettingsLocations::new(
            None,
            dir.path().to_path_buf(),
        ));
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_canvas_resized(800.0, 600.0);
    window.invoke_canvas_clicked(10.0, 10.0, false, 1);
    controller.edit_person_name("Draft");
    let index_builds = controller.canvas_index_builds();
    let pointer = |kind, x, y| {
        let mut event = PointerEvent::default();
        event.kind = kind;
        event.button = Button::Left;
        window.invoke_canvas_pointer(event, x, y);
    };
    pointer(Kind::Down, 10.0, 10.0);
    pointer(Kind::Move, 110.0, 70.0);
    assert_eq!(
        controller.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::Blocked
    );
    assert_eq!(
        controller.relationship_document().persons[&person].position,
        Point::default()
    );
    assert_eq!(
        window
            .get_canvas_people()
            .iter()
            .find(|p| p.id == person.to_string())
            .unwrap()
            .x,
        100.0
    );
    pointer(Kind::Up, 110.0, 70.0);
    assert_eq!(
        controller.relationship_document().persons[&person].position,
        Point { x: 100.0, y: 60.0 }
    );
    assert_eq!(controller.editor().unwrap().name, "Draft");
    assert_eq!(controller.canvas_index_builds(), index_builds);
    controller.apply_person().unwrap();
    assert_eq!(
        controller.relationship_document().persons[&person].position,
        Point { x: 100.0, y: 60.0 }
    );
    pointer(Kind::Down, 110.0, 70.0);
    pointer(Kind::Move, 160.0, 90.0);
    window.invoke_canvas_cancelled();
    assert_eq!(
        window
            .get_canvas_people()
            .iter()
            .find(|p| p.id == person.to_string())
            .unwrap()
            .x,
        100.0
    );
    pointer(Kind::Up, 160.0, 90.0);
    assert_eq!(
        controller.relationship_document().persons[&person].position,
        Point { x: 100.0, y: 60.0 }
    );

    // Dragging an already-selected person keeps the entire ordered selection.
    window.invoke_canvas_clicked(110.0, 70.0, false, 1);
    window.invoke_canvas_clicked(310.0, 10.0, true, 1);
    assert_eq!(controller.canvas_selected_people(), vec![person, b]);
    pointer(Kind::Down, 110.0, 70.0);
    pointer(Kind::Move, 150.0, 100.0);
    pointer(Kind::Up, 150.0, 100.0);
    assert_eq!(controller.canvas_selected_people(), vec![person, b]);
    assert_eq!(
        controller.relationship_document().persons[&person].position,
        Point { x: 140.0, y: 90.0 }
    );
    assert_eq!(
        controller.relationship_document().persons[&b].position,
        Point { x: 340.0, y: 30.0 }
    );
    controller.edit_person_name("Retained across event drag");

    let mut viewport = controller.canvas_viewport();
    viewport.zoom = 0.5;
    viewport.pan = Point { x: 20.0, y: 30.0 };
    controller.set_canvas_viewport(viewport);
    window.invoke_canvas_clicked(275.0, 135.0, false, 1);
    controller.edit_event(|e| e.description = "event draft".into());
    let index_builds = controller.canvas_index_builds();
    pointer(Kind::Down, 275.0, 135.0);
    pointer(Kind::Move, 300.0, 175.0);
    assert_eq!(
        controller.relationship_document().events[&event].position,
        Point { x: 500.0, y: 200.0 }
    );
    assert_eq!(window.get_canvas_events().row_data(0).unwrap().x, 295.0);

    pointer(Kind::Up, 300.0, 175.0);
    assert_eq!(
        controller.relationship_document().events[&event].position,
        Point { x: 550.0, y: 280.0 }
    );
    assert_eq!(
        controller.event_editor().unwrap().description,
        "event draft"
    );
    assert_eq!(
        controller.editor().unwrap().name,
        "Retained across event drag"
    );
    assert_eq!(controller.canvas_index_builds(), index_builds);
    controller.apply_event().unwrap();
    controller.apply_person().unwrap();
    assert_eq!(
        controller.relationship_document().persons[&b].name,
        "Retained across event drag"
    );
    assert_eq!(
        controller.relationship_document().persons[&b].position,
        Point { x: 340.0, y: 30.0 }
    );
    assert_eq!(
        controller.relationship_document().events[&event].position,
        Point { x: 550.0, y: 280.0 }
    );
    pointer(Kind::Down, 300.0, 175.0);
    pointer(Kind::Move, 330.0, 190.0);
    pointer(Kind::Cancel, 330.0, 190.0);
    assert_eq!(window.get_canvas_events().row_data(0).unwrap().x, 295.0);

    pointer(Kind::Down, 300.0, 175.0);
    pointer(Kind::Move, 330.0, 190.0);
    // Cancel events can have unusable coordinates; lifecycle cancellation must still run.
    pointer(Kind::Cancel, f32::NAN, f32::NAN);
    assert_eq!(window.get_canvas_events().row_data(0).unwrap().x, 295.0);

    // A pending new target never creates a hidden move gesture.
    window.invoke_canvas_clicked(95.0, 80.0, false, 1);
    controller.edit_person_name("Pending");
    let before = controller.relationship_document();
    pointer(Kind::Down, 195.0, 50.0);
    assert!(window.global::<ContentUi>().get_confirmation());
    pointer(Kind::Move, 220.0, 70.0);
    pointer(Kind::Up, 220.0, 70.0);
    controller
        .resolve_content_selection(SelectionDecision::Cancel)
        .unwrap();
    assert_eq!(controller.relationship_document(), before);
    assert_eq!(controller.editor().unwrap().name, "Pending");
    pointer(Kind::Down, 195.0, 50.0);
    controller
        .resolve_content_selection(SelectionDecision::Apply)
        .unwrap();
    pointer(Kind::Up, 220.0, 70.0);
    assert_eq!(controller.selected_person(), Some(b));
    assert_eq!(
        controller.relationship_document().persons[&person].name,
        "Pending"
    );
    assert_eq!(
        controller.relationship_document().persons[&b].position,
        Point { x: 340.0, y: 30.0 }
    );
    controller.edit_person_name("Discard me");
    pointer(Kind::Down, 95.0, 80.0);
    controller
        .resolve_content_selection(SelectionDecision::Discard)
        .unwrap();
    pointer(Kind::Up, 120.0, 100.0);
    assert_eq!(
        controller.relationship_document().persons[&b].name,
        "Retained across event drag"
    );

    // Another command invalidates the detached preview, so its stale release cannot commit.
    pointer(Kind::Down, 95.0, 80.0);
    pointer(Kind::Move, 120.0, 100.0);
    controller.edit_person_name("Latest");
    controller.apply_person().unwrap();
    pointer(Kind::Up, 120.0, 100.0);
    assert_eq!(
        controller.relationship_document().persons[&person].position,
        Point { x: 140.0, y: 90.0 }
    );
    controller.save_file();
    assert!(!controller.is_dirty());
    controller.set_canvas_grid(true, 50.0, true);
    pointer(Kind::Down, 95.0, 80.0);
    pointer(Kind::Move, 97.0, 81.0);
    pointer(Kind::Up, 97.0, 81.0);
    assert!(!controller.is_dirty());
    let reopened = SqliteDocumentRepository::new().load(&path).unwrap();
    assert_eq!(
        reopened.persons[&person].position,
        Point { x: 140.0, y: 90.0 }
    );
    assert_eq!(reopened.persons[&b].position, Point { x: 340.0, y: 30.0 });
    assert_eq!(
        reopened.events[&event].position,
        Point { x: 550.0, y: 280.0 }
    );

    // Legacy/manual documents may share an ID between the two typed node maps.
    // Preview must address the event; an ambiguous UUID-only commit must reject both.
    let mut collision_document = TreeDocument::default();
    let shared = collision_document
        .apply(DomainCommand::AddPerson(PersonDraft::named(
            "Shared person",
        )))
        .unwrap()
        .created[0];
    let mut draft = EventDraft::named("Shared event");
    draft.position = Point { x: 500.0, y: 200.0 };
    let event_id = collision_document
        .apply(DomainCommand::AddEvent(draft))
        .unwrap()
        .created[0];
    let mut event = collision_document.events.remove(&event_id).unwrap();
    event.id = shared;
    collision_document.events.insert(shared, event);
    let collision_path = dir.path().join("collision.sqlite");
    SqliteDocumentRepository::new()
        .save(&collision_path, &collision_document)
        .unwrap();
    let collision_controller = AppController::new(
        DocumentSession::open(SqliteDocumentRepository::new(), &collision_path).unwrap(),
    );
    collision_controller.bind(&window);
    window.invoke_canvas_resized(800.0, 600.0);
    pointer(Kind::Down, 510.0, 210.0);
    pointer(Kind::Move, 550.0, 240.0);
    assert_eq!(window.get_canvas_people().row_data(0).unwrap().x, 0.0);
    assert_eq!(window.get_canvas_events().row_data(0).unwrap().x, 540.0);
    pointer(Kind::Up, 550.0, 240.0);
    assert_eq!(
        collision_controller.relationship_document(),
        collision_document
    );
    assert_eq!(window.get_canvas_people().row_data(0).unwrap().x, 0.0);
    assert_eq!(window.get_canvas_events().row_data(0).unwrap().x, 500.0);
    assert!(!collision_controller.is_dirty());
    assert_eq!(
        collision_controller.last_content_error().unwrap().code,
        family_tree_creator::presentation::ContentErrorCode::Command
    );
}
