use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::*,
    presentation::{
        AppController, ContentErrorCode, DateKind, EventEditorVm, RgbEditorVm, Section,
        SelectionDecision,
    },
};
use std::path::Path;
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
fn fixture() -> (AppController<Repository>, Vec<PersonId>) {
    let mut doc = TreeDocument::default();
    let ids = ["Zulu", "Alpha", "Alpha"].map(|n| {
        doc.apply(DomainCommand::AddPerson(PersonDraft::named(n)))
            .unwrap()
            .created[0]
    });
    (
        AppController::new(DocumentSession::open(Repository(doc), "test").unwrap()),
        ids.to_vec(),
    )
}
#[test]
fn rgb_exact_and_invalid_drafts_retained() {
    for n in 0..=255 {
        let rgb = RgbColor {
            red: n,
            green: 255 - n,
            blue: n,
        };
        let vm = RgbEditorVm::from_rgb(rgb);
        assert_eq!(vm.to_rgb().unwrap(), rgb);
        assert_eq!(vm.color().unwrap().alpha(), 255);
        assert_eq!(vm.color().unwrap().red(), n);
        assert_eq!(vm.color().unwrap().green(), 255 - n);
        assert_eq!(vm.color().unwrap().blue(), n);
    }
    let (c, _) = fixture();
    c.new_group().unwrap();
    c.edit_group(|e| {
        e.name = "Draft".into();
        e.has_color = true;
        e.rgb.red = "256".into();
    });
    let draft = c.group_editor();
    assert_eq!(
        c.apply_group().unwrap_err().code,
        ContentErrorCode::InvalidColor
    );
    assert_eq!(draft, c.group_editor());
    assert!(!c.is_dirty());
    for invalid in ["-1", "1.2", "", "nan", "#fff"] {
        let mut rgb = RgbEditorVm::from_rgb(RgbColor {
            red: 0,
            green: 0,
            blue: 0,
        });
        rgb.red = invalid.into();
        assert!(rgb.to_rgb().is_err());
    }
}
#[test]
fn groups_membership_and_deletion_identity() {
    let (c, ids) = fixture();
    c.new_group().unwrap();
    c.edit_group(|e| e.name = "A".into());
    let a = c.apply_group().unwrap();
    c.new_group().unwrap();
    let b = c.apply_group().unwrap();
    c.add_group_member(a, ids[0]).unwrap();
    c.add_group_member(b, ids[0]).unwrap();
    assert_eq!(c.relationship_document().visual_group_members.len(), 2);
    assert_eq!(
        c.add_group_member(a, ids[0]).unwrap_err().code,
        ContentErrorCode::Duplicate
    );
    c.edit_group(|e| e.name = "dirty B".into());
    let draft = c.group_editor();
    c.delete_group(a).unwrap();
    assert_eq!(c.group_editor(), draft);
    assert_eq!(c.selected_group(), Some(b));
    assert!(c.delete_group(a).is_err());
    assert_eq!(c.group_editor(), draft);
    c.delete_group(b).unwrap();
    assert!(c.group_editor().is_none());
    assert_eq!(c.selected_group(), None);
}
#[test]
fn event_dates_and_legacy_preserved() {
    use date::{Calendar, DateQualifier, DateValue, HistoricalDate};
    for date in [
        None,
        Some(HistoricalDate {
            qualifier: DateQualifier::Exact,
            precision: date::DatePrecision::Year,
            start: None,
            end: None,
            calendar: Calendar::Julian,
        }),
        Some(HistoricalDate::exact(DateValue::year(-44))),
        Some(HistoricalDate::exact(DateValue {
            year: 0,
            month: Some(2),
            day: None,
        })),
        Some(
            HistoricalDate::new(
                DateQualifier::Range,
                DateValue::year(-50),
                Some(DateValue::year(-40)),
                Calendar::Julian,
            )
            .unwrap(),
        ),
    ] {
        let mut draft = EventDraft::named("event");
        draft.occurred = date;
        let vm = EventEditorVm::from_event(&Event {
            id: uuid::Uuid::new_v4(),
            name: draft.name.clone(),
            occurred: date,
            legacy_date_raw: None,
            description: "note".into(),
            position: geometry::Point { x: 2.0, y: -3.0 },
            color: draft.color,
        });
        assert_eq!(vm.to_draft().unwrap().occurred, date);
        assert_eq!(vm.to_draft().unwrap().position.y, -3.0);
    }
    let event = Event {
        id: uuid::Uuid::new_v4(),
        name: "legacy".into(),
        occurred: None,
        legacy_date_raw: Some("spring?".into()),
        description: "".into(),
        position: Default::default(),
        color: EventDraft::named("").color,
    };
    let mut vm = EventEditorVm::from_event(&event);
    vm.name = "edited".into();
    assert_eq!(
        vm.to_draft().unwrap().legacy_date_raw.as_deref(),
        Some("spring?")
    );
    vm.occurred.kind = DateKind::Exact;
    vm.occurred.year = "12".into();
    assert_eq!(
        vm.to_draft().unwrap_err().code,
        ContentErrorCode::LegacyDate
    );
}
#[test]
fn participation_direction_update_duplicate_and_deletion() {
    let (c, ids) = fixture();
    c.new_event().unwrap();
    let event = c.apply_event().unwrap();
    for (i, direction) in [
        EventLineDirection::ArrowToEvent,
        EventLineDirection::ArrowToPerson,
        EventLineDirection::Line,
    ]
    .into_iter()
    .enumerate()
    {
        c.add_event_participation(event, ids[i], direction, "note".into())
            .unwrap();
        assert_eq!(
            c.relationship_document().event_participations[&EventParticipationKey {
                event,
                person: ids[i]
            }]
                .direction,
            direction
        );
        assert_eq!(
            c.add_event_participation(event, ids[i], EventLineDirection::Line, "different".into())
                .unwrap_err()
                .code,
            ContentErrorCode::Duplicate
        );
    }
    c.update_event_participation(
        event,
        ids[0],
        EventLineDirection::ArrowToPerson,
        "updated".into(),
    )
    .unwrap();
    assert_eq!(
        c.relationship_document().event_participations[&EventParticipationKey {
            event,
            person: ids[0]
        }]
            .note,
        "updated"
    );
    c.remove_event_participation(event, ids[1]).unwrap();
    assert_eq!(c.relationship_document().event_participations.len(), 2);
    c.new_event().unwrap();
    let other = c.apply_event().unwrap();
    c.edit_event(|e| e.name = "draft".into());
    let draft = c.event_editor();
    c.delete_event(event).unwrap();
    assert_eq!(c.event_editor(), draft);
    assert_eq!(c.selected_event(), Some(other));
    c.delete_event(other).unwrap();
    assert!(c.event_editor().is_none());
}
#[test]
fn dirty_navigation_apply_discard_cancel_and_validation() {
    let (c, _) = fixture();
    c.select_navigation_index(2);
    c.new_group().unwrap();
    c.edit_group(|e| e.name = "draft".into());
    assert!(!c.select_navigation_index(3));
    assert_eq!(c.active_section(), Section::Groups);
    c.resolve_content_selection(SelectionDecision::Cancel)
        .unwrap();
    assert_eq!(c.active_section(), Section::Groups);
    assert!(!c.select_navigation_index(3));
    c.resolve_content_selection(SelectionDecision::Apply)
        .unwrap();
    assert_eq!(c.active_section(), Section::Events);
    assert_eq!(c.relationship_document().visual_groups.len(), 1);
    c.new_event().unwrap();
    c.edit_event(|e| e.position_x = "invalid".into());
    assert!(!c.select_navigation_index(0));
    assert!(
        c.resolve_content_selection(SelectionDecision::Apply)
            .is_err()
    );
    assert_eq!(c.active_section(), Section::Events);
    c.resolve_content_selection(SelectionDecision::Discard)
        .unwrap();
    assert_eq!(c.active_section(), Section::People);
}

