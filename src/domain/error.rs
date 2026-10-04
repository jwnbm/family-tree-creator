use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    AmbiguousEntityId {
        id: Uuid,
    },
    InvalidPosition {
        id: Uuid,
    },
    InvalidDate {
        field: &'static str,
        detail: &'static str,
    },
    MissingEntity {
        entity: &'static str,
        id: Uuid,
    },
    DuplicateRelation {
        relation: &'static str,
    },
    SelfParentage {
        person: Uuid,
    },
    AncestryCycle {
        parent: Uuid,
        child: Uuid,
        path: Vec<Uuid>,
    },
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AmbiguousEntityId { id } => write!(formatter, "ambiguous person/event ID {id}"),
            Self::InvalidPosition { id } => write!(formatter, "non-finite position for {id}"),
            Self::InvalidDate { field, detail } => write!(formatter, "invalid {field}: {detail}"),
            Self::MissingEntity { entity, id } => write!(formatter, "missing {entity} {id}"),
            Self::DuplicateRelation { relation } => write!(formatter, "duplicate {relation}"),
            Self::SelfParentage { person } => {
                write!(formatter, "a person cannot parent themselves: {person}")
            }
            Self::AncestryCycle {
                parent,
                child,
                path,
            } => write!(
                formatter,
                "parentage {parent} -> {child} creates an ancestry cycle through {}",
                path.iter()
                    .map(Uuid::to_string)
                    .collect::<Vec<_>>()
                    .join(" -> ")
            ),
        }
    }
}

impl std::error::Error for DomainError {}
