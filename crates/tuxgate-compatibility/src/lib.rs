//! Compatibility database of Riot Games titles on Linux.
//!
//! The database and the source register are TOML files embedded at build
//! time. Every status is documented from sources and cites them; nothing in
//! the database was tested by this project. Validation runs in the unit
//! tests, so an inconsistent edit fails the build pipeline.

pub mod history;

use serde::{Deserialize, Serialize};
use tuxgate_core::time::is_iso_date;
use tuxgate_core::Status;

const GAMES_TOML: &str = include_str!("../../../data/games.toml");
const SOURCES_TOML: &str = include_str!("../../../data/sources.toml");

/// Schema version this build understands, for both data files.
pub const SCHEMA_VERSION: u32 = 1;

/// Errors raised by the compatibility crate.
#[derive(Debug, thiserror::Error)]
pub enum CompatError {
    #[error("cannot parse {what}: {message}")]
    Parse { what: &'static str, message: String },

    #[error("{what} uses schema version {found}, this build understands version {expected}")]
    Schema {
        what: &'static str,
        found: u32,
        expected: u32,
    },

    #[error("the compatibility data is inconsistent:\n  - {}", .0.join("\n  - "))]
    Invalid(Vec<String>),

    #[error("unknown game '{query}' (known games: {known})")]
    UnknownGame { query: String, known: String },

    #[error("cannot access {path}: {source}")]
    Io {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("{0}")]
    History(String),
}

/// How reliable a source is. See `RESEARCH.md`, section 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Grade {
    /// Primary source, read directly.
    #[serde(rename = "A")]
    Primary,
    /// Primary source that could not be read directly.
    #[serde(rename = "A-")]
    PrimaryUnread,
    /// Reputable secondary source.
    #[serde(rename = "B")]
    Secondary,
    /// Community source.
    #[serde(rename = "C")]
    Community,
}

impl Grade {
    /// The letter used in the documentation.
    pub fn label(self) -> &'static str {
        match self {
            Grade::Primary => "A",
            Grade::PrimaryUnread => "A-",
            Grade::Secondary => "B",
            Grade::Community => "C",
        }
    }

    /// True for sources strong enough to support a "blocked" status.
    pub fn is_authoritative(self) -> bool {
        !matches!(self, Grade::Community)
    }
}

/// One entry of the source register.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub publisher: String,
    pub title: String,
    pub url: String,
    /// Publication or last-update date, when the source shows one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    pub grade: Grade,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourcesFile {
    schema_version: u32,
    accessed: String,
    #[serde(rename = "source")]
    sources: Vec<Source>,
}

/// Where the title runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    Pc,
    Mobile,
}

/// Documented state of a title on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameStatus {
    /// An external requirement prevents the game from running.
    Blocked,
    /// Community reports say it runs; not verified by this project.
    ReportedWorking,
    /// Community reports say it does not run.
    ReportedBroken,
    /// Community reports disagree or changed recently.
    MixedReports,
    /// Not a desktop title.
    NotApplicable,
    /// No usable information.
    Unknown,
}

impl GameStatus {
    /// Short human label.
    pub fn label(self) -> &'static str {
        match self {
            GameStatus::Blocked => "blocked by an external requirement",
            GameStatus::ReportedWorking => "reported working (not verified)",
            GameStatus::ReportedBroken => "reported broken (not verified)",
            GameStatus::MixedReports => "mixed reports (not verified)",
            GameStatus::NotApplicable => "not applicable",
            GameStatus::Unknown => "unknown",
        }
    }

    /// The generic status this corresponds to. Community reports map to
    /// "unverifiable" because this project has verified none of them.
    pub fn as_status(self) -> Status {
        match self {
            GameStatus::Blocked => Status::BlockedExternal,
            GameStatus::NotApplicable => Status::NotApplicable,
            GameStatus::ReportedWorking
            | GameStatus::ReportedBroken
            | GameStatus::MixedReports
            | GameStatus::Unknown => Status::Unverifiable,
        }
    }
}

/// What a status rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Basis {
    /// Stated by a primary or reputable secondary source.
    Documented,
    /// Follows from documented facts but is not stated as such.
    Inferred,
    /// Community reports only.
    Community,
}

