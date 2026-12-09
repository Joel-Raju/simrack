//! iOS Simulator adapter built on `simctl`.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use simrack_core::appearance::{Appearance, RuntimeControls};
use simrack_core::location::Location;
use simrack_core::record::Recording;
use simrack_core::rotate::Rotation;
use simrack_core::{
    BootOptions, Capability, CapabilitySet, CreateOptions, Device, DeviceId, DeviceProvider,
    DeviceState, Platform, SimError,
};
use simrack_proc::{ToolCommand, ToolOutput, ToolRunner};
use tokio::time::sleep;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IosCatalog {
    pub device_types: Vec<IosDeviceType>,
    pub runtimes: Vec<IosRuntime>,
}

#[derive(Clone)]
pub struct IosProvider {
    runner: Arc<dyn ToolRunner>,
    temp_dir: PathBuf,
}

impl IosProvider {
    pub fn new(runner: Arc<dyn ToolRunner>) -> Self {
        Self {
            runner,
            temp_dir: std::env::temp_dir(),
        }
    }

    /// Use a specific directory for the temporary push payload. Tests use this
    /// to assert the file is removed on success and failure.
    pub fn with_temp_dir(mut self, temp_dir: PathBuf) -> Self {
        self.temp_dir = temp_dir;
        self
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

    /// Device types and available runtimes for the create flow.
    pub async fn catalog(&self) -> Result<IosCatalog, SimError> {
        let device_types = self.device_types().await?;
        let runtimes: Vec<IosRuntime> = self
            .runtimes()
            .await?
            .into_iter()
            .filter(|runtime| runtime.is_available)
            .collect();
        Ok(IosCatalog {
            device_types,
            runtimes,
        })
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

    async fn execute(&self, command: ToolCommand) -> Result<ToolOutput, SimError> {
        self.runner.run(command).await
    }

    async fn ensure_booted(&self, id: &DeviceId) -> Result<(), SimError> {
        let devices = self.listed_devices().await?;
        let raw = devices
            .devices
            .values()
            .flatten()
            .find(|device| device.udid == id.value())
            .ok_or_else(|| SimError::State(format!("device not found: {id}")))?;
        if parse_state(&raw.state) != DeviceState::Booted {
            return Err(SimError::State(
                "boot the simulator before using this control".to_string(),
            ));
        }
        Ok(())
    }

    async fn wait_for_exit(&self, pid: u32) -> Result<(), SimError> {
        let pid = pid.to_string();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = self
                .runner
                .run(ToolCommand::new("kill").args(["-0", pid.as_str()]))
                .await?;
            if !output.success() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(SimError::Timeout);
            }
            sleep(Duration::from_millis(50)).await;
        }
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
        [
            Capability::Boot,
            Capability::Shutdown,
            Capability::Restart,
            Capability::Wipe,
            Capability::Delete,
            Capability::OpenUrl,
            Capability::Push,
            Capability::Appearance,
            Capability::StatusBar,
            Capability::AddMedia,
            Capability::Install,
        ]
        .into_iter()
        .collect()
    }

    async fn boot(&self, id: &DeviceId, options: BootOptions) -> Result<(), SimError> {
        ensure_ios(id)?;
        let output = self.execute(simctl(&["boot", id.value()])).await?;
        if !output.success() && !is_state_error(&output, &["booted"]) {
            return Err(nonzero(output));
        }

        if !options.headless {
            let output = self.execute(open_device_hub(id.value())).await?;
            if !output.success() {
                return Err(nonzero(output));
            }
        }
        Ok(())
    }

    async fn shutdown(&self, id: &DeviceId) -> Result<(), SimError> {
        ensure_ios(id)?;
        let output = self.execute(simctl(&["shutdown", id.value()])).await?;
        if !output.success() && !is_state_error(&output, &["shutdown", "shut down"]) {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn restart(&self, id: &DeviceId, options: BootOptions) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.shutdown(id).await?;

        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let devices = self.listed_devices().await?;
            if raw_state(&devices, id) == Some(DeviceState::ShutDown) {
                break;
            }
            if Instant::now() >= deadline {
                return Err(SimError::Timeout);
            }
            sleep(Duration::from_millis(200)).await;
        }

        self.boot(id, options).await
    }

