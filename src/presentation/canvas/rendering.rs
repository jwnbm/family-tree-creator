//! Converts the culled world scene to the concrete Slint repeater rows.
use std::{collections::BTreeMap, io::Cursor};

use super::{
    SceneDetail, Viewport, VisibleScene,
    view_model::{
        PhotoSource, caption_geometry, edge_label_rect, edge_paths, screen_rect, world_to_screen,
    },
};
use crate::domain::{
    Gender, ParentageKind, RgbColor, TreeDocument, UnionKind,
    date::{DateQualifier, HistoricalDate},
    geometry::Size,
    layout::{EdgeKind, LayoutHints, NodeId},
};
use crate::presentation::{
    CanvasCaption, CanvasEdge, CanvasEvent, CanvasGroup, CanvasNameCell, CanvasPerson, CanvasRegion,
};

impl From<super::view_model::CaptionGeometry> for CanvasCaption {
    fn from(geometry: super::view_model::CaptionGeometry) -> Self {
        Self {
            scale: geometry.scale,
            name_y: geometry.name_y,
            name_h: geometry.name_height,
            date_y: geometry.date_y,
            date_h: geometry.date_height,
        }
    }
}

#[derive(Default)]
pub(super) struct PhotoCache(BTreeMap<uuid::Uuid, (PhotoSource, slint::Image)>);

impl PhotoCache {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    fn person_photo(
        &mut self,
        person: &crate::domain::Person,
        document: &TreeDocument,
        detail: SceneDetail,
    ) -> (PhotoSource, slint::Image) {
        if detail != SceneDetail::Near
            || person.legacy_display_mode == crate::domain::LegacyDisplayMode::NameOnly
        {
            return (PhotoSource::Hidden, slint::Image::default());
        }
        self.0
            .entry(person.id)
            .or_insert_with(|| {
                if let Some(id) = person.photo_id
                    && let Some(media) = document.media.get(&id)
                    && let Ok(image) = image::load_from_memory(&media.bytes)
                {
                    let rgba = image.into_rgba8();
                    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                        rgba.as_raw(),
                        rgba.width(),
                        rgba.height(),
                    );
                    return (PhotoSource::Embedded(id), slint::Image::from_rgba8(buffer));
                }
                (
                    PhotoSource::Placeholder(person.gender),
                    slint::Image::default(),
                )
            })
            .clone()
    }
}

/// Read image dimensions without decoding offscreen photos into pixel buffers.
pub(super) fn layout_hints(document: &TreeDocument) -> LayoutHints {
    let mut hints = LayoutHints::default();
    for person in document.persons.values() {
        if let Some(media) = person.photo_id.and_then(|id| document.media.get(&id))
            && let Ok(reader) =
                image::ImageReader::new(Cursor::new(media.bytes.as_ref())).with_guessed_format()
            && let Ok(dimensions) = reader.into_dimensions()
        {
            hints.photo_dimensions.insert(person.id, dimensions);
        }
    }
    hints
}

pub(super) struct RenderedScene {
    pub people: Vec<CanvasPerson>,
    pub events: Vec<CanvasEvent>,
    pub edges: Vec<CanvasEdge>,
    pub groups: Vec<CanvasGroup>,
}

fn detail(detail: SceneDetail) -> i32 {
    match detail {
        SceneDetail::Distant => 0,
        SceneDetail::Medium => 1,
        SceneDetail::Near => 2,
    }
}

fn color(color: RgbColor) -> slint::Color {
    slint::Color::from_rgb_u8(color.red, color.green, color.blue)
}

fn date(date: Option<HistoricalDate>, legacy: &Option<String>) -> String {
    let Some(date) = date else {
        return legacy.clone().unwrap_or_default();
    };
    let Some(start) = date.start else {
        return String::new();
    };
    let value = |value: crate::domain::date::DateValue| {
        let mut text = value.year.to_string();
        if let Some(month) = value.month {
            text.push_str(&format!("-{month:02}"));
        }
        if let Some(day) = value.day {
            text.push_str(&format!("-{day:02}"));
        }
        text
    };
    let prefix = match date.qualifier {
        DateQualifier::About => "~",
        DateQualifier::Before => "<",
        DateQualifier::After => ">",
        _ => "",
    };
    let mut text = format!("{prefix}{}", value(start));
    if let Some(end) = date.end {
        text.push_str(&format!(" – {}", value(end)));
    }
    text
}

