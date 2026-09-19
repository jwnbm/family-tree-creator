use std::{cell::Cell, rc::Rc};

use slint::ComponentHandle;

use crate::application::{DocumentRepository, DocumentSession};

use super::MainWindow;

/// The workbench area currently selected in the shell navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    People,
    Relationships,
    Groups,
    Events,
    Settings,
    Logs,
}

impl Section {
    fn from_navigation_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::People),
            1 => Some(Self::Relationships),
            2 => Some(Self::Groups),
            3 => Some(Self::Events),
            4 => Some(Self::Settings),
            5 => Some(Self::Logs),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::People => "People",
            Self::Relationships => "Relationships",
            Self::Groups => "Groups",
            Self::Events => "Events",
            Self::Settings => "Settings",
            Self::Logs => "Logs",
        }
    }
}

/// Read-only session state and shell-navigation binding for the Slint workbench.
pub struct AppController<R> {
    session: DocumentSession<R>,
    active_section: Rc<Cell<Section>>,
}

impl<R: DocumentRepository> AppController<R> {
    pub fn new(session: DocumentSession<R>) -> Self {
        Self {
            session,
            active_section: Rc::new(Cell::new(Section::People)),
        }
    }

    pub fn person_count(&self) -> usize {
        self.session.document().persons.len()
    }

    pub fn is_dirty(&self) -> bool {
        self.session.is_dirty()
    }

    pub fn active_section(&self) -> Section {
        self.active_section.get()
    }

    /// Maps a navigation index to a section, returning false for an unknown index.
    pub fn select_navigation_index(&self, index: i32) -> bool {
        Self::update_active_section(&self.active_section, index).is_some()
    }

    /// Connects shell navigation without retaining the window beyond its lifetime.
    pub fn bind(&self, window: &MainWindow) {
        let active_section = Rc::clone(&self.active_section);
        let weak_window = window.as_weak();

        window.on_navigation_selected(move |index| {
            let Some(section) = Self::update_active_section(&active_section, index) else {
                return;
            };

            if let Some(window) = weak_window.upgrade() {
                window.set_active_section_label(section.label().into());
                window.set_status_message(format!("{} selected", section.label()).into());
            }
        });
    }

    fn update_active_section(active_section: &Cell<Section>, index: i32) -> Option<Section> {
        let section = Section::from_navigation_index(index)?;
        active_section.set(section);
        Some(section)
    }
}
