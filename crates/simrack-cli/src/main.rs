//! `simrack` command-line interface.

mod selector;

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use clap::{Parser, Subcommand};
use serde::Serialize;
use simrack_core::env::{self, EnvCheck, EnvCommand, EnvInputs, EnvOutput, EnvRunner};
use simrack_core::location::Location;
use simrack_core::openurl;
use simrack_core::record::{self, Recording};
use simrack_core::rotate::{Rotation, FOCUS_WARNING};
use simrack_core::screenshot;
use simrack_core::{
    BootOptions, Command, Device, DeviceId, DeviceProvider, DeviceState, Dispatcher, Event,
    Platform, SimError, Store,
};
use simrack_proc::{RealRunner, ToolCommand, ToolRunner};
use simrack_sdk::{Download, DownloadEvent, DownloadManager, DownloadState, LicenseChoice};
use tokio::sync::Notify;
use tokio::time::sleep;

#[derive(Debug, Parser)]
#[command(
    name = "simrack",
    version,
    about = "Create and control iOS Simulators and Android emulators"
)]
struct Cli {
    /// Print machine-readable JSON.
    #[arg(long, global = true)]
    json: bool,

    /// Suppress human-readable success output.
    #[arg(long, global = true)]
    quiet: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// List simulators and emulators.
    List,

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

    /// List or install Android SDK packages.
    Sdk {
        #[command(subcommand)]
        command: SdkCommand,
    },
}

#[derive(Debug, Subcommand)]
enum SdkCommand {
    /// List Android system images.
    List,

    /// Install an Android SDK package, e.g. system-images;android-36;google_apis;arm64-v8a.
    Install { package: String },
}

#[derive(Debug, Subcommand)]
enum LocationCommand {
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
enum RecordCommand {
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

struct Providers {
    ios: Arc<dyn DeviceProvider>,
    android: Arc<dyn DeviceProvider>,
}

impl Providers {
    fn from_env() -> Result<Self, SimError> {
        if std::env::var("SIMRACK_FAKE").as_deref() == Ok("1") {
            let (ios, android) = simrack_fixtures::FakeProvider::load()?;
            return Ok(Self {
                ios: Arc::new(ios),
                android: Arc::new(android),
            });
        }

        Ok(Self {
            ios: Arc::new(simrack_ios::IosProvider::new(Arc::new(RealRunner))),
            android: Arc::new(simrack_android::AndroidProvider::from_env(Arc::new(
                RealRunner,
            ))),
        })
    }

    fn for_id(&self, id: &DeviceId) -> &Arc<dyn DeviceProvider> {
        match id.platform() {
            Platform::Ios => &self.ios,
            Platform::Android => &self.android,
        }
    }

