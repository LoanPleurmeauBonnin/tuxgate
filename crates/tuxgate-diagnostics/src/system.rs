//! Distribution, kernel and processor.

use tuxgate_core::{Category, Finding, FsError, Probe, Status, SystemContext};

use crate::parse;

fn unreadable(id: &str, title: &str, path: &str, error: &FsError) -> Finding {
    let status = match error {
        FsError::NotFound => Status::NotDetected,
        _ => Status::Unverifiable,
    };
    Finding::new(id, Category::System, title, status)
        .file(path)
        .note(format!("{path}: {error}"))
}

/// Identifies the distribution from `os-release`.
#[derive(Debug)]
pub struct DistroProbe;

impl Probe for DistroProbe {
    fn id(&self) -> &'static str {
        "distro"
    }

    fn description(&self) -> &'static str {
        "Linux distribution and version, from /etc/os-release"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        const ID: &str = "system.distribution";
        const TITLE: &str = "Distribution";
        let primary = "/etc/os-release";
        let fallback = "/usr/lib/os-release";

        let (path, text) = match ctx.read_to_string(primary) {
            Ok(text) => (primary, text),
            Err(FsError::NotFound) => match ctx.read_to_string(fallback) {
                Ok(text) => (fallback, text),
                Err(error) => return vec![unreadable(ID, TITLE, fallback, &error)],
            },
            Err(error) => return vec![unreadable(ID, TITLE, primary, &error)],
        };

        let fields = parse::key_values(&text);
        let get = |key: &str| {
            fields
                .get(key)
                .map(String::as_str)
                .filter(|v| !v.is_empty())
        };
        let name = get("PRETTY_NAME").or(get("NAME")).unwrap_or("unknown");
        let id = get("ID").unwrap_or("unknown");
        let like = get("ID_LIKE").unwrap_or("");
        let version = get("VERSION_ID").or(get("BUILD_ID"));

        let mut value = name.to_string();
        if let Some(version) = version {
            value.push_str(&format!(" ({version})"));
        }

        let family = if id == "cachyos" {
            "CachyOS: the distribution Tuxgate is developed for."
        } else if id == "arch" || like.split_whitespace().any(|l| l == "arch") {
            "Arch-based: the Tuxgate package builds here with makepkg."
        } else {
            "Not Arch-based: the diagnostics work, but no package is provided for this distribution."
        };

        vec![Finding::new(ID, Category::System, TITLE, Status::Detected)
            .value(value)
            .file(path)
            .note(format!("ID={id}"))
            .note(family)]
    }
}

/// The CachyOS kernel package a release string corresponds to, if any.
///
/// `6.17.9-2-cachyos-bore` gives `linux-cachyos-bore`.
pub fn cachyos_kernel_package(release: &str) -> Option<String> {
    let start = release.find("cachyos")?;
    let suffix = &release[start..];
    let valid = suffix
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    valid.then(|| format!("linux-{suffix}"))
}

/// Reports the running kernel and whether it is a CachyOS build.
#[derive(Debug)]
pub struct KernelProbe;

