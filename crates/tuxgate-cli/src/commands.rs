//! Implementation of each subcommand.

use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

use clap::CommandFactory;
use serde::Serialize;
use tuxgate_bridge::{
    confirmation_matches, detect_windows, execute, plan_reboot, RebootMethod, RebootPlan,
    WindowsDetection, CONFIRMATION_PHRASE,
};
use tuxgate_compatibility::history::{Divergence, History, HistoryEntry, Regression, TestResult};
use tuxgate_compatibility::{Game, GameStatus, Source};
use tuxgate_core::finding::find;
use tuxgate_core::text::sanitize;
use tuxgate_core::time::UtcDateTime;
use tuxgate_core::{Finding, Status};
use tuxgate_diagnostics::readiness::attested_boot;
use tuxgate_reporting::render::{paint, status_tag};
use tuxgate_reporting::{render_text, write_report, CollectOptions, Format, Report, TextOptions};

use crate::app::{emit, emit_json, App, CliError, CliResult};
use crate::cli::{Cli, FormatArg, ResultArg};

const BOLD: &str = "1";
const DIM: &str = "2";

const NOT_TESTED: &str = "Statuses are documented from sources, not tested by Tuxgate.";

fn collect(app: &App, anonymize: bool) -> Report {
    Report::collect(
        &app.ctx,
        &app.compatibility,
        &CollectOptions {
            disabled_probes: &app.config.probes.disabled,
            anonymize,
            generated_at: UtcDateTime::now().iso8601(),
        },
    )
}

// ---------------------------------------------------------------- doctor

pub fn doctor(app: &App, verbose: bool) -> CliResult {
    let report = collect(app, false);
    if app.json {
        return emit_json(&report);
    }
    emit(&render_text(
        &report,
        &TextOptions {
            color: app.color,
            evidence: verbose,
        },
    ))
}

// ---------------------------------------------------------------- status

#[derive(Debug, Serialize)]
struct StatusOverview {
    tuxgate_version: &'static str,
    system: String,
    graphics: String,
    compatibility_layers: String,
    security: String,
    attested_boot: String,
    windows: String,
    riot_titles: String,
}

fn value_of(findings: &[Finding], id: &str) -> Option<String> {
    find(findings, id).and_then(|f| f.value.clone())
}

fn state_of(findings: &[Finding], id: &str, name: &str) -> String {
    match find(findings, id) {
        Some(finding) => match &finding.value {
            Some(value) => format!("{name} {value}"),
            None => format!("{name} {}", finding.status.label()),
        },
        None => format!("{name} not checked"),
    }
}

fn overview(report: &Report) -> StatusOverview {
    let findings = &report.findings;
    let unknown = || "unknown".to_string();

    let system = format!(
        "{}, kernel {}",
        value_of(findings, "system.distribution").unwrap_or_else(unknown),
        value_of(findings, "system.kernel").unwrap_or_else(unknown)
    );

    let gpus: Vec<String> = findings
        .iter()
        .filter(|f| f.id.starts_with("graphics.gpu"))
        .filter_map(|f| f.value.clone())
        .collect();
    let graphics = if gpus.is_empty() {
        "no graphics adapter identified".to_string()
    } else {
        gpus.join("; ")
    };

    let compatibility_layers = format!(
        "{}; {}",
        state_of(findings, "gaming.wine", "Wine"),
        match find(findings, "gaming.proton") {
            Some(f) if f.status == Status::Detected => "Proton installed".to_string(),
            Some(f) => format!("Proton {}", f.status.label()),
            None => "Proton not checked".to_string(),
        }
    );

    let security = [
        state_of(findings, "security.secure_boot", "Secure Boot"),
        state_of(findings, "security.tpm", "TPM:"),
        state_of(findings, "security.iommu", "IOMMU"),
        state_of(findings, "security.lockdown", "lockdown"),
    ]
    .join("; ");

    let mut counts: Vec<(GameStatus, usize)> = Vec::new();
    for game in &report.games {
        match counts.iter_mut().find(|(status, _)| *status == game.status) {
            Some((_, count)) => *count += 1,
            None => counts.push((game.status, 1)),
        }
    }
    let riot_titles = counts
        .iter()
        .map(|(status, count)| format!("{count} {}", status.label()))
        .collect::<Vec<_>>()
        .join("; ");

    StatusOverview {
        tuxgate_version: report.tuxgate_version,
        system,
        graphics,
        compatibility_layers,
        security,
        attested_boot: format!(
            "{} of {} properties observed (informational, unrelated to Vanguard)",
            report.readiness.observed, report.readiness.total
        ),
        windows: report.windows.summary(),
        riot_titles,
    }
}

