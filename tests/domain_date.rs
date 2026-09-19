use family_tree_creator::domain::date::{
    Calendar, DatePrecision, DateQualifier, DateValue, HistoricalDate,
};

#[test]
fn one_bce_uses_astronomical_year_zero() {
    let date = HistoricalDate::exact(DateValue::year_month_day(0, 3, 15).unwrap());
    assert_eq!(date.start.unwrap().year, 0);
    assert_eq!(date.precision, DatePrecision::Day);
}

#[test]
fn partial_year_and_approximate_date_round_trip_as_values() {
    let date = HistoricalDate::new(
        DateQualifier::About,
        DateValue::year(-44),
        None,
        Calendar::ProlepticGregorian,
    )
    .unwrap();
    assert_eq!(date.qualifier, DateQualifier::About);
    assert_eq!(date.precision, DatePrecision::Year);
}

#[test]
fn range_requires_ordered_endpoints() {
    let result = HistoricalDate::new(
        DateQualifier::Range,
        DateValue::year(1200),
        Some(DateValue::year(1190)),
        Calendar::Unspecified,
    );
    assert!(result.is_err());
}

#[test]
fn invalid_gregorian_day_is_rejected() {
    assert!(DateValue::year_month_day(2025, 2, 29).is_err());
}

#[test]
fn julian_days_are_validated_by_the_historical_date_calendar() {
    let julian_leap_day = HistoricalDate::new(
        DateQualifier::Exact,
        DateValue {
            year: 1700,
            month: Some(2),
            day: Some(29),
        },
        None,
        Calendar::Julian,
    )
    .unwrap();
    for calendar in [Calendar::Unspecified, Calendar::ProlepticGregorian] {
        assert!(
            HistoricalDate::new(
                DateQualifier::Exact,
                DateValue {
                    year: 1700,
                    month: Some(2),
                    day: Some(29),
                },
                None,
                calendar,
            )
            .is_err()
        );
    }
    assert_eq!(
        serde_json::from_str::<HistoricalDate>(&serde_json::to_string(&julian_leap_day).unwrap())
            .unwrap(),
        julian_leap_day
    );

    let invalid_julian_day = HistoricalDate {
        start: Some(DateValue {
            year: 1701,
            month: Some(2),
            day: Some(29),
        }),
        ..julian_leap_day
    };
    assert!(invalid_julian_day.validate().is_err());
    assert!(
        serde_json::from_str::<HistoricalDate>(
            &serde_json::to_string(&invalid_julian_day).unwrap()
        )
        .is_err()
    );
}

#[test]
fn julian_day_zero_is_rejected_without_affecting_valid_julian_days() {
    assert!(DateValue::year_month_day(1700, 2, 0).is_err());
    for day in [1, 29] {
        assert!(
            HistoricalDate::new(
                DateQualifier::Exact,
                DateValue {
                    year: 1700,
                    month: Some(2),
                    day: Some(day),
                },
                None,
                Calendar::Julian,
            )
            .is_ok()
        );
    }
    let day_zero = r#"{"qualifier":"Exact","precision":"Day","start":{"year":1700,"month":2,"day":0},"end":null,"calendar":"Julian"}"#;
    assert!(serde_json::from_str::<HistoricalDate>(day_zero).is_err());
}

#[test]
fn historical_date_shapes_round_trip_without_losing_qualifiers_or_bce() {
    let mut dates = vec![
        HistoricalDate::exact(DateValue::year_month_day(0, 2, 29).unwrap()),
        HistoricalDate::exact(DateValue::year_month(-1, 12).unwrap()),
        HistoricalDate::exact(DateValue::year(i32::MIN)),
        HistoricalDate {
            qualifier: DateQualifier::Exact,
            precision: DatePrecision::Year,
            start: None,
            end: None,
            calendar: Calendar::Unspecified,
        },
    ];
    for qualifier in [
        DateQualifier::About,
        DateQualifier::Before,
        DateQualifier::After,
        DateQualifier::Range,
    ] {
        dates.push(
            HistoricalDate::new(
                qualifier,
                DateValue::year(-44),
                (qualifier == DateQualifier::Range).then(|| DateValue::year_month(0, 3).unwrap()),
                Calendar::ProlepticGregorian,
            )
            .unwrap(),
        );
    }
    for date in dates {
        assert!(date.validate().is_ok());
        let serialized = serde_json::to_string(&date).unwrap();
        assert_eq!(
            serde_json::from_str::<HistoricalDate>(&serialized).unwrap(),
            date
        );
    }
}

#[test]
fn malformed_date_shapes_are_rejected_consistently() {
    let base = HistoricalDate::exact(DateValue::year(2000));
    let mut dates = vec![
        HistoricalDate {
            precision: DatePrecision::Day,
            ..base
        },
        HistoricalDate {
            qualifier: DateQualifier::Range,
            ..base
        },
        HistoricalDate {
            end: Some(DateValue::year(2001)),
            ..base
        },
        HistoricalDate {
            qualifier: DateQualifier::Range,
            end: Some(DateValue::year(1999)),
            ..base
        },
        HistoricalDate {
            start: None,
            qualifier: DateQualifier::Before,
            ..base
        },
        HistoricalDate {
            start: None,
            end: Some(DateValue::year(2000)),
            ..base
        },
        HistoricalDate {
            start: None,
            precision: DatePrecision::Month,
            ..base
        },
    ];
    for (month, day) in [
        (None, Some(2)),
        (Some(0), None),
        (Some(13), None),
        (Some(2), Some(30)),
        (Some(1), Some(0)),
    ] {
        let raw = DateValue {
            year: 2000,
            month,
            day,
        };
        dates.push(HistoricalDate::exact(raw));
        dates.push(HistoricalDate {
            qualifier: DateQualifier::Range,
            end: Some(raw),
            ..base
        });
        assert!(raw.validate().is_err());
        assert!(HistoricalDate::try_exact(raw).is_err());
    }
    for date in dates {
        assert!(date.validate().is_err(), "{date:?}");
        assert!(
            serde_json::from_str::<HistoricalDate>(&serde_json::to_string(&date).unwrap()).is_err()
        );
    }
}
