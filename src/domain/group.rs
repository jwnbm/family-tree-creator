use crate::domain::{PersonId, VisualGroupId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RgbColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VisualGroup {
    pub id: VisualGroupId,
    pub name: String,
    pub color: Option<RgbColor>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VisualGroupDraft {
    pub name: String,
    pub color: Option<RgbColor>,
}

impl VisualGroupDraft {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            color: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct VisualGroupMember {
    pub group: VisualGroupId,
    pub person: PersonId,
}
