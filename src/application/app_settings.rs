use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::core::i18n::Language;
use crate::domain::WritingMode;

const LEGACY_SETTINGS_DIR_NAME: &str = ".family-tree-creator";
const CANONICAL_SETTINGS_DIR_NAME: &str = "FamilyTreeCreator";
const SETTINGS_FILE_NAME: &str = "settings.toml";
pub(crate) const MIN_GRID_SIZE: f32 = 10.0;
pub(crate) const MAX_GRID_SIZE: f32 = 200.0;
pub(crate) const DEFAULT_GRID_SIZE: f32 = 10.0;

/// The color treatment used for the canvas and workbench chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    Default,
    Dark,
    HighContrast,
}

/// Explicit filesystem inputs used for settings resolution.
///
/// Keeping these inputs separate from process environment and current directory makes
/// path behavior deterministic and safe to exercise in concurrent tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsLocations {
    appdata: Option<PathBuf>,
    current_dir: PathBuf,
}

impl SettingsLocations {
    pub fn new(appdata: Option<PathBuf>, current_dir: PathBuf) -> Self {
        Self {
            appdata,
            current_dir,
        }
    }

    pub fn settings_path(&self) -> PathBuf {
        match &self.appdata {
            Some(appdata) => appdata
                .join(CANONICAL_SETTINGS_DIR_NAME)
                .join(SETTINGS_FILE_NAME),
            None => self.legacy_path(),
        }
    }

    pub fn legacy_path(&self) -> PathBuf {
        self.current_dir
            .join(LEGACY_SETTINGS_DIR_NAME)
            .join(SETTINGS_FILE_NAME)
    }

    fn uses_canonical_path(&self) -> bool {
        self.appdata.is_some()
    }
}

#[derive(Debug, Error)]
pub enum AppSettingsError {
    #[error("failed to determine the current directory: {source}")]
    CurrentDirectory {
        #[source]
        source: std::io::Error,
    },
    #[error("failed to create settings directory {path}: {source}")]
    CreateDirectory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to read settings file {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to write settings file {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to serialize settings: {source}")]
    Serialize {
        #[source]
        source: toml::ser::Error,
    },
    #[error("failed to parse settings file {path}: {source}")]
    Deserialize {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    pub language: Language,
    pub show_grid: bool,
    pub grid_size: f32,
    pub node_color_theme: ThemePreset,
    #[serde(default)]
    pub snap: bool,
    #[serde(default)]
    pub name_writing_mode: WritingMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::Japanese,
            show_grid: true,
            grid_size: DEFAULT_GRID_SIZE,
            node_color_theme: ThemePreset::Default,
            snap: false,
            name_writing_mode: WritingMode::Horizontal,
        }
    }
}

impl AppSettings {
    pub fn load_or_create_from_default_path() -> Result<Self, AppSettingsError> {
        Self::load_or_create_from_locations(&default_locations()?)
    }

    pub fn load_or_create_from_locations(
        locations: &SettingsLocations,
    ) -> Result<Self, AppSettingsError> {
        if let Some(settings) = Self::load_from_locations(locations)? {
            return Ok(settings);
        }
        let settings = Self::default();
        settings.save_to_locations(locations)?;
        Ok(settings)
    }

    pub fn load_from_default_path() -> Result<Option<Self>, AppSettingsError> {
        Self::load_from_locations(&default_locations()?)
    }

    pub fn load_from_locations(
        locations: &SettingsLocations,
    ) -> Result<Option<Self>, AppSettingsError> {
        let settings_path = locations.settings_path();
        if settings_path.exists() {
            return read_settings(&settings_path).map(Some);
        }

        let legacy_path = locations.legacy_path();
        if locations.uses_canonical_path() && legacy_path.exists() {
            let settings = read_settings(&legacy_path)?;
            settings.save_to_locations(locations)?;
            return Ok(Some(settings));
        }

        Ok(None)
    }

    pub fn save_to_default_path(&self) -> Result<(), AppSettingsError> {
        self.save_to_locations(&default_locations()?)
    }

    pub fn save_to_locations(&self, locations: &SettingsLocations) -> Result<(), AppSettingsError> {
        let settings = self.normalized();
        write_settings(&locations.settings_path(), &settings)
    }

    pub fn normalized(mut self) -> Self {
        self.grid_size = if self.grid_size.is_finite() {
            self.grid_size.clamp(MIN_GRID_SIZE, MAX_GRID_SIZE)
        } else {
            DEFAULT_GRID_SIZE
        };
        self
    }

    pub fn bundled_language_key(self) -> &'static str {
        match self.language {
            Language::Japanese => "ja",
            Language::English => "en",
        }
    }
}

fn default_locations() -> Result<SettingsLocations, AppSettingsError> {
    let current_dir =
        env::current_dir().map_err(|source| AppSettingsError::CurrentDirectory { source })?;
    Ok(SettingsLocations::new(
        env::var_os("APPDATA").map(PathBuf::from),
        current_dir,
    ))
}

fn read_settings(path: &Path) -> Result<AppSettings, AppSettingsError> {
    let content = fs::read_to_string(path).map_err(|source| AppSettingsError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str::<AppSettings>(&content)
        .map(AppSettings::normalized)
        .map_err(|source| AppSettingsError::Deserialize {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
}

fn write_settings(path: &Path, settings: &AppSettings) -> Result<(), AppSettingsError> {
    let directory = path
        .parent()
        .expect("settings file path always has a parent");
    fs::create_dir_all(directory).map_err(|source| AppSettingsError::CreateDirectory {
        path: directory.to_path_buf(),
        source,
    })?;
    let serialized = toml::to_string_pretty(settings)
        .map_err(|source| AppSettingsError::Serialize { source })?;

    let mut temporary =
        tempfile::NamedTempFile::new_in(directory).map_err(|source| AppSettingsError::Write {
            path: path.to_path_buf(),
            source,
        })?;
    use std::io::Write;
    temporary
        .write_all(serialized.as_bytes())
        .and_then(|()| temporary.flush())
        .map_err(|source| AppSettingsError::Write {
            path: path.to_path_buf(),
            source,
        })?;
    temporary
        .persist(path)
        .map_err(|error| AppSettingsError::Write {
            path: path.to_path_buf(),
            source: error.error,
        })?;
    Ok(())
}
