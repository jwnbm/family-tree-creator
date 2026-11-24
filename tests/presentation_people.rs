use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{
        DomainCommand, PersonDraft, TreeDocument,
        date::{Calendar, DateQualifier, DateValue, HistoricalDate},
    },
    presentation::{
        AppController, DateKind, FileDialogPort, HistoricalDateVm, MainWindow, PersonEditorVm,
        PersonListModel, SelectionDecision, SelectionError,
    },
};
use i_slint_core::model::{ModelChangeListener, ModelChangeListenerContainer};
use slint::Model;
use std::{cell::RefCell, path::Path, pin::Pin, rc::Rc};
use uuid::Uuid;

#[derive(Default)]
struct PhotoDialogs(RefCell<Option<std::path::PathBuf>>);

impl FileDialogPort for PhotoDialogs {
    fn pick_open(&self) -> Result<Option<std::path::PathBuf>, RepositoryError> {
        Ok(None)
    }

    fn pick_save(&self, _: Option<&Path>) -> Result<Option<std::path::PathBuf>, RepositoryError> {
        Ok(None)
    }

    fn pick_photo(&self) -> Result<Option<std::path::PathBuf>, RepositoryError> {
        Ok(self.0.borrow_mut().take())
    }
}

struct Repository(TreeDocument);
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
fn document(count: usize) -> TreeDocument {
    let mut doc = TreeDocument::default();
    for n in 0..count {
        let id = doc
            .apply(DomainCommand::AddPerson(PersonDraft::named(format!(
                "Person {n}"
            ))))
            .unwrap()
            .created[0];
        let mut person = doc.persons.remove(&id).unwrap();
        person.id = Uuid::from_u128(n as u128 + 10);
        doc.persons.insert(person.id, person);
    }
    doc
}
fn controller(doc: TreeDocument) -> AppController<Repository> {
    AppController::new(DocumentSession::open(Repository(doc), "test").unwrap())
}

fn photo_import_callback_preserves_existing_photo_on_cancel_or_read_failure(window: &MainWindow) {
    use family_tree_creator::domain::MediaDraft;

    let mut doc = document(1);
    let person = Uuid::from_u128(10);
    let existing = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "existing.png",
            "image/png",
            [1_u8, 2, 3],
        )))
        .unwrap()
        .created[0];
    doc.persons.get_mut(&person).unwrap().photo_id = Some(existing);
    let c = controller(doc);
    c.select_person(person).unwrap();
    let dialogs = Rc::new(PhotoDialogs::default());
    c.set_file_dialogs(dialogs.clone());
    c.bind(window);

    window.invoke_photo_import_requested();
    assert_eq!(c.editor().unwrap().photo_id, existing.to_string());
    assert_eq!(c.relationship_document().media.len(), 1);

    dialogs
        .0
        .replace(Some(std::path::PathBuf::from("missing-photo.png")));
    window.invoke_photo_import_requested();
    assert_eq!(c.editor().unwrap().photo_id, existing.to_string());
    assert_eq!(c.relationship_document().media.len(), 1);
}

fn imported_photo_round_trips_with_person_and_undo_removes_both(window: &MainWindow) {
    use family_tree_creator::{
        application::DocumentRepository,
        infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::{FileOutcome, HistoryAction, HistoryOutcome},
    };

    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("photo-project.sqlite");
    let photo = directory.path().join("portrait.png");
    image::DynamicImage::new_rgba8(1, 1).save(&photo).unwrap();
    let expected_bytes = std::fs::read(&photo).unwrap();
    let repository = SqliteDocumentRepository::new();
    let doc = document(1);
    repository.save(&project, &doc).unwrap();
    let c = AppController::new(DocumentSession::open(repository, &project).unwrap());
    let person = Uuid::from_u128(10);
    c.select_person(person).unwrap();
    let dialogs = Rc::new(PhotoDialogs(RefCell::new(Some(photo))));
    c.set_file_dialogs(dialogs);
    c.bind(window);

    window.invoke_photo_import_requested();
    let imported: Uuid = c.editor().unwrap().photo_id.parse().unwrap();
    assert!(c.relationship_document().media.is_empty());
    assert!(!c.can_undo());
    assert!(!c.is_dirty());
    assert_eq!(c.relationship_document().persons[&person].photo_id, None);

    window.invoke_person_applied();
    assert_eq!(
        c.relationship_document().persons[&person].photo_id,
        Some(imported)
    );
    assert_eq!(c.save_file(), FileOutcome::Completed);
    let reloaded = SqliteDocumentRepository::new().load(&project).unwrap();
    assert_eq!(reloaded.persons[&person].photo_id, Some(imported));
    assert_eq!(reloaded.media[&imported].bytes.as_ref(), expected_bytes);
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.relationship_document(), doc);
    assert!(!c.can_undo());
}

