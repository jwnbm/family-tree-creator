use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{
        DomainCommand, ParentageKind, PersonDraft, TreeDocument, UnionDraft, UnionKind,
        date::{Calendar, DateValue, HistoricalDate},
    },
    presentation::{
        AppController, ParentageEditorVm, RelationshipErrorCode, RelationshipOutcome,
        SelectionDecision, SelectionError, UnionEditorVm,
    },
};
use std::path::Path;
use uuid::Uuid;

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
fn fixture() -> (AppController<Repository>, Vec<Uuid>) {
    let mut doc = TreeDocument::default();
    let ids = ["Selected", "Zulu", "Alpha", "Alpha"].map(|name| {
        doc.apply(DomainCommand::AddPerson(PersonDraft::named(name)))
            .unwrap()
            .created[0]
    });
    let c = AppController::new(DocumentSession::open(Repository(doc), "test").unwrap());
    c.select_person(ids[0]).unwrap();
    (c, ids.to_vec())
}
fn parent(parent: Uuid, child: Uuid) -> ParentageEditorVm {
    ParentageEditorVm::new(parent, child)
}
fn applied(result: RelationshipOutcome) -> Uuid {
    match result {
        RelationshipOutcome::Applied(id) => id,
        other => panic!("expected apply: {other:?}"),
    }
}
fn pair(a: Uuid, b: Uuid) -> UnionEditorVm {
    UnionEditorVm::new(vec![a, b])
}

fn dirty_parentage_switch_uses_apply_discard_cancel_without_losing_the_form(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::RelationshipUi;
    use slint::ComponentHandle;

    let (c, ids) = fixture();
    let first = applied(c.save_parentage(parent(ids[0], ids[1])).unwrap());
    let second = applied(c.save_parentage(parent(ids[0], ids[2])).unwrap());
    c.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);
    ui.invoke_parentage_selected(first.to_string().into());
    let mut draft = ui.get_parentage_form();
    draft.note = "retain this parentage draft".into();
    ui.set_parentage_form(draft.clone());
    ui.invoke_draft_edited();

    ui.invoke_parentage_selected(second.to_string().into());
    assert!(window.get_selection_confirmation());
    assert_eq!(ui.get_parentage_form(), draft);
    window.invoke_selection_resolved(2);
    assert!(!window.get_selection_confirmation());
    assert_eq!(ui.get_parentage_form(), draft);

    ui.invoke_parentage_selected(second.to_string().into());
    window.invoke_selection_resolved(1);
    assert_eq!(ui.get_parentage_form().id, second.to_string());
    assert_eq!(c.relationship_document().parentages[&first].note, "");

    ui.invoke_parentage_selected(first.to_string().into());
    ui.set_parentage_form(draft.clone());
    ui.invoke_draft_edited();
    ui.invoke_parentage_selected(second.to_string().into());
    window.invoke_selection_resolved(0);
    assert!(!window.get_selection_confirmation());
    assert_eq!(ui.get_parentage_form().id, second.to_string());
    assert_eq!(
        c.relationship_document().parentages[&first].note,
        "retain this parentage draft"
    );
}

fn dirty_union_switch_uses_apply_discard_cancel_without_losing_the_form(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::RelationshipUi;
    use slint::ComponentHandle;

    let (c, ids) = fixture();
    let first = applied(c.save_union(pair(ids[0], ids[1])).unwrap());
    let second = applied(c.save_union(pair(ids[0], ids[2])).unwrap());
    c.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);
    ui.invoke_union_selected(first.to_string().into());
    let mut draft = ui.get_union_form();
    draft.note = "retain this union draft".into();
    ui.set_union_form(draft.clone());
    ui.invoke_draft_edited();

    ui.invoke_union_selected(second.to_string().into());
    assert!(window.get_selection_confirmation());
    assert_eq!(ui.get_union_form(), draft);
    window.invoke_selection_resolved(2);
    assert!(!window.get_selection_confirmation());
    assert_eq!(ui.get_union_form(), draft);

    ui.invoke_union_selected(second.to_string().into());
    window.invoke_selection_resolved(1);
    assert_eq!(ui.get_union_form().id, second.to_string());
    assert_eq!(c.relationship_document().unions[&first].note, "");

    ui.invoke_union_selected(first.to_string().into());
    ui.set_union_form(draft.clone());
    ui.invoke_draft_edited();
    ui.invoke_union_selected(second.to_string().into());
    window.invoke_selection_resolved(0);
    assert!(!window.get_selection_confirmation());
    assert_eq!(ui.get_union_form().id, second.to_string());
    assert_eq!(
        c.relationship_document().unions[&first].note,
        "retain this union draft"
    );
}

