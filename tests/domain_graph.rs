use family_tree_creator::domain::{
    DomainCommand, DomainError, IssueSeverity, Parentage, ParentageKind, PersonDraft, TreeDocument,
    UnionDraft, ValidationIssue,
    date::{DateValue, HistoricalDate},
};

fn add_person(document: &mut TreeDocument, name: &str) -> uuid::Uuid {
    document
        .apply(DomainCommand::AddPerson(PersonDraft::named(name)))
        .unwrap()
        .created[0]
}

fn add_parentage(document: &mut TreeDocument, parent: uuid::Uuid, child: uuid::Uuid) {
    document
        .apply(DomainCommand::AddParentage {
            parent,
            child,
            kind: ParentageKind::Biological,
            note: String::new(),
            union: None,
        })
        .unwrap();
}

fn birth_year(document: &mut TreeDocument, person: uuid::Uuid, year: i32) {
    document.persons.get_mut(&person).unwrap().birth =
        Some(HistoricalDate::exact(DateValue::year(year)));
}

#[test]
fn pedigree_collapse_is_valid_but_reverse_ancestry_is_not() {
    let mut document = TreeDocument::default();
    let shared = add_person(&mut document, "Shared Ancestor");
    let left = add_person(&mut document, "Left Branch");
    let right = add_person(&mut document, "Right Branch");
    let descendant = add_person(&mut document, "Descendant");
    for (parent, child) in [
        (shared, left),
        (shared, right),
        (left, descendant),
        (right, descendant),
    ] {
        add_parentage(&mut document, parent, child);
    }

    assert!(
        document
            .validate()
            .iter()
            .all(|issue| issue.code != "ancestry_cycle")
    );
    assert!(document.would_create_ancestry_cycle(descendant, shared));
}

#[test]
fn cycle_error_contains_the_offending_ids_and_preserves_document() {
    let mut document = TreeDocument::default();
    let grandparent = add_person(&mut document, "Grandparent");
    let parent = add_person(&mut document, "Parent");
    let child = add_person(&mut document, "Child");
    add_parentage(&mut document, grandparent, parent);
    add_parentage(&mut document, parent, child);

    let error = document.check_parentage(child, grandparent).unwrap_err();
    assert!(error.to_string().contains(&grandparent.to_string()));
    assert!(error.to_string().contains(&child.to_string()));
    assert_eq!(
        error,
        DomainError::AncestryCycle {
            parent: child,
            child: grandparent,
            path: vec![grandparent, parent, child],
        }
    );

    let before = document.parentages.clone();
    assert!(
        document
            .apply(DomainCommand::AddParentage {
                parent: child,
                child: grandparent,
                kind: ParentageKind::Biological,
                note: String::new(),
                union: None,
            })
            .is_err()
    );
    assert_eq!(document.parentages, before);
}

#[test]
fn relationship_paths_returns_all_simple_paths_in_deterministic_order() {
    let mut document = TreeDocument::default();
    let shared = add_person(&mut document, "Shared Ancestor");
    let left = add_person(&mut document, "Left Branch");
    let right = add_person(&mut document, "Right Branch");
    let descendant = add_person(&mut document, "Descendant");
    for (parent, child) in [
        (shared, left),
        (shared, right),
        (left, descendant),
        (right, descendant),
    ] {
        add_parentage(&mut document, parent, child);
    }

    let mut expected = vec![vec![left, shared, right], vec![left, descendant, right]];
    expected.sort();
    assert_eq!(document.relationship_paths(left, right), expected);
    assert_eq!(document.relationship_paths(left, right), expected);
    assert!(
        document
            .relationship_paths(left, uuid::Uuid::new_v4())
            .is_empty()
    );
    assert_eq!(document.relationship_paths(left, left), vec![vec![left]]);
}

#[test]
fn common_ancestors_are_strict_and_sorted_by_uuid() {
    let mut document = TreeDocument::default();
    let first = add_person(&mut document, "First Ancestor");
    let second = add_person(&mut document, "Second Ancestor");
    let left = add_person(&mut document, "Left");
    let right = add_person(&mut document, "Right");
    let child = add_person(&mut document, "Child");
    for (parent, child) in [
        (first, left),
        (second, left),
        (first, right),
        (second, right),
    ] {
        add_parentage(&mut document, parent, child);
    }

    let mut expected = vec![first, second];
    expected.sort_unstable();
    assert_eq!(document.common_ancestors(left, right), expected);
    assert!(
        document
            .common_ancestors(left, uuid::Uuid::new_v4())
            .is_empty()
    );
    assert!(document.common_ancestors(left, child).is_empty());
}

