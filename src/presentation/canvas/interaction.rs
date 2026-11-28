//! Controller-owned gesture and ordered selection policy; no document mutation.
use super::{Viewport, VisibleScene};
use crate::application::app_settings::{DEFAULT_GRID_SIZE, MAX_GRID_SIZE, MIN_GRID_SIZE};
use crate::domain::{
    geometry::Point,
    layout::{EdgeKind, NodeId},
};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasTarget {
    Person(Uuid),
    Event(Uuid),
    Group(Uuid),
    Parentage(Uuid),
    Union(Uuid),
    Participation { event: Uuid, person: Uuid },
}

#[derive(Debug, Clone)]
pub struct CanvasInteraction {
    people: Vec<Uuid>,
    events: Vec<Uuid>,
    bulk_selection: bool,
    target: Option<CanvasTarget>,
    pan_pointer: Option<Point>,
    drag: Option<crate::application::move_entities::EntityDrag>,
    pub show_grid: bool,
    pub snap: bool,
    grid_size: f32,
}
impl Default for CanvasInteraction {
    fn default() -> Self {
        Self {
            people: vec![],
            events: vec![],
            bulk_selection: false,
            target: None,
            pan_pointer: None,
            drag: None,
            show_grid: true,
            snap: false,
            grid_size: DEFAULT_GRID_SIZE,
        }
    }
}
impl CanvasInteraction {
    pub fn begin_drag(
        &mut self,
        anchor: Uuid,
        pointer: Point,
        zoom: f32,
        positions: std::collections::BTreeMap<Uuid, Point>,
    ) -> bool {
        self.drag =
            crate::application::move_entities::EntityDrag::new(anchor, pointer, zoom, positions);
        self.pan_pointer = None;
        self.drag.is_some()
    }
    pub fn preview_drag(
        &mut self,
        pointer: Point,
    ) -> Option<std::collections::BTreeMap<Uuid, Point>> {
        self.drag.as_mut()?.preview(pointer)
    }
    pub fn finish_drag(&mut self) -> Option<crate::domain::DomainCommand> {
        self.drag
            .take()?
            .finish(self.snap.then_some(self.grid_size))
    }
    pub fn cancel_drag(&mut self) -> Option<std::collections::BTreeMap<Uuid, Point>> {
        self.drag.take().map(|drag| drag.original())
    }
    pub fn selected_people(&self) -> &[Uuid] {
        &self.people
    }
    pub(super) fn selected_events(&self) -> &[Uuid] {
        &self.events
    }
    pub(super) fn movable_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.people
            .iter()
            .copied()
            .map(NodeId::Person)
            .chain(self.events.iter().copied().map(NodeId::Event))
    }
    pub(super) fn select_many(&mut self, people: Vec<Uuid>, events: Vec<Uuid>) {
        self.people = people;
        self.events = events;
        self.bulk_selection = true;
    }
    pub(super) fn is_bulk_selection(&self) -> bool {
        self.bulk_selection
    }
    /// Whether a detached node move is in progress.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Remove selections whose document records no longer exist after history movement.
    pub fn reconcile_selection(&mut self, document: &crate::domain::TreeDocument) {
        self.people.retain(|id| document.persons.contains_key(id));
        self.events.retain(|id| document.events.contains_key(id));
        let valid = self.target.is_some_and(|target| match target {
            CanvasTarget::Person(id) => document.persons.contains_key(&id),
            CanvasTarget::Event(id) => document.events.contains_key(&id),
            CanvasTarget::Group(id) => document.visual_groups.contains_key(&id),
            CanvasTarget::Parentage(id) => document.parentages.contains_key(&id),
            CanvasTarget::Union(id) => document.unions.contains_key(&id),
            CanvasTarget::Participation { event, person } => document
                .event_participations
                .contains_key(&crate::domain::EventParticipationKey { event, person }),
        });
        if !valid {
            self.target = self.people.last().copied().map(CanvasTarget::Person);
        }
    }
    pub fn target(&self) -> Option<CanvasTarget> {
        self.target
    }
    pub fn select(&mut self, target: Option<CanvasTarget>, control: bool) {
        self.bulk_selection = false;
        self.events.clear();
        if let Some(CanvasTarget::Event(id)) = target {
            self.events.push(id);
        }
        if let Some(CanvasTarget::Person(id)) = target {
            if control {
                if let Some(index) = self.people.iter().position(|item| *item == id) {
                    self.people.remove(index);
                } else {
                    self.people.push(id);
                }
            } else {
                self.people = vec![id];
            }
            self.target = self.people.last().copied().map(CanvasTarget::Person);
        } else {
            self.people.clear();
            self.target = target;
        }
    }
    pub fn begin_pan(&mut self, pointer: Point) {
        self.drag = None;
        self.pan_pointer = Some(pointer);
    }
    pub fn is_panning(&self) -> bool {
        self.pan_pointer.is_some()
    }
    pub fn move_pointer(&mut self, pointer: Point, viewport: &mut Viewport) -> bool {
        if !pointer.x.is_finite() || !pointer.y.is_finite() {
            return false;
        }
        let Some(previous) = self.pan_pointer.replace(pointer) else {
            self.pan_pointer = None;
            return false;
        };
        viewport.pan.x += pointer.x - previous.x;
        viewport.pan.y += pointer.y - previous.y;
        true
    }
    pub fn cancel(&mut self) {
        self.pan_pointer = None;
        self.drag = None;
    }
    pub fn grid_size(&self) -> f32 {
        self.grid_size
    }
    pub fn set_grid_size(&mut self, size: f32) {
        if size.is_finite() {
            self.grid_size = size.clamp(MIN_GRID_SIZE, MAX_GRID_SIZE);
        }
    }
    pub fn snap_point(&self, point: Point) -> Point {
        if self.snap {
            crate::domain::layout::snap_to_grid(point, self.grid_size)
        } else {
            point
        }
    }
}

