pub mod canvas;
mod content_controller;
mod controller;
mod draft_candidate;
mod history_controller;
pub use history_controller::{HistoryAction, HistoryOutcome};
mod event_editor;
mod file_actions;
mod notices;
pub mod timeline;
mod workbench;
pub use file_actions::{
    ConverterPort, FileDecision, FileDialogPort, FileOutcome, RfdFileDialogs, SaveConflictDecision,
    SqliteConverter,
};
pub use notices::{NoticeCode, NoticeSeverity, OperationLog, SafeLogLayer, UserNotice};
mod group_editor;
mod models;
mod people_controller;
mod person_editor;
mod relationship_editor;
pub use content_controller::ContentError;
pub use event_editor::EventEditorVm;
pub use group_editor::{GroupEditorVm, RgbEditorVm};
pub use relationship_editor::{
    ParentageEditorVm, RelationshipError, RelationshipOutcome, RelationshipTarget, UnionEditorVm,
};

slint::include_modules!();

pub use controller::{AppController, Section, SlintSettings, ThemePalette};
pub use models::PersonListModel;
pub use people_controller::{DeleteImpact, PeopleError, SelectionDecision, SelectionError};
pub use person_editor::{DateKind, FieldError, HistoricalDateVm, PersonEditorVm};
