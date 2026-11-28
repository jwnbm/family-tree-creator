use std::fs;

use family_tree_creator::{
    application::{AppSettings, SettingsLocations, ThemePreset},
    core::i18n::Language,
    presentation::SlintSettings,
};
use tempfile::tempdir;

#[test]
fn basic_settings_create_defaults_and_round_trip_new_preferences() {
    use family_tree_creator::domain::WritingMode;
    let sandbox = tempdir().unwrap();
    let locations = SettingsLocations::new(None, sandbox.path().to_path_buf());
    let mut settings = AppSettings::load_or_create_from_locations(&locations).unwrap();
    assert!(locations.settings_path().exists());
    assert_eq!(settings.grid_size, 10.0);
    assert!(!settings.snap);
    assert_eq!(settings.name_writing_mode, WritingMode::Horizontal);
    settings.snap = true;
    settings.name_writing_mode = WritingMode::Vertical;
    settings.show_grid = false;
    settings.grid_size = 80.0;
    settings.save_to_locations(&locations).unwrap();
    assert_eq!(
        AppSettings::load_or_create_from_locations(&locations).unwrap(),
        settings
    );
}

#[test]
fn old_settings_default_only_the_new_preferences() {
    use family_tree_creator::domain::WritingMode;
    let settings: AppSettings = toml::from_str(
        "language = 'English'\nshow_grid = false\ngrid_size = 80\nnode_color_theme = 'Dark'\n",
    )
    .unwrap();
    assert!(!settings.snap);
    assert_eq!(settings.name_writing_mode, WritingMode::Horizontal);
    assert_eq!(settings.language, Language::English);
    assert_eq!(settings.grid_size, 80.0);
    // A malformed existing file must still fail instead of resetting preferences.
    assert!(toml::from_str::<AppSettings>("language = 'English'").is_err());
}

#[test]
fn initial_settings_creation_reports_write_errors_and_preserves_invalid_files() {
    let sandbox = tempdir().unwrap();
    let locations = SettingsLocations::new(None, sandbox.path().to_path_buf());
    fs::write(sandbox.path().join(".family-tree-creator"), "blocked").unwrap();
    assert!(AppSettings::load_or_create_from_locations(&locations).is_err());
    fs::remove_file(sandbox.path().join(".family-tree-creator")).unwrap();
    fs::create_dir_all(locations.settings_path().parent().unwrap()).unwrap();
    fs::write(locations.settings_path(), "language = [").unwrap();
    assert!(AppSettings::load_or_create_from_locations(&locations).is_err());
    assert_eq!(
        fs::read_to_string(locations.settings_path()).unwrap(),
        "language = ["
    );
}

#[test]
fn dark_theme_is_persisted_and_keeps_text_legible() {
    let settings = AppSettings {
        node_color_theme: ThemePreset::Dark,
        ..AppSettings::default()
    };
    let encoded = toml::to_string(&settings).unwrap();
    assert_eq!(
        toml::from_str::<AppSettings>(&encoded)
            .unwrap()
            .node_color_theme,
        ThemePreset::Dark
    );
    let mapped = SlintSettings::from(&settings);
    assert!(contrast_ratio(mapped.palette.foreground, mapped.palette.canvas_background) >= 7.0);
    assert!(contrast_ratio(mapped.palette.accent_foreground, mapped.palette.accent) >= 4.5);
    assert_focus_ring_contrast(
        mapped.palette.focus_ring,
        [
            mapped.palette.canvas_background,
            mapped.palette.panel_background,
            mapped.palette.accent,
        ],
    );
}

#[test]
fn slint_settings_clamp_grid_and_map_bundled_language_keys() {
    let japanese = SlintSettings::from(&AppSettings {
        language: Language::Japanese,
        grid_size: 4.0,
        ..AppSettings::default()
    });
    let english = SlintSettings::from(&AppSettings {
        language: Language::English,
        grid_size: 320.0,
        ..AppSettings::default()
    });

    assert_eq!(japanese.language_key, "ja");
    assert_eq!(japanese.grid_size, 10.0);
    assert_eq!(english.language_key, "en");
    assert_eq!(english.grid_size, 200.0);
}

#[test]
fn high_contrast_settings_use_the_deterministic_high_contrast_palette() {
    let mapped = SlintSettings::from(&AppSettings {
        node_color_theme: ThemePreset::HighContrast,
        ..AppSettings::default()
    });

    assert_eq!(mapped.palette.canvas_background, (0, 0, 0));
    assert_eq!(mapped.palette.foreground, (255, 255, 255));
    assert_eq!(mapped.palette.chrome_foreground, (255, 255, 255));
    assert_eq!(mapped.palette.accent, (255, 255, 0));
    assert_eq!(mapped.palette.accent_foreground, (0, 0, 0));
    assert_eq!(mapped.palette.control_hover_background, (26, 26, 26));
    assert_eq!(mapped.palette.primary_pressed_background, (230, 230, 0));
    assert_focus_ring_contrast(
        mapped.palette.focus_ring,
        [
            mapped.palette.canvas_background,
            mapped.palette.panel_background,
            mapped.palette.accent,
        ],
    );
}