    /// List both platforms. One failing platform does not hide the other; the
    /// first error is returned only when neither platform produced devices.
    async fn list(&self) -> Result<Vec<Device>, SimError> {
        let mut devices = Vec::new();
        let mut first_error = None;

        for provider in [&self.ios, &self.android] {
            match provider.list().await {
                Ok(mut listed) => devices.append(&mut listed),
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }

        if devices.is_empty() {
            if let Some(error) = first_error {
                return Err(error);
            }
        }
        Ok(devices)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            print_failure(&failure);
            ExitCode::from(failure.code)
        }
    }
}

async fn run(cli: Cli) -> Result<(), Failure> {
    if matches!(&cli.command, Commands::Doctor) {
        return run_doctor(&cli).await;
    }
    if let Commands::Sdk { command } = &cli.command {
        return run_sdk(&cli, command).await;
    }

    let providers = Providers::from_env().map_err(Failure::from_sim)?;
    let listed = providers.list().await.map_err(Failure::from_sim)?;
    let snapshot = Store::new(listed).snapshot();
    let devices = snapshot.as_slice();

    match &cli.command {
        Commands::List => print_list(devices, cli.json, cli.quiet),

        Commands::Doctor => run_doctor(&cli).await,

        Commands::Boot {
            device,
            wait,
            cold,
            headless,
        } => {
            let id = resolve(devices, device)?;
            let options = BootOptions {
                cold: *cold,
                headless: *headless,
            };
            dispatch(
                &providers,
                Command::Boot {
                    id: id.clone(),
                    options,
                },
            )
            .await?;

            if *wait {
                wait_until_booted(&providers, &id).await?;
            }
            print_success(&cli, "boot", "Booted", &id)
        }

        Commands::Shutdown { device } => {
            let id = resolve(devices, device)?;
            dispatch(&providers, Command::Shutdown { id: id.clone() }).await?;
            print_success(&cli, "shutdown", "Shut down", &id)
        }

        Commands::Restart {
            device,
            cold,
            headless,
        } => {
            let id = resolve(devices, device)?;
            let options = BootOptions {
                cold: *cold,
                headless: *headless,
            };
            dispatch(
                &providers,
                Command::Restart {
                    id: id.clone(),
                    options,
                },
            )
            .await?;
            print_success(&cli, "restart", "Restarted", &id)
        }

        Commands::Wipe { device, yes } => {
            let id = resolve(devices, device)?;
            let target = find_device(devices, &id)?;
            confirm(*yes, "wipe", target)?;
            dispatch(&providers, Command::Wipe { id: id.clone() }).await?;
            print_success(&cli, "wipe", "Wiped", &id)
        }

        Commands::Delete { device, yes } => {
            let id = resolve(devices, device)?;
            let target = find_device(devices, &id)?;
            confirm(*yes, "delete", target)?;
            dispatch(&providers, Command::Delete { id: id.clone() }).await?;
            print_success(&cli, "delete", "Deleted", &id)
        }

        Commands::Record { command } => match command {
            RecordCommand::Start { device, out } => {
                let id = resolve(devices, device)?;
                let target = find_device(devices, &id)?;
                let path = match out {
                    Some(path) => path.clone(),
                    None => record::output_path(
                        &screenshot_directory()?,
                        &target.name,
                        screenshot::now(),
                    ),
                };
                create_parent(&path)?;
                let recording = providers
                    .for_id(&id)
                    .start_recording(&id, &path)
                    .await
                    .map_err(Failure::from_sim)?;
                let state = recording_state_path(&id)?;
                write_recording_state(&state, &recording)?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string(&StartRecordingJson {
                            ok: true,
                            id: id.to_string(),
                            path: path.display().to_string(),
                            pid_file: state.display().to_string(),
                        })
                        .map_err(|error| Failure::error(format!(
                            "could not encode JSON: {error}"
                        )))?
                    );
                } else if !cli.quiet {
                    println!("{}", path.display());
                    println!("{}", state.display());
                }
                Ok(())
            }
            RecordCommand::Stop { device } => {
                let id = resolve(devices, device)?;
                let state = recording_state_path(&id)?;
                let recording = read_recording_state(&state)?;
                providers
                    .for_id(&id)
                    .stop_recording(&id, &recording)
                    .await
                    .map_err(Failure::from_sim)?;
                std::fs::remove_file(&state).ok();
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string(&ScreenshotJson {
                            ok: true,
                            id: id.to_string(),
                            path: recording.out.display().to_string(),
                        })
                        .map_err(|error| Failure::error(format!(
                            "could not encode JSON: {error}"
                        )))?
                    );
                } else if !cli.quiet {
                    println!("{}", recording.out.display());
                }
                Ok(())
            }
        },

        Commands::Screenshot {
            device,
            out,
            clipboard,
        } => {
            let id = resolve(devices, device)?;
            let target = find_device(devices, &id)?;
            let path = match out {
                Some(path) => path.clone(),
                None => screenshot::output_path(
                    &screenshot_directory()?,
                    &target.name,
                    screenshot::now(),
                ),
            };
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|error| {
                        Failure::error(format!("could not create screenshot directory: {error}"))
                    })?;
                }
            }

            dispatch(
                &providers,
                Command::Screenshot {
                    id: id.clone(),
                    out: path.clone(),
                },
            )
            .await?;

            if *clipboard {
                copy_image(&path)?;
            }

            if cli.json {
                let row = ScreenshotJson {
                    ok: true,
                    id: id.to_string(),
                    path: path.display().to_string(),
                };
                println!(
                    "{}",
                    serde_json::to_string(&row).map_err(|error| Failure::error(format!(
                        "could not encode JSON: {error}"
                    )))?
                );
            } else if !cli.quiet {
                println!("{}", path.display());
            }
            Ok(())
        }

        Commands::Rotate { device, direction } => {
            let id = resolve(devices, device)?;
            let target = find_device(devices, &id)?;
            let rotation = Rotation::parse(direction)
                .ok_or_else(|| Failure::error(format!("invalid direction: {direction}")))?;

            if id.platform() == Platform::Ios && !cli.quiet {
                eprintln!("{FOCUS_WARNING}");
            }

            providers
                .for_id(&id)
                .rotate(target, rotation)
                .await
                .map_err(Failure::from_sim)?;

            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string(&RotateJson {
                        ok: true,
                        id: id.to_string(),
                        direction: rotation.to_string(),
                    })
                    .map_err(|error| Failure::error(format!("could not encode JSON: {error}")))?
                );
            } else if !cli.quiet {
                println!("Rotated {} {}", target.name, rotation);
            }
            Ok(())
        }

        Commands::Location { device, command } => {
            let id = resolve(devices, device)?;
            let target = find_device(devices, &id)?;
            match command {
                LocationCommand::Set {
                    latitude,
                    longitude,
                } => {
                    let lat = latitude
                        .parse::<f64>()
                        .map_err(|_| Failure::error(format!("invalid latitude: {latitude}")))?;
                    let lon = longitude
                        .parse::<f64>()
                        .map_err(|_| Failure::error(format!("invalid longitude: {longitude}")))?;
                    let location = Location::new(lat, lon).map_err(Failure::from_sim)?;

                    providers
                        .for_id(&id)
                        .set_location(&id, location)
                        .await
                        .map_err(Failure::from_sim)?;

                    if cli.json {
                        println!(
                            "{}",
                            serde_json::to_string(&LocationJson {
                                ok: true,
                                id: id.to_string(),
                                latitude: location.latitude,
                                longitude: location.longitude,
                                cleared: false,
                            })
                            .map_err(|error| Failure::error(
                                format!("could not encode JSON: {error}")
                            ))?
                        );
                    } else if !cli.quiet {
                        println!("Set {} to {}", target.name, location);
                    }
                    Ok(())
                }
                LocationCommand::Clear => {
                    providers
                        .for_id(&id)
                        .clear_location(&id)
                        .await
                        .map_err(Failure::from_sim)?;

                    if cli.json {
                        println!(
                            "{}",
                            serde_json::to_string(&LocationJson {
                                ok: true,
                                id: id.to_string(),
                                latitude: 0.0,
                                longitude: 0.0,
                                cleared: true,
                            })
                            .map_err(|error| Failure::error(
                                format!("could not encode JSON: {error}")
                            ))?
                        );
                    } else if !cli.quiet {
                        println!("Cleared the location for {}", target.name);
                    }
                    Ok(())
                }
            }
        }

        Commands::Shell { device } => {
            let id = resolve(devices, device)?;
            let command = providers
                .for_id(&id)
                .shell_command(&id)
                .await
                .map_err(Failure::from_sim)?;

            let mut tool = ToolCommand::new(command.program);
            for arg in command.args {
                tool = tool.arg(arg);
            }
            RealRunner.exec(tool).map_err(Failure::from_sim)?;
            Ok(())
        }

        Commands::OpenUrl { device, url } => {
            let id = resolve(devices, device)?;
            let target = find_device(devices, &id)?;
            let url = openurl::validate_url(url).map_err(Failure::from_sim)?;

            providers
                .for_id(&id)
                .open_url(&id, &url)
                .await
                .map_err(Failure::from_sim)?;

            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string(&OpenUrlJson {
                        ok: true,
                        id: id.to_string(),
                        url: url.clone(),
                    })
                    .map_err(|error| Failure::error(format!("could not encode JSON: {error}")))?
                );
            } else if !cli.quiet {
                println!("Opened {} on {}", url, target.name);
            }
            Ok(())
        }

        Commands::Push {
            device,
            bundle_id,
            payload,
        } => {
            let id = resolve(devices, device)?;
            let target = find_device(devices, &id)?;
            let text = std::fs::read_to_string(payload).map_err(|error| {
                Failure::error(format!(
                    "could not read payload {}: {error}",
                    payload.display()
                ))
            })?;
            serde_json::from_str::<serde_json::Value>(&text)
                .map_err(|error| Failure::error(format!("payload is not valid JSON: {error}")))?;

            providers
                .for_id(&id)
                .push(&id, bundle_id, &text)
                .await
                .map_err(Failure::from_sim)?;

            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string(&PushJson {
                        ok: true,
                        id: id.to_string(),
                        bundle_id: bundle_id.clone(),
                    })
                    .map_err(|error| Failure::error(format!("could not encode JSON: {error}")))?
                );
            } else if !cli.quiet {
                println!("Sent a push to {} on {}", bundle_id, target.name);
            }
            Ok(())
        }

        Commands::Sdk { .. } => Ok(()),
    }
}

