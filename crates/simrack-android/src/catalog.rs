//! Hardware profiles and system-image catalog for the create flow.

use std::collections::HashSet;

/// A hardware profile from `avdmanager list device -c`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareProfile {
    pub id: String,
    pub name: String,
}

/// One `system-images/...` package from `sdkmanager --list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemImage {
    /// The `sdkmanager` install id, e.g. `system-images;android-36;google_apis;arm64-v8a`.
    pub package: String,
    pub api: u32,
    pub variant: String,
    pub abi: String,
    pub version: String,
    pub installed: bool,
    pub size: Option<u64>,
    /// True for every image at the highest available API.
    pub latest: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AndroidCatalog {
    pub profiles: Vec<HardwareProfile>,
    pub images: Vec<SystemImage>,
    pub host_abi: &'static str,
}

impl AndroidCatalog {
    pub fn images_for_host(&self) -> impl Iterator<Item = &SystemImage> {
        let abi = self.host_abi;
        self.images.iter().filter(move |image| image.abi == abi)
    }
}

/// The ABI the host can run. Unknown arches fall back to `x86_64`.
pub fn abi_for_arch(arch: &str) -> &'static str {
    match arch {
        "aarch64" | "arm64" => "arm64-v8a",
        _ => "x86_64",
    }
}

pub fn host_abi() -> &'static str {
    abi_for_arch(std::env::consts::ARCH)
}

