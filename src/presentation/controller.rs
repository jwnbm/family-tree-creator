use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use slint::{ComponentHandle, Weak};
use thiserror::Error;

use crate::{
    application::{
        AppSettings, AppSettingsError, DocumentRepository, DocumentSession, SettingsLocations,
        ThemePreset,
    },
    core::i18n::Language,
};

use super::{AppSettings as SlintAppSettings, MainWindow};

/// Workbench colors represented independently of the Slint runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub canvas_background: (u8, u8, u8),
    pub chrome_background: (u8, u8, u8),
    pub panel_background: (u8, u8, u8),
    pub inspector_background: (u8, u8, u8),
    pub status_background: (u8, u8, u8),
    pub border: (u8, u8, u8),
    pub foreground: (u8, u8, u8),
    pub chrome_foreground: (u8, u8, u8),
    pub accent: (u8, u8, u8),
    pub accent_foreground: (u8, u8, u8),
    pub control_hover_background: (u8, u8, u8),
    pub control_pressed_background: (u8, u8, u8),
    pub primary_hover_background: (u8, u8, u8),
    pub primary_pressed_background: (u8, u8, u8),
    pub focus_ring: (u8, u8, u8),
}

const DEFAULT_PALETTE: ThemePalette = ThemePalette {
    canvas_background: (248, 250, 252),
    chrome_background: (244, 246, 248),
    panel_background: (244, 246, 248),
    inspector_background: (255, 255, 255),
    status_background: (244, 246, 248),
    border: (206, 214, 223),
    foreground: (32, 45, 60),
    chrome_foreground: (32, 45, 60),
    accent: (22, 93, 203),
    accent_foreground: (255, 255, 255),
    control_hover_background: (234, 242, 255),
    control_pressed_background: (234, 242, 255),
    primary_hover_background: (0, 75, 159),
    primary_pressed_background: (0, 58, 124),
    focus_ring: (17, 17, 17),
};

const HIGH_CONTRAST_PALETTE: ThemePalette = ThemePalette {
    canvas_background: (0, 0, 0),
    chrome_background: (0, 0, 0),
    panel_background: (0, 0, 0),
    inspector_background: (0, 0, 0),
    status_background: (0, 0, 0),
    border: (255, 255, 255),
    foreground: (255, 255, 255),
    chrome_foreground: (255, 255, 255),
    accent: (255, 255, 0),
    accent_foreground: (0, 0, 0),
    control_hover_background: (26, 26, 26),
    control_pressed_background: (51, 51, 51),
    primary_hover_background: (255, 255, 102),
    primary_pressed_background: (230, 230, 0),
    focus_ring: (0, 95, 204),
};

const DARK_PALETTE: ThemePalette = ThemePalette {
    canvas_background: (24, 34, 45),
    chrome_background: (28, 38, 50),
    panel_background: (28, 38, 50),
    inspector_background: (34, 45, 58),
    status_background: (28, 38, 50),
    border: (67, 81, 100),
    foreground: (228, 235, 244),
    chrome_foreground: (228, 235, 244),
    accent: (38, 107, 211),
    accent_foreground: (255, 255, 255),
    control_hover_background: (38, 63, 95),
    control_pressed_background: (38, 63, 95),
    primary_hover_background: (32, 92, 184),
    primary_pressed_background: (23, 72, 152),
    focus_ring: (255, 255, 255),
};

/// GUI-ready application settings, normalized before they reach Slint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlintSettings {
    pub language_key: &'static str,
    pub grid_size: f32,
    pub show_grid: bool,
    pub snap: bool,
    pub name_writing_mode: i32,
    pub palette: ThemePalette,
}

impl From<&AppSettings> for SlintSettings {
    fn from(settings: &AppSettings) -> Self {
        let settings = settings.normalized();
        Self {
            language_key: settings.bundled_language_key(),
            grid_size: settings.grid_size,
            show_grid: settings.show_grid,
            snap: settings.snap,
            name_writing_mode: match settings.name_writing_mode {
                crate::domain::WritingMode::Horizontal => 0,
                crate::domain::WritingMode::Vertical => 1,
            },
            palette: match settings.node_color_theme {
                ThemePreset::Default => DEFAULT_PALETTE,
                ThemePreset::Dark => DARK_PALETTE,
                ThemePreset::HighContrast => HIGH_CONTRAST_PALETTE,
            },
        }
    }
}

