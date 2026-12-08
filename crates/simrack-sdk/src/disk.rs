//! Free-disk pre-check for SDK downloads.

use simrack_core::SimError;

/// Keep 5 GB free beyond the package itself.
pub const DISK_MARGIN_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// `required == None` means the package size is unknown; skip the check.
pub fn disk_precheck(required: Option<u64>, free: u64) -> Result<(), SimError> {
    let Some(required) = required else {
        return Ok(());
    };
    let needed = required.saturating_add(DISK_MARGIN_BYTES);
    if free < needed {
        return Err(SimError::State(format!(
            "not enough disk space: need {} plus a 5 GB margin, have {} free",
            format_bytes(required),
            format_bytes(free)
        )));
    }
    Ok(())
}

/// Parse the `Available` column of `df -k` (1 KiB blocks) as bytes.
pub fn parse_df_available(output: &str) -> Option<u64> {
    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        if let Ok(kib) = fields[3].parse::<u64>() {
            return Some(kib.saturating_mul(1024));
        }
    }
    None
}

fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else {
        format!("{bytes:.0} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn disk_precheck_table() {
        assert!(disk_precheck(None, 0).is_ok());
        assert!(disk_precheck(Some(GB), 6 * GB).is_ok());
        assert!(disk_precheck(Some(GB), GB + DISK_MARGIN_BYTES).is_ok());
        assert!(disk_precheck(Some(GB), GB + DISK_MARGIN_BYTES - 1).is_err());
        assert!(disk_precheck(Some(2 * GB), 6 * GB).is_err());
        assert!(disk_precheck(Some(u64::MAX), 1).is_err());
    }

    #[test]
    fn parses_df_available_column() {
        let output = "Filesystem 1024-blocks      Used Available Capacity iused     ifree %iused  Mounted on\n\
                      /dev/disk3s1s1   482797652  12345678 400000000    4%  500000 4000000000    0%   /\n";
        assert_eq!(parse_df_available(output), Some(400_000_000 * 1024));
        assert_eq!(parse_df_available(""), None);
        assert_eq!(
            parse_df_available("Filesystem 1024-blocks Used Available\n"),
            None
        );
    }
}
