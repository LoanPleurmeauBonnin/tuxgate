//! Test support: throw-away system trees, a scripted command runner and
//! ready-made scenarios. Compiled only for tests or with the `testing`
//! feature; never part of the released binary.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::context::{
    resolve_under, CommandError, CommandOutput, CommandRunner, NullRunner, SystemContext,
};
use crate::efi::{var_path, EFI_GLOBAL_GUID, LOADER_GUID};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temporary directory laid out like a Linux root. Removed on drop.
#[derive(Debug)]
pub struct Fixture {
    root: PathBuf,
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

impl Fixture {
    /// Creates an empty tree.
    pub fn new() -> Self {
        let unique = format!(
            "tuxgate-fixture-{}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        );
        let root = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&root).expect("create fixture root");
        Self { root }
    }

    /// Writes a text file at an absolute path of the simulated system.
    #[must_use]
    pub fn file(self, absolute: &str, content: &str) -> Self {
        self.bytes(absolute, content.as_bytes())
    }

    /// Writes a binary file.
    #[must_use]
    pub fn bytes(self, absolute: &str, content: &[u8]) -> Self {
        let path = resolve_under(&self.root, absolute);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create fixture directory");
        }
        std::fs::write(&path, content).expect("write fixture file");
        self
    }

    /// Creates an empty directory.
    #[must_use]
    pub fn dir(self, absolute: &str) -> Self {
        std::fs::create_dir_all(resolve_under(&self.root, absolute))
            .expect("create fixture directory");
        self
    }

    /// The real directory backing the tree.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A context over this tree that refuses every command and has an empty
    /// environment.
    pub fn context(&self) -> SystemContext {
        SystemContext::new(&self.root, Box::new(NullRunner), BTreeMap::new())
    }

    /// A context over this tree with a scripted runner and environment.
    pub fn context_with(&self, runner: MockRunner, env: &[(&str, &str)]) -> SystemContext {
        let env = env
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        SystemContext::new(&self.root, Box::new(runner), env)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[derive(Debug, Default)]
struct MockState {
    captured: HashMap<String, Result<CommandOutput, CommandError>>,
    interactive: HashMap<String, Result<Option<i32>, CommandError>>,
    calls: Vec<String>,
}

/// A command runner that answers from a script and records what was asked.
/// Unscripted commands behave as if the program were not installed.
#[derive(Debug, Default, Clone)]
pub struct MockRunner {
    state: Arc<Mutex<MockState>>,
}

fn command_line(program: &str, args: &[&str]) -> String {
    std::iter::once(program)
        .chain(args.iter().copied())
        .collect::<Vec<_>>()
        .join(" ")
}

impl MockRunner {
    /// Creates a runner that knows no command.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MockState> {
        self.state.lock().expect("mock runner lock")
    }

    /// Scripts a successful command with the given standard output.
    #[must_use]
    pub fn on(self, line: &str, stdout: &str) -> Self {
        self.on_exit(line, 0, stdout, "")
    }

    /// Scripts a command with an explicit exit code and outputs.
    #[must_use]
    pub fn on_exit(self, line: &str, code: i32, stdout: &str, stderr: &str) -> Self {
        self.lock().captured.insert(
            line.to_string(),
            Ok(CommandOutput {
                code: Some(code),
                stdout: stdout.to_string(),
                stderr: stderr.to_string(),
            }),
        );
        self
    }

    /// Scripts a command that cannot be run.
    #[must_use]
    pub fn on_error(self, line: &str, error: CommandError) -> Self {
        self.lock().captured.insert(line.to_string(), Err(error));
        self
    }

    /// Scripts the exit code of an interactive command.
    #[must_use]
    pub fn on_interactive(self, line: &str, code: i32) -> Self {
        self.lock()
            .interactive
            .insert(line.to_string(), Ok(Some(code)));
        self
    }

    /// Every command line requested so far, in order. Interactive commands
    /// are prefixed with `interactive: `.
    pub fn calls(&self) -> Vec<String> {
        self.lock().calls.clone()
    }
}

impl CommandRunner for MockRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        _: Duration,
    ) -> Result<CommandOutput, CommandError> {
        let line = command_line(program, args);
        let mut state = self.lock();
        state.calls.push(line.clone());
        state
            .captured
            .get(&line)
            .cloned()
            .unwrap_or(Err(CommandError::NotFound))
    }

    fn run_interactive(&self, program: &str, args: &[&str]) -> Result<Option<i32>, CommandError> {
        let line = command_line(program, args);
        let mut state = self.lock();
        state.calls.push(format!("interactive: {line}"));
        state
            .interactive
            .get(&line)
            .cloned()
            .unwrap_or(Err(CommandError::NotFound))
    }
}

