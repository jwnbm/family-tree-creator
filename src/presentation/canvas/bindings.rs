//! Runtime bridge: caches layout per document revision and publishes culled models.
use super::{
    SceneBuilder, Viewport,
    rendering::{PhotoCache, layout_hints, render},
};
use crate::presentation::{
    AppController, CanvasEdge, CanvasEvent, CanvasGroup, CanvasPerson, MainWindow, RelationshipUi,
};
use crate::{
    application::DocumentRepository,
    domain::{geometry::Size, layout::LayoutEngine},
};
use slint::{ComponentHandle, VecModel, Weak};
use std::rc::Rc;

#[derive(Default)]
pub(in crate::presentation) struct CanvasState {
    pub viewport: Viewport,
    revision: Option<u64>,
    builder: Option<SceneBuilder>,
    photos: PhotoCache,
    people: Rc<VecModel<CanvasPerson>>,
    events: Rc<VecModel<CanvasEvent>>,
    groups: Rc<VecModel<CanvasGroup>>,
    edges: Rc<VecModel<CanvasEdge>>,
}

impl<R: DocumentRepository> AppController<R> {
    /// Apply a camera projection. Gesture and navigation policy belongs to the interaction layer.
    /// Invalid projections leave the last rendered scene intact.
    pub fn set_canvas_viewport(&self, viewport: Viewport) -> bool {
        if !viewport.zoom.is_finite()
            || viewport.zoom <= 0.0
            || !viewport.pan.x.is_finite()
            || !viewport.pan.y.is_finite()
            || !viewport.size.width.is_finite()
            || viewport.size.width < 0.0
            || !viewport.size.height.is_finite()
            || viewport.size.height < 0.0
        {
            return false;
        }
        self.canvas_state.borrow_mut().viewport = viewport;
        self.sync_canvas();
        true
    }

    pub(in crate::presentation) fn bind_canvas(&self, window: &MainWindow)
    where
        R: 'static,
    {
        {
            let state = self.canvas_state.borrow();
            window.set_canvas_people(state.people.clone().into());
            window.set_canvas_events(state.events.clone().into());
            window.set_canvas_groups(state.groups.clone().into());
            window.set_canvas_edges(state.edges.clone().into());
        }
        let controller = self.clone();
        window.on_canvas_resized(move |width, height| {
            // Transient zero sizes during layout have no spatial visibility.
            let size = Size {
                width: if width.is_finite() {
                    width.max(0.0)
                } else {
                    0.0
                },
                height: if height.is_finite() {
                    height.max(0.0)
                } else {
                    0.0
                },
            };
            controller.canvas_state.borrow_mut().viewport.size = size;
            controller.sync_canvas();
        });
        self.sync_canvas();
    }

    pub(in crate::presentation) fn sync_canvas(&self) {
        let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let mut selected: Vec<_> = [
            self.selected_person(),
            self.selected_group(),
            self.selected_event(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let relations = window.global::<RelationshipUi>();
        if relations.get_parentage_editing()
            && let Ok(id) = relations.get_parentage_form().id.parse()
        {
            selected.push(id);
        }
        if relations.get_union_editing()
            && let Ok(id) = relations.get_union_form().id.parse()
        {
            selected.push(id);
        }
        let session = self.session.borrow();
        let document = session.document();
        let mut state = self.canvas_state.borrow_mut();
        if state.revision != Some(session.revision()) {
            state.revision = Some(session.revision());
            state.photos.clear();
            state.builder = match LayoutEngine::compute(document, &layout_hints(document)) {
                Ok(layout) => Some(SceneBuilder::new(&layout)),
                Err(_) => {
                    tracing::warn!(target: "canvas", "tree geometry could not be computed");
                    None
                }
            };
        }
        window.set_canvas_scene_error(state.builder.is_none());
        let Some(builder) = state.builder.as_ref() else {
            state.people.set_vec(vec![]);
            state.events.set_vec(vec![]);
            state.groups.set_vec(vec![]);
            state.edges.set_vec(vec![]);
            return;
        };
        let viewport = state.viewport;
        let visible = builder.build(&viewport, &selected);
        let rendered = render(&visible, &viewport, document, &mut state.photos);
        state.people.set_vec(rendered.people);
        state.events.set_vec(rendered.events);
        state.groups.set_vec(rendered.groups);
        state.edges.set_vec(rendered.edges);
    }
}
