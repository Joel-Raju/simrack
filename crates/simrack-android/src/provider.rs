//! Android emulator listing and lifecycle.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use simrack_core::appearance::{Appearance, RuntimeControls};
use simrack_core::location::Location;
use simrack_core::record::Recording;
use simrack_core::rotate::Rotation;
use simrack_core::shell::ShellCommand;
use simrack_core::{
    BootOptions, Capability, CapabilitySet, CreateOptions, Device, DeviceId, DeviceProvider,
    DeviceResources, DeviceState, Platform, ResourceEdit, ResourceHost, SimError,
};
use simrack_proc::{ToolCommand, ToolOutput, ToolRunner};
use tokio::time::sleep;

use crate::catalog::{AndroidCatalog, HardwareProfile, SystemImage};
use crate::config_ini::{CameraMode, CameraPosition, ConfigIni};
use crate::AndroidSdk;

const BOOT_TIMEOUT: Duration = Duration::from_secs(120);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone)]
pub struct AndroidProvider {
    sdk: AndroidSdk,
    runner: Arc<dyn ToolRunner>,
    avd_home: PathBuf,
    boot_timeout: Duration,
    /// AVDs booted with `-no-window`; they have no Rotate capability.
    headless: Arc<Mutex<BTreeSet<String>>>,
}

impl AndroidProvider {
    pub fn new(sdk: AndroidSdk, runner: Arc<dyn ToolRunner>, avd_home: impl Into<PathBuf>) -> Self {
        Self {
            sdk,
            runner,
            avd_home: avd_home.into(),
            boot_timeout: BOOT_TIMEOUT,
            headless: Arc::new(Mutex::new(BTreeSet::new())),
        }
    }

    pub fn from_env(runner: Arc<dyn ToolRunner>) -> Self {
        Self::from_env_with_override(None, runner)
    }

    pub fn from_env_with_override(
        override_root: Option<&Path>,
        runner: Arc<dyn ToolRunner>,
    ) -> Self {
        let avd_home = crate::default_avd_home();
        Self::new(
            AndroidSdk::discover_with_override(override_root),
            runner,
            avd_home,
        )
    }

    /// Override the 120 s boot budget, mainly so timeout paths are testable.
    pub fn with_boot_timeout(mut self, timeout: Duration) -> Self {
        self.boot_timeout = timeout;
        self
    }

    async fn run(&self, program: &Path, args: &[&str]) -> Result<ToolOutput, SimError> {
        let mut command = ToolCommand::new(program.to_path_buf());
        for arg in args {
            command = command.arg(*arg);
        }
        self.runner.run(command).await
    }

    async fn adb_devices(&self, adb: &Path) -> Result<Vec<(String, String)>, SimError> {
        let output = self.run(adb, &["devices"]).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(parse_adb_devices(&output.stdout_lossy()))
    }

    /// The serial of the online emulator running `name`, if any.
    async fn find_running(&self, name: &str) -> Result<Option<String>, SimError> {
        let adb = self.sdk.require_adb()?;
        for (serial, state) in self.adb_devices(adb).await? {
            if state != "device" {
                continue;
            }
            let output = self
                .run(adb, &["-s", serial.as_str(), "emu", "avd", "name"])
                .await?;
            if !output.success() {
                continue;
            }
            let reported = output
                .stdout_lossy()
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            if reported == name {
                return Ok(Some(serial));
            }
        }
        Ok(None)
    }

    async fn read_meminfo(&self, serial: &str) -> Option<u64> {
        let adb = self.sdk.require_adb().ok()?;
        let output = self
            .run(adb, &["-s", serial, "shell", "cat", "/proc/meminfo"])
            .await
            .ok()?;
        if !output.success() {
            return None;
        }
        crate::resources::parse_meminfo_total(&output.stdout_lossy())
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

    async fn wait_for_running(&self, name: &str, deadline: Instant) -> Result<String, SimError> {
        loop {
            if let Some(serial) = self.find_running(name).await? {
                return Ok(serial);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(SimError::Timeout);
            }
            sleep(POLL_INTERVAL.min(deadline.saturating_duration_since(now))).await;
        }
    }

    async fn boot_completed(&self, adb: &Path, serial: &str) -> Result<bool, SimError> {
        let output = self
            .run(
                adb,
                &["-s", serial, "shell", "getprop", "sys.boot_completed"],
            )
            .await?;
        Ok(output.success() && output.stdout_lossy().trim() == "1")
    }

    async fn wait_for_disconnect(
        &self,
        adb: &Path,
        serial: &str,
        deadline: Instant,
    ) -> Result<(), SimError> {
        loop {
            let devices = self.adb_devices(adb).await?;
            if !devices.iter().any(|(candidate, _)| candidate == serial) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(SimError::Timeout);
            }
            sleep(POLL_INTERVAL.min(deadline.saturating_duration_since(now))).await;
        }
    }

    async fn wait_until_booted(
        &self,
        adb: &Path,
        serial: &str,
        deadline: Instant,
    ) -> Result<(), SimError> {
        loop {
            if self.boot_completed(adb, serial).await? {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(SimError::Timeout);
            }
            sleep(POLL_INTERVAL.min(deadline.saturating_duration_since(now))).await;
        }
    }

    async fn boot_with(
        &self,
        name: &str,
        options: BootOptions,
        extra_args: &[&str],
    ) -> Result<(), SimError> {
        let deadline = Instant::now() + self.boot_timeout;

        if let Some(serial) = self.find_running(name).await? {
            let adb = self.sdk.require_adb()?;
            return self.wait_until_booted(adb, &serial, deadline).await;
        }

        let emulator = self.sdk.require_emulator()?;
        let mut command = ToolCommand::new(emulator.to_path_buf()).args(["-avd", name]);
        if options.cold {
            command = command.arg("-no-snapshot");
        }
        if options.headless {
            command = command.arg("-no-window");
        }
        command = command.args(extra_args.iter().copied());
        self.runner.spawn_detached(command).await?;
        self.set_headless(name, options.headless);

        let serial = self.wait_for_running(name, deadline).await?;
        let adb = self.sdk.require_adb()?;
        self.wait_until_booted(adb, &serial, deadline).await
    }

    fn set_headless(&self, name: &str, headless: bool) {
        if let Ok(mut names) = self.headless.lock() {
            if headless {
                names.insert(name.to_string());
            } else {
                names.remove(name);
            }
        }
    }

    fn clear_headless(&self, name: &str) {
        if let Ok(mut names) = self.headless.lock() {
            names.remove(name);
        }
    }

    fn is_headless(&self, name: &str) -> bool {
        self.headless
            .lock()
            .map(|names| names.contains(name))
            .unwrap_or(false)
    }

    /// Hardware profiles from `avdmanager list device -c`.
    pub async fn hardware_profiles(&self) -> Result<Vec<HardwareProfile>, SimError> {
        let avdmanager = self.sdk.require_avdmanager()?;
        let output = self.run(avdmanager, &["list", "device", "-c"]).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(crate::catalog::parse_hardware_profiles(
            &output.stdout_lossy(),
        ))
    }

    /// System images from `sdkmanager --list`.
    pub async fn system_images(&self) -> Result<Vec<SystemImage>, SimError> {
        let sdkmanager = self.sdk.require_sdkmanager()?;
        let output = self.run(sdkmanager, &["--list"]).await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(crate::catalog::parse_system_images(&output.stdout_lossy()))
    }

    /// Combined catalog for the create flow.
    pub async fn catalog(&self) -> Result<AndroidCatalog, SimError> {
        Ok(AndroidCatalog {
            profiles: self.hardware_profiles().await?,
            images: self.system_images().await?,
            host_abi: crate::catalog::host_abi(),
        })
    }
}

#[async_trait]
impl DeviceProvider for AndroidProvider {
    fn platform(&self) -> Platform {
        Platform::Android
    }

