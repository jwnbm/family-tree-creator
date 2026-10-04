use super::{ContentError, ContentErrorCode as Code, HistoricalDateVm, RgbEditorVm};
use crate::domain::{Event, EventDraft, EventId};
#[derive(Debug, Clone, PartialEq)]
pub struct EventEditorVm {
    pub id: Option<EventId>,
    pub name: String,
    pub occurred: HistoricalDateVm,
    pub description: String,
    pub position_x: String,
    pub position_y: String,
    pub rgb: RgbEditorVm,
    original: EventDraft,
    invalid_form: Option<(super::EventForm, ContentError)>,
}
impl EventEditorVm {
    pub fn new_event() -> Self {
        Self::from_draft(None, EventDraft::named(""))
    }
    pub fn from_event(e: &Event) -> Self {
        Self::from_draft(
            Some(e.id),
            EventDraft {
                name: e.name.clone(),
                occurred: e.occurred,
                legacy_date_raw: e.legacy_date_raw.clone(),
                description: e.description.clone(),
                position: e.position,
                color: e.color,
            },
        )
    }
    fn from_draft(id: Option<EventId>, d: EventDraft) -> Self {
        Self {
            id,
            name: d.name.clone(),
            occurred: HistoricalDateVm::from_date(d.occurred),
            description: d.description.clone(),
            position_x: d.position.x.to_string(),
            position_y: d.position.y.to_string(),
            rgb: RgbEditorVm::from_rgb(d.color),
            original: d,
            invalid_form: None,
        }
    }
    pub fn is_dirty(&self) -> bool {
        self != &Self::from_draft(self.id, self.original.clone())
    }
    pub(super) fn moved_to(&mut self, position: crate::domain::geometry::Point) {
        self.original.position = position;
        self.position_x = position.x.to_string();
        self.position_y = position.y.to_string();
        if let Some((form, _)) = &mut self.invalid_form {
            form.position_x = self.position_x.clone().into();
            form.position_y = self.position_y.clone().into();
        }
    }
    pub fn to_draft(&self) -> Result<EventDraft, ContentError> {
        if let Some((_, error)) = &self.invalid_form {
            return Err(error.clone());
        }
        if self.original.legacy_date_raw.is_some()
            && self.occurred != HistoricalDateVm::from_date(self.original.occurred)
        {
            return Err(ContentError::new(
                Code::LegacyDate,
                "legacy date is read-only",
            ));
        }
        let mut d = self.original.clone();
        d.name = self.name.clone();
        d.description = self.description.clone();
        d.color = self.rgb.to_rgb()?;
        d.occurred = self
            .occurred
            .to_date()
            .map_err(|e| ContentError::new(Code::InvalidDate, e))?;
        let parse = |s: &str| {
            s.trim()
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| ContentError::new(Code::InvalidPosition, "position must be finite"))
        };
        d.position.x = parse(&self.position_x)?;
        d.position.y = parse(&self.position_y)?;
        Ok(d)
    }
    pub(super) fn form(&self) -> super::EventForm {
        if let Some((form, _)) = &self.invalid_form {
            return form.clone();
        }
        super::EventForm {
            name: self.name.clone().into(),
            occurred: self.occurred.form(),
            description: self.description.clone().into(),
            position_x: self.position_x.clone().into(),
            position_y: self.position_y.clone().into(),
            red: self.rgb.red.clone().into(),
            green: self.rgb.green.clone().into(),
            blue: self.rgb.blue.clone().into(),
            legacy_raw: self
                .original
                .legacy_date_raw
                .clone()
                .unwrap_or_default()
                .into(),
            legacy_conflict: self.original.legacy_date_raw.is_some(),
        }
    }
    pub(super) fn read_form(&mut self, f: super::EventForm) -> Result<(), ContentError> {
        let submitted = f.clone();
        self.name = f.name.into();
        self.description = f.description.into();
        self.position_x = f.position_x.into();
        self.position_y = f.position_y.into();
        self.rgb = RgbEditorVm {
            red: f.red.into(),
            green: f.green.into(),
            blue: f.blue.into(),
        };
        let result = self
            .occurred
            .read_form(f.occurred)
            .map_err(|e| ContentError::new(Code::InvalidDate, e.detail));
        self.invalid_form = result
            .as_ref()
            .err()
            .map(|error| (submitted, error.clone()));
        result
    }
}
