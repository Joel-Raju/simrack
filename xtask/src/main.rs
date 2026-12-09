//! Workspace tasks: `cargo xtask tokens|contrast|docs`.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct ColorPair {
    light: String,
    dark: String,
}

#[derive(Deserialize)]
struct Tokens {
    color: BTreeMap<String, ColorPair>,
    opacity: BTreeMap<String, f64>,
    radius: BTreeMap<String, f64>,
    space: Vec<f64>,
    #[serde(rename = "type")]
    typography: serde_json::Map<String, Value>,
    motion: BTreeMap<String, u64>,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("xtask: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    match args.as_slice() {
        ["tokens"] => generate(false),
        ["tokens", "--check"] => generate(true),
        ["contrast"] | ["contrast", "--table"] => print_contrast(),
        ["docs"] => generate_docs(),
        _ => usage(),
    }
}

fn usage() -> ! {
    eprintln!("usage: cargo xtask tokens [--check] | contrast [--table] | docs");
    std::process::exit(2);
}

fn err(message: impl Into<String>) -> Box<dyn Error> {
    Box::new(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        message.into(),
    ))
}

fn repo_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    match manifest.parent() {
        Some(parent) => parent.to_path_buf(),
        None => manifest.to_path_buf(),
    }
}

fn tokens_path() -> PathBuf {
    repo_root().join("packages/design-tokens/tokens.json")
}

fn load_tokens() -> Result<Tokens> {
    let text = fs::read_to_string(tokens_path())?;
    let tokens: Tokens = serde_json::from_str(&text)?;
    validate(&tokens)?;
    Ok(tokens)
}

fn validate(tokens: &Tokens) -> Result<()> {
    if tokens.color.is_empty() {
        return Err(err("tokens.json has no colors"));
    }
    for (name, pair) in &tokens.color {
        validate_hex(name, &pair.light)?;
        validate_hex(name, &pair.dark)?;
    }
    Ok(())
}

fn validate_hex(name: &str, value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    let valid =
        bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit);
    if valid {
        Ok(())
    } else {
        Err(err(format!("{name}: expected #RRGGBB, got {value}")))
    }
}

fn fmt_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn space_name(value: f64) -> String {
    format!("space-{}", fmt_num(value))
}

fn generate(check: bool) -> Result<()> {
    let tokens = load_tokens()?;
    let theme = render_theme(&tokens)?;
    let css = render_css(&tokens)?;
    let root = repo_root();
    let outputs = [
        (root.join("crates/simrack-ui/ui/theme.slint"), theme),
        (root.join("apps/web/src/styles/tokens.css"), css),
    ];

    let mut stale = false;
    for (path, content) in &outputs {
        if check {
            match fs::read_to_string(path) {
                Ok(existing) if existing == *content => println!("up to date: {}", rel(path)),
                Ok(_) => {
                    eprintln!("out of date: {}", rel(path));
                    stale = true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    eprintln!("missing: {}", rel(path));
                    stale = true;
                }
                Err(error) => return Err(error.into()),
            }
        } else {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, content)?;
            println!("wrote: {}", rel(path));
        }
    }

    if stale {
        std::process::exit(1);
    }
    Ok(())
}

fn rel(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap_or(path)
        .display()
        .to_string()
}

