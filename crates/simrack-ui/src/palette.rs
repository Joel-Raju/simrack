//! Command palette view-model: fuzzy ranking, grouping, recents and action
//! availability.

use std::rc::Rc;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use simrack_core::{Capability, Device, DeviceId, DeviceState, Platform};
use slint::{ModelRc, VecModel};

use crate::console::console_capabilities;
use crate::PaletteRow;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub group: String,
    pub enabled: bool,
    pub reason: String,
    pub kind: String,
    pub score: u32,
}

impl PaletteItem {
    fn row(&self) -> PaletteRow {
        PaletteRow {
            key: self.key.clone().into(),
            title: self.title.clone().into(),
            subtitle: self.subtitle.clone().into(),
            group: self.group.clone().into(),
            enabled: self.enabled,
            reason: self.reason.clone().into(),
            kind: self.kind.clone().into(),
        }
    }
}

pub struct PaletteModel {
    devices: Vec<Device>,
    selected: Option<DeviceId>,
    query: String,
    recents: Vec<String>,
    rows: Vec<PaletteItem>,
    model: Rc<VecModel<PaletteRow>>,
    ios_rotate: bool,
}

impl Default for PaletteModel {
    fn default() -> Self {
        Self::new()
    }
}

impl PaletteModel {
    pub fn new() -> Self {
        Self {
            devices: Vec::new(),
            selected: None,
            query: String::new(),
            recents: Vec::new(),
            rows: Vec::new(),
            model: Rc::new(VecModel::default()),
            ios_rotate: false,
        }
    }

    pub fn set_ios_rotate(&mut self, enabled: bool) {
        self.ios_rotate = enabled;
        self.rebuild();
    }

    pub fn model(&self) -> ModelRc<PaletteRow> {
        ModelRc::from(self.model.clone())
    }

    pub fn rows(&self) -> &[PaletteItem] {
        &self.rows
    }

    pub fn recents(&self) -> &[String] {
        &self.recents
    }

    pub fn set_devices(&mut self, devices: &[Device]) {
        self.devices = devices.to_vec();
        if let Some(selected) = &self.selected {
            if !self.devices.iter().any(|device| &device.id == selected) {
                self.selected = None;
            }
        }
        self.rebuild();
    }

    pub fn set_selected(&mut self, selected: Option<&DeviceId>) {
        self.selected = selected.cloned();
        self.rebuild();
    }

    pub fn set_query(&mut self, query: &str) {
        self.query = query.to_string();
        self.rebuild();
    }

