use std::fs;

use family_tree_creator::{
    application::{AppSettings, SettingsLocations, ThemePreset},
    core::i18n::Language,
    presentation::SlintSettings,
};
use tempfile::tempdir;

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
    assert_ne!(mapped.palette.focus_ring, mapped.palette.accent);
    assert_ne!(mapped.palette.focus_ring, mapped.palette.panel_background);
    assert_ne!(mapped.palette.focus_ring, mapped.palette.canvas_background);
}

#[test]
fn normal_palette_focus_ring_contrasts_with_primary_and_panel_surfaces() {
    let mapped = SlintSettings::from(&AppSettings::default());

    assert_ne!(mapped.palette.focus_ring, mapped.palette.accent);
    assert_ne!(mapped.palette.focus_ring, mapped.palette.panel_background);
    assert_ne!(mapped.palette.focus_ring, mapped.palette.canvas_background);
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
    let loaded = AppSettings::load_from_locations(&locations).unwrap().unwrap();

    assert_eq!(loaded.grid_size, 50.0);
}
