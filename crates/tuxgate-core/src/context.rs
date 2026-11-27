//! Access to the system under inspection.
//!
//! Every probe reads files and runs commands through a [`SystemContext`].
//! The context has a root directory, so the same code inspects the live
//! system (`/`), an offline tree (a mounted root) or a test fixture.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Default limit for a diagnostic command.
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

/// Most output kept from one stream of a diagnostic command. A program that
/// writes more than this blocks on its pipe and is stopped by the timeout.
const MAX_COMMAND_OUTPUT: u64 = 4 * 1024 * 1024;

/// Search path used when `PATH` is not set.
const DEFAULT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/bin:/usr/sbin:/bin:/sbin";

/// Directories owned by the system, searched for programs that must not be
/// substitutable through the user's `PATH`.
pub const SYSTEM_PROGRAM_DIRS: [&str; 4] = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];

/// Why a file could not be read.
///
/// The distinction matters: a missing file usually means "not present",
/// while a permission error means "cannot tell".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    PermissionDenied,
    Other(String),
}

impl FsError {
    fn from_io(error: &std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::NotFound => FsError::NotFound,
            std::io::ErrorKind::PermissionDenied => FsError::PermissionDenied,
            _ => FsError::Other(error.to_string()),
        }
    }
}

impl std::fmt::Display for FsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FsError::NotFound => f.write_str("not found"),
            FsError::PermissionDenied => f.write_str("permission denied"),
            FsError::Other(message) => f.write_str(message),
        }
    }
}

/// Kind of a file system entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
}

/// Captured result of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    /// Exit code, or `None` when the process was killed by a signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    /// True when the command exited with status 0.
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

/// Why a command produced no output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// The program is not installed.
    NotFound,
    /// The program did not finish in time and was killed.
    Timeout,
    /// Commands are not executed in this context (offline inspection).
    Disabled,
    /// The program could not be started for another reason.
    Failed(String),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CommandError::NotFound => f.write_str("program not found"),
            CommandError::Timeout => f.write_str("timed out"),
            CommandError::Disabled => f.write_str("commands are disabled in offline mode"),
            CommandError::Failed(message) => f.write_str(message),
        }
    }
}

/// Runs external programs. Implemented by the real runner, by a runner that
/// refuses everything, and by a scripted runner in tests.
pub trait CommandRunner: Send + Sync {
    /// Runs a program, capturing its output, with no terminal attached.
    fn run(
        &self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, CommandError>;

    /// Runs a program attached to the user's terminal, with no time limit.
    /// Used only for actions the user has just confirmed, where a password
    /// prompt may appear. Returns the exit code.
    fn run_interactive(&self, program: &str, args: &[&str]) -> Result<Option<i32>, CommandError>;
}

/// Executes programs on the host.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRunner;

fn spawn_error(error: &std::io::Error) -> CommandError {
    if error.kind() == std::io::ErrorKind::NotFound {
        CommandError::NotFound
    } else {
        CommandError::Failed(error.to_string())
    }
}

fn drain<R: Read + Send + 'static>(reader: Option<R>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(reader) = reader {
            // Bounded, so a misbehaving program cannot exhaust memory. A read
            // error only truncates diagnostic output.
            let _ = reader.take(MAX_COMMAND_OUTPUT).read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

impl CommandRunner for SystemRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, CommandError> {
        let mut child = Command::new(program)
            .args(args)
            // Stable, parseable output regardless of the user's locale.
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| spawn_error(&e))?;

        // Drain both pipes on their own threads so a chatty program cannot
        // block on a full pipe while we wait for it.
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());

        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(CommandError::Timeout);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(CommandError::Failed(e.to_string())),
            }
        };

        Ok(CommandOutput {
            code: status.code(),
            stdout: stdout.join().unwrap_or_default(),
            stderr: stderr.join().unwrap_or_default(),
        })
    }

    fn run_interactive(&self, program: &str, args: &[&str]) -> Result<Option<i32>, CommandError> {
        let status = Command::new(program)
            .args(args)
            .status()
            .map_err(|e| spawn_error(&e))?;
        Ok(status.code())
    }
}

/// Refuses to run anything. Used when inspecting an offline tree, where
/// running host commands would describe the wrong system.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullRunner;

impl CommandRunner for NullRunner {
    fn run(&self, _: &str, _: &[&str], _: Duration) -> Result<CommandOutput, CommandError> {
        Err(CommandError::Disabled)
    }

    fn run_interactive(&self, _: &str, _: &[&str]) -> Result<Option<i32>, CommandError> {
        Err(CommandError::Disabled)
    }
}

