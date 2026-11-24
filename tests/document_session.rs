use std::{
    cell::RefCell,
    error::Error,
    path::{Path, PathBuf},
    rc::Rc,
};

use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError, SessionError},
    domain::{DomainCommand, DomainError, ParentageKind, PersonDraft, TreeDocument},
};

#[derive(Debug, Clone, PartialEq)]
enum Operation {
    Load(PathBuf),
    Save {
        path: PathBuf,
        document: TreeDocument,
    },
    SaveAs {
        source: Option<PathBuf>,
        destination: PathBuf,
        document: TreeDocument,
    },
}

#[derive(Default)]
struct FakeRepositoryState {
    document_to_load: TreeDocument,
    fail_next_load: bool,
    fail_next_save: bool,
    fail_next_save_as: bool,
    operations: Vec<Operation>,
}

#[derive(Clone, Default)]
struct FakeRepository {
    state: Rc<RefCell<FakeRepositoryState>>,
}

impl FakeRepository {
    fn fail_next_load(&self) {
        self.state.borrow_mut().fail_next_load = true;
    }

    fn fail_next_save(&self) {
        self.state.borrow_mut().fail_next_save = true;
    }

    fn fail_next_save_as(&self) {
        self.state.borrow_mut().fail_next_save_as = true;
    }

    fn operations(&self) -> Vec<Operation> {
        self.state.borrow().operations.clone()
    }
}

impl DocumentRepository for FakeRepository {
    fn load(&self, path: &Path) -> Result<TreeDocument, RepositoryError> {
        let mut state = self.state.borrow_mut();
        state.operations.push(Operation::Load(path.to_path_buf()));
        if state.fail_next_load {
            state.fail_next_load = false;
            return Err(repository_error(path));
        }
        Ok(state.document_to_load.clone())
    }

    fn save(&self, path: &Path, document: &TreeDocument) -> Result<(), RepositoryError> {
        let mut state = self.state.borrow_mut();
        state.operations.push(Operation::Save {
            path: path.to_path_buf(),
            document: document.clone(),
        });
        if state.fail_next_save {
            state.fail_next_save = false;
            return Err(repository_error(path));
        }
        Ok(())
    }

    fn save_as(
        &self,
        source: Option<&Path>,
        destination: &Path,
        document: &TreeDocument,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.borrow_mut();
        state.operations.push(Operation::SaveAs {
            source: source.map(Path::to_path_buf),
            destination: destination.to_path_buf(),
            document: document.clone(),
        });
        if state.fail_next_save_as {
            state.fail_next_save_as = false;
            return Err(repository_error(destination));
        }
        Ok(())
    }
}

fn repository_error(path: &Path) -> RepositoryError {
    RepositoryError::InvalidPath {
        path: path.to_path_buf(),
        detail: "fake repository failure",
    }
}

fn add_person(name: &str) -> DomainCommand {
    DomainCommand::AddPerson(PersonDraft::named(name))
}

#[test]
fn stale_session_cannot_overwrite_a_newer_save_through_the_original_or_a_hard_link() {
    use family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository;

    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project.sqlite");
    let alias = dir.path().join("alias.sqlite");
    let copy = dir.path().join("copy.sqlite");
    let repository = SqliteDocumentRepository::new();
    let mut first = DocumentSession::new(SqliteDocumentRepository::new());
    first.save_as(&project).unwrap();
    let mut second = DocumentSession::open(SqliteDocumentRepository::new(), &project).unwrap();
    std::fs::hard_link(&project, &alias).unwrap();
    first.apply(add_person("first")).unwrap();
    first.save().unwrap();
    second.apply(add_person("second")).unwrap();

    assert!(matches!(
        second.save(),
        Err(SessionError::Repository(
            RepositoryError::SaveConflict { .. }
        ))
    ));
    assert!(matches!(
        second.save_as(&alias),
        Err(SessionError::Repository(
            RepositoryError::SaveConflict { .. }
        ))
    ));
    assert_eq!(second.path(), Some(project.as_path()));
    assert!(second.is_dirty());
    assert_eq!(repository.load(&project).unwrap(), *first.document());
    assert_eq!(repository.load(&alias).unwrap(), *first.document());
    second.save_as(&copy).unwrap();
    second.apply(add_person("third")).unwrap();
    second.save().unwrap();
    assert_eq!(repository.load(&copy).unwrap(), *second.document());
    assert_eq!(repository.load(&project).unwrap(), *first.document());
}

