//! Platform security features: firmware, Secure Boot, TPM, IOMMU, kernel
//! hardening and virtualisation.
//!
//! Everything here is a local observation. None of it is an attestation,
//! and none of it is recognised by any anti-cheat; every finding says so.

use tuxgate_core::efi::{self, EFIVARS_DIR, EFI_DIR, EFI_GLOBAL_GUID};
use tuxgate_core::{Category, CommandError, Finding, FsError, Probe, Status, SystemContext};

use crate::{parse, sysfs_available};

fn security(id: &str, title: &str, status: Status) -> Finding {
    Finding::new(id, Category::Security, title, status)
}

/// Reports the firmware type and the Secure Boot state.
#[derive(Debug)]
pub struct SecureBootProbe;

impl Probe for SecureBootProbe {
    fn id(&self) -> &'static str {
        "secure_boot"
    }

    fn description(&self) -> &'static str {
        "UEFI firmware and Secure Boot state, from EFI variables"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        const SB_ID: &str = "security.secure_boot";
        const SB_TITLE: &str = "Secure Boot";

        if !sysfs_available(ctx) && !ctx.is_dir(EFI_DIR) {
            return vec![
                security("security.uefi", "UEFI firmware", Status::Unverifiable)
                    .file(EFI_DIR)
                    .note("sysfs is not available."),
                security(SB_ID, SB_TITLE, Status::Unverifiable)
                    .note("sysfs is not available.")
                    .not_an_attestation(),
            ];
        }

        if !efi::booted_with_uefi(ctx) {
            return vec![
                security("security.uefi", "UEFI firmware", Status::NotDetected)
                    .file(EFI_DIR)
                    .note("The system was booted in legacy BIOS mode, or the kernel does not expose EFI runtime services."),
                security(SB_ID, SB_TITLE, Status::NotApplicable)
                    .note("Secure Boot requires UEFI boot.")
                    .not_an_attestation(),
            ];
        }

        let uefi = security("security.uefi", "UEFI firmware", Status::Detected)
            .value("UEFI")
            .file(EFI_DIR);

        let path = efi::var_path("SecureBoot", EFI_GLOBAL_GUID);
        let mut secure_boot = match efi::read_u8(ctx, "SecureBoot", EFI_GLOBAL_GUID) {
            Ok(1) => security(SB_ID, SB_TITLE, Status::Detected)
                .value("enabled")
                .note(
                    "Secure Boot being enabled does not tell a remote party which kernel was \
                     booted. An anti-cheat would have to verify the boot chain itself.",
                ),
            Ok(0) => security(SB_ID, SB_TITLE, Status::NotDetected).value("disabled"),
            Ok(other) => security(SB_ID, SB_TITLE, Status::Unverifiable)
                .note(format!("Unexpected SecureBoot value {other}.")),
            Err(FsError::NotFound) if !ctx.is_dir(EFIVARS_DIR) => {
                security(SB_ID, SB_TITLE, Status::Unverifiable)
                    .note("efivarfs is not mounted, so EFI variables cannot be read.")
            }
            Err(FsError::NotFound) => security(SB_ID, SB_TITLE, Status::Unverifiable)
                .note("The firmware does not expose a SecureBoot variable."),
            Err(error) => security(SB_ID, SB_TITLE, Status::Unverifiable)
                .note(format!("SecureBoot variable: {error}")),
        }
        .file(path);

        if efi::read_u8(ctx, "SetupMode", EFI_GLOBAL_GUID) == Ok(1) {
            secure_boot = secure_boot.note(
                "The firmware is in Setup Mode: Secure Boot keys can be enrolled and Secure \
                 Boot is not enforcing.",
            );
        }

        vec![uefi, secure_boot.not_an_attestation()]
    }
}

/// Reports the Trusted Platform Module.
#[derive(Debug)]
pub struct TpmProbe;