fn person_switch_applies_person_and_relationship_drafts_atomically(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::{ParentageForm, RelationshipUi};
    use slint::ComponentHandle;

    let (c, ids) = fixture();
    c.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);
    c.edit_person_name("atomic person edit");
    ui.invoke_parentage_new(1);
    let invalid = ParentageForm {
        direction: 1,
        target_id: Uuid::nil().to_string().into(),
        note: "atomic relationship edit".into(),
        ..Default::default()
    };
    ui.set_parentage_form(invalid.clone());
    ui.invoke_draft_edited();

    window.invoke_person_selected(ids[1].to_string().into());
    assert!(window.get_selection_confirmation());
    window.invoke_selection_resolved(0);
    assert!(window.get_selection_confirmation());
    assert_eq!(c.selected_person(), Some(ids[0]));
    assert_eq!(c.editor().unwrap().name, "atomic person edit");
    assert_eq!(ui.get_parentage_form(), invalid);
    assert_eq!(c.relationship_document().persons[&ids[0]].name, "Selected");
    assert!(c.relationship_document().parentages.is_empty());

    let mut valid = invalid;
    valid.target_id = ids[2].to_string().into();
    ui.set_parentage_form(valid);
    ui.invoke_draft_edited();
    window.invoke_selection_resolved(0);
    assert!(!window.get_selection_confirmation());
    assert_eq!(c.selected_person(), Some(ids[1]));
    assert_eq!(
        c.relationship_document().persons[&ids[0]].name,
        "atomic person edit"
    );
    assert_eq!(c.relationship_document().parentages.len(), 1);
}

fn relationship_warning_during_person_switch_keeps_all_drafts_and_destination_pending(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::{DateKind, ParentageForm, RelationshipUi};
    use slint::ComponentHandle;

    let (c, ids) = fixture();
    for id in &ids[..2] {
        c.select_person(*id).unwrap();
        c.edit_person(|editor| {
            editor.birth.kind = DateKind::Exact;
            editor.birth.year = "2000".into();
        });
        c.apply_person().unwrap();
    }
    c.select_person(ids[0]).unwrap();
    c.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);
    c.edit_person_name("must not partially apply");
    ui.invoke_parentage_new(1);
    let draft = ParentageForm {
        direction: 1,
        target_id: ids[1].to_string().into(),
        note: "warning relationship".into(),
        ..Default::default()
    };
    ui.set_parentage_form(draft.clone());
    ui.invoke_draft_edited();

    window.invoke_person_selected(ids[2].to_string().into());
    window.invoke_selection_resolved(0);
    assert!(window.get_selection_confirmation());
    assert!(ui.get_confirmation());
    assert_eq!(c.selected_person(), Some(ids[0]));
    assert_eq!(c.editor().unwrap().name, "must not partially apply");
    assert_eq!(c.relationship_document().persons[&ids[0]].name, "Selected");
    assert_eq!(ui.get_parentage_form(), draft);
}

fn warning_parentage_switch_preserves_person_and_union_drafts(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::{DateKind, ParentageForm, RelationshipUi};
    use slint::ComponentHandle;

    let (c, ids) = fixture();
    for id in &ids[..2] {
        c.select_person(*id).unwrap();
        c.edit_person(|editor| {
            editor.birth.kind = DateKind::Exact;
            editor.birth.year = "2000".into();
        });
        c.apply_person().unwrap();
    }
    c.select_person(ids[0]).unwrap();
    let destination = applied(c.save_parentage(parent(ids[0], ids[2])).unwrap());
    let union = applied(c.save_union(pair(ids[0], ids[3])).unwrap());
    c.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);

    c.edit_person_name("out-of-scope person draft");
    ui.invoke_union_selected(union.to_string().into());
    let mut union_draft = ui.get_union_form();
    union_draft.note = "out-of-scope union draft".into();
    ui.set_union_form(union_draft.clone());
    ui.invoke_draft_edited();
    ui.invoke_parentage_new(1);
    let parentage_draft = ParentageForm {
        direction: 1,
        target_id: ids[1].to_string().into(),
        note: "warning parentage draft".into(),
        ..Default::default()
    };
    ui.set_parentage_form(parentage_draft.clone());
    ui.invoke_draft_edited();

    ui.invoke_parentage_selected(destination.to_string().into());
    window.invoke_selection_resolved(0);
    assert!(window.get_selection_confirmation());
    assert!(ui.get_confirmation());
    assert!(window.get_relationship_warning_visible());
    ui.invoke_cancel();
    assert!(window.get_selection_confirmation());
    assert!(!ui.get_confirmation());
    assert_eq!(c.selected_person(), Some(ids[0]));
    assert_eq!(c.editor().unwrap().name, "out-of-scope person draft");
    assert_eq!(ui.get_parentage_form(), parentage_draft);
    assert_eq!(ui.get_union_form(), union_draft);
    assert!(
        c.relationship_document()
            .parentages
            .contains_key(&destination)
    );
    assert_eq!(c.relationship_document().parentages.len(), 1);

    window.invoke_selection_resolved(0);
    assert!(window.get_relationship_warning_visible());
    ui.invoke_confirm();
    assert!(!window.get_selection_confirmation());
    assert_eq!(ui.get_parentage_form().id, destination.to_string());
    assert_eq!(c.editor().unwrap().name, "out-of-scope person draft");
    assert_eq!(ui.get_union_form(), union_draft);
    assert_eq!(c.relationship_document().persons[&ids[0]].name, "Selected");
    assert_eq!(c.relationship_document().parentages.len(), 2);
}

