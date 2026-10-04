use std::io;

use rusqlite::{
    Row,
    types::{Type, Value},
};

use crate::domain::date::{Calendar, DatePrecision, DateQualifier, DateValue, HistoricalDate};

pub(crate) const DATE_COLUMN_COUNT: usize = 10;

pub(crate) fn bind_date(date: Option<&HistoricalDate>) -> [Value; DATE_COLUMN_COUNT] {
    let Some(date) = date else {
        return std::array::from_fn(|index| {
            if index == 0 {
                Value::Integer(0)
            } else {
                Value::Null
            }
        });
    };

    let unknown = date.start.is_none() && date.end.is_none();
    [
        Value::Integer(1),
        Value::Text(
            if unknown {
                "unknown"
            } else {
                qualifier_name(date.qualifier)
            }
            .into(),
        ),
        Value::Text(
            if unknown {
                "unknown"
            } else {
                precision_name(date.precision)
            }
            .into(),
        ),
        endpoint_year(date.start),
        endpoint_month(date.start),
        endpoint_day(date.start),
        endpoint_year(date.end),
        endpoint_month(date.end),
        endpoint_day(date.end),
        Value::Text(calendar_name(date.calendar).into()),
    ]
}

pub(crate) fn read_date(
    row: &Row<'_>,
    offset: usize,
) -> Result<Option<HistoricalDate>, rusqlite::Error> {
    let present: i64 = row.get(offset)?;
    let qualifier = row.get::<_, Option<String>>(offset + 1)?;
    let precision = row.get::<_, Option<String>>(offset + 2)?;
    let start_year = row.get::<_, Option<i32>>(offset + 3)?;
    let start_month = row.get::<_, Option<u32>>(offset + 4)?;
    let start_day = row.get::<_, Option<u32>>(offset + 5)?;
    let end_year = row.get::<_, Option<i32>>(offset + 6)?;
    let end_month = row.get::<_, Option<u32>>(offset + 7)?;
    let end_day = row.get::<_, Option<u32>>(offset + 8)?;
    let calendar = row.get::<_, Option<String>>(offset + 9)?;
    let any_component = qualifier.is_some()
        || precision.is_some()
        || start_year.is_some()
        || start_month.is_some()
        || start_day.is_some()
        || end_year.is_some()
        || end_month.is_some()
        || end_day.is_some()
        || calendar.is_some();
    match present {
        0 if !any_component => Ok(None),
        0 => Err(invalid(offset, "absent date has non-NULL components")),
        1 => decode_present_date(
            offset,
            qualifier,
            precision,
            start_year,
            start_month,
            start_day,
            end_year,
            end_month,
            end_day,
            calendar,
        ),
        _ => Err(invalid(offset, "date present flag must be 0 or 1")),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Arguments correspond directly to the ten validated SQLite date columns"
)]
fn decode_present_date(
    offset: usize,
    qualifier: Option<String>,
    precision: Option<String>,
    start_year: Option<i32>,
    start_month: Option<u32>,
    start_day: Option<u32>,
    end_year: Option<i32>,
    end_month: Option<u32>,
    end_day: Option<u32>,
    calendar: Option<String>,
) -> Result<Option<HistoricalDate>, rusqlite::Error> {
    let qualifier = required(offset, qualifier, "qualifier")?;
    let precision = required(offset, precision, "precision")?;
    let calendar = parse_calendar(offset, &required(offset, calendar, "calendar")?)?;
    if qualifier == "unknown" && precision == "unknown" {
        if start_year.is_none()
            && start_month.is_none()
            && start_day.is_none()
            && end_year.is_none()
            && end_month.is_none()
            && end_day.is_none()
        {
            return Ok(Some(HistoricalDate {
                qualifier: DateQualifier::Exact,
                precision: DatePrecision::Year,
                start: None,
                end: None,
                calendar,
            }));
        }
        return Err(invalid(offset, "unknown date has endpoints"));
    }
    let qualifier = parse_qualifier(offset, &qualifier)?;
    let precision = parse_precision(offset, &precision)?;
    let start = decode_endpoint(offset, start_year, start_month, start_day, "start")?;
    let end = decode_endpoint(offset, end_year, end_month, end_day, "end")?;
    let date = HistoricalDate {
        qualifier,
        precision,
        start,
        end,
        calendar,
    };
    date.validate().map_err(|detail| invalid(offset, detail))?;
    Ok(Some(date))
}

fn required(offset: usize, value: Option<String>, field: &str) -> Result<String, rusqlite::Error> {
    value.ok_or_else(|| invalid(offset, &format!("missing date {field}")))
}

fn decode_endpoint(
    offset: usize,
    year: Option<i32>,
    month: Option<u32>,
    day: Option<u32>,
    label: &str,
) -> Result<Option<DateValue>, rusqlite::Error> {
    let Some(year) = year else {
        return if month.is_none() && day.is_none() {
            Ok(None)
        } else {
            Err(invalid(offset, &format!("{label} month/day without year")))
        };
    };
    let value = DateValue { year, month, day };
    Ok(Some(value))
}

fn parse_qualifier(offset: usize, value: &str) -> Result<DateQualifier, rusqlite::Error> {
    match value {
        "exact" => Ok(DateQualifier::Exact),
        "about" => Ok(DateQualifier::About),
        "before" => Ok(DateQualifier::Before),
        "after" => Ok(DateQualifier::After),
        "range" => Ok(DateQualifier::Range),
        _ => Err(invalid(offset, "invalid date qualifier")),
    }
}
fn parse_precision(offset: usize, value: &str) -> Result<DatePrecision, rusqlite::Error> {
    match value {
        "year" => Ok(DatePrecision::Year),
        "month" => Ok(DatePrecision::Month),
        "day" => Ok(DatePrecision::Day),
        _ => Err(invalid(offset, "invalid date precision")),
    }
}
fn parse_calendar(offset: usize, value: &str) -> Result<Calendar, rusqlite::Error> {
    match value {
        "unspecified" => Ok(Calendar::Unspecified),
        "proleptic_gregorian" => Ok(Calendar::ProlepticGregorian),
        "julian" => Ok(Calendar::Julian),
        _ => Err(invalid(offset, "invalid or unsupported calendar")),
    }
}
fn qualifier_name(value: DateQualifier) -> &'static str {
    match value {
        DateQualifier::Exact => "exact",
        DateQualifier::About => "about",
        DateQualifier::Before => "before",
        DateQualifier::After => "after",
        DateQualifier::Range => "range",
    }
}
fn precision_name(value: DatePrecision) -> &'static str {
    match value {
        DatePrecision::Year => "year",
        DatePrecision::Month => "month",
        DatePrecision::Day => "day",
    }
}
fn calendar_name(value: Calendar) -> &'static str {
    match value {
        Calendar::Unspecified => "unspecified",
        Calendar::ProlepticGregorian => "proleptic_gregorian",
        Calendar::Julian => "julian",
    }
}
fn endpoint_year(value: Option<DateValue>) -> Value {
    value.map_or(Value::Null, |value| Value::Integer(value.year.into()))
}
fn endpoint_month(value: Option<DateValue>) -> Value {
    value
        .and_then(|value| value.month)
        .map_or(Value::Null, |value| Value::Integer(value.into()))
}
fn endpoint_day(value: Option<DateValue>) -> Value {
    value
        .and_then(|value| value.day)
        .map_or(Value::Null, |value| Value::Integer(value.into()))
}
fn invalid(offset: usize, detail: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        offset,
        Type::Text,
        Box::new(io::Error::new(
            io::ErrorKind::InvalidData,
            detail.to_owned(),
        )),
    )
}