#[test]
fn discarded_photo_is_absent_after_saving_and_reopening_another_edit() {
    use family_tree_creator::{
        domain::MediaDraft, infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::FileOutcome,
    };

    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("discard.sqlite");
    let photo = directory.path().join("discarded.png");
    image::DynamicImage::new_rgba8(1, 1).save(&photo).unwrap();
    let repository = SqliteDocumentRepository::new();
    let mut doc = document(2);
    let person = Uuid::from_u128(10);
    let existing = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "previous.png",
            "image/png",
            [7u8],
        )))
        .unwrap()
        .created[0];
    doc.persons.get_mut(&person).unwrap().photo_id = Some(existing);
    doc.apply(DomainCommand::AddMedia(MediaDraft::new(
        "unassigned.png",
        "image/png",
        [8u8],
    )))
    .unwrap();
    repository.save(&project, &doc).unwrap();
    let c = AppController::new(DocumentSession::open(repository, &project).unwrap());
    c.select_person(person).unwrap();
    c.set_file_dialogs(Rc::new(PhotoDialogs(RefCell::new(Some(photo)))));
    assert_eq!(c.import_editor_photo(), FileOutcome::Completed);
    let other = Uuid::from_u128(11);
    assert_eq!(c.select_person(other), Err(SelectionError::UnsavedEditor));
    c.resolve_selection(SelectionDecision::Discard).unwrap();
    c.edit_person_name("Saved after discard");
    assert_eq!(c.save_file(), FileOutcome::Completed);

    let reopened = SqliteDocumentRepository::new().load(&project).unwrap();
    assert_eq!(reopened.persons[&other].name, "Saved after discard");
    assert_eq!(reopened.persons[&person].photo_id, Some(existing));
    assert_eq!(reopened.media, doc.media);
}

#[test]
fn saving_a_new_person_embeds_only_the_last_imported_photo() {
    use family_tree_creator::{
        infrastructure::sqlite_v2::SqliteDocumentRepository,
        presentation::{FileOutcome, HistoryAction, HistoryOutcome},
    };

    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("person.sqlite");
    let previous = directory.path().join("previous.png");
    let portrait = directory.path().join("portrait.png");
    image::DynamicImage::new_rgba8(1, 1)
        .save(&previous)
        .unwrap();
    image::DynamicImage::new_rgba8(2, 2)
        .save(&portrait)
        .unwrap();
    let bytes = std::fs::read(&portrait).unwrap();
    let repository = SqliteDocumentRepository::new();
    repository.save(&project, &TreeDocument::default()).unwrap();
    let c = AppController::new(DocumentSession::open(repository, &project).unwrap());
    c.new_person().unwrap();
    let dialogs = Rc::new(PhotoDialogs(RefCell::new(Some(previous))));
    c.set_file_dialogs(dialogs.clone());
    assert_eq!(c.import_editor_photo(), FileOutcome::Completed);
    dialogs.0.replace(Some(portrait));
    assert_eq!(c.import_editor_photo(), FileOutcome::Completed);
    c.edit_person_name("Portrait");
    assert_eq!(c.save_file(), FileOutcome::Completed);

    let reopened = SqliteDocumentRepository::new().load(&project).unwrap();
    let person = &reopened.persons[&c.selected_person().unwrap()];
    assert_eq!(reopened.media.len(), 1);
    assert_eq!(
        reopened.media[&person.photo_id.unwrap()].bytes.as_ref(),
        bytes
    );
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.relationship_document(), TreeDocument::default());
    assert!(!c.can_undo());
}

#[derive(Default)]
struct Observer(Rc<RefCell<Vec<(char, usize, usize)>>>);
impl ModelChangeListener for Observer {
    fn row_changed(self: Pin<&Self>, row: usize) {
        self.0.borrow_mut().push(('c', row, 1));
    }
    fn row_added(self: Pin<&Self>, row: usize, count: usize) {
        self.0.borrow_mut().push(('a', row, count));
    }
    fn row_removed(self: Pin<&Self>, row: usize, count: usize) {
        self.0.borrow_mut().push(('d', row, count));
    }
    fn reset(self: Pin<&Self>) {
        self.0.borrow_mut().push(('r', 0, 0));
    }
}

