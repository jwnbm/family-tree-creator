use super::{PersonErrorCode, PersonField};
use crate::domain::{
    DomainCommand, Gender, LegacyDisplayMode, Media, Person, PersonDraft, PersonId,
    date::{Calendar, DateQualifier, DateValue, HistoricalDate},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DateKind {
    #[default]
    Unknown,
    Exact,
    About,
    Before,
    After,
    Range,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldError {
    pub field: PersonField,
    pub code: PersonErrorCode,
    /// Technical diagnostic retained for logging, never sent to the Slint UI.
    pub detail: String,
}
impl FieldError {
    fn new(field: PersonField, code: PersonErrorCode, detail: impl Into<String>) -> Self {
        Self {
            field,
            code,
            detail: detail.into(),
        }
    }
}

/// Blank month/day express year/month precision. Signed years use astronomical numbering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoricalDateVm {
    pub kind: DateKind,
    pub calendar: Calendar,
    pub year: String,
    pub month: String,
    pub day: String,
    pub end_year: String,
    pub end_month: String,
    pub end_day: String,
    // Retains the distinction between absent dates and explicit unknown dates.
    explicit_unknown: Option<HistoricalDate>,
}
impl Default for HistoricalDateVm {
    fn default() -> Self {
        Self {
            kind: DateKind::Unknown,
            calendar: Calendar::Unspecified,
            year: String::new(),
            month: String::new(),
            day: String::new(),
            end_year: String::new(),
            end_month: String::new(),
            end_day: String::new(),
            explicit_unknown: None,
        }
    }
}
impl HistoricalDateVm {
    pub(super) fn form(&self) -> super::DateForm {
        super::DateForm {
            kind: match self.kind {
                DateKind::Unknown => 0,
                DateKind::Exact => 1,
                DateKind::About => 2,
                DateKind::Before => 3,
                DateKind::After => 4,
                DateKind::Range => 5,
            },
            calendar: match self.calendar {
                Calendar::Unspecified => 0,
                Calendar::ProlepticGregorian => 1,
                Calendar::Julian => 2,
            },
            year: self.year.clone().into(),
            month: self.month.clone().into(),
            day: self.day.clone().into(),
            end_year: self.end_year.clone().into(),
            end_month: self.end_month.clone().into(),
            end_day: self.end_day.clone().into(),
        }
    }
    pub(super) fn read_form(&mut self, form: super::DateForm) -> Result<(), FieldError> {
        self.kind = match form.kind {
            0 => DateKind::Unknown,
            1 => DateKind::Exact,
            2 => DateKind::About,
            3 => DateKind::Before,
            4 => DateKind::After,
            5 => DateKind::Range,
            _ => {
                return Err(FieldError::new(
                    PersonField::Date,
                    PersonErrorCode::InvalidChoice,
                    "Invalid qualifier",
                ));
            }
        };
        self.calendar = match form.calendar {
            0 => Calendar::Unspecified,
            1 => Calendar::ProlepticGregorian,
            2 => Calendar::Julian,
            _ => {
                return Err(FieldError::new(
                    PersonField::Date,
                    PersonErrorCode::InvalidChoice,
                    "Invalid calendar",
                ));
            }
        };
        self.year = form.year.into();
        self.month = form.month.into();
        self.day = form.day.into();
        self.end_year = form.end_year.into();
        self.end_month = form.end_month.into();
        self.end_day = form.end_day.into();
        Ok(())
    }
    pub fn from_date(date: Option<HistoricalDate>) -> Self {
        let Some(date) = date else {
            return Self::default();
        };
        let mut vm = Self {
            calendar: date.calendar,
            ..Self::default()
        };
        let Some(start) = date.start else {
            vm.explicit_unknown = Some(date);
            return vm;
        };
        vm.kind = match date.qualifier {
            DateQualifier::Exact => DateKind::Exact,
            DateQualifier::About => DateKind::About,
            DateQualifier::Before => DateKind::Before,
            DateQualifier::After => DateKind::After,
            DateQualifier::Range => DateKind::Range,
        };
        (vm.year, vm.month, vm.day) = date_strings(start);
        if let Some(end) = date.end {
            (vm.end_year, vm.end_month, vm.end_day) = date_strings(end);
        }
        vm
    }
    pub fn to_date(&self) -> Result<Option<HistoricalDate>, String> {
        let qualifier = match self.kind {
            DateKind::Unknown => {
                let date = self.explicit_unknown.map(|date| HistoricalDate {
                    calendar: self.calendar,
                    ..date
                });
                if let Some(date) = date {
                    date.validate().map_err(str::to_owned)?;
                }
                return Ok(date);
            }
            DateKind::Exact => DateQualifier::Exact,
            DateKind::About => DateQualifier::About,
            DateKind::Before => DateQualifier::Before,
            DateKind::After => DateQualifier::After,
            DateKind::Range => DateQualifier::Range,
        };
        let start = parse_date(&self.year, &self.month, &self.day)?;
        let end = if self.kind == DateKind::Range {
            Some(parse_date(&self.end_year, &self.end_month, &self.end_day)?)
        } else {
            None
        };
        HistoricalDate::new(qualifier, start, end, self.calendar)
            .map(Some)
            .map_err(str::to_owned)
    }
}
fn date_strings(value: DateValue) -> (String, String, String) {
    (
        value.year.to_string(),
        value.month.map(|n| n.to_string()).unwrap_or_default(),
        value.day.map(|n| n.to_string()).unwrap_or_default(),
    )
}
fn parse_date(year: &str, month: &str, day: &str) -> Result<DateValue, String> {
    Ok(DateValue {
        year: year
            .trim()
            .parse()
            .map_err(|_| "Enter a signed year (0 = 1 BCE)".to_owned())?,
        month: optional_number(month)?,
        day: optional_number(day)?,
    })
}
fn optional_number(value: &str) -> Result<Option<u32>, String> {
    if value.trim().is_empty() {
        Ok(None)
    } else {
        value
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| "Enter a valid month or day".into())
    }
}