    async fn wipe(&self, id: &DeviceId) -> Result<(), SimError> {
        self.shutdown(id).await?;
        let output = self.execute(simctl(&["erase", id.value()])).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn delete(&self, id: &DeviceId) -> Result<(), SimError> {
        self.shutdown(id).await?;
        let output = self.execute(simctl(&["delete", id.value()])).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn screenshot(&self, id: &DeviceId, out: &Path) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let out = out
            .to_str()
            .ok_or_else(|| SimError::InvalidInput("screenshot path is not UTF-8".to_string()))?;
        let output = self
            .execute(simctl(&["io", id.value(), "screenshot", out]))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn start_recording(&self, id: &DeviceId, out: &Path) -> Result<Recording, SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let out_str = out
            .to_str()
            .ok_or_else(|| SimError::InvalidInput("recording path is not UTF-8".to_string()))?;
        let pid = self
            .runner
            .spawn_detached(ToolCommand::new("xcrun").args([
                "simctl",
                "io",
                id.value(),
                "recordVideo",
                "--codec",
                "h264",
                out_str,
            ]))
            .await?;

        Ok(Recording {
            pid,
            out: out.to_path_buf(),
            serial: None,
            remote: None,
        })
    }

    async fn stop_recording(&self, id: &DeviceId, recording: &Recording) -> Result<(), SimError> {
        ensure_ios(id)?;
        let pid = recording.pid.to_string();

        let output = self
            .runner
            .run(ToolCommand::new("kill").args(["-INT", pid.as_str()]))
            .await?;
        if !output.success() && !recording.out.exists() {
            return Err(nonzero(output));
        }

        self.wait_for_exit(recording.pid).await
    }

    async fn rotate(&self, device: &Device, direction: Rotation) -> Result<(), SimError> {
        ensure_ios(&device.id)?;
        self.ensure_booted(&device.id).await?;

        // DeviceHub may still be launching after a boot; retry the script while
        // it has no window yet.
        let mut attempts = 0;
        loop {
            attempts += 1;
            let output = self
                .execute(rotate_command(&device.name, direction))
                .await?;
            if output.success() {
                return Ok(());
            }

            let stderr = output.stderr_lossy();
            let launching = stderr.contains("Invalid index")
                || stderr.contains("Can’t get window")
                || stderr.contains("Can't get window");
            if launching && attempts < 5 {
                sleep(Duration::from_millis(400)).await;
                continue;
            }

            if stderr.contains("not found in the DeviceHub sidebar") {
                return Err(SimError::State(format!(
                    "DeviceHub has no sidebar entry for {}. Open the simulator in DeviceHub first.",
                    device.name
                )));
            }
            if stderr.contains("more than one DeviceHub sidebar row") {
                return Err(SimError::State(format!(
                    "more than one booted simulator is named {}. Rename one in DeviceHub, then retry.",
                    device.name
                )));
            }
            if stderr.contains("Accessibility")
                || stderr.contains("assistive")
                || stderr.contains("not allowed")
            {
                return Err(SimError::Permission(
                    "Accessibility is needed to rotate an iOS simulator".to_string(),
                ));
            }
            if stderr.contains("Can’t get application \"DeviceHub\"")
                || stderr.contains("Can't get application \"DeviceHub\"")
            {
                return Err(SimError::NotFound("DeviceHub".to_string()));
            }
            return Err(nonzero(output));
        }
    }

    async fn set_location(&self, id: &DeviceId, location: Location) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let pair = location.simctl_arg();
        let output = self
            .execute(simctl(&["location", id.value(), "set", pair.as_str()]))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn clear_location(&self, id: &DeviceId) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let output = self
            .execute(simctl(&["location", id.value(), "clear"]))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn open_url(&self, id: &DeviceId, url: &str) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let output = self.execute(simctl(&["openurl", id.value(), url])).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn push(&self, id: &DeviceId, bundle_id: &str, payload: &str) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;
        if bundle_id.trim().is_empty() {
            return Err(SimError::InvalidInput(
                "a bundle id is required for a push notification".to_string(),
            ));
        }
        serde_json::from_str::<serde_json::Value>(payload).map_err(|error| {
            SimError::InvalidInput(format!("payload is not valid JSON: {error}"))
        })?;

        // NamedTempFile removes the payload when it drops, including on the
        // error paths below.
        let mut file = tempfile::NamedTempFile::new_in(&self.temp_dir)?;
        file.write_all(payload.as_bytes())?;
        let path = file.path().to_str().ok_or_else(|| {
            SimError::InvalidInput("temporary payload path is not UTF-8".to_string())
        })?;

        let output = self
            .execute(simctl(&["push", id.value(), bundle_id, path]))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn set_appearance(&self, id: &DeviceId, appearance: Appearance) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let output = self
            .execute(simctl(&[
                "ui",
                id.value(),
                "appearance",
                appearance.simctl_arg(),
            ]))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn set_clean_status_bar(&self, id: &DeviceId, enabled: bool) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let output = if enabled {
            self.execute(simctl(&[
                "status_bar",
                id.value(),
                "override",
                "--time",
                "9:41",
                "--batteryState",
                "charged",
                "--batteryLevel",
                "100",
                "--cellularBars",
                "4",
                "--wifiBars",
                "3",
            ]))
            .await?
        } else {
            self.execute(simctl(&["status_bar", id.value(), "clear"]))
                .await?
        };
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn runtime_controls(&self, id: &DeviceId) -> Result<RuntimeControls, SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;

        let appearance = self
            .execute(simctl(&["ui", id.value(), "appearance"]))
            .await?;
        let dark = if appearance.success() {
            Appearance::from_simctl(&appearance.stdout_lossy()).map(Appearance::is_dark)
        } else {
            None
        };

        let status = self
            .execute(simctl(&["status_bar", id.value(), "list"]))
            .await?;
        let clean_status_bar = if status.success() {
            Some(status.stdout_lossy().lines().any(|line| {
                let line = line.trim();
                !line.is_empty()
                    && !line.starts_with("Current Status Bar Overrides")
                    && line.contains(':')
            }))
        } else {
            None
        };

        Ok(RuntimeControls {
            dark,
            airplane: None,
            clean_status_bar,
        })
    }

