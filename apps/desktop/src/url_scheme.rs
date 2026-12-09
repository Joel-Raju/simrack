//! Parse `simrack://` links and receive them from LaunchServices on macOS.
//!
//! Only the documented actions are accepted. Every parameter is decoded and
//! bounded here, before any device lookup or command runs.

use std::fmt;
use std::time::{Duration, Instant};

/// Longest accepted link. Real links are far shorter; this stops runaway input.
pub const MAX_URL_LEN: usize = 2048;
const MAX_DEVICE_LEN: usize = 256;
const MAX_PENDING: usize = 8;
/// Wait this long for the first device list before reporting a bad selector.
const DEVICE_LOAD_GRACE: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlRequest {
    Boot { device: String },
    Screenshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlError {
    message: String,
    hint: &'static str,
}

impl UrlError {
    fn new(message: impl Into<String>, hint: &'static str) -> Self {
        Self {
            message: message.into(),
            hint,
        }
    }

    pub fn user_message(&self) -> &str {
        &self.message
    }

    pub fn fix_hint(&self) -> &'static str {
        self.hint
    }
}

impl fmt::Display for UrlError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for UrlError {}

const LINK_HELP: &str = "Use simrack://boot?device=NAME or simrack://screenshot.";

/// Parse one link. Surrounding whitespace is ignored; whitespace inside the
/// link is rejected rather than silently repaired.
pub fn parse(raw: &str) -> Result<UrlRequest, UrlError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(UrlError::new("The SimRack link is empty", LINK_HELP));
    }
    if raw.len() > MAX_URL_LEN {
        return Err(UrlError::new("The SimRack link is too long", LINK_HELP));
    }
    if raw
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(UrlError::new(
            "The SimRack link contains spaces or control characters",
            "Percent-encode spaces as %20.",
        ));
    }

    let Some((scheme, rest)) = raw.split_once("://") else {
        return Err(UrlError::new(
            "The link is missing its simrack:// scheme",
            LINK_HELP,
        ));
    };
    if !scheme.eq_ignore_ascii_case("simrack") {
        return Err(UrlError::new(
            format!("{scheme:?} is not a SimRack link"),
            LINK_HELP,
        ));
    }
    if rest.is_empty() {
        return Err(UrlError::new("The SimRack link has no action", LINK_HELP));
    }
    if rest.contains('#') {
        return Err(UrlError::new(
            "The SimRack link must not have a fragment",
            LINK_HELP,
        ));
    }

    let (target, query) = match rest.split_once('?') {
        Some((target, query)) => (target, Some(query)),
        None => (rest, None),
    };
    if query.is_some_and(|query| query.contains('?')) {
        return Err(UrlError::new(
            "The SimRack link has more than one query string",
            LINK_HELP,
        ));
    }

    let (action, path) = match target.split_once('/') {
        Some((action, path)) => (action, Some(path)),
        None => (target, None),
    };
    if path.is_some_and(|path| !path.is_empty() && path != "/") {
        return Err(UrlError::new(
            "The SimRack link has an unexpected path",
            LINK_HELP,
        ));
    }

    match action.to_ascii_lowercase().as_str() {
        "boot" => parse_boot(query),
        "screenshot" => {
            if query.is_some_and(|query| !query.is_empty()) {
                return Err(UrlError::new(
                    "simrack://screenshot does not take parameters",
                    LINK_HELP,
                ));
            }
            Ok(UrlRequest::Screenshot)
        }
        _ => Err(UrlError::new(
            format!("Unknown SimRack action {action:?}"),
            LINK_HELP,
        )),
    }
}

