//! New-device wizard state machine. Keeping the decisions here makes the
//! Slint screen a thin renderer and lets the steps be tested without a UI.

use simrack_core::Platform;
use slint::SharedString;

use crate::{WizardOptionRow, WizardStepRow};

pub const NAME_MAX_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileOption {
    pub id: String,
    pub name: String,
}

/// A system image (Android) or runtime (iOS) the user can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageOption {
    pub id: String,
    pub title: String,
    pub caption: String,
    pub api: Option<u32>,
    pub installed: bool,
    pub latest: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WizardCatalog {
    pub android_profiles: Vec<ProfileOption>,
    pub android_images: Vec<ImageOption>,
    pub ios_profiles: Vec<ProfileOption>,
    pub ios_images: Vec<ImageOption>,
}

impl WizardCatalog {
    pub fn profiles(&self, platform: Platform) -> &[ProfileOption] {
        match platform {
            Platform::Ios => &self.ios_profiles,
            Platform::Android => &self.android_profiles,
        }
    }

    pub fn images(&self, platform: Platform) -> &[ImageOption] {
        match platform {
            Platform::Ios => &self.ios_images,
            Platform::Android => &self.android_images,
        }
    }
}

/// Slider bounds supplied by the host. Android RAM and storage editors use
/// the same limits as `ConfigIni`: at least 512 MiB RAM, at least 1 GiB data,
/// and no more than half the host RAM or all free disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WizardLimits {
    pub ram_min_mib: u64,
    pub ram_max_mib: u64,
    pub storage_min_gib: u64,
    pub storage_max_gib: u64,
}

