//! Shared domain model, provider traits, store, config and environment checks.

/// Errors surfaced by the SimRack crates.
///
/// The process-facing variants live here from M0-06; M1-01 adds the domain
/// variants (`Parse`, `Unsupported`, `InvalidInput`, `State`, `ToolMissing`).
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
            Self::Timeout => Some(
                "Check that the device or tool is responsive, then retry; increase the timeout if needed."
                    .to_string(),
            ),
            Self::NonZeroExit { .. } => {
                Some("Check the command output for details.".to_string())
            }
            Self::Io(_) | Self::Cancelled => None,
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
        ];
        for error in errors {
            assert!(!error.user_message().is_empty());
        }
    }

    #[test]
    fn missing_tool_has_a_fix_hint() {
        let error = SimError::NotFound("adb".to_string());
        assert!(error.fix_hint().is_some_and(|hint| hint.contains("adb")));
    }
}
