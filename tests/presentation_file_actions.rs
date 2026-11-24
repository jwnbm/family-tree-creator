#[path = "support/legacy_sqlite.rs"]
mod legacy_sqlite;

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{DomainCommand, PersonDraft, TreeDocument},
    presentation::{
        AppController, FileDecision, FileDialogPort, FileOutcome, NoticeCode, OperationLog,
        UserNotice,
    },
};
use slint::Model;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

type Inspect = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
#[derive(Clone, Default)]
struct Repository {
    fail: Rc<Cell<bool>>,
    saved: Rc<RefCell<Vec<(PathBuf, TreeDocument)>>>,
    inspect: Inspect,
}
fn error() -> RepositoryError {
    RepositoryError::InvalidPath {
        path: "private/secret.sqlite".into(),
        detail: "secret SQL",
    }
}
impl DocumentRepository for Repository {
    fn load(&self, path: &Path) -> Result<TreeDocument, RepositoryError> {
        if self.fail.get() {
            return Err(error());
        }
        if let Some((_, doc)) = self.saved.borrow().iter().rev().find(|(p, _)| p == path) {
            return Ok(doc.clone());
        }
        let mut doc = TreeDocument::default();
        doc.apply(DomainCommand::AddPerson(PersonDraft::named(
            path.to_string_lossy(),
        )))
        .unwrap();
        Ok(doc)
    }
    fn save(&self, path: &Path, doc: &TreeDocument) -> Result<(), RepositoryError> {
        if let Some(inspect) = self.inspect.borrow().clone() {
            inspect();
        }
        if self.fail.get() {
            return Err(error());
        }
        self.saved.borrow_mut().push((path.into(), doc.clone()));
        Ok(())
    }
    fn save_as(
        &self,
        _: Option<&Path>,
        path: &Path,
        doc: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        self.save(path, doc)
    }
}
#[derive(Default)]
struct Dialogs {
    open: RefCell<Option<PathBuf>>,
    save: RefCell<Option<PathBuf>>,
}
impl FileDialogPort for Dialogs {
    fn pick_open(&self) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(self.open.borrow().clone())
    }
    fn pick_save(&self, _: Option<&Path>) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(self.save.borrow().clone())
    }
}
fn setup() -> (AppController<Repository>, Repository, Rc<Dialogs>) {
    let repo = Repository::default();
    let c = AppController::new(DocumentSession::open(repo.clone(), "original.sqlite").unwrap());
    let dialogs = Rc::new(Dialogs::default());
    c.set_file_dialogs(dialogs.clone());
    let id = *c.relationship_document().persons.keys().next().unwrap();
    c.select_person(id).unwrap();
    c.edit_person_name("draft");
    (c, repo, dialogs)
}
#[derive(Debug, PartialEq)]
struct Snapshot {
    document: TreeDocument,
    path: Option<PathBuf>,
    dirty: bool,
    person: Option<family_tree_creator::presentation::PersonEditorVm>,
    group: Option<family_tree_creator::presentation::GroupEditorVm>,
    event: Option<family_tree_creator::presentation::EventEditorVm>,
    section: family_tree_creator::presentation::Section,
    selection: Option<uuid::Uuid>,
    rows: Vec<family_tree_creator::presentation::PersonRowVm>,
}
fn snapshot<R: DocumentRepository>(c: &AppController<R>) -> Snapshot {
    Snapshot {
        document: c.relationship_document(),
        path: c.document_path(),
        dirty: c.is_dirty(),
        person: c.editor(),
        group: c.group_editor(),
        event: c.event_editor(),
        section: c.active_section(),
        selection: c.selected_person(),
        rows: c.people().model().iter().collect(),
    }
}
#[test]
fn canceled_and_failed_open_preserve_live_draft_and_session() {
    let (c, repo, dialogs) = setup();
    let before = snapshot(&c);
    assert_eq!(c.open_file(), FileOutcome::Cancelled);
    assert_eq!(snapshot(&c), before);
    *dialogs.open.borrow_mut() = Some("candidate.sqlite".into());
    repo.fail.set(true);
    assert_eq!(c.open_file(), FileOutcome::Failed);
    assert_eq!(snapshot(&c), before);
    assert_eq!(c.last_notice().unwrap().code, NoticeCode::OpenFailed);
}
#[test]
fn failed_save_retains_draft_and_success_saves_in_memory_draft() {
    let (c, repo, _) = setup();
    let before = snapshot(&c);
    repo.fail.set(true);
    assert_eq!(c.save_file(), FileOutcome::Failed);
    assert_eq!(snapshot(&c), before);
    repo.fail.set(false);
    assert_eq!(c.save_file(), FileOutcome::Completed);
    assert_eq!(
        repo.saved.borrow()[0]
            .1
            .persons
            .values()
            .next()
            .unwrap()
            .name,
        "draft"
    );
    assert!(!c.is_dirty());
    assert!(!c.editor().unwrap().is_dirty());
}
#[test]
fn open_and_new_confirmations_are_transactional_and_single_use() {
    let (c, _, dialogs) = setup();
    let before = snapshot(&c);
    *dialogs.open.borrow_mut() = Some("next.sqlite".into());
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Cancel),
        FileOutcome::Cancelled
    );
    assert_eq!(snapshot(&c), before);
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Discard),
        FileOutcome::Completed
    );
    assert_eq!(c.document_path(), Some("next.sqlite".into()));
    assert!(c.editor().is_none());
    assert_eq!(c.new_file(), FileOutcome::Completed);
    assert_eq!(c.person_count(), 0);
    assert!(!c.is_dirty());
    assert_eq!(c.document_path(), None);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Cancelled
    );
}
#[test]
fn close_save_failure_and_cancel_keep_window_open() {
    let (c, repo, _) = setup();
    let before = snapshot(&c);
    assert_eq!(c.close_file(), FileOutcome::NeedsConfirmation);
    repo.fail.set(true);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Failed
    );
    assert_eq!(snapshot(&c), before);
    assert_eq!(
        c.resolve_file_action(FileDecision::Cancel),
        FileOutcome::Cancelled
    );
    assert_eq!(snapshot(&c), before);
    assert_eq!(c.close_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Discard),
        FileOutcome::Close
    );
    assert_eq!(c.close_file(), FileOutcome::Cancelled);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Cancelled
    );
    assert!(repo.saved.borrow().is_empty());
}
#[test]
fn untitled_save_and_save_as_do_not_adopt_canceled_or_failed_paths() {
    let (c, repo, dialogs) = setup();
    c.new_file();
    c.resolve_file_action(FileDecision::Discard);
    c.new_person().unwrap();
    c.edit_person_name("new");
    let before = snapshot(&c);
    assert_eq!(c.save_file(), FileOutcome::Cancelled);
    assert_eq!(snapshot(&c), before);
    *dialogs.save.borrow_mut() = Some("saved.sqlite".into());
    repo.fail.set(true);
    assert_eq!(c.save_as_file(), FileOutcome::Failed);
    assert_eq!(snapshot(&c), before);
    repo.fail.set(false);
    assert_eq!(c.save_file(), FileOutcome::Completed);
    assert_eq!(c.document_path(), Some("saved.sqlite".into()));
    assert_eq!(c.person_count(), 1);
}
#[test]
fn visible_log_is_oldest_first_and_never_exceeds_five_hundred() {
    let log = OperationLog::default();
    for _ in 0..501 {
        log.push(UserNotice::new(NoticeCode::Saved));
    }
    assert_eq!(log.model().row_count(), 500);
    assert_eq!(
        log.model().row_data(499).unwrap().code,
        NoticeCode::Saved as i32
    );
}