async fn run_sdk(cli: &Cli, command: &SdkCommand) -> Result<(), Failure> {
    let manager = DownloadManager::from_env(Arc::new(RealRunner));
    match command {
        SdkCommand::List => {
            let images = manager.android_images().await.map_err(Failure::from_sim)?;
            if cli.json {
                let rows: Vec<serde_json::Value> = images
                    .iter()
                    .map(|image| {
                        serde_json::json!({
                            "package": image.package,
                            "api": image.api,
                            "variant": image.variant,
                            "abi": image.abi,
                            "version": image.version,
                            "installed": image.installed,
                            "latest": image.latest,
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string(&rows).map_err(|error| Failure::error(format!(
                        "could not encode JSON: {error}"
                    )))?
                );
            } else if !cli.quiet {
                println!(
                    "{:<62} {:>4} {:<22} {:<12} {:<10} LATEST",
                    "PACKAGE", "API", "VARIANT", "ABI", "STATE"
                );
                for image in images {
                    let state = if image.installed { "installed" } else { "" };
                    let latest = if image.latest { "latest" } else { "" };
                    println!(
                        "{:<62} {:>4} {:<22} {:<12} {:<10} {}",
                        image.package, image.api, image.variant, image.abi, state, latest
                    );
                }
            }
            Ok(())
        }
        SdkCommand::Install { package } => {
            let cancel = Arc::new(Notify::new());
            let cancel_task = {
                let cancel = cancel.clone();
                tokio::spawn(async move {
                    if tokio::signal::ctrl_c().await.is_ok() {
                        cancel.notify_one();
                    }
                })
            };
            let result =
                install_android_package(&manager, package, cli.quiet, cancel.clone()).await;
            cancel_task.abort();
            result
        }
    }
}

async fn install_android_package(
    manager: &DownloadManager,
    package: &str,
    quiet: bool,
    cancel: Arc<Notify>,
) -> Result<(), Failure> {
    let license_text: Arc<std::sync::Mutex<Option<String>>> = Arc::new(std::sync::Mutex::new(None));
    let slot = license_text.clone();
    let download = manager
        .install_android(
            package,
            LicenseChoice::Decline,
            None,
            cancel.clone(),
            move |event| match event {
                DownloadEvent::Update(download) => print_download(&download, quiet),
                DownloadEvent::LicenseRequired { text } => {
                    if let Ok(mut slot) = slot.lock() {
                        *slot = Some(text);
                    }
                }
            },
        )
        .await
        .map_err(Failure::from_sim)?;

    if download.state == DownloadState::AwaitingLicense {
        let text = license_text
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .unwrap_or_else(|| {
                "A license must be accepted before installing this package.".to_string()
            });
        eprintln!("\n{text}");
        if !confirm_license()? {
            return Err(Failure::error(
                "license not accepted; nothing was installed".to_string(),
            ));
        }
        let download = manager
            .install_android(package, LicenseChoice::Accept, None, cancel, |event| {
                if let DownloadEvent::Update(download) = event {
                    print_download(&download, quiet);
                }
            })
            .await
            .map_err(Failure::from_sim)?;
        finish_download(&download, package, quiet)
    } else {
        finish_download(&download, package, quiet)
    }
}

fn finish_download(download: &Download, package: &str, quiet: bool) -> Result<(), Failure> {
    match download.state {
        DownloadState::Completed => {
            if !quiet {
                eprintln!("\nInstalled {package}");
            }
            Ok(())
        }
        DownloadState::Cancelled => {
            if !quiet {
                eprintln!("\nCancelled {package}");
            }
            Ok(())
        }
        DownloadState::Failed => Err(Failure::error(format!("install failed for {package}"))),
        _ => Err(Failure::error(format!(
            "install did not complete for {package} ({})",
            download.state
        ))),
    }
}

fn print_download(download: &Download, quiet: bool) {
    if quiet {
        return;
    }
    let percent = download
        .progress
        .map(|progress| format!("{:>3.0}%", progress * 100.0))
        .unwrap_or_else(|| "  - ".to_string());
    eprint!(
        "\r{}\t{}\t{:>10}\x1b[K",
        percent,
        download.state,
        human_bytes(download.bytes)
    );
    let _ = std::io::stderr().flush();
}

fn human_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else {
        format!("{bytes:.0} B")
    }
}

fn confirm_license() -> Result<bool, Failure> {
    eprint!("Accept the license? [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|error| Failure::error(format!("could not read the license answer: {error}")))?;
    let answer = answer.trim().to_ascii_lowercase();
    Ok(answer == "y" || answer == "yes")
}

fn create_parent(path: &Path) -> Result<(), Failure> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| {
                Failure::error(format!("could not create output directory: {error}"))
            })?;
        }
    }
    Ok(())
}

