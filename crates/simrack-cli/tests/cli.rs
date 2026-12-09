use assert_cmd::Command;
use serde_json::Value;

const IOS_UDID: &str = "123E4567-E89B-12D3-A456-426614174000";

#[allow(clippy::expect_used)]
fn simrack() -> Command {
    let mut command = Command::cargo_bin("simrack").expect("simrack binary");
    command.env("SIMRACK_FAKE", "1");
    command
}

#[allow(clippy::expect_used)]
fn stdout(command: &mut Command) -> String {
    let output = command.output().expect("run simrack");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8 stdout")
}

#[test]
fn list_text_shows_both_platforms() {
    let output = stdout(simrack().arg("list"));
    assert!(output.contains("PLATFORM"));
    assert!(output.contains("Pixel 9a"));
    assert!(output.contains("iPhone 17 Pro"));
}

#[test]
fn list_json_matches_the_documented_schema() {
    let output = stdout(simrack().args(["list", "--json"]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    let rows = value.as_array().expect("array of devices");

    assert!(!rows.is_empty());
    for row in rows {
        let object = row.as_object().expect("device object");
        let keys: Vec<&str> = object.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            vec![
                "disk_bytes",
                "id",
                "name",
                "os_version",
                "pinned",
                "platform",
                "state"
            ],
            "the JSON shape is documented in docs/cli-schema.md"
        );

        let platform = object["platform"].as_str().expect("platform string");
        assert!(matches!(platform, "ios" | "android"));
        assert!(object["id"]
            .as_str()
            .expect("id string")
            .starts_with(&format!("{platform}:")));
        assert!(object["name"].is_string());
        assert!(object["os_version"].is_string());
        assert!(matches!(
            object["state"].as_str(),
            Some("shutdown" | "booting" | "booted" | "shutting_down" | "unknown")
        ));
        assert!(object["pinned"].is_boolean());
        assert!(object["disk_bytes"].is_u64() || object["disk_bytes"].is_null());
    }

    assert!(rows.iter().any(|row| row["name"] == "Pixel 9a"));
    assert!(rows.iter().any(|row| row["pinned"] == true));
}

#[test]
fn list_quiet_prints_only_ids() {
    let output = stdout(simrack().args(["--quiet", "list"]));
    let lines: Vec<&str> = output.lines().collect();

    assert_eq!(lines.len(), 4);
    for line in lines {
        assert!(line.starts_with("ios:") || line.starts_with("android:"));
    }
}

#[test]
fn selectors_accept_full_id_name_prefix_and_raw_udid() {
    for selector in [
        "android:Pixel_9a",
        "Pixel_9a",
        "Pixel_9",
        IOS_UDID,
        "iPhone 17 Pro",
        "iphone 17 p",
    ] {
        let output = stdout(simrack().args(["shutdown", selector]));
        assert!(
            output.contains("Shut down"),
            "selector {selector:?} should resolve: {output}"
        );
    }
}

#[test]
fn ambiguous_selector_exits_two_with_candidates() {
    let output = simrack().args(["shutdown", "iPhone"]).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("more than one device"), "{stderr}");
    assert!(stderr.contains("iPhone 17 Pro"), "{stderr}");
    assert!(stderr.contains("iPhone 17"), "{stderr}");
}