fn parse_boot(query: Option<&str>) -> Result<UrlRequest, UrlError> {
    let query = query.filter(|query| !query.is_empty()).ok_or_else(|| {
        UrlError::new(
            "simrack://boot needs a device parameter",
            "Example: simrack://boot?device=Pixel%209",
        )
    })?;

    let mut device = None;
    for pair in query.split('&') {
        if pair.is_empty() {
            return Err(UrlError::new(
                "The SimRack link has an empty parameter",
                LINK_HELP,
            ));
        }
        let Some((key, value)) = pair.split_once('=') else {
            return Err(UrlError::new(
                "Every SimRack parameter needs a name and a value",
                LINK_HELP,
            ));
        };
        if key != "device" {
            return Err(UrlError::new(
                format!("Unknown SimRack parameter {key:?}"),
                LINK_HELP,
            ));
        }
        if device.is_some() {
            return Err(UrlError::new(
                "The device parameter appears more than once",
                LINK_HELP,
            ));
        }

        let value = percent_decode(value)?;
        if value.trim().is_empty() {
            return Err(UrlError::new(
                "The device parameter is empty",
                "Pass a device name or id, e.g. device=Pixel%209.",
            ));
        }
        if value.chars().count() > MAX_DEVICE_LEN {
            return Err(UrlError::new("The device parameter is too long", LINK_HELP));
        }
        if value.chars().any(char::is_control) {
            return Err(UrlError::new(
                "The device parameter contains control characters",
                LINK_HELP,
            ));
        }
        device = Some(value);
    }

    let Some(device) = device else {
        return Err(UrlError::new(
            "simrack://boot needs a device parameter",
            "Example: simrack://boot?device=Pixel%209",
        ));
    };
    Ok(UrlRequest::Boot { device })
}

fn percent_decode(value: &str) -> Result<String, UrlError> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(bad_encoding());
            }
            let high = hex_value(bytes[index + 1]).ok_or_else(bad_encoding)?;
            let low = hex_value(bytes[index + 2]).ok_or_else(bad_encoding)?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| bad_encoding())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn bad_encoding() -> UrlError {
    UrlError::new(
        "The SimRack link has invalid percent-encoding",
        "Encode spaces as %20 and use two hex digits after each %.",
    )
}

// The Apple event handler and the Slint timer need not share a thread.
static PENDING: std::sync::Mutex<Vec<(String, Instant)>> = std::sync::Mutex::new(Vec::new());

/// Remove the oldest link waiting to be handled.
pub fn take_next() -> Option<(String, Instant)> {
    let mut queue = PENDING.lock().ok()?;
    if queue.is_empty() {
        None
    } else {
        Some(queue.remove(0))
    }
}

/// Put a link back while the device list is still loading.
pub fn requeue(url: String, deadline: Instant) {
    if let Ok(mut queue) = PENDING.lock() {
        if queue.len() < MAX_PENDING {
            queue.insert(0, (url, deadline));
        }
    }
}

fn queue(url: String) {
    if url.len() > MAX_URL_LEN {
        tracing::warn!("ignored an oversized SimRack link");
        return;
    }
    if let Ok(mut queue) = PENDING.lock() {
        if queue.len() >= MAX_PENDING {
            queue.remove(0);
        }
        queue.push((url, Instant::now() + DEVICE_LOAD_GRACE));
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{define_class, msg_send, sel, AnyThread};
    use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager};

    // Four-character codes from AppleEvents.h. `GURL` is both the Internet
    // event class and the get-URL event id; `----` is keyDirectObject.
    const INTERNET_EVENT_CLASS: u32 = 0x4755_524c;
    const GET_URL_EVENT_ID: u32 = 0x4755_524c;
    const KEY_DIRECT_OBJECT: u32 = 0x2d2d_2d2d;

    struct HandlerIvars;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and the handler has
        // no Drop implementation.
        #[unsafe(super(NSObject))]
        #[name = "SimRackUrlHandler"]
        #[ivars = HandlerIvars]
        struct UrlHandler;

        impl UrlHandler {
            #[unsafe(method(handleGetURLEvent:withReplyEvent:))]
            fn handle_get_url(
                &self,
                event: Option<&NSAppleEventDescriptor>,
                _reply: Option<&NSAppleEventDescriptor>,
            ) {
                let Some(event) = event else {
                    return;
                };
                let Some(value) = event.paramDescriptorForKeyword(KEY_DIRECT_OBJECT) else {
                    tracing::warn!("SimRack link event had no direct object");
                    return;
                };
                let Some(url) = value.stringValue() else {
                    tracing::warn!("SimRack link event was not a string");
                    return;
                };
                super::queue(url.to_string());
            }
        }
    );

    impl UrlHandler {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(HandlerIvars);
            unsafe { msg_send![super(this), init] }
        }
    }

    thread_local! {
        static HANDLER: RefCell<Option<Retained<UrlHandler>>> = const { RefCell::new(None) };
    }

    /// Register for `open simrack://...` links. Call on the main thread before
    /// the Slint event loop starts.
    pub fn install() {
        let manager = NSAppleEventManager::sharedAppleEventManager();
        let handler = UrlHandler::new();
        let target: &AnyObject = unsafe { &*(&*handler as *const UrlHandler as *const AnyObject) };
        // SAFETY: the handler implements the selector and stays alive in the
        // thread-local below for the lifetime of the process.
        unsafe {
            manager.setEventHandler_andSelector_forEventClass_andEventID(
                target,
                sel!(handleGetURLEvent:withReplyEvent:),
                INTERNET_EVENT_CLASS,
                GET_URL_EVENT_ID,
            );
        }
        HANDLER.with(|slot| *slot.borrow_mut() = Some(handler));
        tracing::debug!("registered the simrack:// URL handler");
    }
}

