//! Environment-check view-model: status ordering, counts, copy-command
//! extraction and the row actions the screen renders.

use simrack_core::env::{all_required_ready, CheckStatus, EnvCheck};
use slint::SharedString;

use crate::EnvRow;

#[derive(Debug, Clone, Default)]
pub struct EnvModel {
    checks: Vec<EnvCheck>,
    rows: Vec<EnvRow>,
}

impl EnvModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, checks: Vec<EnvCheck>) {
        let mut checks = checks;
        // Problems first, then optional, then ready. `sort_by_key` is stable,
        // so the doctor order is kept inside each group.
        checks.sort_by_key(|check| status_rank(check.status));
        self.rows = checks.iter().map(row).collect();
        self.checks = checks;
    }

    pub fn rows(&self) -> &[EnvRow] {
        &self.rows
    }

    pub fn ready_count(&self) -> usize {
        self.checks
            .iter()
            .filter(|check| check.status == CheckStatus::Ready)
            .count()
    }

    pub fn total_count(&self) -> usize {
        self.checks.len()
    }

    pub fn required_ready(&self) -> bool {
        all_required_ready(&self.checks)
    }

    pub fn mark_optional(&mut self, id: &str, detail: impl Into<String>) {
        if let Some(check) = self.checks.iter_mut().find(|check| check.id == id) {
            check.detail = detail.into();
        }
        self.rows = self.checks.iter().map(row).collect();
    }

    pub fn copy_command_for(&self, id: &str) -> Option<String> {
        self.checks
            .iter()
            .find(|check| check.id == id)
            .and_then(|check| check.fix.as_deref())
            .and_then(copy_command)
    }
}

fn row(check: &EnvCheck) -> EnvRow {
    let (action_id, action_label) = action_for(check);
    EnvRow {
        id: check.id.clone().into(),
        title: check.title.clone().into(),
        status: check.status.as_str().into(),
        status_label: SharedString::from(check.status.to_string().to_uppercase()),
        detail: check.detail.clone().into(),
        fix: check.fix.clone().unwrap_or_default().into(),
        action_id: action_id.into(),
        action_label: action_label.into(),
    }
}

fn action_for(check: &EnvCheck) -> (&'static str, &'static str) {
    if check.id == "accessibility" {
        if check.detail.contains("not granted") || check.detail.contains("could not be determined")
        {
            return ("open-accessibility", "Enable");
        }
        return ("", "");
    }
    if check.fix.as_deref().and_then(copy_command).is_some() {
        return ("copy", "Copy command");
    }
    ("", "")
}

fn status_rank(status: CheckStatus) -> u8 {
    match status {
        CheckStatus::Missing => 0,
        CheckStatus::Warning => 1,
        CheckStatus::Ready => 2,
        CheckStatus::Optional => 3,
    }
}

/// Extract the first backtick-quoted command from fix text. Backticks are how
/// the shared checks mark copyable commands.
pub fn copy_command(fix: &str) -> Option<String> {
    let start = fix.find('`')? + 1;
    let rest = &fix[start..];
    let end = rest.find('`')?;
    let command = rest[..end].trim();
    if command.is_empty() {
        None
    } else {
        Some(command.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(id: &str, status: CheckStatus, detail: &str, fix: Option<&str>) -> EnvCheck {
        EnvCheck::new(id, id, status, detail, fix.map(str::to_string))
    }

    #[test]
    fn env_problems_come_first_and_counts_match() {
        let mut model = EnvModel::new();
        model.update(vec![
            check("ready", CheckStatus::Ready, "ok", None),
            check("optional", CheckStatus::Optional, "optional", None),
            check("warning", CheckStatus::Warning, "warn", Some("fix")),
            check("missing", CheckStatus::Missing, "missing", Some("fix")),
        ]);

        let ids: Vec<&str> = model.rows().iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["missing", "warning", "ready", "optional"]);
        assert_eq!(model.ready_count(), 1);
        assert_eq!(model.total_count(), 4);
        assert!(!model.required_ready());

        model.update(vec![
            check("ready", CheckStatus::Ready, "ok", None),
            check("optional", CheckStatus::Optional, "optional", None),
        ]);
        assert!(model.required_ready());
    }

    #[test]
    fn env_count_does_not_treat_optional_as_ready() {
        let mut model = EnvModel::new();
        model.update(vec![
            check("a", CheckStatus::Ready, "ok", None),
            check("b", CheckStatus::Optional, "optional", None),
            check("c", CheckStatus::Missing, "bad", Some("fix")),
        ]);
        assert_eq!(model.ready_count(), 1);
        assert_eq!(model.total_count(), 3);
    }

    #[test]
    fn env_copy_command_strings() {
        assert_eq!(
            copy_command("Run `sudo xcodebuild -license accept`."),
            Some("sudo xcodebuild -license accept".to_string())
        );
        assert_eq!(
            copy_command("Install with `xcode-select --install`, then retry."),
            Some("xcode-select --install".to_string())
        );
        assert_eq!(copy_command("Install the Android Emulator."), None);
        assert_eq!(copy_command("Run ``."), None);

        let mut model = EnvModel::new();
        model.update(vec![check(
            "xcode",
            CheckStatus::Warning,
            "license not accepted",
            Some("Run `sudo xcodebuild -license accept`."),
        )]);
        assert_eq!(model.rows()[0].action_id.as_str(), "copy");
        assert_eq!(model.rows()[0].action_label.as_str(), "Copy command");
    }

    #[test]
    fn env_accessibility_row_opens_settings() {
        let mut model = EnvModel::new();
        model.update(vec![check(
            "accessibility",
            CheckStatus::Optional,
            "not granted",
            Some("Open System Settings and enable SimRack."),
        )]);
        let row = &model.rows()[0];
        assert_eq!(row.status.as_str(), "optional");
        assert_eq!(row.status_label.as_str(), "OPTIONAL");
        assert_eq!(row.action_id.as_str(), "open-accessibility");
        assert_eq!(row.action_label.as_str(), "Enable");

        let mut granted = EnvModel::new();
        granted.update(vec![check(
            "accessibility",
            CheckStatus::Optional,
            "Accessibility access is granted.",
            None,
        )]);
        assert_eq!(granted.rows()[0].action_id.as_str(), "");
    }

    #[test]
    fn env_missing_row_without_a_command_has_no_action() {
        let mut model = EnvModel::new();
        model.update(vec![check(
            "android-emulator",
            CheckStatus::Missing,
            "emulator not found",
            Some("Install the Android Emulator in Android Studio ▸ SDK Manager."),
        )]);
        let row = &model.rows()[0];
        assert_eq!(row.action_id.as_str(), "");
        assert_eq!(row.action_label.as_str(), "");
    }
}