#[test]
fn simultaneous_saves_from_the_same_snapshot_have_one_winner() {
    use family_tree_creator::infrastructure::sqlite_v2::SqliteDocumentRepository;
    use std::{sync::Barrier, thread};

    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project.sqlite");
    let repository = SqliteDocumentRepository::new();
    repository.save(&project, &TreeDocument::default()).unwrap();
    let ready = Barrier::new(2);
    let write = |name| {
        let mut session = DocumentSession::open(SqliteDocumentRepository::new(), &project).unwrap();
        session.apply(add_person(name)).unwrap();
        ready.wait();
        let saved = match session.save() {
            Ok(()) => true,
            Err(SessionError::Repository(RepositoryError::SaveConflict { .. })) => false,
            Err(error) => panic!("unexpected save failure: {error}"),
        };
        (name, saved)
    };
    let results = thread::scope(|scope| {
        let first = scope.spawn(|| write("first"));
        let second = scope.spawn(|| write("second"));
        [first.join().unwrap(), second.join().unwrap()]
    });
    let winners: Vec<_> = results
        .into_iter()
        .filter_map(|(name, saved)| saved.then_some(name))
        .collect();
    assert_eq!(winners.len(), 1);
    let persisted = repository.load(&project).unwrap();
    assert_eq!(persisted.persons.len(), 1);
    assert_eq!(persisted.persons.values().next().unwrap().name, winners[0]);
}

fn add_parentage(parent: uuid::Uuid, child: uuid::Uuid) -> DomainCommand {
    DomainCommand::AddParentage {
        parent,
        child,
        kind: ParentageKind::Biological,
        note: "verified relationship".to_owned(),
        union: None,
    }
}

fn document_with_parentage() -> (TreeDocument, uuid::Uuid, uuid::Uuid) {
    let mut document = TreeDocument::default();
    let parent = document.apply(add_person("Parent")).unwrap().created[0];
    let child = document.apply(add_person("Child")).unwrap().created[0];
    document.apply(add_parentage(parent, child)).unwrap();
    (document, parent, child)
}

#[test]
fn undo_redo_restores_document_and_ids() {
    let mut session = DocumentSession::new(FakeRepository::default());
    let id = session.apply(add_person("神・人物")).unwrap().created[0];
    let expected = session.document().clone();
    let revision = session.revision();
    assert!(session.undo());
    assert_eq!(session.document(), &TreeDocument::default());
    assert!(!session.is_dirty());
    assert!(session.revision() > revision);
    assert!(session.redo());
    assert_eq!(session.document(), &expected);
    assert!(session.document().persons.contains_key(&id));
}

#[test]
fn transaction_is_one_history_entry() {
    let mut session = DocumentSession::new(FakeRepository::default());
    session
        .transact(|tx| -> Result<(), DomainError> {
            tx.apply(add_person("A"))?;
            tx.apply(add_person("B"))?;
            Ok(())
        })
        .unwrap();
    assert!(session.undo());
    assert!(session.document().persons.is_empty());
    assert!(!session.can_undo());
    assert!(session.redo());
    assert_eq!(session.document().persons.len(), 2);
}

#[test]
fn failed_and_noop_edits_preserve_redo() {
    let mut session = DocumentSession::new(FakeRepository::default());
    session.apply(add_person("A")).unwrap();
    session.undo();
    let revision = session.revision();
    assert!(
        session
            .apply(DomainCommand::RemovePerson(uuid::Uuid::nil()))
            .is_err()
    );
    session
        .transact(|_| -> Result<(), DomainError> { Ok(()) })
        .unwrap();
    assert!(session.can_redo());
    assert_eq!(session.revision(), revision);
    session.apply(add_person("B")).unwrap();
    assert!(!session.can_redo());
}

#[test]
fn saved_baseline_survives_eviction_and_branching() {
    let mut session = DocumentSession::new(FakeRepository::default());
    session.save_as("history.sqlite").unwrap();
    for i in 0..101 {
        session.apply(add_person(&format!("P{i}"))).unwrap();
    }
    for _ in 0..100 {
        assert!(session.undo());
    }
    assert!(!session.undo());
    assert_eq!(session.document().persons.len(), 1);
    assert!(session.is_dirty());
    session.apply(add_person("branch")).unwrap();
    assert!(!session.can_redo());
}

#[test]
fn same_content_via_new_branch_is_clean() {
    let mut session = DocumentSession::new(FakeRepository::default());
    let id = session.apply(add_person("A")).unwrap().created[0];
    session.save_as("history.sqlite").unwrap();
    session
        .apply(DomainCommand::UpdatePerson {
            id,
            draft: PersonDraft::named("B"),
        })
        .unwrap();
    session
        .apply(DomainCommand::UpdatePerson {
            id,
            draft: PersonDraft::named("A"),
        })
        .unwrap();
    assert!(!session.is_dirty());
    assert!(session.can_undo());
}

