//! Loss-aware conversion at the boundary between the legacy egui tree and the domain model.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::{
    core::tree::{EventRelationType, FamilyTree, Gender as LegacyGender, PersonDisplayMode},
    domain::{
        date::{Calendar, DatePrecision, DateQualifier, DateValue, HistoricalDate},
        Event, EventLineDirection, EventParticipation, Parentage, ParentageKind, Person, RgbColor,
        TreeDocument, Union, UnionKind, UnionParticipant, VisualGroup, VisualGroupMember,
    },
};

const LEGACY_CONVERSION_NAMESPACE: Uuid =
    Uuid::from_u128(0x09a8_1ea1_d626_53b1_9170_7012_86f0_79ec);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionIssue {
    pub code: String,
    pub entity: Uuid,
    pub field: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversionError {
    Unsupported {
        entity: &'static str,
        id: Uuid,
        field: &'static str,
        detail: String,
    },
}

impl std::fmt::Display for ConversionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported {
                entity,
                id,
                field,
                detail,
            } => write!(
                formatter,
                "legacy tree cannot represent {entity} {id} field {field}: {detail}"
            ),
        }
    }
}

impl std::error::Error for ConversionError {}

pub struct LegacyConversion;

impl LegacyConversion {
    pub fn from_tree(tree: &FamilyTree) -> (TreeDocument, Vec<ConversionIssue>) {
        let mut document = TreeDocument::default();
        let mut issues = Vec::new();

        for legacy_person in tree.persons.values() {
            let birth = import_date(
                legacy_person.birth.as_deref(),
                legacy_person.id,
                "birth",
                &mut issues,
            );
            let death = import_date(
                legacy_person.death.as_deref(),
                legacy_person.id,
                "death",
                &mut issues,
            );

            report_unrepresentable_person_fields(legacy_person, &mut issues);
            document.persons.insert(
                legacy_person.id,
                Person {
                    id: legacy_person.id,
                    name: legacy_person.name.clone(),
                    gender: import_gender(legacy_person.gender),
                    birth,
                    death,
                    memo: legacy_person.memo.clone(),
                    position: crate::domain::geometry::Point {
                        x: legacy_person.position.0,
                        y: legacy_person.position.1,
                    },
                    photo_id: None,
                },
            );
        }

        for (index, edge) in tree.edges.iter().enumerate() {
            let id = derived_id(
                "parentage",
                &format!("{index}:{}:{}:{}", edge.parent, edge.child, edge.kind),
            );
            document.parentages.insert(
                id,
                Parentage {
                    id,
                    parent: edge.parent,
                    child: edge.child,
                    kind: import_parentage_kind(&edge.kind),
                    valid_from: None,
                    valid_to: None,
                    note: String::new(),
                    union: None,
                },
            );
        }

        for spouse in &tree.spouses {
            let (first, second) = sorted_pair(spouse.person1, spouse.person2);
            let id = derived_id("union", &format!("{first}:{second}"));
            if document.unions.contains_key(&id) {
                issues.push(issue(
                    "duplicate_legacy_spouse",
                    first,
                    "spouses",
                    format!("{first}:{second}"),
                ));
                continue;
            }
            if first == second {
                issues.push(issue(
                    "invalid_legacy_spouse",
                    first,
                    "spouses",
                    first.to_string(),
                ));
            }
            document.unions.insert(
                id,
                Union {
                    id,
                    kind: UnionKind::Marriage,
                    started: None,
                    ended: None,
                    ended_reason: String::new(),
                    note: spouse.memo.clone(),
                },
            );
            document.union_participants.insert(UnionParticipant {
                union: id,
                person: first,
            });
            document.union_participants.insert(UnionParticipant {
                union: id,
                person: second,
            });
        }

        for family in &tree.families {
            if document.visual_groups.contains_key(&family.id) {
                issues.push(issue(
                    "duplicate_legacy_family",
                    family.id,
                    "families",
                    family.name.clone(),
                ));
                continue;
            }
            document.visual_groups.insert(
                family.id,
                VisualGroup {
                    id: family.id,
                    name: family.name.clone(),
                    color: family.color.map(rgb),
                },
            );
            for member in &family.members {
                if !document.visual_group_members.insert(VisualGroupMember {
                    group: family.id,
                    person: *member,
                }) {
                    issues.push(issue(
                        "duplicate_legacy_group_member",
                        family.id,
                        "members",
                        member.to_string(),
                    ));
                }
            }
        }

        for legacy_event in tree.events.values() {
            let occurred = import_date(
                legacy_event.date.as_deref(),
                legacy_event.id,
                "date",
                &mut issues,
            );
            document.events.insert(
                legacy_event.id,
                Event {
                    id: legacy_event.id,
                    name: legacy_event.name.clone(),
                    occurred,
                    description: legacy_event.description.clone(),
                    position: crate::domain::geometry::Point {
                        x: legacy_event.position.0,
                        y: legacy_event.position.1,
                    },
                    color: rgb(legacy_event.color),
                },
            );
        }

        for relation in &tree.event_relations {
            if !document.event_participations.insert(EventParticipation {
                event: relation.event,
                person: relation.person,
                direction: import_event_direction(relation.relation_type),
                note: relation.memo.clone(),
            }) {
                issues.push(issue(
                    "duplicate_legacy_event_participation",
                    relation.event,
                    "event_relations",
                    relation.person.to_string(),
                ));
            }
        }

        (document, issues)
    }

