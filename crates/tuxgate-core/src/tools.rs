//! External programs Tuxgate can use when they are installed.
//!
//! None of them is required: every feature degrades to an `Unverifiable`
//! finding or an explanation when its tool is missing. The list is the
//! single source of truth for the diagnostics, the documentation and the
//! package's optional dependencies.

/// A program Tuxgate may call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalTool {
    /// Executable name.
    pub program: &'static str,
    /// Arch Linux package providing it.
    pub package: &'static str,
    /// What Tuxgate uses it for.
    pub purpose: &'static str,
    /// True when the tool is only used after an explicit user confirmation
    /// and may request elevated privileges.
    pub privileged_use: bool,
}

/// Every external program Tuxgate knows how to use.
pub const EXTERNAL_TOOLS: &[ExternalTool] = &[
    ExternalTool {
        program: "bootctl",
        package: "systemd",
        purpose: "list boot loader entries",
        privileged_use: false,
    },
    ExternalTool {
        program: "systemctl",
        package: "systemd",
        purpose: "reboot into a chosen boot entry, after confirmation",
        privileged_use: true,
    },
    ExternalTool {
        program: "efibootmgr",
        package: "efibootmgr",
        purpose: "select Windows for the next boot only, after confirmation",
        privileged_use: true,
    },
    ExternalTool {
        program: "pkexec",
        package: "polkit",
        purpose: "ask for administrator rights for the single efibootmgr call",
        privileged_use: true,
    },
    ExternalTool {
        program: "lsblk",
        package: "util-linux",
        purpose: "look for Windows partitions",
        privileged_use: false,
    },
    ExternalTool {
        program: "vulkaninfo",
        package: "vulkan-tools",
        purpose: "confirm that a Vulkan driver actually loads",
        privileged_use: false,
    },
    ExternalTool {
        program: "wine",
        package: "wine",
        purpose: "report the installed Wine version",
        privileged_use: false,
    },
    ExternalTool {
        program: "systemd-detect-virt",
        package: "systemd",
        purpose: "identify a hypervisor or container",
        privileged_use: false,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_unique() {
        let mut names: Vec<_> = EXTERNAL_TOOLS.iter().map(|t| t.program).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before);
    }

    #[test]
    fn privileged_tools_say_they_need_confirmation() {
        for tool in EXTERNAL_TOOLS.iter().filter(|t| t.privileged_use) {
            assert!(
                tool.purpose.contains("confirmation") || tool.program == "pkexec",
                "{} must state that it runs only after confirmation",
                tool.program
            );
        }
    }
}
