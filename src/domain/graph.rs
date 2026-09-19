use std::collections::{BTreeMap, BTreeSet, VecDeque};

use petgraph::{Direction, Graph, algo::has_path_connecting, graph::NodeIndex};

use crate::domain::{DomainError, PersonId, TreeDocument};

pub(crate) struct AncestryGraph {
    graph: Graph<PersonId, ()>,
    nodes: BTreeMap<PersonId, NodeIndex>,
}

impl AncestryGraph {
    pub(crate) fn new(document: &TreeDocument) -> Self {
        let mut graph = Graph::new();
        let nodes = document
            .persons
            .keys()
            .map(|person_id| (*person_id, graph.add_node(*person_id)))
            .collect::<BTreeMap<_, _>>();

        for parentage in document.parentages.values() {
            let (Some(parent), Some(child)) =
                (nodes.get(&parentage.parent), nodes.get(&parentage.child))
            else {
                continue;
            };
            graph.add_edge(*parent, *child, ());
        }

        Self { graph, nodes }
    }

    pub(crate) fn has_directed_path(&self, from: PersonId, to: PersonId) -> bool {
        let (Some(from), Some(to)) = (self.nodes.get(&from), self.nodes.get(&to)) else {
            return false;
        };
        has_path_connecting(&self.graph, *from, *to, None)
    }

    pub(crate) fn directed_path(&self, from: PersonId, to: PersonId) -> Option<Vec<PersonId>> {
        let (Some(from), Some(to)) = (self.nodes.get(&from), self.nodes.get(&to)) else {
            return None;
        };
        if from == to {
            return Some(vec![self.graph[*from]]);
        }

        let mut queue = VecDeque::from([*from]);
        let mut predecessors = BTreeMap::new();
        let mut visited = BTreeSet::from([*from]);

        while let Some(current) = queue.pop_front() {
            for next in self.sorted_neighbors(current, Direction::Outgoing) {
                let next_index = self.nodes[&next];
                if !visited.insert(next_index) {
                    continue;
                }
                predecessors.insert(next_index, current);
                if next_index == *to {
                    return Some(self.reconstruct_path(*from, *to, &predecessors));
                }
                queue.push_back(next_index);
            }
        }
        None
    }

    pub(crate) fn strict_ancestors(&self, person: PersonId) -> BTreeSet<PersonId> {
        let Some(start) = self.nodes.get(&person).copied() else {
            return BTreeSet::new();
        };
        let mut ancestors = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        let mut visited = BTreeSet::from([start]);

        while let Some(current) = queue.pop_front() {
            for ancestor in self.sorted_neighbors(current, Direction::Incoming) {
                let ancestor_index = self.nodes[&ancestor];
                if !visited.insert(ancestor_index) {
                    continue;
                }
                ancestors.insert(ancestor);
                queue.push_back(ancestor_index);
            }
        }
        ancestors.remove(&person);
        ancestors
    }

    pub(crate) fn all_simple_undirected_paths(
        &self,
        from: PersonId,
        to: PersonId,
    ) -> Vec<Vec<PersonId>> {
        let (Some(from), Some(to)) = (self.nodes.get(&from), self.nodes.get(&to)) else {
            return Vec::new();
        };
        let mut paths = Vec::new();
        let mut path = vec![*from];
        let mut visited = BTreeSet::from([*from]);
        self.collect_simple_paths(*from, *to, &mut path, &mut visited, &mut paths);
        paths.sort();
        paths.dedup();
        paths
    }

    fn collect_simple_paths(
        &self,
        current: NodeIndex,
        target: NodeIndex,
        path: &mut Vec<NodeIndex>,
        visited: &mut BTreeSet<NodeIndex>,
        paths: &mut Vec<Vec<PersonId>>,
    ) {
        if current == target {
            paths.push(path.iter().map(|index| self.graph[*index]).collect());
            return;
        }

        for neighbor in self.sorted_undirected_neighbors(current) {
            let neighbor_index = self.nodes[&neighbor];
            if !visited.insert(neighbor_index) {
                continue;
            }
            path.push(neighbor_index);
            self.collect_simple_paths(neighbor_index, target, path, visited, paths);
            path.pop();
            visited.remove(&neighbor_index);
        }
    }

    fn sorted_neighbors(&self, index: NodeIndex, direction: Direction) -> Vec<PersonId> {
        let mut people = self
            .graph
            .neighbors_directed(index, direction)
            .map(|neighbor| self.graph[neighbor])
            .collect::<Vec<_>>();
        people.sort_unstable();
        people.dedup();
        people
    }

    fn sorted_undirected_neighbors(&self, index: NodeIndex) -> Vec<PersonId> {
        let mut people = self
            .graph
            .neighbors_undirected(index)
            .map(|neighbor| self.graph[neighbor])
            .collect::<Vec<_>>();
        people.sort_unstable();
        people.dedup();
        people
    }

    fn reconstruct_path(
        &self,
        from: NodeIndex,
        to: NodeIndex,
        predecessors: &BTreeMap<NodeIndex, NodeIndex>,
    ) -> Vec<PersonId> {
        let mut path = vec![to];
        let mut current = to;
        while current != from {
            current = predecessors[&current];
            path.push(current);
        }
        path.reverse();
        path.into_iter().map(|index| self.graph[index]).collect()
    }
}

impl TreeDocument {
    pub fn would_create_ancestry_cycle(&self, parent: PersonId, child: PersonId) -> bool {
        AncestryGraph::new(self).has_directed_path(child, parent)
    }

    pub fn check_parentage(&self, parent: PersonId, child: PersonId) -> Result<(), DomainError> {
        if !self.persons.contains_key(&parent) {
            return Err(DomainError::MissingEntity {
                entity: "person",
                id: parent,
            });
        }
        if !self.persons.contains_key(&child) {
            return Err(DomainError::MissingEntity {
                entity: "person",
                id: child,
            });
        }
        if parent == child {
            return Err(DomainError::SelfParentage { person: parent });
        }

        let graph = AncestryGraph::new(self);
        if let Some(path) = graph.directed_path(child, parent) {
            return Err(DomainError::AncestryCycle {
                parent,
                child,
                path,
            });
        }
        Ok(())
    }

    pub fn relationship_paths(&self, from: PersonId, to: PersonId) -> Vec<Vec<PersonId>> {
        AncestryGraph::new(self).all_simple_undirected_paths(from, to)
    }

    pub fn common_ancestors(&self, left: PersonId, right: PersonId) -> Vec<PersonId> {
        if !self.persons.contains_key(&left) || !self.persons.contains_key(&right) {
            return Vec::new();
        }
        let graph = AncestryGraph::new(self);
        graph
            .strict_ancestors(left)
            .intersection(&graph.strict_ancestors(right))
            .copied()
            .collect()
    }
}