fn recording_state_path(id: &DeviceId) -> Result<PathBuf, Failure> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Failure::error("HOME is not set".to_string()))?;
    let directory = home.join("Library/Application Support/SimRack/recordings");
    std::fs::create_dir_all(&directory).map_err(|error| {
        Failure::error(format!("could not create recording state dir: {error}"))
    })?;
    Ok(directory.join(format!(
        "{}-{}.state",
        id.platform().id_prefix(),
        screenshot::sanitize_name(id.value())
    )))
}

fn write_recording_state(path: &Path, recording: &Recording) -> Result<(), Failure> {
    let text = format!(
        "pid={}\nout={}\nserial={}\nremote={}\n",
        recording.pid,
        recording.out.display(),
        recording.serial.as_deref().unwrap_or(""),
        recording.remote.as_deref().unwrap_or("")
    );
    std::fs::write(path, text)
        .map_err(|error| Failure::error(format!("could not write recording state: {error}")))
}

fn read_recording_state(path: &Path) -> Result<Recording, Failure> {
    let text = std::fs::read_to_string(path).map_err(|_| {
        Failure::error(format!(
            "no recording in progress (missing {})",
            path.display()
        ))
    })?;
    let mut pid = None;
    let mut out = None;
    let mut serial = None;
    let mut remote = None;
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            match key {
                "pid" => pid = value.parse::<u32>().ok(),
                "out" => out = Some(PathBuf::from(value)),
                "serial" if !value.is_empty() => serial = Some(value.to_string()),
                "remote" if !value.is_empty() => remote = Some(value.to_string()),
                _ => {}
            }
        }
    }
    Ok(Recording {
        pid: pid.ok_or_else(|| Failure::error("recording state has no pid".to_string()))?,
        out: out.ok_or_else(|| Failure::error("recording state has no output path".to_string()))?,
        serial,
        remote,
    })
}

