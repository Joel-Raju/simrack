//! Parsers for `sdkmanager` and `xcodebuild` download output.

#[derive(Debug, Clone, PartialEq)]
pub struct ProgressUpdate {
    pub progress: Option<f32>,
    pub bytes: u64,
    pub speed: Option<u64>,
    pub finalizing: bool,
}

/// Parse one line of `sdkmanager "<package>"` output. The non-TTY output has a
/// URL line, optional percentage lines, then an `Unzipping` line.
pub fn parse_sdkmanager_line(line: &str) -> Option<ProgressUpdate> {
    let line = line.trim_matches(|ch| ch == '\r' || ch == '\n' || ch == ' ');
    if line.is_empty() {
        return None;
    }
    let lower = line.to_ascii_lowercase();
    if lower.starts_with("warning:")
        || lower.starts_with("the 'android'")
        || lower.starts_with("to learn")
        || lower.contains("accept?")
        || lower.contains("not been accepted")
    {
        return None;
    }

    let finalizing = lower.contains("unzipping") || lower.contains("installing");
    let progress = if lower.contains("download complete") {
        Some(1.0)
    } else {
        percentage(line)
    };
    let (bytes, speed) = size_and_speed(line);
    if progress.is_none()
        && !finalizing
        && !lower.starts_with("http")
        && !lower.contains("downloading")
    {
        return None;
    }

    Some(ProgressUpdate {
        progress: if finalizing && progress.is_none() {
            None
        } else {
            progress
        },
        bytes,
        speed,
        finalizing,
    })
}

/// Parse one line of `xcodebuild -downloadPlatform <platform>` output.
pub fn parse_xcodebuild_line(line: &str) -> Option<ProgressUpdate> {
    let line = line.trim_matches(|ch| ch == '\r' || ch == '\n' || ch == ' ');
    if line.is_empty() {
        return None;
    }
    let lower = line.to_ascii_lowercase();
    let finalizing = lower.contains("installing")
        || lower.contains("preparing")
        || lower.contains("download complete");
    let progress = if lower.contains("download complete") {
        Some(1.0)
    } else {
        percentage(line)
    };
    let (bytes, speed) = size_and_speed(line);
    if progress.is_none() && !finalizing && !lower.contains("downloading") {
        return None;
    }

    Some(ProgressUpdate {
        progress,
        bytes,
        speed,
        finalizing,
    })
}

fn percentage(line: &str) -> Option<f32> {
    let percent = line.find('%')?;
    let before = &line[..percent];
    let start = before
        .rfind(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
        .map(|index| index + 1)
        .unwrap_or(0);
    let value = before[start..].parse::<f32>().ok()?;
    if value.is_finite() {
        Some((value / 100.0).clamp(0.0, 1.0))
    } else {
        None
    }
}

fn size_and_speed(line: &str) -> (u64, Option<u64>) {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut bytes = 0;
    let mut speed = None;

    for (index, token) in tokens.iter().enumerate() {
        let Some((number, unit, is_speed)) = value_token(token).or_else(|| {
            let number = token
                .trim_start_matches(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
                .parse::<f64>()
                .ok()?;
            let next = tokens.get(index + 1)?;
            let (unit, is_speed) = unit_token(next)?;
            Some((number, unit, is_speed))
        }) else {
            continue;
        };
        let Some(total) = scaled(number, unit) else {
            continue;
        };
        if is_speed {
            speed = Some(total);
        } else if bytes == 0 && total > 0 {
            bytes = total;
        }
    }

    (bytes, speed)
}

fn value_token(token: &str) -> Option<(f64, &'static str, bool)> {
    let token = token.trim_start_matches(|ch: char| !(ch.is_ascii_digit() || ch == '.'));
    let split = token
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
        .unwrap_or(token.len());
    if split == 0 || split == token.len() {
        return None;
    }
    let number = token[..split].parse::<f64>().ok()?;
    let (unit, is_speed) = unit_token(&token[split..])?;
    Some((number, unit, is_speed))
}

fn unit_token(token: &str) -> Option<(&'static str, bool)> {
    let upper = token.to_ascii_uppercase();
    let upper = upper.trim_matches(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '/'));
    let is_speed = upper.ends_with("/S");
    let unit = match upper.trim_end_matches("/S") {
        "B" => "B",
        "KB" => "KB",
        "MB" => "MB",
        "GB" => "GB",
        _ => return None,
    };
    Some((unit, is_speed))
}

fn scaled(number: f64, unit: &str) -> Option<u64> {
    let multiplier = match unit {
        "B" => 1.0,
        "KB" => 1024.0,
        "MB" => 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((number * multiplier) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SDKMANAGER: &str = include_str!("../tests/fixtures/progress/sdkmanager.txt");
    const SDKMANAGER_REAL: &str = include_str!("../tests/fixtures/progress/sdkmanager-real.txt");
    const XCODEBUILD: &str = include_str!("../tests/fixtures/progress/xcodebuild.txt");

    #[test]
    fn sdkmanager_real_output_parses() {
        let updates: Vec<ProgressUpdate> = SDKMANAGER_REAL
            .lines()
            .filter_map(parse_sdkmanager_line)
            .collect();
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].progress, None);
        assert!(!updates[0].finalizing);
        assert!(updates[1].finalizing);
    }

    #[test]
    fn sdkmanager_progress_parser() {
        let updates: Vec<ProgressUpdate> = SDKMANAGER
            .lines()
            .filter_map(parse_sdkmanager_line)
            .collect();
        assert_eq!(updates.len(), 4);

        assert_eq!(updates[0].progress, None);
        assert!(!updates[0].finalizing);

        let progress = updates[1].progress.expect("45%");
        assert!((progress - 0.45).abs() < 0.001);
        assert_eq!(updates[1].speed, Some(12_897_484));
        assert_eq!(updates[1].bytes, 125_829_120);

        let progress = updates[2].progress.expect("90%");
        assert!((progress - 0.90).abs() < 0.001);

        assert!(updates[3].finalizing);
    }

    #[test]
    fn xcodebuild_progress_parser() {
        let updates: Vec<ProgressUpdate> = XCODEBUILD
            .lines()
            .filter_map(parse_xcodebuild_line)
            .collect();
        assert_eq!(updates.len(), 4);
        assert_eq!(updates[0].progress, None);
        assert!((updates[1].progress.unwrap() - 0.25).abs() < 0.001);
        assert!((updates[2].progress.unwrap() - 0.75).abs() < 0.001);
        assert!(updates[3].finalizing);
        assert_eq!(updates[3].progress, Some(1.0));
    }

    #[test]
    fn xcodebuild_carriage_return_line_parses() {
        let update = parse_xcodebuild_line(
            "Downloading iOS 26.2 Simulator (23C52) (arm64): 5.7% (480.1 MB of 8.39 GB)",
        )
        .expect("progress");
        assert!((update.progress.unwrap() - 0.057).abs() < 0.001);
        assert_eq!(update.bytes, (480.1 * 1024.0 * 1024.0) as u64);
        assert!(!update.finalizing);
    }

    #[test]
    fn non_progress_lines_are_ignored() {
        for line in [
            "WARNING: The SDK Manager CLI tool (sdkmanager) is deprecated.",
            "Accept? (y/N):",
            "Review licenses that have not been accepted (y/N)?",
            "",
        ] {
            assert!(parse_sdkmanager_line(line).is_none(), "{line}");
        }
    }
}
