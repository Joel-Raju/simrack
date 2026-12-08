//! Console view-model: capability gating and the one-primary-key rule.

use std::rc::Rc;

use simrack_core::{Capability, CapabilitySet, Device, DeviceState, Platform};
use slint::{ModelRc, VecModel};

use crate::ConsoleKey;

/// Capabilities the console advertises per platform. M4 replaces these with the
/// provider's actual capability set as implementations land.
pub fn console_capabilities(platform: Platform, ios_rotate: bool) -> CapabilitySet {
    let mut capabilities: CapabilitySet = [
        Capability::Boot,
        Capability::Shutdown,
        Capability::Restart,
        Capability::Wipe,
        Capability::Delete,
        Capability::Screenshot,
        Capability::Record,
        Capability::OpenUrl,
        Capability::Appearance,
        Capability::AddMedia,
        Capability::Install,
    ]
    .into_iter()
    .collect();

    // iOS rotation remains P1 opt-in via DeviceHub (ADR 0003).
    if platform == Platform::Android || (platform == Platform::Ios && ios_rotate) {
        capabilities.insert(Capability::Rotate);
    }
    // The iOS runtime has no interactive shell (ADR 0003).
    if platform == Platform::Android {
        capabilities.insert(Capability::OpenShell);
        capabilities.insert(Capability::AirplaneMode);
        capabilities.insert(Capability::CameraConfig);
        capabilities.insert(Capability::ResourceEdit);
    }
    // Push notifications and clean status bars are iOS-only.
    if platform == Platform::Ios {
        capabilities.insert(Capability::Push);
        capabilities.insert(Capability::StatusBar);
    }
    capabilities
}

#[derive(Debug, Clone)]
struct Action {
    id: &'static str,
    capability: Capability,
    label: &'static str,
    hint: &'static str,
    destructive: bool,
}

const ACTIONS: &[Action] = &[
    Action {
        id: "boot",
        capability: Capability::Boot,
        label: "Boot",
        hint: "⌘B",
        destructive: false,
    },
    Action {
        id: "shutdown",
        capability: Capability::Shutdown,
        label: "Shut down",
        hint: "⌘⇧B",
        destructive: false,
    },
    Action {
        id: "screenshot",
        capability: Capability::Screenshot,
        label: "Screenshot",
        hint: "⌘S",
        destructive: false,
    },
    Action {
        id: "record",
        capability: Capability::Record,
        label: "Record",
        hint: "⌘R",
        destructive: false,
    },
    Action {
        id: "shell",
        capability: Capability::OpenShell,
        label: "Open shell",
        hint: "",
        destructive: false,
    },
    Action {
        id: "rotate",
        capability: Capability::Rotate,
        label: "Rotate",
        hint: "⌘→",
        destructive: false,
    },
    Action {
        id: "restart",
        capability: Capability::Restart,
        label: "Restart",
        hint: "⌘⇧R",
        destructive: false,
    },
    Action {
        id: "wipe",
        capability: Capability::Wipe,
        label: "Wipe data",
        hint: "⌘⌫",
        destructive: true,
    },
    Action {
        id: "delete",
        capability: Capability::Delete,
        label: "Delete",
        hint: "⌘⌫",
        destructive: true,
    },
];

pub struct ConsoleModel {
    keys: Vec<ConsoleKey>,
    model: Rc<VecModel<ConsoleKey>>,
    eyebrow: String,
    name: String,
    caption: String,
    visible: bool,
    last_device: Option<Device>,
    last_capabilities: CapabilitySet,
    busy: Option<String>,
    recording: Option<std::time::Duration>,
}

impl Default for ConsoleModel {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsoleModel {
    pub fn new() -> Self {
        Self {
            keys: Vec::new(),
            model: Rc::new(VecModel::default()),
            eyebrow: String::new(),
            name: String::new(),
            caption: String::new(),
            visible: false,
            last_device: None,
            last_capabilities: CapabilitySet::new(),
            busy: None,
            recording: None,
        }
    }

    pub fn model(&self) -> ModelRc<ConsoleKey> {
        ModelRc::from(self.model.clone())
    }

    pub fn keys(&self) -> &[ConsoleKey] {
        &self.keys
    }

