//! iOS Simulator adapter built on `simctl`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use simrack_core::{
    BootOptions, Capability, CapabilitySet, Device, DeviceId, DeviceProvider, DeviceState,
    Platform, SimError,
};
use simrack_proc::{ToolCommand, ToolRunner};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct IosRuntime {
    pub identifier: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default = "default_true", rename = "isAvailable")]
    pub is_available: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct IosDeviceType {
    pub identifier: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone)]
pub struct IosProvider {
    runner: Arc<dyn ToolRunner>,
}

impl IosProvider {
    pub fn new(runner: Arc<dyn ToolRunner>) -> Self {
        Self { runner }
    }

    pub async fn runtimes(&self) -> Result<Vec<IosRuntime>, SimError> {
        let output = self.run("runtimes").await?;
        let response: RuntimesResponse = parse_output(&output.stdout, "runtimes")?;
        Ok(response.runtimes)
    }

    pub async fn device_types(&self) -> Result<Vec<IosDeviceType>, SimError> {
        let output = self.run("devicetypes").await?;
        let response: DeviceTypesResponse = parse_output(&output.stdout, "devicetypes")?;
        Ok(response.devicetypes)
    }

    async fn listed_devices(&self) -> Result<DevicesResponse, SimError> {
        let output = self.run("devices").await?;
        parse_output(&output.stdout, "devices")
    }

    async fn run(&self, subcommand: &str) -> Result<simrack_proc::ToolOutput, SimError> {
        let output = self.runner.run(simctl_list_command(subcommand)).await?;
        if !output.success() {
            return Err(SimError::NonZeroExit {
                code: output.status,
                stderr: output.stderr_lossy(),
            });
        }
        Ok(output)
    }
}

#[async_trait]
impl DeviceProvider for IosProvider {
    fn platform(&self) -> Platform {
        Platform::Ios
    }

    async fn list(&self) -> Result<Vec<Device>, SimError> {
        let devices = self.listed_devices().await?;
        let runtimes = self.runtimes().await?;
        let device_types = self.device_types().await?;

        let runtime_by_id: HashMap<&str, &IosRuntime> = runtimes
            .iter()
            .map(|runtime| (runtime.identifier.as_str(), runtime))
            .collect();
        let type_by_id: HashMap<&str, &IosDeviceType> = device_types
            .iter()
            .map(|device_type| (device_type.identifier.as_str(), device_type))
            .collect();

        let mut listed = Vec::new();

        for (runtime_identifier, raw_devices) in &devices.devices {
            let runtime = runtime_by_id.get(runtime_identifier.as_str()).copied();
            if !is_ios_runtime(runtime_identifier, runtime) {
                continue;
            }

            let os_version = runtime
                .and_then(|runtime| (!runtime.name.is_empty()).then(|| runtime.name.clone()))
                .unwrap_or_else(|| friendly_runtime(runtime_identifier));

            for raw in raw_devices {
                if !raw.is_available {
                    continue;
                }

                let id = DeviceId::ios(&raw.udid)?;
                let model = type_by_id
                    .get(raw.device_type_identifier.as_str())
                    .map(|device_type| device_type.name.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| raw.device_type_identifier.clone());

                listed.push(Device {
                    id,
                    platform: Platform::Ios,
                    name: raw.name.clone(),
                    os_version: os_version.clone(),
                    model,
                    state: parse_state(&raw.state),
                    disk_bytes: None,
                    last_used: parse_timestamp(
                        raw.last_used_at
                            .as_deref()
                            .or(raw.last_booted_at.as_deref()),
                    ),
                    pinned: false,
                    serial: None,
                });
            }
        }

        Ok(listed)
    }

    fn capabilities(&self, _device: &Device) -> CapabilitySet {
        CapabilitySet::new()
    }

    async fn boot(&self, _id: &DeviceId, _options: BootOptions) -> Result<(), SimError> {
        Err(SimError::Unsupported(Capability::Boot))
    }

    async fn shutdown(&self, _id: &DeviceId) -> Result<(), SimError> {
        Err(SimError::Unsupported(Capability::Shutdown))
    }

    async fn wipe(&self, _id: &DeviceId) -> Result<(), SimError> {
        Err(SimError::Unsupported(Capability::Wipe))
    }

