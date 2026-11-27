//! `tuxgate`: an unofficial companion for Riot Games titles on Linux.
//!
//! This binary only parses arguments and prints. The logic lives in the
//! library crates.

mod app;
mod cli;
mod commands;

use std::process::ExitCode;

use clap::Parser;

use crate::app::{App, CliResult};
use crate::cli::{Cli, Command, GamesAction, WindowsAction};

fn run(cli: Cli) -> CliResult {
    // These two print static text and need no system access.
    match &cli.command {
        Command::Completions { shell } => return commands::completions(*shell),
        Command::Man => return commands::man(),
        _ => {}
    }

    let app = App::new(&cli)?;
    match cli.command {
        Command::Doctor { verbose } => commands::doctor(&app, verbose),
        Command::Status => commands::status(&app),
        Command::Games { action } => match action.unwrap_or(GamesAction::List) {
            GamesAction::List => commands::games_list(&app),
            GamesAction::History { game } => commands::games_history(&app, game.as_deref()),
            GamesAction::Record {
                game,
                result,
                runner,
                note,
            } => commands::games_record(&app, &game, result, runner, note),
        },
        Command::Check { game } => commands::check(&app, &game),
        Command::Report {
            format,
            output,
            no_anonymize,
            anonymize,
            force,
        } => commands::report(
            &app,
            format,
            output.as_deref(),
            no_anonymize,
            anonymize,
            force,
        ),
        Command::Windows { action } => match action {
            WindowsAction::Detect => commands::windows_detect(&app),
            WindowsAction::Reboot { dry_run } => commands::windows_reboot(&app, dry_run),
        },
        Command::Sources => commands::sources(&app),
        Command::Probes => commands::probes(&app),
        Command::Completions { .. } | Command::Man => unreachable!("handled above"),
    }
}

fn main() -> ExitCode {
    // Usage errors exit with status 2 through clap.
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tuxgate: error: {error}");
            ExitCode::FAILURE
        }
    }
}
