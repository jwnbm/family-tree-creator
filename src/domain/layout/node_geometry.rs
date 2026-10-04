use std::collections::BTreeMap;

use crate::domain::{
    Event, LegacyDisplayMode, Person, PersonId, VisualGroupId,
    geometry::{Point, Rect},
};

use super::{GroupGeometry, LayoutHints, NodeGeometry};

pub(super) fn rect_at(position: Point, width: f32, height: f32) -> Rect {
    Rect {
        min: position,
        max: Point {
            x: position.x + width,
            y: position.y + height,
        },
    }
}

pub(super) fn person_rect(person: &Person, hints: &LayoutHints) -> Rect {
    let text_width = hints
        .person_text_widths
        .get(&person.id)
        .copied()
        .unwrap_or_else(|| person.name.chars().count() as f32 * 14.0)
        .clamp(100.0, 250.0);
    let (width, height) = match person.legacy_display_mode {
        LegacyDisplayMode::NameOnly => (text_width, 30.0),
        LegacyDisplayMode::NameAndPhoto => match hints.photo_dimensions.get(&person.id) {
            Some(&(width, height)) => (
                width as f32 * person.legacy_photo_scale,
                height as f32 * person.legacy_photo_scale + 30.0,
            ),
            None => (text_width, 90.0),
        },
    };
    rect_at(person.position, width, height)
}

pub(super) fn event_rect(event: &Event, hints: &LayoutHints) -> Rect {
    let label = if event.name.is_empty() {
        &hints.empty_event_label
    } else {
        &event.name
    };
    let width = (hints
        .event_text_widths
        .get(&event.id)
        .copied()
        .unwrap_or_else(|| label.chars().count() as f32 * 13.0)
        + 20.0)
        .clamp(120.0, 250.0);
    rect_at(event.position, width, 29.0)
}

pub(crate) fn center(rect: Rect) -> Point {
    Point {
        x: (rect.min.x + rect.max.x) * 0.5,
        y: (rect.min.y + rect.max.y) * 0.5,
    }
}

pub(crate) fn bounds(points: &[Point]) -> Rect {
    let mut rect = Rect {
        min: points[0],
        max: points[0],
    };
    for point in &points[1..] {
        rect.min.x = rect.min.x.min(point.x);
        rect.min.y = rect.min.y.min(point.y);
        rect.max.x = rect.max.x.max(point.x);
        rect.max.y = rect.max.y.max(point.y);
    }
    rect
}

pub(crate) fn vertical_path(start: Point, end: Point, bend_percent: f32) -> Vec<Point> {
    let mid_y = start.y + (end.y - start.y) * (bend_percent / 100.0).clamp(0.0, 1.0);
    vec![
        start,
        Point {
            x: start.x,
            y: mid_y,
        },
        Point { x: end.x, y: mid_y },
        end,
    ]
}

pub(crate) fn horizontal_path(start: Point, end: Point) -> Vec<Point> {
    let mid_x = (start.x + end.x) * 0.5;
    vec![
        start,
        Point {
            x: mid_x,
            y: start.y,
        },
        Point { x: mid_x, y: end.y },
        end,
    ]
}

/// Clip the event-to-person line to the node boundaries with legacy 2-unit clearance.
pub(crate) fn event_path(event: Rect, person: Rect) -> Vec<Point> {
    let start = center(event);
    let end = center(person);
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length = dx.hypot(dy);
    if length == 0.0 {
        return vec![start, end];
    }
    let direction = Point {
        x: dx / length,
        y: dy / length,
    };
    let distance = |rect: Rect| {
        let tx = if direction.x.abs() > 0.001 {
            (rect.max.x - rect.min.x) * 0.5 / direction.x.abs()
        } else {
            f32::INFINITY
        };
        let ty = if direction.y.abs() > 0.001 {
            (rect.max.y - rect.min.y) * 0.5 / direction.y.abs()
        } else {
            f32::INFINITY
        };
        tx.min(ty) + 2.0
    };
    let a = distance(event);
    let b = distance(person);
    vec![
        Point {
            x: start.x + direction.x * a,
            y: start.y + direction.y * a,
        },
        Point {
            x: end.x - direction.x * b,
            y: end.y - direction.y * b,
        },
    ]
}

pub(crate) fn group_geometry(
    id: VisualGroupId,
    members: Vec<PersonId>,
    persons: &BTreeMap<PersonId, NodeGeometry>,
) -> GroupGeometry {
    let points: Vec<_> = members
        .iter()
        .flat_map(|id| {
            let rect = persons[id].rect;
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
    GroupGeometry {
        id,
        members,
        rect,
        label_rect,
    }
}
