//! Sidebar view-model: filtering, fuzzy search, selection and minimal model
//! updates.

use std::collections::BTreeSet;
use std::rc::Rc;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use simrack_core::{Device, DeviceId, DeviceState, Platform};
use slint::{Model, ModelRc, VecModel};

use crate::DeviceRow;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SidebarFilter {
    #[default]
    All,
    Ios,
    Android,
}

impl SidebarFilter {
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Ios,
            2 => Self::Android,
            _ => Self::All,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            Self::All => 0,
            Self::Ios => 1,
            Self::Android => 2,
        }
    }

    fn accepts(self, platform: Platform) -> bool {
        match self {
            Self::All => true,
            Self::Ios => platform == Platform::Ios,
            Self::Android => platform == Platform::Android,
        }
    }
}

pub struct SidebarModel {
    devices: Vec<Device>,
    query: String,
    filter: SidebarFilter,
    selected: Option<DeviceId>,
    rows: Vec<DeviceRow>,
    model: Rc<VecModel<DeviceRow>>,
}

impl Default for SidebarModel {
    fn default() -> Self {
        Self::new()
    }
}

impl SidebarModel {
    pub fn new() -> Self {
        Self {
            devices: Vec::new(),
            query: String::new(),
            filter: SidebarFilter::All,
            selected: None,
            rows: Vec::new(),
            model: Rc::new(VecModel::default()),
        }
    }

    pub fn model(&self) -> ModelRc<DeviceRow> {
        ModelRc::from(self.model.clone())
    }

    pub fn rows(&self) -> &[DeviceRow] {
        &self.rows
    }

    pub fn total_count(&self) -> usize {
        self.devices.len()
    }

    pub fn selected_id(&self) -> Option<String> {
        self.selected.as_ref().map(ToString::to_string)
    }

    pub fn selected_device(&self) -> Option<Device> {
        let selected = self.selected.as_ref()?;
        self.devices
            .iter()
            .find(|device| &device.id == selected)
            .cloned()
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

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool) {
        if let Some(device) = self
            .devices
            .iter_mut()
            .find(|device| device.id.to_string() == id)
        {
            device.pinned = pinned;
            self.rebuild();
        }
    }

    pub fn set_query(&mut self, query: &str) {
        if self.query != query {
            self.query = query.to_string();
            self.rebuild();
        }
    }

    pub fn set_filter(&mut self, filter: SidebarFilter) {
        if self.filter != filter {
            self.filter = filter;
            self.rebuild();
        }
    }

    pub fn select(&mut self, id: &str) {
        self.selected = self
            .devices
            .iter()
            .find(|device| device.id.to_string() == id)
            .map(|device| device.id.clone());
    }

    pub fn select_next(&mut self) -> Option<String> {
        self.step_selection(1)
    }

    pub fn select_previous(&mut self) -> Option<String> {
        self.step_selection(-1)
    }

    fn step_selection(&mut self, delta: isize) -> Option<String> {
        let ids: Vec<String> = self.rows.iter().map(|row| row.id.to_string()).collect();
        if ids.is_empty() {
            return None;
        }

        let current = self.selected.as_ref().and_then(|selected| {
            let selected = selected.to_string();
            ids.iter().position(|id| id == &selected)
        });
        let index = match (current, delta) {
            (Some(current), 1) => (current + 1) % ids.len(),
            (Some(current), _) => (current + ids.len() - 1) % ids.len(),
            (None, 1) => 0,
            (None, _) => ids.len() - 1,
        };

        self.select(&ids[index]);
        self.selected_id()
    }

    fn rebuild(&mut self) {
        let pattern = if self.query.trim().is_empty() {
            None
        } else {
            Some(Pattern::parse(
                &self.query,
                CaseMatching::Ignore,
                Normalization::Smart,
            ))
        };
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buffer = Vec::new();

        let mut visible: Vec<&Device> = self
            .devices
            .iter()
            .filter(|device| self.filter.accepts(device.platform))
            .filter(|device| {
                pattern.as_ref().is_none_or(|pattern| {
                    let haystack = format!("{} {}", device.name, device.os_version);
                    pattern
                        .score(Utf32Str::new(&haystack, &mut buffer), &mut matcher)
                        .is_some()
                })
            })
            .collect();

        visible.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| state_rank(a.state).cmp(&state_rank(b.state)))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });

        self.rows = visible
            .into_iter()
            .map(|device| DeviceRow {
                id: device.id.to_string().into(),
                name: device.name.clone().into(),
                caption: caption(device).into(),
                state: device.state.to_string().into(),
                pinned: device.pinned,
            })
            .collect();

        apply_rows(&VecSink(&self.model), &self.rows);
    }
}

fn caption(device: &Device) -> String {
    let mut caption = format!("{} · {}", device.os_version, device.state);
    if let Some(bytes) = device.disk_bytes {
        caption.push_str(" · ");
        caption.push_str(&format_bytes(bytes));
    }
    caption
}

fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * MIB;

    if bytes as f64 >= GIB {
        format!("{:.0} GB", bytes as f64 / GIB)
    } else {
        format!("{:.0} MB", bytes as f64 / MIB)
    }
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

/// Minimal row operations. Inserting one device must not rebuild the model.
fn apply_rows(sink: &impl RowSink, target: &[DeviceRow]) {
    let target_ids: BTreeSet<&str> = target.iter().map(|row| row.id.as_str()).collect();

    let mut index = sink.len();
    while index > 0 {
        index -= 1;
        if !target_ids.contains(sink.id_at(index).as_str()) {
            sink.remove_row(index);
        }
    }

    for (index, row) in target.iter().enumerate() {
        if index >= sink.len() {
            sink.insert_row(index, row.clone());
            continue;
        }

        if sink.id_at(index) == row.id.as_str() {
            if sink.row_at(index) != *row {
                sink.set_row(index, row.clone());
            }
        } else {
            if let Some(position) =
                ((index + 1)..sink.len()).find(|&position| sink.id_at(position) == row.id.as_str())
            {
                sink.remove_row(position);
            }
            sink.insert_row(index, row.clone());
        }
    }

    while sink.len() > target.len() {
        sink.remove_row(sink.len() - 1);
    }
}

trait RowSink {
    fn len(&self) -> usize;
    fn id_at(&self, index: usize) -> String;
    fn row_at(&self, index: usize) -> DeviceRow;
    fn set_row(&self, index: usize, row: DeviceRow);
    fn insert_row(&self, index: usize, row: DeviceRow);
    fn remove_row(&self, index: usize);
}

struct VecSink<'a>(&'a VecModel<DeviceRow>);

