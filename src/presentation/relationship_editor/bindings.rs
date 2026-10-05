use super::*;
use crate::presentation::{
    DateForm, HistoricalDateVm, MainWindow, ParentageForm, PersonRowVm, RelationshipRow,
    RelationshipUi, UnionForm,
};
use slint::{ComponentHandle, Model, SharedString};

fn id(value: &str) -> Result<Uuid, RelationshipError> {
    value
        .parse()
        .map_err(|_| RelationshipError::new(Code::Missing, "invalid relationship identifier"))
}
fn date(
    form: DateForm,
    original: Option<date::HistoricalDate>,
) -> Result<Option<date::HistoricalDate>, RelationshipError> {
    let mut vm = HistoricalDateVm::from_date(original);
    vm.read_form(form)
        .map_err(|e| RelationshipError::new(Code::InvalidDate, e.detail))?;
    vm.to_date()
        .map_err(|e| RelationshipError::new(Code::InvalidDate, e))
}
fn parentage_form(vm: &ParentageEditorVm) -> ParentageForm {
    ParentageForm {
        id: vm.id.map(|id| id.to_string()).unwrap_or_default().into(),
        parent_id: vm.parent.to_string().into(),
        child_id: vm.child.to_string().into(),
        kind: vm.kind,
        custom_label: vm.custom_label.clone().into(),
        note: vm.note.clone().into(),
        valid_from: HistoricalDateVm::from_date(vm.valid_from).form(),
        valid_to: HistoricalDateVm::from_date(vm.valid_to).form(),
        union_id: vm.union.map(|id| id.to_string()).unwrap_or_default().into(),
        target_index: -1,
        ..Default::default()
    }
}
fn person_row(doc: &TreeDocument, id: Uuid) -> PersonRowVm {
    PersonRowVm {
        id: id.to_string().into(),
        name: doc
            .persons
            .get(&id)
            .map(|p| p.name.clone())
            .unwrap_or_default()
            .into(),
    }
}
fn union_form(doc: &TreeDocument, vm: &UnionEditorVm) -> UnionForm {
    let (kind, label) = match &vm.draft.kind {
        UnionKind::Marriage => (0, String::new()),
        UnionKind::Partnership => (1, String::new()),
        UnionKind::Custom(label) => (2, label.clone()),
    };
    UnionForm {
        id: vm.id.map(|id| id.to_string()).unwrap_or_default().into(),
        kind,
        custom_label: label.into(),
        started: HistoricalDateVm::from_date(vm.draft.started).form(),
        ended: HistoricalDateVm::from_date(vm.draft.ended).form(),
        ended_reason: vm.draft.ended_reason.clone().into(),
        note: vm.draft.note.clone().into(),
        members: Rc::new(VecModel::from(
            vm.participants
                .iter()
                .map(|id| person_row(doc, *id))
                .collect::<Vec<_>>(),
        ))
        .into(),
    }
}
/// Reconcile by identity. Existing rows get targeted notifications; unchanged rows are silent.
fn reconcile<T: Clone + PartialEq + 'static>(
    model: &VecModel<T>,
    next: Vec<T>,
    key: impl Fn(&T) -> SharedString,
) {
    let identities = next.iter().map(&key).collect::<BTreeSet<_>>();
    for index in (0..model.row_count()).rev() {
        if !identities.contains(&key(&model.row_data(index).unwrap())) {
            model.remove(index);
        }
    }
    for (index, row) in next.into_iter().enumerate() {
        if let Some(current) = model.row_data(index) {
            if key(&current) == key(&row) {
                if current != row {
                    model.set_row_data(index, row);
                }
                continue;
            }
            if let Some(old) = (index + 1..model.row_count())
                .find(|n| key(&model.row_data(*n).unwrap()) == key(&row))
            {
                model.remove(old);
            }
        }
        model.insert(index, row);
    }
}
impl<R: DocumentRepository> AppController<R> {
    /// Stage relationship drafts on isolated state. Warnings must first be explicitly resolved
    /// in the existing relationship UI, rather than silently accepted by File > Save.
    pub(in crate::presentation) fn stage_relationships(
        &self,
        document: &TreeDocument,
    ) -> Result<TreeDocument, String> {
        let candidate = self.stage_relationships_for_review(document)?;
        let before = document.validate();
        if candidate.validate().iter().any(|i| !before.contains(i)) {
            return Err("relationship validation requires explicit review".into());
        }
        Ok(candidate)
    }