    async fn list(&self) -> Result<Vec<Device>, SimError> {
        let emulator = self.sdk.require_emulator()?;
        let adb = self.sdk.require_adb()?;

        let avd_output = self.run(emulator, &["-list-avds"]).await?;
        if !avd_output.success() {
            return Err(nonzero(avd_output));
        }
        let avd_names: Vec<String> = avd_output
            .stdout_lossy()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();

        let adb_output = self.run(adb, &["devices"]).await?;
        if !adb_output.success() {
            return Err(nonzero(adb_output));
        }

        let mut running: HashMap<String, (String, DeviceState)> = HashMap::new();
        for (serial, adb_state) in parse_adb_devices(&adb_output.stdout_lossy()) {
            let state = match adb_state.as_str() {
                "device" => DeviceState::Booted,
                "offline" => DeviceState::Booting,
                _ => continue,
            };
            let output = self
                .run(adb, &["-s", serial.as_str(), "emu", "avd", "name"])
                .await?;
            if !output.success() {
                continue;
            }
            let name = output
                .stdout_lossy()
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            if !name.is_empty() {
                running.insert(name, (serial, state));
            }
        }

        let mut devices = Vec::with_capacity(avd_names.len());
        for name in avd_names {
            let config_path = self.avd_home.join(format!("{name}.avd/config.ini"));
            let config = if config_path.is_file() {
                ConfigIni::load(&config_path)?
            } else {
                ConfigIni::default()
            };

            let api = config
                .get("image.sysdir.1")
                .and_then(parse_api)
                .or_else(|| config.get("target").and_then(parse_api))
                .or_else(|| avd_ini_target(&self.avd_home, &name));
            let os_version = api
                .map(android_version)
                .unwrap_or_else(|| "Android (unknown)".to_string());
            let model = config
                .get("hw.device.name")
                .or_else(|| config.get("avd.ini.displayname"))
                .unwrap_or(&name)
                .to_string();

            let (state, serial) = running
                .remove(&name)
                .map(|(serial, state)| (state, Some(serial)))
                .unwrap_or((DeviceState::ShutDown, None));

            devices.push(Device {
                id: DeviceId::android(&name)?,
                platform: Platform::Android,
                name,
                os_version,
                model,
                state,
                disk_bytes: None,
                last_used: None,
                pinned: false,
                serial,
            });
        }

        Ok(devices)
    }

    fn capabilities(&self, device: &Device) -> CapabilitySet {
        let mut capabilities: CapabilitySet = [
            Capability::Boot,
            Capability::Shutdown,
            Capability::Restart,
            Capability::Wipe,
            Capability::Delete,
            Capability::OpenUrl,
            Capability::Appearance,
            Capability::AirplaneMode,
            Capability::AddMedia,
            Capability::Install,
            Capability::CameraConfig,
        ]
        .into_iter()
        .collect();

        if device.state == DeviceState::Booted && !self.is_headless(&device.name) {
            capabilities.insert(Capability::Rotate);
        }
        if device.state == DeviceState::Booted {
            capabilities.insert(Capability::OpenShell);
        }
        capabilities
    }

    async fn boot(&self, id: &DeviceId, options: BootOptions) -> Result<(), SimError> {
        ensure_android(id)?;
        self.boot_with(id.value(), options, &[]).await
    }

    async fn shutdown(&self, id: &DeviceId) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let Some(serial) = self.find_running(id.value()).await? else {
            return Ok(());
        };