/// Node interiors win over relation strokes; group labels/borders win over the background.
pub fn hit_test(scene: &VisibleScene, viewport: &Viewport, screen: Point) -> Option<CanvasTarget> {
    let world = viewport.screen_to_world(screen);
    let contains = |r: crate::domain::geometry::Rect| {
        world.x >= r.min.x && world.x <= r.max.x && world.y >= r.min.y && world.y <= r.max.y
    };
    for event in scene.events.iter().rev() {
        if contains(event.rect) {
            return Some(CanvasTarget::Event(event.id));
        }
    }
    for person in scene.nodes.iter().rev() {
        if contains(person.rect) {
            return Some(CanvasTarget::Person(person.id));
        }
    }
    let tolerance = 6.0 / viewport.zoom;
    for edge in scene.edges.iter().rev() {
        if edge
            .points
            .windows(2)
            .any(|segment| distance_to_segment(world, segment[0], segment[1]) <= tolerance)
        {
            return Some(match edge.kind {
                EdgeKind::Parentage { id, .. } => CanvasTarget::Parentage(id),
                EdgeKind::Union { id, .. } => CanvasTarget::Union(id),
                EdgeKind::EventParticipation { event, person, .. } => {
                    CanvasTarget::Participation { event, person }
                }
            });
        }
    }
    for group in scene.groups.iter().rev() {
        if contains(group.label_rect)
            || (contains(group.rect)
                && (world.x - group.rect.min.x <= tolerance
                    || group.rect.max.x - world.x <= tolerance
                    || world.y - group.rect.min.y <= tolerance
                    || group.rect.max.y - world.y <= tolerance))
        {
            return Some(CanvasTarget::Group(group.id));
        }
    }
    None
}
fn distance_to_segment(point: Point, a: Point, b: Point) -> f32 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((point.x - a.x) * dx + (point.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point.x - a.x - t * dx).hypot(point.y - a.y - t * dy)
}