#[derive(Debug, Error)]
pub enum SettingsChangeError {
    #[error("unsupported bundled language key: {0}")]
    UnsupportedLanguage(String),
    #[error("failed to select bundled translation: {0}")]
    Translation(#[source] slint::SelectBundledTranslationError),
    #[error("failed to load settings: {0}")]
    Load(#[source] AppSettingsError),
    #[error("failed to persist settings after applying the runtime change: {0}")]
    Persistence(#[source] AppSettingsError),
}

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

    pub(super) fn navigation_index(self) -> i32 {
        match self {
            Self::People => 0,
            Self::Relationships => 1,
            Self::Groups => 2,
            Self::Events => 3,
            Self::Settings => 4,
            Self::Logs => 5,
        }
    }
}

/// Read-only session state and workbench bindings for the Slint shell.
pub struct AppController<R> {
    pub(super) history_state: Rc<RefCell<super::history_controller::HistoryState>>,
    pub(super) files: Rc<RefCell<super::file_actions::FileState>>,
    pub(super) operation_log: super::OperationLog,
    pub(super) session: Rc<RefCell<DocumentSession<R>>>,
    pub(super) people_state: Rc<RefCell<super::people_controller::PeopleState>>,
    pub(super) people_model: super::PersonListModel,
    pub(super) workbench_state: super::workbench::SharedWorkbench,
    pub(super) relationship_state: Rc<RefCell<super::relationship_editor::RelationshipState>>,
    pub(super) content_state: Rc<RefCell<super::content_controller::ContentState>>,
    pub(super) canvas_state: Rc<RefCell<super::canvas::bindings::CanvasState>>,
    active_section: Rc<Cell<Section>>,
    pub(super) settings: Rc<RefCell<AppSettings>>,
    settings_locations: Option<Rc<SettingsLocations>>,
    pub(super) window: Rc<RefCell<Option<Weak<MainWindow>>>>,
}

impl<R> Clone for AppController<R> {
    fn clone(&self) -> Self {
        Self {
            history_state: self.history_state.clone(),
            files: self.files.clone(),
            operation_log: self.operation_log.clone(),
            session: self.session.clone(),
            people_state: self.people_state.clone(),
            people_model: self.people_model.clone(),
            workbench_state: self.workbench_state.clone(),
            relationship_state: self.relationship_state.clone(),
            content_state: self.content_state.clone(),
            canvas_state: self.canvas_state.clone(),
            active_section: self.active_section.clone(),
            settings: self.settings.clone(),
            settings_locations: self.settings_locations.clone(),
            window: self.window.clone(),
        }
    }
}

impl<R: DocumentRepository> AppController<R> {
    pub fn new(session: DocumentSession<R>) -> Self {
        let people_model = super::PersonListModel::new(session.document());
        Self {
            history_state: Default::default(),
            files: Default::default(),
            operation_log: Default::default(),
            session: Rc::new(RefCell::new(session)),
            people_state: Default::default(),
            people_model,
            workbench_state: Default::default(),
            relationship_state: Default::default(),
            content_state: Default::default(),
            canvas_state: Default::default(),
            active_section: Rc::new(Cell::new(Section::People)),
            settings: Rc::new(RefCell::new(AppSettings::default())),
            settings_locations: None,
            window: Rc::new(RefCell::new(None)),
        }
    }

    /// Overrides settings storage without mutating process environment (also useful for portable setups).
    pub fn with_settings_locations(mut self, locations: SettingsLocations) -> Self {
        self.settings_locations = Some(Rc::new(locations));
        self
    }

    fn save_settings(&self, settings: &AppSettings) -> Result<(), AppSettingsError> {
        match &self.settings_locations {
            Some(locations) => settings.save_to_locations(locations),
            None => settings.save_to_default_path(),
        }
    }

    pub(super) fn persist_settings(&self) {
        let result = self.save_settings(&self.settings.borrow());
        match result {
            Ok(()) => {
                if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
                    window.set_settings_error("".into());
                }
            }
            Err(error) => self.report_settings_error(&SettingsChangeError::Persistence(error)),
        }
    }

    pub fn person_count(&self) -> usize {
        self.session.borrow().document().persons.len()
    }

    pub fn is_dirty(&self) -> bool {
        self.session.borrow().is_dirty()
    }

    pub fn active_section(&self) -> Section {
        self.active_section.get()
    }

    /// Returns false for an unknown index or a pending unsaved-draft decision.
    /// When a window is bound, this is also the single programmatic UI update path.
    pub fn select_navigation_index(&self, index: i32) -> bool {
        if Section::from_navigation_index(index).is_none() {
            return false;
        }
        if index == Section::Settings.navigation_index() {
            if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
                if window.get_modal_active() {
                    return false;
                }
                window.set_settings_visible(true);
                return true;
            }
            return false;
        }
        self.request_navigation(index)
    }
    pub(super) fn set_navigation_index(&self, index: i32) -> bool {
        let Some(section) = Section::from_navigation_index(index) else {
            return false;
        };
        self.active_section.set(section);
        self.update_section_in_window(section);
        true
    }

