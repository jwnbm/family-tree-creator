use family_tree_creator::{
    application::{DocumentRepository, DocumentSession},
    domain::{DomainCommand, PersonDraft, TreeDocument},
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::{AppController, HistoryAction, HistoryOutcome, SelectionDecision},
};

fn setup() -> (
    AppController<SqliteDocumentRepository>,
    tempfile::TempDir,
    uuid::Uuid,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let repo = SqliteDocumentRepository::new();
    let mut doc = TreeDocument::default();
    let id = doc
        .apply(DomainCommand::AddPerson(PersonDraft::named("A")))
        .unwrap()
        .created[0];
    repo.save(&path, &doc).unwrap();
    let c = AppController::new(DocumentSession::open(repo, path).unwrap());
    c.select_person(id).unwrap();
    (c, dir, id)
}

#[test]
fn invalid_drafts_preserve_redo_and_can_be_cancelled() {
    let (c, _dir, _) = setup();
    c.edit_person_name("B");
    c.apply_person().unwrap();
    c.request_history(HistoryAction::Undo).unwrap();
    let before = c.relationship_document();
    c.edit_person(|editor| editor.alive_confirmed_year = "invalid year".into());
    assert_eq!(
        c.request_history(HistoryAction::Redo).unwrap(),
        HistoryOutcome::DraftConfirmation
    );
    assert!(c.resolve_history(SelectionDecision::Apply).is_err());
    assert_eq!(c.relationship_document(), before);
    assert_eq!(c.editor().unwrap().alive_confirmed_year, "invalid year");
    assert!(c.can_redo());
    assert!(!c.can_undo());
    c.resolve_history(SelectionDecision::Cancel).unwrap();
    assert_eq!(c.editor().unwrap().alive_confirmed_year, "invalid year");
    c.request_history(HistoryAction::Redo).unwrap();
    assert_eq!(
        c.resolve_history(SelectionDecision::Discard).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.editor().unwrap().name, "B");
}

#[test]
fn file_confirmation_blocks_history_until_cancelled() {
    use family_tree_creator::presentation::{FileDecision, FileOutcome};
    let (c, _dir, _) = setup();
    c.edit_person_name("B");
    c.apply_person().unwrap();
    let before = c.relationship_document();
    assert_eq!(c.new_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::Blocked
    );
    assert_eq!(c.relationship_document(), before);
    assert!(c.can_undo());
    c.resolve_file_action(FileDecision::Cancel);
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::Applied
    );
}

#[test]
fn undo_and_redo_reload_forms_and_saved_state() {
    let (c, _dir, id) = setup();
    c.edit_person_name("B");
    c.apply_person().unwrap();
    assert!(c.can_undo());
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.relationship_document().persons[&id].name, "A");
    assert_eq!(c.editor().unwrap().name, "A");
    assert!(!c.is_dirty());
    assert_eq!(
        c.request_history(HistoryAction::Redo).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.editor().unwrap().name, "B");
}

#[test]
fn draft_cancel_preserves_everything_and_discard_then_undo() {
    let (c, _dir, _) = setup();
    c.edit_person_name("B");
    c.apply_person().unwrap();
    c.edit_person_name("C");
    let doc = c.relationship_document();
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::DraftConfirmation
    );
    c.resolve_history(SelectionDecision::Cancel).unwrap();
    assert_eq!(c.relationship_document(), doc);
    assert_eq!(c.editor().unwrap().name, "C");
    assert!(c.can_undo());
    c.request_history(HistoryAction::Undo).unwrap();
    assert_eq!(
        c.resolve_history(SelectionDecision::Discard).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.editor().unwrap().name, "A");
}

#[test]
fn draft_apply_then_undo_is_atomic() {
    let (c, _dir, _) = setup();
    c.edit_person_name("B");
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::DraftConfirmation
    );
    assert_eq!(
        c.resolve_history(SelectionDecision::Apply).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.editor().unwrap().name, "A");
    assert!(!c.can_undo());
    assert!(c.can_redo());
    c.request_history(HistoryAction::Redo).unwrap();
    assert_eq!(c.editor().unwrap().name, "B");
}

#[test]
fn save_drafts_preserves_history_and_original_ids() {
    let (c, _dir, id) = setup();
    c.edit_person_name("B");
    assert_eq!(
        c.save_file(),
        family_tree_creator::presentation::FileOutcome::Completed
    );
    assert!(!c.is_dirty());
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.relationship_document().persons[&id].name, "A");
    assert!(c.is_dirty());
    c.request_history(HistoryAction::Redo).unwrap();
    assert!(!c.is_dirty());
}

#[test]
fn apply_drafts_invalidates_redo() {
    use slint::Model;
    let (c, _dir, _) = setup();
    c.edit_person_name("B");
    c.apply_person().unwrap();
    c.request_history(HistoryAction::Undo).unwrap();
    c.edit_person_name("C");
    c.request_history(HistoryAction::Redo).unwrap();
    assert_eq!(
        c.resolve_history(SelectionDecision::Apply).unwrap(),
        HistoryOutcome::Unavailable
    );
    assert_eq!(c.editor().unwrap().name, "C");
    assert_eq!(c.people().model().row_data(0).unwrap().name, "C");
    assert!(!c.can_redo());
}

