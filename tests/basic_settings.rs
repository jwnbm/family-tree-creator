use family_tree_creator::{
    application::{AppSettings, DocumentRepository, DocumentSession, SettingsLocations},
    domain::{DomainCommand, PersonDraft, TreeDocument, WritingMode},
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::{AppController, AppSettings as UiSettings, MainWindow, NoticeCode},
};
use slint::{ComponentHandle, Model};

#[test]
fn preferences_apply_to_all_people_persist_and_survive_reopening_without_editing_document() {
    let directory = tempfile::tempdir().unwrap();
    let locations = SettingsLocations::new(None, directory.path().to_path_buf());
    let path = directory.path().join("people.sqlite");
    let mut document = TreeDocument::default();
    for (index, mode) in [WritingMode::Horizontal, WritingMode::Vertical]
        .into_iter()
        .enumerate()
    {
        let mut draft = PersonDraft::named("山田太郎");
        draft.position.x = index as f32 * 200.0;
        draft.writing_mode = mode;
        document.apply(DomainCommand::AddPerson(draft)).unwrap();
    }
    SqliteDocumentRepository.save(&path, &document).unwrap();
    let controller =
        AppController::new(DocumentSession::open(SqliteDocumentRepository, &path).unwrap())
            .with_settings_locations(locations.clone());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    controller.load_settings_from_default_path().unwrap();
    window.invoke_canvas_resized(800.0, 600.0);
    window.invoke_navigation_selected(4);
    assert_eq!(window.get_selected_section(), 0);
    assert!(window.get_modal_active());
    assert!(!window.get_file_menu_enabled());
    window.invoke_settings_close();
    assert!(!window.get_modal_active());
    window.invoke_person_new();
    let mut draft = window.get_person_form();
    draft.name = "Unapplied draft".into();
    window.set_person_form(draft.clone());
    window.invoke_person_edited(draft.clone());
    window.invoke_navigation_selected(4);
    assert_eq!(window.get_selected_section(), 0);
    assert!(window.get_modal_active());
    assert!(!window.get_selection_confirmation());
    assert!(
        !window
            .global::<family_tree_creator::presentation::ContentUi>()
            .get_confirmation()
    );
    assert_eq!(window.get_person_form(), draft);
    window
        .window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: slint::platform::Key::Escape.into(),
        });
    window
        .window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased {
            text: slint::platform::Key::Escape.into(),
        });
    assert!(!window.get_modal_active());
    assert_eq!(window.get_person_form(), draft);
    window.invoke_person_discarded();
    // Keyboard dispatch evaluates layout on this hidden window; restore the test viewport.
    window.invoke_canvas_resized(800.0, 600.0);
    assert_eq!(window.get_canvas_people().row_count(), 2);
    assert!(
        window
            .get_canvas_people()
            .iter()
            .all(|person| !person.vertical)
    );
    window.invoke_name_writing_mode_selected(1);
    window.invoke_canvas_grid_changed(false, 80.0, true);
    assert!(
        window
            .get_canvas_people()
            .iter()
            .all(|person| person.vertical)
    );
    assert!(!controller.is_dirty());
    assert_eq!(controller.relationship_document(), document);
    assert!(window.get_settings_error().is_empty());
    let saved = AppSettings::load_from_locations(&locations)
        .unwrap()
        .unwrap();
    assert_eq!(saved.name_writing_mode, WritingMode::Vertical);
    assert!(saved.snap);
    assert!(!saved.show_grid);
    assert_eq!(saved.grid_size, 80.0);

    let restarted =
        AppController::new(DocumentSession::open(SqliteDocumentRepository, &path).unwrap())
            .with_settings_locations(locations.clone());
    let other = MainWindow::new().unwrap();
    restarted.bind(&other);
    restarted.load_settings_from_default_path().unwrap();
    other.invoke_canvas_resized(800.0, 600.0);
    assert!(other.get_canvas_snap());
    assert!(!other.global::<UiSettings>().get_show_grid());
    assert_eq!(other.global::<UiSettings>().get_grid_size(), 80.0);
    assert_eq!(other.global::<UiSettings>().get_name_writing_mode(), 1);
    assert_eq!(other.get_canvas_people().row_count(), 2);
    assert!(
        other
            .get_canvas_people()
            .iter()
            .all(|person| person.vertical)
    );
    other.invoke_name_writing_mode_selected(0);
    assert!(
        other
            .get_canvas_people()
            .iter()
            .all(|person| !person.vertical)
    );
    assert!(!restarted.is_dirty());

    // Replacing the target with a directory reliably simulates an unwritable file.
    other.invoke_navigation_selected(4);
    assert!(other.get_settings_visible());
    std::fs::remove_file(locations.settings_path()).unwrap();
    std::fs::create_dir(locations.settings_path()).unwrap();
    other.invoke_name_writing_mode_selected(1);
    assert_eq!(other.get_notice_code(), NoticeCode::SettingsFailed as i32);
    other.invoke_notice_dismissed();
    assert!(other.get_settings_visible());
    assert!(other.get_modal_active());
    assert!(
        other
            .get_canvas_people()
            .iter()
            .all(|person| person.vertical)
    );
    assert!(!restarted.is_dirty());
    other.invoke_canvas_grid_changed(true, 90.0, false);
    assert_eq!(other.get_notice_code(), NoticeCode::SettingsFailed as i32);
    other.invoke_notice_dismissed();
    assert_eq!(other.global::<UiSettings>().get_grid_size(), 90.0);
    assert!(!other.get_canvas_snap());
    std::fs::remove_dir(locations.settings_path()).unwrap();
    other.invoke_canvas_grid_changed(true, 90.0, false);
    assert!(other.get_settings_error().is_empty());
    assert_eq!(other.get_notice_code(), 0);
}