fn screenshot_directory() -> Result<PathBuf, Failure> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Failure::error("HOME is not set".to_string()))?;
    Ok(screenshot::default_directory(&home))
}

fn copy_image(path: &Path) -> Result<(), Failure> {
    let image = image::open(path)
        .map_err(|error| Failure::error(format!("could not open the screenshot: {error}")))?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let data = arboard::ImageData {
        width: width as usize,
        height: height as usize,
        bytes: std::borrow::Cow::Owned(image.into_raw()),
    };
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| Failure::error(format!("could not open the clipboard: {error}")))?;
    clipboard
        .set_image(data)
        .map_err(|error| Failure::error(format!("could not copy the screenshot: {error}")))?;
    Ok(())
}

struct RealEnvRunner;

#[async_trait]
impl EnvRunner for RealEnvRunner {
    async fn run(&self, command: EnvCommand) -> Option<EnvOutput> {
        let mut tool = ToolCommand::new(command.program);
        tool = tool.args(command.args);
        match RealRunner.run(tool).await {
            Ok(output) => Some(EnvOutput {
                success: output.success(),
                stdout: output.stdout_lossy(),
                stderr: output.stderr_lossy(),
            }),
            Err(_) => None,
        }
    }
}

async fn run_doctor(cli: &Cli) -> Result<(), Failure> {
    let checks = if std::env::var("SIMRACK_FAKE").as_deref() == Ok("1") {
        simrack_fixtures::environment_checks()
    } else {
        env::check(&RealEnvRunner, &EnvInputs::from_env()).await
    };

    print_checks(&checks, cli.json)?;
    if env::all_required_ready(&checks) {
        Ok(())
    } else {
        Err(Failure::silent(3))
    }
}