#[test]
fn callbacks_targeted_notifications_localization_and_cross_section_guards() {
    use family_tree_creator::presentation::{ContentUi, MainWindow, ParentageForm, RelationshipUi};
    use i_slint_core::model::{ModelChangeListener, ModelChangeListenerContainer};
    use slint::{ComponentHandle, Model};
    use std::{cell::RefCell, pin::Pin, rc::Rc};
    register_group_and_connection_from_people_picker();
    struct Observer(Rc<RefCell<Vec<(char, usize, usize)>>>);
    impl ModelChangeListener for Observer {
        fn row_changed(self: Pin<&Self>, i: usize) {
            self.0.borrow_mut().push(('c', i, 1));
        }
        fn row_added(self: Pin<&Self>, i: usize, n: usize) {
            self.0.borrow_mut().push(('a', i, n));
        }
        fn row_removed(self: Pin<&Self>, i: usize, n: usize) {
            self.0.borrow_mut().push(('d', i, n));
        }
        fn reset(self: Pin<&Self>) {
            self.0.borrow_mut().push(('r', 0, 0));
        }
    }
    let (c, ids) = fixture();
    let window = MainWindow::new().unwrap();
    c.bind(&window);
    let ui = window.global::<ContentUi>();
    window.invoke_navigation_selected(2);
    ui.invoke_group_new();
    let mut form = ui.get_group_form();
    form.name = "Group".into();
    form.has_color = true;
    form.red = "255".into();
    form.green = "0".into();
    form.blue = "128".into();
    ui.set_group_form(form.clone());
    ui.invoke_group_edited(form);
    ui.invoke_group_apply();
    let group = c.selected_group().unwrap();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observer = Box::pin(ModelChangeListenerContainer::new(Observer(changes.clone())));
    ui.get_members()
        .model_tracker()
        .attach_peer(observer.as_ref().model_peer());
    ui.invoke_member_add(ids[0].to_string().into());
    ui.invoke_member_add(ids[1].to_string().into());
    assert_eq!(&*changes.borrow(), &[('a', 0, 1), ('a', 0, 1)]);
    changes.borrow_mut().clear();
    assert!(
        !ui.get_group_targets()
            .iter()
            .any(|p| p.id == ids[0].to_string())
    );
    ui.invoke_member_add(ids[0].to_string().into());
    assert_eq!(ui.get_error(), ContentErrorCode::Duplicate);
    assert!(changes.borrow().is_empty());
    let group_changes = Rc::new(RefCell::new(Vec::new()));
    let group_observer = Box::pin(ModelChangeListenerContainer::new(Observer(
        group_changes.clone(),
    )));
    ui.get_groups()
        .model_tracker()
        .attach_peer(group_observer.as_ref().model_peer());
    let mut form = ui.get_group_form();
    form.name = "Draft".into();
    ui.set_group_form(form.clone());
    ui.invoke_group_edited(form.clone());
    assert!(changes.borrow().is_empty());
    assert!(group_changes.borrow().is_empty());
    window.invoke_navigation_selected(3);
    assert_eq!(window.get_selected_section(), 2);
    assert!(ui.get_confirmation());
    ui.invoke_selection_resolved(2);
    assert_eq!(ui.get_group_form(), form);
    ui.invoke_group_apply();
    assert_eq!(&*group_changes.borrow(), &[('c', 0, 1)]);
    ui.invoke_member_remove(ids[1].to_string().into());
    assert_eq!(&*changes.borrow(), &[('d', 0, 1)]);
    window.invoke_navigation_selected(3);
    let event_changes = Rc::new(RefCell::new(Vec::new()));
    let event_observer = Box::pin(ModelChangeListenerContainer::new(Observer(
        event_changes.clone(),
    )));
    ui.get_events()
        .model_tracker()
        .attach_peer(event_observer.as_ref().model_peer());
    ui.invoke_event_new();
    let mut form = ui.get_event_form();
    form.name = "Event".into();
    form.description = "Description".into();
    form.position_x = "3.5".into();
    form.position_y = "-2".into();
    form.occurred.kind = 1;
    form.occurred.calendar = 2;
    form.occurred.year = "-44".into();
    form.occurred.month = "3".into();
    form.occurred.day = "15".into();
    ui.set_event_form(form.clone());
    ui.invoke_event_edited(form);
    assert!(event_changes.borrow().is_empty());
    ui.invoke_event_apply();
    assert_eq!(&*event_changes.borrow(), &[('a', 0, 1)]);
    event_changes.borrow_mut().clear();
    let event = c.selected_event().unwrap();
    let stored = &c.relationship_document().events[&event];
    assert_eq!(stored.position.x, 3.5);
    assert_eq!(stored.occurred.unwrap().start.unwrap().year, -44);
    assert_eq!(stored.description, "Description");
    let mut renamed = ui.get_event_form();
    renamed.name = "Renamed event".into();
    ui.set_event_form(renamed.clone());
    ui.invoke_event_edited(renamed);
    assert!(event_changes.borrow().is_empty());
    ui.invoke_event_apply();
    assert_eq!(&*event_changes.borrow(), &[('c', 0, 1)]);
    event_changes.borrow_mut().clear();
    let mut malformed = ui.get_event_form();
    malformed.occurred.kind = 99;
    ui.set_event_form(malformed.clone());
    ui.invoke_event_edited(malformed.clone());
    let before = c.relationship_document();
    ui.invoke_event_apply();
    assert_eq!(ui.get_error(), ContentErrorCode::InvalidDate);
    assert_eq!(ui.get_event_form(), malformed);
    assert_eq!(c.relationship_document(), before);
    ui.invoke_event_discard();
    let participant_changes = Rc::new(RefCell::new(Vec::new()));
    let participant_observer = Box::pin(ModelChangeListenerContainer::new(Observer(
        participant_changes.clone(),
    )));
    ui.get_participations()
        .model_tracker()
        .attach_peer(participant_observer.as_ref().model_peer());
    ui.invoke_participation_add(ids[0].to_string().into());
    ui.invoke_participation_add(ids[1].to_string().into());
    assert_eq!(&*participant_changes.borrow(), &[('a', 0, 1), ('a', 0, 1)]);
    participant_changes.borrow_mut().clear();
    ui.invoke_participation_update(ids[0].to_string().into(), 0, "memo".into());
    assert_eq!(&*participant_changes.borrow(), &[('c', 1, 1)]);
    participant_changes.borrow_mut().clear();
    assert_eq!(
        c.relationship_document().event_participations[&EventParticipationKey {
            event,
            person: ids[0]
        }]
            .direction,
        EventLineDirection::ArrowToEvent
    );
    ui.invoke_participation_update(ids[0].to_string().into(), 1, "revised".into());
    assert_eq!(
        c.relationship_document().event_participations[&EventParticipationKey {
            event,
            person: ids[0]
        }]
            .direction,
        EventLineDirection::ArrowToPerson
    );
    ui.invoke_participation_update(ids[0].to_string().into(), 9, "bad".into());
    assert_eq!(ui.get_error(), ContentErrorCode::InvalidChoice);
    assert_eq!(
        c.relationship_document().event_participations[&EventParticipationKey {
            event,
            person: ids[0]
        }]
            .note,
        "revised"
    );
    participant_changes.borrow_mut().clear();
    ui.invoke_participation_remove(ids[1].to_string().into());
    assert_eq!(&*participant_changes.borrow(), &[('d', 0, 1)]);
    let mut form = ui.get_event_form();
    form.red = "256".into();
    ui.set_event_form(form.clone());
    ui.invoke_event_edited(form.clone());
    let before = c.relationship_document();
    ui.invoke_event_apply();
    assert_eq!(ui.get_error(), ContentErrorCode::InvalidColor);
    assert_eq!(ui.get_event_form(), form);
    assert_eq!(c.relationship_document(), before);
    for code in [
        ContentErrorCode::Missing,
        ContentErrorCode::Duplicate,
        ContentErrorCode::InvalidColor,
        ContentErrorCode::InvalidDate,
        ContentErrorCode::LegacyDate,
        ContentErrorCode::InvalidPosition,
        ContentErrorCode::InvalidChoice,
        ContentErrorCode::Unsaved,
        ContentErrorCode::RelationshipPending,
        ContentErrorCode::Command,
    ] {
        ui.set_error(code);
        slint::select_bundled_translation("en").unwrap();
        let en = ui.get_error_message();
        slint::select_bundled_translation("ja").unwrap();
        assert_ne!(en, ui.get_error_message(), "{code:?}");
    }
    slint::select_bundled_translation("en").unwrap();
    ui.invoke_event_discard();
    ui.invoke_event_delete(event.to_string().into());
    assert_eq!(&*event_changes.borrow(), &[('d', 0, 1)]);
    assert!(!ui.get_event_visible());
    assert_eq!(ui.get_participations().row_count(), 0);
    window.invoke_navigation_selected(0);
    c.select_person(ids[0]).unwrap();
    c.edit_person_name("draft person");
    window.invoke_navigation_selected(2);
    assert_eq!(window.get_selected_section(), 0);
    ui.invoke_selection_resolved(0);
    assert_eq!(window.get_selected_section(), 2);
    assert_eq!(
        c.relationship_document().persons[&ids[0]].name,
        "draft person"
    );
    window.invoke_navigation_selected(0);
    let relationships = window.global::<RelationshipUi>();
    relationships.invoke_parentage_new(1);
    relationships.set_parentage_form(ParentageForm {
        direction: 1,
        target_id: ids[1].to_string().into(),
        kind: 1,
        note: "relationship draft".into(),
        ..Default::default()
    });
    relationships.invoke_draft_edited();
    window.invoke_navigation_selected(2);
    assert_eq!(window.get_selected_section(), 0);
    ui.invoke_selection_resolved(2);
    assert!(relationships.get_parentage_editing());
    window.invoke_navigation_selected(2);
    ui.invoke_selection_resolved(0);
    assert_eq!(
        window.get_selected_section(),
        2,
        "Apply must save a valid relationship draft before navigation"
    );
    assert_eq!(
        c.relationship_document()
            .parentages
            .values()
            .next()
            .unwrap()
            .note,
        "relationship draft"
    );
    ui.invoke_group_delete(group.to_string().into());
    assert!(!ui.get_group_visible());
    window.invoke_navigation_selected(3);
    ui.invoke_event_new();
    let mut draft = ui.get_event_form();
    draft.name = "discard before adding person".into();
    ui.set_event_form(draft.clone());
    ui.invoke_event_edited(draft);
    window.invoke_person_new();
    assert_eq!(window.get_selected_section(), 3);
    ui.invoke_selection_resolved(1);
    assert_eq!(window.get_selected_section(), 0);
    assert_eq!(
        c.selected_person(),
        None,
        "resume the Add person action after resolving the draft"
    );
    assert!(window.get_editor_visible());
    failed_person_apply_during_navigation_exposes_issues_and_preserves_destination(&window);
}

