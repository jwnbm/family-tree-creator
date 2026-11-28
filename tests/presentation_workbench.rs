use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{
        DomainCommand, EventDraft, PersonDraft, TreeDocument,
        date::{Calendar, DateQualifier, DateValue, HistoricalDate},
    },
    presentation::{AppController, FileDialogPort, MainWindow},
};
use slint::{ComponentHandle, Model};
use std::path::Path;
struct Repository(TreeDocument);
struct Dialogs(std::path::PathBuf);

fn empty_workbench() -> (AppController<Repository>, MainWindow) {
    let controller = AppController::new(
        DocumentSession::open(Repository(TreeDocument::default()), "test").unwrap(),
    );
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    (controller, window)
}

fn toolbar_zoom_keeps_the_canvas_center_and_draft() {
    use family_tree_creator::{
        domain::geometry::{Point, Size},
        presentation::canvas::Viewport,
    };

    let (controller, window) = empty_workbench();
    let center = Point { x: 400.0, y: 300.0 };
    let viewport = Viewport {
        pan: Point { x: 120.0, y: 60.0 },
        zoom: 1.0,
        size: Size {
            width: 800.0,
            height: 600.0,
        },
    };
    assert!(controller.set_canvas_viewport(viewport));
    window.invoke_person_new();
    let mut draft = window.get_person_form();
    draft.name = "Draft while zooming".into();
    window.set_person_form(draft.clone());
    window.invoke_person_edited(draft.clone());

    window.invoke_canvas_zoom_selected(200);
    let zoomed = controller.canvas_viewport();
    assert_eq!(zoomed.zoom, 2.0);
    assert_eq!(window.get_canvas_zoom(), 2.0);
    assert_eq!(
        zoomed.screen_to_world(center),
        viewport.screen_to_world(center)
    );
    assert_eq!(window.get_person_form(), draft);
    assert!(window.get_editor_dirty());
    assert!(!controller.is_dirty());

    window.invoke_canvas_zoom_selected(0);
    assert_eq!(controller.canvas_viewport(), zoomed);
    window.invoke_canvas_zoom_selected(25);
    assert_eq!(window.get_canvas_zoom(), 0.25);
    assert_eq!(
        controller.canvas_viewport().screen_to_world(center),
        viewport.screen_to_world(center)
    );
    window.invoke_canvas_fit();
    assert_eq!(window.get_canvas_zoom(), 1.0);
}

fn timeline_request_waits_for_group_draft_decision() {
    use family_tree_creator::presentation::ContentUi;
    let (controller, window) = empty_workbench();
    let ui = window.global::<ContentUi>();
    window.invoke_navigation_selected(2);
    ui.invoke_group_new();
    let mut form = ui.get_group_form();
    form.name = "Unapplied group".into();
    ui.set_group_form(form.clone());
    ui.invoke_group_edited(form.clone());
    window.invoke_workbench_view_requested(false);
    assert!(
        !ui.get_confirmation(),
        "the current tree does not replace the group editor"
    );
    window.invoke_workbench_view_requested(true);
    assert!(ui.get_confirmation());
    assert_eq!(window.get_selected_section(), 2);
    assert!(!window.get_timeline_view());
    ui.invoke_selection_resolved(2);
    assert_eq!(ui.get_group_form(), form);
    assert_eq!(window.get_selected_section(), 2);
    assert!(!window.get_timeline_view());
    assert!(!controller.is_dirty());
    window.invoke_workbench_view_requested(true);
    ui.invoke_selection_resolved(1);
    assert_eq!(window.get_selected_section(), 0);
    assert!(window.get_timeline_view());
    assert!(!controller.is_dirty());
    window.invoke_navigation_selected(3);
    assert!(!window.get_timeline_view());
}

fn invalid_event_keeps_the_tree_until_timeline_transition_can_apply() {
    use family_tree_creator::presentation::ContentUi;
    let (controller, window) = empty_workbench();
    let ui = window.global::<ContentUi>();
    window.invoke_navigation_selected(3);
    ui.invoke_event_new();
    let mut form = ui.get_event_form();
    form.name = "Event draft".into();
    form.position_x = "invalid".into();
    ui.set_event_form(form.clone());
    ui.invoke_event_edited(form.clone());
    window.invoke_workbench_view_requested(true);
    ui.invoke_selection_resolved(0);
    assert_eq!(window.get_selected_section(), 3);
    assert!(!window.get_timeline_view());
    assert!(ui.get_confirmation());
    assert!(!controller.is_dirty());
    ui.invoke_selection_resolved(2);
    form.position_x = "50".into();
    ui.set_event_form(form.clone());
    ui.invoke_event_edited(form);
    window.invoke_workbench_view_requested(true);
    ui.invoke_selection_resolved(0);
    assert_eq!(window.get_selected_section(), 0);
    assert!(window.get_timeline_view());
    assert_eq!(controller.relationship_document().events.len(), 1);
}