    pub fn record_recent(&mut self, key: &str) {
        self.recents.retain(|recent| recent != key);
        self.recents.insert(0, key.to_string());
        self.recents.truncate(8);
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let query = self.query.trim();
        if query.is_empty() {
            let rows = self
                .recents
                .clone()
                .into_iter()
                .filter_map(|key| self.resolve(&key))
                .map(|mut item| {
                    item.group = "Recent".to_string();
                    item
                })
                .collect();
            self.set_rows(rows);
            return;
        }

        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buffer = Vec::new();
        let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
        let query_lower = query.to_lowercase();

        let mut items = self.global_items();
        items.extend(self.device_items());
        if let Some(device) = self.selected_device() {
            items.extend(action_items(&device, self.ios_rotate));
        }

        let mut matches = Vec::new();
        for mut item in items {
            let haystack = format!("{} {}", item.title, item.subtitle);
            let Some(fuzzy) = pattern.score(Utf32Str::new(&haystack, &mut buffer), &mut matcher)
            else {
                continue;
            };

            let title_lower = item.title.to_lowercase();
            let boost = if title_lower == query_lower {
                3000
            } else if title_lower.starts_with(&query_lower) {
                2000
            } else {
                0
            };
            item.score = fuzzy + boost;

            if self.recents.iter().any(|recent| recent == &item.key) {
                item.group = "Recent".to_string();
            }
            matches.push(item);
        }

        matches.sort_by(|a, b| {
            group_rank(&a.group)
                .cmp(&group_rank(&b.group))
                .then_with(|| b.score.cmp(&a.score))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        self.set_rows(matches);
    }

    fn set_rows(&mut self, rows: Vec<PaletteItem>) {
        self.model
            .set_vec(rows.iter().map(PaletteItem::row).collect::<Vec<_>>());
        self.rows = rows;
    }

    fn selected_device(&self) -> Option<Device> {
        let selected = self.selected.as_ref()?;
        self.devices
            .iter()
            .find(|device| &device.id == selected)
            .cloned()
    }

    fn device_items(&self) -> Vec<PaletteItem> {
        self.devices
            .iter()
            .map(|device| PaletteItem {
                key: format!("device:{}", device.id),
                title: device.name.clone(),
                subtitle: format!("{} · {}", device.os_version, device.state),
                group: "Devices".to_string(),
                enabled: true,
                reason: String::new(),
                kind: "device".to_string(),
                score: 0,
            })
            .collect()
    }

    fn global_items(&self) -> Vec<PaletteItem> {
        vec![
            PaletteItem {
                key: "action:env".to_string(),
                title: "Environment check".to_string(),
                subtitle: "Xcode, Android SDK, Java and Accessibility".to_string(),
                group: "Actions".to_string(),
                enabled: true,
                reason: String::new(),
                kind: "action".to_string(),
                score: 0,
            },
            PaletteItem {
                key: "action:settings".to_string(),
                title: "Settings".to_string(),
                subtitle: "Theme, login, terminal and Android SDK path".to_string(),
                group: "Actions".to_string(),
                enabled: true,
                reason: String::new(),
                kind: "action".to_string(),
                score: 0,
            },
        ]
    }

    fn resolve(&self, key: &str) -> Option<PaletteItem> {
        if key == "action:env" || key == "action:settings" {
            return self.global_items().into_iter().find(|item| item.key == key);
        }
        if let Some(id) = key.strip_prefix("device:") {
            return self
                .device_items()
                .into_iter()
                .find(|item| item.key == format!("device:{id}"));
        }
        if let Some(action) = key.strip_prefix("action:") {
            let device = self.selected_device()?;
            return action_items(&device, self.ios_rotate)
                .into_iter()
                .find(|item| item.key == format!("action:{action}"));
        }
        None
    }
}

fn group_rank(group: &str) -> u8 {
    match group {
        "Recent" => 0,
        "Devices" => 1,
        "Actions" => 2,
        _ => 3,
    }
}

fn action_items(device: &Device, ios_rotate: bool) -> Vec<PaletteItem> {
    let capabilities = console_capabilities(device.platform, ios_rotate);
    let booted = device.state == DeviceState::Booted;
    let shut_down = device.state == DeviceState::ShutDown;

    let mut items: Vec<PaletteItem> = ACTIONS
        .iter()
        .filter(|action| capabilities.contains(action.capability))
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

            PaletteItem {
                key: format!("action:{}", action.id),
                title: action.label.to_string(),
                subtitle: format!("{} · {}", device.name, device.state),
                group: "Actions".to_string(),
                enabled,
                reason,
                kind: "action".to_string(),
                score: 0,
            }
        })
        .collect();

    // iOS rotation is P1 opt-in (ADR 0003). The capability is absent until the
    // user enables it, so offer the opt-in action in its place.
    if device.platform == Platform::Ios && booted && !ios_rotate {
        items.push(PaletteItem {
            key: "action:rotate".to_string(),
            title: "Rotate (iOS, opt-in)".to_string(),
            subtitle: format!("Brings DeviceHub to the front · {}", device.name),
            group: "Actions".to_string(),
            enabled: true,
            reason: String::new(),
            kind: "action".to_string(),
            score: 0,
        });
    }

    items
}

struct Action {
    id: &'static str,
    label: &'static str,
    capability: Capability,
}