#[test]
fn reopening_current_file_after_save_opens_the_saved_draft() {
    let (c, repo, dialogs) = setup();
    *dialogs.open.borrow_mut() = Some("original.sqlite".into());
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Completed
    );
    assert_eq!(c.relationship_document(), repo.saved.borrow()[0].1);
}

#[test]
fn all_editor_sections_save_atomically_and_failure_retains_each_draft() {
    let (c, repo, _) = setup();
    c.new_group().unwrap();
    c.edit_group(|e| e.name = "group draft".into());
    c.new_event().unwrap();
    c.edit_event(|e| e.name = "event draft".into());
    let before = (snapshot(&c), c.group_editor(), c.event_editor());
    c.new_file();
    repo.fail.set(true);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Failed
    );
    assert_eq!((snapshot(&c), c.group_editor(), c.event_editor()), before);
    repo.fail.set(false);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Completed
    );
    let saved = &repo.saved.borrow()[0].1;
    assert_eq!(saved.persons.values().next().unwrap().name, "draft");
    assert_eq!(
        saved.visual_groups.values().next().unwrap().name,
        "group draft"
    );
    assert_eq!(saved.events.values().next().unwrap().name, "event draft");
    assert!(c.editor().is_none());
    assert!(c.group_editor().is_none());
    assert!(c.event_editor().is_none());
}

