//! SDK and runtime download manager with an explicit license flow.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use simrack_android::AndroidSdk;
use simrack_core::SimError;
use simrack_proc::{ToolCommand, ToolRunner};
use tokio::sync::Notify;

use crate::disk::{disk_precheck, parse_df_available};
use crate::progress::{parse_sdkmanager_line, parse_xcodebuild_line};

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(3600);
const LICENSE_TIMEOUT: Duration = Duration::from_secs(120);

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
        let sdk = AndroidSdk::discover();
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
        cancel: Arc<Notify>,
        mut on_event: impl FnMut(DownloadEvent),
    ) -> Result<Download, SimError> {
        let command = ToolCommand::new("xcrun")
            .args(["xcodebuild", "-downloadPlatform", platform])
            .timeout(DOWNLOAD_TIMEOUT);
        let mut download = Download {
            id: format!("ios-{platform}"),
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
