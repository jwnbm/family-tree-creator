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