fn render_theme(tokens: &Tokens) -> Result<String> {
    let mut out = String::new();
    out.push_str("// GENERATED — run cargo xtask tokens\n\n");
    out.push_str("import \"./fonts/SpaceGrotesk-Variable.ttf\";\n");
    out.push_str("import \"./fonts/JetBrainsMono-Variable.ttf\";\n\n");
    out.push_str("export global Theme {\n");
    out.push_str("    in-out property <bool> dark: false;\n\n");

    for (name, pair) in &tokens.color {
        out.push_str(&format!(
            "    out property <color> {name}: dark ? {} : {};\n",
            pair.dark, pair.light
        ));
    }
    out.push('\n');

    for (name, value) in &tokens.radius {
        out.push_str(&format!(
            "    out property <length> radius-{name}: {}px;\n",
            fmt_num(*value)
        ));
    }
    out.push('\n');

    for value in &tokens.space {
        out.push_str(&format!(
            "    out property <length> {}: {}px;\n",
            space_name(*value),
            fmt_num(*value)
        ));
    }
    out.push('\n');

    for (name, value) in &tokens.opacity {
        out.push_str(&format!(
            "    out property <float> opacity-{name}: {};\n",
            fmt_num(*value)
        ));
    }
    out.push('\n');

    for (name, value) in &tokens.motion {
        out.push_str(&format!(
            "    out property <duration> motion-{name}: {value}ms;\n"
        ));
    }
    out.push('\n');

    for (name, value) in &tokens.typography {
        render_type_slint(&mut out, name, value)?;
    }

    out.push_str("}\n");
    Ok(out)
}

fn render_type_slint(out: &mut String, name: &str, value: &Value) -> Result<()> {
    match value {
        Value::String(text) => {
            let property = match name {
                "ui" => "font-ui".to_string(),
                "mono" => "font-mono".to_string(),
                _ => format!("font-{name}"),
            };
            out.push_str(&format!(
                "    out property <string> {property}: \"{text}\";\n"
            ));
        }
        Value::Number(number) => {
            let size = number
                .as_f64()
                .ok_or_else(|| err(format!("type {name}: not a number")))?;
            out.push_str(&format!(
                "    out property <length> type-{name}: {}px;\n",
                fmt_num(size)
            ));
        }
        _ => return Err(err(format!("type {name}: expected string or number"))),
    }
    Ok(())
}

fn render_css(tokens: &Tokens) -> Result<String> {
    let mut out = String::new();
    out.push_str("/* GENERATED — run cargo xtask tokens */\n\n");
    out.push_str(":root {\n");
    out.push_str("  color-scheme: light;\n");

    for (name, pair) in &tokens.color {
        out.push_str(&format!("  --color-{name}: {};\n", pair.light));
    }
    for (name, value) in &tokens.radius {
        out.push_str(&format!("  --radius-{name}: {}px;\n", fmt_num(*value)));
    }
    for value in &tokens.space {
        out.push_str(&format!(
            "  --{}: {}px;\n",
            space_name(*value),
            fmt_num(*value)
        ));
    }
    for (name, value) in &tokens.opacity {
        out.push_str(&format!("  --opacity-{name}: {};\n", fmt_num(*value)));
    }
    for (name, value) in &tokens.motion {
        out.push_str(&format!("  --motion-{name}: {value}ms;\n"));
    }
    for (name, value) in &tokens.typography {
        render_type_css(&mut out, name, value)?;
    }
    out.push_str("}\n\n");

    out.push_str("@media (prefers-color-scheme: dark) {\n");
    out.push_str("  :root:not([data-theme=\"light\"]) {\n");
    out.push_str("    color-scheme: dark;\n");
    for (name, pair) in &tokens.color {
        out.push_str(&format!("    --color-{name}: {};\n", pair.dark));
    }
    out.push_str("  }\n}\n\n");

    out.push_str(":root[data-theme=\"dark\"] {\n");
    out.push_str("  color-scheme: dark;\n");
    for (name, pair) in &tokens.color {
        out.push_str(&format!("  --color-{name}: {};\n", pair.dark));
    }
    out.push_str("}\n");

    Ok(out)
}

fn render_type_css(out: &mut String, name: &str, value: &Value) -> Result<()> {
    match value {
        Value::String(text) => {
            let stack = match name {
                "ui" => format!("\"{text}\", Inter, system-ui, sans-serif"),
                "mono" => format!("\"{text}\", ui-monospace, SFMono-Regular, monospace"),
                _ => format!("\"{text}\""),
            };
            out.push_str(&format!("  --font-{name}: {stack};\n"));
        }
        Value::Number(number) => {
            let size = number
                .as_f64()
                .ok_or_else(|| err(format!("type {name}: not a number")))?;
            out.push_str(&format!("  --type-{name}: {}px;\n", fmt_num(size)));
        }
        _ => return Err(err(format!("type {name}: expected string or number"))),
    }
    Ok(())
}