/// Standard non-volatile, boot-service, runtime attribute prefix.
const EFI_ATTRIBUTES: [u8; 4] = [0x07, 0x00, 0x00, 0x00];

fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Contents of an efivarfs file holding one byte.
pub fn efi_var_u8(value: u8) -> Vec<u8> {
    let mut bytes = EFI_ATTRIBUTES.to_vec();
    bytes.push(value);
    bytes
}

/// Contents of an efivarfs file holding a NUL-terminated UTF-16 string.
pub fn efi_var_utf16(text: &str) -> Vec<u8> {
    let mut bytes = EFI_ATTRIBUTES.to_vec();
    bytes.extend(utf16le(text));
    bytes
}

/// Contents of an efivarfs file holding a list of 16-bit values, as used by
/// `BootOrder`, `BootCurrent` and `BootNext`.
pub fn efi_var_u16_list(values: &[u16]) -> Vec<u8> {
    let mut bytes = EFI_ATTRIBUTES.to_vec();
    bytes.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    bytes
}

/// Contents of an efivarfs `Boot####` file: an `EFI_LOAD_OPTION` with a
/// description and, optionally, a file path device node.
pub fn efi_load_option(description: &str, file_path: Option<&str>) -> Vec<u8> {
    let mut device_path = Vec::new();
    if let Some(path) = file_path {
        let data = utf16le(path);
        let length = u16::try_from(data.len() + 4).expect("device path node length");
        device_path.extend([0x04, 0x04]);
        device_path.extend(length.to_le_bytes());
        device_path.extend(data);
    }
    device_path.extend([0x7f, 0xff, 0x04, 0x00]);

    let mut bytes = EFI_ATTRIBUTES.to_vec();
    bytes.extend(1u32.to_le_bytes()); // LOAD_OPTION_ACTIVE
    bytes.extend(
        u16::try_from(device_path.len())
            .expect("device path length")
            .to_le_bytes(),
    );
    bytes.extend(utf16le(description));
    bytes.extend(device_path);
    bytes
}

/// A complete simulated machine: files, command answers and environment.
#[derive(Debug)]
pub struct Scenario {
    pub fixture: Fixture,
    pub runner: MockRunner,
    pub env: Vec<(&'static str, &'static str)>,
}

impl Scenario {
    /// A context over the scenario.
    pub fn context(&self) -> SystemContext {
        self.fixture.context_with(self.runner.clone(), &self.env)
    }
}

/// Ready-made machines used across the test suites.
pub mod scenarios {
    use super::*;

    const AMD_CPUINFO: &str = "processor\t: 0\nvendor_id\t: AuthenticAMD\nmodel name\t: AMD Ryzen 7 7800X3D 8-Core Processor\nflags\t\t: fpu vme de pse tsc msr pae mce cx8 apic sep mtrr lm svm sse4_2 avx2\n\nprocessor\t: 1\nvendor_id\t: AuthenticAMD\nmodel name\t: AMD Ryzen 7 7800X3D 8-Core Processor\nflags\t\t: fpu vme de pse tsc msr pae mce cx8 apic sep mtrr lm svm sse4_2 avx2\n";

