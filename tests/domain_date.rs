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
