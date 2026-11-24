use family_tree_creator::{
    application::{DocumentRepository, DocumentSession},
    domain::{
        DomainCommand, LegacyConversion, PersonDraft, TreeDocument, WritingMode,
        geometry::Point,
        layout::{LayoutEngine, LayoutHints},
    },
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::PersonEditorVm,
};

fn vertical_draft(name: &str) -> PersonDraft {
    PersonDraft {
        writing_mode: WritingMode::Vertical,
        ..PersonDraft::named(name)
    }
}

#[test]
fn vertical_name_changes_bounds_without_moving_the_person() {
    let mut document = TreeDocument::default();
    let mut draft = vertical_draft("山田太郎");
    draft.position = Point { x: 40.0, y: 50.0 };
    let id = document
        .apply(DomainCommand::AddPerson(draft))
        .unwrap()
        .created[0];
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    let rect = snapshot.persons[&id].rect;
    assert_eq!(rect.min, Point { x: 40.0, y: 50.0 });
    assert!(
        rect.max.y - rect.min.y > rect.max.x - rect.min.x,
        "a short vertical name should have a tall, narrow node"
    );
}

#[test]
fn writing_mode_survives_editor_changes_and_sqlite_round_trip() {
    let mut document = TreeDocument::default();
    let id = document
        .apply(DomainCommand::AddPerson(vertical_draft("山田太郎")))
        .unwrap()
        .created[0];
    let mut editor = PersonEditorVm::from_person(&document.persons[&id]);
    editor.memo = "edited without changing layout".into();
    document
        .apply(DomainCommand::UpdatePerson {
            id,
            draft: editor.to_draft().unwrap(),
        })
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("vertical.sqlite");
    let repository = SqliteDocumentRepository;
    repository.save(&path, &document).unwrap();
    let loaded = repository.load(&path).unwrap();
    assert_eq!(loaded.persons[&id].writing_mode, WritingMode::Vertical);
    assert_eq!(loaded, document);
    document
        .apply(DomainCommand::UpdatePerson {
            id,
            draft: PersonDraft::named("山田太郎"),
        })
        .unwrap();
    repository.save(&path, &document).unwrap();
    assert_eq!(
        repository.load(&path).unwrap().persons[&id].writing_mode,
        WritingMode::Horizontal
    );
}

#[test]
fn legacy_export_refuses_to_silently_drop_vertical_writing() {
    let mut document = TreeDocument::default();
    document
        .apply(DomainCommand::AddPerson(vertical_draft("山田太郎")))
        .unwrap();
    assert!(LegacyConversion::to_tree(&document).is_err());
}

#[test]
fn version_four_project_migrates_with_horizontal_names_and_keeps_a_backup() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("previous.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    for sql in [
        include_str!("../migrations/0001_initial.sql"),
        include_str!("../migrations/0002_legacy_compat.sql"),
        include_str!("../migrations/0003_event_legacy_date.sql"),
        include_str!("../migrations/0004_alive_confirmed_year.sql"),
    ] {
        connection.execute_batch(sql).unwrap();
    }
    connection.execute_batch("PRAGMA user_version=4; INSERT INTO persons(id,name,gender,memo,position_x,position_y) VALUES('00000000-0000-0000-0000-000000000001','山田太郎','unknown','',40,50)").unwrap();
    drop(connection);
    let document = SqliteDocumentRepository.load(&path).unwrap();
    let person = document.persons.values().next().unwrap();
    assert_eq!(person.writing_mode, WritingMode::Horizontal);
    assert_eq!(person.position, Point { x: 40.0, y: 50.0 });
    assert!(directory.path().read_dir().unwrap().count() > 1);
}

