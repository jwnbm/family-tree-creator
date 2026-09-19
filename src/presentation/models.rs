use super::PersonRowVm;
use crate::domain::{Person, PersonId, TreeDocument};
use slint::{Model, ModelRc, VecModel};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

/// UUID ascending order is independent of editable names. Renaming never moves a row.
/// Shared with Slint on its event-loop thread; clones retain the same model and index.
#[derive(Clone)]
pub struct PersonListModel {
    rows: Rc<VecModel<PersonRowVm>>,
    index: Rc<RefCell<BTreeMap<PersonId, usize>>>,
}

impl PersonListModel {
    pub fn new(document: &TreeDocument) -> Self {
        Self {
            rows: Rc::new(VecModel::from(
                document.persons.values().map(row).collect::<Vec<_>>(),
            )),
            index: Rc::new(RefCell::new(
                document
                    .persons
                    .keys()
                    .enumerate()
                    .map(|(n, id)| (*id, n))
                    .collect(),
            )),
        }
    }
    pub fn model(&self) -> ModelRc<PersonRowVm> {
        self.rows.clone().into()
    }
    pub fn row_for(&self, id: PersonId) -> Option<usize> {
        self.index.borrow().get(&id).copied()
    }
    pub fn upsert(&self, person: &Person) {
        if let Some(index) = self.row_for(person.id) {
            self.rows.set_row_data(index, row(person));
        } else {
            let position = self.index.borrow().range(..person.id).count();
            // Update the index before notifying observers, which may synchronously read it.
            {
                let mut index = self.index.borrow_mut();
                for offset in index.values_mut() {
                    if *offset >= position {
                        *offset += 1;
                    }
                }
                index.insert(person.id, position);
            }
            self.rows.insert(position, row(person));
        }
    }
    pub fn remove(&self, id: PersonId) {
        let position = self.index.borrow_mut().remove(&id);
        if let Some(position) = position {
            for offset in self.index.borrow_mut().values_mut() {
                if *offset > position {
                    *offset -= 1;
                }
            }
            self.rows.remove(position);
        }
    }
}
fn row(person: &Person) -> PersonRowVm {
    PersonRowVm {
        id: person.id.to_string().into(),
        name: person.name.clone().into(),
    }
}
