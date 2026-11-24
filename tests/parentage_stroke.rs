use i_slint_core::{item_tree::ItemRc, items::Path, window::WindowInner};
use slint::ComponentHandle;

slint::slint! {
    import { CanvasEdge, RelationEdge } from "../ui/canvas/relation-edge.slint";
    export component EdgePreview inherits Window {
        in property <CanvasEdge> edge;
        RelationEdge { data: root.edge; }
    }
}

fn find_path(item: ItemRc) -> Option<ItemRc> {
    if item.downcast::<Path>().is_some() {
        return Some(item);
    }
    std::iter::successors(item.first_child(), ItemRc::next_sibling).find_map(find_path)
}

#[test]
fn parentage_strokes_start_at_the_same_position_for_near_and_distant_children() {
    let preview = EdgePreview::new().unwrap();
    let starts = [100, 650].map(|distance| {
        preview.set_edge(CanvasEdge {
            x: 34.0,
            y: 14.0,
            w: (distance + 12) as f32,
            h: 182.0,
            commands: format!("M 6 6 L 6 91 L {} 91 L {} 176", distance + 6, distance + 6).into(),
            ..Default::default()
        });
        let root = ItemRc::new_root(WindowInner::from_pub(preview.window()).component());
        let item = find_path(root).unwrap();
        let path = item.downcast::<Path>().unwrap();
        item.map_to_window(path.as_pin_ref().point_at(&item, 0.0))
    });
    assert!(
        starts
            .iter()
            .all(|p| (p.x - 40.0).abs() < 0.01 && (p.y - 20.0).abs() < 0.01),
        "expected both strokes to start at (40, 20), got {starts:?}"
    );
}
