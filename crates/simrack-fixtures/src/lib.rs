//! Fixture-backed providers and environment rows used by `SIMRACK_FAKE=1`
//! (tests, `just fake`, and perf runs).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde::Deserialize;
use simrack_core::location::Location;
use simrack_core::rotate::Rotation;
use simrack_core::{
    BootOptions, Capability, CapabilitySet, CreateOptions, Device, DeviceId, DeviceProvider,
    DeviceState, Platform, SimError,
};

use simrack_core::env::{CheckStatus, EnvCheck};

const FIXTURE: &str = include_str!("../fixtures/devices.json");
const PNG_1X1: &[u8] = include_bytes!("../fixtures/1x1.png");

#[derive(Debug, Deserialize)]
struct FixtureDevice {
    id: String,
    name: String,
    os_version: String,
    state: String,
    pinned: bool,
    disk_bytes: Option<u64>,
}

#[derive(Clone)]
pub struct FakeProvider {
    platform: Platform,
    devices: Arc<Mutex<Vec<Device>>>,
}

impl FakeProvider {
    /// Load the committed fixture and split it into one provider per platform.
    pub fn load() -> Result<(Self, Self), SimError> {
        if let Some(count) = std::env::var("SIMRACK_FAKE_DEVICES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|count| *count > 0)
        {
            return Self::synthetic(count);
        }

        let records: Vec<FixtureDevice> = serde_json::from_str(FIXTURE)
            .map_err(|error| SimError::Parse(format!("fake devices fixture: {error}")))?;

        let mut devices = Vec::with_capacity(records.len());
        for record in records {
            let id: DeviceId = record.id.parse()?;
            devices.push(Device {
                platform: id.platform(),
                id,
                name: record.name,
                os_version: record.os_version,
                model: String::new(),
                state: parse_state(&record.state)?,
                disk_bytes: record.disk_bytes,
                last_used: None,
                pinned: record.pinned,
                serial: None,
            });
        }

        Ok(Self::split(devices))
    }

    /// Synthetic idle devices for performance runs. The count comes from
    /// `SIMRACK_FAKE_DEVICES` so `just perf` can measure 5 and 20 devices.
    fn synthetic(count: usize) -> Result<(Self, Self), SimError> {
        let mut devices = Vec::with_capacity(count);
        for index in 1..=count {
            let name = format!("Perf_{index:02}");
            devices.push(Device {
                id: DeviceId::android(&name)?,
                platform: Platform::Android,
                name: format!("Perf {index:02}"),
                os_version: "Android 16 (API 36)".to_string(),
                model: "Pixel 9a".to_string(),
                state: DeviceState::ShutDown,
                disk_bytes: Some(8 * 1024 * 1024 * 1024),
                last_used: None,
                pinned: false,
                serial: None,
            });
        }
        Ok(Self::split(devices))
    }

    fn split(devices: Vec<Device>) -> (Self, Self) {
        let mut ios = Vec::new();
        let mut android = Vec::new();
        for device in devices {
            match device.platform {
                Platform::Ios => ios.push(device),
                Platform::Android => android.push(device),
            }
        }

        (
            Self {
                platform: Platform::Ios,
                devices: Arc::new(Mutex::new(ios)),
            },
            Self {
                platform: Platform::Android,
                devices: Arc::new(Mutex::new(android)),
            },
        )
    }

    fn with_device(&self, id: &DeviceId, update: impl FnOnce(&mut Device)) -> Result<(), SimError> {
        let mut devices = self
            .devices
            .lock()
            .map_err(|_| SimError::State("fake provider lock poisoned".to_string()))?;
        let device = devices
            .iter_mut()
            .find(|device| &device.id == id)
            .ok_or_else(|| SimError::State(format!("device not found: {id}")))?;
        update(device);
        Ok(())
    }

    fn require_booted(&self, id: &DeviceId, action: &str) -> Result<(), SimError> {
        let devices = self
            .devices
            .lock()
            .map_err(|_| SimError::State("fake provider lock poisoned".to_string()))?;
        let device = devices
            .iter()
            .find(|device| &device.id == id)
            .ok_or_else(|| SimError::State(format!("device not found: {id}")))?;
        if device.state != DeviceState::Booted {
            return Err(SimError::State(format!("boot the device before {action}")));
        }
        Ok(())
    }
}

fn parse_state(value: &str) -> Result<DeviceState, SimError> {
    match value {
        "shutdown" => Ok(DeviceState::ShutDown),
        "booting" => Ok(DeviceState::Booting),
        "booted" => Ok(DeviceState::Booted),
        "shutting_down" => Ok(DeviceState::ShuttingDown),
        "unknown" => Ok(DeviceState::Unknown),
        other => Err(SimError::Parse(format!(
            "fake device has unknown state {other:?}"
        ))),
    }
}

#[async_trait]
impl DeviceProvider for FakeProvider {
    fn platform(&self) -> Platform {
        self.platform
    }

    async fn list(&self) -> Result<Vec<Device>, SimError> {
        self.devices
            .lock()
            .map(|devices| devices.clone())
            .map_err(|_| SimError::State("fake provider lock poisoned".to_string()))
    }

    fn capabilities(&self, _device: &Device) -> CapabilitySet {
        [
            Capability::Boot,
            Capability::Shutdown,
            Capability::Restart,
            Capability::Wipe,
            Capability::Delete,
        ]
        .into_iter()
        .collect()
    }