fn opening_and_closing_lists_preserves_person_drafts_and_filters() {
    let (controller, window) = empty_workbench();
    assert!(!window.get_list_visible());
    window.invoke_person_new();
    let mut form = window.get_person_form();
    form.name = "Draft".into();
    window.set_person_form(form.clone());
    window.invoke_person_edited(form.clone());
    window.set_people_query("name".into());
    window.invoke_workbench_filter("name".into(), 0, 0);
    window.set_list_visible(true);
    window.set_list_visible(false);
    assert_eq!(window.get_person_form(), form);
    assert!(window.get_editor_dirty());
    assert_eq!(window.get_people_query(), "name");
    assert!(!controller.is_dirty());
    let ui = window.global::<family_tree_creator::presentation::ContentUi>();
    for timeline in [false, true, true, false] {
        window.invoke_workbench_view_requested(timeline);
        assert!(
            !ui.get_confirmation(),
            "view-only changes must retain the draft"
        );
        assert_eq!(window.get_timeline_view(), timeline);
        assert_eq!(window.get_person_form(), form);
        assert!(window.get_editor_dirty());
        assert!(!controller.is_dirty());
    }
}

fn workbench_opens_on_the_tree_without_changing_the_document() {
    let controller = AppController::new(
        DocumentSession::open(Repository(TreeDocument::default()), "test").unwrap(),
    );
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    assert!(
        !window.get_timeline_view(),
        "the tree is the primary workspace"
    );
    assert!(window.get_person_inspector_visible());
    assert!(!controller.is_dirty());
}