impl RowSink for VecSink<'_> {
    fn len(&self) -> usize {
        self.0.row_count()
    }

    fn id_at(&self, index: usize) -> String {
        self.0
            .row_data(index)
            .map(|row| row.id.to_string())
            .unwrap_or_default()
    }

    fn row_at(&self, index: usize) -> DeviceRow {
        self.0.row_data(index).unwrap_or_default()
    }

    fn set_row(&self, index: usize, row: DeviceRow) {
        self.0.set_row_data(index, row);
    }

    fn insert_row(&self, index: usize, row: DeviceRow) {
        self.0.insert(index, row);
    }

    fn remove_row(&self, index: usize) {
        self.0.remove(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::time::SystemTime;

    fn device(
        name: &str,
        platform: Platform,
        state: DeviceState,
        os_version: &str,
        pinned: bool,
    ) -> Device {
        Device {
            id: match platform {
                Platform::Ios => DeviceId::ios("123E4567-E89B-12D3-A456-426614174000").unwrap(),
                Platform::Android => DeviceId::android(name.replace(' ', "_")).unwrap(),
            },
            platform,
            name: name.to_string(),
            os_version: os_version.to_string(),
            model: "Pixel".to_string(),
            state,
            disk_bytes: None,
            last_used: None::<SystemTime>,
            pinned,
            serial: None,
        }
    }

    fn ids(model: &SidebarModel) -> Vec<String> {
        model.rows().iter().map(|row| row.id.to_string()).collect()
    }

    #[test]
    fn sidebar_filter_and_search_table() {
        let mut model = SidebarModel::new();
        model.set_devices(&[
            device(
                "Pixel 9a",
                Platform::Android,
                DeviceState::Booted,
                "Android 16 (API 36)",
                false,
            ),
            device(
                "Pixel 8",
                Platform::Android,
                DeviceState::ShutDown,
                "Android 15 (API 35)",
                false,
            ),
            device(
                "iPhone 17 Pro",
                Platform::Ios,
                DeviceState::ShutDown,
                "iOS 26.2",
                false,
            ),
        ]);

        assert_eq!(model.rows().len(), 3);

        model.set_filter(SidebarFilter::Android);
        assert_eq!(ids(&model), ["android:Pixel_9a", "android:Pixel_8"]);

        model.set_query("pixel 9");
        assert_eq!(ids(&model), ["android:Pixel_9a"]);

        model.set_query("android 16");
        assert_eq!(ids(&model), ["android:Pixel_9a"]);

        model.set_filter(SidebarFilter::Ios);
        assert!(model.rows().is_empty());

        model.set_query("iphone");
        assert_eq!(ids(&model), ["ios:123E4567-E89B-12D3-A456-426614174000"]);

        model.set_query("no such device");
        assert!(model.rows().is_empty());
    }

    #[test]
    fn sidebar_next_and_previous_device_wrap() {
        let mut model = SidebarModel::new();
        let a = device(
            "Pixel 9a",
            Platform::Android,
            DeviceState::ShutDown,
            "Android 16",
            false,
        );
        let b = device(
            "Pixel 8",
            Platform::Android,
            DeviceState::ShutDown,
            "Android 15",
            false,
        );
        model.set_devices(&[a, b]);

        assert_eq!(model.selected_id(), None);
        assert_eq!(model.select_next().as_deref(), Some("android:Pixel_8"));
        assert_eq!(model.select_next().as_deref(), Some("android:Pixel_9a"));
        assert_eq!(model.select_next().as_deref(), Some("android:Pixel_8"));
        assert_eq!(model.select_previous().as_deref(), Some("android:Pixel_9a"));
    }

    #[test]
    fn sidebar_selection_survives_list_updates() {
        let mut model = SidebarModel::new();
        let a = device(
            "Pixel 9a",
            Platform::Android,
            DeviceState::Booted,
            "Android 16",
            false,
        );
        let b = device(
            "Pixel 8",
            Platform::Android,
            DeviceState::ShutDown,
            "Android 15",
            false,
        );
        let c = device(
            "iPhone 17",
            Platform::Ios,
            DeviceState::ShutDown,
            "iOS 26.2",
            false,
        );

        model.set_devices(&[a.clone(), b.clone()]);
        model.select("android:Pixel_9a");
        assert_eq!(model.selected_id().as_deref(), Some("android:Pixel_9a"));

        model.set_devices(&[a.clone(), b.clone(), c.clone()]);
        assert_eq!(model.selected_id().as_deref(), Some("android:Pixel_9a"));

        model.set_devices(&[b, c]);
        assert_eq!(model.selected_id(), None);
    }

    #[test]
    fn sidebar_sorts_pinned_then_state_then_name() {
        let mut model = SidebarModel::new();
        model.set_devices(&[
            device(
                "z",
                Platform::Android,
                DeviceState::ShutDown,
                "Android 16",
                false,
            ),
            device(
                "a",
                Platform::Android,
                DeviceState::Booted,
                "Android 16",
                true,
            ),
            device(
                "c",
                Platform::Android,
                DeviceState::Booted,
                "Android 16",
                false,
            ),
        ]);

        assert_eq!(ids(&model), ["android:a", "android:c", "android:z"]);
    }

    #[test]
    fn sidebar_empty_rows_are_reported() {
        let mut model = SidebarModel::new();
        model.set_devices(&[]);
        assert!(model.rows().is_empty());
        assert_eq!(model.total_count(), 0);
    }

    #[derive(Default)]
    struct CountingSink {
        rows: RefCell<Vec<DeviceRow>>,
        inserts: Cell<usize>,
        removes: Cell<usize>,
        sets: Cell<usize>,
    }

    impl CountingSink {
        fn with(rows: Vec<DeviceRow>) -> Self {
            Self {
                rows: RefCell::new(rows),
                ..Self::default()
            }
        }
    }

    impl RowSink for CountingSink {
        fn len(&self) -> usize {
            self.rows.borrow().len()
        }

        fn id_at(&self, index: usize) -> String {
            self.rows
                .borrow()
                .get(index)
                .map(|row| row.id.to_string())
                .unwrap_or_default()
        }

        fn row_at(&self, index: usize) -> DeviceRow {
            self.rows.borrow().get(index).cloned().unwrap_or_default()
        }

        fn set_row(&self, index: usize, row: DeviceRow) {
            self.sets.set(self.sets.get() + 1);
            if let Some(slot) = self.rows.borrow_mut().get_mut(index) {
                *slot = row;
            }
        }

        fn insert_row(&self, index: usize, row: DeviceRow) {
            self.inserts.set(self.inserts.get() + 1);
            self.rows.borrow_mut().insert(index, row);
        }

        fn remove_row(&self, index: usize) {
            self.removes.set(self.removes.get() + 1);
            self.rows.borrow_mut().remove(index);
        }
    }

    fn row(id: &str) -> DeviceRow {
        DeviceRow {
            id: id.into(),
            name: id.into(),
            caption: id.into(),
            state: "Booted".into(),
            pinned: false,
        }
    }

    #[test]
    fn sidebar_model_diff_is_minimal() {
        let sink = CountingSink::with(vec![row("a"), row("b")]);
        apply_rows(&sink, &[row("a"), row("b"), row("c")]);
        assert_eq!((sink.inserts.get(), sink.removes.get()), (1, 0));

        let sink = CountingSink::with(vec![row("a"), row("b"), row("c")]);
        apply_rows(&sink, &[row("a"), row("c")]);
        assert_eq!((sink.inserts.get(), sink.removes.get()), (0, 1));

        let mut changed = row("b");
        changed.caption = "changed".into();
        let sink = CountingSink::with(vec![row("a"), row("b")]);
        apply_rows(&sink, &[row("a"), changed]);
        assert_eq!(
            (sink.inserts.get(), sink.removes.get(), sink.sets.get()),
            (0, 0, 1)
        );
    }
}