fn register_group_and_connection_from_people_picker() {
    use family_tree_creator::presentation::{
        ContentUi, HistoryAction, MainWindow, PersonPickerKind,
    };
    use slint::{ComponentHandle, Model};

    let (controller, ids) = fixture();
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    let ui = window.global::<ContentUi>();
    let row = |id: PersonId| {
        ui.get_picker_people()
            .iter()
            .position(|person| person.id == id.to_string())
            .unwrap() as i32
    };

    ui.invoke_group_new();
    let mut group = ui.get_group_form();
    group.name = "Family".into();
    ui.set_group_form(group.clone());
    ui.invoke_group_edited(group.clone());
    ui.invoke_picker_open(PersonPickerKind::Group);
    assert!(window.get_modal_active());
    ui.invoke_picker_changed(row(ids[0]), true, 2);
    ui.invoke_picker_resolved(false);
    assert_eq!(ui.get_group_form(), group);
    assert!(controller.relationship_document().visual_groups.is_empty());

    let mut invalid = group.clone();
    invalid.has_color = true;
    invalid.red = "256".into();
    ui.set_group_form(invalid.clone());
    ui.invoke_group_edited(invalid);
    ui.invoke_picker_open(PersonPickerKind::Group);
    ui.invoke_picker_changed(row(ids[0]), true, 2);
    ui.invoke_picker_resolved(true);
    assert!(window.get_modal_active());
    assert_eq!(ui.get_error(), ContentErrorCode::InvalidColor);
    assert!(!controller.is_dirty());
    ui.invoke_picker_resolved(false);
    ui.set_group_form(group.clone());
    ui.invoke_group_edited(group);

    ui.invoke_picker_open(PersonPickerKind::Group);
    assert!(ui.get_picker_people().iter().all(|person| !person.included));
    ui.invoke_picker_changed(row(ids[0]), true, 2);
    ui.invoke_picker_changed(row(ids[1]), true, 2);
    ui.invoke_picker_resolved(true);
    assert!(!window.get_modal_active());
    let created = controller.selected_group().unwrap();
    assert_eq!(
        controller.relationship_document().visual_groups[&created].name,
        "Family"
    );
    assert_eq!(ui.get_members().row_count(), 2);
    controller.request_history(HistoryAction::Undo).unwrap();
    assert!(controller.relationship_document().visual_groups.is_empty());
    assert!(
        controller
            .relationship_document()
            .visual_group_members
            .is_empty()
    );

    ui.invoke_event_new();
    let mut event = ui.get_event_form();
    event.name = "Research collaboration".into();
    ui.set_event_form(event.clone());
    ui.invoke_event_edited(event);
    ui.invoke_picker_open(PersonPickerKind::Event);
    ui.invoke_picker_changed(row(ids[0]), true, 0);
    ui.invoke_picker_changed(row(ids[1]), true, 1);
    ui.invoke_picker_resolved(true);
    let event = controller.selected_event().unwrap();
    controller
        .update_event_participation(
            event,
            ids[0],
            EventLineDirection::ArrowToEvent,
            "source".into(),
        )
        .unwrap();
    ui.invoke_picker_open(PersonPickerKind::Event);
    assert!(
        ui.get_picker_people()
            .row_data(row(ids[0]) as usize)
            .unwrap()
            .included
    );
    ui.invoke_picker_changed(row(ids[0]), true, 2);
    ui.invoke_picker_changed(row(ids[1]), false, 1);
    ui.invoke_picker_changed(row(ids[2]), true, 1);
    ui.invoke_picker_resolved(true);
    let document = controller.relationship_document();
    let links = &document.event_participations;
    assert_eq!(links.len(), 2);
    assert_eq!(
        links[&EventParticipationKey {
            event,
            person: ids[0]
        }]
            .direction,
        EventLineDirection::Line
    );
    assert_eq!(
        links[&EventParticipationKey {
            event,
            person: ids[0]
        }]
            .note,
        "source"
    );
    assert_eq!(
        links[&EventParticipationKey {
            event,
            person: ids[2]
        }]
            .direction,
        EventLineDirection::ArrowToPerson
    );
}