    const INTEL_CPUINFO: &str = "processor\t: 0\nvendor_id\t: GenuineIntel\nmodel name\t: Intel(R) Core(TM) i5-12400F\nflags\t\t: fpu vme de pse tsc msr pae mce cx8 apic sep mtrr lm vmx sse4_2 avx2\n";

    const VM_CPUINFO: &str = "processor\t: 0\nvendor_id\t: AuthenticAMD\nmodel name\t: QEMU Virtual CPU version 2.5+\nflags\t\t: fpu vme de pse tsc msr pae mce cx8 apic sep mtrr lm hypervisor sse4_2\n";

    /// `bootctl list --json=short` on a systemd-boot machine that also has
    /// Windows.
    pub const BOOTCTL_LIST_WITH_WINDOWS: &str = r#"[{"type":"type1","id":"linux-cachyos.conf","title":"CachyOS Linux","isDefault":true,"isSelected":true},{"type":"auto","id":"auto-windows","title":"Windows Boot Manager","isDefault":false,"isSelected":false},{"type":"auto","id":"auto-reboot-to-firmware-setup","title":"Reboot Into Firmware Interface","isDefault":false,"isSelected":false}]"#;

    fn pci_device(
        fixture: Fixture,
        slot: &str,
        class: &str,
        vendor: &str,
        device: &str,
        driver: Option<&str>,
    ) -> Fixture {
        let base = format!("/sys/bus/pci/devices/{slot}");
        let mut uevent = String::new();
        if let Some(driver) = driver {
            uevent.push_str(&format!("DRIVER={driver}\n"));
        }
        uevent.push_str(&format!("PCI_SLOT_NAME={slot}\n"));
        fixture
            .file(&format!("{base}/class"), &format!("{class}\n"))
            .file(&format!("{base}/vendor"), &format!("{vendor}\n"))
            .file(&format!("{base}/device"), &format!("{device}\n"))
            .file(&format!("{base}/uevent"), &uevent)
    }

    fn secure_boot(fixture: Fixture, enabled: bool) -> Fixture {
        fixture
            .bytes(
                &var_path("SecureBoot", EFI_GLOBAL_GUID),
                &efi_var_u8(u8::from(enabled)),
            )
            .bytes(&var_path("SetupMode", EFI_GLOBAL_GUID), &efi_var_u8(0))
    }

    fn iommu_groups(mut fixture: Fixture, count: usize) -> Fixture {
        for index in 0..count {
            fixture = fixture.dir(&format!("/sys/kernel/iommu_groups/{index}"));
        }
        fixture.dir("/sys/class/iommu/ivhd0")
    }

