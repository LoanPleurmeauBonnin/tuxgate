//! The user's own test results, kept locally.
//!
//! The database says what sources document. The history says what the user
//! observed on their machine. Comparing entries over time reveals
//! regressions; comparing the latest entry with the database reveals where
//! the documentation and reality have drifted apart.
//!
//! The file never leaves the machine.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tuxgate_core::time::is_iso_date;

use crate::{CompatError, Game, GameStatus};

/// Schema version of the history file.
pub const HISTORY_SCHEMA_VERSION: u32 = 1;

/// Longest accepted free-text note.
pub const MAX_NOTE_LENGTH: usize = 500;

/// What the user observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TestResult {
    /// The game started and was playable.
    Works,
    /// The game failed for a reason that is not an anti-cheat refusal.
    Broken,
    /// The anti-cheat or the vendor refused the system.
    Blocked,
}

impl TestResult {
    /// Short human label.
    pub fn label(self) -> &'static str {
        match self {
            TestResult::Works => "works",
            TestResult::Broken => "broken",
            TestResult::Blocked => "blocked",
        }
    }
}

/// One recorded observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryEntry {
    /// Game identifier in the database.
    pub game: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub result: TestResult,
    /// Kernel release at the time, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<String>,
    /// How the game was run, for example a Proton build. Free text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Version of Tuxgate that wrote the entry.
    pub tuxgate_version: String,
}

/// A change from working to not working.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Regression {
    pub game: String,
    pub last_working: HistoryEntry,
    pub first_failing: HistoryEntry,
}

/// A disagreement between the user's latest observation and the database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Divergence {
    pub game: String,
    pub message: String,
}

/// The local history file.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default, rename = "entry")]
    pub entries: Vec<HistoryEntry>,
}

fn default_schema() -> u32 {
    HISTORY_SCHEMA_VERSION
}

fn io_error(path: &Path, source: std::io::Error) -> CompatError {
    CompatError::Io {
        path: path.to_path_buf(),
        source,
    }
}

impl History {
    /// An empty history.
    pub fn new() -> Self {
        Self {
            schema_version: HISTORY_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }

    /// Parses history text.
    pub fn parse(text: &str) -> Result<Self, CompatError> {
        let history: History = toml::from_str(text).map_err(|e| CompatError::Parse {
            what: "history.toml",
            message: e.to_string(),
        })?;
        if history.schema_version != HISTORY_SCHEMA_VERSION {
            return Err(CompatError::Schema {
                what: "history.toml",
                found: history.schema_version,
                expected: HISTORY_SCHEMA_VERSION,
            });
        }
        for entry in &history.entries {
            validate_entry(entry)?;
        }
        Ok(history)
    }

    /// Loads the history, returning an empty one when the file is absent.
    pub fn load(path: &Path) -> Result<Self, CompatError> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::new()),
            Err(e) => Err(io_error(path, e)),
        }
    }

    /// Writes the history, creating its directory. The file is written
    /// next to the destination and renamed over it, so an interrupted write
    /// cannot leave a truncated history.
    pub fn save(&self, path: &Path) -> Result<(), CompatError> {
        let text = toml::to_string_pretty(self).map_err(|e| CompatError::History(e.to_string()))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
        }
        let temporary = path.with_extension("toml.tmp");
        std::fs::write(&temporary, text).map_err(|e| io_error(&temporary, e))?;
        std::fs::rename(&temporary, path).map_err(|e| io_error(path, e))
    }

    /// Appends an observation after validating it.
    pub fn record(&mut self, entry: HistoryEntry) -> Result<(), CompatError> {
        validate_entry(&entry)?;
        self.entries.push(entry);
        Ok(())
    }

    /// Entries for one game, oldest first.
    pub fn for_game(&self, game_id: &str) -> Vec<&HistoryEntry> {
        self.entries.iter().filter(|e| e.game == game_id).collect()
    }

    /// The most recent entry for a game.
    pub fn latest(&self, game_id: &str) -> Option<&HistoryEntry> {
        self.entries.iter().rev().find(|e| e.game == game_id)
    }

    /// The current regression for a game: it worked at some point and the
    /// latest observation says it no longer does.
    pub fn regression(&self, game_id: &str) -> Option<Regression> {
        let entries = self.for_game(game_id);
        let last_working = entries
            .iter()
            .rposition(|e| e.result == TestResult::Works)?;
        // Nothing after the last success means there is no regression, or
        // that it has been fixed since.
        let first_failing = entries.get(last_working + 1)?;
        Some(Regression {
            game: game_id.to_string(),
            last_working: entries[last_working].clone(),
            first_failing: (*first_failing).clone(),
        })
    }

    /// Current regressions across all games, in order of first appearance.
    pub fn regressions(&self) -> Vec<Regression> {
        let mut games: Vec<&str> = Vec::new();
        for entry in &self.entries {
            if !games.contains(&entry.game.as_str()) {
                games.push(&entry.game);
            }
        }
        games
            .into_iter()
            .filter_map(|game| self.regression(game))
            .collect()
    }

    /// Compares the latest observation for a game with the database.
    pub fn divergence(&self, game: &Game) -> Option<Divergence> {
        let latest = self.latest(&game.id)?;
        let message = match (game.status, latest.result) {
            (GameStatus::Blocked, TestResult::Works) => format!(
                "Your record of {} says the game works, but the database documents it as \
                 blocked. If your record is accurate and involved no circumvention, the \
                 database is out of date: please report it.",
                latest.date
            ),
            (GameStatus::ReportedWorking, TestResult::Broken | TestResult::Blocked) => format!(
                "Your record of {} says the game is {}, but the database lists it as reported \
                 working. This may be a regression worth reporting.",
                latest.date,
                latest.result.label()
            ),
            (GameStatus::ReportedBroken, TestResult::Works) => format!(
                "Your record of {} says the game works, but the database lists it as reported \
                 broken. The database may be out of date.",
                latest.date
            ),
            _ => return None,
        };
        Some(Divergence {
            game: game.id.clone(),
            message,
        })
    }
}

