use super::{
    AppController, FieldError, PersonEditorVm, PersonErrorCode, PersonField, PersonIssue,
    PersonListModel,
};
use crate::{
    application::{DocumentRepository, SessionError},
    domain::{DomainCommand, DomainError, PersonId},
};
use slint::{Model, Weak};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SelectionError {
    #[error("unsaved person editor")]
    UnsavedEditor,
    #[error("person no longer exists")]
    MissingPerson,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionDecision {
    Apply,
    Discard,
    Cancel,
}
#[derive(Debug, thiserror::Error)]
pub enum PeopleError {
    #[error("person validation failed: {0:?}")]
    Validation(Vec<FieldError>),
    #[error(transparent)]
    Command(#[from] SessionError),
    #[error("no person editor")]
    NoEditor,
    #[error("delete requires confirmation")]
    DeleteNotConfirmed,
    #[error("person no longer exists")]
    MissingPerson,
}

impl PeopleError {
    /// Safe, finite UI messages. The original error/details remain available on
    /// this error value for diagnostics and must never be shown directly.
    pub fn presentation_issues(&self) -> Vec<PersonIssue> {
        use PersonErrorCode as Code;
        use PersonField as Field;
        let issue = |field, code| PersonIssue { field, code };
        vec![match self {
            Self::Validation(errors) if !errors.is_empty() => {
                return errors
                    .iter()
                    .map(|error| issue(error.field, error.code))
                    .collect();
            }
            Self::NoEditor => issue(Field::None, Code::NoEditor),
            Self::DeleteNotConfirmed => issue(Field::None, Code::DeleteNotConfirmed),
            Self::MissingPerson => issue(Field::None, Code::MissingPerson),
            Self::Command(SessionError::Domain(error)) => match error {
                DomainError::InvalidDate { field, .. } => issue(
                    match *field {
                        "person.birth" => Field::Birth,
                        "person.death" => Field::Death,
                        _ => Field::Date,
                    },
                    Code::InvalidDate,
                ),
                DomainError::MissingEntity {
                    entity: "person", ..
                } => issue(Field::None, Code::MissingPerson),
                DomainError::MissingEntity {
                    entity: "media", ..
                } => issue(Field::Photo, Code::MissingMedia),
                DomainError::MissingEntity { .. } => issue(Field::None, Code::MissingRelatedRecord),
                DomainError::DuplicateRelation { .. } => {
                    issue(Field::None, Code::DuplicateRelation)
                }
                DomainError::SelfParentage { .. } => issue(Field::None, Code::SelfParentage),
                DomainError::AncestryCycle { .. } => issue(Field::None, Code::AncestryCycle),
            },
            _ => issue(Field::None, Code::Unknown),
        }]
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeleteImpact {
    pub parentages: usize,
    /// Number of memberships removed. Unions left with fewer than two people are deleted.
    pub unions: usize,
    pub groups: usize,
    pub events: usize,
    /// Photo reference is removed; media bytes are retained for other people.
    pub photo: bool,
}
#[derive(Clone, Copy)]
enum SelectionTarget {
    Person(PersonId),
    New,
}
#[derive(Default)]
pub(super) struct PeopleState {
    selected: Option<PersonId>,
    editor: Option<PersonEditorVm>,
    pending_selection: Option<SelectionTarget>,
    pending_delete: Option<PersonId>,
    error: Option<Rc<PeopleError>>,
}
impl<R: DocumentRepository> AppController<R> {
    pub(super) fn people_pending(&self) -> bool {
        let state = self.people_state.borrow();
        state.pending_selection.is_some() || state.pending_delete.is_some()
    }
    pub(super) fn publish_people_editor(&self, id: Option<PersonId>, clear: bool) {
        if clear {
            *self.people_state.borrow_mut() = Default::default();
        } else if let Some(id) = id {
            let person = self.session.borrow().document().persons.get(&id).cloned();
            if let Some(person) = person {
                let mut state = self.people_state.borrow_mut();
                state.selected = Some(id);
                state.editor = Some(PersonEditorVm::from_person(&person));
                state.error = None;
                state.pending_selection = None;
                state.pending_delete = None;
            }
        }
        self.sync_people_window(true);
    }
    pub(super) fn bind_people(&self, window: &super::MainWindow)
    where
        R: 'static,
    {
        window.set_people(self.people_model.model());
        self.sync_people_window(true);
        let c = self.clone();
        window.on_person_selected(move |id| {
            match id.parse() {
                Ok(id) => {
                    let _ = c.select_person(id);
                }
                Err(_) => {
                    let _ = c.record_error::<()>(PeopleError::MissingPerson);
                }
            }
            c.sync_people_window(true);
        });
        let c = self.clone();
        window.on_person_new(move || {
            c.request_new_person();
        });
        let c = self.clone();
        window.on_person_edited(move |form| {
            let mut error = None;
            c.edit_person(|editor| {
                error = editor.read_form(form).err();
            });
            if let Some(error) = error {
                let _ = c.record_error::<()>(PeopleError::Validation(vec![error]));
            }
            c.sync_people_window(false);
        });
        let c = self.clone();
        window.on_person_applied(move || {
            let _ = c.apply_person();
            c.sync_people_window(true);
        });
        let c = self.clone();
        window.on_person_discarded(move || {
            c.discard_person();
            c.sync_people_window(true);
        });
        let c = self.clone();
        window.on_selection_resolved(move |choice| {
            let decision = match choice {
                0 => SelectionDecision::Apply,
                1 => SelectionDecision::Discard,
                _ => SelectionDecision::Cancel,
            };
            let _ = c.resolve_selection(decision);
            c.sync_people_window(true);
        });
        let c = self.clone();
        window.on_person_delete_requested(move || {
            if let Ok(impact) = c.request_delete()
                && let Some(window) = c.window.borrow().as_ref().and_then(Weak::upgrade)
            {
                window.set_impact_parentages(impact.parentages.try_into().unwrap_or(i32::MAX));
                window.set_impact_unions(impact.unions.try_into().unwrap_or(i32::MAX));
                window.set_impact_groups(impact.groups.try_into().unwrap_or(i32::MAX));
                window.set_impact_events(impact.events.try_into().unwrap_or(i32::MAX));
                window.set_impact_photo(impact.photo);
            }
            c.sync_people_window(false);
        });
        let c = self.clone();
        window.on_person_delete_confirmed(move || {
            let _ = c.confirm_delete();
            c.sync_people_window(true);
        });
        let c = self.clone();
        window.on_person_delete_cancelled(move || {
            c.cancel_delete();
            c.sync_people_window(false);
        });
        // Photo import is intentionally a callback boundary: the file/media service can
        // install on_photo_import_requested and call set_editor_photo after import.
    }
    /// Assign an already-imported media reference to the draft, never directly to the document.
    pub fn set_editor_photo(&self, id: crate::domain::MediaId) {
        self.edit_person(|editor| editor.photo_id = id.to_string());
        self.sync_people_window(true);
    }
    pub(super) fn sync_people_window(&self, replace_form: bool) {
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let state = self.people_state.borrow();
        window.set_selected_person_id(
            state
                .selected
                .map(|id| id.to_string())
                .unwrap_or_default()
                .into(),
        );
        window.set_editor_visible(state.editor.is_some());
        window.set_editor_dirty(state.editor.as_ref().is_some_and(PersonEditorVm::is_dirty));
        window.set_selection_confirmation(state.pending_selection.is_some());
        window.set_delete_confirmation(state.pending_delete.is_some());
        let issues = state
            .error
            .as_ref()
            .map(|error| error.presentation_issues())
            .unwrap_or_default();
        let current = window.get_people_issues();
        if current.row_count() != issues.len()
            || issues
                .iter()
                .enumerate()
                .any(|(row, issue)| current.row_data(row).as_ref() != Some(issue))
        {
            window.set_people_issues(Rc::new(slint::VecModel::from(issues)).into());
        }
        if replace_form {
            window.set_person_form(
                state
                    .editor
                    .as_ref()
                    .map(PersonEditorVm::form)
                    .unwrap_or_default(),
            );
        }
    }
    pub fn people(&self) -> PersonListModel {
        self.people_model.clone()
    }
    pub fn editor(&self) -> Option<PersonEditorVm> {
        self.people_state.borrow().editor.clone()
    }
    pub fn selected_person(&self) -> Option<PersonId> {
        self.people_state.borrow().selected
    }
    pub fn last_people_error(&self) -> Option<Rc<PeopleError>> {
        self.people_state.borrow().error.clone()
    }
    pub fn select_person(&self, id: PersonId) -> Result<(), SelectionError> {
        if !self.session.borrow().document().persons.contains_key(&id) {
            return Err(SelectionError::MissingPerson);
        }
        if self.selected_person() == Some(id) {
            return Ok(());
        }
        self.select_target(SelectionTarget::Person(id))
    }
    pub fn new_person(&self) -> Result<(), SelectionError> {
        self.select_target(SelectionTarget::New)
    }
    fn select_target(&self, target: SelectionTarget) -> Result<(), SelectionError> {
        if self
            .people_state
            .borrow()
            .editor
            .as_ref()
            .is_some_and(PersonEditorVm::is_dirty)
        {
            self.people_state.borrow_mut().pending_selection = Some(target);
            return Err(SelectionError::UnsavedEditor);
        }
        self.replace_editor(target)
    }
    fn replace_editor(&self, target: SelectionTarget) -> Result<(), SelectionError> {
        let (selected, editor) = match target {
            SelectionTarget::Person(id) => {
                let session = self.session.borrow();
                let person = session
                    .document()
                    .persons
                    .get(&id)
                    .ok_or(SelectionError::MissingPerson)?;
                (Some(id), PersonEditorVm::from_person(person))
            }
            SelectionTarget::New => (None, PersonEditorVm::new_person()),
        };
        let mut state = self.people_state.borrow_mut();
        state.selected = selected;
        state.editor = Some(editor);
        state.pending_selection = None;
        state.pending_delete = None;
        state.error = None;
        drop(state);
        self.reset_relationships();
        Ok(())
    }
    pub fn edit_person_name(&self, name: &str) {
        self.edit_person(|editor| editor.name = name.into());
    }
    pub fn edit_person(&self, edit: impl FnOnce(&mut PersonEditorVm)) {
        if let Some(editor) = self.people_state.borrow_mut().editor.as_mut() {
            edit(editor);
        }
    }
    fn record_error<T>(&self, error: PeopleError) -> Result<T, Rc<PeopleError>> {
        let error = Rc::new(error);
        self.people_state.borrow_mut().error = Some(error.clone());
        Err(error)
    }
    pub fn apply_person(&self) -> Result<PersonId, Rc<PeopleError>> {
        let Some(editor) = self.editor() else {
            return self.record_error(PeopleError::NoEditor);
        };
        let draft = match editor.to_draft() {
            Ok(draft) => draft,
            Err(errors) => return self.record_error(PeopleError::Validation(errors)),
        };
        let command = match editor.id {
            Some(id) => DomainCommand::UpdatePerson { id, draft },
            None => DomainCommand::AddPerson(draft),
        };
        let result = self.session.borrow_mut().apply(command);
        let changes = match result {
            Ok(changes) => changes,
            Err(error) => return self.record_error(PeopleError::Command(error)),
        };
        let id = match editor.id.or_else(|| changes.created.first().copied()) {
            Some(id) => id,
            None => return self.record_error(PeopleError::MissingPerson),
        };
        let person = self.session.borrow().document().persons[&id].clone();
        {
            let mut state = self.people_state.borrow_mut();
            state.selected = Some(id);
            state.editor = Some(PersonEditorVm::from_person(&person));
            state.error = None;
        }
        self.people_model.upsert(&person);
        self.sync_relationships();
        self.sync_content_models();
        Ok(id)
    }
    pub fn resolve_selection(&self, decision: SelectionDecision) -> Result<(), Rc<PeopleError>> {
        let target = self.people_state.borrow().pending_selection;
        if decision == SelectionDecision::Cancel {
            self.people_state.borrow_mut().pending_selection = None;
            return Ok(());
        }
        let Some(target) = target else {
            return Ok(());
        };
        if decision == SelectionDecision::Apply {
            self.apply_person()?;
        }
        self.replace_editor(target).map_err(|_| {
            let error = Rc::new(PeopleError::MissingPerson);
            self.people_state.borrow_mut().error = Some(error.clone());
            error
        })
    }
    pub fn discard_person(&self) {
        let target = self
            .selected_person()
            .map(SelectionTarget::Person)
            .unwrap_or(SelectionTarget::New);
        let _ = self.replace_editor(target);
    }
    pub fn request_delete(&self) -> Result<DeleteImpact, Rc<PeopleError>> {
        let Some(id) = self.selected_person() else {
            return self.record_error(PeopleError::NoEditor);
        };
        let session = self.session.borrow();
        let doc = session.document();
        let Some(person) = doc.persons.get(&id) else {
            return self.record_error(PeopleError::MissingPerson);
        };
        let impact = DeleteImpact {
            parentages: doc
                .parentages
                .values()
                .filter(|p| p.parent == id || p.child == id)
                .count(),
            unions: doc
                .union_participants
                .iter()
                .filter(|p| p.person == id)
                .count(),
            groups: doc
                .visual_group_members
                .iter()
                .filter(|p| p.person == id)
                .count(),
            events: doc
                .event_participations
                .keys()
                .filter(|p| p.person == id)
                .count(),
            photo: person.photo_id.is_some(),
        };
        self.people_state.borrow_mut().pending_delete = Some(id);
        Ok(impact)
    }
    pub fn cancel_delete(&self) {
        self.people_state.borrow_mut().pending_delete = None;
    }
    pub fn confirm_delete(&self) -> Result<(), Rc<PeopleError>> {
        let Some(id) = self.people_state.borrow().pending_delete else {
            return self.record_error(PeopleError::DeleteNotConfirmed);
        };
        let result = self.session.borrow_mut().transact(|tx| {
            let affected = tx
                .document()
                .union_participants
                .iter()
                .filter(|p| p.person == id)
                .map(|p| p.union)
                .collect::<Vec<_>>();
            tx.apply(DomainCommand::RemovePerson(id))?;
            for union in affected {
                if tx
                    .document()
                    .union_participants
                    .iter()
                    .filter(|p| p.union == union)
                    .count()
                    < 2
                {
                    tx.apply(DomainCommand::RemoveUnion(union))?;
                }
            }
            Ok::<(), SessionError>(())
        });
        if let Err(error) = result {
            return self.record_error(PeopleError::Command(error));
        }
        {
            let mut state = self.people_state.borrow_mut();
            if state.selected == Some(id) {
                state.selected = None;
                state.editor = None;
            }
            state.pending_delete = None;
            state.pending_selection = None;
            state.error = None;
        }
        self.people_model.remove(id);
        self.reset_relationships();
        self.sync_content_models();
        Ok(())
    }
}