/// Maps an absolute path of an inspected system onto a root directory.
///
/// Linux uses `:` in some sysfs names (PCI addresses such as
/// `0000:01:00.0`), which Windows forbids in file names. On a Windows
/// development host the character is replaced, so fixtures behave the same
/// everywhere. This never applies to a real Linux system.
pub fn resolve_under(root: &Path, absolute: &str) -> PathBuf {
    let relative = absolute.trim_start_matches('/');
    if relative.is_empty() {
        return root.to_path_buf();
    }
    if cfg!(windows) {
        root.join(relative.replace(':', "_"))
    } else {
        root.join(relative)
    }
}

/// The system being inspected: a file tree, a way to run commands, and an
/// environment.
pub struct SystemContext {
    root: PathBuf,
    runner: Box<dyn CommandRunner>,
    env: BTreeMap<String, String>,
    command_timeout: Duration,
    offline: bool,
}

impl std::fmt::Debug for SystemContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemContext")
            .field("root", &self.root)
            .field("offline", &self.offline)
            .field("command_timeout", &self.command_timeout)
            .finish_non_exhaustive()
    }
}

impl SystemContext {
    /// The running system.
    pub fn host() -> Self {
        let env = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        Self {
            root: PathBuf::from("/"),
            runner: Box::new(SystemRunner),
            env,
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
            offline: false,
        }
    }

