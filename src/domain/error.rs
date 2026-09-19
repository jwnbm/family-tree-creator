use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    MissingEntity { entity: &'static str, id: Uuid },
    DuplicateRelation { relation: &'static str },
    SelfParentage { person: Uuid },
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingEntity { entity, id } => write!(formatter, "missing {entity} {id}"),
            Self::DuplicateRelation { relation } => write!(formatter, "duplicate {relation}"),
            Self::SelfParentage { person } => {
                write!(formatter, "a person cannot parent themselves: {person}")
            }
        }
    }
}

impl std::error::Error for DomainError {}