impl Default for WizardLimits {
    fn default() -> Self {
        Self {
            ram_min_mib: 512,
            ram_max_mib: 8 * 1024,
            storage_min_gib: 1,
            storage_max_gib: 64,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadStatus {
    pub progress_percent: u8,
    pub finalizing: bool,
    pub failed: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStep {
    Platform,
    Hardware,
    SystemImage,
    Review,
}

impl WizardStep {
    pub const ALL: [Self; 4] = [
        Self::Platform,
        Self::Hardware,
        Self::SystemImage,
        Self::Review,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Platform => 0,
            Self::Hardware => 1,
            Self::SystemImage => 2,
            Self::Review => 3,
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Platform => "Platform",
            Self::Hardware => "Hardware",
            Self::SystemImage => "System image",
            Self::Review => "Review",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateRequest {
    pub name: String,
    pub device_type: String,
    pub runtime: String,
}

pub struct WizardModel {
    catalog: WizardCatalog,
    limits: WizardLimits,
    platform: Platform,
    step: WizardStep,
    name: String,
    name_edited: bool,
    hardware: Option<String>,
    image: Option<String>,
    ram_mib: u64,
    storage_gib: u64,
    download: Option<DownloadStatus>,
}

impl WizardModel {
    pub fn new(catalog: WizardCatalog, platform: Platform, limits: WizardLimits) -> Self {
        let mut model = Self {
            catalog,
            limits,
            platform,
            step: WizardStep::Platform,
            name: String::new(),
            name_edited: false,
            hardware: None,
            image: None,
            ram_mib: 0,
            storage_gib: 0,
            download: None,
        };
        model.reset_for_platform();
        model
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn step(&self) -> WizardStep {
        self.step
    }

    pub fn limits(&self) -> WizardLimits {
        self.limits
    }

    pub fn set_platform(&mut self, platform: Platform) {
        if platform == self.platform {
            return;
        }
        self.platform = platform;
        self.step = WizardStep::Platform;
        self.name_edited = false;
        self.reset_for_platform();
    }

    pub fn step_rows(&self) -> Vec<WizardStepRow> {
        let captions = [
            "iOS or Android",
            self.hardware_name().unwrap_or("Choose a profile"),
            self.selected_image()
                .map(|image| image.title.as_str())
                .unwrap_or("Choose an image"),
            "Name and resources",
        ];

        let current = self.step.index();
        WizardStep::ALL
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let state = if index < current {
                    2
                } else if index == current {
                    1
                } else {
                    0
                };
                WizardStepRow {
                    title: SharedString::from(step.title()),
                    caption: SharedString::from(captions[index]),
                    state,
                }
            })
            .collect()
    }

    pub fn hardware_rows(&self) -> Vec<WizardOptionRow> {
        self.profile_rows(self.catalog.profiles(self.platform))
    }

    pub fn image_rows(&self) -> Vec<WizardOptionRow> {
        let selected = self.image.as_deref();
        self.catalog
            .images(self.platform)
            .iter()
            .map(|image| WizardOptionRow {
                id: SharedString::from(image.id.as_str()),
                title: SharedString::from(image.title.as_str()),
                caption: SharedString::from(image.caption.as_str()),
                badge: SharedString::from(image_badge(image)),
                selected: selected == Some(image.id.as_str()),
                enabled: true,
            })
            .collect()
    }

    fn profile_rows(&self, profiles: &[ProfileOption]) -> Vec<WizardOptionRow> {
        let selected = self.hardware.as_deref();
        profiles
            .iter()
            .map(|profile| WizardOptionRow {
                id: SharedString::from(profile.id.as_str()),
                title: SharedString::from(profile.name.as_str()),
                caption: SharedString::from(profile.id.as_str()),
                badge: SharedString::from(""),
                selected: selected == Some(profile.id.as_str()),
                enabled: true,
            })
            .collect()
    }

    pub fn set_step(&mut self, step: WizardStep) -> bool {
        if !self.can_enter(step) {
            return false;
        }
        self.step = step;
        true
    }

    pub fn step_from_index(&mut self, index: usize) -> bool {
        WizardStep::from_index(index).is_some_and(|step| self.set_step(step))
    }

    pub fn can_enter(&self, step: WizardStep) -> bool {
        match step {
            WizardStep::Platform => true,
            WizardStep::Hardware => true,
            WizardStep::SystemImage => self.hardware.is_some(),
            WizardStep::Review => self.hardware.is_some() && self.image.is_some(),
        }
    }

    pub fn advance(&mut self) -> bool {
        let next = self.step.index() + 1;
        WizardStep::from_index(next).is_some_and(|step| self.set_step(step))
    }

    pub fn go_back(&mut self) -> bool {
        let previous = self.step.index().saturating_sub(1);
        WizardStep::from_index(previous).is_some_and(|step| self.set_step(step))
    }

    pub fn select_hardware(&mut self, id: &str) -> bool {
        if !self
            .catalog
            .profiles(self.platform)
            .iter()
            .any(|profile| profile.id == id)
        {
            return false;
        }
        self.hardware = Some(id.to_string());
        self.refresh_auto_name();
        true
    }

    pub fn select_image(&mut self, id: &str) -> bool {
        if !self
            .catalog
            .images(self.platform)
            .iter()
            .any(|image| image.id == id)
        {
            return false;
        }
        self.image = Some(id.to_string());
        self.download = None;
        self.refresh_auto_name();
        true
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
        self.name_edited = true;
    }

    pub fn name_error(&self) -> Option<String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Some("Enter a device name.".to_string());
        }
        if name.chars().count() > NAME_MAX_LEN {
            return Some(format!("Use {NAME_MAX_LEN} characters or fewer."));
        }

        match self.platform {
            Platform::Ios => {
                if !ios_name_valid(name) {
                    return Some("Use letters, digits, spaces, '.', '_' or '-'.".to_string());
                }
            }
            Platform::Android => {
                if name.contains(['/', '\\', ':']) {
                    return Some("Names cannot contain '/', '\\' or ':'.".to_string());
                }
                if android_slug(name).is_empty() {
                    return Some("Enter a name with at least one letter or digit.".to_string());
                }
            }
        }
        None
    }

    pub fn ram_mib(&self) -> u64 {
        self.ram_mib
    }

    pub fn storage_gib(&self) -> u64 {
        self.storage_gib
    }

    pub fn set_ram_mib(&mut self, value: u64) {
        self.ram_mib = value.clamp(self.limits.ram_min_mib, self.limits.ram_max_mib);
    }

    pub fn set_storage_gib(&mut self, value: u64) {
        self.storage_gib = value.clamp(self.limits.storage_min_gib, self.limits.storage_max_gib);
    }

    pub fn resources_visible(&self) -> bool {
        self.platform == Platform::Android
    }

    pub fn selected_image(&self) -> Option<&ImageOption> {
        let id = self.image.as_deref()?;
        self.catalog
            .images(self.platform)
            .iter()
            .find(|image| image.id == id)
    }

    pub fn selected_hardware_id(&self) -> Option<&str> {
        self.hardware.as_deref()
    }

    pub fn selected_image_id(&self) -> Option<&str> {
        self.image.as_deref()
    }

    pub fn image_installed(&self) -> bool {
        self.selected_image().is_some_and(|image| image.installed)
    }

    pub fn download_needed(&self) -> bool {
        self.selected_image().is_some_and(|image| !image.installed)
    }

    pub fn download(&self) -> Option<&DownloadStatus> {
        self.download.as_ref()
    }

    pub fn downloading(&self) -> bool {
        self.download
            .as_ref()
            .is_some_and(|download| download.failed.is_none())
    }

    pub fn start_download(&mut self) -> bool {
        if !self.download_needed() || self.downloading() {
            return false;
        }
        self.begin_download();
        true
    }

    /// iOS runtimes are downloaded with Xcode rather than picked from an
    /// installed image list, so this action does not need a selected image.
    pub fn ios_download_available(&self) -> bool {
        self.platform == Platform::Ios
    }

    /// True when the catalog already has rows that can be downloaded. In that
    /// case the per-row action is enough and no generic fallback button is
    /// needed.
    pub fn ios_has_downloads(&self) -> bool {
        self.catalog
            .images(Platform::Ios)
            .iter()
            .any(|image| !image.installed)
    }

    pub fn start_ios_download(&mut self) -> bool {
        if !self.ios_download_available() || self.downloading() {
            return false;
        }
        self.begin_download();
        true
    }

    fn begin_download(&mut self) {
        self.download = Some(DownloadStatus {
            progress_percent: 0,
            finalizing: false,
            failed: None,
        });
    }

    pub fn update_download(&mut self, progress: f32, finalizing: bool) {
        if let Some(download) = &mut self.download {
            let percent = (progress.clamp(0.0, 1.0) * 100.0).round() as u8;
            download.progress_percent = percent;
            download.finalizing = finalizing;
        }
    }

    pub fn download_failed(&mut self, reason: impl Into<String>) {
        self.download = Some(DownloadStatus {
            progress_percent: self
                .download
                .as_ref()
                .map(|download| download.progress_percent)
                .unwrap_or(0),
            finalizing: false,
            failed: Some(reason.into()),
        });
    }

    pub fn download_cancelled(&mut self) {
        self.download = None;
    }

    pub fn mark_image_installed(&mut self) {
        let Some(id) = self.image.clone() else {
            return;
        };
        if let Some(image) = self
            .catalog
            .images_mut(self.platform)
            .iter_mut()
            .find(|image| image.id == id)
        {
            image.installed = true;
        }
        self.download = None;
    }

    /// Replace the catalog after a runtime download and select the newest
    /// installed runtime. Used by the iOS download flow, where the new runtime
    /// only appears after `simctl` is queried again.
    pub fn apply_catalog(&mut self, catalog: WizardCatalog) {
        self.catalog = catalog;

        let hardware = self.catalog.profiles(self.platform);
        if !self
            .hardware
            .as_deref()
            .is_some_and(|id| hardware.iter().any(|profile| profile.id == id))
        {
            self.hardware = default_profile(hardware).map(|profile| profile.id.clone());
        }

        let images = self.catalog.images(self.platform);
        let keep_selection = self.platform != Platform::Ios
            && self
                .image
                .as_deref()
                .is_some_and(|id| images.iter().any(|image| image.id == id));
        if !keep_selection {
            self.image = default_image(images).map(|image| image.id.clone());
        }

        self.download = None;
        self.refresh_auto_name();
    }

    /// Refresh the catalog after downloading a specific iOS runtime and select
    /// that runtime when `simctl` now reports it.
    pub fn apply_catalog_selecting(
        &mut self,
        catalog: WizardCatalog,
        runtime_version: Option<&str>,
    ) {
        self.apply_catalog(catalog);
        let Some(runtime_version) = runtime_version else {
            return;
        };
        let selected = self
            .catalog
            .ios_images
            .iter()
            .find(|image| image.installed && image.caption == runtime_version)
            .map(|image| image.id.clone());
        if let Some(id) = selected {
            self.image = Some(id);
            self.refresh_auto_name();
        }
    }

    pub fn can_create(&self) -> bool {
        self.hardware.is_some()
            && self.image.is_some()
            && self.name_error().is_none()
            && self.image_installed()
            && !self.downloading()
    }

    pub fn create_reason(&self) -> String {
        if let Some(error) = self.name_error() {
            return error;
        }
        if self.hardware.is_none() {
            return "Choose a hardware profile.".to_string();
        }
        if self.downloading() {
            return "Wait for the download to finish.".to_string();
        }
        if self.image.is_none() {
            return "Choose a system image.".to_string();
        }
        if !self.image_installed() {
            if let Some(download) = &self.download {
                if let Some(error) = &download.failed {
                    return format!("Download failed: {error}");
                }
            }
            return "Download the system image before creating the device.".to_string();
        }
        String::new()
    }

    pub fn create_request(&self) -> Option<CreateRequest> {
        if !self.can_create() {
            return None;
        }
        let name = match self.platform {
            Platform::Android => android_slug(self.name.trim()),
            Platform::Ios => self.name.trim().to_string(),
        };
        Some(CreateRequest {
            name,
            device_type: self.hardware.clone()?,
            runtime: self.image.clone()?,
        })
    }

    pub fn hardware_name(&self) -> Option<&str> {
        let id = self.hardware.as_deref()?;
        self.catalog
            .profiles(self.platform)
            .iter()
            .find(|profile| profile.id == id)
            .map(|profile| profile.name.as_str())
    }

    fn reset_for_platform(&mut self) {
        self.download = None;
        self.hardware =
            default_profile(self.catalog.profiles(self.platform)).map(|profile| profile.id.clone());
        self.image =
            default_image(self.catalog.images(self.platform)).map(|image| image.id.clone());
        self.ram_mib = self
            .limits
            .ram_min_mib
            .max(2048)
            .min(self.limits.ram_max_mib);
        self.storage_gib = self
            .limits
            .storage_min_gib
            .max(8)
            .min(self.limits.storage_max_gib);
        self.name = self.auto_name();
    }

    fn refresh_auto_name(&mut self) {
        if !self.name_edited {
            self.name = self.auto_name();
        }
    }

    fn auto_name(&self) -> String {
        let hardware = self.hardware_name().unwrap_or("Device");
        match self.platform {
            Platform::Android => {
                let api = self
                    .selected_image()
                    .and_then(|image| image.api)
                    .map(|api| format!(" · API {api}"))
                    .unwrap_or_default();
                format!("{hardware}{api}")
            }
            Platform::Ios => {
                let runtime = self
                    .selected_image()
                    .map(|image| image.title.as_str())
                    .unwrap_or_default();
                if runtime.is_empty() {
                    hardware.to_string()
                } else {
                    format!("{hardware} {runtime}")
                }
            }
        }
    }
}

impl WizardCatalog {
    fn images_mut(&mut self, platform: Platform) -> &mut Vec<ImageOption> {
        match platform {
            Platform::Ios => &mut self.ios_images,
            Platform::Android => &mut self.android_images,
        }
    }
}

fn default_profile(profiles: &[ProfileOption]) -> Option<&ProfileOption> {
    profiles
        .iter()
        .find(|profile| profile.id == "pixel_9")
        .or_else(|| {
            profiles
                .iter()
                .find(|profile| profile.name.starts_with("iPhone"))
        })
        .or_else(|| profiles.first())
}

fn default_image(images: &[ImageOption]) -> Option<&ImageOption> {
    images
        .iter()
        .find(|image| image.installed)
        .or_else(|| images.first())
}

fn image_badge(image: &ImageOption) -> &'static str {
    if image.installed {
        if image.latest {
            "Installed · Latest"
        } else {
            "Installed"
        }
    } else if image.latest {
        "Latest"
    } else {
        "Download"
    }
}

/// Android AVD names cannot contain spaces or `·`, so the display name is
/// turned into a stable, filesystem-safe AVD id.
pub fn android_slug(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    for character in name.chars() {
        let mapped = if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-') {
            character
        } else {
            '_'
        };
        if mapped == '_' && slug.ends_with('_') {
            continue;
        }
        slug.push(mapped);
    }
    slug.trim_matches('_').to_string()
}

fn ios_name_valid(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= NAME_MAX_LEN
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, ' ' | '.' | '_' | '-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, name: &str) -> ProfileOption {
        ProfileOption {
            id: id.to_string(),
            name: name.to_string(),
        }
    }