    /// A CachyOS gaming desktop: NVIDIA, Secure Boot on, TPM 2.0, IOMMU,
    /// systemd-boot, dual boot with Windows, Steam with two Proton builds.
    /// Kernel lockdown is off, as on a default installation.
    pub fn cachyos_desktop() -> Scenario {
        let mut fixture = Fixture::new()
            .file(
                "/etc/os-release",
                "NAME=\"CachyOS Linux\"\nPRETTY_NAME=\"CachyOS\"\nID=cachyos\nID_LIKE=arch\nBUILD_ID=rolling\nHOME_URL=\"https://cachyos.org/\"\n",
            )
            .file("/proc/sys/kernel/osrelease", "6.17.9-2-cachyos\n")
            .file("/proc/sys/kernel/arch", "x86_64\n")
            .file(
                "/proc/cmdline",
                "initrd=\\initramfs-linux-cachyos.img root=UUID=3f1c9a52-8d7e-4b1a-9c55-0a6d2f4e7b10 rw quiet splash\n",
            )
            .file("/proc/cpuinfo", AMD_CPUINFO)
            .file("/sys/class/dmi/id/sys_vendor", "ASUS\n")
            .file("/sys/class/dmi/id/product_name", "System Product Name\n")
            .file(
                "/proc/driver/nvidia/version",
                "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  580.95.05  Release Build\n",
            )
            .file("/usr/share/vulkan/icd.d/nvidia_icd.json", "{}\n")
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .file("/sys/kernel/security/lockdown", "[none] integrity confidentiality\n")
            .file("/sys/kernel/security/lsm", "capability,landlock,lockdown,yama,bpf\n")
            .file("/sys/module/module/parameters/sig_enforce", "N\n")
            .file("/proc/sys/kernel/kexec_load_disabled", "0\n")
            .bytes(
                &var_path("LoaderInfo", LOADER_GUID),
                &efi_var_utf16("systemd-boot 258.2-1-arch"),
            )
            .bytes(
                &var_path("Boot0000", EFI_GLOBAL_GUID),
                &efi_load_option(
                    "Windows Boot Manager",
                    Some("\\EFI\\Microsoft\\Boot\\bootmgfw.efi"),
                ),
            )
            .bytes(
                &var_path("Boot0001", EFI_GLOBAL_GUID),
                &efi_load_option(
                    "Linux Boot Manager",
                    Some("\\EFI\\systemd\\systemd-bootx64.efi"),
                ),
            )
            .bytes(
                &var_path("BootOrder", EFI_GLOBAL_GUID),
                &efi_var_u16_list(&[1, 0]),
            )
            .bytes(
                &var_path("BootCurrent", EFI_GLOBAL_GUID),
                &efi_var_u16_list(&[1]),
            )
            .file("/boot/EFI/Microsoft/Boot/bootmgfw.efi", "")
            .file("/boot/loader/loader.conf", "default @saved\ntimeout 3\n")
            .file("/usr/bin/bootctl", "")
            .file("/usr/bin/systemctl", "")
            .file("/usr/bin/efibootmgr", "")
            .file("/usr/bin/pkexec", "")
            .file("/usr/bin/lsblk", "")
            .file("/usr/bin/wine", "")
            .file("/usr/bin/vulkaninfo", "")
            .file("/usr/bin/systemd-detect-virt", "")
            .file("/usr/bin/steam", "")
            .file(
                "/home/ada/.local/share/Steam/steamapps/common/Proton 10.0/version",
                "1761000000 proton-10.0-3\n",
            )
            .file(
                "/usr/share/steam/compatibilitytools.d/proton-cachyos-slr/version",
                "1763000000 proton-cachyos-10.0-20261120-slr\n",
            );
        fixture = pci_device(
            fixture,
            "0000:01:00.0",
            "0x030000",
            "0x10de",
            "0x2684",
            Some("nvidia"),
        );
        fixture = pci_device(
            fixture,
            "0000:00:1f.3",
            "0x040300",
            "0x8086",
            "0x7a50",
            Some("snd_hda_intel"),
        );
        fixture = secure_boot(fixture, true);
        fixture = iommu_groups(fixture, 24);

        let runner = MockRunner::new()
            .on("bootctl list --json=short", BOOTCTL_LIST_WITH_WINDOWS)
            .on("wine --version", "wine-10.19 (Staging)\n")
            .on(
                "vulkaninfo --summary",
                "Vulkan Instance Version: 1.4.328\n\nDevices:\n========\nGPU0:\n\tapiVersion         = 1.4.312\n\tdeviceName         = NVIDIA GeForce RTX 4090\n\tdriverName         = NVIDIA\n",
            )
            .on_exit("systemd-detect-virt", 1, "none\n", "");

        Scenario {
            fixture,
            runner,
            env: vec![
                ("HOME", "/home/ada"),
                ("USER", "ada"),
                ("PATH", "/usr/local/bin:/usr/bin"),
            ],
        }
    }

