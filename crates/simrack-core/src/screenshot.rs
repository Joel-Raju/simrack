//! Screenshot file naming shared by the CLI and desktop app.

use std::path::{Path, PathBuf};

use time::OffsetDateTime;

/// Sanitize a device name for a file name. Spaces and unsafe characters become
/// a single dash; the result is trimmed and capped at 48 characters.
pub fn sanitize_name(name: &str) -> String {
    let mut sanitized = String::new();
    let mut pending_dash = false;

    for character in name.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-') {
            if character == '-' {
                if pending_dash || sanitized.is_empty() {
                    continue;
                }
                pending_dash = true;
            } else {
                pending_dash = false;
            }
            sanitized.push(character);
        } else if !sanitized.is_empty() && !pending_dash {
            pending_dash = true;
            sanitized.push('-');
        }
    }

    let sanitized = sanitized
        .trim_matches(|character| matches!(character, '-' | '.' | '_'))
        .to_string();
    let sanitized = if sanitized.is_empty() {
        "device".to_string()
    } else {
        sanitized
    };

    sanitized.chars().take(48).collect()
}

/// `YYYYMMDD-HHMMSS`.
pub fn format_timestamp(timestamp: OffsetDateTime) -> String {
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        timestamp.year(),
        timestamp.month() as u8,
        timestamp.day(),
        timestamp.hour(),
        timestamp.minute(),
        timestamp.second()
    )
}

pub fn file_name(device_name: &str, timestamp: OffsetDateTime) -> String {
    format!(
        "{}-{}.png",
        sanitize_name(device_name),
        format_timestamp(timestamp)
    )
}

pub fn output_path(directory: &Path, device_name: &str, timestamp: OffsetDateTime) -> PathBuf {
    directory.join(file_name(device_name, timestamp))
}

pub fn default_directory(home: &Path) -> PathBuf {
    home.join("Pictures/SimRack")
}

pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn screenshot_names_are_sanitized() {
        assert_eq!(sanitize_name("iPhone 17 Pro"), "iPhone-17-Pro");
        assert_eq!(sanitize_name("Pixel 9a / AOSP"), "Pixel-9a-AOSP");
        assert_eq!(sanitize_name("  Pixel   8  "), "Pixel-8");
        assert_eq!(sanitize_name("bad///name"), "bad-name");
        assert_eq!(sanitize_name(""), "device");
        assert_eq!(sanitize_name("---"), "device");
        assert_eq!(sanitize_name(&"a".repeat(80)).len(), 48);
    }

    #[test]
    fn screenshot_timestamp_and_file_name() {
        let timestamp = datetime!(2026-12-07 18:04:05 UTC);
        assert_eq!(format_timestamp(timestamp), "20261207-180405");
        assert_eq!(
            file_name("iPhone 17 Pro", timestamp),
            "iPhone-17-Pro-20261207-180405.png"
        );
    }

    #[test]
    fn screenshot_default_path() {
        let home = Path::new("/Users/example");
        assert_eq!(
            output_path(
                &default_directory(home),
                "Pixel 9a",
                datetime!(2026-12-07 18:04:05 UTC)
            ),
            PathBuf::from("/Users/example/Pictures/SimRack/Pixel-9a-20261207-180405.png")
        );
    }
}
