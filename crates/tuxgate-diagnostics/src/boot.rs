//! The boot manager.

use tuxgate_core::efi::{self, LOADER_GUID};
use tuxgate_core::{Category, Finding, FsError, Probe, Status, SystemContext};

/// Boot managers Tuxgate can recognise from their files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootManager {
    SystemdBoot,
    Limine,
    Grub,
    Refind,
}

impl BootManager {
    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            BootManager::SystemdBoot => "systemd-boot",
            BootManager::Limine => "Limine",
            BootManager::Grub => "GRUB",
            BootManager::Refind => "rEFInd",
        }
    }

    /// Files whose presence indicates the boot manager is installed.
    fn markers(self) -> &'static [&'static str] {
        match self {
            BootManager::SystemdBoot => &[
                "/boot/loader/loader.conf",
                "/efi/loader/loader.conf",
                "/boot/efi/loader/loader.conf",
            ],
            BootManager::Limine => &[
                "/boot/limine.conf",
                "/boot/limine/limine.conf",
                "/boot/EFI/limine/limine.conf",
                "/boot/EFI/BOOT/limine.conf",
                "/etc/default/limine",
            ],
            BootManager::Grub => &["/boot/grub/grub.cfg", "/boot/grub2/grub.cfg"],
            BootManager::Refind => &[
                "/boot/EFI/refind/refind.conf",
                "/boot/efi/EFI/refind/refind.conf",
                "/efi/EFI/refind/refind.conf",
            ],
        }
    }

    const ALL: [BootManager; 4] = [
        BootManager::SystemdBoot,
        BootManager::Limine,
        BootManager::Grub,
        BootManager::Refind,
    ];
}

/// The description the running boot loader left in the `LoaderInfo` EFI
/// variable, for loaders that implement the systemd Boot Loader Interface.
pub fn loader_info(ctx: &SystemContext) -> Option<String> {
    efi::read_var(ctx, "LoaderInfo", LOADER_GUID)
        .ok()
        .map(|data| efi::utf16le_to_string(&data))
        .filter(|text| !text.is_empty())
}

/// Boot managers whose configuration files are present.
pub fn installed_boot_managers(ctx: &SystemContext) -> Vec<(BootManager, &'static str)> {
    BootManager::ALL
        .iter()
        .filter_map(|manager| {
            manager
                .markers()
                .iter()
                .find(|path| ctx.is_file(path))
                .map(|path| (*manager, *path))
        })
        .collect()
}

const MEASUREMENT_NOTE: &str = "According to the CachyOS wiki, systemd-boot and GRUB record \
     TPM boot measurements, while Limine and rEFInd do not produce measurements that verify.";

/// Reports which boot manager started the system.
#[derive(Debug)]
pub struct BootManagerProbe;

impl Probe for BootManagerProbe {
    fn id(&self) -> &'static str {
        "boot_manager"
    }

    fn description(&self) -> &'static str {
        "Boot manager in use, from EFI variables and configuration files"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        const ID: &str = "boot.manager";
        const TITLE: &str = "Boot manager";

        if let Some(info) = loader_info(ctx) {
            return vec![Finding::new(ID, Category::Boot, TITLE, Status::Detected)
                .value(info)
                .file(efi::var_path("LoaderInfo", LOADER_GUID))
                .note("Reported by the boot loader that started this session.")
                .note(MEASUREMENT_NOTE)];
        }

        let installed = installed_boot_managers(ctx);
        if !installed.is_empty() {
            let names: Vec<_> = installed.iter().map(|(m, _)| m.name()).collect();
            let mut finding =
                Finding::new(ID, Category::Boot, TITLE, Status::Detected).value(names.join(", "));
            for (_, path) in &installed {
                finding = finding.file(*path);
            }
            if installed.len() > 1 {
                finding = finding.note(
                    "Several boot managers have files installed; which one starts the system \
                     could not be determined.",
                );
            }
            return vec![finding
                .note("Identified from configuration files, not from the running session.")
                .note(MEASUREMENT_NOTE)];
        }

        // Nothing found. The ESP is commonly mounted so that only root can
        // list it; say "cannot tell" rather than "absent" in that case.
        let unreadable = ["/boot", "/boot/efi", "/efi"]
            .iter()
            .any(|dir| matches!(ctx.list_dir(dir), Err(FsError::PermissionDenied)));
        let has_boot_dir = ctx.is_dir("/boot") || ctx.is_dir("/efi");
        let finding = if unreadable {
            Finding::new(ID, Category::Boot, TITLE, Status::Unverifiable).note(
                "The boot partition is not readable without administrator rights on this \
                 system, and the boot loader did not identify itself through EFI variables.",
            )
        } else if has_boot_dir {
            Finding::new(ID, Category::Boot, TITLE, Status::NotDetected)
                .note("No known boot manager configuration was found.")
        } else {
            Finding::new(ID, Category::Boot, TITLE, Status::Unverifiable)
                .note("No boot directory is visible.")
        };
        vec![finding.file("/boot")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::testing::{scenarios, Fixture};

    #[test]
    fn prefers_the_running_loader_identity() {
        let scenario = scenarios::cachyos_desktop();
        let findings = BootManagerProbe.run(&scenario.context());
        assert_eq!(findings[0].status, Status::Detected);
        assert_eq!(
            findings[0].value.as_deref(),
            Some("systemd-boot 258.2-1-arch")
        );
    }

    #[test]
    fn falls_back_to_configuration_files() {
        let scenario = scenarios::arch_minimal();
        let findings = BootManagerProbe.run(&scenario.context());
        assert_eq!(findings[0].value.as_deref(), Some("GRUB"));
        assert!(findings[0]
            .notes
            .iter()
            .any(|n| n.contains("configuration files")));
    }

    #[test]
    fn reports_ambiguity_when_several_are_installed() {
        let fixture = Fixture::new()
            .file("/boot/limine.conf", "timeout: 5\n")
            .file("/boot/grub/grub.cfg", "");
        let findings = BootManagerProbe.run(&fixture.context());
        assert_eq!(findings[0].value.as_deref(), Some("Limine, GRUB"));
        assert!(findings[0].notes.iter().any(|n| n.contains("Several")));
    }

    #[test]
    fn empty_boot_directory_is_not_detected() {
        let fixture = Fixture::new().dir("/boot");
        let findings = BootManagerProbe.run(&fixture.context());
        assert_eq!(findings[0].status, Status::NotDetected);
    }

    #[test]
    fn no_boot_directory_is_unverifiable() {
        let fixture = Fixture::new();
        let findings = BootManagerProbe.run(&fixture.context());
        assert_eq!(findings[0].status, Status::Unverifiable);
    }
}
