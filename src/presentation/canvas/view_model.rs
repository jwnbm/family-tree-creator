use uuid::Uuid;

use crate::domain::{
    Gender, LegacyDisplayMode, Person, TreeDocument,
    geometry::{Point, Rect},
    layout::EdgeKind,
};

use super::Viewport;

pub fn world_to_screen(point: Point, viewport: &Viewport) -> Point {
    Point {
        x: point.x * viewport.zoom + viewport.pan.x,
        y: point.y * viewport.zoom + viewport.pan.y,
    }
}

pub fn screen_rect(rect: Rect, viewport: &Viewport) -> Rect {
    Rect {
        min: world_to_screen(rect.min, viewport),
        max: world_to_screen(rect.max, viewport),
    }
}

/// Separate subpaths prevent a connector between the two union lines.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePaths {
    pub lines: Vec<Vec<Point>>,
    pub arrow: Vec<Point>,
}

impl EdgePaths {
    pub fn commands(&self, origin: Point) -> String {
        use std::fmt::Write;
        let mut commands = String::new();
        for points in self.lines.iter().chain(std::iter::once(&self.arrow)) {
            for (index, point) in points.iter().enumerate() {
                if !commands.is_empty() {
                    commands.push(' ');
                }
                let _ = write!(
                    commands,
                    "{} {} {}",
                    if index == 0 { "M" } else { "L" },
                    point.x - origin.x,
                    point.y - origin.y
                );
            }
        }
        commands
    }

    pub fn bounds(&self) -> Option<Rect> {
        let mut points = self.lines.iter().flatten().chain(self.arrow.iter());
        let first = *points.next()?;
        let mut bounds = Rect {
            min: first,
            max: first,
        };
        for p in points {
            bounds.min.x = bounds.min.x.min(p.x);
            bounds.min.y = bounds.min.y.min(p.y);
            bounds.max.x = bounds.max.x.max(p.x);
            bounds.max.y = bounds.max.y.max(p.y);
        }
        // Padding keeps horizontal/vertical paths nonzero and contains selection strokes.
        bounds.min.x -= 6.0;
        bounds.min.y -= 6.0;
        bounds.max.x += 6.0;
        bounds.max.y += 6.0;
        Some(bounds)
    }
}

pub fn edge_paths(edge: &EdgeVm, viewport: &Viewport) -> EdgePaths {
    use crate::domain::EventLineDirection;
    let points: Vec<_> = edge
        .points
        .iter()
        .copied()
        .map(|p| world_to_screen(p, viewport))
        .collect();
    if points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return EdgePaths {
            lines: vec![],
            arrow: vec![],
        };
    }
    let lines = if matches!(edge.kind, EdgeKind::Union { .. }) {
        [-2.0, 2.0]
            .into_iter()
            .map(|offset| {
                points
                    .iter()
                    .map(|p| Point {
                        x: p.x,
                        y: p.y + offset,
                    })
                    .collect()
            })
            .collect()
    } else {
        vec![points.clone()]
    };
    let mut arrow = Vec::new();
    if let EdgeKind::EventParticipation { direction, .. } = edge.kind {
        let endpoint = match direction {
            EventLineDirection::ArrowToPerson => points.last().copied().zip(
                points
                    .iter()
                    .rev()
                    .skip(1)
                    .find(|p| Some(**p) != points.last().copied())
                    .copied(),
            ),
            EventLineDirection::ArrowToEvent => points.first().copied().zip(
                points
                    .iter()
                    .skip(1)
                    .find(|p| Some(**p) != points.first().copied())
                    .copied(),
            ),
            EventLineDirection::Line => None,
        };
        if let Some((tip, previous)) = endpoint {
            let dx = tip.x - previous.x;
            let dy = tip.y - previous.y;
            let length = dx.hypot(dy);
            if length > 0.0 && length.is_finite() {
                let (dx, dy) = (dx / length, dy / length);
                arrow = vec![
                    Point {
                        x: tip.x - dx * 8.0 + dy * 4.0,
                        y: tip.y - dy * 8.0 - dx * 4.0,
                    },
                    tip,
                    Point {
                        x: tip.x - dx * 8.0 - dy * 4.0,
                        y: tip.y - dy * 8.0 + dx * 4.0,
                    },
                ];
            }
        }
    }
    EdgePaths { lines, arrow }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoSource {
    Hidden,
    Placeholder(Gender),
    Embedded(Uuid),
}

pub fn photo_source(person: &Person, document: &TreeDocument, detail: SceneDetail) -> PhotoSource {
    if detail != SceneDetail::Near || person.legacy_display_mode == LegacyDisplayMode::NameOnly {
        return PhotoSource::Hidden;
    }
    if let Some(id) = person.photo_id
        && let Some(media) = document.media.get(&id)
        && image::load_from_memory(&media.bytes).is_ok()
    {
        return PhotoSource::Embedded(id);
    }
    PhotoSource::Placeholder(person.gender)
}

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
