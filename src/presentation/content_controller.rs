use super::{
    AppController, ContentErrorCode as Code, ContentUi, EventEditorVm, GroupEditorVm,
    ParticipationRow, PersonChoice, PersonPickerKind, PersonRowVm, Section, SelectionDecision,
};
use crate::{
    application::{DocumentRepository, SessionError},
    domain::*,
};
use slint::{ComponentHandle, Model, VecModel, Weak};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{detail}")]
pub struct ContentError {
    pub code: Code,
    pub detail: String,
}
impl ContentError {
    pub(super) fn new(code: Code, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}
impl From<SessionError> for ContentError {
    fn from(e: SessionError) -> Self {
        let code = match &e {
            SessionError::Domain(DomainError::MissingEntity { .. }) => Code::Missing,
            SessionError::Domain(DomainError::DuplicateRelation { .. }) => Code::Duplicate,
            SessionError::Domain(DomainError::InvalidDate { .. }) => Code::InvalidDate,
            SessionError::Domain(DomainError::InvalidPosition { .. }) => Code::InvalidPosition,
            SessionError::Domain(DomainError::AmbiguousEntityId { .. }) => Code::Command,
            _ => Code::Command,
        };
        Self::new(code, e.to_string())
    }
}
impl From<DomainError> for ContentError {
    fn from(error: DomainError) -> Self {
        Self::from(SessionError::from(error))
    }
}
#[derive(Clone, Copy)]
enum Target {
    Group(Option<Uuid>),
    Event(Option<Uuid>),
    Navigation(i32),
    WorkbenchView(bool),
    NewContent(i32),
    NewPerson,
    Canvas(Option<super::canvas::interaction::CanvasTarget>, bool),
}
#[derive(Default)]
pub(super) struct ContentState {
    group: Option<GroupEditorVm>,
    event: Option<EventEditorVm>,
    pending: Option<Target>,
    error: Option<ContentError>,
    groups: Rc<VecModel<PersonRowVm>>,
    events: Rc<VecModel<PersonRowVm>>,
    members: Rc<VecModel<PersonRowVm>>,
    participations: Rc<VecModel<ParticipationRow>>,
    group_targets: Rc<VecModel<PersonRowVm>>,
    event_targets: Rc<VecModel<PersonRowVm>>,
}
fn missing() -> ContentError {
    ContentError::new(Code::Missing, "missing selected record")
}
fn key(s: &str) -> Result<Uuid, ContentError> {
    s.parse().map_err(|_| missing())
}
fn line_direction(choice: i32) -> Result<EventLineDirection, ContentError> {
    match choice {
        0 => Ok(EventLineDirection::ArrowToEvent),
        1 => Ok(EventLineDirection::ArrowToPerson),
        2 => Ok(EventLineDirection::Line),
        _ => Err(ContentError::new(
            Code::InvalidChoice,
            "unknown line direction",
        )),
    }
}
fn direction_index(direction: EventLineDirection) -> i32 {
    match direction {
        EventLineDirection::ArrowToEvent => 0,
        EventLineDirection::ArrowToPerson => 1,
        EventLineDirection::Line => 2,
    }
}
// Reconcile identity and emit only precise changes; never reset a bound model.
fn reconcile<T: Clone + PartialEq + 'static>(
    model: &VecModel<T>,
    next: Vec<T>,
    key: impl Fn(&T) -> slint::SharedString,
) {
    let keys = next.iter().map(&key).collect::<BTreeSet<_>>();
    for i in (0..model.row_count()).rev() {
        if !keys.contains(&key(&model.row_data(i).unwrap())) {
            model.remove(i);
        }
    }
    for (i, row) in next.into_iter().enumerate() {
        if let Some(current) = model.row_data(i) {
            if key(&current) == key(&row) {
                if current != row {
                    model.set_row_data(i, row);
                }
                continue;
            }
            if let Some(old) =
                (i + 1..model.row_count()).find(|n| key(&model.row_data(*n).unwrap()) == key(&row))
            {
                model.remove(old);
            }
        }
        model.insert(i, row);
    }
}
impl<R: DocumentRepository> AppController<R> {
    pub(super) fn record_canvas_move_error(&self, error: SessionError) {
        let _ = self.result::<()>(Err(error.into()));
    }
    pub(super) fn rebase_moved_event_editor(
        &self,
        positions: &std::collections::BTreeMap<Uuid, crate::domain::geometry::Point>,
    ) {
        if let Some(editor) = self.content_state.borrow_mut().event.as_mut()
            && let Some(position) = editor.id.and_then(|id| positions.get(&id))
        {
            editor.moved_to(*position);
        }
        self.sync_content_status(true);
    }
    pub(super) fn content_pending(&self) -> bool {
        self.content_state.borrow().pending.is_some()
    }
    /// Inspector actions must not bypass the atomic canvas selection decision.
    /// Other content decisions still use relationship callbacks to apply drafts.
    pub(super) fn canvas_selection_pending(&self) -> bool {
        matches!(
            self.content_state.borrow().pending,
            Some(Target::Canvas(_, _))
        )
    }
    pub(super) fn publish_content_editors(
        &self,
        group: Option<Uuid>,
        event: Option<Uuid>,
        clear: bool,
    ) {
        let doc = self.relationship_document();
        {
            let mut state = self.content_state.borrow_mut();
            state.pending = None;
            state.error = None;
            if clear {
                state.group = None;
                state.event = None;
            } else {
                state.group = group
                    .and_then(|id| doc.visual_groups.get(&id))
                    .map(GroupEditorVm::from_group);
                state.event = event
                    .and_then(|id| doc.events.get(&id))
                    .map(EventEditorVm::from_event);
            }
        }
        self.sync_content_models();
        self.sync_content_status(true);
    }
    pub fn group_editor(&self) -> Option<GroupEditorVm> {
        self.content_state.borrow().group.clone()
    }
    pub fn event_editor(&self) -> Option<EventEditorVm> {
        self.content_state.borrow().event.clone()
    }
    pub fn selected_group(&self) -> Option<Uuid> {
        self.content_state
            .borrow()
            .group
            .as_ref()
            .and_then(|e| e.id)
    }
    pub fn selected_event(&self) -> Option<Uuid> {
        self.content_state
            .borrow()
            .event
            .as_ref()
            .and_then(|e| e.id)
    }
    pub fn last_content_error(&self) -> Option<ContentError> {
        self.content_state.borrow().error.clone()
    }
    fn result<T>(&self, r: Result<T, ContentError>) -> Result<T, ContentError> {
        self.content_state.borrow_mut().error = r.as_ref().err().cloned();
        self.sync_content_status(false);
        r
    }
    pub fn edit_group(&self, f: impl FnOnce(&mut GroupEditorVm)) {
        if let Some(e) = self.content_state.borrow_mut().group.as_mut() {
            f(e);
        }
        self.sync_content_status(false);
    }
    pub fn edit_event(&self, f: impl FnOnce(&mut EventEditorVm)) {
        if let Some(e) = self.content_state.borrow_mut().event.as_mut() {
            f(e);
        }
        self.sync_content_status(false);
    }
    pub fn new_group(&self) -> Result<(), ContentError> {
        self.request_content(Target::Group(None))
    }
    pub fn new_event(&self) -> Result<(), ContentError> {
        self.request_content(Target::Event(None))
    }
    pub fn select_group(&self, id: Uuid) -> Result<(), ContentError> {
        if !self
            .session
            .borrow()
            .document()
            .visual_groups
            .contains_key(&id)
        {
            return self.result(Err(missing()));
        }
        if self.selected_group() == Some(id) {
            return Ok(());
        }
        self.request_content(Target::Group(Some(id)))
    }
    pub fn select_event(&self, id: Uuid) -> Result<(), ContentError> {
        if !self.session.borrow().document().events.contains_key(&id) {
            return self.result(Err(missing()));
        }
        if self.selected_event() == Some(id) {
            return Ok(());
        }
        self.request_content(Target::Event(Some(id)))
    }
    pub(super) fn request_navigation(&self, index: i32) -> bool {
        if self.active_section().navigation_index() == index {
            return true;
        }
        self.request_content(Target::Navigation(index)).is_ok()
    }
    pub(super) fn request_new_person(&self) {
        let _ = self.request_content(Target::NewPerson);
    }
    pub(super) fn request_workbench_view(&self, timeline: bool) {
        if self.content_pending() || self.people_pending() || self.history_pending() {
            return;
        }
        // The same editor can accompany either view without resolving its drafts.
        let section = self.active_section();
        if section.navigation_index() < 4 && (!timeline || section == Section::People) {
            if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
                window.set_timeline_view(timeline);
            }
            return;
        }
        let _ = self.request_content(Target::WorkbenchView(timeline));
    }
    fn dirty_for(&self, target: Target) -> bool {
        match target {
            Target::Canvas(target, _) => {
                use super::canvas::interaction::CanvasTarget;
                let person = matches!(target, Some(CanvasTarget::Person(_)) | None);
                (person
                    && (self.editor().is_some_and(|e| e.is_dirty())
                        || self.relationship_navigation_dirty()
                        || self.relationship_confirmation_pending()))
                    || (matches!(target, Some(CanvasTarget::Parentage(_)))
                        && (self.parentage_navigation_dirty()
                            || self.relationship_confirmation_pending()))
                    || (matches!(target, Some(CanvasTarget::Union(_)))
                        && (self.union_navigation_dirty()
                            || self.relationship_confirmation_pending()))
                    || (matches!(target, Some(CanvasTarget::Group(_)))
                        && self.group_editor().is_some_and(|e| e.is_dirty()))
                    || (matches!(
                        target,
                        Some(CanvasTarget::Event(_) | CanvasTarget::Participation { .. })
                    ) && self.event_editor().is_some_and(|e| e.is_dirty()))
            }
            Target::Group(_) => self.group_editor().is_some_and(|e| e.is_dirty()),
            Target::Event(_) => self.event_editor().is_some_and(|e| e.is_dirty()),
            Target::NewContent(index) => {
                self.dirty_for(Target::Navigation(index))
                    || if index == 2 {
                        self.group_editor().is_some_and(|e| e.is_dirty())
                    } else {
                        self.event_editor().is_some_and(|e| e.is_dirty())
                    }
            }
            Target::Navigation(_) | Target::NewPerson | Target::WorkbenchView(_) => {
                match self.active_section() {
                    Section::Groups => self.group_editor().is_some_and(|e| e.is_dirty()),
                    Section::Events => self.event_editor().is_some_and(|e| e.is_dirty()),
                    Section::People | Section::Relationships => {
                        self.editor().is_some_and(|e| e.is_dirty())
                            || self.relationship_navigation_dirty()
                    }
                    _ => false,
                }
            }
        }
    }
    fn request_content(&self, target: Target) -> Result<(), ContentError> {
        if self.history_pending() {
            return Err(ContentError::new(
                Code::Unsaved,
                "history confirmation pending",
            ));
        }
        if self.dirty_for(target) {
            self.content_state.borrow_mut().pending = Some(target);
            return self.result(Err(ContentError::new(Code::Unsaved, "unsaved editor")));
        }
        self.replace_content(target)
    }
    pub(super) fn request_canvas_selection(
        &self,
        target: Option<super::canvas::interaction::CanvasTarget>,
        control: bool,
    ) -> Result<(), ContentError> {
        if self.content_pending() || self.people_pending() {
            return Err(ContentError::new(
                Code::Unsaved,
                "selection decision pending",
            ));
        }
        self.request_content(Target::Canvas(target, control))
    }
    pub(super) fn resume_pending_canvas_selection_after_batch(&self) {
        let pending = self.content_state.borrow().pending;
        if let Some(target @ Target::Canvas(_, _)) = pending {
            let result = self.replace_content(target);
            let _ = self.result(result);
        }
    }
    fn replace_content(&self, target: Target) -> Result<(), ContentError> {
        match target {
            Target::Canvas(target, control) => {
                self.apply_canvas_selection(target, control)?;
            }
            Target::Group(id) => {
                let editor = match id {
                    Some(id) => GroupEditorVm::from_group(
                        self.session
                            .borrow()
                            .document()
                            .visual_groups
                            .get(&id)
                            .ok_or_else(missing)?,
                    ),
                    None => GroupEditorVm::new_group(),
                };
                self.content_state.borrow_mut().group = Some(editor);
                self.remember_canvas_selection(
                    id.map(super::canvas::interaction::CanvasTarget::Group),
                );
            }
            Target::Event(id) => {
                let editor = match id {
                    Some(id) => EventEditorVm::from_event(
                        self.session
                            .borrow()
                            .document()
                            .events
                            .get(&id)
                            .ok_or_else(missing)?,
                    ),
                    None => EventEditorVm::new_event(),
                };
                self.content_state.borrow_mut().event = Some(editor);
                self.remember_canvas_selection(
                    id.map(super::canvas::interaction::CanvasTarget::Event),
                );
            }
            Target::Navigation(index) => {
                self.set_navigation_index(index);
            }
            Target::WorkbenchView(timeline) => {
                if timeline || self.active_section().navigation_index() >= 4 {
                    self.set_navigation_index(0);
                }
                if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
                    window.set_timeline_view(timeline);
                }
            }
            Target::NewContent(index) => {
                if index == 2 {
                    self.new_group()?;
                } else {
                    self.new_event()?;
                }
                self.set_navigation_index(index);
            }
            Target::NewPerson => {
                self.set_navigation_index(0);
                self.new_person()
                    .map_err(|e| ContentError::new(Code::Unsaved, e.to_string()))?;
                self.sync_people_window(true);
            }
        }
        {
            let mut s = self.content_state.borrow_mut();
            s.pending = None;
            s.error = None;
        }
        self.sync_content_models();
        self.sync_content_status(true);
        Ok(())
    }
    pub fn resolve_content_selection(
        &self,
        decision: SelectionDecision,
    ) -> Result<(), ContentError> {
        let pending = self.content_state.borrow().pending;
        if decision == SelectionDecision::Cancel {
            self.content_state.borrow_mut().pending = None;
            return self.result(Ok(()));
        }
        let Some(target) = pending else {
            return Ok(());
        };
        if let Target::Canvas(canvas_target, _) = target {
            use super::canvas::interaction::CanvasTarget;
            let person = matches!(canvas_target, Some(CanvasTarget::Person(_)) | None);
            let relation = matches!(
                canvas_target,
                Some(CanvasTarget::Parentage(_) | CanvasTarget::Union(_))
            ) || person;
            if decision == SelectionDecision::Apply {
                if relation {
                    let result = self
                        .apply_canvas_people_drafts(canvas_target)
                        .map_err(|e| ContentError::new(Code::RelationshipPending, e.to_string()));
                    self.sync_people_window(true);
                    self.result(result)?;
                }
                if matches!(canvas_target, Some(CanvasTarget::Group(_)))
                    && self.group_editor().is_some_and(|e| e.is_dirty())
                {
                    self.apply_group()?;
                }
                if matches!(
                    canvas_target,
                    Some(CanvasTarget::Event(_) | CanvasTarget::Participation { .. })
                ) && self.event_editor().is_some_and(|e| e.is_dirty())
                {
                    self.apply_event()?;
                }
            } else {
                if person {
                    self.discard_person();
                }
                if matches!(canvas_target, Some(CanvasTarget::Group(_))) {
                    self.discard_group();
                }
                if matches!(
                    canvas_target,
                    Some(CanvasTarget::Event(_) | CanvasTarget::Participation { .. })
                ) {
                    self.discard_event();
                }
            }
            return self.replace_content(target);
        }
        let section = match target {
            Target::Group(_) => Section::Groups,
            Target::Event(_) => Section::Events,
            Target::Navigation(_)
            | Target::NewPerson
            | Target::WorkbenchView(_)
            | Target::NewContent(_) => self.active_section(),
            Target::Canvas(_, _) => unreachable!("canvas selection resolved above"),
        };
        if decision == SelectionDecision::Apply {
            match section {
                Section::Groups => {
                    self.apply_group()?;
                }
                Section::Events => {
                    self.apply_event()?;
                }
                Section::People | Section::Relationships => {
                    if self.relationship_confirmation_pending() {
                        return self.result(Err(ContentError::new(
                            Code::RelationshipPending,
                            "resolve relationship form or warning first",
                        )));
                    }
                    if self.editor().is_some_and(|e| e.is_dirty()) {
                        let result = self
                            .apply_person()
                            .map_err(|e| ContentError::new(Code::Command, e.to_string()));
                        // Validation belongs to the current draft even when Apply fails.
                        // Publish its field issues before returning, retaining the pending target.
                        self.sync_people_window(true);
                        self.result(result)?;
                    }
                    if !self.apply_relationship_navigation() {
                        return self.result(Err(ContentError::new(
                            Code::RelationshipPending,
                            "resolve relationship form or warning first",
                        )));
                    }
                }
                _ => {}
            }
        } else {
            match section {
                Section::Groups => self.discard_group(),
                Section::Events => self.discard_event(),
                Section::People | Section::Relationships => {
                    self.discard_person();
                    self.sync_people_window(true);
                }
                _ => {}
            }
        }
        if let Target::NewContent(index) = target
            && section.navigation_index() != index
        {
            self.resolve_creation_destination(index, decision)?;
        }
        self.replace_content(target)
    }
    // A canvas selection can retain drafts in another editor. Resolve that draft
    // before replacing it, while the originally active section remains visible.
    fn resolve_creation_destination(
        &self,
        index: i32,
        decision: SelectionDecision,
    ) -> Result<(), ContentError> {
        match index {
            2 if self.group_editor().is_some_and(|e| e.is_dirty()) => {
                if decision == SelectionDecision::Apply {
                    self.apply_group()?;
                } else {
                    self.discard_group();
                }
            }
            3 if self.event_editor().is_some_and(|e| e.is_dirty()) => {
                if decision == SelectionDecision::Apply {
                    self.apply_event()?;
                } else {
                    self.discard_event();
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn discard_group(&self) {
        let id = self.selected_group();
        let _ = self.replace_content(Target::Group(id));
    }
    pub fn discard_event(&self) {
        let id = self.selected_event();
        let _ = self.replace_content(Target::Event(id));
    }
    pub fn apply_group(&self) -> Result<Uuid, ContentError> {
        self.apply_group_with_members(None)
    }
    fn apply_group_with_members(
        &self,
        desired: Option<BTreeSet<PersonId>>,
    ) -> Result<Uuid, ContentError> {
        let r = (|| {
            let e = self.group_editor().ok_or_else(missing)?;
            let draft = e.to_draft()?;
            let id = self.session.borrow_mut().transact(|tx| {
                let changes = tx.apply(match e.id {
                    Some(id) => DomainCommand::UpdateVisualGroup { id, draft },
                    None => DomainCommand::AddVisualGroup(draft),
                })?;
                let group =
                    e.id.or_else(|| changes.created.first().copied())
                        .ok_or_else(missing)?;
                if let Some(desired) = desired {
                    let existing = tx
                        .document()
                        .visual_group_members
                        .iter()
                        .filter(|member| member.group == group)
                        .map(|member| member.person)
                        .collect::<BTreeSet<_>>();
                    for &person in existing.difference(&desired) {
                        tx.apply(DomainCommand::RemoveVisualGroupMember { group, person })?;
                    }
                    for &person in desired.difference(&existing) {
                        tx.apply(DomainCommand::AddVisualGroupMember { group, person })?;
                    }
                }
                Ok::<_, ContentError>(group)
            })?;
            let saved =
                GroupEditorVm::from_group(&self.session.borrow().document().visual_groups[&id]);
            self.content_state.borrow_mut().group = Some(saved);
            self.remember_canvas_selection(Some(super::canvas::interaction::CanvasTarget::Group(
                id,
            )));
            self.sync_content_models();
            self.sync_content_status(true);
            Ok(id)
        })();
        self.result(r)
    }
    pub fn apply_event(&self) -> Result<Uuid, ContentError> {
        self.apply_event_with_participants(None)
    }
    fn apply_event_with_participants(
        &self,
        desired: Option<BTreeMap<PersonId, EventLineDirection>>,
    ) -> Result<Uuid, ContentError> {
        let r = (|| {
            let e = self.event_editor().ok_or_else(missing)?;
            let draft = e.to_draft()?;
            let id = self.session.borrow_mut().transact(|tx| {
                let changes = tx.apply(match e.id {
                    Some(id) => DomainCommand::UpdateEvent { id, draft },
                    None => DomainCommand::AddEvent(draft),
                })?;
                let event =
                    e.id.or_else(|| changes.created.first().copied())
                        .ok_or_else(missing)?;
                if let Some(desired) = desired {
                    let existing = tx
                        .document()
                        .event_participations
                        .iter()
                        .filter(|(key, _)| key.event == event)
                        .map(|(key, link)| (key.person, link.clone()))
                        .collect::<BTreeMap<_, _>>();
                    for &person in existing
                        .keys()
                        .filter(|person| !desired.contains_key(person))
                    {
                        tx.apply(DomainCommand::RemoveEventParticipation { event, person })?;
                    }
                    for (person, direction) in desired {
                        match existing.get(&person) {
                            Some(link) if link.direction != direction => {
                                tx.apply(DomainCommand::UpdateEventParticipation {
                                    event,
                                    person,
                                    direction,
                                    note: link.note.clone(),
                                })?;
                            }
                            Some(_) => {}
                            None => {
                                tx.apply(DomainCommand::AddEventParticipation {
                                    event,
                                    person,
                                    direction,
                                    note: String::new(),
                                })?;
                            }
                        }
                    }
                }
                Ok::<_, ContentError>(event)
            })?;
            let saved = EventEditorVm::from_event(&self.session.borrow().document().events[&id]);
            self.content_state.borrow_mut().event = Some(saved);
            self.remember_canvas_selection(Some(super::canvas::interaction::CanvasTarget::Event(
                id,
            )));
            self.sync_content_models();
            self.sync_content_status(true);
            Ok(id)
        })();
        self.result(r)
    }
    pub fn delete_group(&self, id: Uuid) -> Result<(), ContentError> {
        let r = self
            .session
            .borrow_mut()
            .apply(DomainCommand::RemoveVisualGroup(id))
            .map_err(Into::into);
        self.result(r)?;
        {
            let mut s = self.content_state.borrow_mut();
            if s.group.as_ref().and_then(|e| e.id) == Some(id) {
                s.group = None;
            }
        }
        self.sync_content_models();
        self.sync_content_status(true);
        Ok(())
    }
    pub fn delete_event(&self, id: Uuid) -> Result<(), ContentError> {
        let r = self
            .session
            .borrow_mut()
            .apply(DomainCommand::RemoveEvent(id))
            .map_err(Into::into);
        self.result(r)?;
        {
            let mut s = self.content_state.borrow_mut();
            if s.event.as_ref().and_then(|e| e.id) == Some(id) {
                s.event = None;
            }
        }
        self.sync_content_models();
        self.sync_content_status(true);
        Ok(())
    }
    fn content_command(&self, c: DomainCommand) -> Result<(), ContentError> {
        let r = self
            .session
            .borrow_mut()
            .apply(c)
            .map(|_| ())
            .map_err(Into::into);
        self.result(r)?;
        self.sync_content_models();
        Ok(())
    }
    pub fn add_group_member(&self, group: Uuid, person: Uuid) -> Result<(), ContentError> {
        self.content_command(DomainCommand::AddVisualGroupMember { group, person })
    }
    pub fn remove_group_member(&self, group: Uuid, person: Uuid) -> Result<(), ContentError> {
        self.content_command(DomainCommand::RemoveVisualGroupMember { group, person })
    }
    pub fn add_event_participation(
        &self,
        event: Uuid,
        person: Uuid,
        direction: EventLineDirection,
        note: String,
    ) -> Result<(), ContentError> {
        self.content_command(DomainCommand::AddEventParticipation {
            event,
            person,
            direction,
            note,
        })
    }
    pub fn update_event_participation(
        &self,
        event: Uuid,
        person: Uuid,
        direction: EventLineDirection,
        note: String,
    ) -> Result<(), ContentError> {
        self.content_command(DomainCommand::UpdateEventParticipation {
            event,
            person,
            direction,
            note,
        })
    }
    pub fn remove_event_participation(
        &self,
        event: Uuid,
        person: Uuid,
    ) -> Result<(), ContentError> {
        self.content_command(DomainCommand::RemoveEventParticipation { event, person })
    }
    fn picker_people(&self, kind: PersonPickerKind) -> Vec<PersonChoice> {
        let group = self.selected_group();
        let event = self.selected_event();
        let language = self.settings.borrow().language;
        let session = self.session.borrow();
        let doc = session.document();
        let mut people = doc.persons.values().collect::<Vec<_>>();
        people.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        let mut names = BTreeMap::new();
        for person in &people {
            *names.entry(person.name.as_str()).or_insert(0) += 1;
        }
        people
            .into_iter()
            .map(|person| {
                let link = event.and_then(|event| {
                    doc.event_participations.get(&EventParticipationKey {
                        event,
                        person: person.id,
                    })
                });
                let included = match kind {
                    PersonPickerKind::Group => group.is_some_and(|group| {
                        doc.visual_group_members.contains(&VisualGroupMember {
                            group,
                            person: person.id,
                        })
                    }),
                    PersonPickerKind::Event => link.is_some(),
                    PersonPickerKind::None => false,
                };
                let id = person.id.to_string();
                let detail = if names[person.name.as_str()] > 1 {
                    match person.birth {
                        Some(birth) => format!(
                            "{} · {}",
                            super::workbench::date_label(Some(birth), language),
                            &id[..8]
                        ),
                        None => id[..8].to_owned(),
                    }
                } else {
                    String::new()
                };
                PersonChoice {
                    id: id.into(),
                    name: person.name.clone().into(),
                    detail: detail.into(),
                    included,
                    direction: link.map_or(2, |link| direction_index(link.direction)),
                }
            })
            .collect()
    }
    fn apply_picker(&self, ui: &ContentUi) -> Result<(), ContentError> {
        let people = ui.get_picker_people();
        let included = people.iter().filter(|person| person.included);
        match ui.get_picker_kind() {
            PersonPickerKind::Group => {
                let members = included
                    .map(|person| key(&person.id))
                    .collect::<Result<_, _>>()?;
                self.apply_group_with_members(Some(members))?;
            }
            PersonPickerKind::Event => {
                let links = included
                    .map(|person| Ok((key(&person.id)?, line_direction(person.direction)?)))
                    .collect::<Result<_, ContentError>>()?;
                self.apply_event_with_participants(Some(links))?;
            }
            PersonPickerKind::None => {}
        }
        Ok(())
    }
    pub(super) fn sync_content_models(&self) {
        self.sync_canvas();
        self.sync_workbench();
        let session = self.session.borrow();
        let doc = session.document();
        let state = self.content_state.borrow();
        let row = |id: Uuid, name: &str| PersonRowVm {
            id: id.to_string().into(),
            name: name.into(),
        };
        reconcile(
            &state.groups,
            doc.visual_groups
                .values()
                .map(|g| row(g.id, &g.name))
                .collect(),
            |r| r.id.clone(),
        );
        reconcile(
            &state.events,
            doc.events.values().map(|e| row(e.id, &e.name)).collect(),
            |r| r.id.clone(),
        );
        let group = state.group.as_ref().and_then(|e| e.id);
        let event = state.event.as_ref().and_then(|e| e.id);
        let mut persons = doc.persons.values().collect::<Vec<_>>();
        persons.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        let member = |p: Uuid| {
            group.is_some_and(|g| {
                doc.visual_group_members.contains(&VisualGroupMember {
                    group: g,
                    person: p,
                })
            })
        };
        let participating = |p: Uuid| {
            event.is_some_and(|e| {
                doc.event_participations
                    .contains_key(&EventParticipationKey {
                        event: e,
                        person: p,
                    })
            })
        };
        reconcile(
            &state.members,
            persons
                .iter()
                .filter(|p| member(p.id))
                .map(|p| row(p.id, &p.name))
                .collect(),
            |r| r.id.clone(),
        );
        reconcile(
            &state.group_targets,
            persons
                .iter()
                .filter(|p| !member(p.id))
                .map(|p| row(p.id, &p.name))
                .collect(),
            |r| r.id.clone(),
        );
        reconcile(
            &state.event_targets,
            persons
                .iter()
                .filter(|p| !participating(p.id))
                .map(|p| row(p.id, &p.name))
                .collect(),
            |r| r.id.clone(),
        );
        reconcile(
            &state.participations,
            persons
                .iter()
                .filter_map(|p| {
                    let participation = doc.event_participations.get(&EventParticipationKey {
                        event: event?,
                        person: p.id,
                    })?;
                    Some(ParticipationRow {
                        id: p.id.to_string().into(),
                        name: p.name.clone().into(),
                        direction: direction_index(participation.direction),
                        note: participation.note.clone().into(),
                    })
                })
                .collect(),
            |r| r.id.clone(),
        );
    }
    fn sync_content_status(&self, replace: bool) {
        self.sync_canvas();
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let ui = window.global::<ContentUi>();
        let s = self.content_state.borrow();
        ui.set_confirmation(s.pending.is_some());
        ui.set_error(s.error.as_ref().map(|e| e.code).unwrap_or(Code::None));
        ui.set_group_visible(s.group.is_some());
        ui.set_event_visible(s.event.is_some());
        ui.set_group_dirty(s.group.as_ref().is_some_and(|e| e.is_dirty()));
        ui.set_event_dirty(s.event.as_ref().is_some_and(|e| e.is_dirty()));
        ui.set_selected_group(
            s.group
                .as_ref()
                .and_then(|e| e.id)
                .map(|id| id.to_string())
                .unwrap_or_default()
                .into(),
        );
        ui.set_selected_event(
            s.event
                .as_ref()
                .and_then(|e| e.id)
                .map(|id| id.to_string())
                .unwrap_or_default()
                .into(),
        );
        if replace {
            ui.set_group_form(
                s.group
                    .as_ref()
                    .map(GroupEditorVm::form)
                    .unwrap_or_default(),
            );
            ui.set_event_form(
                s.event
                    .as_ref()
                    .map(EventEditorVm::form)
                    .unwrap_or_default(),
            );
        }
    }
    pub(super) fn bind_content(&self, window: &super::MainWindow)
    where
        R: 'static,
    {
        let ui = window.global::<ContentUi>();
        {
            let s = self.content_state.borrow();
            ui.set_groups(s.groups.clone().into());
            ui.set_events(s.events.clone().into());
            ui.set_members(s.members.clone().into());
            ui.set_participations(s.participations.clone().into());
            ui.set_group_targets(s.group_targets.clone().into());
            ui.set_event_targets(s.event_targets.clone().into());
        }
        self.sync_content_models();
        self.sync_content_status(true);
        let c = self.clone();
        ui.on_group_new(move || {
            let _ = c.request_content(Target::NewContent(2));
        });
        let c = self.clone();
        ui.on_event_new(move || {
            let _ = c.request_content(Target::NewContent(3));
        });
        let c = self.clone();
        ui.on_group_selected(move |id| {
            let r = key(&id).and_then(|id| c.select_group(id));
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_event_selected(move |id| {
            let r = key(&id).and_then(|id| c.select_event(id));
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_group_edited(move |form| {
            c.edit_group(|e| e.read_form(form));
        });
        let c = self.clone();
        ui.on_event_edited(move |form| {
            let mut r = Ok(());
            c.edit_event(|e| r = e.read_form(form));
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_group_apply(move || {
            let _ = c.apply_group();
        });
        let c = self.clone();
        ui.on_event_apply(move || {
            let _ = c.apply_event();
        });
        let c = self.clone();
        ui.on_group_discard(move || c.discard_group());
        let c = self.clone();
        ui.on_event_discard(move || c.discard_event());
        let c = self.clone();
        ui.on_group_delete(move |id| {
            let r = key(&id).and_then(|id| c.delete_group(id));
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_event_delete(move |id| {
            let r = key(&id).and_then(|id| c.delete_event(id));
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_member_add(move |id| {
            let r = (|| c.add_group_member(c.selected_group().ok_or_else(missing)?, key(&id)?))();
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_member_remove(move |id| {
            let r =
                (|| c.remove_group_member(c.selected_group().ok_or_else(missing)?, key(&id)?))();
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_participation_add(move |id| {
            let r = (|| {
                c.add_event_participation(
                    c.selected_event().ok_or_else(missing)?,
                    key(&id)?,
                    EventLineDirection::Line,
                    String::new(),
                )
            })();
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_participation_update(move |id, direction, note| {
            let r = (|| {
                c.update_event_participation(
                    c.selected_event().ok_or_else(missing)?,
                    key(&id)?,
                    line_direction(direction)?,
                    note.into(),
                )
            })();
            let _ = c.result(r);
        });
        let c = self.clone();
        ui.on_participation_remove(move |id| {
            let r = (|| {
                c.remove_event_participation(c.selected_event().ok_or_else(missing)?, key(&id)?)
            })();
            let _ = c.result(r);
        });
        let c = self.clone();
        let window_ref = window.as_weak();
        ui.on_picker_open(move |kind| {
            let Some(window) = window_ref.upgrade() else {
                return;
            };
            let ui = window.global::<ContentUi>();
            let available = match kind {
                PersonPickerKind::Group => ui.get_group_visible(),
                PersonPickerKind::Event => ui.get_event_visible(),
                PersonPickerKind::None => false,
            };
            if !window.get_modal_active() && available {
                let _ = c.result(Ok(()));
                ui.set_picker_people(Rc::new(VecModel::from(c.picker_people(kind))).into());
                ui.set_picker_kind(kind);
            }
        });
        let window_ref = window.as_weak();
        ui.on_picker_changed(move |index, included, direction| {
            let Some(window) = window_ref.upgrade() else {
                return;
            };
            let ui = window.global::<ContentUi>();
            let people = ui.get_picker_people();
            if let Ok(index) = usize::try_from(index)
                && line_direction(direction).is_ok()
                && let Some(mut person) = people.row_data(index)
            {
                let direction = if ui.get_picker_kind() == PersonPickerKind::Group {
                    2
                } else {
                    direction
                };
                if person.included != included || person.direction != direction {
                    person.included = included;
                    person.direction = direction;
                    people.set_row_data(index, person);
                }
            }
        });
        let c = self.clone();
        let window_ref = window.as_weak();
        ui.on_picker_resolved(move |accepted| {
            let Some(window) = window_ref.upgrade() else {
                return;
            };
            let ui = window.global::<ContentUi>();
            if accepted {
                let result = c.apply_picker(&ui);
                if c.result(result).is_err() {
                    return;
                }
            }
            ui.set_picker_kind(PersonPickerKind::None);
            ui.set_picker_people(Default::default());
        });
        let c = self.clone();
        ui.on_selection_resolved(move |choice| {
            let result = c.resolve_content_selection(match choice {
                0 => SelectionDecision::Apply,
                1 => SelectionDecision::Discard,
                _ => SelectionDecision::Cancel,
            });
            let _ = c.result(result);
        });
    }
}