pub(super) fn render(
    scene: &VisibleScene,
    viewport: &Viewport,
    document: &TreeDocument,
    photos: &mut PhotoCache,
) -> RenderedScene {
    let node_rects: BTreeMap<_, _> = scene
        .nodes
        .iter()
        .map(|node| (NodeId::Person(node.id), screen_rect(node.rect, viewport)))
        .chain(
            scene
                .events
                .iter()
                .map(|node| (NodeId::Event(node.id), screen_rect(node.rect, viewport))),
        )
        .collect();
    RenderedScene {
        people: scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = document.persons.get(&node.id)?;
                let rect = screen_rect(node.rect, viewport);
                let (source, photo) = photos.person_photo(person, document, node.detail);
                let gender = match person.gender {
                    Gender::Male => 0,
                    Gender::Female => 1,
                    _ => 2,
                };
                let birth = date(person.birth, &person.legacy_birth_date_raw);
                let death = date(person.death, &person.legacy_death_date_raw);
                let dates = if node.detail == SceneDetail::Distant {
                    String::new()
                } else if death.is_empty() {
                    birth
                } else {
                    format!("{birth} – {death}")
                };
                let region = |rect: Option<crate::domain::geometry::Rect>| {
                    rect.map_or_else(CanvasRegion::default, |rect| CanvasRegion {
                        x: rect.min.x * viewport.zoom,
                        y: rect.min.y * viewport.zoom,
                        w: (rect.max.x - rect.min.x) * viewport.zoom,
                        h: (rect.max.y - rect.min.y) * viewport.zoom,
                    })
                };
                Some(CanvasPerson {
                    vertical: node.vertical.is_some(),
                    name_cells: node
                        .vertical
                        .as_ref()
                        .map_or_else(Default::default, |geometry| {
                            slint::ModelRc::new(slint::VecModel::from(
                                geometry
                                    .name
                                    .cells
                                    .iter()
                                    .map(|cell| CanvasNameCell {
                                        text: cell.text.clone().into(),
                                        x: (geometry.name_rect.min.x + cell.x) * viewport.zoom,
                                        y: (geometry.name_rect.min.y + cell.y) * viewport.zoom,
                                        size: crate::domain::layout::vertical_name::NAME_CELL_SIZE
                                            * viewport.zoom,
                                        rotation: cell.rotation,
                                    })
                                    .collect::<Vec<_>>(),
                            ))
                        }),
                    photo_rect: region(
                        node.vertical
                            .as_ref()
                            .and_then(|geometry| geometry.photo_rect),
                    ),
                    date_rect: region(
                        node.vertical
                            .as_ref()
                            .and_then(|geometry| geometry.date_rect),
                    ),
                    id: node.id.to_string().into(),
                    x: rect.min.x,
                    y: rect.min.y,
                    w: rect.max.x - rect.min.x,
                    h: rect.max.y - rect.min.y,
                    name: person.name.clone().into(),
                    caption: caption_geometry(
                        rect.max.y - rect.min.y,
                        viewport.zoom,
                        30.0,
                        13.0,
                        source != PhotoSource::Hidden,
                        !dates.is_empty(),
                    )
                    .into(),
                    dates: dates.into(),
                    detail: detail(node.detail),
                    selected: node.selected,
                    photo,
                    show_photo: source != PhotoSource::Hidden,
                    has_photo: matches!(source, PhotoSource::Embedded(_)),
                    placeholder: gender,
                })
            })
            .collect(),
        events: scene
            .events
            .iter()
            .filter_map(|node| {
                let event = document.events.get(&node.id)?;
                let rect = screen_rect(node.rect, viewport);
                let date = if node.detail == SceneDetail::Distant {
                    String::new()
                } else {
                    date(event.occurred, &event.legacy_date_raw)
                };
                Some(CanvasEvent {
                    id: node.id.to_string().into(),
                    x: rect.min.x,
                    y: rect.min.y,
                    w: rect.max.x - rect.min.x,
                    h: rect.max.y - rect.min.y,
                    name: event.name.clone().into(),
                    caption: caption_geometry(
                        rect.max.y - rect.min.y,
                        viewport.zoom,
                        29.0,
                        12.0,
                        false,
                        !date.is_empty(),
                    )
                    .into(),
                    date: date.into(),
                    detail: detail(node.detail),
                    selected: node.selected,
                    tint: color(event.color),
                })
            })
            .collect(),
        groups: scene
            .groups
            .iter()
            .filter_map(|group| {
                let record = document.visual_groups.get(&group.id)?;
                let rect = screen_rect(group.rect, viewport);
                let label = screen_rect(group.label_rect, viewport);
                Some(CanvasGroup {
                    id: group.id.to_string().into(),
                    x: rect.min.x,
                    y: rect.min.y,
                    w: rect.max.x - rect.min.x,
                    h: rect.max.y - rect.min.y,
                    label_x: label.min.x,
                    label_y: label.min.y,
                    label_w: label.max.x - label.min.x,
                    label_h: label.max.y - label.min.y,
                    name: record.name.clone().into(),
                    detail: detail(group.detail),
                    selected: group.selected,
                    tint: color(record.color.unwrap_or(RgbColor {
                        red: 90,
                        green: 130,
                        blue: 180,
                    })),
                })
            })
            .collect(),
        edges: scene
            .edges
            .iter()
            .filter_map(|edge| {
                let paths = edge_paths(edge, viewport);
                let bounds = paths.bounds()?;
                let (kind, label_kind, label) = match &edge.kind {
                    EdgeKind::Parentage { kind, .. } => {
                        let (label_kind, label) = match kind {
                            ParentageKind::Biological => (0, ""),
                            ParentageKind::Adoptive => (1, ""),
                            ParentageKind::Foster => (2, ""),
                            ParentageKind::Step => (3, ""),
                            ParentageKind::Guardian => (4, ""),
                            ParentageKind::Unknown => (5, ""),
                            ParentageKind::Custom(label) => (6, label.as_str()),
                        };
                        (0, label_kind, label)
                    }
                    EdgeKind::Union { kind, .. } => match kind {
                        UnionKind::Marriage => (1, 0, ""),
                        UnionKind::Partnership => (1, 1, ""),
                        UnionKind::Custom(label) => (1, 2, label.as_str()),
                    },
                    EdgeKind::EventParticipation { event, person, .. } => (
                        2,
                        0,
                        document
                            .event_participations
                            .get(&crate::domain::EventParticipationKey {
                                event: *event,
                                person: *person,
                            })
                            .map(|p| p.note.as_str())
                            .unwrap_or(""),
                    ),
                };
                let endpoints = match edge.kind {
                    EdgeKind::Parentage { parent, child, .. } => {
                        [NodeId::Person(parent), NodeId::Person(child)]
                    }
                    EdgeKind::Union { first, second, .. } => {
                        [NodeId::Person(first), NodeId::Person(second)]
                    }
                    EdgeKind::EventParticipation { event, person, .. } => {
                        [NodeId::Event(event), NodeId::Person(person)]
                    }
                };
                let endpoints: Vec<_> = endpoints
                    .iter()
                    .filter_map(|id| node_rects.get(id).copied())
                    .collect();
                let label_size = Size {
                    width: if kind == 2 {
                        (label.chars().count() as f32 * 7.0 + 8.0).clamp(24.0, 240.0)
                    } else {
                        160.0
                    },
                    height: 16.0,
                };
                let points: Vec<_> = edge
                    .points
                    .iter()
                    .copied()
                    .map(|point| world_to_screen(point, viewport))
                    .collect();
                let label_rect =
                    if edge.detail == SceneDetail::Near && (kind != 2 || !label.is_empty()) {
                        edge_label_rect(&points, label_size, &endpoints)
                    } else {
                        None
                    };
                let label_bounds = label_rect.unwrap_or_default();
                Some(CanvasEdge {
                    x: bounds.min.x,
                    y: bounds.min.y,
                    w: bounds.max.x - bounds.min.x,
                    h: bounds.max.y - bounds.min.y,
                    commands: paths.commands(bounds.min).into(),
                    kind,
                    label_kind,
                    label: label.into(),
                    label_x: label_bounds.min.x,
                    label_y: label_bounds.min.y,
                    label_w: label_size.width,
                    label_h: label_size.height,
                    label_visible: label_rect.is_some(),
                    detail: detail(edge.detail),
                    selected: edge.selected,
                })
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    #[test]
    fn vertical_scene_publishes_scaled_name_cells_and_separate_photo_and_date_regions() {
        use crate::domain::{
            DomainCommand, LegacyDisplayMode, PersonDraft, WritingMode, geometry::Point,
            layout::LayoutEngine,
        };
        let mut document = TreeDocument::default();
        let mut draft = PersonDraft::named("山田太郎");
        draft.writing_mode = WritingMode::Vertical;
        draft.legacy_display_mode = LegacyDisplayMode::NameAndPhoto;
        draft.birth = Some(HistoricalDate::exact(crate::domain::date::DateValue::year(
            1900,
        )));
        let id = document
            .apply(DomainCommand::AddPerson(draft))
            .unwrap()
            .created[0];
        let snapshot = LayoutEngine::compute(&document, &LayoutHints::default()).unwrap();
        let viewport = Viewport {
            zoom: 2.0,
            pan: Point { x: 10.0, y: 20.0 },
            size: Size {
                width: 800.0,
                height: 600.0,
            },
        };
        let builder = super::super::SceneBuilder::new(&snapshot);
        let scene = builder.build(&viewport, &[]);
        let rendered = render(&scene, &viewport, &document, &mut PhotoCache::default());
        let person = &rendered.people[0];
        assert!(person.vertical);
        assert_eq!(person.name_cells.row_count(), 4);
        let first = person.name_cells.row_data(0).unwrap();
        assert_eq!(first.text, "山");
        assert_eq!(first.size, 36.0);
        assert!(person.photo_rect.x + person.photo_rect.w < first.x);
        assert!(first.y + first.size <= person.date_rect.y);
        assert_eq!(person.dates, "1900");
        assert_eq!((person.x, person.y), (10.0, 20.0));
        assert_eq!(
            person.w,
            2.0 * (snapshot.persons[&id].rect.max.x - snapshot.persons[&id].rect.min.x)
        );
    }
    use std::{hint::black_box, time::Instant};

    #[test]
    #[ignore = "release-only cold-photo measurement"]
    fn performance_photo_cold_cache() {
        if cfg!(debug_assertions) {
            panic!("run the cold-photo performance measurement with --release");
        }
        let mut document = TreeDocument::default();
        let person_id = document
            .apply(crate::domain::DomainCommand::AddPerson(
                crate::domain::PersonDraft::named("Photo"),
            ))
            .unwrap()
            .created[0];
        let mut encoded = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(512, 512, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, ((x * y) % 256) as u8, 255])
        }))
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
        let media_id = uuid::Uuid::from_u128(1);
        document.media.insert(
            media_id,
            crate::domain::Media {
                id: media_id,
                filename: "fixture.png".into(),
                mime_type: "image/png".into(),
                bytes: encoded.into_inner().into(),
            },
        );
        let person = document.persons.get_mut(&person_id).unwrap();
        person.photo_id = Some(media_id);
        person.legacy_display_mode = crate::domain::LegacyDisplayMode::NameAndPhoto;
        let person = &document.persons[&person_id];
        let mut samples = Vec::with_capacity(120);
        for _ in 0..120 {
            let mut cache = PhotoCache::default();
            let start = Instant::now();
            let (source, image) =
                black_box(cache.person_photo(person, &document, SceneDetail::Near));
            samples.push(start.elapsed());
            assert_eq!(source, PhotoSource::Embedded(media_id));
            assert_eq!((image.size().width, image.size().height), (512, 512));
        }
        samples.sort_unstable();
        println!(
            "cold photo512x512 n=120 min={:.3}ms median={:.3}ms p95={:.3}ms",
            samples[0].as_secs_f64() * 1000.0,
            samples[60].as_secs_f64() * 1000.0,
            samples[113].as_secs_f64() * 1000.0
        );
        let mut cache = PhotoCache::default();
        cache.person_photo(person, &document, SceneDetail::Near);
        let start = Instant::now();
        for _ in 0..10000 {
            black_box(cache.person_photo(person, &document, SceneDetail::Near));
        }
        println!(
            "cached photo10000 total={:.3}ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
}
