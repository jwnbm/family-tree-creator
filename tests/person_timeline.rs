use family_tree_creator::domain::date::{Calendar, DateQualifier, DateValue, HistoricalDate};
use family_tree_creator::domain::{DomainCommand, Person, PersonDraft, TreeDocument};
use family_tree_creator::presentation::timeline::{
    EndpointKind, ProbeStatus, TimelineRange, probe_status, project_person,
};

fn person(birth: Option<HistoricalDate>, death: Option<HistoricalDate>) -> Person {
    let mut document = TreeDocument::default();
    let mut draft = PersonDraft::named("Timeline person");
    draft.birth = birth;
    draft.death = death;
    let id = document
        .apply(DomainCommand::AddPerson(draft))
        .unwrap()
        .created[0];
    document.persons.remove(&id).unwrap()
}
fn exact(year: i32) -> Option<HistoricalDate> {
    Some(HistoricalDate::exact(DateValue::year(year)))
}
fn qualified(kind: DateQualifier, start: i32, end: Option<i32>) -> Option<HistoricalDate> {
    Some(
        HistoricalDate::new(
            kind,
            DateValue::year(start),
            end.map(DateValue::year),
            Calendar::Unspecified,
        )
        .unwrap(),
    )
}
fn range() -> TimelineRange {
    TimelineRange::new(1900, 2030).unwrap()
}

#[test]
fn exact_interval_is_proportional_and_same_year_is_a_point() {
    let life = project_person(&person(exact(1920), exact(1980)), range());
    let certain = life.certain.unwrap();
    assert!((certain.start - 20.0 / 130.0).abs() < 0.00001);
    assert!((certain.end - 80.0 / 130.0).abs() < 0.00001);
    let same = project_person(&person(exact(1950), exact(1950)), range());
    assert!(same.certain.is_none());
    assert_eq!(same.birth.kind, EndpointKind::Exact);
    assert_eq!(same.birth.position, same.death.position);
}
#[test]
fn missing_dates_never_create_current_year_or_lifespan() {
    for p in [
        person(exact(1930), None),
        person(None, exact(1990)),
        person(None, None),
    ] {
        let life = project_person(&p, range());
        assert!(life.certain.is_none());
        assert!(life.possible.is_none());
        assert!(!life.alive);
    }
}
#[test]
fn ranges_separate_certain_core_from_possible_tails() {
    let p = person(
        qualified(DateQualifier::Range, 1905, Some(1910)),
        qualified(DateQualifier::Range, 1970, Some(1975)),
    );
    let life = project_person(&p, range());
    assert!((life.certain.unwrap().start - 10.0 / 130.0).abs() < 0.00001);
    assert!((life.certain.unwrap().end - 70.0 / 130.0).abs() < 0.00001);
    assert!((life.possible.unwrap().start - 5.0 / 130.0).abs() < 0.00001);
    assert!((life.possible.unwrap().end - 75.0 / 130.0).abs() < 0.00001);
}
#[test]
fn overlapping_ranges_and_about_never_invent_a_certain_core() {
    let p = person(
        qualified(DateQualifier::Range, 1900, Some(1950)),
        qualified(DateQualifier::Range, 1940, Some(1980)),
    );
    assert!(project_person(&p, range()).certain.is_none());
    let p = person(qualified(DateQualifier::About, 1930, None), exact(1995));
    let life = project_person(&p, range());
    assert!(life.certain.is_none());
    assert!(life.possible.is_some());
    assert_eq!(life.birth.kind, EndpointKind::About);
}
#[test]
fn open_bounds_preserve_only_the_provable_core() {
    let p = person(
        qualified(DateQualifier::Before, 1920, None),
        qualified(DateQualifier::After, 1980, None),
    );
    let life = project_person(&p, range());
    assert!(life.certain.is_some());
    assert!(life.birth.open);
    assert!(life.death.open);
}
#[test]
fn clipping_does_not_turn_viewport_edges_into_birth_or_death() {
    let life = project_person(
        &person(exact(1920), exact(1980)),
        TimelineRange::new(1940, 1960).unwrap(),
    );
    assert!(life.clipped_left && life.clipped_right);
    assert!(life.birth.position.is_none() && life.death.position.is_none());
    assert_eq!(life.certain.unwrap().start, 0.0);
    assert_eq!(life.certain.unwrap().end, 1.0);
}
#[test]
fn bce_extremes_and_invalid_ranges_are_safe() {
    assert!(TimelineRange::new(2030, 1900).is_none());
    assert!(TimelineRange::new(1, 1).is_none());
    let range = TimelineRange::new(i32::MIN, i32::MAX).unwrap();
    let life = project_person(&person(exact(0), exact(1)), range);
    assert!(life.birth.position.unwrap().is_finite());
    assert!(life.death.position.unwrap().is_finite());
}
#[test]
fn contradictions_and_legacy_raw_values_warn_without_fabricated_bars() {
    let mut p = person(exact(1990), exact(1980));
    assert!(project_person(&p, range()).invalid);
    p.birth = exact(1930);
    p.legacy_birth_date_raw = Some("天保元年".into());
    let life = project_person(&p, range());
    assert!(life.invalid);
    assert!(life.certain.is_none() && life.possible.is_none());
}
#[test]
fn alive_confirmation_is_explicit_and_never_extends_to_view_end() {
    let mut p = person(exact(1990), None);
    p.alive_confirmed_year = Some(2020);
    let life = project_person(&p, range());
    assert!(life.alive);
    assert!((life.certain.unwrap().end - 120.0 / 130.0).abs() < 0.00001);
    p.deceased = true;
    assert!(!project_person(&p, range()).alive);
}
#[test]
fn confirmation_year_is_evidence_even_with_unknown_birth() {
    let mut p = person(None, None);
    p.alive_confirmed_year = Some(2020);
    assert_eq!(probe_status(&p, 2020), ProbeStatus::Inside);
    assert_eq!(probe_status(&p, 2019), ProbeStatus::Unknown);
    assert_eq!(probe_status(&p, 2021), ProbeStatus::Unknown);
    assert!(project_person(&p, range()).certain.is_none());
}