fn failed_person_apply_during_navigation_exposes_issues_and_preserves_destination(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::{ContentUi, PersonErrorCode, PersonField, PersonIssue};
    use slint::{ComponentHandle, Model};
    for destination in [2, 3] {
        let (c, ids) = fixture();
        c.bind(window);
        window.invoke_person_selected(ids[0].to_string().into());
        let original = c.relationship_document();
        let mut draft = window.get_person_form();
        let (issue, english, japanese) = if destination == 2 {
            draft.position_x = "not a position".into();
            (
                PersonIssue {
                    field: PersonField::PositionX,
                    code: PersonErrorCode::FiniteNumber,
                },
                "Position X: Enter a finite number.",
                "X座標: 有限の数を入力してください。",
            )
        } else {
            draft.birth.kind = 1;
            draft.birth.year = "2000".into();
            draft.birth.month = "2".into();
            draft.birth.day = "30".into();
            (
                PersonIssue {
                    field: PersonField::Birth,
                    code: PersonErrorCode::InvalidDate,
                },
                "Birth: Enter a valid date or ordered date range for the selected calendar.",
                "生年月日: 選択した暦で有効な日付、または前後関係が正しい日付範囲を入力してください。",
            )
        };
        window.set_person_form(draft.clone());
        window.invoke_person_edited(draft.clone());
        let editor = c.editor();
        let ui = window.global::<ContentUi>();
        window.invoke_navigation_selected(destination);
        ui.invoke_selection_resolved(0);
        assert_eq!(window.get_selected_section(), 0);
        assert_eq!(c.active_section(), Section::People);
        assert_eq!(c.selected_person(), Some(ids[0]));
        assert_eq!(window.get_person_form(), draft);
        assert_eq!(c.editor(), editor);
        assert_eq!(c.relationship_document(), original);
        assert!(
            ui.get_confirmation(),
            "failed Apply must retain the pending destination"
        );
        assert_eq!(window.get_people_issues().row_count(), 1);
        assert_eq!(window.get_people_issues().row_data(0), Some(issue));
        slint::select_bundled_translation("en").unwrap();
        assert_eq!(window.get_people_error(), english);
        assert_eq!(ui.get_error(), ContentErrorCode::Command);
        assert_eq!(
            ui.get_error_message(),
            "The changes could not be completed. Review the fields."
        );
        assert!(
            c.last_content_error()
                .unwrap()
                .detail
                .contains("person validation failed")
        );
        slint::select_bundled_translation("ja").unwrap();
        assert_eq!(window.get_people_error(), japanese);
        assert_ne!(
            ui.get_error_message(),
            "The changes could not be completed. Review the fields."
        );
        slint::select_bundled_translation("en").unwrap();

        // Cancel removes only the deferred action, preserving the failed draft and its issues.
        ui.invoke_selection_resolved(2);
        assert!(!ui.get_confirmation());
        assert_eq!(window.get_selected_section(), 0);
        assert_eq!(window.get_person_form(), draft);
        assert_eq!(window.get_people_error(), english);
        window.invoke_navigation_selected(destination);
        ui.invoke_selection_resolved(0);
        assert!(ui.get_confirmation());
        let mut corrected = draft;
        if destination == 2 {
            corrected.position_x = "42.5".into();
        } else {
            corrected.birth.day = "29".into();
        }
        window.set_person_form(corrected.clone());
        window.invoke_person_edited(corrected);
        ui.invoke_selection_resolved(0);
        assert_eq!(
            window.get_selected_section(),
            destination,
            "correct-and-retry must resume the retained destination"
        );
        assert_eq!(c.selected_person(), Some(ids[0]));
        assert!(!ui.get_confirmation());
        assert_eq!(ui.get_error(), ContentErrorCode::None);
        assert_eq!(window.get_people_issues().row_count(), 0);
        if destination == 2 {
            assert_eq!(c.relationship_document().persons[&ids[0]].position.x, 42.5);
        } else {
            assert_eq!(
                c.relationship_document().persons[&ids[0]]
                    .birth
                    .unwrap()
                    .start
                    .unwrap()
                    .day,
                Some(29)
            );
        }
    }
}

