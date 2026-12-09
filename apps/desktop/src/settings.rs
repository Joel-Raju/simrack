//! Settings persistence plus the macOS launch-at-login and SDK-path helpers.

use std::fs;
use std::path::{Path, PathBuf};

use simrack_core::shell::Terminal;
use simrack_core::SimError;
use simrack_proc::{ToolCommand, ToolRunner};

use crate::config::{resolve_dark, ThemePreference};

pub const LAUNCH_AGENT_LABEL: &str = "dev.simrack.app";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    About,
}

impl SettingsPage {
    pub fn index(self) -> i32 {
        match self {
            Self::General => 0,
            Self::About => 4,
        }
    }
}

/// A LaunchAgent plist for the current app bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchAgent {
    pub path: PathBuf,
    pub bundle: PathBuf,
}

impl LaunchAgent {
    pub fn new(path: impl Into<PathBuf>, bundle: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            bundle: bundle.into(),
        }
    }

    pub fn for_current_app() -> Option<Self> {
        let bundle = app_bundle_path()?;
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        Some(Self::new(
            home.join("Library/LaunchAgents")
                .join(format!("{LAUNCH_AGENT_LABEL}.plist")),
            bundle,
        ))
    }

    pub fn plist(&self) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/bin/open</string>
    <string>-a</string>
    <string>{bundle}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <false/>
</dict>
</plist>
"#,
            label = LAUNCH_AGENT_LABEL,
            bundle = xml_escape(&self.bundle.to_string_lossy()),
        )
    }

    pub fn write(&self) -> Result<(), SimError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = self.path.with_extension("plist.tmp");
        fs::write(&temp, self.plist())?;
        fs::rename(&temp, &self.path)?;
        Ok(())
    }

    pub fn remove(&self) -> Result<(), SimError> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

/// Enable or disable the login item. Uses a LaunchAgent because the app is not
/// signed for `SMAppService` in the dev bundle.
pub async fn set_launch_at_login(
    agent: &LaunchAgent,
    enabled: bool,
    runner: &dyn ToolRunner,
) -> Result<(), SimError> {
    let path = agent.path.to_string_lossy().into_owned();
    if enabled {
        agent.write()?;
        let output = runner
            .run(ToolCommand::new("launchctl").args(["load", "-w", path.as_str()]))
            .await?;
        if !output.success() {
            let _ = agent.remove();
            return Err(SimError::NonZeroExit {
                code: output.status,
                stderr: output.stderr_lossy(),
            });
        }
    } else {
        let _ = runner
            .run(ToolCommand::new("launchctl").args(["unload", "-w", path.as_str()]))
            .await;
        agent.remove()?;
    }
    Ok(())
}

/// A valid SDK path is the selected directory itself and contains at least one
/// of the tools the Android adapter needs. The adapter's discovery falls back
/// to environment paths, so compare the root to catch a missing directory.
pub fn validate_sdk_path(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("{} is not a folder.", path.display()));
    }
    let sdk = simrack_android::AndroidSdk::discover_with_override(Some(path));
    if sdk.root.as_deref() != Some(path) {
        return Err(format!("{} is not an Android SDK folder.", path.display()));
    }
    if sdk.sdkmanager.is_none() && sdk.adb.is_none() && sdk.emulator.is_none() {
        return Err(format!(
            "{} has no cmdline-tools, platform-tools or emulator folder.",
            path.display()
        ));
    }
    Ok(())
}

pub fn apply_theme(theme: ThemePreference, os_dark: bool) -> bool {
    resolve_dark(theme, os_dark)
}

pub fn reduce_motion(value: Option<bool>, os_reduce: bool) -> bool {
    value.unwrap_or(os_reduce)
}

pub fn theme_index(theme: ThemePreference) -> i32 {
    match theme {
        ThemePreference::System => 0,
        ThemePreference::Light => 1,
        ThemePreference::Dark => 2,
    }
}

pub fn theme_from_index(index: i32) -> ThemePreference {
    match index {
        1 => ThemePreference::Light,
        2 => ThemePreference::Dark,
        _ => ThemePreference::System,
    }
}

pub fn terminal_index(terminal: Option<&str>) -> i32 {
    match Terminal::parse(terminal) {
        Terminal::Terminal => 0,
        Terminal::Iterm => 1,
    }
}

pub fn terminal_value(index: i32) -> Option<String> {
    match index {
        1 => Some("iterm".to_string()),
        _ => None,
    }
}

pub fn app_bundle_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension().and_then(|ext| ext.to_str()) == Some("app")).then(|| bundle.to_path_buf())
}

