//! Error type for the core crate.

use std::path::PathBuf;

/// Errors raised by core services.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    /// A configuration file exists but cannot be parsed or is invalid.
    #[error("invalid configuration in {path}: {message}")]
    Config { path: PathBuf, message: String },

    /// A file could not be read or written.
    #[error("cannot access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Two probes were registered under the same identifier.
    #[error("probe '{0}' is registered twice")]
    DuplicateProbe(String),

    /// A probe identifier is not known to the registry.
    #[error("unknown probe '{name}' (known probes: {known})")]
    UnknownProbe { name: String, known: String },

    /// The user directories cannot be determined (no HOME).
    #[error("cannot determine the user directories: HOME is not set")]
    NoHome,
}
