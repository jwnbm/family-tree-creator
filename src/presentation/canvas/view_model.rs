use uuid::Uuid;

use crate::domain::{
    Gender, LegacyDisplayMode, Person, TreeDocument,
    geometry::{Point, Rect, Size},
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptionGeometry {
    pub scale: f32,
    pub name_y: f32,
    pub name_height: f32,
    pub date_y: f32,
    pub date_height: f32,
}

/// Text bands are projected with the node, including the lower caption below a photo.
pub fn caption_geometry(
    height: f32,
    zoom: f32,
    caption_height: f32,
    date_height: f32,
    photo: bool,
    dates: bool,
) -> CaptionGeometry {
    let caption_height = (caption_height * zoom).min(height).max(0.0);
    let date_height = if dates {
        (date_height * zoom).min(caption_height).max(0.0)
    } else {
        0.0
    };
    let name_y = if photo {
        (height - caption_height).max(0.0)
    } else {
        0.0
    };
    let name_height = caption_height - date_height;
    CaptionGeometry {
        scale: zoom,
        name_y,
        name_height,
        date_y: name_y + name_height,
        date_height,
    }
}

/// Place an axis-aligned text box beside the arc-length midpoint. Try both
/// connector normals and greater clearances before omitting a crowded label.
pub fn edge_label_rect(points: &[Point], size: Size, endpoints: &[Rect]) -> Option<Rect> {
    if size.width <= 0.0
        || size.height <= 0.0
        || !size.width.is_finite()
        || !size.height.is_finite()
        || points
            .iter()
            .any(|point| !point.x.is_finite() || !point.y.is_finite())
    {
        return None;
    }
    let length = |segment: &[Point]| {
        (segment[1].x as f64 - segment[0].x as f64).hypot(segment[1].y as f64 - segment[0].y as f64)
    };
    let total: f64 = points.windows(2).map(length).sum();
    if total == 0.0 {
        return None;
    }
    let mut remaining = total * 0.5;
    let mut midpoint = None;
    for segment in points.windows(2) {
        let distance = length(segment);
        if distance > 0.0 && remaining <= distance {
            let dx = segment[1].x as f64 - segment[0].x as f64;
            let dy = segment[1].y as f64 - segment[0].y as f64;
            midpoint = Some((
                Point {
                    x: (segment[0].x as f64 + dx * remaining / distance) as f32,
                    y: (segment[0].y as f64 + dy * remaining / distance) as f32,
                },
                Point {
                    x: (-dy / distance) as f32,
                    y: (dx / distance) as f32,
                },
            ));
            break;
        }
        remaining -= distance;
    }
    let (point, normal) = midpoint?;
    let half_extent = (normal.x.abs() * size.width + normal.y.abs() * size.height) * 0.5;
    for clearance in [6.0, 22.0, 38.0, 62.0] {
        for side in [1.0, -1.0] {
            let center = Point {
                x: point.x + normal.x * (half_extent + clearance) * side,
                y: point.y + normal.y * (half_extent + clearance) * side,
            };
            let rect = Rect {
                min: Point {
                    x: center.x - size.width * 0.5,
                    y: center.y - size.height * 0.5,
                },
                max: Point {
                    x: center.x + size.width * 0.5,
                    y: center.y + size.height * 0.5,
                },
            };
            if endpoints.iter().all(|node| {
                !(rect.min.x < node.max.x
                    && rect.max.x > node.min.x
                    && rect.min.y < node.max.y
                    && rect.max.y > node.min.y)
            }) {
                return Some(rect);
            }
        }
    }
    None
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
            .map(|offset| offset_polyline(&points, offset))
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

/// Offset every segment along its normal. Ordinary corners meet at their line
/// intersection; reversals and sharp corners use a bevel instead of an unbounded miter.
fn offset_polyline(points: &[Point], offset: f32) -> Vec<Point> {
    let mut unique = Vec::new();
    for &point in points {
        if unique.last() != Some(&point) {
            unique.push(point);
        }
    }
    if unique.len() < 2 {
        return unique;
    }
    let normals: Vec<_> = unique
        .windows(2)
        .map(|segment| {
            let dx = segment[1].x as f64 - segment[0].x as f64;
            let dy = segment[1].y as f64 - segment[0].y as f64;
            let length = dx.hypot(dy);
            Point {
                x: (-dy / length) as f32,
                y: (dx / length) as f32,
            }
        })
        .collect();
    let shifted = |point: Point, normal: Point| Point {
        x: point.x + normal.x * offset,
        y: point.y + normal.y * offset,
    };
    let mut path = vec![shifted(unique[0], normals[0])];
    for index in 1..unique.len() - 1 {
        let (previous, next) = (normals[index - 1], normals[index]);
        let denominator = 1.0 + previous.x * next.x + previous.y * next.y;
        let miter = Point {
            x: (previous.x + next.x) * offset / denominator,
            y: (previous.y + next.y) * offset / denominator,
        };
        if denominator > 0.0001 && miter.x.hypot(miter.y) <= offset.abs() * 4.0 {
            path.push(Point {
                x: unique[index].x + miter.x,
                y: unique[index].y + miter.y,
            });
        } else {
            path.push(shifted(unique[index], previous));
            path.push(shifted(unique[index], next));
        }
    }
    path.push(shifted(*unique.last().unwrap(), *normals.last().unwrap()));
    path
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
    pub vertical: Option<crate::domain::layout::vertical_name::VerticalPersonGeometry>,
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
