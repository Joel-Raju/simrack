//! Domain types shared by the UI, CLI and providers.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;
use std::time::SystemTime;

use crate::error::SimError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Platform {
    Ios,
    Android,
}

impl Platform {
    pub fn id_prefix(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Ios => "iOS",
            Self::Android => "Android",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceState {
    ShutDown,
    Booting,
    Booted,
    ShuttingDown,
    Unknown,
}

impl fmt::Display for DeviceState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ShutDown => "Shut down",
            Self::Booting => "Booting",
            Self::Booted => "Booted",
            Self::ShuttingDown => "Shutting down",
            Self::Unknown => "Unknown",
        })
    }
}

/// A stable provider-qualified identifier: `ios:<udid>` or `android:<avd-name>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId {
    platform: Platform,
    value: String,
}

impl DeviceId {
    pub fn new(platform: Platform, value: impl Into<String>) -> Result<Self, SimError> {
        let value = value.into();
        validate_value(platform, &value).map_err(SimError::InvalidInput)?;
        Ok(Self { platform, value })
    }

    pub fn ios(value: impl Into<String>) -> Result<Self, SimError> {
        Self::new(Platform::Ios, value)
    }

    pub fn android(value: impl Into<String>) -> Result<Self, SimError> {
        Self::new(Platform::Android, value)
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.platform.id_prefix(), self.value)
    }
}

impl FromStr for DeviceId {
    type Err = SimError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parse_device_id(input).map_err(SimError::Parse)
    }
}

fn parse_device_id(input: &str) -> Result<DeviceId, String> {
    let (prefix, value) = input
        .split_once(':')
        .ok_or_else(|| format!("expected <platform>:<value>, got {input:?}"))?;

    if value.is_empty() {
        return Err("device id value is empty".to_string());
    }
    if value.contains(':') {
        return Err("device id contains more than one ':'".to_string());
    }

    let platform = match prefix {
        "ios" => Platform::Ios,
        "android" => Platform::Android,
        other => return Err(format!("unknown platform prefix {other:?}")),
    };

    validate_value(platform, value)?;
    Ok(DeviceId {
        platform,
        value: value.to_string(),
    })
}

fn validate_value(platform: Platform, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err("device id value is empty".to_string());
    }

    match platform {
        Platform::Ios => {
            if !is_uuid(value) {
                return Err(format!("iOS device id must be a UUID, got {value:?}"));
            }
        }
        Platform::Android => {
            if !value
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
            {
                return Err(format!(
                    "Android AVD name may only contain letters, digits, '.', '_' and '-', got {value:?}"
                ));
            }
        }
    }

    Ok(())
}

fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }

    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            if *byte != b'-' {
                return false;
            }
        } else if !byte.is_ascii_hexdigit() {
            return false;
        }
    }

    true
}

/// A device as shown in the sidebar and console.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: DeviceId,
    pub platform: Platform,
    pub name: String,
    pub os_version: String,
    pub model: String,
    pub state: DeviceState,
    pub disk_bytes: Option<u64>,
    pub last_used: Option<SystemTime>,
    pub pinned: bool,
    /// Android emulator serial while the device is running.
    pub serial: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    Boot,
    Shutdown,
    Restart,
    Wipe,
    Delete,
    Screenshot,
    Record,
    Rotate,
    Location,
    OpenShell,
    OpenUrl,
    Push,
    Appearance,
    AirplaneMode,
    StatusBar,
    AddMedia,
    Install,
    ResourceEdit,
    CameraConfig,
}

impl fmt::Display for Capability {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Boot => "Boot",
            Self::Shutdown => "Shut down",
            Self::Restart => "Restart",
            Self::Wipe => "Wipe",
            Self::Delete => "Delete",
            Self::Screenshot => "Screenshot",
            Self::Record => "Record",
            Self::Rotate => "Rotate",
            Self::Location => "Location",
            Self::OpenShell => "Open shell",
            Self::OpenUrl => "Open URL",
            Self::Push => "Push",
            Self::Appearance => "Appearance",
            Self::AirplaneMode => "Airplane mode",
            Self::StatusBar => "Status bar",
            Self::AddMedia => "Add media",
            Self::Install => "Install",
            Self::ResourceEdit => "Edit resources",
            Self::CameraConfig => "Camera",
        })
    }
}

