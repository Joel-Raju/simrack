//! Shared environment checks used by `simrack doctor` and the Env screen.
//!
//! Command execution is abstracted with [`EnvRunner`] so the checks are
//! testable without a Mac toolchain and do not depend on `simrack-proc`.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use async_trait::async_trait;

/// The result of one environment check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ready,
    Missing,
    Optional,
    Warning,
}

/// The macOS Accessibility permission. Kept as a value so the shared checks
/// stay independent of AppKit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessibilityStatus {
    Trusted,
    NotTrusted,
    Unknown,
}

/// Injected so the Env screen can pass `AXIsProcessTrusted` and tests can use
/// a fixed value.
pub trait AccessibilityProbe: Send + Sync {
    fn status(&self) -> AccessibilityStatus;
}

pub struct UnknownAccessibility;

impl AccessibilityProbe for UnknownAccessibility {
    fn status(&self) -> AccessibilityStatus {
        AccessibilityStatus::Unknown
    }
}

impl CheckStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Missing => "missing",
            Self::Optional => "optional",
            Self::Warning => "warning",
        }
    }
}

impl fmt::Display for CheckStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Ready => "Ready",
            Self::Missing => "Missing",
            Self::Optional => "Optional",
            Self::Warning => "Warning",
        })
    }
}

/// One row in the environment report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvCheck {
    pub id: String,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
    pub fix: Option<String>,
}

impl EnvCheck {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        status: CheckStatus,
        detail: impl Into<String>,
        fix: Option<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            status,
            detail: detail.into(),
            fix,
        }
    }
}

/// Command input for [`EnvRunner`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EnvCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl EnvCommand {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
        }
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }
}

/// Captured output for an environment probe. `None` from [`EnvRunner::run`]
/// means the program could not be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// The command runner used by the checks. Implemented over `ToolRunner` in the
/// CLI and app; tests use an in-memory table.
#[async_trait]
pub trait EnvRunner: Send + Sync {
    async fn run(&self, command: EnvCommand) -> Option<EnvOutput>;
}

/// Environment values used for SDK/tool discovery. Injected for tests.
#[derive(Debug, Clone, Default)]
pub struct EnvInputs {
    pub home: Option<PathBuf>,
    pub path: Option<OsString>,
    pub android_home: Option<PathBuf>,
    pub android_sdk_root: Option<PathBuf>,
    pub java_home: Option<PathBuf>,
}

impl EnvInputs {
    pub fn from_env() -> Self {
        Self {
            home: std::env::var_os("HOME").map(PathBuf::from),
            path: std::env::var_os("PATH"),
            android_home: std::env::var_os("ANDROID_HOME").map(PathBuf::from),
            android_sdk_root: std::env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
            java_home: std::env::var_os("JAVA_HOME").map(PathBuf::from),
        }
    }
}

/// Run every check once. The order is stable and matches the doctor table.
pub async fn check(runner: &dyn EnvRunner, inputs: &EnvInputs) -> Vec<EnvCheck> {
    check_with(runner, inputs, &UnknownAccessibility).await
}

/// Run every check with an injected Accessibility probe.
pub async fn check_with(
    runner: &dyn EnvRunner,
    inputs: &EnvInputs,
    accessibility: &dyn AccessibilityProbe,
) -> Vec<EnvCheck> {
    let android = discover_android(inputs);

    vec![
        xcode(runner).await,
        command_line_tools(runner).await,
        ios_runtime(runner).await,
        android_sdk(&android),
        android_emulator(&android),
        android_platform_tools(&android),
        java(runner, &android).await,
        accessibility_check(accessibility.status()),
    ]
}

/// True when every required check is Ready. Optional checks never block.
pub fn all_required_ready(checks: &[EnvCheck]) -> bool {
    checks
        .iter()
        .all(|check| matches!(check.status, CheckStatus::Ready | CheckStatus::Optional))
}

fn ready(id: &str, title: &str, detail: impl Into<String>) -> EnvCheck {
    EnvCheck::new(id, title, CheckStatus::Ready, detail, None)
}

fn missing(id: &str, title: &str, detail: impl Into<String>, fix: impl Into<String>) -> EnvCheck {
    EnvCheck::new(id, title, CheckStatus::Missing, detail, Some(fix.into()))
}

fn warning(id: &str, title: &str, detail: impl Into<String>, fix: impl Into<String>) -> EnvCheck {
    EnvCheck::new(id, title, CheckStatus::Warning, detail, Some(fix.into()))
}

