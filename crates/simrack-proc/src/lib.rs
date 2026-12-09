//! The only abstraction for spawning external commands: `ToolRunner`.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use simrack_core::SimError;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// A command built as an argument array. Never build a shell string.
#[derive(Debug, Clone)]
pub struct ToolCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    pub timeout: Duration,
    pub stdin: Option<Vec<u8>>,
}

impl ToolCommand {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            timeout: DEFAULT_TIMEOUT,
            stdin: None,
        }
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn stdin(mut self, input: impl Into<Vec<u8>>) -> Self {
        self.stdin = Some(input.into());
        self
    }
}

/// Captured output. `status` is the exit code, or -1 if the process was signalled.
#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl ToolOutput {
    pub fn success(&self) -> bool {
        self.status == 0
    }

    pub fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// The only way SimRack runs external commands.
#[async_trait]
pub trait ToolRunner: Send + Sync {
    async fn run(&self, command: ToolCommand) -> Result<ToolOutput, SimError>;

    /// Start a long-running command and stream stdout lines.
    async fn spawn_stream(&self, command: ToolCommand) -> Result<ToolStream, SimError>;

    /// Start a process that must outlive the runner (an emulator, for example).
    async fn spawn_detached(&self, command: ToolCommand) -> Result<u32, SimError>;

    /// Replace the current process with `command` for an interactive session.
    /// Only `RealRunner` implements this; fake runners reject it.
    fn exec(&self, _command: ToolCommand) -> Result<(), SimError> {
        Err(SimError::State(
            "this runner cannot replace the process with an interactive command".to_string(),
        ))
    }
}

/// A streaming child process with line output and a two-stage cancel.
pub struct ToolStream {
    lines: mpsc::Receiver<String>,
    child: Child,
    pid: u32,
    stderr: Arc<Mutex<String>>,
}

impl ToolStream {
    pub async fn next_line(&mut self) -> Option<String> {
        self.lines.recv().await
    }

    /// Stderr collected so far. Useful when a stream fails before producing lines.
    pub fn stderr_output(&self) -> String {
        self.stderr
            .lock()
            .map(|buffer| buffer.clone())
            .unwrap_or_default()
    }

    /// Wait for the process to finish and return its exit code.
    pub async fn wait(&mut self) -> Result<i32, SimError> {
        let status = self.child.wait().await?;
        Ok(status.code().unwrap_or(-1))
    }

    /// SIGINT first, then SIGKILL after 3 seconds.
    pub async fn cancel(&mut self) -> Result<(), SimError> {
        if self.child.try_wait()?.is_some() {
            return Ok(());
        }

        #[cfg(unix)]
        {
            // The stream owns the process group so cancel can stop any children
            // the tool spawns (sdkmanager is a launcher around Java).
            unsafe {
                libc::kill(-(self.pid as libc::pid_t), libc::SIGINT);
            }
        }
        #[cfg(not(unix))]
        {
            self.child.start_kill()?;
        }

        match tokio::time::timeout(Duration::from_secs(3), self.child.wait()).await {
            Ok(Ok(_)) => {
                #[cfg(unix)]
                unsafe {
                    // The shell can exit on SIGINT while its children survive.
                    // Kill the group again now that the leader is reaped.
                    libc::kill(-(self.pid as libc::pid_t), libc::SIGKILL);
                }
                Ok(())
            }
            Ok(Err(error)) => {
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(self.pid as libc::pid_t), libc::SIGKILL);
                }
                Err(error.into())
            }
            Err(_) => {
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(self.pid as libc::pid_t), libc::SIGKILL);
                }
                #[cfg(not(unix))]
                self.child.start_kill()?;
                let _ = self.child.wait().await;
                Ok(())
            }
        }
    }
}

/// Spawns real processes through tokio.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealRunner;

