//! Optional external programs.

use tuxgate_core::tools::EXTERNAL_TOOLS;
use tuxgate_core::{Category, Finding, Probe, Status, SystemContext};

/// Reports which optional programs are installed.
#[derive(Debug)]
pub struct ToolsProbe;

impl Probe for ToolsProbe {
    fn id(&self) -> &'static str {
        "tools"
    }

    fn description(&self) -> &'static str {
        "Optional programs Tuxgate can use when present"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        EXTERNAL_TOOLS
            .iter()
            .map(|tool| {
                let id = format!("tools.{}", tool.program);
                match ctx.find_program(tool.program) {
                    Some(path) => Finding::new(id, Category::Tools, tool.program, Status::Detected)
                        .value(path.clone())
                        .file(path),
                    None => Finding::new(id, Category::Tools, tool.program, Status::NotDetected)
                        .note(format!(
                            "Optional. Used to {} (package {}).",
                            tool.purpose, tool.package
                        )),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::finding::find;
    use tuxgate_core::testing::scenarios;

    #[test]
    fn reports_every_known_tool() {
        let scenario = scenarios::cachyos_desktop();
        let findings = ToolsProbe.run(&scenario.context());
        assert_eq!(findings.len(), EXTERNAL_TOOLS.len());
        assert_eq!(
            find(&findings, "tools.efibootmgr").and_then(|f| f.value.as_deref()),
            Some("/usr/bin/efibootmgr")
        );
    }

    #[test]
    fn missing_tools_name_their_package() {
        let scenario = scenarios::arch_minimal();
        let findings = ToolsProbe.run(&scenario.context());
        let vulkaninfo = find(&findings, "tools.vulkaninfo").expect("vulkaninfo");
        assert_eq!(vulkaninfo.status, Status::NotDetected);
        assert!(vulkaninfo.notes[0].contains("vulkan-tools"));
    }
}