#[test]
fn saved_new_draft_keeps_the_persisted_uuid_through_history() {
    let (c, dir, _) = setup();
    c.new_person().unwrap();
    c.edit_person_name("New record");
    c.save_file();
    let id = c.selected_person().unwrap();
    let persisted = SqliteDocumentRepository::new()
        .load(&dir.path().join("history.sqlite"))
        .unwrap();
    assert_eq!(persisted.persons[&id].name, "New record");
    c.request_history(HistoryAction::Undo).unwrap();
    assert!(!c.relationship_document().persons.contains_key(&id));
    c.request_history(HistoryAction::Redo).unwrap();
    assert_eq!(c.relationship_document(), persisted);
}

#[test]
fn all_editor_drafts_form_one_history_entry() {
    let (c, _dir, _) = setup();
    c.new_group().unwrap();
    c.edit_group(|e| e.name = "G".into());
    c.new_event().unwrap();
    c.edit_event(|e| e.name = "E".into());
    c.edit_person_name("B");
    let before = c.relationship_document();
    c.request_history(HistoryAction::Undo).unwrap();
    assert_eq!(
        c.resolve_history(SelectionDecision::Apply).unwrap(),
        HistoryOutcome::Applied
    );
    assert_eq!(c.relationship_document(), before);
    assert!(!c.can_undo());
    c.request_history(HistoryAction::Redo).unwrap();
    let doc = c.relationship_document();
    assert_eq!(doc.persons.values().next().unwrap().name, "B");
    assert_eq!(doc.visual_groups.values().next().unwrap().name, "G");
    assert_eq!(doc.events.values().next().unwrap().name, "E");
}

#[test]
fn bound_callbacks_selection_keys_and_warning_candidates_are_consistent() {
    use family_tree_creator::presentation::{
        HistoryUi, MainWindow, ParentageEditorVm, RelationshipUi,
    };
    use slint::{
        ComponentHandle,
        platform::{Key, WindowEvent},
    };
    let (c, _dir, a) = setup();
    let window = MainWindow::new().unwrap();
    c.bind(&window);
    let history = window.global::<HistoryUi>();
    assert!(!history.get_can_undo());
    assert!(!history.get_document_dirty());
    c.edit_person_name("B");
    c.apply_person().unwrap();
    assert!(history.get_can_undo());
    assert!(history.get_document_dirty());
    for text in [Key::Control.into(), "z".into()] {
        window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text });
    }
    for text in ["z".into(), Key::Control.into()] {
        window
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    }
    assert_eq!(c.editor().unwrap().name, "A");
    assert!(!history.get_document_dirty());
    assert!(history.get_can_redo());
    history.invoke_requested(1);
    assert_eq!(c.editor().unwrap().name, "B");

    c.new_person().unwrap();
    c.edit_person_name("Child");
    let b = c.apply_person().unwrap();
    let view = c.canvas_viewport();
    history.invoke_requested(0);
    assert!(!c.relationship_document().persons.contains_key(&b));
    assert_eq!(c.selected_person(), None);
    assert!(c.editor().is_none());
    assert_eq!(c.canvas_viewport(), view);
    history.invoke_requested(1);
    c.select_person(a).unwrap();
    let parentage = match c.save_parentage(ParentageEditorVm::new(a, b)).unwrap() {
        family_tree_creator::presentation::RelationshipOutcome::Applied(id) => id,
        other => panic!("unexpected parentage outcome: {other:?}"),
    };
    let relation = window.global::<RelationshipUi>();
    relation.invoke_parentage_selected(parentage.to_string().into());
    c.edit_person_name("Parent rename");
    c.apply_person().unwrap();
    c.request_history(HistoryAction::Undo).unwrap();
    assert!(
        relation.get_parentage_editing(),
        "surviving relation editor must reload after Undo"
    );
    assert_eq!(relation.get_parentage_form().id, parentage.to_string());
    relation.invoke_union_new();
    relation.invoke_member_add(b.to_string().into());
    assert_eq!(
        c.request_history(HistoryAction::Undo).unwrap(),
        HistoryOutcome::DraftConfirmation
    );
    assert_eq!(
        c.resolve_history(SelectionDecision::Apply).unwrap(),
        HistoryOutcome::WarningConfirmation
    );
    assert!(history.get_warning_confirmation());
    let before = c.relationship_document();
    c.resolve_history_warning(false).unwrap();
    assert_eq!(c.relationship_document(), before);
    assert!(relation.get_union_editing());

    c.request_history(HistoryAction::Undo).unwrap();
    c.resolve_history(SelectionDecision::Apply).unwrap();
    // Simulate a programmatic document change while the captured candidate awaits review.
    c.edit_person_name("changed meanwhile");
    c.apply_person().unwrap();
    assert!(c.resolve_history_warning(true).is_err());
    assert!(c.relationship_document().unions.is_empty());
    assert_eq!(c.editor().unwrap().name, "changed meanwhile");
    c.request_history(HistoryAction::Undo).unwrap();
    c.resolve_history(SelectionDecision::Apply).unwrap();
    assert_eq!(
        c.resolve_history_warning(true).unwrap(),
        HistoryOutcome::Applied
    );
    assert!(c.relationship_document().unions.is_empty());
    history.invoke_requested(1);
    assert_eq!(c.relationship_document().unions.len(), 1);
}