impl Probe for TpmProbe {
    fn id(&self) -> &'static str {
        "tpm"
    }

    fn description(&self) -> &'static str {
        "Trusted Platform Module presence and specification version, from sysfs"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        const ID: &str = "security.tpm";
        const TITLE: &str = "TPM";
        let class_dir = "/sys/class/tpm";
        let absent_note = "No TPM device is exposed by the kernel. A firmware TPM (AMD fTPM, \
             Intel PTT) may be present but disabled in the firmware settings.";

        let finding = match ctx.list_dir(class_dir) {
            Ok(devices) => match devices.iter().find(|d| d.starts_with("tpm")) {
                Some(device) => {
                    let version_path = format!("{class_dir}/{device}/tpm_version_major");
                    match ctx.read_trimmed(&version_path).as_deref() {
                        Ok("2") => security(ID, TITLE, Status::Detected)
                            .value("TPM 2.0")
                            .file(version_path),
                        Ok("1") => security(ID, TITLE, Status::Detected)
                            .value("TPM 1.2")
                            .file(version_path)
                            .note("Riot requires TPM 2.0 on Windows; TPM 1.2 does not meet that."),
                        Ok(other) => security(ID, TITLE, Status::Unverifiable)
                            .file(version_path)
                            .note(format!("Unexpected TPM version '{other}'.")),
                        Err(_) => security(ID, TITLE, Status::Unverifiable)
                            .file(version_path)
                            .note(
                                "A TPM device exists but its version is not exposed (the \
                                 attribute exists from Linux 5.5).",
                            ),
                    }
                }
                None => security(ID, TITLE, Status::NotDetected)
                    .file(class_dir)
                    .note(absent_note),
            },
            Err(FsError::NotFound) if sysfs_available(ctx) => {
                security(ID, TITLE, Status::NotDetected)
                    .file(class_dir)
                    .note(absent_note)
            }
            Err(error) => security(ID, TITLE, Status::Unverifiable)
                .file(class_dir)
                .note(format!("{class_dir}: {error}")),
        };

        vec![finding
            .note(
                "A TPM being present is not measured boot: nothing here shows that boot \
                 measurements were taken or verified.",
            )
            .not_an_attestation()]
    }
}

/// Reports whether an IOMMU is active.
#[derive(Debug)]
pub struct IommuProbe;

impl Probe for IommuProbe {
    fn id(&self) -> &'static str {
        "iommu"
    }

    fn description(&self) -> &'static str {
        "IOMMU (Intel VT-d, AMD-Vi) activity, from sysfs and the kernel command line"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        const ID: &str = "security.iommu";
        const TITLE: &str = "IOMMU";
        let groups_dir = "/sys/kernel/iommu_groups";
        let units_dir = "/sys/class/iommu";

        if !sysfs_available(ctx) {
            return vec![security(ID, TITLE, Status::Unverifiable)
                .file(groups_dir)
                .note("sysfs is not available.")
                .not_an_attestation()];
        }

        let groups = ctx.list_dir(groups_dir).map(|g| g.len());
        let units = ctx.list_dir(units_dir).unwrap_or_default();

        let mut finding = match groups {
            Ok(count) if count > 0 => {
                let value = if units.is_empty() {
                    format!("active, {count} groups")
                } else {
                    format!("active, {count} groups ({})", units.join(", "))
                };
                security(ID, TITLE, Status::Detected).value(value)
            }
            Ok(_) | Err(FsError::NotFound) => security(ID, TITLE, Status::NotDetected).note(
                "No IOMMU group exists. Enable VT-d (Intel) or AMD-Vi / IOMMU (AMD) in the \
                 firmware; Intel systems may also need intel_iommu=on on the kernel command line.",
            ),
            Err(error) => {
                security(ID, TITLE, Status::Unverifiable).note(format!("{groups_dir}: {error}"))
            }
        }
        .file(groups_dir);

        if let Ok(cmdline) = ctx.read_to_string("/proc/cmdline") {
            let passthrough = parse::cmdline_value(&cmdline, "iommu.passthrough") == Some("1")
                || parse::cmdline_value(&cmdline, "iommu") == Some("pt");
            if passthrough {
                finding = finding.file("/proc/cmdline").note(
                    "The kernel command line selects IOMMU passthrough: devices are not \
                     restricted by default, which weakens DMA protection.",
                );
            }
        }

        vec![finding.not_an_attestation()]
    }
}