#[test]
fn undo_deletion_restores_related_records_and_photo() {
    use family_tree_creator::domain::{
        EventDraft, EventLineDirection, MediaDraft, UnionDraft, VisualGroupDraft,
    };
    let repo = FakeRepository::default();
    let (mut doc, parent, child) = document_with_parentage();
    let media = doc
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "photo.png",
            "image/png",
            vec![1, 2, 3],
        )))
        .unwrap()
        .created[0];
    doc.persons.get_mut(&child).unwrap().photo_id = Some(media);
    let group = doc
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named("G")))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddVisualGroupMember {
        group,
        person: child,
    })
    .unwrap();
    let event = doc
        .apply(DomainCommand::AddEvent(EventDraft::named("E")))
        .unwrap()
        .created[0];
    doc.apply(DomainCommand::AddEventParticipation {
        event,
        person: child,
        direction: EventLineDirection::Line,
        note: "N".into(),
    })
    .unwrap();
    let union = doc
        .apply(DomainCommand::AddUnion(UnionDraft::named("U")))
        .unwrap()
        .created[0];
    for person in [parent, child] {
        doc.apply(DomainCommand::AddUnionParticipant { union, person })
            .unwrap();
    }
    repo.state.borrow_mut().document_to_load = doc.clone();
    let mut session = DocumentSession::open(repo, "test.sqlite").unwrap();
    session.apply(DomainCommand::RemovePerson(child)).unwrap();
    assert!(!session.document().persons.contains_key(&child));
    assert!(session.undo());
    assert_eq!(session.document(), &doc);
    assert!(session.redo());
    assert!(!session.document().persons.contains_key(&child));
}

#[test]
fn failed_save_and_save_as_preserve_both_history_directions() {
    let repository = FakeRepository::default();
    let mut session = DocumentSession::new(repository.clone());
    session.apply(add_person("A")).unwrap();
    session.save_as("original.sqlite").unwrap();
    let saved = session.document().clone();
    session.apply(add_person("B")).unwrap();
    let next = session.document().clone();
    session.undo();
    let revision = session.revision();
    repository.fail_next_save();
    assert!(session.save().is_err());
    repository.fail_next_save_as();
    assert!(session.save_as("other.sqlite").is_err());
    assert_eq!(session.path(), Some(Path::new("original.sqlite")));
    assert_eq!(session.revision(), revision);
    assert_eq!(session.document(), &saved);
    assert!(!session.is_dirty());
    assert!(session.can_undo());
    assert!(session.can_redo());
    assert!(session.undo());
    assert!(session.document().persons.is_empty());
    assert!(session.redo());
    assert_eq!(session.document(), &saved);
    assert!(session.redo());
    assert_eq!(session.document(), &next);
}

#[test]
fn save_preserves_undo_and_clean_marker() {
    let mut session = DocumentSession::new(FakeRepository::default());
    session.apply(add_person("A")).unwrap();
    session.save_as("new.sqlite").unwrap();
    assert!(session.can_undo());
    assert!(session.undo());
    assert!(session.is_dirty());
    assert_eq!(session.path(), Some(Path::new("new.sqlite")));
    assert!(session.redo());
    assert!(!session.is_dirty());
}

#[test]
fn open_loads_document_records_path_and_starts_clean() {
    let repository = FakeRepository::default();
    let mut loaded = TreeDocument::default();
    loaded.apply(add_person("Loaded")).unwrap();
    repository.state.borrow_mut().document_to_load = loaded.clone();
    let path = PathBuf::from("opened.sqlite");

    let session = DocumentSession::open(repository.clone(), &path).unwrap();

    assert_eq!(session.document(), &loaded);
    assert_eq!(session.path(), Some(path.as_path()));
    assert!(!session.is_dirty());
    assert_eq!(repository.operations(), vec![Operation::Load(path)]);
}

#[test]
fn open_failure_keeps_repository_error_as_the_source() {
    let repository = FakeRepository::default();
    repository.fail_next_load();
    let path = PathBuf::from("missing.sqlite");

    let error = match DocumentSession::open(repository.clone(), &path) {
        Err(error) => error,
        Ok(_) => panic!("opening after a configured load failure must fail"),
    };

    assert!(matches!(error, SessionError::Repository(_)));
    assert!(
        error
            .source()
            .is_some_and(|source| source.is::<RepositoryError>())
    );
    assert_eq!(repository.operations(), vec![Operation::Load(path)]);
}