    async fn boot(&self, id: &DeviceId, _options: BootOptions) -> Result<(), SimError> {
        self.with_device(id, |device| device.state = DeviceState::Booted)
    }

    async fn shutdown(&self, id: &DeviceId) -> Result<(), SimError> {
        self.with_device(id, |device| {
            device.state = DeviceState::ShutDown;
            device.serial = None;
        })
    }

    async fn restart(&self, id: &DeviceId, _options: BootOptions) -> Result<(), SimError> {
        self.with_device(id, |device| device.state = DeviceState::Booted)
    }

    async fn wipe(&self, id: &DeviceId) -> Result<(), SimError> {
        self.with_device(id, |device| {
            device.state = DeviceState::ShutDown;
            device.disk_bytes = Some(0);
            device.serial = None;
        })
    }

    async fn delete(&self, id: &DeviceId) -> Result<(), SimError> {
        let mut devices = self
            .devices
            .lock()
            .map_err(|_| SimError::State("fake provider lock poisoned".to_string()))?;
        let before = devices.len();
        devices.retain(|device| &device.id != id);
        if devices.len() == before {
            return Err(SimError::State(format!("device not found: {id}")));
        }
        Ok(())
    }

    async fn screenshot(&self, id: &DeviceId, out: &Path) -> Result<(), SimError> {
        {
            let devices = self
                .devices
                .lock()
                .map_err(|_| SimError::State("fake provider lock poisoned".to_string()))?;
            let device = devices
                .iter()
                .find(|device| &device.id == id)
                .ok_or_else(|| SimError::State(format!("device not found: {id}")))?;
            if device.state != DeviceState::Booted {
                return Err(SimError::State(
                    "boot the device before taking a screenshot".to_string(),
                ));
            }
        }

        std::fs::write(out, PNG_1X1)?;
        Ok(())
    }

    async fn rotate(&self, device: &Device, _direction: Rotation) -> Result<(), SimError> {
        if device.state != DeviceState::Booted {
            return Err(SimError::State(
                "boot the device before rotating".to_string(),
            ));
        }
        Ok(())
    }

    async fn set_location(&self, id: &DeviceId, _location: Location) -> Result<(), SimError> {
        self.require_booted(id, "setting a location")
    }

    async fn clear_location(&self, id: &DeviceId) -> Result<(), SimError> {
        self.require_booted(id, "clearing a location")
    }

    async fn open_url(&self, id: &DeviceId, _url: &str) -> Result<(), SimError> {
        self.require_booted(id, "opening a URL")
    }

    async fn push(&self, id: &DeviceId, _bundle_id: &str, _payload: &str) -> Result<(), SimError> {
        self.require_booted(id, "sending a push")
    }

    async fn set_appearance(
        &self,
        id: &DeviceId,
        _appearance: simrack_core::appearance::Appearance,
    ) -> Result<(), SimError> {
        self.require_booted(id, "changing appearance")
    }

    async fn set_airplane_mode(&self, id: &DeviceId, _enabled: bool) -> Result<(), SimError> {
        self.require_booted(id, "changing airplane mode")
    }

    async fn set_clean_status_bar(&self, id: &DeviceId, _enabled: bool) -> Result<(), SimError> {
        self.require_booted(id, "changing the status bar")
    }

    async fn add_media(&self, id: &DeviceId, _paths: &[PathBuf]) -> Result<(), SimError> {
        self.require_booted(id, "adding media")
    }

    async fn install(&self, id: &DeviceId, _path: &Path) -> Result<(), SimError> {
        self.require_booted(id, "installing an app")
    }

    async fn set_camera_mode(&self, id: &DeviceId, _mode: &str) -> Result<(), SimError> {
        self.require_booted(id, "changing the camera mode")
    }

    async fn create(&self, _options: &CreateOptions) -> Result<DeviceId, SimError> {
        Err(SimError::Unsupported(Capability::Boot))
    }
}

/// Deterministic environment report for `SIMRACK_FAKE=1`.
pub fn environment_checks() -> Vec<EnvCheck> {
    let ready = |id: &str, title: &str, detail: &str| {
        EnvCheck::new(id, title, CheckStatus::Ready, detail, None)
    };

    vec![
        ready(
            "xcode",
            "Xcode",
            "Xcode at /Applications/Xcode.app/Contents/Developer; license accepted.",
        ),
        ready(
            "command-line-tools",
            "Command line tools",
            "`xcrun simctl` responds.",
        ),
        ready("ios-runtime", "iOS runtime", "Installed: iOS 26.2"),
        ready(
            "android-sdk",
            "Android SDK",
            "Android SDK at /Users/you/Library/Android/sdk.",
        ),
        ready(
            "android-emulator",
            "Android emulator",
            "emulator at /Users/you/Library/Android/sdk/emulator/emulator.",
        ),
        ready(
            "platform-tools",
            "Platform tools",
            "adb at /Users/you/Library/Android/sdk/platform-tools/adb.",
        ),
        ready(
            "java",
            "Java (17+)",
            "openjdk version \"25.0.1\" 2025-10-21",
        ),
        EnvCheck::new(
            "accessibility",
            "Accessibility access",
            CheckStatus::Optional,
            "Unknown (not checked until M5-04).",
            Some(
                "Grant SimRack Accessibility access in System Settings ▸ Privacy & Security ▸ Accessibility when prompted."
                    .to_string(),
            ),
        ),
    ]
}