impl Probe for KernelProbe {
    fn id(&self) -> &'static str {
        "kernel"
    }

    fn description(&self) -> &'static str {
        "Kernel release, CachyOS kernel variant and machine architecture"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        let mut findings = Vec::new();
        let release_path = "/proc/sys/kernel/osrelease";

        match ctx.read_trimmed(release_path) {
            Ok(release) if !release.is_empty() => {
                findings.push(
                    Finding::new(
                        "system.kernel",
                        Category::System,
                        "Kernel",
                        Status::Detected,
                    )
                    .value(release.clone())
                    .file(release_path),
                );

                let flavour = match cachyos_kernel_package(&release) {
                    Some(package) => {
                        let mut finding = Finding::new(
                            "system.kernel_flavour",
                            Category::System,
                            "CachyOS kernel",
                            Status::Detected,
                        )
                        .value(package.clone())
                        .derived(release_path);
                        if package.contains("-eac") {
                            finding = finding.note(
                                "This is the CachyOS kernel built for attested boot (Easy \
                                 Anti-Cheat Linux v2). It has no connection with Riot Vanguard.",
                            );
                        }
                        finding
                    }
                    None => Finding::new(
                        "system.kernel_flavour",
                        Category::System,
                        "CachyOS kernel",
                        Status::NotDetected,
                    )
                    .derived(release_path)
                    .note("The running kernel is not a CachyOS build."),
                };
                findings.push(flavour.note(
                    "Tuxgate is a user-space program and loads no kernel module, so it works \
                     the same on every kernel variant.",
                ));
            }
            Ok(_) => findings.push(
                Finding::new(
                    "system.kernel",
                    Category::System,
                    "Kernel",
                    Status::Unverifiable,
                )
                .file(release_path)
                .note("the file is empty"),
            ),
            Err(error) => {
                findings.push(unreadable("system.kernel", "Kernel", release_path, &error));
            }
        }

        let arch_path = "/proc/sys/kernel/arch";
        findings.push(match ctx.read_trimmed(arch_path) {
            Ok(arch) if !arch.is_empty() => {
                let finding = Finding::new(
                    "system.architecture",
                    Category::System,
                    "Architecture",
                    Status::Detected,
                )
                .value(arch.clone())
                .file(arch_path);
                if arch == "x86_64" {
                    finding
                } else {
                    finding.note("Riot's PC games are x86_64 Windows programs.")
                }
            }
            Ok(_) | Err(_) => Finding::new(
                "system.architecture",
                Category::System,
                "Architecture",
                Status::Unverifiable,
            )
            .file(arch_path)
            .note("Not exposed by this kernel (the file exists from Linux 6.1)."),
        });

        findings
    }
}

/// Reports the processor model and its virtualisation extensions.
#[derive(Debug)]
pub struct CpuProbe;