#[test]
fn five_thousand_people_rename_notifies_exactly_one_existing_row() {
    let c = controller(document(5000));
    let list = c.people();
    let model = list.model();
    let events = Rc::new(RefCell::new(Vec::new()));
    let observer = Box::pin(ModelChangeListenerContainer::new(Observer(events.clone())));
    model
        .model_tracker()
        .attach_peer(observer.as_ref().model_peer());
    let id = Uuid::from_u128(2510);
    c.select_person(id).unwrap();
    c.edit_person_name("AAA renamed");
    assert!(
        events.borrow().is_empty(),
        "keystrokes must not touch the list"
    );
    c.apply_person().unwrap();
    assert_eq!(model.row_count(), 5000);
    assert_eq!(list.row_for(id), Some(2500));
    assert_eq!(model.row_data(2500).unwrap().name, "AAA renamed");
    assert_eq!(&*events.borrow(), &[('c', 2500, 1)]);
}

#[test]
fn uuid_order_is_stable_across_rename_and_structural_notifications() {
    let mut doc = document(2);
    let list = PersonListModel::new(&doc);
    let events = Rc::new(RefCell::new(Vec::new()));
    let observer = Box::pin(ModelChangeListenerContainer::new(Observer(events.clone())));
    list.model()
        .model_tracker()
        .attach_peer(observer.as_ref().model_peer());
    let mut person = doc.persons[&Uuid::from_u128(10)].clone();
    person.id = Uuid::from_u128(1);
    list.upsert(&person);
    assert_eq!(list.row_for(Uuid::from_u128(11)), Some(2));
    list.remove(Uuid::from_u128(10));
    assert_eq!(list.row_for(Uuid::from_u128(11)), Some(1));
    assert_eq!(&*events.borrow(), &[('a', 0, 1), ('d', 1, 1)]);
    doc.persons.clear();
}

#[test]
fn historical_dates_round_trip_bce_julian_qualifiers_and_mixed_precision_range() {
    for qualifier in [
        DateQualifier::Exact,
        DateQualifier::About,
        DateQualifier::Before,
        DateQualifier::After,
        DateQualifier::Range,
    ] {
        let date = HistoricalDate::new(
            qualifier,
            DateValue::year(0),
            (qualifier == DateQualifier::Range).then_some(DateValue {
                year: 4,
                month: Some(2),
                day: Some(29),
            }),
            Calendar::Julian,
        )
        .unwrap();
        let vm = HistoricalDateVm::from_date(Some(date));
        assert_eq!(vm.year, "0", "astronomical zero is 1 BCE");
        assert_eq!(vm.to_date().unwrap(), Some(date));
    }
    assert_eq!(HistoricalDateVm::default().to_date().unwrap(), None);
    let mut vm = HistoricalDateVm::default();
    vm.kind = DateKind::Exact;
    for year in ["", "abc", "999999999999999999999"] {
        vm.year = year.into();
        assert!(vm.to_date().is_err());
    }
    vm.year = "1900".into();
    vm.month = "2".into();
    vm.day = "29".into();
    vm.calendar = Calendar::ProlepticGregorian;
    assert!(vm.to_date().is_err());
    vm.calendar = Calendar::Julian;
    assert!(vm.to_date().is_ok());
}

#[test]
fn dirty_selection_apply_discard_cancel_and_validation_failure_preserve_draft() {
    let c = controller(document(2));
    let a = Uuid::from_u128(10);
    let b = Uuid::from_u128(11);
    c.select_person(a).unwrap();
    c.edit_person_name("Unsaved");
    assert_eq!(c.select_person(b), Err(SelectionError::UnsavedEditor));
    c.resolve_selection(SelectionDecision::Cancel).unwrap();
    assert_eq!(c.selected_person(), Some(a));
    assert_eq!(c.editor().unwrap().name, "Unsaved");
    c.select_person(b).unwrap_err();
    c.edit_person(|e| e.photo_scale = "NaN".into());
    assert!(c.resolve_selection(SelectionDecision::Apply).is_err());
    assert_eq!(c.selected_person(), Some(a));
    assert_eq!(c.editor().unwrap().photo_scale, "NaN");
    assert!(c.last_people_error().is_some());
    c.edit_person(|e| e.photo_scale = "1".into());
    c.resolve_selection(SelectionDecision::Apply).unwrap();
    assert_eq!(c.selected_person(), Some(b));
    assert_eq!(c.people().model().row_data(0).unwrap().name, "Unsaved");
    c.edit_person_name("Discard me");
    c.select_person(a).unwrap_err();
    c.resolve_selection(SelectionDecision::Discard).unwrap();
    c.select_person(b).unwrap();
    assert_eq!(c.editor().unwrap().name, "Person 1");
}

