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

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub name: String,
    pub gender: Gender,
    pub birth: Option<HistoricalDate>,
    pub death: Option<HistoricalDate>,
    #[serde(default)]
    pub deceased: bool,
    pub memo: String,
    pub position: Point,
    pub photo_id: Option<MediaId>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PersonDraft {
    pub name: String,
    pub gender: Gender,
    pub birth: Option<HistoricalDate>,
    pub death: Option<HistoricalDate>,
    #[serde(default)]
    pub deceased: bool,
    pub memo: String,
    pub position: Point,
    pub photo_id: Option<MediaId>,
}

impl PersonDraft {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            gender: Gender::Unknown,
            birth: None,
            death: None,
            deceased: false,
            memo: String::new(),
            position: Point::default(),
            photo_id: None,
        }
    }
}