#[test]
fn event_dirty_selection_and_all_date_qualifiers_retained() {
    let (c, _) = fixture();
    c.new_event().unwrap();
    let first = c.apply_event().unwrap();
    c.new_event().unwrap();
    let second = c.apply_event().unwrap();
    c.edit_event(|e| {
        e.name = "second draft".into();
        e.occurred.kind = DateKind::Exact;
        e.occurred.year = "-44".into();
        e.occurred.month = "2".into();
        e.occurred.day = "30".into();
    });
    let draft = c.event_editor();
    assert!(c.select_event(first).is_err());
    assert!(
        c.resolve_content_selection(SelectionDecision::Apply)
            .is_err()
    );
    assert_eq!(c.event_editor(), draft);
    assert_eq!(c.selected_event(), Some(second));
    c.resolve_content_selection(SelectionDecision::Cancel)
        .unwrap();
    assert_eq!(c.event_editor(), draft);
    assert!(c.select_event(first).is_err());
    c.resolve_content_selection(SelectionDecision::Discard)
        .unwrap();
    assert_eq!(c.selected_event(), Some(first));
    for (kind, qualifier) in [
        (DateKind::Exact, date::DateQualifier::Exact),
        (DateKind::About, date::DateQualifier::About),
        (DateKind::Before, date::DateQualifier::Before),
        (DateKind::After, date::DateQualifier::After),
        (DateKind::Range, date::DateQualifier::Range),
    ] {
        c.edit_event(|e| {
            e.occurred.kind = kind;
            e.occurred.year = "-50".into();
            e.occurred.end_year = "-40".into();
        });
        c.apply_event().unwrap();
        assert_eq!(
            c.relationship_document().events[&first]
                .occurred
                .unwrap()
                .qualifier,
            qualifier
        );
    }
}