#[async_trait]
impl ToolRunner for RealRunner {
    async fn run(&self, tool: ToolCommand) -> Result<ToolOutput, SimError> {
        let mut command = build_command(&tool);
        let mut child = command
            .spawn()
            .map_err(|error| spawn_error(&tool.program, error))?;

        if let Some(input) = &tool.stdin {
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| io_error("stdin pipe missing"))?;
            stdin.write_all(input).await?;
            drop(stdin);
        }

        let stdout_task = spawn_reader(child.stdout.take());
        let stderr_task = spawn_reader(child.stderr.take());

        let status = match tokio::time::timeout(tool.timeout, child.wait()).await {
            Ok(Ok(status)) => status,
            Ok(Err(error)) => return Err(error.into()),
            Err(_) => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                return Err(SimError::Timeout);
            }
        };

        Ok(ToolOutput {
            status: status.code().unwrap_or(-1),
            stdout: join_reader(stdout_task).await,
            stderr: join_reader(stderr_task).await,
        })
    }

    async fn spawn_stream(&self, tool: ToolCommand) -> Result<ToolStream, SimError> {
        let mut command = build_command(&tool);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.as_std_mut().process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|error| spawn_error(&tool.program, error))?;

        if let Some(input) = &tool.stdin {
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| io_error("stdin pipe missing"))?;
            stdin.write_all(input).await?;
            drop(stdin);
        }

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io_error("stdout pipe missing"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| io_error("stderr pipe missing"))?;

        let (sender, receiver) = mpsc::channel(64);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut buffer = [0_u8; 4096];
            let mut pending = Vec::new();
            loop {
                let read = match reader.read(&mut buffer).await {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(_) => break,
                };
                for &byte in &buffer[..read] {
                    // `xcodebuild` and `sdkmanager` redraw progress with a
                    // carriage return. Treat both CR and LF as line ends so the
                    // UI sees each update instead of one buffered blob.
                    if byte == b'\n' || byte == b'\r' {
                        if !pending.is_empty() {
                            let line = String::from_utf8_lossy(&pending).into_owned();
                            pending.clear();
                            if sender.send(line).await.is_err() {
                                return;
                            }
                        }
                    } else {
                        pending.push(byte);
                    }
                }
            }
            if !pending.is_empty() {
                let line = String::from_utf8_lossy(&pending).into_owned();
                let _ = sender.send(line).await;
            }
        });

        let stderr_buffer = Arc::new(Mutex::new(String::new()));
        let stderr_target = Arc::clone(&stderr_buffer);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut text = String::new();
            let _ = reader.read_to_string(&mut text).await;
            if let Ok(mut buffer) = stderr_target.lock() {
                buffer.push_str(&text);
            }
        });

        let pid = child
            .id()
            .ok_or_else(|| io_error("child process id missing"))?;

        Ok(ToolStream {
            lines: receiver,
            child,
            pid,
            stderr: stderr_buffer,
        })
    }

    async fn spawn_detached(&self, tool: ToolCommand) -> Result<u32, SimError> {
        let mut command = Command::new(&tool.program);
        command.args(&tool.args);
        for (key, value) in &tool.env {
            command.env(key, value);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(false);

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.as_std_mut().process_group(0);
        }

        let child = command
            .spawn()
            .map_err(|error| spawn_error(&tool.program, error))?;
        let pid = child
            .id()
            .ok_or_else(|| io_error("child process id missing"))?;
        drop(child);
        Ok(pid)
    }

    fn exec(&self, tool: ToolCommand) -> Result<(), SimError> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;

            let mut command = std::process::Command::new(&tool.program);
            command.args(&tool.args);
            for (key, value) in &tool.env {
                command.env(key, value);
            }
            // `exec` only returns when it failed to replace the process.
            let error = command.exec();
            Err(SimError::Io(error))
        }
        #[cfg(not(unix))]
        {
            let _ = tool;
            Err(SimError::State(
                "interactive exec is only available on Unix".to_string(),
            ))
        }
    }
}