pub fn status(app: &App) -> CliResult {
    let report = collect(app, false);
    let overview = overview(&report);
    if app.json {
        return emit_json(&overview);
    }
    let label = |text: &str| paint(app.color, BOLD, &format!("{text:<15}"));
    let mut out = format!(
        "{}\n",
        paint(
            app.color,
            BOLD,
            &format!("Tuxgate {}", overview.tuxgate_version)
        )
    );
    for (name, value) in [
        ("System", &overview.system),
        ("Graphics", &overview.graphics),
        ("Wine / Proton", &overview.compatibility_layers),
        ("Security", &overview.security),
        ("Attested boot", &overview.attested_boot),
        ("Windows", &overview.windows),
        ("Riot titles", &overview.riot_titles),
    ] {
        out.push_str(&format!("{} {value}\n", label(name)));
    }
    out.push_str(&paint(
        app.color,
        DIM,
        "Run `tuxgate doctor` for details, `tuxgate check <game>` for one title.",
    ));
    emit(&out)
}

// ----------------------------------------------------------------- games

pub fn games_list(app: &App) -> CliResult {
    let db = &app.compatibility;
    if app.json {
        return emit_json(&db.games);
    }
    let width = db.games.iter().map(|g| g.name.len()).max().unwrap_or(0);
    let mut out = format!(
        "{}\n",
        paint(
            app.color,
            BOLD,
            &format!("Riot titles on Linux (database of {})", db.updated)
        )
    );
    for game in &db.games {
        out.push_str(&format!(
            "  {} {:<width$}  {}\n",
            status_tag(game.status.as_status(), app.color),
            game.name,
            game.status.label()
        ));
    }
    out.push_str(&format!("\n{}\n", paint(app.color, DIM, NOT_TESTED)));
    out.push_str(&paint(
        app.color,
        DIM,
        "Details and sources: tuxgate check <game>",
    ));
    emit(&out)
}

#[derive(Debug, Serialize)]
struct HistoryOutput<'a> {
    entries: Vec<&'a HistoryEntry>,
    regressions: Vec<Regression>,
    divergences: Vec<Divergence>,
}

fn divergences(app: &App, history: &History, only: Option<&Game>) -> Vec<Divergence> {
    app.compatibility
        .games
        .iter()
        .filter(|game| only.is_none_or(|o| o.id == game.id))
        .filter_map(|game| history.divergence(game))
        .collect()
}

fn describe_entry(entry: &HistoryEntry) -> String {
    let mut line = format!(
        "{}  {:<22} {}",
        entry.date,
        entry.game,
        entry.result.label()
    );
    if let Some(runner) = &entry.runner {
        line.push_str(&format!("  [{runner}]"));
    }
    if let Some(kernel) = &entry.kernel {
        line.push_str(&format!("  kernel {kernel}"));
    }
    if let Some(note) = &entry.note {
        line.push_str(&format!("  — {note}"));
    }
    line
}

fn describe_regression(regression: &Regression) -> String {
    format!(
        "{}: worked on {}, {} since {}",
        regression.game,
        regression.last_working.date,
        regression.first_failing.result.label(),
        regression.first_failing.date
    )
}

