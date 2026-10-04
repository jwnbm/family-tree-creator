use crate::domain::geometry::{Point, Rect, Size};

/// `screen = world * zoom + pan`; size is the canvas size in screen units.
/// Navigation operations are added by the canvas interaction task.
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
