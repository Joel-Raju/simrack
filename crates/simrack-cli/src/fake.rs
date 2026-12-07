//! Fixture-backed providers used by `SIMRACK_FAKE=1` (tests, `just fake`, perf).

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde::Deserialize;
use simrack_core::{
    BootOptions, Capability, CapabilitySet, CreateOptions, Device, DeviceId, DeviceProvider,
    DeviceState, Platform, SimError,
};

const FIXTURE: &str = include_str!("../fixtures/devices.json");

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
        let records: Vec<FixtureDevice> = serde_json::from_str(FIXTURE)
            .map_err(|error| SimError::Parse(format!("fake devices fixture: {error}")))?;

        let mut ios = Vec::new();
        let mut android = Vec::new();
        for record in records {
            let id: DeviceId = record.id.parse()?;
            let device = Device {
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
            };
            match device.platform {
                Platform::Ios => ios.push(device),
                Platform::Android => android.push(device),
            }
        }

        Ok((
            Self {
                platform: Platform::Ios,
                devices: Arc::new(Mutex::new(ios)),
            },
            Self {
                platform: Platform::Android,
                devices: Arc::new(Mutex::new(android)),
            },
        ))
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

    async fn screenshot(&self, _id: &DeviceId, _out: &Path) -> Result<(), SimError> {
        Err(SimError::Unsupported(Capability::Screenshot))
    }

    async fn create(&self, _options: &CreateOptions) -> Result<DeviceId, SimError> {
        Err(SimError::Unsupported(Capability::Boot))
    }
}
