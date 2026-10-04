//! A detached move gesture: preview positions never mutate the document.
use crate::domain::{DomainCommand, geometry::Point};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct EntityDrag {
    anchor: Uuid,
    pointer: Point,
    zoom: f32,
    original: BTreeMap<Uuid, Point>,
    delta: Point,
    moved: bool,
}
impl EntityDrag {
    pub fn new(
        anchor: Uuid,
        pointer: Point,
        zoom: f32,
        original: BTreeMap<Uuid, Point>,
    ) -> Option<Self> {
        if !original.contains_key(&anchor)
            || !zoom.is_finite()
            || zoom <= 0.0
            || ![pointer.x, pointer.y].iter().all(|v| v.is_finite())
            || original
                .values()
                .any(|p| !p.x.is_finite() || !p.y.is_finite())
        {
            return None;
        }
        Some(Self {
            anchor,
            pointer,
            zoom,
            original,
            delta: Point::default(),
            moved: false,
        })
    }
    pub fn preview(&mut self, pointer: Point) -> Option<BTreeMap<Uuid, Point>> {
        if !pointer.x.is_finite() || !pointer.y.is_finite() {
            return None;
        }
        let dx = pointer.x - self.pointer.x;
        let dy = pointer.y - self.pointer.y;
        if !self.moved && dx.abs() <= 3.0 && dy.abs() <= 3.0 {
            return None;
        }
        let delta = Point {
            x: dx / self.zoom,
            y: dy / self.zoom,
        };
        let positions = self.positions(delta);
        if positions
            .values()
            .any(|p| !p.x.is_finite() || !p.y.is_finite())
        {
            return None;
        }
        self.delta = delta;
        self.moved = true;
        Some(positions)
    }
    fn positions(&self, delta: Point) -> BTreeMap<Uuid, Point> {
        self.original
            .iter()
            .map(|(&id, p)| {
                (
                    id,
                    Point {
                        x: p.x + delta.x,
                        y: p.y + delta.y,
                    },
                )
            })
            .collect()
    }
    pub fn original(self) -> BTreeMap<Uuid, Point> {
        self.original
    }
    pub fn finish(self, grid: Option<f32>) -> Option<DomainCommand> {
        if !self.moved || self.delta == Point::default() {
            return None;
        }
        let anchor = self.original[&self.anchor];
        let delta = if let Some(grid) = grid {
            let snapped = crate::domain::layout::snap_to_grid(
                Point {
                    x: anchor.x + self.delta.x,
                    y: anchor.y + self.delta.y,
                },
                grid,
            );
            Point {
                x: snapped.x - anchor.x,
                y: snapped.y - anchor.y,
            }
        } else {
            self.delta
        };
        let positions = self.positions(delta);
        (positions != self.original).then_some(DomainCommand::MoveEntities { positions })
    }
}