    /// Loads settings after a window exists, because Slint bundled translations require it.
    pub fn load_settings_from_default_path(&self) -> Result<(), SettingsChangeError> {
        let settings = match &self.settings_locations {
            Some(locations) => AppSettings::load_or_create_from_locations(locations),
            None => AppSettings::load_or_create_from_default_path(),
        }
        .map_err(SettingsChangeError::Load)?;
        self.apply_loaded_settings(settings)
    }

    /// Connects navigation and settings callbacks without retaining the window beyond its lifetime.
    pub fn bind(&self, window: &MainWindow)
    where
        R: 'static,
    {
        *self.window.borrow_mut() = Some(window.as_weak());
        self.update_section_in_window(self.active_section.get());
        self.apply_settings_to_window();

        self.bind_people(window);
        self.bind_relationships(window);
        self.bind_content(window);
        self.bind_files(window);
        self.bind_history(window);
        self.bind_canvas(window);
        self.bind_workbench(window);
        let c = self.clone();
        window.on_dark_selected(move |dark| {
            c.settings.borrow_mut().node_color_theme = if dark {
                ThemePreset::Dark
            } else {
                ThemePreset::Default
            };
            c.apply_settings_to_window();
            c.persist_settings();
        });

        let controller = self.clone();
        window.on_name_writing_mode_selected(move |index| {
            let mode = match index {
                0 => crate::domain::WritingMode::Horizontal,
                1 => crate::domain::WritingMode::Vertical,
                _ => return,
            };
            controller.settings.borrow_mut().name_writing_mode = mode;
            controller.apply_settings_to_window();
            controller.sync_canvas();
            controller.persist_settings();
        });

        let controller = self.clone();
        window.on_navigation_selected(move |index| {
            controller.select_navigation_index(index);
        });

        let settings = Rc::clone(&self.settings);
        let weak_window = window.as_weak();
        let relationship_controller = self.clone();
        window.on_language_selected(move |language_key| {
            let result = change_language_with(
                &settings,
                language_key.as_str(),
                |key| {
                    slint::select_bundled_translation(key).map_err(SettingsChangeError::Translation)
                },
                |configured| relationship_controller.save_settings(configured),
            );
            if let Some(window) = weak_window.upgrade() {
                match result {
                    Ok(()) => window.set_settings_error("".into()),
                    Err(error) => relationship_controller.report_settings_error(&error),
                }
            }
            relationship_controller.sync_relationships();
            relationship_controller.sync_workbench();
            relationship_controller.sync_canvas();
        });

        let settings = Rc::clone(&self.settings);
        let weak_window = window.as_weak();
        let controller = self.clone();
        window.on_theme_selected(move |high_contrast| {
            let configured = {
                let mut configured = settings.borrow_mut();
                configured.node_color_theme = if high_contrast {
                    ThemePreset::HighContrast
                } else {
                    ThemePreset::Default
                };
                *configured
            };
            let mapped = SlintSettings::from(&configured);
            if let Some(window) = weak_window.upgrade() {
                apply_slint_settings(&window, mapped);
                match controller.save_settings(&configured) {
                    Ok(()) => window.set_settings_error("".into()),
                    Err(error) => {
                        controller.report_settings_error(&SettingsChangeError::Persistence(error))
                    }
                }
            }
        });
    }

