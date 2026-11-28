use super::{interaction::CanvasTarget, rendering::date};
use crate::{
    core::i18n::Language,
    domain::{
        EventLineDirection, EventParticipationKey, ParentageKind, PersonId, TreeDocument,
        UnionKind, UnionParticipant, VisualGroupMember,
    },
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn describe(
    target: CanvasTarget,
    document: &TreeDocument,
    language: Language,
) -> String {
    tooltip(target, document, language).unwrap_or_default()
}

fn tooltip(target: CanvasTarget, document: &TreeDocument, language: Language) -> Option<String> {
    let label = |ja, en| match language {
        Language::Japanese => ja,
        Language::English => en,
    };
    let person_name = |id| {
        let unnamed = label("名前未設定", "Unnamed person");
        document
            .persons
            .get(&id)
            .map_or_else(|| unnamed.into(), |person| name(&person.name, unnamed, 60))
    };
    let event_name = |value: &str| name(value, label("名称未設定のイベント", "Unnamed event"), 60);

    Some(match target {
        CanvasTarget::Person(id) => {
            let person = document.persons.get(&id)?;
            let mut text = person_name(id);
            push_line(
                &mut text,
                label("生年月日", "Birth"),
                &date(person.birth, &person.legacy_birth_date_raw),
            );
            push_line(
                &mut text,
                label("没年月日", "Death"),
                &date(person.death, &person.legacy_death_date_raw),
            );
            push_line(&mut text, "", &person.memo);
            text
        }
        CanvasTarget::Event(id) => {
            let event = document.events.get(&id)?;
            let mut text = event_name(&event.name);
            push_line(
                &mut text,
                label("日付", "Date"),
                &date(event.occurred, &event.legacy_date_raw),
            );
            push_line(&mut text, "", &event.description);
            text
        }
        CanvasTarget::Group(id) => {
            let group = document.visual_groups.get(&id)?;
            let mut text = name(
                &group.name,
                label("名称未設定のグループ", "Unnamed group"),
                60,
            );
            let members = document
                .visual_group_members
                .range(
                    VisualGroupMember {
                        group: id,
                        person: PersonId::nil(),
                    }..,
                )
                .take_while(|member| member.group == id)
                .map(|member| member.person);
            let summary = people_summary(members, person_name);
            push_line(&mut text, label("メンバー", "Members"), &summary);
            text
        }
        CanvasTarget::Parentage(id) => {
            let relation = document.parentages.get(&id)?;
            let kind = match &relation.kind {
                ParentageKind::Biological => label("実親子", "Biological"),
                ParentageKind::Adoptive => label("養子", "Adoptive"),
                ParentageKind::Foster => label("里親", "Foster"),
                ParentageKind::Step => label("継親子", "Step"),
                ParentageKind::Guardian => label("後見", "Guardian"),
                ParentageKind::Unknown => label("不詳", "Unknown"),
                ParentageKind::Custom(value) => value,
            };
            let mut text = label("親子関係", "Parent–child").to_string();
            push_line(&mut text, "", kind);
            push_line(
                &mut text,
                "",
                &format!(
                    "{} → {}",
                    person_name(relation.parent),
                    person_name(relation.child)
                ),
            );
            push_line(&mut text, "", &relation.note);
            text
        }
        CanvasTarget::Union(id) => {
            let union = document.unions.get(&id)?;
            let kind = match &union.kind {
                UnionKind::Marriage => label("婚姻", "Marriage"),
                UnionKind::Partnership => label("パートナーシップ", "Partnership"),
                UnionKind::Custom(value) => value,
            };
            let mut text = name(kind, label("パートナー関係", "Union"), 60);
            let participants = document
                .union_participants
                .range(
                    UnionParticipant {
                        union: id,
                        person: PersonId::nil(),
                    }..,
                )
                .take_while(|participant| participant.union == id)
                .map(|participant| participant.person);
            let summary = people_summary(participants, person_name);
            push_line(&mut text, "", &summary);
            push_line(&mut text, "", &union.note);
            text
        }
        CanvasTarget::Participation { event, person } => {
            let participation = document
                .event_participations
                .get(&EventParticipationKey { event, person })?;
            let event = event_name(&document.events.get(&event)?.name);
            let person = person_name(person);
            let endpoints = match participation.direction {
                EventLineDirection::Line => format!("{person} — {event}"),
                EventLineDirection::ArrowToPerson => format!("{event} → {person}"),
                EventLineDirection::ArrowToEvent => format!("{person} → {event}"),
            };
            let mut text = label("イベント参加", "Event participation").to_string();
            push_line(&mut text, "", &endpoints);
            push_line(&mut text, "", &participation.note);
            text
        }
    })
}

fn compact(value: &str, limit: usize) -> String {
    let value = value.trim();
    let overflow = value.grapheme_indices(true).nth(limit);
    let preview = overflow.map_or(value, |(offset, _)| &value[..offset]);
    let mut text = preview.split_whitespace().collect::<Vec<_>>().join(" ");
    if overflow.is_some() {
        text.push('…');
    }
    text
}

fn name(value: &str, fallback: &str, limit: usize) -> String {
    if value.trim().is_empty() {
        fallback.into()
    } else {
        compact(value, limit)
    }
}

fn push_line(text: &mut String, label: &str, value: &str) {
    let value = compact(value, 180);
    if !value.is_empty() {
        text.push('\n');
        if !label.is_empty() {
            text.push_str(label);
            text.push_str(": ");
        }
        text.push_str(&value);
    }
}

fn people_summary(
    mut people: impl Iterator<Item = PersonId>,
    person_name: impl Fn(PersonId) -> String,
) -> String {
    let mut names: Vec<_> = people
        .by_ref()
        .take(4)
        .map(|id| compact(&person_name(id), 32))
        .collect();
    let remaining = people.count();
    if remaining > 0 {
        names.push(format!("+{remaining}"));
    }
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        DomainCommand, EventDraft, EventLineDirection, ParentageKind, PersonDraft,
        VisualGroupDraft,
        date::{DateValue, HistoricalDate},
    };
    fn add(document: &mut TreeDocument, command: DomainCommand) -> crate::domain::PersonId {
        document.apply(command).unwrap().created[0]
    }

    #[test]
    fn person_tooltip_preserves_precise_and_legacy_dates() {
        let mut document = TreeDocument::default();
        let mut draft = PersonDraft::named("Aki");
        draft.birth = Some(HistoricalDate::exact(
            DateValue::year_month_day(1885, 1, 14).unwrap(),
        ));
        draft.legacy_death_date_raw = Some("昭和元年".into());
        draft.memo = "Family\nrecords".into();
        let id = add(&mut document, DomainCommand::AddPerson(draft));

        let text = describe(CanvasTarget::Person(id), &document, Language::English);

        assert!(text.starts_with("Aki\n"));
        assert!(text.contains("1885-01-14"));
        assert!(text.contains("昭和元年"));
        assert!(text.contains("Family records"));
    }

    #[test]
    fn group_tooltip_summarizes_large_memberships() {
        let mut document = TreeDocument::default();
        let group = add(
            &mut document,
            DomainCommand::AddVisualGroup(VisualGroupDraft::named("Hometown")),
        );
        for index in 0..6 {
            let person = add(
                &mut document,
                DomainCommand::AddPerson(PersonDraft::named(format!("Member {index}"))),
            );
            document
                .apply(DomainCommand::AddVisualGroupMember { group, person })
                .unwrap();
        }

        let text = describe(CanvasTarget::Group(group), &document, Language::English);

        assert!(text.starts_with("Hometown\n"));
        assert_eq!(text.matches("Member ").count(), 4);
        assert!(text.contains("+2"));
    }

    #[test]
    fn relationship_tooltips_keep_the_connection_identifiable() {
        let mut document = TreeDocument::default();
        let parent = add(
            &mut document,
            DomainCommand::AddPerson(PersonDraft::named("Parent")),
        );
        let child = add(
            &mut document,
            DomainCommand::AddPerson(PersonDraft::named("Child")),
        );
        let parentage = add(
            &mut document,
            DomainCommand::AddParentage {
                parent,
                child,
                kind: ParentageKind::Adoptive,
                note: "Court record".into(),
                union: None,
            },
        );
        let mut draft = EventDraft::named("Graduation");
        draft.description = "School ceremony".into();
        let event = add(&mut document, DomainCommand::AddEvent(draft));
        document
            .apply(DomainCommand::AddEventParticipation {
                event,
                person: child,
                direction: EventLineDirection::ArrowToPerson,
                note: "Received diploma".into(),
            })
            .unwrap();

        let text = describe(
            CanvasTarget::Parentage(parentage),
            &document,
            Language::English,
        );
        assert!(text.contains("Adoptive"));
        assert!(text.contains("Parent → Child"));
        assert!(text.contains("Court record"));

        let text = describe(
            CanvasTarget::Participation {
                event,
                person: child,
            },
            &document,
            Language::Japanese,
        );
        assert!(text.contains("Graduation → Child"));
        assert!(text.contains("Received diploma"));
    }
}
