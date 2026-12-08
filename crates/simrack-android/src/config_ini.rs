//! A comment-preserving AVD `config.ini` model with typed setters and atomic
//! writes. Parsing and rendering preserve comments, key order, unknown keys and
//! line endings when nothing changes.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use simrack_core::SimError;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;
pub const MIN_RAM_BYTES: u64 = 512 * MIB;
pub const MIN_HEAP_BYTES: u64 = 16 * MIB;
pub const MAX_HEAP_BYTES: u64 = 1024 * MIB;
pub const MIN_DISK_BYTES: u64 = GIB;
pub const MAX_CORES: u32 = 16;

/// Host capacity used to validate edits. Injected so tests do not depend on
/// the machine running them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostResources {
    /// Total physical memory.
    pub ram_bytes: u64,
    /// Space available for the AVD data partition.
    pub free_disk_bytes: u64,
    /// Logical CPU count.
    pub cpu_cores: u32,
}

/// Which camera slot a setter targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraPosition {
    Back,
    Front,
}

impl CameraPosition {
    fn key(self) -> &'static str {
        match self {
            Self::Back => "hw.camera.back",
            Self::Front => "hw.camera.front",
        }
    }
}

/// Values accepted by the emulator for `hw.camera.back` and `hw.camera.front`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    None,
    Emulated,
    VirtualScene,
    Webcam,
}

impl CameraMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Emulated => "emulated",
            Self::VirtualScene => "virtualscene",
            Self::Webcam => "webcam0",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "none" => Some(Self::None),
            "emulated" => Some(Self::Emulated),
            "virtualscene" => Some(Self::VirtualScene),
            "webcam0" => Some(Self::Webcam),
            _ => None,
        }
    }
}

