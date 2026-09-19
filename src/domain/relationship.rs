use crate::domain::date::HistoricalDate;
use crate::domain::{ParentageId, PersonId, UnionId};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum ParentageKind {
    Biological,
    Adoptive,
    Foster,
    Step,
    Guardian,
    Unknown,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Parentage {
    pub id: ParentageId,
    pub parent: PersonId,
    pub child: PersonId,
    pub kind: ParentageKind,
    pub valid_from: Option<HistoricalDate>,
    pub valid_to: Option<HistoricalDate>,
    pub note: String,
    pub union: Option<UnionId>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParentageDraft {
    pub kind: ParentageKind,
    pub valid_from: Option<HistoricalDate>,
    pub valid_to: Option<HistoricalDate>,
    pub note: String,
    pub union: Option<UnionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct UnionParticipant {
    pub union: UnionId,
    pub person: PersonId,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnionKind {
    Marriage,
    Partnership,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Union {
    pub id: UnionId,
    pub kind: UnionKind,
    pub started: Option<HistoricalDate>,
    pub ended: Option<HistoricalDate>,
    pub ended_reason: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnionDraft {
    pub kind: UnionKind,
    pub started: Option<HistoricalDate>,
    pub ended: Option<HistoricalDate>,
    pub ended_reason: String,
    pub note: String,
}

impl UnionDraft {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            kind: UnionKind::Custom(name.into()),
            started: None,
            ended: None,
            ended_reason: String::new(),
            note: String::new(),
        }
    }
}
