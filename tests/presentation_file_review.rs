use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{DomainCommand, PersonDraft, TreeDocument},
    infrastructure::sqlite_v2::{ConversionReport, SqliteDocumentRepository},
    presentation::{
        AppController, ConverterPort, DateKind, FileDecision, FileDialogPort, FileOutcome,
        MainWindow, SaveConflictDecision, SqliteConverter,
    },
};
use slint::{ComponentHandle, Model};
#[path = "support/legacy_sqlite.rs"]
mod legacy_sqlite;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

struct Dialogs {
    source: PathBuf,
    converted: PathBuf,
    current_save: Option<PathBuf>,
    photo: Option<PathBuf>,
}
impl FileDialogPort for Dialogs {
    fn pick_open(&self) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(Some(self.source.clone()))
    }
    fn pick_save(&self, _: Option<&Path>) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(self.current_save.clone())
    }
    fn pick_photo(&self) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(self.photo.clone())
    }
    fn pick_conversion_destination(&self, _: &Path) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(Some(self.converted.clone()))
    }
}
struct Repository {
    fail: bool,
    fail_load: bool,
    saved: Rc<Cell<bool>>,
}
impl DocumentRepository for Repository {
    fn load(&self, path: &Path) -> Result<TreeDocument, RepositoryError> {
        if self.fail_load {
            return Err(RepositoryError::InvalidPath {
                path: path.into(),
                detail: "injected converted load failure",
            });
        }
        SqliteDocumentRepository::new().load(path)
    }
    fn save(&self, path: &Path, doc: &TreeDocument) -> Result<(), RepositoryError> {
        self.save_as(None, path, doc)
    }
    fn save_as(
        &self,
        source: Option<&Path>,
        path: &Path,
        doc: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        if self.fail {
            return Err(RepositoryError::InvalidPath {
                path: path.into(),
                detail: "injected current save failure",
            });
        }
        SqliteDocumentRepository::new().save_as(source, path, doc)?;
        self.saved.set(true);
        Ok(())
    }
}
struct Converter {
    calls: Rc<Cell<usize>>,
    saved: Rc<Cell<bool>>,
}
impl ConverterPort for Converter {
    fn is_legacy(&self, path: &Path) -> Result<bool, RepositoryError> {
        SqliteConverter.is_legacy(path)
    }
    fn convert(&self, source: &Path, dest: &Path) -> Result<ConversionReport, RepositoryError> {
        self.calls.set(self.calls.get() + 1);
        // The real converter deliberately runs even if the save has not happened, so regressions
        // expose their filesystem side effect as well as the call count.
        let report = SqliteConverter.convert(source, dest)?;
        assert!(
            self.saved.get(),
            "conversion ran before the current save completed"
        );
        Ok(report)
    }
}
#[test]
fn legacy_destination_is_untouched_until_current_save_and_validation_complete() {
    for existing in [false, true] {
        for mode in [
            "cancel",
            "invalid",
            "failed-save",
            "failed-load",
            "save-source",
            "save-converted",
            "success",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let source = dir.path().join("legacy.sqlite");
            let converted = dir.path().join("converted.sqlite");
            let current = dir.path().join("current.sqlite");
            legacy_sqlite::create_empty(&source).unwrap();
            let source_bytes = std::fs::read(&source).unwrap();
            if existing {
                std::fs::write(&converted, b"existing destination must survive").unwrap();
            }
            let calls = Rc::new(Cell::new(0));
            let saved = Rc::new(Cell::new(false));
            let c = AppController::new(DocumentSession::new(Repository {
                fail: mode == "failed-save",
                fail_load: mode == "failed-load",
                saved: saved.clone(),
            }));
            let current_save = match mode {
                "cancel" => None,
                "save-source" => Some(source.clone()),
                "save-converted" => Some(converted.clone()),
                _ => Some(current.clone()),
            };
            c.set_file_dialogs(Rc::new(Dialogs {
                source: source.clone(),
                converted: converted.clone(),
                current_save,
                photo: None,
            }));
            c.set_converter(Rc::new(Converter {
                calls: calls.clone(),
                saved: saved.clone(),
            }));
            c.new_person().unwrap();
            c.edit_person_name("persisted edit");
            c.apply_person().unwrap();
            c.edit_person_name("unapplied edit");
            if mode == "invalid" {
                c.edit_person(|e| {
                    e.birth.kind = DateKind::Exact;
                    e.birth.year = "invalid".into();
                });
            }
            let before = (
                c.relationship_document(),
                c.editor(),
                c.document_path(),
                c.is_dirty(),
                c.selected_person(),
            );
            assert_eq!(c.open_file(), FileOutcome::NeedsConfirmation);
            assert_eq!(calls.get(), 0);
            let outcome = c.resolve_file_action(FileDecision::Save);
            if mode == "success" {
                assert_eq!(outcome, FileOutcome::Completed);
                assert_eq!(calls.get(), 1);
                assert_eq!(c.document_path(), Some(converted));
                assert_eq!(
                    SqliteDocumentRepository::new()
                        .load(&current)
                        .unwrap()
                        .persons
                        .values()
                        .next()
                        .unwrap()
                        .name,
                    "unapplied edit"
                );
            } else if mode == "failed-load" {
                assert_eq!(outcome, FileOutcome::Failed);
                assert_eq!(calls.get(), 1);
                assert!(saved.get());
                assert!(current.exists());
                assert!(SqliteDocumentRepository::new().load(&converted).is_ok());
                assert_eq!(
                    (
                        c.relationship_document(),
                        c.editor(),
                        c.document_path(),
                        c.is_dirty(),
                        c.selected_person()
                    ),
                    before
                );
            } else {
                assert_eq!(
                    outcome,
                    if mode == "cancel" {
                        FileOutcome::Cancelled
                    } else {
                        FileOutcome::Failed
                    }
                );
                assert_eq!(calls.get(), 0);
                assert!(!saved.get());
                assert!(!current.exists());
                assert_eq!(
                    (
                        c.relationship_document(),
                        c.editor(),
                        c.document_path(),
                        c.is_dirty(),
                        c.selected_person()
                    ),
                    before
                );
                if existing {
                    assert_eq!(
                        std::fs::read(converted).unwrap(),
                        b"existing destination must survive"
                    );
                } else {
                    assert!(!converted.exists());
                }
            }
            assert_eq!(std::fs::read(source).unwrap(), source_bytes);
        }
    }
}