#[test]
fn new_and_close_cover_editor_and_session_dirty_save_discard_cancel_matrix() {
    for session_dirty in [false, true] {
        for editor_dirty in [false, true] {
            for close in [false, true] {
                for choice in [
                    FileDecision::Save,
                    FileDecision::Discard,
                    FileDecision::Cancel,
                ] {
                    let (c, repo, _) = setup();
                    if session_dirty {
                        c.apply_person().unwrap();
                    }
                    if editor_dirty {
                        c.edit_person_name("latest draft");
                    } else {
                        c.discard_person();
                    }
                    let before = snapshot(&c);
                    let outcome = if close { c.close_file() } else { c.new_file() };
                    if !(session_dirty || editor_dirty) {
                        assert_eq!(
                            outcome,
                            if close {
                                FileOutcome::Close
                            } else {
                                FileOutcome::Completed
                            }
                        );
                        continue;
                    }
                    assert_eq!(outcome, FileOutcome::NeedsConfirmation);
                    let outcome = c.resolve_file_action(choice);
                    if choice == FileDecision::Cancel {
                        assert_eq!(outcome, FileOutcome::Cancelled);
                        assert_eq!(snapshot(&c), before);
                    } else {
                        assert_eq!(
                            outcome,
                            if close {
                                FileOutcome::Close
                            } else {
                                FileOutcome::Completed
                            }
                        );
                        assert_eq!(
                            repo.saved.borrow().len(),
                            usize::from(choice == FileDecision::Save)
                        );
                        if !close {
                            assert!(c.relationship_document().persons.is_empty());
                            assert!(c.editor().is_none());
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn pending_relationship_warning_blocks_save_without_consuming_the_confirmation() {
    use family_tree_creator::presentation::{DateKind, ParentageEditorVm, RelationshipOutcome};
    let (c, repo, _) = setup();
    c.edit_person(|e| {
        e.birth.kind = DateKind::Exact;
        e.birth.year = "2000".into();
    });
    let a = c.apply_person().unwrap();
    c.new_person().unwrap();
    c.edit_person_name("B");
    c.edit_person(|e| {
        e.birth.kind = DateKind::Exact;
        e.birth.year = "2000".into();
    });
    let b = c.apply_person().unwrap();
    let RelationshipOutcome::Confirmation { token, .. } =
        c.save_parentage(ParentageEditorVm::new(a, b)).unwrap()
    else {
        panic!("warning missing");
    };
    c.edit_person_name("unsaved B");
    let before = snapshot(&c);
    assert_eq!(c.new_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Failed
    );
    assert_eq!(snapshot(&c), before);
    assert!(repo.saved.borrow().is_empty());
    assert_eq!(c.last_notice().unwrap().code, NoticeCode::ResolveEditors);
    c.resolve_file_action(FileDecision::Cancel);
    assert!(c.confirm_relationship(token).is_ok());
}

#[test]
fn log_overflow_emits_only_precise_remove_and_insert_notifications() {
    use i_slint_core::model::{ModelChangeListener, ModelChangeListenerContainer};
    use std::pin::Pin;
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
    let log = OperationLog::default();
    for _ in 0..500 {
        log.push(UserNotice::new(NoticeCode::Opened));
    }
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observer = Box::pin(ModelChangeListenerContainer::new(Observer(changes.clone())));
    log.model()
        .model_tracker()
        .attach_peer(observer.as_ref().model_peer());
    log.push(UserNotice::new(NoticeCode::Saved));
    assert_eq!(&*changes.borrow(), &[('d', 0, 1), ('a', 499, 1)]);
    assert_eq!(
        log.model().row_data(0).unwrap().code,
        NoticeCode::Opened as i32
    );
    assert!(!log.model().row_data(499).unwrap().timestamp.is_empty());
}

struct Legacy {
    fail: bool,
}
impl family_tree_creator::presentation::ConverterPort for Legacy {
    fn is_legacy(&self, _: &Path) -> Result<bool, RepositoryError> {
        Ok(true)
    }
    fn convert(
        &self,
        _: &Path,
        _: &Path,
    ) -> Result<family_tree_creator::infrastructure::sqlite_v2::ConversionReport, RepositoryError>
    {
        use family_tree_creator::{
            domain::ConversionIssue, infrastructure::sqlite_v2::ConversionReport,
        };
        if self.fail {
            return Err(error());
        }
        Ok(ConversionReport {
            persons: 1,
            parentages: 0,
            unions: 0,
            union_participants: 0,
            visual_groups: 0,
            visual_group_members: 0,
            events: 0,
            event_participations: 0,
            media: 0,
            warnings: vec![ConversionIssue {
                code: "missing_photo".into(),
                entity: uuid::Uuid::nil(),
                field: "photo".into(),
                value: "private/secret.png".into(),
            }],
        })
    }
}
#[test]
fn legacy_conversion_opens_destination_and_exposes_only_safe_warning_counts() {
    let (c, _, dialogs) = setup();
    let before = snapshot(&c);
    *dialogs.open.borrow_mut() = Some("legacy.sqlite".into());
    *dialogs.save.borrow_mut() = Some("converted.sqlite".into());
    c.set_converter(Rc::new(Legacy { fail: true }));
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Discard),
        FileOutcome::Failed
    );
    assert_eq!(snapshot(&c), before);
    c.resolve_file_action(FileDecision::Cancel);
    c.set_converter(Rc::new(Legacy { fail: false }));
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    c.resolve_file_action(FileDecision::Discard);
    assert_eq!(c.document_path(), Some("converted.sqlite".into()));
    let notice = c.last_notice().unwrap();
    assert_eq!(notice.code, NoticeCode::Converted);
    assert_eq!(notice.warnings, 1);
    assert!(!format!("{notice:?}").contains("private"));
}

#[test]
fn real_missing_and_malformed_sqlite_do_not_replace_current_state_or_create_files() {
    use family_tree_creator::{
        infrastructure::sqlite_v2::SqliteDocumentRepository, presentation::SqliteConverter,
    };
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.sqlite");
    let malformed = dir.path().join("malformed.sqlite");
    std::fs::write(&malformed, b"not sqlite").unwrap();
    let c = AppController::new(DocumentSession::new(SqliteDocumentRepository::new()));
    let dialogs = Rc::new(Dialogs::default());
    c.set_file_dialogs(dialogs.clone());
    c.set_converter(Rc::new(SqliteConverter));
    c.new_person().unwrap();
    c.edit_person_name("retain me");
    let draft = c.editor();
    for path in [&missing, &malformed] {
        *dialogs.open.borrow_mut() = Some(path.clone());
        assert_eq!(c.open_file(), FileOutcome::Failed);
        assert_eq!(c.editor(), draft);
        assert_eq!(c.person_count(), 0);
        assert_eq!(c.document_path(), None);
    }
    assert!(!missing.exists());
    assert_eq!(std::fs::read(malformed).unwrap(), b"not sqlite");
}

#[test]
fn callbacks_localize_notices_and_preserve_pending_close_until_explicit_decision() {
    use family_tree_creator::presentation::MainWindow;
    use slint::ComponentHandle;
    let (c, repo, _) = setup();
    let window = MainWindow::new().unwrap();
    c.bind(&window);
    slint::select_bundled_translation("en").unwrap();
    repo.fail.set(true);
    window.invoke_file_save();
    assert_eq!(
        window.get_notice_text(),
        "Could not save the project. Your changes are still available."
    );
    slint::select_bundled_translation("ja").unwrap();
    assert_eq!(
        window.get_notice_text(),
        "プロジェクトを保存できませんでした。変更内容は保持されています。"
    );
    window
        .window()
        .dispatch_event(slint::platform::WindowEvent::CloseRequested);
    assert!(window.get_file_confirmation());
    window.invoke_file_close();
    window.invoke_file_resolved(2);
    assert!(!window.get_file_confirmation());
    assert!(c.editor().unwrap().is_dirty());
    repo.fail.set(false);
    window.invoke_file_save();
    assert_eq!(repo.saved.borrow().len(), 1);
    window.invoke_notice_dismissed();
    assert!(window.get_notice_text().is_empty());
    for text in [slint::platform::Key::Control.into(), "s".into()] {
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::KeyPressed { text });
    }
    for text in ["s".into(), slint::platform::Key::Control.into()] {
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
    }
    assert_eq!(
        repo.saved.borrow().len(),
        2,
        "Ctrl+S must reach the file action"
    );
    window.invoke_file_new();
    assert!(!window.get_editor_visible());
    assert!(window.get_person_form().name.is_empty());
    assert_eq!(window.get_people().row_count(), 0);
    c.report_settings_error(&error());
    assert!(!window.get_notice_text().contains("secret"));
    assert_eq!(c.last_notice().unwrap().code as i32, 11);
    slint::select_bundled_translation("en").unwrap();
}

#[test]
fn stale_editor_can_save_a_copy_or_reopen_the_newer_project() {
    use family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository;
    for keep_copy in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project.sqlite");
        let copy = dir.path().join("copy.sqlite");
        let repository = SqliteDocumentRepository::new();
        let mut document = TreeDocument::default();
        let id = document
            .apply(DomainCommand::AddPerson(PersonDraft::named("original")))
            .unwrap()
            .created[0];
        repository.save(&project, &document).unwrap();
        let c = AppController::new(
            DocumentSession::open(SqliteDocumentRepository::new(), &project).unwrap(),
        );
        let dialogs = Rc::new(Dialogs::default());
        c.set_file_dialogs(dialogs.clone());
        c.select_person(id).unwrap();
        c.edit_person_name("local");
        document.persons.get_mut(&id).unwrap().name = "external".into();
        repository.save(&project, &document).unwrap();

        assert_eq!(c.save_file(), FileOutcome::Failed);
        assert_eq!(c.last_notice().unwrap().code, NoticeCode::SaveConflict);
        assert_eq!(c.editor().unwrap().name, "local");
        assert!(c.editor().unwrap().is_dirty());
        assert_eq!(repository.load(&project).unwrap(), document);
        if keep_copy {
            *dialogs.save.borrow_mut() = Some(copy.clone());
            assert_eq!(c.save_as_file(), FileOutcome::Completed);
            assert_eq!(repository.load(&copy).unwrap().persons[&id].name, "local");
        } else {
            *dialogs.open.borrow_mut() = Some(project.clone());
            assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
            assert_eq!(
                c.resolve_file_action(FileDecision::Discard),
                FileOutcome::Completed
            );
            assert_eq!(c.relationship_document(), document);
        }
        assert_eq!(repository.load(&project).unwrap(), document);
    }
}

#[test]
fn invalid_secondary_editor_blocks_save_of_valid_person_draft() {
    let (c, repo, _) = setup();
    c.new_group().unwrap();
    c.edit_group(|e| {
        e.name = "group".into();
        e.has_color = true;
        e.rgb.red = "invalid".into();
    });
    let before = snapshot(&c);
    assert_eq!(c.save_file(), FileOutcome::Failed);
    assert_eq!(snapshot(&c), before);
    assert!(repo.saved.borrow().is_empty());
    assert_eq!(c.last_notice().unwrap().code, NoticeCode::ResolveEditors);
}

#[test]
fn cancelled_legacy_destination_and_failed_converted_load_preserve_everything() {
    let (c, repo, dialogs) = setup();
    let before = snapshot(&c);
    c.set_converter(Rc::new(Legacy { fail: false }));
    *dialogs.open.borrow_mut() = Some("old.sqlite".into());
    assert_eq!(c.open_file(), FileOutcome::Cancelled);
    assert_eq!(snapshot(&c), before);
    assert!(c.last_notice().is_none());
    *dialogs.save.borrow_mut() = Some("converted.sqlite".into());
    repo.fail.set(true);
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Failed
    );
    assert_eq!(snapshot(&c), before);
}

#[test]
fn repository_can_read_controller_and_reentrant_file_save_is_ignored() {
    let (c, repo, _) = setup();
    let copy = c.clone();
    *repo.inspect.borrow_mut() = Some(Rc::new(move || {
        assert_eq!(copy.person_count(), 1);
        assert_eq!(copy.editor().unwrap().name, "draft");
        assert_eq!(copy.save_file(), FileOutcome::Cancelled);
    }));
    assert_eq!(c.save_file(), FileOutcome::Completed);
    assert_eq!(repo.saved.borrow().len(), 1);
    repo.inspect.borrow_mut().take();
}

#[test]
fn dialog_failure_preserves_state_and_emits_a_safe_notice() {
    struct Broken;
    impl FileDialogPort for Broken {
        fn pick_open(&self) -> Result<Option<PathBuf>, RepositoryError> {
            Err(error())
        }
        fn pick_save(&self, _: Option<&Path>) -> Result<Option<PathBuf>, RepositoryError> {
            Err(error())
        }
    }
    let (c, _, _) = setup();
    let before = snapshot(&c);
    c.set_file_dialogs(Rc::new(Broken));
    assert_eq!(c.open_file(), FileOutcome::Failed);
    assert_eq!(snapshot(&c), before);
    assert_eq!(c.save_as_file(), FileOutcome::Failed);
    assert_eq!(snapshot(&c), before);
    assert_eq!(c.last_notice().unwrap().code, NoticeCode::DialogFailed);
}

#[test]
fn real_legacy_conversion_keeps_source_bytes_and_only_opens_valid_v2() {
    use family_tree_creator::{
        infrastructure::sqlite_v2::SqliteDocumentRepository, presentation::SqliteConverter,
    };
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("legacy.sqlite");
    let destination = dir.path().join("v2.sqlite");
    legacy_sqlite::create_empty(&source).unwrap();
    let original = std::fs::read(&source).unwrap();
    let c = AppController::new(DocumentSession::new(SqliteDocumentRepository::new()));
    let dialogs = Rc::new(Dialogs::default());
    *dialogs.open.borrow_mut() = Some(source.clone());
    *dialogs.save.borrow_mut() = Some(destination.clone());
    c.set_file_dialogs(dialogs);
    c.set_converter(Rc::new(SqliteConverter));
    c.new_person().unwrap();
    c.edit_person_name("retain until decision");
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Cancel),
        FileOutcome::Cancelled
    );
    assert!(
        !destination.exists(),
        "Cancel must not publish a converted copy"
    );
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Discard),
        FileOutcome::Completed
    );
    assert_eq!(c.document_path(), Some(destination.clone()));
    assert_eq!(original, std::fs::read(source).unwrap());
    assert!(SqliteDocumentRepository::new().load(&destination).is_ok());
}