pub fn games_history(app: &App, game: Option<&str>) -> CliResult {
    let game = game.map(|q| app.compatibility.require(q)).transpose()?;
    let history = History::load(&app.require_paths()?.history_file())?;

    let entries: Vec<&HistoryEntry> = match game {
        Some(game) => history.for_game(&game.id),
        None => history.entries.iter().collect(),
    };
    let regressions: Vec<Regression> = match game {
        Some(game) => history.regression(&game.id).into_iter().collect(),
        None => history.regressions(),
    };
    let divergences = divergences(app, &history, game);

    if app.json {
        return emit_json(&HistoryOutput {
            entries,
            regressions,
            divergences,
        });
    }

    let mut out = String::new();
    if entries.is_empty() {
        out.push_str("No test has been recorded yet.\n");
        out.push_str(
            "Record one with: tuxgate games record <game> --result works|broken|blocked\n",
        );
    } else {
        out.push_str(&paint(app.color, BOLD, "Your recorded tests"));
        out.push('\n');
        for entry in &entries {
            out.push_str(&format!("  {}\n", describe_entry(entry)));
        }
    }
    if !regressions.is_empty() {
        out.push_str(&format!("\n{}\n", paint(app.color, BOLD, "Regressions")));
        for regression in &regressions {
            out.push_str(&format!("  {}\n", describe_regression(regression)));
        }
    }
    if !divergences.is_empty() {
        out.push_str(&format!(
            "\n{}\n",
            paint(app.color, BOLD, "Differences with the database")
        ));
        for divergence in &divergences {
            out.push_str(&format!("  {}: {}\n", divergence.game, divergence.message));
        }
    }
    out.push_str(&format!(
        "\n{}",
        paint(
            app.color,
            DIM,
            "These records are yours and stay on this machine."
        )
    ));
    emit(&out)
}

pub fn games_record(
    app: &App,
    game: &str,
    result: ResultArg,
    runner: Option<String>,
    note: Option<String>,
) -> CliResult {
    let game = app.compatibility.require(game)?;
    let path = app.require_paths()?.history_file();
    let mut history = History::load(&path)?;

    let entry = HistoryEntry {
        game: game.id.clone(),
        date: UtcDateTime::now().date(),
        result: match result {
            ResultArg::Works => TestResult::Works,
            ResultArg::Broken => TestResult::Broken,
            ResultArg::Blocked => TestResult::Blocked,
        },
        kernel: app
            .ctx
            .read_trimmed("/proc/sys/kernel/osrelease")
            .ok()
            .filter(|k| !k.is_empty()),
        runner: runner.map(|r| sanitize(r.trim())).filter(|r| !r.is_empty()),
        note: note.map(|n| sanitize(n.trim())).filter(|n| !n.is_empty()),
        tuxgate_version: tuxgate_core::VERSION.to_string(),
    };
    history.record(entry.clone())?;
    history.save(&path)?;

    if app.json {
        return emit_json(&entry);
    }
    let mut out = format!(
        "Recorded: {} is \"{}\" on {}.\nSaved to {}\n",
        game.name,
        entry.result.label(),
        entry.date,
        path.display()
    );
    if let Some(regression) = history.regression(&game.id) {
        out.push_str(&format!(
            "Regression: {}\n",
            describe_regression(&regression)
        ));
    }
    if let Some(divergence) = history.divergence(game) {
        out.push_str(&format!("Note: {}\n", divergence.message));
    }
    emit(&out)
}

// ----------------------------------------------------------------- check

#[derive(Debug, Serialize)]
struct CitedSource<'a> {
    claim: &'a str,
    #[serde(flatten)]
    source: &'a Source,
}