fn build_command(tool: &ToolCommand) -> Command {
    let mut command = Command::new(&tool.program);
    command.args(&tool.args);
    for (key, value) in &tool.env {
        command.env(key, value);
    }
    command
        .stdin(if tool.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

fn spawn_reader<R>(reader: Option<R>) -> Option<JoinHandle<Vec<u8>>>
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    reader.map(|mut reader| {
        tokio::spawn(async move {
            let mut buffer = Vec::new();
            let _ = reader.read_to_end(&mut buffer).await;
            buffer
        })
    })
}

async fn join_reader(task: Option<JoinHandle<Vec<u8>>>) -> Vec<u8> {
    match task {
        Some(task) => task.await.unwrap_or_default(),
        None => Vec::new(),
    }
}

fn spawn_error(program: &Path, error: io::Error) -> SimError {
    if error.kind() == io::ErrorKind::NotFound {
        SimError::NotFound(program.display().to_string())
    } else {
        SimError::Io(error)
    }
}

fn io_error(message: impl Into<String>) -> SimError {
    SimError::Io(io::Error::other(message.into()))
}

pub type Call = (PathBuf, Vec<OsString>);

/// A scripted response for `FakeRunner`.
#[derive(Debug, Clone)]
pub struct FakeResponse {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl FakeResponse {
    pub fn ok(stdout: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 0,
            stdout: stdout.into(),
            stderr: Vec::new(),
        }
    }

    pub fn failed(code: i32, stderr: impl Into<String>) -> Self {
        Self {
            status: code,
            stdout: Vec::new(),
            stderr: stderr.into().into_bytes(),
        }
    }
}

/// Matches exact `(program, args)` calls and records them.
#[derive(Clone, Debug)]
pub struct FakeRunner {
    responses: Arc<Mutex<BTreeMap<Call, FakeResponse>>>,
    sequences: Arc<Mutex<BTreeMap<Call, VecDeque<FakeResponse>>>>,
    prefixes: Arc<Mutex<Vec<(Call, FakeResponse)>>>,
    calls: Arc<Mutex<Vec<Call>>>,
    commands: Arc<Mutex<Vec<ToolCommand>>>,
    detached_pid: u32,
}

impl Default for FakeRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeRunner {
    pub fn new() -> Self {
        Self {
            responses: Arc::new(Mutex::new(BTreeMap::new())),
            sequences: Arc::new(Mutex::new(BTreeMap::new())),
            prefixes: Arc::new(Mutex::new(Vec::new())),
            calls: Arc::new(Mutex::new(Vec::new())),
            commands: Arc::new(Mutex::new(Vec::new())),
            detached_pid: 4242,
        }
    }

    pub fn script(&self, command: ToolCommand, response: FakeResponse) -> &Self {
        if let Ok(mut responses) = self.responses.lock() {
            responses.insert(call_key(&command), response);
        }
        self
    }

    /// Script a response for commands that start with `prefix` (program and
    /// leading arguments). Useful for commands with a dynamic temp-file path.
    pub fn script_prefix(&self, prefix: ToolCommand, response: FakeResponse) -> &Self {
        if let Ok(mut prefixes) = self.prefixes.lock() {
            prefixes.push((call_key(&prefix), response));
        }
        self
    }

    /// Script a sequence of responses for one command. The last response is
    /// returned for every later call, which models polling until a state flips.
    pub fn script_sequence<I>(&self, command: ToolCommand, responses: I) -> &Self
    where
        I: IntoIterator<Item = FakeResponse>,
    {
        if let Ok(mut sequences) = self.sequences.lock() {
            sequences.insert(call_key(&command), responses.into_iter().collect());
        }
        self
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls
            .lock()
            .map(|calls| calls.clone())
            .unwrap_or_default()
    }

    /// Full commands, including stdin, for assertions the call tuple cannot make.
    pub fn commands(&self) -> Vec<ToolCommand> {
        self.commands
            .lock()
            .map(|commands| commands.clone())
            .unwrap_or_default()
    }

    fn record(&self, key: &Call, command: &ToolCommand) {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push(key.clone());
        }
        if let Ok(mut commands) = self.commands.lock() {
            commands.push(command.clone());
        }
    }

    fn next_response(&self, key: &Call) -> Result<FakeResponse, SimError> {
        {
            let mut sequences = self
                .sequences
                .lock()
                .map_err(|_| io_error("FakeRunner lock poisoned"))?;
            if let Some(queue) = sequences.get_mut(key) {
                let response = match queue.len() {
                    0 => None,
                    1 => queue.front().cloned(),
                    _ => queue.pop_front(),
                };
                if let Some(response) = response {
                    return Ok(response);
                }
            }
        }

        let responses = self
            .responses
            .lock()
            .map_err(|_| io_error("FakeRunner lock poisoned"))?;
        if let Some(response) = responses.get(key) {
            return Ok(response.clone());
        }
        drop(responses);

        let prefixes = self
            .prefixes
            .lock()
            .map_err(|_| io_error("FakeRunner lock poisoned"))?;
        prefixes
            .iter()
            .find(|(prefix, _)| prefix.0 == key.0 && key.1.starts_with(prefix.1.as_slice()))
            .map(|(_, response)| response.clone())
            .ok_or_else(|| SimError::NotFound(key.0.display().to_string()))
    }
}

