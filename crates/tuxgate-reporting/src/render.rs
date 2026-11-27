//! Rendering of a [`Report`] as text, Markdown or JSON.

use tuxgate_core::{Category, EvidenceKind, Finding, Status};
use tuxgate_diagnostics::readiness::Observed;

use crate::{Report, ReportError};

/// Options of the text renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextOptions {
    /// Use ANSI colours.
    pub color: bool,
    /// List the files read and commands run under each finding.
    pub evidence: bool,
}

const RESET: &str = "\x1b[0m";
const BOLD: &str = "1";
const DIM: &str = "2";

/// Wraps text in an ANSI style when colours are enabled.
pub fn paint(enabled: bool, code: &str, text: &str) -> String {
    if enabled {
        format!("\x1b[{code}m{text}{RESET}")
    } else {
        text.to_string()
    }
}

/// ANSI colour of a status.
///
/// "Detected" is cyan rather than green on purpose: detecting something is
/// not always good news (a hypervisor, for instance).
pub fn status_color(status: Status) -> &'static str {
    match status {
        Status::Detected => "36",
        Status::NotDetected => "33",
        Status::Unverifiable => "35",
        Status::NotApplicable => DIM,
        Status::BlockedExternal => "31",
    }
}

/// Fixed-width status tag.
pub fn status_tag(status: Status, color: bool) -> String {
    let label = match status {
        Status::Detected => "detected",
        Status::NotDetected => "not detected",
        Status::Unverifiable => "unverifiable",
        Status::NotApplicable => "n/a",
        Status::BlockedExternal => "blocked",
    };
    paint(color, status_color(status), &format!("[{label:^14}]"))
}

fn observed_tag(observed: Observed, color: bool) -> String {
    let (label, code) = match observed {
        Observed::Yes => ("yes", "36"),
        Observed::No => ("no", "33"),
        Observed::Unknown => ("unknown", "35"),
    };
    paint(color, code, &format!("[{label:^9}]"))
}

const INDENT: &str = "                   ";

fn push_finding(out: &mut String, finding: &Finding, options: &TextOptions) {
    let headline = match &finding.value {
        Some(value) => format!("{}: {value}", finding.title),
        None => finding.title.clone(),
    };
    out.push_str(&format!(
        "  {} {headline}\n",
        status_tag(finding.status, options.color)
    ));
    for note in &finding.notes {
        out.push_str(&format!(
            "{INDENT}{}\n",
            paint(options.color, DIM, &format!("- {note}"))
        ));
    }
    if options.evidence {
        for evidence in &finding.evidence {
            let kind = match evidence.kind {
                EvidenceKind::File => "read",
                EvidenceKind::Command => "ran",
                EvidenceKind::Derived => "from",
            };
            out.push_str(&format!(
                "{INDENT}{}\n",
                paint(options.color, DIM, &format!("{kind}: {}", evidence.source))
            ));
        }
    }
}

fn heading(out: &mut String, title: &str, color: bool) {
    out.push('\n');
    out.push_str(&paint(color, BOLD, title));
    out.push('\n');
}