#[test]
fn validation_reports_stable_error_and_warning_categories() {
    let mut document = TreeDocument::default();
    let ancestor = add_person(&mut document, "Ancestor");
    let parent = add_person(&mut document, "Parent");
    let child = add_person(&mut document, "Child");
    let younger_parent = add_person(&mut document, "Younger Parent");
    let older_child = add_person(&mut document, "Older Child");
    birth_year(&mut document, parent, 1900);
    birth_year(&mut document, child, 1930);
    birth_year(&mut document, younger_parent, 2000);
    birth_year(&mut document, older_child, 1990);
    add_parentage(&mut document, ancestor, parent);
    add_parentage(&mut document, parent, child);
    add_parentage(&mut document, younger_parent, older_child);

    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Related Union")))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddUnionParticipant {
            union,
            person: ancestor,
        })
        .unwrap();
    document
        .apply(DomainCommand::AddUnionParticipant {
            union,
            person: child,
        })
        .unwrap();
    let empty_union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named("Empty Union")))
        .unwrap()
        .created[0];

    let missing = uuid::Uuid::new_v4();
    let cycle_id = uuid::Uuid::new_v4();
    document.parentages.insert(
        cycle_id,
        Parentage {
            id: cycle_id,
            parent: child,
            child: ancestor,
            kind: ParentageKind::Biological,
            valid_from: None,
            valid_to: None,
            note: String::new(),
            union: None,
        },
    );
    let self_id = uuid::Uuid::new_v4();
    document.parentages.insert(
        self_id,
        Parentage {
            id: self_id,
            parent,
            child: parent,
            kind: ParentageKind::Biological,
            valid_from: None,
            valid_to: None,
            note: String::new(),
            union: None,
        },
    );
    let missing_id = uuid::Uuid::new_v4();
    document.parentages.insert(
        missing_id,
        Parentage {
            id: missing_id,
            parent,
            child: missing,
            kind: ParentageKind::Biological,
            valid_from: None,
            valid_to: None,
            note: String::new(),
            union: None,
        },
    );

    let issues = document.validate();
    assert_has_issue(&issues, "ancestry_cycle", IssueSeverity::Error);
    assert_has_issue(&issues, "missing_reference", IssueSeverity::Error);
    assert_has_issue(&issues, "self_relation", IssueSeverity::Error);
    assert_has_issue(&issues, "empty_union_membership", IssueSeverity::Error);
    assert_has_issue(&issues, "age_gap", IssueSeverity::Warning);
    assert_has_issue(&issues, "consanguinity", IssueSeverity::Warning);
    assert!(
        issues
            .iter()
            .any(|issue| issue.entity_ids.contains(&empty_union))
    );
}

#[test]
fn validation_does_not_warn_for_ordered_births_or_unrelated_union() {
    let mut document = TreeDocument::default();
    let parent = add_person(&mut document, "Parent");
    let child = add_person(&mut document, "Child");
    let unrelated = add_person(&mut document, "Unrelated");
    birth_year(&mut document, parent, 1900);
    birth_year(&mut document, child, 1930);
    add_parentage(&mut document, parent, child);
    let union = document
        .apply(DomainCommand::AddUnion(UnionDraft::named(
            "Unrelated Union",
        )))
        .unwrap()
        .created[0];
    for person in [child, unrelated] {
        document
            .apply(DomainCommand::AddUnionParticipant { union, person })
            .unwrap();
    }

    let issues = document.validate();
    assert!(
        issues
            .iter()
            .all(|issue| issue.code != "age_gap" && issue.code != "consanguinity")
    );
}

#[test]
fn consanguinity_warning_is_identical_after_participant_reordering() {
    let mut base = TreeDocument::default();
    let shared = add_person(&mut base, "Shared Ancestor");
    let first = add_person(&mut base, "First Descendant");
    let second = add_person(&mut base, "Second Descendant");
    let third = add_person(&mut base, "Third Descendant");
    for descendant in [first, second, third] {
        add_parentage(&mut base, shared, descendant);
    }
    let union = base
        .apply(DomainCommand::AddUnion(UnionDraft::named("Related Union")))
        .unwrap()
        .created[0];

    let mut ordered = base.clone();
    let mut reordered = base;
    for person in [first, second, third] {
        ordered
            .apply(DomainCommand::AddUnionParticipant { union, person })
            .unwrap();
    }
    for person in [third, second, first] {
        reordered
            .apply(DomainCommand::AddUnionParticipant { union, person })
            .unwrap();
    }

    let ordered_warning = consanguinity_warnings(&ordered, union);
    let reordered_warning = consanguinity_warnings(&reordered, union);
    assert_eq!(ordered_warning.len(), 1);
    assert_eq!(reordered_warning.len(), 1);
    assert_eq!(ordered_warning, reordered_warning);

    let mut participants = vec![first, second, third];
    participants.sort_unstable();
    assert_eq!(
        ordered_warning[0].entity_ids,
        vec![union, participants[0], participants[1]]
    );
}

fn assert_has_issue(issues: &[ValidationIssue], code: &str, severity: IssueSeverity) {
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == code && issue.severity == severity)
    );
}

fn consanguinity_warnings(document: &TreeDocument, union: uuid::Uuid) -> Vec<ValidationIssue> {
    document
        .validate()
        .into_iter()
        .filter(|issue| issue.code == "consanguinity" && issue.entity_ids.first() == Some(&union))
        .collect()
}
