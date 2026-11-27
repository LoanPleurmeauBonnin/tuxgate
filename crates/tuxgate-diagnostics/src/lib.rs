//! Read-only system probes.
//!
//! Each probe looks at one subject and reports [`tuxgate_core::Finding`]s.
//! Probes never modify the system and never ask for privileges: what cannot
//! be read is reported as unverifiable.

pub mod boot;
pub mod gaming;
pub mod graphics;
pub mod parse;
pub mod readiness;
pub mod security;
pub mod system;
pub mod tools;

use tuxgate_core::{Finding, Probe, ProbeRegistry, SystemContext};

/// Every probe, in display order.
fn all_probes() -> Vec<Box<dyn Probe>> {
    vec![
        Box::new(system::DistroProbe),
        Box::new(system::KernelProbe),
        Box::new(system::CpuProbe),
        Box::new(graphics::GpuProbe),
        Box::new(graphics::VulkanProbe),
        Box::new(gaming::WineProbe),
        Box::new(gaming::ProtonProbe),
        Box::new(security::SecureBootProbe),
        Box::new(security::TpmProbe),
        Box::new(security::IommuProbe),
        Box::new(security::HardeningProbe),
        Box::new(security::VirtualizationProbe),
        Box::new(boot::BootManagerProbe),
        Box::new(tools::ToolsProbe),
    ]
}

/// The registry holding every built-in probe.
pub fn default_registry() -> ProbeRegistry {
    let mut registry = ProbeRegistry::new();
    for probe in all_probes() {
        registry
            .register(probe)
            .expect("built-in probe identifiers are unique");
    }
    registry
}

/// Runs every built-in probe except the disabled ones.
pub fn run_all(ctx: &SystemContext, disabled: &[String]) -> Vec<Finding> {
    default_registry().run(ctx, disabled)
}

/// True when the tree looks like a Linux system with sysfs mounted. Lets
/// probes tell "feature absent" from "nothing to look at".
pub(crate) fn sysfs_available(ctx: &SystemContext) -> bool {
    ctx.is_dir("/sys/class") || ctx.is_dir("/sys/kernel") || ctx.is_dir("/sys/bus")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::finding::find;
    use tuxgate_core::testing::{scenarios, Fixture};
    use tuxgate_core::Status;

    #[test]
    fn registry_has_unique_documented_probes() {
        let registry = default_registry();
        let described = registry.describe();
        assert_eq!(described.len(), 14);
        for (id, description) in described {
            assert!(!id.is_empty());
            assert!(!description.is_empty(), "probe {id} has no description");
        }
    }

    #[test]
    fn finding_identifiers_are_unique_in_every_scenario() {
        for scenario in [
            scenarios::cachyos_desktop(),
            scenarios::cachyos_attested(),
            scenarios::arch_minimal(),
            scenarios::vm_guest(),
        ] {
            let findings = run_all(&scenario.context(), &[]);
            let mut ids: Vec<_> = findings.iter().map(|f| f.id.clone()).collect();
            ids.sort();
            let total = ids.len();
            ids.dedup();
            assert_eq!(ids.len(), total, "duplicate finding identifiers");
        }
    }

    #[test]
    fn an_empty_tree_produces_no_false_detection() {
        // Nothing to read: no finding may claim something was detected.
        let fixture = Fixture::new();
        let findings = run_all(&fixture.context(), &[]);
        assert!(!findings.is_empty());
        for finding in &findings {
            assert_ne!(
                finding.status,
                Status::Detected,
                "{} claims a detection on an empty tree",
                finding.id
            );
        }
    }

    #[test]
    fn security_findings_carry_the_attestation_disclaimer() {
        let scenario = scenarios::cachyos_desktop();
        let findings = run_all(&scenario.context(), &[]);
        for id in [
            "security.secure_boot",
            "security.tpm",
            "security.iommu",
            "security.lockdown",
            "security.module_signatures",
        ] {
            let finding = find(&findings, id).expect(id);
            assert!(
                finding
                    .notes
                    .iter()
                    .any(|n| n == tuxgate_core::finding::ATTESTATION_DISCLAIMER),
                "{id} lacks the disclaimer"
            );
        }
    }

    #[test]
    fn disabled_probes_are_skipped() {
        let scenario = scenarios::cachyos_desktop();
        let findings = run_all(
            &scenario.context(),
            &["wine".to_string(), "tools".to_string()],
        );
        assert!(find(&findings, "gaming.wine").is_none());
        assert!(findings.iter().all(|f| !f.id.starts_with("tools.")));
        assert!(find(&findings, "system.kernel").is_some());
    }
}