    fn image(id: &str, title: &str, api: u32, installed: bool) -> ImageOption {
        ImageOption {
            id: id.to_string(),
            title: title.to_string(),
            caption: "arm64-v8a".to_string(),
            api: Some(api),
            installed,
            latest: true,
        }
    }

    fn catalog() -> WizardCatalog {
        WizardCatalog {
            android_profiles: vec![
                profile("pixel_9", "Pixel 9"),
                profile("pixel_tablet", "Pixel Tablet"),
            ],
            android_images: vec![
                image(
                    "system-images;android-36;google_apis;arm64-v8a",
                    "API 36 · Google APIs",
                    36,
                    true,
                ),
                image(
                    "system-images;android-37;google_apis;arm64-v8a",
                    "API 37 · Google APIs",
                    37,
                    false,
                ),
            ],
            ios_profiles: vec![
                profile(
                    "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro",
                    "iPhone 17 Pro",
                ),
                profile("com.apple.CoreSimulator.SimDeviceType.iPad-Pro", "iPad Pro"),
            ],
            ios_images: vec![ImageOption {
                id: "com.apple.CoreSimulator.SimRuntime.iOS-26-2".to_string(),
                title: "iOS 26.2".to_string(),
                caption: "26.2".to_string(),
                api: None,
                installed: true,
                latest: true,
            }],
        }
    }