impl Basis {
    /// Short human label.
    pub fn label(self) -> &'static str {
        match self {
            Basis::Documented => "documented by sources",
            Basis::Inferred => "inferred from documented facts",
            Basis::Community => "community reports only",
        }
    }
}

/// A claim and the source it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRef {
    /// Identifier in the source register.
    pub source: String,
    pub claim: String,
}

/// One title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub platform: Platform,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anti_cheat: Option<String>,
    pub status: GameStatus,
    pub basis: Basis,
    pub summary: String,
    #[serde(default)]
    pub details: Vec<String>,
    /// Legitimate ways to play today.
    #[serde(default)]
    pub ways_to_play: Vec<String>,
    #[serde(default)]
    pub evidence: Vec<EvidenceRef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GamesFile {
    schema_version: u32,
    updated: String,
    #[serde(rename = "game")]
    games: Vec<Game>,
}

/// The games database together with its source register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compatibility {
    /// Date of the last database update.
    pub updated: String,
    /// Date the sources were last consulted.
    pub sources_accessed: String,
    pub games: Vec<Game>,
    pub sources: Vec<Source>,
}

fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !text.starts_with('-')
        && !text.ends_with('-')
}

impl Compatibility {
    /// Parses and validates both data files.
    pub fn parse(games_toml: &str, sources_toml: &str) -> Result<Self, CompatError> {
        let games: GamesFile = toml::from_str(games_toml).map_err(|e| CompatError::Parse {
            what: "games.toml",
            message: e.to_string(),
        })?;
        let sources: SourcesFile =
            toml::from_str(sources_toml).map_err(|e| CompatError::Parse {
                what: "sources.toml",
                message: e.to_string(),
            })?;
        for (what, found) in [
            ("games.toml", games.schema_version),
            ("sources.toml", sources.schema_version),
        ] {
            if found != SCHEMA_VERSION {
                return Err(CompatError::Schema {
                    what,
                    found,
                    expected: SCHEMA_VERSION,
                });
            }
        }

        let compatibility = Self {
            updated: games.updated,
            sources_accessed: sources.accessed,
            games: games.games,
            sources: sources.sources,
        };
        let problems = compatibility.problems();
        if problems.is_empty() {
            Ok(compatibility)
        } else {
            Err(CompatError::Invalid(problems))
        }
    }

    /// The database shipped with this build.
    pub fn builtin() -> Result<Self, CompatError> {
        Self::parse(GAMES_TOML, SOURCES_TOML)
    }

    /// Looks a source up by identifier.
    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    /// Finds a game by identifier, alias or name, ignoring case.
    pub fn find(&self, query: &str) -> Option<&Game> {
        let query = query.trim().to_lowercase();
        self.games.iter().find(|game| {
            game.id == query
                || game.name.to_lowercase() == query
                || game
                    .aliases
                    .iter()
                    .any(|alias| alias.to_lowercase() == query)
        })
    }

