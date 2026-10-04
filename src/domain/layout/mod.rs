//! Deterministic world-space geometry; no painting or GUI dependencies.
pub mod generation;
mod node_geometry;

use std::collections::BTreeMap;

use crate::domain::{
    DomainError, EventId, EventLineDirection, ParentageId, ParentageKind, PersonId, TreeDocument,
    UnionId, UnionKind, VisualGroupId,
    geometry::{Point, Rect},
};
use node_geometry::{
    bounds, center, event_path, event_rect, horizontal_path, person_rect, rect_at, vertical_path,
};

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutHints {
    pub photo_dimensions: BTreeMap<PersonId, (u32, u32)>,
    /// Measured text widths before applying legacy node limits and padding.
    pub person_text_widths: BTreeMap<PersonId, f32>,
    pub event_text_widths: BTreeMap<EventId, f32>,
    /// The presentation layer may supply its localized empty-event label.
    pub empty_event_label: String,
}

impl Default for LayoutHints {
    fn default() -> Self {
        Self {
            photo_dimensions: BTreeMap::new(),
            person_text_widths: BTreeMap::new(),
            event_text_widths: BTreeMap::new(),
            empty_event_label: "New Event".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

impl EdgeGeometry {
    fn new(kind: EdgeKind, points: Vec<Point>) -> Self {
        Self {
            kind,
            bounds: bounds(&points),
            points,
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
            snapshot.persons.insert(
                id,
                NodeGeometry {
                    id: NodeId::Person(id),
                    rect: person_rect(person, hints),
                    generation: Some(generations[&id]),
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
            snapshot.edges.push(EdgeGeometry::new(
                EdgeKind::Parentage {
                    id: relation.id,
                    parent: relation.parent,
                    child: relation.child,
                    kind: relation.kind.clone(),
                },
                vertical_path(
                    start,
                    end,
                    document.persons[&relation.child].legacy_parent_edge_bend_percent,
                ),
            ));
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
            let points: Vec<_> = members
                .iter()
                .flat_map(|id| {
                    let rect = snapshot.persons[id].rect;
                    [rect.min, rect.max]
                })
                .collect();
            let member_bounds = bounds(&points);
            let rect = Rect {
                min: Point {
                    x: member_bounds.min.x - 20.0,
                    y: member_bounds.min.y - 52.0,
                },
                max: Point {
                    x: member_bounds.max.x + 20.0,
                    y: member_bounds.max.y + 20.0,
                },
            };
            let label_rect = rect_at(
                Point {
                    x: rect.min.x + 20.0,
                    y: rect.min.y + 4.0,
                },
                (rect.max.x - rect.min.x - 40.0).max(80.0),
                16.0,
            );
            snapshot.groups.insert(
                id,
                GroupGeometry {
                    id,
                    members,
                    rect,
                    label_rect,
                },
            );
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
