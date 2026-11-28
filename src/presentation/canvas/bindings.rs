//! Runtime bridge: caches layout per document revision and publishes culled models.
use super::{
    LayerVisibility, SceneBuilder, SceneDetail, Viewport, VisibleScene,
    interaction::{CanvasInteraction, CanvasTarget, hit_test},
    rendering::{PhotoCache, layout_hints, render},
    tooltip,
};
use crate::presentation::{
    AppController, CanvasEdge, CanvasEvent, CanvasGroup, CanvasPerson, ContentError,
    ContentErrorCode, MainWindow, RelationshipUi,
};
use crate::{
    application::DocumentRepository,
    domain::{
        DomainCommand, TreeDocument,
        geometry::{Point, Rect, Size},
        layout::{EdgeKind, LayoutEngine, NodeId},
    },
};
use slint::{ComponentHandle, Model, VecModel, Weak};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default)]
pub(in crate::presentation) struct CanvasState {
    pub viewport: Viewport,
    pub interaction: CanvasInteraction,
    selection_active: bool,
    revision: Option<u64>,
    empty_person_label: String,
    empty_event_label: String,
    name_writing_mode: Option<crate::domain::WritingMode>,
    builder: Option<SceneBuilder>,
    visible: Option<VisibleScene>,
    layers: LayerVisibility,
    projected: Option<Viewport>,
    selected: Vec<uuid::Uuid>,
    bulk_selection: bool,
    target: Option<CanvasTarget>,
    builds: usize,
    index_builds: usize,
    drag_rects: BTreeMap<uuid::Uuid, (NodeId, Rect)>,
    suppress_click: bool,
    down_pointer: Option<Point>,
    photos: PhotoCache,
    people: Rc<VecModel<CanvasPerson>>,
    events: Rc<VecModel<CanvasEvent>>,
    groups: Rc<VecModel<CanvasGroup>>,
    edges: Rc<VecModel<CanvasEdge>>,
}

fn movable_position(document: &TreeDocument, node: NodeId) -> Option<(uuid::Uuid, Point)> {
    match node {
        NodeId::Person(id) => document
            .persons
            .get(&id)
            .map(|person| (id, person.position)),
        NodeId::Event(id) => document.events.get(&id).map(|event| (id, event.position)),
    }
}