/// A set of capabilities supported by a provider or a specific device state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapabilitySet(BTreeSet<Capability>);

impl CapabilitySet {
    pub fn new() -> Self {
        Self(BTreeSet::new())
    }

    pub fn insert(&mut self, capability: Capability) {
        self.0.insert(capability);
    }

    pub fn remove(&mut self, capability: Capability) {
        self.0.remove(&capability);
    }

    pub fn contains(&self, capability: Capability) -> bool {
        self.0.contains(&capability)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Capability> {
        self.0.iter()
    }
}

impl FromIterator<Capability> for CapabilitySet {
    fn from_iter<T: IntoIterator<Item = Capability>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for CapabilitySet {
    type Item = Capability;
    type IntoIter = std::collections::btree_set::IntoIter<Capability>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a CapabilitySet {
    type Item = &'a Capability;
    type IntoIter = std::collections::btree_set::Iter<'a, Capability>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BootOptions {
    pub cold: bool,
    pub headless: bool,
}

/// Inputs for creating a new device. The meanings are provider-specific:
/// iOS uses a simulator device type + runtime identifier; Android uses a
/// hardware profile + system image package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateOptions {
    pub name: String,
    pub device_type: String,
    pub runtime: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const IOS_UDID: &str = "123E4567-E89B-12D3-A456-426614174000";

    #[test]
    fn device_ids_roundtrip() {
        let ios = DeviceId::ios(IOS_UDID).unwrap();
        assert_eq!(ios.platform(), Platform::Ios);
        assert_eq!(ios.value(), IOS_UDID);
        assert_eq!(ios.to_string(), format!("ios:{IOS_UDID}"));
        let parsed: DeviceId = ios.to_string().parse().unwrap();
        assert_eq!(parsed, ios);

        let android = DeviceId::android("Pixel_9a").unwrap();
        assert_eq!(android.platform(), Platform::Android);
        assert_eq!(android.to_string(), "android:Pixel_9a");
        assert_eq!("android:Pixel_9a".parse::<DeviceId>().unwrap(), android);
    }

    #[test]
    fn device_ids_reject_malformed_input() {
        for input in [
            "",
            "ios",
            "ios:",
            "windows:abc",
            "ios:not-a-uuid",
            "ios:123E4567-E89B-12D3-A456-42661417400",
            "ios:123E4567-E89B-12D3-A456-426614174000:extra",
            "android:",
            "android:bad name",
            "android:a:b",
            "android:ünïcode",
        ] {
            assert!(
                matches!(input.parse::<DeviceId>(), Err(SimError::Parse(_))),
                "{input:?} should be rejected"
            );
        }
    }

    #[test]
    fn capability_set_operations() {
        let mut set = CapabilitySet::new();
        assert!(set.is_empty());
        set.insert(Capability::Boot);
        set.insert(Capability::Boot);
        set.insert(Capability::Screenshot);
        assert_eq!(set.len(), 2);
        assert!(set.contains(Capability::Boot));
        assert!(!set.contains(Capability::Wipe));

        set.remove(Capability::Boot);
        assert!(!set.contains(Capability::Boot));

        let extra: CapabilitySet = [Capability::Wipe, Capability::Delete].into_iter().collect();
        let combined: CapabilitySet = set.into_iter().chain(extra).collect();
        assert_eq!(
            combined.iter().copied().collect::<Vec<_>>(),
            vec![Capability::Wipe, Capability::Delete, Capability::Screenshot]
        );
    }

    #[test]
    fn display_and_defaults() {
        assert_eq!(Platform::Ios.to_string(), "iOS");
        assert_eq!(Platform::Android.id_prefix(), "android");
        assert_eq!(DeviceState::ShutDown.to_string(), "Shut down");
        assert_eq!(Capability::OpenUrl.to_string(), "Open URL");
        let options = BootOptions::default();
        assert!(!options.cold);
        assert!(!options.headless);
    }
}