/// Display names for the common profiles; unknown ids fall back to a
/// humanized id (custom device ids with spaces are kept as-is).
pub fn display_name(id: &str) -> String {
    const KNOWN: &[(&str, &str)] = &[
        ("pixel_9", "Pixel 9"),
        ("pixel_9_pro", "Pixel 9 Pro"),
        ("pixel_9_pro_xl", "Pixel 9 Pro XL"),
        ("pixel_9_pro_fold", "Pixel 9 Pro Fold"),
        ("pixel_9a", "Pixel 9a"),
        ("pixel_10", "Pixel 10"),
        ("pixel_10_pro", "Pixel 10 Pro"),
        ("pixel_10_pro_xl", "Pixel 10 Pro XL"),
        ("pixel_10_pro_fold", "Pixel 10 Pro Fold"),
        ("pixel_10a", "Pixel 10a"),
        ("pixel_tablet", "Pixel Tablet"),
        ("medium_phone", "Medium Phone"),
        ("medium_tablet", "Medium Tablet"),
    ];

    if let Some((_, name)) = KNOWN.iter().find(|(known, _)| *known == id) {
        return (*name).to_string();
    }
    if id.contains(' ') {
        return id.to_string();
    }

    id.split(['_', '-'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_hardware_profiles(input: &str) -> Vec<HardwareProfile> {
    let mut seen = HashSet::new();
    input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| seen.insert((*line).to_string()))
        .map(|id| HardwareProfile {
            id: id.to_string(),
            name: display_name(id),
        })
        .collect()
}

/// Parse the `Installed packages:` and `Available packages:` sections of
/// `sdkmanager --list`. Only `google_apis` and `google_apis_playstore` images
/// are kept. `--list` does not report sizes.
pub fn parse_system_images(input: &str) -> Vec<SystemImage> {
    let mut images = Vec::new();
    let mut installed = true;

    for line in input.lines() {
        let line = line.trim();
        if line == "Installed packages:" {
            installed = true;
            continue;
        }
        if line == "Available packages:" {
            installed = false;
            continue;
        }
        if !line.starts_with("system-images/") {
            continue;
        }

        let mut fields = line.split_whitespace();
        let path = fields.next().unwrap_or_default();
        let version = fields.next().unwrap_or_default().to_string();
        let segments: Vec<&str> = path.split('/').collect();
        if segments.len() != 4 {
            continue;
        }
        let variant = segments[2];
        if variant != "google_apis" && variant != "google_apis_playstore" {
            continue;
        }
        let Some(api) = segments[1]
            .strip_prefix("android-")
            .and_then(|value| value.split('.').next())
            .and_then(|value| value.parse::<u32>().ok())
        else {
            continue;
        };
        let abi = segments[3];
        if abi.is_empty() || version.is_empty() {
            continue;
        }

        images.push(SystemImage {
            package: path.replace('/', ";"),
            api,
            variant: variant.to_string(),
            abi: abi.to_string(),
            version,
            installed,
            size: None,
            latest: false,
        });
    }

    let mut images = dedupe_images(images);
    mark_latest(&mut images);
    images
}

/// `sdkmanager --list` may list an installed package again under available;
/// keep one entry per package, preferring the installed row.
fn dedupe_images(images: Vec<SystemImage>) -> Vec<SystemImage> {
    let mut unique: Vec<SystemImage> = Vec::with_capacity(images.len());
    for image in images {
        if let Some(existing) = unique
            .iter_mut()
            .find(|existing| existing.package == image.package)
        {
            if image.installed && !existing.installed {
                *existing = image;
            }
        } else {
            unique.push(image);
        }
    }
    unique
}

fn mark_latest(images: &mut [SystemImage]) {
    let latest_api = images.iter().map(|image| image.api).max();
    for image in images {
        image.latest = Some(image.api) == latest_api;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const SDKMANAGER_LIST: &str =
        include_str!("../tests/fixtures/android/catalog/sdkmanager-list.txt");
    const SDKMANAGER_EDGE: &str =
        include_str!("../tests/fixtures/android/catalog/sdkmanager-list-edge.txt");
    const AVDMANAGER_DEVICES: &str =
        include_str!("../tests/fixtures/android/catalog/avdmanager-devices.txt");

    #[test]
    fn catalog_parses_installed_and_available_images() {
        let images = parse_system_images(SDKMANAGER_LIST);
        assert!(!images.is_empty());

        assert!(images.iter().any(|image| {
            image.package == "system-images;android-36;google_apis_playstore;arm64-v8a"
                && image.installed
                && image.api == 36
        }));
        assert!(images.iter().any(|image| {
            image.package == "system-images;android-27;google_apis;arm64-v8a" && image.installed
        }));
        assert!(images.iter().any(|image| image.package
            == "system-images;android-37.0;google_apis;arm64-v8a"
            && !image.installed));

        let latest_api = images.iter().map(|image| image.api).max().unwrap();
        assert_eq!(latest_api, 37);
        assert!(images
            .iter()
            .filter(|image| image.api == latest_api)
            .all(|image| image.latest));
        assert!(images
            .iter()
            .filter(|image| image.api < latest_api)
            .all(|image| !image.latest));

        assert!(images.iter().all(|image| image.size.is_none()));
        assert!(images.iter().all(|image| {
            image.variant == "google_apis" || image.variant == "google_apis_playstore"
        }));
        assert!(!images.iter().any(|image| image.variant == "default"));
    }

    #[test]
    fn catalog_parses_the_edge_fixture() {
        let images = parse_system_images(SDKMANAGER_EDGE);
        assert_eq!(images.len(), 5);

        let installed = images
            .iter()
            .find(|image| image.package == "system-images;android-36;google_apis_playstore;x86_64")
            .expect("installed image");
        assert!(installed.installed);
        assert_eq!(installed.version, "7.0.0");

        assert!(images
            .iter()
            .all(|image| image.api == 30 || image.api == 36 || image.api == 37));
        assert!(images
            .iter()
            .filter(|image| image.api == 37)
            .all(|image| image.latest));
        assert!(images
            .iter()
            .filter(|image| image.api != 37)
            .all(|image| !image.latest));
        assert!(!images.iter().any(|image| image.variant == "default"));
        assert!(images.iter().all(|image| image.size.is_none()));
    }

    #[test]
    fn catalog_hardware_profiles_have_display_names() {
        let profiles = parse_hardware_profiles(AVDMANAGER_DEVICES);
        assert!(!profiles.is_empty());
        assert!(profiles
            .iter()
            .any(|profile| profile.id == "pixel_9" && profile.name == "Pixel 9"));
        assert!(profiles
            .iter()
            .any(|profile| profile.id == "pixel_9_pro" && profile.name == "Pixel 9 Pro"));
        assert!(profiles
            .iter()
            .any(|profile| profile.id == "pixel_tablet" && profile.name == "Pixel Tablet"));
        assert!(profiles.iter().any(|profile| {
            profile.id == "Clover Mini (2nd gen)" && profile.name == "Clover Mini (2nd gen)"
        }));
        assert!(profiles
            .iter()
            .any(|profile| profile.id == "medium_phone" && profile.name == "Medium Phone"));

        assert_eq!(
            display_name("automotive_1024p_landscape"),
            "Automotive 1024p Landscape"
        );
    }

    #[test]
    fn catalog_abi_selection_table() {
        assert_eq!(abi_for_arch("aarch64"), "arm64-v8a");
        assert_eq!(abi_for_arch("arm64"), "arm64-v8a");
        assert_eq!(abi_for_arch("x86_64"), "x86_64");
        assert_eq!(abi_for_arch("x86"), "x86_64");
        assert_eq!(abi_for_arch("unknown"), "x86_64");

        let catalog = AndroidCatalog {
            profiles: Vec::new(),
            images: vec![
                SystemImage {
                    package: "system-images;android-36;google_apis;arm64-v8a".to_string(),
                    api: 36,
                    variant: "google_apis".to_string(),
                    abi: "arm64-v8a".to_string(),
                    version: "1.0.0".to_string(),
                    installed: true,
                    size: None,
                    latest: true,
                },
                SystemImage {
                    package: "system-images;android-36;google_apis;x86_64".to_string(),
                    api: 36,
                    variant: "google_apis".to_string(),
                    abi: "x86_64".to_string(),
                    version: "1.0.0".to_string(),
                    installed: false,
                    size: None,
                    latest: true,
                },
            ],
            host_abi: "arm64-v8a",
        };
        let host: Vec<&str> = catalog
            .images_for_host()
            .map(|image| image.package.as_str())
            .collect();
        assert_eq!(host, vec!["system-images;android-36;google_apis;arm64-v8a"]);
    }
    proptest! {
        #[test]
        fn sdkmanager_list_parser_never_panics(input in "\\PC{0,4096}") {
            let images = parse_system_images(&input);
            let mut packages = std::collections::HashSet::new();
            for image in &images {
                prop_assert!(image.package.contains(';'));
                prop_assert!(!image.abi.is_empty());
                prop_assert!(!image.version.is_empty());
                prop_assert!(packages.insert(image.package.clone()));
            }
        }
    }
}