/// Reports kernel hardening settings that attested-boot models rely on.
#[derive(Debug)]
pub struct HardeningProbe;

impl Probe for HardeningProbe {
    fn id(&self) -> &'static str {
        "hardening"
    }

    fn description(&self) -> &'static str {
        "Kernel lockdown, module signature enforcement, kexec and active security modules"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        vec![
            lockdown(ctx).not_an_attestation(),
            module_signatures(ctx).not_an_attestation(),
            kexec(ctx).not_an_attestation(),
            bpf_lsm(ctx).not_an_attestation(),
        ]
    }
}

fn lockdown(ctx: &SystemContext) -> Finding {
    const ID: &str = "security.lockdown";
    const TITLE: &str = "Kernel lockdown";
    let path = "/sys/kernel/security/lockdown";

    match ctx.read_to_string(path) {
        Ok(text) => match parse::bracketed(&text) {
            Some("none") => security(ID, TITLE, Status::NotDetected).value("none"),
            Some(mode) => security(ID, TITLE, Status::Detected).value(mode),
            None => security(ID, TITLE, Status::Unverifiable)
                .note("The lockdown file has an unexpected format."),
        },
        Err(FsError::NotFound) => security(ID, TITLE, Status::Unverifiable).note(
            "securityfs is not mounted, or the kernel was built without the lockdown \
             security module.",
        ),
        Err(error) => security(ID, TITLE, Status::Unverifiable).note(format!("{path}: {error}")),
    }
    .file(path)
}

fn module_signatures(ctx: &SystemContext) -> Finding {
    const ID: &str = "security.module_signatures";
    const TITLE: &str = "Module signature enforcement";
    let path = "/sys/module/module/parameters/sig_enforce";

    match ctx.read_trimmed(path).as_deref() {
        Ok("Y") | Ok("1") => security(ID, TITLE, Status::Detected).value("enforced"),
        Ok("N") | Ok("0") => security(ID, TITLE, Status::NotDetected)
            .value("not enforced")
            .note(
                "Unsigned kernel modules can be loaded (the kernel is then marked tainted). \
                 Kernel lockdown, when active, also refuses unsigned modules.",
            ),
        Ok(other) => {
            security(ID, TITLE, Status::Unverifiable).note(format!("Unexpected value '{other}'."))
        }
        Err(FsError::NotFound) => security(ID, TITLE, Status::Unverifiable)
            .note("Not exposed: the kernel may be built without module signature support."),
        Err(error) => security(ID, TITLE, Status::Unverifiable).note(format!("{path}: {error}")),
    }
    .file(path)
}

fn kexec(ctx: &SystemContext) -> Finding {
    const ID: &str = "security.kexec";
    const TITLE: &str = "kexec disabled";
    let path = "/proc/sys/kernel/kexec_load_disabled";

    match ctx.read_trimmed(path).as_deref() {
        Ok("0") => security(ID, TITLE, Status::NotDetected)
            .value("kexec allowed")
            .note("A new kernel can be loaded at runtime without going through the firmware."),
        Ok(value) if value.parse::<u32>().is_ok() => {
            security(ID, TITLE, Status::Detected).value("kexec disabled")
        }
        Ok(other) => {
            security(ID, TITLE, Status::Unverifiable).note(format!("Unexpected value '{other}'."))
        }
        Err(FsError::NotFound) if ctx.is_dir("/proc/sys/kernel") => {
            security(ID, TITLE, Status::NotApplicable)
                .note("The kernel was built without kexec support.")
        }
        Err(error) => security(ID, TITLE, Status::Unverifiable).note(format!("{path}: {error}")),
    }
    .file(path)
}