    pub fn to_tree(document: &TreeDocument) -> Result<FamilyTree, ConversionError> {
        if let Some((id, _)) = document.media.iter().next() {
            return Err(unsupported(
                "media",
                *id,
                "media",
                "legacy trees have no media store",
            ));
        }
        if let Some(member) = document
            .visual_group_members
            .iter()
            .find(|member| !document.visual_groups.contains_key(&member.group))
        {
            return Err(unsupported(
                "visual_group_member",
                member.group,
                "group",
                "memberships without a visual group",
            ));
        }
        if let Some(participant) = document
            .union_participants
            .iter()
            .find(|participant| !document.unions.contains_key(&participant.union))
        {
            return Err(unsupported(
                "union_participant",
                participant.union,
                "union",
                "participants without a union",
            ));
        }

        let mut tree = FamilyTree::default();
        for person in document.persons.values() {
            if person.gender == crate::domain::Gender::NonBinary {
                return Err(unsupported("person", person.id, "gender", "NonBinary"));
            }
            if person.photo_id.is_some() {
                return Err(unsupported(
                    "person",
                    person.id,
                    "photo_id",
                    "media references",
                ));
            }
            tree.persons.insert(
                person.id,
                crate::core::tree::Person {
                    id: person.id,
                    name: person.name.clone(),
                    gender: export_gender(person.gender),
                    birth: export_date(person.birth, "person", person.id, "birth")?,
                    memo: person.memo.clone(),
                    position: (person.position.x, person.position.y),
                    deceased: person.death.is_some(),
                    death: export_date(person.death, "person", person.id, "death")?,
                    photo_path: None,
                    display_mode: PersonDisplayMode::NameOnly,
                    photo_scale: 1.0,
                    parent_edge_bend_percent: 50.0,
                },
            );
        }

        for parentage in document.parentages.values() {
            if parentage.valid_from.is_some() {
                return Err(unsupported(
                    "parentage",
                    parentage.id,
                    "valid_from",
                    "dated parentage",
                ));
            }
            if parentage.valid_to.is_some() {
                return Err(unsupported(
                    "parentage",
                    parentage.id,
                    "valid_to",
                    "dated parentage",
                ));
            }
            if !parentage.note.is_empty() {
                return Err(unsupported(
                    "parentage",
                    parentage.id,
                    "note",
                    "parentage notes",
                ));
            }
            if parentage.union.is_some() {
                return Err(unsupported(
                    "parentage",
                    parentage.id,
                    "union",
                    "parentage-union links",
                ));
            }
            tree.edges.push(crate::core::tree::ParentChild {
                parent: parentage.parent,
                child: parentage.child,
                kind: export_parentage_kind(&parentage.kind),
            });
        }

        let mut spouse_pairs = BTreeSet::new();
        for union in document.unions.values() {
            if union.kind != UnionKind::Marriage {
                return Err(unsupported("union", union.id, "kind", "non-marriage union"));
            }
            if union.started.is_some() {
                return Err(unsupported("union", union.id, "started", "union dates"));
            }
            if union.ended.is_some() {
                return Err(unsupported("union", union.id, "ended", "union dates"));
            }
            if !union.ended_reason.is_empty() {
                return Err(unsupported(
                    "union",
                    union.id,
                    "ended_reason",
                    "union end reasons",
                ));
            }

            let participants: Vec<_> = document
                .union_participants
                .iter()
                .filter(|participant| participant.union == union.id)
                .map(|participant| participant.person)
                .collect();
            let [person1, person2] = participants.as_slice() else {
                return Err(unsupported(
                    "union",
                    union.id,
                    "participants",
                    "exactly two participants are required",
                ));
            };
            let pair = sorted_pair(*person1, *person2);
            if !spouse_pairs.insert(pair) {
                return Err(unsupported(
                    "union",
                    union.id,
                    "participants",
                    "multiple unions for the same spouse pair",
                ));
            }
            tree.spouses.push(crate::core::tree::Spouse {
                person1: *person1,
                person2: *person2,
                memo: union.note.clone(),
            });
        }

        for group in document.visual_groups.values() {
            tree.families.push(crate::core::tree::Family {
                id: group.id,
                name: group.name.clone(),
                members: document
                    .visual_group_members
                    .iter()
                    .filter(|member| member.group == group.id)
                    .map(|member| member.person)
                    .collect(),
                color: group
                    .color
                    .map(|color| (color.red, color.green, color.blue)),
            });
        }

        for event in document.events.values() {
            tree.events.insert(
                event.id,
                crate::core::tree::Event {
                    id: event.id,
                    name: event.name.clone(),
                    date: export_date(event.occurred, "event", event.id, "occurred")?,
                    description: event.description.clone(),
                    position: (event.position.x, event.position.y),
                    color: (event.color.red, event.color.green, event.color.blue),
                },
            );
        }

        for participation in &document.event_participations {
            tree.event_relations.push(crate::core::tree::EventRelation {
                event: participation.event,
                person: participation.person,
                relation_type: export_event_direction(participation.direction),
                memo: participation.note.clone(),
            });
        }

        Ok(tree)
    }
}