/// What the caller must do before an edited config takes effect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConfigChange {
    /// The emulator must be stopped and started again (RAM, CPU count, heap).
    pub needs_cold_boot: bool,
    /// The data partition only resizes after a wipe (a cold boot is not enough).
    pub needs_wipe: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigIni {
    lines: Vec<ConfigLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConfigLine {
    raw: String,
    key: Option<String>,
    value: Option<String>,
}

impl ConfigIni {
    pub fn parse(input: &str) -> Self {
        let lines = input.split_inclusive('\n').map(parse_line).collect();
        Self { lines }
    }

    pub fn load(path: &Path) -> Result<Self, SimError> {
        let text = fs::read_to_string(path)?;
        Ok(Self::parse(&text))
    }

    /// Render the file exactly as it was parsed, including unknown keys and
    /// comments.
    pub fn render(&self) -> String {
        self.lines.iter().map(|line| line.raw.as_str()).collect()
    }

    /// Write the file atomically: a temp file in the same directory, then
    /// rename over the original. A failure leaves the original untouched.
    pub fn write_atomic(&self, path: &Path) -> Result<(), SimError> {
        let directory = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        let temp_path = temporary_path(directory, path);

        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)?;
            file.write_all(self.render().as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp_path, path)?;
            Ok(())
        })();

        if result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
        result
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines
            .iter()
            .find(|line| line.key.as_deref() == Some(key))
            .and_then(|line| line.value.as_deref())
    }

    /// Configured RAM in bytes. Plain values are interpreted as MiB.
    pub fn ram_bytes(&self) -> Option<u64> {
        self.get("hw.ramSize").and_then(parse_size)
    }

    /// Configured data-partition size in bytes.
    pub fn disk_bytes(&self) -> Option<u64> {
        self.get("disk.dataPartition.size").and_then(parse_size)
    }

    /// Configured VM heap in bytes.
    pub fn heap_bytes(&self) -> Option<u64> {
        self.get("vm.heapSize").and_then(parse_size)
    }

    pub fn cores(&self) -> Option<u32> {
        self.get("hw.cpu.ncore")
            .and_then(|value| value.trim().parse().ok())
    }

    pub fn camera(&self, position: CameraPosition) -> Option<CameraMode> {
        self.get(position.key()).and_then(CameraMode::parse)
    }

    /// Set RAM in bytes. Values are whole MiB and at most half of host RAM.
    pub fn set_ram(&mut self, bytes: u64, host: &HostResources) -> Result<ConfigChange, SimError> {
        require_mib(bytes, "RAM")?;
        if self.ram_bytes() == Some(bytes) {
            return Ok(ConfigChange::default());
        }

        let max = host.ram_bytes / 2;
        if !(MIN_RAM_BYTES..=max).contains(&bytes) {
            return Err(invalid(format!(
                "RAM must be between {} MB and {} MB",
                MIN_RAM_BYTES / MIB,
                max / MIB
            )));
        }

        let value = format_size(self.get("hw.ramSize"), bytes, SizeUnit::Mib);
        self.set_value("hw.ramSize", value);
        Ok(ConfigChange {
            needs_cold_boot: true,
            needs_wipe: false,
        })
    }

    /// Set the CPU core count, capped by host cores (and 16).
    pub fn set_cores(
        &mut self,
        cores: u32,
        host: &HostResources,
    ) -> Result<ConfigChange, SimError> {
        if self.cores() == Some(cores) {
            return Ok(ConfigChange::default());
        }

        let max = host.cpu_cores.clamp(1, MAX_CORES);
        if !(1..=max).contains(&cores) {
            return Err(invalid(format!("CPU cores must be between 1 and {max}")));
        }

        self.set_value("hw.cpu.ncore", cores.to_string());
        Ok(ConfigChange {
            needs_cold_boot: true,
            needs_wipe: false,
        })
    }

    /// Set the VM heap in bytes. The heap must fit inside the configured RAM.
    pub fn set_heap(&mut self, bytes: u64, host: &HostResources) -> Result<ConfigChange, SimError> {
        require_mib(bytes, "heap")?;
        if self.heap_bytes() == Some(bytes) {
            return Ok(ConfigChange::default());
        }

        let ram_limit = self.ram_bytes().unwrap_or(host.ram_bytes / 2);
        let max = ram_limit.min(MAX_HEAP_BYTES);
        if !(MIN_HEAP_BYTES..=max).contains(&bytes) {
            return Err(invalid(format!(
                "heap must be between {} MB and {} MB",
                MIN_HEAP_BYTES / MIB,
                max / MIB
            )));
        }

        let value = format_size(self.get("vm.heapSize"), bytes, SizeUnit::Mib);
        self.set_value("vm.heapSize", value);
        Ok(ConfigChange {
            needs_cold_boot: true,
            needs_wipe: false,
        })
    }

    /// Set the data partition in bytes. This requires a wipe, not just a cold
    /// boot; the caller must confirm because a wipe erases app data.
    pub fn set_disk(&mut self, bytes: u64, host: &HostResources) -> Result<ConfigChange, SimError> {
        require_mib(bytes, "data partition")?;
        if self.disk_bytes() == Some(bytes) {
            return Ok(ConfigChange::default());
        }

        if !(MIN_DISK_BYTES..=host.free_disk_bytes).contains(&bytes) {
            return Err(invalid(format!(
                "data partition must be between {} GB and {} GB (free disk)",
                MIN_DISK_BYTES / GIB,
                host.free_disk_bytes / GIB
            )));
        }

        let value = format_size(self.get("disk.dataPartition.size"), bytes, SizeUnit::Gib);
        self.set_value("disk.dataPartition.size", value);
        Ok(ConfigChange {
            needs_cold_boot: false,
            needs_wipe: true,
        })
    }

    /// Set a camera slot. Camera changes apply on the next boot without a wipe.
    pub fn set_camera(&mut self, position: CameraPosition, mode: CameraMode) -> ConfigChange {
        if self.get(position.key()) != Some(mode.as_str()) {
            self.set_value(position.key(), mode.as_str().to_string());
        }
        ConfigChange::default()
    }

    fn set_value(&mut self, key: &str, value: String) {
        if let Some(line) = self
            .lines
            .iter_mut()
            .find(|line| line.key.as_deref() == Some(key))
        {
            if line.value.as_deref() == Some(value.as_str()) {
                return;
            }
            let ending = if line.raw.ends_with("\r\n") {
                "\r\n"
            } else if line.raw.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            line.raw = format!("{key}={value}{ending}");
            line.value = Some(value);
            return;
        }

        if let Some(last) = self.lines.last_mut() {
            if !last.raw.ends_with('\n') {
                last.raw.push('\n');
            }
        }
        self.lines.push(ConfigLine {
            raw: format!("{key}={value}\n"),
            key: Some(key.to_string()),
            value: Some(value),
        });
    }
}

