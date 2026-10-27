use family_tree_creator::{
    domain::{
        geometry::{Point, Rect, Size},
        layout::{LayoutSnapshot, NodeGeometry, NodeId},
    },
    presentation::canvas::{LayerVisibility, SceneBuilder, Viewport, interaction::hit_test},
};
use uuid::Uuid;

#[test]
fn hidden_events_are_removed_from_drawing_and_hit_testing() {
    let id = Uuid::from_u128(1);
    let mut layout = LayoutSnapshot::default();
    layout.events.insert(
        id,
        NodeGeometry {
            id: NodeId::Event(id),
            rect: Rect {
                min: Point { x: 20.0, y: 20.0 },
                max: Point { x: 70.0, y: 60.0 },
            },
            vertical: None,
            generation: None,
        },
    );
    let viewport = Viewport {
        pan: Point::default(),
        zoom: 1.0,
        size: Size {
            width: 100.0,
            height: 100.0,
        },
    };
    let mut scene = SceneBuilder::new(&layout).build(&viewport, &[]);
    let pointer = Point { x: 40.0, y: 40.0 };
    assert!(hit_test(&scene, &viewport, pointer).is_some());
    LayerVisibility {
        events: false,
        ..Default::default()
    }
    .apply(&mut scene);
    assert!(scene.events.is_empty());
    assert!(hit_test(&scene, &viewport, pointer).is_none());
}
