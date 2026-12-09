//! Errors surfaced by the SimRack crates.

use crate::domain::Capability;

/// Errors surfaced by the SimRack crates.
#[derive(Debug, thiserror::Error)]
pub enum SimError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("the command timed out")]
    Timeout,

    #[error("the command exited with status {code}: {stderr}")]
    NonZeroExit { code: i32, stderr: String },

    #[error("the command was cancelled")]
    Cancelled,

    #[error("program not found: {0}")]
    NotFound(String),

    #[error("failed to parse: {0}")]
    Parse(String),

    #[error("unsupported capability: {0}")]
    Unsupported(Capability),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("invalid device state: {0}")]
    State(String),

    #[error("tool missing: {tool}")]
    ToolMissing { tool: String, fix: String },

    #[error("permission required: {0}")]
    Permission(String),
}

impl SimError {
    /// A short message suitable for a toast or CLI error line.
    pub fn user_message(&self) -> String {
        self.to_string()
    }

    /// A concrete next step, when there is one.
    pub fn fix_hint(&self) -> Option<String> {
        match self {
            Self::NotFound(program) => Some(format!(
                "Install `{program}` or set its path in Settings."
            )),
            Self::ToolMissing { fix, .. } => Some(fix.clone()),
            Self::Permission(_) => Some(
                "Open System Settings > Privacy & Security > Accessibility, enable SimRack, then retry."
                    .to_string(),
            ),
            Self::Unsupported(capability) => match capability {
                Capability::OpenShell => Some(
                    "iOS simulators have no interactive shell; use a one-shot `simctl spawn` command instead."
                        .to_string(),
                ),
                _ => Some(format!(
                    "{capability} is not available on this device or platform."
                )),
            },
            Self::InvalidInput(_) => Some("Check the value and try again.".to_string()),
            Self::State(_) => Some("Boot or stop the device, then retry.".to_string()),
            Self::Parse(_) => Some("Check the device id or value format.".to_string()),
            Self::Timeout => Some(
                "Check that the device or tool is responsive, then retry; increase the timeout if needed."
                    .to_string(),
            ),
            Self::NonZeroExit { .. } => {
                Some("Check the command output for details.".to_string())
            }
            Self::Io(_) => {
                Some("Check that the file or device is accessible, then retry.".to_string())
            }
            Self::Cancelled => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_has_a_user_message() {
        let errors = [
            SimError::Timeout,
            SimError::Cancelled,
            SimError::NotFound("xcrun".to_string()),
            SimError::NonZeroExit {
                code: 1,
                stderr: "bad input".to_string(),
            },
            SimError::Parse("bad id".to_string()),
            SimError::Unsupported(Capability::Boot),
            SimError::InvalidInput("negative latitude".to_string()),
            SimError::State("already booted".to_string()),
            SimError::ToolMissing {
                tool: "adb".to_string(),
                fix: "Install platform-tools.".to_string(),
            },
            SimError::Permission("Accessibility".to_string()),
        ];

        for error in errors {
            assert!(!error.user_message().is_empty());
        }
    }

    #[test]
    fn error_copy_every_variant_has_a_message_and_tool_fix() {
        let errors = [
            SimError::Io(std::io::Error::other("disk full")),
            SimError::Timeout,
            SimError::Cancelled,
            SimError::NotFound("xcrun".to_string()),
            SimError::NonZeroExit {
                code: 1,
                stderr: "bad input".to_string(),
            },
            SimError::Parse("bad id".to_string()),
            SimError::Unsupported(Capability::Boot),
            SimError::InvalidInput("negative latitude".to_string()),
            SimError::State("already booted".to_string()),
            SimError::ToolMissing {
                tool: "adb".to_string(),
                fix: "Install platform-tools.".to_string(),
            },
            SimError::Permission("Accessibility".to_string()),
        ];

        for error in &errors {
            let message = error.user_message();
            assert!(!message.trim().is_empty(), "{error:?} has an empty message");
            assert!(
                !message.contains('!'),
                "{error:?} contains an exclamation mark: {message}"
            );
            if let SimError::ToolMissing { fix, .. } = error {
                assert_eq!(error.fix_hint().as_deref(), Some(fix.as_str()));
            }
        }
        assert_eq!(
            errors[9].fix_hint().as_deref(),
            Some("Install platform-tools.")
        );
        assert!(SimError::Cancelled.fix_hint().is_none());
    }

    #[test]
    fn actionable_variants_have_fix_hints() {
        let errors = [
            SimError::NotFound("adb".to_string()),
            SimError::Timeout,
            SimError::Parse("bad id".to_string()),
            SimError::Unsupported(Capability::Rotate),
            SimError::InvalidInput("bad value".to_string()),
            SimError::State("already booted".to_string()),
            SimError::ToolMissing {
                tool: "adb".to_string(),
                fix: "Install platform-tools.".to_string(),
            },
            SimError::Permission("Accessibility".to_string()),
        ];

        for error in errors {
            assert!(error.fix_hint().is_some(), "{error:?} needs a fix hint");
        }
    }
}
