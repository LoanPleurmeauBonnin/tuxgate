//! The probe interface and its registry.
//!
//! A probe inspects one aspect of the system and returns findings. Probes
//! are read-only by contract: they may read files and run query commands,
//! never change anything.

use crate::context::SystemContext;
use crate::error::CoreError;
use crate::finding::Finding;

/// One diagnostic module.
pub trait Probe: Send + Sync {
    /// Stable identifier, used in configuration to disable the probe.
    fn id(&self) -> &'static str;

    /// One-line description of what the probe looks at.
    fn description(&self) -> &'static str;

    /// Inspects the system. Must not fail: anything that cannot be
    /// determined is reported as an `Unverifiable` finding.
    fn run(&self, ctx: &SystemContext) -> Vec<Finding>;
}

/// An ordered set of probes.
#[derive(Default)]
pub struct ProbeRegistry {
    probes: Vec<Box<dyn Probe>>,
}

impl std::fmt::Debug for ProbeRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProbeRegistry")
            .field("probes", &self.ids())
            .finish()
    }
}

impl ProbeRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a probe. Identifiers must be unique.
    pub fn register(&mut self, probe: Box<dyn Probe>) -> Result<(), CoreError> {
        if self.probes.iter().any(|p| p.id() == probe.id()) {
            return Err(CoreError::DuplicateProbe(probe.id().to_string()));
        }
        self.probes.push(probe);
        Ok(())
    }

    /// Identifiers of the registered probes, in execution order.
    pub fn ids(&self) -> Vec<&'static str> {
        self.probes.iter().map(|p| p.id()).collect()
    }

    /// Identifier and description of each probe.
    pub fn describe(&self) -> Vec<(&'static str, &'static str)> {
        self.probes
            .iter()
            .map(|p| (p.id(), p.description()))
            .collect()
    }

    /// Checks that every name in `disabled` is a registered probe.
    pub fn validate_disabled(&self, disabled: &[String]) -> Result<(), CoreError> {
        let ids = self.ids();
        match disabled.iter().find(|name| !ids.contains(&name.as_str())) {
            Some(name) => Err(CoreError::UnknownProbe {
                name: name.clone(),
                known: ids.join(", "),
            }),
            None => Ok(()),
        }
    }

    /// Runs every probe not listed in `disabled` and collects the findings.
    pub fn run(&self, ctx: &SystemContext, disabled: &[String]) -> Vec<Finding> {
        self.probes
            .iter()
            .filter(|p| !disabled.iter().any(|d| d == p.id()))
            .flat_map(|p| p.run(ctx))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::{Category, Status};
    use crate::testing::Fixture;

    struct Fixed(&'static str);

    impl Probe for Fixed {
        fn id(&self) -> &'static str {
            self.0
        }
        fn description(&self) -> &'static str {
            "test probe"
        }
        fn run(&self, _: &SystemContext) -> Vec<Finding> {
            vec![Finding::new(
                format!("{}.thing", self.0),
                Category::System,
                "Thing",
                Status::Detected,
            )]
        }
    }

    fn registry() -> ProbeRegistry {
        let mut registry = ProbeRegistry::new();
        registry.register(Box::new(Fixed("alpha"))).expect("alpha");
        registry.register(Box::new(Fixed("beta"))).expect("beta");
        registry
    }

    #[test]
    fn rejects_duplicate_identifiers() {
        let mut registry = registry();
        assert!(matches!(
            registry.register(Box::new(Fixed("alpha"))),
            Err(CoreError::DuplicateProbe(name)) if name == "alpha"
        ));
    }

    #[test]
    fn runs_probes_in_order() {
        let fixture = Fixture::new();
        let findings = registry().run(&fixture.context(), &[]);
        let ids: Vec<_> = findings.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["alpha.thing", "beta.thing"]);
    }

    #[test]
    fn skips_disabled_probes() {
        let fixture = Fixture::new();
        let findings = registry().run(&fixture.context(), &["alpha".to_string()]);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].id, "beta.thing");
    }

    #[test]
    fn rejects_unknown_disabled_names() {
        let registry = registry();
        assert!(registry.validate_disabled(&["beta".to_string()]).is_ok());
        let error = registry
            .validate_disabled(&["gamma".to_string()])
            .expect_err("unknown");
        assert!(error.to_string().contains("alpha, beta"));
    }
}
