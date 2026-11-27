//! Local technical reports.
//!
//! A report gathers the diagnostics, the readiness view, the Windows
//! detection and the games database into one document that can be rendered
//! as text, Markdown or JSON. Reports are written to local files only: this
//! crate has no way to send anything anywhere.

pub mod anonymize;
pub mod render;

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tuxgate_bridge::WindowsDetection;
use tuxgate_compatibility::{Compatibility, GameStatus};
use tuxgate_core::{Finding, SystemContext};
use tuxgate_diagnostics::readiness::{attested_boot, Readiness};

pub use anonymize::Anonymizer;
pub use render::{render_json, render_markdown, render_text, TextOptions};

/// Schema version of the JSON report.
pub const REPORT_SCHEMA_VERSION: u32 = 1;

/// Printed at the end of every report.
pub const REPORT_DISCLAIMER: &str =
    "Tuxgate is an independent project. It is not affiliated with, \
     endorsed by or sponsored by Riot Games or CachyOS. It does not bypass, emulate or \
     interact with any anti-cheat. This report was produced locally and has not been sent \
     anywhere.";

/// Errors raised when writing a report.
#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("{0} already exists; choose another name or pass --force to overwrite it")]
    Exists(PathBuf),

    #[error("cannot write {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("cannot serialise the report: {0}")]
    Serialise(String),
}

/// Output format of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Markdown,
    Json,
}

/// A game as it appears in a report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameSummary {
    pub id: String,
    pub name: String,
    pub status: GameStatus,
    pub status_label: &'static str,
    pub summary: String,
}

/// Everything Tuxgate knows about the system at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub tuxgate_version: &'static str,
    /// UTC time of generation, ISO 8601.
    pub generated_at: String,
    /// True when personal identifiers were removed.
    pub anonymized: bool,
    /// True when an offline tree was inspected instead of the running system.
    pub offline: bool,
    pub findings: Vec<Finding>,
    pub readiness: Readiness,
    pub windows: WindowsDetection,
    /// Date of the games database.
    pub games_updated: String,
    pub games: Vec<GameSummary>,
    pub disclaimer: &'static str,
}

/// Parameters of a report collection.
#[derive(Debug, Clone)]
pub struct CollectOptions<'a> {
    /// Probe identifiers to skip.
    pub disabled_probes: &'a [String],
    /// Remove personal identifiers.
    pub anonymize: bool,
    /// Timestamp to record.
    pub generated_at: String,
}

impl Report {
    /// Inspects the system and assembles a report. Read-only.
    pub fn collect(
        ctx: &SystemContext,
        compatibility: &Compatibility,
        options: &CollectOptions<'_>,
    ) -> Self {
        let mut findings = tuxgate_diagnostics::run_all(ctx, options.disabled_probes);
        let mut windows = tuxgate_bridge::detect_windows(ctx);

        if options.anonymize {
            let anonymizer = Anonymizer::from_context(ctx);
            anonymizer.scrub_findings(&mut findings);
            anonymizer.scrub_windows(&mut windows);
        }

        // Derived after scrubbing, so nothing unscrubbed can reach it.
        let readiness = attested_boot(&findings);

        let games = compatibility
            .games
            .iter()
            .map(|game| GameSummary {
                id: game.id.clone(),
                name: game.name.clone(),
                status: game.status,
                status_label: game.status.label(),
                summary: game.summary.clone(),
            })
            .collect();

        Self {
            schema_version: REPORT_SCHEMA_VERSION,
            tuxgate_version: tuxgate_core::VERSION,
            generated_at: options.generated_at.clone(),
            anonymized: options.anonymize,
            offline: ctx.is_offline(),
            findings,
            readiness,
            windows,
            games_updated: compatibility.updated.clone(),
            games,
            disclaimer: REPORT_DISCLAIMER,
        }
    }

