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
    dirty: bool,
    revision: u64,
}

impl<R: DocumentRepository> DocumentSession<R> {
    /// Starts a new, untitled document backed by `repository`.
    pub fn new(repository: R) -> Self {
        Self {
            repository: Rc::new(repository),
            document: TreeDocument::default(),
            path: None,
            dirty: false,
            revision: 0,
        }
    }

    /// Opens the document at `path` and starts its session in a clean state.
    pub fn open(repository: R, path: impl AsRef<Path>) -> Result<Self, SessionError> {
        let path = path.as_ref();
        let document = repository.load(path)?;
        Ok(Self {
            repository: Rc::new(repository),
            document,
            path: Some(path.to_path_buf()),
            dirty: false,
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
        self.document = candidate;
        self.dirty = true;
        self.revision += 1;
        tracing::info!(target: "document_session", "document changes applied");
        Ok(change)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn repository(&self) -> Rc<R> {
        self.repository.clone()
    }

    /// Publish a fully loaded or persisted candidate after all fallible work succeeds.
    pub(crate) fn publish(&mut self, document: TreeDocument, path: Option<PathBuf>) {
        self.document = document;
        self.path = path;
        self.dirty = false;
        self.revision += 1;
    }

    /// Runs dependent domain commands on isolated state and publishes only a complete result.
    /// The transaction exposes commands and read access, never mutable document access.
    pub fn transact<T, E>(
        &mut self,
        run: impl FnOnce(&mut CommandTransaction) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut transaction = CommandTransaction::new(&self.document);
        let result = run(&mut transaction)?;
        self.document = transaction.document;
        self.dirty = true;
        self.revision += 1;
        tracing::info!(target: "document_session", "document changes applied");
        Ok(result)
    }

    /// Saves the current document to its existing path.
    pub fn save(&mut self) -> Result<(), SessionError> {
        let path = self.path.as_deref().ok_or(SessionError::MissingPath)?;
        self.repository.save(path, &self.document)?;
        self.dirty = false;
        Ok(())
    }

    /// Saves the current document to a new path and adopts that path on success.
    pub fn save_as(&mut self, destination: impl AsRef<Path>) -> Result<(), SessionError> {
        let destination = destination.as_ref();
        self.repository
            .save_as(self.path.as_deref(), destination, &self.document)?;
        self.path = Some(destination.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// Returns whether the document has changed since its last successful save or open.
    pub fn is_dirty(&self) -> bool {
        self.dirty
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
