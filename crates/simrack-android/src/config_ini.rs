//! A comment-preserving AVD `config.ini` model. M1-06 uses it read-only;
//! M1-07 adds typed setters and atomic writes.

use std::fs;
use std::path::Path;

use simrack_core::SimError;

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
        let lines = input
            .lines()
            .map(|line| {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    ConfigLine {
                        raw: line.to_string(),
                        key: None,
                        value: None,
                    }
                } else if let Some((key, value)) = line.split_once('=') {
                    ConfigLine {
                        raw: line.to_string(),
                        key: Some(key.trim().to_string()),
                        value: Some(value.trim().to_string()),
                    }
                } else {
                    ConfigLine {
                        raw: line.to_string(),
                        key: None,
                        value: None,
                    }
                }
            })
            .collect();

        Self { lines }
    }

    pub fn load(path: &Path) -> Result<Self, SimError> {
        let text = fs::read_to_string(path)?;
        Ok(Self::parse(&text))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines
            .iter()
            .find(|line| line.key.as_deref() == Some(key))
            .and_then(|line| line.value.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keys_comments_and_unknown_fields() {
        let config = ConfigIni::parse(
            "# comment\nhw.ramSize=2G\nimage.sysdir.1=system-images/android-36/google_apis/arm64-v8a/\nunknown = value \n",
        );

        assert_eq!(config.get("hw.ramSize"), Some("2G"));
        assert_eq!(
            config.get("image.sysdir.1"),
            Some("system-images/android-36/google_apis/arm64-v8a/")
        );
        assert_eq!(config.get("unknown"), Some("value"));
        assert_eq!(config.get("missing"), None);
    }
}
