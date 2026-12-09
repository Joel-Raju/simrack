//! User config, app paths and theme resolution.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use directories::{BaseDirs, ProjectDirs};
use serde::{Deserialize, Serialize};
use simrack_core::location::SavedSpot;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemePreference,
    pub terminal: Option<String>,
    pub pinned: Vec<String>,
    pub sdk_path: Option<String>,
    pub confirm_destructive: bool,
    pub launch_at_login: bool,
    pub show_in_menu_bar: bool,
    pub reduce_motion: Option<bool>,
    #[serde(default)]
    pub onboarded: bool,
    #[serde(default = "simrack_core::location::default_saved_spots")]
    pub saved_spots: Vec<SavedSpot>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            terminal: None,
            pinned: Vec::new(),
            sdk_path: None,
            confirm_destructive: true,
            launch_at_login: false,
            show_in_menu_bar: true,
            reduce_motion: None,
            onboarded: false,
            saved_spots: simrack_core::location::default_saved_spots(),
        }
    }
}

impl Config {
    /// Load config, falling back to defaults for a missing or corrupt file. A
    /// corrupt file is renamed to `<name>.bak` first.
    pub fn load(path: &Path) -> Self {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(_) => return Self::default(),
        };

        match toml::from_str(&text) {
            Ok(config) => config,
            Err(_) => {
                backup_corrupt(path);
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        fs::write(path, text)
    }
}

fn backup_corrupt(path: &Path) {
    let mut backup = path.as_os_str().to_os_string();
    backup.push(".bak");
    let _ = fs::rename(path, PathBuf::from(backup));
}

/// Standard app paths. macOS-only in v1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_file: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    pub fn new() -> Self {
        let config_dir = ProjectDirs::from("", "", "SimRack")
            .map(|dirs| dirs.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let home = BaseDirs::new()
            .map(|dirs| dirs.home_dir().to_path_buf())
            .unwrap_or_default();

        let log_dir = std::env::var_os("SIMRACK_LOG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("Library/Logs/SimRack"));

        Self {
            config_file: config_dir.join("config.toml"),
            log_dir,
        }
    }

    #[cfg(test)]
    pub fn from_home(home: &Path) -> Self {
        Self {
            config_file: home
                .join("Library/Application Support/SimRack")
                .join("config.toml"),
            log_dir: home.join("Library/Logs/SimRack"),
        }
    }
}

impl Default for AppPaths {
    fn default() -> Self {
        Self::new()
    }
}

/// Map the preference and OS appearance to the Slint `Theme.dark` flag.
pub fn resolve_dark(preference: ThemePreference, os_dark: bool) -> bool {
    match preference {
        ThemePreference::System => os_dark,
        ThemePreference::Light => false,
        ThemePreference::Dark => true,
    }
}

pub fn os_is_dark() -> bool {
    matches!(dark_light::detect(), Ok(dark_light::Mode::Dark))
}

/// Read the macOS "Reduce motion" accessibility preference. Falls back to
/// false when the setting is unavailable.
pub fn os_reduce_motion() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{ns_string, NSNumber, NSUserDefaults};

        let defaults = NSUserDefaults::standardUserDefaults();
        let Some(domain) =
            defaults.persistentDomainForName(ns_string!("com.apple.universalaccess"))
        else {
            return false;
        };
        let Some(value) = domain.objectForKey(ns_string!("reduceMotion")) else {
            return false;
        };
        value
            .downcast::<NSNumber>()
            .map(|value| value.boolValue())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn config_roundtrip() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("SimRack/config.toml");
        let config = Config {
            theme: ThemePreference::Dark,
            terminal: Some("iTerm".to_string()),
            pinned: vec!["android:Pixel_9a".to_string()],
            sdk_path: Some("/opt/android".to_string()),
            confirm_destructive: false,
            launch_at_login: true,
            show_in_menu_bar: false,
            reduce_motion: Some(true),
            onboarded: true,
            saved_spots: vec![SavedSpot::new("Golden Gate Bridge", 37.8199, -122.4783)],
        };

        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), config);
    }

    #[test]
    fn saved_spots_persist_roundtrip() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("SimRack/config.toml");
        let mut config = Config::default();
        config
            .saved_spots
            .push(SavedSpot::new("Tokyo Station", 35.6812, 139.7671));
        config.saved_spots.remove(0);

        config.save(&path).unwrap();
        let loaded = Config::load(&path);
        assert_eq!(loaded.saved_spots, config.saved_spots);
        assert_eq!(loaded.saved_spots[0].name, "Times Square");
        assert_eq!(loaded.saved_spots[2].name, "Tokyo Station");
    }

    #[test]
    fn missing_saved_spots_fall_back_to_the_defaults() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("config.toml");
        fs::write(&path, "theme = \"dark\"\n").unwrap();

        let config = Config::load(&path);
        assert_eq!(
            config.saved_spots,
            simrack_core::location::default_saved_spots()
        );
    }

    #[test]
    fn missing_config_uses_defaults() {
        let temp = TempDir::new().unwrap();
        let config = Config::load(&temp.path().join("missing.toml"));

        assert_eq!(config, Config::default());
        assert_eq!(config.theme, ThemePreference::System);
        assert!(config.confirm_destructive);
    }

    #[test]
    fn corrupt_config_is_backed_up_and_defaults_are_used() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("config.toml");
        fs::write(&path, "theme = [not valid").unwrap();

        let config = Config::load(&path);

        assert_eq!(config, Config::default());
        assert!(!path.exists(), "the corrupt file should be moved aside");
        assert!(temp.path().join("config.toml.bak").exists());
    }

    #[test]
    fn theme_resolution_table() {
        let table = [
            (ThemePreference::System, false, false),
            (ThemePreference::System, true, true),
            (ThemePreference::Light, false, false),
            (ThemePreference::Light, true, false),
            (ThemePreference::Dark, false, true),
            (ThemePreference::Dark, true, true),
        ];

        for (preference, os_dark, expected) in table {
            assert_eq!(
                resolve_dark(preference, os_dark),
                expected,
                "{preference:?} with os_dark={os_dark}"
            );
        }
    }

    #[test]
    fn app_paths_live_under_the_home_directory() {
        let temp = TempDir::new().unwrap();
        let paths = AppPaths::from_home(temp.path());

        assert_eq!(
            paths.config_file,
            temp.path()
                .join("Library/Application Support/SimRack/config.toml")
        );
        assert_eq!(paths.log_dir, temp.path().join("Library/Logs/SimRack"));
    }
}
