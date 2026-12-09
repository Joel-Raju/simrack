//! Pure builder for the menu-bar tray menu.

use std::fmt::Write;

use simrack_core::{BootOptions, Command, Device, DeviceId, DeviceState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    Boot(DeviceId),
    Stop(DeviceId),
    Screenshot,
    OpenWindow,
    Quit,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuEntry {
    pub key: String,
    pub title: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenu {
    pub pinned: Vec<TrayMenuEntry>,
    pub screenshot_enabled: bool,
    pub signature: String,
}

impl TrayMenu {
    pub fn build(devices: &[Device], pinned: &[String], focused: Option<&DeviceId>) -> Self {
        let mut entries = Vec::new();
        let mut signature = String::new();

        if pinned.is_empty() {
            entries.push(TrayMenuEntry {
                key: "noop".to_string(),
                title: "No pinned devices".to_string(),
                enabled: false,
            });
        }

        for id in pinned {
            let Some(device) = devices.iter().find(|device| device.id.to_string() == *id) else {
                continue;
            };
            let _ = write!(signature, "{}:{:?};", device.id, device.state);
            let (key, title, enabled) = match device.state {
                DeviceState::Booted => (
                    format!("stop:{}", device.id),
                    format!("Stop {}", device.name),
                    true,
                ),
                DeviceState::ShutDown => (
                    format!("boot:{}", device.id),
                    format!("Boot {}", device.name),
                    true,
                ),
                DeviceState::Booting => (
                    format!("noop:{}", device.id),
                    format!("{} — booting…", device.name),
                    false,
                ),
                DeviceState::ShuttingDown => (
                    format!("noop:{}", device.id),
                    format!("{} — shutting down…", device.name),
                    false,
                ),
                DeviceState::Unknown => (
                    format!("noop:{}", device.id),
                    format!("{} — unknown", device.name),
                    false,
                ),
            };
            entries.push(TrayMenuEntry {
                key,
                title,
                enabled,
            });
        }

        let focused_device = focused.and_then(|id| devices.iter().find(|device| &device.id == id));
        if let Some(device) = focused_device {
            let _ = write!(signature, "focus:{}:{:?};", device.id, device.state);
        } else {
            signature.push_str("focus:none;");
        }

        Self {
            pinned: entries,
            screenshot_enabled: focused_device
                .is_some_and(|device| device.state == DeviceState::Booted),
            signature,
        }
    }

    pub fn action(key: &str) -> TrayAction {
        match key {
            "screenshot" => TrayAction::Screenshot,
            "open" => TrayAction::OpenWindow,
            "quit" => TrayAction::Quit,
            "noop" => TrayAction::None,
            _ => {
                if let Some(id) = key.strip_prefix("boot:") {
                    return id
                        .parse::<DeviceId>()
                        .map(TrayAction::Boot)
                        .unwrap_or(TrayAction::None);
                }
                if let Some(id) = key.strip_prefix("stop:") {
                    return id
                        .parse::<DeviceId>()
                        .map(TrayAction::Stop)
                        .unwrap_or(TrayAction::None);
                }
                TrayAction::None
            }
        }
    }
}

pub fn command_for_action(action: &TrayAction) -> Option<Command> {
    match action {
        TrayAction::Boot(id) => Some(Command::Boot {
            id: id.clone(),
            options: BootOptions::default(),
        }),
        TrayAction::Stop(id) => Some(Command::Shutdown { id: id.clone() }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_core::Platform;

    fn device(name: &str, state: DeviceState) -> Device {
        let id = DeviceId::android(name.replace(' ', "_")).unwrap();
        Device {
            id,
            platform: Platform::Android,
            name: name.to_string(),
            os_version: "Android 16 (API 36)".to_string(),
            model: "Pixel".to_string(),
            state,
            disk_bytes: None,
            last_used: None,
            pinned: false,
            serial: None,
        }
    }

    #[test]
    fn tray_pinned_order_and_state_labels() {
        let booted = device("Pixel Booted", DeviceState::Booted);
        let stopped = device("Pixel Stopped", DeviceState::ShutDown);
        let booting = device("Pixel Booting", DeviceState::Booting);
        let pinned = vec![
            stopped.id.to_string(),
            booted.id.to_string(),
            booting.id.to_string(),
        ];

        let menu = TrayMenu::build(
            &[booted.clone(), stopped, booting],
            &pinned,
            Some(&booted.id),
        );
        assert_eq!(menu.pinned.len(), 3);
        assert_eq!(menu.pinned[0].title, "Boot Pixel Stopped");
        assert_eq!(menu.pinned[1].title, "Stop Pixel Booted");
        assert_eq!(menu.pinned[2].title, "Pixel Booting — booting…");
        assert!(menu.pinned[0].enabled);
        assert!(menu.pinned[1].enabled);
        assert!(!menu.pinned[2].enabled);
        assert!(menu.screenshot_enabled);
    }

    #[test]
    fn tray_empty_state_has_a_disabled_placeholder() {
        let menu = TrayMenu::build(&[], &[], None);
        assert_eq!(menu.pinned.len(), 1);
        assert_eq!(menu.pinned[0].title, "No pinned devices");
        assert!(!menu.pinned[0].enabled);
        assert!(!menu.screenshot_enabled);
        assert_eq!(menu.pinned[0].key, "noop");
    }

    #[test]
    fn tray_screenshot_requires_a_booted_focused_device() {
        let stopped = device("Pixel Stopped", DeviceState::ShutDown);
        let booted = device("Pixel Booted", DeviceState::Booted);
        let menu = TrayMenu::build(
            &[stopped.clone(), booted.clone()],
            &[stopped.id.to_string()],
            Some(&booted.id),
        );
        assert!(menu.screenshot_enabled);

        let menu = TrayMenu::build(
            std::slice::from_ref(&stopped),
            &[stopped.id.to_string()],
            Some(&stopped.id),
        );
        assert!(!menu.screenshot_enabled);
    }

    #[test]
    fn tray_signature_changes_with_state_and_focus() {
        let stopped = device("Pixel", DeviceState::ShutDown);
        let booted = device("Pixel", DeviceState::Booted);
        let pinned = vec![stopped.id.to_string()];

        let one = TrayMenu::build(&[stopped], &pinned, None);
        let two = TrayMenu::build(&[booted], &pinned, None);
        assert_ne!(one.signature, two.signature);
    }

    #[test]
    fn tray_actions_map_to_commands() {
        let device = device("Pixel 9", DeviceState::ShutDown);
        let boot = TrayMenu::action(&format!("boot:{}", device.id));
        let stop = TrayMenu::action(&format!("stop:{}", device.id));
        assert_eq!(
            command_for_action(&boot).unwrap(),
            Command::Boot {
                id: device.id.clone(),
                options: BootOptions::default()
            }
        );
        assert_eq!(
            command_for_action(&stop).unwrap(),
            Command::Shutdown {
                id: device.id.clone()
            }
        );
        assert_eq!(TrayMenu::action("screenshot"), TrayAction::Screenshot);
        assert_eq!(TrayMenu::action("open"), TrayAction::OpenWindow);
        assert_eq!(TrayMenu::action("quit"), TrayAction::Quit);
        assert_eq!(TrayMenu::action("unknown"), TrayAction::None);
        assert!(command_for_action(&TrayAction::Quit).is_none());
    }
}
