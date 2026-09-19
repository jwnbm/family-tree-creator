use crate::domain::date::HistoricalDate;
use crate::domain::geometry::Point;
use crate::domain::{EventId, PersonId, RgbColor};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub id: EventId,
    pub name: String,
    pub occurred: Option<HistoricalDate>,
    #[serde(default)]
    pub legacy_date_raw: Option<String>,
    pub description: String,
    pub position: Point,
    pub color: RgbColor,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EventDraft {
    pub name: String,
    pub occurred: Option<HistoricalDate>,
    #[serde(default)]
    pub legacy_date_raw: Option<String>,
    pub description: String,
    pub position: Point,
    pub color: RgbColor,
}

impl EventDraft {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            occurred: None,
            legacy_date_raw: None,
            description: String::new(),
            position: Point::default(),
            color: RgbColor {
                red: 255,
                green: 255,
                blue: 200,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EventLineDirection {
    Line,
    ArrowToPerson,
    ArrowToEvent,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct EventParticipationKey {
    pub event: EventId,
    pub person: PersonId,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EventParticipation {
    pub event: EventId,
    pub person: PersonId,
    pub direction: EventLineDirection,
    pub note: String,
}

impl EventParticipation {
    pub fn key(&self) -> EventParticipationKey {
        EventParticipationKey {
            event: self.event,
            person: self.person,
        }
    }
}
