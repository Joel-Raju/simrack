//! Android emulator adapter built on `emulator`, `adb`, `avdmanager` and `sdkmanager`.

mod catalog;
mod config_ini;
mod provider;
mod resources;

pub use catalog::{
    abi_for_arch, display_name, host_abi, parse_hardware_profiles, parse_system_images,
    AndroidCatalog, HardwareProfile, SystemImage,
};
pub use config_ini::{
    CameraMode, CameraPosition, ConfigChange, ConfigIni, HostResources, MAX_CORES, MAX_HEAP_BYTES,
    MIN_DISK_BYTES, MIN_HEAP_BYTES, MIN_RAM_BYTES,
};
pub use provider::AndroidProvider;
pub use resources::{device_resources, limits, parse_meminfo_total};

/// The default AVD directory (`$HOME/.android/avd`).
pub fn default_avd_home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(".android/avd")
}

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use simrack_core::SimError;

/// Inputs for SDK discovery. Tests inject these instead of mutating process env.
#[derive(Debug, Clone, Default)]
pub struct DiscoveryInputs {
    /// Explicit user override from config.
    pub override_root: Option<PathBuf>,
    pub android_home: Option<PathBuf>,
    pub android_sdk_root: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub java_home: Option<PathBuf>,
    pub path: Option<OsString>,
}

#[derive(Debug, Clone, Default)]
pub struct AndroidSdk {
    pub root: Option<PathBuf>,
    pub emulator: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub avdmanager: Option<PathBuf>,
    pub sdkmanager: Option<PathBuf>,
    pub java: Option<PathBuf>,
}

impl AndroidSdk {
    /// Discover from process environment. A config override can be supplied
    /// with `discover_with_override`.
    pub fn discover() -> Self {
        Self::discover_with(&DiscoveryInputs {
            override_root: None,
            android_home: std::env::var_os("ANDROID_HOME").map(PathBuf::from),
            android_sdk_root: std::env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
            home: std::env::var_os("HOME").map(PathBuf::from),
            java_home: std::env::var_os("JAVA_HOME").map(PathBuf::from),
            path: std::env::var_os("PATH"),
        })
    }

    pub fn discover_with_override(override_root: Option<&Path>) -> Self {
        let inputs = DiscoveryInputs {
            override_root: override_root.map(Path::to_path_buf),
            android_home: std::env::var_os("ANDROID_HOME").map(PathBuf::from),
            android_sdk_root: std::env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
            home: std::env::var_os("HOME").map(PathBuf::from),
            java_home: std::env::var_os("JAVA_HOME").map(PathBuf::from),
            path: std::env::var_os("PATH"),
        };
        Self::discover_with(&inputs)
    }

    pub fn discover_with(inputs: &DiscoveryInputs) -> Self {
        let root = [
            inputs.override_root.clone(),
            inputs.android_home.clone(),
            inputs.android_sdk_root.clone(),
            inputs
                .home
                .as_ref()
                .map(|home| home.join("Library/Android/sdk")),
            inputs.home.as_ref().map(|home| home.join("Android/Sdk")),
        ]
        .into_iter()
        .flatten()
        .find(|candidate| candidate.is_dir());

        let emulator = root
            .as_ref()
            .map(|root| root.join("emulator/emulator"))
            .filter(|path| path.is_file());
        let adb = root
            .as_ref()
            .map(|root| root.join("platform-tools/adb"))
            .filter(|path| path.is_file());
        let avdmanager = root
            .as_ref()
            .and_then(|root| find_cmdline_tool(root, "avdmanager"));
        let sdkmanager = root
            .as_ref()
            .and_then(|root| find_cmdline_tool(root, "sdkmanager"));

        let java = inputs
            .java_home
            .as_ref()
            .map(|home| home.join("bin/java"))
            .filter(|path| path.is_file())
            .or_else(|| {
                let path = inputs.path.as_deref()?;
                std::env::split_paths(path)
                    .map(|directory| directory.join("java"))
                    .find(|candidate| candidate.is_file())
            });

        Self {
            root,
            emulator,
            adb,
            avdmanager,
            sdkmanager,
            java,
        }
    }

