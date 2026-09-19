use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Calendar {
    Unspecified,
    ProlepticGregorian,
    Julian,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DateQualifier {
    Exact,
    About,
    Before,
    After,
    Range,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum DatePrecision {
    Year,
    Month,
    Day,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "RawDateValue")]
pub struct DateValue {
    pub year: i32,
    pub month: Option<u32>,
    pub day: Option<u32>,
}

impl DateValue {
    pub fn year(year: i32) -> Self {
        Self {
            year,
            month: None,
            day: None,
        }
    }

    pub fn year_month(year: i32, month: u32) -> Result<Self, &'static str> {
        if !(1..=12).contains(&month) {
            return Err("month must be between 1 and 12");
        }

        Ok(Self {
            year,
            month: Some(month),
            day: None,
        })
    }

    pub fn year_month_day(year: i32, month: u32, day: u32) -> Result<Self, &'static str> {
        let value = Self {
            year,
            month: Some(month),
            day: Some(day),
        };
        value.validate()?;
        Ok(value)
    }

    pub fn validate(self) -> Result<(), &'static str> {
        self.validate_for_calendar(Calendar::Unspecified)
    }

    pub fn validate_for_calendar(self, calendar: Calendar) -> Result<(), &'static str> {
        let Some(month) = self.month else {
            return if self.day.is_some() {
                Err("a day requires a month")
            } else {
                Ok(())
            };
        };
        if !(1..=12).contains(&month) {
            return Err("month must be between 1 and 12");
        }
        if let Some(day) = self.day {
            match calendar {
                Calendar::Unspecified | Calendar::ProlepticGregorian => {
                    NaiveDate::from_ymd_opt(self.year, month, day)
                        .ok_or("invalid proleptic Gregorian date")?;
                }
                Calendar::Julian if (1..=julian_days_in_month(self.year, month)).contains(&day) => {
                }
                Calendar::Julian => return Err("invalid Julian date"),
            }
        }
        Ok(())
    }

    fn precision(self) -> DatePrecision {
        match (self.month, self.day) {
            (Some(_), Some(_)) => DatePrecision::Day,
            (Some(_), None) => DatePrecision::Month,
            (None, None) => DatePrecision::Year,
            (None, Some(_)) => DatePrecision::Day,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "RawHistoricalDate")]
pub struct HistoricalDate {
    pub qualifier: DateQualifier,
    pub precision: DatePrecision,
    pub start: Option<DateValue>,
    pub end: Option<DateValue>,
    pub calendar: Calendar,
}

impl HistoricalDate {
    /// Losslessly wraps components, including raw malformed values. Use `validate`
    /// before consuming public literals, or `try_exact` for checked construction.
    pub fn exact(value: DateValue) -> Self {
        Self {
            qualifier: DateQualifier::Exact,
            precision: value.precision(),
            start: Some(value),
            end: None,
            calendar: Calendar::Unspecified,
        }
    }

    pub fn try_exact(value: DateValue) -> Result<Self, &'static str> {
        let date = Self::exact(value);
        date.validate()?;
        Ok(date)
    }

    /// A date with no endpoints is unknown: Exact with Year precision.
    pub fn validate(self) -> Result<(), &'static str> {
        let Some(start) = self.start else {
            return if self.end.is_none()
                && self.qualifier == DateQualifier::Exact
                && self.precision == DatePrecision::Year
            {
                Ok(())
            } else {
                Err("unknown dates require Exact, Year precision, and no end")
            };
        };
        start.validate_for_calendar(self.calendar)?;
        let precision = match (self.qualifier, self.end) {
            (DateQualifier::Range, Some(end)) => {
                end.validate_for_calendar(self.calendar)?;
                if end < start {
                    return Err("a date range end must not precede its start");
                }
                start.precision().max(end.precision())
            }
            (DateQualifier::Range, None) => return Err("a date range requires an end"),
            (_, Some(_)) => return Err("only a date range may have an end"),
            (_, None) => start.precision(),
        };
        if precision != self.precision {
            return Err("inconsistent date precision");
        }
        Ok(())
    }

    pub fn new(
        qualifier: DateQualifier,
        start: DateValue,
        end: Option<DateValue>,
        calendar: Calendar,
    ) -> Result<Self, &'static str> {
        let date = Self {
            qualifier,
            precision: end.map_or(start.precision(), |end| {
                start.precision().max(end.precision())
            }),
            start: Some(start),
            end,
            calendar,
        };
        date.validate()?;
        Ok(date)
    }
}

#[derive(serde::Deserialize)]
struct RawDateValue {
    year: i32,
    month: Option<u32>,
    day: Option<u32>,
}

impl TryFrom<RawDateValue> for DateValue {
    type Error = &'static str;
    fn try_from(raw: RawDateValue) -> Result<Self, Self::Error> {
        let value = Self {
            year: raw.year,
            month: raw.month,
            day: raw.day,
        };
        value.validate()?;
        Ok(value)
    }
}

#[derive(serde::Deserialize)]
struct RawHistoricalDate {
    qualifier: DateQualifier,
    precision: DatePrecision,
    start: Option<RawHistoricalDateValue>,
    end: Option<RawHistoricalDateValue>,
    calendar: Calendar,
}

impl TryFrom<RawHistoricalDate> for HistoricalDate {
    type Error = &'static str;
    fn try_from(raw: RawHistoricalDate) -> Result<Self, Self::Error> {
        let date = Self {
            qualifier: raw.qualifier,
            precision: raw.precision,
            start: raw.start.map(RawHistoricalDateValue::into_date_value),
            end: raw.end.map(RawHistoricalDateValue::into_date_value),
            calendar: raw.calendar,
        };
        date.validate()?;
        Ok(date)
    }
}

#[derive(serde::Deserialize)]
struct RawHistoricalDateValue {
    year: i32,
    month: Option<u32>,
    day: Option<u32>,
}

impl RawHistoricalDateValue {
    fn into_date_value(self) -> DateValue {
        DateValue {
            year: self.year,
            month: self.month,
            day: self.day,
        }
    }
}

fn julian_days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if year.rem_euclid(4) == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