    /// The same class of machine booted on the CachyOS attested-boot kernel:
    /// lockdown in integrity mode, enforced module signatures, kexec off,
    /// BPF LSM active.
    pub fn cachyos_attested() -> Scenario {
        let mut fixture = Fixture::new()
            .file(
                "/etc/os-release",
                "NAME=\"CachyOS Linux\"\nPRETTY_NAME=\"CachyOS\"\nID=cachyos\nID_LIKE=arch\nBUILD_ID=rolling\n",
            )
            .file("/proc/sys/kernel/osrelease", "6.17.9-2-cachyos-eac\n")
            .file("/proc/sys/kernel/arch", "x86_64\n")
            .file(
                "/proc/cmdline",
                "root=UUID=3f1c9a52-8d7e-4b1a-9c55-0a6d2f4e7b10 rw lockdown=integrity lsm=landlock,lockdown,yama,integrity,bpf iommu.passthrough=0 intel_iommu=on module.sig_enforce=1\n",
            )
            .file("/proc/cpuinfo", INTEL_CPUINFO)
            .file("/sys/class/dmi/id/sys_vendor", "Micro-Star International Co., Ltd.\n")
            .file("/sys/class/dmi/id/product_name", "MS-7D25\n")
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .file("/sys/kernel/security/lockdown", "none [integrity] confidentiality\n")
            .file(
                "/sys/kernel/security/lsm",
                "capability,landlock,lockdown,yama,integrity,bpf\n",
            )
            .file("/sys/module/module/parameters/sig_enforce", "Y\n")
            .file("/proc/sys/kernel/kexec_load_disabled", "1\n")
            .file("/usr/share/vulkan/icd.d/radeon_icd.x86_64.json", "{}\n")
            .bytes(
                &var_path("LoaderInfo", LOADER_GUID),
                &efi_var_utf16("systemd-boot 258.2-1-arch"),
            )
            .bytes(
                &var_path("Boot0003", EFI_GLOBAL_GUID),
                &efi_load_option("CachyOS (EAC)", Some("\\EFI\\systemd\\systemd-bootx64.efi")),
            )
            .bytes(
                &var_path("BootOrder", EFI_GLOBAL_GUID),
                &efi_var_u16_list(&[3]),
            )
            .dir("/boot/EFI/systemd");
        fixture = pci_device(
            fixture,
            "0000:03:00.0",
            "0x030000",
            "0x1002",
            "0x7550",
            Some("amdgpu"),
        );
        fixture = secure_boot(fixture, true);
        fixture = iommu_groups(fixture, 18);

        Scenario {
            fixture,
            runner: MockRunner::new().on_exit("systemd-detect-virt", 1, "none\n", ""),
            env: vec![("HOME", "/home/lin"), ("USER", "lin")],
        }
    }

    /// A plain Arch installation: AMD graphics, Secure Boot off, no TPM
    /// exposed, IOMMU off, GRUB, no Windows, no gaming software.
    pub fn arch_minimal() -> Scenario {
        let mut fixture = Fixture::new()
            .file(
                "/etc/os-release",
                "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\nBUILD_ID=rolling\n",
            )
            .file("/proc/sys/kernel/osrelease", "6.17.8-arch1-1\n")
            .file("/proc/sys/kernel/arch", "x86_64\n")
            .file(
                "/proc/cmdline",
                "BOOT_IMAGE=/vmlinuz-linux root=/dev/nvme0n1p2 rw\n",
            )
            .file("/proc/cpuinfo", AMD_CPUINFO)
            .file(
                "/sys/class/dmi/id/sys_vendor",
                "Gigabyte Technology Co., Ltd.\n",
            )
            .file("/sys/class/dmi/id/product_name", "B550 AORUS ELITE\n")
            .file(
                "/sys/kernel/security/lockdown",
                "[none] integrity confidentiality\n",
            )
            .file(
                "/sys/kernel/security/lsm",
                "capability,landlock,lockdown,yama\n",
            )
            .file("/sys/module/module/parameters/sig_enforce", "N\n")
            .file("/proc/sys/kernel/kexec_load_disabled", "0\n")
            .file("/usr/share/vulkan/icd.d/radeon_icd.x86_64.json", "{}\n")
            .file("/boot/grub/grub.cfg", "# GRUB configuration\n")
            .bytes(
                &var_path("Boot0000", EFI_GLOBAL_GUID),
                &efi_load_option("GRUB", Some("\\EFI\\GRUB\\grubx64.efi")),
            )
            .bytes(
                &var_path("BootOrder", EFI_GLOBAL_GUID),
                &efi_var_u16_list(&[0]),
            )
            .dir("/boot/efi/EFI/GRUB")
            .dir("/sys/class/tpm")
            .dir("/sys/kernel/iommu_groups")
            .dir("/sys/class/iommu");
        fixture = pci_device(
            fixture,
            "0000:0a:00.0",
            "0x030000",
            "0x1002",
            "0x73df",
            Some("amdgpu"),
        );
        fixture = secure_boot(fixture, false);

        Scenario {
            fixture,
            runner: MockRunner::new(),
            env: vec![("HOME", "/home/bob"), ("USER", "bob")],
        }
    }