const ACTIONS: &[Action] = &[
    Action {
        id: "boot",
        label: "Boot",
        capability: Capability::Boot,
    },
    Action {
        id: "cold-boot",
        label: "Cold boot",
        capability: Capability::Boot,
    },
    Action {
        id: "shutdown",
        label: "Shut down",
        capability: Capability::Shutdown,
    },
    Action {
        id: "screenshot",
        label: "Screenshot",
        capability: Capability::Screenshot,
    },
    Action {
        id: "record",
        label: "Record",
        capability: Capability::Record,
    },
    Action {
        id: "shell",
        label: "Open shell",
        capability: Capability::OpenShell,
    },
    Action {
        id: "rotate",
        label: "Rotate",
        capability: Capability::Rotate,
    },
    Action {
        id: "restart",
        label: "Restart",
        capability: Capability::Restart,
    },
    Action {
        id: "wipe",
        label: "Wipe data",
        capability: Capability::Wipe,
    },
    Action {
        id: "delete",
        label: "Delete",
        capability: Capability::Delete,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_core::Platform;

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

    fn keys(model: &PaletteModel) -> Vec<&str> {
        model.rows().iter().map(|row| row.key.as_str()).collect()
    }

    #[test]
    fn palette_ranking_exact_prefix_fuzzy_recents() {
        let mut model = PaletteModel::new();
        let a = device("Pixel", Platform::Android, DeviceState::ShutDown);
        let b = device("Pixel 9", Platform::Android, DeviceState::ShutDown);
        let c = device("Pixel 9 Pro", Platform::Android, DeviceState::ShutDown);
        model.set_devices(&[a.clone(), b.clone(), c.clone()]);
        model.record_recent(&format!("device:{}", b.id));
        model.set_query("Pixel");

        assert_eq!(
            keys(&model),
            [
                format!("device:{}", b.id),
                format!("device:{}", a.id),
                format!("device:{}", c.id)
            ]
        );
        assert_eq!(model.rows()[0].group, "Recent");
        assert_eq!(model.rows()[1].group, "Devices");
    }

    #[test]
    fn palette_groups_devices_and_actions() {
        let mut model = PaletteModel::new();
        let device = device("Record Phone", Platform::Android, DeviceState::Booted);
        model.set_devices(std::slice::from_ref(&device));
        model.set_selected(Some(&device.id));
        model.set_query("rec");

        let groups: Vec<&str> = model.rows().iter().map(|row| row.group.as_str()).collect();
        assert!(groups.contains(&"Devices"));
        assert!(groups.contains(&"Actions"));
        assert!(model
            .rows()
            .iter()
            .any(|row| row.kind == "action" && row.key == "action:record"));
    }

    #[test]
    fn palette_empty_query_shows_recents_first() {
        let mut model = PaletteModel::new();
        let a = device("Pixel 9", Platform::Android, DeviceState::ShutDown);
        let b = device("iPhone 17", Platform::Ios, DeviceState::ShutDown);
        model.set_devices(&[a.clone(), b.clone()]);
        model.set_selected(Some(&a.id));

        model.record_recent(&format!("device:{}", b.id));
        model.record_recent("action:boot");
        model.record_recent(&format!("device:{}", a.id));
        model.set_query("");

        assert_eq!(
            keys(&model),
            [
                format!("device:{}", a.id),
                "action:boot".to_string(),
                format!("device:{}", b.id)
            ]
        );
        assert!(model.rows().iter().all(|row| row.group == "Recent"));
    }

    #[test]
    fn palette_environment_action_is_available_without_a_device() {
        let mut model = PaletteModel::new();
        model.set_query("environment");
        let row = model
            .rows()
            .iter()
            .find(|row| row.key == "action:env")
            .expect("environment action");
        assert_eq!(row.title, "Environment check");
        assert_eq!(row.group, "Actions");
        assert!(row.enabled);

        model.set_query("settings");
        assert!(model.rows().iter().any(|row| row.key == "action:settings"));
    }

    #[test]
    fn palette_action_availability_follows_capabilities() {
        let shutdown = device("iPhone 17", Platform::Ios, DeviceState::ShutDown);
        let actions = action_items(&shutdown, false);

        assert!(actions
            .iter()
            .any(|row| row.key == "action:boot" && row.enabled));
        assert!(actions
            .iter()
            .any(|row| row.key == "action:shutdown" && !row.enabled));
        assert!(!actions.iter().any(|row| row.key == "action:rotate"));
        assert!(!actions.iter().any(|row| row.key == "action:shell"));

        let booted_ios = device("iPhone 17 Pro", Platform::Ios, DeviceState::Booted);
        let opt_in = action_items(&booted_ios, false);
        assert!(opt_in
            .iter()
            .any(|row| row.key == "action:rotate" && row.enabled && row.title.contains("opt-in")));
        assert!(!opt_in.iter().any(|row| row.key == "action:shell"));
        let enabled = action_items(&booted_ios, true);
        assert!(enabled
            .iter()
            .any(|row| row.key == "action:rotate" && row.enabled && row.title == "Rotate"));

        let booted = device("Pixel 9a", Platform::Android, DeviceState::Booted);
        let actions = action_items(&booted, false);
        assert!(actions
            .iter()
            .any(|row| row.key == "action:rotate" && row.enabled));
        assert!(actions
            .iter()
            .any(|row| row.key == "action:shell" && row.enabled));
        assert!(actions
            .iter()
            .any(|row| row.key == "action:shutdown" && row.enabled));
        assert!(actions
            .iter()
            .any(|row| row.key == "action:boot" && !row.enabled && !row.reason.is_empty()));
    }
}