#[derive(Debug, Serialize)]
struct CheckOutput<'a> {
    game: &'a Game,
    sources: Vec<CitedSource<'a>>,
    /// The status as it applies to this system.
    system_status: Status,
    verdict: String,
    relevant_findings: Vec<&'a Finding>,
    windows: &'a WindowsDetection,
    latest_record: Option<HistoryEntry>,
    divergence: Option<Divergence>,
}

fn verdict(game: &Game) -> String {
    match game.status {
        GameStatus::Blocked => format!(
            "{} cannot run on this system. No setting on this machine changes that: the \
             requirement is set by Riot Games.",
            game.name
        ),
        GameStatus::NotApplicable => format!("{} is not a desktop title.", game.name),
        GameStatus::ReportedWorking | GameStatus::MixedReports | GameStatus::ReportedBroken => {
            format!(
                "Tuxgate cannot tell whether {} will run here: it has not been tested by this \
                 project, and Riot does not support it on Linux.",
                game.name
            )
        }
        GameStatus::Unknown => format!("Nothing reliable is known about {} on Linux.", game.name),
    }
}

fn relevant_ids(status: GameStatus) -> &'static [&'static str] {
    match status {
        // For a blocked title the only local facts worth showing are the
        // ones people ask about. None of them changes the outcome.
        GameStatus::Blocked => &["security.virtualization", "gaming.wine", "gaming.proton"],
        GameStatus::NotApplicable => &[],
        _ => &[
            "graphics.vulkan_runtime",
            "graphics.vulkan_drivers",
            "gaming.wine",
            "gaming.proton",
        ],
    }
}

pub fn check(app: &App, query: &str) -> CliResult {
    let db = &app.compatibility;
    let game = db.require(query)?;
    let findings = tuxgate_diagnostics::run_all(&app.ctx, &app.config.probes.disabled);
    let windows = detect_windows(&app.ctx);
    let readiness = attested_boot(&findings);

    let history = match &app.paths {
        Some(paths) => History::load(&paths.history_file())?,
        None => History::new(),
    };
    let latest_record = history.latest(&game.id).cloned();
    let divergence = history.divergence(game);

    let sources: Vec<CitedSource<'_>> = game
        .evidence
        .iter()
        .filter_map(|evidence| {
            db.source(&evidence.source).map(|source| CitedSource {
                claim: &evidence.claim,
                source,
            })
        })
        .collect();
    let relevant: Vec<&Finding> = relevant_ids(game.status)
        .iter()
        .filter_map(|id| find(&findings, id))
        .collect();

    if app.json {
        return emit_json(&CheckOutput {
            game,
            sources,
            system_status: game.status.as_status(),
            verdict: verdict(game),
            relevant_findings: relevant,
            windows: &windows,
            latest_record,
            divergence,
        });
    }

    let color = app.color;
    let mut out = format!("{}\n", paint(color, BOLD, &game.name));
    out.push_str(&format!("  Status:      {}\n", game.status.label()));
    out.push_str(&format!("  Basis:       {}\n", game.basis.label()));
    if let Some(anti_cheat) = &game.anti_cheat {
        out.push_str(&format!("  Anti-cheat:  {anti_cheat}\n"));
    }
    out.push_str(&format!("\n  {}\n", game.summary));

    if !game.details.is_empty() {
        out.push_str(&format!("\n{}\n", paint(color, BOLD, "Why")));
        for detail in &game.details {
            out.push_str(&format!("  - {detail}\n"));
        }
    }
    if !game.ways_to_play.is_empty() {
        out.push_str(&format!(
            "\n{}\n",
            paint(color, BOLD, "Legitimate ways to play today")
        ));
        for way in &game.ways_to_play {
            out.push_str(&format!("  - {way}\n"));
        }
    }
    if !sources.is_empty() {
        out.push_str(&format!("\n{}\n", paint(color, BOLD, "Sources")));
        for cited in &sources {
            let source = cited.source;
            let date = source.date.as_deref().unwrap_or("undated");
            out.push_str(&format!(
                "  [{}] grade {}, {date} — {}: {}\n",
                source.id,
                source.grade.label(),
                source.publisher,
                source.title
            ));
            out.push_str(&format!("       {}\n", cited.claim));
            out.push_str(&format!("       {}\n", paint(color, DIM, &source.url)));
        }
    }

    out.push_str(&format!("\n{}\n", paint(color, BOLD, "On this system")));
    out.push_str(&format!(
        "  {} {}\n",
        status_tag(game.status.as_status(), color),
        verdict(game)
    ));
    for finding in &relevant {
        let value = finding.value.as_deref().unwrap_or("");
        out.push_str(&format!(
            "  {} {}{}{value}\n",
            status_tag(finding.status, color),
            finding.title,
            if value.is_empty() { "" } else { ": " }
        ));
    }
    if game.status == GameStatus::Blocked {
        out.push_str(&format!(
            "  {} {}\n",
            status_tag(windows.status, color),
            windows.summary()
        ));
        if windows.status == Status::Detected {
            out.push_str("      `tuxgate windows reboot` can restart into Windows once.\n");
        }
        out.push_str(&format!(
            "  {}\n",
            paint(
                color,
                DIM,
                &format!(
                    "Attested-boot model: {} of {} properties observed. Informational only; \
                     it has no effect on Vanguard.",
                    readiness.observed, readiness.total
                )
            )
        ));
    }

    if let Some(record) = &latest_record {
        out.push_str(&format!("\n{}\n", paint(color, BOLD, "Your latest record")));
        out.push_str(&format!("  {}\n", describe_entry(record)));
    }
    if let Some(divergence) = &divergence {
        out.push_str(&format!("  {}\n", divergence.message));
    }
    out.push_str(&format!("\n{}", paint(color, DIM, NOT_TESTED)));
    emit(&out)
}