fn older_v2_project(path: &Path) {
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .execute_batch(include_str!("../migrations/0001_initial.sql"))
        .unwrap();
    connection
        .execute_batch(
            "PRAGMA user_version = 1;
        INSERT INTO persons (id, name, gender, memo, position_x, position_y)
        VALUES ('00000000-0000-0000-0000-000000000001', 'Ancestor', 'unknown', '', 0, 0)",
        )
        .unwrap();
}

#[test]
fn older_v2_open_waits_for_the_decision_before_migrating() {
    use family_tree_creator::{
        infrastructure::sqlite_v2::SqliteDocumentRepository, presentation::SqliteConverter,
    };
    for choice in [
        FileDecision::Cancel,
        FileDecision::Discard,
        FileDecision::Save,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("older.sqlite");
        let saved_path = dir.path().join("saved.sqlite");
        older_v2_project(&path);
        let original = std::fs::read(&path).unwrap();
        let c = AppController::new(DocumentSession::new(SqliteDocumentRepository::new()));
        c.set_file_dialogs(Rc::new(Dialogs {
            open: RefCell::new(Some(path.clone())),
            save: RefCell::new(Some(saved_path.clone())),
        }));
        c.set_converter(Rc::new(SqliteConverter));
        c.new_person().unwrap();
        c.edit_person_name("Unsaved draft");
        let before = snapshot(&c);
        assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(std::fs::read(&path).unwrap() == original);
        let outcome = c.resolve_file_action(choice);
        if choice == FileDecision::Cancel {
            assert_eq!(outcome, FileOutcome::Cancelled);
            assert_eq!(snapshot(&c), before);
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
            assert!(std::fs::read(&path).unwrap() == original);
            continue;
        }
        assert_eq!(outcome, FileOutcome::Completed);
        assert_eq!(c.document_path().as_deref(), Some(path.as_path()));
        assert_eq!(
            c.relationship_document()
                .persons
                .values()
                .next()
                .unwrap()
                .name,
            "Ancestor"
        );
        assert_eq!(saved_path.exists(), choice == FileDecision::Save);
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|entry| entry != &path && entry != &saved_path)
            .collect();
        assert_eq!(backups.len(), 1);
        let version = |db| {
            rusqlite::Connection::open(db)
                .unwrap()
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(version(&backups[0]), 1);
        assert!(version(&path) > 1);
    }
}