#[test]
fn new_person_starts_with_screen_margin_after_pan_and_zoom() {
    use family_tree_creator::{domain::geometry::Point, presentation::canvas::Viewport};

    for (pan, zoom, expected) in [
        (Point { x: 0.0, y: 0.0 }, 1.0, Point { x: 100.0, y: 100.0 }),
        (
            Point { x: -300.0, y: 40.0 },
            0.5,
            Point { x: 800.0, y: 120.0 },
        ),
        (
            Point { x: 300.0, y: -40.0 },
            2.0,
            Point { x: -100.0, y: 70.0 },
        ),
    ] {
        let c = controller(document(0));
        c.set_canvas_viewport(Viewport {
            pan,
            zoom,
            ..c.canvas_viewport()
        });
        c.new_person().unwrap();
        let editor = c.editor().unwrap();
        assert!(!editor.is_dirty());
        assert_eq!(editor.position_x.parse::<f32>().unwrap(), expected.x);
        assert_eq!(editor.position_y.parse::<f32>().unwrap(), expected.y);

        c.edit_person_name("New person");
        let id = c.apply_person().unwrap();
        assert_eq!(c.editor().unwrap().to_draft().unwrap().position, expected);
        c.new_person().unwrap();
        c.select_person(id).unwrap();
        assert_eq!(c.editor().unwrap().to_draft().unwrap().position, expected);
    }
}

#[test]
fn add_delete_requires_confirmation_and_clears_editor_only_after_success() {
    let c = controller(document(1));
    c.new_person().unwrap();
    c.edit_person_name("New person");
    let id = c.apply_person().unwrap();
    assert_eq!(c.person_count(), 2);
    assert_eq!(c.selected_person(), Some(id));
    let impact = c.request_delete().unwrap();
    assert_eq!(
        (
            impact.parentages,
            impact.unions,
            impact.groups,
            impact.events,
            impact.photo
        ),
        (0, 0, 0, 0, false)
    );
    assert_eq!(c.person_count(), 2);
    c.cancel_delete();
    assert!(c.confirm_delete().is_err());
    assert_eq!(c.selected_person(), Some(id));
    c.request_delete().unwrap();
    c.confirm_delete().unwrap();
    assert_eq!(c.person_count(), 1);
    assert!(c.editor().is_none());
    assert_eq!(c.selected_person(), None);
}

#[test]
fn legacy_raw_dates_are_preserved_and_cannot_be_silently_replaced() {
    let mut doc = document(1);
    let id = Uuid::from_u128(10);
    doc.persons.get_mut(&id).unwrap().legacy_birth_date_raw = Some("spring long ago".into());
    let mut vm = PersonEditorVm::from_person(&doc.persons[&id]);
    vm.name = "Renamed".into();
    assert_eq!(
        vm.to_draft().unwrap().legacy_birth_date_raw.as_deref(),
        Some("spring long ago")
    );
    vm.birth.kind = DateKind::Exact;
    vm.birth.year = "2000".into();
    assert!(vm.to_draft().is_err());
}

#[test]
fn domain_failure_preserves_selection_and_draft() {
    let c = controller(document(1));
    let id = Uuid::from_u128(10);
    c.select_person(id).unwrap();
    c.edit_person(|e| e.photo_id = Uuid::from_u128(999).to_string());
    assert!(c.apply_person().is_err());
    assert_eq!(c.selected_person(), Some(id));
    assert!(c.editor().unwrap().is_dirty());
    assert_eq!(
        c.editor().unwrap().photo_id,
        Uuid::from_u128(999).to_string()
    );
    assert!(!c.is_dirty());
}