// ---------------------------------------------------------------- report

pub fn report(
    app: &App,
    format: FormatArg,
    output: Option<&Path>,
    no_anonymize: bool,
    force_anonymize: bool,
    force: bool,
) -> CliResult {
    let anonymize = force_anonymize || (!no_anonymize && app.config.report.anonymize);
    let format = if app.json {
        Format::Json
    } else {
        match format {
            FormatArg::Text => Format::Text,
            FormatArg::Markdown => Format::Markdown,
            FormatArg::Json => Format::Json,
        }
    };

    let report = collect(app, anonymize);
    let rendered = report.render(format)?;

    let Some(path) = output else {
        // No destination: this is the preview. Nothing is written.
        return emit(&rendered);
    };

    write_report(path, &rendered, force)?;
    let privacy = if anonymize {
        "anonymised"
    } else {
        "NOT anonymised: it contains user paths"
    };
    eprintln!("Report written to {} ({privacy}).", path.display());
    eprintln!("Read it before sharing it. Tuxgate has not sent it anywhere.");
    Ok(())
}

// --------------------------------------------------------------- windows

pub fn windows_detect(app: &App) -> CliResult {
    let detection = detect_windows(&app.ctx);
    if app.json {
        return emit_json(&detection);
    }
    let color = app.color;
    let mut out = format!(
        "{} {}\n",
        status_tag(detection.status, color),
        detection.summary()
    );
    for entry in &detection.efi_entries {
        out.push_str(&format!(
            "  Firmware entry Boot{}: {}{}\n",
            entry.label(),
            entry.description,
            if entry.active { "" } else { " (disabled)" }
        ));
    }
    if let Some(id) = &detection.systemd_boot_entry {
        out.push_str(&format!("  systemd-boot entry: {id}\n"));
    }
    if let Some(path) = &detection.esp_loader {
        out.push_str(&format!("  Boot manager file: {path}\n"));
    }
    if !detection.partition_hints.is_empty() {
        out.push_str(&format!(
            "  Partitions that may belong to Windows: {}\n",
            detection.partition_hints.join(", ")
        ));
    }
    for note in &detection.notes {
        out.push_str(&format!("  {}\n", paint(color, DIM, &format!("- {note}"))));
    }
    out.push_str(&paint(
        color,
        DIM,
        "Detection is read-only. Nothing was changed.",
    ));
    emit(&out)
}