/// Detached, lossless editing state. Conversion is the only path to a domain command draft.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonEditorVm {
    pub id: Option<PersonId>,
    pub name: String,
    pub gender: Gender,
    pub birth: HistoricalDateVm,
    pub death: HistoricalDateVm,
    pub deceased: bool,
    pub alive_confirmed_year: String,
    pub memo: String,
    pub photo_id: String,
    pub display_mode: LegacyDisplayMode,
    pub photo_scale: String,
    pub parent_edge_bend: String,
    pub position_x: String,
    pub position_y: String,
    pub legacy_birth_date_raw: Option<String>,
    pub legacy_death_date_raw: Option<String>,
    staged_photo: Option<Media>,
    original: PersonDraft,
}
impl PersonEditorVm {
    pub(super) fn form(&self) -> super::PersonForm {
        super::PersonForm {
            name: self.name.clone().into(),
            gender: match self.gender {
                Gender::Unknown => 0,
                Gender::Male => 1,
                Gender::Female => 2,
                Gender::NonBinary => 3,
            },
            birth: self.birth.form(),
            death: self.death.form(),
            deceased: self.deceased,
            alive_confirmed_year: self.alive_confirmed_year.clone().into(),
            memo: self.memo.clone().into(),
            photo_id: self.photo_id.clone().into(),
            display_mode: match self.display_mode {
                LegacyDisplayMode::NameOnly => 0,
                LegacyDisplayMode::NameAndPhoto => 1,
            },
            photo_scale: self.photo_scale.clone().into(),
            parent_edge_bend: self.parent_edge_bend.clone().into(),
            position_x: self.position_x.clone().into(),
            position_y: self.position_y.clone().into(),
            birth_raw: self
                .legacy_birth_date_raw
                .clone()
                .unwrap_or_default()
                .into(),
            death_raw: self
                .legacy_death_date_raw
                .clone()
                .unwrap_or_default()
                .into(),
            birth_conflict: self.legacy_birth_date_raw.is_some(),
            death_conflict: self.legacy_death_date_raw.is_some(),
        }
    }
    pub(super) fn read_form(&mut self, form: super::PersonForm) -> Result<(), FieldError> {
        let mut candidate = self.clone();
        candidate.gender = match form.gender {
            0 => Gender::Unknown,
            1 => Gender::Male,
            2 => Gender::Female,
            3 => Gender::NonBinary,
            _ => {
                return Err(FieldError::new(
                    PersonField::Gender,
                    PersonErrorCode::InvalidChoice,
                    "Invalid gender",
                ));
            }
        };
        candidate.display_mode = match form.display_mode {
            0 => LegacyDisplayMode::NameOnly,
            1 => LegacyDisplayMode::NameAndPhoto,
            _ => {
                return Err(FieldError::new(
                    PersonField::DisplayMode,
                    PersonErrorCode::InvalidChoice,
                    "Invalid display mode",
                ));
            }
        };
        candidate.birth.read_form(form.birth)?;
        candidate.death.read_form(form.death)?;
        candidate.name = form.name.into();
        candidate.memo = form.memo.into();
        candidate.photo_id = form.photo_id.into();
        candidate.deceased = form.deceased;
        candidate.alive_confirmed_year = form.alive_confirmed_year.into();
        candidate.photo_scale = form.photo_scale.into();
        candidate.parent_edge_bend = form.parent_edge_bend.into();
        candidate.position_x = form.position_x.into();
        candidate.position_y = form.position_y.into();
        *self = candidate;
        Ok(())
    }
    pub fn new_person() -> Self {
        Self::from_draft(None, PersonDraft::named(""))
    }
    pub fn from_person(person: &Person) -> Self {
        Self::from_draft(
            Some(person.id),
            PersonDraft {
                name: person.name.clone(),
                gender: person.gender,
                birth: person.birth,
                death: person.death,
                deceased: person.deceased,
                alive_confirmed_year: person.alive_confirmed_year,
                memo: person.memo.clone(),
                photo_id: person.photo_id,
                writing_mode: person.writing_mode,
                position: person.position,
                legacy_display_mode: person.legacy_display_mode,
                legacy_photo_scale: person.legacy_photo_scale,
                legacy_parent_edge_bend_percent: person.legacy_parent_edge_bend_percent,
                legacy_birth_date_raw: person.legacy_birth_date_raw.clone(),
                legacy_death_date_raw: person.legacy_death_date_raw.clone(),
            },
        )
    }
    fn from_draft(id: Option<PersonId>, draft: PersonDraft) -> Self {
        Self {
            id,
            name: draft.name.clone(),
            gender: draft.gender,
            birth: HistoricalDateVm::from_date(draft.birth),
            death: HistoricalDateVm::from_date(draft.death),
            deceased: draft.deceased,
            alive_confirmed_year: draft
                .alive_confirmed_year
                .map(|y| y.to_string())
                .unwrap_or_default(),
            memo: draft.memo.clone(),
            photo_id: draft.photo_id.map(|id| id.to_string()).unwrap_or_default(),
            display_mode: draft.legacy_display_mode,
            photo_scale: draft.legacy_photo_scale.to_string(),
            parent_edge_bend: draft.legacy_parent_edge_bend_percent.to_string(),
            position_x: draft.position.x.to_string(),
            position_y: draft.position.y.to_string(),
            legacy_birth_date_raw: draft.legacy_birth_date_raw.clone(),
            legacy_death_date_raw: draft.legacy_death_date_raw.clone(),
            staged_photo: None,
            original: draft,
        }
    }
    pub fn is_dirty(&self) -> bool {
        // Compare text too: malformed input and explicit edits remain dirty even if not convertible.
        self != &Self {
            staged_photo: self.staged_photo.clone(),
            ..Self::from_draft(self.id, self.original.clone())
        }
    }
    pub(super) fn stage_photo(&mut self, photo: Media) {
        self.photo_id = photo.id.to_string();
        self.staged_photo = Some(photo);
    }
    pub(super) fn into_command(self) -> Result<DomainCommand, Vec<FieldError>> {
        let draft = self.to_draft()?;
        let id = self.id;
        if let Some(photo) = self
            .staged_photo
            .filter(|photo| Some(photo.id) == draft.photo_id)
        {
            return Ok(DomainCommand::SavePersonWithPhoto { id, draft, photo });
        }
        Ok(match id {
            Some(id) => DomainCommand::UpdatePerson { id, draft },
            None => DomainCommand::AddPerson(draft),
        })
    }
    /// A canvas move changes the position baseline without discarding other draft fields.
    pub(super) fn moved_to(&mut self, position: crate::domain::geometry::Point) {
        self.original.position = position;
        self.position_x = position.x.to_string();
        self.position_y = position.y.to_string();
    }
    pub fn to_draft(&self) -> Result<PersonDraft, Vec<FieldError>> {
        let mut errors = Vec::new();
        let mut result = self.original.clone();
        result.name = self.name.clone();
        result.gender = self.gender;
        result.deceased = self.deceased;
        result.alive_confirmed_year = if self.alive_confirmed_year.trim().is_empty() {
            None
        } else {
            match self.alive_confirmed_year.trim().parse::<i32>() {
                Ok(year) => Some(year),
                Err(_) => {
                    errors.push(FieldError::new(
                        PersonField::Date,
                        PersonErrorCode::InvalidDate,
                        "Enter a signed confirmed-alive year or leave it blank",
                    ));
                    None
                }
            }
        };
        result.memo = self.memo.clone();
        result.legacy_display_mode = self.display_mode;
        for (field, vm, raw, original, target) in [
            (
                PersonField::Birth,
                &self.birth,
                &self.original.legacy_birth_date_raw,
                self.original.birth,
                &mut result.birth,
            ),
            (
                PersonField::Death,
                &self.death,
                &self.original.legacy_death_date_raw,
                self.original.death,
                &mut result.death,
            ),
        ] {
            match vm.to_date() {
                Ok(date)
                    if raw.is_some()
                        && (date != original || vm != &HistoricalDateVm::from_date(original)) =>
                {
                    errors.push(FieldError::new(
                        field,
                        PersonErrorCode::LegacyDateReadOnly,
                        "Legacy date is read-only; preserve the original text",
                    ))
                }
                Ok(date) => *target = date,
                Err(detail) => {
                    errors.push(FieldError::new(field, PersonErrorCode::InvalidDate, detail))
                }
            }
        }
        // Legacy raw strings remain private-to-conversion source values, even if a caller edits the display fields.
        result.photo_id = if self.photo_id.trim().is_empty() {
            None
        } else {
            match self.photo_id.trim().parse() {
                Ok(id) => Some(id),
                Err(_) => {
                    errors.push(FieldError::new(
                        PersonField::Photo,
                        PersonErrorCode::InvalidPhotoId,
                        "Enter a valid media UUID",
                    ));
                    None
                }
            }
        };
        for (field, value, target, code) in [
            (
                PersonField::PhotoScale,
                &self.photo_scale,
                &mut result.legacy_photo_scale,
                PersonErrorCode::PositiveNumber,
            ),
            (
                PersonField::ParentEdgeBend,
                &self.parent_edge_bend,
                &mut result.legacy_parent_edge_bend_percent,
                PersonErrorCode::BendRange,
            ),
            (
                PersonField::PositionX,
                &self.position_x,
                &mut result.position.x,
                PersonErrorCode::FiniteNumber,
            ),
            (
                PersonField::PositionY,
                &self.position_y,
                &mut result.position.y,
                PersonErrorCode::FiniteNumber,
            ),
        ] {
            match value.trim().parse::<f32>() {
                Ok(number)
                    if number.is_finite()
                        && match code {
                            PersonErrorCode::PositiveNumber => number > 0.0,
                            PersonErrorCode::BendRange => (0.0..=100.0).contains(&number),
                            _ => true,
                        } =>
                {
                    *target = number
                }
                _ => errors.push(FieldError::new(
                    field,
                    code,
                    "Enter a finite number within the allowed range",
                )),
            }
        }
        if errors.is_empty() {
            Ok(result)
        } else {
            Err(errors)
        }
    }
}
