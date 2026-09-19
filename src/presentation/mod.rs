mod controller;
mod models;
mod people_controller;
mod person_editor;
mod relationship_editor;
pub use relationship_editor::{
    ParentageEditorVm, RelationshipError, RelationshipOutcome, RelationshipTarget, UnionEditorVm,
};

slint::include_modules!();

pub use controller::{AppController, Section, SlintSettings, ThemePalette};
pub use models::PersonListModel;
pub use people_controller::{DeleteImpact, PeopleError, SelectionDecision, SelectionError};
pub use person_editor::{DateKind, FieldError, HistoricalDateVm, PersonEditorVm};
