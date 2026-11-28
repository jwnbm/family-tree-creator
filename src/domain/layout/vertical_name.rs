//! Vertical name cells in world coordinates, shared by sizing and painting.
use super::{LayoutHints, node_geometry::rect_at};
use crate::domain::{LegacyDisplayMode, Person};
use unicode_segmentation::UnicodeSegmentation;

const MAX_ROWS: usize = 12;
const MAX_COLUMNS: usize = 2;
const PADDING: f32 = 4.0;
const MIN_NODE_HEIGHT: f32 = 110.0;
const MIN_DATE_WIDTH: f32 = 82.0;
const PHOTO_WIDTH: f32 = 70.0;
const PHOTO_HEIGHT: f32 = 75.0;
const PHOTO_GAP: f32 = 5.0;
const DATE_HEIGHT: f32 = 18.0;
const MAX_PHOTO_SIDE: f32 = 250.0;

#[derive(Debug, Clone, PartialEq)]
pub struct VerticalNameCell {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerticalNameLayout {
    pub cells: Vec<VerticalNameCell>,
    pub width: f32,
    pub height: f32,
}

pub const NAME_CELL_SIZE: f32 = 13.0;

#[derive(Debug, Clone, PartialEq)]
pub struct VerticalPersonGeometry {
    pub name: VerticalNameLayout,
    pub name_rect: crate::domain::geometry::Rect,
    pub photo_rect: Option<crate::domain::geometry::Rect>,
    pub date_rect: Option<crate::domain::geometry::Rect>,
    pub width: f32,
    pub height: f32,
}

pub fn vertical_person_geometry(person: &Person, hints: &LayoutHints) -> VerticalPersonGeometry {
    let label = if person.name.is_empty() {
        &hints.empty_person_label
    } else {
        &person.name
    };
    let name = vertical_name_layout(label);
    let photo_size = (person.legacy_display_mode == LegacyDisplayMode::NameAndPhoto).then(|| {
        let (width, height) = hints
            .photo_dimensions
            .get(&person.id)
            .map(|&(width, height)| (f64::from(width.max(1)), f64::from(height.max(1))))
            .unwrap_or((f64::from(PHOTO_WIDTH), f64::from(PHOTO_HEIGHT)));
        let fit = (f64::from(PHOTO_WIDTH) / width)
            .min(f64::from(PHOTO_HEIGHT) / height)
            .min(1.0);
        let side = width.max(height);
        let scale = (fit * f64::from(person.legacy_photo_scale))
            .max(1.0 / side)
            .min(f64::from(MAX_PHOTO_SIDE) / side);
        ((width * scale) as f32, (height * scale) as f32)
    });
    let has_date = [
        (person.birth, &person.legacy_birth_date_raw),
        (person.death, &person.legacy_death_date_raw),
    ]
    .iter()
    .any(|(date, raw)| {
        date.map_or_else(
            || raw.as_ref().is_some_and(|text| !text.is_empty()),
            |date| date.start.is_some(),
        )
    });
    let photo_slot_width = photo_size.map_or(0.0, |(width, _)| width.max(PHOTO_WIDTH));
    let photo_space = photo_size.map_or(0.0, |_| PADDING + photo_slot_width + PHOTO_GAP);
    let content_width = name.width + photo_space;
    let date_height = if has_date { DATE_HEIGHT } else { 0.0 };
    let content_height = name
        .height
        .max(photo_size.map_or(0.0, |(_, height)| height))
        .max(MIN_NODE_HEIGHT - 2.0 * PADDING - date_height);
    let width = if has_date {
        content_width.max(MIN_DATE_WIDTH)
    } else {
        content_width
    };
    let height = content_height + 2.0 * PADDING + date_height;
    let left = (width - content_width) / 2.0;
    let name_rect = rect_at(
        crate::domain::geometry::Point {
            x: left + photo_space,
            y: PADDING + (content_height - name.height) / 2.0,
        },
        name.width,
        name.height,
    );
    let photo_rect = photo_size.map(|(w, h)| {
        rect_at(
            crate::domain::geometry::Point {
                x: left + PADDING + (photo_slot_width - w) / 2.0,
                y: PADDING + (content_height - h) / 2.0,
            },
            w,
            h,
        )
    });
    let date_rect = has_date.then(|| {
        rect_at(
            crate::domain::geometry::Point {
                x: PADDING,
                y: PADDING + content_height,
            },
            width - 2.0 * PADDING,
            DATE_HEIGHT,
        )
    });
    VerticalPersonGeometry {
        name,
        name_rect,
        photo_rect,
        date_rect,
        width,
        height,
    }
}

pub fn vertical_name_layout(name: &str) -> VerticalNameLayout {
    // Collect at most one extra cell: unusually long source names remain cheap to paint.
    let mut graphemes: Vec<_> = name
        .graphemes(true)
        .take(MAX_ROWS * MAX_COLUMNS + 1)
        .collect();
    let truncated = graphemes.len() > MAX_ROWS * MAX_COLUMNS;
    if truncated {
        graphemes.truncate(MAX_ROWS * MAX_COLUMNS);
        graphemes[MAX_ROWS * MAX_COLUMNS - 1] = "…";
    }
    let columns = graphemes.len().div_ceil(MAX_ROWS).max(1);
    let rows = graphemes.len().clamp(4, MAX_ROWS);
    let width = columns as f32 * NAME_CELL_SIZE + 2.0 * PADDING;
    let height = rows as f32 * NAME_CELL_SIZE + 2.0 * PADDING;
    let top = PADDING
        + (rows.saturating_sub(graphemes.len().min(MAX_ROWS))) as f32 * NAME_CELL_SIZE / 2.0;
    let cells = graphemes
        .iter()
        .enumerate()
        .map(|(index, &text)| {
            let x = PADDING + (columns - 1 - index / MAX_ROWS) as f32 * NAME_CELL_SIZE;
            let y = top + (index % MAX_ROWS) as f32 * NAME_CELL_SIZE;
            let rotation = if matches!(
                text,
                "ー" | "ｰ"
                    | "-"
                    | "－"
                    | "―"
                    | "–"
                    | "—"
                    | "…"
                    | "‥"
                    | "("
                    | ")"
                    | "（"
                    | "）"
                    | "["
                    | "]"
                    | "［"
                    | "］"
                    | "{"
                    | "}"
                    | "｛"
                    | "｝"
                    | "「"
                    | "」"
                    | "『"
                    | "』"
                    | "【"
                    | "】"
                    | "〈"
                    | "〉"
                    | "《"
                    | "》"
                    | "〔"
                    | "〕"
                    | "｢"
                    | "｣"
            ) {
                90.0
            } else {
                0.0
            };
            let (dx, dy) = if matches!(text, "、" | "。" | "､" | "｡" | "," | ".") {
                (3.0, -3.0)
            } else {
                (0.0, 0.0)
            };
            VerticalNameCell {
                text: if text.chars().any(char::is_control) {
                    " ".into()
                } else {
                    text.into()
                },
                x: x + dx,
                y: y + dy,
                rotation,
            }
        })
        .collect();
    VerticalNameLayout {
        cells,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn japanese_name_reads_down_then_into_the_column_on_the_left() {
        let layout = vertical_name_layout("一二三四五六七八九十甲乙丙");
        assert_eq!(layout.cells.len(), 13);
        assert_eq!(layout.cells[0].text, "一");
        assert_eq!(layout.cells[11].text, "乙");
        assert_eq!(layout.cells[12].text, "丙");
        assert!(layout.cells[0].x > layout.cells[12].x);
        assert_eq!(layout.cells[0].y, layout.cells[12].y);
        assert!(layout.cells[11].y > layout.cells[0].y);
    }

    #[test]
    fn combining_marks_emoji_and_variation_selectors_stay_with_their_base() {
        let layout = vertical_name_layout("か\u{3099}葛\u{e0100}👨‍👩‍👧‍👦A1");
        let text: Vec<_> = layout.cells.iter().map(|cell| cell.text.as_str()).collect();
        assert_eq!(text, ["か\u{3099}", "葛\u{e0100}", "👨‍👩‍👧‍👦", "A", "1"]);
        assert!(layout.cells.iter().all(|cell| cell.rotation == 0.0));
    }

    #[test]
    fn vertical_punctuation_and_prolonged_sound_marks_have_the_correct_orientation() {
        let layout = vertical_name_layout("（ジョー）、。");
        assert_eq!(layout.cells[0].rotation, 90.0);
        assert_eq!(layout.cells[3].rotation, 90.0);
        assert_eq!(layout.cells[4].rotation, 90.0);
        assert!(
            layout.cells[5].x > layout.cells[1].x,
            "comma sits on the right"
        );
        assert!(
            layout.cells[5].y < layout.cells[2].y + 3.0 * NAME_CELL_SIZE,
            "comma sits toward the top"
        );
    }

    #[test]
    fn very_long_names_are_bounded_and_ellipsized_without_editing_the_source() {
        let name = "山".repeat(1000);
        let layout = vertical_name_layout(&name);
        assert_eq!(layout.cells.len(), 24);
        assert_eq!(layout.cells.last().unwrap().text, "…");
        assert_eq!(name.len(), 3000);
        assert!(layout.cells.iter().all(|cell| cell.x >= 0.0
            && cell.y >= 0.0
            && cell.x + NAME_CELL_SIZE <= layout.width
            && cell.y + NAME_CELL_SIZE <= layout.height));
    }

    #[test]
    fn empty_name_still_has_a_usable_text_region() {
        let layout = vertical_name_layout("");
        assert!(layout.width >= NAME_CELL_SIZE);
        assert!(layout.height >= 4.0 * NAME_CELL_SIZE);
    }

    #[test]
    fn halfwidth_punctuation_and_fullwidth_hyphen_follow_vertical_orientation() {
        let layout = vertical_name_layout("A-－B,.");
        assert_eq!(layout.cells[1].rotation, 90.0);
        assert_eq!(layout.cells[2].rotation, 90.0);
        assert_eq!(layout.cells[0].rotation, 0.0);
        assert_eq!(layout.cells[3].rotation, 0.0);
        assert!(layout.cells[4].x > layout.cells[3].x);
        assert!(layout.cells[5].x > layout.cells[3].x);
    }

    #[test]
    fn photo_and_date_regions_do_not_overlap_vertical_names() {
        use crate::domain::{
            DomainCommand, LegacyDisplayMode, PersonDraft, TreeDocument, WritingMode,
            date::{DateValue, HistoricalDate},
        };
        let mut document = TreeDocument::default();
        let mut draft = PersonDraft::named("山田太郎");
        draft.writing_mode = WritingMode::Vertical;
        draft.legacy_display_mode = LegacyDisplayMode::NameAndPhoto;
        draft.birth = Some(HistoricalDate::exact(DateValue::year(1900)));
        let id = document
            .apply(DomainCommand::AddPerson(draft))
            .unwrap()
            .created[0];
        let mut hints = super::super::LayoutHints::default();
        hints.photo_dimensions.insert(id, (600, 400));
        let geometry = vertical_person_geometry(&document.persons[&id], &hints);
        let photo = geometry.photo_rect.unwrap();
        let dates = geometry.date_rect.unwrap();
        assert!(photo.max.x < geometry.name_rect.min.x);
        assert!(photo.max.y <= dates.min.y);
        assert!(geometry.name_rect.max.y <= dates.min.y);
        assert!(dates.max.x <= geometry.width && dates.max.y <= geometry.height);
        assert_eq!(geometry.width, 100.0);
        assert_eq!(geometry.height, 110.0);
        assert_eq!(photo.max.x - photo.min.x, 70.0);
        assert!(((photo.max.x - photo.min.x) / (photo.max.y - photo.min.y) - 1.5).abs() < 0.00001);

        let mut enlarged = document.persons[&id].clone();
        enlarged.legacy_photo_scale = 2.0;
        let enlarged = vertical_person_geometry(&enlarged, &hints);
        let photo = enlarged.photo_rect.unwrap();
        assert_eq!(photo.max.x - photo.min.x, 140.0);
        assert!(((photo.max.x - photo.min.x) / (photo.max.y - photo.min.y) - 1.5).abs() < 0.00001);
    }
}
