//! A view of the system against the attested-boot model.
//!
//! In October 2026 Epic announced Easy Anti-Cheat Linux v2, which accepts a
//! Linux system only when its boot chain can be verified. CachyOS documents
//! the properties that model requires. This module lists which of those
//! properties are observable on the machine.
//!
//! It is informational. It is not a validation by Epic, and it has nothing
//! to do with Riot Vanguard, which has no Linux version.

use serde::Serialize;
use tuxgate_core::finding::find;
use tuxgate_core::{Finding, Status};

/// Shown with every readiness view.
pub const READINESS_DISCLAIMER: &str = "This compares local observations with the properties \
     documented for Easy Anti-Cheat Linux v2 on CachyOS. It is not a validation by any \
     anti-cheat vendor, and it does not apply to Riot Vanguard, which has no Linux version.";

/// Whether a property was observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Observed {
    Yes,
    No,
    Unknown,
}

/// One property of the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadinessItem {
    pub property: &'static str,
    /// The finding the observation comes from.
    pub finding_id: &'static str,
    pub observed: Observed,
    /// The observed value, or why it is unknown.
    pub detail: String,
}

/// The whole view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Readiness {
    pub items: Vec<ReadinessItem>,
    /// Number of properties observed.
    pub observed: usize,
    pub total: usize,
    /// Requirements of the model that cannot be checked from the machine.
    pub not_locally_checkable: Vec<&'static str>,
    pub disclaimer: &'static str,
}

struct Property {
    name: &'static str,
    finding_id: &'static str,
    /// The status the finding must have for the property to hold.
    wanted: Status,
    /// When set, the finding's value must also equal this.
    wanted_value: Option<&'static str>,
}

const PROPERTIES: &[Property] = &[
    Property {
        name: "Secure Boot enabled",
        finding_id: "security.secure_boot",
        wanted: Status::Detected,
        wanted_value: None,
    },
    Property {
        name: "TPM 2.0 present",
        finding_id: "security.tpm",
        wanted: Status::Detected,
        wanted_value: Some("TPM 2.0"),
    },
    Property {
        name: "IOMMU active",
        finding_id: "security.iommu",
        wanted: Status::Detected,
        wanted_value: None,
    },
    Property {
        name: "Kernel lockdown in integrity mode",
        finding_id: "security.lockdown",
        wanted: Status::Detected,
        wanted_value: None,
    },
    Property {
        name: "Only signed kernel modules load",
        finding_id: "security.module_signatures",
        wanted: Status::Detected,
        wanted_value: None,
    },
    Property {
        name: "kexec disabled",
        finding_id: "security.kexec",
        wanted: Status::Detected,
        wanted_value: None,
    },
    Property {
        name: "BPF security module active",
        finding_id: "security.bpf_lsm",
        wanted: Status::Detected,
        wanted_value: None,
    },
    Property {
        name: "Not a virtual machine",
        finding_id: "security.virtualization",
        wanted: Status::NotDetected,
        wanted_value: None,
    },
];

const NOT_LOCALLY_CHECKABLE: &[&str] = &[
    "The kernel and boot manager must be the builds signed by a key the anti-cheat vendor trusts.",
    "The boot measurements recorded in the TPM must match what the vendor expects.",
    "The vendor's servers make the final decision.",
];

fn describe(finding: &Finding) -> String {
    match &finding.value {
        Some(value) => format!("{} ({value})", finding.status),
        None => finding.status.to_string(),
    }
}

/// Builds the view from a set of findings.
pub fn attested_boot(findings: &[Finding]) -> Readiness {
    let items: Vec<ReadinessItem> = PROPERTIES
        .iter()
        .map(|property| {
            let (observed, detail) = match find(findings, property.finding_id) {
                None => (
                    Observed::Unknown,
                    "not checked (probe disabled)".to_string(),
                ),
                Some(finding) => {
                    let observed = if finding.status == Status::Unverifiable {
                        Observed::Unknown
                    } else if finding.status == property.wanted
                        && property
                            .wanted_value
                            .is_none_or(|wanted| finding.value.as_deref() == Some(wanted))
                    {
                        Observed::Yes
                    } else {
                        Observed::No
                    };
                    (observed, describe(finding))
                }
            };
            ReadinessItem {
                property: property.name,
                finding_id: property.finding_id,
                observed,
                detail,
            }
        })
        .collect();

    Readiness {
        observed: items.iter().filter(|i| i.observed == Observed::Yes).count(),
        total: items.len(),
        items,
        not_locally_checkable: NOT_LOCALLY_CHECKABLE.to_vec(),
        disclaimer: READINESS_DISCLAIMER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_all;
    use tuxgate_core::testing::scenarios;

    fn item<'a>(readiness: &'a Readiness, finding_id: &str) -> &'a ReadinessItem {
        readiness
            .items
            .iter()
            .find(|i| i.finding_id == finding_id)
            .expect(finding_id)
    }

    #[test]
    fn attested_kernel_shows_every_property() {
        let scenario = scenarios::cachyos_attested();
        let readiness = attested_boot(&run_all(&scenario.context(), &[]));
        assert_eq!(readiness.total, 8);
        assert_eq!(readiness.observed, 8);
        // Even then, the parts only the vendor can verify stay listed.
        assert_eq!(readiness.not_locally_checkable.len(), 3);
        assert!(readiness.disclaimer.contains("not a validation"));
    }

    #[test]
    fn default_desktop_shows_a_partial_picture() {
        let scenario = scenarios::cachyos_desktop();
        let readiness = attested_boot(&run_all(&scenario.context(), &[]));
        assert_eq!(
            item(&readiness, "security.secure_boot").observed,
            Observed::Yes
        );
        assert_eq!(item(&readiness, "security.tpm").observed, Observed::Yes);
        assert_eq!(item(&readiness, "security.iommu").observed, Observed::Yes);
        assert_eq!(item(&readiness, "security.lockdown").observed, Observed::No);
        assert_eq!(item(&readiness, "security.kexec").observed, Observed::No);
        assert_eq!(item(&readiness, "security.bpf_lsm").observed, Observed::Yes);
        assert_eq!(
            item(&readiness, "security.virtualization").observed,
            Observed::Yes
        );
        assert_eq!(readiness.observed, 5);
    }

    #[test]
    fn virtual_machine_fails_the_bare_metal_property() {
        let scenario = scenarios::vm_guest();
        let readiness = attested_boot(&run_all(&scenario.context(), &[]));
        assert_eq!(
            item(&readiness, "security.virtualization").observed,
            Observed::No
        );
        // Unverifiable findings are unknown, not failures.
        assert_eq!(
            item(&readiness, "security.lockdown").observed,
            Observed::Unknown
        );
        // Not applicable is a plain "no": the property does not hold.
        assert_eq!(
            item(&readiness, "security.secure_boot").observed,
            Observed::No
        );
    }

    #[test]
    fn tpm_1_2_does_not_satisfy_the_tpm_property() {
        let findings = vec![Finding::new(
            "security.tpm",
            tuxgate_core::Category::Security,
            "TPM",
            Status::Detected,
        )
        .value("TPM 1.2")];
        let readiness = attested_boot(&findings);
        assert_eq!(item(&readiness, "security.tpm").observed, Observed::No);
    }

    #[test]
    fn disabled_probes_give_unknown() {
        let readiness = attested_boot(&[]);
        assert_eq!(readiness.observed, 0);
        assert!(readiness
            .items
            .iter()
            .all(|i| i.observed == Observed::Unknown));
    }
}
