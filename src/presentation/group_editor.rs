use super::{ContentError, ContentErrorCode as Code};
use crate::domain::{RgbColor, VisualGroup, VisualGroupDraft, VisualGroupId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbEditorVm {
    pub red: String,
    pub green: String,
    pub blue: String,
}
impl RgbEditorVm {
    pub fn from_rgb(rgb: RgbColor) -> Self {
        Self {
            red: rgb.red.to_string(),
            green: rgb.green.to_string(),
            blue: rgb.blue.to_string(),
        }
    }
    pub fn to_rgb(&self) -> Result<RgbColor, ContentError> {
        let parse = |v: &str| {
            v.trim().parse::<u8>().map_err(|_| {
                ContentError::new(
                    Code::InvalidColor,
                    "RGB component must be an integer in 0..255",
                )
            })
        };
        Ok(RgbColor {
            red: parse(&self.red)?,
            green: parse(&self.green)?,
            blue: parse(&self.blue)?,
        })
    }
    pub fn color(&self) -> Result<slint::Color, ContentError> {
        let c = self.to_rgb()?;
        Ok(slint::Color::from_rgb_u8(c.red, c.green, c.blue))
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupEditorVm {
    pub id: Option<VisualGroupId>,
    pub name: String,
    pub has_color: bool,
    pub rgb: RgbEditorVm,
    original: VisualGroupDraft,
}
impl GroupEditorVm {
    pub fn new_group() -> Self {
        Self::from_draft(None, VisualGroupDraft::named(""))
    }
    pub fn from_group(group: &VisualGroup) -> Self {
        Self::from_draft(
            Some(group.id),
            VisualGroupDraft {
                name: group.name.clone(),
                color: group.color,
            },
        )
    }
    fn from_draft(id: Option<VisualGroupId>, draft: VisualGroupDraft) -> Self {
        Self {
            id,
            name: draft.name.clone(),
            has_color: draft.color.is_some(),
            rgb: RgbEditorVm::from_rgb(draft.color.unwrap_or(RgbColor {
                red: 0,
                green: 0,
                blue: 0,
            })),
            original: draft,
        }
    }
    pub fn is_dirty(&self) -> bool {
        self != &Self::from_draft(self.id, self.original.clone())
    }
    pub fn to_draft(&self) -> Result<VisualGroupDraft, ContentError> {
        Ok(VisualGroupDraft {
            name: self.name.clone(),
            color: if self.has_color {
                Some(self.rgb.to_rgb()?)
            } else {
                None
            },
        })
    }
    pub(super) fn form(&self) -> super::GroupForm {
        super::GroupForm {
            name: self.name.clone().into(),
            has_color: self.has_color,
            red: self.rgb.red.clone().into(),
            green: self.rgb.green.clone().into(),
            blue: self.rgb.blue.clone().into(),
        }
    }
    pub(super) fn read_form(&mut self, f: super::GroupForm) {
        self.name = f.name.into();
        self.has_color = f.has_color;
        self.rgb = RgbEditorVm {
            red: f.red.into(),
            green: f.green.into(),
            blue: f.blue.into(),
        };
    }
}
