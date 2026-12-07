//! Store, diffing and stable device ordering.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tokio::sync::watch;

use crate::domain::{Device, DeviceId, DeviceState};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Diff {
    pub added: Vec<Device>,
    pub removed: Vec<DeviceId>,
    pub changed: Vec<Device>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// The UI-independent device store. Subscribers get an `Arc` snapshot.
#[derive(Debug, Clone)]
pub struct Store {
    sender: watch::Sender<Arc<Vec<Device>>>,
    receiver: watch::Receiver<Arc<Vec<Device>>>,
}

impl Default for Store {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl Store {
    pub fn new(initial: Vec<Device>) -> Self {
        let (sender, receiver) = watch::channel(Arc::new(sort_devices(initial)));
        Self { sender, receiver }
    }

    pub fn subscribe(&self) -> watch::Receiver<Arc<Vec<Device>>> {
        self.receiver.clone()
    }

    pub fn snapshot(&self) -> Arc<Vec<Device>> {
        self.receiver.borrow().clone()
    }

    /// Apply a full provider snapshot. Returns `None` when nothing changed.
    pub fn apply(&self, devices: Vec<Device>) -> Option<Diff> {
        let next = sort_devices(devices);
        let previous = self.receiver.borrow().clone();
        let diff = diff(&previous, &next);
        if diff.is_empty() {
            return None;
        }

        let _ = self.sender.send(Arc::new(next));
        Some(diff)
    }
}

fn diff(previous: &[Device], next: &[Device]) -> Diff {
    let previous_by_id: BTreeMap<&DeviceId, &Device> =
        previous.iter().map(|device| (&device.id, device)).collect();
    let next_ids: BTreeSet<&DeviceId> = next.iter().map(|device| &device.id).collect();

    let mut added = Vec::new();
    let mut changed = Vec::new();

    for device in next {
        match previous_by_id.get(&device.id) {
            None => added.push(device.clone()),
            Some(old) if *old != device => changed.push(device.clone()),
            Some(_) => {}
        }
    }

    let removed = previous
        .iter()
        .filter(|device| !next_ids.contains(&device.id))
        .map(|device| device.id.clone())
        .collect();

    Diff {
        added,
        removed,
        changed,
    }
}

fn sort_devices(mut devices: Vec<Device>) -> Vec<Device> {
    devices.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| state_rank(a.state).cmp(&state_rank(b.state)))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    devices
}

fn state_rank(state: DeviceState) -> u8 {
    match state {
        DeviceState::Booted => 0,
        DeviceState::Booting => 1,
        DeviceState::ShuttingDown => 2,
        DeviceState::ShutDown => 3,
        DeviceState::Unknown => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Platform;

    fn device(name: &str, state: DeviceState, pinned: bool) -> Device {
        let id = DeviceId::android(name).unwrap();
        Device {
            platform: Platform::Android,
            id,
            name: name.to_string(),
            os_version: "Android 15".to_string(),
            model: "Pixel".to_string(),
            state,
            disk_bytes: None,
            last_used: None,
            pinned,
            serial: None,
        }
    }

    #[test]
    fn store_apply_reports_added_removed_and_changed() {
        let a = device("a", DeviceState::Booted, false);
        let b = device("b", DeviceState::ShutDown, false);
        let store = Store::new(vec![a.clone(), b.clone()]);
        let receiver = store.subscribe();

        let a_booting = device("a", DeviceState::Booting, false);
        let c = device("c", DeviceState::Booted, false);

        let diff = store
            .apply(vec![a_booting.clone(), c.clone()])
            .expect("snapshot changed");

        assert_eq!(diff.added, vec![c.clone()]);
        assert_eq!(diff.changed, vec![a_booting.clone()]);
        assert_eq!(diff.removed, vec![b.id.clone()]);
        assert!(receiver.has_changed().unwrap());

        let snapshot = store.snapshot();
        assert_eq!(snapshot.len(), 2);
        assert!(snapshot.contains(&c));
    }

    #[test]
    fn store_identical_snapshot_does_not_publish() {
        let a = device("a", DeviceState::Booted, false);
        let store = Store::new(vec![a.clone()]);
        let receiver = store.subscribe();

        assert!(store.apply(vec![a]).is_none());
        assert!(!receiver.has_changed().unwrap());
    }

    #[test]
    fn store_ordering_is_pinned_then_state_then_name() {
        let z = device("z", DeviceState::Booted, false);
        let a = device("a", DeviceState::ShutDown, false);
        let m = device("m", DeviceState::Booted, true);
        let b = device("b", DeviceState::Booting, false);

        let store = Store::new(vec![z, a, b, m]);
        let names: Vec<String> = store
            .snapshot()
            .iter()
            .map(|device| device.name.clone())
            .collect();

        assert_eq!(names, ["m", "z", "b", "a"]);
    }
}
