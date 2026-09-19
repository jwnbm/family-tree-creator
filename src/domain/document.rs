use std::collections::{BTreeMap, BTreeSet};

use crate::domain::{
    Event, EventId, EventParticipation, EventParticipationKey, Media, MediaId, Parentage,
    ParentageId, Person, PersonId, Union, UnionId, UnionParticipant, VisualGroup, VisualGroupId,
    VisualGroupMember,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeSet {
    pub created: Vec<uuid::Uuid>,
    pub updated: Vec<uuid::Uuid>,
    pub deleted: Vec<uuid::Uuid>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TreeDocument {
    pub persons: BTreeMap<PersonId, Person>,
    pub parentages: BTreeMap<ParentageId, Parentage>,
    pub unions: BTreeMap<UnionId, Union>,
    pub union_participants: BTreeSet<UnionParticipant>,
    pub visual_groups: BTreeMap<VisualGroupId, VisualGroup>,
    pub visual_group_members: BTreeSet<VisualGroupMember>,
    pub events: BTreeMap<EventId, Event>,
    pub event_participations: BTreeMap<EventParticipationKey, EventParticipation>,
    pub media: BTreeMap<MediaId, Media>,
}

impl TreeDocument {
    pub fn apply(
        &mut self,
        command: crate::domain::DomainCommand,
    ) -> Result<ChangeSet, crate::domain::DomainError> {
        crate::domain::command::apply(self, command)
    }
}
