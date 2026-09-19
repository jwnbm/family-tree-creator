use std::cmp::Ordering;

use crate::domain::date::HistoricalDate;
use crate::domain::geometry::Point;
use crate::domain::{EventId, PersonId, RgbColor};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub id: EventId,
    pub name: String,
    pub occurred: Option<HistoricalDate>,
    pub description: String,
    pub position: Point,
    pub color: RgbColor,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EventDraft {
    pub name: String,
    pub occurred: Option<HistoricalDate>,
    pub description: String,
    pub position: Point,
    pub color: RgbColor,
}

impl EventDraft {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            occurred: None,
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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EventParticipation {
    pub event: EventId,
    pub person: PersonId,
    pub direction: EventLineDirection,
    pub note: String,
}

impl EventParticipation {
    fn key(&self) -> (EventId, PersonId) {
        (self.event, self.person)
    }
}

impl PartialEq for EventParticipation {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for EventParticipation {}

impl PartialOrd for EventParticipation {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EventParticipation {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}
