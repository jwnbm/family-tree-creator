mod controller;
mod models;
mod people_controller;
mod person_editor;

slint::include_modules!();

pub use controller::{AppController, Section, SlintSettings, ThemePalette};
pub use models::PersonListModel;
pub use people_controller::{DeleteImpact, PeopleError, SelectionDecision, SelectionError};
pub use person_editor::{DateKind, FieldError, HistoricalDateVm, PersonEditorVm};
