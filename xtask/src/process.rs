use crate::Result;
use std::env;
use std::ffi::{OsStr, OsString};
#[cfg(any(windows, unix))]
use std::fs::OpenOptions;
#[cfg(any(test, windows, unix))]
use std::io::Read;
#[cfg(any(windows, unix))]
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
#[cfg(any(test, windows, unix))]
use std::sync::mpsc;
#[cfg(any(test, windows, unix))]
use std::thread::{self, JoinHandle};
use std::time::Duration;
#[cfg(any(test, windows, unix))]
use std::time::Instant;

#[cfg(unix)]
mod unix;

#[cfg(any(test, windows, unix))]
const MAX_CAPTURE_BYTES: usize = 64 * 1024;
#[cfg(any(test, windows, unix))]
const POLL_INTERVAL: Duration = Duration::from_millis(10);
#[cfg(any(test, windows, unix))]
const READER_DRAIN_TIMEOUT: Duration = Duration::from_millis(500);
#[cfg(any(test, windows, unix))]
const PROCESS_TEARDOWN_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(any(windows, unix))]
const DEVELOPMENT_COMMAND_TIMEOUT: Duration = Duration::from_secs(30 * 60);

const RUNTIME_CHILD_ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "HOME",
];

fn redacted_args_for_log<T: AsRef<str>>(args: &[T]) -> String {
    let mut rendered = Vec::with_capacity(args.len());
    let tauri_signer = args.windows(2).any(|pair| {
        pair[0].as_ref() == "signer" && matches!(pair[1].as_ref(), "generate" | "sign")
    });
    let mut redact_next = false;
    for argument in args {
        let argument = argument.as_ref();
        if redact_next {
            rendered.push("[REDACTED]".to_owned());
            redact_next = false;
        } else if argument == "--password" || (tauri_signer && argument == "-p") {
            rendered.push(argument.to_owned());
            redact_next = true;
        } else if argument.starts_with("--password=") {
            rendered.push("--password=[REDACTED]".to_owned());
        } else {
            rendered.push(argument.to_owned());
        }
    }
    rendered.join(" ")
}

#[cfg(any(test, windows, unix))]
fn diagnostic_secrets(explicit_env: &[(String, String)], args: &[String]) -> Vec<String> {
    let mut secrets = env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.to_str()?;
            is_sensitive_name(name)
                .then(|| value.into_string().ok())
                .flatten()
        })
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    secrets.extend(
        explicit_env
            .iter()
            .filter(|(name, _)| is_sensitive_name(name))
            .map(|(_, value)| value)
            .filter(|value| !value.is_empty())
            .cloned(),
    );

    let tauri_signer = args
        .windows(2)
        .any(|pair| pair[0] == "signer" && matches!(pair[1].as_str(), "generate" | "sign"));
    let mut redact_next = false;
    for argument in args {
        if redact_next {
            if !argument.is_empty() {
                secrets.push(argument.clone());
            }
            redact_next = false;
        } else if argument == "--password" || (tauri_signer && argument == "-p") {
            redact_next = true;
        } else if let Some(value) = argument.strip_prefix("--password=")
            && !value.is_empty()
        {
            secrets.push(value.to_owned());
        }
    }

    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    secrets.dedup();
    secrets
}

#[cfg(any(test, windows, unix))]
fn is_sensitive_name(name: &str) -> bool {
    let uppercase = name.to_ascii_uppercase();
    ["TOKEN", "SECRET", "PASSWORD", "PRIVATE_KEY"]
        .iter()
        .any(|marker| uppercase.contains(marker))
}

#[cfg(any(test, windows, unix))]
fn redact_diagnostics(diagnostics: &str, secrets: &[String]) -> String {
    secrets.iter().fold(diagnostics.to_owned(), |text, secret| {
        text.replace(secret, "[REDACTED]")
    })
}

fn runtime_environment_from(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    explicit: &[(String, String)],
) -> Result<Vec<(String, String)>> {
    let mut environment = Vec::<(String, String)>::new();
    for (name, value) in inherited {
        let Some(name) = name.to_str() else {
            continue;
        };
        if !RUNTIME_CHILD_ENV_ALLOWLIST
            .iter()
            .any(|allowed| name.eq_ignore_ascii_case(allowed))
        {
            continue;
        }
        let value = value.into_string().map_err(|_| {
            format!("allowlisted runtime environment variable {name} is not Unicode")
        })?;
        set_environment_value(&mut environment, name.to_owned(), value);
    }
    for (name, value) in explicit {
        set_environment_value(&mut environment, name.clone(), value.clone());
    }
    Ok(environment)
}

fn set_environment_value(environment: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some((_, existing_value)) = environment
        .iter_mut()
        .find(|(existing_name, _)| existing_name.eq_ignore_ascii_case(&name))
    {
        *existing_value = value;
    } else {
        environment.push((name, value));
    }
}

pub fn capture(program: &str, args: &[&str], cwd: &Path, env: &[(&str, &str)]) -> Result<Output> {
    eprintln!("[xtask] {} {}", program, redacted_args_for_log(args));
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
        .output()
        .map_err(|error| format!("failed to execute {program}: {error}").into())
}

pub fn capture_text(
    program: &str,
    args: &[&str],
    cwd: &Path,
    env: &[(&str, &str)],
) -> Result<String> {
    let output = capture(program, args, cwd, env)?;
    if !output.status.success() {
        return Err(format!(
            "{program} failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[derive(Clone, Copy)]
enum DevelopmentCompletion {
    Strict,
    SynchronousCargo,
}

#[cfg(any(windows, unix))]
struct StreamingLimits {
    timeout: Duration,
    completion: DevelopmentCompletion,
}

pub fn run_development_cargo(args: &[&str], cwd: &Path, env: &[(&str, &str)]) -> Result<()> {
    run_development(
        "cargo",
        args,
        cwd,
        env,
        DevelopmentCompletion::SynchronousCargo,
    )
}

pub fn run_development_streaming(
    program: &str,
    args: &[&str],
    cwd: &Path,
    env: &[(&str, &str)],
) -> Result<()> {
    run_development(program, args, cwd, env, DevelopmentCompletion::Strict)
}

fn run_development(
    program: &str,
    args: &[&str],
    cwd: &Path,
    env: &[(&str, &str)],
    completion: DevelopmentCompletion,
) -> Result<()> {
    let owned_args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
    let owned_env = env
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect::<Vec<_>>();
    run_development_owned(
        OsStr::new(program),
        &owned_args,
        cwd,
        &owned_env,
        completion,
    )
}

pub fn run_development_streaming_owned(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
) -> Result<()> {
    run_development_owned(program, args, cwd, env, DevelopmentCompletion::Strict)
}

fn run_development_owned(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    completion: DevelopmentCompletion,
) -> Result<()> {
    #[cfg(any(windows, unix))]
    {
        run_development_streaming_with_output(
            program,
            args,
            cwd,
            env,
            StreamingLimits {
                timeout: DEVELOPMENT_COMMAND_TIMEOUT,
                completion,
            },
            std::io::stdout(),
            std::io::stderr(),
        )
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = (program, args, cwd, env, completion);
        Err("owned streaming development commands are unavailable on this platform".into())
    }
}

#[cfg(any(windows, unix))]
fn run_development_streaming_with_output<WOut, WErr>(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    limits: StreamingLimits,
    stdout: WOut,
    stderr: WErr,
) -> Result<()>
where
    WOut: Write + Send + 'static,
    WErr: Write + Send + 'static,
{
    let started = Instant::now();
    eprintln!(
        "[xtask-command] START program={program:?} argv={args:?} cwd={:?}",
        cwd
    );
    let result = run_streaming_owned_timeout(program, args, cwd, env, limits, stdout, stderr);
    let duration_ms = started.elapsed().as_millis();
    match result {
        Ok(status) if status.success() => {
            eprintln!(
                "[xtask-command] END status=passed program={program:?} argv={args:?} cwd={cwd:?} exit_code={:?} duration_ms={duration_ms}",
                status.code(),
            );
            Ok(())
        }
        Ok(status) => {
            eprintln!(
                "[xtask-command] END status=failed program={program:?} argv={args:?} cwd={cwd:?} exit_code={:?} exit_status={status:?} duration_ms={duration_ms}",
                status.code(),
            );
            Err(format!(
                "{} exited with {status} (exit code: {:?})",
                program.to_string_lossy(),
                status.code()
            )
            .into())
        }
        Err(error) => {
            eprintln!(
                "[xtask-command] END status=failed program={program:?} argv={args:?} cwd={cwd:?} exit_code=unavailable error={error} duration_ms={duration_ms}"
            );
            Err(error)
        }
    }
}

#[cfg(any(windows, unix))]
fn run_streaming_owned_timeout<WOut, WErr>(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    limits: StreamingLimits,
    stdout: WOut,
    stderr: WErr,
) -> Result<std::process::ExitStatus>
where
    WOut: Write + Send + 'static,
    WErr: Write + Send + 'static,
{
    #[cfg(windows)]
    {
        run_streaming_windows(program, args, cwd, env, limits, stdout, stderr)
    }
    #[cfg(unix)]
    {
        let StreamingLimits {
            timeout,
            completion: _completion,
        } = limits;
        unix::run_streaming(program, args, cwd, env, timeout, stdout, stderr)
    }
}

#[cfg(any(windows, unix))]
struct StreamingReader {
    finished: mpsc::Receiver<std::io::Result<()>>,
    handle: JoinHandle<()>,
}

#[cfg(any(windows, unix))]
fn spawn_streaming_reader<R, W>(mut reader: R, mut writer: W) -> StreamingReader
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
{
    let (finished_sender, finished) = mpsc::channel();
    let handle = thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        let mut write_error = None;
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    if write_error.is_none() {
                        if let Err(error) = writer.write_all(&buffer[..count]) {
                            write_error = Some(error);
                        } else if let Err(error) = writer.flush() {
                            write_error = Some(error);
                        }
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    write_error = Some(error);
                    break;
                }
            }
        }
        let result = write_error.map_or(Ok(()), Err);
        let _ = finished_sender.send(result);
    });
    StreamingReader { finished, handle }
}

