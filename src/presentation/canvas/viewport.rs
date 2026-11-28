use crate::domain::geometry::{Point, Rect, Size};

pub(super) const MIN_ZOOM_PERCENT: i32 = 25;
pub(super) const MAX_ZOOM_PERCENT: i32 = 300;
const MIN_ZOOM: f32 = MIN_ZOOM_PERCENT as f32 / 100.0;
const MAX_ZOOM: f32 = MAX_ZOOM_PERCENT as f32 / 100.0;

/// `screen = world * zoom + pan`; size is the canvas size in screen units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub pan: Point,
    pub zoom: f32,
    pub size: Size,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            pan: Point::default(),
            zoom: 1.0,
            size: Size::default(),
        }
    }
}

impl Viewport {
    pub fn world_to_screen(&self, point: Point) -> Point {
        super::view_model::world_to_screen(point, self)
    }

    pub fn screen_to_world(&self, point: Point) -> Point {
        Point {
            x: (point.x - self.pan.x) / self.zoom,
            y: (point.y - self.pan.y) / self.zoom,
        }
    }

    pub fn zoom_at(&mut self, pointer: Point, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 || !pointer.x.is_finite() || !pointer.y.is_finite()
        {
            return;
        }
        let world = self.screen_to_world(pointer);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.pan = Point {
            x: pointer.x - world.x * self.zoom,
            y: pointer.y - world.y * self.zoom,
        };
    }

    pub fn fit(&mut self, bounds: Option<Rect>) {
        let Some(bounds) = bounds.filter(|rect| super::spatial_index::valid_rect(*rect)) else {
            self.zoom = 1.0;
            self.pan = Point::default();
            return;
        };
        if self.size.width <= 0.0 || self.size.height <= 0.0 {
            return;
        }
        self.zoom = (((self.size.width - 48.0).max(1.0) / (bounds.max.x - bounds.min.x).max(1.0))
            .min((self.size.height - 48.0).max(1.0) / (bounds.max.y - bounds.min.y).max(1.0)))
        .clamp(MIN_ZOOM, MAX_ZOOM);
        self.pan = Point {
            x: self.size.width * 0.5 - (bounds.min.x * 0.5 + bounds.max.x * 0.5) * self.zoom,
            y: self.size.height * 0.5 - (bounds.min.y * 0.5 + bounds.max.y * 0.5) * self.zoom,
        };
    }

    pub fn world_rect(&self) -> Option<Rect> {
        self.buffered_world_rect()?;
        Some(Rect {
            min: self.screen_to_world(Point::default()),
            max: self.screen_to_world(Point {
                x: self.size.width,
                y: self.size.height,
            }),
        })
    }

    /// One screen-width buffer on every side, converted to world units.
    /// Empty or nonfinite viewports have no spatial visibility.
    pub fn buffered_world_rect(&self) -> Option<Rect> {
        if !self.zoom.is_finite()
            || self.zoom <= 0.0
            || !self.size.width.is_finite()
            || self.size.width <= 0.0
            || !self.size.height.is_finite()
            || self.size.height <= 0.0
            || !self.pan.x.is_finite()
            || !self.pan.y.is_finite()
        {
            return None;
        }
        let buffer = self.size.width / self.zoom;
        let rect = Rect {
            min: Point {
                x: -self.pan.x / self.zoom - buffer,
                y: -self.pan.y / self.zoom - buffer,
            },
            max: Point {
                x: (self.size.width - self.pan.x) / self.zoom + buffer,
                y: (self.size.height - self.pan.y) / self.zoom + buffer,
            },
        };
        super::spatial_index::valid_rect(rect).then_some(rect)
    }
}