fn print_contrast() -> Result<()> {
    let tokens = load_tokens()?;
    let checks = [
        ("text / canvas", "text", "canvas", 4.5),
        ("text / surface", "text", "surface", 4.5),
        ("text-muted / canvas", "text-muted", "canvas", 4.5),
        ("text-muted / surface", "text-muted", "surface", 4.5),
        ("text / key-top", "text", "key-top", 4.5),
        ("text / key-bottom", "text", "key-bottom", 4.5),
        ("on-accent / accent", "on-accent", "accent", 4.5),
        ("on-accent / accent-top", "on-accent", "accent-top", 4.5),
        ("on-accent-muted / accent", "on-accent-muted", "accent", 4.5),
        (
            "on-accent-muted / accent-top",
            "on-accent-muted",
            "accent-top",
            4.5,
        ),
        ("destructive / surface", "destructive", "surface", 4.5),
        ("destructive / key-bottom", "destructive", "key-bottom", 4.5),
        (
            "display-text / display-bg",
            "display-text",
            "display-bg",
            4.5,
        ),
        (
            "display-heading / display-bg",
            "display-heading",
            "display-bg",
            4.5,
        ),
        ("accent / canvas", "accent", "canvas", 3.0),
        ("accent / surface", "accent", "surface", 3.0),
        ("status-ok / surface", "status-ok", "surface", 3.0),
        ("status-warn / surface", "status-warn", "surface", 3.0),
        ("off / surface", "off", "surface", 3.0),
    ];

    println!(
        "{:<8} {:<34} {:>9} {:>5} result",
        "theme", "pair", "ratio", "need"
    );
    let mut failed = 0usize;
    for (theme, dark) in [("Cloud", false), ("Night", true)] {
        for (label, foreground, background, need) in checks {
            let ratio = contrast_ratio(
                color(&tokens, foreground, dark)?,
                color(&tokens, background, dark)?,
            )?;
            let pass = ratio >= need;
            if !pass {
                failed += 1;
            }
            println!(
                "{theme:<8} {label:<34} {ratio:>8.2}:1 {need:>5.1} {}",
                if pass { "PASS" } else { "FAIL" }
            );
        }
    }
    println!();
    println!("{} checks, {failed} failed.", checks.len() * 2);
    if failed > 0 {
        return Err(err(format!(
            "{failed} contrast checks failed; adjust the palette before shipping"
        )));
    }
    Ok(())
}

fn color<'a>(tokens: &'a Tokens, name: &str, dark: bool) -> Result<&'a str> {
    let pair = tokens
        .color
        .get(name)
        .ok_or_else(|| err(format!("missing color {name}")))?;
    Ok(if dark { &pair.dark } else { &pair.light })
}

fn contrast_ratio(a: &str, b: &str) -> Result<f64> {
    let a = relative_luminance(a)?;
    let b = relative_luminance(b)?;
    let (high, low) = if a > b { (a, b) } else { (b, a) };
    Ok((high + 0.05) / (low + 0.05))
}

fn relative_luminance(hex: &str) -> Result<f64> {
    validate_hex("contrast", hex)?;
    let r = u8::from_str_radix(&hex[1..3], 16)? as f64 / 255.0;
    let g = u8::from_str_radix(&hex[3..5], 16)? as f64 / 255.0;
    let b = u8::from_str_radix(&hex[5..7], 16)? as f64 / 255.0;
    let linear = |channel: f64| {
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    Ok(0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b))
}

