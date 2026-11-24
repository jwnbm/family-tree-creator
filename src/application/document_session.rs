use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use thiserror::Error;

use crate::{
    application::{DocumentRepository, RepositoryError},
    domain::{ChangeSet, DomainCommand, DomainError, TreeDocument},
};

/// Application state for the document currently being edited.
pub struct DocumentSession<R> {
    repository: Rc<R>,
    document: TreeDocument,
    path: Option<PathBuf>,
    history: super::document_history::DocumentHistory,
    revision: u64,
}

impl<R: DocumentRepository> DocumentSession<R> {
    /// Starts a new, untitled document backed by `repository`.
    pub fn new(repository: R) -> Self {
        Self {
            repository: Rc::new(repository),
            document: TreeDocument::default(),
            path: None,
            history: super::document_history::DocumentHistory::new(TreeDocument::default()),
            revision: 0,
        }
    }

    /// Opens the document at `path` and starts its session in a clean state.
    pub fn open(repository: R, path: impl AsRef<Path>) -> Result<Self, SessionError> {
        let path = path.as_ref();
        let document = repository.load(path)?;
        Ok(Self {
            repository: Rc::new(repository),
            history: super::document_history::DocumentHistory::new(document.clone()),
            document,
            path: Some(path.to_path_buf()),
            revision: 0,
        })
    }

    /// Applies a domain command and records a successful change as unsaved.
    ///
    /// Commands run against a clone so a future fallible command cannot partially mutate this
    /// session. Media buffers use shared immutable ownership, so this clone copies document
    /// structure without copying embedded photo bytes.
    pub fn apply(&mut self, command: DomainCommand) -> Result<ChangeSet, SessionError> {
        let mut candidate = self.document.clone();
        let change = candidate.apply(command)?;
        self.commit_candidate(candidate);
        Ok(change)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether a previous document snapshot is available.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    /// Whether an undone document snapshot is available.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Restore the previous document, returning false when history is empty.
    pub fn undo(&mut self) -> bool {
        let Some(document) = self.history.undo(&self.document) else {
            return false;
        };
        self.document = document;
        self.revision += 1;
        true
    }

    /// Restore the next document without changing its IDs or save path.
    pub fn redo(&mut self) -> bool {
        let Some(document) = self.history.redo(&self.document) else {
            return false;
        };
        self.document = document;
        self.revision += 1;
        true
    }

    pub(crate) fn commit_candidate(&mut self, document: TreeDocument) -> bool {
        if !self.history.record(&self.document, &document) {
            return false;
        }
        self.document = document;
        self.revision += 1;
        tracing::info!(target: "document_session", "document changes applied");
        true
    }

    pub(crate) fn repository(&self) -> Rc<R> {
        self.repository.clone()
    }

    pub(crate) fn saved_document(&self) -> Rc<TreeDocument> {
        self.history.saved.clone()
    }

    /// Replace the document after New/Open succeeds and start a fresh history.
    pub(crate) fn publish(&mut self, document: TreeDocument, path: Option<PathBuf>) {
        self.history = super::document_history::DocumentHistory::new(document.clone());
        self.document = document;
        self.path = path;
        self.revision += 1;
    }

    /// Adopt a persisted candidate without clearing the editing history.
    pub(crate) fn publish_saved(&mut self, document: TreeDocument, path: PathBuf) {
        self.commit_candidate(document);
        self.path = Some(path);
        self.history.mark_saved(&self.document);
    }

    /// Runs dependent domain commands on isolated state and publishes only a complete result.
    /// The transaction exposes commands and read access, never mutable document access.
    pub fn transact<T, E>(
        &mut self,
        run: impl FnOnce(&mut CommandTransaction) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut transaction = CommandTransaction::new(&self.document);
        let result = run(&mut transaction)?;
        self.commit_candidate(transaction.document);
        Ok(result)
    }

    /// Saves the current document to its existing path.
    pub fn save(&mut self) -> Result<(), SessionError> {
        let path = self.path.as_deref().ok_or(SessionError::MissingPath)?;
        self.repository
            .save_edits(path, None, &self.history.saved, &self.document)?;
        self.history.mark_saved(&self.document);
        Ok(())
    }

    /// Saves the current document to a new path and adopts that path on success.
    pub fn save_as(&mut self, destination: impl AsRef<Path>) -> Result<(), SessionError> {
        let destination = destination.as_ref();
        match self.path.as_deref() {
            Some(path) => self.repository.save_edits(
                path,
                Some(destination),
                &self.history.saved,
                &self.document,
            )?,
            None => self.repository.save_as(None, destination, &self.document)?,
        }
        self.path = Some(destination.to_path_buf());
        self.history.mark_saved(&self.document);
        Ok(())
    }

    /// Returns whether the document has changed since its last successful save or open.
    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty(&self.document)
    }

    /// Returns the current document without allowing mutation outside [`Self::apply`].
    pub fn document(&self) -> &TreeDocument {
        &self.document
    }

    /// Returns the current save path, if the session has one.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

pub struct CommandTransaction {
    document: TreeDocument,
}
impl CommandTransaction {
    pub fn new(document: &TreeDocument) -> Self {
        Self {
            document: document.clone(),
        }
    }
    pub fn document(&self) -> &TreeDocument {
        &self.document
    }
    pub fn apply(&mut self, command: DomainCommand) -> Result<ChangeSet, DomainError> {
        self.document.apply(command)
    }
}

/// Errors raised while editing or persisting a document session.
#[derive(Debug, Error)]
pub enum SessionError {
    #[error("domain command failed: {0}")]
    Domain(#[from] DomainError),
    #[error("document repository operation failed: {0}")]
    Repository(#[from] RepositoryError),
    #[error("cannot save an untitled document without a path")]
    MissingPath,
}

#[cfg(test)]
mod history_save_tests {
    use super::*;
    use crate::{domain::PersonDraft, infrastructure::sqlite_v2::SqliteDocumentRepository};

    #[test]
    fn saved_candidate_is_one_entry_and_open_resets_history() {
        let mut session = DocumentSession::new(SqliteDocumentRepository::new());
        let mut candidate = session.document().clone();
        for name in ["A", "B"] {
            candidate
                .apply(DomainCommand::AddPerson(PersonDraft::named(name)))
                .unwrap();
        }
        let saved = candidate.clone();
        session.publish_saved(candidate, PathBuf::from("saved.sqlite"));
        assert!(!session.is_dirty());
        assert!(session.undo());
        assert!(session.document().persons.is_empty());
        assert!(!session.can_undo());
        assert!(session.redo());
        assert_eq!(session.document(), &saved);
        assert!(!session.is_dirty());
        session.publish(TreeDocument::default(), None);
        assert!(!session.can_undo());
        assert!(!session.can_redo());
        assert!(!session.is_dirty());
    }
}