/// Native folder picker for the SDK path. Runs on the main thread.
#[cfg(target_os = "macos")]
pub fn choose_directory(title: &str) -> Option<PathBuf> {
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::{MainThreadMarker, NSString};

    let main_thread = MainThreadMarker::new()?;
    let panel = NSOpenPanel::openPanel(main_thread);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setAllowsMultipleSelection(false);
    let prompt = NSString::from_str("Choose");
    let message = NSString::from_str(title);
    panel.setPrompt(Some(&prompt));
    panel.setMessage(Some(&message));

    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    panel
        .URL()
        .and_then(|url| url.path())
        .map(|path| PathBuf::from(path.to_string()))
}

#[cfg(not(target_os = "macos"))]
pub fn choose_directory(_title: &str) -> Option<PathBuf> {
    None
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_proc::RealRunner;

    #[test]
    fn settings_theme_and_reduce_motion_are_pure() {
        assert!(!apply_theme(ThemePreference::Light, true));
        assert!(apply_theme(ThemePreference::Dark, false));
        assert!(apply_theme(ThemePreference::System, true));
        assert!(!apply_theme(ThemePreference::System, false));

        assert!(reduce_motion(Some(true), false));
        assert!(!reduce_motion(Some(false), true));
        assert!(reduce_motion(None, true));
        assert!(!reduce_motion(None, false));

        assert_eq!(theme_index(ThemePreference::Dark), 2);
        assert_eq!(theme_from_index(2), ThemePreference::Dark);
        assert_eq!(terminal_index(Some("iterm")), 1);
        assert_eq!(terminal_value(1).as_deref(), Some("iterm"));
        assert_eq!(terminal_value(0), None);
    }

    #[test]
    fn settings_launch_agent_plist_contains_the_app_and_runs_at_load() {
        let agent = LaunchAgent::new(
            "/tmp/dev.simrack.app.plist",
            "/Applications/SimRack & Friends.app",
        );
        let plist = agent.plist();
        assert!(plist.contains("<string>dev.simrack.app</string>"));
        assert!(plist.contains("<string>/usr/bin/open</string>"));
        assert!(plist.contains("/Applications/SimRack &amp; Friends.app"));
        assert!(plist.contains("<key>RunAtLoad</key>\n  <true/>"));
    }

    #[tokio::test]
    async fn settings_launch_agent_plist_is_valid() {
        let temp = tempfile::TempDir::new().unwrap();
        let path = temp.path().join("dev.simrack.app.plist");
        let agent = LaunchAgent::new(&path, "/Applications/SimRack.app");
        agent.write().unwrap();

        let output = RealRunner
            .run(ToolCommand::new("plutil").args(["-lint", path.to_string_lossy().as_ref()]))
            .await
            .unwrap();
        assert!(
            output.success(),
            "plutil rejected the plist: {}",
            output.stderr_lossy()
        );

        agent.remove().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn settings_invalid_sdk_path_is_rejected() {
        let error = validate_sdk_path(Path::new("/definitely/not/an/android/sdk")).unwrap_err();
        assert!(error.contains("not a folder"));
    }

    #[test]
    fn settings_config_roundtrip_persists_every_field() {
        use crate::config::Config;
        use simrack_core::location::SavedSpot;

        let temp = tempfile::TempDir::new().unwrap();
        let path = temp.path().join("config.toml");
        let config = Config {
            theme: ThemePreference::Dark,
            terminal: Some("iterm".to_string()),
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

    #[tokio::test]
    async fn settings_launch_at_login_writes_and_removes_the_agent() {
        use simrack_proc::{FakeResponse, FakeRunner};

        let temp = tempfile::TempDir::new().unwrap();
        let path = temp.path().join("dev.simrack.app.plist");
        let agent = LaunchAgent::new(&path, "/Applications/SimRack.app");
        let path_string = path.to_string_lossy().into_owned();
        let fake = FakeRunner::new();
        fake.script(
            ToolCommand::new("launchctl").args(["load", "-w", path_string.as_str()]),
            FakeResponse::ok(""),
        );
        fake.script(
            ToolCommand::new("launchctl").args(["unload", "-w", path_string.as_str()]),
            FakeResponse::ok(""),
        );

        set_launch_at_login(&agent, true, &fake).await.unwrap();
        assert!(path.exists());

        set_launch_at_login(&agent, false, &fake).await.unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn settings_about_page_contains_about_slint() {
        use i_slint_backend_testing::ElementHandle;
        use slint::ComponentHandle;

        i_slint_backend_testing::init_no_event_loop();
        let probe = simrack_ui::SettingsProbe::new().unwrap();
        probe.show().unwrap();

        assert!(
            ElementHandle::find_by_accessible_label(&probe, "#MadeWithSlint")
                .next()
                .is_some(),
            "the About page must embed the AboutSlint attribution widget"
        );
    }

    #[test]
    fn settings_missing_agent_file_is_not_an_error() {
        let temp = tempfile::TempDir::new().unwrap();
        let agent = LaunchAgent::new(
            temp.path().join("missing.plist"),
            "/Applications/SimRack.app",
        );
        assert!(agent.remove().is_ok());
    }
}