fn import_date(
    value: Option<&str>,
    entity: Uuid,
    field: &str,
    issues: &mut Vec<ConversionIssue>,
) -> Option<HistoricalDate> {
    let value = value?;
    match parse_legacy_date(value) {
        Ok(date) => Some(date),
        Err(()) => {
            issues.push(issue(
                "invalid_legacy_date",
                entity,
                field,
                value.to_string(),
            ));
            None
        }
    }
}

fn parse_legacy_date(value: &str) -> Result<HistoricalDate, ()> {
    let mut parts = value.rsplitn(3, '-');
    let day = parts.next().ok_or(())?.parse::<u32>().map_err(|_| ())?;
    let month = parts.next().ok_or(())?.parse::<u32>().map_err(|_| ())?;
    let year = parts.next().ok_or(())?.parse::<i32>().map_err(|_| ())?;
    let value = DateValue::year_month_day(year, month, day).map_err(|_| ())?;
    Ok(HistoricalDate::exact(value))
}

fn export_date(
    date: Option<HistoricalDate>,
    entity: &'static str,
    id: Uuid,
    field: &'static str,
) -> Result<Option<String>, ConversionError> {
    let Some(date) = date else {
        return Ok(None);
    };
    let Some(value) = date.start else {
        return Err(unsupported(entity, id, field, "unknown dates"));
    };
    if date.qualifier != DateQualifier::Exact || date.end.is_some() {
        return Err(unsupported(entity, id, field, "qualified or ranged dates"));
    }
    if date.calendar != Calendar::Unspecified {
        return Err(unsupported(entity, id, field, "calendar identifiers"));
    }
    let (Some(month), Some(day)) = (value.month, value.day) else {
        return Err(unsupported(entity, id, field, "partial dates"));
    };
    if date.precision != DatePrecision::Day {
        return Err(unsupported(
            entity,
            id,
            field,
            "inconsistent date precision",
        ));
    }
    let formatted_year = if value.year > 0 {
        format!("{:04}", value.year)
    } else {
        format!("{:+05}", value.year)
    };
    Ok(Some(format!("{formatted_year}-{month:02}-{day:02}")))
}

fn report_unrepresentable_person_fields(
    person: &crate::core::tree::Person,
    issues: &mut Vec<ConversionIssue>,
) {
    if person.deceased != person.death.is_some() {
        issues.push(issue(
            "unsupported_legacy_field",
            person.id,
            "deceased",
            person.deceased.to_string(),
        ));
    }
    if let Some(path) = person.photo_path.as_deref().filter(|path| !path.is_empty()) {
        issues.push(issue(
            "unsupported_legacy_field",
            person.id,
            "photo_path",
            path.to_string(),
        ));
    }
    if person.display_mode != PersonDisplayMode::NameOnly {
        issues.push(issue(
            "unsupported_legacy_field",
            person.id,
            "display_mode",
            format!("{:?}", person.display_mode),
        ));
    }
    if person.photo_scale != 1.0 {
        issues.push(issue(
            "unsupported_legacy_field",
            person.id,
            "photo_scale",
            person.photo_scale.to_string(),
        ));
    }
    if person.parent_edge_bend_percent != 50.0 {
        issues.push(issue(
            "unsupported_legacy_field",
            person.id,
            "parent_edge_bend_percent",
            person.parent_edge_bend_percent.to_string(),
        ));
    }
}