fn warning_person_switch_resumes_selection_and_updates_renamed_row(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::{DateKind, ParentageForm, RelationshipUi};
    use slint::{ComponentHandle, Model};

    let (c, ids) = fixture();
    for id in &ids[..2] {
        c.select_person(*id).unwrap();
        c.edit_person(|editor| {
            editor.birth.kind = DateKind::Exact;
            editor.birth.year = "2000".into();
        });
        c.apply_person().unwrap();
    }
    c.select_person(ids[0]).unwrap();
    c.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);
    c.edit_person_name("renamed before warning");
    ui.invoke_parentage_new(1);
    ui.set_parentage_form(ParentageForm {
        direction: 1,
        target_id: ids[1].to_string().into(),
        note: "warning before person switch".into(),
        ..Default::default()
    });
    ui.invoke_draft_edited();

    window.invoke_person_selected(ids[2].to_string().into());
    window.invoke_selection_resolved(0);
    assert!(window.get_relationship_warning_visible());
    ui.invoke_confirm();

    assert!(!window.get_selection_confirmation());
    assert_eq!(c.selected_person(), Some(ids[2]));
    assert_eq!(
        c.relationship_document().persons[&ids[0]].name,
        "renamed before warning"
    );
    let row = c.people().row_for(ids[0]).unwrap();
    assert_eq!(
        c.people().model().row_data(row).unwrap().name,
        "renamed before warning"
    );
    assert_eq!(c.relationship_document().parentages.len(), 1);
}