#[cfg(any(windows, unix))]
fn finish_streaming_reader(
    reader: &mut Option<StreamingReader>,
    timeout: Duration,
    stream: &str,
) -> Result<Option<()>> {
    let Some(active) = reader.as_ref() else {
        return Ok(Some(()));
    };
    match active.finished.recv_timeout(timeout) {
        Ok(result) => {
            let active = reader.take().expect("stream reader exists above");
            if active.handle.join().is_err() {
                return Err(format!("child {stream} streaming thread panicked").into());
            }
            result.map(Some).map_err(|error| {
                format!("failed to write child {stream} to the parent stream: {error}").into()
            })
        }
        Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let active = reader.take().expect("stream reader exists above");
            let panicked = active.handle.join().is_err();
            Err(if panicked {
                format!("child {stream} streaming thread panicked").into()
            } else {
                format!("child {stream} streaming thread ended without reporting completion").into()
            })
        }
    }
}

#[cfg(any(windows, unix))]
fn finish_streaming_pipes(
    stdout: &mut Option<StreamingReader>,
    stderr: &mut Option<StreamingReader>,
    mut terminate: impl FnMut() -> Result<()>,
) -> Result<()> {
    let mut stdout_result = finish_streaming_reader(stdout, READER_DRAIN_TIMEOUT, "stdout");
    let mut stderr_result = finish_streaming_reader(stderr, READER_DRAIN_TIMEOUT, "stderr");
    let stdout_pending = matches!(&stdout_result, Ok(None));
    let stderr_pending = matches!(&stderr_result, Ok(None));
    let mut termination_error = None;
    if stdout_pending || stderr_pending {
        termination_error = terminate().err().map(|error| error.to_string());
        if stdout_pending {
            stdout_result = finish_streaming_reader(stdout, PROCESS_TEARDOWN_TIMEOUT, "stdout");
        }
        if stderr_pending {
            stderr_result = finish_streaming_reader(stderr, PROCESS_TEARDOWN_TIMEOUT, "stderr");
        }
    }

    let mut failures = Vec::new();
    for (name, result) in [("stdout", stdout_result), ("stderr", stderr_result)] {
        match result {
            Ok(Some(())) => (),
            Ok(None) => failures.push(format!("child {name} pipe remained open after teardown")),
            Err(error) => failures.push(error.to_string()),
        }
    }
    if let Some(error) = termination_error {
        failures.push(format!("owned process teardown failed: {error}"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; ").into())
    }
}

#[cfg(any(test, windows, unix))]
struct BoundedReader {
    finished: mpsc::Receiver<Vec<u8>>,
    handle: JoinHandle<()>,
}

#[cfg(any(test, windows, unix))]
fn spawn_bounded_reader<R>(mut reader: R) -> BoundedReader
where
    R: Read + Send + 'static,
{
    let (finished_sender, finished) = mpsc::channel();
    let handle = thread::spawn(move || {
        let mut captured = Vec::with_capacity(MAX_CAPTURE_BYTES.min(8192));
        let mut buffer = [0u8; 8192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let remaining = MAX_CAPTURE_BYTES.saturating_sub(captured.len());
                    if remaining > 0 {
                        captured.extend_from_slice(&buffer[..count.min(remaining)]);
                    }
                }
            }
        }
        let _ = finished_sender.send(captured);
    });
    BoundedReader { finished, handle }
}

#[cfg(any(test, windows, unix))]
fn collect_bounded_reader(
    reader: &mut Option<BoundedReader>,
    timeout: Duration,
    stream: &str,
) -> Result<Option<Vec<u8>>> {
    let Some(active) = reader.as_ref() else {
        return Ok(None);
    };
    match active.finished.recv_timeout(timeout) {
        Ok(bytes) => {
            let active = reader.take().expect("reader was observed above");
            if active.handle.join().is_err() {
                return Err(format!("{stream} reader thread panicked").into());
            }
            Ok(Some(bytes))
        }
        Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(format!("{stream} pipe reader ended without a result").into())
        }
    }
}

#[cfg(windows)]
pub(crate) struct OwnedChild {
    child: std::process::Child,
    tree: sky_windows_security::ProcessTree,
}

#[cfg(windows)]
impl OwnedChild {
    pub(crate) fn try_wait(&mut self) -> Result<Option<std::process::ExitStatus>> {
        self.child
            .try_wait()
            .map_err(|error| format!("failed to inspect child process: {error}").into())
    }

    pub(crate) fn wait_timeout(&mut self, timeout: Duration) -> Result<std::process::ExitStatus> {
        let started = Instant::now();
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            if started.elapsed() >= timeout {
                let teardown = self.terminate();
                return Err(format!(
                    "process {} timed out after {}ms{}",
                    self.child.id(),
                    timeout.as_millis(),
                    teardown
                        .err()
                        .map(|error| format!("; teardown error: {error}"))
                        .unwrap_or_default()
                )
                .into());
            }
            thread::sleep(POLL_INTERVAL.min(timeout.saturating_sub(started.elapsed())));
        }
    }

    pub(crate) fn terminate(&mut self) -> Result<()> {
        let tree_result = self.tree.terminate();
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        let deadline = Instant::now() + PROCESS_TEARDOWN_TIMEOUT;
        while Instant::now() < deadline {
            if self.child.try_wait().ok().flatten().is_some() {
                return tree_result.map_err(|error| {
                    format!("Windows process-tree termination request failed: {error}").into()
                });
            }
            thread::sleep(POLL_INTERVAL);
        }
        Err("Windows child process did not exit within the teardown deadline".into())
    }

    pub(crate) fn active_processes(&self) -> Result<u32> {
        self.tree.active_processes().map_err(|error| {
            format!("failed to inspect owned Windows process tree: {error}").into()
        })
    }

    pub(crate) fn wait_tree_timeout(&mut self, timeout: Duration) -> Result<()> {
        let started = Instant::now();
        loop {
            let active = self.active_processes()?;
            if active == 0 {
                return Ok(());
            }
            if started.elapsed() >= timeout {
                let root_status = self
                    .try_wait()?
                    .map_or_else(|| "still running".to_owned(), |status| status.to_string());
                let teardown = self.terminate();
                let teardown_deadline = Instant::now() + PROCESS_TEARDOWN_TIMEOUT;
                let mut remaining = Some(active);
                while Instant::now() < teardown_deadline {
                    match self.active_processes() {
                        Ok(count) => {
                            remaining = Some(count);
                            if count == 0 {
                                break;
                            }
                        }
                        Err(_) => {
                            remaining = None;
                            break;
                        }
                    }
                    thread::sleep(POLL_INTERVAL);
                }
                let remaining =
                    remaining.map_or_else(|| "unavailable".to_owned(), |count| count.to_string());
                return Err(format!(
                    "owned Windows process tree for process {} timed out after {}ms and retained {active} active process(es) (root exit: {root_status}); teardown: {}; active after teardown: {remaining}",
                    self.child.id(),
                    timeout.as_millis(),
                    teardown.map_or_else(|error| format!("failed: {error}"), |_| "requested".to_owned())
                )
                .into());
            }
            thread::sleep(POLL_INTERVAL.min(timeout.saturating_sub(started.elapsed())));
        }
    }
}

#[cfg(windows)]
struct ChildEnvironment<'a> {
    values: &'a [(String, String)],
    remove: &'a [String],
    clear_inherited: bool,
}