#[test]
fn vertical_bounds_drive_hit_testing_edges_groups_and_drag_previews() {
    use family_tree_creator::{
        domain::{ParentageKind, VisualGroupDraft, geometry::Size},
        presentation::canvas::{
            SceneBuilder, Viewport,
            interaction::{CanvasTarget, hit_test},
        },
    };
    let mut document = TreeDocument::default();
    let parent = document
        .apply(DomainCommand::AddPerson(vertical_draft("山田太郎")))
        .unwrap()
        .created[0];
    let mut child_draft = PersonDraft::named("山田花子");
    child_draft.position = Point { x: 100.0, y: 300.0 };
    let child = document
        .apply(DomainCommand::AddPerson(child_draft))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddParentage {
            parent,
            child,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap();
    let group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "家族",
        )))
        .unwrap()
        .created[0];
    for person in [parent, child] {
        document
            .apply(DomainCommand::AddVisualGroupMember { group, person })
            .unwrap();
    }
    let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
    let viewport = Viewport {
        pan: Point::default(),
        zoom: 1.0,
        size: Size {
            width: 800.0,
            height: 600.0,
        },
    };
    let mut builder = SceneBuilder::new(&snapshot);
    let scene = builder.build(&viewport, &[]);
    assert_eq!(
        hit_test(&scene, &viewport, Point { x: 20.0, y: 70.0 }),
        Some(CanvasTarget::Person(parent))
    );
    assert_eq!(
        scene.edges[0].points[0].y,
        snapshot.persons[&parent].rect.max.y
    );
    let mut moved = snapshot.persons[&parent].rect;
    moved.min.y += 100.0;
    moved.max.y += 100.0;
    assert!(builder.update_entity(parent, moved));
    let scene = builder.build(&viewport, &[]);
    assert_eq!(scene.edges[0].points[0].y, moved.max.y);
    assert_eq!(
        hit_test(&scene, &viewport, Point { x: 20.0, y: 170.0 }),
        Some(CanvasTarget::Person(parent))
    );
    let group_rect = scene.groups[0].rect;
    assert!(group_rect.min.y < moved.min.y && group_rect.max.y > moved.max.y);
    assert!(
        scene
            .nodes
            .iter()
            .find(|node| node.id == parent)
            .unwrap()
            .vertical
            .is_some()
    );
}

#[test]
fn vertical_name_preference_survives_undo_and_redo_and_relocalizes_empty_names() {
    use family_tree_creator::presentation::{AppController, HistoryUi, MainWindow};
    use slint::{ComponentHandle, Model};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("form.sqlite");
    let repository = SqliteDocumentRepository;
    let mut document = TreeDocument::default();
    let id = document
        .apply(DomainCommand::AddPerson(PersonDraft::named("山田太郎")))
        .unwrap()
        .created[0];
    repository.save(&path, &document).unwrap();
    let controller = AppController::new(DocumentSession::open(repository, &path).unwrap())
        .with_settings_locations(family_tree_creator::application::SettingsLocations::new(
            None,
            directory.path().to_path_buf(),
        ));
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_canvas_resized(800.0, 600.0);
    window.invoke_person_selected(id.to_string().into());
    let mut form = window.get_person_form();
    form.name = "".into();
    window.invoke_person_edited(form);
    window.invoke_person_applied();
    window.invoke_name_writing_mode_selected(1);
    let cell_text = || {
        window
            .get_canvas_people()
            .row_data(0)
            .unwrap()
            .name_cells
            .iter()
            .map(|cell| cell.text.to_string())
            .collect::<String>()
    };
    window.global::<HistoryUi>().invoke_requested(0);
    assert_eq!(cell_text(), "山田太郎");
    assert!(!controller.can_undo());
    window.global::<HistoryUi>().invoke_requested(1);
    slint::select_bundled_translation("en").unwrap();
    controller.set_canvas_viewport(controller.canvas_viewport());
    assert_eq!(cell_text(), "Unnamed person");
    slint::select_bundled_translation("ja").unwrap();
    controller.set_canvas_viewport(controller.canvas_viewport());
    assert_eq!(cell_text(), "名前未設定");
}
