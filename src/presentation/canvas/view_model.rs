use uuid::Uuid;

use crate::domain::{
    geometry::{Point, Rect},
    layout::EdgeKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneDetail {
    Distant,
    Medium,
    Near,
}

impl SceneDetail {
    pub fn for_zoom(zoom: f32) -> Self {
        if zoom < 0.5 {
            Self::Distant
        } else if zoom < 1.5 {
            Self::Medium
        } else {
            Self::Near
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PersonNodeVm {
    pub id: Uuid,
    pub rect: Rect,
    pub generation: Option<usize>,
    pub selected: bool,
    pub detail: SceneDetail,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventVm {
    pub id: Uuid,
    pub rect: Rect,
    pub selected: bool,
    pub detail: SceneDetail,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeVm {
    pub kind: EdgeKind,
    pub points: Vec<Point>,
    pub bounds: Rect,
    /// Whether the relationship UUID is selected, independently of endpoint selection.
    pub selected: bool,
    pub detail: SceneDetail,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupVm {
    pub id: Uuid,
    pub rect: Rect,
    pub label_rect: Rect,
    pub selected: bool,
    pub detail: SceneDetail,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VisibleScene {
    pub nodes: Vec<PersonNodeVm>,
    pub events: Vec<EventVm>,
    pub edges: Vec<EdgeVm>,
    pub groups: Vec<GroupVm>,
    pub detail: SceneDetail,
    /// Region covered by the spatial models; selected geometry may lie outside it.
    pub buffered_world_rect: Option<Rect>,
}