async fn xcode(runner: &dyn EnvRunner) -> EnvCheck {
    let selected = run(runner, "xcode-select", &["-p"]).await;
    let Some(selected) = selected.filter(|output| output.success) else {
        return missing(
            "xcode",
            "Xcode",
            "Xcode command line tools were not found.",
            "Install Xcode, then run `sudo xcode-select -s /Applications/Xcode.app`.",
        );
    };

    let path = selected.stdout.trim();
    if path.is_empty() {
        return missing(
            "xcode",
            "Xcode",
            "`xcode-select -p` returned an empty path.",
            "Run `sudo xcode-select -s /Applications/Xcode.app`.",
        );
    }

    match run(runner, "xcodebuild", &["-license", "check"]).await {
        Some(output) if output.success => ready(
            "xcode",
            "Xcode",
            format!("Xcode at {path}; license accepted."),
        ),
        Some(_) => warning(
            "xcode",
            "Xcode",
            format!("Xcode at {path}; license not accepted."),
            "Run `sudo xcodebuild -license accept`.",
        ),
        None => warning(
            "xcode",
            "Xcode",
            format!("Xcode at {path}; could not verify the license."),
            "Run `xcodebuild -license check` and accept the license if asked.",
        ),
    }
}

async fn command_line_tools(runner: &dyn EnvRunner) -> EnvCheck {
    match run(runner, "xcrun", &["simctl", "help"]).await {
        Some(output) if output.success => ready(
            "command-line-tools",
            "Command line tools",
            "`xcrun simctl` responds.",
        ),
        _ => missing(
            "command-line-tools",
            "Command line tools",
            "`xcrun simctl` did not respond.",
            "Install Xcode Command Line Tools with `xcode-select --install`, or select Xcode with `xcode-select -s`.",
        ),
    }
}

async fn ios_runtime(runner: &dyn EnvRunner) -> EnvCheck {
    match run(runner, "xcrun", &["simctl", "list", "runtimes"]).await {
        Some(output) if output.success => {
            match output.stdout.lines().find(|line| line.contains("iOS ")) {
                Some(runtime) => ready(
                    "ios-runtime",
                    "iOS runtime",
                    format!("Installed: {}", runtime.trim()),
                ),
                None => missing(
                    "ios-runtime",
                    "iOS runtime",
                    "No iOS simulator runtime is installed.",
                    "Install an iOS runtime in Xcode ▸ Settings ▸ Components.",
                ),
            }
        }
        _ => warning(
            "ios-runtime",
            "iOS runtime",
            "Could not list simulator runtimes.",
            "Check that Xcode and its command line tools are installed.",
        ),
    }
}

fn android_sdk(android: &AndroidPaths) -> EnvCheck {
    match &android.root {
        Some(root) => ready(
            "android-sdk",
            "Android SDK",
            format!("Android SDK at {}.", root.display()),
        ),
        None => missing(
            "android-sdk",
            "Android SDK",
            "Android SDK not found.",
            "Install Android Studio and its SDK, or set ANDROID_HOME (sdkmanager is deprecated; `android sdk` is the replacement).",
        ),
    }
}

fn android_emulator(android: &AndroidPaths) -> EnvCheck {
    match &android.emulator {
        Some(emulator) => ready(
            "android-emulator",
            "Android emulator",
            format!("emulator at {}.", emulator.display()),
        ),
        None => missing(
            "android-emulator",
            "Android emulator",
            android
                .root
                .as_ref()
                .map(|root| format!("emulator not found under {}.", root.display()))
                .unwrap_or_else(|| "Android SDK not found; emulator not checked.".to_string()),
            "Install the Android Emulator in Android Studio ▸ SDK Manager.",
        ),
    }
}

fn android_platform_tools(android: &AndroidPaths) -> EnvCheck {
    match &android.adb {
        Some(adb) => ready(
            "platform-tools",
            "Platform tools",
            format!("adb at {}.", adb.display()),
        ),
        None => missing(
            "platform-tools",
            "Platform tools",
            android
                .root
                .as_ref()
                .map(|root| format!("adb not found under {}.", root.display()))
                .unwrap_or_else(|| "Android SDK not found; adb not checked.".to_string()),
            "Install Android SDK Platform-Tools in Android Studio ▸ SDK Manager.",
        ),
    }
}

