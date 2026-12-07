//! Android emulator listing and lifecycle (lifecycle lands in M1-08).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use simrack_core::{
    BootOptions, Capability, CapabilitySet, CreateOptions, Device, DeviceId, DeviceProvider,
    DeviceState, Platform, SimError,
};
use simrack_proc::{ToolCommand, ToolOutput, ToolRunner};

use crate::config_ini::ConfigIni;
use crate::AndroidSdk;

#[derive(Clone)]
pub struct AndroidProvider {
    sdk: AndroidSdk,
    runner: Arc<dyn ToolRunner>,
    avd_home: PathBuf,
}

impl AndroidProvider {
    pub fn new(sdk: AndroidSdk, runner: Arc<dyn ToolRunner>, avd_home: impl Into<PathBuf>) -> Self {
        Self {
            sdk,
            runner,
            avd_home: avd_home.into(),
        }
    }

    pub fn from_env(runner: Arc<dyn ToolRunner>) -> Self {
        let avd_home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(".android/avd");
        Self::new(AndroidSdk::discover(), runner, avd_home)
    }

    async fn run(&self, program: &Path, args: &[&str]) -> Result<ToolOutput, SimError> {
        let mut command = ToolCommand::new(program.to_path_buf());
        for arg in args {
            command = command.arg(*arg);
        }
        self.runner.run(command).await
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
                .run(adb, &["-s", &serial, "emu", "avd", "name"])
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

    async fn create(&self, _options: &CreateOptions) -> Result<DeviceId, SimError> {
        Err(SimError::Unsupported(Capability::Boot))
    }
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
    const EMULATOR: &str = "/fake/emulator";
    const ADB: &str = "/fake/adb";

    fn sdk() -> AndroidSdk {
        AndroidSdk {
            root: None,
            emulator: Some(PathBuf::from(EMULATOR)),
            adb: Some(PathBuf::from(ADB)),
            avdmanager: None,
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