#[test]
fn all_parentage_kinds_custom_trim_and_stale_label() {
    let (c, ids) = fixture();
    for (index, want) in [
        ParentageKind::Biological,
        ParentageKind::Adoptive,
        ParentageKind::Foster,
        ParentageKind::Step,
        ParentageKind::Guardian,
        ParentageKind::Unknown,
        ParentageKind::Custom("Kin".into()),
    ]
    .into_iter()
    .enumerate()
    {
        let mut vm = parent(ids[0], ids[1]);
        vm.kind = index as i32;
        vm.custom_label = "  Kin  ".into();
        let id = applied(c.save_parentage(vm).unwrap());
        assert_eq!(c.relationship_document().parentages[&id].kind, want);
    }
    let before = c.relationship_document();
    let mut vm = parent(ids[0], ids[2]);
    vm.kind = 6;
    vm.custom_label = "  ".into();
    assert_eq!(
        c.save_parentage(vm).unwrap_err().code,
        RelationshipErrorCode::CustomLabel
    );
    assert_eq!(before, c.relationship_document());
}
#[test]
fn picker_name_then_uuid_excludes_self_and_rename_refreshes() {
    let (c, ids) = fixture();
    let rows = c.relationship_targets();
    let mut alpha = [ids[2], ids[3]];
    alpha.sort();
    assert_eq!(
        rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![alpha[0], alpha[1], ids[1]]
    );
    c.select_person(ids[1]).unwrap();
    c.edit_person_name("Aardvark");
    c.apply_person().unwrap();
    c.select_person(ids[0]).unwrap();
    assert_eq!(c.relationship_targets()[0].id, ids[1]);
}
#[test]
fn cycle_self_missing_duplicate_preserve_document_and_editor() {
    let (c, ids) = fixture();
    applied(c.save_parentage(parent(ids[0], ids[1])).unwrap());
    c.edit_person_name("Unsaved");
    let editor = c.editor().unwrap();
    let before = c.relationship_document();
    for (vm, code) in [
        (parent(ids[1], ids[0]), RelationshipErrorCode::Cycle),
        (parent(ids[0], ids[0]), RelationshipErrorCode::SelfParentage),
        (parent(ids[0], Uuid::nil()), RelationshipErrorCode::Missing),
        (parent(ids[0], ids[1]), RelationshipErrorCode::Duplicate),
    ] {
        assert_eq!(c.save_parentage(vm).unwrap_err().code, code);
        assert_eq!(before, c.relationship_document());
        assert_eq!(editor, c.editor().unwrap());
    }
}
#[test]
fn pedigree_collapse_is_valid_and_consanguinity_is_confirmed() {
    let (c, ids) = fixture();
    for (a, b) in [(0, 1), (0, 2), (1, 3), (2, 3)] {
        applied(c.save_parentage(parent(ids[a], ids[b])).unwrap());
    }
    assert!(
        !c.relationship_document()
            .validate()
            .iter()
            .any(|i| i.code == "ancestry_cycle")
    );
    let before = c.relationship_document();
    let RelationshipOutcome::Confirmation { token, warnings } =
        c.save_union(pair(ids[1], ids[2])).unwrap()
    else {
        panic!()
    };
    assert_eq!(warnings, vec![RelationshipErrorCode::Consanguinity]);
    assert_eq!(before, c.relationship_document());
    c.confirm_relationship(token).unwrap();
    assert_eq!(c.relationship_document().unions.len(), 1);
}
#[test]
fn warnings_cancel_continue_and_stale_tokens_preserve_state() {
    let (c, ids) = fixture();
    for id in &ids[..2] {
        c.select_person(*id).unwrap();
        c.edit_person(|e| {
            e.birth.year = "2000".into();
            e.birth.kind = family_tree_creator::presentation::DateKind::Exact;
        });
        c.apply_person().unwrap();
    }
    c.select_person(ids[0]).unwrap();
    c.edit_person_name("draft");
    let before = c.relationship_document();
    let editor = c.editor().unwrap();
    let RelationshipOutcome::Confirmation { token, warnings } =
        c.save_parentage(parent(ids[0], ids[1])).unwrap()
    else {
        panic!()
    };
    assert_eq!(warnings, vec![RelationshipErrorCode::AgeGap]);
    c.cancel_relationship();
    assert_eq!(before, c.relationship_document());
    assert_eq!(editor, c.editor().unwrap());
    assert!(c.confirm_relationship(token).is_err());
    let RelationshipOutcome::Confirmation { token, .. } =
        c.save_parentage(parent(ids[0], ids[1])).unwrap()
    else {
        panic!()
    };
    c.apply_person().unwrap();
    assert_eq!(
        c.confirm_relationship(token).unwrap_err().code,
        RelationshipErrorCode::Stale
    );
    let RelationshipOutcome::Confirmation { token, .. } =
        c.save_parentage(parent(ids[0], ids[1])).unwrap()
    else {
        panic!()
    };
    c.confirm_relationship(token).unwrap();
    assert_eq!(c.relationship_document().parentages.len(), 1);
}
#[test]
fn union_exact_roundtrip_duplicate_reverse_and_participant_delete_policy() {
    let (c, ids) = fixture();
    let mut vm = pair(ids[0], ids[1]);
    vm.draft = UnionDraft {
        kind: UnionKind::Partnership,
        started: Some(HistoricalDate {
            calendar: Calendar::Julian,
            ..HistoricalDate::exact(DateValue::year(-30))
        }),
        ended: None,
        ended_reason: "reason".into(),
        note: "note".into(),
    };
    let id = applied(c.save_union(vm.clone()).unwrap());
    vm.id = Some(id);
    vm.participants.sort();
    assert_eq!(
        UnionEditorVm::from_document(&c.relationship_document(), id).unwrap(),
        vm
    );
    let before = c.relationship_document();
    assert_eq!(
        c.save_union(pair(ids[1], ids[0])).unwrap_err().code,
        RelationshipErrorCode::Duplicate
    );
    assert_eq!(before, c.relationship_document());
    vm.draft.kind = UnionKind::Custom("Civil".into());
    vm.draft.note = "updated".into();
    c.save_union(vm.clone()).unwrap();
    assert_eq!(
        UnionEditorVm::from_document(&c.relationship_document(), id)
            .unwrap()
            .draft,
        vm.draft
    );
    c.add_union_participant(id, ids[2]).unwrap();
    c.remove_union_participant(id, ids[0]).unwrap();
    assert_eq!(c.selected_person(), Some(ids[0]));
    assert!(c.relationship_document().unions.contains_key(&id));
    c.remove_union_participant(id, ids[1]).unwrap();
    assert!(!c.relationship_document().unions.contains_key(&id));
    assert!(c.relationship_document().validate().is_empty());
}

#[test]
fn failed_union_transaction_rolls_back_all_commands_and_clean_flag() {
    let (c, ids) = fixture();
    let before = c.relationship_document();
    assert!(!c.is_dirty());
    assert_eq!(
        c.save_union(pair(ids[0], Uuid::nil())).unwrap_err().code,
        RelationshipErrorCode::Missing
    );
    assert!(!c.is_dirty());
    assert_eq!(before, c.relationship_document());
    let id = applied(c.save_union(pair(ids[0], ids[1])).unwrap());
    let before = c.relationship_document();
    assert_eq!(
        c.replace_union_participant(id, ids[1], Uuid::nil())
            .unwrap_err()
            .code,
        RelationshipErrorCode::Missing
    );
    assert_eq!(before, c.relationship_document());
    c.replace_union_participant(id, ids[1], ids[2]).unwrap();
    assert_eq!(
        c.relationship_document()
            .union_participants
            .iter()
            .filter(|p| p.union == id)
            .map(|p| p.person)
            .collect::<std::collections::BTreeSet<_>>(),
        [ids[0], ids[2]].into_iter().collect()
    );
}

