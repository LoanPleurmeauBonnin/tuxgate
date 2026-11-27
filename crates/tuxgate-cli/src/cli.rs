//! Command-line grammar.
//!
//! There is deliberately no command to install, enable or configure
//! Vanguard: no such thing is possible on Linux.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

const ABOUT: &str = "Unofficial companion for Riot Games titles on Linux";

const LONG_ABOUT: &str = "\
Tuxgate diagnoses your Linux system, documents which Riot Games titles can run on it and why, \
and helps with dual boot.

It does NOT install, emulate, bypass or interact with Riot Vanguard or any other anti-cheat. \
Vanguard has no Linux version; nothing in this program changes that.

Tuxgate is an independent project, not affiliated with Riot Games or CachyOS.";

const AFTER_HELP: &str = "\
Tuxgate never sends data anywhere and never needs administrator rights, except for the single \
confirmed step of `tuxgate windows reboot` on systems without systemd-boot.

Documentation: README.md, RESEARCH.md and SECURITY.md in the project repository.";

/// Top-level arguments.
#[derive(Debug, Parser)]
#[command(
    name = "tuxgate",
    version,
    about = ABOUT,
    long_about = LONG_ABOUT,
    after_help = AFTER_HELP,
    propagate_version = true
)]
pub struct Cli {
    /// Print machine-readable JSON instead of text
    #[arg(long, global = true)]
    pub json: bool,

    /// Disable coloured output
    #[arg(long, global = true)]
    pub no_color: bool,

    /// Inspect a system tree mounted at DIR instead of the running system
    /// (no command is executed in this mode)
    #[arg(long, global = true, value_name = "DIR")]
    pub root: Option<PathBuf>,

    /// Use FILE instead of ~/.config/tuxgate/config.toml
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

/// Subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run every diagnostic and show the full result
    Doctor {
        /// Also show the files read and commands run for each finding
        #[arg(long, short)]
        verbose: bool,
    },

    /// Show a short overview of the system
    Status,

    /// List Riot titles and their documented status, or manage your own test records
    Games {
        #[command(subcommand)]
        action: Option<GamesAction>,
    },

    /// Explain in detail whether a title can run on this system
    Check {
        /// Title identifier, alias or name (see `tuxgate games`)
        game: String,
    },

    /// Produce a local technical report (printed unless --output is given)
    Report {
        /// Output format
        #[arg(long, value_enum, default_value_t = FormatArg::Text)]
        format: FormatArg,

        /// Write the report to FILE instead of printing it
        #[arg(long, short, value_name = "FILE")]
        output: Option<PathBuf>,

        /// Keep user paths and identifiers in the report
        #[arg(long, conflicts_with = "anonymize")]
        no_anonymize: bool,

        /// Remove user paths and identifiers even if the configuration disables it
        #[arg(long)]
        anonymize: bool,

        /// Overwrite FILE if it exists
        #[arg(long, requires = "output")]
        force: bool,
    },

    /// Detect Windows, or restart into it once
    Windows {
        #[command(subcommand)]
        action: WindowsAction,
    },

    /// List the sources behind the compatibility database
    Sources,

    /// List the diagnostic probes and whether they are enabled
    Probes,

    /// Print a shell completion script
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },

    /// Print the manual page in roff format
    #[command(hide = true)]
    Man,
}

/// `tuxgate games` actions.
#[derive(Debug, Subcommand)]
pub enum GamesAction {
    /// List titles and their documented status (the default)
    List,

    /// Show your recorded test results and any regression
    History {
        /// Restrict to one title
        game: Option<String>,
    },

    /// Record what you observed when you tried a title
    Record {
        /// Title identifier, alias or name
        game: String,

        /// What happened
        #[arg(long, value_enum)]
        result: ResultArg,

        /// How the game was run, for example "Proton 10.0"
        #[arg(long, value_name = "TEXT")]
        runner: Option<String>,

        /// Free-text note (500 characters at most)
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
}

/// `tuxgate windows` actions.
#[derive(Debug, Subcommand)]
pub enum WindowsAction {
    /// Look for an existing Windows installation (read-only)
    Detect,

    /// Restart into Windows once, after showing the plan and asking for confirmation
    Reboot {
        /// Show what would be done and stop
        #[arg(long)]
        dry_run: bool,
    },
}

/// Report formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatArg {
    Text,
    Markdown,
    Json,
}

/// Test outcomes accepted by `games record`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ResultArg {
    /// The game started and was playable
    Works,
    /// The game failed, but not because of an anti-cheat refusal
    Broken,
    /// The anti-cheat or the vendor refused the system
    Blocked,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn grammar_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn no_command_pretends_to_set_up_vanguard() {
        let command = Cli::command();
        let mut names = Vec::new();
        fn collect(command: &clap::Command, names: &mut Vec<String>) {
            for sub in command.get_subcommands() {
                names.push(sub.get_name().to_string());
                collect(sub, names);
            }
        }
        collect(&command, &mut names);
        for forbidden in [
            "install", "enable", "vanguard", "activate", "bypass", "spoof", "patch",
        ] {
            assert!(
                !names.iter().any(|n| n.contains(forbidden)),
                "a subcommand is named after '{forbidden}'"
            );
        }
    }

    #[test]
    fn help_states_the_limits() {
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("does NOT install, emulate, bypass"));
        assert!(help.contains("not affiliated with Riot Games"));
    }

    #[test]
    fn parses_typical_invocations() {
        let cli = Cli::try_parse_from(["tuxgate", "check", "valorant", "--json"]).expect("parse");
        assert!(cli.json);
        assert!(matches!(cli.command, Command::Check { ref game } if game == "valorant"));

        let cli =
            Cli::try_parse_from(["tuxgate", "windows", "reboot", "--dry-run"]).expect("parse");
        assert!(matches!(
            cli.command,
            Command::Windows {
                action: WindowsAction::Reboot { dry_run: true }
            }
        ));

        let cli = Cli::try_parse_from(["tuxgate", "games"]).expect("parse");
        assert!(matches!(cli.command, Command::Games { action: None }));
    }

    #[test]
    fn rejects_contradictory_report_options() {
        assert!(
            Cli::try_parse_from(["tuxgate", "report", "--anonymize", "--no-anonymize"]).is_err()
        );
        assert!(Cli::try_parse_from(["tuxgate", "report", "--force"]).is_err());
        assert!(Cli::try_parse_from(["tuxgate", "games", "record", "valorant"]).is_err());
    }
}