#[test]
fn window_callbacks_edit_apply_and_confirm_dirty_navigation_and_delete() {
    use family_tree_creator::presentation::MainWindow;
    let c = controller(document(2));
    let window = MainWindow::new().unwrap();
    c.bind(&window);
    window.invoke_person_selected(Uuid::from_u128(10).to_string().into());
    assert!(window.get_editor_visible());
    let mut form = window.get_person_form();
    form.name = "From form".into();
    window.invoke_person_edited(form);
    window.invoke_person_selected(Uuid::from_u128(11).to_string().into());
    assert!(window.get_selection_confirmation());
    window.invoke_selection_resolved(2);
    assert_eq!(c.selected_person(), Some(Uuid::from_u128(10)));
    window.invoke_person_applied();
    assert_eq!(c.people().model().row_data(0).unwrap().name, "From form");
    window.invoke_person_delete_requested();
    assert!(window.get_delete_confirmation());
    assert_eq!(c.person_count(), 2);
    window.invoke_person_delete_confirmed();
    assert_eq!(c.person_count(), 1);
    assert!(!window.get_editor_visible());

    // Keep all window assertions on this test's GUI thread. Changing the bundled
    // language must retranslate an existing error without applying again.
    window.invoke_person_selected(Uuid::from_u128(11).to_string().into());
    let mut form = window.get_person_form();
    form.photo_scale = "NaN".into();
    window.invoke_person_edited(form);
    window.invoke_person_applied();
    slint::select_bundled_translation("en").unwrap();
    assert_eq!(
        window.get_people_error(),
        "Photo scale: Enter a finite number greater than zero."
    );
    slint::select_bundled_translation("ja").unwrap();
    assert_eq!(
        window.get_people_error(),
        "写真の倍率: 0より大きい有限の数を入力してください。"
    );
    assert!(!window.get_people_error().contains("photo_scale"));
    assert!(!window.get_people_error().contains("Enter"));
    assert_eq!(c.editor().unwrap().photo_scale, "NaN");
    assert_eq!(c.selected_person(), Some(Uuid::from_u128(11)));

    window.invoke_person_discarded();
    let mut form = window.get_person_form();
    form.photo_id = Uuid::from_u128(999).to_string().into();
    window.invoke_person_edited(form);
    let before = c.editor().unwrap();
    window.invoke_person_applied();
    assert_eq!(
        window.get_people_error(),
        "写真: 写真メディアが見つかりません。写真を選び直してください。"
    );
    assert!(!window.get_people_error().contains("missing media"));
    assert!(
        !window
            .get_people_error()
            .contains(&Uuid::from_u128(999).to_string())
    );
    assert_eq!(c.editor().unwrap(), before);
    assert!(
        c.last_people_error()
            .unwrap()
            .to_string()
            .contains("missing media"),
        "technical diagnostic must remain available outside the UI"
    );
    slint::select_bundled_translation("en").unwrap();
    assert_eq!(
        window.get_people_error(),
        "Photo: The photo media is unavailable. Choose the photo again."
    );

    // Every finite error/field pair renders from the same translated bindings;
    // diagnostic text, even when supplied by an unknown failure, cannot leak.
    use family_tree_creator::{
        application::SessionError,
        presentation::{FieldError, PeopleError, PersonErrorCode as Code, PersonField as Field},
    };
    for (field, code, label) in [
        (Field::Date, Code::InvalidChoice, "日付"),
        (Field::Birth, Code::InvalidDate, "生年月日"),
        (Field::Death, Code::LegacyDateReadOnly, "没年月日"),
        (Field::Gender, Code::InvalidChoice, "性別"),
        (Field::DisplayMode, Code::InvalidChoice, "表示モード"),
        (Field::Photo, Code::InvalidPhotoId, "写真"),
        (Field::PhotoScale, Code::PositiveNumber, "写真の倍率"),
        (Field::ParentEdgeBend, Code::BendRange, "親子線の折れ位置"),
        (Field::PositionX, Code::FiniteNumber, "X座標"),
        (Field::PositionY, Code::FiniteNumber, "Y座標"),
    ] {
        let error = PeopleError::Validation(vec![FieldError {
            field,
            code,
            detail: "PRIVATE diagnostic photo_scale".into(),
        }]);
        window
            .set_people_issues(Rc::new(slint::VecModel::from(error.presentation_issues())).into());
        slint::select_bundled_translation("en").unwrap();
        let english = window.get_people_error();
        slint::select_bundled_translation("ja").unwrap();
        let japanese = window.get_people_error();
        assert!(japanese.starts_with(label), "{japanese}");
        assert_ne!(english, japanese);
        assert!(!english.contains("PRIVATE"));
        assert!(!japanese.contains("PRIVATE"));
        assert!(!japanese.contains("photo_scale"));
        assert!(!japanese.contains("Enter"));
    }
    let unknown = PeopleError::Command(SessionError::MissingPath);
    window.set_people_issues(Rc::new(slint::VecModel::from(unknown.presentation_issues())).into());
    assert_eq!(
        window.get_people_error(),
        "人物の変更を完了できませんでした。もう一度お試しください。"
    );
    slint::select_bundled_translation("en").unwrap();
    assert_eq!(
        window.get_people_error(),
        "The person changes could not be completed. Try again."
    );
    photo_import_callback_preserves_existing_photo_on_cancel_or_read_failure(&window);
    imported_photo_round_trips_with_person_and_undo_removes_both(&window);
}