#[derive(Serialize)]
struct CheckJson<'a> {
    id: &'a str,
    title: &'a str,
    status: &'static str,
    detail: &'a str,
    fix: Option<&'a str>,
}

fn print_checks(checks: &[EnvCheck], json: bool) -> Result<(), Failure> {
    if json {
        let rows: Vec<CheckJson<'_>> = checks
            .iter()
            .map(|check| CheckJson {
                id: &check.id,
                title: &check.title,
                status: check.status.as_str(),
                detail: &check.detail,
                fix: check.fix.as_deref(),
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string(&rows)
                .map_err(|error| Failure::error(format!("could not encode JSON: {error}")))?
        );
        return Ok(());
    }

    println!("{:<8} {:<22} {:<50} FIX", "STATUS", "CHECK", "DETAIL");
    for check in checks {
        println!(
            "{:<8} {:<22} {:<50} {}",
            check.status,
            check.title,
            check.detail,
            check.fix.as_deref().unwrap_or("")
        );
    }
    Ok(())
}

fn resolve(devices: &[Device], selector: &str) -> Result<DeviceId, Failure> {
    selector::select(devices, selector).map_err(|error| match error {
        selector::SelectError::NotFound(selector) => Failure {
            code: 1,
            message: format!("no device matches {selector:?}"),
            hint: Some("Run `simrack list` to see available devices.".to_string()),
            candidates: Vec::new(),
        },
        selector::SelectError::Ambiguous {
            selector,
            candidates,
        } => Failure {
            code: 2,
            message: format!("{selector:?} matches more than one device"),
            hint: Some("Use a full id, UDID/AVD name, or a longer prefix.".to_string()),
            candidates,
        },
    })
}

fn find_device<'a>(devices: &'a [Device], id: &DeviceId) -> Result<&'a Device, Failure> {
    devices
        .iter()
        .find(|device| &device.id == id)
        .ok_or_else(|| Failure::error(format!("device disappeared: {id}")))
}