fn generate_docs() -> Result<()> {
    let root = repo_root();
    let content = root.join("apps/web/content");
    let integrations = content.join("integrations");

    let cli = clap_markdown::help_markdown::<simrack_cli::cli::Cli>();
    let cli = strip_first_title(&cli).replace('↴', "");
    let cli = cli.split("\n\n<hr/>").next().unwrap_or(&cli).trim_end();
    let cli = cli
        .lines()
        .map(|line| line.strip_prefix("###### ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let cli = format!(
        "# CLI reference\n\nGenerated from the clap command tree by `cargo xtask docs`.\n\n{cli}\n"
    );
    write_doc(&content.join("cli.mdx"), &cli)?;

    let mut shortcuts = String::from(
        "# Keyboard shortcuts\n\n\
         Global shortcuts are disabled while a text field has focus or the command palette is open.\n\n",
    );
    for shortcut in simrack_ui::shortcuts::SHORTCUTS {
        shortcuts.push_str(&format!("- `{}` — {}\n", shortcut.keys, shortcut.label));
    }
    write_doc(&content.join("shortcuts.mdx"), &shortcuts)?;

    let guides = [
        ("expo-rn.md", "react-native.mdx"),
        ("flutter.md", "flutter.mdx"),
        ("kmp.md", "kotlin-multiplatform.mdx"),
    ];
    for (source, target) in guides {
        let text = fs::read_to_string(root.join("docs/integrations").join(source))?;
        let body = strip_first_title(&text);
        write_doc(&integrations.join(target), &body)?;
    }

    Ok(())
}

/// Guides live in integration pages that supply their own H1.
fn strip_first_title(text: &str) -> String {
    let text = text.trim_start();
    let body = match text.split_once('\n') {
        Some((first, rest)) if first.starts_with("# ") => rest.trim_start(),
        _ => text,
    };
    format!("{}\n", body.trim_end())
}

fn write_doc(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let current = fs::read_to_string(path).unwrap_or_default();
    if current != content {
        fs::write(path, content)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn tokens() -> Tokens {
        load_tokens().unwrap()
    }

    #[test]
    fn every_light_color_has_a_dark_color() {
        let text = fs::read_to_string(tokens_path()).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        let colors = value.get("color").unwrap().as_object().unwrap();
        assert!(!colors.is_empty());
        for (name, pair) in colors {
            let pair = pair.as_object().unwrap();
            assert!(
                pair.get("light").and_then(Value::as_str).is_some(),
                "{name} is missing light"
            );
            assert!(
                pair.get("dark").and_then(Value::as_str).is_some(),
                "{name} is missing dark"
            );
        }
    }

    #[test]
    fn all_colors_are_rrggbb() {
        let tokens = tokens();
        for (name, pair) in &tokens.color {
            validate_hex(name, &pair.light).unwrap();
            validate_hex(name, &pair.dark).unwrap();
        }
    }

    #[test]
    fn every_space_value_has_a_name() {
        let tokens = tokens();
        let mut seen = BTreeSet::new();
        for value in &tokens.space {
            let name = space_name(*value);
            assert!(!name.is_empty());
            assert!(seen.insert(name), "duplicate space name for {value}");
        }
    }

    #[test]
    fn theme_contains_generated_tokens() {
        let theme = render_theme(&tokens()).unwrap();
        assert!(theme.contains("export global Theme"));
        assert!(theme.contains("property <color> canvas:"));
        assert!(theme.contains("space-28: 28px"));
        assert!(theme.contains("motion-pulse: 1200ms"));
        assert!(theme.contains("font-ui: \"Space Grotesk\""));
        assert!(theme.contains("import \"./fonts/SpaceGrotesk-Variable.ttf\""));
    }

    #[test]
    fn css_contains_both_dark_blocks() {
        let css = render_css(&tokens()).unwrap();
        assert!(css.contains(":root {"));
        assert!(css.contains("@media (prefers-color-scheme: dark)"));
        assert!(css.contains(":root[data-theme=\"dark\"]"));
        assert!(css.contains("--color-canvas: #E8F0F8;"));
        assert!(css.contains("--color-canvas: #20242C;"));
    }

    #[test]
    fn contrast_ratio_black_on_white_is_21() {
        let ratio = contrast_ratio("#000000", "#FFFFFF").unwrap();
        assert!((ratio - 21.0).abs() < 0.01, "ratio was {ratio}");
    }
}