#[test]
fn warning_preview_on_clean_session_does_not_dirty_or_replace_the_person_draft() {
    let (source, ids) = fixture();
    let mut doc = source.relationship_document();
    for id in &ids[..2] {
        doc.persons.get_mut(id).unwrap().birth = Some(HistoricalDate::exact(DateValue::year(2000)));
    }
    let c = AppController::new(DocumentSession::open(Repository(doc), "clean").unwrap());
    c.select_person(ids[0]).unwrap();
    c.edit_person_name("unsaved name");
    let draft = c.editor();
    let before = c.relationship_document();
    let RelationshipOutcome::Confirmation { token, .. } =
        c.save_parentage(parent(ids[0], ids[1])).unwrap()
    else {
        panic!()
    };
    assert!(!c.is_dirty());
    assert_eq!(before, c.relationship_document());
    c.cancel_relationship();
    assert!(!c.is_dirty());
    assert_eq!(before, c.relationship_document());
    assert_eq!(draft, c.editor());
    assert!(c.confirm_relationship(token).is_err());
}

#[test]
fn editing_parentage_preserves_dates_union_and_changes_custom_kind_without_stale_label() {
    let (c, ids) = fixture();
    let union = applied(c.save_union(pair(ids[0], ids[1])).unwrap());
    let mut vm = parent(ids[0], ids[2]);
    vm.kind = 6;
    vm.custom_label = "  Custom  ".into();
    vm.note = "note".into();
    vm.union = Some(union);
    vm.valid_from = Some(HistoricalDate::exact(DateValue::year(-44)));
    vm.valid_to = Some(HistoricalDate::exact(DateValue::year(10)));
    let id = applied(c.save_parentage(vm).unwrap());
    let mut vm = ParentageEditorVm::from_parentage(&c.relationship_document().parentages[&id]);
    assert_eq!(vm.custom_label, "Custom");
    vm.kind = 1;
    vm.custom_label = "ignored stale label".into();
    c.save_parentage(vm).unwrap();
    let doc = c.relationship_document();
    let p = &doc.parentages[&id];
    assert_eq!(p.kind, ParentageKind::Adoptive);
    assert_eq!(p.note, "note");
    assert_eq!(p.union, Some(union));
    assert_eq!(p.valid_from.unwrap().start.unwrap().year, -44);
    assert_eq!(p.valid_to.unwrap().start.unwrap().year, 10);
    c.delete_union(union).unwrap();
    assert_eq!(c.relationship_document().parentages[&id].union, None);
    c.delete_parentage(id).unwrap();
    assert!(c.relationship_document().parentages.is_empty());
}

#[test]
fn selection_away_and_back_invalidates_pending_and_existing_warnings_are_not_reprompted() {
    let (c, ids) = fixture();
    applied(c.save_parentage(parent(ids[0], ids[1])).unwrap());
    applied(c.save_parentage(parent(ids[0], ids[2])).unwrap());
    let RelationshipOutcome::Confirmation { token, .. } =
        c.save_union(pair(ids[1], ids[2])).unwrap()
    else {
        panic!()
    };
    c.select_person(ids[3]).unwrap();
    c.select_person(ids[0]).unwrap();
    assert_eq!(
        c.confirm_relationship(token).unwrap_err().code,
        RelationshipErrorCode::Stale
    );
    let RelationshipOutcome::Confirmation { token, .. } =
        c.save_union(pair(ids[1], ids[2])).unwrap()
    else {
        panic!()
    };
    c.confirm_relationship(token).unwrap();
    let id = applied(c.save_parentage(parent(ids[0], ids[3])).unwrap());
    let mut vm = ParentageEditorVm::from_parentage(&c.relationship_document().parentages[&id]);
    vm.note = "different note".into();
    applied(c.save_parentage(vm).unwrap());
}

#[test]
fn person_delete_clears_relationship_state_and_removes_invalid_unions_atomically() {
    let (c, ids) = fixture();
    let union = applied(c.save_union(pair(ids[0], ids[1])).unwrap());
    applied(c.save_parentage(parent(ids[0], ids[2])).unwrap());
    c.request_delete().unwrap();
    c.confirm_delete().unwrap();
    assert_eq!(c.selected_person(), None);
    assert!(!c.relationship_document().unions.contains_key(&union));
    assert!(c.relationship_document().validate().is_empty());
}