    /// Like [`Compatibility::find`], with an error listing the known games.
    pub fn require(&self, query: &str) -> Result<&Game, CompatError> {
        self.find(query).ok_or_else(|| CompatError::UnknownGame {
            query: query.to_string(),
            known: self
                .games
                .iter()
                .map(|g| g.id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        })
    }

    /// Every inconsistency in the data. Empty when the data is sound.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();

        if !is_iso_date(&self.updated) {
            problems.push(format!(
                "games.toml: updated '{}' is not a date",
                self.updated
            ));
        }
        if !is_iso_date(&self.sources_accessed) {
            problems.push(format!(
                "sources.toml: accessed '{}' is not a date",
                self.sources_accessed
            ));
        }

        let mut seen_sources = Vec::new();
        for source in &self.sources {
            if seen_sources.contains(&&source.id) {
                problems.push(format!("source {} is defined twice", source.id));
            }
            seen_sources.push(&source.id);
            if !source.url.starts_with("https://") {
                problems.push(format!("source {} has a non-https URL", source.id));
            }
            if let Some(date) = &source.date {
                if !is_iso_date(date) {
                    problems.push(format!("source {} has an invalid date '{date}'", source.id));
                }
            }
            if source.title.trim().is_empty() || source.publisher.trim().is_empty() {
                problems.push(format!("source {} lacks a title or publisher", source.id));
            }
        }

        let mut seen_names: Vec<String> = Vec::new();
        for game in &self.games {
            if !is_slug(&game.id) {
                problems.push(format!("game id '{}' is not a lowercase slug", game.id));
            }
            for name in std::iter::once(&game.id).chain(&game.aliases) {
                let lowered = name.to_lowercase();
                if seen_names.contains(&lowered) {
                    problems.push(format!("'{name}' identifies more than one game"));
                }
                seen_names.push(lowered);
            }
            if game.summary.trim().is_empty() {
                problems.push(format!("game {} has no summary", game.id));
            }

            let grades: Vec<Grade> = game
                .evidence
                .iter()
                .filter_map(|evidence| match self.source(&evidence.source) {
                    Some(source) => Some(source.grade),
                    None => {
                        problems.push(format!(
                            "game {} cites unknown source {}",
                            game.id, evidence.source
                        ));
                        None
                    }
                })
                .collect();

            if game.evidence.iter().any(|e| e.claim.trim().is_empty()) {
                problems.push(format!("game {} has evidence without a claim", game.id));
            }
            if game.status != GameStatus::NotApplicable
                && game.status != GameStatus::Unknown
                && game.evidence.is_empty()
            {
                problems.push(format!("game {} has a status but cites no source", game.id));
            }
            // A claim that a vendor blocks a game must rest on more than
            // forum posts.
            if game.status == GameStatus::Blocked {
                if !grades.iter().any(|g| g.is_authoritative()) {
                    problems.push(format!(
                        "game {} is 'blocked' without a primary or secondary source",
                        game.id
                    ));
                }
                if game.basis == Basis::Community {
                    problems.push(format!(
                        "game {} is 'blocked' on community reports only",
                        game.id
                    ));
                }
                if game.ways_to_play.is_empty() {
                    problems.push(format!(
                        "game {} is 'blocked' but lists no legitimate way to play",
                        game.id
                    ));
                }
            }
            // The converse: nothing may be presented as documented when only
            // community sources support it.
            if game.basis == Basis::Documented
                && !grades.is_empty()
                && !grades.iter().any(|g| g.is_authoritative())
            {
                problems.push(format!(
                    "game {} claims a documented basis with community sources only",
                    game.id
                ));
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin() -> Compatibility {
        Compatibility::builtin().expect("the shipped database must be valid")
    }

    const MINIMAL_SOURCES: &str = r#"
schema_version = 1
accessed = "2026-11-28"

[[source]]
id = "P1"
publisher = "Vendor"
title = "Official page"
url = "https://example.org/official"
date = "2026-01-01"
grade = "A"

[[source]]
id = "C1"
publisher = "Forum"
title = "A thread"
url = "https://example.org/thread"
grade = "C"
"#;

    fn games(body: &str) -> String {
        format!("schema_version = 1\nupdated = \"2026-11-28\"\n{body}")
    }

    fn problems_of(body: &str) -> Vec<String> {
        match Compatibility::parse(&games(body), MINIMAL_SOURCES) {
            Ok(_) => Vec::new(),
            Err(CompatError::Invalid(problems)) => problems,
            Err(other) => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn shipped_database_is_valid() {
        let db = builtin();
        assert!(db.problems().is_empty());
        assert!(db.games.len() >= 6);
        assert!(db.sources.len() >= 30);
    }

    #[test]
    fn vanguard_titles_are_blocked_never_working() {
        let db = builtin();
        for id in ["valorant", "league-of-legends", "teamfight-tactics", "2xko"] {
            let game = db.find(id).expect(id);
            assert_eq!(game.status, GameStatus::Blocked, "{id}");
            assert_eq!(game.status.as_status(), Status::BlockedExternal);
            assert!(
                game.anti_cheat
                    .as_deref()
                    .is_some_and(|a| a.contains("Vanguard")),
                "{id} must name Vanguard"
            );
        }
    }

    #[test]
    fn no_game_is_presented_as_verified_working() {
        // The project has tested nothing, so no status may map to a
        // positive "detected".
        for game in &builtin().games {
            assert_ne!(game.status.as_status(), Status::Detected, "{}", game.id);
        }
        assert!(GameStatus::ReportedWorking.label().contains("not verified"));
    }

    #[test]
    fn finds_games_by_id_alias_and_name() {
        let db = builtin();
        assert_eq!(db.find("valorant").map(|g| g.id.as_str()), Some("valorant"));
        assert_eq!(
            db.find("LoL").map(|g| g.id.as_str()),
            Some("league-of-legends")
        );
        assert_eq!(
            db.find(" TFT ").map(|g| g.id.as_str()),
            Some("teamfight-tactics")
        );
        assert_eq!(
            db.find("Legends of Runeterra").map(|g| g.id.as_str()),
            Some("legends-of-runeterra")
        );
        assert!(db.find("minecraft").is_none());
    }

    #[test]
    fn unknown_game_error_lists_known_games() {
        let error = builtin().require("minecraft").expect_err("unknown");
        let message = error.to_string();
        assert!(message.contains("minecraft"));
        assert!(message.contains("valorant"));
    }

    #[test]
    fn every_cited_source_exists_and_is_https() {
        let db = builtin();
        for game in &db.games {
            for evidence in &game.evidence {
                let source = db.source(&evidence.source).expect("cited source");
                assert!(source.url.starts_with("https://"));
            }
        }
    }

    #[test]
    fn rejects_unknown_sources() {
        let problems = problems_of(
            r#"
[[game]]
id = "g"
name = "G"
platform = "pc"
status = "reported-working"
basis = "community"
summary = "s"
[[game.evidence]]
source = "NOPE"
claim = "c"
"#,
        );
        assert!(problems.iter().any(|p| p.contains("unknown source NOPE")));
    }

    #[test]
    fn rejects_blocked_on_community_evidence() {
        let problems = problems_of(
            r#"
[[game]]
id = "g"
name = "G"
platform = "pc"
status = "blocked"
basis = "documented"
summary = "s"
ways_to_play = ["dual boot"]
[[game.evidence]]
source = "C1"
claim = "someone said so"
"#,
        );
        assert!(problems
            .iter()
            .any(|p| p.contains("without a primary or secondary source")));
        assert!(problems
            .iter()
            .any(|p| p.contains("documented basis with community sources only")));
    }

    #[test]
    fn rejects_status_without_evidence_and_duplicate_names() {
        let problems = problems_of(
            r#"
[[game]]
id = "g"
name = "G"
aliases = ["x"]
platform = "pc"
status = "reported-broken"
basis = "community"
summary = "s"

[[game]]
id = "x"
name = "X"
platform = "mobile"
status = "not-applicable"
basis = "documented"
summary = "s"
"#,
        );
        assert!(problems.iter().any(|p| p.contains("cites no source")));
        assert!(problems.iter().any(|p| p.contains("more than one game")));
    }

    #[test]
    fn rejects_bad_ids_and_dates() {
        let text = "schema_version = 1\nupdated = \"yesterday\"\n[[game]]\nid = \"Bad Id\"\nname = \"B\"\nplatform = \"pc\"\nstatus = \"unknown\"\nbasis = \"community\"\nsummary = \"s\"\n";
        let Err(CompatError::Invalid(problems)) = Compatibility::parse(text, MINIMAL_SOURCES)
        else {
            panic!("expected invalid data");
        };
        assert!(problems.iter().any(|p| p.contains("not a date")));
        assert!(problems.iter().any(|p| p.contains("not a lowercase slug")));
    }

    #[test]
    fn rejects_unknown_fields_and_schema_versions() {
        let unknown_field = games("[[game]]\nid = \"g\"\nname = \"G\"\nplatform = \"pc\"\nstatus = \"unknown\"\nbasis = \"community\"\nsummary = \"s\"\ntested = true\n");
        assert!(matches!(
            Compatibility::parse(&unknown_field, MINIMAL_SOURCES),
            Err(CompatError::Parse {
                what: "games.toml",
                ..
            })
        ));

        let future = "schema_version = 2\nupdated = \"2026-11-28\"\ngame = []\n";
        assert!(matches!(
            Compatibility::parse(future, MINIMAL_SOURCES),
            Err(CompatError::Schema { found: 2, .. })
        ));
    }

    #[test]
    fn grades_round_trip() {
        for (text, grade) in [
            ("A", Grade::Primary),
            ("A-", Grade::PrimaryUnread),
            ("B", Grade::Secondary),
            ("C", Grade::Community),
        ] {
            assert_eq!(grade.label(), text);
        }
        assert!(Grade::PrimaryUnread.is_authoritative());
        assert!(!Grade::Community.is_authoritative());
    }
}
