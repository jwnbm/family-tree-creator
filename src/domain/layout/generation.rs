use std::collections::{BTreeMap, VecDeque};

use crate::domain::{DomainError, PersonId, TreeDocument};

/// Minimum ancestry distance from any root, matching the legacy layout.
/// Each identity appears once, including disconnected people.
pub fn assign_generations(
    document: &TreeDocument,
) -> Result<BTreeMap<PersonId, usize>, DomainError> {
    let mut incoming: BTreeMap<_, usize> = document.persons.keys().map(|id| (*id, 0)).collect();
    let mut children: BTreeMap<PersonId, Vec<PersonId>> = BTreeMap::new();
    for relation in document.parentages.values() {
        for id in [relation.parent, relation.child] {
            if !incoming.contains_key(&id) {
                return Err(DomainError::MissingEntity {
                    entity: "person",
                    id,
                });
            }
        }
        *incoming.get_mut(&relation.child).unwrap() += 1;
        children
            .entry(relation.parent)
            .or_default()
            .push(relation.child);
    }
    let mut generations = BTreeMap::new();
    let mut queue = VecDeque::new();
    for (&id, &count) in &incoming {
        if count == 0 {
            generations.insert(id, 0);
            queue.push_back(id);
        }
    }
    let mut visited = 0;
    while let Some(parent) = queue.pop_front() {
        visited += 1;
        let next_generation = generations[&parent] + 1;
        for &child in children.get(&parent).into_iter().flatten() {
            generations
                .entry(child)
                .and_modify(|g| *g = (*g).min(next_generation))
                .or_insert(next_generation);
            let count = incoming.get_mut(&child).unwrap();
            *count -= 1;
            if *count == 0 {
                queue.push_back(child);
            }
        }
    }
    if visited != document.persons.len() {
        // An unprocessed component contains a cycle. Reuse domain validation
        // to provide its concrete offending identities and ancestry path.
        for relation in document.parentages.values() {
            if incoming[&relation.parent] > 0 && incoming[&relation.child] > 0 {
                document.check_parentage(relation.parent, relation.child)?;
            }
        }
        unreachable!("a finite graph rejected by topological traversal contains a cycle");
    }
    Ok(generations)
}
