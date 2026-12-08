//! Android resource values and edits on top of `ConfigIni`.

use simrack_core::{DeviceResources, ResourceEdit, ResourceHost, ResourceLimits, SimError};

use crate::config_ini::{
    ConfigChange, ConfigIni, HostResources, MAX_CORES, MAX_HEAP_BYTES, MIN_DISK_BYTES,
    MIN_HEAP_BYTES, MIN_RAM_BYTES,
};

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;
const DEFAULT_RAM: u64 = 2048 * MIB;
const DEFAULT_STORAGE: u64 = 6 * GIB;
const DEFAULT_HEAP: u64 = 256 * MIB;

pub fn limits(config: &ConfigIni, host: ResourceHost) -> ResourceLimits {
    let ram = config.ram_bytes().unwrap_or(DEFAULT_RAM);
    ResourceLimits {
        ram_min_bytes: MIN_RAM_BYTES,
        ram_max_bytes: (host.ram_bytes / 2).max(MIN_RAM_BYTES),
        storage_min_bytes: MIN_DISK_BYTES,
        storage_max_bytes: host.free_disk_bytes.max(MIN_DISK_BYTES),
        cores_min: 1,
        cores_max: host.cpu_cores.clamp(1, MAX_CORES),
        heap_min_bytes: MIN_HEAP_BYTES,
        heap_max_bytes: ram.clamp(MIN_HEAP_BYTES, MAX_HEAP_BYTES),
    }
}

pub fn device_resources(
    config: &ConfigIni,
    host: ResourceHost,
    effective_ram_bytes: Option<u64>,
    needs_cold_boot: bool,
    needs_wipe: bool,
) -> DeviceResources {
    let limits = limits(config, host);
    DeviceResources {
        ram_bytes: config
            .ram_bytes()
            .unwrap_or(DEFAULT_RAM)
            .clamp(limits.ram_min_bytes, limits.ram_max_bytes),
        storage_bytes: config
            .disk_bytes()
            .unwrap_or(DEFAULT_STORAGE)
            .clamp(limits.storage_min_bytes, limits.storage_max_bytes),
        cores: config
            .cores()
            .unwrap_or(host.cpu_cores.clamp(1, 4))
            .clamp(limits.cores_min, limits.cores_max),
        heap_bytes: config
            .heap_bytes()
            .unwrap_or(DEFAULT_HEAP)
            .clamp(limits.heap_min_bytes, limits.heap_max_bytes),
        limits,
        effective_ram_bytes,
        needs_cold_boot,
        needs_wipe,
    }
}

/// Apply a partial edit. Setters leave unchanged keys untouched; the caller
/// writes the file only when a flag is set.
pub fn apply(
    config: &mut ConfigIni,
    edit: ResourceEdit,
    host: ResourceHost,
) -> Result<ConfigChange, SimError> {
    let host = HostResources {
        ram_bytes: host.ram_bytes,
        free_disk_bytes: host.free_disk_bytes,
        cpu_cores: host.cpu_cores,
    };
    let mut change = ConfigChange::default();

    // RAM first so the heap limit uses the new value.
    if let Some(ram) = edit.ram_bytes {
        let next = config.set_ram(ram, &host)?;
        change.needs_cold_boot |= next.needs_cold_boot;
        change.needs_wipe |= next.needs_wipe;
    }
    if let Some(cores) = edit.cores {
        let next = config.set_cores(cores, &host)?;
        change.needs_cold_boot |= next.needs_cold_boot;
        change.needs_wipe |= next.needs_wipe;
    }
    if let Some(storage) = edit.storage_bytes {
        let next = config.set_disk(storage, &host)?;
        change.needs_cold_boot |= next.needs_cold_boot;
        change.needs_wipe |= next.needs_wipe;
    }
    if let Some(heap) = edit.heap_bytes {
        let next = config.set_heap(heap, &host)?;
        change.needs_cold_boot |= next.needs_cold_boot;
        change.needs_wipe |= next.needs_wipe;
    }

    Ok(change)
}

