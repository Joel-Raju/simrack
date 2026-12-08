//! Validation for URLs opened on a device.

use crate::error::SimError;

/// Validate a URL before handing it to `simctl openurl` or `am start`.
/// Requires an explicit `scheme://` so a bare host cannot become an intent.
pub fn validate_url(value: &str) -> Result<String, SimError> {
    let url = value.trim();
    if url.is_empty() {
        return Err(SimError::InvalidInput("URL is empty".to_string()));
    }
    if url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err(SimError::InvalidInput(
            "URL must not contain spaces or control characters".to_string(),
        ));
    }

    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(SimError::InvalidInput(
            "URL must include a scheme, e.g. https://example.com".to_string(),
        ));
    };
    if !valid_scheme(scheme) {
        return Err(SimError::InvalidInput(format!(
            "invalid URL scheme {scheme:?}; use letters, digits, '+', '-' or '.'"
        )));
    }
    if rest.is_empty() {
        return Err(SimError::InvalidInput(
            "URL has a scheme but no address".to_string(),
        ));
    }

    Ok(url.to_string())
}

fn valid_scheme(scheme: &str) -> bool {
    let mut chars = scheme.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_validation_table() {
        let valid = [
            "https://example.com",
            "http://localhost:3000/path?q=1#frag",
            "myapp://open",
            "simrack://device/abc",
            "  https://example.com  ",
        ];
        for url in valid {
            assert!(validate_url(url).is_ok(), "{url}");
        }

        let invalid = [
            "",
            "   ",
            "example.com",
            "://example.com",
            "1http://example.com",
            "http://",
            "ht tp://example.com",
            "https://exa mple.com",
            "https://exa\nmple.com",
            "javascript:alert(1)",
            "mailto:user@example.com",
        ];
        for url in invalid {
            assert!(
                matches!(validate_url(url), Err(SimError::InvalidInput(_))),
                "{url:?} should be rejected"
            );
        }
    }

    #[test]
    fn url_is_trimmed_before_returning() {
        assert_eq!(
            validate_url("  https://example.com  ").unwrap(),
            "https://example.com"
        );
    }
}
