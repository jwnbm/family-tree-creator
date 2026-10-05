//! Display filtering shared by rendering and hit testing.
use super::VisibleScene;
use crate::domain::layout::EdgeKind;

/// Per-layer visibility; changing it never edits the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerVisibility {
    pub parentages: bool,
    pub unions: bool,
    pub groups: bool,
    pub events: bool,
}
impl Default for LayerVisibility {
    fn default() -> Self {
        Self {
            parentages: true,
            unions: true,
            groups: true,
            events: true,
        }
    }
}
impl LayerVisibility {
    /// Removes hidden geometry before publishing or testing pointer targets.
    pub fn apply(self, scene: &mut VisibleScene) {
        if !self.events {
            scene.events.clear();
        }
        if !self.groups {
            scene.groups.clear();
        }
        scene.edges.retain(|edge| match edge.kind {
            EdgeKind::Parentage { .. } => self.parentages,
            EdgeKind::Union { .. } => self.unions,
            EdgeKind::EventParticipation { .. } => self.events,
        });
    }
}
