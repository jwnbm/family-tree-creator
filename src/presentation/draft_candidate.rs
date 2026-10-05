use super::{AppController, RelationshipErrorCode};
use crate::{
    application::DocumentRepository,
    domain::{DomainCommand, IssueSeverity, TreeDocument},
};

#[derive(Clone)]
pub(super) struct PreparedDrafts {
    pub document: TreeDocument,
    pub person: Option<uuid::Uuid>,
    pub group: Option<uuid::Uuid>,
    pub event: Option<uuid::Uuid>,
    pub warnings: Vec<RelationshipErrorCode>,
}

impl<R: DocumentRepository> AppController<R> {
    pub(super) fn prepare_drafts(&self, collect_warnings: bool) -> Result<PreparedDrafts, String> {
        let before = self.relationship_document();
        let mut document = before.clone();
        let mut person = self.selected_person();
        let mut group = self.selected_group();
        let mut event = self.selected_event();
        if let Some(e) = self.editor().filter(|e| e.is_dirty()) {
            let draft = e.to_draft().map_err(|e| format!("{e:?}"))?;
            let changed = document
                .apply(match e.id {
                    Some(id) => DomainCommand::UpdatePerson { id, draft },
                    None => DomainCommand::AddPerson(draft),
                })
                .map_err(|e| e.to_string())?;
            person = e.id.or_else(|| changed.created.first().copied());
        }
        if let Some(e) = self.group_editor().filter(|e| e.is_dirty()) {
            let draft = e.to_draft().map_err(|e| e.to_string())?;
            let changed = document
                .apply(match e.id {
                    Some(id) => DomainCommand::UpdateVisualGroup { id, draft },
                    None => DomainCommand::AddVisualGroup(draft),
                })
                .map_err(|e| e.to_string())?;
            group = e.id.or_else(|| changed.created.first().copied());
        }
        if let Some(e) = self.event_editor().filter(|e| e.is_dirty()) {
            let draft = e.to_draft().map_err(|e| e.to_string())?;
            let changed = document
                .apply(match e.id {
                    Some(id) => DomainCommand::UpdateEvent { id, draft },
                    None => DomainCommand::AddEvent(draft),
                })
                .map_err(|e| e.to_string())?;
            event = e.id.or_else(|| changed.created.first().copied());
        }
        let warnings = if collect_warnings {
            document = self.stage_relationships_for_review(&document)?;
            let existing = before.validate();
            let mut warnings = Vec::new();
            for issue in document.validate().iter().filter(|i| !existing.contains(i)) {
                if issue.severity == IssueSeverity::Error {
                    return Err(issue.message.clone());
                }
                warnings.push(match issue.code {
                    "age_gap" => RelationshipErrorCode::AgeGap,
                    "consanguinity" => RelationshipErrorCode::Consanguinity,
                    _ => RelationshipErrorCode::Warning,
                });
            }
            warnings
        } else {
            document = self.stage_relationships(&document)?;
            Vec::new()
        };
        Ok(PreparedDrafts {
            document,
            person,
            group,
            event,
            warnings,
        })
    }
}
