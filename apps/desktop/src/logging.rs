//! File logging under `~/Library/Logs/SimRack/`, rotated daily.

use std::fs;
use std::path::Path;

use tracing_appender::rolling::RollingFileAppender;

pub fn init(log_dir: &Path) -> bool {
    if fs::create_dir_all(log_dir).is_err() {
        return false;
    }

    let appender = RollingFileAppender::new(
        tracing_appender::rolling::Rotation::DAILY,
        log_dir,
        "simrack.log",
    );

    tracing_subscriber::fmt()
        .with_writer(appender)
        .with_ansi(false)
        .with_target(false)
        .try_init()
        .is_ok()
}

/// Log panics to the rolling file log before the default hook prints them.
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "application panicked");
        default_hook(info);
    }));
}
