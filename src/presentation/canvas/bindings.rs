//! Runtime bridge: caches layout per document revision and publishes culled models.
use super::{
    SceneBuilder, SceneDetail, Viewport, VisibleScene,
    interaction::{CanvasInteraction, CanvasTarget, hit_test},
    rendering::{PhotoCache, layout_hints, render},
};
use crate::presentation::{
    AppController, CanvasEdge, CanvasEvent, CanvasGroup, CanvasPerson, ContentError,
    ContentErrorCode, MainWindow, RelationshipUi,
};
use crate::{
    application::DocumentRepository,
    domain::{
        geometry::{Point, Size},
        layout::{EdgeKind, LayoutEngine},
    },
};
use slint::{ComponentHandle, Model, VecModel, Weak};
use std::rc::Rc;

#[derive(Default)]
pub(in crate::presentation) struct CanvasState {
    pub viewport: Viewport,
    pub interaction: CanvasInteraction,
    selection_active: bool,
    revision: Option<u64>,
    builder: Option<SceneBuilder>,
    visible: Option<VisibleScene>,
    projected: Option<Viewport>,
    selected: Vec<uuid::Uuid>,
    target: Option<CanvasTarget>,
    builds: usize,
    photos: PhotoCache,
    people: Rc<VecModel<CanvasPerson>>,
    events: Rc<VecModel<CanvasEvent>>,
    groups: Rc<VecModel<CanvasGroup>>,
    edges: Rc<VecModel<CanvasEdge>>,
}

