use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::{
    application::{DocumentRepository, RepositoryError},
    domain::{ChangeSet, DomainCommand, DomainError, TreeDocument},
};

/// Application state for the document currently being edited.
pub struct DocumentSession<R> {
    repository: R,
    document: TreeDocument,
    path: Option<PathBuf>,
    dirty: bool,
}

impl<R: DocumentRepository> DocumentSession<R> {
    /// Starts a new, untitled document backed by `repository`.
    pub fn new(repository: R) -> Self {
        Self {
            repository,
            document: TreeDocument::default(),
            path: None,
            dirty: false,
        }
    }

    /// Opens the document at `path` and starts its session in a clean state.
    pub fn open(repository: R, path: impl AsRef<Path>) -> Result<Self, SessionError> {
        let path = path.as_ref();
        let document = repository.load(path)?;
        Ok(Self {
            repository,
            document,
            path: Some(path.to_path_buf()),
            dirty: false,
        })
    }

    /// Applies a domain command and records a successful change as unsaved.
    ///
    /// Commands run against a clone so a future fallible command cannot partially mutate this
    /// session. The copy is a deliberate correctness trade-off for documents with roughly
    /// 1,000–5,000 people; a later optimization can introduce transactional domain commands.
    pub fn apply(&mut self, command: DomainCommand) -> Result<ChangeSet, SessionError> {
        let mut candidate = self.document.clone();
        let change = candidate.apply(command)?;
        self.document = candidate;
        self.dirty = true;
        Ok(change)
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
