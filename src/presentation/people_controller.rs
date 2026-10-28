use super::{
    AppController, FieldError, PersonEditorVm, PersonErrorCode, PersonField, PersonIssue,
    PersonListModel, RelationshipError, RelationshipErrorCode,
    relationship_editor::{Operation, RelationshipDraftScope, execute},
};
use crate::{
    application::{DocumentRepository, SessionError, document_session::CommandTransaction},
    domain::{DomainCommand, DomainError, IssueSeverity, PersonId},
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
    #[error("relationship draft failed: {0}")]
    Relationship(#[from] RelationshipError),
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
                DomainError::AmbiguousEntityId { .. } => issue(Field::None, Code::Unknown),
                DomainError::InvalidPosition { .. } => issue(Field::PositionX, Code::FiniteNumber),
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
    NewPerson,
    ParentageNew(i32),
    Parentage(PersonId),
    UnionNew,
    Union(PersonId),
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
    pub(super) fn rebase_moved_person_editor(
        &self,
        positions: &std::collections::BTreeMap<uuid::Uuid, crate::domain::geometry::Point>,
    ) {
        if let Some(editor) = self.people_state.borrow_mut().editor.as_mut()
            && let Some(position) = editor.id.and_then(|id| positions.get(&id))
        {
            editor.moved_to(*position);
        }
    }
    pub(super) fn people_pending(&self) -> bool {
        let state = self.people_state.borrow();
        state.pending_selection.is_some() || state.pending_delete.is_some()
    }
    pub(super) fn publish_people_editor(&self, id: Option<PersonId>, clear: bool) {
        if clear {
            *self.people_state.borrow_mut() = Default::default();
            self.remember_canvas_selection(None);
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
            if c.canvas_selection_pending() {
                return;
            }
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
            if c.canvas_selection_pending() {
                return;
            }
            c.request_new_person();
        });
        let c = self.clone();
        window.on_person_edited(move |form| {
            if c.canvas_selection_pending() {
                return;
            }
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
            if c.canvas_selection_pending() {
                return;
            }
            let _ = c.apply_person();
            c.sync_people_window(true);
        });
        let c = self.clone();
        window.on_person_discarded(move || {
            if c.canvas_selection_pending() {
                return;
            }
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
            if c.canvas_selection_pending() {
                return;
            }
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
            if c.canvas_selection_pending() {
                return;
            }
            let _ = c.confirm_delete();
            c.sync_people_window(true);
        });
        let c = self.clone();
        window.on_person_delete_cancelled(move || {
            c.cancel_delete();
            c.sync_people_window(false);
        });
        let c = self.clone();
        window.on_photo_import_requested(move || {
            if c.canvas_selection_pending() {
                return;
            }
            c.import_editor_photo();
        });
    }
    /// Assign an already-imported media reference to the draft, never directly to the document.
    pub fn set_editor_photo(&self, id: crate::domain::MediaId) {
        self.edit_person(|editor| editor.photo_id = id.to_string());
        self.sync_people_window(true);
    }
    pub(super) fn sync_people_window(&self, replace_form: bool) {
        self.sync_canvas();
        self.sync_workbench();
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
        self.select_target(SelectionTarget::NewPerson)
    }
    pub(super) fn request_parentage_new(&self, direction: i32) -> Result<(), SelectionError> {
        self.select_target(SelectionTarget::ParentageNew(direction))
    }
    pub(super) fn request_parentage(&self, id: uuid::Uuid) -> Result<(), SelectionError> {
        self.select_target(SelectionTarget::Parentage(id))
    }
    pub(super) fn request_union_new(&self) -> Result<(), SelectionError> {
        self.select_target(SelectionTarget::UnionNew)
    }
    pub(super) fn request_union(&self, id: uuid::Uuid) -> Result<(), SelectionError> {
        self.select_target(SelectionTarget::Union(id))
    }
    /// Canvas confirmation has already guarded the affected editor scope.
    pub(super) fn replace_canvas_people_target(
        &self,
        target: super::canvas::interaction::CanvasTarget,
    ) -> Result<(), SelectionError> {
        use super::canvas::interaction::CanvasTarget;
        self.replace_target(match target {
            CanvasTarget::Person(id) => SelectionTarget::Person(id),
            CanvasTarget::Parentage(id) => SelectionTarget::Parentage(id),
            CanvasTarget::Union(id) => SelectionTarget::Union(id),
            _ => unreachable!("only people and relationship editors use this guard"),
        })
    }
    pub(super) fn apply_canvas_people_drafts(
        &self,
        target: Option<super::canvas::interaction::CanvasTarget>,
    ) -> Result<(), Rc<PeopleError>> {
        use super::canvas::interaction::CanvasTarget;
        self.apply_pending_drafts(match target {
            Some(CanvasTarget::Parentage(id)) => SelectionTarget::Parentage(id),
            Some(CanvasTarget::Union(id)) => SelectionTarget::Union(id),
            _ => SelectionTarget::NewPerson,
        })
    }
    fn select_target(&self, target: SelectionTarget) -> Result<(), SelectionError> {
        if self.history_pending() {
            return Err(SelectionError::UnsavedEditor);
        }
        let dirty = match target {
            SelectionTarget::Person(_) | SelectionTarget::NewPerson => {
                self.editor().is_some_and(|editor| editor.is_dirty())
                    || (self
                        .window
                        .borrow()
                        .as_ref()
                        .and_then(Weak::upgrade)
                        .is_some()
                        && self.relationship_navigation_dirty())
            }
            SelectionTarget::ParentageNew(_) | SelectionTarget::Parentage(_) => {
                self.relationship_confirmation_pending() || self.parentage_navigation_dirty()
            }
            SelectionTarget::UnionNew | SelectionTarget::Union(_) => {
                self.relationship_confirmation_pending() || self.union_navigation_dirty()
            }
        };
        if dirty {
            self.people_state.borrow_mut().pending_selection = Some(target);
            self.sync_people_window(false);
            return Err(SelectionError::UnsavedEditor);
        }
        self.replace_target(target)
    }
    fn replace_target(&self, target: SelectionTarget) -> Result<(), SelectionError> {
        match target {
            SelectionTarget::Person(_) | SelectionTarget::NewPerson => self.replace_editor(target),
            SelectionTarget::ParentageNew(direction) => {
                self.people_state.borrow_mut().pending_selection = None;
                self.show_new_parentage(direction);
                Ok(())
            }
            SelectionTarget::Parentage(id) => {
                if !self
                    .session
                    .borrow()
                    .document()
                    .parentages
                    .contains_key(&id)
                {
                    return Err(SelectionError::MissingPerson);
                }
                self.people_state.borrow_mut().pending_selection = None;
                self.cancel_relationship();
                self.show_parentage(id);
                Ok(())
            }
            SelectionTarget::UnionNew => {
                self.people_state.borrow_mut().pending_selection = None;
                self.show_new_union();
                Ok(())
            }
            SelectionTarget::Union(id) => {
                let vm = self
                    .union_editor(id)
                    .map_err(|_| SelectionError::MissingPerson)?;
                self.people_state.borrow_mut().pending_selection = None;
                self.cancel_relationship();
                self.show_union(&vm);
                Ok(())
            }
        }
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
            SelectionTarget::NewPerson => {
                let mut editor = PersonEditorVm::new_person();
                let position = self
                    .canvas_viewport()
                    .screen_to_world(crate::domain::geometry::Point { x: 100.0, y: 100.0 });
                editor.moved_to(position);
                (None, editor)
            }
            _ => unreachable!("relationship targets are handled before replacing a person"),
        };
        let mut state = self.people_state.borrow_mut();
        state.selected = selected;
        state.editor = Some(editor);
        state.pending_selection = None;
        state.pending_delete = None;
        state.error = None;
        drop(state);
        self.remember_canvas_selection(
            selected.map(super::canvas::interaction::CanvasTarget::Person),
        );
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
            self.apply_pending_drafts(target)?;
        }
        self.replace_target(target).map_err(|_| {
            let error = Rc::new(PeopleError::MissingPerson);
            self.people_state.borrow_mut().error = Some(error.clone());
            error
        })
    }
    fn apply_pending_drafts(&self, target: SelectionTarget) -> Result<(), Rc<PeopleError>> {
        let (include_person, relationship_scope) = match target {
            SelectionTarget::Person(_) | SelectionTarget::NewPerson => {
                (true, RelationshipDraftScope::All)
            }
            SelectionTarget::ParentageNew(_) | SelectionTarget::Parentage(_) => {
                (false, RelationshipDraftScope::Parentage)
            }
            SelectionTarget::UnionNew | SelectionTarget::Union(_) => {
                (false, RelationshipDraftScope::Union)
            }
        };
        if self.relationship_confirmation_pending() {
            return Err(Rc::new(PeopleError::Relationship(RelationshipError {
                code: RelationshipErrorCode::Warning,
                detail: "relationship warning requires a decision".into(),
            })));
        }
        let person_command = if include_person {
            self.editor()
                .filter(PersonEditorVm::is_dirty)
                .map(|editor| {
                    let draft = editor.to_draft().map_err(PeopleError::Validation)?;
                    Ok(match editor.id {
                        Some(id) => DomainCommand::UpdatePerson { id, draft },
                        None => DomainCommand::AddPerson(draft),
                    })
                })
                .transpose()
                .map_err(|error| self.store_people_error(error))?
        } else {
            None
        };
        let operations = self
            .relationship_draft_operations(relationship_scope)
            .map_err(|error| self.store_relationship_error(error))?;
        if person_command.is_none() && operations.is_empty() {
            return Ok(());
        }

        let document = self.session.borrow().document().clone();
        let before = document.validate();
        let mut preview = CommandTransaction::new(&document);
        if let Some(command) = person_command.clone() {
            preview
                .apply(command)
                .map_err(|error| self.store_people_error(PeopleError::Command(error.into())))?;
        }
        for operation in &operations {
            execute(&mut preview, operation)
                .map_err(|error| self.store_relationship_error(error))?;
        }
        if let Some(issue) = preview
            .document()
            .validate()
            .iter()
            .find(|issue| issue.severity == IssueSeverity::Error && !before.contains(issue))
        {
            return Err(self.store_relationship_error(RelationshipError {
                code: RelationshipErrorCode::InvalidDocument,
                detail: issue.message.clone(),
            }));
        }
        let warnings = preview
            .document()
            .validate()
            .iter()
            .filter(|issue| issue.severity == IssueSeverity::Warning && !before.contains(issue))
            .map(|issue| match issue.code {
                "age_gap" => RelationshipErrorCode::AgeGap,
                "consanguinity" => RelationshipErrorCode::Consanguinity,
                _ => RelationshipErrorCode::Warning,
            })
            .collect::<Vec<_>>();
        if !warnings.is_empty() && !operations.is_empty() {
            self.queue_relationship_warning(
                Operation::DraftBatch {
                    person: person_command.clone(),
                    relationships: operations.clone(),
                },
                warnings,
            );
            return Err(Rc::new(PeopleError::Relationship(RelationshipError {
                code: RelationshipErrorCode::Warning,
                detail: "relationship warning requires a decision".into(),
            })));
        }

        let applied_person = self
            .session
            .borrow_mut()
            .transact(|transaction| -> Result<Option<PersonId>, PeopleError> {
                let person = if let Some(command) = person_command {
                    let existing = match &command {
                        DomainCommand::UpdatePerson { id, .. } => Some(*id),
                        _ => None,
                    };
                    let changes = transaction.apply(command).map_err(SessionError::from)?;
                    existing.or_else(|| changes.created.first().copied())
                } else {
                    None
                };
                for operation in &operations {
                    execute(transaction, operation)?;
                }
                Ok(person)
            })
            .map_err(|error| match error {
                PeopleError::Relationship(error) => self.store_relationship_error(error),
                error => self.store_people_error(error),
            })?;
        if let Some(id) = applied_person {
            let person = self.session.borrow().document().persons[&id].clone();
            {
                let mut state = self.people_state.borrow_mut();
                state.selected = Some(id);
                state.editor = Some(PersonEditorVm::from_person(&person));
                state.error = None;
            }
            self.people_model.upsert(&person);
        }
        self.cancel_relationship();
        self.sync_relationships();
        self.sync_content_models();
        Ok(())
    }
    pub(super) fn resume_pending_selection_after_batch(&self, person_applied: bool) {
        if person_applied
            && let Some(id) = self.selected_person()
            && let Some(person) = self.session.borrow().document().persons.get(&id)
        {
            self.people_model.upsert(person);
            self.sync_content_models();
        }
        let target = self.people_state.borrow().pending_selection;
        let Some(target) = target else {
            self.resume_pending_canvas_selection_after_batch();
            return;
        };
        let replace_person_form = matches!(
            target,
            SelectionTarget::Person(_) | SelectionTarget::NewPerson
        );
        if self.replace_target(target).is_err() {
            let _ = self.store_people_error(PeopleError::MissingPerson);
        }
        self.sync_people_window(replace_person_form);
    }
    fn store_people_error(&self, error: PeopleError) -> Rc<PeopleError> {
        let error = Rc::new(error);
        self.people_state.borrow_mut().error = Some(error.clone());
        error
    }
    fn store_relationship_error(&self, error: RelationshipError) -> Rc<PeopleError> {
        let _ = self.relation_result::<()>(Err(error.clone()));
        Rc::new(PeopleError::Relationship(error))
    }
    pub fn discard_person(&self) {
        let target = self
            .selected_person()
            .map(SelectionTarget::Person)
            .unwrap_or(SelectionTarget::NewPerson);
        let _ = self.replace_target(target);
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