fn bpf_lsm(ctx: &SystemContext) -> Finding {
    const ID: &str = "security.bpf_lsm";
    const TITLE: &str = "BPF security module";
    let path = "/sys/kernel/security/lsm";

    match ctx.read_trimmed(path) {
        Ok(list) => {
            let active = list.split(',').any(|lsm| lsm.trim() == "bpf");
            let status = if active {
                Status::Detected
            } else {
                Status::NotDetected
            };
            security(ID, TITLE, status).value(format!("active modules: {list}"))
        }
        Err(FsError::NotFound) => {
            security(ID, TITLE, Status::Unverifiable).note("securityfs is not mounted.")
        }
        Err(error) => security(ID, TITLE, Status::Unverifiable).note(format!("{path}: {error}")),
    }
    .file(path)
}

/// Text shown whenever a hypervisor is found.
pub const VM_NOTE: &str = "Riot Vanguard refuses virtual machines (errors VAN 9100 and VAN 138). \
     Hiding a hypervisor from an anti-cheat is circumvention; Tuxgate does not help with it.";

fn dmi_hypervisor(vendor: &str, product: &str) -> Option<&'static str> {
    let haystack = format!("{vendor} {product}").to_ascii_lowercase();
    let table = [
        ("qemu", "QEMU"),
        ("kvm", "KVM"),
        ("vmware", "VMware"),
        ("virtualbox", "VirtualBox"),
        ("innotek", "VirtualBox"),
        ("xen", "Xen"),
        ("parallels", "Parallels"),
        ("bochs", "Bochs"),
        ("microsoft corporation virtual machine", "Hyper-V"),
    ];
    table
        .iter()
        .find(|(needle, _)| haystack.contains(needle))
        .map(|(_, name)| *name)
}

/// Reports whether the system runs inside a virtual machine.
#[derive(Debug)]
pub struct VirtualizationProbe;