    /// A system tree mounted at `root`. No command is executed and no
    /// environment variable is assumed.
    pub fn offline(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            runner: Box::new(NullRunner),
            env: BTreeMap::new(),
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
            offline: true,
        }
    }

    /// A fully specified context. Mostly useful in tests.
    pub fn new(
        root: impl Into<PathBuf>,
        runner: Box<dyn CommandRunner>,
        env: BTreeMap<String, String>,
    ) -> Self {
        Self {
            root: root.into(),
            runner,
            env,
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
            offline: false,
        }
    }

    /// Changes the time limit applied to diagnostic commands.
    #[must_use]
    pub fn with_command_timeout(mut self, timeout: Duration) -> Self {
        self.command_timeout = timeout;
        self
    }

    /// True when inspecting a tree that is not the running system.
    pub fn is_offline(&self) -> bool {
        self.offline
    }

    /// Maps an absolute path of the inspected system to a real path.
    pub fn resolve(&self, absolute: &str) -> PathBuf {
        resolve_under(&self.root, absolute)
    }

    /// Reads a file as raw bytes.
    pub fn read_bytes(&self, absolute: &str) -> Result<Vec<u8>, FsError> {
        std::fs::read(self.resolve(absolute)).map_err(|e| FsError::from_io(&e))
    }

    /// Reads a file as text, replacing invalid UTF-8.
    pub fn read_to_string(&self, absolute: &str) -> Result<String, FsError> {
        self.read_bytes(absolute)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Reads a single-value file such as those in `/proc/sys` and `/sys`.
    pub fn read_trimmed(&self, absolute: &str) -> Result<String, FsError> {
        self.read_to_string(absolute).map(|s| s.trim().to_string())
    }

    /// Returns the kind of an entry, or why it cannot be examined.
    pub fn stat(&self, absolute: &str) -> Result<EntryKind, FsError> {
        let metadata =
            std::fs::metadata(self.resolve(absolute)).map_err(|e| FsError::from_io(&e))?;
        Ok(if metadata.is_dir() {
            EntryKind::Dir
        } else {
            EntryKind::File
        })
    }

    /// True when the entry exists. A permission error counts as "no"; use
    /// [`SystemContext::stat`] when the difference matters.
    pub fn exists(&self, absolute: &str) -> bool {
        self.stat(absolute).is_ok()
    }

    /// True when the entry exists and is a directory.
    pub fn is_dir(&self, absolute: &str) -> bool {
        self.stat(absolute) == Ok(EntryKind::Dir)
    }

    /// True when the entry exists and is not a directory.
    pub fn is_file(&self, absolute: &str) -> bool {
        self.stat(absolute) == Ok(EntryKind::File)
    }

    /// Lists the entry names of a directory, sorted.
    pub fn list_dir(&self, absolute: &str) -> Result<Vec<String>, FsError> {
        let entries =
            std::fs::read_dir(self.resolve(absolute)).map_err(|e| FsError::from_io(&e))?;
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        Ok(names)
    }

    /// Reads an environment variable of the inspected session.
    pub fn env(&self, key: &str) -> Option<&str> {
        self.env
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    /// Runs a diagnostic command and captures its output.
    pub fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, CommandError> {
        self.runner.run(program, args, self.command_timeout)
    }

    /// Runs a command attached to the terminal. See
    /// [`CommandRunner::run_interactive`].
    pub fn run_interactive(
        &self,
        program: &str,
        args: &[&str],
    ) -> Result<Option<i32>, CommandError> {
        self.runner.run_interactive(program, args)
    }

    /// Looks a program up in `PATH`, returning its absolute path within the
    /// inspected system.
    pub fn find_program(&self, name: &str) -> Option<String> {
        let path = self.env("PATH").unwrap_or(DEFAULT_PATH);
        path.split(':')
            .filter(|dir| dir.starts_with('/'))
            .map(|dir| format!("{}/{}", dir.trim_end_matches('/'), name))
            .find(|candidate| self.is_file(candidate))
    }

    /// Looks a program up in the fixed system directories only, ignoring
    /// `PATH`. Use this for anything that runs with elevated rights or
    /// changes system state, so that a directory writable by the user's
    /// session cannot substitute the program.
    pub fn find_system_program(&self, name: &str) -> Option<String> {
        SYSTEM_PROGRAM_DIRS
            .iter()
            .map(|dir| format!("{dir}/{name}"))
            .find(|candidate| self.is_file(candidate))
    }

    /// The root of the inspected tree.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Fixture, MockRunner};

    #[test]
    fn resolves_paths_under_the_root() {
        let ctx = SystemContext::offline("/mnt/target");
        assert_eq!(
            ctx.resolve("/etc/os-release"),
            PathBuf::from("/mnt/target").join("etc/os-release")
        );
        assert_eq!(ctx.resolve("/"), PathBuf::from("/mnt/target"));
    }

    #[test]
    fn missing_files_are_not_found() {
        let fixture = Fixture::new();
        let ctx = fixture.context();
        assert_eq!(ctx.read_to_string("/nope"), Err(FsError::NotFound));
        assert!(!ctx.exists("/nope"));
    }

    #[test]
    fn reads_and_lists_fixture_content() {
        let fixture = Fixture::new()
            .file("/proc/sys/kernel/osrelease", "6.17.9-2-cachyos\n")
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .dir("/sys/kernel/iommu_groups/0");
        let ctx = fixture.context();
        assert_eq!(
            ctx.read_trimmed("/proc/sys/kernel/osrelease").as_deref(),
            Ok("6.17.9-2-cachyos")
        );
        assert_eq!(ctx.list_dir("/sys/class/tpm"), Ok(vec!["tpm0".to_string()]));
        assert!(ctx.is_dir("/sys/kernel/iommu_groups/0"));
        assert!(ctx.is_file("/sys/class/tpm/tpm0/tpm_version_major"));
    }

    #[test]
    fn offline_context_refuses_commands() {
        let ctx = SystemContext::offline("/mnt/target");
        assert!(ctx.is_offline());
        assert_eq!(ctx.run("uname", &["-r"]), Err(CommandError::Disabled));
        assert_eq!(
            ctx.run_interactive("systemctl", &["reboot"]),
            Err(CommandError::Disabled)
        );
    }

    #[test]
    fn finds_programs_through_path() {
        let fixture = Fixture::new()
            .file("/usr/bin/bootctl", "")
            .dir("/usr/bin/not-a-program");
        let ctx = fixture.context_with(MockRunner::new(), &[("PATH", "/usr/local/bin:/usr/bin")]);
        assert_eq!(
            ctx.find_program("bootctl").as_deref(),
            Some("/usr/bin/bootctl")
        );
        assert_eq!(ctx.find_program("efibootmgr"), None);
        assert_eq!(ctx.find_program("not-a-program"), None);
    }

    #[test]
    fn system_program_lookup_ignores_path() {
        let fixture = Fixture::new()
            .file("/home/u/bin/efibootmgr", "")
            .file("/usr/sbin/efibootmgr", "")
            .file("/home/u/bin/onlyhere", "");
        let ctx = fixture.context_with(MockRunner::new(), &[("PATH", "/home/u/bin")]);
        assert_eq!(
            ctx.find_program("efibootmgr").as_deref(),
            Some("/home/u/bin/efibootmgr")
        );
        assert_eq!(
            ctx.find_system_program("efibootmgr").as_deref(),
            Some("/usr/sbin/efibootmgr")
        );
        assert_eq!(ctx.find_system_program("onlyhere"), None);
    }

    #[test]
    fn empty_environment_variables_are_ignored() {
        let fixture = Fixture::new();
        let ctx = fixture.context_with(MockRunner::new(), &[("HOME", "")]);
        assert_eq!(ctx.env("HOME"), None);
    }

    #[test]
    fn system_runner_reports_missing_programs() {
        let result = SystemRunner.run(
            "tuxgate-test-program-that-does-not-exist",
            &[],
            Duration::from_secs(1),
        );
        assert_eq!(result, Err(CommandError::NotFound));
    }
}