fn import_gender(gender: LegacyGender) -> crate::domain::Gender {
    match gender {
        LegacyGender::Male => crate::domain::Gender::Male,
        LegacyGender::Female => crate::domain::Gender::Female,
        LegacyGender::Unknown => crate::domain::Gender::Unknown,
    }
}

fn export_gender(gender: crate::domain::Gender) -> LegacyGender {
    match gender {
        crate::domain::Gender::Male => LegacyGender::Male,
        crate::domain::Gender::Female => LegacyGender::Female,
        crate::domain::Gender::Unknown | crate::domain::Gender::NonBinary => LegacyGender::Unknown,
    }
}

fn import_parentage_kind(kind: &str) -> ParentageKind {
    match kind {
        "biological" => ParentageKind::Biological,
        "adoptive" => ParentageKind::Adoptive,
        "foster" => ParentageKind::Foster,
        "step" => ParentageKind::Step,
        "guardian" => ParentageKind::Guardian,
        "unknown" => ParentageKind::Unknown,
        other => ParentageKind::Custom(other.to_string()),
    }
}

fn export_parentage_kind(kind: &ParentageKind) -> String {
    match kind {
        ParentageKind::Biological => "biological".to_string(),
        ParentageKind::Adoptive => "adoptive".to_string(),
        ParentageKind::Foster => "foster".to_string(),
        ParentageKind::Step => "step".to_string(),
        ParentageKind::Guardian => "guardian".to_string(),
        ParentageKind::Unknown => "unknown".to_string(),
        ParentageKind::Custom(kind) => kind.clone(),
    }
}

fn import_event_direction(relation: EventRelationType) -> EventLineDirection {
    match relation {
        EventRelationType::Line => EventLineDirection::Line,
        EventRelationType::ArrowToPerson => EventLineDirection::ArrowToPerson,
        EventRelationType::ArrowToEvent => EventLineDirection::ArrowToEvent,
    }
}

fn export_event_direction(direction: EventLineDirection) -> EventRelationType {
    match direction {
        EventLineDirection::Line => EventRelationType::Line,
        EventLineDirection::ArrowToPerson => EventRelationType::ArrowToPerson,
        EventLineDirection::ArrowToEvent => EventRelationType::ArrowToEvent,
    }
}

fn sorted_pair(first: Uuid, second: Uuid) -> (Uuid, Uuid) {
    if first <= second {
        (first, second)
    } else {
        (second, first)
    }
}

fn derived_id(kind: &str, value: &str) -> Uuid {
    let mut first = 0xcbf2_9ce4_8422_2325_u64;
    let mut second = 0x8422_2325_cbf2_9ce4_u64;
    for byte in LEGACY_CONVERSION_NAMESPACE
        .as_bytes()
        .iter()
        .copied()
        .chain(kind.bytes())
        .chain([b':'])
        .chain(value.bytes())
    {
        first ^= u64::from(byte);
        first = first.wrapping_mul(0x0000_0100_0000_01b3);
        second ^= u64::from(byte).rotate_left(1);
        second = second.wrapping_mul(0x9e37_79b1_85eb_ca87);
    }
    let mut bytes = [0_u8; 16];
    bytes[..8].copy_from_slice(&first.to_be_bytes());
    bytes[8..].copy_from_slice(&second.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

fn rgb((red, green, blue): (u8, u8, u8)) -> RgbColor {
    RgbColor { red, green, blue }
}

fn issue(code: &str, entity: Uuid, field: &str, value: String) -> ConversionIssue {
    ConversionIssue {
        code: code.to_string(),
        entity,
        field: field.to_string(),
        value,
    }
}

fn unsupported(
    entity: &'static str,
    id: Uuid,
    field: &'static str,
    detail: impl Into<String>,
) -> ConversionError {
    ConversionError::Unsupported {
        entity,
        id,
        field,
        detail: detail.into(),
    }
}
