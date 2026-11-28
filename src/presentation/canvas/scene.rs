use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::domain::{
    geometry::{Point, Rect},
    layout::{
        EdgeKind, LayoutSnapshot, NodeId,
        node_geometry::{
            bounds, center, event_path, group_geometry, horizontal_path, vertical_path,
        },
    },
};

use super::{
    Viewport,
    spatial_index::{SpatialIndex, valid_rect},
    view_model::{EdgeVm, EventVm, GroupVm, PersonNodeVm, SceneDetail, VisibleScene},
};

/// Owns cached geometry and indexes. Topology changes require `rebuild`;
/// drag previews use `update_entity` without recomputing the layout.
pub struct SceneBuilder {
    snapshot: LayoutSnapshot,
    persons: SpatialIndex<Uuid>,
    events: SpatialIndex<Uuid>,
    edges: SpatialIndex<usize>,
    groups: SpatialIndex<Uuid>,
    incident_edges: BTreeMap<NodeId, BTreeSet<usize>>,
    relation_edges: BTreeMap<Uuid, BTreeSet<usize>>,
    containing_groups: BTreeMap<Uuid, BTreeSet<Uuid>>,
    index_rebuilds: usize,
}

impl SceneBuilder {
    pub fn new(snapshot: &LayoutSnapshot) -> Self {
        let mut incident_edges: BTreeMap<NodeId, BTreeSet<usize>> = BTreeMap::new();
        let mut relation_edges: BTreeMap<Uuid, BTreeSet<usize>> = BTreeMap::new();
        for (index, edge) in snapshot.edges.iter().enumerate() {
            if let Some(id) = relation_id(&edge.kind) {
                relation_edges.entry(id).or_default().insert(index);
            }
            for endpoint in endpoints(&edge.kind) {
                incident_edges.entry(endpoint).or_default().insert(index);
            }
        }
        let mut containing_groups: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
        for (&id, group) in &snapshot.groups {
            for member in &group.members {
                containing_groups.entry(*member).or_default().insert(id);
            }
        }
        Self {
            snapshot: snapshot.clone(),
            persons: SpatialIndex::bulk_load(
                snapshot.persons.iter().map(|(&id, node)| (id, node.rect)),
            ),
            events: SpatialIndex::bulk_load(
                snapshot.events.iter().map(|(&id, node)| (id, node.rect)),
            ),
            edges: SpatialIndex::bulk_load(
                snapshot
                    .edges
                    .iter()
                    .enumerate()
                    .map(|(id, edge)| (id, edge.bounds)),
            ),
            groups: SpatialIndex::bulk_load(
                snapshot.groups.iter().map(|(&id, group)| (id, group.rect)),
            ),
            incident_edges,
            relation_edges,
            containing_groups,
            index_rebuilds: 1,
        }
    }

    pub fn rebuild(&mut self, snapshot: &LayoutSnapshot) {
        let count = self.index_rebuilds + 1;
        *self = Self::new(snapshot);
        self.index_rebuilds = count;
    }

    /// Number of full index rebuilds, for canvas performance diagnostics.
    pub fn index_rebuilds(&self) -> usize {
        self.index_rebuilds
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.snapshot
            .persons
            .values()
            .map(|node| node.rect)
            .chain(self.snapshot.events.values().map(|node| node.rect))
            .chain(self.snapshot.groups.values().map(|group| group.rect))
            .chain(self.snapshot.edges.iter().map(|edge| edge.bounds))
            .reduce(|a, b| Rect {
                min: Point {
                    x: a.min.x.min(b.min.x),
                    y: a.min.y.min(b.min.y),
                },
                max: Point {
                    x: a.max.x.max(b.max.x),
                    y: a.max.y.max(b.max.y),
                },
            })
    }
    pub(super) fn node_rect(&self, node: NodeId) -> Option<Rect> {
        match node {
            NodeId::Person(id) => self.snapshot.persons.get(&id),
            NodeId::Event(id) => self.snapshot.events.get(&id),
        }
        .map(|node| node.rect)
    }

    /// UUID-only moves choose a Person before an Event when their UUIDs collide.
    /// `update_node` allows the caller to disambiguate. Unknown IDs are ignored.
    pub fn update_entity(&mut self, id: Uuid, rect: Rect) -> bool {
        let node = if self.snapshot.persons.contains_key(&id) {
            NodeId::Person(id)
        } else {
            NodeId::Event(id)
        };
        self.update_node(node, rect)
    }

