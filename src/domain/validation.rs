use crate::domain::{
    EventParticipation, Parentage, PersonId, TreeDocument, UnionParticipant, VisualGroupMember,
    graph::AncestryGraph,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IssueSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub code: &'static str,
    pub severity: IssueSeverity,
    pub entity_ids: Vec<uuid::Uuid>,
    pub message: String,
}

impl TreeDocument {
    pub fn validate(&self) -> Vec<ValidationIssue> {
        let graph = AncestryGraph::new(self);
        let mut issues = Vec::new();

        self.validate_keys_and_dates(&mut issues);
        self.validate_parentages(&graph, &mut issues);
        self.validate_membership_references(&mut issues);
        self.validate_empty_unions(&mut issues);
        self.validate_consanguinity(&graph, &mut issues);

        issues.sort_by(|left, right| {
            left.code
                .cmp(right.code)
                .then_with(|| left.severity.cmp(&right.severity))
                .then_with(|| left.entity_ids.cmp(&right.entity_ids))
                .then_with(|| left.message.cmp(&right.message))
        });
        issues
    }

    fn validate_parentages(&self, graph: &AncestryGraph, issues: &mut Vec<ValidationIssue>) {
        let mut seen = std::collections::BTreeMap::new();
        for (id, parentage) in &self.parentages {
            let identity = (parentage.parent, parentage.child, &parentage.kind);
            if let Some(first) = seen.get(&identity) {
                issues.push(error(
                    "duplicate_parentage",
                    vec![*first, *id],
                    format!("parentages {first} and {id} have the same parent, child, and kind"),
                ));
            } else {
                seen.insert(identity, *id);
            }
        }
        for parentage in self.parentages.values() {
            self.validate_parentage_references(parentage, issues);
            if parentage.parent == parentage.child {
                issues.push(error(
                    "self_relation",
                    vec![parentage.id, parentage.parent],
                    format!(
                        "parentage {} relates person {} to themselves",
                        parentage.id, parentage.parent
                    ),
                ));
            }
            if graph
                .directed_path(parentage.child, parentage.parent)
                .is_some()
            {
                issues.push(error(
                    "ancestry_cycle",
                    vec![parentage.id, parentage.parent, parentage.child],
                    format!(
                        "parentage {} places {} in an ancestry cycle with {}",
                        parentage.id, parentage.parent, parentage.child
                    ),
                ));
            }
            self.validate_age_gap(parentage, issues);
        }
    }

    fn validate_parentage_references(
        &self,
        parentage: &Parentage,
        issues: &mut Vec<ValidationIssue>,
    ) {
        if !self.persons.contains_key(&parentage.parent) {
            issues.push(missing_reference(
                parentage.id,
                parentage.parent,
                "parentage parent",
            ));
        }
        if !self.persons.contains_key(&parentage.child) {
            issues.push(missing_reference(
                parentage.id,
                parentage.child,
                "parentage child",
            ));
        }
        if let Some(union) = parentage
            .union
            .filter(|union| !self.unions.contains_key(union))
        {
            issues.push(missing_reference(parentage.id, union, "parentage union"));
        }
    }

    fn validate_age_gap(&self, parentage: &Parentage, issues: &mut Vec<ValidationIssue>) {
        let Some(parent_year) = birth_year(self, parentage.parent) else {
            return;
        };
        let Some(child_year) = birth_year(self, parentage.child) else {
            return;
        };
        if parent_year >= child_year {
            issues.push(warning(
                "age_gap",
                vec![parentage.id, parentage.parent, parentage.child],
                format!(
                    "parentage {} records parent {} born in {} as not older than child {} born in {}",
                    parentage.id, parentage.parent, parent_year, parentage.child, child_year
                ),
            ));
        }
    }

