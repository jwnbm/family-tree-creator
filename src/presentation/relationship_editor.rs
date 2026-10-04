use super::{AppController, RelationshipErrorCode as Code};
use crate::{
    application::{DocumentRepository, document_session::CommandTransaction},
    domain::*,
};
use slint::{ComponentHandle, VecModel, Weak};
use std::{collections::BTreeSet, rc::Rc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct ParentageEditorVm {
    pub id: Option<ParentageId>,
    pub parent: PersonId,
    pub child: PersonId,
    pub kind: i32,
    pub custom_label: String,
    pub note: String,
    pub valid_from: Option<date::HistoricalDate>,
    pub valid_to: Option<date::HistoricalDate>,
    pub union: Option<UnionId>,
}
impl ParentageEditorVm {
    pub fn new(parent: PersonId, child: PersonId) -> Self {
        Self {
            id: None,
            parent,
            child,
            kind: 0,
            custom_label: String::new(),
            note: String::new(),
            valid_from: None,
            valid_to: None,
            union: None,
        }
    }
    pub fn from_parentage(p: &Parentage) -> Self {
        let (kind, custom_label) = match &p.kind {
            ParentageKind::Biological => (0, String::new()),
            ParentageKind::Adoptive => (1, String::new()),
            ParentageKind::Foster => (2, String::new()),
            ParentageKind::Step => (3, String::new()),
            ParentageKind::Guardian => (4, String::new()),
            ParentageKind::Unknown => (5, String::new()),
            ParentageKind::Custom(label) => (6, label.clone()),
        };
        Self {
            id: Some(p.id),
            parent: p.parent,
            child: p.child,
            kind,
            custom_label,
            note: p.note.clone(),
            valid_from: p.valid_from,
            valid_to: p.valid_to,
            union: p.union,
        }
    }
    pub fn to_draft(&self) -> Result<ParentageDraft, RelationshipError> {
        let kind = match self.kind {
            0 => ParentageKind::Biological,
            1 => ParentageKind::Adoptive,
            2 => ParentageKind::Foster,
            3 => ParentageKind::Step,
            4 => ParentageKind::Guardian,
            5 => ParentageKind::Unknown,
            6 => ParentageKind::Custom(required_label(&self.custom_label)?),
            _ => {
                return Err(RelationshipError::new(
                    Code::InvalidChoice,
                    "unknown parentage kind",
                ));
            }
        };
        Ok(ParentageDraft {
            kind,
            valid_from: self.valid_from,
            valid_to: self.valid_to,
            note: self.note.clone(),
            union: self.union,
        })
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct UnionEditorVm {
    pub id: Option<UnionId>,
    pub draft: UnionDraft,
    pub participants: Vec<PersonId>,
}
impl UnionEditorVm {
    pub fn new(participants: Vec<PersonId>) -> Self {
        Self {
            id: None,
            draft: UnionDraft {
                kind: UnionKind::Marriage,
                started: None,
                ended: None,
                ended_reason: String::new(),
                note: String::new(),
            },
            participants,
        }
    }
    pub fn from_document(doc: &TreeDocument, id: UnionId) -> Option<Self> {
        let u = doc.unions.get(&id)?;
        Some(Self {
            id: Some(id),
            draft: UnionDraft {
                kind: u.kind.clone(),
                started: u.started,
                ended: u.ended,
                ended_reason: u.ended_reason.clone(),
                note: u.note.clone(),
            },
            participants: participants(doc, id).into_iter().collect(),
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipTarget {
    pub id: PersonId,
    pub name: String,
}
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{detail}")]
pub struct RelationshipError {
    pub code: Code,
    pub detail: String,
}
impl RelationshipError {
    fn new(code: Code, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}
impl From<DomainError> for RelationshipError {
    fn from(e: DomainError) -> Self {
        Self::new(
            match e {
                DomainError::AncestryCycle { .. } => Code::Cycle,
                DomainError::SelfParentage { .. } => Code::SelfParentage,
                DomainError::MissingEntity { .. } => Code::Missing,
                DomainError::DuplicateRelation { .. } => Code::Duplicate,
                DomainError::InvalidDate { .. } => Code::InvalidDate,
                DomainError::InvalidPosition { .. } => Code::InvalidDocument,
                DomainError::AmbiguousEntityId { .. } => Code::InvalidDocument,
            },
            e.to_string(),
        )
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum RelationshipOutcome {
    Applied(Uuid),
    Confirmation { token: u64, warnings: Vec<Code> },
}
#[derive(Clone)]
pub(super) enum Operation {
    Parentage(ParentageEditorVm),
    Union(UnionEditorVm),
    RemoveParentage(Uuid),
    RemoveUnion(Uuid),
    DraftBatch {
        person: Option<DomainCommand>,
        relationships: Vec<Operation>,
    },
}

#[derive(Clone, Copy)]
pub(super) enum RelationshipDraftScope {
    All,
    Parentage,
    Union,
}
struct Pending {
    token: u64,
    revision: u64,
    selected: Option<PersonId>,
    operation: Operation,
    warnings: Vec<Code>,
}
#[derive(Default)]
pub(super) struct RelationshipState {
    sequence: u64,
    pending: Option<Pending>,
    error: Option<RelationshipError>,
    pub(super) parents: Rc<VecModel<super::RelationshipRow>>,
    pub(super) children: Rc<VecModel<super::RelationshipRow>>,
    pub(super) unions: Rc<VecModel<super::RelationshipRow>>,
    pub(super) targets: Rc<VecModel<super::PersonRowVm>>,
}
fn required_label(label: &str) -> Result<String, RelationshipError> {
    if label.trim().is_empty() {
        Err(RelationshipError::new(
            Code::CustomLabel,
            "custom label is blank",
        ))
    } else {
        Ok(label.trim().into())
    }
}
fn participants(doc: &TreeDocument, id: UnionId) -> BTreeSet<PersonId> {
    doc.union_participants
        .iter()
        .filter(|p| p.union == id)
        .map(|p| p.person)
        .collect()
}
pub(super) fn execute(
    tx: &mut CommandTransaction,
    op: &Operation,
) -> Result<Uuid, RelationshipError> {
    let id = match op {
        Operation::Parentage(vm) => {
            let draft = vm.to_draft()?;
            if let Some(id) = vm.id {
                let existing =
                    tx.document().parentages.get(&id).ok_or_else(|| {
                        RelationshipError::new(Code::Missing, "missing parentage")
                    })?;
                if existing.parent != vm.parent || existing.child != vm.child {
                    return Err(RelationshipError::new(
                        Code::Stale,
                        "parentage endpoints changed",
                    ));
                }
                tx.apply(DomainCommand::UpdateParentage { id, draft })?;
                id
            } else {
                let id = tx
                    .apply(DomainCommand::AddParentage {
                        parent: vm.parent,
                        child: vm.child,
                        kind: draft.kind.clone(),
                        note: draft.note.clone(),
                        union: draft.union,
                    })?
                    .created[0];
                tx.apply(DomainCommand::UpdateParentage { id, draft })?;
                id
            }
        }
        Operation::Union(vm) => {
            let members: BTreeSet<_> = vm.participants.iter().copied().collect();
            if members.len() != vm.participants.len() {
                return Err(RelationshipError::new(
                    Code::Duplicate,
                    "duplicate participant",
                ));
            }
            if members.len() < 2 {
                return Err(RelationshipError::new(
                    Code::Participants,
                    "union requires two participants",
                ));
            }
            if tx
                .document()
                .unions
                .keys()
                .any(|id| Some(*id) != vm.id && participants(tx.document(), *id) == members)
            {
                return Err(RelationshipError::new(
                    Code::Duplicate,
                    "duplicate union participant set",
                ));
            }
            let mut draft = vm.draft.clone();
            if let UnionKind::Custom(label) = &draft.kind {
                draft.kind = UnionKind::Custom(required_label(label)?);
            }
            let id = if let Some(id) = vm.id {
                tx.apply(DomainCommand::UpdateUnion { id, draft })?;
                id
            } else {
                tx.apply(DomainCommand::AddUnion(draft))?.created[0]
            };
            let old = participants(tx.document(), id);
            for person in old.difference(&members) {
                tx.apply(DomainCommand::RemoveUnionParticipant {
                    union: id,
                    person: *person,
                })?;
            }
            for person in members.difference(&old) {
                tx.apply(DomainCommand::AddUnionParticipant {
                    union: id,
                    person: *person,
                })?;
            }
            id
        }
        Operation::RemoveParentage(id) => {
            tx.apply(DomainCommand::RemoveParentage(*id))?;
            *id
        }
        Operation::RemoveUnion(id) => {
            tx.apply(DomainCommand::RemoveUnion(*id))?;
            *id
        }
        Operation::DraftBatch {
            person,
            relationships,
        } => {
            let mut last = Uuid::nil();
            if let Some(command) = person.clone() {
                let changes = tx.apply(command)?;
                if let Some(id) = changes.created.first().or_else(|| changes.updated.first()) {
                    last = *id;
                }
            }
            for operation in relationships {
                last = execute(tx, operation)?;
            }
            last
        }
    };
    Ok(id)
}
impl<R: DocumentRepository> AppController<R> {
    pub fn relationship_document(&self) -> TreeDocument {
        self.session.borrow().document().clone()
    }
    pub fn relationship_targets(&self) -> Vec<RelationshipTarget> {
        let selected = self.selected_person();
        let mut rows = self
            .session
            .borrow()
            .document()
            .persons
            .values()
            .filter(|p| Some(p.id) != selected)
            .map(|p| RelationshipTarget {
                id: p.id,
                name: self.relationship_display_name(&p.name),
            })
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        rows
    }
    fn relationship_display_name(&self, name: &str) -> String {
        if !name.trim().is_empty() {
            return name.to_owned();
        }
        self.window
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .map(|window| {
                window
                    .global::<super::RelationshipUi>()
                    .get_unnamed_person()
                    .to_string()
            })
            .unwrap_or_else(|| "Unnamed person".into())
    }
    pub fn last_relationship_error(&self) -> Option<RelationshipError> {
        self.relationship_state.borrow().error.clone()
    }
    pub(super) fn relation_result<T>(
        &self,
        result: Result<T, RelationshipError>,
    ) -> Result<T, RelationshipError> {
        self.relationship_state.borrow_mut().error = result.as_ref().err().cloned();
        self.sync_relationships();
        result
    }
    pub(super) fn queue_relationship_warning(&self, operation: Operation, warnings: Vec<Code>) {
        let mut state = self.relationship_state.borrow_mut();
        state.sequence += 1;
        let token = state.sequence;
        state.pending = Some(Pending {
            token,
            revision: self.session.borrow().revision(),
            selected: self.selected_person(),
            operation,
            warnings,
        });
        state.error = None;
        drop(state);
        self.sync_relationships();
    }
    fn submit_relationship(&self, op: Operation) -> Result<RelationshipOutcome, RelationshipError> {
        let result = (|| {
            if self.selected_person().is_none() {
                return Err(RelationshipError::new(
                    Code::Missing,
                    "select an existing person",
                ));
            }
            let session = self.session.borrow();
            let before = session.document().validate();
            let mut preview = CommandTransaction::new(session.document());
            execute(&mut preview, &op)?;
            let after = preview.document().validate();
            if let Some(issue) = after
                .iter()
                .find(|i| i.severity == IssueSeverity::Error && !before.contains(i))
            {
                return Err(RelationshipError::new(
                    Code::InvalidDocument,
                    issue.message.clone(),
                ));
            }
            let warnings = after
                .iter()
                .filter(|i| i.severity == IssueSeverity::Warning && !before.contains(i))
                .map(|i| match i.code {
                    "age_gap" => Code::AgeGap,
                    "consanguinity" => Code::Consanguinity,
                    _ => Code::Warning,
                })
                .collect::<Vec<_>>();
            if !warnings.is_empty() {
                let mut state = self.relationship_state.borrow_mut();
                state.sequence += 1;
                let token = state.sequence;
                state.pending = Some(Pending {
                    token,
                    revision: session.revision(),
                    selected: self.selected_person(),
                    operation: op,
                    warnings: warnings.clone(),
                });
                return Ok(RelationshipOutcome::Confirmation { token, warnings });
            }
            drop(session);
            let id = self.session.borrow_mut().transact(|tx| execute(tx, &op))?;
            self.relationship_state.borrow_mut().pending = None;
            Ok(RelationshipOutcome::Applied(id))
        })();
        self.relation_result(result)
    }
    pub fn save_parentage(
        &self,
        vm: ParentageEditorVm,
    ) -> Result<RelationshipOutcome, RelationshipError> {
        self.submit_relationship(Operation::Parentage(vm))
    }
    pub fn delete_parentage(
        &self,
        id: ParentageId,
    ) -> Result<RelationshipOutcome, RelationshipError> {
        self.submit_relationship(Operation::RemoveParentage(id))
    }
    pub fn save_union(&self, vm: UnionEditorVm) -> Result<RelationshipOutcome, RelationshipError> {
        self.submit_relationship(Operation::Union(vm))
    }
    pub fn delete_union(&self, id: UnionId) -> Result<RelationshipOutcome, RelationshipError> {
        self.submit_relationship(Operation::RemoveUnion(id))
    }
    pub(super) fn union_editor(&self, id: UnionId) -> Result<UnionEditorVm, RelationshipError> {
        UnionEditorVm::from_document(self.session.borrow().document(), id)
            .ok_or_else(|| RelationshipError::new(Code::Missing, "missing union"))
    }
    pub fn add_union_participant(
        &self,
        id: UnionId,
        person: PersonId,
    ) -> Result<RelationshipOutcome, RelationshipError> {
        let vm = self.union_editor(id);
        let mut vm = self.relation_result(vm)?;
        vm.participants.push(person);
        self.save_union(vm)
    }
    pub fn replace_union_participant(
        &self,
        id: UnionId,
        old: PersonId,
        new: PersonId,
    ) -> Result<RelationshipOutcome, RelationshipError> {
        let result = (|| {
            let mut vm = self.union_editor(id)?;
            let member = vm
                .participants
                .iter_mut()
                .find(|p| **p == old)
                .ok_or_else(|| RelationshipError::new(Code::Missing, "missing participant"))?;
            *member = new;
            Ok(vm)
        })();
        let vm = self.relation_result(result)?;
        self.save_union(vm)
    }
    /// Removing a membership from a pair deletes the union and clears its parentage references atomically.
    pub fn remove_union_participant(
        &self,
        id: UnionId,
        person: PersonId,
    ) -> Result<RelationshipOutcome, RelationshipError> {
        let result = (|| {
            let mut vm = self.union_editor(id)?;
            if !vm.participants.contains(&person) {
                return Err(RelationshipError::new(Code::Missing, "missing participant"));
            }
            vm.participants.retain(|p| *p != person);
            Ok(vm)
        })();
        let vm = self.relation_result(result)?;
        if vm.participants.len() < 2 {
            self.delete_union(id)
        } else {
            self.save_union(vm)
        }
    }
    pub fn confirm_relationship(
        &self,
        token: u64,
    ) -> Result<RelationshipOutcome, RelationshipError> {
        let result = (|| {
            let mut state = self.relationship_state.borrow_mut();
            let pending = state
                .pending
                .as_ref()
                .ok_or_else(|| RelationshipError::new(Code::Stale, "no pending operation"))?;
            if pending.token != token
                || pending.revision != self.session.borrow().revision()
                || pending.selected != self.selected_person()
            {
                return Err(RelationshipError::new(
                    Code::Stale,
                    "document or selection changed",
                ));
            }
            let id = self
                .session
                .borrow_mut()
                .transact(|tx| execute(tx, &pending.operation))?;
            state.pending = None;
            Ok(RelationshipOutcome::Applied(id))
        })();
        self.relation_result(result)
    }
    pub fn cancel_relationship(&self) {
        self.relationship_state.borrow_mut().pending = None;
        self.sync_relationships();
    }
    pub(super) fn reset_relationships(&self) {
        {
            let mut state = self.relationship_state.borrow_mut();
            state.pending = None;
            state.error = None;
        }
        self.sync_relationships();
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            let ui = window.global::<super::RelationshipUi>();
            ui.set_parentage_form(Default::default());
            ui.set_union_form(Default::default());
            ui.set_parentage_editing(false);
            ui.set_union_editing(false);
        }
    }
}

// UI bindings live separately to keep the atomic presentation operations readable.
mod bindings;
