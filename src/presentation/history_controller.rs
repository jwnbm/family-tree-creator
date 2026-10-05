use std::rc::Rc;

use slint::{ComponentHandle, VecModel, Weak};

use super::{AppController, HistoryUi, SelectionDecision, draft_candidate::PreparedDrafts};
use crate::application::DocumentRepository;

/// Direction of a document history operation, independent of text editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryAction {
    Undo,
    Redo,
}

/// Result of a history request and any required draft decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryOutcome {
    Applied,
    Unavailable,
    DraftConfirmation,
    WarningConfirmation,
    Blocked,
}

struct Pending {
    action: HistoryAction,
    revision: u64,
    prepared: Option<PreparedDrafts>,
}

#[derive(Default)]
pub(super) struct HistoryState {
    pending: Option<Pending>,
    failed: bool,
}

impl<R: DocumentRepository> AppController<R> {
    /// Whether a previous committed document is available.
    pub fn can_undo(&self) -> bool {
        self.session.borrow().can_undo()
    }
    /// Whether an undone committed document is available.
    pub fn can_redo(&self) -> bool {
        self.session.borrow().can_redo()
    }

    pub(super) fn history_pending(&self) -> bool {
        self.history_state.borrow().pending.is_some()
    }

    fn history_has_drafts(&self) -> bool {
        self.editor().is_some_and(|e| e.is_dirty())
            || self.group_editor().is_some_and(|e| e.is_dirty())
            || self.event_editor().is_some_and(|e| e.is_dirty())
            || self.relationship_navigation_dirty()
    }

    fn history_blocked(&self, include_busy: bool) -> bool {
        self.file_action_pending(include_busy)
            || self.people_pending()
            || self.content_pending()
            || self.relationship_confirmation_pending()
            || self.canvas_state.borrow().interaction.is_dragging()
            || self
                .window
                .borrow()
                .as_ref()
                .and_then(Weak::upgrade)
                .is_some_and(|w| w.get_about_visible())
    }

    /// Request Undo/Redo, preserving drafts until an explicit decision.
    pub fn request_history(&self, action: HistoryAction) -> Result<HistoryOutcome, String> {
        if self.history_pending() || self.history_blocked(true) {
            return Ok(HistoryOutcome::Blocked);
        }
        self.history_state.borrow_mut().failed = false;
        if self.history_has_drafts() {
            self.history_state.borrow_mut().pending = Some(Pending {
                action,
                revision: self.session.borrow().revision(),
                prepared: None,
            });
            self.sync_history();
            return Ok(HistoryOutcome::DraftConfirmation);
        }
        Ok(self.move_history(action))
    }

    /// Apply/discard/cancel drafts before the requested document operation.
    pub fn resolve_history(&self, decision: SelectionDecision) -> Result<HistoryOutcome, String> {
        if decision == SelectionDecision::Cancel {
            self.history_state.borrow_mut().pending = None;
            self.history_state.borrow_mut().failed = false;
            self.sync_history();
            return Ok(HistoryOutcome::Unavailable);
        }
        let Some((action, revision, warning)) = self
            .history_state
            .borrow()
            .pending
            .as_ref()
            .map(|p| (p.action, p.revision, p.prepared.is_some()))
        else {
            return Ok(HistoryOutcome::Unavailable);
        };
        if warning {
            return Ok(HistoryOutcome::Blocked);
        }
        self.check_history_revision(revision)?;
        if decision == SelectionDecision::Apply {
            let prepared = match self.prepare_drafts(true) {
                Ok(prepared) => prepared,
                Err(error) => {
                    self.history_state.borrow_mut().failed = true;
                    self.sync_history();
                    return Err(error);
                }
            };
            if !prepared.warnings.is_empty() {
                self.history_state
                    .borrow_mut()
                    .pending
                    .as_mut()
                    .unwrap()
                    .prepared = Some(prepared);
                self.sync_history();
                return Ok(HistoryOutcome::WarningConfirmation);
            }
            self.apply_history_drafts(prepared);
        }
        self.history_state.borrow_mut().pending = None;
        self.reload_history_editors();
        Ok(self.move_history(action))
    }

    /// Resolve warnings without regenerating UUIDs or accepting stale candidates.
    pub fn resolve_history_warning(&self, accept: bool) -> Result<HistoryOutcome, String> {
        if !accept {
            return self.resolve_history(SelectionDecision::Cancel);
        }
        let Some((action, revision)) = self
            .history_state
            .borrow()
            .pending
            .as_ref()
            .filter(|p| p.prepared.is_some())
            .map(|p| (p.action, p.revision))
        else {
            return Ok(HistoryOutcome::Unavailable);
        };
        self.check_history_revision(revision)?;
        let prepared = self
            .history_state
            .borrow_mut()
            .pending
            .take()
            .unwrap()
            .prepared
            .unwrap();
        self.apply_history_drafts(prepared);
        self.reload_history_editors();
        Ok(self.move_history(action))
    }