/// Renders a report as plain or coloured text.
pub fn render_text(report: &Report, options: &TextOptions) -> String {
    let color = options.color;
    let mut out = String::new();

    out.push_str(&paint(
        color,
        BOLD,
        &format!("Tuxgate {} system report", report.tuxgate_version),
    ));
    out.push('\n');
    let privacy = if report.anonymized {
        "anonymised"
    } else {
        "not anonymised: contains user paths"
    };
    out.push_str(&format!("Generated {} ({privacy})\n", report.generated_at));
    if report.offline {
        out.push_str("Offline tree inspected: no command was run.\n");
    }

    for category in Category::ALL {
        let findings: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.category == category)
            .collect();
        if findings.is_empty() {
            continue;
        }
        heading(&mut out, category.title(), color);
        for finding in findings {
            push_finding(&mut out, finding, options);
        }
    }

    heading(&mut out, "Attested-boot model (informational)", color);
    out.push_str(&format!(
        "  {} of {} properties observed.\n",
        report.readiness.observed, report.readiness.total
    ));
    for item in &report.readiness.items {
        out.push_str(&format!(
            "  {} {}: {}\n",
            observed_tag(item.observed, color),
            item.property,
            item.detail
        ));
    }
    out.push_str("  Cannot be checked from this machine:\n");
    for line in &report.readiness.not_locally_checkable {
        out.push_str(&format!("    - {line}\n"));
    }
    out.push_str(&format!(
        "  {}\n",
        paint(color, DIM, report.readiness.disclaimer)
    ));

    heading(&mut out, "Windows (dual boot)", color);
    out.push_str(&format!(
        "  {} {}\n",
        status_tag(report.windows.status, color),
        report.windows.summary()
    ));
    for note in &report.windows.notes {
        out.push_str(&format!(
            "{INDENT}{}\n",
            paint(color, DIM, &format!("- {note}"))
        ));
    }
    if options.evidence {
        for evidence in &report.windows.evidence {
            out.push_str(&format!(
                "{INDENT}{}\n",
                paint(color, DIM, &format!("source: {evidence}"))
            ));
        }
    }

    heading(
        &mut out,
        &format!("Riot titles (database of {})", report.games_updated),
        color,
    );
    for game in &report.games {
        out.push_str(&format!(
            "  {} {}: {}\n",
            status_tag(game.status.as_status(), color),
            game.name,
            game.status_label
        ));
    }
    out.push_str(&format!(
        "  {}\n",
        paint(
            color,
            DIM,
            "Statuses are documented from sources, not tested by Tuxgate."
        )
    ));

    out.push('\n');
    out.push_str(&paint(color, DIM, report.disclaimer));
    out.push('\n');
    out
}

/// Escapes text for use inside a Markdown table cell.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Renders a report as Markdown, suitable for an issue or a forum post.
pub fn render_markdown(report: &Report) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "# Tuxgate {} system report\n\n",
        report.tuxgate_version
    ));
    out.push_str(&format!("- Generated: {}\n", report.generated_at));
    out.push_str(&format!(
        "- Anonymised: {}\n",
        if report.anonymized { "yes" } else { "no" }
    ));
    if report.offline {
        out.push_str("- Offline tree inspected: no command was run\n");
    }

    for category in Category::ALL {
        let findings: Vec<&Finding> = report
            .findings
            .iter()
            .filter(|f| f.category == category)
            .collect();
        if findings.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {}\n\n", category.title()));
        out.push_str("| Check | Status | Value |\n|---|---|---|\n");
        for finding in &findings {
            out.push_str(&format!(
                "| {} | {} | {} |\n",
                cell(&finding.title),
                finding.status.label(),
                cell(finding.value.as_deref().unwrap_or(""))
            ));
        }
        let noted: Vec<&&Finding> = findings.iter().filter(|f| !f.notes.is_empty()).collect();
        if !noted.is_empty() {
            out.push('\n');
            for finding in noted {
                for note in &finding.notes {
                    out.push_str(&format!("- **{}**: {note}\n", finding.title));
                }
            }
        }
    }

    out.push_str("\n## Attested-boot model (informational)\n\n");
    out.push_str(&format!(
        "{} of {} properties observed.\n\n",
        report.readiness.observed, report.readiness.total
    ));
    out.push_str("| Property | Observed | Detail |\n|---|---|---|\n");
    for item in &report.readiness.items {
        let observed = match item.observed {
            Observed::Yes => "yes",
            Observed::No => "no",
            Observed::Unknown => "unknown",
        };
        out.push_str(&format!(
            "| {} | {observed} | {} |\n",
            cell(item.property),
            cell(&item.detail)
        ));
    }
    out.push_str("\nCannot be checked from this machine:\n\n");
    for line in &report.readiness.not_locally_checkable {
        out.push_str(&format!("- {line}\n"));
    }
    out.push_str(&format!("\n> {}\n", report.readiness.disclaimer));

    out.push_str("\n## Windows (dual boot)\n\n");
    out.push_str(&format!(
        "**{}** — {}\n",
        report.windows.status.label(),
        report.windows.summary()
    ));
    if !report.windows.notes.is_empty() {
        out.push('\n');
        for note in &report.windows.notes {
            out.push_str(&format!("- {note}\n"));
        }
    }

    out.push_str(&format!(
        "\n## Riot titles (database of {})\n\n",
        report.games_updated
    ));
    out.push_str("| Title | Documented status |\n|---|---|\n");
    for game in &report.games {
        out.push_str(&format!(
            "| {} | {} |\n",
            cell(&game.name),
            game.status_label
        ));
    }
    out.push_str("\nStatuses are documented from sources, not tested by Tuxgate.\n");

    out.push_str(&format!("\n---\n\n{}\n", report.disclaimer));
    out
}

