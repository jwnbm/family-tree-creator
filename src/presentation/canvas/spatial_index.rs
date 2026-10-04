use std::collections::BTreeSet;

use rstar::{
    AABB, RTree,
    primitives::{GeomWithData, Rectangle},
};

use crate::domain::geometry::Rect;

pub(super) struct SpatialIndex<T: Copy + Ord> {
    tree: RTree<GeomWithData<Rectangle<[f32; 2]>, T>>,
}

impl<T: Copy + Ord> SpatialIndex<T> {
    pub fn bulk_load(entries: impl IntoIterator<Item = (T, Rect)>) -> Self {
        Self {
            tree: RTree::bulk_load(
                entries
                    .into_iter()
                    .filter(|(_, rect)| valid_rect(*rect))
                    .map(|(id, rect)| GeomWithData::new(Rectangle::from_aabb(envelope(rect)), id))
                    .collect(),
            ),
        }
    }

    pub fn intersecting(&self, rect: Rect) -> BTreeSet<T> {
        self.tree
            .locate_in_envelope_intersecting(envelope(rect))
            .map(|entry| entry.data)
            .collect()
    }

    pub fn update(&mut self, id: T, previous: Rect, next: Rect) {
        if valid_rect(previous) {
            self.tree.remove(&GeomWithData::new(
                Rectangle::from_aabb(envelope(previous)),
                id,
            ));
        }
        if valid_rect(next) {
            self.tree
                .insert(GeomWithData::new(Rectangle::from_aabb(envelope(next)), id));
        }
    }
}

pub(super) fn valid_rect(rect: Rect) -> bool {
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
        .into_iter()
        .all(f32::is_finite)
        && rect.min.x <= rect.max.x
        && rect.min.y <= rect.max.y
}

fn envelope(rect: Rect) -> AABB<[f32; 2]> {
    AABB::from_corners([rect.min.x, rect.min.y], [rect.max.x, rect.max.y])
}