#[cfg(windows)]
fn spawn_owned(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    environment: ChildEnvironment<'_>,
    stdout: Stdio,
    stderr: Stdio,
) -> Result<OwnedChild> {
    let mut command = Command::new(program);
    if environment.clear_inherited {
        command.env_clear();
    }
    for name in environment.remove {
        command.env_remove(name);
    }
    command
        .args(args)
        .current_dir(cwd)
        .envs(environment.values.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr);
    let (child, tree) = match sky_windows_security::ProcessTree::spawn(&mut command) {
        Ok(owned) => owned,
        Err(error) => {
            let message = error.to_string();
            if let Some(source) = message.strip_prefix("suspended process creation failed: ") {
                return Err(
                    format!("failed to execute {}: {source}", program.to_string_lossy()).into(),
                );
            }
            return Err(format!("could not own spawned Windows process tree: {message}").into());
        }
    };
    Ok(OwnedChild { child, tree })
}

#[cfg(windows)]
fn run_streaming_windows<WOut, WErr>(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    limits: StreamingLimits,
    stdout: WOut,
    stderr: WErr,
) -> Result<std::process::ExitStatus>
where
    WOut: Write + Send + 'static,
    WErr: Write + Send + 'static,
{
    let mut child = spawn_owned(
        program,
        args,
        cwd,
        ChildEnvironment {
            values: env,
            remove: &[],
            clear_inherited: false,
        },
        Stdio::piped(),
        Stdio::piped(),
    )?;
    let Some(stdout_pipe) = child.child.stdout.take() else {
        let _ = terminate_and_wait_windows_tree(&mut child);
        return Err("streaming Windows child has no stdout pipe".into());
    };
    let Some(stderr_pipe) = child.child.stderr.take() else {
        let _ = terminate_and_wait_windows_tree(&mut child);
        return Err("streaming Windows child has no stderr pipe".into());
    };
    let mut stdout_reader = Some(spawn_streaming_reader(stdout_pipe, stdout));
    let mut stderr_reader = Some(spawn_streaming_reader(stderr_pipe, stderr));

    let StreamingLimits {
        timeout,
        completion,
    } = limits;
    let started = Instant::now();
    let wait_result = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let root_duration = started.elapsed();
                let remaining = timeout.saturating_sub(root_duration);
                if matches!(completion, DevelopmentCompletion::SynchronousCargo) {
                    complete_windows_cargo(
                        &mut child,
                        status,
                        root_duration,
                        remaining,
                        &mut stdout_reader,
                        &mut stderr_reader,
                    )?;
                    return Ok(status);
                }
                break child.wait_tree_timeout(remaining).map(|()| status);
            }
            Ok(None) if started.elapsed() < timeout => {
                thread::sleep(POLL_INTERVAL.min(timeout.saturating_sub(started.elapsed())));
            }
            Ok(None) => {
                break Err(format!(
                    "process {} timed out after {}ms",
                    child.child.id(),
                    timeout.as_millis()
                )
                .into());
            }
            Err(error) => break Err(error),
        }
    };

    match wait_result {
        Ok(status) => {
            finish_streaming_pipes(&mut stdout_reader, &mut stderr_reader, || {
                terminate_and_wait_windows_tree(&mut child)
            })?;
            Ok(status)
        }
        Err(error) => {
            let teardown = terminate_and_wait_windows_tree(&mut child);
            let error = match teardown {
                Ok(()) => format!("{error}; active after teardown: 0"),
                Err(teardown_error) => {
                    format!("{error}; process-tree teardown failed: {teardown_error}")
                }
            };
            match finish_streaming_pipes(&mut stdout_reader, &mut stderr_reader, || {
                terminate_and_wait_windows_tree(&mut child)
            }) {
                Ok(()) => Err(error.into()),
                Err(stream_error) => {
                    Err(format!("{error}; output cleanup failed: {stream_error}").into())
                }
            }
        }
    }
}

#[cfg(windows)]
fn complete_windows_cargo(
    child: &mut OwnedChild,
    status: std::process::ExitStatus,
    root_duration: Duration,
    remaining: Duration,
    stdout: &mut Option<StreamingReader>,
    stderr: &mut Option<StreamingReader>,
) -> Result<()> {
    let started = Instant::now();
    let pid = child.child.id();
    let cleanup = (|| -> Result<()> {
        let active = child.active_processes()?;
        eprintln!(
            "[xtask-command] CARGO-ROOT pid={pid} exit_code={:?} duration_ms={} active_job_members={active}",
            status.code(),
            root_duration.as_millis()
        );
        if active > 0 && !wait_for_empty_windows_job(child, Duration::from_secs(5).min(remaining))?
        {
            eprintln!(
                "[xtask-command] CARGO-CLEANUP pid={pid} terminating residual owned descendants"
            );
            child.terminate()?;
            if !wait_for_empty_windows_job(child, PROCESS_TEARDOWN_TIMEOUT)? {
                return Err(format!("owned Cargo job for process {pid} retained {} active process(es) after termination", child.active_processes()?).into());
            }
        }
        Ok(())
    })();
    // Readers drain concurrently during natural exit and teardown. Once cleanup
    // has run, finish the pipes without requesting another job termination.
    let output = finish_streaming_pipes(stdout, stderr, || Ok(()));
    eprintln!(
        "[xtask-command] CARGO-CLEANUP pid={pid} duration_ms={} active_after={:?} output_complete={}",
        started.elapsed().as_millis(),
        child.active_processes().ok(),
        output.is_ok()
    );
    match (cleanup, output) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => {
            Err(format!("Cargo root {status}; {error}").into())
        }
        (Err(cleanup), Err(output)) => Err(format!(
            "Cargo root {status}; cleanup failed: {cleanup}; output failed: {output}"
        )
        .into()),
    }
}

#[cfg(windows)]
fn wait_for_empty_windows_job(child: &OwnedChild, timeout: Duration) -> Result<bool> {
    let started = Instant::now();
    loop {
        if child.active_processes()? == 0 {
            return Ok(true);
        }
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Ok(false);
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
    }
}

#[cfg(windows)]
fn terminate_and_wait_windows_tree(child: &mut OwnedChild) -> Result<()> {
    let terminate = child.terminate();
    let wait_tree = child.wait_tree_timeout(PROCESS_TEARDOWN_TIMEOUT);
    match (terminate, wait_tree) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) => Err(error),
        (Ok(()), Err(error)) => Err(error),
        (Err(terminate_error), Err(wait_error)) => {
            Err(format!("{terminate_error}; process-tree cleanup failed: {wait_error}").into())
        }
    }
}

#[cfg(windows)]
pub(crate) fn spawn_owned_silent_filtered(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    remove_env: &[String],
) -> Result<OwnedChild> {
    eprintln!(
        "[xtask] {} {}",
        program.to_string_lossy(),
        redacted_args_for_log(args)
    );
    spawn_owned(
        program,
        args,
        cwd,
        ChildEnvironment {
            values: env,
            remove: remove_env,
            clear_inherited: false,
        },
        Stdio::null(),
        Stdio::null(),
    )
}

#[cfg(windows)]
fn capture_windows_timeout(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    remove_env: &[String],
    clear_environment: bool,
    timeout: Duration,
) -> Result<Output> {
    eprintln!(
        "[xtask] {} {} (timeout={}ms)",
        program.to_string_lossy(),
        redacted_args_for_log(args),
        timeout.as_millis()
    );
    let mut child = spawn_owned(
        program,
        args,
        cwd,
        ChildEnvironment {
            values: env,
            remove: remove_env,
            clear_inherited: clear_environment,
        },
        Stdio::piped(),
        Stdio::piped(),
    )?;
    let mut stdout_reader = Some(spawn_bounded_reader(
        child
            .child
            .stdout
            .take()
            .ok_or("timed child has no stdout pipe")?,
    ));
    let mut stderr_reader = Some(spawn_bounded_reader(
        child
            .child
            .stderr
            .take()
            .ok_or("timed child has no stderr pipe")?,
    ));
    let status = match child.wait_timeout(timeout) {
        Ok(status) => status,
        Err(error) => {
            let _ = child.terminate();
            let stdout =
                collect_bounded_reader(&mut stdout_reader, PROCESS_TEARDOWN_TIMEOUT, "stdout")
                    .ok()
                    .flatten()
                    .unwrap_or_default();
            let stderr =
                collect_bounded_reader(&mut stderr_reader, PROCESS_TEARDOWN_TIMEOUT, "stderr")
                    .ok()
                    .flatten()
                    .unwrap_or_default();
            let secrets = diagnostic_secrets(env, args);
            return Err(format!(
                "{error}\nstdout: {}\nstderr: {}",
                redact_diagnostics(&String::from_utf8_lossy(&stdout), &secrets),
                redact_diagnostics(&String::from_utf8_lossy(&stderr), &secrets)
            )
            .into());
        }
    };

    let stdout = collect_bounded_reader(&mut stdout_reader, READER_DRAIN_TIMEOUT, "stdout")?;
    let stderr = collect_bounded_reader(&mut stderr_reader, READER_DRAIN_TIMEOUT, "stderr")?;
    if stdout.is_none() || stderr.is_none() {
        // The parent exited but a descendant may still own an inherited pipe.
        // Terminate the entire job before waiting again, keeping both reader
        // threads bounded even on the successful-parent/stranded-pipe path.
        let teardown = child.terminate();
        let _stdout =
            collect_bounded_reader(&mut stdout_reader, PROCESS_TEARDOWN_TIMEOUT, "stdout")?;
        let _stderr =
            collect_bounded_reader(&mut stderr_reader, PROCESS_TEARDOWN_TIMEOUT, "stderr")?;
        return Err(format!(
            "process {} exited while a descendant kept a captured pipe open{}",
            program.to_string_lossy(),
            teardown
                .err()
                .map(|error| format!("; process-tree teardown failed: {error}"))
                .unwrap_or_default()
        )
        .into());
    }
    Ok(Output {
        status,
        stdout: stdout.expect("stdout checked above"),
        stderr: stderr.expect("stderr checked above"),
    })
}