    fn validate_membership_references(&self, issues: &mut Vec<ValidationIssue>) {
        for participant in &self.union_participants {
            self.validate_union_participant(participant, issues);
        }
        for member in &self.visual_group_members {
            self.validate_visual_group_member(member, issues);
        }
        for participation in self.event_participations.values() {
            self.validate_event_participation(participation, issues);
        }
        for person in self.persons.values() {
            if let Some(media) = person
                .photo_id
                .filter(|media| !self.media.contains_key(media))
            {
                issues.push(missing_reference(person.id, media, "person photo"));
            }
        }
    }

    fn validate_union_participant(
        &self,
        participant: &UnionParticipant,
        issues: &mut Vec<ValidationIssue>,
    ) {
        if !self.unions.contains_key(&participant.union) {
            issues.push(missing_reference(
                participant.union,
                participant.union,
                "union participant union",
            ));
        }
        if !self.persons.contains_key(&participant.person) {
            issues.push(missing_reference(
                participant.union,
                participant.person,
                "union participant person",
            ));
        }
    }

    fn validate_visual_group_member(
        &self,
        member: &VisualGroupMember,
        issues: &mut Vec<ValidationIssue>,
    ) {
        if !self.visual_groups.contains_key(&member.group) {
            issues.push(missing_reference(
                member.group,
                member.group,
                "visual group member group",
            ));
        }
        if !self.persons.contains_key(&member.person) {
            issues.push(missing_reference(
                member.group,
                member.person,
                "visual group member person",
            ));
        }
    }

    fn validate_event_participation(
        &self,
        participation: &EventParticipation,
        issues: &mut Vec<ValidationIssue>,
    ) {
        if !self.events.contains_key(&participation.event) {
            issues.push(missing_reference(
                participation.event,
                participation.event,
                "event participation event",
            ));
        }
        if !self.persons.contains_key(&participation.person) {
            issues.push(missing_reference(
                participation.event,
                participation.person,
                "event participation person",
            ));
        }
    }

    fn validate_empty_unions(&self, issues: &mut Vec<ValidationIssue>) {
        for union in self.unions.keys() {
            let count = self
                .union_participants
                .iter()
                .filter(|participant| participant.union == *union)
                .map(|participant| participant.person)
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            if count == 0 {
                issues.push(error(
                    "empty_union_membership",
                    vec![*union],
                    format!("union {union} has no participants"),
                ));
            } else if count == 1 {
                issues.push(error(
                    "insufficient_union_membership",
                    vec![*union],
                    format!("union {union} requires at least two distinct participants"),
                ));
            }
        }
    }

    fn validate_keys_and_dates(&self, issues: &mut Vec<ValidationIssue>) {
        for (id, person) in &self.persons {
            validate_key(*id, person.id, "person", issues);
            validate_dates(
                *id,
                &[
                    ("person.birth", person.birth),
                    ("person.death", person.death),
                ],
                issues,
            );
            if person.birth.is_some() && person.legacy_birth_date_raw.is_some() {
                issues.push(error(
                    "conflicting_legacy_date",
                    vec![*id],
                    format!("person {id} has both typed and raw birth dates"),
                ));
            }
            if person.death.is_some() && person.legacy_death_date_raw.is_some() {
                issues.push(error(
                    "conflicting_legacy_date",
                    vec![*id],
                    format!("person {id} has both typed and raw death dates"),
                ));
            }
        }
        for (id, parentage) in &self.parentages {
            validate_key(*id, parentage.id, "parentage", issues);
            validate_dates(
                *id,
                &[
                    ("parentage.valid_from", parentage.valid_from),
                    ("parentage.valid_to", parentage.valid_to),
                ],
                issues,
            );
        }
        for (id, union) in &self.unions {
            validate_key(*id, union.id, "union", issues);
            validate_dates(
                *id,
                &[
                    ("union.started", union.started),
                    ("union.ended", union.ended),
                ],
                issues,
            );
        }
        for (id, event) in &self.events {
            validate_key(*id, event.id, "event", issues);
            validate_dates(*id, &[("event.occurred", event.occurred)], issues);
            if event.occurred.is_some() && event.legacy_date_raw.is_some() {
                issues.push(error(
                    "conflicting_legacy_date",
                    vec![*id],
                    format!("event {id} has both typed and raw dates"),
                ));
            }
        }
        for (id, group) in &self.visual_groups {
            validate_key(*id, group.id, "visual group", issues);
        }
        for (id, media) in &self.media {
            validate_key(*id, media.id, "media", issues);
        }
        for (key, participation) in &self.event_participations {
            if *key != participation.key() {
                issues.push(error(
                    "map_key_id_mismatch",
                    vec![
                        key.event,
                        key.person,
                        participation.event,
                        participation.person,
                    ],
                    "event participation key does not match payload endpoints".into(),
                ));
            }
        }
    }