#[test]
fn delete_impact_counts_link_removal_without_deleting_shared_entities() {
    use family_tree_creator::domain::{
        EventDraft, EventLineDirection, MediaDraft, ParentageKind, UnionDraft, VisualGroupDraft,
    };
    let mut doc = document(2);
    let a = Uuid::from_u128(10);
    let b = Uuid::from_u128(11);
    doc.apply(DomainCommand::AddParentage {
        parent: a,
        child: b,
        kind: ParentageKind::Biological,
        note: String::new(),
        union: None,
    })
    .unwrap();
    let union = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("Family")))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddUnionParticipant { union, person: a })
        .unwrap();
    let group = doc
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Group",
        )))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddVisualGroupMember { group, person: a })
        .unwrap();
    let event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("Event")))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddEventParticipation {
        event,
        person: a,
        direction: EventLineDirection::Line,
        note: String::new(),
    })
    .unwrap();
    let media = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "test",
            "image/png",
            vec![1, 2],
        )))
        .unwrap()
        .created[0];
    doc.persons.get_mut(&a).unwrap().photo_id = Some(media);
    let c = controller(doc);
    c.select_person(a).unwrap();
    let impact = c.request_delete().unwrap();
    assert_eq!(
        (
            impact.parentages,
            impact.unions,
            impact.groups,
            impact.events,
            impact.photo
        ),
        (1, 1, 1, 1, true)
    );
}

#[test]
fn malformed_explicit_unknown_is_rejected_instead_of_returned_as_a_valid_date() {
    use family_tree_creator::domain::date::DatePrecision;
    let malformed = HistoricalDate {
        qualifier: DateQualifier::Range,
        precision: DatePrecision::Year,
        start: None,
        end: None,
        calendar: Calendar::Julian,
    };
    assert!(
        HistoricalDateVm::from_date(Some(malformed))
            .to_date()
            .is_err()
    );
}

#[test]
fn person_editor_round_trips_every_field_and_rejects_nonfinite_or_out_of_range_floats() {
    use family_tree_creator::domain::{Gender, LegacyDisplayMode};
    let mut doc = document(1);
    let id = Uuid::from_u128(10);
    let person = doc.persons.get_mut(&id).unwrap();
    person.gender = Gender::NonBinary;
    person.birth = Some(HistoricalDate::exact(
        DateValue::year_month(-27, 3).unwrap(),
    ));
    person.death = Some(HistoricalDate::exact(DateValue::year(100)));
    person.deceased = true;
    person.memo = "memo\nsecond line".into();
    person.photo_id = Some(Uuid::from_u128(900));
    person.legacy_display_mode = LegacyDisplayMode::NameAndPhoto;
    person.legacy_photo_scale = 1.25;
    person.legacy_parent_edge_bend_percent = 75.0;
    person.position.x = -100.5;
    person.position.y = 2048.0;
    let vm = PersonEditorVm::from_person(person);
    assert!(!vm.is_dirty());
    let draft = vm.to_draft().unwrap();
    assert_eq!(draft.gender, Gender::NonBinary);
    assert_eq!(draft.birth.unwrap().start.unwrap().year, -27);
    assert_eq!(draft.death.unwrap().start.unwrap().year, 100);
    assert!(draft.deceased);
    assert_eq!(draft.memo, "memo\nsecond line");
    assert_eq!(draft.photo_id, Some(Uuid::from_u128(900)));
    assert_eq!(draft.legacy_display_mode, LegacyDisplayMode::NameAndPhoto);
    assert_eq!(
        (
            draft.legacy_photo_scale,
            draft.legacy_parent_edge_bend_percent
        ),
        (1.25, 75.0)
    );
    assert_eq!((draft.position.x, draft.position.y), (-100.5, 2048.0));
    for value in ["NaN", "inf", "-inf", "1e99", "garbage"] {
        let mut invalid = vm.clone();
        invalid.position_x = value.into();
        assert!(
            invalid
                .to_draft()
                .unwrap_err()
                .iter()
                .any(|error| error.field
                    == family_tree_creator::presentation::PersonField::PositionX)
        );
    }
    for value in ["0", "-1", "NaN"] {
        let mut invalid = vm.clone();
        invalid.photo_scale = value.into();
        assert!(invalid.to_draft().is_err());
    }
    for value in ["-1", "101", "NaN"] {
        let mut invalid = vm.clone();
        invalid.parent_edge_bend = value.into();
        assert!(invalid.to_draft().is_err());
    }
}