impl Probe for VirtualizationProbe {
    fn id(&self) -> &'static str {
        "virtualization"
    }

    fn description(&self) -> &'static str {
        "Whether the system is a virtual machine, from systemd-detect-virt, CPU flags and DMI"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        const ID: &str = "security.virtualization";
        const TITLE: &str = "Virtual machine";
        let mut evidence_seen = false;
        let mut finding = security(ID, TITLE, Status::NotDetected);
        let mut detected: Vec<String> = Vec::new();

        // systemd-detect-virt prints the technology and exits 0, or prints
        // "none" and exits non-zero.
        match ctx.run("systemd-detect-virt", &[]) {
            Ok(output) => {
                evidence_seen = true;
                finding = finding.command("systemd-detect-virt");
                let name = output.stdout.trim();
                if output.success() && !name.is_empty() && name != "none" {
                    detected.push(name.to_string());
                }
            }
            Err(CommandError::NotFound | CommandError::Disabled) => {}
            Err(error) => {
                finding = finding.note(format!("systemd-detect-virt: {error}"));
            }
        }

        if let Ok(cpuinfo) = ctx.read_to_string("/proc/cpuinfo") {
            evidence_seen = true;
            finding = finding.file("/proc/cpuinfo");
            if parse::cpu_flags(&cpuinfo).iter().any(|f| f == "hypervisor") {
                detected.push("CPU hypervisor flag".to_string());
            }
        }

        let vendor = ctx.read_trimmed("/sys/class/dmi/id/sys_vendor");
        let product = ctx.read_trimmed("/sys/class/dmi/id/product_name");
        if vendor.is_ok() || product.is_ok() {
            evidence_seen = true;
            finding = finding.file("/sys/class/dmi/id");
            let vendor = vendor.unwrap_or_default();
            let product = product.unwrap_or_default();
            if let Some(name) = dmi_hypervisor(&vendor, &product) {
                detected.push(format!("{name} (DMI)"));
            }
        }

        if let Ok(kind) = ctx.read_trimmed("/sys/hypervisor/type") {
            evidence_seen = true;
            finding = finding.file("/sys/hypervisor/type");
            if !kind.is_empty() {
                detected.push(format!("{kind} (sysfs)"));
            }
        }

        if !evidence_seen {
            finding.status = Status::Unverifiable;
            return vec![finding.note("No source of virtualisation information could be read.")];
        }

        if detected.is_empty() {
            finding = finding.value("bare metal");
        } else {
            detected.dedup();
            finding.status = Status::Detected;
            finding = finding.value(detected.join(", ")).note(VM_NOTE);
        }
        vec![finding]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::finding::find;
    use tuxgate_core::testing::{efi_var_u8, scenarios, Fixture};

    #[test]
    fn secure_boot_enabled() {
        let scenario = scenarios::cachyos_desktop();
        let findings = SecureBootProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "security.uefi").map(|f| f.status),
            Some(Status::Detected)
        );
        let sb = find(&findings, "security.secure_boot").expect("sb");
        assert_eq!(sb.status, Status::Detected);
        assert_eq!(sb.value.as_deref(), Some("enabled"));
    }

    #[test]
    fn secure_boot_disabled() {
        let scenario = scenarios::arch_minimal();
        let findings = SecureBootProbe.run(&scenario.context());
        let sb = find(&findings, "security.secure_boot").expect("sb");
        assert_eq!(sb.status, Status::NotDetected);
        assert_eq!(sb.value.as_deref(), Some("disabled"));
    }

    #[test]
    fn secure_boot_not_applicable_on_bios() {
        let scenario = scenarios::vm_guest();
        let findings = SecureBootProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "security.uefi").map(|f| f.status),
            Some(Status::NotDetected)
        );
        assert_eq!(
            find(&findings, "security.secure_boot").map(|f| f.status),
            Some(Status::NotApplicable)
        );
    }

    #[test]
    fn secure_boot_unverifiable_without_efivarfs() {
        let fixture = Fixture::new().dir("/sys/firmware/efi").dir("/sys/class");
        let findings = SecureBootProbe.run(&fixture.context());
        let sb = find(&findings, "security.secure_boot").expect("sb");
        assert_eq!(sb.status, Status::Unverifiable);
        assert!(sb
            .notes
            .iter()
            .any(|n| n.contains("efivarfs is not mounted")));
    }

    #[test]
    fn setup_mode_is_flagged() {
        let fixture = Fixture::new()
            .bytes(
                &efi::var_path("SecureBoot", EFI_GLOBAL_GUID),
                &efi_var_u8(0),
            )
            .bytes(&efi::var_path("SetupMode", EFI_GLOBAL_GUID), &efi_var_u8(1));
        let findings = SecureBootProbe.run(&fixture.context());
        let sb = find(&findings, "security.secure_boot").expect("sb");
        assert!(sb.notes.iter().any(|n| n.contains("Setup Mode")));
    }

    #[test]
    fn tpm_versions() {
        let v2 = scenarios::cachyos_desktop();
        let findings = TpmProbe.run(&v2.context());
        assert_eq!(findings[0].value.as_deref(), Some("TPM 2.0"));

        let v1 = Fixture::new().file("/sys/class/tpm/tpm0/tpm_version_major", "1\n");
        let findings = TpmProbe.run(&v1.context());
        assert_eq!(findings[0].status, Status::Detected);
        assert_eq!(findings[0].value.as_deref(), Some("TPM 1.2"));
        assert!(findings[0]
            .notes
            .iter()
            .any(|n| n.contains("does not meet")));

        let old_kernel = Fixture::new().dir("/sys/class/tpm/tpm0");
        let findings = TpmProbe.run(&old_kernel.context());
        assert_eq!(findings[0].status, Status::Unverifiable);
    }

    #[test]
    fn tpm_absent() {
        let scenario = scenarios::arch_minimal();
        let findings = TpmProbe.run(&scenario.context());
        assert_eq!(findings[0].status, Status::NotDetected);
        assert!(findings[0].notes.iter().any(|n| n.contains("fTPM")));
    }

    #[test]
    fn iommu_states() {
        let on = scenarios::cachyos_desktop();
        let findings = IommuProbe.run(&on.context());
        assert_eq!(findings[0].status, Status::Detected);
        assert_eq!(
            findings[0].value.as_deref(),
            Some("active, 24 groups (ivhd0)")
        );

        let off = scenarios::arch_minimal();
        let findings = IommuProbe.run(&off.context());
        assert_eq!(findings[0].status, Status::NotDetected);
    }

    #[test]
    fn iommu_passthrough_is_flagged() {
        let fixture = Fixture::new()
            .dir("/sys/kernel/iommu_groups/0")
            .file("/proc/cmdline", "root=/dev/sda1 iommu=pt\n");
        let findings = IommuProbe.run(&fixture.context());
        assert_eq!(findings[0].status, Status::Detected);
        assert!(findings[0].notes.iter().any(|n| n.contains("passthrough")));
    }

    #[test]
    fn hardening_on_default_kernel() {
        let scenario = scenarios::cachyos_desktop();
        let findings = HardeningProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "security.lockdown").map(|f| f.status),
            Some(Status::NotDetected)
        );
        assert_eq!(
            find(&findings, "security.module_signatures").map(|f| f.status),
            Some(Status::NotDetected)
        );
        assert_eq!(
            find(&findings, "security.kexec").map(|f| f.status),
            Some(Status::NotDetected)
        );
        assert_eq!(
            find(&findings, "security.bpf_lsm").map(|f| f.status),
            Some(Status::Detected)
        );
    }

    #[test]
    fn hardening_on_attested_kernel() {
        let scenario = scenarios::cachyos_attested();
        let findings = HardeningProbe.run(&scenario.context());
        let lockdown = find(&findings, "security.lockdown").expect("lockdown");
        assert_eq!(lockdown.status, Status::Detected);
        assert_eq!(lockdown.value.as_deref(), Some("integrity"));
        for id in [
            "security.module_signatures",
            "security.kexec",
            "security.bpf_lsm",
        ] {
            assert_eq!(
                find(&findings, id).map(|f| f.status),
                Some(Status::Detected),
                "{id}"
            );
        }
    }

    #[test]
    fn hardening_unverifiable_without_securityfs() {
        let scenario = scenarios::vm_guest();
        let findings = HardeningProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "security.lockdown").map(|f| f.status),
            Some(Status::Unverifiable)
        );
        assert_eq!(
            find(&findings, "security.kexec").map(|f| f.status),
            Some(Status::NotApplicable)
        );
    }

    #[test]
    fn bare_metal_is_not_a_vm() {
        let scenario = scenarios::cachyos_desktop();
        let findings = VirtualizationProbe.run(&scenario.context());
        assert_eq!(findings[0].status, Status::NotDetected);
        assert_eq!(findings[0].value.as_deref(), Some("bare metal"));
    }

    #[test]
    fn vm_is_detected_with_a_warning() {
        let scenario = scenarios::vm_guest();
        let findings = VirtualizationProbe.run(&scenario.context());
        assert_eq!(findings[0].status, Status::Detected);
        let value = findings[0].value.as_deref().expect("value");
        assert!(value.contains("kvm"));
        assert!(value.contains("CPU hypervisor flag"));
        assert!(value.contains("QEMU (DMI)"));
        assert!(findings[0].notes.iter().any(|n| n == VM_NOTE));
    }

    #[test]
    fn vm_detection_without_any_source_is_unverifiable() {
        let fixture = Fixture::new();
        let findings = VirtualizationProbe.run(&fixture.context());
        assert_eq!(findings[0].status, Status::Unverifiable);
    }

    #[test]
    fn recognises_dmi_vendors() {
        assert_eq!(
            dmi_hypervisor("innotek GmbH", "VirtualBox"),
            Some("VirtualBox")
        );
        assert_eq!(
            dmi_hypervisor("Microsoft Corporation", "Virtual Machine"),
            Some("Hyper-V")
        );
        assert_eq!(
            dmi_hypervisor("Microsoft Corporation", "Surface Laptop"),
            None
        );
        assert_eq!(dmi_hypervisor("ASUS", "System Product Name"), None);
    }
}