#[test]
fn older_v2_failed_migration_keeps_the_saved_current_project_editable() {
    use family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository;

    let dir = tempfile::tempdir().unwrap();
    let current = dir.path().join("current.sqlite");
    let older = dir.path().join("older.sqlite");
    older_v2_project(&older);
    rusqlite::Connection::open(&older)
        .unwrap()
        .execute_batch("ALTER TABLE persons ADD COLUMN writing_mode TEXT")
        .unwrap();
    let repository = SqliteDocumentRepository::new();
    repository.save(&current, &TreeDocument::default()).unwrap();
    let c = AppController::new(DocumentSession::open(repository, &current).unwrap());
    c.set_file_dialogs(Rc::new(Dialogs {
        open: RefCell::new(Some(older)),
        ..Default::default()
    }));
    c.new_person().unwrap();
    c.edit_person_name("My new person");
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Failed
    );
    assert_eq!(c.last_notice().unwrap().code, NoticeCode::OpenFailed);
    assert_eq!(c.document_path().as_deref(), Some(current.as_path()));
    let saved = SqliteDocumentRepository::new().load(&current).unwrap();
    assert_eq!(c.relationship_document(), saved);
    c.resolve_file_action(FileDecision::Cancel);
    c.edit_person_name("Follow-up");
    assert_eq!(c.save_file(), FileOutcome::Completed);
    let updated = SqliteDocumentRepository::new().load(&current).unwrap();
    assert_eq!(updated.persons.len(), 1);
    assert_eq!(
        updated.persons[saved.persons.keys().next().unwrap()].name,
        "Follow-up"
    );
}

#[test]
fn older_v2_pending_open_cannot_be_overwritten_by_the_untitled_project() {
    use family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("older.sqlite");
    older_v2_project(&path);
    let original = std::fs::read(&path).unwrap();
    let c = AppController::new(DocumentSession::new(SqliteDocumentRepository::new()));
    c.set_file_dialogs(Rc::new(Dialogs {
        open: RefCell::new(Some(path.clone())),
        save: RefCell::new(Some(path.clone())),
    }));
    c.new_person().unwrap();
    c.edit_person_name("Unsaved draft");
    let before = snapshot(&c);
    assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        c.resolve_file_action(FileDecision::Save),
        FileOutcome::Failed
    );
    assert_eq!(c.last_notice().unwrap().code, NoticeCode::SaveFailed);
    assert_eq!(snapshot(&c), before);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert!(std::fs::read(&path).unwrap() == original);
}
