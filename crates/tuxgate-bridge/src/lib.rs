//! Dual-boot support: find an existing Windows installation and, when the
//! user explicitly confirms, restart into it once.
//!
//! What this crate does not contain, by design: partitioning, formatting,
//! boot manager installation, firmware settings, permanent boot order
//! changes, or any write to the EFI System Partition.

pub mod efi_boot;
pub mod reboot;
pub mod windows;

pub use efi_boot::EfiBootEntry;
pub use reboot::{
    confirmation_matches, execute, plan_reboot, PlannedCommand, RebootMethod, RebootPlan,
    CONFIRMATION_PHRASE,
};
pub use windows::{detect_windows, WindowsDetection};

/// Errors raised when planning or performing a reboot into Windows.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BridgeError {
    #[error("rebooting is only possible on the running system, not on an offline tree")]
    Offline,

    #[error("no Windows installation was detected ({0})")]
    WindowsNotDetected(String),

    #[error("no supported way to boot Windows once was found: {0}")]
    NoSupportedMethod(String),

    #[error("'{program}' is required for this and is not installed (package {package})")]
    MissingTool {
        program: &'static str,
        package: &'static str,
    },

    #[error("'{command}' failed{}", exit_suffix(.code))]
    CommandFailed { command: String, code: Option<i32> },

    #[error("'{command}' could not be run: {reason}")]
    CommandNotRun { command: String, reason: String },

    #[error(
        "Windows was selected for the next boot, but the restart itself failed ({reason}). \
         The next restart will start Windows. To cancel that, run: sudo efibootmgr --delete-bootnext"
    )]
    RebootFailedAfterBootNext { reason: String },
}

fn exit_suffix(code: &Option<i32>) -> String {
    match code {
        Some(code) => format!(" with exit code {code}"),
        None => " (terminated by a signal)".to_string(),
    }
}