#[test]
fn successful_apply_changes_document_and_marks_session_dirty() {
    let repository = FakeRepository::default();
    let mut session = DocumentSession::new(repository);

    let change = session.apply(add_person("Ada")).unwrap();

    assert_eq!(change.created.len(), 1);
    assert_eq!(session.document().persons.len(), 1);
    assert!(session.is_dirty());
    assert_eq!(session.path(), None);
}

#[test]
fn failed_apply_preserves_document_path_and_dirty_state() {
    let repository = FakeRepository::default();
    let path = PathBuf::from("opened.sqlite");
    let mut session = DocumentSession::open(repository, &path).unwrap();
    let before = session.document().clone();

    let error = session
        .apply(DomainCommand::RemovePerson(uuid::Uuid::new_v4()))
        .unwrap_err();

    assert!(matches!(
        error,
        SessionError::Domain(DomainError::MissingEntity { .. })
    ));
    assert!(
        error
            .source()
            .is_some_and(|source| source.is::<DomainError>())
    );
    assert_eq!(session.document(), &before);
    assert_eq!(session.path(), Some(path.as_path()));
    assert!(!session.is_dirty());
}

#[test]
fn failed_apply_is_atomic_for_clean_and_dirty_sessions_after_relation_validation() {
    let repository = FakeRepository::default();
    let path = PathBuf::from("opened.sqlite");
    let (loaded, parent, child) = document_with_parentage();
    repository.state.borrow_mut().document_to_load = loaded;
    let mut clean_session = DocumentSession::open(repository, &path).unwrap();
    let clean_before = clean_session.document().clone();

    let clean_error = clean_session
        .apply(add_parentage(parent, child))
        .unwrap_err();

    assert!(matches!(
        clean_error,
        SessionError::Domain(DomainError::DuplicateRelation {
            relation: "parentage"
        })
    ));
    assert_eq!(clean_session.document(), &clean_before);
    assert_eq!(clean_session.path(), Some(path.as_path()));
    assert!(!clean_session.is_dirty());

    let repository = FakeRepository::default();
    let mut dirty_session = DocumentSession::new(repository);
    let parent = dirty_session.apply(add_person("Parent")).unwrap().created[0];
    let child = dirty_session.apply(add_person("Child")).unwrap().created[0];
    dirty_session.apply(add_parentage(parent, child)).unwrap();
    let dirty_before = dirty_session.document().clone();

    let dirty_error = dirty_session
        .apply(add_parentage(parent, child))
        .unwrap_err();

    assert!(matches!(
        dirty_error,
        SessionError::Domain(DomainError::DuplicateRelation {
            relation: "parentage"
        })
    ));
    assert_eq!(dirty_session.document(), &dirty_before);
    assert_eq!(dirty_session.path(), None);
    assert!(dirty_session.is_dirty());
}

#[test]
fn save_without_a_path_returns_an_explicit_error_without_changing_the_session() {
    let repository = FakeRepository::default();
    let mut session = DocumentSession::new(repository.clone());
    session.apply(add_person("Unsaved")).unwrap();
    let before = session.document().clone();

    let error = session.save().unwrap_err();

    assert!(matches!(error, SessionError::MissingPath));
    assert!(error.source().is_none());
    assert_eq!(session.document(), &before);
    assert_eq!(session.path(), None);
    assert!(session.is_dirty());
    assert!(repository.operations().is_empty());
}

#[test]
fn failed_save_preserves_the_dirty_document_and_current_path() {
    let repository = FakeRepository::default();
    let path = PathBuf::from("current.sqlite");
    let mut session = DocumentSession::open(repository.clone(), &path).unwrap();
    session.apply(add_person("Ada")).unwrap();
    let before = session.document().clone();
    repository.fail_next_save();

    let error = session.save().unwrap_err();

    match error {
        SessionError::Repository(RepositoryError::InvalidPath {
            path: error_path,
            detail,
        }) => {
            assert_eq!(error_path, path);
            assert_eq!(detail, "fake repository failure");
        }
        other => panic!("expected the fake repository's InvalidPath error, got {other:?}"),
    }
    assert_eq!(session.document(), &before);
    assert_eq!(session.path(), Some(path.as_path()));
    assert!(session.is_dirty());
    assert_eq!(
        repository.operations(),
        vec![
            Operation::Load(path.clone()),
            Operation::Save {
                path,
                document: before,
            },
        ]
    );
}