impl fmt::Display for ConfigIni {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.render())
    }
}

fn parse_line(line: &str) -> ConfigLine {
    let trimmed = line.trim();
    let (key, value) = if trimmed.is_empty() || trimmed.starts_with('#') {
        (None, None)
    } else if let Some((key, value)) = line.split_once('=') {
        (Some(key.trim().to_string()), Some(value.trim().to_string()))
    } else {
        (None, None)
    };

    ConfigLine {
        raw: line.to_string(),
        key,
        value,
    }
}

fn temporary_path(directory: &Path, path: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_else(|| OsStr::new("config.ini")));
    name.push(format!(".simrack-{}.tmp", unique_suffix()));
    directory.join(name)
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default()
}

fn invalid(message: String) -> SimError {
    SimError::InvalidInput(message)
}

fn require_mib(bytes: u64, what: &str) -> Result<(), SimError> {
    if bytes.is_multiple_of(MIB) {
        Ok(())
    } else {
        Err(invalid(format!("{what} must be a whole number of MB")))
    }
}

#[derive(Debug, Clone, Copy)]
enum SizeUnit {
    Plain,
    Kib,
    Mib,
    Gib,
}

fn size_unit(value: &str) -> SizeUnit {
    match value
        .trim()
        .chars()
        .last()
        .map(|last| last.to_ascii_uppercase())
    {
        Some('K') => SizeUnit::Kib,
        Some('M') => SizeUnit::Mib,
        Some('G') => SizeUnit::Gib,
        _ => SizeUnit::Plain,
    }
}

/// Parse an AVD size. Bare numbers are MiB, matching `config.ini`.
fn parse_size(value: &str) -> Option<u64> {
    let value = value.trim();
    let last = value.chars().last()?;
    let (number, multiplier) = match last.to_ascii_uppercase() {
        'K' => (&value[..value.len() - 1], KIB),
        'M' => (&value[..value.len() - 1], MIB),
        'G' => (&value[..value.len() - 1], GIB),
        _ => (value, MIB),
    };

    let number: f64 = number.trim().parse().ok()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let bytes = number * multiplier as f64;
    if bytes > u64::MAX as f64 {
        return None;
    }
    Some(bytes.round() as u64)
}

/// Format `bytes` in the unit the existing value used, so edits keep `2G` and
/// `228M` styles instead of normalising the whole file.
fn format_size(existing: Option<&str>, bytes: u64, default: SizeUnit) -> String {
    let unit = existing.map(size_unit).unwrap_or(default);
    match unit {
        SizeUnit::Plain => format!("{}", bytes / MIB),
        SizeUnit::Kib => scaled(bytes, KIB, 'K'),
        SizeUnit::Mib => scaled(bytes, MIB, 'M'),
        SizeUnit::Gib => scaled(bytes, GIB, 'G'),
    }
}