async fn dispatch(providers: &Providers, command: Command) -> Result<(), Failure> {
    let dispatcher = Dispatcher::new(providers.ios.clone(), providers.android.clone());
    let events = dispatcher.dispatch(command).await;

    match events.into_iter().last() {
        Some(Event::Succeeded { .. }) => Ok(()),
        Some(Event::Failed { error, .. }) => Err(Failure::from_sim(error)),
        _ => Err(Failure::error(
            "the provider returned no command result".to_string(),
        )),
    }
}

async fn wait_until_booted(providers: &Providers, id: &DeviceId) -> Result<(), Failure> {
    let deadline = Instant::now() + Duration::from_secs(120);

    loop {
        let devices = providers.list().await.map_err(Failure::from_sim)?;
        if devices
            .iter()
            .any(|device| &device.id == id && device.state == DeviceState::Booted)
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Failure::from_sim(SimError::Timeout));
        }
        sleep(Duration::from_millis(500)).await;
    }
}

fn confirm(yes: bool, action: &str, device: &Device) -> Result<(), Failure> {
    if yes {
        return Ok(());
    }

    if !std::io::stdin().is_terminal() {
        return Err(Failure {
            code: 2,
            message: format!("refusing to {action} {} without --yes", device.name),
            hint: Some(format!("Re-run with `--yes` to {action} {}.", device.id)),
            candidates: Vec::new(),
        });
    }

    eprint!("{action} {}? This cannot be undone. [y/N] ", device.name);
    let _ = std::io::stderr().flush();

    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|error| Failure::error(format!("could not read confirmation: {error}")))?;

    if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        Ok(())
    } else {
        Err(Failure::new(1, format!("{action} cancelled")))
    }
}

#[derive(Serialize)]
struct DeviceJson<'a> {
    id: String,
    platform: &'static str,
    name: &'a str,
    os_version: &'a str,
    state: &'static str,
    pinned: bool,
    disk_bytes: Option<u64>,
}

#[derive(Serialize)]
struct ScreenshotJson {
    ok: bool,
    id: String,
    path: String,
}

#[derive(Serialize)]
struct RotateJson {
    ok: bool,
    id: String,
    direction: String,
}

#[derive(Serialize)]
struct LocationJson {
    ok: bool,
    id: String,
    latitude: f64,
    longitude: f64,
    cleared: bool,
}

#[derive(Serialize)]
struct OpenUrlJson {
    ok: bool,
    id: String,
    url: String,
}

#[derive(Serialize)]
struct PushJson {
    ok: bool,
    id: String,
    bundle_id: String,
}

#[derive(Serialize)]
struct StartRecordingJson {
    ok: bool,
    id: String,
    path: String,
    pid_file: String,
}

#[derive(Serialize)]
struct SuccessJson<'a> {
    ok: bool,
    id: String,
    action: &'a str,
}

