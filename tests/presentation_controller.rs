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
fn programmatic_navigation_keeps_the_root_selected_section_in_sync_without_showing_a_window() {
    let controller = test_controller();
    let window = MainWindow::new().unwrap();
    controller.bind(&window);

    assert!(controller.select_navigation_index(4));
    assert_eq!(controller.active_section(), Section::Settings);
    assert_eq!(window.get_selected_section(), 4);

    window.invoke_navigation_selected(2);
    assert_eq!(controller.active_section(), Section::Groups);
    assert_eq!(window.get_selected_section(), 2);
}