fn validate_entry(entry: &HistoryEntry) -> Result<(), CompatError> {
    if entry.game.trim().is_empty() {
        return Err(CompatError::History("an entry has no game".to_string()));
    }
    if !is_iso_date(&entry.date) {
        return Err(CompatError::History(format!(
            "'{}' is not a YYYY-MM-DD date",
            entry.date
        )));
    }
    if entry
        .note
        .as_deref()
        .is_some_and(|note| note.chars().count() > MAX_NOTE_LENGTH)
    {
        return Err(CompatError::History(format!(
            "the note is longer than {MAX_NOTE_LENGTH} characters"
        )));
    }
    // The file can be edited by hand, and its text is printed to the
    // terminal: refuse anything that could carry an escape sequence.
    let texts = [
        Some(entry.game.as_str()),
        entry.kernel.as_deref(),
        entry.runner.as_deref(),
        entry.note.as_deref(),
        Some(entry.tuxgate_version.as_str()),
    ];
    if texts
        .into_iter()
        .flatten()
        .any(|text| tuxgate_core::text::sanitize(text) != text)
    {
        return Err(CompatError::History(
            "an entry contains control characters".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Compatibility;

    fn entry(game: &str, date: &str, result: TestResult) -> HistoryEntry {
        HistoryEntry {
            game: game.to_string(),
            date: date.to_string(),
            result,
            kernel: Some("6.17.9-2-cachyos".to_string()),
            runner: None,
            note: None,
            tuxgate_version: "0.1.0".to_string(),
        }
    }

    fn history(entries: &[(&str, &str, TestResult)]) -> History {
        let mut history = History::new();
        for (game, date, result) in entries {
            history.record(entry(game, date, *result)).expect("record");
        }
        history
    }

    #[test]
    fn detects_a_regression() {
        let history = history(&[
            ("legends-of-runeterra", "2026-09-01", TestResult::Works),
            ("legends-of-runeterra", "2026-10-20", TestResult::Broken),
            ("legends-of-runeterra", "2026-10-25", TestResult::Broken),
        ]);
        let regression = history
            .regression("legends-of-runeterra")
            .expect("regression");
        assert_eq!(regression.last_working.date, "2026-09-01");
        assert_eq!(regression.first_failing.date, "2026-10-20");
        assert_eq!(history.regressions().len(), 1);
    }

    #[test]
    fn a_fixed_regression_is_not_reported() {
        let history = history(&[
            ("g", "2026-09-01", TestResult::Works),
            ("g", "2026-10-20", TestResult::Broken),
            ("g", "2026-11-02", TestResult::Works),
        ]);
        assert_eq!(history.regression("g"), None);
    }

    #[test]
    fn never_working_is_not_a_regression() {
        let history = history(&[
            ("valorant", "2026-09-01", TestResult::Blocked),
            ("valorant", "2026-10-01", TestResult::Blocked),
        ]);
        assert_eq!(history.regression("valorant"), None);
        assert_eq!(history.regression("unrecorded"), None);
    }

    #[test]
    fn regressions_are_tracked_per_game() {
        let history = history(&[
            ("a", "2026-01-01", TestResult::Works),
            ("b", "2026-01-02", TestResult::Works),
            ("a", "2026-02-01", TestResult::Blocked),
            ("b", "2026-02-02", TestResult::Works),
        ]);
        let regressions = history.regressions();
        assert_eq!(regressions.len(), 1);
        assert_eq!(regressions[0].game, "a");
        assert_eq!(
            history.latest("b").map(|e| e.date.as_str()),
            Some("2026-02-02")
        );
    }

    #[test]
    fn divergence_with_the_database() {
        let db = Compatibility::builtin().expect("database");
        let valorant = db.find("valorant").expect("valorant");

        let agrees = history(&[("valorant", "2026-11-01", TestResult::Blocked)]);
        assert_eq!(agrees.divergence(valorant), None);

        let disagrees = history(&[("valorant", "2026-11-01", TestResult::Works)]);
        let divergence = disagrees.divergence(valorant).expect("divergence");
        assert!(divergence.message.contains("no circumvention"));

        let empty = History::new();
        assert_eq!(empty.divergence(valorant), None);
    }

    #[test]
    fn rejects_invalid_entries() {
        let mut history = History::new();
        assert!(history
            .record(entry("g", "01/02/2026", TestResult::Works))
            .is_err());
        assert!(history
            .record(entry(" ", "2026-01-02", TestResult::Works))
            .is_err());
        let mut long = entry("g", "2026-01-02", TestResult::Works);
        long.note = Some("x".repeat(MAX_NOTE_LENGTH + 1));
        assert!(history.record(long).is_err());
        let mut escape = entry("g", "2026-01-02", TestResult::Works);
        escape.runner = Some("Proton\x1b[2J".to_string());
        assert!(history.record(escape).is_err());
        let mut newline = entry("g", "2026-01-02", TestResult::Works);
        newline.note = Some("first\nsecond".to_string());
        assert!(history.record(newline).is_err());
        assert!(history.entries.is_empty());
    }

    #[test]
    fn saves_and_loads_round_trip() {
        let dir = std::env::temp_dir().join(format!(
            "tuxgate-history-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        let path = dir.join("nested").join("history.toml");

        assert_eq!(History::load(&path).expect("missing file"), History::new());

        let mut original = history(&[("g", "2026-01-02", TestResult::Works)]);
        let mut second = entry("g", "2026-02-03", TestResult::Broken);
        second.runner = Some("Proton 10.0".to_string());
        second.note = Some("black screen after login".to_string());
        original.record(second).expect("record");
        original.save(&path).expect("save");

        let loaded = History::load(&path).expect("load");
        assert_eq!(loaded, original);
        assert!(!path.with_extension("toml.tmp").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_corrupt_or_future_files() {
        assert!(matches!(
            History::parse("schema_version = 9\n"),
            Err(CompatError::Schema { found: 9, .. })
        ));
        assert!(matches!(
            History::parse("[[entry]]\ngame = \"g\"\n"),
            Err(CompatError::Parse { .. })
        ));
        assert!(History::parse("").expect("empty").entries.is_empty());
    }
}