    fn apply_loaded_settings(&self, settings: AppSettings) -> Result<(), SettingsChangeError> {
        slint::select_bundled_translation(settings.bundled_language_key())
            .map_err(SettingsChangeError::Translation)?;
        *self.settings.borrow_mut() = settings.normalized();
        self.apply_settings_to_window();
        self.sync_relationships();
        self.sync_canvas();
        Ok(())
    }

    fn apply_settings_to_window(&self) {
        let mapped = SlintSettings::from(&*self.settings.borrow());
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            apply_slint_settings(&window, mapped);
        }
        let mut canvas = self.canvas_state.borrow_mut();
        canvas.interaction.set_grid_size(mapped.grid_size);
        canvas.interaction.show_grid = mapped.show_grid;
        canvas.interaction.snap = mapped.snap;
    }

    fn update_section_in_window(&self, section: Section) {
        if let Some(window) = self.window.borrow().as_ref().and_then(Weak::upgrade) {
            window.set_selected_section(section.navigation_index());
            if section.navigation_index() != 0 {
                window.set_timeline_view(false);
            }
            if section.navigation_index() < 4 {
                window.set_focus_canvas(false);
            }
        }
    }
}

fn change_language_with(
    settings: &RefCell<AppSettings>,
    language_key: &str,
    select_translation: impl FnOnce(&str) -> Result<(), SettingsChangeError>,
    persist: impl FnOnce(&AppSettings) -> Result<(), AppSettingsError>,
) -> Result<(), SettingsChangeError> {
    let language = match language_key {
        "ja" => Language::Japanese,
        "en" => Language::English,
        _ => {
            return Err(SettingsChangeError::UnsupportedLanguage(
                language_key.to_owned(),
            ));
        }
    };
    select_translation(language_key)?;
    let mut configured = settings.borrow_mut();
    configured.language = language;
    persist(&configured).map_err(SettingsChangeError::Persistence)
}

fn apply_slint_settings(window: &MainWindow, settings: SlintSettings) {
    let global = window.global::<SlintAppSettings>();
    global.set_dark_mode(settings.palette == DARK_PALETTE);
    global.set_alive_color(if settings.palette == HIGH_CONTRAST_PALETTE {
        color(settings.palette.accent)
    } else if settings.palette == DARK_PALETTE {
        color((100, 184, 153))
    } else {
        color((53, 126, 104))
    });
    global.set_grid_size(settings.grid_size);
    global.set_show_grid(settings.show_grid);
    global.set_name_writing_mode(settings.name_writing_mode);
    window.set_canvas_snap(settings.snap);
    global.set_canvas_background(color(settings.palette.canvas_background));
    global.set_chrome_background(color(settings.palette.chrome_background));
    global.set_panel_background(color(settings.palette.panel_background));
    global.set_inspector_background(color(settings.palette.inspector_background));
    global.set_status_background(color(settings.palette.status_background));
    global.set_border_color(color(settings.palette.border));
    global.set_foreground(color(settings.palette.foreground));
    global.set_chrome_foreground(color(settings.palette.chrome_foreground));
    global.set_accent(color(settings.palette.accent));
    global.set_accent_foreground(color(settings.palette.accent_foreground));
    global.set_control_hover_background(color(settings.palette.control_hover_background));
    global.set_control_pressed_background(color(settings.palette.control_pressed_background));
    global.set_primary_hover_background(color(settings.palette.primary_hover_background));
    global.set_primary_pressed_background(color(settings.palette.primary_pressed_background));
    global.set_focus_ring(color(settings.palette.focus_ring));
}

fn color((red, green, blue): (u8, u8, u8)) -> slint::Color {
    slint::Color::from_rgb_u8(red, green, blue)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;
    use std::path::PathBuf;

    use crate::{application::AppSettings, core::i18n::Language};

    use super::{AppSettingsError, SettingsChangeError, change_language_with};

    #[test]
    fn language_runtime_change_remains_applied_when_persistence_fails() {
        let settings = RefCell::new(AppSettings::default());

        let error = change_language_with(
            &settings,
            "en",
            |_| Ok(()),
            |_| {
                Err(AppSettingsError::Write {
                    path: PathBuf::from("settings.toml"),
                    source: io::Error::other("read-only test location"),
                })
            },
        )
        .unwrap_err();

        assert_eq!(settings.borrow().language, Language::English);
        assert!(matches!(error, SettingsChangeError::Persistence(_)));
    }
}
