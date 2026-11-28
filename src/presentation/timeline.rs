//! Lossless year-axis projection. Unknown endpoints never become a duration.
use crate::domain::{
    Person,
    date::{DateQualifier, HistoricalDate},
};

/// Validated inclusive viewport, using astronomical signed years (0 = 1 BCE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineRange {
    pub start: i32,
    pub end: i32,
}
impl TimelineRange {
    /// Rejects empty/reversed viewports, including at integer extremes.
    pub fn new(start: i32, end: i32) -> Option<Self> {
        (start < end).then_some(Self { start, end })
    }
    fn position(self, year: i32) -> f64 {
        (f64::from(year) - f64::from(self.start)) / (f64::from(self.end) - f64::from(self.start))
    }
    pub(super) fn visible_position(self, year: i32) -> Option<f64> {
        (self.start..=self.end)
            .contains(&year)
            .then(|| self.position(year))
    }
    fn interval(self, start: i32, end: i32) -> Option<Interval> {
        if start >= end || end < self.start || start > self.end {
            return None;
        }
        let start = self.position(start).clamp(0.0, 1.0);
        let end = self.position(end).clamp(0.0, 1.0);
        (start < end).then_some(Interval { start, end })
    }
}
/// Normalized visible interval; zero-duration records are endpoints instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    pub start: f64,
    pub end: f64,
}
/// Meaning of an endpoint, independent of its visual shape or color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointKind {
    Unknown,
    Exact,
    Range,
    About,
    Before,
    After,
    Alive,
}
/// An endpoint position is absent when unknown or outside the viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Endpoint {
    pub kind: EndpointKind,
    pub year: Option<i32>,
    pub position: Option<f64>,
    pub open: bool,
}
/// Separate possible and provable intervals, preserving open/unknown endpoints.
#[derive(Debug, Clone, PartialEq)]
pub struct LifeProjection {
    pub birth: Endpoint,
    pub death: Endpoint,
    pub possible: Option<Interval>,
    pub certain: Option<Interval>,
    pub alive: bool,
    pub invalid: bool,
    pub clipped_left: bool,
    pub clipped_right: bool,
}
#[derive(Clone, Copy)]
struct Bounds {
    year: Option<i32>,
    min: Option<i32>,
    max: Option<i32>,
    kind: EndpointKind,
    invalid: bool,
}
impl Bounds {
    fn from_date(date: Option<HistoricalDate>) -> Self {
        let Some(date) = date else {
            return Self::unknown();
        };
        if date.validate().is_err() {
            return Self {
                invalid: true,
                ..Self::unknown()
            };
        }
        let Some(start) = date.start else {
            return Self::unknown();
        };
        let year = start.year;
        let (min, max, kind) = match date.qualifier {
            DateQualifier::Exact => (Some(year), Some(year), EndpointKind::Exact),
            DateQualifier::Range => (Some(year), date.end.map(|d| d.year), EndpointKind::Range),
            DateQualifier::About => (None, None, EndpointKind::About),
            DateQualifier::Before => (None, Some(year), EndpointKind::Before),
            DateQualifier::After => (Some(year), None, EndpointKind::After),
        };
        Self {
            year: Some(year),
            min,
            max,
            kind,
            invalid: false,
        }
    }
    fn unknown() -> Self {
        Self {
            year: None,
            min: None,
            max: None,
            kind: EndpointKind::Unknown,
            invalid: false,
        }
    }
    fn endpoint(self, range: TimelineRange) -> Endpoint {
        Endpoint {
            kind: self.kind,
            year: self.year,
            position: self.year.and_then(|year| range.visible_position(year)),
            open: matches!(self.kind, EndpointKind::Before | EndpointKind::After),
        }
    }
}
fn bounds(person: &Person) -> (Bounds, Bounds, bool) {
    let birth = Bounds::from_date(person.birth);
    let mut death = Bounds::from_date(person.death);
    let alive = !person.deceased && death.year.is_none() && person.alive_confirmed_year.is_some();
    if alive {
        let year = person.alive_confirmed_year;
        death = Bounds {
            year,
            min: year,
            max: year,
            kind: EndpointKind::Alive,
            invalid: death.invalid,
        };
    }
    (birth, death, alive)
}
/// Projects source dates without inventing a current-year end or an About tolerance.
pub fn project_person(person: &Person, range: TimelineRange) -> LifeProjection {
    let (birth, death, alive) = bounds(person);
    let invalid = birth.invalid
        || death.invalid
        || person.legacy_birth_date_raw.is_some()
        || person.legacy_death_date_raw.is_some()
        || matches!((birth.min, death.max), (Some(b), Some(d)) if b > d);
    let mut result = LifeProjection {
        birth: birth.endpoint(range),
        death: death.endpoint(range),
        possible: None,
        certain: None,
        alive,
        invalid,
        clipped_left: false,
        clipped_right: false,
    };
    if invalid {
        return result;
    }
    if let (Some(b), Some(d)) = (birth.year, death.year) {
        let start = birth.min.unwrap_or(b);
        let end = death.max.unwrap_or(d);
        result.possible = range.interval(start, end);
        result.clipped_left = start < range.start && end >= range.start;
        result.clipped_right = end > range.end && start <= range.end;
        if let (Some(start), Some(end)) = (birth.max, death.min) {
            result.certain = range.interval(start, end);
        }
    }
    result
}
/// Annual comparison, deliberately distinguishing unknown from outside the lifespan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStatus {
    Inside,
    Outside,
    Unknown,
    Invalid,
}
/// Interprets source bounds, never a hatched display estimate, for year comparisons.
pub fn probe_status(person: &Person, year: i32) -> ProbeStatus {
    let (birth, death, alive) = bounds(person);
    let projection = project_person(
        person,
        TimelineRange {
            start: i32::MIN,
            end: i32::MAX,
        },
    );
    if projection.invalid {
        return ProbeStatus::Invalid;
    }
    if alive && death.year == Some(year) {
        return ProbeStatus::Inside;
    }
    if matches!((birth.max, death.min), (Some(b), Some(d)) if b <= year && year <= d) {
        return ProbeStatus::Inside;
    }
    if birth.min.is_some_and(|b| year < b) || (!alive && death.max.is_some_and(|d| year > d)) {
        return ProbeStatus::Outside;
    }
    ProbeStatus::Unknown
}