#[test]
fn ui_callbacks_roundtrip_localization_and_targeted_notifications() {
    use family_tree_creator::presentation::{MainWindow, ParentageForm, RelationshipUi};
    use i_slint_core::model::{ModelChangeListener, ModelChangeListenerContainer};
    use slint::{ComponentHandle, Model};
    use std::{cell::RefCell, pin::Pin, rc::Rc};
    struct Observer(Rc<RefCell<Vec<char>>>);
    impl ModelChangeListener for Observer {
        fn row_changed(self: Pin<&Self>, _: usize) {
            self.0.borrow_mut().push('c');
        }
        fn row_added(self: Pin<&Self>, _: usize, _: usize) {
            self.0.borrow_mut().push('a');
        }
        fn row_removed(self: Pin<&Self>, _: usize, _: usize) {
            self.0.borrow_mut().push('d');
        }
        fn reset(self: Pin<&Self>) {
            self.0.borrow_mut().push('r');
        }
    }
    let (c, ids) = fixture();
    let window = MainWindow::new().unwrap();
    c.bind(&window);
    let ui = window.global::<RelationshipUi>();
    let events = Rc::new(RefCell::new(Vec::new()));
    let observer = Box::pin(ModelChangeListenerContainer::new(Observer(events.clone())));
    ui.get_children()
        .model_tracker()
        .attach_peer(observer.as_ref().model_peer());
    ui.invoke_parentage_new(1);
    ui.set_parentage_form(ParentageForm {
        direction: 1,
        target_id: ids[1].to_string().into(),
        kind: 1,
        note: "adoption".into(),
        ..Default::default()
    });
    ui.invoke_parentage_save();
    assert_eq!(ui.get_children().row_count(), 1);
    assert_eq!(&*events.borrow(), &['a']);
    events.borrow_mut().clear();
    let mut form = ui.get_parentage_form();
    assert!(!form.id.is_empty());
    form.note = "updated".into();
    ui.set_parentage_form(form);
    ui.invoke_parentage_save();
    assert!(
        events.borrow().is_empty(),
        "notes do not change visible relationship row"
    );
    let mut form = ui.get_parentage_form();
    form.kind = 6;
    form.custom_label = "Custom kin".into();
    ui.set_parentage_form(form);
    ui.invoke_parentage_save();
    assert_eq!(&*events.borrow(), &['c']);
    events.borrow_mut().clear();
    ui.invoke_union_new();
    ui.invoke_member_add(ids[1].to_string().into());
    let before = c.relationship_document();
    let mut form = ui.get_union_form();
    form.kind = 1;
    form.ended_reason = "end reason".into();
    form.note = "union note".into();
    form.started = family_tree_creator::presentation::DateForm {
        kind: 2,
        calendar: 2,
        year: "-44".into(),
        ..Default::default()
    };
    form.ended = family_tree_creator::presentation::DateForm {
        kind: 5,
        calendar: 1,
        year: "40".into(),
        end_year: "50".into(),
        ..Default::default()
    };
    ui.set_union_form(form);
    ui.invoke_union_save();
    assert!(ui.get_confirmation());
    assert_eq!(before, c.relationship_document());
    ui.invoke_cancel();
    assert_eq!(before, c.relationship_document());
    ui.invoke_union_save();
    ui.invoke_confirm();
    let form = ui.get_union_form();
    let union: Uuid = form.id.parse().unwrap();
    let dates = &c.relationship_document().unions[&union];
    assert_eq!(dates.started.unwrap().start.unwrap().year, -44);
    assert_eq!(
        dates.started.unwrap().qualifier,
        family_tree_creator::domain::date::DateQualifier::About
    );
    assert_eq!(dates.started.unwrap().calendar, Calendar::Julian);
    assert_eq!(
        dates.ended.unwrap().qualifier,
        family_tree_creator::domain::date::DateQualifier::Range
    );
    assert_eq!(dates.ended.unwrap().start.unwrap().year, 40);
    assert_eq!(dates.ended.unwrap().end.unwrap().year, 50);
    assert_eq!(form.started.year, "-44");
    assert_eq!(form.ended.end_year, "50");
    assert_eq!(
        c.relationship_document().unions[&union].kind,
        UnionKind::Partnership
    );
    assert_eq!(
        c.relationship_document().unions[&union].ended_reason,
        "end reason"
    );
    ui.invoke_parentage_new(0);
    ui.set_parentage_form(ParentageForm {
        direction: 0,
        target_id: ids[1].to_string().into(),
        ..Default::default()
    });
    let form = ui.get_parentage_form();
    ui.invoke_parentage_save();
    assert_eq!(ui.get_error(), RelationshipErrorCode::Cycle);
    assert_eq!(ui.get_parentage_form(), form);
    slint::select_bundled_translation("en").unwrap();
    let english = ui.get_error_message();
    slint::select_bundled_translation("ja").unwrap();
    assert_ne!(english, ui.get_error_message());
    assert!(!ui.get_error_message().contains(&ids[0].to_string()));
    for code in [
        RelationshipErrorCode::CustomLabel,
        RelationshipErrorCode::Participants,
        RelationshipErrorCode::Stale,
        RelationshipErrorCode::AgeGap,
        RelationshipErrorCode::Consanguinity,
        RelationshipErrorCode::InvalidDocument,
        RelationshipErrorCode::Warning,
    ] {
        ui.set_error(code);
        slint::select_bundled_translation("en").unwrap();
        let english = ui.get_error_message();
        slint::select_bundled_translation("ja").unwrap();
        assert_ne!(english, ui.get_error_message(), "{code:?}");
    }
    slint::select_bundled_translation("en").unwrap();
    assert_eq!(c.select_person(ids[3]), Err(SelectionError::UnsavedEditor));
    c.resolve_selection(SelectionDecision::Discard).unwrap();
    c.edit_person_name("");
    c.apply_person().unwrap();
    c.select_person(ids[0]).unwrap();
    assert_eq!(
        c.relationship_targets()
            .iter()
            .find(|p| p.id == ids[3])
            .unwrap()
            .name,
        "Unnamed person"
    );
    slint::select_bundled_translation("ja").unwrap();
    c.select_person(ids[1]).unwrap();
    c.select_person(ids[0]).unwrap();
    assert_eq!(
        c.relationship_targets()
            .iter()
            .find(|p| p.id == ids[3])
            .unwrap()
            .name,
        "名前未設定"
    );
    c.request_delete().unwrap();
    c.confirm_delete().unwrap();
    assert_eq!(ui.get_children().row_count(), 0);
    assert_eq!(ui.get_unions().row_count(), 0);
    assert!(!ui.get_parentage_editing());
    slint::select_bundled_translation("en").unwrap();
    let (other, mut members) = fixture();
    members.sort();
    other.select_person(members[0]).unwrap();
    applied(
        other
            .save_parentage(parent(members[0], members[1]))
            .unwrap(),
    );
    let extra = applied(
        other
            .save_parentage(parent(members[0], members[2]))
            .unwrap(),
    );
    let RelationshipOutcome::Confirmation { token, .. } = other
        .save_union(UnionEditorVm::new(members[..3].to_vec()))
        .unwrap()
    else {
        panic!()
    };
    let union = applied(other.confirm_relationship(token).unwrap());
    other.bind(&window);
    let first = other
        .relationship_document()
        .parentages
        .values()
        .find(|p| p.child == members[1])
        .unwrap()
        .id;
    ui.invoke_parentage_selected(first.to_string().into());
    let draft = ui.get_parentage_form();
    ui.invoke_parentage_delete(extra.to_string().into());
    assert!(ui.get_parentage_editing());
    assert_eq!(draft, ui.get_parentage_form());
    // Restore the shared ancestry so removal changes the warning's affected participant pair.
    let restore = other
        .save_parentage(parent(members[0], members[2]))
        .unwrap();
    if let RelationshipOutcome::Confirmation { token, .. } = restore {
        other.confirm_relationship(token).unwrap();
    }
    ui.invoke_union_selected(union.to_string().into());
    let before = other.relationship_document();
    let draft = ui.get_union_form();
    ui.invoke_union_leave(union.to_string().into());
    assert!(ui.get_confirmation());
    assert!(ui.get_union_editing());
    ui.invoke_cancel();
    assert_eq!(before, other.relationship_document());
    assert_eq!(draft, ui.get_union_form());
    callback_union_removal_preserves_dirty_parentage(&window);
    callback_confirming_union_leave_preserves_other_union_draft(&window);
    dirty_parentage_switch_uses_apply_discard_cancel_without_losing_the_form(&window);
    dirty_union_switch_uses_apply_discard_cancel_without_losing_the_form(&window);
    person_switch_applies_person_and_relationship_drafts_atomically(&window);
    relationship_warning_during_person_switch_keeps_all_drafts_and_destination_pending(&window);
    warning_parentage_switch_preserves_person_and_union_drafts(&window);
    warning_person_switch_resumes_selection_and_updates_renamed_row(&window);
}