impl Probe for CpuProbe {
    fn id(&self) -> &'static str {
        "cpu"
    }

    fn description(&self) -> &'static str {
        "Processor model and hardware virtualisation extensions, from /proc/cpuinfo"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        let path = "/proc/cpuinfo";
        let text = match ctx.read_to_string(path) {
            Ok(text) => text,
            Err(error) => return vec![unreadable("system.cpu", "Processor", path, &error)],
        };

        let model = parse::cpuinfo_field(&text, "model name")
            .or_else(|| parse::cpuinfo_field(&text, "Model"))
            .or_else(|| parse::cpuinfo_field(&text, "Hardware"));
        let cpu = match model {
            Some(model) => Finding::new(
                "system.cpu",
                Category::System,
                "Processor",
                Status::Detected,
            )
            .value(model),
            None => Finding::new(
                "system.cpu",
                Category::System,
                "Processor",
                Status::Unverifiable,
            )
            .note("no model name field"),
        }
        .file(path);

        let flags = parse::cpu_flags(&text);
        let has = |flag: &str| flags.iter().any(|f| f == flag);
        let extension = if has("vmx") {
            Some("Intel VT-x")
        } else if has("svm") {
            Some("AMD-V")
        } else {
            None
        };
        let virtualization = match extension {
            Some(name) => Finding::new(
                "system.cpu_virtualization",
                Category::System,
                "CPU virtualisation extensions",
                Status::Detected,
            )
            .value(name),
            None => Finding::new(
                "system.cpu_virtualization",
                Category::System,
                "CPU virtualisation extensions",
                Status::NotDetected,
            )
            .note(
                "Neither vmx nor svm is advertised. They may be disabled in the firmware, or \
                 hidden because this system is itself a virtual machine.",
            ),
        }
        .file(path);

        vec![cpu, virtualization]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::finding::find;
    use tuxgate_core::testing::{scenarios, Fixture};

    #[test]
    fn recognises_cachyos() {
        let scenario = scenarios::cachyos_desktop();
        let findings = DistroProbe.run(&scenario.context());
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].status, Status::Detected);
        assert_eq!(findings[0].value.as_deref(), Some("CachyOS (rolling)"));
        assert!(findings[0]
            .notes
            .iter()
            .any(|n| n.contains("developed for")));
    }

    #[test]
    fn recognises_arch_and_foreign_distributions() {
        let arch = scenarios::arch_minimal();
        let findings = DistroProbe.run(&arch.context());
        assert!(findings[0].notes.iter().any(|n| n.contains("Arch-based")));

        let fedora = Fixture::new().file(
            "/usr/lib/os-release",
            "NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=43\n",
        );
        let findings = DistroProbe.run(&fedora.context());
        assert_eq!(findings[0].value.as_deref(), Some("Fedora Linux (43)"));
        assert!(findings[0]
            .notes
            .iter()
            .any(|n| n.contains("Not Arch-based")));
        assert_eq!(findings[0].evidence[0].source, "/usr/lib/os-release");
    }

    #[test]
    fn missing_os_release_is_not_detected() {
        let fixture = Fixture::new();
        let findings = DistroProbe.run(&fixture.context());
        assert_eq!(findings[0].status, Status::NotDetected);
    }

    #[test]
    fn maps_release_strings_to_kernel_packages() {
        let cases = [
            ("6.17.9-2-cachyos", Some("linux-cachyos")),
            ("6.17.9-2-cachyos-bore", Some("linux-cachyos-bore")),
            ("6.12.58-1-cachyos-lts", Some("linux-cachyos-lts")),
            ("6.17.9-2-cachyos-eac", Some("linux-cachyos-eac")),
            (
                "6.17.9-2-cachyos-rt-bore-lto",
                Some("linux-cachyos-rt-bore-lto"),
            ),
            ("6.17.8-arch1-1", None),
            ("6.8.0-45-generic", None),
        ];
        for (release, expected) in cases {
            assert_eq!(
                cachyos_kernel_package(release).as_deref(),
                expected,
                "{release}"
            );
        }
    }

    #[test]
    fn reports_kernel_and_flavour() {
        let scenario = scenarios::cachyos_attested();
        let findings = KernelProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "system.kernel").and_then(|f| f.value.as_deref()),
            Some("6.17.9-2-cachyos-eac")
        );
        let flavour = find(&findings, "system.kernel_flavour").expect("flavour");
        assert_eq!(flavour.value.as_deref(), Some("linux-cachyos-eac"));
        assert!(flavour
            .notes
            .iter()
            .any(|n| n.contains("no connection with Riot Vanguard")));
        assert_eq!(
            find(&findings, "system.architecture").and_then(|f| f.value.as_deref()),
            Some("x86_64")
        );
    }

    #[test]
    fn non_cachyos_kernel_is_reported_as_such() {
        let scenario = scenarios::arch_minimal();
        let findings = KernelProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "system.kernel_flavour").map(|f| f.status),
            Some(Status::NotDetected)
        );
    }

    #[test]
    fn reports_cpu_and_extensions() {
        let amd = scenarios::cachyos_desktop();
        let findings = CpuProbe.run(&amd.context());
        assert!(find(&findings, "system.cpu")
            .and_then(|f| f.value.as_deref())
            .is_some_and(|v| v.contains("Ryzen")));
        assert_eq!(
            find(&findings, "system.cpu_virtualization").and_then(|f| f.value.as_deref()),
            Some("AMD-V")
        );

        let intel = scenarios::cachyos_attested();
        let findings = CpuProbe.run(&intel.context());
        assert_eq!(
            find(&findings, "system.cpu_virtualization").and_then(|f| f.value.as_deref()),
            Some("Intel VT-x")
        );

        let vm = scenarios::vm_guest();
        let findings = CpuProbe.run(&vm.context());
        assert_eq!(
            find(&findings, "system.cpu_virtualization").map(|f| f.status),
            Some(Status::NotDetected)
        );
    }
}