    fn model(platform: Platform) -> WizardModel {
        WizardModel::new(catalog(), platform, WizardLimits::default())
    }

    #[test]
    fn wizard_step_validity_follows_selections() {
        let mut model = model(Platform::Android);
        assert_eq!(model.step(), WizardStep::Platform);
        assert!(model.can_enter(WizardStep::Review));
        assert!(model.advance());
        assert_eq!(model.step(), WizardStep::Hardware);
        assert!(model.advance());
        assert_eq!(model.step(), WizardStep::SystemImage);
        assert!(model.advance());
        assert_eq!(model.step(), WizardStep::Review);
        assert!(!model.advance());

        let mut empty = WizardCatalog::default();
        empty.android_profiles.push(profile("pixel_9", "Pixel 9"));
        let mut model = WizardModel::new(empty, Platform::Android, WizardLimits::default());
        assert!(model.can_enter(WizardStep::SystemImage));
        assert!(!model.can_enter(WizardStep::Review));
        assert!(model.advance());
        assert!(model.advance());
        assert_eq!(model.step(), WizardStep::SystemImage);
        assert!(!model.advance());
        assert!(!model.select_image("missing"));
    }

    #[test]
    fn wizard_create_is_disabled_while_downloading() {
        let mut model = model(Platform::Android);
        assert!(model.image_installed());
        assert!(model.can_create());

        assert!(model.select_image("system-images;android-37;google_apis;arm64-v8a"));
        assert!(!model.can_create());
        assert!(model.create_reason().contains("Download"));

        assert!(model.start_download());
        assert!(!model.can_create());
        assert_eq!(model.create_reason(), "Wait for the download to finish.");
        assert!(model.create_request().is_none());

        model.update_download(0.5, false);
        assert!(!model.can_create());
        model.mark_image_installed();
        assert!(model.can_create());
        assert_eq!(model.create_reason(), "");
        let request = model.create_request().unwrap();
        assert_eq!(request.device_type, "pixel_9");
        assert_eq!(
            request.runtime,
            "system-images;android-37;google_apis;arm64-v8a"
        );
    }

