//! Interactive shell commands and terminal launching.

use std::fmt;

/// A program plus argument array, ready to quote for a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl ShellCommand {
    pub fn new<I, S>(program: impl Into<String>, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    pub fn command_line(&self) -> String {
        command_line(&self.program, &self.args)
    }
}

/// Quote one argument for a POSIX shell. Unsafe characters are quoted rather
/// than rejected, so SDK paths with spaces and hostile device names survive.
pub fn quote_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_string();
    }
    let safe = arg
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.:/@%+,".contains(&byte));
    if safe {
        return arg.to_string();
    }

    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('\'');
    for ch in arg.chars() {
        if ch == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

pub fn command_line(program: &str, args: &[String]) -> String {
    let mut line = quote_arg(program);
    for arg in args {
        line.push(' ');
        line.push_str(&quote_arg(arg));
    }
    line
}

/// The terminal SimRack opens. `None` and unknown values mean Terminal.app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Terminal {
    #[default]
    Terminal,
    Iterm,
}

impl Terminal {
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("iterm") | Some("iTerm") => Self::Iterm,
            _ => Self::Terminal,
        }
    }

    pub fn app_name(self) -> &'static str {
        match self {
            Self::Terminal => "Terminal",
            Self::Iterm => "iTerm",
        }
    }

    /// AppleScript run handler. The command arrives in `argv` so it is never
    /// interpolated into the script text.
    pub fn script(self) -> &'static str {
        match self {
            Self::Terminal => {
                r#"on run argv
  tell application "Terminal"
    activate
    do script (item 1 of argv)
  end tell
end run"#
            }
            Self::Iterm => {
                r#"on run argv
  tell application "iTerm"
    activate
    create window with default profile command (item 1 of argv)
  end tell
end run"#
            }
        }
    }
}

impl fmt::Display for Terminal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.app_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(program: &str, args: &[&str]) -> String {
        command_line(
            program,
            &args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn shell_command_quoting_table() {
        assert_eq!(
            line("adb", &["-s", "emulator-5554", "shell"]),
            "adb -s emulator-5554 shell"
        );
        assert_eq!(
            line(
                "/Users/me/Android SDK/adb",
                &["-s", "emulator-5554", "shell"]
            ),
            "'/Users/me/Android SDK/adb' -s emulator-5554 shell"
        );
        assert_eq!(
            line("adb", &["-s", "it's a device; rm -rf ~", "shell"]),
            "adb -s 'it'\\''s a device; rm -rf ~' shell"
        );
        assert_eq!(
            line("adb", &["-s", "`touch /tmp/pwned`", "shell"]),
            "adb -s '`touch /tmp/pwned`' shell"
        );
        assert_eq!(line("adb", &["-s", "café", "shell"]), "adb -s 'café' shell");
        assert_eq!(line("adb", &["-s", "", "shell"]), "adb -s '' shell");
        assert_eq!(
            line("adb", &["-s", "line\nbreak", "shell"]),
            "adb -s 'line\nbreak' shell"
        );
    }

    #[test]
    fn paths_with_spaces_survive_quoting() {
        let command = ShellCommand::new(
            "/Users/you/Library/Android SDK/platform-tools/adb",
            ["-s", "emulator-5554", "shell"],
        );
        assert_eq!(
            command.command_line(),
            "'/Users/you/Library/Android SDK/platform-tools/adb' -s emulator-5554 shell"
        );
    }

    #[test]
    fn terminal_scripts_pass_the_command_as_argv() {
        let terminal = Terminal::parse(Some("terminal"));
        assert_eq!(terminal.app_name(), "Terminal");
        assert!(terminal.script().contains("do script (item 1 of argv)"));
        assert!(!terminal.script().contains("{}"));

        let iterm = Terminal::parse(Some("iterm"));
        assert_eq!(iterm.app_name(), "iTerm");
        assert!(iterm
            .script()
            .contains("create window with default profile command (item 1 of argv)"));

        assert_eq!(Terminal::parse(None), Terminal::Terminal);
        assert_eq!(Terminal::parse(Some("wezterm")), Terminal::Terminal);
    }
}