fn describe_plan(plan: &RebootPlan, color: bool) -> String {
    let mut out = format!(
        "{}\n",
        paint(color, BOLD, "Plan: restart into Windows once")
    );
    let method = match &plan.method {
        RebootMethod::SystemdBootEntry { entry_id } => {
            format!("systemd-boot one-time entry \"{entry_id}\"")
        }
        RebootMethod::EfiBootNext {
            boot_number,
            description,
        } => format!("UEFI BootNext, firmware entry Boot{boot_number} \"{description}\""),
    };
    out.push_str(&format!(
        "  Method: {method}\n\n  Commands, in this order:\n"
    ));
    for (index, command) in plan.commands.iter().enumerate() {
        out.push_str(&format!(
            "    {}. {}{}\n       {}\n",
            index + 1,
            command.display(),
            if command.elevated {
                "   (asks for administrator rights)"
            } else {
                ""
            },
            paint(color, DIM, &command.purpose)
        ));
    }
    out.push('\n');
    for warning in &plan.warnings {
        out.push_str(&format!("  ! {warning}\n"));
    }
    out
}

pub fn windows_reboot(app: &App, dry_run: bool) -> CliResult {
    if app.json && !dry_run {
        return Err(CliError(
            "--json cannot be combined with an actual reboot; add --dry-run to print the plan"
                .to_string(),
        ));
    }

    let detection = detect_windows(&app.ctx);
    let plan = plan_reboot(&app.ctx, &detection)?;

    if app.json {
        return emit_json(&plan);
    }
    emit(&describe_plan(&plan, app.color))?;

    if dry_run {
        return emit("Dry run: nothing was executed.");
    }

    // The confirmation must come from a person at a terminal. There is
    // deliberately no flag to skip it.
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return Err(CliError(
            "confirmation requires an interactive terminal; nothing was done. \
             Use --dry-run to only display the plan."
                .to_string(),
        ));
    }

    print!("Type \"{CONFIRMATION_PHRASE}\" to confirm, anything else to cancel: ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    stdin.lock().read_line(&mut answer)?;

    if !confirmation_matches(&answer) {
        return emit("Cancelled. Nothing was changed.");
    }

    execute(&app.ctx, &plan)?;
    emit("Restart requested.")
}

// ------------------------------------------------------- sources, probes

pub fn sources(app: &App) -> CliResult {
    let db = &app.compatibility;
    if app.json {
        return emit_json(&db.sources);
    }
    let mut out = format!(
        "{}\n",
        paint(
            app.color,
            BOLD,
            &format!("Sources (consulted {})", db.sources_accessed)
        )
    );
    for source in &db.sources {
        out.push_str(&format!(
            "  {:<4} {:<2}  {:<10}  {}: {}\n        {}\n",
            source.id,
            source.grade.label(),
            source.date.as_deref().unwrap_or("undated"),
            source.publisher,
            source.title,
            paint(app.color, DIM, &source.url)
        ));
    }
    out.push_str(&paint(
        app.color,
        DIM,
        "Grades: A primary, read directly; A- primary, not read directly; B secondary; C community.",
    ));
    emit(&out)
}

#[derive(Debug, Serialize)]
struct ProbeInfo {
    id: &'static str,
    description: &'static str,
    enabled: bool,
}

