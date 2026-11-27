//! Core building blocks shared by every Tuxgate crate.
//!
//! Nothing in this crate talks to the network, requires privileges or
//! modifies the system. All system access goes through [`SystemContext`],
//! which can be pointed at a fixture tree so that the logic is testable on
//! any platform.

pub mod config;
pub mod context;
pub mod efi;
pub mod error;
pub mod finding;
pub mod paths;
pub mod probe;
pub mod text;
pub mod time;
pub mod tools;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use config::Config;
pub use context::{CommandError, CommandOutput, CommandRunner, FsError, SystemContext};
pub use error::CoreError;
pub use finding::{Category, Evidence, EvidenceKind, Finding, Status};
pub use paths::Paths;
pub use probe::{Probe, ProbeRegistry};

/// Version of the Tuxgate workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Name used for configuration and data directories.
pub const APP_DIR: &str = "tuxgate";