    /// A QEMU/KVM guest booted through legacy BIOS with a virtio display.
    pub fn vm_guest() -> Scenario {
        let mut fixture = Fixture::new()
            .file(
                "/etc/os-release",
                "NAME=\"CachyOS Linux\"\nPRETTY_NAME=\"CachyOS\"\nID=cachyos\nID_LIKE=arch\n",
            )
            .file("/proc/sys/kernel/osrelease", "6.17.9-2-cachyos-lts\n")
            .file("/proc/sys/kernel/arch", "x86_64\n")
            .file("/proc/cmdline", "root=/dev/vda2 rw\n")
            .file("/proc/cpuinfo", VM_CPUINFO)
            .file("/sys/class/dmi/id/sys_vendor", "QEMU\n")
            .file(
                "/sys/class/dmi/id/product_name",
                "Standard PC (Q35 + ICH9, 2009)\n",
            )
            .dir("/sys/class/tpm")
            .dir("/sys/kernel/iommu_groups");
        fixture = pci_device(
            fixture,
            "0000:00:01.0",
            "0x030000",
            "0x1af4",
            "0x1050",
            Some("virtio-pci"),
        );

        Scenario {
            fixture,
            runner: MockRunner::new().on("systemd-detect-virt", "kvm\n"),
            env: vec![("HOME", "/home/vm"), ("USER", "vm")],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_is_removed_on_drop() {
        let root = {
            let fixture = Fixture::new().file("/etc/hostname", "box\n");
            assert!(fixture.root().join("etc").join("hostname").is_file());
            fixture.root().to_path_buf()
        };
        assert!(!root.exists());
    }

    #[test]
    fn mock_runner_answers_and_records() {
        let runner = MockRunner::new()
            .on("wine --version", "wine-10.0\n")
            .on_interactive("systemctl reboot", 0);
        let output = runner
            .run("wine", &["--version"], Duration::from_secs(1))
            .expect("scripted");
        assert!(output.success());
        assert_eq!(output.stdout, "wine-10.0\n");
        assert_eq!(
            runner.run("missing", &[], Duration::from_secs(1)),
            Err(CommandError::NotFound)
        );
        assert_eq!(
            runner.run_interactive("systemctl", &["reboot"]),
            Ok(Some(0))
        );
        assert_eq!(
            runner.calls(),
            ["wine --version", "missing", "interactive: systemctl reboot"]
        );
    }

    #[test]
    fn load_option_layout_is_well_formed() {
        let raw = efi_load_option(
            "Windows Boot Manager",
            Some("\\EFI\\Microsoft\\Boot\\bootmgfw.efi"),
        );
        // 4 attribute bytes, then the load option attributes and path length.
        assert_eq!(&raw[4..8], &1u32.to_le_bytes());
        let path_length = usize::from(u16::from_le_bytes([raw[8], raw[9]]));
        // The device path list sits at the very end.
        assert_eq!(&raw[raw.len() - 4..], &[0x7f, 0xff, 0x04, 0x00]);
        assert!(path_length > 4 && path_length < raw.len());
    }

    #[test]
    fn scenarios_build() {
        for scenario in [
            scenarios::cachyos_desktop(),
            scenarios::cachyos_attested(),
            scenarios::arch_minimal(),
            scenarios::vm_guest(),
        ] {
            assert!(scenario.context().exists("/etc/os-release"));
        }
    }
}
