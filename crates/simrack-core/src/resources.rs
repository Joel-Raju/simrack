//! Platform-neutral Android resource values shared by the provider and the
//! console card. Android-specific limits are filled by the adapter.

/// Host capacity used to validate edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceHost {
    pub ram_bytes: u64,
    pub free_disk_bytes: u64,
    pub cpu_cores: u32,
}

/// Inclusive sliders bounds for one device. Android computes these from
/// `ConfigIni` validation and the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    pub ram_min_bytes: u64,
    pub ram_max_bytes: u64,
    pub storage_min_bytes: u64,
    pub storage_max_bytes: u64,
    pub cores_min: u32,
    pub cores_max: u32,
    pub heap_min_bytes: u64,
    pub heap_max_bytes: u64,
}

/// Current configured resources plus whether they are active yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceResources {
    pub ram_bytes: u64,
    pub storage_bytes: u64,
    pub cores: u32,
    pub heap_bytes: u64,
    pub limits: ResourceLimits,
    /// Read from `/proc/meminfo` when the emulator is running.
    pub effective_ram_bytes: Option<u64>,
    /// A RAM/cores/heap change needs a stop and cold boot.
    pub needs_cold_boot: bool,
    /// A data-partition change only applies after a wipe.
    pub needs_wipe: bool,
}

/// A partial edit. Unset fields are left alone; `set_resources` writes only
/// the keys that actually change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResourceEdit {
    pub ram_bytes: Option<u64>,
    pub storage_bytes: Option<u64>,
    pub cores: Option<u32>,
    pub heap_bytes: Option<u64>,
}

impl ResourceEdit {
    pub fn is_empty(&self) -> bool {
        self.ram_bytes.is_none()
            && self.storage_bytes.is_none()
            && self.cores.is_none()
            && self.heap_bytes.is_none()
    }
}