    pub fn eyebrow(&self) -> &str {
        &self.eyebrow
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn caption(&self) -> &str {
        &self.caption
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn update(&mut self, device: Option<&Device>, capabilities: &CapabilitySet) {
        self.last_device = device.cloned();
        self.last_capabilities = capabilities.clone();
        self.rebuild();
    }

    /// Mark one lifecycle action as in flight. All keys are disabled while an
    /// action runs; the busy key keeps its action label.
    pub fn set_busy(&mut self, action: Option<&str>) {
        self.busy = action.map(ToString::to_string);
        self.rebuild();
    }

    pub fn set_recording(&mut self, elapsed: Option<std::time::Duration>) {
        self.recording = elapsed;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let Some(device) = self.last_device.clone() else {
            self.visible = false;
            self.eyebrow.clear();
            self.name.clear();
            self.caption.clear();
            self.keys.clear();
            self.busy = None;
            self.recording = None;
            self.model.set_vec(Vec::new());
            return;
        };

        let booted = device.state == DeviceState::Booted;
        let shut_down = device.state == DeviceState::ShutDown;

        self.keys = ACTIONS
            .iter()
            .filter(|action| self.last_capabilities.contains(action.capability))
            .map(|action| {
                let (enabled, reason) = match action.capability {
                    Capability::Boot => {
                        if shut_down {
                            (true, String::new())
                        } else if booted {
                            (false, "Already booted.".to_string())
                        } else {
                            (false, "Already booting.".to_string())
                        }
                    }
                    Capability::Shutdown
                    | Capability::Restart
                    | Capability::Screenshot
                    | Capability::Record
                    | Capability::Rotate
                    | Capability::OpenShell => {
                        if booted {
                            (true, String::new())
                        } else {
                            (false, "Requires a booted device.".to_string())
                        }
                    }
                    Capability::Wipe | Capability::Delete => (true, String::new()),
                    _ => (false, "Not available on this platform.".to_string()),
                };

                let primary = enabled
                    && ((action.capability == Capability::Boot && shut_down)
                        || (action.capability == Capability::Record && booted));

                ConsoleKey {
                    id: action.id.into(),
                    label: action.label.into(),
                    hint: action.hint.into(),
                    enabled,
                    reason: reason.into(),
                    primary,
                    destructive: action.destructive,
                }
            })
            .collect();

        if let Some(elapsed) = self.recording {
            for key in &mut self.keys {
                if key.id == "record" {
                    key.label =
                        format!("Stop · {}", simrack_core::record::format_elapsed(elapsed)).into();
                    key.primary = false;
                    key.enabled = true;
                }
            }
        }

        if let Some(busy) = &self.busy {
            for key in &mut self.keys {
                key.primary = false;
                if key.id == busy.as_str() {
                    key.label = busy_label(busy).into();
                    key.enabled = false;
                    key.reason = "Action in progress.".into();
                } else {
                    key.enabled = false;
                    key.reason = "Another action is running.".into();
                }
            }
        }

        self.eyebrow = format!(
            "{} · {}",
            device.state.to_string().to_uppercase(),
            device.os_version
        );
        self.name = device.name.clone();
        self.caption = "PORTRAIT · LIGHT".to_string();
        self.visible = true;
        self.model.set_vec(self.keys.clone());
    }
}

fn busy_label(action: &str) -> &'static str {
    match action {
        "boot" => "Booting…",
        "shutdown" => "Shutting down…",
        "restart" => "Restarting…",
        "rotate" => "Rotating…",
        "location" => "Setting location…",
        "shell" => "Opening shell…",
        "open-url" => "Opening URL…",
        "push" => "Sending push…",
        "wipe" => "Wiping…",
        "delete" => "Deleting…",
        _ => "Working…",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_core::DeviceId;

    fn device(name: &str, platform: Platform, state: DeviceState) -> Device {
        Device {
            id: match platform {
                Platform::Ios => DeviceId::ios("123E4567-E89B-12D3-A456-426614174000").unwrap(),
                Platform::Android => DeviceId::android(name.replace(' ', "_")).unwrap(),
            },
            platform,
            name: name.to_string(),
            os_version: if platform == Platform::Ios {
                "iOS 26.2".to_string()
            } else {
                "Android 16 (API 36)".to_string()
            },
            model: "Pixel".to_string(),
            state,
            disk_bytes: None,
            last_used: None,
            pinned: false,
            serial: None,
        }
    }

    fn console_for(device: &Device) -> ConsoleModel {
        let mut console = ConsoleModel::new();
        let capabilities = console_capabilities(device.platform, false);
        console.update(Some(device), &capabilities);
        console
    }

    fn ids(console: &ConsoleModel) -> Vec<&str> {
        console.keys().iter().map(|key| key.id.as_str()).collect()
    }

    fn assert_reasons(console: &ConsoleModel) {
        for key in console.keys() {
            if !key.enabled {
                assert!(
                    !key.reason.is_empty(),
                    "{} is disabled without a reason",
                    key.id
                );
            }
        }
    }

    fn assert_one_primary(console: &ConsoleModel) {
        assert_eq!(
            console.keys().iter().filter(|key| key.primary).count(),
            1,
            "exactly one primary key per state"
        );
    }

    #[test]
    fn console_gating_table() {
        let ios_booted = console_for(&device("iPhone 17 Pro", Platform::Ios, DeviceState::Booted));
        assert_eq!(
            ids(&ios_booted),
            [
                "boot",
                "shutdown",
                "screenshot",
                "record",
                "restart",
                "wipe",
                "delete"
            ],
            "iOS rotation is absent (ADR 0003)"
        );
        assert!(ios_booted
            .keys()
            .iter()
            .any(|key| key.id == "record" && key.primary));
        assert_reasons(&ios_booted);
        assert_one_primary(&ios_booted);

        let ios_down = console_for(&device("iPhone 17", Platform::Ios, DeviceState::ShutDown));
        assert!(ios_down
            .keys()
            .iter()
            .any(|key| key.id == "boot" && key.primary));
        assert!(!ios_down.keys().iter().any(|key| key.id == "rotate"));
        assert_reasons(&ios_down);
        assert_one_primary(&ios_down);

        let android_booted =
            console_for(&device("Pixel 9a", Platform::Android, DeviceState::Booted));
        assert_eq!(
            ids(&android_booted),
            [
                "boot",
                "shutdown",
                "screenshot",
                "record",
                "shell",
                "rotate",
                "restart",
                "wipe",
                "delete"
            ]
        );
        assert!(android_booted
            .keys()
            .iter()
            .any(|key| key.id == "record" && key.primary));
        assert_reasons(&android_booted);
        assert_one_primary(&android_booted);

        let android_down =
            console_for(&device("Pixel 8", Platform::Android, DeviceState::ShutDown));
        assert!(android_down
            .keys()
            .iter()
            .any(|key| key.id == "boot" && key.primary));
        assert!(android_down
            .keys()
            .iter()
            .any(|key| key.id == "rotate" && !key.enabled));
        assert!(android_down
            .keys()
            .iter()
            .any(|key| key.id == "shell" && !key.enabled));
        assert_reasons(&android_down);
        assert_one_primary(&android_down);
    }

    #[test]
    fn console_advertises_ios_rotate_only_after_opt_in() {
        let booted = device("iPhone 17 Pro", Platform::Ios, DeviceState::Booted);

        let mut off = ConsoleModel::new();
        off.update(Some(&booted), &console_capabilities(Platform::Ios, false));
        assert!(!off.keys().iter().any(|key| key.id == "rotate"));

        let mut on = ConsoleModel::new();
        on.update(Some(&booted), &console_capabilities(Platform::Ios, true));
        assert!(on
            .keys()
            .iter()
            .any(|key| key.id == "rotate" && key.enabled));
    }

    #[test]
    fn console_capabilities_include_open_url_and_ios_only_push() {
        let ios = console_capabilities(Platform::Ios, false);
        assert!(ios.contains(Capability::OpenUrl));
        assert!(ios.contains(Capability::Push));
        assert!(!ios.contains(Capability::OpenShell));

        let android = console_capabilities(Platform::Android, false);
        assert!(android.contains(Capability::OpenUrl));
        assert!(!android.contains(Capability::Push));
        assert!(android.contains(Capability::OpenShell));
    }

    #[test]
    fn console_capabilities_gate_android_resources() {
        let ios = console_capabilities(Platform::Ios, false);
        assert!(!ios.contains(Capability::ResourceEdit));

        let android = console_capabilities(Platform::Android, false);
        assert!(android.contains(Capability::ResourceEdit));
    }

    #[test]
    fn console_capabilities_include_platform_appearance_controls() {
        let ios = console_capabilities(Platform::Ios, false);
        assert!(ios.contains(Capability::Appearance));
        assert!(ios.contains(Capability::StatusBar));
        assert!(!ios.contains(Capability::AirplaneMode));

        let android = console_capabilities(Platform::Android, false);
        assert!(android.contains(Capability::Appearance));
        assert!(android.contains(Capability::AirplaneMode));
        assert!(!android.contains(Capability::StatusBar));
    }

    #[test]
    fn console_capabilities_include_media_and_android_camera() {
        let ios = console_capabilities(Platform::Ios, false);
        assert!(ios.contains(Capability::AddMedia));
        assert!(ios.contains(Capability::Install));
        assert!(!ios.contains(Capability::CameraConfig));

        let android = console_capabilities(Platform::Android, false);
        assert!(android.contains(Capability::AddMedia));
        assert!(android.contains(Capability::Install));
        assert!(android.contains(Capability::CameraConfig));
    }

    #[test]
    fn console_hides_unsupported_capabilities() {
        let device = device("Pixel 9a", Platform::Android, DeviceState::Booted);
        let capabilities: CapabilitySet =
            [Capability::Boot, Capability::Wipe].into_iter().collect();
        let mut console = ConsoleModel::new();
        console.update(Some(&device), &capabilities);

        assert_eq!(ids(&console), ["boot", "wipe"]);
    }

    #[test]
    fn console_clears_without_a_device() {
        let mut console = ConsoleModel::new();
        console.update(None, &CapabilitySet::new());
        assert!(!console.visible());
        assert!(console.keys().is_empty());
        assert!(console.name().is_empty());
    }

    #[test]
    fn console_booting_state_has_no_primary() {
        let mut console = ConsoleModel::new();
        let device = device("Pixel 9a", Platform::Android, DeviceState::Booting);
        console.update(
            Some(&device),
            &console_capabilities(Platform::Android, false),
        );
        assert_eq!(console.keys().iter().filter(|key| key.primary).count(), 0);
        assert!(console
            .keys()
            .iter()
            .any(|key| key.id == "boot" && !key.enabled && !key.reason.is_empty()));
    }
}