#[test]
fn a_conflicted_photo_draft_can_be_saved_to_a_separate_project() {
    let directory = tempfile::tempdir().unwrap();
    let original = directory.path().join("original.sqlite");
    let copy = directory.path().join("copy.sqlite");
    let portrait = directory.path().join("portrait.png");
    image::DynamicImage::new_rgba8(1, 1)
        .save(&portrait)
        .unwrap();
    let expected_image = std::fs::read(&portrait).unwrap();
    let repository = SqliteDocumentRepository::new();
    let mut initial = TreeDocument::default();
    let person = initial
        .apply(DomainCommand::AddPerson(PersonDraft::named("First")))
        .unwrap()
        .created[0];
    repository.save(&original, &initial).unwrap();
    let controller = AppController::new(
        DocumentSession::open(SqliteDocumentRepository::new(), &original).unwrap(),
    );
    controller.set_file_dialogs(Rc::new(Dialogs {
        source: original.clone(),
        converted: directory.path().join("converted.sqlite"),
        current_save: Some(copy.clone()),
        photo: Some(portrait),
    }));
    controller.select_person(person).unwrap();
    controller.edit_person_name("Local edit");
    assert_eq!(controller.import_editor_photo(), FileOutcome::Completed);

    let mut external = DocumentSession::open(SqliteDocumentRepository::new(), &original).unwrap();
    external
        .apply(DomainCommand::AddPerson(PersonDraft::named(
            "Added elsewhere",
        )))
        .unwrap();
    external.save().unwrap();
    assert_eq!(controller.save_file(), FileOutcome::Failed);
    assert_eq!(
        controller.document_path().as_deref(),
        Some(original.as_path())
    );
    assert_eq!(controller.relationship_document(), initial);
    assert_eq!(controller.editor().unwrap().name, "Local edit");
    assert_eq!(repository.load(&original).unwrap(), *external.document());

    assert_eq!(
        controller.resolve_save_conflict(SaveConflictDecision::KeepEditing),
        FileOutcome::Cancelled
    );
    assert_eq!(controller.editor().unwrap().name, "Local edit");
    assert_eq!(controller.save_file(), FileOutcome::Failed);
    assert_eq!(
        controller.resolve_save_conflict(SaveConflictDecision::SaveAs),
        FileOutcome::Completed
    );
    assert_eq!(controller.document_path().as_deref(), Some(copy.as_path()));
    assert_eq!(repository.load(&original).unwrap(), *external.document());
    let copied = repository.load(&copy).unwrap();
    assert_eq!(copied.persons.len(), 1);
    let edited = &copied.persons[&person];
    assert_eq!(edited.name, "Local edit");
    assert_eq!(copied.media.len(), 1);
    assert_eq!(
        copied.media[&edited.photo_id.unwrap()].bytes.as_ref(),
        expected_image
    );

    let mut external_copy = DocumentSession::open(SqliteDocumentRepository::new(), &copy).unwrap();
    external_copy
        .apply(DomainCommand::AddPerson(PersonDraft::named("New in copy")))
        .unwrap();
    external_copy.save().unwrap();
    controller.edit_person_name("Discard this edit on reload");
    assert_eq!(controller.new_file(), FileOutcome::NeedsConfirmation);
    assert_eq!(
        controller.resolve_file_action(FileDecision::Save),
        FileOutcome::Failed
    );
    assert_eq!(
        controller.resolve_save_conflict(SaveConflictDecision::Reload),
        FileOutcome::Completed
    );
    assert_eq!(controller.document_path().as_deref(), Some(copy.as_path()));
    assert_eq!(
        controller.relationship_document(),
        *external_copy.document()
    );
    assert!(!controller.is_dirty());
    assert_eq!(
        controller.resolve_file_action(FileDecision::Discard),
        FileOutcome::Cancelled
    );
}