    async fn delete(&self, _id: &DeviceId) -> Result<(), SimError> {
        Err(SimError::Unsupported(Capability::Delete))
    }

    async fn screenshot(&self, _id: &DeviceId, _out: &Path) -> Result<(), SimError> {
        Err(SimError::Unsupported(Capability::Screenshot))
    }
}

fn simctl_list_command(subcommand: &str) -> ToolCommand {
    ToolCommand::new("xcrun").args(["simctl", "list", "-j", subcommand])
}

fn parse_output<T: DeserializeOwned>(bytes: &[u8], subcommand: &str) -> Result<T, SimError> {
    serde_json::from_slice(bytes)
        .map_err(|error| SimError::Parse(format!("simctl list -j {subcommand}: {error}")))
}

fn default_true() -> bool {
    true
}

fn is_ios_runtime(identifier: &str, runtime: Option<&IosRuntime>) -> bool {
    runtime
        .map(|runtime| runtime.platform.eq_ignore_ascii_case("iOS") || identifier.contains(".iOS-"))
        .unwrap_or_else(|| identifier.contains(".iOS-"))
}

fn friendly_runtime(identifier: &str) -> String {
    let suffix = identifier.rsplit('.').next().unwrap_or(identifier);
    let mut parts = suffix.split('-');
    let platform = parts.next().unwrap_or(suffix);
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        suffix.to_string()
    } else {
        format!("{platform} {}", rest.join("."))
    }
}

fn parse_state(state: &str) -> DeviceState {
    match state {
        "Booted" => DeviceState::Booted,
        "Booting" => DeviceState::Booting,
        "Shutdown" => DeviceState::ShutDown,
        "Shutting Down" => DeviceState::ShuttingDown,
        _ => DeviceState::Unknown,
    }
}

fn parse_timestamp(value: Option<&str>) -> Option<SystemTime> {
    let timestamp =
        time::OffsetDateTime::parse(value?, &time::format_description::well_known::Rfc3339).ok()?;
    let seconds = timestamp.unix_timestamp();
    if seconds < 0 {
        return None;
    }
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds as u64))
}

#[derive(Debug, Deserialize)]
struct DevicesResponse {
    #[serde(default)]
    devices: std::collections::BTreeMap<String, Vec<RawDevice>>,
}

#[derive(Debug, Deserialize)]
struct RawDevice {
    #[serde(default)]
    udid: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    state: String,
    #[serde(default = "default_true", rename = "isAvailable")]
    is_available: bool,
    #[serde(default, rename = "deviceTypeIdentifier")]
    device_type_identifier: String,
    #[serde(default, rename = "lastUsedAt")]
    last_used_at: Option<String>,
    #[serde(default, rename = "lastBootedAt")]
    last_booted_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RuntimesResponse {
    #[serde(default)]
    runtimes: Vec<IosRuntime>,
}

#[derive(Debug, Deserialize)]
struct DeviceTypesResponse {
    #[serde(default)]
    devicetypes: Vec<IosDeviceType>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_proc::{FakeResponse, FakeRunner};
    use std::ffi::OsString;
    use std::path::PathBuf;

    const DEVICES_TYPICAL: &str = include_str!("../tests/fixtures/simctl/devices-typical.json");
    const RUNTIMES_TYPICAL: &str = include_str!("../tests/fixtures/simctl/runtimes-typical.json");
    const DEVICETYPES_TYPICAL: &str =
        include_str!("../tests/fixtures/simctl/devicetypes-typical.json");
    const DEVICES_EMPTY: &str = include_str!("../tests/fixtures/simctl/devices-empty.json");
    const RUNTIMES_EMPTY: &str = include_str!("../tests/fixtures/simctl/runtimes-empty.json");
    const DEVICETYPES_EMPTY: &str = include_str!("../tests/fixtures/simctl/devicetypes-empty.json");
    const DEVICES_EDGE: &str = include_str!("../tests/fixtures/simctl/devices-edge.json");
    const DEVICES_MALFORMED: &str = include_str!("../tests/fixtures/simctl/devices-malformed.json");

    fn command(subcommand: &str) -> ToolCommand {
        ToolCommand::new("xcrun").args(["simctl", "list", "-j", subcommand])
    }