#[test]
fn missing_selector_exits_one() {
    let output = simrack()
        .args(["shutdown", "not-a-device"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no device matches"), "{stderr}");
    assert!(stderr.contains("simrack list"), "{stderr}");
}

#[test]
fn wipe_and_delete_require_yes_when_not_interactive() {
    for command in ["wipe", "delete"] {
        let output = simrack().args([command, "Pixel_9a"]).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("--yes"), "{stderr}");

        let output = stdout(simrack().args([command, "Pixel_9a", "--yes"]));
        assert!(output.contains(if command == "wipe" {
            "Wiped"
        } else {
            "Deleted"
        }));
    }
}

#[test]
fn boot_wait_reports_a_booted_device() {
    let output = stdout(simrack().args(["boot", "Pixel 9a", "--wait"]));
    assert!(output.contains("Booted android:Pixel_9a"), "{output}");
}

#[test]
fn screenshot_writes_a_png() {
    let temp = tempfile::TempDir::new().unwrap();
    let path = temp.path().join("shot.png");
    let output =
        stdout(simrack().args(["screenshot", "iPhone 17 Pro", "-o", path.to_str().unwrap()]));

    assert!(output.contains(&path.display().to_string()));
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn screenshot_rejects_a_shutdown_device() {
    let temp = tempfile::TempDir::new().unwrap();
    let path = temp.path().join("shot.png");
    let output = simrack()
        .args(["screenshot", "Pixel 9a", "-o", path.to_str().unwrap()])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(!path.exists());
}

#[test]
fn rotate_json_reports_the_direction() {
    let output = stdout(simrack().args(["rotate", "iPhone 17 Pro", "left", "--json"]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["id"], "ios:123E4567-E89B-12D3-A456-426614174000");
    assert_eq!(value["direction"], "left");
}

#[test]
fn rotate_rejects_a_shutdown_device() {
    let output = simrack().args(["rotate", "Pixel 9a"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn rotate_rejects_an_unknown_direction() {
    let output = simrack()
        .args(["rotate", "iPhone 17 Pro", "sideways"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn location_set_json_reports_the_coordinates() {
    let output = stdout(simrack().args([
        "location",
        "iPhone 17 Pro",
        "set",
        "37.8199",
        "-122.4783",
        "--json",
    ]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["id"], "ios:123E4567-E89B-12D3-A456-426614174000");
    assert_eq!(value["latitude"], 37.8199);
    assert_eq!(value["longitude"], -122.4783);
    assert_eq!(value["cleared"], false);
}

#[test]
fn location_clear_json_reports_cleared() {
    let output = stdout(simrack().args(["location", "iPhone 17 Pro", "clear", "--json"]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["cleared"], true);
}

#[test]
fn location_rejects_out_of_range_coordinates() {
    let output = simrack()
        .args(["location", "iPhone 17 Pro", "set", "91", "0"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("latitude"), "{stderr}");
}

#[test]
fn location_rejects_a_shutdown_device() {
    let output = simrack()
        .args(["location", "Pixel 9a", "set", "37.8199", "-122.4783"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn shell_is_unsupported_on_ios() {
    let output = simrack().args(["shell", "iPhone 17 Pro"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unsupported"), "{stderr}");
    assert!(stderr.contains("one-shot"), "{stderr}");
}

#[test]
fn open_url_json_reports_the_url() {
    let output =
        stdout(simrack().args(["open-url", "iPhone 17 Pro", "https://example.com", "--json"]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["id"], "ios:123E4567-E89B-12D3-A456-426614174000");
    assert_eq!(value["url"], "https://example.com");
}

#[test]
fn open_url_rejects_a_bare_host() {
    let output = simrack()
        .args(["open-url", "iPhone 17 Pro", "example.com"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("scheme"), "{stderr}");
}

#[test]
fn push_json_reports_the_bundle() {
    let temp = tempfile::TempDir::new().unwrap();
    let payload = temp.path().join("payload.json");
    std::fs::write(&payload, r#"{"aps":{"alert":"hi"}}"#).unwrap();

    let output = stdout(simrack().args([
        "push",
        "iPhone 17 Pro",
        "com.example.app",
        payload.to_str().unwrap(),
        "--json",
    ]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["bundle_id"], "com.example.app");
}

#[test]
fn push_rejects_invalid_json() {
    let temp = tempfile::TempDir::new().unwrap();
    let payload = temp.path().join("payload.json");
    std::fs::write(&payload, "{not json").unwrap();

    let output = simrack()
        .args([
            "push",
            "iPhone 17 Pro",
            "com.example.app",
            payload.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not valid JSON"), "{stderr}");
}

#[test]
fn lifecycle_json_is_machine_readable() {
    let output = stdout(simrack().args(["boot", "Pixel_9a", "--json"]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["id"], "android:Pixel_9a");
    assert_eq!(value["action"], "boot");
}

#[test]
fn doctor_table_lists_every_check() {
    let output = stdout(simrack().arg("doctor"));

    assert!(output.contains("STATUS"));
    assert!(output.contains("Xcode"));
    assert!(output.contains("Command line tools"));
    assert!(output.contains("iOS runtime"));
    assert!(output.contains("Android SDK"));
    assert!(output.contains("Android emulator"));
    assert!(output.contains("Platform tools"));
    assert!(output.contains("Java (17+)"));
    assert!(output.contains("Accessibility access"));
    assert!(output.contains("Optional"));
}

#[test]
fn doctor_json_matches_the_documented_shape() {
    let output = stdout(simrack().args(["doctor", "--json"]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    let rows = value.as_array().expect("array of checks");

    assert_eq!(rows.len(), 8);
    for row in rows {
        let object = row.as_object().expect("check object");
        let keys: Vec<&str> = object.keys().map(String::as_str).collect();
        assert_eq!(keys, vec!["detail", "fix", "id", "status", "title"]);
        assert!(matches!(
            object["status"].as_str(),
            Some("ready" | "missing" | "optional" | "warning")
        ));
        assert!(object["id"].is_string());
        assert!(object["title"].is_string());
        assert!(object["detail"].is_string());
        assert!(object["fix"].is_string() || object["fix"].is_null());
    }

    let accessibility = rows
        .iter()
        .find(|row| row["id"] == "accessibility")
        .expect("accessibility row");
    assert_eq!(accessibility["status"], "optional");
}

#[test]
fn wait_booted_json_reports_a_booted_device() {
    let output =
        stdout(simrack().args(["wait-booted", "iPhone 17 Pro", "--timeout", "1", "--json"]));
    let value: Value = serde_json::from_str(&output).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["id"], format!("ios:{IOS_UDID}"));
    assert_eq!(value["state"], "booted");
}

#[test]
fn wait_booted_timeout_exits_one() {
    let output = simrack()
        .args(["wait-booted", "Pixel 9a", "--timeout", "0"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("timed out"), "{stderr}");
}

#[test]
fn run_latest_boots_the_newest_fake_device() {
    for (platform, prefix) in [("ios", "ios:"), ("android", "android:")] {
        let output = stdout(simrack().args(["run", platform, "--latest", "--json"]));
        let value: Value = serde_json::from_str(&output).expect("valid JSON");
        assert_eq!(value["ok"], true);
        assert_eq!(value["platform"], platform);
        assert!(
            value["id"].as_str().unwrap_or_default().starts_with(prefix),
            "{output}"
        );
    }
}

#[test]
fn up_json_boots_known_devices_and_reports_missing() {
    let temp = tempfile::TempDir::new().unwrap();
    std::fs::write(
        temp.path().join("simrack.json"),
        r#"{ "devices": [
            { "name": "Pixel 9a" },
            { "name": "Ghost Phone", "boot": true }
        ] }"#,
    )
    .unwrap();

    let output = simrack()
        .current_dir(temp.path())
        .args(["up", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    assert_eq!(value["ok"], false);
    assert_eq!(value["booted"], serde_json::json!(["android:Pixel_9a"]));
    assert_eq!(value["missing"], serde_json::json!(["Ghost Phone"]));
    assert_eq!(value["errors"], serde_json::json!([]));
}

#[test]
fn up_with_a_missing_file_exits_two() {
    let temp = tempfile::TempDir::new().unwrap();
    let output = simrack()
        .current_dir(temp.path())
        .args(["up", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("simrack.json"), "{stderr}");
}

#[test]
fn up_with_invalid_json_exits_two() {
    let temp = tempfile::TempDir::new().unwrap();
    std::fs::write(temp.path().join("simrack.json"), "{not json").unwrap();
    let output = simrack()
        .current_dir(temp.path())
        .args(["up", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("valid simrack.json"), "{stderr}");
}