fn callback_union_removal_preserves_dirty_parentage(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::{DateForm, RelationshipUi};
    use slint::ComponentHandle;
    for leave in [false, true] {
        let (c, ids) = fixture();
        let union = applied(c.save_union(pair(ids[0], ids[1])).unwrap());
        let mut relation = parent(ids[0], ids[2]);
        relation.union = Some(union);
        let parentage = applied(c.save_parentage(relation).unwrap());
        c.bind(window);
        let ui = window.global::<RelationshipUi>();
        ui.set_parentage_editing(false);
        ui.set_union_editing(false);
        ui.invoke_parentage_selected(parentage.to_string().into());
        let mut draft = ui.get_parentage_form();
        draft.note = "unsaved parentage note".into();
        draft.kind = 6;
        draft.custom_label = "custom draft".into();
        draft.valid_from = DateForm {
            kind: 2,
            calendar: 2,
            year: "-20".into(),
            ..Default::default()
        };
        draft.valid_to = DateForm {
            kind: 1,
            calendar: 1,
            year: "30".into(),
            ..Default::default()
        };
        ui.set_parentage_form(draft.clone());
        ui.invoke_draft_edited();
        if leave {
            ui.invoke_union_leave(union.to_string().into());
        } else {
            ui.invoke_union_delete(union.to_string().into());
        }
        assert!(!c.relationship_document().unions.contains_key(&union));
        assert_eq!(c.relationship_document().parentages[&parentage].union, None);
        let mut expected = draft.clone();
        expected.union_id = "".into();
        assert_eq!(
            ui.get_parentage_form(),
            expected,
            "only the hidden association may change after Union removal; leave={leave}"
        );
        assert!(ui.get_parentage_editing());
        // A delayed form payload must not restore its stale, non-editable association.
        ui.set_parentage_form(draft);
        ui.invoke_parentage_save();
        assert_eq!(ui.get_error(), RelationshipErrorCode::None);
        let saved = &c.relationship_document().parentages[&parentage];
        assert_eq!(saved.union, None);
        assert_eq!(saved.note, "unsaved parentage note");
        assert_eq!(saved.kind, ParentageKind::Custom("custom draft".into()));
        assert_eq!(saved.valid_from.unwrap().start.unwrap().year, -20);
        assert_eq!(saved.valid_from.unwrap().calendar, Calendar::Julian);
        assert_eq!(saved.valid_to.unwrap().start.unwrap().year, 30);
        assert!(ui.get_parentage_editing());
        assert_eq!(ui.get_parentage_form().union_id, "");
    }
}

