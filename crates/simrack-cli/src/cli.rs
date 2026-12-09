//! Clap definitions for the `simrack` CLI.
//!
//! Kept in the library target so `cargo xtask docs` can render the same
//! command tree the binary uses.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "simrack",
    version,
    about = "Create and control iOS Simulators and Android emulators"
)]
pub struct Cli {
    /// Print machine-readable JSON.
    #[arg(long, global = true)]
    pub json: bool,

    /// Suppress human-readable success output.
    #[arg(long, global = true)]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// List simulators and emulators.
    List,

    /// Wait until a device reports Booted.
    WaitBooted {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Maximum seconds to wait.
        #[arg(long, default_value_t = 120)]
        timeout: u64,
    },

    /// Boot the devices listed in simrack.json.
    Up {
        /// Project file to read.
        #[arg(long, default_value = "simrack.json")]
        file: PathBuf,
    },

    /// Boot the newest installed runtime's default device.
    Run {
        /// Platform to run.
        #[arg(value_parser = ["ios", "android"])]
        platform: String,

        /// Use the newest installed runtime.
        #[arg(long)]
        latest: bool,
    },

    /// Check the local simulator toolchain.
    Doctor,

    /// Boot a device.
    Boot {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Wait until the device reports Booted.
        #[arg(long)]
        wait: bool,

        /// Boot without restoring a snapshot.
        #[arg(long)]
        cold: bool,

        /// Boot without a window (Android only).
        #[arg(long)]
        headless: bool,
    },

    /// Shut down a device.
    Shutdown {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,
    },

    /// Restart a device.
    Restart {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Restart without restoring a snapshot.
        #[arg(long)]
        cold: bool,

        /// Restart without a window (Android only).
        #[arg(long)]
        headless: bool,
    },

    /// Erase a device's data.
    Wipe {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Skip the confirmation prompt.
        #[arg(long)]
        yes: bool,
    },

    /// Delete a device.
    Delete {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Skip the confirmation prompt.
        #[arg(long)]
        yes: bool,
    },

    /// Start or stop screen recording.
    Record {
        #[command(subcommand)]
        command: RecordCommand,
    },

    /// Take a screenshot of a booted device.
    Screenshot {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Output path (defaults to ~/Pictures/SimRack/...).
        #[arg(short, long)]
        out: Option<PathBuf>,

        /// Copy the screenshot to the clipboard.
        #[arg(long)]
        clipboard: bool,
    },

    /// Rotate a booted device.
    Rotate {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Rotation direction.
        #[arg(value_parser = ["left", "right"], default_value = "right")]
        direction: String,
    },

    /// Set or clear a device's simulated location.
    Location {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        #[command(subcommand)]
        command: LocationCommand,
    },

    /// Open an interactive shell (Android; iOS has no shell).
    Shell {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,
    },

    /// Open a URL on a device.
    OpenUrl {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// URL with an explicit scheme, e.g. https://example.com.
        url: String,
    },

    /// Send a push notification payload (iOS).
    Push {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Target app bundle id.
        bundle_id: String,

        /// Path to the JSON payload file.
        payload: PathBuf,
    },

    /// List or install Android SDK packages and iOS runtimes.
    Sdk {
        #[command(subcommand)]
        command: SdkCommand,
    },

    /// Open an Expo project on a booted device.
    Expo {
        #[command(subcommand)]
        command: ExpoCommand,
    },

    /// React Native developer helpers (Android).
    Rn {
        #[command(subcommand)]
        command: RnCommand,
    },

    /// Run a Flutter project on a booted device.
    Flutter {
        #[command(subcommand)]
        command: FlutterCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum FlutterCommand {
    /// Run the project with `flutter run -d <device>`.
    Run {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Flutter project directory (defaults to the current directory).
        #[arg(long)]
        project: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ExpoCommand {
    /// Open the local Expo dev server on a device.
    Open {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum RnCommand {
    /// Open the React Native dev menu.
    DevMenu {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,
    },

    /// Reload the React Native JavaScript bundle.
    Reload {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum SdkCommand {
    /// List Android system images.
    List,

    /// Install an Android SDK package, e.g. system-images;android-36;google_apis;arm64-v8a.
    Install { package: String },

    /// Download the latest iOS simulator runtime with Xcode.
    InstallIos {
        /// Platform to download: iOS, watchOS, tvOS, or visionOS.
        #[arg(default_value = "iOS")]
        platform: String,

        /// OS version to download, e.g. 26.2. Defaults to the latest.
        #[arg(long)]
        version: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum LocationCommand {
    /// Set the simulated latitude and longitude.
    Set {
        /// Latitude, -90..90.
        #[arg(allow_hyphen_values = true)]
        latitude: String,

        /// Longitude, -180..180.
        #[arg(allow_hyphen_values = true)]
        longitude: String,
    },

    /// Clear the simulated location (iOS).
    Clear,
}

#[derive(Debug, Subcommand)]
pub enum RecordCommand {
    /// Start recording a booted device.
    Start {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,

        /// Output path (defaults to ~/Pictures/SimRack/...).
        #[arg(short, long)]
        out: Option<PathBuf>,
    },

    /// Stop recording and finalize the file.
    Stop {
        /// Device id, UDID/AVD name, exact name, or unique prefix.
        device: String,
    },
}