    pub fn require_emulator(&self) -> Result<&Path, SimError> {
        self.emulator
            .as_deref()
            .ok_or_else(|| SimError::ToolMissing {
                tool: "emulator".to_string(),
                fix: "Install the Android Emulator in Android Studio ▸ SDK Manager.".to_string(),
            })
    }

    pub fn require_adb(&self) -> Result<&Path, SimError> {
        self.adb.as_deref().ok_or_else(|| SimError::ToolMissing {
            tool: "adb".to_string(),
            fix: "Install Android SDK Platform-Tools in Android Studio ▸ SDK Manager.".to_string(),
        })
    }

    pub fn require_avdmanager(&self) -> Result<&Path, SimError> {
        self.avdmanager
            .as_deref()
            .ok_or_else(|| SimError::ToolMissing {
                tool: "avdmanager".to_string(),
                fix: "Install Android SDK Command-line Tools in Android Studio ▸ SDK Manager."
                    .to_string(),
            })
    }

    pub fn require_sdkmanager(&self) -> Result<&Path, SimError> {
        self.sdkmanager
            .as_deref()
            .ok_or_else(|| SimError::ToolMissing {
                tool: "sdkmanager".to_string(),
                fix: "Install Android SDK Command-line Tools in Android Studio ▸ SDK Manager."
                    .to_string(),
            })
    }

    pub fn require_java(&self) -> Result<&Path, SimError> {
        self.java.as_deref().ok_or_else(|| SimError::ToolMissing {
            tool: "java".to_string(),
            fix: "Install JDK 17+ or set JAVA_HOME.".to_string(),
        })
    }
}