impl<R: DocumentRepository> AppController<R> {
    pub fn canvas_viewport(&self) -> Viewport {
        self.canvas_state.borrow().viewport
    }
    pub fn canvas_selected_people(&self) -> Vec<uuid::Uuid> {
        self.canvas_state
            .borrow()
            .interaction
            .selected_people()
            .to_vec()
    }
    /// Number of culling passes, for navigation performance diagnostics.
    pub fn canvas_scene_builds(&self) -> usize {
        self.canvas_state.borrow().builds
    }
    pub fn set_canvas_grid(&self, show: bool, size: f32, snap: bool) {
        let mut state = self.canvas_state.borrow_mut();
        state.interaction.set_grid_size(size);
        state.interaction.show_grid = show;
        state.interaction.snap = snap;
        let size = state.interaction.grid_size();
        drop(state);
        let mut settings = self.settings.borrow_mut();
        settings.grid_size = size;
        settings.show_grid = show;
        drop(settings);
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            let settings = window.global::<crate::presentation::AppSettings>();
            settings.set_grid_size(size);
            settings.set_show_grid(show);
            window.set_canvas_snap(snap);
        }
    }
    pub(in crate::presentation) fn remember_canvas_selection(&self, target: Option<CanvasTarget>) {
        let mut state = self.canvas_state.borrow_mut();
        if state.interaction.target() != target {
            state.interaction.select(target, false);
        }
        state.selection_active = true;
    }
    pub(in crate::presentation) fn apply_canvas_selection(
        &self,
        target: Option<CanvasTarget>,
        control: bool,
    ) -> Result<(), ContentError> {
        let mut proposed = self.canvas_state.borrow().interaction.clone();
        proposed.select(target, control);
        let error = |e: crate::presentation::SelectionError| {
            ContentError::new(ContentErrorCode::Unsaved, e.to_string())
        };
        match proposed.target() {
            Some(CanvasTarget::Person(id)) => {
                if self.selected_person() != Some(id) {
                    self.replace_canvas_people_target(CanvasTarget::Person(id))
                        .map_err(error)?;
                }
                self.set_navigation_index(0);
                self.sync_people_window(true);
            }
            Some(CanvasTarget::Event(id)) | Some(CanvasTarget::Participation { event: id, .. }) => {
                self.select_event(id)?;
                self.set_navigation_index(3);
            }
            Some(CanvasTarget::Group(id)) => {
                self.select_group(id)?;
                self.set_navigation_index(2);
            }
            Some(CanvasTarget::Parentage(id)) => {
                self.replace_canvas_people_target(CanvasTarget::Parentage(id))
                    .map_err(error)?;
                self.set_navigation_index(1);
            }
            Some(CanvasTarget::Union(id)) => {
                self.replace_canvas_people_target(CanvasTarget::Union(id))
                    .map_err(error)?;
                self.set_navigation_index(1);
            }
            None => {
                self.publish_people_editor(None, true);
                self.reset_relationships();
            }
        }
        let mut state = self.canvas_state.borrow_mut();
        state.interaction = proposed;
        state.selection_active = true;
        drop(state);
        self.sync_canvas();
        Ok(())
    }
    fn fit_canvas(&self) {
        let mut state = self.canvas_state.borrow_mut();
        let bounds = state.builder.as_ref().and_then(SceneBuilder::bounds);
        state.viewport.fit(bounds);
        drop(state);
        self.sync_canvas();
    }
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
            window.set_canvas_snap(state.interaction.snap);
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
        let controller = self.clone();
        window.on_canvas_pointer(move |event, x, y| {
            use slint::language::{PointerEventButton as Button, PointerEventKind as Kind};
            let pointer = Point { x, y };
            if !x.is_finite() || !y.is_finite() {
                return;
            }
            let mut state = controller.canvas_state.borrow_mut();
            match event.kind {
                Kind::Down => {
                    let background = state
                        .visible
                        .as_ref()
                        .is_none_or(|scene| hit_test(scene, &state.viewport, pointer).is_none());
                    if event.button == Button::Middle
                        || (event.button == Button::Left && background)
                    {
                        state.interaction.begin_pan(pointer);
                    }
                }
                Kind::Move => {
                    let state = &mut *state;
                    state.interaction.move_pointer(pointer, &mut state.viewport);
                }
                Kind::Up | Kind::Cancel => state.interaction.cancel(),
                _ => {}
            }
            drop(state);
            controller.sync_canvas();
        });
        let controller = self.clone();
        window.on_canvas_clicked(move |x, y, control, count| {
            if count == 2 {
                controller.fit_canvas();
                return;
            }
            let state = controller.canvas_state.borrow();
            let target = state
                .visible
                .as_ref()
                .and_then(|scene| hit_test(scene, &state.viewport, Point { x, y }));
            drop(state);
            let _ = controller.request_canvas_selection(target, control);
        });
        let controller = self.clone();
        window.on_canvas_wheel(move |x, y, dx, dy, control| {
            if ![x, y, dx, dy].iter().all(|value| value.is_finite()) {
                return;
            }
            let mut state = controller.canvas_state.borrow_mut();
            if control {
                state
                    .viewport
                    .zoom_at(Point { x, y }, (dy / 600.0).clamp(-10.0, 10.0).exp());
            } else {
                state.viewport.pan.x += dx;
                state.viewport.pan.y += dy;
            }
            drop(state);
            controller.sync_canvas();
        });
        let controller = self.clone();
        window.on_canvas_cancelled(move || {
            controller.canvas_state.borrow_mut().interaction.cancel();
        });
        let controller = self.clone();
        window.on_canvas_fit(move || controller.fit_canvas());
        let controller = self.clone();
        window.on_canvas_grid_changed(move |show, size, snap| {
            controller.set_canvas_grid(show, size, snap);
            if let Err(error) = controller.settings.borrow().save_to_default_path() {
                controller.report_settings_error(
                    &crate::presentation::controller::SettingsChangeError::Persistence(error),
                );
            }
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
        if state.selection_active {
            selected.clear();
            selected.extend_from_slice(state.interaction.selected_people());
        }
        if let Some(target) = state.interaction.target() {
            match target {
                CanvasTarget::Person(_) => {}
                CanvasTarget::Event(id)
                | CanvasTarget::Group(id)
                | CanvasTarget::Parentage(id)
                | CanvasTarget::Union(id) => selected.push(id),
                CanvasTarget::Participation { event, .. } => selected.push(event),
            }
        }
        selected.sort();
        selected.dedup();
        if state.revision != Some(session.revision()) {
            state.revision = Some(session.revision());
            state.photos.clear();
            state.visible = None;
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
        window.set_canvas_pan_x(viewport.pan.x);
        window.set_canvas_pan_y(viewport.pan.y);
        window.set_canvas_zoom(viewport.zoom);
        let recull = state.selected != selected
            || state.target != state.interaction.target()
            || state.visible.as_ref().is_none_or(|scene| {
                scene.detail != SceneDetail::for_zoom(viewport.zoom)
                    || match (scene.buffered_world_rect, viewport.world_rect()) {
                        (Some(buffer), Some(view)) => {
                            view.min.x < buffer.min.x
                                || view.min.y < buffer.min.y
                                || view.max.x > buffer.max.x
                                || view.max.y > buffer.max.y
                        }
                        (None, None) => false,
                        _ => true,
                    }
            });
        if recull {
            let mut scene = builder.build(&viewport, &selected);
            if let Some(CanvasTarget::Participation { event, person }) = state.interaction.target()
            {
                for edge in &mut scene.edges {
                    edge.selected |= matches!(edge.kind, EdgeKind::EventParticipation { event: e, person: p, .. } if event == e && person == p);
                }
            }
            state.visible = Some(scene);
            state.selected = selected;
            state.target = state.interaction.target();
            state.builds += 1;
        }
        if !recull && state.projected == Some(viewport) {
            return;
        }
        if !recull
            && let Some(previous) = state.projected
            && previous.zoom == viewport.zoom
        {
            translate(
                &state,
                viewport.pan.x - previous.pan.x,
                viewport.pan.y - previous.pan.y,
            );
        } else {
            let state = &mut *state;
            let rendered = render(
                state.visible.as_ref().unwrap(),
                &viewport,
                document,
                &mut state.photos,
            );
            publish(&state.people, rendered.people);
            publish(&state.events, rendered.events);
            publish(&state.groups, rendered.groups);
            publish(&state.edges, rendered.edges);
        }
        state.projected = Some(viewport);
    }
}

fn publish<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (index, row) in rows.into_iter().enumerate() {
        if index == model.row_count() {
            model.push(row);
        } else if model.row_data(index).as_ref() != Some(&row) {
            model.set_row_data(index, row);
        }
    }
}
fn translate(state: &CanvasState, dx: f32, dy: f32) {
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    for (i, mut row) in state.people.iter().enumerate() {
        row.x += dx;
        row.y += dy;
        state.people.set_row_data(i, row);
    }
    for (i, mut row) in state.events.iter().enumerate() {
        row.x += dx;
        row.y += dy;
        state.events.set_row_data(i, row);
    }
    for (i, mut row) in state.groups.iter().enumerate() {
        row.x += dx;
        row.y += dy;
        row.label_x += dx;
        row.label_y += dy;
        state.groups.set_row_data(i, row);
    }
    for (i, mut row) in state.edges.iter().enumerate() {
        row.x += dx;
        row.y += dy;
        row.label_x += dx;
        row.label_y += dy;
        state.edges.set_row_data(i, row);
    }
}