        let output = self
            .run(adb, &["-s", serial.as_str(), "emu", "kill"])
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }

        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        self.wait_for_disconnect(adb, &serial, deadline).await?;

        self.clear_headless(id.value());
        Ok(())
    }

    async fn wipe(&self, id: &DeviceId) -> Result<(), SimError> {
        ensure_android(id)?;
        self.shutdown(id).await?;
        self.boot_with(id.value(), BootOptions::default(), &["-wipe-data"])
            .await
    }

    async fn delete(&self, id: &DeviceId) -> Result<(), SimError> {
        ensure_android(id)?;
        self.shutdown(id).await?;

        let avdmanager = self.sdk.require_avdmanager()?;
        let output = self
            .run(avdmanager, &["delete", "avd", "-n", id.value()])
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }

        self.clear_headless(id.value());
        Ok(())
    }

    async fn screenshot(&self, id: &DeviceId, out: &Path) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self.find_running(id.value()).await?.ok_or_else(|| {
            SimError::State("boot the emulator before taking a screenshot".to_string())
        })?;

        let output = self
            .run(adb, &["-s", serial.as_str(), "exec-out", "screencap", "-p"])
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        if !output.stdout.starts_with(PNG_MAGIC) {
            return Err(SimError::Parse(
                "adb screencap did not return a PNG".to_string(),
            ));
        }

        std::fs::write(out, output.stdout)?;
        Ok(())
    }

    async fn start_recording(&self, id: &DeviceId, out: &Path) -> Result<Recording, SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self
            .find_running(id.value())
            .await?
            .ok_or_else(|| SimError::State("boot the emulator before recording".to_string()))?;
        let stem = out
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("simrack");
        let remote = format!("/sdcard/{stem}.mp4");

        let pid = self
            .runner
            .spawn_detached(ToolCommand::new(adb.to_path_buf()).args([
                "-s",
                serial.as_str(),
                "shell",
                "screenrecord",
                remote.as_str(),
            ]))
            .await?;

        Ok(Recording {
            pid,
            out: out.to_path_buf(),
            serial: Some(serial),
            remote: Some(remote),
        })
    }

    async fn stop_recording(&self, id: &DeviceId, recording: &Recording) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = recording
            .serial
            .clone()
            .ok_or_else(|| SimError::State("recording has no emulator serial".to_string()))?;
        let remote = recording
            .remote
            .clone()
            .ok_or_else(|| SimError::State("recording has no device path".to_string()))?;

        let pidof = self
            .run(
                adb,
                &["-s", serial.as_str(), "shell", "pidof", "screenrecord"],
            )
            .await?;
        if pidof.success() {
            if let Some(pid) = pidof.stdout_lossy().split_whitespace().next() {
                let output = self
                    .run(adb, &["-s", serial.as_str(), "shell", "kill", "-INT", pid])
                    .await?;
                if !output.success() {
                    return Err(nonzero(output));
                }
            }
        }

        self.wait_for_exit(recording.pid).await?;

        let out = recording
            .out
            .to_str()
            .ok_or_else(|| SimError::InvalidInput("recording path is not UTF-8".to_string()))?;
        let output = self
            .run(adb, &["-s", serial.as_str(), "pull", remote.as_str(), out])
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        let output = self
            .run(
                adb,
                &["-s", serial.as_str(), "shell", "rm", "-f", remote.as_str()],
            )
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn rotate(&self, device: &Device, direction: Rotation) -> Result<(), SimError> {
        ensure_android(&device.id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self
            .find_running(device.id.value())
            .await?
            .ok_or_else(|| SimError::State("boot the emulator before rotating".to_string()))?;
        if self.is_headless(&device.name) {
            return Err(SimError::State(
                "this emulator was started without a window; reboot it with a window to rotate"
                    .to_string(),
            ));
        }

        // The emulator console rotates clockwise by 90 degrees and has no
        // direction argument. `left` still cycles once; iOS is the platform
        // where left/right is exact.
        let _ = direction;
        let output = self
            .run(adb, &["-s", serial.as_str(), "emu", "rotate"])
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn set_location(&self, id: &DeviceId, location: Location) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self.find_running(id.value()).await?.ok_or_else(|| {
            SimError::State("boot the emulator before setting a location".to_string())
        })?;

        // The emulator console takes longitude first; getting this order wrong
        // silently places the device in the wrong hemisphere.
        let longitude = location.longitude.to_string();
        let latitude = location.latitude.to_string();
        let output = self
            .run(
                adb,
                &[
                    "-s",
                    serial.as_str(),
                    "emu",
                    "geo",
                    "fix",
                    longitude.as_str(),
                    latitude.as_str(),
                ],
            )
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn clear_location(&self, id: &DeviceId) -> Result<(), SimError> {
        ensure_android(id)?;
        Err(SimError::State(
            "the Android emulator console cannot clear a simulated location; set another spot instead"
                .to_string(),
        ))
    }

    async fn shell_command(&self, id: &DeviceId) -> Result<ShellCommand, SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self.find_running(id.value()).await?.ok_or_else(|| {
            SimError::State("boot the emulator before opening a shell".to_string())
        })?;

        Ok(ShellCommand::new(
            adb.to_string_lossy().into_owned(),
            ["-s", serial.as_str(), "shell"],
        ))
    }

    async fn open_url(&self, id: &DeviceId, url: &str) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self
            .find_running(id.value())
            .await?
            .ok_or_else(|| SimError::State("boot the emulator before opening a URL".to_string()))?;

        let output = self
            .run(
                adb,
                &[
                    "-s",
                    serial.as_str(),
                    "shell",
                    "am",
                    "start",
                    "-a",
                    "android.intent.action.VIEW",
                    "-d",
                    url,
                ],
            )
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn set_appearance(&self, id: &DeviceId, appearance: Appearance) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self.find_running(id.value()).await?.ok_or_else(|| {
            SimError::State("boot the emulator before changing appearance".to_string())
        })?;

        let output = self
            .run(
                adb,
                &[
                    "-s",
                    serial.as_str(),
                    "shell",
                    "cmd",
                    "uimode",
                    "night",
                    appearance.night_arg(),
                ],
            )
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn set_airplane_mode(&self, id: &DeviceId, enabled: bool) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self.find_running(id.value()).await?.ok_or_else(|| {
            SimError::State("boot the emulator before changing airplane mode".to_string())
        })?;

        let mode = if enabled { "enable" } else { "disable" };
        let output = self
            .run(
                adb,
                &[
                    "-s",
                    serial.as_str(),
                    "shell",
                    "cmd",
                    "connectivity",
                    "airplane-mode",
                    mode,
                ],
            )
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn runtime_controls(&self, id: &DeviceId) -> Result<RuntimeControls, SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let Some(serial) = self.find_running(id.value()).await? else {
            return Ok(RuntimeControls::default());
        };

        let night = self
            .run(
                adb,
                &["-s", serial.as_str(), "shell", "cmd", "uimode", "night"],
            )
            .await?;
        let dark = if night.success() {
            Appearance::from_night_mode(&night.stdout_lossy()).map(Appearance::is_dark)
        } else {
            None
        };

        let airplane = self
            .run(
                adb,
                &[
                    "-s",
                    serial.as_str(),
                    "shell",
                    "settings",
                    "get",
                    "global",
                    "airplane_mode_on",
                ],
            )
            .await?;
        let airplane = if airplane.success() {
            match airplane.stdout_lossy().trim() {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            }
        } else {
            None
        };

        Ok(RuntimeControls {
            dark,
            airplane,
            clean_status_bar: None,
        })
    }

    async fn add_media(&self, id: &DeviceId, paths: &[PathBuf]) -> Result<(), SimError> {
        ensure_android(id)?;
        if paths.is_empty() {
            return Err(SimError::InvalidInput(
                "choose at least one media file".to_string(),
            ));
        }
        let adb = self.sdk.require_adb()?;
        let serial = self
            .find_running(id.value())
            .await?
            .ok_or_else(|| SimError::State("boot the emulator before adding media".to_string()))?;

        for path in paths {
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    SimError::InvalidInput(format!(
                        "media path has no file name: {}",
                        path.display()
                    ))
                })?;
            let remote = format!("/sdcard/Pictures/{file_name}");
            let local = path
                .to_str()
                .ok_or_else(|| SimError::InvalidInput("media path is not UTF-8".to_string()))?;

            let output = self
                .run(
                    adb,
                    &["-s", serial.as_str(), "push", local, remote.as_str()],
                )
                .await?;
            if !output.success() {
                return Err(nonzero(output));
            }

            let uri = format!("file://{remote}");
            let output = self
                .run(
                    adb,
                    &[
                        "-s",
                        serial.as_str(),
                        "shell",
                        "am",
                        "broadcast",
                        "-a",
                        "android.intent.action.MEDIA_SCANNER_SCAN_FILE",
                        "-d",
                        uri.as_str(),
                    ],
                )
                .await?;
            if !output.success() {
                return Err(nonzero(output));
            }
        }
        Ok(())
    }

    async fn install(&self, id: &DeviceId, path: &Path) -> Result<(), SimError> {
        ensure_android(id)?;
        let adb = self.sdk.require_adb()?;
        let serial = self.find_running(id.value()).await?.ok_or_else(|| {
            SimError::State("boot the emulator before installing an app".to_string())
        })?;
        let path = path
            .to_str()
            .ok_or_else(|| SimError::InvalidInput("app path is not UTF-8".to_string()))?;

        let output = self
            .run(adb, &["-s", serial.as_str(), "install", "-r", path])
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(())
    }

    async fn set_camera_mode(&self, id: &DeviceId, mode: &str) -> Result<(), SimError> {
        ensure_android(id)?;
        let mode = CameraMode::parse(mode).ok_or_else(|| {
            SimError::InvalidInput(format!(
                "invalid camera mode {mode:?}; use none, emulated, virtualscene or webcam0"
            ))
        })?;

        let path = self.avd_home.join(format!("{}.avd/config.ini", id.value()));
        let mut config = if path.is_file() {
            ConfigIni::load(&path)?
        } else {
            ConfigIni::default()
        };
        config.set_camera(CameraPosition::Back, mode);
        config.set_camera(CameraPosition::Front, mode);
        config.write_atomic(&path)?;
        Ok(())
    }

    async fn resources(
        &self,
        id: &DeviceId,
        host: ResourceHost,
    ) -> Result<Option<DeviceResources>, SimError> {
        ensure_android(id)?;
        let path = self.avd_home.join(format!("{}.avd/config.ini", id.value()));
        let config = if path.is_file() {
            ConfigIni::load(&path)?
        } else {
            ConfigIni::default()
        };

        let effective = match self.find_running(id.value()).await {
            Ok(Some(serial)) => self.read_meminfo(&serial).await,
            _ => None,
        };
        Ok(Some(crate::resources::device_resources(
            &config, host, effective, false, false,
        )))
    }

    async fn set_resources(
        &self,
        id: &DeviceId,
        edit: ResourceEdit,
        host: ResourceHost,
    ) -> Result<Option<DeviceResources>, SimError> {
        ensure_android(id)?;
        let path = self.avd_home.join(format!("{}.avd/config.ini", id.value()));
        let mut config = if path.is_file() {
            ConfigIni::load(&path)?
        } else {
            ConfigIni::default()
        };

        let change = crate::resources::apply(&mut config, edit, host)?;
        if change.needs_cold_boot || change.needs_wipe {
            config.write_atomic(&path)?;
        }

        let mut resources = self
            .resources(id, host)
            .await?
            .ok_or_else(|| SimError::State("resources are unavailable".to_string()))?;
        resources.needs_cold_boot = change.needs_cold_boot;
        resources.needs_wipe = change.needs_wipe;
        Ok(Some(resources))
    }

    async fn create(&self, options: &CreateOptions) -> Result<DeviceId, SimError> {
        ensure_avd_name(&options.name)?;
        if options.device_type.trim().is_empty() {
            return Err(SimError::InvalidInput(
                "a device profile is required".to_string(),
            ));
        }
        if options.runtime.trim().is_empty() {
            return Err(SimError::InvalidInput(
                "a system image package is required".to_string(),
            ));
        }

        let avdmanager = self.sdk.require_avdmanager()?;
        let command = ToolCommand::new(avdmanager.to_path_buf())
            .args([
                "create",
                "avd",
                "-n",
                options.name.as_str(),
                "-k",
                options.runtime.as_str(),
                "-d",
                options.device_type.as_str(),
            ])
            .stdin("no\n");

        let output = self.runner.run(command).await?;
        if !output.success() {
            return Err(nonzero(output));
        }

        DeviceId::android(&options.name)
    }
}

fn ensure_android(id: &DeviceId) -> Result<(), SimError> {
    if id.platform() == Platform::Android {
        Ok(())
    } else {
        Err(SimError::InvalidInput(format!(
            "not an Android device: {id}"
        )))
    }
}