    fn script(fake: &FakeRunner, devices: &str, runtimes: &str, devicetypes: &str) {
        fake.script(command("devices"), FakeResponse::ok(devices));
        fake.script(command("runtimes"), FakeResponse::ok(runtimes));
        fake.script(command("devicetypes"), FakeResponse::ok(devicetypes));
    }

    fn provider(fake: FakeRunner) -> IosProvider {
        IosProvider::new(Arc::new(fake))
    }

    #[tokio::test]
    async fn lists_typical_devices() {
        let fake = FakeRunner::new();
        script(
            &fake,
            DEVICES_TYPICAL,
            RUNTIMES_TYPICAL,
            DEVICETYPES_TYPICAL,
        );
        let devices = provider(fake.clone()).list().await.unwrap();

        assert!(!devices.is_empty());
        let first = &devices[0];
        assert_eq!(first.platform, Platform::Ios);
        assert!(first.id.to_string().starts_with("ios:"));
        assert_eq!(first.os_version, "iOS 26.2");
        assert_eq!(first.model, "iPhone 17 Pro");
        assert_eq!(first.state, DeviceState::ShutDown);
        assert!(first.last_used.is_some());
        assert!(!first.pinned);
    }

    #[tokio::test]
    async fn empty_listing_is_empty() {
        let fake = FakeRunner::new();
        script(&fake, DEVICES_EMPTY, RUNTIMES_EMPTY, DEVICETYPES_EMPTY);
        let devices = provider(fake).list().await.unwrap();
        assert!(devices.is_empty());
    }

    #[tokio::test]
    async fn drops_unavailable_devices_ignores_unknown_fields_and_watchos() {
        let fake = FakeRunner::new();
        script(&fake, DEVICES_EDGE, RUNTIMES_TYPICAL, DEVICETYPES_TYPICAL);
        let devices = provider(fake).list().await.unwrap();

        assert_eq!(devices.len(), 1);
        let device = &devices[0];
        assert_eq!(device.name, "Visible iPhone");
        assert_eq!(device.state, DeviceState::Booting);
        assert_eq!(device.model, "iPhone 17 Pro");
        assert!(device.last_used.is_some());
    }

    #[tokio::test]
    async fn malformed_json_is_a_parse_error() {
        let fake = FakeRunner::new();
        script(
            &fake,
            DEVICES_MALFORMED,
            RUNTIMES_TYPICAL,
            DEVICETYPES_TYPICAL,
        );
        let error = provider(fake).list().await.unwrap_err();
        assert!(matches!(error, SimError::Parse(_)));
    }

    #[tokio::test]
    async fn command_builder_uses_exact_arguments() {
        let fake = FakeRunner::new();
        script(
            &fake,
            DEVICES_TYPICAL,
            RUNTIMES_TYPICAL,
            DEVICETYPES_TYPICAL,
        );
        let _ = provider(fake.clone()).list().await.unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                (
                    PathBuf::from("xcrun"),
                    vec![
                        OsString::from("simctl"),
                        OsString::from("list"),
                        OsString::from("-j"),
                        OsString::from("devices")
                    ]
                ),
                (
                    PathBuf::from("xcrun"),
                    vec![
                        OsString::from("simctl"),
                        OsString::from("list"),
                        OsString::from("-j"),
                        OsString::from("runtimes")
                    ]
                ),
                (
                    PathBuf::from("xcrun"),
                    vec![
                        OsString::from("simctl"),
                        OsString::from("list"),
                        OsString::from("-j"),
                        OsString::from("devicetypes")
                    ]
                )
            ]
        );
    }

    #[tokio::test]
    async fn runtimes_and_device_types_parse() {
        let fake = FakeRunner::new();
        script(
            &fake,
            DEVICES_TYPICAL,
            RUNTIMES_TYPICAL,
            DEVICETYPES_TYPICAL,
        );
        let provider = provider(fake);

        let runtimes = provider.runtimes().await.unwrap();
        assert!(runtimes
            .iter()
            .any(|runtime| runtime.name == "iOS 26.2" && runtime.platform == "iOS"));

        let device_types = provider.device_types().await.unwrap();
        assert!(device_types
            .iter()
            .any(|device_type| device_type.name == "iPhone 17 Pro"));
    }
}
