//! SDK and runtime download manager with an explicit license flow.

mod disk;
mod download;
mod progress;

pub use disk::{disk_precheck, parse_df_available, DISK_MARGIN_BYTES};
pub use download::{
    install_command, Download, DownloadEvent, DownloadKind, DownloadManager, DownloadState,
    IosRuntimeDownload, LicenseChoice,
};
pub use progress::{parse_sdkmanager_line, parse_xcodebuild_line, ProgressUpdate};