#[async_trait]
impl ToolRunner for FakeRunner {
    async fn run(&self, command: ToolCommand) -> Result<ToolOutput, SimError> {
        let key = call_key(&command);
        self.record(&key, &command);

        let response = self.next_response(&key)?;

        Ok(ToolOutput {
            status: response.status,
            stdout: response.stdout,
            stderr: response.stderr,
        })
    }

    async fn spawn_stream(&self, command: ToolCommand) -> Result<ToolStream, SimError> {
        self.record(&call_key(&command), &command);
        Err(io_error(
            "FakeRunner does not implement streaming; use RealRunner for stream tests",
        ))
    }

    async fn spawn_detached(&self, command: ToolCommand) -> Result<u32, SimError> {
        self.record(&call_key(&command), &command);
        Ok(self.detached_pid)
    }
}

fn call_key(command: &ToolCommand) -> Call {
    (command.program.clone(), command.args.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[tokio::test]
    async fn timeout_kills_sleep() {
        let started = Instant::now();
        let error = RealRunner
            .run(
                ToolCommand::new("sleep")
                    .arg("5")
                    .timeout(Duration::from_millis(150)),
            )
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::Timeout));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn cancel_stops_a_stream() {
        let mut stream = RealRunner
            .spawn_stream(ToolCommand::new("yes"))
            .await
            .unwrap();
        let line = stream.next_line().await;
        assert_eq!(line.as_deref(), Some("y"));

        let started = Instant::now();
        stream.cancel().await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn cancel_kills_children_in_the_process_group() {
        let mut stream = RealRunner
            .spawn_stream(ToolCommand::new("sh").args(["-c", "sleep 60 & echo $!; wait"]))
            .await
            .unwrap();
        let child_pid: i32 = stream
            .next_line()
            .await
            .expect("child pid")
            .trim()
            .parse()
            .expect("numeric pid");

        stream.cancel().await.unwrap();

        // Signal 0 only checks whether the process still exists, and a killed
        // child can remain a zombie until it is reaped. Poll and treat a
        // zombie as dead.
        let mut alive = true;
        let child_pid_string = child_pid.to_string();
        for _ in 0..60 {
            alive = unsafe { libc::kill(child_pid, 0) } == 0;
            if !alive {
                break;
            }
            let stat = RealRunner
                .run(ToolCommand::new("ps").args(["-o", "stat=", "-p", child_pid_string.as_str()]))
                .await
                .ok()
                .map(|output| output.stdout_lossy())
                .unwrap_or_default();
            if stat.trim_start().starts_with('Z') {
                alive = false;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            !alive,
            "child {child_pid} should die with the process group"
        );
    }

    #[tokio::test]
    async fn stream_preserves_line_order() {
        let mut stream = RealRunner
            .spawn_stream(ToolCommand::new("printf").args(["%s\n", "a", "b", "c"]))
            .await
            .unwrap();

        let mut lines = Vec::new();
        while let Some(line) = stream.next_line().await {
            lines.push(line);
            if lines.len() == 3 {
                break;
            }
        }

        assert_eq!(lines, ["a", "b", "c"]);
        let _ = stream.cancel().await;
    }

    #[tokio::test]
    async fn stream_splits_carriage_return_progress() {
        let mut stream = RealRunner
            .spawn_stream(ToolCommand::new("printf").arg("a\rb\r\nc\n"))
            .await
            .unwrap();

        let mut lines = Vec::new();
        while let Some(line) = stream.next_line().await {
            lines.push(line);
            if lines.len() == 3 {
                break;
            }
        }

        assert_eq!(lines, ["a", "b", "c"]);
        let _ = stream.cancel().await;
    }

    #[tokio::test]
    async fn missing_program_is_not_found() {
        let error = RealRunner
            .run(ToolCommand::new("simrack-definitely-not-a-real-program"))
            .await
            .unwrap_err();
        assert!(matches!(error, SimError::NotFound(_)));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn detached_child_survives_dropping_the_runner() {
        let pid = {
            let runner = RealRunner;
            runner
                .spawn_detached(ToolCommand::new("sleep").arg("2"))
                .await
                .unwrap()
        };

        tokio::time::sleep(Duration::from_millis(100)).await;
        let alive = unsafe { libc::kill(pid as libc::pid_t, 0) };
        assert_eq!(alive, 0, "detached child should still exist");

        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGTERM);
        }
    }

    #[tokio::test]
    async fn fake_runner_rejects_unscripted_calls_and_records_args() {
        let fake = FakeRunner::new();
        let error = fake
            .run(ToolCommand::new("echo").arg("hello"))
            .await
            .unwrap_err();

        assert!(matches!(error, SimError::NotFound(_)));
        assert_eq!(
            fake.calls(),
            vec![(PathBuf::from("echo"), vec![OsString::from("hello")])]
        );
    }

    #[tokio::test]
    async fn fake_runner_returns_scripted_output() {
        let fake = FakeRunner::new();
        let command = ToolCommand::new("echo").arg("hello");
        fake.script(command.clone(), FakeResponse::ok("hello\n"));

        let output = fake.run(command).await.unwrap();
        assert!(output.success());
        assert_eq!(output.stdout_lossy(), "hello\n");
        assert_eq!(fake.calls().len(), 1);
    }

    #[tokio::test]
    async fn fake_runner_sequence_advances_then_sticks() {
        let fake = FakeRunner::new();
        let command = ToolCommand::new("adb").arg("devices");
        fake.script_sequence(
            command.clone(),
            [FakeResponse::ok("one"), FakeResponse::ok("two")],
        );

        assert_eq!(
            fake.run(command.clone()).await.unwrap().stdout_lossy(),
            "one"
        );
        assert_eq!(
            fake.run(command.clone()).await.unwrap().stdout_lossy(),
            "two"
        );
        assert_eq!(
            fake.run(command).await.unwrap().stdout_lossy(),
            "two",
            "the last response is sticky for polling"
        );
        assert_eq!(fake.calls().len(), 3);
    }

    #[tokio::test]
    async fn arguments_are_passed_literally() {
        let output = RealRunner
            .run(ToolCommand::new("echo").args(["a;b", "$(whoami)", "two words"]))
            .await
            .unwrap();

        assert_eq!(output.stdout_lossy().trim_end(), "a;b $(whoami) two words");
    }
}