    fn check_history_revision(&self, revision: u64) -> Result<(), String> {
        if self.session.borrow().revision() == revision {
            return Ok(());
        }
        self.history_state.borrow_mut().pending = None;
        self.history_state.borrow_mut().failed = true;
        self.sync_history();
        Err("document changed during history confirmation".into())
    }

    fn apply_history_drafts(&self, prepared: PreparedDrafts) {
        self.session
            .borrow_mut()
            .commit_candidate(prepared.document);
        self.publish_people_editor(prepared.person, prepared.person.is_none());
        self.publish_content_editors(prepared.group, prepared.event, false);
        self.reconcile_file_models();
    }

    fn move_history(&self, action: HistoryAction) -> HistoryOutcome {
        let moved = match action {
            HistoryAction::Undo => self.session.borrow_mut().undo(),
            HistoryAction::Redo => self.session.borrow_mut().redo(),
        };
        if moved {
            self.reload_history_editors();
            self.reconcile_file_models();
            self.sync_people_window(true);
        }
        self.sync_history();
        if moved {
            HistoryOutcome::Applied
        } else {
            HistoryOutcome::Unavailable
        }
    }

    fn reload_history_editors(&self) {
        let mut interaction = self.canvas_state.borrow().interaction.clone();
        let doc = self.relationship_document();
        interaction.reconcile_selection(&doc);
        let person = self
            .selected_person()
            .filter(|id| doc.persons.contains_key(id));
        let group = self.selected_group();
        let event = self.selected_event();
        let window = self.window.borrow().as_ref().and_then(Weak::upgrade);
        let relationships = window.as_ref().map(|window| {
            let ui = window.global::<super::RelationshipUi>();
            (
                ui.get_parentage_editing()
                    .then(|| ui.get_parentage_form().id.parse::<uuid::Uuid>().ok())
                    .flatten(),
                ui.get_union_editing()
                    .then(|| ui.get_union_form().id.parse::<uuid::Uuid>().ok())
                    .flatten(),
            )
        });
        self.publish_people_editor(person, person.is_none());
        self.publish_content_editors(group, event, false);
        self.reset_relationships();
        if let Some((parentage, union)) = relationships {
            if let Some(id) = parentage.filter(|id| doc.parentages.contains_key(id)) {
                self.show_parentage(id);
            }
            if let Some(vm) = union.and_then(|id| super::UnionEditorVm::from_document(&doc, id)) {
                self.show_union(&vm);
            }
        }
        self.canvas_state.borrow_mut().interaction = interaction;
        self.sync_canvas();
    }

    pub(super) fn sync_history(&self) {
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let ui = window.global::<HistoryUi>();
        let was_confirmation = ui.get_confirmation();
        let was_warning = ui.get_warning_confirmation();
        let blocked = self.history_blocked(false);
        let drafts = self.history_has_drafts();
        let state = self.history_state.borrow();
        ui.set_blocked(blocked || state.pending.is_some());
        ui.set_can_undo(self.can_undo() || drafts);
        ui.set_can_redo(self.can_redo());
        ui.set_document_dirty(self.is_dirty());
        ui.set_confirmation(state.pending.as_ref().is_some_and(|p| p.prepared.is_none()));
        ui.set_warning_confirmation(state.pending.as_ref().is_some_and(|p| p.prepared.is_some()));
        ui.set_failed(state.failed);
        let warnings = state
            .pending
            .as_ref()
            .and_then(|p| p.prepared.as_ref())
            .map(|p| p.warnings.clone())
            .unwrap_or_default();
        ui.set_warnings(Rc::new(VecModel::from(warnings)).into());
        if (ui.get_confirmation() && !was_confirmation)
            || (ui.get_warning_confirmation() && !was_warning)
        {
            window.invoke_focus_history_dialog();
        } else if (was_confirmation || was_warning)
            && !ui.get_confirmation()
            && !ui.get_warning_confirmation()
        {
            window.invoke_restore_history_focus();
        }
    }

    pub(super) fn bind_history(&self, window: &super::MainWindow)
    where
        R: 'static,
    {
        let ui = window.global::<HistoryUi>();
        let c = self.clone();
        ui.on_requested(move |action| {
            let _ = c.request_history(if action == 0 {
                HistoryAction::Undo
            } else {
                HistoryAction::Redo
            });
        });
        let c = self.clone();
        ui.on_resolved(move |choice| {
            let _ = c.resolve_history(match choice {
                0 => SelectionDecision::Apply,
                1 => SelectionDecision::Discard,
                _ => SelectionDecision::Cancel,
            });
        });
        let c = self.clone();
        ui.on_warning_resolved(move |accept| {
            let _ = c.resolve_history_warning(accept);
        });
        self.sync_history();
    }
}
