//! View-model for the Android Resources card.

use simrack_core::DeviceResources;

const MIB: f64 = 1024.0 * 1024.0;
const GIB: f64 = 1024.0 * MIB;

#[derive(Debug, Clone, Default)]
pub struct ResourceModel {
    resources: Option<DeviceResources>,
}

impl ResourceModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, resources: Option<DeviceResources>) {
        self.resources = resources;
    }

    pub fn clear(&mut self) {
        self.resources = None;
    }

    pub fn visible(&self) -> bool {
        self.resources.is_some()
    }

    pub fn resources(&self) -> Option<&DeviceResources> {
        self.resources.as_ref()
    }

    pub fn ram_mib(&self) -> f32 {
        self.map(|resources| resources.ram_bytes as f64 / MIB)
    }

    pub fn ram_min_mib(&self) -> f32 {
        self.map(|resources| resources.limits.ram_min_bytes as f64 / MIB)
    }

    pub fn ram_max_mib(&self) -> f32 {
        self.map(|resources| resources.limits.ram_max_bytes as f64 / MIB)
    }

    pub fn storage_gib(&self) -> f32 {
        self.map(|resources| resources.storage_bytes as f64 / GIB)
    }

    pub fn storage_min_gib(&self) -> f32 {
        self.map(|resources| resources.limits.storage_min_bytes as f64 / GIB)
    }

    pub fn storage_max_gib(&self) -> f32 {
        self.map(|resources| resources.limits.storage_max_bytes as f64 / GIB)
    }

    pub fn cores(&self) -> f32 {
        self.map(|resources| resources.cores as f64)
    }

    pub fn cores_min(&self) -> f32 {
        self.map(|resources| resources.limits.cores_min as f64)
    }

    pub fn cores_max(&self) -> f32 {
        self.map(|resources| resources.limits.cores_max as f64)
    }

    pub fn heap_mib(&self) -> f32 {
        self.map(|resources| resources.heap_bytes as f64 / MIB)
    }

    pub fn heap_min_mib(&self) -> f32 {
        self.map(|resources| resources.limits.heap_min_bytes as f64 / MIB)
    }

    pub fn heap_max_mib(&self) -> f32 {
        self.map(|resources| resources.limits.heap_max_bytes as f64 / MIB)
    }

    pub fn needs_cold_boot(&self) -> bool {
        self.resources
            .as_ref()
            .is_some_and(|resources| resources.needs_cold_boot)
    }

    pub fn needs_wipe(&self) -> bool {
        self.resources
            .as_ref()
            .is_some_and(|resources| resources.needs_wipe)
    }

    pub fn effective_ram_label(&self) -> String {
        let Some(effective) = self
            .resources
            .as_ref()
            .and_then(|resources| resources.effective_ram_bytes)
        else {
            return String::new();
        };
        let configured = self.resources.as_ref().map(|r| r.ram_bytes).unwrap_or(0);
        let effective_mib = (effective as f64 / MIB).round();
        if effective != configured {
            format!(
                "Emulator reports {effective_mib:.0} MiB (configured {:.0} MiB)",
                configured as f64 / MIB
            )
        } else {
            format!("Emulator reports {effective_mib:.0} MiB")
        }
    }

    pub fn warning(&self) -> String {
        if self.needs_wipe() {
            return "Storage size only applies after Wipe data, which erases app data.".to_string();
        }
        if self.needs_cold_boot() {
            return "Stop and cold boot to apply the new RAM, cores or heap.".to_string();
        }
        String::new()
    }

    fn map(&self, read: impl FnOnce(&DeviceResources) -> f64) -> f32 {
        self.resources
            .as_ref()
            .map(read)
            .map(|value| value as f32)
            .unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simrack_core::ResourceLimits;

    fn resources(needs_cold_boot: bool, needs_wipe: bool) -> DeviceResources {
        DeviceResources {
            ram_bytes: 4096 * 1024 * 1024,
            storage_bytes: 12 * 1024 * 1024 * 1024,
            cores: 6,
            heap_bytes: 512 * 1024 * 1024,
            limits: ResourceLimits {
                ram_min_bytes: 512 * 1024 * 1024,
                ram_max_bytes: 16 * 1024 * 1024 * 1024,
                storage_min_bytes: 1024 * 1024 * 1024,
                storage_max_bytes: 128 * 1024 * 1024 * 1024,
                cores_min: 1,
                cores_max: 12,
                heap_min_bytes: 16 * 1024 * 1024,
                heap_max_bytes: 1024 * 1024 * 1024,
            },
            effective_ram_bytes: Some(5 * 1024 * 1024 * 1024),
            needs_cold_boot,
            needs_wipe,
        }
    }

    #[test]
    fn resources_model_visibility_and_values() {
        let mut model = ResourceModel::new();
        assert!(!model.visible());
        assert_eq!(model.ram_mib(), 0.0);

        model.update(Some(resources(false, false)));
        assert!(model.visible());
        assert_eq!(model.ram_mib(), 4096.0);
        assert_eq!(model.ram_min_mib(), 512.0);
        assert_eq!(model.ram_max_mib(), 16384.0);
        assert_eq!(model.storage_gib(), 12.0);
        assert_eq!(model.cores(), 6.0);
        assert_eq!(model.heap_mib(), 512.0);
        assert_eq!(
            model.effective_ram_label(),
            "Emulator reports 5120 MiB (configured 4096 MiB)"
        );

        model.clear();
        assert!(!model.visible());
    }

    #[test]
    fn resources_model_warnings_prioritise_the_wipe() {
        let mut model = ResourceModel::new();
        model.update(Some(resources(true, false)));
        assert!(model.warning().contains("cold boot"));
        assert!(!model.warning().contains("erases"));

        model.update(Some(resources(false, true)));
        assert!(model.warning().contains("erases app data"));
        assert!(model.warning().contains("Wipe data"));

        model.update(Some(resources(false, false)));
        assert_eq!(model.warning(), "");
    }

    #[test]
    fn resources_model_limits_come_from_the_provider() {
        let mut model = ResourceModel::new();
        let mut value = resources(false, false);
        value.limits = ResourceLimits {
            ram_min_bytes: 1024 * 1024 * 1024,
            ram_max_bytes: 8 * 1024 * 1024 * 1024,
            storage_min_bytes: 2 * 1024 * 1024 * 1024,
            storage_max_bytes: 64 * 1024 * 1024 * 1024,
            cores_min: 2,
            cores_max: 8,
            heap_min_bytes: 64 * 1024 * 1024,
            heap_max_bytes: 768 * 1024 * 1024,
        };
        model.update(Some(value));
        assert_eq!(model.ram_min_mib(), 1024.0);
        assert_eq!(model.ram_max_mib(), 8192.0);
        assert_eq!(model.storage_min_gib(), 2.0);
        assert_eq!(model.storage_max_gib(), 64.0);
        assert_eq!(model.cores_min(), 2.0);
        assert_eq!(model.cores_max(), 8.0);
        assert_eq!(model.heap_min_mib(), 64.0);
        assert_eq!(model.heap_max_mib(), 768.0);
    }
}
