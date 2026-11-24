use std::{collections::VecDeque, rc::Rc};

use crate::domain::TreeDocument;

/// Session-only snapshots. Media bytes remain shared by the document's Arc buffers.
pub(super) struct DocumentHistory {
    past: VecDeque<TreeDocument>,
    future: Vec<TreeDocument>,
    pub(super) saved: Rc<TreeDocument>,
}

impl DocumentHistory {
    pub fn new(saved: TreeDocument) -> Self {
        Self {
            past: VecDeque::new(),
            future: Vec::new(),
            saved: Rc::new(saved),
        }
    }

    pub fn record(&mut self, before: &TreeDocument, after: &TreeDocument) -> bool {
        if before == after {
            return false;
        }
        self.past.push_back(before.clone());
        if self.past.len() > 100 {
            self.past.pop_front();
        }
        self.future.clear();
        true
    }

    pub fn undo(&mut self, current: &TreeDocument) -> Option<TreeDocument> {
        let previous = self.past.pop_back()?;
        self.future.push(current.clone());
        Some(previous)
    }

    pub fn redo(&mut self, current: &TreeDocument) -> Option<TreeDocument> {
        let next = self.future.pop()?;
        self.past.push_back(current.clone());
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn mark_saved(&mut self, document: &TreeDocument) {
        self.saved = Rc::new(document.clone());
    }
    pub fn is_dirty(&self, current: &TreeDocument) -> bool {
        current != self.saved.as_ref()
    }
}