fn callback_confirming_union_leave_preserves_other_union_draft(
    window: &family_tree_creator::presentation::MainWindow,
) {
    use family_tree_creator::presentation::{DateForm, RelationshipUi};
    use slint::ComponentHandle;
    let (c, mut ids) = fixture();
    ids.sort();
    c.select_person(ids[0]).unwrap();
    applied(c.save_parentage(parent(ids[0], ids[1])).unwrap());
    applied(c.save_parentage(parent(ids[0], ids[2])).unwrap());
    let RelationshipOutcome::Confirmation { token, .. } =
        c.save_union(UnionEditorVm::new(ids[..3].to_vec())).unwrap()
    else {
        panic!()
    };
    let u1 = applied(c.confirm_relationship(token).unwrap());
    let u2 = applied(c.save_union(pair(ids[0], ids[3])).unwrap());
    let stored_u2 = c.relationship_document().unions[&u2].clone();
    c.bind(window);
    let ui = window.global::<RelationshipUi>();
    ui.set_parentage_editing(false);
    ui.set_union_editing(false);
    ui.invoke_union_selected(u2.to_string().into());
    ui.invoke_member_add(ids[1].to_string().into());
    let mut draft = ui.get_union_form();
    draft.kind = 2;
    draft.custom_label = "unsaved kind".into();
    draft.note = "unsaved U2 note".into();
    draft.ended_reason = "unsaved reason".into();
    draft.started = DateForm {
        kind: 2,
        calendar: 2,
        year: "-30".into(),
        ..Default::default()
    };
    ui.set_union_form(draft.clone());
    ui.invoke_draft_edited();
    let before = c.relationship_document();
    ui.invoke_union_leave(u1.to_string().into());
    assert!(ui.get_confirmation());
    assert_eq!(before, c.relationship_document());
    assert_eq!(draft, ui.get_union_form());
    ui.invoke_cancel();
    assert!(!ui.get_confirmation());
    assert_eq!(before, c.relationship_document());
    assert!(ui.get_union_editing());
    assert_eq!(draft, ui.get_union_form());
    ui.invoke_union_leave(u1.to_string().into());
    assert!(ui.get_confirmation());
    c.edit_person_name("revision change");
    c.apply_person().unwrap();
    let changed = c.relationship_document();
    ui.invoke_confirm();
    assert_eq!(ui.get_error(), RelationshipErrorCode::Stale);
    assert_eq!(changed, c.relationship_document());
    assert!(ui.get_union_editing());
    assert_eq!(draft, ui.get_union_form());
    ui.invoke_cancel();
    ui.invoke_union_leave(u1.to_string().into());
    assert!(ui.get_confirmation());
    ui.invoke_confirm();
    assert!(!ui.get_confirmation());
    assert_eq!(ui.get_error(), RelationshipErrorCode::None);
    let after = c.relationship_document();
    assert!(after.unions.contains_key(&u1));
    assert_eq!(
        after
            .union_participants
            .iter()
            .filter(|p| p.union == u1)
            .map(|p| p.person)
            .collect::<std::collections::BTreeSet<_>>(),
        ids[1..3].iter().copied().collect()
    );
    assert_eq!(after.unions[&u2], stored_u2);
    assert_eq!(c.selected_person(), Some(ids[0]));
    assert!(
        ui.get_union_editing(),
        "confirming U1 must not close U2's editor"
    );
    assert_eq!(
        draft,
        ui.get_union_form(),
        "confirming U1 must preserve all unsaved U2 fields and staged participants"
    );
    // The same identity rule also applies when confirmation would otherwise reload U1.
    assert!(matches!(
        c.add_union_participant(u1, ids[0]).unwrap(),
        RelationshipOutcome::Confirmation { .. }
    ));
    ui.invoke_confirm();
    assert!(!ui.get_confirmation());
    assert!(ui.get_union_editing());
    assert_eq!(
        draft,
        ui.get_union_form(),
        "rejoining U1 must not replace U2's draft"
    );
}