fn press(window: &MainWindow, key: &str, shift: bool) {
    use slint::platform::{Key, WindowEvent};
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    if shift {
        window.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Shift.into(),
        });
    }
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    if shift {
        window.window().dispatch_event(WindowEvent::KeyReleased {
            text: Key::Shift.into(),
        });
    }
    window.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
}
#[test]
fn uppercase_and_shifted_shortcuts_dispatch_each_action_exactly_once() {
    let window = MainWindow::new().unwrap();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let out = calls.clone();
    window.on_file_new(move || out.borrow_mut().push(0));
    let out = calls.clone();
    window.on_file_open(move || out.borrow_mut().push(1));
    let out = calls.clone();
    window.on_file_save(move || out.borrow_mut().push(2));
    let out = calls.clone();
    window.on_file_save_as(move || out.borrow_mut().push(3));
    let out = calls.clone();
    window.on_file_close(move || out.borrow_mut().push(4));
    for (key, shift) in [
        ("S", true),
        ("N", false),
        ("O", false),
        ("S", false),
        ("s", false),
    ] {
        press(&window, key, shift);
    }
    assert_eq!(&*calls.borrow(), &[3, 0, 1, 2, 2]);
    slint::select_bundled_translation("en").unwrap();
    assert_eq!(
        window
            .get_file_menu_labels()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
        ["New", "Open", "Save", "Save as", "Close"]
    );
    assert!(window.get_file_menu_enabled());
    for index in 0..5 {
        window.invoke_file_menu_selected(index);
    }
    assert_eq!(&*calls.borrow(), &[3, 0, 1, 2, 2, 0, 1, 2, 3, 4]);
    window.set_file_confirmation(true);
    assert!(!window.get_file_menu_enabled());
    for index in 0..5 {
        window.invoke_file_menu_selected(index);
    }
    press(&window, "S", false);
    assert_eq!(calls.borrow().len(), 10);
}
