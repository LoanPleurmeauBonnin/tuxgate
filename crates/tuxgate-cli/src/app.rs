//! Shared state of a command invocation: configuration, the system being
//! inspected, the compatibility database and output settings.

use std::io::{IsTerminal, Write};

use tuxgate_compatibility::Compatibility;
use tuxgate_core::config::ColorMode;
use tuxgate_core::{Config, Paths, SystemContext};

use crate::cli::Cli;

/// An error to print before exiting with status 1.
#[derive(Debug)]
pub struct CliError(pub String);

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

macro_rules! cli_error_from {
    ($($source:ty),+ $(,)?) => {
        $(impl From<$source> for CliError {
            fn from(error: $source) -> Self {
                CliError(error.to_string())
            }
        })+
    };
}

cli_error_from!(
    tuxgate_core::CoreError,
    tuxgate_compatibility::CompatError,
    tuxgate_bridge::BridgeError,
    tuxgate_reporting::ReportError,
    std::io::Error,
    serde_json::Error,
);

/// Result type of every command.
pub type CliResult = Result<(), CliError>;

/// Everything a command needs.
#[derive(Debug)]
pub struct App {
    pub ctx: SystemContext,
    pub config: Config,
    pub compatibility: Compatibility,
    /// User directories; absent when HOME is unknown.
    pub paths: Option<Paths>,
    pub json: bool,
    pub color: bool,
}

impl App {
    /// Builds the application state from the command line.
    pub fn new(cli: &Cli) -> Result<Self, CliError> {
        let paths = Paths::from_process_env().ok();

        let config = match (&cli.config, &paths) {
            (Some(file), _) => {
                // An explicitly named file must exist.
                if !file.is_file() {
                    return Err(CliError(format!(
                        "configuration file {} does not exist",
                        file.display()
                    )));
                }
                Config::load(file)?
            }
            (None, Some(paths)) => Config::load(&paths.config_file())?,
            (None, None) => Config::default(),
        };

        tuxgate_diagnostics::default_registry().validate_disabled(&config.probes.disabled)?;

        let ctx = match &cli.root {
            Some(root) => {
                if !root.is_dir() {
                    return Err(CliError(format!(
                        "--root {} is not a directory",
                        root.display()
                    )));
                }
                SystemContext::offline(root)
            }
            None => SystemContext::host(),
        }
        .with_command_timeout(config.command_timeout());

        let color = !cli.json
            && !cli.no_color
            && match config.output.color {
                ColorMode::Always => true,
                ColorMode::Never => false,
                ColorMode::Auto => {
                    std::io::stdout().is_terminal()
                        && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
                }
            };

        Ok(Self {
            ctx,
            config,
            compatibility: Compatibility::builtin()?,
            paths,
            json: cli.json,
            color,
        })
    }

    /// The user directories, or an explanation of why they are unknown.
    pub fn require_paths(&self) -> Result<&Paths, CliError> {
        self.paths.as_ref().ok_or_else(|| {
            CliError("the user data directory is unknown because HOME is not set".to_string())
        })
    }
}

/// Writes to standard output. A closed pipe (`tuxgate doctor | head`) ends
/// the output quietly instead of raising an error.
pub fn emit(text: &str) -> CliResult {
    let mut stdout = std::io::stdout().lock();
    let result = stdout
        .write_all(text.as_bytes())
        .and_then(|()| {
            if text.ends_with('\n') {
                Ok(())
            } else {
                stdout.write_all(b"\n")
            }
        })
        .and_then(|()| stdout.flush());
    match result {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(()),
    }
}

/// Serialises a value as pretty JSON on standard output.
pub fn emit_json<T: serde::Serialize>(value: &T) -> CliResult {
    emit(&serde_json::to_string_pretty(value)?)
}