    pub(in crate::presentation) fn stage_relationships_for_review(
        &self,
        document: &TreeDocument,
    ) -> Result<TreeDocument, String> {
        if self.relationship_confirmation_pending() {
            return Err("pending relationship warning".into());
        }
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return Ok(document.clone());
        };
        let ui = window.global::<RelationshipUi>();
        let mut tx = CommandTransaction::new(document);
        let before = document.validate();
        if ui.get_parentage_editing() {
            let vm = self
                .read_parentage(ui.get_parentage_form())
                .map_err(|e| e.detail)?;
            if vm
                .id
                .and_then(|id| {
                    document
                        .parentages
                        .get(&id)
                        .map(ParentageEditorVm::from_parentage)
                })
                .as_ref()
                != Some(&vm)
            {
                execute(&mut tx, &Operation::Parentage(vm)).map_err(|e| e.detail)?;
            }
        }
        if ui.get_union_editing() {
            let vm = self.read_union(ui.get_union_form()).map_err(|e| e.detail)?;
            if vm
                .id
                .and_then(|id| UnionEditorVm::from_document(document, id))
                .as_ref()
                != Some(&vm)
            {
                execute(&mut tx, &Operation::Union(vm)).map_err(|e| e.detail)?;
            }
        }
        if let Some(issue) = tx
            .document()
            .validate()
            .iter()
            .find(|i| i.severity == IssueSeverity::Error && !before.contains(i))
        {
            return Err(issue.message.clone());
        }
        Ok(tx.document().clone())
    }
    pub(in crate::presentation) fn relationship_confirmation_pending(&self) -> bool {
        self.relationship_state.borrow().pending.is_some()
    }
    pub(in crate::presentation) fn relationship_draft_operations(
        &self,
        scope: RelationshipDraftScope,
    ) -> Result<Vec<Operation>, RelationshipError> {
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return Ok(Vec::new());
        };
        let ui = window.global::<RelationshipUi>();
        let mut operations = Vec::new();
        if matches!(
            scope,
            RelationshipDraftScope::All | RelationshipDraftScope::Parentage
        ) && self.parentage_navigation_dirty()
        {
            operations.push(Operation::Parentage(
                self.read_parentage(ui.get_parentage_form())?,
            ));
        }
        if matches!(
            scope,
            RelationshipDraftScope::All | RelationshipDraftScope::Union
        ) && self.union_navigation_dirty()
        {
            operations.push(Operation::Union(self.read_union(ui.get_union_form())?));
        }
        Ok(operations)
    }
    pub(in crate::presentation) fn parentage_navigation_dirty(&self) -> bool {
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return false;
        };
        let ui = window.global::<RelationshipUi>();
        if !ui.get_parentage_editing() {
            return false;
        }
        let form = ui.get_parentage_form();
        let Ok(vm) = self.read_parentage(form) else {
            return true;
        };
        vm.id
            .and_then(|id| {
                self.session
                    .borrow()
                    .document()
                    .parentages
                    .get(&id)
                    .map(ParentageEditorVm::from_parentage)
            })
            .as_ref()
            != Some(&vm)
    }
    pub(in crate::presentation) fn union_navigation_dirty(&self) -> bool {
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return false;
        };
        let ui = window.global::<RelationshipUi>();
        if !ui.get_union_editing() {
            return false;
        }
        let Ok(vm) = self.read_union(ui.get_union_form()) else {
            return true;
        };
        vm.id.and_then(|id| self.union_editor(id).ok()).as_ref() != Some(&vm)
    }
    pub(in crate::presentation) fn apply_relationship_navigation(&self) -> bool {
        if self.relationship_confirmation_pending() {
            return false;
        }
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return true;
        };
        let ui = window.global::<RelationshipUi>();
        if ui.get_parentage_editing() {
            let dirty = self
                .read_parentage(ui.get_parentage_form())
                .map(|vm| {
                    vm.id
                        .and_then(|id| {
                            self.session
                                .borrow()
                                .document()
                                .parentages
                                .get(&id)
                                .map(ParentageEditorVm::from_parentage)
                        })
                        .as_ref()
                        != Some(&vm)
                })
                .unwrap_or(true);
            if dirty {
                ui.invoke_parentage_save();
                if self.relationship_confirmation_pending()
                    || self.last_relationship_error().is_some()
                {
                    return false;
                }
            }
        }
        if ui.get_union_editing() {
            let dirty = self
                .read_union(ui.get_union_form())
                .map(|vm| vm.id.and_then(|id| self.union_editor(id).ok()).as_ref() != Some(&vm))
                .unwrap_or(true);
            if dirty {
                ui.invoke_union_save();
                if self.relationship_confirmation_pending()
                    || self.last_relationship_error().is_some()
                {
                    return false;
                }
            }
        }
        !self.relationship_navigation_dirty()
    }
    pub(in crate::presentation) fn relationship_navigation_dirty(&self) -> bool {
        if self.relationship_state.borrow().pending.is_some() {
            return true;
        }
        self.parentage_navigation_dirty() || self.union_navigation_dirty()
    }
    pub(in crate::presentation) fn sync_relationships(&self) {
        self.sync_history();
        self.sync_canvas();
        let selected = self.selected_person();
        let session = self.session.borrow();
        let doc = session.document();
        let state = self.relationship_state.borrow();
        let row = |p: &Parentage, other: PersonId| {
            let vm = ParentageEditorVm::from_parentage(p);
            RelationshipRow {
                id: p.id.to_string().into(),
                name: self
                    .relationship_display_name(&person_row(doc, other).name)
                    .into(),
                person_id: other.to_string().into(),
                kind: vm.kind,
                custom_label: vm.custom_label.into(),
            }
        };
        reconcile(
            &state.parents,
            doc.parentages
                .values()
                .filter(|p| Some(p.child) == selected)
                .map(|p| row(p, p.parent))
                .collect(),
            |r| r.id.clone(),
        );
        reconcile(
            &state.children,
            doc.parentages
                .values()
                .filter(|p| Some(p.parent) == selected)
                .map(|p| row(p, p.child))
                .collect(),
            |r| r.id.clone(),
        );
        reconcile(
            &state.unions,
            doc.unions
                .keys()
                .filter(|id| {
                    doc.union_participants
                        .iter()
                        .any(|p| p.union == **id && Some(p.person) == selected)
                })
                .map(|id| RelationshipRow {
                    id: id.to_string().into(),
                    name: participants(doc, *id)
                        .iter()
                        .filter(|id| Some(**id) != selected)
                        .map(|id| {
                            doc.persons
                                .get(id)
                                .map(|p| self.relationship_display_name(&p.name))
                                .unwrap_or_default()
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                        .into(),
                    ..Default::default()
                })
                .collect(),
            |r| r.id.clone(),
        );
        let targets = self
            .relationship_targets()
            .into_iter()
            .map(|p| PersonRowVm {
                id: p.id.to_string().into(),
                name: p.name.into(),
            })
            .collect::<Vec<_>>();
        let targets_changed = state.targets.iter().collect::<Vec<_>>() != targets;
        reconcile(&state.targets, targets, |r| r.id.clone());
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            let ui = window.global::<RelationshipUi>();
            ui.set_error(state.error.as_ref().map(|e| e.code).unwrap_or(Code::None));
            ui.set_confirmation(state.pending.is_some());
            ui.set_warnings(
                Rc::new(VecModel::from(
                    state
                        .pending
                        .as_ref()
                        .map(|p| p.warnings.clone())
                        .unwrap_or_default(),
                ))
                .into(),
            );
            let mut form = ui.get_parentage_form();
            let mut form_changed = false;
            // Union association is document-owned, not an editable form field.
            // Reconcile just that value so cascades never replace a user's draft.
            if ui.get_parentage_editing()
                && let Ok(id) = form.id.parse::<Uuid>()
                && let Some(parentage) = doc.parentages.get(&id)
            {
                let union_id = parentage.union.map(|id| id.to_string()).unwrap_or_default();
                if form.union_id != union_id {
                    form.union_id = union_id.into();
                    form_changed = true;
                }
            }
            let index = state
                .targets
                .iter()
                .position(|r| r.id == form.target_id)
                .map(|n| n as i32)
                .unwrap_or(-1);
            if targets_changed && form.target_index != index {
                form.target_index = index;
                form_changed = true;
            }
            if form_changed {
                ui.set_parentage_form(form);
            }
        }
    }
    pub(in crate::presentation) fn show_new_parentage(&self, direction: i32) {
        self.cancel_relationship();
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            let ui = window.global::<RelationshipUi>();
            ui.set_parentage_form(ParentageForm {
                direction,
                target_index: -1,
                ..Default::default()
            });
            ui.set_parentage_editing(true);
            self.sync_canvas();
        }
    }
    pub(in crate::presentation) fn show_parentage(&self, id: Uuid) {
        let session = self.session.borrow();
        let Some(p) = session.document().parentages.get(&id) else {
            drop(session);
            let _ = self.relation_result::<()>(Err(RelationshipError::new(
                Code::Missing,
                "missing parentage",
            )));
            return;
        };
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            self.remember_canvas_selection(Some(
                super::super::canvas::interaction::CanvasTarget::Parentage(id),
            ));
            let ui = window.global::<RelationshipUi>();
            ui.set_parentage_form(parentage_form(&ParentageEditorVm::from_parentage(p)));
            ui.set_parentage_editing(true);
            self.sync_canvas();
        }
    }
    pub(in crate::presentation) fn show_new_union(&self) {
        self.cancel_relationship();
        if let Some(selected) = self.selected_person() {
            self.show_union(&UnionEditorVm::new(vec![selected]));
        }
    }
    pub(in crate::presentation) fn show_union(&self, vm: &UnionEditorVm) {
        self.remember_canvas_selection(
            vm.id
                .map(super::super::canvas::interaction::CanvasTarget::Union),
        );
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            let ui = window.global::<RelationshipUi>();
            ui.set_union_form(union_form(self.session.borrow().document(), vm));
            ui.set_union_editing(true);
            self.sync_canvas();
        }
    }
    fn finish_relationship_ui(&self, op: &Operation, outcome: RelationshipOutcome) {
        if let RelationshipOutcome::Applied(id) = outcome {
            match op {
                Operation::Parentage(_) => self.show_parentage(id),
                Operation::Union(submitted) => {
                    let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
                        return;
                    };
                    let ui = window.global::<RelationshipUi>();
                    // A row action can target U1 while a dirty U2 form is open.
                    // New-Union submissions match their still-unassigned form ID.
                    let submitted_id = submitted.id.map(|id| id.to_string()).unwrap_or_default();
                    if ui.get_union_form().id != submitted_id {
                        return;
                    }
                    if let Ok(vm) = self.union_editor(id) {
                        if self
                            .selected_person()
                            .is_some_and(|person| vm.participants.contains(&person))
                        {
                            self.show_union(&vm);
                        } else {
                            ui.set_union_editing(false);
                        }
                    }
                }
                Operation::RemoveParentage(_) => {
                    if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
                        let ui = window.global::<RelationshipUi>();
                        if ui.get_parentage_form().id == id.to_string() {
                            ui.set_parentage_editing(false);
                        }
                    }
                }
                Operation::RemoveUnion(_) => {
                    if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
                        let ui = window.global::<RelationshipUi>();
                        if ui.get_union_form().id == id.to_string() {
                            ui.set_union_editing(false);
                        }
                    }
                }
                Operation::DraftBatch { person, .. } => {
                    self.resume_pending_selection_after_batch(person.is_some());
                }
            }
        }
    }
    fn read_parentage(&self, form: ParentageForm) -> Result<ParentageEditorVm, RelationshipError> {
        let mut vm = if form.id.is_empty() {
            let selected = self
                .selected_person()
                .ok_or_else(|| RelationshipError::new(Code::Missing, "missing selected person"))?;
            let target = id(&form.target_id)?;
            match form.direction {
                0 => ParentageEditorVm::new(target, selected),
                1 => ParentageEditorVm::new(selected, target),
                _ => {
                    return Err(RelationshipError::new(
                        Code::InvalidChoice,
                        "unknown direction",
                    ));
                }
            }
        } else {
            let key = id(&form.id)?;
            self.session
                .borrow()
                .document()
                .parentages
                .get(&key)
                .map(ParentageEditorVm::from_parentage)
                .ok_or_else(|| RelationshipError::new(Code::Missing, "missing parentage"))?
        };
        vm.kind = form.kind;
        vm.custom_label = form.custom_label.to_string();
        vm.note = form.note.to_string();
        vm.valid_from = date(form.valid_from, vm.valid_from)?;
        vm.valid_to = date(form.valid_to, vm.valid_to)?;
        // Keep the current document association loaded above. A delayed hidden
        // form value must never reintroduce a Union removed by another command.
        Ok(vm)
    }
    fn read_union(&self, form: UnionForm) -> Result<UnionEditorVm, RelationshipError> {
        let members = form
            .members
            .iter()
            .map(|p| id(&p.id))
            .collect::<Result<Vec<_>, _>>()?;
        let mut vm = if form.id.is_empty() {
            UnionEditorVm::new(members.clone())
        } else {
            self.union_editor(id(&form.id)?)?
        };
        vm.participants = members;
        vm.draft.kind = match form.kind {
            0 => UnionKind::Marriage,
            1 => UnionKind::Partnership,
            2 => UnionKind::Custom(form.custom_label.to_string()),
            _ => {
                return Err(RelationshipError::new(
                    Code::InvalidChoice,
                    "unknown union kind",
                ));
            }
        };
        vm.draft.started = date(form.started, vm.draft.started)?;
        vm.draft.ended = date(form.ended, vm.draft.ended)?;
        vm.draft.ended_reason = form.ended_reason.to_string();
        vm.draft.note = form.note.to_string();
        Ok(vm)
    }
    pub(in crate::presentation) fn bind_relationships(&self, window: &MainWindow)
    where
        R: 'static,
    {
        let ui = window.global::<RelationshipUi>();
        {
            let state = self.relationship_state.borrow();
            ui.set_parents(state.parents.clone().into());
            ui.set_children(state.children.clone().into());
            ui.set_unions(state.unions.clone().into());
            ui.set_targets(state.targets.clone().into());
            ui.set_target_names(
                Rc::new(slint::MapModel::new(state.targets.clone(), |row| row.name)).into(),
            );
        }
        self.sync_relationships();
        let c = self.clone();
        ui.on_parentage_new(move |direction| {
            if c.canvas_selection_pending() {
                return;
            }
            let _ = c.request_parentage_new(direction);
        });
        let c = self.clone();
        ui.on_parentage_selected(move |key| {
            if c.canvas_selection_pending() {
                return;
            }
            let result = id(&key);
            if let Ok(id) = c.relation_result(result) {
                let _ = c.request_parentage(id);
            }
        });
        let c = self.clone();
        ui.on_parentage_save(move || {
            if c.canvas_selection_pending() {
                return;
            }
            let Some(window) = c.window.borrow().as_ref().and_then(Weak::upgrade) else {
                return;
            };
            if let Ok(vm) = c.relation_result(
                c.read_parentage(window.global::<RelationshipUi>().get_parentage_form()),
            ) {
                let op = Operation::Parentage(vm.clone());
                if let Ok(outcome) = c.save_parentage(vm) {
                    c.finish_relationship_ui(&op, outcome);
                }
            }
        });
        let c = self.clone();
        ui.on_parentage_delete(move |key| {
            if c.canvas_selection_pending() {
                return;
            }
            if let Ok(id) = c.relation_result(id(&key))
                && let Ok(outcome) = c.delete_parentage(id)
            {
                c.finish_relationship_ui(&Operation::RemoveParentage(id), outcome);
            }
        });
        let c = self.clone();
        ui.on_union_new(move || {
            if c.canvas_selection_pending() {
                return;
            }
            let _ = c.request_union_new();
        });
        let c = self.clone();
        ui.on_union_selected(move |key| {
            if c.canvas_selection_pending() {
                return;
            }
            let result = id(&key).and_then(|id| c.union_editor(id));
            if let Ok(vm) = c.relation_result(result) {
                let _ = c.request_union(vm.id.expect("loaded union has an id"));
            }
        });
        let c = self.clone();
        ui.on_union_save(move || {
            if c.canvas_selection_pending() {
                return;
            }
            let Some(window) = c.window.borrow().as_ref().and_then(Weak::upgrade) else {
                return;
            };
            if let Ok(vm) =
                c.relation_result(c.read_union(window.global::<RelationshipUi>().get_union_form()))
            {
                let op = Operation::Union(vm.clone());
                if let Ok(outcome) = c.save_union(vm) {
                    c.finish_relationship_ui(&op, outcome);
                }
            }
        });
        let c = self.clone();
        ui.on_union_delete(move |key| {
            if c.canvas_selection_pending() {
                return;
            }
            if let Ok(id) = c.relation_result(id(&key))
                && let Ok(outcome) = c.delete_union(id)
            {
                c.finish_relationship_ui(&Operation::RemoveUnion(id), outcome);
            }
        });
        let c = self.clone();
        ui.on_union_leave(move |key| {
            if c.canvas_selection_pending() {
                return;
            }
            if let (Ok(id), Some(selected)) = (c.relation_result(id(&key)), c.selected_person())
                && matches!(
                    c.remove_union_participant(id, selected),
                    Ok(RelationshipOutcome::Applied(_))
                )
                && let Some(window) = c.window.borrow().as_ref().and_then(Weak::upgrade)
            {
                let ui = window.global::<RelationshipUi>();
                if ui.get_union_form().id == id.to_string() {
                    ui.set_union_editing(false);
                }
            }
        });
        let c = self.clone();
        ui.on_member_add(move |key| {
            if c.canvas_selection_pending() {
                return;
            }
            let Some(window) = c.window.borrow().as_ref().and_then(Weak::upgrade) else {
                return;
            };
            let ui = window.global::<RelationshipUi>();
            let mut form = ui.get_union_form();
            let result = (|| {
                let id = id(&key)?;
                if !c.session.borrow().document().persons.contains_key(&id) {
                    return Err(RelationshipError::new(Code::Missing, "missing participant"));
                }
                if form.members.iter().any(|p| p.id == key) {
                    return Err(RelationshipError::new(
                        Code::Duplicate,
                        "duplicate participant",
                    ));
                }
                Ok(id)
            })();
            if let Ok(id) = c.relation_result(result) {
                let mut members = form.members.iter().collect::<Vec<_>>();
                members.push(person_row(c.session.borrow().document(), id));
                form.members = Rc::new(VecModel::from(members)).into();
                ui.set_union_form(form);
                c.cancel_relationship();
            }
        });
        let c = self.clone();
        ui.on_member_remove(move |key| {
            if c.canvas_selection_pending() {
                return;
            }
            if let Some(window) = c.window.borrow().as_ref().and_then(Weak::upgrade) {
                let ui = window.global::<RelationshipUi>();
                let mut form = ui.get_union_form();
                form.members = Rc::new(VecModel::from(
                    form.members
                        .iter()
                        .filter(|p| p.id != key)
                        .collect::<Vec<_>>(),
                ))
                .into();
                ui.set_union_form(form);
                c.cancel_relationship();
            }
        });
        let c = self.clone();
        ui.on_confirm(move || {
            let pending = c
                .relationship_state
                .borrow()
                .pending
                .as_ref()
                .map(|p| (p.token, p.operation.clone()));
            if let Some((token, op)) = pending
                && let Ok(outcome) = c.confirm_relationship(token)
            {
                c.finish_relationship_ui(&op, outcome);
            }
        });
        let c = self.clone();
        ui.on_cancel(move || c.cancel_relationship());
        let c = self.clone();
        ui.on_draft_edited(move || {
            if !c.canvas_selection_pending() {
                c.cancel_relationship();
            }
        });
    }
}