fn scaled(bytes: u64, base: u64, suffix: char) -> String {
    if bytes.is_multiple_of(base) {
        return format!("{}{suffix}", bytes / base);
    }

    let tenths = u128::from(bytes) * 10 / u128::from(base);
    if (u128::from(bytes) * 10).is_multiple_of(u128::from(base)) {
        return format!("{}.{}{suffix}", tenths / 10, tenths % 10);
    }

    // Not representable at one decimal in the preferred unit.
    format!("{}M", bytes / MIB)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const M008_CONFIG: &str = include_str!("../tests/fixtures/android/config-before.ini");

    fn host() -> HostResources {
        HostResources {
            ram_bytes: 16 * GIB,
            free_disk_bytes: 200 * GIB,
            cpu_cores: 8,
        }
    }

    #[test]
    fn config_roundtrip_preserves_the_fixture_exactly() {
        let config = ConfigIni::parse(M008_CONFIG);
        assert_eq!(config.render(), M008_CONFIG);
        assert_eq!(config.to_string(), M008_CONFIG);
    }

    #[test]
    fn config_edits_keep_comments_order_and_unknown_keys() {
        let input = format!("# keep this comment\n{M008_CONFIG}");
        let mut config = ConfigIni::parse(&input);
        config.set_ram(4 * GIB, &host()).unwrap();
        let rendered = config.render();

        assert!(rendered.starts_with("# keep this comment\n"));
        assert!(rendered.contains("hw.device.name=pixel_9a"));
        assert!(rendered.find("hw.device.name").unwrap() < rendered.find("hw.ramSize").unwrap());
        assert!(
            rendered.find("hw.ramSize").unwrap() < rendered.find("hw.rotaryInput").unwrap(),
            "key order must be preserved"
        );
        assert_eq!(config.get("hw.ramSize"), Some("4G"));
    }

    #[test]
    fn config_preserves_existing_size_formats() {
        let mut gigabytes = ConfigIni::parse("hw.ramSize=2G\n");
        gigabytes.set_ram(4 * GIB, &host()).unwrap();
        assert_eq!(gigabytes.get("hw.ramSize"), Some("4G"));

        let mut megabytes = ConfigIni::parse("hw.ramSize=2048M\n");
        megabytes.set_ram(4096 * MIB, &host()).unwrap();
        assert_eq!(megabytes.get("hw.ramSize"), Some("4096M"));

        let mut bare = ConfigIni::parse("hw.ramSize=2048\n");
        bare.set_ram(4096 * MIB, &host()).unwrap();
        assert_eq!(bare.get("hw.ramSize"), Some("4096"));

        let mut heap = ConfigIni::parse("vm.heapSize=228M\n");
        heap.set_heap(256 * MIB, &host()).unwrap();
        assert_eq!(heap.get("vm.heapSize"), Some("256M"));

        let mut fractional = ConfigIni::parse("disk.dataPartition.size=10G\n");
        fractional.set_disk(3 * GIB / 2, &host()).unwrap();
        assert_eq!(fractional.get("disk.dataPartition.size"), Some("1.5G"));
    }

    #[test]
    fn config_read_back_is_typed() {
        let config = ConfigIni::parse(M008_CONFIG);

        assert_eq!(config.ram_bytes(), Some(2 * GIB));
        assert_eq!(config.disk_bytes(), Some(10 * GIB));
        assert_eq!(config.heap_bytes(), Some(228 * MIB));
        assert_eq!(config.cores(), Some(4));
        assert_eq!(
            config.camera(CameraPosition::Back),
            Some(CameraMode::Emulated)
        );
        assert_eq!(config.camera(CameraPosition::Front), Some(CameraMode::None));
    }

    #[test]
    fn config_setters_report_the_required_restart() {
        let mut config = ConfigIni::parse(M008_CONFIG);

        let ram = config.set_ram(4 * GIB, &host()).unwrap();
        assert!(ram.needs_cold_boot);
        assert!(!ram.needs_wipe);

        let cores = config.set_cores(6, &host()).unwrap();
        assert!(cores.needs_cold_boot);
        assert!(!cores.needs_wipe);

        let heap = config.set_heap(256 * MIB, &host()).unwrap();
        assert!(heap.needs_cold_boot);
        assert!(!heap.needs_wipe);

        let disk = config.set_disk(20 * GIB, &host()).unwrap();
        assert!(disk.needs_wipe);
        assert!(
            !disk.needs_cold_boot,
            "a disk change requires a wipe, not only a cold boot"
        );

        let camera = config.set_camera(CameraPosition::Front, CameraMode::Webcam);
        assert_eq!(camera, ConfigChange::default());
        assert_eq!(
            config.camera(CameraPosition::Front),
            Some(CameraMode::Webcam)
        );
    }

    #[test]
    fn config_unchanged_values_report_no_restart() {
        let mut config = ConfigIni::parse(M008_CONFIG);

        assert_eq!(
            config.set_ram(2 * GIB, &host()).unwrap(),
            ConfigChange::default()
        );
        assert_eq!(
            config.set_cores(4, &host()).unwrap(),
            ConfigChange::default()
        );
        assert_eq!(
            config.set_heap(228 * MIB, &host()).unwrap(),
            ConfigChange::default()
        );
        assert_eq!(
            config.set_disk(10 * GIB, &host()).unwrap(),
            ConfigChange::default()
        );
        assert_eq!(config.render(), M008_CONFIG);
    }

    #[test]
    fn config_setters_reject_out_of_range_values() {
        let mut config = ConfigIni::parse("");

        assert!(matches!(
            config.set_ram(256 * MIB, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_ram(9 * GIB, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_ram(1536 * MIB + 1, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_cores(0, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_cores(9, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_heap(8 * MIB, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_heap(2 * GIB, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_disk(512 * MIB, &host()),
            Err(SimError::InvalidInput(_))
        ));
        assert!(matches!(
            config.set_disk(300 * GIB, &host()),
            Err(SimError::InvalidInput(_))
        ));

        assert_eq!(config.render(), "", "rejected edits must not be written");
    }

    #[test]
    fn config_adds_missing_keys_on_their_own_lines() {
        let mut config = ConfigIni::parse("# keep\nhw.device.name=pixel_9a");

        config.set_heap(256 * MIB, &host()).unwrap();
        config.set_camera(CameraPosition::Back, CameraMode::VirtualScene);

        assert_eq!(
            config.render(),
            "# keep\nhw.device.name=pixel_9a\nvm.heapSize=256M\nhw.camera.back=virtualscene\n"
        );
    }

    #[test]
    fn config_write_atomic_roundtrips() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("config.ini");
        let original = format!("# keep this comment\n{M008_CONFIG}");
        fs::write(&path, &original).unwrap();

        let mut config = ConfigIni::load(&path).unwrap();
        config.set_ram(4 * GIB, &host()).unwrap();
        config.write_atomic(&path).unwrap();

        let reread = ConfigIni::load(&path).unwrap();
        assert_eq!(reread.get("hw.ramSize"), Some("4G"));
        assert!(reread.render().contains("# keep this comment"));
        assert_eq!(reread.get("hw.device.name"), Some("pixel_9a"));
        assert_eq!(
            fs::read_dir(temp.path()).unwrap().count(),
            1,
            "the temp file must be renamed away"
        );
    }

    #[cfg(unix)]
    #[test]
    fn config_atomic_write_leaves_the_original_intact_on_failure() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempDir::new().unwrap();
        let directory = temp.path().join("avd");
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.ini");
        fs::write(&path, "hw.ramSize=2G\n").unwrap();

        let mut config = ConfigIni::load(&path).unwrap();
        config.set_ram(4 * GIB, &host()).unwrap();

        let mut permissions = fs::metadata(&directory).unwrap().permissions();
        permissions.set_mode(0o555);
        fs::set_permissions(&directory, permissions).unwrap();

        assert!(config.write_atomic(&path).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "hw.ramSize=2G\n",
            "a failed write must not touch the original"
        );

        let mut permissions = fs::metadata(&directory).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&directory, permissions).unwrap();
    }
}