pub fn probes(app: &App) -> CliResult {
    let probes: Vec<ProbeInfo> = tuxgate_diagnostics::default_registry()
        .describe()
        .into_iter()
        .map(|(id, description)| ProbeInfo {
            id,
            description,
            enabled: !app.config.probes.disabled.iter().any(|d| d == id),
        })
        .collect();
    if app.json {
        return emit_json(&probes);
    }
    let mut out = format!("{}\n", paint(app.color, BOLD, "Diagnostic probes"));
    for probe in &probes {
        out.push_str(&format!(
            "  {:<16} {:<9} {}\n",
            probe.id,
            if probe.enabled { "enabled" } else { "disabled" },
            probe.description
        ));
    }
    out.push_str(&paint(
        app.color,
        DIM,
        "Disable a probe in ~/.config/tuxgate/config.toml: [probes] disabled = [\"<id>\"]",
    ));
    emit(&out)
}

// ------------------------------------------------- completions, man page

pub fn completions(shell: clap_complete::Shell) -> CliResult {
    let mut buffer = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "tuxgate", &mut buffer);
    emit(&String::from_utf8_lossy(&buffer))
}

pub fn man() -> CliResult {
    let mut buffer = Vec::new();
    clap_mangen::Man::new(Cli::command()).render(&mut buffer)?;
    emit(&String::from_utf8_lossy(&buffer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_compatibility::Compatibility;
    use tuxgate_core::testing::{scenarios, Scenario};
    use tuxgate_core::Config;

    fn app_for(scenario: &Scenario) -> App {
        App {
            ctx: scenario.context(),
            config: Config::default(),
            compatibility: Compatibility::builtin().expect("database"),
            paths: None,
            json: false,
            color: false,
        }
    }

    #[test]
    fn overview_summarises_a_gaming_desktop() {
        let scenario = scenarios::cachyos_desktop();
        let app = app_for(&scenario);
        let overview = overview(&collect(&app, false));
        assert_eq!(
            overview.system,
            "CachyOS (rolling), kernel 6.17.9-2-cachyos"
        );
        assert_eq!(overview.graphics, "NVIDIA [10de:2684], driver: nvidia");
        assert!(overview.compatibility_layers.contains("Wine wine-10.19"));
        assert!(overview.compatibility_layers.contains("Proton installed"));
        assert!(overview.security.contains("Secure Boot enabled"));
        assert!(overview.security.contains("TPM: TPM 2.0"));
        assert!(overview.security.contains("lockdown none"));
        assert!(overview.attested_boot.starts_with("5 of 8"));
        assert!(overview.windows.contains("Windows installation found"));
        assert!(overview
            .riot_titles
            .contains("4 blocked by an external requirement"));
    }

    #[test]
    fn overview_copes_with_a_bare_system() {
        let scenario = scenarios::vm_guest();
        let app = app_for(&scenario);
        let overview = overview(&collect(&app, false));
        assert!(overview.security.contains("Secure Boot not applicable"));
        assert!(overview.security.contains("TPM: not detected"));
        assert!(overview.windows.contains("could not be determined"));
    }

    #[test]
    fn verdicts_never_promise_that_a_game_runs() {
        let db = Compatibility::builtin().expect("database");
        for game in &db.games {
            let text = verdict(game);
            assert!(!text.contains("will run on"), "{}", game.id);
            assert!(!text.to_lowercase().contains("compatible"), "{}", game.id);
            if game.status == GameStatus::Blocked {
                assert!(text.contains("cannot run"), "{}", game.id);
                assert!(text.contains("set by Riot Games"), "{}", game.id);
            }
        }
    }

    #[test]
    fn plan_description_lists_commands_and_warnings() {
        let scenario = scenarios::cachyos_desktop();
        let ctx = scenario.context();
        let plan = plan_reboot(&ctx, &detect_windows(&ctx)).expect("plan");
        let text = describe_plan(&plan, false);
        assert!(text.contains("systemd-boot one-time entry \"auto-windows\""));
        assert!(text.contains("1. /usr/bin/systemctl reboot --boot-loader-entry=auto-windows"));
        assert!(text.contains("! The computer restarts immediately."));
    }
}