fn ensure_avd_name(name: &str) -> Result<(), SimError> {
    DeviceId::android(name).map(|_| ())
}

fn nonzero(output: ToolOutput) -> SimError {
    SimError::NonZeroExit {
        code: output.status,
        stderr: output.stderr_lossy(),
    }
}

fn parse_adb_devices(output: &str) -> Vec<(String, String)> {
    output
        .lines()
        .filter(|line| !line.starts_with("List of devices attached"))
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            if serial.starts_with('*') {
                return None;
            }
            let state = parts.next()?;
            Some((serial.to_string(), state.to_string()))
        })
        .collect()
}

fn parse_api(value: &str) -> Option<u32> {
    value.split(['/', ';', '\\']).find_map(|part| {
        part.trim()
            .strip_prefix("android-")
            .and_then(|version| version.parse().ok())
    })
}

fn avd_ini_target(avd_home: &Path, name: &str) -> Option<u32> {
    let ini = avd_home.join(format!("{name}.ini"));
    let config = ConfigIni::load(&ini).ok()?;
    config.get("target").and_then(parse_api)
}

fn android_version(api: u32) -> String {
    let version = match api {
        36 => "16",
        35 => "15",
        34 => "14",
        33 => "13",
        32 => "12L",
        31 => "12",
        30 => "11",
        29 => "10",
        28 => "9",
        27 => "8.1",
        26 => "8.0",
        25 => "7.1",
        24 => "7.0",
        _ => return format!("Android API {api}"),
    };
    format!("Android {version} (API {api})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_proc::{FakeResponse, FakeRunner};
    use std::ffi::OsString;
    use tempfile::TempDir;

    const M008_CONFIG: &str = include_str!("../tests/fixtures/android/config-before.ini");
    const PNG_1X1: &[u8] = include_bytes!("../tests/fixtures/screenshot.png");
    const EMULATOR: &str = "/fake/emulator";
    const ADB: &str = "/fake/adb";
    const AVDMANAGER: &str = "/fake/avdmanager";
    const SDKMANAGER: &str = "/fake/sdkmanager";
    const AVD_NAME: &str = "Pixel_9a";
    const SERIAL: &str = "emulator-5554";
    const IOS_UDID: &str = "123E4567-E89B-12D3-A456-426614174000";

    fn sdk() -> AndroidSdk {
        AndroidSdk {
            root: None,
            emulator: Some(PathBuf::from(EMULATOR)),
            adb: Some(PathBuf::from(ADB)),
            avdmanager: Some(PathBuf::from(AVDMANAGER)),
            sdkmanager: None,
            java: None,
        }
    }

    fn provider(fake: FakeRunner, avd_home: &TempDir) -> AndroidProvider {
        AndroidProvider::new(sdk(), Arc::new(fake), avd_home.path())
    }

    fn write_config(avd_home: &TempDir, name: &str, image: &str) {
        let directory = avd_home.path().join(format!("{name}.avd"));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("config.ini"),
            format!(
                "image.sysdir.1={image}\nhw.device.name=pixel_9a\navd.ini.displayname=Pixel 9a\n"
            ),
        )
        .unwrap();
    }

    fn script_list(fake: &FakeRunner, avds: &str, devices: &str) {
        fake.script(
            ToolCommand::new(EMULATOR).arg("-list-avds"),
            FakeResponse::ok(avds),
        );
        fake.script(
            ToolCommand::new(ADB).arg("devices"),
            FakeResponse::ok(devices),
        );
    }

    fn script_avd_name(fake: &FakeRunner, serial: &str, name: &str) {
        fake.script(
            ToolCommand::new(ADB).args(["-s", serial, "emu", "avd", "name"]),
            FakeResponse::ok(format!("{name}\nOK\n")),
        );
    }

    #[tokio::test]
    async fn list_reads_the_m008_config_fixture() {
        let temp = TempDir::new().unwrap();
        let config_dir = temp.path().join("SimRack_M008.avd");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(config_dir.join("config.ini"), M008_CONFIG).unwrap();

        let fake = FakeRunner::new();
        script_list(&fake, "SimRack_M008\n", "List of devices attached\n\n");

        let devices = provider(fake, &temp).list().await.unwrap();
        assert_eq!(devices.len(), 1);
        let device = &devices[0];
        assert_eq!(device.id.to_string(), "android:SimRack_M008");
        assert_eq!(device.os_version, "Android 16 (API 36)");
        assert!(device.model.to_lowercase().contains("pixel"));
        assert_eq!(device.state, DeviceState::ShutDown);
    }

    #[tokio::test]
    async fn list_maps_online_and_offline_emulators() {
        let temp = TempDir::new().unwrap();
        write_config(
            &temp,
            "Pixel_9a",
            "system-images/android-36/google_apis_playstore/arm64-v8a/",
        );
        write_config(
            &temp,
            "Pixel_3a",
            "system-images/android-28/google_apis_playstore/arm64-v8a/",
        );

        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\nPixel_3a\n",
            "List of devices attached\nemulator-5554\tdevice\nemulator-5556\toffline\n\n",
        );
        script_avd_name(&fake, "emulator-5554", "Pixel_9a");
        script_avd_name(&fake, "emulator-5556", "Pixel_3a");

        let devices = provider(fake, &temp).list().await.unwrap();
        let online = devices
            .iter()
            .find(|device| device.name == "Pixel_9a")
            .unwrap();
        let offline = devices
            .iter()
            .find(|device| device.name == "Pixel_3a")
            .unwrap();

        assert_eq!(online.state, DeviceState::Booted);
        assert_eq!(online.serial.as_deref(), Some("emulator-5554"));
        assert_eq!(online.os_version, "Android 16 (API 36)");

        assert_eq!(offline.state, DeviceState::Booting);
        assert_eq!(offline.serial.as_deref(), Some("emulator-5556"));
        assert_eq!(offline.os_version, "Android 9 (API 28)");
    }

    #[tokio::test]
    async fn list_empty_is_empty() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(&fake, "", "List of devices attached\n\n");

        let devices = provider(fake, &temp).list().await.unwrap();
        assert!(devices.is_empty());
    }

    #[tokio::test]
    async fn list_avd_without_config_uses_defaults() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(&fake, "Orphan\n", "List of devices attached\n\n");

        let devices = provider(fake, &temp).list().await.unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].os_version, "Android (unknown)");
        assert_eq!(devices[0].model, "Orphan");
        assert_eq!(devices[0].state, DeviceState::ShutDown);
    }

    #[tokio::test]
    async fn list_command_arguments_are_exact() {
        let temp = TempDir::new().unwrap();
        write_config(
            &temp,
            "Pixel_9a",
            "system-images/android-36/google_apis_playstore/arm64-v8a/",
        );
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, "emulator-5554", "Pixel_9a");

        let _ = provider(fake.clone(), &temp).list().await.unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                (PathBuf::from(EMULATOR), vec![OsString::from("-list-avds")]),
                (PathBuf::from(ADB), vec![OsString::from("devices")]),
                (
                    PathBuf::from(ADB),
                    vec![
                        OsString::from("-s"),
                        OsString::from("emulator-5554"),
                        OsString::from("emu"),
                        OsString::from("avd"),
                        OsString::from("name")
                    ]
                )
            ]
        );
    }

    fn android_id() -> DeviceId {
        DeviceId::android(AVD_NAME).unwrap()
    }

    fn ios_id() -> DeviceId {
        DeviceId::ios(IOS_UDID).unwrap()
    }

    fn devices_command() -> ToolCommand {
        ToolCommand::new(ADB).arg("devices")
    }

    fn name_command(serial: &str) -> ToolCommand {
        ToolCommand::new(ADB).args(["-s", serial, "emu", "avd", "name"])
    }

    fn getprop_command(serial: &str) -> ToolCommand {
        ToolCommand::new(ADB).args(["-s", serial, "shell", "getprop", "sys.boot_completed"])
    }

    fn kill_command(serial: &str) -> ToolCommand {
        ToolCommand::new(ADB).args(["-s", serial, "emu", "kill"])
    }

    fn devices_output(entries: &[(&str, &str)]) -> String {
        let mut text = String::from("List of devices attached\n");
        for (serial, state) in entries {
            text.push_str(&format!("{serial}\t{state}\n"));
        }
        text.push('\n');
        text
    }

    fn script_boot(fake: &FakeRunner) {
        fake.script_sequence(
            devices_command(),
            [
                FakeResponse::ok(devices_output(&[])),
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
            ],
        );
        fake.script(
            name_command(SERIAL),
            FakeResponse::ok(format!("{AVD_NAME}\nOK\n")),
        );
        fake.script(getprop_command(SERIAL), FakeResponse::ok("1\n"));
    }

    fn booted_device() -> Device {
        Device {
            id: android_id(),
            platform: Platform::Android,
            name: AVD_NAME.to_string(),
            os_version: "Android 16 (API 36)".to_string(),
            model: "pixel_9a".to_string(),
            state: DeviceState::Booted,
            disk_bytes: None,
            last_used: None,
            pinned: false,
            serial: Some(SERIAL.to_string()),
        }
    }

    #[tokio::test]
    async fn lifecycle_boot_cold_headless_uses_expected_args() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_boot(&fake);
        let provider = provider(fake.clone(), &temp);

        provider
            .boot(
                &android_id(),
                BootOptions {
                    cold: true,
                    headless: true,
                },
            )
            .await
            .unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                (PathBuf::from(ADB), vec![OsString::from("devices")]),
                (
                    PathBuf::from(EMULATOR),
                    vec![
                        OsString::from("-avd"),
                        OsString::from(AVD_NAME),
                        OsString::from("-no-snapshot"),
                        OsString::from("-no-window")
                    ]
                ),
                (PathBuf::from(ADB), vec![OsString::from("devices")]),
                (
                    PathBuf::from(ADB),
                    vec![
                        OsString::from("-s"),
                        OsString::from(SERIAL),
                        OsString::from("emu"),
                        OsString::from("avd"),
                        OsString::from("name")
                    ]
                ),
                (
                    PathBuf::from(ADB),
                    vec![
                        OsString::from("-s"),
                        OsString::from(SERIAL),
                        OsString::from("shell"),
                        OsString::from("getprop"),
                        OsString::from("sys.boot_completed")
                    ]
                )
            ]
        );

        let capabilities = provider.capabilities(&booted_device());
        assert!(!capabilities.contains(Capability::Rotate));
    }

    #[tokio::test]
    async fn lifecycle_windowed_boot_enables_rotate() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_boot(&fake);
        let provider = provider(fake.clone(), &temp);

        provider
            .boot(&android_id(), BootOptions::default())
            .await
            .unwrap();

        assert_eq!(
            fake.calls()[1].1,
            vec![OsString::from("-avd"), OsString::from(AVD_NAME)]
        );
        assert!(provider
            .capabilities(&booted_device())
            .contains(Capability::Rotate));
    }

    #[tokio::test]
    async fn lifecycle_boot_waits_for_boot_completed() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script_sequence(
            devices_command(),
            [
                FakeResponse::ok(devices_output(&[])),
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
            ],
        );
        fake.script(
            name_command(SERIAL),
            FakeResponse::ok(format!("{AVD_NAME}\nOK\n")),
        );
        fake.script_sequence(
            getprop_command(SERIAL),
            [FakeResponse::ok("0\n"), FakeResponse::ok("1\n")],
        );

        provider(fake.clone(), &temp)
            .boot(&android_id(), BootOptions::default())
            .await
            .unwrap();

        let getprop_calls = fake
            .calls()
            .iter()
            .filter(|(program, args)| {
                program == Path::new(ADB) && args.iter().any(|arg| arg == "sys.boot_completed")
            })
            .count();
        assert_eq!(
            getprop_calls, 2,
            "boot must keep polling until boot_completed is 1"
        );
    }

    #[tokio::test]
    async fn lifecycle_boot_timeout_returns_timeout() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script_sequence(
            devices_command(),
            [
                FakeResponse::ok(devices_output(&[])),
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
            ],
        );
        fake.script(
            name_command(SERIAL),
            FakeResponse::ok(format!("{AVD_NAME}\nOK\n")),
        );
        fake.script(getprop_command(SERIAL), FakeResponse::ok("0\n"));

        let provider = provider(fake, &temp).with_boot_timeout(Duration::from_millis(80));
        let started = Instant::now();
        let error = provider
            .boot(&android_id(), BootOptions::default())
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::Timeout));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn lifecycle_shutdown_kills_and_waits_for_disconnect() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script_sequence(
            devices_command(),
            [
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
                FakeResponse::ok(devices_output(&[])),
            ],
        );
        fake.script(
            name_command(SERIAL),
            FakeResponse::ok(format!("{AVD_NAME}\nOK\n")),
        );
        fake.script(kill_command(SERIAL), FakeResponse::ok(""));

        provider(fake.clone(), &temp)
            .shutdown(&android_id())
            .await
            .unwrap();

        assert_eq!(
            fake.calls(),
            vec![
                (PathBuf::from(ADB), vec![OsString::from("devices")]),
                (
                    PathBuf::from(ADB),
                    vec![
                        OsString::from("-s"),
                        OsString::from(SERIAL),
                        OsString::from("emu"),
                        OsString::from("avd"),
                        OsString::from("name")
                    ]
                ),
                (
                    PathBuf::from(ADB),
                    vec![
                        OsString::from("-s"),
                        OsString::from(SERIAL),
                        OsString::from("emu"),
                        OsString::from("kill")
                    ]
                ),
                (PathBuf::from(ADB), vec![OsString::from("devices")])
            ]
        );
    }

    #[tokio::test]
    async fn lifecycle_shutdown_is_idempotent() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script(devices_command(), FakeResponse::ok(devices_output(&[])));

        provider(fake.clone(), &temp)
            .shutdown(&android_id())
            .await
            .unwrap();

        assert_eq!(fake.calls().len(), 1);
    }

    #[tokio::test]
    async fn lifecycle_wipe_stops_then_boots_with_wipe_data() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script_sequence(
            devices_command(),
            [
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
                FakeResponse::ok(devices_output(&[])),
                FakeResponse::ok(devices_output(&[])),
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
            ],
        );
        fake.script(
            name_command(SERIAL),
            FakeResponse::ok(format!("{AVD_NAME}\nOK\n")),
        );
        fake.script(kill_command(SERIAL), FakeResponse::ok(""));
        fake.script(getprop_command(SERIAL), FakeResponse::ok("1\n"));

        provider(fake.clone(), &temp)
            .wipe(&android_id())
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(calls.len(), 9);
        assert_eq!(calls[2].1[3], "kill");
        assert_eq!(
            calls[3],
            (PathBuf::from(ADB), vec![OsString::from("devices")])
        );
        assert_eq!(
            calls[5],
            (
                PathBuf::from(EMULATOR),
                vec![
                    OsString::from("-avd"),
                    OsString::from(AVD_NAME),
                    OsString::from("-wipe-data")
                ]
            )
        );
        assert_eq!(calls[8].1[4], "sys.boot_completed");
    }

    #[tokio::test]
    async fn lifecycle_restart_stops_then_boots() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script_sequence(
            devices_command(),
            [
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
                FakeResponse::ok(devices_output(&[])),
                FakeResponse::ok(devices_output(&[])),
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
            ],
        );
        fake.script(
            name_command(SERIAL),
            FakeResponse::ok(format!("{AVD_NAME}\nOK\n")),
        );
        fake.script(kill_command(SERIAL), FakeResponse::ok(""));
        fake.script(getprop_command(SERIAL), FakeResponse::ok("1\n"));

        provider(fake.clone(), &temp)
            .restart(&android_id(), BootOptions::default())
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(calls[2].1[3], "kill");
        assert_eq!(
            calls[5],
            (
                PathBuf::from(EMULATOR),
                vec![OsString::from("-avd"), OsString::from(AVD_NAME)]
            )
        );
    }

    #[tokio::test]
    async fn lifecycle_delete_stops_then_deletes_the_avd() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script_sequence(
            devices_command(),
            [
                FakeResponse::ok(devices_output(&[(SERIAL, "device")])),
                FakeResponse::ok(devices_output(&[])),
            ],
        );
        fake.script(
            name_command(SERIAL),
            FakeResponse::ok(format!("{AVD_NAME}\nOK\n")),
        );
        fake.script(kill_command(SERIAL), FakeResponse::ok(""));
        fake.script(
            ToolCommand::new(AVDMANAGER).args(["delete", "avd", "-n", AVD_NAME]),
            FakeResponse::ok(""),
        );

        provider(fake.clone(), &temp)
            .delete(&android_id())
            .await
            .unwrap();

        assert_eq!(
            fake.calls().last(),
            Some(&(
                PathBuf::from(AVDMANAGER),
                vec![
                    OsString::from("delete"),
                    OsString::from("avd"),
                    OsString::from("-n"),
                    OsString::from(AVD_NAME)
                ]
            ))
        );
    }

    #[tokio::test]
    async fn resources_read_and_write_the_avd_config() {
        const MIB: u64 = 1024 * 1024;
        const GIB: u64 = 1024 * MIB;

        let temp = TempDir::new().unwrap();
        write_config(
            &temp,
            AVD_NAME,
            "system-images/android-36/google_apis/arm64-v8a/",
        );
        let path = temp.path().join(format!("{AVD_NAME}.avd/config.ini"));
        std::fs::write(
            &path,
            "hw.ramSize=2048\n\
             disk.dataPartition.size=6G\n\
             hw.cpu.ncore=4\n\
             vm.heapSize=256\n",
        )
        .unwrap();

        let fake = FakeRunner::new();
        fake.script(
            ToolCommand::new(ADB).arg("devices"),
            FakeResponse::ok("List of devices attached\n"),
        );
        let provider = provider(fake, &temp);
        let id = DeviceId::android(AVD_NAME).unwrap();
        let host = ResourceHost {
            ram_bytes: 16 * GIB,
            free_disk_bytes: 100 * GIB,
            cpu_cores: 8,
        };

        let current = provider.resources(&id, host).await.unwrap().unwrap();
        assert_eq!(current.ram_bytes, 2048 * MIB);
        assert_eq!(current.storage_bytes, 6 * GIB);
        assert_eq!(current.cores, 4);
        assert_eq!(current.heap_bytes, 256 * MIB);
        assert_eq!(current.effective_ram_bytes, None);

        let updated = provider
            .set_resources(
                &id,
                ResourceEdit {
                    ram_bytes: Some(4096 * MIB),
                    ..ResourceEdit::default()
                },
                host,
            )
            .await
            .unwrap()
            .unwrap();
        assert!(updated.needs_cold_boot);
        assert!(!updated.needs_wipe);

        let config = ConfigIni::load(&path).unwrap();
        assert_eq!(config.ram_bytes(), Some(4096 * MIB));
        assert_eq!(config.disk_bytes(), Some(6 * GIB));

        let resized = provider
            .set_resources(
                &id,
                ResourceEdit {
                    storage_bytes: Some(10 * GIB),
                    ..ResourceEdit::default()
                },
                host,
            )
            .await
            .unwrap()
            .unwrap();
        assert!(!resized.needs_cold_boot);
        assert!(resized.needs_wipe);
        assert_eq!(ConfigIni::load(&path).unwrap().disk_bytes(), Some(10 * GIB));
    }

    #[tokio::test]
    async fn lifecycle_create_passes_name_image_device_and_stdin() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        let image = "system-images;android-36;google_apis;arm64-v8a";
        fake.script(
            ToolCommand::new(AVDMANAGER).args([
                "create",
                "avd",
                "-n",
                "Pixel_New",
                "-k",
                image,
                "-d",
                "pixel_9a",
            ]),
            FakeResponse::ok(""),
        );

        let created = provider(fake.clone(), &temp)
            .create(&CreateOptions {
                name: "Pixel_New".to_string(),
                device_type: "pixel_9a".to_string(),
                runtime: image.to_string(),
            })
            .await
            .unwrap();

        assert_eq!(created, DeviceId::android("Pixel_New").unwrap());
        assert_eq!(
            fake.calls(),
            vec![(
                PathBuf::from(AVDMANAGER),
                vec![
                    OsString::from("create"),
                    OsString::from("avd"),
                    OsString::from("-n"),
                    OsString::from("Pixel_New"),
                    OsString::from("-k"),
                    OsString::from(image),
                    OsString::from("-d"),
                    OsString::from("pixel_9a")
                ]
            )]
        );
        assert_eq!(fake.commands()[0].stdin, Some(b"no\n".to_vec()));
    }

    #[tokio::test]
    async fn lifecycle_create_rejects_hostile_input_before_any_command() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        let provider = provider(fake.clone(), &temp);

        for options in [
            CreateOptions {
                name: "../escape".to_string(),
                device_type: "pixel_9a".to_string(),
                runtime: "image".to_string(),
            },
            CreateOptions {
                name: String::new(),
                device_type: "pixel_9a".to_string(),
                runtime: "image".to_string(),
            },
            CreateOptions {
                name: "Pixel_New".to_string(),
                device_type: "pixel_9a".to_string(),
                runtime: String::new(),
            },
            CreateOptions {
                name: "Pixel_New".to_string(),
                device_type: String::new(),
                runtime: "image".to_string(),
            },
        ] {
            let error = provider.create(&options).await.unwrap_err();
            assert!(matches!(error, SimError::InvalidInput(_)));
        }

        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn lifecycle_rejects_ios_ids_before_any_command() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        let provider = provider(fake.clone(), &temp);
        let ios = ios_id();

        assert!(matches!(
            provider
                .boot(&ios, BootOptions::default())
                .await
                .unwrap_err(),
            SimError::InvalidInput(_)
        ));
        assert!(matches!(
            provider.shutdown(&ios).await.unwrap_err(),
            SimError::InvalidInput(_)
        ));
        assert!(matches!(
            provider.wipe(&ios).await.unwrap_err(),
            SimError::InvalidInput(_)
        ));
        assert!(matches!(
            provider.delete(&ios).await.unwrap_err(),
            SimError::InvalidInput(_)
        ));

        assert!(fake.calls().is_empty());
    }

    #[tokio::test]
    async fn screenshot_uses_adb_exec_out_and_writes_png() {
        let temp = TempDir::new().unwrap();
        let out = temp.path().join("shot.png");
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, "emulator-5554", "Pixel_9a");
        fake.script(
            ToolCommand::new(ADB).args(["-s", "emulator-5554", "exec-out", "screencap", "-p"]),
            FakeResponse::ok(PNG_1X1.to_vec()),
        );

        provider(fake.clone(), &temp)
            .screenshot(&android_id(), &out)
            .await
            .unwrap();

        assert_eq!(std::fs::read(&out).unwrap(), PNG_1X1);
        assert_eq!(
            fake.calls().last(),
            Some(&(
                PathBuf::from(ADB),
                vec![
                    OsString::from("-s"),
                    OsString::from("emulator-5554"),
                    OsString::from("exec-out"),
                    OsString::from("screencap"),
                    OsString::from("-p")
                ]
            ))
        );
    }

    #[tokio::test]
    async fn screenshot_rejects_a_shutdown_emulator() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(&fake, "Pixel_9a\n", "List of devices attached\n\n");

        let error = provider(fake.clone(), &temp)
            .screenshot(&android_id(), &temp.path().join("shot.png"))
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::State(_)));
        assert_eq!(fake.calls().len(), 1);
    }

    #[tokio::test]
    async fn screenshot_rejects_non_png_bytes() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, "emulator-5554", "Pixel_9a");
        fake.script(
            ToolCommand::new(ADB).args(["-s", "emulator-5554", "exec-out", "screencap", "-p"]),
            FakeResponse::ok("not a png"),
        );

        let out = temp.path().join("shot.png");
        let error = provider(fake, &temp)
            .screenshot(&android_id(), &out)
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::Parse(_)));
        assert!(!out.exists());
    }

    #[tokio::test]
    async fn recording_start_and_stop_sequence() {
        let temp = TempDir::new().unwrap();
        let out = temp.path().join("recording.mp4");
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, "emulator-5554", "Pixel_9a");

        let provider = provider(fake.clone(), &temp);
        let recording = provider.start_recording(&android_id(), &out).await.unwrap();
        assert_eq!(recording.pid, 4242);
        assert_eq!(recording.serial.as_deref(), Some("emulator-5554"));
        assert_eq!(recording.remote.as_deref(), Some("/sdcard/recording.mp4"));

        fake.script(
            ToolCommand::new(ADB).args(["-s", "emulator-5554", "shell", "pidof", "screenrecord"]),
            FakeResponse::ok("12345\n"),
        );
        fake.script(
            ToolCommand::new(ADB).args(["-s", "emulator-5554", "shell", "kill", "-INT", "12345"]),
            FakeResponse::ok(""),
        );
        fake.script(
            ToolCommand::new("kill").args(["-0", "4242"]),
            FakeResponse::failed(1, ""),
        );
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                "emulator-5554",
                "pull",
                "/sdcard/recording.mp4",
                out.to_str().unwrap(),
            ]),
            FakeResponse::ok(""),
        );
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                "emulator-5554",
                "shell",
                "rm",
                "-f",
                "/sdcard/recording.mp4",
            ]),
            FakeResponse::ok(""),
        );

        provider
            .stop_recording(&android_id(), &recording)
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(
            calls[2],
            (
                PathBuf::from(ADB),
                vec![
                    OsString::from("-s"),
                    OsString::from("emulator-5554"),
                    OsString::from("shell"),
                    OsString::from("screenrecord"),
                    OsString::from("/sdcard/recording.mp4")
                ]
            )
        );
        assert_eq!(calls[4].1[3], "kill");
        assert_eq!(calls[6].1[2], "pull");
        assert_eq!(calls[7].1[3], "rm");
    }

    #[tokio::test]
    async fn rotate_runs_adb_emu_rotate_once_for_right() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args(["-s", SERIAL, "emu", "rotate"]),
            FakeResponse::ok("OK\n"),
        );

        let provider = provider(fake.clone(), &temp);
        provider
            .rotate(&booted_device(), Rotation::Right)
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(
            calls.last().unwrap(),
            &(
                PathBuf::from(ADB),
                vec![
                    OsString::from("-s"),
                    OsString::from(SERIAL),
                    OsString::from("emu"),
                    OsString::from("rotate")
                ]
            )
        );
        assert_eq!(
            calls
                .iter()
                .filter(|call| call.1.len() > 3 && call.1[3] == "rotate")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn rotate_left_also_cycles_once_on_android() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args(["-s", SERIAL, "emu", "rotate"]),
            FakeResponse::ok("OK\n"),
        );

        let provider = provider(fake.clone(), &temp);
        provider
            .rotate(&booted_device(), Rotation::Left)
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(
            calls
                .iter()
                .filter(|call| call.1.len() > 3 && call.1[3] == "rotate")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn rotate_rejects_a_shutdown_emulator() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(&fake, "Pixel_9a\n", "List of devices attached\n\n");

        let provider = provider(fake, &temp);
        let error = provider
            .rotate(&booted_device(), Rotation::Right)
            .await
            .unwrap_err();
        assert!(matches!(error, SimError::State(_)), "{error:?}");
    }

    #[tokio::test]
    async fn location_uses_longitude_before_latitude() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args(["-s", SERIAL, "emu", "geo", "fix", "-122.4783", "37.8199"]),
            FakeResponse::ok("OK\n"),
        );

        let provider = provider(fake.clone(), &temp);
        let location = Location::new(37.8199, -122.4783).unwrap();
        provider
            .set_location(&android_id(), location)
            .await
            .unwrap();

        assert_eq!(
            fake.calls().last().unwrap(),
            &(
                PathBuf::from(ADB),
                vec![
                    OsString::from("-s"),
                    OsString::from(SERIAL),
                    OsString::from("emu"),
                    OsString::from("geo"),
                    OsString::from("fix"),
                    OsString::from("-122.4783"),
                    OsString::from("37.8199")
                ]
            ),
            "geo fix takes longitude first"
        );
    }

    #[tokio::test]
    async fn location_rejects_a_shutdown_emulator() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(&fake, "Pixel_9a\n", "List of devices attached\n\n");

        let provider = provider(fake, &temp);
        let location = Location::new(37.8199, -122.4783).unwrap();
        let error = provider
            .set_location(&android_id(), location)
            .await
            .unwrap_err();
        assert!(matches!(error, SimError::State(_)), "{error:?}");
    }

    #[tokio::test]
    async fn location_clear_is_rejected_on_android() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        let provider = provider(fake, &temp);
        let error = provider.clear_location(&android_id()).await.unwrap_err();
        assert!(matches!(error, SimError::State(_)), "{error:?}");
    }

    #[tokio::test]
    async fn shell_command_uses_adb_serial_shell() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);

        let provider = provider(fake, &temp);
        let command = provider.shell_command(&android_id()).await.unwrap();
        assert_eq!(command.program, ADB);
        assert_eq!(command.args, vec!["-s", SERIAL, "shell"]);
    }

    #[tokio::test]
    async fn shell_command_rejects_a_shutdown_emulator() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(&fake, "Pixel_9a\n", "List of devices attached\n\n");

        let provider = provider(fake, &temp);
        let error = provider.shell_command(&android_id()).await.unwrap_err();
        assert!(matches!(error, SimError::State(_)), "{error:?}");
    }

    #[tokio::test]
    async fn shell_capability_follows_boot_state() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        let provider = provider(fake, &temp);

        let mut down = booted_device();
        down.state = DeviceState::ShutDown;
        assert!(!provider.capabilities(&down).contains(Capability::OpenShell));
        assert!(provider
            .capabilities(&booted_device())
            .contains(Capability::OpenShell));
    }

    #[tokio::test]
    async fn open_url_uses_am_start_view() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                SERIAL,
                "shell",
                "am",
                "start",
                "-a",
                "android.intent.action.VIEW",
                "-d",
                "https://example.com",
            ]),
            FakeResponse::ok("Starting: Intent { }\n"),
        );

        let provider = provider(fake.clone(), &temp);
        provider
            .open_url(&android_id(), "https://example.com")
            .await
            .unwrap();

        assert_eq!(
            fake.calls().last().unwrap(),
            &(
                PathBuf::from(ADB),
                vec![
                    OsString::from("-s"),
                    OsString::from(SERIAL),
                    OsString::from("shell"),
                    OsString::from("am"),
                    OsString::from("start"),
                    OsString::from("-a"),
                    OsString::from("android.intent.action.VIEW"),
                    OsString::from("-d"),
                    OsString::from("https://example.com")
                ]
            )
        );
    }

    #[tokio::test]
    async fn appearance_dark_mode_uses_uimode_night() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args(["-s", SERIAL, "shell", "cmd", "uimode", "night", "yes"]),
            FakeResponse::ok("Night mode: yes\n"),
        );
        fake.script(
            ToolCommand::new(ADB).args(["-s", SERIAL, "shell", "cmd", "uimode", "night", "no"]),
            FakeResponse::ok("Night mode: no\n"),
        );

        let provider = provider(fake.clone(), &temp);
        provider
            .set_appearance(&android_id(), Appearance::Dark)
            .await
            .unwrap();
        provider
            .set_appearance(&android_id(), Appearance::Light)
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(calls[2].1[4], "uimode");
        assert_eq!(calls[2].1[6], "yes");
        assert_eq!(calls[5].1[6], "no");
    }

    #[tokio::test]
    async fn appearance_airplane_mode_uses_connectivity() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                SERIAL,
                "shell",
                "cmd",
                "connectivity",
                "airplane-mode",
                "enable",
            ]),
            FakeResponse::ok(""),
        );
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                SERIAL,
                "shell",
                "cmd",
                "connectivity",
                "airplane-mode",
                "disable",
            ]),
            FakeResponse::ok(""),
        );

        let provider = provider(fake.clone(), &temp);
        provider
            .set_airplane_mode(&android_id(), true)
            .await
            .unwrap();
        provider
            .set_airplane_mode(&android_id(), false)
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(
            calls[2].1,
            vec![
                OsString::from("-s"),
                OsString::from(SERIAL),
                OsString::from("shell"),
                OsString::from("cmd"),
                OsString::from("connectivity"),
                OsString::from("airplane-mode"),
                OsString::from("enable")
            ]
        );
        assert_eq!(calls[5].1[6], "disable");
    }

    #[tokio::test]
    async fn appearance_runtime_controls_read_the_device() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args(["-s", SERIAL, "shell", "cmd", "uimode", "night"]),
            FakeResponse::ok("Night mode: yes\n"),
        );
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                SERIAL,
                "shell",
                "settings",
                "get",
                "global",
                "airplane_mode_on",
            ]),
            FakeResponse::ok("1\n"),
        );

        let controls = provider(fake, &temp)
            .runtime_controls(&android_id())
            .await
            .unwrap();
        assert_eq!(controls.dark, Some(true));
        assert_eq!(controls.airplane, Some(true));
        assert_eq!(controls.clean_status_bar, None);
    }

    #[test]
    fn appearance_capabilities_follow_platform() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        let provider = provider(fake, &temp);
        let capabilities = provider.capabilities(&booted_device());
        assert!(capabilities.contains(Capability::Appearance));
        assert!(capabilities.contains(Capability::AirplaneMode));
        assert!(!capabilities.contains(Capability::StatusBar));
    }

    #[tokio::test]
    async fn media_push_and_scan_broadcast() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                SERIAL,
                "push",
                "/tmp/a.png",
                "/sdcard/Pictures/a.png",
            ]),
            FakeResponse::ok("1 file pushed\n"),
        );
        fake.script(
            ToolCommand::new(ADB).args([
                "-s",
                SERIAL,
                "shell",
                "am",
                "broadcast",
                "-a",
                "android.intent.action.MEDIA_SCANNER_SCAN_FILE",
                "-d",
                "file:///sdcard/Pictures/a.png",
            ]),
            FakeResponse::ok("Broadcasting: Intent { }\n"),
        );

        let provider = provider(fake.clone(), &temp);
        provider
            .add_media(&android_id(), &[PathBuf::from("/tmp/a.png")])
            .await
            .unwrap();

        let calls = fake.calls();
        assert_eq!(
            calls[2],
            (
                PathBuf::from(ADB),
                vec![
                    OsString::from("-s"),
                    OsString::from(SERIAL),
                    OsString::from("push"),
                    OsString::from("/tmp/a.png"),
                    OsString::from("/sdcard/Pictures/a.png")
                ]
            )
        );
        assert_eq!(calls[3].1[2], "shell");
        assert_eq!(calls[3].1[4], "broadcast");
        assert_eq!(
            calls[3].1.last().unwrap(),
            &OsString::from("file:///sdcard/Pictures/a.png")
        );
    }

    #[tokio::test]
    async fn install_uses_adb_install_r() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        script_list(
            &fake,
            "Pixel_9a\n",
            "List of devices attached\nemulator-5554\tdevice\n\n",
        );
        script_avd_name(&fake, SERIAL, AVD_NAME);
        fake.script(
            ToolCommand::new(ADB).args(["-s", SERIAL, "install", "-r", "/tmp/app.apk"]),
            FakeResponse::ok("Success\n"),
        );

        let provider = provider(fake.clone(), &temp);
        provider
            .install(&android_id(), Path::new("/tmp/app.apk"))
            .await
            .unwrap();

        assert_eq!(
            fake.calls()[2],
            (
                PathBuf::from(ADB),
                vec![
                    OsString::from("-s"),
                    OsString::from(SERIAL),
                    OsString::from("install"),
                    OsString::from("-r"),
                    OsString::from("/tmp/app.apk")
                ]
            )
        );
    }

    #[tokio::test]
    async fn camera_config_roundtrip() {
        let temp = TempDir::new().unwrap();
        let avd = temp.path().join("Pixel_9a.avd");
        std::fs::create_dir_all(&avd).unwrap();
        std::fs::write(
            avd.join("config.ini"),
            "hw.camera.back=emulated\nhw.camera.front=none\n",
        )
        .unwrap();

        let fake = FakeRunner::new();
        let provider = provider(fake, &temp);
        provider
            .set_camera_mode(&android_id(), "virtualscene")
            .await
            .unwrap();

        let config = ConfigIni::load(&avd.join("config.ini")).unwrap();
        assert_eq!(
            config.camera(CameraPosition::Back),
            Some(CameraMode::VirtualScene)
        );
        assert_eq!(
            config.camera(CameraPosition::Front),
            Some(CameraMode::VirtualScene)
        );
    }

    #[test]
    fn media_capabilities_follow_platform() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        let provider = provider(fake, &temp);
        let capabilities = provider.capabilities(&booted_device());
        assert!(capabilities.contains(Capability::AddMedia));
        assert!(capabilities.contains(Capability::Install));
        assert!(capabilities.contains(Capability::CameraConfig));
    }

    #[tokio::test]
    async fn catalog_reads_avdmanager_and_sdkmanager() {
        let temp = TempDir::new().unwrap();
        let fake = FakeRunner::new();
        fake.script(
            ToolCommand::new(AVDMANAGER).args(["list", "device", "-c"]),
            FakeResponse::ok(include_str!(
                "../tests/fixtures/android/catalog/avdmanager-devices.txt"
            )),
        );
        fake.script(
            ToolCommand::new(SDKMANAGER).arg("--list"),
            FakeResponse::ok(include_str!(
                "../tests/fixtures/android/catalog/sdkmanager-list.txt"
            )),
        );

        let mut sdk = sdk();
        sdk.sdkmanager = Some(PathBuf::from(SDKMANAGER));
        let provider = AndroidProvider::new(sdk, Arc::new(fake.clone()), temp.path());
        let catalog = provider.catalog().await.unwrap();

        assert!(catalog
            .profiles
            .iter()
            .any(|profile| profile.id == "pixel_9" && profile.name == "Pixel 9"));
        assert!(catalog
            .images
            .iter()
            .any(|image| image.installed && image.api == 36));
        assert_eq!(catalog.host_abi, crate::catalog::host_abi());

        let calls = fake.calls();
        assert_eq!(
            calls[0],
            (
                PathBuf::from(AVDMANAGER),
                vec![
                    OsString::from("list"),
                    OsString::from("device"),
                    OsString::from("-c")
                ]
            )
        );
        assert_eq!(
            calls[1],
            (PathBuf::from(SDKMANAGER), vec![OsString::from("--list")])
        );
    }

    #[ignore = "boots and kills a real emulator; run with just it-android"]
    #[tokio::test]
    async fn it_boots_and_kills_a_real_emulator() {
        let provider = AndroidProvider::from_env(Arc::new(simrack_proc::RealRunner))
            .with_boot_timeout(Duration::from_secs(180));
        let devices = provider.list().await.unwrap();
        let Some(device) = devices.into_iter().next() else {
            panic!("expected at least one AVD");
        };

        provider
            .boot(
                &device.id,
                BootOptions {
                    cold: true,
                    headless: true,
                },
            )
            .await
            .unwrap();
        provider.shutdown(&device.id).await.unwrap();
    }

    #[ignore = "requires a real Android SDK and adb"]
    #[tokio::test]
    async fn it_lists_real_avds() {
        let provider = AndroidProvider::from_env(Arc::new(simrack_proc::RealRunner));
        let devices = provider.list().await.unwrap();
        for device in devices {
            assert_eq!(device.platform, Platform::Android);
            assert_eq!(device.id.platform(), Platform::Android);
        }
    }
}
