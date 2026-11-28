use std::collections::BTreeMap;

use crate::domain::{
    Event, LegacyDisplayMode, Person, PersonId, VisualGroupId,
    date::HistoricalDate,
    geometry::{Point, Rect},
};

use super::{GroupGeometry, LayoutHints, NodeGeometry};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const PLAIN_CAPTION_HEIGHT: f32 = 22.0;
pub(crate) const DATED_CAPTION_HEIGHT: f32 = 28.0;
pub(crate) const DATE_HEIGHT: f32 = 12.0;

pub(crate) fn estimated_text_width(label: &str) -> f32 {
    label
        .graphemes(true)
        .map(|character| {
            if character.trim().is_empty() {
                4.0
            } else if character.is_ascii() {
                7.0
            } else {
                12.0
            }
        })
        .sum()
}

fn has_date(date: Option<HistoricalDate>, legacy: &Option<String>) -> bool {
    date.map_or_else(
        || legacy.as_ref().is_some_and(|value| !value.is_empty()),
        |date| date.start.is_some(),
    )
}

pub(crate) fn person_caption_height(person: &Person) -> f32 {
    if has_date(person.birth, &person.legacy_birth_date_raw)
        || has_date(person.death, &person.legacy_death_date_raw)
    {
        DATED_CAPTION_HEIGHT
    } else {
        PLAIN_CAPTION_HEIGHT
    }
}

pub(crate) fn event_caption_height(event: &Event) -> f32 {
    if has_date(event.occurred, &event.legacy_date_raw) {
        DATED_CAPTION_HEIGHT
    } else {
        PLAIN_CAPTION_HEIGHT
    }
}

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
    let label = if person.name.is_empty() {
        &hints.empty_person_label
    } else {
        &person.name
    };
    let text_width = hints
        .person_text_widths
        .get(&person.id)
        .copied()
        .unwrap_or_else(|| estimated_text_width(label) + 8.0)
        .clamp(100.0, 250.0);
    let caption = person_caption_height(person);
    let (width, height) = match person.legacy_display_mode {
        LegacyDisplayMode::NameOnly => (text_width, caption),
        LegacyDisplayMode::NameAndPhoto => {
            let side = (76.0 * person.legacy_photo_scale).clamp(16.0, 250.0);
            (text_width.max(side + 8.0), side + caption + 6.0)
        }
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
        .unwrap_or_else(|| estimated_text_width(label))
        + 20.0)
        .clamp(64.0, 250.0);
    rect_at(event.position, width, event_caption_height(event))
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
            x: member_bounds.min.x - 14.0,
            y: member_bounds.min.y - 20.0,
        },
        max: Point {
            x: member_bounds.max.x + 14.0,
            y: member_bounds.max.y + 14.0,
        },
    };
    let label_rect = rect_at(
        Point {
            x: rect.min.x + 8.0,
            y: rect.min.y + 3.0,
        },
        rect.max.x - rect.min.x - 16.0,
        14.0,
    );
    GroupGeometry {
        id,
        members,
        rect,
        label_rect,
    }
}