#[test]
fn failed_save_from_a_clean_session_preserves_clean_state() {
    let repository = FakeRepository::default();
    let path = PathBuf::from("current.sqlite");
    let mut session = DocumentSession::open(repository.clone(), &path).unwrap();
    let before = session.document().clone();
    repository.fail_next_save();

    let error = session.save().unwrap_err();

    assert!(matches!(error, SessionError::Repository(_)));
    assert_eq!(session.document(), &before);
    assert_eq!(session.path(), Some(path.as_path()));
    assert!(!session.is_dirty());
}

#[test]
fn successful_and_repeated_save_persist_current_document_and_leave_session_clean() {
    let repository = FakeRepository::default();
    let path = PathBuf::from("current.sqlite");
    let mut session = DocumentSession::open(repository.clone(), &path).unwrap();
    session.apply(add_person("Ada")).unwrap();
    let current = session.document().clone();

    session.save().unwrap();
    session.save().unwrap();

    assert_eq!(session.document(), &current);
    assert_eq!(session.path(), Some(path.as_path()));
    assert!(!session.is_dirty());
    assert_eq!(
        repository.operations(),
        vec![
            Operation::Load(path.clone()),
            Operation::Save {
                path: path.clone(),
                document: current.clone(),
            },
            Operation::Save {
                path,
                document: current,
            },
        ]
    );
}

#[test]
fn failed_save_as_preserves_source_path_and_dirty_document() {
    let repository = FakeRepository::default();
    let source = PathBuf::from("current.sqlite");
    let destination = PathBuf::from("copy.sqlite");
    let mut session = DocumentSession::open(repository.clone(), &source).unwrap();
    session.apply(add_person("Ada")).unwrap();
    let before = session.document().clone();
    repository.fail_next_save_as();

    let error = session.save_as(&destination).unwrap_err();

    match error {
        SessionError::Repository(RepositoryError::InvalidPath {
            path: error_path,
            detail,
        }) => {
            assert_eq!(error_path, destination);
            assert_eq!(detail, "fake repository failure");
        }
        other => panic!("expected the fake repository's InvalidPath error, got {other:?}"),
    }
    assert_eq!(session.document(), &before);
    assert_eq!(session.path(), Some(source.as_path()));
    assert!(session.is_dirty());
    assert_eq!(
        repository.operations(),
        vec![
            Operation::Load(source.clone()),
            Operation::SaveAs {
                source: Some(source),
                destination,
                document: before,
            },
        ]
    );
}

#[test]
fn failed_save_as_from_a_clean_session_preserves_clean_state() {
    let repository = FakeRepository::default();
    let source = PathBuf::from("current.sqlite");
    let destination = PathBuf::from("copy.sqlite");
    let mut session = DocumentSession::open(repository.clone(), &source).unwrap();
    let before = session.document().clone();
    repository.fail_next_save_as();

    let error = session.save_as(&destination).unwrap_err();

    assert!(matches!(error, SessionError::Repository(_)));
    assert_eq!(session.document(), &before);
    assert_eq!(session.path(), Some(source.as_path()));
    assert!(!session.is_dirty());
}

#[test]
fn successful_save_as_uses_unsaved_edits_then_updates_path_and_clears_dirty_state() {
    let repository = FakeRepository::default();
    let destination = PathBuf::from("new.sqlite");
    let mut session = DocumentSession::new(repository.clone());
    session.apply(add_person("Unsaved Ada")).unwrap();
    let current = session.document().clone();

    session.save_as(&destination).unwrap();

    assert_eq!(session.document(), &current);
    assert_eq!(session.path(), Some(destination.as_path()));
    assert!(!session.is_dirty());
    assert_eq!(
        repository.operations(),
        vec![Operation::SaveAs {
            source: None,
            destination,
            document: current,
        }]
    );
}

#[test]
fn successful_save_as_from_an_open_session_allows_the_same_source_and_destination() {
    let repository = FakeRepository::default();
    let path = PathBuf::from("current.sqlite");
    let mut loaded = TreeDocument::default();
    loaded.apply(add_person("Loaded Ada")).unwrap();
    repository.state.borrow_mut().document_to_load = loaded.clone();
    let mut session = DocumentSession::open(repository.clone(), &path).unwrap();

    session.save_as(&path).unwrap();

    assert_eq!(session.document(), &loaded);
    assert_eq!(session.path(), Some(path.as_path()));
    assert!(!session.is_dirty());
    assert_eq!(
        repository.operations(),
        vec![
            Operation::Load(path.clone()),
            Operation::SaveAs {
                source: Some(path.clone()),
                destination: path,
                document: loaded,
            },
        ]
    );
}
