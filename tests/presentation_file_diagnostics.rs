//! Keep the tracing subscriber in its own integration-test process: unrelated parallel tests
//! exercise the same tracing callsites with no subscriber and can race interest caching.
use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::TreeDocument,
    presentation::{AppController, FileOutcome, NoticeCode, OperationLog, SafeLogLayer},
};
use slint::Model;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use tracing_subscriber::prelude::*;

struct Repository;
impl DocumentRepository for Repository {
    fn load(&self, _: &Path) -> Result<TreeDocument, RepositoryError> {
        Ok(TreeDocument::default())
    }
    fn save(&self, path: &Path, _: &TreeDocument) -> Result<(), RepositoryError> {
        Err(RepositoryError::Io {
            path: path.into(),
            source: std::io::Error::other("private storage details"),
        })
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
#[derive(Clone)]
struct Writer(Arc<Mutex<Vec<u8>>>);
impl std::io::Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[test]
fn diagnostics_keep_complete_error_sources_out_of_visible_log_and_never_recurse() {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let writer = Writer(bytes.clone());
    let layer = SafeLogLayer::default();
    let subscriber = tracing_subscriber::registry().with(layer.clone()).with(
        tracing_subscriber::fmt::layer()
            .without_time()
            .with_ansi(false)
            .with_writer(move || writer.clone()),
    );
    let log = OperationLog::default();
    tracing::subscriber::with_default(subscriber, || {
        let c = AppController::new(
            DocumentSession::open(Repository, "private/project.sqlite").unwrap(),
        );
        assert_eq!(c.save_file(), FileOutcome::Failed);
        assert_eq!(c.operation_log().model().row_count(), 1);
        assert_eq!(c.last_notice().unwrap().code, NoticeCode::SaveFailed);
        c.new_person().unwrap();
        c.edit_person_name("private person");
        c.apply_person().unwrap();
        log.drain(&layer);
        assert_eq!(log.model().row_count(), 1);
        assert_eq!(log.model().row_data(0).unwrap().code, 10);
        for _ in 0..501 {
            tracing::error!(secret = "private SQL or BLOB", "technical diagnostic");
        }
        log.drain(&layer);
        assert_eq!(log.model().row_count(), 500);
        log.drain(&layer);
        assert_eq!(log.model().row_count(), 500);
    });
    let diagnostics = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
    assert!(diagnostics.contains("private/project.sqlite"));
    assert!(diagnostics.contains("caused by: private storage details"));
    assert!(diagnostics.contains("private SQL or BLOB"));
    for row in log.model().iter() {
        assert_eq!(row.code, NoticeCode::Diagnostic as i32);
        assert_eq!(row.level, 2);
    }
    let mixed_layer = SafeLogLayer::default();
    let mixed = OperationLog::default();
    tracing::subscriber::with_default(
        tracing_subscriber::registry().with(mixed_layer.clone()),
        || {
            tracing::info!(target: "document_session", "edit");
            mixed.push(family_tree_creator::presentation::UserNotice::new(
                NoticeCode::Saved,
            ));
            mixed.drain(&mixed_layer);
            assert_eq!(
                mixed.model().iter().map(|r| r.code).collect::<Vec<_>>(),
                vec![NoticeCode::Edited as i32, NoticeCode::Saved as i32]
            );
            for index in 0..600 {
                tracing::info!(target: "document_session", "edit");
                let mut notice =
                    family_tree_creator::presentation::UserNotice::new(NoticeCode::Saved);
                notice.warnings = index;
                mixed.push(notice);
            }
            mixed.drain(&mixed_layer);
            assert_eq!(mixed.model().row_count(), 500);
            for (row, index) in (350..600).enumerate() {
                assert_eq!(
                    mixed.model().row_data(row * 2).unwrap().code,
                    NoticeCode::Edited as i32
                );
                let saved = mixed.model().row_data(row * 2 + 1).unwrap();
                assert_eq!(saved.code, NoticeCode::Saved as i32);
                assert_eq!(saved.warnings, index);
            }
        },
    );
}