impl CanvasState {
    fn movable_nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.interaction
            .movable_nodes()
            .filter(|node| self.layers.events || matches!(node, NodeId::Person(_)))
    }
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
    pub fn canvas_index_builds(&self) -> usize {
        self.canvas_state.borrow().index_builds
    }
    fn preview_canvas_move(&self, positions: &BTreeMap<uuid::Uuid, Point>) {
        let mut state = self.canvas_state.borrow_mut();
        for (&id, position) in positions {
            let Some((node, original)) = state.drag_rects.get(&id).copied() else {
                continue;
            };
            let rect = Rect {
                min: *position,
                max: Point {
                    x: position.x + original.max.x - original.min.x,
                    y: position.y + original.max.y - original.min.y,
                },
            };
            if let Some(builder) = state.builder.as_mut() {
                builder.update_node(node, rect);
            }
        }
        state.visible = None;
    }
    fn cancel_canvas_drag(&self) {
        let original = self.canvas_state.borrow_mut().interaction.cancel_drag();
        if let Some(positions) = original {
            self.preview_canvas_move(&positions);
        }
        let mut state = self.canvas_state.borrow_mut();
        state.drag_rects.clear();
        state.suppress_click = false;
        state.down_pointer = None;
        state.interaction.cancel();
        drop(state);
        self.sync_canvas();
    }
    fn begin_canvas_drag(&self, target: CanvasTarget, pointer: Point) {
        if self.history_pending() || self.content_pending() || self.people_pending() {
            return;
        }
        let retained = {
            let state = self.canvas_state.borrow();
            match target {
                CanvasTarget::Person(id) => state.interaction.selected_people().contains(&id),
                CanvasTarget::Event(id) => state.interaction.selected_events().contains(&id),
                _ => false,
            }
        };
        if !retained && self.request_canvas_selection(Some(target), false).is_err() {
            return;
        }
        let session = self.session.borrow();
        let document = session.document();
        let mut state = self.canvas_state.borrow_mut();
        let anchor = match target {
            CanvasTarget::Person(id) | CanvasTarget::Event(id) => id,
            _ => return,
        };
        let positions = state
            .movable_nodes()
            .filter_map(|node| movable_position(document, node))
            .collect();
        let zoom = state.viewport.zoom;
        let rects = state
            .builder
            .as_ref()
            .map(|builder| {
                state
                    .movable_nodes()
                    .filter_map(|node| {
                        let (id, _) = movable_position(document, node)?;
                        builder.node_rect(node).map(|rect| (id, (node, rect)))
                    })
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        if state
            .interaction
            .begin_drag(anchor, pointer, zoom, positions)
        {
            state.drag_rects = rects;
        }
    }
    fn finish_canvas_drag(&self, pointer: Point) {
        if self.canvas_state.borrow().drag_rects.is_empty() {
            return;
        }
        let preview = self
            .canvas_state
            .borrow_mut()
            .interaction
            .preview_drag(pointer);
        if let Some(positions) = preview {
            self.preview_canvas_move(&positions);
        }
        let command = self.canvas_state.borrow_mut().interaction.finish_drag();
        if let Some(DomainCommand::MoveEntities { positions }) = command {
            self.commit_canvas_move(positions, true);
        } else {
            let positions = self
                .canvas_state
                .borrow()
                .drag_rects
                .iter()
                .map(|(&id, (_, rect))| (id, rect.min))
                .collect();
            self.preview_canvas_move(&positions);
        }
        self.canvas_state.borrow_mut().drag_rects.clear();
    }
    fn commit_canvas_move(&self, positions: BTreeMap<uuid::Uuid, Point>, has_preview: bool) {
        let result = self
            .session
            .borrow_mut()
            .apply(DomainCommand::MoveEntities {
                positions: positions.clone(),
            });
        match result {
            Ok(_) => {
                if has_preview {
                    self.preview_canvas_move(&positions);
                    self.canvas_state.borrow_mut().revision =
                        Some(self.session.borrow().revision());
                }
                self.rebase_moved_person_editor(&positions);
                self.rebase_moved_event_editor(&positions);
                self.sync_people_window(true);
            }
            Err(error) => {
                if has_preview {
                    self.canvas_state.borrow_mut().revision = None;
                }
                self.record_canvas_move_error(error);
            }
        }
    }
    fn select_canvas_entities(&self, group_only: bool) {
        if self.history_pending() || self.content_pending() || self.people_pending() {
            return;
        }
        self.cancel_canvas_drag();
        let session = self.session.borrow();
        let document = session.document();
        let mut state = self.canvas_state.borrow_mut();
        let (people, events) = if group_only {
            let Some(CanvasTarget::Group(group)) = state.interaction.target() else {
                return;
            };
            if !state.layers.groups {
                return;
            }
            (
                document
                    .visual_group_members
                    .iter()
                    .filter(|member| member.group == group)
                    .map(|member| member.person)
                    .collect(),
                Vec::new(),
            )
        } else {
            let events = if state.layers.events {
                document.events.keys().copied().collect()
            } else {
                Vec::new()
            };
            (document.persons.keys().copied().collect(), events)
        };
        state.interaction.select_many(people, events);
        state.selection_active = true;
        drop(state);
        drop(session);
        self.sync_canvas();
    }
    fn nudge_canvas_entities(&self, dx: i32, dy: i32) {
        if !matches!((dx, dy), (-1 | 1, 0) | (0, -1 | 1))
            || self.history_pending()
            || self.content_pending()
            || self.people_pending()
        {
            return;
        }
        let positions = {
            let state = self.canvas_state.borrow();
            if state.down_pointer.is_some() {
                return;
            }
            let step = if state.interaction.snap {
                state.interaction.grid_size()
            } else {
                1.0
            };
            let session = self.session.borrow();
            state
                .movable_nodes()
                .filter_map(|node| movable_position(session.document(), node))
                .map(|(id, position)| {
                    (
                        id,
                        Point {
                            x: position.x + step * dx as f32,
                            y: position.y + step * dy as f32,
                        },
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        if !positions.is_empty() {
            self.commit_canvas_move(positions, false);
        }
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
        settings.snap = snap;
        drop(settings);
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            let settings = window.global::<crate::presentation::AppSettings>();
            settings.set_grid_size(size);
            settings.set_show_grid(show);
            window.set_canvas_snap(snap);
        }
        self.persist_settings();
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
                if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
                    window.set_timeline_view(false);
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
        let controller = self.clone();
        window.on_canvas_layers_changed(move |parentages, unions, groups, events| {
            controller.cancel_canvas_drag();
            let mut state = controller.canvas_state.borrow_mut();
            state.layers = LayerVisibility {
                parentages,
                unions,
                groups,
                events,
            };
            state.visible = None;
            state.projected = None;
            drop(state);
            controller.sync_canvas();
        });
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
            if controller.history_pending() {
                return;
            }
            use slint::language::{PointerEventButton as Button, PointerEventKind as Kind};
            // Cancellation does not require a meaningful pointer location.
            if event.kind == Kind::Cancel {
                controller.cancel_canvas_drag();
                return;
            }
            let pointer = Point { x, y };
            if !x.is_finite() || !y.is_finite() {
                return;
            }
            match event.kind {
                Kind::Down => {
                    controller.cancel_canvas_drag();
                    let mut state = controller.canvas_state.borrow_mut();
                    state.suppress_click = false;
                    state.down_pointer = Some(pointer);
                    let target = state
                        .visible
                        .as_ref()
                        .and_then(|scene| hit_test(scene, &state.viewport, pointer));
                    if event.button == Button::Middle
                        || (event.button == Button::Left && target.is_none())
                    {
                        state.interaction.begin_pan(pointer);
                    } else if event.button == Button::Left
                        && !event.modifiers.control
                        && let Some(target @ (CanvasTarget::Person(_) | CanvasTarget::Event(_))) =
                            target
                    {
                        state.suppress_click = true;
                        drop(state);
                        controller.begin_canvas_drag(target, pointer);
                    }
                }
                Kind::Move => {
                    let preview = {
                        let mut state = controller.canvas_state.borrow_mut();
                        let state = &mut *state;
                        state.interaction.move_pointer(pointer, &mut state.viewport);
                        state.interaction.preview_drag(pointer)
                    };
                    if let Some(positions) = preview {
                        controller.preview_canvas_move(&positions);
                    }
                }
                Kind::Up => {
                    {
                        let mut state = controller.canvas_state.borrow_mut();
                        if state.down_pointer.take().is_some_and(|down| {
                            (pointer.x - down.x).abs() > 3.0 || (pointer.y - down.y).abs() > 3.0
                        }) {
                            state.suppress_click = false;
                        }
                    }
                    if event.button == Button::Left {
                        controller.finish_canvas_drag(pointer);
                    }
                    controller.canvas_state.borrow_mut().interaction.cancel();
                }
                Kind::Cancel => controller.cancel_canvas_drag(),
                _ => {}
            }
            controller.sync_canvas();
        });
        let controller = self.clone();
        window.on_canvas_clicked(move |x, y, control, count| {
            if count == 2 {
                controller.fit_canvas();
                return;
            }
            if std::mem::take(&mut controller.canvas_state.borrow_mut().suppress_click) {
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
            controller.cancel_canvas_drag();
        });
        let controller = self.clone();
        window.on_canvas_select_all(move || controller.select_canvas_entities(false));
        let controller = self.clone();
        window.on_canvas_select_group(move || controller.select_canvas_entities(true));
        let controller = self.clone();
        window.on_canvas_nudge(move |dx, dy| controller.nudge_canvas_entities(dx, dy));
        let controller = self.clone();
        window.on_canvas_hovered(move |x, y| {
            let target = {
                let state = controller.canvas_state.borrow();
                if state.down_pointer.is_some()
                    || !x.is_finite()
                    || !y.is_finite()
                    || x < 0.0
                    || y < 0.0
                    || x >= state.viewport.size.width
                    || y >= state.viewport.size.height
                {
                    return Default::default();
                }
                state
                    .visible
                    .as_ref()
                    .and_then(|scene| hit_test(scene, &state.viewport, Point { x, y }))
            };
            target
                .map(|target| {
                    tooltip::describe(
                        target,
                        controller.session.borrow().document(),
                        controller.settings.borrow().language,
                    )
                    .into()
                })
                .unwrap_or_default()
        });
        let controller = self.clone();
        window.on_canvas_fit(move || controller.fit_canvas());
        let controller = self.clone();
        window.on_canvas_zoom_selected(move |percent| {
            if !(super::viewport::MIN_ZOOM_PERCENT..=super::viewport::MAX_ZOOM_PERCENT)
                .contains(&percent)
            {
                return;
            }
            let mut viewport = controller.canvas_viewport();
            let center = Point {
                x: viewport.size.width * 0.5,
                y: viewport.size.height * 0.5,
            };
            viewport.zoom_at(center, (percent as f32 / 100.0) / viewport.zoom);
            controller.set_canvas_viewport(viewport);
        });
        let controller = self.clone();
        window.on_canvas_grid_changed(move |show, size, snap| {
            controller.set_canvas_grid(show, size, snap);
        });
        self.sync_canvas();
    }

    pub(in crate::presentation) fn sync_canvas(&self) {
        self.sync_history();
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
            selected.extend_from_slice(state.interaction.selected_events());
        }
        window.set_canvas_group_selection_available(
            state.layers.groups
                && matches!(state.interaction.target(), Some(CanvasTarget::Group(_))),
        );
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
        let empty_person_label = relations.get_unnamed_person().to_string();
        let empty_event_label = window.get_unnamed_event_label().to_string();
        let name_writing_mode = self.settings.borrow().name_writing_mode;
        if state.revision != Some(session.revision())
            || state.empty_person_label != empty_person_label
            || state.empty_event_label != empty_event_label
            || state.name_writing_mode != Some(name_writing_mode)
        {
            state.interaction.cancel();
            state.drag_rects.clear();
            state.index_builds += 1;
            state.revision = Some(session.revision());
            state.empty_person_label = empty_person_label.clone();
            state.empty_event_label = empty_event_label.clone();
            state.name_writing_mode = Some(name_writing_mode);
            state.photos.clear();
            state.visible = None;
            let mut hints = layout_hints(document);
            hints.name_writing_mode = Some(name_writing_mode);
            hints.empty_person_label = empty_person_label;
            hints.empty_event_label = empty_event_label;
            state.builder = match LayoutEngine::compute(document, &hints) {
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
        let bulk_selection = state.interaction.is_bulk_selection();
        let recull = state.selected != selected
            || state.bulk_selection != bulk_selection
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
            let mut scene = builder.build_with_selection(&viewport, &selected, !bulk_selection);
            state.layers.apply(&mut scene);
            if let Some(CanvasTarget::Participation { event, person }) = state.interaction.target()
            {
                for edge in &mut scene.edges {
                    edge.selected |= matches!(edge.kind, EdgeKind::EventParticipation { event: e, person: p, .. } if event == e && person == p);
                }
            }
            state.visible = Some(scene);
            state.selected = selected;
            state.bulk_selection = bulk_selection;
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
