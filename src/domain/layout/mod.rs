//! Deterministic world-space geometry; no painting or GUI dependencies.
pub mod generation;
pub(crate) mod node_geometry;
pub mod vertical_name;

use std::collections::BTreeMap;

use crate::domain::{
    DomainError, EventId, EventLineDirection, ParentageId, ParentageKind, PersonId, TreeDocument,
    UnionId, UnionKind, VisualGroupId,
    geometry::{Point, Rect},
};
use node_geometry::{
    bounds, center, event_path, event_rect, group_geometry, horizontal_path, person_rect,
    vertical_path,
};

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutHints {
    /// Application-wide direction; None preserves the document's legacy per-person values.
    pub name_writing_mode: Option<crate::domain::WritingMode>,
    pub photo_dimensions: BTreeMap<PersonId, (u32, u32)>,
    /// Measured text widths before applying legacy node limits and padding.
    pub person_text_widths: BTreeMap<PersonId, f32>,
    pub event_text_widths: BTreeMap<EventId, f32>,
    /// The presentation layer may supply its localized empty-event label.
    pub empty_event_label: String,
    pub empty_person_label: String,
}

impl Default for LayoutHints {
    fn default() -> Self {
        Self {
            name_writing_mode: None,
            photo_dimensions: BTreeMap::new(),
            person_text_widths: BTreeMap::new(),
            event_text_widths: BTreeMap::new(),
            empty_event_label: "New Event".into(),
            empty_person_label: "Unnamed person".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NodeId {
    Person(PersonId),
    Event(EventId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct NodeGeometry {
    pub id: NodeId,
    pub rect: Rect,
    /// Events have no ancestry generation.
    pub generation: Option<usize>,
    /// Local coordinates; cached text/photo regions move with the node.
    pub vertical: Option<vertical_name::VerticalPersonGeometry>,
}

/// Identity and relationship semantics remain available to renderers and hit testing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EdgeKind {
    Parentage {
        id: ParentageId,
        parent: PersonId,
        child: PersonId,
        kind: ParentageKind,
    },
    Union {
        id: UnionId,
        first: PersonId,
        second: PersonId,
        kind: UnionKind,
    },
    EventParticipation {
        event: EventId,
        person: PersonId,
        direction: EventLineDirection,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeGeometry {
    pub kind: EdgeKind,
    /// Ordered world-space polyline; event paths run from event to person.
    pub points: Vec<Point>,
    /// Bounds of the path; consumers expand for their stroke/arrow decoration.
    pub bounds: Rect,
    /// Required for incremental parentage geometry when the endpoint heights coincide.
    /// Non-parentage edges leave this empty.
    pub parentage_bend_fraction: Option<f32>,
}

impl EdgeGeometry {
    fn new(kind: EdgeKind, points: Vec<Point>) -> Self {
        Self {
            kind,
            bounds: bounds(&points),
            points,
            parentage_bend_fraction: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupGeometry {
    pub id: VisualGroupId,
    pub members: Vec<PersonId>,
    pub rect: Rect,
    pub label_rect: Rect,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutSnapshot {
    pub persons: BTreeMap<PersonId, NodeGeometry>,
    pub events: BTreeMap<EventId, NodeGeometry>,
    pub edges: Vec<EdgeGeometry>,
    /// Empty visual groups have no drawable bounds and are omitted.
    pub groups: BTreeMap<VisualGroupId, GroupGeometry>,
}

impl LayoutSnapshot {
    pub fn person(&self, id: PersonId) -> Option<&NodeGeometry> {
        self.persons.get(&id)
    }
    pub fn event(&self, id: EventId) -> Option<&NodeGeometry> {
        self.events.get(&id)
    }
}

pub struct LayoutEngine;

impl LayoutEngine {
    /// Preserve document positions; generation metadata does not reposition people.
    pub fn compute(
        document: &TreeDocument,
        hints: &LayoutHints,
    ) -> Result<LayoutSnapshot, DomainError> {
        let generations = generation::assign_generations(document)?;
        let mut snapshot = LayoutSnapshot::default();
        for (&id, person) in &document.persons {
            let vertical = (hints.name_writing_mode.unwrap_or(person.writing_mode)
                == crate::domain::WritingMode::Vertical)
                .then(|| vertical_name::vertical_person_geometry(person, hints));
            let rect = vertical.as_ref().map_or_else(
                || person_rect(person, hints),
                |geometry| node_geometry::rect_at(person.position, geometry.width, geometry.height),
            );
            snapshot.persons.insert(
                id,
                NodeGeometry {
                    id: NodeId::Person(id),
                    rect,
                    generation: Some(generations[&id]),
                    vertical,
                },
            );
        }
        for (&id, event) in &document.events {
            snapshot.events.insert(
                id,
                NodeGeometry {
                    id: NodeId::Event(id),
                    rect: event_rect(event, hints),
                    generation: None,
                    vertical: None,
                },
            );
        }
        for relation in document.parentages.values() {
            let parent = snapshot.persons[&relation.parent].rect;
            let child = snapshot.persons[&relation.child].rect;
            let start = Point {
                x: center(parent).x,
                y: parent.max.y,
            };
            let end = Point {
                x: center(child).x,
                y: child.min.y,
            };
            let bend_percent = document.persons[&relation.child].legacy_parent_edge_bend_percent;
            let mut edge = EdgeGeometry::new(
                EdgeKind::Parentage {
                    id: relation.id,
                    parent: relation.parent,
                    child: relation.child,
                    kind: relation.kind.clone(),
                },
                vertical_path(start, end, bend_percent),
            );
            edge.parentage_bend_fraction = Some((bend_percent / 100.0).clamp(0.0, 1.0));
            snapshot.edges.push(edge);
        }
        let mut union_members: BTreeMap<UnionId, Vec<PersonId>> = BTreeMap::new();
        for participant in &document.union_participants {
            require(
                document.unions.contains_key(&participant.union),
                "union",
                participant.union,
            )?;
            require(
                snapshot.persons.contains_key(&participant.person),
                "person",
                participant.person,
            )?;
            union_members
                .entry(participant.union)
                .or_default()
                .push(participant.person);
        }
        for (id, members) in union_members {
            // A deterministic chain connects every participant without assuming
            // a two-person union or duplicating person nodes.
            for pair in members.windows(2) {
                snapshot.edges.push(EdgeGeometry::new(
                    EdgeKind::Union {
                        id,
                        first: pair[0],
                        second: pair[1],
                        kind: document.unions[&id].kind.clone(),
                    },
                    horizontal_path(
                        center(snapshot.persons[&pair[0]].rect),
                        center(snapshot.persons[&pair[1]].rect),
                    ),
                ));
            }
        }
        for participation in document.event_participations.values() {
            require(
                snapshot.events.contains_key(&participation.event),
                "event",
                participation.event,
            )?;
            require(
                snapshot.persons.contains_key(&participation.person),
                "person",
                participation.person,
            )?;
            snapshot.edges.push(EdgeGeometry::new(
                EdgeKind::EventParticipation {
                    event: participation.event,
                    person: participation.person,
                    direction: participation.direction,
                },
                event_path(
                    snapshot.events[&participation.event].rect,
                    snapshot.persons[&participation.person].rect,
                ),
            ));
        }
        let mut group_members: BTreeMap<VisualGroupId, Vec<PersonId>> = BTreeMap::new();
        for member in &document.visual_group_members {
            require(
                document.visual_groups.contains_key(&member.group),
                "visual group",
                member.group,
            )?;
            require(
                snapshot.persons.contains_key(&member.person),
                "person",
                member.person,
            )?;
            group_members
                .entry(member.group)
                .or_default()
                .push(member.person);
        }
        for (id, members) in group_members {
            snapshot
                .groups
                .insert(id, group_geometry(id, members, &snapshot.persons));
        }
        Ok(snapshot)
    }
}

fn require(present: bool, entity: &'static str, id: uuid::Uuid) -> Result<(), DomainError> {
    if present {
        Ok(())
    } else {
        Err(DomainError::MissingEntity { entity, id })
    }
}

/// Round world coordinates to the nearest cell. `grid_size` must be finite and positive.
pub fn snap_to_grid(point: Point, grid_size: f32) -> Point {
    Point {
        x: (point.x / grid_size).round() * grid_size,
        y: (point.y / grid_size).round() * grid_size,
    }
}