#[test]
fn positive_photo_scale_accepts_subnormal_f32_and_rejects_nonpositive_or_nonfinite_values() {
    let mut vm = PersonEditorVm::new_person();
    for value in [f32::from_bits(1), f32::MIN_POSITIVE / 2.0, 1.0, f32::MAX] {
        vm.photo_scale = value.to_string();
        assert_eq!(vm.to_draft().unwrap().legacy_photo_scale, value);
    }
    for value in ["0", "-0", "-1", "NaN", "inf", "-inf", "1e99"] {
        vm.photo_scale = value.into();
        assert!(vm.to_draft().is_err(), "must reject {value}");
    }
}

#[test]
fn domain_error_projection_uses_finite_codes_and_never_diagnostic_labels() {
    use family_tree_creator::{
        application::SessionError,
        domain::DomainError,
        presentation::{PeopleError, PersonErrorCode as Code, PersonField as Field},
    };
    let id = Uuid::from_u128(10);
    for (error, field, code) in [
        (
            DomainError::InvalidDate {
                field: "person.birth",
                detail: "private detail",
            },
            Field::Birth,
            Code::InvalidDate,
        ),
        (
            DomainError::InvalidDate {
                field: "person.death",
                detail: "private detail",
            },
            Field::Death,
            Code::InvalidDate,
        ),
        (
            DomainError::InvalidDate {
                field: "private future field",
                detail: "private detail",
            },
            Field::Date,
            Code::InvalidDate,
        ),
        (
            DomainError::MissingEntity {
                entity: "person",
                id,
            },
            Field::None,
            Code::MissingPerson,
        ),
        (
            DomainError::MissingEntity {
                entity: "media",
                id,
            },
            Field::Photo,
            Code::MissingMedia,
        ),
        (
            DomainError::MissingEntity {
                entity: "private future entity",
                id,
            },
            Field::None,
            Code::MissingRelatedRecord,
        ),
        (
            DomainError::DuplicateRelation {
                relation: "private detail",
            },
            Field::None,
            Code::DuplicateRelation,
        ),
        (
            DomainError::SelfParentage { person: id },
            Field::None,
            Code::SelfParentage,
        ),
        (
            DomainError::AncestryCycle {
                parent: id,
                child: id,
                path: vec![id],
            },
            Field::None,
            Code::AncestryCycle,
        ),
    ] {
        let projected = PeopleError::Command(SessionError::Domain(error)).presentation_issues();
        assert_eq!(projected.len(), 1);
        assert_eq!(projected[0].field, field);
        assert_eq!(projected[0].code, code);
    }
    assert_eq!(
        PeopleError::NoEditor.presentation_issues()[0].code,
        Code::NoEditor
    );
    assert_eq!(
        PeopleError::DeleteNotConfirmed.presentation_issues()[0].code,
        Code::DeleteNotConfirmed
    );
    assert_eq!(
        PeopleError::MissingPerson.presentation_issues()[0].code,
        Code::MissingPerson
    );
    assert_eq!(
        PeopleError::Validation(vec![]).presentation_issues()[0].code,
        Code::Unknown
    );
}