/// Renders a report as pretty-printed JSON.
pub fn render_json(report: &Report) -> Result<String, ReportError> {
    serde_json::to_string_pretty(report)
        .map(|mut json| {
            json.push('\n');
            json
        })
        .map_err(|e| ReportError::Serialise(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::sample;
    use crate::REPORT_DISCLAIMER;

    #[test]
    fn text_has_every_section_and_the_disclaimers() {
        let text = render_text(
            &sample(true),
            &TextOptions {
                color: false,
                evidence: true,
            },
        );
        for expected in [
            "Tuxgate ",
            "(anonymised)",
            "\nSystem\n",
            "\nGraphics\n",
            "\nSecurity features\n",
            "Attested-boot model (informational)",
            "5 of 8 properties observed.",
            "Windows (dual boot)",
            "Riot titles (database of ",
            "VALORANT: blocked by an external requirement",
            "not tested by Tuxgate",
            "read: /sys/class/tpm/tpm0/tpm_version_major",
            "ran: wine --version",
            REPORT_DISCLAIMER,
        ] {
            assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        }
        assert!(
            !text.contains('\x1b'),
            "plain text must not contain escapes"
        );
    }

    #[test]
    fn evidence_can_be_hidden() {
        let text = render_text(
            &sample(true),
            &TextOptions {
                color: false,
                evidence: false,
            },
        );
        assert!(!text.contains("read: /sys/class/tpm"));
        assert!(text.contains("TPM: TPM 2.0"));
    }

    #[test]
    fn colour_adds_escapes_only_when_asked() {
        let coloured = render_text(
            &sample(true),
            &TextOptions {
                color: true,
                evidence: false,
            },
        );
        assert!(coloured.contains("\x1b[36m"));
        assert!(coloured.contains(RESET));
        assert_eq!(paint(false, "31", "x"), "x");
    }

    #[test]
    fn status_tags_have_a_constant_width() {
        let widths: Vec<usize> = Status::ALL
            .iter()
            .map(|s| status_tag(*s, false).chars().count())
            .collect();
        assert!(widths.iter().all(|w| *w == widths[0]), "{widths:?}");
    }

    #[test]
    fn markdown_is_well_formed() {
        let markdown = render_markdown(&sample(true));
        assert!(markdown.starts_with("# Tuxgate "));
        assert!(markdown.contains("## Security features"));
        assert!(markdown.contains("| Secure Boot | detected | enabled |"));
        assert!(markdown.contains("| VALORANT | blocked by an external requirement |"));
        assert!(markdown.contains(REPORT_DISCLAIMER));
        // Every table row has the same number of cells as its header.
        for block in markdown.split("\n\n") {
            let rows: Vec<&str> = block.lines().filter(|l| l.starts_with('|')).collect();
            if let Some(header) = rows.first() {
                let columns = header.matches('|').count();
                for row in &rows {
                    let unescaped = row.replace("\\|", "");
                    assert_eq!(unescaped.matches('|').count(), columns, "row: {row}");
                }
            }
        }
    }

    #[test]
    fn markdown_cells_escape_pipes() {
        assert_eq!(cell("a|b\nc"), "a\\|b c");
    }

    #[test]
    fn json_is_valid_and_complete() {
        let json = render_json(&sample(true)).expect("json");
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["anonymized"], true);
        assert_eq!(value["windows"]["status"], "detected");
        assert_eq!(value["readiness"]["total"], 8);
        assert!(value["findings"].as_array().is_some_and(|f| f.len() > 20));
        let valorant = value["games"]
            .as_array()
            .and_then(|games| games.iter().find(|g| g["id"] == "valorant"))
            .expect("valorant");
        assert_eq!(valorant["status"], "blocked");
    }
}