    #[test]
    fn wizard_ios_runtime_download_refreshes_catalog() {
        let mut empty = catalog();
        empty.ios_images.clear();
        let mut model = WizardModel::new(empty, Platform::Ios, WizardLimits::default());

        assert!(model.ios_download_available());
        assert!(model.selected_image_id().is_none());
        assert!(!model.can_create());
        assert!(model.start_ios_download());
        assert!(model.downloading());
        assert!(!model.can_create());
        assert_eq!(model.create_reason(), "Wait for the download to finish.");

        let mut refreshed = catalog();
        refreshed.ios_images.insert(
            0,
            ImageOption {
                id: "com.apple.CoreSimulator.SimRuntime.iOS-27-0".to_string(),
                title: "iOS 27.0".to_string(),
                caption: "27.0".to_string(),
                api: None,
                installed: true,
                latest: true,
            },
        );
        model.apply_catalog(refreshed);

        assert!(!model.downloading());
        assert_eq!(
            model.selected_image_id(),
            Some("com.apple.CoreSimulator.SimRuntime.iOS-27-0")
        );
        assert!(model.can_create());
        assert_eq!(model.name(), "iPhone 17 Pro iOS 27.0");
    }

    #[test]
    fn wizard_refresh_selects_the_requested_ios_runtime() {
        let mut refreshed = catalog();
        refreshed.ios_images.insert(
            0,
            ImageOption {
                id: "com.apple.CoreSimulator.SimRuntime.iOS-27-0".to_string(),
                title: "iOS 27.0".to_string(),
                caption: "27.0".to_string(),
                api: None,
                installed: true,
                latest: true,
            },
        );
        let mut model = model(Platform::Ios);
        model.apply_catalog_selecting(refreshed.clone(), Some("26.2"));
        assert_eq!(
            model.selected_image_id(),
            Some("com.apple.CoreSimulator.SimRuntime.iOS-26-2")
        );

        model.apply_catalog_selecting(refreshed, Some("27.0"));
        assert_eq!(
            model.selected_image_id(),
            Some("com.apple.CoreSimulator.SimRuntime.iOS-27-0")
        );
    }

