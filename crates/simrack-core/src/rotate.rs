//! Rotation direction, action mapping and user-facing warnings.
//!
//! iOS rotation is P1 opt-in (ADR 0003): there is no `simctl` command, so the
//! provider sends Cmd+Left/Right to DeviceHub after checking Accessibility.
//! Android uses `adb emu rotate`, which only works for a windowed emulator.

use std::fmt;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rotation {
    Left,
    #[default]
    Right,
}

impl Rotation {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "left" | "Left" | "counterclockwise" | "counter-clockwise" => Some(Self::Left),
            "right" | "Right" | "clockwise" => Some(Self::Right),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// macOS virtual key code (`kVK_LeftArrow` / `kVK_RightArrow`).
    pub fn keycode(self) -> u16 {
        match self {
            Self::Left => 123,
            Self::Right => 124,
        }
    }
}

impl fmt::Display for Rotation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Map a console/palette action id to a direction. `rotate` defaults to the
/// clockwise (right) gesture used by the Rotate key.
pub fn rotation_from_action(action: &str) -> Option<Rotation> {
    match action {
        "rotate" | "rotate:right" => Some(Rotation::Right),
        "rotate:left" => Some(Rotation::Left),
        _ => None,
    }
}

/// Shown before the first iOS rotation and after every rotation. The route is
/// public UI automation, so DeviceHub must come to the front.
pub const FOCUS_WARNING: &str =
    "Rotating an iOS simulator brings DeviceHub to the front and takes focus away from SimRack.";

/// Shown when Accessibility is not granted. It explains the check before the
/// user opens System Settings; SimRack never prompts at launch.
pub const ACCESSIBILITY_EXPLAINER: &str =
    "SimRack uses macOS Accessibility to send the rotation keystroke to DeviceHub. \
     Open System Settings, enable SimRack (or the app that launched it) under \
     Privacy & Security > Accessibility, then try again.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_keycodes_match_macos_arrows() {
        assert_eq!(Rotation::Left.keycode(), 123);
        assert_eq!(Rotation::Right.keycode(), 124);
    }

    #[test]
    fn rotation_parses_cli_values() {
        assert_eq!(Rotation::parse("left"), Some(Rotation::Left));
        assert_eq!(Rotation::parse("right"), Some(Rotation::Right));
        assert_eq!(Rotation::parse("Left"), Some(Rotation::Left));
        assert_eq!(Rotation::parse("up"), None);
    }

    #[test]
    fn rotation_actions_map_to_directions() {
        assert_eq!(rotation_from_action("rotate"), Some(Rotation::Right));
        assert_eq!(rotation_from_action("rotate:right"), Some(Rotation::Right));
        assert_eq!(rotation_from_action("rotate:left"), Some(Rotation::Left));
        assert_eq!(rotation_from_action("boot"), None);
    }

    #[test]
    fn focus_warning_mentions_device_hub_and_focus() {
        assert!(FOCUS_WARNING.contains("DeviceHub"));
        assert!(FOCUS_WARNING.contains("focus"));
        assert!(ACCESSIBILITY_EXPLAINER.contains("Accessibility"));
    }
}