#[cfg(test)]
fn capture_owned_timeout(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    timeout: Duration,
) -> Result<Output> {
    capture_owned_timeout_filtered(program, args, cwd, env, &[], timeout)
}

pub(crate) fn capture_owned_timeout_filtered(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    remove_env: &[String],
    timeout: Duration,
) -> Result<Output> {
    #[cfg(windows)]
    {
        capture_windows_timeout(program, args, cwd, env, remove_env, false, timeout)
    }
    #[cfg(unix)]
    {
        unix::capture_timeout(program, args, cwd, env, remove_env, false, timeout)
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        let _ = (program, args, cwd, env, remove_env, timeout);
        Err("bounded process capture is unavailable on this platform".into())
    }
}

pub(crate) fn capture_owned_timeout_runtime_only(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    explicit_env: &[(String, String)],
    timeout: Duration,
) -> Result<Output> {
    let child_env = runtime_environment_from(env::vars_os(), explicit_env)?;
    capture_owned_timeout_isolated(program, args, cwd, &child_env, timeout)
}

fn capture_owned_timeout_isolated(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    child_env: &[(String, String)],
    timeout: Duration,
) -> Result<Output> {
    #[cfg(windows)]
    {
        capture_windows_timeout(program, args, cwd, child_env, &[], true, timeout)
    }
    #[cfg(unix)]
    {
        unix::capture_timeout(program, args, cwd, child_env, &[], true, timeout)
    }
    #[cfg(all(not(windows), not(unix)))]
    {
        let _ = (program, args, cwd, child_env, timeout);
        Err("bounded process capture is unavailable on this platform".into())
    }
}

