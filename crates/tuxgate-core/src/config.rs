//! User configuration, stored as TOML.
//!
//! A missing file means defaults. An invalid file is an error: silently
//! ignoring a typo would leave the user believing a setting is active.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// When to colour terminal output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    /// Colour when writing to a terminal and `NO_COLOR` is unset.
    #[default]
    Auto,
    Always,
    Never,
}

/// `[output]` section.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutputConfig {
    pub color: ColorMode,
}

/// `[report]` section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReportConfig {
    /// Remove user names, home paths and hardware identifiers from reports.
    pub anonymize: bool,
}

impl Default for ReportConfig {
    fn default() -> Self {
        Self { anonymize: true }
    }
}

/// `[probes]` section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProbesConfig {
    /// Identifiers of probes to skip.
    pub disabled: Vec<String>,
    /// Time limit for each diagnostic command, in seconds (1 to 60).
    pub command_timeout_secs: u64,
}

impl Default for ProbesConfig {
    fn default() -> Self {
        Self {
            disabled: Vec::new(),
            command_timeout_secs: 5,
        }
    }
}

/// The whole configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub output: OutputConfig,
    pub report: ReportConfig,
    pub probes: ProbesConfig,
}

impl Config {
    /// Parses and validates configuration text. `origin` is only used in
    /// error messages.
    pub fn parse(text: &str, origin: &Path) -> Result<Self, CoreError> {
        let config: Config = toml::from_str(text).map_err(|e| CoreError::Config {
            path: origin.to_path_buf(),
            message: e.to_string(),
        })?;
        config.validate(origin)?;
        Ok(config)
    }

    /// Loads the configuration, returning defaults when the file is absent.
    pub fn load(path: &Path) -> Result<Self, CoreError> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text, path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(CoreError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    fn validate(&self, origin: &Path) -> Result<(), CoreError> {
        if !(1..=60).contains(&self.probes.command_timeout_secs) {
            return Err(CoreError::Config {
                path: origin.to_path_buf(),
                message: format!(
                    "probes.command_timeout_secs must be between 1 and 60, got {}",
                    self.probes.command_timeout_secs
                ),
            });
        }
        Ok(())
    }

    /// The command time limit as a duration.
    pub fn command_timeout(&self) -> Duration {
        Duration::from_secs(self.probes.command_timeout_secs)
    }

    /// The default configuration as commented TOML, for documentation.
    pub fn example() -> &'static str {
        "\
# Tuxgate configuration. Every key is optional; the values below are the defaults.

[output]
# \"auto\", \"always\" or \"never\"
color = \"auto\"

[report]
# Strip user names, home paths and hardware identifiers from reports.
anonymize = true

[probes]
# Probe identifiers to skip, for example [\"wine\", \"vulkan\"].
disabled = []
# Time limit for each diagnostic command, in seconds (1 to 60).
command_timeout_secs = 5
"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn origin() -> PathBuf {
        PathBuf::from("config.toml")
    }

    #[test]
    fn empty_text_gives_defaults() {
        let config = Config::parse("", &origin()).expect("parse");
        assert_eq!(config, Config::default());
        assert!(config.report.anonymize);
        assert_eq!(config.command_timeout(), Duration::from_secs(5));
    }

    #[test]
    fn example_matches_defaults() {
        let config = Config::parse(Config::example(), &origin()).expect("parse");
        assert_eq!(config, Config::default());
    }

    #[test]
    fn partial_sections_keep_other_defaults() {
        let config = Config::parse(
            "[probes]\ndisabled = [\"wine\"]\n\n[output]\ncolor = \"never\"\n",
            &origin(),
        )
        .expect("parse");
        assert_eq!(config.probes.disabled, vec!["wine".to_string()]);
        assert_eq!(config.probes.command_timeout_secs, 5);
        assert_eq!(config.output.color, ColorMode::Never);
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let error = Config::parse("[report]\nanonymise = false\n", &origin()).expect_err("typo");
        assert!(matches!(error, CoreError::Config { .. }));
        assert!(error.to_string().contains("anonymise"));
    }

    #[test]
    fn out_of_range_timeout_is_rejected() {
        for value in ["0", "61"] {
            let text = format!("[probes]\ncommand_timeout_secs = {value}\n");
            assert!(matches!(
                Config::parse(&text, &origin()),
                Err(CoreError::Config { .. })
            ));
        }
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = std::env::temp_dir().join("tuxgate-config-that-does-not-exist.toml");
        assert_eq!(Config::load(&path).expect("load"), Config::default());
    }
}