fn find_cmdline_tool(root: &Path, tool: &str) -> Option<PathBuf> {
    let latest = root.join("cmdline-tools/latest/bin").join(tool);
    if latest.is_file() {
        return Some(latest);
    }

    let directory = root.join("cmdline-tools");
    let mut versions: Vec<PathBuf> = fs::read_dir(directory)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    versions.sort();

    versions
        .into_iter()
        .rev()
        .map(|version| version.join("bin").join(tool))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"").unwrap();
    }

    fn sdk_tree(temp: &TempDir) -> PathBuf {
        let root = temp.path().join("sdk");
        touch(&root.join("emulator/emulator"));
        touch(&root.join("platform-tools/adb"));
        touch(&root.join("cmdline-tools/latest/bin/avdmanager"));
        touch(&root.join("cmdline-tools/latest/bin/sdkmanager"));
        root
    }

    fn java_home(temp: &TempDir) -> PathBuf {
        let home = temp.path().join("jdk");
        touch(&home.join("bin/java"));
        home
    }

    #[test]
    fn discover_full_sdk() {
        let temp = TempDir::new().unwrap();
        let root = sdk_tree(&temp);
        let java_home = java_home(&temp);
        let sdk = AndroidSdk::discover_with(&DiscoveryInputs {
            android_home: Some(root.clone()),
            java_home: Some(java_home.clone()),
            ..DiscoveryInputs::default()
        });

        assert_eq!(sdk.root.as_deref(), Some(root.as_path()));
        assert_eq!(
            sdk.emulator.as_deref(),
            Some(root.join("emulator/emulator").as_path())
        );
        assert_eq!(
            sdk.adb.as_deref(),
            Some(root.join("platform-tools/adb").as_path())
        );
        assert_eq!(
            sdk.avdmanager.as_deref(),
            Some(root.join("cmdline-tools/latest/bin/avdmanager").as_path())
        );
        assert_eq!(
            sdk.sdkmanager.as_deref(),
            Some(root.join("cmdline-tools/latest/bin/sdkmanager").as_path())
        );
        assert_eq!(
            sdk.java.as_deref(),
            Some(java_home.join("bin/java").as_path())
        );
    }

    #[test]
    fn discover_missing_cmdline_tools() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("sdk");
        touch(&root.join("emulator/emulator"));
        touch(&root.join("platform-tools/adb"));

        let sdk = AndroidSdk::discover_with(&DiscoveryInputs {
            android_home: Some(root),
            ..DiscoveryInputs::default()
        });

        assert!(sdk.avdmanager.is_none());
        assert!(sdk.sdkmanager.is_none());
        let error = sdk.require_avdmanager().unwrap_err();
        assert!(matches!(error, SimError::ToolMissing { .. }));
        assert!(error.fix_hint().is_some());
    }

    #[test]
    fn discover_missing_emulator() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("sdk");
        touch(&root.join("platform-tools/adb"));

        let sdk = AndroidSdk::discover_with(&DiscoveryInputs {
            android_home: Some(root),
            ..DiscoveryInputs::default()
        });

        assert!(sdk.root.is_some());
        assert!(sdk.emulator.is_none());
        assert!(matches!(
            sdk.require_emulator().unwrap_err(),
            SimError::ToolMissing { .. }
        ));
    }

    #[test]
    fn discover_env_var_priority_and_override() {
        let temp = TempDir::new().unwrap();
        let home_root = sdk_tree(&temp);
        let sdk_root = temp.path().join("sdk-root");
        touch(&sdk_root.join("platform-tools/adb"));
        let override_root = temp.path().join("override");
        touch(&override_root.join("platform-tools/adb"));

        let from_env = AndroidSdk::discover_with(&DiscoveryInputs {
            android_home: Some(home_root.clone()),
            android_sdk_root: Some(sdk_root),
            ..DiscoveryInputs::default()
        });
        assert_eq!(from_env.root.as_deref(), Some(home_root.as_path()));

        let with_override = AndroidSdk::discover_with(&DiscoveryInputs {
            override_root: Some(override_root.clone()),
            android_home: Some(home_root),
            ..DiscoveryInputs::default()
        });
        assert_eq!(with_override.root.as_deref(), Some(override_root.as_path()));
    }

    #[test]
    fn discover_cmdline_tools_version_layout_is_supported() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("sdk");
        touch(&root.join("cmdline-tools/16.0/bin/avdmanager"));
        touch(&root.join("cmdline-tools/16.0/bin/sdkmanager"));

        let sdk = AndroidSdk::discover_with(&DiscoveryInputs {
            android_home: Some(root.clone()),
            ..DiscoveryInputs::default()
        });

        assert_eq!(
            sdk.avdmanager.as_deref(),
            Some(root.join("cmdline-tools/16.0/bin/avdmanager").as_path())
        );
        assert_eq!(
            sdk.sdkmanager.as_deref(),
            Some(root.join("cmdline-tools/16.0/bin/sdkmanager").as_path())
        );
    }

    #[test]
    fn discover_no_sdk_returns_none_and_actionable_error() {
        let sdk = AndroidSdk::discover_with(&DiscoveryInputs::default());
        assert!(sdk.root.is_none());
        assert!(sdk.emulator.is_none());
        let error = sdk.require_adb().unwrap_err();
        assert!(matches!(error, SimError::ToolMissing { .. }));
        assert!(error.fix_hint().is_some());
    }

    #[test]
    fn discover_java_can_be_found_on_path() {
        let temp = TempDir::new().unwrap();
        let bin = temp.path().join("bin");
        touch(&bin.join("java"));

        let sdk = AndroidSdk::discover_with(&DiscoveryInputs {
            path: Some(OsString::from(bin.to_string_lossy().into_owned())),
            ..DiscoveryInputs::default()
        });

        assert_eq!(sdk.java.as_deref(), Some(bin.join("java").as_path()));
    }
}