fn print_list(devices: &[Device], json: bool, quiet: bool) -> Result<(), Failure> {
    if json {
        let rows: Vec<DeviceJson<'_>> = devices
            .iter()
            .map(|device| DeviceJson {
                id: device.id.to_string(),
                platform: device.platform.id_prefix(),
                name: &device.name,
                os_version: &device.os_version,
                state: json_state(device.state),
                pinned: device.pinned,
                disk_bytes: device.disk_bytes,
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string(&rows)
                .map_err(|error| Failure::error(format!("could not encode JSON: {error}")))?
        );
        return Ok(());
    }

    if quiet {
        for device in devices {
            println!("{}", device.id);
        }
        return Ok(());
    }

    println!(
        "{:<7} {:<13} {:<24} {:<26} ID",
        "PLATFORM", "STATE", "NAME", "VERSION"
    );
    for device in devices {
        println!(
            "{:<7} {:<13} {:<24} {:<26} {}",
            device.platform, device.state, device.name, device.os_version, device.id
        );
    }
    Ok(())
}

fn print_success(cli: &Cli, action: &str, past_tense: &str, id: &DeviceId) -> Result<(), Failure> {
    if cli.json {
        let row = SuccessJson {
            ok: true,
            id: id.to_string(),
            action,
        };
        println!(
            "{}",
            serde_json::to_string(&row)
                .map_err(|error| Failure::error(format!("could not encode JSON: {error}")))?
        );
    } else if !cli.quiet {
        println!("{past_tense} {id}");
    }
    Ok(())
}

fn json_state(state: DeviceState) -> &'static str {
    match state {
        DeviceState::ShutDown => "shutdown",
        DeviceState::Booting => "booting",
        DeviceState::Booted => "booted",
        DeviceState::ShuttingDown => "shutting_down",
        DeviceState::Unknown => "unknown",
    }
}

fn print_failure(failure: &Failure) {
    if !failure.message.is_empty() {
        eprintln!("error: {}", failure.message);
    }
    if let Some(hint) = &failure.hint {
        eprintln!("hint: {hint}");
    }
    for (id, name) in &failure.candidates {
        eprintln!("  {id}  {name}");
    }
}

#[derive(Debug)]
struct Failure {
    code: u8,
    message: String,
    hint: Option<String>,
    candidates: Vec<(DeviceId, String)>,
}

impl Failure {
    fn new(code: u8, message: String) -> Self {
        Self {
            code,
            message,
            hint: None,
            candidates: Vec::new(),
        }
    }

    fn error(message: String) -> Self {
        Self::new(1, message)
    }

    fn silent(code: u8) -> Self {
        Self {
            code,
            message: String::new(),
            hint: None,
            candidates: Vec::new(),
        }
    }

    fn from_sim(error: SimError) -> Self {
        let code = match &error {
            SimError::ToolMissing { .. } | SimError::NotFound(_) => 3,
            SimError::InvalidInput(_) | SimError::Parse(_) => 2,
            _ => 1,
        };
        Self {
            code,
            message: error.user_message(),
            hint: error.fix_hint(),
            candidates: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_core::env::CheckStatus;
    use simrack_core::Capability;

    #[test]
    fn exit_codes_follow_the_documented_contract() {
        assert_eq!(
            Failure::from_sim(SimError::ToolMissing {
                tool: "adb".to_string(),
                fix: "Install platform-tools.".to_string(),
            })
            .code,
            3
        );
        assert_eq!(
            Failure::from_sim(SimError::NotFound("xcrun".to_string())).code,
            3
        );
        assert_eq!(
            Failure::from_sim(SimError::InvalidInput("bad".to_string())).code,
            2
        );
        assert_eq!(
            Failure::from_sim(SimError::Unsupported(Capability::Boot)).code,
            1
        );
    }

    #[test]
    fn json_state_names_are_stable() {
        assert_eq!(json_state(DeviceState::ShutDown), "shutdown");
        assert_eq!(json_state(DeviceState::Booting), "booting");
        assert_eq!(json_state(DeviceState::Booted), "booted");
        assert_eq!(json_state(DeviceState::ShuttingDown), "shutting_down");
        assert_eq!(json_state(DeviceState::Unknown), "unknown");
    }

    #[test]
    fn doctor_readiness_exit_code_is_three_when_a_required_check_fails() {
        let checks = vec![EnvCheck::new(
            "android-sdk",
            "Android SDK",
            CheckStatus::Missing,
            "not found",
            None,
        )];
        assert!(!env::all_required_ready(&checks));
        assert_eq!(Failure::silent(3).code, 3);

        let checks = vec![EnvCheck::new(
            "accessibility",
            "Accessibility access",
            CheckStatus::Optional,
            "unknown",
            None,
        )];
        assert!(env::all_required_ready(&checks));
    }
}