    /// Renders the report without colour, with evidence.
    pub fn render(&self, format: Format) -> Result<String, ReportError> {
        match format {
            Format::Text => Ok(render_text(
                self,
                &TextOptions {
                    color: false,
                    evidence: true,
                },
            )),
            Format::Markdown => Ok(render_markdown(self)),
            Format::Json => render_json(self),
        }
    }
}

/// Writes a report to a local file.
///
/// An existing file is never overwritten unless `force` is set. On Unix the
/// file is created readable by its owner only, since even an anonymised
/// report describes the machine.
pub fn write_report(path: &Path, content: &str, force: bool) -> Result<(), ReportError> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if force {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options.open(path).map_err(|source| {
        if source.kind() == std::io::ErrorKind::AlreadyExists {
            ReportError::Exists(path.to_path_buf())
        } else {
            ReportError::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    })?;
    file.write_all(content.as_bytes())
        .map_err(|source| ReportError::Io {
            path: path.to_path_buf(),
            source,
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tuxgate_core::testing::scenarios;

    pub(crate) fn sample(anonymize: bool) -> Report {
        let scenario = scenarios::cachyos_desktop();
        let compatibility = Compatibility::builtin().expect("database");
        Report::collect(
            &scenario.context(),
            &compatibility,
            &CollectOptions {
                disabled_probes: &[],
                anonymize,
                generated_at: "2026-11-28T10:00:00Z".to_string(),
            },
        )
    }

    #[test]
    fn collects_every_section() {
        let report = sample(true);
        assert_eq!(report.schema_version, REPORT_SCHEMA_VERSION);
        assert!(report.anonymized);
        assert!(!report.offline);
        assert!(report.findings.len() > 20);
        assert_eq!(report.readiness.total, 8);
        assert_eq!(report.windows.status, tuxgate_core::Status::Detected);
        assert!(report.games.iter().any(|g| g.id == "valorant"));
    }

    #[test]
    fn anonymised_report_contains_no_user_path() {
        let report = sample(true);
        for format in [Format::Text, Format::Markdown, Format::Json] {
            let text = report.render(format).expect("render");
            assert!(
                !text.contains("/home/ada"),
                "{format:?} leaks the home path"
            );
            assert!(!text.contains("ada/"), "{format:?} leaks the user name");
        }
    }

    #[test]
    fn raw_report_keeps_paths_and_says_so() {
        let report = sample(false);
        assert!(!report.anonymized);
        let text = report.render(Format::Text).expect("render");
        assert!(text.contains("/home/ada/.local/share/Steam"));
        assert!(text.contains("not anonymised"));
    }

    #[test]
    fn disabled_probes_are_absent_from_the_report() {
        let scenario = scenarios::cachyos_desktop();
        let compatibility = Compatibility::builtin().expect("database");
        let disabled = vec!["tools".to_string(), "proton".to_string()];
        let report = Report::collect(
            &scenario.context(),
            &compatibility,
            &CollectOptions {
                disabled_probes: &disabled,
                anonymize: true,
                generated_at: "2026-11-28T10:00:00Z".to_string(),
            },
        );
        assert!(report.findings.iter().all(|f| !f.id.starts_with("tools.")));
        assert!(report.findings.iter().all(|f| f.id != "gaming.proton"));
    }

    #[test]
    fn refuses_to_overwrite_without_force() {
        let dir = std::env::temp_dir().join(format!(
            "tuxgate-report-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("report.txt");

        write_report(&path, "first", false).expect("first write");
        assert!(matches!(
            write_report(&path, "second", false),
            Err(ReportError::Exists(_))
        ));
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "first");

        write_report(&path, "third", true).expect("forced write");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "third");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .expect("metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writing_into_a_missing_directory_is_an_io_error() {
        let path = std::env::temp_dir()
            .join("tuxgate-missing-directory-for-test")
            .join("report.txt");
        assert!(matches!(
            write_report(&path, "x", false),
            Err(ReportError::Io { .. })
        ));
    }
}