fn toolbar_creation_preserves_source_section_when_retained_draft_is_canceled() {
    use family_tree_creator::domain::geometry::{Point, Size};
    use family_tree_creator::presentation::{ContentUi, canvas::Viewport};
    for (section, decision) in [(2, 1), (3, 1), (2, 0), (3, 0)] {
        let mut doc = TreeDocument::default();
        doc.apply(DomainCommand::AddPerson(PersonDraft::named("Person")))
            .unwrap();
        let controller =
            AppController::new(DocumentSession::open(Repository(doc), "test").unwrap());
        let window = MainWindow::new().unwrap();
        controller.bind(&window);
        let ui = window.global::<ContentUi>();
        if section == 2 {
            ui.invoke_group_new();
            let mut form = ui.get_group_form();
            form.name = "Retained draft".into();
            ui.set_group_form(form.clone());
            ui.invoke_group_edited(form);
        } else {
            ui.invoke_event_new();
            let mut form = ui.get_event_form();
            form.name = "Retained draft".into();
            ui.set_event_form(form.clone());
            ui.invoke_event_edited(form);
        }
        controller.set_canvas_viewport(Viewport {
            pan: Point::default(),
            zoom: 1.0,
            size: Size {
                width: 900.0,
                height: 700.0,
            },
        });
        let person = window.get_canvas_people().row_data(0).unwrap();
        window.invoke_canvas_clicked(person.x + 10.0, person.y + 10.0, false, 1);
        assert_eq!(window.get_selected_section(), 0);
        if section == 2 {
            ui.invoke_group_new();
        } else {
            ui.invoke_event_new();
        }
        assert!(ui.get_confirmation());
        assert_eq!(
            window.get_selected_section(),
            0,
            "do not publish navigation before checking the destination draft"
        );
        ui.invoke_selection_resolved(2);
        assert_eq!(window.get_selected_section(), 0);
        assert_eq!(
            if section == 2 {
                ui.get_group_form().name
            } else {
                ui.get_event_form().name
            },
            "Retained draft"
        );
        assert!(!controller.is_dirty());
        if section == 2 {
            ui.invoke_group_new();
        } else {
            ui.invoke_event_new();
        }
        ui.invoke_selection_resolved(decision);
        assert_eq!(window.get_selected_section(), section);
        assert_eq!(
            if section == 2 {
                ui.get_group_form().name
            } else {
                ui.get_event_form().name
            },
            ""
        );
        assert_eq!(controller.is_dirty(), decision == 0);
        let doc = controller.relationship_document();
        let created = if section == 2 {
            doc.visual_groups.len()
        } else {
            doc.events.len()
        };
        assert_eq!(created, usize::from(decision == 0));
    }
}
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
fn timeline_groups_events_by_recorded_year() {
    let mut doc = TreeDocument::default();
    let mut person = PersonDraft::named("Ancestor");
    person.birth = Some(HistoricalDate::exact(DateValue::year(1900)));
    doc.apply(DomainCommand::AddPerson(person)).unwrap();
    let add_event = |doc: &mut TreeDocument, name, occurred| {
        let mut draft = EventDraft::named(name);
        draft.occurred = occurred;
        doc.apply(DomainCommand::AddEvent(draft)).unwrap().created[0]
    };
    let fair = add_event(
        &mut doc,
        "World fair",
        Some(HistoricalDate::exact(DateValue::year(1950))),
    );
    add_event(
        &mut doc,
        "Air show",
        Some(HistoricalDate::exact(DateValue::year(1950))),
    );
    add_event(
        &mut doc,
        "Expedition",
        Some(
            HistoricalDate::new(
                DateQualifier::Range,
                DateValue::year(2200),
                Some(DateValue::year(2260)),
                Calendar::Unspecified,
            )
            .unwrap(),
        ),
    );
    add_event(&mut doc, "Undated gathering", None);

    let controller = AppController::new(DocumentSession::open(Repository(doc), "test").unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    assert!(window.get_timeline_range_end().parse::<i32>().unwrap() >= 2260);
    assert!(window.get_timeline_show_events());
    window.invoke_workbench_view_requested(true);
    window.set_timeline_show_events(false);
    window.invoke_workbench_view_requested(false);
    window.invoke_workbench_view_requested(true);
    assert!(!window.get_timeline_show_events());
    window.set_timeline_show_events(true);
    let markers = window.get_timeline_event_markers();
    assert_eq!(
        markers.iter().map(|event| event.year).collect::<Vec<_>>(),
        [1950, 2200]
    );
    let ranged = markers.row_data(1).unwrap();
    assert!(ranged.details.contains("Expedition"));
    assert!(ranged.details.contains("2260"));

    window.invoke_timeline_range_selected("1950".into(), "2000".into());
    assert_eq!(markers.row_count(), 1);
    let first = markers.row_data(0).unwrap();
    assert_eq!(first.position, 0.0);
    assert_eq!(first.details, "1950\nAir show\nWorld fair");

    window.invoke_workbench_filter("no matching person".into(), 0, 0);
    assert_eq!(window.get_timeline_rows().row_count(), 0);
    assert_eq!(markers.row_count(), 1);
    let builds = controller.workbench_builds();
    window.invoke_timeline_probe_selected(1950);
    assert_eq!(window.get_timeline_event_details(), first.details);
    window.invoke_timeline_probe_selected(1951);
    assert!(window.get_timeline_event_details().is_empty());
    assert_eq!(controller.workbench_builds(), builds);

    controller.select_event(fair).unwrap();
    controller.edit_event(|event| event.name = "International fair".into());
    controller.apply_event().unwrap();
    assert_eq!(
        markers.row_data(0).unwrap().details,
        "1950\nAir show\nInternational fair"
    );
}

#[test]
fn timeline_filter_selection_apply_and_invalid_range_use_existing_transactions() {
    timeline_groups_events_by_recorded_year();
    toolbar_zoom_keeps_the_canvas_center_and_draft();
    toolbar_creation_preserves_source_section_when_retained_draft_is_canceled();
    workbench_opens_on_the_tree_without_changing_the_document();
    opening_and_closing_lists_preserves_person_drafts_and_filters();
    timeline_request_waits_for_group_draft_decision();
    invalid_event_keeps_the_tree_until_timeline_transition_can_apply();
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
    window.set_focus_canvas(true);
    window.invoke_canvas_clicked(person.x + 10.0, person.y + 10.0, false, 1);
    assert_eq!(window.get_selected_section(), 0);
    assert!(
        !window.get_focus_canvas(),
        "selecting a target exposes its editor"
    );
    assert!(
        !window.get_timeline_view(),
        "canvas selection must keep the canvas visible"
    );
}
