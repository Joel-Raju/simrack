//! Screen-recording state machine and naming.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::SimError;
use crate::screenshot::sanitize_name;
use time::OffsetDateTime;

/// A recording owned by a provider. `serial`/`remote` are Android-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    pub pid: u32,
    pub out: PathBuf,
    pub serial: Option<String>,
    pub remote: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordState {
    Idle,
    Recording,
    Finalizing,
}

pub struct RecordMachine {
    state: RecordState,
}

impl Default for RecordMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordMachine {
    pub fn new() -> Self {
        Self {
            state: RecordState::Idle,
        }
    }

    pub fn state(&self) -> RecordState {
        self.state
    }

    pub fn start(&mut self) -> Result<(), SimError> {
        if self.state != RecordState::Idle {
            return Err(SimError::State(
                "a recording is already in progress".to_string(),
            ));
        }
        self.state = RecordState::Recording;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), SimError> {
        if self.state != RecordState::Recording {
            return Err(SimError::State("no recording is in progress".to_string()));
        }
        self.state = RecordState::Finalizing;
        Ok(())
    }

    pub fn finish(&mut self) {
        self.state = RecordState::Idle;
    }

    /// App quit always finalizes an active recording.
    pub fn quit(&mut self) -> Result<bool, SimError> {
        match self.state {
            RecordState::Recording => {
                self.state = RecordState::Finalizing;
                Ok(true)
            }
            RecordState::Finalizing => Ok(true),
            RecordState::Idle => Ok(false),
        }
    }
}

pub fn format_elapsed(elapsed: Duration) -> String {
    let total = elapsed.as_secs();
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn output_path(directory: &Path, device_name: &str, timestamp: OffsetDateTime) -> PathBuf {
    directory.join(format!(
        "{}-{}.mp4",
        sanitize_name(device_name),
        crate::screenshot::format_timestamp(timestamp)
    ))
}

pub fn default_directory(home: &Path) -> PathBuf {
    home.join("Pictures/SimRack")
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn recording_state_machine_lifecycle() {
        let mut machine = RecordMachine::new();
        assert_eq!(machine.state(), RecordState::Idle);
        assert!(matches!(machine.stop(), Err(SimError::State(_))));

        machine.start().unwrap();
        assert_eq!(machine.state(), RecordState::Recording);
        assert!(matches!(machine.start(), Err(SimError::State(_))));

        machine.stop().unwrap();
        assert_eq!(machine.state(), RecordState::Finalizing);
        machine.finish();
        assert_eq!(machine.state(), RecordState::Idle);
    }

    #[test]
    fn recording_quit_finalizes() {
        let mut machine = RecordMachine::new();
        assert!(!machine.quit().unwrap());

        machine.start().unwrap();
        assert!(machine.quit().unwrap());
        assert_eq!(machine.state(), RecordState::Finalizing);
        assert!(machine.quit().unwrap());
    }

    #[test]
    fn recording_timer_formatting() {
        assert_eq!(format_elapsed(Duration::from_secs(0)), "00:00");
        assert_eq!(format_elapsed(Duration::from_secs(5)), "00:05");
        assert_eq!(format_elapsed(Duration::from_secs(59)), "00:59");
        assert_eq!(format_elapsed(Duration::from_secs(60)), "01:00");
        assert_eq!(format_elapsed(Duration::from_secs(3661)), "1:01:01");
    }

    #[test]
    fn recording_output_name() {
        assert_eq!(
            output_path(
                &default_directory(Path::new("/Users/example")),
                "iPhone 17 Pro",
                datetime!(2026-12-07 18:04:05 UTC)
            ),
            PathBuf::from("/Users/example/Pictures/SimRack/iPhone-17-Pro-20261207-180405.mp4")
        );
    }
}