    async fn add_media(&self, id: &DeviceId, paths: &[PathBuf]) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;
        if paths.is_empty() {
            return Err(SimError::InvalidInput(
                "choose at least one media file".to_string(),
            ));
        }

        let mut command = simctl(&["addmedia", id.value()]);
        for path in paths {
            let path = path
                .to_str()
                .ok_or_else(|| SimError::InvalidInput("media path is not UTF-8".to_string()))?;
            command = command.arg(path);
        }
        let output = self.execute(command).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn install(&self, id: &DeviceId, path: &Path) -> Result<(), SimError> {
        ensure_ios(id)?;
        self.ensure_booted(id).await?;
        let path = path
            .to_str()
            .ok_or_else(|| SimError::InvalidInput("app path is not UTF-8".to_string()))?;

        let output = self.execute(simctl(&["install", id.value(), path])).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn create(&self, options: &CreateOptions) -> Result<DeviceId, SimError> {
        if !valid_name(&options.name) {
            return Err(SimError::InvalidInput(format!(
                "invalid simulator name {:?}; use 1-64 letters, digits, '.', '_', ' ' or '-'",
                options.name
            )));
        }
        if options.device_type.trim().is_empty() || options.runtime.trim().is_empty() {
            return Err(SimError::InvalidInput(
                "device type and runtime are required".to_string(),
            ));
        }

        let output = self
            .execute(simctl(&[
                "create",
                &options.name,
                &options.device_type,
                &options.runtime,
            ]))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }

        let udid = String::from_utf8_lossy(&output.stdout).trim().to_string();
        DeviceId::ios(udid).map_err(|error| {
            SimError::Parse(format!("simctl create returned an invalid UDID: {error}"))
        })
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

fn simctl(args: &[&str]) -> ToolCommand {
    let mut command = ToolCommand::new("xcrun").arg("simctl");
    for arg in args {
        command = command.arg(*arg);
    }
    command
}

fn open_device_hub(udid: &str) -> ToolCommand {
    // DeviceHub's URL scheme focuses the requested simulator directly, the
    // same route Expo uses on Xcode 27+. `open -a DeviceHub` only brings the
    // full app forward.
    ToolCommand::new("open").arg(format!("devices://device/open?id={udid}"))
}

/// Public-UI rotation for DeviceHub (ADR 0003). The device name and key code
/// are passed as `osascript` arguments, never interpolated into the script, so
/// hostile device names cannot inject AppleScript.
const ROTATE_SCRIPT: &str = r#"on run argv
  set deviceName to item 1 of argv
  set kc to (item 2 of argv) as integer
  tell application "DeviceHub" to activate
  tell application "System Events"
    tell process "DeviceHub"
      set winName to (get name of window 1) as text
      if not (winName starts with deviceName) then
        set els to (entire contents of window 1)
        set foundRows to {}
        repeat with e in els
          set nm to ""
          try
            set nm to (get name of e) as text
          end try
          if nm is deviceName then
            try
              set cellEl to (get value of attribute "AXParent" of e)
              if (get role of cellEl) is "AXCell" then
                set rowEl to (get value of attribute "AXParent" of cellEl)
                if (get role of rowEl) is "AXRow" then
                  set end of foundRows to rowEl
                end if
              end if
            end try
          end if
        end repeat
        if (count of foundRows) is 0 then error "simrack: device not found in the DeviceHub sidebar"
        if (count of foundRows) > 1 then error "simrack: more than one DeviceHub sidebar row matches this device"
        set selected of (item 1 of foundRows) to true
        delay 0.2
      end if
    end tell
  end tell
  tell application "System Events"
    key code kc using command down
  end tell
  return "ok"
end run"#;

fn rotate_command(device_name: &str, direction: Rotation) -> ToolCommand {
    ToolCommand::new("osascript")
        .arg("-e")
        .arg(ROTATE_SCRIPT)
        .arg(device_name)
        .arg(direction.keycode().to_string())
}

/// Whether the current process may drive other apps with the Accessibility API.
/// This check never prompts; the UI shows its own explainer and System Settings
/// button before the user retries.
#[cfg(target_os = "macos")]
pub fn accessibility_trusted() -> bool {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
    }

    // SAFETY: no arguments and no pointers; reads a process-wide TCC flag.
    unsafe { AXIsProcessTrusted() != 0 }
}

#[cfg(not(target_os = "macos"))]
pub fn accessibility_trusted() -> bool {
    false
}

fn nonzero(output: ToolOutput) -> SimError {
    SimError::NonZeroExit {
        code: output.status,
        stderr: output.stderr_lossy(),
    }
}

fn is_state_error(output: &ToolOutput, expected: &[&str]) -> bool {
    if output.success() {
        return false;
    }
    let stderr = output.stderr_lossy().to_ascii_lowercase();
    expected.iter().any(|text| stderr.contains(text))
}

fn ensure_ios(id: &DeviceId) -> Result<(), SimError> {
    if id.platform() == Platform::Ios {
        Ok(())
    } else {
        Err(SimError::InvalidInput(format!("not an iOS device: {id}")))
    }
}

fn raw_state(response: &DevicesResponse, id: &DeviceId) -> Option<DeviceState> {
    response
        .devices
        .values()
        .flatten()
        .find(|device| device.udid == id.value())
        .map(|device| parse_state(&device.state))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, ' ' | '.' | '_' | '-')
        })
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
    use proptest::prelude::*;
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

    proptest! {
        #[test]
        fn simctl_json_parser_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..2048)) {
            let _ = parse_output::<DevicesResponse>(&bytes, "devices");
            let _ = parse_output::<RuntimesResponse>(&bytes, "runtimes");
            let _ = parse_output::<DeviceTypesResponse>(&bytes, "devicetypes");
            let _ = parse_output::<serde_json::Value>(&bytes, "devices");
        }
    }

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

    const IOS_UDID: &str = "123E4567-E89B-12D3-A456-426614174000";

    fn ios_id() -> DeviceId {
        DeviceId::ios(IOS_UDID).unwrap()
    }

    fn device_hub_url() -> String {
        format!("devices://device/open?id={IOS_UDID}")
    }

    fn call(program: &str, args: &[&str]) -> (PathBuf, Vec<OsString>) {
        (
            PathBuf::from(program),
            args.iter().map(OsString::from).collect(),
        )
    }

    fn devices_with_state(state: &str) -> String {
        format!(
            r#"{{"devices":{{"com.apple.CoreSimulator.SimRuntime.iOS-26-2":[{{"udid":"{IOS_UDID}","name":"iPhone","state":"{state}","isAvailable":true}}]}}}}"#
        )
    }

    fn booted_device(name: &str) -> Device {
        Device {
            id: ios_id(),
            platform: Platform::Ios,
            name: name.to_string(),
            os_version: "iOS 26.2".to_string(),
            model: "iPad".to_string(),
            state: DeviceState::Booted,
            disk_bytes: None,
            last_used: None,
            pinned: false,
            serial: None,
        }
    }

    fn script_lifecycle(fake: &FakeRunner, boot_stderr: Option<&str>) {
        let boot = match boot_stderr {
            Some(stderr) => FakeResponse::failed(1, stderr),
            None => FakeResponse::ok(""),
        };
        fake.script(simctl(&["boot", IOS_UDID]), boot);
        fake.script(open_device_hub(IOS_UDID), FakeResponse::ok(""));
    }

    #[tokio::test]
    async fn boot_runs_simctl_then_devicehub() {
        let fake = FakeRunner::new();
        script_lifecycle(&fake, None);
        provider(fake.clone())
            .boot(&ios_id(), BootOptions::default())
            .await
            .unwrap();

        let url = device_hub_url();
        assert_eq!(
            fake.calls(),
            vec![
                call("xcrun", &["simctl", "boot", IOS_UDID]),
                call("open", &[url.as_str()])
            ]
        );
    }

    #[tokio::test]
    async fn already_booted_counts_as_success() {
        let fake = FakeRunner::new();
        script_lifecycle(
            &fake,
            Some("Unable to boot device in current state: Booted"),
        );
        provider(fake.clone())
            .boot(&ios_id(), BootOptions::default())
            .await
            .unwrap();
        assert_eq!(fake.calls().len(), 2);
    }

    #[tokio::test]
    async fn headless_boot_skips_the_ui() {
        let fake = FakeRunner::new();
        fake.script(simctl(&["boot", IOS_UDID]), FakeResponse::ok(""));
        provider(fake.clone())
            .boot(
                &ios_id(),
                BootOptions {
                    headless: true,
                    ..BootOptions::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(
            fake.calls(),
            vec![call("xcrun", &["simctl", "boot", IOS_UDID])]
        );
    }

    #[tokio::test]
    async fn shutdown_is_idempotent() {
        let fake = FakeRunner::new();
        fake.script(
            simctl(&["shutdown", IOS_UDID]),
            FakeResponse::failed(1, "current state: Shutdown"),
        );
        provider(fake.clone()).shutdown(&ios_id()).await.unwrap();
        assert_eq!(fake.calls().len(), 1);
    }

    #[tokio::test]
    async fn wipe_shuts_down_then_erases() {
        let fake = FakeRunner::new();
        fake.script(simctl(&["shutdown", IOS_UDID]), FakeResponse::ok(""));
        fake.script(simctl(&["erase", IOS_UDID]), FakeResponse::ok(""));
        provider(fake.clone()).wipe(&ios_id()).await.unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                call("xcrun", &["simctl", "shutdown", IOS_UDID]),
                call("xcrun", &["simctl", "erase", IOS_UDID])
            ]
        );
    }

    #[tokio::test]
    async fn delete_shuts_down_then_deletes() {
        let fake = FakeRunner::new();
        fake.script(simctl(&["shutdown", IOS_UDID]), FakeResponse::ok(""));
        fake.script(simctl(&["delete", IOS_UDID]), FakeResponse::ok(""));
        provider(fake.clone()).delete(&ios_id()).await.unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                call("xcrun", &["simctl", "shutdown", IOS_UDID]),
                call("xcrun", &["simctl", "delete", IOS_UDID])
            ]
        );
    }

    #[tokio::test]
    async fn restart_waits_for_shutdown_then_boots() {
        let fake = FakeRunner::new();
        fake.script(simctl(&["shutdown", IOS_UDID]), FakeResponse::ok(""));
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Shutdown")),
        );
        fake.script(simctl(&["boot", IOS_UDID]), FakeResponse::ok(""));
        fake.script(open_device_hub(IOS_UDID), FakeResponse::ok(""));

        provider(fake.clone())
            .restart(&ios_id(), BootOptions::default())
            .await
            .unwrap();

        let url = device_hub_url();
        assert_eq!(
            fake.calls(),
            vec![
                call("xcrun", &["simctl", "shutdown", IOS_UDID]),
                call("xcrun", &["simctl", "list", "-j", "devices"]),
                call("xcrun", &["simctl", "boot", IOS_UDID]),
                call("open", &[url.as_str()])
            ]
        );
    }

    #[tokio::test]
    async fn create_returns_the_new_device_id() {
        let fake = FakeRunner::new();
        fake.script(
            simctl(&[
                "create",
                "New iPhone",
                "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro",
                "com.apple.CoreSimulator.SimRuntime.iOS-26-2",
            ]),
            FakeResponse::ok(format!("{IOS_UDID}\n")),
        );

        let created = provider(fake.clone())
            .create(&CreateOptions {
                name: "New iPhone".to_string(),
                device_type: "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro".to_string(),
                runtime: "com.apple.CoreSimulator.SimRuntime.iOS-26-2".to_string(),
            })
            .await
            .unwrap();

        assert_eq!(created, ios_id());
        assert_eq!(fake.calls().len(), 1);
    }

    #[tokio::test]
    async fn invalid_name_is_rejected_before_any_command() {
        let fake = FakeRunner::new();
        let error = provider(fake.clone())
            .create(&CreateOptions {
                name: "bad/name".to_string(),
                device_type: "type".to_string(),
                runtime: "runtime".to_string(),
            })
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::InvalidInput(_)));
        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn android_id_is_rejected_before_any_command() {
        let fake = FakeRunner::new();
        let android = DeviceId::android("Pixel_9a").unwrap();
        let error = provider(fake.clone())
            .boot(&android, BootOptions::default())
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::InvalidInput(_)));
        assert!(fake.calls().is_empty());
    }

    #[ignore = "requires a real Xcode and simctl"]
    #[tokio::test]
    async fn it_lists_real_simulators() {
        let provider = IosProvider::new(Arc::new(simrack_proc::RealRunner));
        let devices = provider.list().await.unwrap();
        assert!(!devices.is_empty(), "expected at least one simulator");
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

    #[tokio::test]
    async fn recording_start_and_stop_sequence() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        let provider = provider(fake.clone());
        let out = Path::new("/tmp/recording.mp4");

        let recording = provider.start_recording(&ios_id(), out).await.unwrap();
        assert_eq!(recording.pid, 4242);

        fake.script(
            ToolCommand::new("kill").args(["-INT", "4242"]),
            FakeResponse::ok(""),
        );
        fake.script(
            ToolCommand::new("kill").args(["-0", "4242"]),
            FakeResponse::failed(1, ""),
        );
        provider
            .stop_recording(&ios_id(), &recording)
            .await
            .unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                call("xcrun", &["simctl", "list", "-j", "devices"]),
                call(
                    "xcrun",
                    &[
                        "simctl",
                        "io",
                        IOS_UDID,
                        "recordVideo",
                        "--codec",
                        "h264",
                        "/tmp/recording.mp4"
                    ]
                ),
                call("kill", &["-INT", "4242"]),
                call("kill", &["-0", "4242"])
            ]
        );
    }

    #[tokio::test]
    async fn rotate_passes_the_device_name_as_an_osascript_argument() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        let hostile = r#"iPad " & (do shell script "echo pwned") & ""#;
        fake.script(
            rotate_command(hostile, Rotation::Right),
            FakeResponse::ok("ok\n"),
        );

        provider(fake.clone())
            .rotate(&booted_device(hostile), Rotation::Right)
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(
            calls[0],
            call("xcrun", &["simctl", "list", "-j", "devices"])
        );
        assert_eq!(calls[1].0, PathBuf::from("osascript"));
        assert_eq!(calls[1].1[0], "-e");
        assert_eq!(calls[1].1[1], ROTATE_SCRIPT);
        assert_eq!(calls[1].1[2], hostile);
        assert_eq!(calls[1].1[3], "124");
        assert!(
            !ROTATE_SCRIPT.contains("pwned"),
            "the device name must not be interpolated into the script"
        );
    }

    #[tokio::test]
    async fn rotate_left_uses_the_left_arrow_keycode() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            rotate_command("iPhone", Rotation::Left),
            FakeResponse::ok("ok\n"),
        );

        provider(fake.clone())
            .rotate(&booted_device("iPhone"), Rotation::Left)
            .await
            .unwrap();

        assert_eq!(fake.calls()[1].1[3], "123");
    }

    #[tokio::test]
    async fn rotate_maps_a_missing_device_hub_row_to_a_state_error() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            rotate_command("iPhone", Rotation::Right),
            FakeResponse::failed(1, "simrack: device not found in the DeviceHub sidebar\n"),
        );

        let error = provider(fake)
            .rotate(&booted_device("iPhone"), Rotation::Right)
            .await
            .unwrap_err();
        assert!(matches!(error, SimError::State(_)), "{error:?}");
    }

    #[tokio::test]
    async fn location_sets_and_clears_with_simctl() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&["location", IOS_UDID, "set", "37.8199,-122.4783"]),
            FakeResponse::ok(""),
        );
        fake.script(
            simctl(&["location", IOS_UDID, "clear"]),
            FakeResponse::ok(""),
        );

        let location = Location::new(37.8199, -122.4783).unwrap();
        let provider = provider(fake.clone());
        provider.set_location(&ios_id(), location).await.unwrap();
        provider.clear_location(&ios_id()).await.unwrap();

        assert_eq!(
            fake.calls()[1],
            call(
                "xcrun",
                &["simctl", "location", IOS_UDID, "set", "37.8199,-122.4783"]
            )
        );
        assert_eq!(
            fake.calls()[3],
            call("xcrun", &["simctl", "location", IOS_UDID, "clear"])
        );
    }

    #[tokio::test]
    async fn open_url_uses_simctl_openurl() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&["openurl", IOS_UDID, "https://example.com"]),
            FakeResponse::ok(""),
        );

        provider(fake.clone())
            .open_url(&ios_id(), "https://example.com")
            .await
            .unwrap();

        assert_eq!(
            fake.calls()[1],
            call(
                "xcrun",
                &["simctl", "openurl", IOS_UDID, "https://example.com"]
            )
        );
    }

    #[tokio::test]
    async fn push_writes_and_removes_a_temp_payload() {
        let temp = tempfile::TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script_prefix(
            simctl(&["push", IOS_UDID, "com.example.app"]),
            FakeResponse::ok(""),
        );

        let provider = provider(fake.clone()).with_temp_dir(temp.path().to_path_buf());
        provider
            .push(&ios_id(), "com.example.app", r#"{"aps":{"alert":"hi"}}"#)
            .await
            .unwrap();

        let calls = fake.calls();
        let push = &calls[1];
        assert_eq!(push.1[0], "simctl");
        assert_eq!(push.1[1], "push");
        assert_eq!(push.1[2], IOS_UDID);
        assert_eq!(push.1[3], "com.example.app");
        let payload_path = PathBuf::from(&push.1[4]);
        assert!(
            !payload_path.exists(),
            "the temp payload should be removed after success"
        );
        assert_eq!(
            std::fs::read_dir(temp.path()).unwrap().count(),
            0,
            "the temp directory should be empty"
        );
    }

    #[tokio::test]
    async fn push_removes_the_temp_payload_on_failure() {
        let temp = tempfile::TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script_prefix(
            simctl(&["push", IOS_UDID, "com.example.app"]),
            FakeResponse::failed(1, "push failed"),
        );

        let provider = provider(fake.clone()).with_temp_dir(temp.path().to_path_buf());
        let error = provider
            .push(&ios_id(), "com.example.app", r#"{"aps":{"alert":"hi"}}"#)
            .await
            .unwrap_err();
        assert!(matches!(error, SimError::NonZeroExit { .. }), "{error:?}");

        let payload_path = PathBuf::from(&fake.calls()[1].1[4]);
        assert!(
            !payload_path.exists(),
            "the temp payload should be removed after failure"
        );
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn push_rejects_invalid_json_before_running_simctl() {
        let temp = tempfile::TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );

        let provider = provider(fake.clone()).with_temp_dir(temp.path().to_path_buf());
        let error = provider
            .push(&ios_id(), "com.example.app", "{not json")
            .await
            .unwrap_err();
        assert!(matches!(error, SimError::InvalidInput(_)), "{error:?}");
        assert_eq!(fake.calls().len(), 1, "only the device list should run");
    }

    #[tokio::test]
    async fn appearance_dark_and_light_use_simctl_ui() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&["ui", IOS_UDID, "appearance", "dark"]),
            FakeResponse::ok(""),
        );
        fake.script(
            simctl(&["ui", IOS_UDID, "appearance", "light"]),
            FakeResponse::ok(""),
        );

        let provider = provider(fake.clone());
        provider
            .set_appearance(&ios_id(), Appearance::Dark)
            .await
            .unwrap();
        provider
            .set_appearance(&ios_id(), Appearance::Light)
            .await
            .unwrap();

        assert_eq!(
            fake.calls()[1],
            call("xcrun", &["simctl", "ui", IOS_UDID, "appearance", "dark"])
        );
        assert_eq!(
            fake.calls()[3],
            call("xcrun", &["simctl", "ui", IOS_UDID, "appearance", "light"])
        );
    }

    #[tokio::test]
    async fn appearance_status_bar_override_and_clear() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&[
                "status_bar",
                IOS_UDID,
                "override",
                "--time",
                "9:41",
                "--batteryState",
                "charged",
                "--batteryLevel",
                "100",
                "--cellularBars",
                "4",
                "--wifiBars",
                "3",
            ]),
            FakeResponse::ok(""),
        );
        fake.script(
            simctl(&["status_bar", IOS_UDID, "clear"]),
            FakeResponse::ok(""),
        );

        let provider = provider(fake.clone());
        provider
            .set_clean_status_bar(&ios_id(), true)
            .await
            .unwrap();
        provider
            .set_clean_status_bar(&ios_id(), false)
            .await
            .unwrap();

        assert_eq!(
            fake.calls()[1],
            call(
                "xcrun",
                &[
                    "simctl",
                    "status_bar",
                    IOS_UDID,
                    "override",
                    "--time",
                    "9:41",
                    "--batteryState",
                    "charged",
                    "--batteryLevel",
                    "100",
                    "--cellularBars",
                    "4",
                    "--wifiBars",
                    "3"
                ]
            )
        );
        assert_eq!(
            fake.calls()[3],
            call("xcrun", &["simctl", "status_bar", IOS_UDID, "clear"])
        );
    }

    #[tokio::test]
    async fn appearance_runtime_controls_read_the_device() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&["ui", IOS_UDID, "appearance"]),
            FakeResponse::ok("dark\n"),
        );
        fake.script(
            simctl(&["status_bar", IOS_UDID, "list"]),
            FakeResponse::ok(
                "Current Status Bar Overrides:\n=============================\nTime: 9:41\n",
            ),
        );

        let controls = provider(fake).runtime_controls(&ios_id()).await.unwrap();
        assert_eq!(controls.dark, Some(true));
        assert_eq!(controls.clean_status_bar, Some(true));
        assert_eq!(controls.airplane, None);
    }

    #[test]
    fn appearance_capabilities_follow_platform() {
        let capabilities = provider(FakeRunner::new()).capabilities(&booted_device("iPad"));
        assert!(capabilities.contains(Capability::Appearance));
        assert!(capabilities.contains(Capability::StatusBar));
        assert!(!capabilities.contains(Capability::AirplaneMode));
    }

    #[tokio::test]
    async fn media_add_uses_simctl_addmedia() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&["addmedia", IOS_UDID, "/tmp/a.png", "/tmp/b.mov"]),
            FakeResponse::ok(""),
        );

        provider(fake.clone())
            .add_media(
                &ios_id(),
                &[PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b.mov")],
            )
            .await
            .unwrap();

        assert_eq!(
            fake.calls()[1],
            call(
                "xcrun",
                &["simctl", "addmedia", IOS_UDID, "/tmp/a.png", "/tmp/b.mov"]
            )
        );
    }

    #[tokio::test]
    async fn install_uses_simctl_install() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&["install", IOS_UDID, "/tmp/My.app"]),
            FakeResponse::ok(""),
        );

        provider(fake.clone())
            .install(&ios_id(), Path::new("/tmp/My.app"))
            .await
            .unwrap();

        assert_eq!(
            fake.calls()[1],
            call("xcrun", &["simctl", "install", IOS_UDID, "/tmp/My.app"])
        );
    }

    #[test]
    fn media_capabilities_follow_platform() {
        let capabilities = provider(FakeRunner::new()).capabilities(&booted_device("iPad"));
        assert!(capabilities.contains(Capability::AddMedia));
        assert!(capabilities.contains(Capability::Install));
        assert!(!capabilities.contains(Capability::CameraConfig));
    }

    #[tokio::test]
    async fn catalog_reads_device_types_and_available_runtimes() {
        let fake = FakeRunner::new();
        fake.script(
            command("devicetypes"),
            FakeResponse::ok(DEVICETYPES_TYPICAL),
        );
        fake.script(command("runtimes"), FakeResponse::ok(RUNTIMES_TYPICAL));

        let catalog = provider(fake.clone()).catalog().await.unwrap();

        assert_eq!(catalog.device_types.len(), 133);
        assert_eq!(catalog.runtimes.len(), 1);
        assert_eq!(catalog.runtimes[0].version, "26.2");
        assert!(catalog.runtimes.iter().all(|runtime| runtime.is_available));
        assert_eq!(
            fake.calls(),
            vec![
                call("xcrun", &["simctl", "list", "-j", "devicetypes"]),
                call("xcrun", &["simctl", "list", "-j", "runtimes"])
            ]
        );
    }

    #[tokio::test]
    async fn catalog_handles_empty_runtimes() {
        let fake = FakeRunner::new();
        fake.script(
            command("devicetypes"),
            FakeResponse::ok(DEVICETYPES_TYPICAL),
        );
        fake.script(command("runtimes"), FakeResponse::ok(RUNTIMES_EMPTY));

        let catalog = provider(fake).catalog().await.unwrap();
        assert!(!catalog.device_types.is_empty());
        assert!(catalog.runtimes.is_empty());
    }

    #[tokio::test]
    async fn screenshot_uses_the_booted_udid_and_output_path() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Booted")),
        );
        fake.script(
            simctl(&["io", IOS_UDID, "screenshot", "/tmp/shot.png"]),
            FakeResponse::ok(""),
        );

        provider(fake.clone())
            .screenshot(&ios_id(), Path::new("/tmp/shot.png"))
            .await
            .unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                call("xcrun", &["simctl", "list", "-j", "devices"]),
                call(
                    "xcrun",
                    &["simctl", "io", IOS_UDID, "screenshot", "/tmp/shot.png"]
                )
            ]
        );
    }

    #[tokio::test]
    async fn screenshot_rejects_a_shutdown_device_before_running_simctl_io() {
        let fake = FakeRunner::new();
        fake.script(
            command("devices"),
            FakeResponse::ok(devices_with_state("Shutdown")),
        );

        let error = provider(fake.clone())
            .screenshot(&ios_id(), Path::new("/tmp/shot.png"))
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::State(_)));
        assert_eq!(fake.calls().len(), 1);
    }
}