#[test]
fn normal_palette_focus_ring_contrasts_with_primary_and_panel_surfaces() {
    let mapped = SlintSettings::from(&AppSettings::default());

    assert_focus_ring_contrast(
        mapped.palette.focus_ring,
        [
            mapped.palette.canvas_background,
            mapped.palette.panel_background,
            mapped.palette.accent,
        ],
    );
}

fn assert_focus_ring_contrast(focus_ring: (u8, u8, u8), surfaces: [(u8, u8, u8); 3]) {
    for surface in surfaces {
        let ratio = contrast_ratio(focus_ring, surface);
        assert!(
            ratio >= 3.0,
            "focus ring {focus_ring:?} must have at least 3:1 contrast against {surface:?}; got {ratio:.3}:1"
        );
    }
}

fn contrast_ratio(first: (u8, u8, u8), second: (u8, u8, u8)) -> f64 {
    let first_luminance = relative_luminance(first);
    let second_luminance = relative_luminance(second);
    let lighter = first_luminance.max(second_luminance);
    let darker = first_luminance.min(second_luminance);

    (lighter + 0.05) / (darker + 0.05)
}

fn relative_luminance((red, green, blue): (u8, u8, u8)) -> f64 {
    0.2126 * srgb_to_linear(red) + 0.7152 * srgb_to_linear(green) + 0.0722 * srgb_to_linear(blue)
}

fn srgb_to_linear(component: u8) -> f64 {
    let normalized = f64::from(component) / 255.0;

    if normalized <= 0.04045 {
        normalized / 12.92
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4)
    }
}

#[test]
fn invalid_toml_does_not_create_or_overwrite_the_canonical_settings_file() {
    let sandbox = tempdir().unwrap();
    let appdata = sandbox.path().join("AppData");
    let cwd = sandbox.path().join("cwd");
    fs::create_dir_all(cwd.join(".family-tree-creator")).unwrap();
    fs::write(
        cwd.join(".family-tree-creator/settings.toml"),
        "language = [",
    )
    .unwrap();
    let locations = SettingsLocations::new(Some(appdata.clone()), cwd);

    let error = AppSettings::load_from_locations(&locations).unwrap_err();

    assert!(error.to_string().contains("parse"));
    assert!(!locations.settings_path().exists());
}

#[test]
fn canonical_settings_path_is_below_appdata() {
    let locations = SettingsLocations::new(
        Some("C:/Users/ada/AppData/Roaming".into()),
        "C:/work".into(),
    );

    assert_eq!(
        locations.settings_path(),
        std::path::PathBuf::from("C:/Users/ada/AppData/Roaming/FamilyTreeCreator/settings.toml")
    );
}

#[test]
fn valid_legacy_settings_migrate_to_the_canonical_location() {
    let sandbox = tempdir().unwrap();
    let appdata = sandbox.path().join("AppData");
    let cwd = sandbox.path().join("cwd");
    fs::create_dir_all(cwd.join(".family-tree-creator")).unwrap();
    fs::write(
        cwd.join(".family-tree-creator/settings.toml"),
        "language = 'English'\nshow_grid = false\ngrid_size = 250\nnode_color_theme = 'HighContrast'\n",
    )
    .unwrap();
    let locations = SettingsLocations::new(Some(appdata), cwd);

    let settings = AppSettings::load_from_locations(&locations)
        .unwrap()
        .unwrap();

    assert_eq!(settings.language, Language::English);
    assert_eq!(settings.grid_size, 200.0);
    assert_eq!(settings.node_color_theme, ThemePreset::HighContrast);
    assert!(locations.settings_path().exists());
    assert!(
        fs::read_to_string(locations.settings_path())
            .unwrap()
            .contains("English")
    );
}

#[test]
fn appdata_unavailable_uses_legacy_location_without_creating_a_second_path() {
    let sandbox = tempdir().unwrap();
    let cwd = sandbox.path().join("cwd");
    let locations = SettingsLocations::new(None, cwd.clone());

    assert_eq!(
        locations.settings_path(),
        cwd.join(".family-tree-creator/settings.toml")
    );

    AppSettings::default()
        .save_to_locations(&locations)
        .unwrap();
    assert!(cwd.join(".family-tree-creator/settings.toml").exists());
}

#[test]
fn saving_non_finite_grid_size_writes_a_valid_default_grid_size() {
    let sandbox = tempdir().unwrap();
    let locations = SettingsLocations::new(None, sandbox.path().join("cwd"));
    let settings = AppSettings {
        grid_size: f32::NAN,
        ..AppSettings::default()
    };

    settings.save_to_locations(&locations).unwrap();
    let loaded = AppSettings::load_from_locations(&locations)
        .unwrap()
        .unwrap();

    assert_eq!(loaded.grid_size, 10.0);
}
