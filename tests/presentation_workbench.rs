use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{
        DomainCommand, PersonDraft, TreeDocument,
        date::{DateValue, HistoricalDate},
    },
    presentation::{AppController, FileDialogPort, MainWindow},
};
use slint::Model;
use std::path::Path;
struct Repository(TreeDocument);
struct Dialogs(std::path::PathBuf);
impl FileDialogPort for Dialogs {
    fn pick_open(&self) -> Result<Option<std::path::PathBuf>, RepositoryError> {
        Ok(Some(self.0.clone()))
    }
    fn pick_save(&self, _: Option<&Path>) -> Result<Option<std::path::PathBuf>, RepositoryError> {
        Ok(None)
    }
}
impl DocumentRepository for Repository {
    fn load(&self, _: &Path) -> Result<TreeDocument, RepositoryError> {
        Ok(self.0.clone())
    }
    fn save(&self, _: &Path, _: &TreeDocument) -> Result<(), RepositoryError> {
        Ok(())
    }
    fn save_as(&self, _: Option<&Path>, _: &Path, _: &TreeDocument) -> Result<(), RepositoryError> {
        Ok(())
    }
}
#[test]
fn timeline_filter_selection_apply_and_invalid_range_use_existing_transactions() {
    let mut doc = TreeDocument::default();
    let mut ids = vec![];
    for (name, birth, death) in [("Z older", 1920, Some(1980)), ("A younger", 1950, None)] {
        let mut draft = PersonDraft::named(name);
        draft.birth = Some(HistoricalDate::exact(DateValue::year(birth)));
        draft.death = death.map(|y| HistoricalDate::exact(DateValue::year(y)));
        ids.push(doc.apply(DomainCommand::AddPerson(draft)).unwrap().created[0]);
    }
    let controller = AppController::new(DocumentSession::open(Repository(doc), "test").unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    assert_eq!(window.get_timeline_rows().row_count(), 2);
    assert_eq!(
        window.get_timeline_rows().row_data(0).unwrap().name,
        "Z older"
    );
    let builds = controller.workbench_builds();
    window.invoke_person_selected(ids[0].to_string().into());
    assert_eq!(controller.selected_person(), Some(ids[0]));
    assert_eq!(
        controller.workbench_builds(),
        builds,
        "selection must not rebuild the complete timeline"
    );
    window.invoke_timeline_probe_position_selected(0.5);
    assert_eq!(window.get_timeline_probe_year(), 1950);
    assert_eq!(
        controller.workbench_builds(),
        builds,
        "moving the year marker must reuse rows"
    );
    window.invoke_workbench_filter("younger".into(), 0, 0);
    assert_eq!(window.get_filtered_people().row_count(), 1);
    assert_eq!(window.get_timeline_rows().row_count(), 1);
    assert!(!controller.is_dirty());
    window.invoke_workbench_filter("".into(), 0, 1);
    assert_eq!(
        window.get_timeline_rows().row_data(0).unwrap().name,
        "A younger"
    );
    window.invoke_timeline_range_selected("2030".into(), "1900".into());
    assert!(window.get_timeline_range_error());
    window.invoke_timeline_range_selected("-10".into(), "10".into());
    assert!(!window.get_timeline_range_error());
    assert!(
        window
            .get_timeline_ticks()
            .iter()
            .any(|t| t.label.starts_with("前") || t.label.contains("BCE"))
    );
    window.invoke_timeline_range_selected("1900".into(), "2030".into());
    let mut form = window.get_person_form();
    form.name = "Draft only".into();
    window.invoke_person_edited(form);
    assert!(window.get_editor_dirty());
    window.set_focus_canvas(true);
    window.invoke_person_selected(ids[1].to_string().into());
    assert!(window.get_selection_confirmation());
    assert!(
        window.get_person_inspector_visible(),
        "focus mode must expose the pending decision"
    );
    assert_eq!(controller.selected_person(), Some(ids[0]));
    window.invoke_selection_resolved(2);
    window.invoke_person_applied();
    assert!(
        window
            .get_timeline_rows()
            .iter()
            .any(|r| r.name == "Draft only")
    );
    let mut form = window.get_person_form();
    form.deceased = false;
    form.death = Default::default();
    form.alive_confirmed_year = "2020".into();
    window.invoke_person_edited(form);
    window.invoke_person_applied();
    let row = window
        .get_timeline_rows()
        .iter()
        .find(|r| r.id == ids[0].to_string())
        .unwrap();
    assert!(row.alive);
    assert!(row.certain_width > 0.0);
    window.invoke_person_delete_requested();
    assert!(
        window.get_person_inspector_visible(),
        "focus mode must expose deletion confirmation"
    );
    window.invoke_person_delete_confirmed();
    assert_eq!(window.get_timeline_rows().row_count(), 1);
    window.invoke_workbench_filter("younger".into(), 0, 1);
    window.invoke_file_new();
    assert!(window.get_file_confirmation());
    window.invoke_file_resolved(1);
    assert_eq!(window.get_timeline_rows().row_count(), 0);
    assert!(window.get_people_query().is_empty());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("another.sqlite");
    family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository
        .save(&path, &TreeDocument::default())
        .unwrap();
    controller.set_file_dialogs(std::rc::Rc::new(Dialogs(path)));
    window.invoke_file_open();
    assert_eq!(window.get_timeline_rows().row_count(), 2);
    assert_eq!(
        window.get_timeline_rows().row_data(0).unwrap().name,
        "Z older"
    );
    assert!(!controller.is_dirty());
    window.invoke_navigation_selected(2);
    assert_eq!(window.get_selected_section(), 2);
    controller.set_canvas_viewport(family_tree_creator::presentation::canvas::Viewport {
        pan: family_tree_creator::domain::geometry::Point::default(),
        zoom: 1.0,
        size: family_tree_creator::domain::geometry::Size {
            width: 900.0,
            height: 700.0,
        },
    });
    let person = window.get_canvas_people().row_data(0).unwrap();
    window.invoke_canvas_clicked(person.x + 10.0, person.y + 10.0, false, 1);
    assert_eq!(window.get_selected_section(), 0);
    assert!(
        !window.get_timeline_view(),
        "canvas selection must keep the canvas visible"
    );
}