async fn java(runner: &dyn EnvRunner, android: &AndroidPaths) -> EnvCheck {
    let (program, label) = match &android.java {
        Some(java) => (java.clone(), java.display().to_string()),
        None => (PathBuf::from("java"), "java".to_string()),
    };

    let Some(output) = runner.run(EnvCommand::new(program).arg("-version")).await else {
        return missing(
            "java",
            "Java (17+)",
            "Java was not found.",
            "Install JDK 17+ with `brew install openjdk@21` and set JAVA_HOME.",
        );
    };

    let text = if output.stderr.trim().is_empty() {
        output.stdout.trim().to_string()
    } else if output.stdout.trim().is_empty() {
        output.stderr.trim().to_string()
    } else {
        format!("{}\n{}", output.stdout.trim(), output.stderr.trim())
    };
    let first_line = text.lines().next().unwrap_or("Java version unknown").trim();

    match java_major(&text) {
        Some(major) if major >= 17 => {
            let detail = if label == "java" {
                first_line.to_string()
            } else {
                format!("{first_line} ({label})")
            };
            ready("java", "Java (17+)", detail)
        }
        Some(major) => warning(
            "java",
            "Java (17+)",
            format!("Java {major} is too old; 17 or newer is required."),
            "Install JDK 17+ with `brew install openjdk@21` and set JAVA_HOME.",
        ),
        None => warning(
            "java",
            "Java (17+)",
            format!("Could not parse the Java version: {first_line}"),
            "Install JDK 17+ with `brew install openjdk@21` and set JAVA_HOME.",
        ),
    }
}

fn accessibility_check(status: AccessibilityStatus) -> EnvCheck {
    let (detail, fix) = match status {
        AccessibilityStatus::Trusted => ("Accessibility access is granted.".to_string(), None),
        AccessibilityStatus::NotTrusted => (
            "Accessibility access is not granted; iOS Rotate needs it.".to_string(),
            Some(
                "Open System Settings ▸ Privacy & Security ▸ Accessibility and enable SimRack."
                    .to_string(),
            ),
        ),
        AccessibilityStatus::Unknown => (
            "Accessibility access could not be determined.".to_string(),
            Some(
                "Open System Settings ▸ Privacy & Security ▸ Accessibility and enable SimRack."
                    .to_string(),
            ),
        ),
    };

    EnvCheck::new(
        "accessibility",
        "Accessibility access",
        CheckStatus::Optional,
        detail,
        fix,
    )
}

fn java_major(text: &str) -> Option<u32> {
    let start = text.find("version \"")? + "version \"".len();
    let rest = &text[start..];
    let end = rest.find('"')?;
    let version = &rest[..end];

    let mut parts = version.split(['.', '_', '-']);
    let first = parts.next()?.parse::<u32>().ok()?;
    if first == 1 {
        parts.next()?.parse::<u32>().ok()
    } else {
        Some(first)
    }
}

async fn run(runner: &dyn EnvRunner, program: &str, args: &[&str]) -> Option<EnvOutput> {
    runner
        .run(EnvCommand::new(program).args(args.iter().copied()))
        .await
}

struct AndroidPaths {
    root: Option<PathBuf>,
    emulator: Option<PathBuf>,
    adb: Option<PathBuf>,
    java: Option<PathBuf>,
}

