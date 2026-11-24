use super::{AppController, NoticeCode, UserNotice};
use crate::{
    application::{DocumentRepository, RepositoryError},
    domain::TreeDocument,
    infrastructure::sqlite_v2::{ConversionReport, convert_legacy, import_media, same_path},
};
use slint::{ComponentHandle, Model, Weak};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

pub trait FileDialogPort {
    fn pick_open(&self) -> Result<Option<PathBuf>, RepositoryError>;
    fn pick_save(&self, current: Option<&Path>) -> Result<Option<PathBuf>, RepositoryError>;
    fn pick_photo(&self) -> Result<Option<PathBuf>, RepositoryError> {
        self.pick_open()
    }
    fn pick_conversion_destination(
        &self,
        _source: &Path,
    ) -> Result<Option<PathBuf>, RepositoryError> {
        self.pick_save(None)
    }
}
pub struct RfdFileDialogs {
    owner: Weak<super::MainWindow>,
}
impl RfdFileDialogs {
    pub fn new(window: &super::MainWindow) -> Self {
        Self {
            owner: window.as_weak(),
        }
    }
    fn dialog(&self) -> rfd::FileDialog {
        let mut dialog = rfd::FileDialog::new().add_filter("SQLite", &["sqlite"]);
        if let Some(owner) = self.owner.upgrade() {
            dialog = dialog.set_parent(&owner.window().window_handle());
        }
        dialog
    }
}
impl FileDialogPort for RfdFileDialogs {
    fn pick_conversion_destination(
        &self,
        source: &Path,
    ) -> Result<Option<PathBuf>, RepositoryError> {
        let mut dialog = self.dialog();
        if let Some(owner) = self.owner.upgrade() {
            dialog = dialog.set_title(owner.get_conversion_title());
        }
        if let Some(stem) = source.file_stem() {
            dialog = dialog.set_file_name(format!("{}-converted.sqlite", stem.to_string_lossy()));
        }
        Ok(dialog.save_file())
    }
    fn pick_open(&self) -> Result<Option<PathBuf>, RepositoryError> {
        Ok(self.dialog().pick_file())
    }
    fn pick_save(&self, current: Option<&Path>) -> Result<Option<PathBuf>, RepositoryError> {
        let mut dialog = self.dialog();
        if let Some(path) = current {
            if let Some(parent) = path.parent() {
                dialog = dialog.set_directory(parent);
            }
            if let Some(name) = path.file_name() {
                dialog = dialog.set_file_name(name.to_string_lossy());
            }
        }
        Ok(dialog.save_file())
    }
    fn pick_photo(&self) -> Result<Option<PathBuf>, RepositoryError> {
        let mut dialog = rfd::FileDialog::new().add_filter(
            "Images",
            &[
                "avif", "bmp", "dds", "ff", "gif", "hdr", "ico", "jpg", "jpeg", "exr", "png",
                "pbm", "pgm", "ppm", "pam", "qoi", "tga", "tif", "tiff", "webp",
            ],
        );
        if let Some(owner) = self.owner.upgrade() {
            dialog = dialog.set_parent(&owner.window().window_handle());
        }
        Ok(dialog.pick_file())
    }
}
pub trait ConverterPort {
    fn is_legacy(&self, source: &Path) -> Result<bool, RepositoryError>;
    fn convert(
        &self,
        source: &Path,
        destination: &Path,
    ) -> Result<ConversionReport, RepositoryError>;
}
pub struct SqliteConverter;
impl ConverterPort for SqliteConverter {
    fn is_legacy(&self, path: &Path) -> Result<bool, RepositoryError> {
        crate::infrastructure::sqlite_v2::is_legacy(path)
    }
    fn convert(
        &self,
        source: &Path,
        destination: &Path,
    ) -> Result<ConversionReport, RepositoryError> {
        convert_legacy(source, destination)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileDecision {
    Save,
    Discard,
    Cancel,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveConflictDecision {
    SaveAs,
    Reload,
    KeepEditing,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileOutcome {
    Completed,
    Cancelled,
    Failed,
    NeedsConfirmation,
    Close,
}
enum Pending {
    New,
    Open(Box<TreeDocument>, PathBuf, Option<UserNotice>),
    Deferred(DeferredOpen),
    Close,
}
#[derive(Clone)]
enum DeferredOpen {
    Legacy(PathBuf, PathBuf),
    Migrate(PathBuf),
}
#[derive(Default)]
pub(super) struct FileState {
    dialogs: Option<Rc<dyn FileDialogPort>>,
    converter: Option<Rc<dyn ConverterPort>>,
    pending: Option<Pending>,
    notice: Option<UserNotice>,
    busy: Rc<Cell<bool>>,
    closing: bool,
}
struct Busy(Rc<Cell<bool>>);
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
type Prepared = super::draft_candidate::PreparedDrafts;

impl<R: DocumentRepository> AppController<R> {
    pub fn set_file_dialogs(&self, dialogs: Rc<dyn FileDialogPort>) {
        self.files.borrow_mut().dialogs = Some(dialogs);
    }
    pub fn set_converter(&self, converter: Rc<dyn ConverterPort>) {
        self.files.borrow_mut().converter = Some(converter);
    }
    pub fn document_path(&self) -> Option<PathBuf> {
        self.session.borrow().path().map(Path::to_path_buf)
    }
    pub fn last_notice(&self) -> Option<UserNotice> {
        self.files.borrow().notice.clone()
    }
    pub fn operation_log(&self) -> super::OperationLog {
        self.operation_log.clone()
    }
    pub fn import_editor_photo(&self) -> FileOutcome {
        if self.editor().is_none() {
            return FileOutcome::Cancelled;
        }
        let Some(dialogs) = self.files.borrow().dialogs.clone() else {
            return FileOutcome::Failed;
        };
        let path = match dialogs.pick_photo() {
            Ok(Some(path)) => path,
            Ok(None) => return FileOutcome::Cancelled,
            Err(error) => return self.failure(NoticeCode::DialogFailed, &error),
        };
        let media = match import_media(&path) {
            Ok(media) => media,
            Err(error) => return self.failure(NoticeCode::DialogFailed, &error),
        };
        self.edit_person(|editor| editor.stage_photo(media));
        self.sync_people_window(true);
        FileOutcome::Completed
    }
    pub fn report_settings_error(&self, error: &dyn std::error::Error) {
        self.failure(NoticeCode::SettingsFailed, error);
    }
    fn enter_file_action(&self) -> Option<Busy> {
        if self.history_pending() {
            return None;
        }
        let busy = self.files.borrow().busy.clone();
        if busy.replace(true) {
            None
        } else {
            Some(Busy(busy))
        }
    }
    fn notice(&self, notice: UserNotice) {
        self.operation_log.push(notice.clone());
        self.files.borrow_mut().notice = Some(notice);
        self.sync_files();
    }
    fn failure(&self, code: NoticeCode, error: &dyn std::error::Error) -> FileOutcome {
        let mut chain = error.to_string();
        let mut source = error.source();
        while let Some(next) = source {
            chain.push_str("\ncaused by: ");
            chain.push_str(&next.to_string());
            source = next.source();
        }
        tracing::error!(target: "file_actions", error = %chain, "file operation failed");
        self.notice(UserNotice::new(code));
        FileOutcome::Failed
    }
    fn drafts_pending(&self) -> bool {
        self.is_dirty()
            || self.editor().is_some_and(|e| e.is_dirty())
            || self.group_editor().is_some_and(|e| e.is_dirty())
            || self.event_editor().is_some_and(|e| e.is_dirty())
            || self.people_pending()
            || self.content_pending()
            || self.relationship_navigation_dirty()
    }
    fn request_file_action(&self, action: Pending) -> FileOutcome {
        if self.history_pending() {
            return FileOutcome::Cancelled;
        }
        if self.files.borrow().pending.is_some() {
            return FileOutcome::NeedsConfirmation;
        }
        if self.drafts_pending() {
            self.files.borrow_mut().pending = Some(action);
            self.sync_files();
            FileOutcome::NeedsConfirmation
        } else {
            self.finish_file_action(action)
        }
    }
    pub fn new_file(&self) -> FileOutcome {
        let Some(_busy) = self.enter_file_action() else {
            return FileOutcome::Cancelled;
        };
        self.request_file_action(Pending::New)
    }
    pub fn close_file(&self) -> FileOutcome {
        let Some(_busy) = self.enter_file_action() else {
            return FileOutcome::NeedsConfirmation;
        };
        if self.files.borrow().closing {
            return FileOutcome::Cancelled;
        }
        self.request_file_action(Pending::Close)
    }
    pub fn open_file(&self) -> FileOutcome {
        let Some(_busy) = self.enter_file_action() else {
            return FileOutcome::Cancelled;
        };
        if self.files.borrow().pending.is_some() {
            return FileOutcome::NeedsConfirmation;
        }
        let Some(dialogs) = self.files.borrow().dialogs.clone() else {
            return FileOutcome::Cancelled;
        };
        let path = match dialogs.pick_open() {
            Ok(Some(path)) => path,
            Ok(None) => return FileOutcome::Cancelled,
            Err(e) => return self.failure(NoticeCode::DialogFailed, &e),
        };
        let converter = self.files.borrow().converter.clone();
        if let Some(converter) = converter {
            match converter.is_legacy(&path) {
                Ok(true) => {
                    let destination = match dialogs.pick_conversion_destination(&path) {
                        Ok(Some(path)) => path,
                        Ok(None) => return FileOutcome::Cancelled,
                        Err(e) => return self.failure(NoticeCode::DialogFailed, &e),
                    };
                    return self.request_file_action(Pending::Deferred(DeferredOpen::Legacy(
                        path,
                        destination,
                    )));
                }
                Ok(false) => {}
                Err(e) => return self.failure(NoticeCode::OpenFailed, &e),
            }
        }
        let repository = self.session.borrow().repository();
        let candidate = if self.drafts_pending() {
            repository.preview_load(&path)
        } else {
            repository.load(&path).map(Some)
        };
        match candidate {
            Ok(Some(document)) => {
                self.request_file_action(Pending::Open(Box::new(document), path, None))
            }
            Ok(None) => self.request_file_action(Pending::Deferred(DeferredOpen::Migrate(path))),
            Err(e) => self.failure(NoticeCode::OpenFailed, &e),
        }
    }
    pub fn save_file(&self) -> FileOutcome {
        let Some(_busy) = self.enter_file_action() else {
            return FileOutcome::Cancelled;
        };
        self.persist_file(false)
    }
    pub fn save_as_file(&self) -> FileOutcome {
        let Some(_busy) = self.enter_file_action() else {
            return FileOutcome::Cancelled;
        };
        self.persist_file(true)
    }
    pub fn resolve_save_conflict(&self, decision: SaveConflictDecision) -> FileOutcome {
        let Some(_busy) = self.enter_file_action() else {
            return FileOutcome::Cancelled;
        };
        {
            let mut state = self.files.borrow_mut();
            if state
                .notice
                .as_ref()
                .is_none_or(|n| n.code != NoticeCode::SaveConflict)
            {
                return FileOutcome::Cancelled;
            }
            state.notice = None;
            state.pending = None;
        }
        self.sync_files();
        match decision {
            SaveConflictDecision::KeepEditing => FileOutcome::Cancelled,
            SaveConflictDecision::SaveAs => self.persist_file(true),
            SaveConflictDecision::Reload => {
                let Some(path) = self.document_path() else {
                    return FileOutcome::Cancelled;
                };
                let repository = self.session.borrow().repository();
                match repository.load(&path) {
                    Ok(document) => {
                        self.finish_file_action(Pending::Open(Box::new(document), path, None))
                    }
                    Err(error) => self.failure(NoticeCode::OpenFailed, &error),
                }
            }
        }
    }
    fn prepare_file(&self) -> Result<Prepared, String> {
        self.prepare_drafts(false)
    }
    fn persist_file(&self, save_as: bool) -> FileOutcome {
        match self.persist_candidate(save_as) {
            Ok((prepared, destination)) => {
                self.publish_saved(prepared, destination);
                FileOutcome::Completed
            }
            Err(outcome) => outcome,
        }
    }
    /// Complete all validation, dialogs and repository writes without publishing live state.
    fn persist_candidate(&self, save_as: bool) -> Result<(Prepared, PathBuf), FileOutcome> {
        let current = self.document_path();
        let use_save_as = save_as || current.is_none();
        let destination = if use_save_as {
            let Some(dialogs) = self.files.borrow().dialogs.clone() else {
                return Err(FileOutcome::Cancelled);
            };
            match dialogs.pick_save(current.as_deref()) {
                Ok(Some(path)) => path,
                Ok(None) => return Err(FileOutcome::Cancelled),
                Err(e) => return Err(self.failure(NoticeCode::DialogFailed, &e)),
            }
        } else {
            current.clone().unwrap()
        };
        let prepared = match self.prepare_file() {
            Ok(p) => p,
            Err(e) => {
                return Err(self.failure(NoticeCode::ResolveEditors, &std::io::Error::other(e)));
            }
        };
        let conflicts_with_open = match self.files.borrow().pending.as_ref() {
            Some(Pending::Deferred(DeferredOpen::Legacy(source, converted))) => {
                same_path(source, &destination) || same_path(converted, &destination)
            }
            Some(Pending::Deferred(DeferredOpen::Migrate(path))) => {
                use_save_as && same_path(path, &destination)
            }
            _ => false,
        };
        if conflicts_with_open {
            return Err(self.failure(
                NoticeCode::SaveFailed,
                &RepositoryError::InvalidPath {
                    path: destination,
                    detail: "save would overwrite a project awaiting conversion or migration",
                },
            ));
        }
        let repository = self.session.borrow().repository();
        let result = match current.as_deref() {
            Some(path) => {
                let expected = self.session.borrow().saved_document();
                repository.save_edits(
                    path,
                    save_as.then_some(destination.as_path()),
                    &expected,
                    &prepared.document,
                )
            }
            None => repository.save_as(None, &destination, &prepared.document),
        };
        if let Err(e) = result {
            let code = match e {
                RepositoryError::SaveConflict { .. } => NoticeCode::SaveConflict,
                _ => NoticeCode::SaveFailed,
            };
            return Err(self.failure(code, &e));
        }
        Ok((prepared, destination))
    }
    fn publish_saved(&self, prepared: Prepared, destination: PathBuf) {
        // Open was previewed before asking about dirty state. If Save wrote that same file,
        // publish the just-saved candidate rather than the earlier on-disk snapshot.
        if let Some(Pending::Open(document, path, _)) = self.files.borrow_mut().pending.as_mut()
            && same_path(path, &destination)
        {
            **document = prepared.document.clone();
        }
        self.session
            .borrow_mut()
            .publish_saved(prepared.document, destination);
        self.reconcile_file_models();
        self.publish_people_editor(prepared.person, false);
        self.publish_content_editors(prepared.group, prepared.event, false);
        self.reset_relationships();
        self.notice(UserNotice::new(NoticeCode::Saved));
    }
    pub fn resolve_file_action(&self, choice: FileDecision) -> FileOutcome {
        let Some(_busy) = self.enter_file_action() else {
            return FileOutcome::Cancelled;
        };
        if self.files.borrow().pending.is_none() {
            return FileOutcome::Cancelled;
        }
        if choice == FileDecision::Cancel {
            self.files.borrow_mut().pending = None;
            self.sync_files();
            return FileOutcome::Cancelled;
        }
        let saved = if choice == FileDecision::Save {
            match self.persist_candidate(false) {
                Ok(saved) => Some(saved),
                Err(outcome) => return outcome,
            }
        } else {
            None
        };
        let deferred = match self.files.borrow().pending.as_ref() {
            Some(Pending::Deferred(open)) => Some(open.clone()),
            _ => None,
        };
        if let Some((prepared, destination)) = saved {
            if matches!(deferred, Some(DeferredOpen::Legacy(..))) && self.document_path().is_none()
            {
                self.operation_log.push(UserNotice::new(NoticeCode::Saved));
            } else {
                self.publish_saved(prepared, destination);
            }
        }
        if let Some(open) = deferred {
            match self.load_deferred(open) {
                Ok(candidate) => self.files.borrow_mut().pending = Some(candidate),
                Err(e) => return self.failure(NoticeCode::OpenFailed, &e),
            }
        }
        let pending = self.files.borrow_mut().pending.take();
        let outcome = pending
            .map(|p| self.finish_file_action(p))
            .unwrap_or(FileOutcome::Cancelled);
        self.sync_files();
        outcome
    }
    fn finish_file_action(&self, action: Pending) -> FileOutcome {
        let (document, path, notice) = match action {
            Pending::Deferred(open) => {
                return match self.load_deferred(open) {
                    Ok(candidate) => self.finish_file_action(candidate),
                    Err(e) => self.failure(NoticeCode::OpenFailed, &e),
                };
            }
            Pending::Close => {
                self.files.borrow_mut().closing = true;
                return FileOutcome::Close;
            }
            Pending::New => (
                TreeDocument::default(),
                None,
                UserNotice::new(NoticeCode::Created),
            ),
            Pending::Open(doc, path, notice) => (
                *doc,
                Some(path),
                notice.unwrap_or_else(|| UserNotice::new(NoticeCode::Opened)),
            ),
        };
        self.session.borrow_mut().publish(document, path);
        self.reset_workbench_view();
        self.publish_people_editor(None, true);
        self.publish_content_editors(None, None, true);
        self.reset_relationships();
        self.reconcile_file_models();
        self.notice(notice);
        FileOutcome::Completed
    }
    fn load_deferred(&self, open: DeferredOpen) -> Result<Pending, RepositoryError> {
        match open {
            DeferredOpen::Legacy(source, destination) => {
                self.convert_candidate(source, destination)
            }
            DeferredOpen::Migrate(path) => {
                let repository = self.session.borrow().repository();
                let document = repository.load(&path)?;
                Ok(Pending::Open(Box::new(document), path, None))
            }
        }
    }
    fn convert_candidate(
        &self,
        source: PathBuf,
        destination: PathBuf,
    ) -> Result<Pending, RepositoryError> {
        if self
            .document_path()
            .is_some_and(|current| same_path(&current, &destination))
        {
            return Err(RepositoryError::InvalidPath {
                path: destination,
                detail: "conversion must not overwrite the current project",
            });
        }
        let converter =
            self.files
                .borrow()
                .converter
                .clone()
                .ok_or_else(|| RepositoryError::InvalidPath {
                    path: source.clone(),
                    detail: "legacy converter is unavailable",
                })?;
        let report = converter.convert(&source, &destination)?;
        let repository = self.session.borrow().repository();
        let document = repository.load(&destination)?;
        Ok(Pending::Open(
            Box::new(document),
            destination,
            Some(UserNotice::conversion(&report)),
        ))
    }
    pub(super) fn reconcile_file_models(&self) {
        let document = self.relationship_document();
        let old = self
            .people_model
            .model()
            .iter()
            .filter_map(|r| r.id.parse().ok())
            .collect::<Vec<uuid::Uuid>>();
        for id in old {
            if !document.persons.contains_key(&id) {
                self.people_model.remove(id);
            }
        }
        for person in document.persons.values() {
            self.people_model.upsert(person);
        }
        self.sync_content_models();
        self.sync_relationships();
    }
    fn sync_files(&self) {
        self.sync_history();
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let state = self.files.borrow();
        window.set_file_confirmation(state.pending.is_some());
        window.set_save_conflict(
            state
                .notice
                .as_ref()
                .is_some_and(|n| n.code == NoticeCode::SaveConflict),
        );
        window.set_notice_code(state.notice.as_ref().map_or(0, |n| n.code as i32));
        window.set_notice_warnings(
            state
                .notice
                .as_ref()
                .map_or(0, |n| n.warnings.try_into().unwrap_or(i32::MAX)),
        );
    }
    pub(super) fn file_action_pending(&self, include_busy: bool) -> bool {
        let state = self.files.borrow();
        state.pending.is_some() || (include_busy && state.busy.get())
    }
    pub(super) fn bind_files(&self, window: &super::MainWindow)
    where
        R: 'static,
    {
        if self.files.borrow().dialogs.is_none() {
            self.set_file_dialogs(Rc::new(RfdFileDialogs::new(window)));
        }
        if self.files.borrow().converter.is_none() {
            self.set_converter(Rc::new(SqliteConverter));
        }
        window.set_operation_logs(self.operation_log.model());
        let c = self.clone();
        window.on_file_new(move || {
            c.new_file();
        });
        let c = self.clone();
        window.on_file_open(move || {
            c.open_file();
        });
        let c = self.clone();
        window.on_file_save(move || {
            c.save_file();
        });
        let c = self.clone();
        window.on_file_save_as(move || {
            c.save_as_file();
        });
        let c = self.clone();
        window.on_save_conflict_resolved(move |choice| {
            c.resolve_save_conflict(match choice {
                0 => SaveConflictDecision::SaveAs,
                1 => SaveConflictDecision::Reload,
                _ => SaveConflictDecision::KeepEditing,
            });
        });
        let c = self.clone();
        window.on_file_close(move || {
            if c.close_file() == FileOutcome::Close {
                c.hide_window();
            }
        });
        let c = self.clone();
        window.on_file_resolved(move |choice| {
            if c.resolve_file_action(match choice {
                0 => FileDecision::Save,
                1 => FileDecision::Discard,
                _ => FileDecision::Cancel,
            }) == FileOutcome::Close
            {
                c.hide_window();
            }
        });
        let c = self.clone();
        window.on_notice_dismissed(move || {
            c.files.borrow_mut().notice = None;
            c.sync_files();
        });
        let c = self.clone();
        window.window().on_close_requested(move || {
            if c.close_file() == FileOutcome::Close {
                slint::CloseRequestResponse::HideWindow
            } else {
                slint::CloseRequestResponse::KeepWindowShown
            }
        });
        self.sync_files();
    }
    fn hide_window(&self) {
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade)
            && let Err(e) = window.hide()
        {
            tracing::error!(target: "file_actions", error = %e, "could not hide window");
        }
    }
}