    #[test]
    fn wizard_ios_has_downloads_tracks_available_rows() {
        let mut catalog = catalog();
        let mut model = WizardModel::new(catalog.clone(), Platform::Ios, WizardLimits::default());
        assert!(!model.ios_has_downloads());

        catalog.ios_images.push(ImageOption {
            id: "ios-runtime:27.2".to_string(),
            title: "iOS 27.2".to_string(),
            caption: "Download · 7.8 GB".to_string(),
            api: None,
            installed: false,
            latest: false,
        });
        model.apply_catalog(catalog);
        assert!(model.ios_has_downloads());
    }

    #[test]
    fn wizard_ios_download_is_not_offered_on_android() {
        let mut model = model(Platform::Android);
        assert!(!model.ios_download_available());
        assert!(!model.start_ios_download());
    }

    #[test]
    fn wizard_platform_switch_resets_incompatible_selections() {
        let mut model = model(Platform::Android);
        assert!(model.select_hardware("pixel_tablet"));
        model.set_name("My Tablet");
        assert_eq!(model.name(), "My Tablet");
        assert!(model.resources_visible());

        model.set_platform(Platform::Ios);
        assert_eq!(model.platform(), Platform::Ios);
        assert_eq!(model.step(), WizardStep::Platform);
        assert_eq!(
            model.hardware.as_deref(),
            Some("com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro")
        );
        assert_eq!(
            model.image.as_deref(),
            Some("com.apple.CoreSimulator.SimRuntime.iOS-26-2")
        );
        assert_eq!(model.name(), "iPhone 17 Pro iOS 26.2");
        assert!(!model.resources_visible());
        assert!(model.can_create());

        model.set_platform(Platform::Android);
        assert_eq!(model.name(), "Pixel 9 · API 36");
        assert!(model.resources_visible());
    }

    #[test]
    fn wizard_ios_has_no_resource_fields() {
        let ios = model(Platform::Ios);
        assert!(!ios.resources_visible());
        assert!(ios.step_rows().len() == 4);

        let android = model(Platform::Android);
        assert!(android.resources_visible());
        assert!(android.ram_mib() >= android.limits().ram_min_mib);
        assert!(android.storage_gib() >= android.limits().storage_min_gib);
    }

    #[test]
    fn wizard_name_validation_and_android_slug() {
        let mut model = model(Platform::Android);
        assert_eq!(model.name(), "Pixel 9 · API 36");
        assert_eq!(model.name_error(), None);
        assert_eq!(android_slug(model.name()), "Pixel_9_API_36");

        model.set_name("");
        assert_eq!(model.name_error().as_deref(), Some("Enter a device name."));
        assert!(!model.can_create());

        model.set_name("bad/name");
        assert!(model.name_error().unwrap().contains("'/'"));

        model.set_name(&"x".repeat(65));
        assert!(model.name_error().unwrap().contains("64"));

        model.set_name("Pixel 9 · API 36");
        assert!(model.can_create());

        let mut ios = model_for_ios();
        ios.set_name("iPhone with / slash");
        assert!(ios.name_error().is_some());
        ios.set_name("iPhone 17 Pro");
        assert_eq!(ios.name_error(), None);
        assert_eq!(ios.create_request().unwrap().name, "iPhone 17 Pro");
    }

    fn model_for_ios() -> WizardModel {
        model(Platform::Ios)
    }

    #[test]
    fn wizard_resources_clamp_to_limits() {
        let mut model = model(Platform::Android);
        model.set_ram_mib(1);
        assert_eq!(model.ram_mib(), 512);
        model.set_ram_mib(999_999);
        assert_eq!(model.ram_mib(), 8192);
        model.set_storage_gib(0);
        assert_eq!(model.storage_gib(), 1);
        model.set_storage_gib(999);
        assert_eq!(model.storage_gib(), 64);
    }
}