/// Mirrors `simrack-android`'s discovery order without making core depend on
/// the adapter crate.
fn discover_android(inputs: &EnvInputs) -> AndroidPaths {
    let root = [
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

    AndroidPaths {
        root,
        emulator,
        adb,
        java,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;

    use tempfile::TempDir;

    #[derive(Default)]
    struct FakeEnvRunner {
        responses: HashMap<EnvCommand, EnvOutput>,
    }

    impl FakeEnvRunner {
        fn script(
            mut self,
            program: &str,
            args: &[&str],
            success: bool,
            stdout: &str,
            stderr: &str,
        ) -> Self {
            self.responses.insert(
                EnvCommand::new(program).args(args.iter().copied()),
                EnvOutput {
                    success,
                    stdout: stdout.to_string(),
                    stderr: stderr.to_string(),
                },
            );
            self
        }
    }

    #[async_trait]
    impl EnvRunner for FakeEnvRunner {
        async fn run(&self, command: EnvCommand) -> Option<EnvOutput> {
            self.responses.get(&command).cloned()
        }
    }

    struct World {
        _temp: TempDir,
        inputs: EnvInputs,
        runner: FakeEnvRunner,
    }

    fn world() -> World {
        let temp = TempDir::new().unwrap();
        let sdk = temp.path().join("android-sdk");
        fs::create_dir_all(sdk.join("emulator")).unwrap();
        fs::create_dir_all(sdk.join("platform-tools")).unwrap();
        fs::write(sdk.join("emulator/emulator"), b"").unwrap();
        fs::write(sdk.join("platform-tools/adb"), b"").unwrap();

        let jdk = temp.path().join("jdk");
        fs::create_dir_all(jdk.join("bin")).unwrap();
        fs::write(jdk.join("bin/java"), b"").unwrap();
        let java = jdk.join("bin/java").display().to_string();

        let runner = FakeEnvRunner::default()
            .script(
                "xcode-select",
                &["-p"],
                true,
                "/Applications/Xcode.app/Contents/Developer\n",
                "",
            )
            .script("xcodebuild", &["-license", "check"], true, "", "")
            .script("xcrun", &["simctl", "help"], true, "usage: simctl ...\n", "")
            .script(
                "xcrun",
                &["simctl", "list", "runtimes"],
                true,
                "== Runtimes ==\niOS 26.2 (26.2 - 23C54) - com.apple.CoreSimulator.SimRuntime.iOS-26-2\n",
                "",
            )
            .script(
                &java,
                &["-version"],
                true,
                "",
                "openjdk version \"25.0.1\" 2025-10-21\nOpenJDK Runtime Environment\n",
            );

        World {
            inputs: EnvInputs {
                home: Some(temp.path().to_path_buf()),
                android_home: Some(sdk),
                java_home: Some(jdk),
                ..EnvInputs::default()
            },
            _temp: temp,
            runner,
        }
    }

    fn status<'a>(checks: &'a [EnvCheck], id: &str) -> &'a CheckStatus {
        &checks
            .iter()
            .find(|check| check.id == id)
            .expect("check exists")
            .status
    }

    #[tokio::test]
    async fn env_ready_report_has_all_required_checks_ready() {
        let world = world();
        let checks = check(&world.runner, &world.inputs).await;

        assert_eq!(checks.len(), 8);
        for id in [
            "xcode",
            "command-line-tools",
            "ios-runtime",
            "android-sdk",
            "android-emulator",
            "platform-tools",
            "java",
        ] {
            assert_eq!(status(&checks, id), &CheckStatus::Ready, "{id}");
        }
        assert_eq!(status(&checks, "accessibility"), &CheckStatus::Optional);
        assert!(all_required_ready(&checks));
    }

    #[tokio::test]
    async fn env_missing_xcode_is_reported() {
        let world = world();
        let checks = check(&FakeEnvRunner::default(), &world.inputs).await;

        assert_eq!(status(&checks, "xcode"), &CheckStatus::Missing);
        assert!(!all_required_ready(&checks));
    }

    #[tokio::test]
    async fn env_unaccepted_xcode_license_is_a_warning() {
        let world = world();
        let runner = FakeEnvRunner::default()
            .script(
                "xcode-select",
                &["-p"],
                true,
                "/Applications/Xcode.app/Contents/Developer\n",
                "",
            )
            .script(
                "xcodebuild",
                &["-license", "check"],
                false,
                "",
                "license not accepted",
            );
        let checks = check(&runner, &world.inputs).await;

        assert_eq!(status(&checks, "xcode"), &CheckStatus::Warning);
        assert!(checks
            .iter()
            .find(|check| check.id == "xcode")
            .and_then(|check| check.fix.as_deref())
            .is_some_and(|fix| fix.contains("xcodebuild -license accept")));
    }

    #[tokio::test]
    async fn env_reports_missing_command_line_tools_and_runtime() {
        let world = world();
        let checks = check(&FakeEnvRunner::default(), &world.inputs).await;

        assert_eq!(status(&checks, "command-line-tools"), &CheckStatus::Missing);
        assert_eq!(status(&checks, "ios-runtime"), &CheckStatus::Warning);
    }

    #[tokio::test]
    async fn env_reports_no_installed_ios_runtime() {
        let world = world();
        let runner = FakeEnvRunner::default()
            .script(
                "xcode-select",
                &["-p"],
                true,
                "/Applications/Xcode.app/Contents/Developer\n",
                "",
            )
            .script("xcodebuild", &["-license", "check"], true, "", "")
            .script("xcrun", &["simctl", "help"], true, "", "")
            .script(
                "xcrun",
                &["simctl", "list", "runtimes"],
                true,
                "== Runtimes ==\nwatchOS 11.0 - com.apple.CoreSimulator.SimRuntime.watchOS-11-0\n",
                "",
            );
        let checks = check(&runner, &world.inputs).await;

        assert_eq!(status(&checks, "ios-runtime"), &CheckStatus::Missing);
    }

    #[tokio::test]
    async fn env_missing_android_sdk_hides_tool_details() {
        let world = world();
        let checks = check(
            &world.runner,
            &EnvInputs {
                home: Some(world.inputs.home.clone().unwrap_or_default()),
                ..EnvInputs::default()
            },
        )
        .await;

        assert_eq!(status(&checks, "android-sdk"), &CheckStatus::Missing);
        assert_eq!(status(&checks, "android-emulator"), &CheckStatus::Missing);
        assert_eq!(status(&checks, "platform-tools"), &CheckStatus::Missing);
        assert!(checks
            .iter()
            .find(|check| check.id == "android-sdk")
            .is_some_and(|check| check.detail.contains("Android SDK not found")));
    }

    #[tokio::test]
    async fn env_sdk_without_emulator_or_adb_is_missing_them() {
        let temp = TempDir::new().unwrap();
        let sdk = temp.path().join("sdk");
        fs::create_dir_all(&sdk).unwrap();

        let checks = check(
            &FakeEnvRunner::default(),
            &EnvInputs {
                home: Some(temp.path().to_path_buf()),
                android_home: Some(sdk),
                ..EnvInputs::default()
            },
        )
        .await;

        assert_eq!(status(&checks, "android-sdk"), &CheckStatus::Ready);
        assert_eq!(status(&checks, "android-emulator"), &CheckStatus::Missing);
        assert_eq!(status(&checks, "platform-tools"), &CheckStatus::Missing);
    }

    #[tokio::test]
    async fn env_reports_old_and_unparseable_java() {
        let world = world();
        let old_java = world
            .inputs
            .java_home
            .as_ref()
            .map(|home| home.join("bin/java").display().to_string())
            .unwrap_or_default();

        let runner = FakeEnvRunner::default().script(
            &old_java,
            &["-version"],
            true,
            "",
            "openjdk version \"11.0.2\" 2022-01-18\n",
        );
        let checks = check(&runner, &world.inputs).await;
        assert_eq!(status(&checks, "java"), &CheckStatus::Warning);

        let runner = FakeEnvRunner::default().script(
            &old_java,
            &["-version"],
            true,
            "",
            "java version not-a-number\n",
        );
        let checks = check(&runner, &world.inputs).await;
        assert_eq!(status(&checks, "java"), &CheckStatus::Warning);
    }

    #[tokio::test]
    async fn env_accessibility_uses_the_injected_probe() {
        struct Fixed(AccessibilityStatus);
        impl AccessibilityProbe for Fixed {
            fn status(&self) -> AccessibilityStatus {
                self.0
            }
        }

        let world = world();
        let trusted = check_with(
            &world.runner,
            &world.inputs,
            &Fixed(AccessibilityStatus::Trusted),
        )
        .await;
        let row = trusted
            .iter()
            .find(|check| check.id == "accessibility")
            .unwrap();
        assert_eq!(row.status, CheckStatus::Optional);
        assert!(row.detail.contains("granted"));
        assert_eq!(row.fix, None);

        let denied = check_with(
            &world.runner,
            &world.inputs,
            &Fixed(AccessibilityStatus::NotTrusted),
        )
        .await;
        let row = denied
            .iter()
            .find(|check| check.id == "accessibility")
            .unwrap();
        assert!(row.detail.contains("not granted"));
        assert!(row.fix.is_some());

        let unknown = check(&world.runner, &world.inputs).await;
        let row = unknown
            .iter()
            .find(|check| check.id == "accessibility")
            .unwrap();
        assert!(row.detail.contains("could not be determined"));
    }

    #[tokio::test]
    async fn env_optional_accessibility_never_blocks_readiness() {
        let optional = EnvCheck::new(
            "accessibility",
            "Accessibility access",
            CheckStatus::Optional,
            "Unknown",
            None,
        );
        assert!(all_required_ready(&[optional]));

        let missing = EnvCheck::new(
            "android-sdk",
            "Android SDK",
            CheckStatus::Missing,
            "missing",
            None,
        );
        assert!(!all_required_ready(&[missing]));
    }
}
