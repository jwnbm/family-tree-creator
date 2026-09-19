use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Calendar {
    Unspecified,
    ProlepticGregorian,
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
        NaiveDate::from_ymd_opt(year, month, day).ok_or("invalid proleptic Gregorian date")?;

        Ok(Self {
            year,
            month: Some(month),
            day: Some(day),
        })
    }

    fn precision(self) -> DatePrecision {
        match (self.month, self.day) {
            (Some(_), Some(_)) => DatePrecision::Day,
            (Some(_), None) => DatePrecision::Month,
            (None, None) => DatePrecision::Year,
            (None, Some(_)) => unreachable!("a DateValue never has a day without a month"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HistoricalDate {
    pub qualifier: DateQualifier,
    pub precision: DatePrecision,
    pub start: Option<DateValue>,
    pub end: Option<DateValue>,
    pub calendar: Calendar,
}

impl HistoricalDate {
    pub fn exact(value: DateValue) -> Self {
        Self {
            qualifier: DateQualifier::Exact,
            precision: value.precision(),
            start: Some(value),
            end: None,
            calendar: Calendar::Unspecified,
        }
    }

    pub fn new(
        qualifier: DateQualifier,
        start: DateValue,
        end: Option<DateValue>,
        calendar: Calendar,
    ) -> Result<Self, &'static str> {
        match (qualifier, end) {
            (DateQualifier::Range, None) => return Err("a date range requires an end"),
            (DateQualifier::Range, Some(end)) if end < start => {
                return Err("a date range end must not precede its start");
            }
            (DateQualifier::Range, Some(end)) => {
                return Ok(Self {
                    qualifier,
                    precision: start.precision().max(end.precision()),
                    start: Some(start),
                    end: Some(end),
                    calendar,
                });
            }
            (_, Some(_)) => return Err("only a date range may have an end"),
            (_, None) => {}
        }

        Ok(Self {
            qualifier,
            precision: start.precision(),
            start: Some(start),
            end: None,
            calendar,
        })
    }
}
