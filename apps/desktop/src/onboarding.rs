//! First-run routing. Kept pure so the route table can be tested without a UI.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartScreen {
    Main,
    Environment,
}

/// `None` means this is not a first run, so the normal startup path is used.
pub fn route(first_run: bool, required_ready: bool) -> Option<StartScreen> {
    if !first_run {
        return None;
    }
    Some(if required_ready {
        StartScreen::Main
    } else {
        StartScreen::Environment
    })
}

/// Only a ready first run with no devices shows the "+ New device" hint.
pub fn show_first_device_hint(first_run: bool, required_ready: bool, device_count: usize) -> bool {
    first_run && required_ready && device_count == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::fs;

    #[test]
    fn onboarding_route_table() {
        assert_eq!(route(false, false), None);
        assert_eq!(route(false, true), None);
        assert_eq!(route(true, true), Some(StartScreen::Main));
        assert_eq!(route(true, false), Some(StartScreen::Environment));
    }

    #[test]
    fn onboarding_hint_table() {
        assert!(show_first_device_hint(true, true, 0));
        assert!(!show_first_device_hint(true, true, 1));
        assert!(!show_first_device_hint(true, false, 0));
        assert!(!show_first_device_hint(false, true, 0));
    }

    #[test]
    fn onboarding_flag_is_persisted() {
        let temp = tempfile::TempDir::new().unwrap();
        let path = temp.path().join("config.toml");

        let config = Config::default();
        assert!(!config.onboarded);
        config.save(&path).unwrap();
        let loaded = Config::load(&path);
        assert!(!loaded.onboarded);

        let mut updated = loaded;
        updated.onboarded = true;
        updated.save(&path).unwrap();
        assert!(Config::load(&path).onboarded);

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("onboarded = true"));
    }
}
