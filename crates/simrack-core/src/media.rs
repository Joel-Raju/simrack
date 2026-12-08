//! File-type routing for media and app installs.

use std::path::Path;

use crate::error::SimError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Media,
    IosApp,
    AndroidApp,
}

impl FileKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Media => "media",
            Self::IosApp => "iOS app",
            Self::AndroidApp => "Android app",
        }
    }
}

const MEDIA_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "heic", "heif", "webp", "tif", "tiff", "bmp", "mp4", "mov", "m4v",
    "avi", "mkv", "webm", "3gp",
];

/// Route a file by extension. Unsupported extensions are rejected rather than
/// guessed at.
pub fn classify(path: &Path) -> Result<FileKind, SimError> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "app" => Ok(FileKind::IosApp),
        "apk" => Ok(FileKind::AndroidApp),
        extension if MEDIA_EXTENSIONS.contains(&extension) => Ok(FileKind::Media),
        _ => Err(SimError::InvalidInput(format!(
            "unsupported file type: {} (use an image, video, .app or .apk)",
            path.display()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn file_type_routing_table() {
        let cases = [
            ("photo.png", FileKind::Media),
            ("photo.JPG", FileKind::Media),
            ("clip.MOV", FileKind::Media),
            ("clip.mp4", FileKind::Media),
            ("image.heic", FileKind::Media),
            ("MyApp.app", FileKind::IosApp),
            ("app-release.apk", FileKind::AndroidApp),
        ];
        for (name, expected) in cases {
            assert_eq!(classify(&PathBuf::from(name)).unwrap(), expected, "{name}");
        }
    }

    #[test]
    fn unsupported_files_are_rejected() {
        for name in ["notes.txt", "archive.zip", "Makefile", "app.app.zip"] {
            assert!(
                matches!(
                    classify(&PathBuf::from(name)),
                    Err(SimError::InvalidInput(_))
                ),
                "{name}"
            );
        }
    }
}
