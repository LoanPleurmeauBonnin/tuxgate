//! The result model: what a probe found, and how sure we are.

use serde::{Deserialize, Serialize};

use crate::text::sanitize;

/// Shown with every security-related finding.
///
/// Detecting a TPM, Secure Boot or an IOMMU locally says nothing about
/// whether a remote anti-cheat would accept the machine.
pub const ATTESTATION_DISCLAIMER: &str = "Local detection only. This is not an attestation and is \
     not recognised by Riot Vanguard or any other anti-cheat.";

/// Outcome of a single check.
///
/// `Detected` and `NotDetected` are statements of fact, not of quality:
/// detecting a hypervisor is a `Detected` finding even though it is bad news
/// for anti-cheat compatibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The thing was looked for and found.
    Detected,
    /// The thing was looked for and is absent or disabled.
    NotDetected,
    /// The check could not be completed (missing permission, missing tool,
    /// interface not exposed by this kernel).
    Unverifiable,
    /// The check makes no sense on this system.
    NotApplicable,
    /// Something outside this machine and outside this project decides the
    /// outcome, typically a vendor requirement.
    BlockedExternal,
}

impl Status {
    /// Every status, in display order.
    pub const ALL: [Status; 5] = [
        Status::Detected,
        Status::NotDetected,
        Status::Unverifiable,
        Status::NotApplicable,
        Status::BlockedExternal,
    ];

    /// Short human label.
    pub fn label(self) -> &'static str {
        match self {
            Status::Detected => "detected",
            Status::NotDetected => "not detected",
            Status::Unverifiable => "unverifiable",
            Status::NotApplicable => "not applicable",
            Status::BlockedExternal => "blocked (external)",
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Area a finding belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    System,
    Graphics,
    Gaming,
    Security,
    Boot,
    Tools,
}

impl Category {
    /// Every category, in display order.
    pub const ALL: [Category; 6] = [
        Category::System,
        Category::Graphics,
        Category::Gaming,
        Category::Security,
        Category::Boot,
        Category::Tools,
    ];

    /// Section heading.
    pub fn title(self) -> &'static str {
        match self {
            Category::System => "System",
            Category::Graphics => "Graphics",
            Category::Gaming => "Gaming environment",
            Category::Security => "Security features",
            Category::Boot => "Boot",
            Category::Tools => "Optional tools",
        }
    }
}

/// Where a piece of evidence came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// A file or directory that was read.
    File,
    /// A command that was executed.
    Command,
    /// A conclusion drawn from other findings.
    Derived,
}

/// What a finding is based on, so a reader can reproduce it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub kind: EvidenceKind,
    pub source: String,
}

/// One observation about the system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Stable identifier, for example `security.secure_boot`.
    pub id: String,
    pub category: Category,
    /// Human title, for example "Secure Boot".
    pub title: String,
    pub status: Status,
    /// The observed value, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Finding {
    /// Creates a finding with no value, evidence or notes.
    pub fn new(
        id: impl Into<String>,
        category: Category,
        title: impl Into<String>,
        status: Status,
    ) -> Self {
        Self {
            id: id.into(),
            category,
            title: title.into(),
            status,
            value: None,
            evidence: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Sets the observed value.
    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(sanitize(&value.into()));
        self
    }

    /// Records a file that was read.
    #[must_use]
    pub fn file(mut self, path: impl Into<String>) -> Self {
        self.evidence.push(Evidence {
            kind: EvidenceKind::File,
            source: sanitize(&path.into()),
        });
        self
    }

    /// Records a command that was executed.
    #[must_use]
    pub fn command(mut self, command: impl Into<String>) -> Self {
        self.evidence.push(Evidence {
            kind: EvidenceKind::Command,
            source: sanitize(&command.into()),
        });
        self
    }

    /// Records that the finding was derived from other information.
    #[must_use]
    pub fn derived(mut self, from: impl Into<String>) -> Self {
        self.evidence.push(Evidence {
            kind: EvidenceKind::Derived,
            source: sanitize(&from.into()),
        });
        self
    }

    /// Adds an explanatory note.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(sanitize(&note.into()));
        self
    }

    /// Adds the standard "this is not an attestation" note.
    #[must_use]
    pub fn not_an_attestation(self) -> Self {
        self.note(ATTESTATION_DISCLAIMER)
    }
}

/// Finds a finding by identifier.
pub fn find<'a>(findings: &'a [Finding], id: &str) -> Option<&'a Finding> {
    findings.iter().find(|f| f.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_serialises_as_snake_case() {
        let json = serde_json::to_string(&Status::BlockedExternal).expect("serialise");
        assert_eq!(json, "\"blocked_external\"");
        let back: Status = serde_json::from_str("\"not_detected\"").expect("deserialise");
        assert_eq!(back, Status::NotDetected);
    }

    #[test]
    fn every_status_has_a_distinct_label() {
        let mut labels: Vec<_> = Status::ALL.iter().map(|s| s.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), Status::ALL.len());
    }

    #[test]
    fn builder_collects_evidence_and_notes() {
        let finding = Finding::new("a.b", Category::Security, "Thing", Status::Detected)
            .value("on")
            .file("/sys/thing")
            .command("thing --status")
            .not_an_attestation();
        assert_eq!(finding.value.as_deref(), Some("on"));
        assert_eq!(finding.evidence.len(), 2);
        assert_eq!(finding.evidence[0].kind, EvidenceKind::File);
        assert_eq!(finding.notes, vec![ATTESTATION_DISCLAIMER.to_string()]);
    }

    #[test]
    fn builder_neutralises_control_characters() {
        let finding = Finding::new("a.b", Category::Gaming, "Proton", Status::Detected)
            .value("evil\x1b[2J")
            .file("/home/u/\x1b[31mdir")
            .command("tool\n--flag")
            .derived("x\ry")
            .note("line\nforged line");
        let all = [
            finding.value.clone().unwrap_or_default(),
            finding.evidence[0].source.clone(),
            finding.evidence[1].source.clone(),
            finding.evidence[2].source.clone(),
            finding.notes[0].clone(),
        ];
        for text in all {
            assert!(!text.chars().any(char::is_control), "{text:?}");
        }
    }

    #[test]
    fn empty_fields_are_omitted_from_json() {
        let finding = Finding::new("a.b", Category::System, "Thing", Status::NotApplicable);
        let json = serde_json::to_value(&finding).expect("serialise");
        assert!(json.get("value").is_none());
        assert!(json.get("evidence").is_none());
        assert!(json.get("notes").is_none());
    }
}
