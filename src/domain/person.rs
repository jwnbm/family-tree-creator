use crate::domain::date::HistoricalDate;
use crate::domain::geometry::Point;
use crate::domain::{MediaId, PersonId};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Gender {
    Male,
    Female,
    NonBinary,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LegacyDisplayMode {
    #[default]
    NameOnly,
    NameAndPhoto,
}

/// The writing direction of the name, independent of photos and UI language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WritingMode {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub name: String,
    pub gender: Gender,
    pub birth: Option<HistoricalDate>,
    pub death: Option<HistoricalDate>,
    #[serde(default)]
    pub deceased: bool,
    /// Explicit evidence of being alive in this signed year; absence means unknown.
    #[serde(default)]
    pub alive_confirmed_year: Option<i32>,
    pub memo: String,
    pub position: Point,
    pub photo_id: Option<MediaId>,
    #[serde(default)]
    pub writing_mode: WritingMode,
    #[serde(default)]
    pub legacy_display_mode: LegacyDisplayMode,
    #[serde(default = "default_photo_scale")]
    pub legacy_photo_scale: f32,
    #[serde(default = "default_parent_edge_bend_percent")]
    pub legacy_parent_edge_bend_percent: f32,
    #[serde(default)]
    pub legacy_birth_date_raw: Option<String>,
    #[serde(default)]
    pub legacy_death_date_raw: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PersonDraft {
    pub name: String,
    pub gender: Gender,
    pub birth: Option<HistoricalDate>,
    pub death: Option<HistoricalDate>,
    #[serde(default)]
    pub deceased: bool,
    /// Optional confirmed-alive year, independent of a missing death date.
    #[serde(default)]
    pub alive_confirmed_year: Option<i32>,
    pub memo: String,
    pub position: Point,
    pub photo_id: Option<MediaId>,
    #[serde(default)]
    pub writing_mode: WritingMode,
    #[serde(default)]
    pub legacy_display_mode: LegacyDisplayMode,
    #[serde(default = "default_photo_scale")]
    pub legacy_photo_scale: f32,
    #[serde(default = "default_parent_edge_bend_percent")]
    pub legacy_parent_edge_bend_percent: f32,
    #[serde(default)]
    pub legacy_birth_date_raw: Option<String>,
    #[serde(default)]
    pub legacy_death_date_raw: Option<String>,
}
fn default_photo_scale() -> f32 {
    1.0
}
fn default_parent_edge_bend_percent() -> f32 {
    50.0
}

impl PersonDraft {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            gender: Gender::Unknown,
            birth: None,
            death: None,
            deceased: false,
            alive_confirmed_year: None,
            memo: String::new(),
            position: Point::default(),
            photo_id: None,
            writing_mode: WritingMode::Horizontal,
            legacy_display_mode: LegacyDisplayMode::NameOnly,
            legacy_photo_scale: 1.0,
            legacy_parent_edge_bend_percent: 50.0,
            legacy_birth_date_raw: None,
            legacy_death_date_raw: None,
        }
    }
}
