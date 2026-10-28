use std::path::Path;

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::TreeDocument,
    presentation::{AppController, MainWindow, Section},
};

#[derive(Default)]
struct FakeDocumentRepository;

impl DocumentRepository for FakeDocumentRepository {
    fn load(&self, _path: &Path) -> Result<TreeDocument, RepositoryError> {
        Ok(TreeDocument::default())
    }

    fn save(&self, _path: &Path, _document: &TreeDocument) -> Result<(), RepositoryError> {
        Ok(())
    }

    fn save_as(
        &self,
        _source: Option<&Path>,
        _destination: &Path,
        _document: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        Ok(())
    }
}

fn test_controller() -> AppController<FakeDocumentRepository> {
    AppController::new(DocumentSession::new(FakeDocumentRepository))
}

#[test]
fn new_controller_starts_with_empty_clean_document() {
    let controller = test_controller();

    assert_eq!(controller.person_count(), 0);
    assert!(!controller.is_dirty());
    assert_eq!(controller.active_section(), Section::People);
}

#[test]
fn navigation_index_changes_the_active_section() {
    let controller = test_controller();

    assert!(controller.select_navigation_index(3));
    assert_eq!(controller.active_section(), Section::Events);
    assert!(!controller.select_navigation_index(99));
    assert_eq!(controller.active_section(), Section::Events);
}

#[test]
fn navigation_and_bundled_translation_update_an_existing_window_without_showing_it() {
    let controller = test_controller();
    let window = MainWindow::new().unwrap();
    controller.bind(&window);

    window.invoke_navigation_selected(2);
    assert_eq!(controller.active_section(), Section::Groups);
    assert_eq!(window.get_selected_section(), 2);

    assert!(controller.select_navigation_index(4));
    assert_eq!(controller.active_section(), Section::Groups);
    assert_eq!(window.get_selected_section(), 2);
    assert_eq!(window.get_navigation_visible_selected_section(), 2);
    assert!(window.get_settings_visible());
    assert!(window.get_modal_active());
    window.invoke_settings_close();
    assert!(!window.get_modal_active());

    slint::select_bundled_translation("en").unwrap();
    assert_eq!(window.get_translated_title(), "Family Tree Workbench");

    slint::select_bundled_translation("ja").unwrap();
    assert_eq!(window.get_translated_title(), "家系図ワークベンチ");

    slint::select_bundled_translation("en").unwrap();
}