    pub fn update_node(&mut self, id: NodeId, rect: Rect) -> bool {
        if !valid_rect(rect) {
            return false;
        }
        let (nodes, index, uuid) = match id {
            NodeId::Person(uuid) => (&mut self.snapshot.persons, &mut self.persons, uuid),
            NodeId::Event(uuid) => (&mut self.snapshot.events, &mut self.events, uuid),
        };
        let Some(node) = nodes.get_mut(&uuid) else {
            return false;
        };
        if node.rect == rect {
            return true;
        }
        index.update(uuid, node.rect, rect);
        node.rect = rect;
        if let Some(affected) = self.incident_edges.get(&id) {
            for &edge_index in affected {
                let edge = &mut self.snapshot.edges[edge_index];
                let points = match edge.kind {
                    EdgeKind::Parentage { parent, child, .. } => {
                        let parent = self.snapshot.persons[&parent].rect;
                        let child = self.snapshot.persons[&child].rect;
                        let start = Point {
                            x: center(parent).x,
                            y: parent.max.y,
                        };
                        let end = Point {
                            x: center(child).x,
                            y: child.min.y,
                        };
                        vertical_path(
                            start,
                            end,
                            edge.parentage_bend_fraction.unwrap_or(0.5) * 100.0,
                        )
                    }
                    EdgeKind::Union { first, second, .. } => horizontal_path(
                        center(self.snapshot.persons[&first].rect),
                        center(self.snapshot.persons[&second].rect),
                    ),
                    EdgeKind::EventParticipation { event, person, .. } => event_path(
                        self.snapshot.events[&event].rect,
                        self.snapshot.persons[&person].rect,
                    ),
                };
                let next_bounds = bounds(&points);
                self.edges.update(edge_index, edge.bounds, next_bounds);
                edge.points = points;
                edge.bounds = next_bounds;
            }
        }
        if let NodeId::Person(person) = id
            && let Some(affected) = self.containing_groups.get(&person)
        {
            for &group_id in affected {
                let previous = &self.snapshot.groups[&group_id];
                let group =
                    group_geometry(group_id, previous.members.clone(), &self.snapshot.persons);
                self.groups.update(group_id, previous.rect, group.rect);
                self.snapshot.groups.insert(group_id, group);
            }
        }
        true
    }

    /// Selection retains both typed nodes on a UUID collision, and their incident
    /// edges. Selected Parentage/Union UUIDs retain all their edge segments;
    /// their offscreen endpoint nodes stay culled. Results are deterministic by UUID,
    /// with edges following the layout's stable order.
    pub fn build(&self, viewport: &Viewport, selected: &[Uuid]) -> VisibleScene {
        self.build_with_selection(viewport, selected, true)
    }

    pub(super) fn build_with_selection(
        &self,
        viewport: &Viewport,
        selected: &[Uuid],
        pin_selection: bool,
    ) -> VisibleScene {
        let detail = SceneDetail::for_zoom(viewport.zoom);
        let region = viewport.buffered_world_rect();
        let selected: BTreeSet<_> = selected.iter().copied().collect();
        let mut persons = region
            .map(|rect| self.persons.intersecting(rect))
            .unwrap_or_default();
        let mut events = region
            .map(|rect| self.events.intersecting(rect))
            .unwrap_or_default();
        let mut edges = region
            .map(|rect| self.edges.intersecting(rect))
            .unwrap_or_default();
        let mut groups = region
            .map(|rect| self.groups.intersecting(rect))
            .unwrap_or_default();
        if pin_selection {
            for &id in &selected {
                if self.snapshot.persons.contains_key(&id) {
                    persons.insert(id);
                }
                if self.snapshot.events.contains_key(&id) {
                    events.insert(id);
                }
                if self.snapshot.groups.contains_key(&id) {
                    groups.insert(id);
                }
                if let Some(relation) = self.relation_edges.get(&id) {
                    edges.extend(relation);
                }
            }
        }
        for node in persons
            .iter()
            .map(|&id| NodeId::Person(id))
            .chain(events.iter().map(|&id| NodeId::Event(id)))
        {
            if let Some(incident) = self.incident_edges.get(&node) {
                edges.extend(incident);
            }
        }
        VisibleScene {
            nodes: persons
                .into_iter()
                .map(|id| {
                    let node = &self.snapshot.persons[&id];
                    PersonNodeVm {
                        id,
                        rect: node.rect,
                        generation: node.generation,
                        selected: selected.contains(&id),
                        detail,
                        vertical: node.vertical.clone(),
                    }
                })
                .collect(),
            events: events
                .into_iter()
                .map(|id| EventVm {
                    id,
                    rect: self.snapshot.events[&id].rect,
                    selected: selected.contains(&id),
                    detail,
                })
                .collect(),
            edges: edges
                .into_iter()
                .map(|index| {
                    let edge = &self.snapshot.edges[index];
                    EdgeVm {
                        kind: edge.kind.clone(),
                        points: edge.points.clone(),
                        bounds: edge.bounds,
                        selected: relation_id(&edge.kind).is_some_and(|id| selected.contains(&id)),
                        detail,
                    }
                })
                .collect(),
            groups: groups
                .into_iter()
                .map(|id| {
                    let group = &self.snapshot.groups[&id];
                    GroupVm {
                        id,
                        rect: group.rect,
                        label_rect: group.label_rect,
                        selected: selected.contains(&id),
                        detail,
                    }
                })
                .collect(),
            detail,
            buffered_world_rect: region,
        }
    }
}

fn relation_id(kind: &EdgeKind) -> Option<Uuid> {
    match *kind {
        EdgeKind::Parentage { id, .. } | EdgeKind::Union { id, .. } => Some(id),
        EdgeKind::EventParticipation { .. } => None,
    }
}

fn endpoints(kind: &EdgeKind) -> [NodeId; 2] {
    match *kind {
        EdgeKind::Parentage { parent, child, .. } => {
            [NodeId::Person(parent), NodeId::Person(child)]
        }
        EdgeKind::Union { first, second, .. } => [NodeId::Person(first), NodeId::Person(second)],
        EdgeKind::EventParticipation { event, person, .. } => {
            [NodeId::Event(event), NodeId::Person(person)]
        }
    }
}