#[cfg(target_os = "macos")]
pub use mac::install;

#[cfg(not(target_os = "macos"))]
pub fn install() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_scheme_accepts_documented_links() {
        assert_eq!(
            parse("simrack://boot?device=Pixel%209"),
            Ok(UrlRequest::Boot {
                device: "Pixel 9".to_string()
            })
        );
        assert_eq!(
            parse("simrack://boot?device=iPhone%2017%20Pro"),
            Ok(UrlRequest::Boot {
                device: "iPhone 17 Pro".to_string()
            })
        );
        assert_eq!(
            parse("simrack://BOOT?device=abc"),
            Ok(UrlRequest::Boot {
                device: "abc".to_string()
            })
        );
        assert_eq!(parse("simrack://screenshot"), Ok(UrlRequest::Screenshot));
        assert_eq!(parse("simrack://screenshot/"), Ok(UrlRequest::Screenshot));
        assert_eq!(
            parse("simrack://boot?device=%E2%9C%93"),
            Ok(UrlRequest::Boot {
                device: "✓".to_string()
            })
        );
        assert_eq!(
            parse("simrack://boot?device=abc+def"),
            Ok(UrlRequest::Boot {
                device: "abc+def".to_string()
            })
        );
        assert_eq!(
            parse("  simrack://boot?device=abc  "),
            Ok(UrlRequest::Boot {
                device: "abc".to_string()
            })
        );
    }

    #[test]
    fn url_scheme_rejects_unknown_actions_and_parameters() {
        for url in [
            "",
            "   ",
            "http://boot?device=abc",
            "simrack:/boot?device=abc",
            "simrack://",
            "simrack://unknown?device=abc",
            "simrack://screenshot?device=abc",
            "simrack://boot",
            "simrack://boot?",
            "simrack://boot?device=",
            "simrack://boot?device=%20%20",
            "simrack://boot?device=abc&device=def",
            "simrack://boot?device=abc&extra=1",
            "simrack://boot?device=abc&",
            "simrack://boot?device",
            "simrack://boot/path?device=abc",
            "simrack://boot?device=abc#fragment",
            "simrack://user@boot?device=abc",
            "simrack://boot:80?device=abc",
        ] {
            assert!(parse(url).is_err(), "{url:?} should be rejected");
        }
    }

    #[test]
    fn url_scheme_rejects_hostile_parameters() {
        for url in [
            "simrack://boot?device=%ZZ",
            "simrack://boot?device=%0",
            "simrack://boot?device=%00",
            "simrack://boot?device=%0A",
            "simrack://boot?device=%FF",
            "simrack://boot?device=Pixel 9",
            "simrack://boot?device=abc?def",
        ] {
            assert!(parse(url).is_err(), "{url:?} should be rejected");
        }

        let long = format!("simrack://boot?device={}", "a".repeat(MAX_DEVICE_LEN + 1));
        assert!(parse(&long).is_err());
        let oversized = format!("simrack://boot?device={}", "a".repeat(MAX_URL_LEN));
        assert!(parse(&oversized).is_err());

        assert_eq!(
            parse("simrack://boot?device=%2e%2e%2fsecret"),
            Ok(UrlRequest::Boot {
                device: "../secret".to_string()
            })
        );
    }
}