/// Parse `MemTotal` from `/proc/meminfo`; the value is in kB.
pub fn parse_meminfo_total(text: &str) -> Option<u64> {
    let line = text.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kib = line.split_whitespace().nth(1)?.parse::<u64>().ok()?;
    Some(kib.saturating_mul(KIB))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> ResourceHost {
        ResourceHost {
            ram_bytes: 16 * GIB,
            free_disk_bytes: 200 * GIB,
            cpu_cores: 12,
        }
    }

    fn config() -> ConfigIni {
        ConfigIni::parse(
            "hw.ramSize=2048\n\
             disk.dataPartition.size=6G\n\
             hw.cpu.ncore=4\n\
             vm.heapSize=256\n",
        )
    }

    #[test]
    fn resources_limits_follow_config_ini() {
        let limits = limits(&config(), host());
        assert_eq!(limits.ram_min_bytes, 512 * MIB);
        assert_eq!(limits.ram_max_bytes, 8 * GIB);
        assert_eq!(limits.storage_min_bytes, GIB);
        assert_eq!(limits.storage_max_bytes, 200 * GIB);
        assert_eq!(limits.cores_min, 1);
        assert_eq!(limits.cores_max, 12);
        assert_eq!(limits.heap_min_bytes, 16 * MIB);
        assert_eq!(limits.heap_max_bytes, 1024 * MIB);
    }

    #[test]
    fn resources_apply_writes_only_changed_keys() {
        let mut config = config();
        let before = config.render();

        let unchanged = apply(
            &mut config,
            ResourceEdit {
                ram_bytes: Some(2048 * MIB),
                cores: Some(4),
                ..ResourceEdit::default()
            },
            host(),
        )
        .unwrap();
        assert!(!unchanged.needs_cold_boot);
        assert!(!unchanged.needs_wipe);
        assert_eq!(config.render(), before);

        let changed = apply(
            &mut config,
            ResourceEdit {
                ram_bytes: Some(4096 * MIB),
                ..ResourceEdit::default()
            },
            host(),
        )
        .unwrap();
        assert!(changed.needs_cold_boot);
        assert!(!changed.needs_wipe);
        assert!(config.render().contains("hw.ramSize=4096"));
        assert!(config.render().contains("hw.cpu.ncore=4"));
    }

    #[test]
    fn resources_storage_change_requires_a_wipe() {
        let mut config = config();
        let change = apply(
            &mut config,
            ResourceEdit {
                storage_bytes: Some(8 * GIB),
                ..ResourceEdit::default()
            },
            host(),
        )
        .unwrap();

        assert!(!change.needs_cold_boot);
        assert!(change.needs_wipe);
        assert!(config.render().contains("disk.dataPartition.size=8G"));
    }

    #[test]
    fn resources_defaults_are_clamped_to_host() {
        let small = ResourceHost {
            ram_bytes: 2 * GIB,
            free_disk_bytes: 2 * GIB,
            cpu_cores: 2,
        };
        let resources = device_resources(&ConfigIni::default(), small, None, false, false);
        assert_eq!(resources.ram_bytes, GIB);
        assert_eq!(resources.storage_bytes, 2 * GIB);
        assert_eq!(resources.cores, 2);
        assert_eq!(resources.heap_bytes, 256 * MIB);
        assert!(resources.ram_bytes <= resources.limits.ram_max_bytes);
        assert!(resources.storage_bytes <= resources.limits.storage_max_bytes);
    }

    #[test]
    fn resources_parse_meminfo_total() {
        let text = "MemTotal:       16324556 kB\nMemFree:         1234 kB\n";
        assert_eq!(parse_meminfo_total(text), Some(16_324_556 * 1024));
        assert_eq!(parse_meminfo_total("No memtotal here\n"), None);
    }
}