#[test]
fn pending_relationship_warning_and_person_draft_survive_navigation_cancel() {
    use family_tree_creator::presentation::{ParentageEditorVm, RelationshipOutcome};
    let (c, ids) = fixture();
    for id in &ids[..2] {
        c.select_person(*id).unwrap();
        c.edit_person(|e| {
            e.birth.kind = DateKind::Exact;
            e.birth.year = "2000".into();
        });
        c.apply_person().unwrap();
    }
    c.select_person(ids[0]).unwrap();
    c.edit_person_name("unsaved name");
    let draft = c.editor();
    let before = c.relationship_document();
    let RelationshipOutcome::Confirmation { token, .. } = c
        .save_parentage(ParentageEditorVm::new(ids[0], ids[1]))
        .unwrap()
    else {
        panic!("expected age warning");
    };
    assert!(!c.select_navigation_index(2));
    assert!(
        c.resolve_content_selection(SelectionDecision::Apply)
            .is_err()
    );
    assert_eq!(before, c.relationship_document());
    assert_eq!(draft, c.editor());
    c.resolve_content_selection(SelectionDecision::Cancel)
        .unwrap();
    assert_eq!(draft, c.editor());
    assert!(!c.select_navigation_index(2));
    c.resolve_content_selection(SelectionDecision::Discard)
        .unwrap();
    assert_eq!(c.active_section(), Section::Groups);
    assert_eq!(before, c.relationship_document());
    assert!(c.confirm_relationship(token).is_err());
}
