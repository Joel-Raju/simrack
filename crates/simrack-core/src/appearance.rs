//! Appearance, airplane mode and clean status bar values.

/// The user-interface appearance style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

impl Appearance {
    pub fn from_dark(dark: bool) -> Self {
        if dark {
            Self::Dark
        } else {
            Self::Light
        }
    }

    pub fn is_dark(self) -> bool {
        self == Self::Dark
    }

    /// `simctl ui <udid> appearance <arg>`.
    pub fn simctl_arg(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// `adb shell cmd uimode night <arg>`.
    pub fn night_arg(self) -> &'static str {
        match self {
            Self::Light => "no",
            Self::Dark => "yes",
        }
    }

    pub fn from_simctl(value: &str) -> Option<Self> {
        match value.trim() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    pub fn from_night_mode(value: &str) -> Option<Self> {
        let value = value.to_ascii_lowercase();
        if value.contains("night mode: yes") || value.trim() == "yes" {
            Some(Self::Dark)
        } else if value.contains("night mode: no") || value.trim() == "no" {
            Some(Self::Light)
        } else {
            None
        }
    }
}

/// Device state the UI can read. `None` means the platform cannot report it,
/// so the UI keeps the last value it set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RuntimeControls {
    pub dark: Option<bool>,
    pub airplane: Option<bool>,
    pub clean_status_bar: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_maps_to_platform_arguments() {
        assert_eq!(Appearance::Dark.simctl_arg(), "dark");
        assert_eq!(Appearance::Light.simctl_arg(), "light");
        assert_eq!(Appearance::Dark.night_arg(), "yes");
        assert_eq!(Appearance::Light.night_arg(), "no");
        assert_eq!(Appearance::from_dark(true), Appearance::Dark);
        assert_eq!(Appearance::from_dark(false), Appearance::Light);
        assert!(Appearance::Dark.is_dark());
    }

    #[test]
    fn appearance_parses_device_output() {
        assert_eq!(Appearance::from_simctl("dark\n"), Some(Appearance::Dark));
        assert_eq!(Appearance::from_simctl("light"), Some(Appearance::Light));
        assert_eq!(Appearance::from_simctl("unsupported"), None);
        assert_eq!(
            Appearance::from_night_mode("Night mode: yes"),
            Some(Appearance::Dark)
        );
        assert_eq!(
            Appearance::from_night_mode("Night mode: no"),
            Some(Appearance::Light)
        );
        assert_eq!(Appearance::from_night_mode("Night mode: auto"), None);
    }

    #[test]
    fn runtime_controls_default_to_unknown() {
        let controls = RuntimeControls::default();
        assert_eq!(controls.dark, None);
        assert_eq!(controls.airplane, None);
        assert_eq!(controls.clean_status_bar, None);
    }
}