pub fn capture_text_runtime_only(program: &str, args: &[&str], cwd: &Path) -> Result<String> {
    let child_env = runtime_environment_from(env::vars_os(), &[])?;
    let output = capture_owned_timeout_isolated(
        OsStr::new(program),
        &args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>(),
        cwd,
        &child_env,
        Duration::from_secs(30),
    )?;
    if !output.status.success() {
        return Err(format!(
            "{program} failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[cfg(any(windows, unix))]
pub(crate) fn capture_owned_timeout_to_file_filtered(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    remove_env: &[String],
    stdout_path: &Path,
    timeout: Duration,
) -> Result<Output> {
    #[cfg(windows)]
    {
        capture_windows_timeout_to_file(
            program,
            args,
            cwd,
            ChildEnvironment {
                values: env,
                remove: remove_env,
                clear_inherited: false,
            },
            stdout_path,
            timeout,
        )
    }
    #[cfg(unix)]
    {
        unix::capture_timeout_to_file(
            program,
            args,
            cwd,
            env,
            remove_env,
            false,
            stdout_path,
            timeout,
        )
    }
}

#[cfg(any(windows, unix))]
pub(crate) fn capture_owned_timeout_to_file_runtime_only(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    explicit_env: &[(String, String)],
    stdout_path: &Path,
    timeout: Duration,
) -> Result<Output> {
    let child_env = runtime_environment_from(env::vars_os(), explicit_env)?;
    #[cfg(windows)]
    {
        capture_windows_timeout_to_file(
            program,
            args,
            cwd,
            ChildEnvironment {
                values: &child_env,
                remove: &[],
                clear_inherited: true,
            },
            stdout_path,
            timeout,
        )
    }
    #[cfg(unix)]
    {
        unix::capture_timeout_to_file(
            program,
            args,
            cwd,
            &child_env,
            &[],
            true,
            stdout_path,
            timeout,
        )
    }
}

#[cfg(windows)]
fn capture_windows_timeout_to_file(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    environment: ChildEnvironment<'_>,
    stdout_path: &Path,
    timeout: Duration,
) -> Result<Output> {
    eprintln!(
        "[xtask] {} {} (timeout={}ms, stdout=file)",
        program.to_string_lossy(),
        redacted_args_for_log(args),
        timeout.as_millis()
    );
    let stdout_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(stdout_path)?;
    let explicit_env = environment.values;
    let result = (|| {
        let mut child = spawn_owned(
            program,
            args,
            cwd,
            environment,
            Stdio::from(stdout_file),
            Stdio::piped(),
        )?;
        let mut stderr_reader = Some(spawn_bounded_reader(
            child
                .child
                .stderr
                .take()
                .ok_or("timed child has no stderr pipe")?,
        ));
        let status = match child.wait_timeout(timeout) {
            Ok(status) => status,
            Err(error) => {
                let _ = child.terminate();
                let stderr =
                    collect_bounded_reader(&mut stderr_reader, PROCESS_TEARDOWN_TIMEOUT, "stderr")
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                let secrets = diagnostic_secrets(explicit_env, args);
                return Err(format!(
                    "{error}\nstderr: {}",
                    redact_diagnostics(&String::from_utf8_lossy(&stderr), &secrets)
                )
                .into());
            }
        };
        let stderr = collect_bounded_reader(&mut stderr_reader, READER_DRAIN_TIMEOUT, "stderr")?;
        let Some(stderr) = stderr else {
            let teardown = child.terminate();
            let _ = collect_bounded_reader(&mut stderr_reader, PROCESS_TEARDOWN_TIMEOUT, "stderr");
            return Err(format!(
                "process {} exited while a descendant kept stderr open{}",
                program.to_string_lossy(),
                teardown
                    .err()
                    .map(|error| format!("; process-tree teardown failed: {error}"))
                    .unwrap_or_default()
            )
            .into());
        };
        Ok(Output {
            status,
            stdout: Vec::new(),
            stderr,
        })
    })();

    match result {
        Ok(output) if output.status.success() => Ok(output),
        Ok(output) => {
            remove_partial_file(stdout_path)?;
            Ok(output)
        }
        Err(error) => match remove_partial_file(stdout_path) {
            Ok(()) => Err(error),
            Err(cleanup_error) => Err(format!(
                "{error}; failed to remove partial child output: {cleanup_error}"
            )
            .into()),
        },
    }
}

#[cfg(windows)]
fn remove_partial_file(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(all(not(windows), not(unix)))]
pub(crate) fn capture_owned_timeout_to_file_filtered(
    _program: &OsStr,
    _args: &[String],
    _cwd: &Path,
    _env: &[(String, String)],
    _remove_env: &[String],
    _stdout_path: &Path,
    _timeout: Duration,
) -> Result<Output> {
    Err("bounded file capture is unavailable on this platform".into())
}

#[cfg(all(not(windows), not(unix)))]
pub(crate) fn capture_owned_timeout_to_file_runtime_only(
    _program: &OsStr,
    _args: &[String],
    _cwd: &Path,
    _explicit_env: &[(String, String)],
    _stdout_path: &Path,
    _timeout: Duration,
) -> Result<Output> {
    Err("bounded file capture is unavailable on this platform".into())
}

#[cfg(windows)]
pub(crate) fn run_owned_timeout_filtered(
    program: &OsStr,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    remove_env: &[String],
    timeout: Duration,
) -> Result<()> {
    let output = capture_owned_timeout_filtered(program, args, cwd, env, remove_env, timeout)?;
    let mut stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let secrets = diagnostic_secrets(env, args);
    stdout = redact_diagnostics(&stdout, &secrets);
    stderr = redact_diagnostics(&stderr, &secrets);
    if !stdout.is_empty() {
        print!("{stdout}");
    }
    if !stderr.is_empty() {
        eprint!("{stderr}");
    }
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{} exited with {}",
            program.to_string_lossy(),
            output.status
        )
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::mpsc::Sender;

    #[test]
    fn process_command_argument_logs_redact_password_values() {
        let long_password_args = [
            "tauri".to_owned(),
            "--password".to_owned(),
            "first-test-secret".to_owned(),
            "--password=third-test-secret".to_owned(),
        ];
        let short_password_args = [
            "tauri.js".to_owned(),
            "signer".to_owned(),
            "generate".to_owned(),
            "-p".to_owned(),
            "second-test-secret".to_owned(),
            "--ci".to_owned(),
        ];
        let cargo_package_args = ["cargo".to_owned(), "-p".to_owned(), "sky_xtask".to_owned()];
        let rendered = redacted_args_for_log(&long_password_args);
        assert_eq!(
            rendered,
            "tauri --password [REDACTED] --password=[REDACTED]"
        );
        assert!(!rendered.contains("test-secret"));

        let rendered = redacted_args_for_log(&short_password_args);
        assert_eq!(rendered, "tauri.js signer generate -p [REDACTED] --ci");
        assert!(!rendered.contains("test-secret"));
        assert_eq!(
            redacted_args_for_log(&cargo_package_args),
            "cargo -p sky_xtask"
        );
    }

    #[test]
    fn process_diagnostics_redact_sensitive_environment_and_signer_arguments() {
        let env = [(
            "TAURI_SIGNING_PRIVATE_KEY_PASSWORD".to_owned(),
            "synthetic-env-passphrase".to_owned(),
        )];
        let args = [
            "tauri.js".to_owned(),
            "signer".to_owned(),
            "generate".to_owned(),
            "--password".to_owned(),
            "synthetic-argument-passphrase".to_owned(),
            "--password=synthetic-inline-passphrase".to_owned(),
        ];
        let secrets = diagnostic_secrets(&env, &args);
        let output = redact_diagnostics(
            "env=synthetic-env-passphrase args=synthetic-argument-passphrase inline=synthetic-inline-passphrase",
            &secrets,
        );
        assert_eq!(output, "env=[REDACTED] args=[REDACTED] inline=[REDACTED]");
    }

    struct StreamTestRoot(PathBuf);

    impl Drop for StreamTestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct ObservableWriter {
        stream: &'static str,
        sender: Sender<(&'static str, Vec<u8>)>,
    }

    impl Write for ObservableWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.sender
                .send((self.stream, bytes.to_vec()))
                .map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::BrokenPipe, "observer closed")
                })?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn command(args: &[&str]) -> (PathBuf, Vec<String>) {
        if cfg!(windows) {
            (
                PathBuf::from("cmd.exe"),
                ["/C"]
                    .into_iter()
                    .chain(args.iter().copied())
                    .map(str::to_owned)
                    .collect(),
            )
        } else {
            (
                PathBuf::from("sh"),
                ["-c"]
                    .into_iter()
                    .chain(args.iter().copied())
                    .map(str::to_owned)
                    .collect(),
            )
        }
    }

    fn stream_test_root(prefix: &str) -> StreamTestRoot {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("sky-{prefix}-{}-{nonce:x}", std::process::id()));
        std::fs::create_dir(&root).expect("create streaming fixture directory");
        StreamTestRoot(root)
    }

    fn streaming_fixture_args() -> (PathBuf, Vec<String>) {
        (
            std::env::current_exe().expect("test executable path"),
            [
                "--exact",
                "process::tests::development_stream_fixture_child",
                "--nocapture",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        )
    }

    fn observe_stream_events(
        receiver: &mpsc::Receiver<(&'static str, Vec<u8>)>,
        stdout: &mut Vec<u8>,
        stderr: &mut Vec<u8>,
        ready_stdout: &[u8],
        ready_stderr: &[u8],
        timeout: Duration,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        while !stdout
            .windows(ready_stdout.len())
            .any(|window| window == ready_stdout)
            || !stderr
                .windows(ready_stderr.len())
                .any(|window| window == ready_stderr)
        {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            match receiver.recv_timeout(remaining) {
                Ok(("stdout", bytes)) => stdout.extend_from_slice(&bytes),
                Ok(("stderr", bytes)) => stderr.extend_from_slice(&bytes),
                Ok((_, _)) => unreachable!("stream writer only uses stdout and stderr"),
                Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {
                    return false;
                }
            }
        }
        true
    }

    #[test]
    fn development_streaming_forwards_large_stdout_and_stderr_before_exit() {
        let root = stream_test_root("development-stream-gate");
        let release = root.0.join("release.marker");
        let (program, args) = streaming_fixture_args();
        let env = [
            (
                "SKY_XTASK_DEVELOPMENT_STREAM_FIXTURE".to_owned(),
                "gated".to_owned(),
            ),
            (
                "SKY_XTASK_STREAM_RELEASE".to_owned(),
                release.to_string_lossy().into_owned(),
            ),
            (
                "SKY_XTASK_STREAM_VALUE".to_owned(),
                "synthetic-development-context".to_owned(),
            ),
        ];
        let (sender, receiver) = mpsc::channel();
        let stdout = ObservableWriter {
            stream: "stdout",
            sender: sender.clone(),
        };
        let stderr = ObservableWriter {
            stream: "stderr",
            sender: sender.clone(),
        };
        let runner = thread::spawn(move || {
            run_development_streaming_with_output(
                program.as_os_str(),
                &args,
                &root.0,
                &env,
                StreamingLimits {
                    timeout: Duration::from_secs(10),
                    completion: DevelopmentCompletion::Strict,
                },
                stdout,
                stderr,
            )
        });
        drop(sender);

        let mut captured_stdout = Vec::new();
        let mut captured_stderr = Vec::new();
        let ready = observe_stream_events(
            &receiver,
            &mut captured_stdout,
            &mut captured_stderr,
            b"TR3-STREAM-READY-OUT",
            b"TR3-STREAM-READY-ERR",
            Duration::from_secs(10),
        );
        if !ready {
            std::fs::write(&release, b"release after failed readiness assertion")
                .expect("release child after failed readiness assertion");
            let result = runner.join().expect("streaming runner thread");
            panic!("child stdout and stderr did not arrive before exit: {result:?}");
        }
        assert!(
            !runner.is_finished(),
            "both output streams must be observable while the gated child remains alive"
        );
        std::fs::write(&release, b"continue")
            .expect("release gated streaming child after observing both streams");
        assert!(runner.join().expect("streaming runner thread").is_ok());
        while let Ok((stream, bytes)) = receiver.try_recv() {
            match stream {
                "stdout" => captured_stdout.extend_from_slice(&bytes),
                "stderr" => captured_stderr.extend_from_slice(&bytes),
                _ => unreachable!("stream writer only uses stdout and stderr"),
            }
        }

        assert!(
            String::from_utf8_lossy(&captured_stdout)
                .contains("TR3-STREAM-READY-OUT synthetic-development-context")
        );
        assert!(String::from_utf8_lossy(&captured_stderr).contains("TR3-STREAM-READY-ERR"));
        assert!(captured_stdout.iter().filter(|&&byte| byte == b'O').count() >= 1024 * 1024);
        assert!(captured_stderr.iter().filter(|&&byte| byte == b'E').count() >= 1024 * 1024);
    }

    #[test]
    fn development_streaming_reports_spawn_and_nonzero_failures() {
        let spawn_error = run_development_streaming_with_output(
            OsStr::new("xtask-streaming-program-that-does-not-exist"),
            &[],
            Path::new("."),
            &[],
            StreamingLimits {
                timeout: Duration::from_secs(1),
                completion: DevelopmentCompletion::Strict,
            },
            std::io::sink(),
            std::io::sink(),
        )
        .expect_err("missing program must fail before a child starts");
        assert!(spawn_error.to_string().contains("failed to execute"));

        let (program, args) = streaming_fixture_args();
        let env = [(
            "SKY_XTASK_DEVELOPMENT_STREAM_FIXTURE".to_owned(),
            "nonzero".to_owned(),
        )];
        let (sender, receiver) = mpsc::channel();
        let result = run_development_streaming_with_output(
            program.as_os_str(),
            &args,
            Path::new("."),
            &env,
            StreamingLimits {
                timeout: Duration::from_secs(10),
                completion: DevelopmentCompletion::Strict,
            },
            ObservableWriter {
                stream: "stdout",
                sender: sender.clone(),
            },
            ObservableWriter {
                stream: "stderr",
                sender: sender.clone(),
            },
        );
        drop(sender);
        let error = result.expect_err("nonzero child must fail");
        assert!(error.to_string().contains("exit code: Some(23)"));
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        while let Ok((stream, bytes)) = receiver.try_recv() {
            match stream {
                "stdout" => stdout.extend_from_slice(&bytes),
                "stderr" => stderr.extend_from_slice(&bytes),
                _ => unreachable!("stream writer only uses stdout and stderr"),
            }
        }
        assert!(String::from_utf8_lossy(&stdout).contains("TR3-NONZERO-OUT"));
        assert!(String::from_utf8_lossy(&stderr).contains("TR3-NONZERO-ERR"));
    }

    #[test]
    fn development_streaming_cleans_owned_tree_when_root_times_out() {
        let root = stream_test_root("development-stream-root-timeout");
        let descendant_started = root.0.join("descendant-started.marker");
        let release_descendant = root.0.join("release-descendant.marker");
        let (program, args) = streaming_fixture_args();
        let env = [
            (
                "SKY_XTASK_DEVELOPMENT_STREAM_FIXTURE".to_owned(),
                "spawn-descendant-and-wait-root".to_owned(),
            ),
            (
                "SKY_XTASK_STREAM_DESCENDANT_STARTED".to_owned(),
                descendant_started.to_string_lossy().into_owned(),
            ),
            (
                "SKY_XTASK_STREAM_DESCENDANT_RELEASE".to_owned(),
                release_descendant.to_string_lossy().into_owned(),
            ),
        ];
        let result = run_development_streaming_with_output(
            program.as_os_str(),
            &args,
            &root.0,
            &env,
            StreamingLimits {
                timeout: Duration::from_millis(500),
                completion: DevelopmentCompletion::Strict,
            },
            std::io::sink(),
            std::io::sink(),
        );
        let error = result.expect_err("root and descendant must exceed the command deadline");
        std::fs::write(&release_descendant, b"cleanup release")
            .expect("release any fixture left after cleanup");
        assert!(descendant_started.is_file(), "fixture descendant started");
        assert!(error.to_string().contains("timed out"));
        assert!(error.to_string().contains("active after teardown: 0"));
    }

    #[cfg(windows)]
    fn root_exit_fixture_env(root: &Path, mode: &str) -> [(String, String); 3] {
        [
            (
                "SKY_XTASK_DEVELOPMENT_STREAM_FIXTURE".to_owned(),
                mode.to_owned(),
            ),
            (
                "SKY_XTASK_STREAM_DESCENDANT_STARTED".to_owned(),
                root.join("started").to_string_lossy().into_owned(),
            ),
            (
                "SKY_XTASK_STREAM_DESCENDANT_RELEASE".to_owned(),
                root.join("release").to_string_lossy().into_owned(),
            ),
        ]
    }

    #[cfg(windows)]
    #[test]
    fn synchronous_cargo_confirms_owned_descendant_cleanup_after_root_exit() {
        let (program, args) = streaming_fixture_args();
        for release_naturally in [false, true] {
            let root = stream_test_root("cargo-root-exit");
            let env = root_exit_fixture_env(&root.0, "spawn-descendant-and-exit-root");
            let mut child = spawn_owned(
                program.as_os_str(),
                &args,
                &root.0,
                ChildEnvironment {
                    values: &env,
                    remove: &[],
                    clear_inherited: false,
                },
                Stdio::piped(),
                Stdio::piped(),
            )
            .expect("start owned root fixture");
            let (sender, receiver) = mpsc::channel();
            let mut stdout = Some(spawn_streaming_reader(
                child.child.stdout.take().unwrap(),
                ObservableWriter {
                    stream: "stdout",
                    sender,
                },
            ));
            let mut stderr = Some(spawn_streaming_reader(
                child.child.stderr.take().unwrap(),
                std::io::sink(),
            ));
            let started = Instant::now();
            let status = child
                .wait_timeout(Duration::from_secs(10))
                .expect("root exit");
            assert!(status.success());
            assert!(root.0.join("started").is_file());
            assert_eq!(child.active_processes().unwrap(), 1);
            if release_naturally {
                std::fs::write(root.0.join("release"), b"release after root exit").unwrap();
            }
            let grace = if release_naturally {
                Duration::from_secs(5)
            } else {
                Duration::ZERO
            };
            complete_windows_cargo(
                &mut child,
                status,
                started.elapsed(),
                grace,
                &mut stdout,
                &mut stderr,
            )
            .expect("confirm owned cleanup and complete output");
            assert_eq!(child.active_processes().unwrap(), 0);
            let bytes: Vec<u8> = receiver.try_iter().flat_map(|(_, bytes)| bytes).collect();
            let output = String::from_utf8_lossy(&bytes);
            assert!(output.contains("TR5-ROOT-OUTPUT"));
            assert_eq!(
                output.contains("TR5-LATE-DESCENDANT-OUTPUT"),
                release_naturally
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn synchronous_cargo_and_strict_development_keep_distinct_failure_semantics() {
        let (program, args) = streaming_fixture_args();
        for (mode, timeout, completion, expected) in [
            (
                "spawn-descendant-and-fail-root",
                Duration::from_secs(2),
                DevelopmentCompletion::SynchronousCargo,
                "exit code: Some(23)",
            ),
            (
                "spawn-descendant-and-wait-root",
                Duration::from_secs(2),
                DevelopmentCompletion::SynchronousCargo,
                "active after teardown: 0",
            ),
            (
                "spawn-descendant-and-exit-root",
                Duration::from_secs(2),
                DevelopmentCompletion::Strict,
                "root exit: exit code: 0",
            ),
        ] {
            let root = stream_test_root("cargo-completion-failure");
            let env = root_exit_fixture_env(&root.0, mode);
            let error = run_development_streaming_with_output(
                program.as_os_str(),
                &args,
                &root.0,
                &env,
                StreamingLimits {
                    timeout,
                    completion,
                },
                std::io::sink(),
                std::io::sink(),
            )
            .expect_err("owned fixture must fail");
            assert!(root.0.join("started").is_file());
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    fn spawn_stream_fixture_descendant(
        started: &Path,
        release: &Path,
        stdout: Stdio,
    ) -> std::process::Child {
        let executable = std::env::current_exe().expect("test executable path");
        let child = Command::new(executable)
            .args([
                "--exact",
                "process::tests::development_stream_fixture_child",
                "--nocapture",
            ])
            .env("SKY_XTASK_DEVELOPMENT_STREAM_FIXTURE", "descendant")
            .env("SKY_XTASK_STREAM_DESCENDANT_STARTED", started)
            .env("SKY_XTASK_STREAM_DESCENDANT_RELEASE", release)
            .stdout(stdout)
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn owned stream descendant");
        assert!(
            wait_for_test_marker(started, Duration::from_secs(10)),
            "descendant must complete its startup handshake"
        );
        child
    }

    #[test]
    fn development_stream_fixture_child() {
        const MODE: &str = "SKY_XTASK_DEVELOPMENT_STREAM_FIXTURE";
        let Ok(mode) = env::var(MODE) else {
            return;
        };
        match mode.as_str() {
            "gated" => {
                use std::io::Write as _;

                let release = PathBuf::from(
                    env::var_os("SKY_XTASK_STREAM_RELEASE").expect("release marker path"),
                );
                let value = env::var("SKY_XTASK_STREAM_VALUE").expect("development marker value");
                writeln!(std::io::stdout(), "TR3-STREAM-READY-OUT {value}").unwrap();
                writeln!(std::io::stderr(), "TR3-STREAM-READY-ERR").unwrap();
                assert!(
                    wait_for_test_marker(&release, Duration::from_secs(30)),
                    "outer test must release gated stream child"
                );
                let large_stdout = vec![b'O'; 1024 * 1024];
                let large_stderr = vec![b'E'; 1024 * 1024];
                std::io::stdout().write_all(&large_stdout).unwrap();
                std::io::stdout().flush().unwrap();
                std::io::stderr().write_all(&large_stderr).unwrap();
                std::io::stderr().flush().unwrap();
            }
            "nonzero" => {
                use std::io::Write as _;

                std::io::stdout().write_all(b"TR3-NONZERO-OUT\n").unwrap();
                std::io::stdout().flush().unwrap();
                std::io::stderr().write_all(b"TR3-NONZERO-ERR\n").unwrap();
                std::io::stderr().flush().unwrap();
                std::process::exit(23);
            }
            "emit-sensitive-and-wait" => {
                use std::io::Write as _;

                let secret = env::var("SKY_XTASK_TEST_PASSWORD")
                    .expect("synthetic password must be present for redaction test");
                writeln!(std::io::stdout(), "TR6-TIMEOUT-OUT {secret}").unwrap();
                std::io::stdout().flush().unwrap();
                writeln!(std::io::stderr(), "TR6-TIMEOUT-ERR {secret}").unwrap();
                std::io::stderr().flush().unwrap();
                std::thread::sleep(Duration::from_secs(30));
            }
            "spawn-descendant-and-wait-root" => {
                let started = PathBuf::from(
                    env::var_os("SKY_XTASK_STREAM_DESCENDANT_STARTED")
                        .expect("descendant started marker path"),
                );
                let release = PathBuf::from(
                    env::var_os("SKY_XTASK_STREAM_DESCENDANT_RELEASE")
                        .expect("descendant release marker path"),
                );
                let mut descendant =
                    spawn_stream_fixture_descendant(&started, &release, Stdio::null());
                assert!(
                    wait_for_test_marker(&release, Duration::from_secs(30)),
                    "outer timeout test must stop the root process"
                );
                let status = descendant
                    .wait()
                    .expect("wait for released stream fixture descendant");
                assert!(
                    status.success(),
                    "released descendant must exit successfully"
                );
            }
            "spawn-descendant-and-exit-root" | "spawn-descendant-and-fail-root" => {
                let started =
                    PathBuf::from(env::var_os("SKY_XTASK_STREAM_DESCENDANT_STARTED").unwrap());
                let release =
                    PathBuf::from(env::var_os("SKY_XTASK_STREAM_DESCENDANT_RELEASE").unwrap());
                let _descendant =
                    spawn_stream_fixture_descendant(&started, &release, Stdio::inherit());
                println!("TR5-ROOT-OUTPUT");
                std::io::stdout().flush().unwrap();
                std::process::exit(if mode == "spawn-descendant-and-fail-root" {
                    23
                } else {
                    0
                });
            }
            "descendant" => {
                let started = PathBuf::from(
                    env::var_os("SKY_XTASK_STREAM_DESCENDANT_STARTED")
                        .expect("descendant started marker path"),
                );
                let release = PathBuf::from(
                    env::var_os("SKY_XTASK_STREAM_DESCENDANT_RELEASE")
                        .expect("descendant release marker path"),
                );
                std::fs::write(started, b"started").expect("write descendant startup marker");
                assert!(
                    wait_for_test_marker(&release, Duration::from_secs(30)),
                    "outer test cleanup must release surviving descendant"
                );
                println!("TR5-LATE-DESCENDANT-OUTPUT");
            }
            other => panic!("unknown streaming fixture mode {other}"),
        }
    }

    #[test]
    fn timeout_errors_redact_sensitive_output_and_remove_partial_files() {
        let root = stream_test_root("timeout-secret-redaction");
        let (program, args) = streaming_fixture_args();
        let secret = "synthetic-timeout-passphrase";
        let env = [
            (
                "SKY_XTASK_DEVELOPMENT_STREAM_FIXTURE".to_owned(),
                "emit-sensitive-and-wait".to_owned(),
            ),
            ("SKY_XTASK_TEST_PASSWORD".to_owned(), secret.to_owned()),
        ];
        let timeout = Duration::from_secs(3);
        let error =
            capture_owned_timeout_filtered(program.as_os_str(), &args, &root.0, &env, &[], timeout)
                .expect_err("synthetic secret-printing child must time out");
        let error = error.to_string();
        assert!(error.contains("TR6-TIMEOUT-OUT [REDACTED]"), "{error}");
        assert!(error.contains("TR6-TIMEOUT-ERR [REDACTED]"), "{error}");
        assert!(!error.contains(secret), "timeout error disclosed a secret");

        let stdout_path = root.0.join("partial-secret-output.txt");
        let error = capture_owned_timeout_to_file_filtered(
            program.as_os_str(),
            &args,
            &root.0,
            &env,
            &[],
            &stdout_path,
            timeout,
        )
        .expect_err("file-capture child must time out");
        let error = error.to_string();
        assert!(error.contains("TR6-TIMEOUT-ERR [REDACTED]"), "{error}");
        assert!(
            !error.contains(secret),
            "file-capture timeout disclosed a secret"
        );
        assert!(
            !stdout_path.exists(),
            "timeout left partial secret output behind"
        );
    }

    #[test]
    fn missing_program_is_a_contextual_error() {
        let result = capture_text(
            "xtask-program-that-does-not-exist",
            &[],
            Path::new("."),
            &[],
        );
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("failed to execute")
        );
    }

    #[test]
    fn bounded_child_returns_normal_output() {
        let (program, args) = command(if cfg!(windows) {
            &["echo bounded-output"]
        } else {
            &["printf bounded-output"]
        });
        let output = capture_owned_timeout(
            program.as_os_str(),
            &args,
            Path::new("."),
            &[],
            Duration::from_secs(2),
        )
        .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("bounded-output"));
    }

    #[test]
    fn bounded_child_is_killed_and_reaped_at_deadline() {
        let (program, args) = if cfg!(windows) {
            (
                PathBuf::from("ping.exe"),
                ["-n", "4", "127.0.0.1"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            )
        } else {
            command(&["sleep 2"])
        };
        let started = Instant::now();
        let error = capture_owned_timeout(
            program.as_os_str(),
            &args,
            Path::new("."),
            &[],
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(error.to_string().contains("timed out after"));
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn timeout_keeps_bounded_child_diagnostics() {
        let (program, args) = command(if cfg!(windows) {
            &["(echo before-timeout & ping -n 4 127.0.0.1 >NUL)"]
        } else {
            &["printf before-timeout; sleep 2"]
        });
        let error = capture_owned_timeout(
            program.as_os_str(),
            &args,
            Path::new("."),
            &[],
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(error.to_string().contains("before-timeout"));
    }

    #[test]
    fn runtime_child_environment_is_captured_after_secret_isolation() {
        let test_root = std::env::temp_dir().join(format!(
            "sky-xtask-runtime-env-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&test_root).expect("create test directory");
        struct RemoveTestRoot(PathBuf);
        impl Drop for RemoveTestRoot {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _remove_root = RemoveTestRoot(test_root.clone());
        let capture_path = test_root.join("child-environment.txt");

        let mut inherited = env::vars_os().collect::<Vec<_>>();
        inherited.extend([
            (
                OsString::from("V4_TAURI_UPDATER_PRIVATE_KEY"),
                OsString::from("synthetic-private-key"),
            ),
            (
                OsString::from("V4_TAURI_UPDATER_PRIVATE_KEY_PASSWORD"),
                OsString::from("synthetic-workflow-passphrase"),
            ),
            (
                OsString::from("GITHUB_TOKEN"),
                OsString::from("synthetic-github-token"),
            ),
            (
                OsString::from("GH_TOKEN"),
                OsString::from("synthetic-recovery-read-token"),
            ),
            (
                OsString::from("V4_METADATA_WRITE_TOKEN"),
                OsString::from("synthetic-recovery-write-token"),
            ),
            (
                OsString::from("ACTIONS_RUNTIME_TOKEN"),
                OsString::from("synthetic-actions-token"),
            ),
            (
                OsString::from("NPM_TOKEN"),
                OsString::from("synthetic-package-token"),
            ),
            (
                OsString::from("UNRELATED_PRIVATE_VALUE"),
                OsString::from("synthetic-unrelated-secret"),
            ),
        ]);
        let explicit = [
            (
                "TAURI_SIGNING_PRIVATE_KEY_PATH".to_owned(),
                test_root.join("updater.key").to_string_lossy().into_owned(),
            ),
            (
                "TAURI_SIGNING_PRIVATE_KEY_PASSWORD".to_owned(),
                "synthetic-signer-passphrase".to_owned(),
            ),
            (
                "GH_TOKEN".to_owned(),
                "synthetic-recovery-read-token".to_owned(),
            ),
            (
                "SKY_XTASK_RUNTIME_CHILD_ENV_CAPTURE".to_owned(),
                capture_path.to_string_lossy().into_owned(),
            ),
        ];
        let child_env = runtime_environment_from(inherited, &explicit)
            .expect("filter runtime context and explicit signer values");
        let executable = std::env::current_exe().expect("test executable path");
        let args = [
            "--exact",
            "process::tests::runtime_environment_probe_child",
            "--nocapture",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let output = capture_owned_timeout_isolated(
            executable.as_os_str(),
            &args,
            &test_root,
            &child_env,
            Duration::from_secs(10),
        )
        .expect("spawn isolated environment probe");
        assert!(output.status.success());

        let observed = std::fs::read_to_string(&capture_path).expect("child environment capture");
        let observed = observed
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect::<std::collections::BTreeMap<_, _>>();
        let expected = child_env
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(observed, expected);
        assert_eq!(
            observed.get("TAURI_SIGNING_PRIVATE_KEY_PASSWORD"),
            Some(&"synthetic-signer-passphrase".to_owned())
        );
        assert_eq!(
            observed.get("GH_TOKEN"),
            Some(&"synthetic-recovery-read-token".to_owned()),
            "an isolated recovery CLI child receives the selected read-only token"
        );
        for forbidden in [
            "V4_TAURI_UPDATER_PRIVATE_KEY",
            "V4_TAURI_UPDATER_PRIVATE_KEY_PASSWORD",
            "GITHUB_TOKEN",
            "V4_METADATA_WRITE_TOKEN",
            "ACTIONS_RUNTIME_TOKEN",
            "NPM_TOKEN",
            "UNRELATED_PRIVATE_VALUE",
        ] {
            assert!(
                !observed.contains_key(forbidden),
                "child received {forbidden}"
            );
        }
        for fake_secret in [
            "synthetic-private-key",
            "synthetic-workflow-passphrase",
            "synthetic-github-token",
            "synthetic-recovery-write-token",
            "synthetic-actions-token",
            "synthetic-package-token",
            "synthetic-unrelated-secret",
        ] {
            assert!(!observed.values().any(|value| value == fake_secret));
        }
    }

    #[test]
    fn runtime_environment_probe_child() {
        let Some(path) = env::var_os("SKY_XTASK_RUNTIME_CHILD_ENV_CAPTURE") else {
            return;
        };
        let mut values = env::vars().collect::<Vec<_>>();
        values.sort_by(|left, right| left.0.cmp(&right.0));
        let snapshot = values
            .into_iter()
            .map(|(name, value)| format!("{name}={value}\n"))
            .collect::<String>();
        std::fs::write(path, snapshot).expect("write child environment snapshot");
    }

    #[cfg(windows)]
    struct ProcessTreeTestRoot(PathBuf);

    #[cfg(windows)]
    impl Drop for ProcessTreeTestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(any(windows, unix))]
    fn wait_for_test_marker(path: &Path, timeout: Duration) -> bool {
        let started = Instant::now();
        while started.elapsed() < timeout {
            if path.is_file() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        path.is_file()
    }

    #[cfg(windows)]
    fn spawn_process_tree_helper(root: &Path, descendant_ms: u64) -> OwnedChild {
        let started = root.join("parent-started.marker");
        let release = root.join("parent-release.marker");
        let descendant = root.join("descendant.pid");
        let program = std::env::current_exe().expect("test executable path");
        let args = [
            "--exact",
            "process::tests::owned_process_tree_helper",
            "--nocapture",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let env = [
            ("SKY_XTASK_OWNED_TREE_MODE".to_owned(), "parent".to_owned()),
            (
                "SKY_XTASK_OWNED_TREE_STARTED".to_owned(),
                started.to_string_lossy().into_owned(),
            ),
            (
                "SKY_XTASK_OWNED_TREE_RELEASE".to_owned(),
                release.to_string_lossy().into_owned(),
            ),
            (
                "SKY_XTASK_OWNED_TREE_DESCENDANT".to_owned(),
                descendant.to_string_lossy().into_owned(),
            ),
            (
                "SKY_XTASK_OWNED_TREE_LIFETIME_MS".to_owned(),
                descendant_ms.to_string(),
            ),
        ];
        let child = spawn_owned_silent_filtered(program.as_os_str(), &args, root, &env, &[])
            .expect("spawn owned process-tree helper");
        assert!(
            wait_for_test_marker(&started, Duration::from_secs(5)),
            "parent helper did not complete its startup handshake"
        );
        std::fs::write(release, b"spawn descendant").expect("release parent helper");
        child
    }

    #[cfg(windows)]
    #[test]
    fn successful_parent_exit_keeps_owned_descendant_until_it_finishes() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "sky-process-tree-drain-test-{}-{nonce:x}",
            std::process::id()
        ));
        std::fs::create_dir(&root).expect("create synthetic process-tree root");
        let _root = ProcessTreeTestRoot(root.clone());
        let descendant = root.join("descendant.pid");
        let mut child = spawn_process_tree_helper(&root, 700);
        let status = child
            .wait_timeout(Duration::from_secs(5))
            .expect("parent helper must exit within its startup deadline");
        assert!(status.success(), "parent helper must exit successfully");
        assert!(
            wait_for_test_marker(&descendant, Duration::from_secs(3)),
            "descendant PID marker must be written before parent exit"
        );

        let started = Instant::now();
        child
            .wait_tree_timeout(Duration::from_secs(5))
            .expect("owned descendant must exit before the bounded deadline");
        assert!(
            started.elapsed() >= Duration::from_millis(300),
            "tree wait must outlive the successful direct parent while its descendant is active"
        );
        assert_eq!(child.active_processes().unwrap(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn non_exiting_owned_descendant_is_terminated_at_tree_deadline() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "sky-process-tree-timeout-test-{}-{nonce:x}",
            std::process::id()
        ));
        std::fs::create_dir(&root).expect("create synthetic process-tree root");
        let _root = ProcessTreeTestRoot(root.clone());
        let descendant = root.join("descendant.pid");
        let mut child = spawn_process_tree_helper(&root, 30_000);
        let status = child
            .wait_timeout(Duration::from_secs(5))
            .expect("parent helper must exit within its startup deadline");
        assert!(status.success(), "parent helper must exit successfully");
        assert!(
            wait_for_test_marker(&descendant, Duration::from_secs(3)),
            "descendant PID marker must be written before parent exit"
        );

        let started = Instant::now();
        let error = child
            .wait_tree_timeout(Duration::from_millis(100))
            .expect_err("non-exiting descendant must hit the tree deadline");
        assert!(error.to_string().contains("retained 1 active process"));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(child.active_processes().unwrap(), 0);
    }

    #[cfg(windows)]
    #[test]
    #[allow(clippy::zombie_processes)]
    fn owned_process_tree_helper() {
        let Ok(mode) = std::env::var("SKY_XTASK_OWNED_TREE_MODE") else {
            return;
        };
        let descendant = PathBuf::from(
            std::env::var_os("SKY_XTASK_OWNED_TREE_DESCENDANT").expect("descendant marker path"),
        );
        match mode.as_str() {
            "parent" => {
                let started = PathBuf::from(
                    std::env::var_os("SKY_XTASK_OWNED_TREE_STARTED").expect("started marker path"),
                );
                let release = PathBuf::from(
                    std::env::var_os("SKY_XTASK_OWNED_TREE_RELEASE").expect("release marker path"),
                );
                std::fs::write(started, b"ready").expect("write startup marker");
                assert!(
                    wait_for_test_marker(&release, Duration::from_secs(10)),
                    "outer test must release parent helper before its startup deadline"
                );
                let executable = std::env::current_exe().expect("test executable path");
                let lifetime = std::env::var("SKY_XTASK_OWNED_TREE_LIFETIME_MS")
                    .expect("descendant lifetime")
                    .parse::<u64>()
                    .expect("numeric descendant lifetime")
                    .min(30_000);
                Command::new(executable)
                    .args([
                        "--exact",
                        "process::tests::owned_process_tree_helper",
                        "--nocapture",
                    ])
                    .env("SKY_XTASK_OWNED_TREE_MODE", "descendant")
                    .env("SKY_XTASK_OWNED_TREE_DESCENDANT", descendant.as_os_str())
                    .env("SKY_XTASK_OWNED_TREE_LIFETIME_MS", lifetime.to_string())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .expect("spawn owned descendant helper");
                assert!(
                    wait_for_test_marker(&descendant, Duration::from_secs(5)),
                    "descendant must publish its PID before parent exit"
                );
            }
            "descendant" => {
                std::fs::write(descendant, std::process::id().to_string())
                    .expect("write descendant PID marker");
                let lifetime = std::env::var("SKY_XTASK_OWNED_TREE_LIFETIME_MS")
                    .expect("descendant lifetime")
                    .parse::<u64>()
                    .expect("numeric descendant lifetime")
                    .min(30_000);
                thread::sleep(Duration::from_millis(lifetime));
            }
            other => panic!("unknown process-tree helper mode {other}"),
        }
    }

    #[cfg(windows)]
    #[test]
    fn parent_exit_with_descendant_holding_pipes_is_bounded_and_terminates_job() {
        let program = std::env::current_exe().expect("test executable path");
        let args = vec![
            "--exact".to_owned(),
            "process::tests::descendant_pipe_helper".to_owned(),
            "--nocapture".to_owned(),
        ];
        let started = Instant::now();
        let error = capture_owned_timeout(
            program.as_os_str(),
            &args,
            Path::new("."),
            &[(
                "SKY_XTASK_DESCENDANT_PIPE_HELPER".to_owned(),
                "spawn".to_owned(),
            )],
            Duration::from_secs(5),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("descendant kept a captured pipe open")
        );
        assert!(started.elapsed() < Duration::from_secs(8));
    }

    #[test]
    // This helper intentionally exits without waiting so the child keeps the
    // captured pipe handles open; the outer test owns and terminates the job.
    #[allow(clippy::zombie_processes)]
    fn descendant_pipe_helper() {
        if std::env::var_os("SKY_XTASK_DESCENDANT_PIPE_HELPER").is_none() {
            return;
        }
        let executable = std::env::current_exe().expect("test executable path");
        Command::new(executable)
            .args([
                "--exact",
                "process::tests::pipe_holding_descendant",
                "--nocapture",
            ])
            .env("SKY_XTASK_DESCENDANT_PIPE_HELPER", "hold")
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn descendant inheriting both pipe handles");
    }

    #[test]
    fn pipe_holding_descendant() {
        if std::env::var_os("SKY_XTASK_DESCENDANT_PIPE_HELPER").as_deref()
            == Some(OsStr::new("hold"))
        {
            thread::sleep(Duration::from_secs(30));
        }
    }
}