    fn validate_consanguinity(&self, graph: &AncestryGraph, issues: &mut Vec<ValidationIssue>) {
        for union in self.unions.keys() {
            let mut people = self
                .union_participants
                .iter()
                .filter(|participant| participant.union == *union)
                .map(|participant| participant.person)
                .filter(|person| self.persons.contains_key(person))
                .collect::<Vec<_>>();
            people.sort_unstable();
            people.dedup();
            if let Some((left, right)) = consanguineous_pair(graph, &people) {
                issues.push(warning(
                    "consanguinity",
                    vec![*union, left, right],
                    format!(
                        "union {} has related participants {} and {}",
                        union, left, right
                    ),
                ));
            }
        }
    }
}

fn consanguineous_pair(graph: &AncestryGraph, people: &[PersonId]) -> Option<(PersonId, PersonId)> {
    for (index, left) in people.iter().enumerate() {
        let left_ancestors = graph.strict_ancestors(*left);
        for right in &people[index + 1..] {
            let right_ancestors = graph.strict_ancestors(*right);
            if left_ancestors.contains(right)
                || right_ancestors.contains(left)
                || !left_ancestors.is_disjoint(&right_ancestors)
            {
                return Some((*left, *right));
            }
        }
    }
    None
}

fn birth_year(document: &TreeDocument, person: PersonId) -> Option<i32> {
    document
        .persons
        .get(&person)
        .and_then(|person| person.birth)
        .filter(|birth| birth.validate().is_ok())
        .and_then(|birth| birth.start)
        .map(|start| start.year)
}

fn validate_key(key: uuid::Uuid, id: uuid::Uuid, entity: &str, issues: &mut Vec<ValidationIssue>) {
    if key != id {
        issues.push(error(
            "map_key_id_mismatch",
            vec![key, id],
            format!("{entity} map key {key} does not match embedded ID {id}"),
        ));
    }
}

fn validate_dates(
    id: uuid::Uuid,
    dates: &[(&str, Option<crate::domain::date::HistoricalDate>)],
    issues: &mut Vec<ValidationIssue>,
) {
    for (field, date) in dates {
        if let Some(date) = date
            && let Err(detail) = date.validate()
        {
            issues.push(error(
                "invalid_date",
                vec![id],
                format!("{id} {field}: {detail}"),
            ));
        }
    }
}

fn missing_reference(
    owner: uuid::Uuid,
    missing: uuid::Uuid,
    relationship: &str,
) -> ValidationIssue {
    error(
        "missing_reference",
        vec![owner, missing],
        format!("{relationship} references missing entity {missing}"),
    )
}

fn warning(code: &'static str, entity_ids: Vec<uuid::Uuid>, message: String) -> ValidationIssue {
    ValidationIssue {
        code,
        severity: IssueSeverity::Warning,
        entity_ids,
        message,
    }
}

fn error(code: &'static str, entity_ids: Vec<uuid::Uuid>, message: String) -> ValidationIssue {
    ValidationIssue {
        code,
        severity: IssueSeverity::Error,
        entity_ids,
        message,
    }
}
