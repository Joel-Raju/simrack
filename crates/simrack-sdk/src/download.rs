//! SDK and runtime download manager with an explicit license flow.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use simrack_android::AndroidSdk;
use simrack_core::SimError;
use simrack_proc::{ToolCommand, ToolRunner};
use tokio::sync::Notify;

use crate::disk::{disk_precheck, parse_df_available};
use crate::progress::{parse_sdkmanager_line, parse_xcodebuild_line};

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(3600);
const LICENSE_TIMEOUT: Duration = Duration::from_secs(120);
const IOS_RUNTIME_INDEX: &str =
    "https://devimages-cdn.apple.com/downloads/xcode/simulators/index2.dvtdownloadableindex";
const IOS_PLATFORM: &str = "com.apple.platform.iphoneos";

/// One stable iOS simulator runtime that Apple's index says can be downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IosRuntimeDownload {
    pub version: String,
    pub build: String,
    pub size: u64,
}

#[derive(Debug, Deserialize)]
struct DownloadableIndex {
    #[serde(default)]
    downloadables: Vec<Downloadable>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Downloadable {
    #[serde(default)]
    name: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    content_type: String,
    #[serde(default)]
    file_size: u64,
    #[serde(default)]
    architectures: Vec<String>,
    simulator_version: Option<SimulatorVersion>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SimulatorVersion {
    #[serde(default)]
    version: String,
    #[serde(default)]
    build_update: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SdkEntry {
    #[serde(default)]
    platform: String,
    #[serde(default)]
    sdk_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadKind {
    AndroidPackage(String),
    IosPlatform(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Pending,
    Downloading,
    Finalizing,
    AwaitingLicense,
    Completed,
    Cancelled,
    Failed,
}

impl std::fmt::Display for DownloadState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Pending => "pending",
            Self::Downloading => "downloading",
            Self::Finalizing => "finalizing",
            Self::AwaitingLicense => "awaiting license",
            Self::Completed => "done",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    pub id: String,
    pub kind: DownloadKind,
    pub progress: Option<f32>,
    pub bytes: u64,
    pub speed: Option<u64>,
    pub state: DownloadState,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DownloadEvent {
    Update(Download),
    LicenseRequired { text: String },
}

/// `Accept` is only constructed after an explicit user confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseChoice {
    Decline,
    Accept,
}

impl LicenseChoice {
    pub fn stdin(self) -> Vec<u8> {
        match self {
            Self::Decline => b"n\n".to_vec(),
            Self::Accept => b"y\n".repeat(8),
        }
    }

    pub fn accepts(self) -> bool {
        self == Self::Accept
    }
}

pub fn install_command(sdkmanager: &Path, package: &str, choice: LicenseChoice) -> ToolCommand {
    ToolCommand::new(sdkmanager.to_path_buf())
        .arg(package)
        .stdin(choice.stdin())
        .timeout(DOWNLOAD_TIMEOUT)
}

pub struct DownloadManager {
    runner: Arc<dyn ToolRunner>,
    sdkmanager: Option<PathBuf>,
    disk_path: PathBuf,
}

impl DownloadManager {
    pub fn new(runner: Arc<dyn ToolRunner>, sdkmanager: PathBuf, disk_path: PathBuf) -> Self {
        Self {
            runner,
            sdkmanager: Some(sdkmanager),
            disk_path,
        }
    }

    /// Discover `sdkmanager`; a missing SDK is reported when a method runs.
    pub fn from_env(runner: Arc<dyn ToolRunner>) -> Self {
        Self::from_env_with_override(None, runner)
    }

    /// Discover `sdkmanager` under an explicit SDK root, as chosen in Settings.
    pub fn from_env_with_override(
        override_root: Option<&std::path::Path>,
        runner: Arc<dyn ToolRunner>,
    ) -> Self {
        let sdk = AndroidSdk::discover_with_override(override_root);
        let disk_path = sdk.root.clone().unwrap_or_else(std::env::temp_dir);
        Self {
            runner,
            sdkmanager: sdk.sdkmanager,
            disk_path,
        }
    }

    fn sdkmanager(&self) -> Result<&Path, SimError> {
        self.sdkmanager
            .as_deref()
            .ok_or_else(|| SimError::ToolMissing {
                tool: "sdkmanager".to_string(),
                fix: "Install the Android command-line tools in Android Studio ▸ SDK Manager."
                    .to_string(),
            })
    }

    pub async fn android_images(&self) -> Result<Vec<simrack_android::SystemImage>, SimError> {
        let output = self
            .runner
            .run(ToolCommand::new(self.sdkmanager()?).arg("--list"))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        Ok(simrack_android::parse_system_images(&output.stdout_lossy()))
    }

    pub async fn free_disk_bytes(&self) -> Result<u64, SimError> {
        let path = self
            .disk_path
            .to_str()
            .ok_or_else(|| SimError::InvalidInput("disk path is not UTF-8".to_string()))?;
        let output = self
            .runner
            .run(ToolCommand::new("df").args(["-k", path]))
            .await?;
        if !output.success() {
            return Err(nonzero(output));
        }
        parse_df_available(&output.stdout_lossy())
            .ok_or_else(|| SimError::Parse("could not parse `df -k` output".to_string()))
    }

    pub async fn check_disk(&self, required: Option<u64>) -> Result<(), SimError> {
        let Some(required) = required else {
            return Ok(());
        };
        let free = self.free_disk_bytes().await?;
        disk_precheck(Some(required), free)
    }

    /// Read the license text without accepting anything (`n` on stdin).
    pub async fn android_licenses(&self) -> Result<String, SimError> {
        let output = self
            .runner
            .run(
                ToolCommand::new(self.sdkmanager()?)
                    .arg("--licenses")
                    .stdin(b"n\n".to_vec())
                    .timeout(LICENSE_TIMEOUT),
            )
            .await?;
        let mut text = output.stdout_lossy();
        if !output.stderr.is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&output.stderr_lossy());
        }
        Ok(text)
    }

    /// Stable iOS simulator runtimes Apple currently serves for this Xcode.
    ///
    /// Apple's downloadable index is a plist. `plutil` converts it to JSON so
    /// the parser stays small and does not need a plist dependency.
    pub async fn available_ios_runtimes(&self) -> Result<Vec<IosRuntimeDownload>, SimError> {
        let index = self
            .runner
            .run(
                ToolCommand::new("curl")
                    .args(["-fsSL", IOS_RUNTIME_INDEX])
                    .timeout(Duration::from_secs(60)),
            )
            .await?;
        if !index.success() {
            return Err(SimError::NonZeroExit {
                code: index.status,
                stderr: index.stderr_lossy(),
            });
        }

        let json = self
            .runner
            .run(
                ToolCommand::new("plutil")
                    .args(["-convert", "json", "-o", "-", "-"])
                    .stdin(index.stdout),
            )
            .await?;
        if !json.success() {
            return Err(SimError::NonZeroExit {
                code: json.status,
                stderr: json.stderr_lossy(),
            });
        }

        let index: DownloadableIndex = serde_json::from_slice(&json.stdout).map_err(|error| {
            SimError::Parse(format!("invalid simulator runtime index: {error}"))
        })?;
        let sdk_major = self.ios_sdk_major().await;

        Ok(select_available_ios_runtimes(&index, sdk_major))
    }

    async fn ios_sdk_major(&self) -> Option<u32> {
        let output = self
            .runner
            .run(ToolCommand::new("xcodebuild").args(["-showsdks", "-json"]))
            .await
            .ok()?;
        if !output.success() {
            return None;
        }
        let entries: Vec<SdkEntry> = serde_json::from_slice(&output.stdout).ok()?;
        let version = entries
            .iter()
            .find(|entry| entry.platform == "iphonesimulator")
            .map(|entry| entry.sdk_version.as_str())?;
        version.split('.').next()?.parse().ok()
    }

    pub async fn install_android(
        &self,
        package: &str,
        choice: LicenseChoice,
        required_size: Option<u64>,
        cancel: Arc<Notify>,
        mut on_event: impl FnMut(DownloadEvent),
    ) -> Result<Download, SimError> {
        self.check_disk(required_size).await?;

        let command = install_command(self.sdkmanager()?, package, choice);
        let mut download = Download {
            id: package.to_string(),
            kind: DownloadKind::AndroidPackage(package.to_string()),
            progress: None,
            bytes: 0,
            speed: None,
            state: DownloadState::Pending,
        };
        on_event(DownloadEvent::Update(download.clone()));

        let mut stream = self.runner.spawn_stream(command).await?;
        download.state = DownloadState::Downloading;
        on_event(DownloadEvent::Update(download.clone()));

        loop {
            tokio::select! {
                line = stream.next_line() => {
                    let Some(line) = line else { break; };
                    if license_required(&line) {
                        download.state = DownloadState::AwaitingLicense;
                        on_event(DownloadEvent::Update(download.clone()));
                        let text = self.android_licenses().await?;
                        on_event(DownloadEvent::LicenseRequired { text });
                        let _ = stream.cancel().await;
                        return Ok(download);
                    }
                    if let Some(update) = parse_sdkmanager_line(&line) {
                        apply_progress(
                            &mut download,
                            update.progress,
                            update.bytes,
                            update.speed,
                            update.finalizing,
                        );
                        on_event(DownloadEvent::Update(download.clone()));
                    }
                }
                _ = cancel.notified() => {
                    let _ = stream.cancel().await;
                    download.state = DownloadState::Cancelled;
                    on_event(DownloadEvent::Update(download.clone()));
                    return Ok(download);
                }
            }
        }

        let code = stream.wait().await?;
        if code == 0 {
            download.state = DownloadState::Completed;
            download.progress = Some(1.0);
            on_event(DownloadEvent::Update(download.clone()));
            Ok(download)
        } else {
            let stderr = stream.stderr_output();
            if license_required(&stderr) {
                download.state = DownloadState::AwaitingLicense;
                on_event(DownloadEvent::Update(download.clone()));
                let text = self.android_licenses().await?;
                on_event(DownloadEvent::LicenseRequired { text });
                Ok(download)
            } else {
                download.state = DownloadState::Failed;
                on_event(DownloadEvent::Update(download.clone()));
                Err(SimError::NonZeroExit { code, stderr })
            }
        }
    }

    pub async fn download_ios(
        &self,
        platform: &str,
        version: Option<&str>,
        cancel: Arc<Notify>,
        mut on_event: impl FnMut(DownloadEvent),
    ) -> Result<Download, SimError> {
        let command = ios_download_command(platform, version);
        let mut download = Download {
            id: version
                .map(|version| format!("ios-{platform}-{version}"))
                .unwrap_or_else(|| format!("ios-{platform}")),
            kind: DownloadKind::IosPlatform(platform.to_string()),
            progress: None,
            bytes: 0,
            speed: None,
            state: DownloadState::Pending,
        };
        on_event(DownloadEvent::Update(download.clone()));

        let mut stream = self.runner.spawn_stream(command).await?;
        download.state = DownloadState::Downloading;
        on_event(DownloadEvent::Update(download.clone()));

        loop {
            tokio::select! {
                line = stream.next_line() => {
                    let Some(line) = line else { break; };
                    if let Some(update) = parse_xcodebuild_line(&line) {
                        apply_progress(
                            &mut download,
                            update.progress,
                            update.bytes,
                            update.speed,
                            update.finalizing,
                        );
                        on_event(DownloadEvent::Update(download.clone()));
                    }
                }
                _ = cancel.notified() => {
                    let _ = stream.cancel().await;
                    download.state = DownloadState::Cancelled;
                    on_event(DownloadEvent::Update(download.clone()));
                    return Ok(download);
                }
            }
        }

        let code = stream.wait().await?;
        if code == 0 {
            download.state = DownloadState::Completed;
            download.progress = Some(1.0);
            on_event(DownloadEvent::Update(download.clone()));
            Ok(download)
        } else {
            download.state = DownloadState::Failed;
            on_event(DownloadEvent::Update(download.clone()));
            Err(SimError::NonZeroExit {
                code,
                stderr: stream.stderr_output(),
            })
        }
    }
}

fn ios_download_command(platform: &str, version: Option<&str>) -> ToolCommand {
    let mut command = ToolCommand::new("xcrun")
        .args(["xcodebuild", "-downloadPlatform", platform])
        .timeout(DOWNLOAD_TIMEOUT);
    if let Some(version) = version {
        command = command.args(["-buildVersion", version]);
    }
    command
}

fn select_available_ios_runtimes(
    index: &DownloadableIndex,
    sdk_major: Option<u32>,
) -> Vec<IosRuntimeDownload> {
    let native_arch = if std::env::consts::ARCH == "aarch64" {
        "arm64"
    } else {
        "x86_64"
    };
    let latest_stable_major = index
        .downloadables
        .iter()
        .filter(|item| is_stable_ios_runtime(item))
        .filter_map(|item| runtime_version(item))
        .filter_map(version_major)
        .max();
    let sdk_major = sdk_major.or(latest_stable_major);

    // Iterate backwards so a later index entry wins when Apple republishes the
    // same OS version. Prefer the native-only image over the larger universal.
    let mut selected: std::collections::BTreeMap<String, (bool, IosRuntimeDownload)> =
        std::collections::BTreeMap::new();
    for item in index.downloadables.iter().rev() {
        if !is_stable_ios_runtime(item) || item.content_type == "package" {
            continue;
        }
        let Some(version) = runtime_version(item) else {
            continue;
        };
        if !matches_sdk_generation(version, sdk_major) {
            continue;
        }
        if !item.architectures.iter().any(|arch| arch == native_arch) {
            continue;
        }
        let native_only = item.architectures.len() == 1;
        let entry = IosRuntimeDownload {
            version: version.to_string(),
            build: item
                .simulator_version
                .as_ref()
                .map(|version| version.build_update.clone())
                .unwrap_or_default(),
            size: item.file_size,
        };
        match selected.get(&entry.version) {
            Some((true, _)) => {}
            _ => {
                selected.insert(entry.version.clone(), (native_only, entry));
            }
        }
    }

    let mut runtimes: Vec<IosRuntimeDownload> =
        selected.into_values().map(|(_, runtime)| runtime).collect();
    runtimes.sort_by_key(|runtime| std::cmp::Reverse(version_parts(&runtime.version)));
    runtimes
}

fn is_stable_ios_runtime(item: &Downloadable) -> bool {
    let lower = item.name.to_ascii_lowercase();
    item.platform == IOS_PLATFORM
        && item.category == "simulator"
        && item.simulator_version.is_some()
        && !lower.contains("beta")
        && !lower.contains("release candidate")
        && !lower.contains("seed")
        && !lower.contains("internal")
}

fn runtime_version(item: &Downloadable) -> Option<&str> {
    item.simulator_version
        .as_ref()
        .map(|version| version.version.as_str())
        .filter(|version| !version.is_empty())
}

fn version_major(version: &str) -> Option<u32> {
    version.split('.').next()?.parse().ok()
}

fn matches_sdk_generation(version: &str, sdk_major: Option<u32>) -> bool {
    let Some(sdk_major) = sdk_major else {
        return true;
    };
    version_major(version)
        .is_some_and(|major| major == sdk_major || major.saturating_add(1) == sdk_major)
}

fn version_parts(version: &str) -> (u32, u32, u32) {
    let mut parts = version
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn license_required(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("accept?")
        || lower.contains("not been accepted")
        || lower.contains("review licenses")
        || lower.contains("license not accepted")
        || lower.contains("licenses not accepted")
}

fn apply_progress(
    download: &mut Download,
    progress: Option<f32>,
    bytes: u64,
    speed: Option<u64>,
    finalizing: bool,
) {
    if let Some(progress) = progress {
        download.progress = Some(progress);
    }
    if bytes > 0 {
        download.bytes = bytes;
    }
    if speed.is_some() {
        download.speed = speed;
    }
    download.state = if finalizing {
        DownloadState::Finalizing
    } else {
        DownloadState::Downloading
    };
}

fn nonzero(output: simrack_proc::ToolOutput) -> SimError {
    SimError::NonZeroExit {
        code: output.status,
        stderr: output.stderr_lossy(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_proc::{FakeResponse, FakeRunner};

    const SDKMANAGER: &str = "/fake/sdkmanager";

    fn manager(fake: FakeRunner) -> DownloadManager {
        DownloadManager::new(
            Arc::new(fake),
            PathBuf::from(SDKMANAGER),
            PathBuf::from("/"),
        )
    }

    #[test]
    fn license_choice_only_accepts_on_accept() {
        assert_eq!(LicenseChoice::Decline.stdin().as_slice(), b"n\n");
        assert!(LicenseChoice::Accept.stdin().starts_with(b"y\n"));
        assert!(LicenseChoice::Accept.accepts());
        assert!(!LicenseChoice::Decline.accepts());

        let decline = install_command(Path::new(SDKMANAGER), "pkg", LicenseChoice::Decline);
        assert_eq!(decline.stdin.as_deref(), Some(b"n\n".as_slice()));
        assert!(!decline.stdin.as_deref().unwrap_or_default().contains(&b'y'));

        let accept = install_command(Path::new(SDKMANAGER), "pkg", LicenseChoice::Accept);
        assert!(accept
            .stdin
            .as_deref()
            .unwrap_or_default()
            .starts_with(b"y\n"));
    }

    #[tokio::test]
    async fn android_licenses_never_accepts() {
        let fake = FakeRunner::new();
        fake.script(
            ToolCommand::new(SDKMANAGER).arg("--licenses"),
            FakeResponse::ok("License text\nAccept? (y/N): "),
        );

        let text = manager(fake.clone()).android_licenses().await.unwrap();
        assert!(text.contains("License text"));

        let commands = fake.commands();
        let stdin = commands[0].stdin.as_deref().unwrap_or_default();
        assert_eq!(stdin, b"n\n".as_slice());
        assert!(!stdin.contains(&b'y'));
    }

    #[tokio::test]
    async fn disk_bytes_and_precheck_use_df() {
        let fake = FakeRunner::new();
        fake.script(
            ToolCommand::new("df").args(["-k", "/"]),
            FakeResponse::ok(
                "Filesystem 1024-blocks Used Available Capacity\n\
                 /dev/disk3s1s1 100 1 200000000 4% /\n",
            ),
        );

        let manager = manager(fake);
        assert_eq!(manager.free_disk_bytes().await.unwrap(), 200_000_000 * 1024);
        assert!(manager.check_disk(None).await.is_ok());
    }

    #[tokio::test]
    async fn android_images_use_the_catalog_parser() {
        let fake = FakeRunner::new();
        fake.script(
            ToolCommand::new(SDKMANAGER).arg("--list"),
            FakeResponse::ok(
                "Installed packages:\n\
                 system-images/android-36/google_apis/arm64-v8a 7.0.0 Google APIs\n",
            ),
        );

        let images = manager(fake).android_images().await.unwrap();
        assert_eq!(images.len(), 1);
        assert!(images[0].installed);
        assert_eq!(images[0].api, 36);
        assert_eq!(images[0].abi, "arm64-v8a");
    }

    #[test]
    fn ios_download_uses_xcodebuild() {
        let command = ios_download_command("iOS", None);
        assert_eq!(command.program, PathBuf::from("xcrun"));
        let args: Vec<String> = command
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["xcodebuild", "-downloadPlatform", "iOS"]);
        assert_eq!(command.timeout, DOWNLOAD_TIMEOUT);

        let versioned = ios_download_command("iOS", Some("26.2"));
        let args: Vec<String> = versioned
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "xcodebuild",
                "-downloadPlatform",
                "iOS",
                "-buildVersion",
                "26.2"
            ]
        );
    }

    #[test]
    fn ios_runtime_index_filters_stable_native_builds() {
        let index: DownloadableIndex = serde_json::from_str(
            r#"{
                "downloadables": [
                    {"name":"iOS 26.2 Simulator Runtime","platform":"com.apple.platform.iphoneos","category":"simulator","contentType":"cryptexDiskImage","fileSize":100,"architectures":["arm64","x86_64"],"simulatorVersion":{"version":"26.2","buildUpdate":"23C54"}},
                    {"name":"iOS 26.2 Simulator Runtime","platform":"com.apple.platform.iphoneos","category":"simulator","contentType":"cryptexDiskImage","fileSize":80,"architectures":["arm64"],"simulatorVersion":{"version":"26.2","buildUpdate":"23C54"}},
                    {"name":"iOS 27.2 beta Simulator Runtime","platform":"com.apple.platform.iphoneos","category":"simulator","contentType":"cryptexDiskImage","fileSize":80,"architectures":["arm64"],"simulatorVersion":{"version":"27.2","buildUpdate":"24B5089g"}},
                    {"name":"iOS 25.4 Simulator Runtime","platform":"com.apple.platform.iphoneos","category":"simulator","contentType":"cryptexDiskImage","fileSize":70,"architectures":["arm64"],"simulatorVersion":{"version":"25.4","buildUpdate":"22E250"}},
                    {"name":"tvOS 27.2 Simulator Runtime","platform":"com.apple.platform.appletvos","category":"simulator","contentType":"cryptexDiskImage","fileSize":60,"architectures":["arm64"],"simulatorVersion":{"version":"27.2","buildUpdate":"24K122"}}
                ]
            }"#,
        )
        .unwrap();

        let runtimes = select_available_ios_runtimes(&index, Some(27));
        assert_eq!(runtimes.len(), 1);
        assert_eq!(runtimes[0].version, "26.2");
        assert_eq!(runtimes[0].size, 80);

        let all = select_available_ios_runtimes(&index, None);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].version, "26.2");
        assert_eq!(all[1].version, "25.4");
    }

    #[test]
    fn license_detection_matches_sdkmanager_prompts() {
        assert!(license_required("Accept? (y/N):"));
        assert!(license_required(
            "Review licenses that have not been accepted (y/N)?"
        ));
        assert!(license_required("License not accepted"));
        assert!(!license_required("Downloading..."));
    }

    #[tokio::test]
    async fn cancel_transitions_to_cancelled() {
        let temp = tempfile::TempDir::new().unwrap();
        let script = temp.path().join("fake-sdkmanager");
        std::fs::write(
            &script,
            "#!/bin/sh\necho 'https://example.com/image.zip...'\nsleep 30\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let manager = DownloadManager::new(
            Arc::new(simrack_proc::RealRunner),
            script,
            temp.path().to_path_buf(),
        );
        let cancel = Arc::new(Notify::new());
        let trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(250)).await;
            trigger.notify_one();
        });

        let download = manager
            .install_android("pkg", LicenseChoice::Decline, None, cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(download.state, DownloadState::Cancelled);
    }
}
