//! Graphics adapters, their kernel drivers and the Vulkan stack.

use tuxgate_core::{Category, CommandError, Finding, FsError, Probe, Status, SystemContext};

use crate::parse;

const PCI_DEVICES: &str = "/sys/bus/pci/devices";
const NVIDIA_VENDOR: u32 = 0x10de;

/// Names a PCI vendor commonly seen on display adapters.
pub fn vendor_name(vendor: u32) -> &'static str {
    match vendor {
        0x10de => "NVIDIA",
        0x1002 => "AMD",
        0x8086 => "Intel",
        0x1af4 => "virtio (virtual)",
        0x15ad => "VMware (virtual)",
        0x1234 => "QEMU (virtual)",
        0x80ee => "VirtualBox (virtual)",
        0x1414 => "Hyper-V (virtual)",
        0x1b36 => "QXL (virtual)",
        _ => "unknown vendor",
    }
}

/// A display adapter found on the PCI bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    pub slot: String,
    pub vendor: u32,
    pub device: u32,
    pub driver: Option<String>,
}

/// Lists display-class PCI devices (base class 0x03).
pub fn list_gpus(ctx: &SystemContext) -> Result<Vec<Gpu>, FsError> {
    let mut gpus = Vec::new();
    for slot in ctx.list_dir(PCI_DEVICES)? {
        let base = format!("{PCI_DEVICES}/{slot}");
        let class = ctx
            .read_to_string(&format!("{base}/class"))
            .ok()
            .and_then(|text| parse::hex_id(&text));
        if class.map(|c| c >> 16) != Some(0x03) {
            continue;
        }
        let read_id = |name: &str| {
            ctx.read_to_string(&format!("{base}/{name}"))
                .ok()
                .and_then(|text| parse::hex_id(&text))
                .unwrap_or(0)
        };
        let driver = ctx
            .read_to_string(&format!("{base}/uevent"))
            .ok()
            .and_then(|text| parse::key_values(&text).remove("DRIVER"))
            .filter(|d| !d.is_empty());
        gpus.push(Gpu {
            vendor: read_id("vendor"),
            device: read_id("device"),
            driver,
            slot,
        });
    }
    Ok(gpus)
}

/// Reports graphics adapters and the NVIDIA driver version.
#[derive(Debug)]
pub struct GpuProbe;

impl Probe for GpuProbe {
    fn id(&self) -> &'static str {
        "gpu"
    }

    fn description(&self) -> &'static str {
        "Graphics adapters and the kernel drivers bound to them, from sysfs"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        let gpus = match list_gpus(ctx) {
            Ok(gpus) => gpus,
            Err(error) => {
                return vec![Finding::new(
                    "graphics.gpu",
                    Category::Graphics,
                    "Graphics adapter",
                    Status::Unverifiable,
                )
                .file(PCI_DEVICES)
                .note(format!("{PCI_DEVICES}: {error}"))];
            }
        };

        if gpus.is_empty() {
            return vec![Finding::new(
                "graphics.gpu",
                Category::Graphics,
                "Graphics adapter",
                Status::NotDetected,
            )
            .file(PCI_DEVICES)
            .note("No display-class PCI device was found.")];
        }

        let mut findings: Vec<Finding> = gpus
            .iter()
            .enumerate()
            .map(|(index, gpu)| {
                let driver = gpu.driver.as_deref().unwrap_or("none");
                let mut finding = Finding::new(
                    format!("graphics.gpu.{index}"),
                    Category::Graphics,
                    "Graphics adapter",
                    Status::Detected,
                )
                .value(format!(
                    "{} [{:04x}:{:04x}], driver: {driver}",
                    vendor_name(gpu.vendor),
                    gpu.vendor,
                    gpu.device
                ))
                .file(format!("{PCI_DEVICES}/{}", gpu.slot));
                if gpu.driver.is_none() {
                    finding = finding.note("No kernel driver is bound to this adapter.");
                }
                if gpu.driver.as_deref() == Some("nouveau") {
                    finding = finding.note(
                        "The nouveau driver is in use. Games generally need the NVIDIA driver \
                         (nvidia-open or nvidia packages).",
                    );
                }
                finding
            })
            .collect();

        if gpus.iter().any(|g| g.vendor == NVIDIA_VENDOR) {
            findings.push(nvidia_driver(ctx, &gpus));
        }
        findings
    }
}

fn nvidia_driver(ctx: &SystemContext, gpus: &[Gpu]) -> Finding {
    const ID: &str = "graphics.nvidia_driver";
    const TITLE: &str = "NVIDIA driver";
    let path = "/proc/driver/nvidia/version";

    match ctx.read_to_string(path) {
        Ok(text) => {
            let first_line = text.lines().next().unwrap_or("");
            match parse::first_version(first_line) {
                Some(version) => {
                    let kind = if first_line.contains("Open Kernel Module") {
                        "open kernel module"
                    } else {
                        "proprietary kernel module"
                    };
                    Finding::new(ID, Category::Graphics, TITLE, Status::Detected)
                        .value(format!("{version} ({kind})"))
                        .file(path)
                }
                None => Finding::new(ID, Category::Graphics, TITLE, Status::Unverifiable)
                    .file(path)
                    .note("The version could not be read from the driver's version file."),
            }
        }
        Err(FsError::NotFound) => {
            let bound = gpus
                .iter()
                .any(|g| g.vendor == NVIDIA_VENDOR && g.driver.as_deref() == Some("nvidia"));
            let status = if bound {
                Status::Unverifiable
            } else {
                Status::NotDetected
            };
            Finding::new(ID, Category::Graphics, TITLE, status)
                .file(path)
                .note("The NVIDIA kernel module is not loaded.")
        }
        Err(error) => Finding::new(ID, Category::Graphics, TITLE, Status::Unverifiable)
            .file(path)
            .note(format!("{path}: {error}")),
    }
}

const ICD_DIRS: [&str; 3] = [
    "/usr/share/vulkan/icd.d",
    "/etc/vulkan/icd.d",
    "/usr/local/share/vulkan/icd.d",
];

/// Reports installed Vulkan drivers and whether one actually loads.
#[derive(Debug)]
pub struct VulkanProbe;

impl Probe for VulkanProbe {
    fn id(&self) -> &'static str {
        "vulkan"
    }

    fn description(&self) -> &'static str {
        "Installed Vulkan drivers (ICD manifests) and a vulkaninfo check when available"
    }

    fn run(&self, ctx: &SystemContext) -> Vec<Finding> {
        vec![vulkan_drivers(ctx), vulkan_runtime(ctx)]
    }
}

fn vulkan_drivers(ctx: &SystemContext) -> Finding {
    const ID: &str = "graphics.vulkan_drivers";
    const TITLE: &str = "Vulkan drivers";

    let mut manifests = Vec::new();
    let mut searched = Vec::new();
    let mut denied = false;
    for dir in ICD_DIRS {
        match ctx.list_dir(dir) {
            Ok(names) => {
                searched.push(dir);
                manifests.extend(
                    names
                        .into_iter()
                        .filter(|n| n.ends_with(".json"))
                        .map(|n| n.trim_end_matches(".json").to_string()),
                );
            }
            Err(FsError::NotFound) => {}
            Err(_) => denied = true,
        }
    }
    manifests.sort();
    manifests.dedup();

    let mut finding = if !manifests.is_empty() {
        Finding::new(ID, Category::Graphics, TITLE, Status::Detected).value(manifests.join(", "))
    } else if denied {
        Finding::new(ID, Category::Graphics, TITLE, Status::Unverifiable)
            .note("A Vulkan driver directory could not be read.")
    } else {
        Finding::new(ID, Category::Graphics, TITLE, Status::NotDetected).note(
            "No Vulkan driver manifest is installed. On Arch and CachyOS the packages are \
             vulkan-radeon (AMD), nvidia-utils (NVIDIA) and vulkan-intel (Intel).",
        )
    };
    for dir in if searched.is_empty() {
        ICD_DIRS.to_vec()
    } else {
        searched
    } {
        finding = finding.file(dir);
    }
    finding
}

fn vulkan_runtime(ctx: &SystemContext) -> Finding {
    const ID: &str = "graphics.vulkan_runtime";
    const TITLE: &str = "Vulkan device";
    const COMMAND: &str = "vulkaninfo --summary";
    let base = |status| Finding::new(ID, Category::Graphics, TITLE, status).command(COMMAND);

    match ctx.run("vulkaninfo", &["--summary"]) {
        Ok(output) if output.success() => {
            let field = |name: &str| {
                output
                    .stdout
                    .lines()
                    .filter_map(|line| line.split_once('='))
                    .find(|(key, _)| key.trim() == name)
                    .map(|(_, value)| value.trim().to_string())
            };
            match field("deviceName") {
                Some(device) => {
                    let value = match field("apiVersion") {
                        Some(api) => format!("{device} (Vulkan {api})"),
                        None => device,
                    };
                    base(Status::Detected).value(value)
                }
                None => base(Status::NotDetected).note("vulkaninfo ran but listed no device."),
            }
        }
        Ok(output) => {
            let reason = output
                .stderr
                .lines()
                .chain(output.stdout.lines())
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("no output");
            base(Status::NotDetected).note(format!("vulkaninfo failed: {reason}"))
        }
        Err(CommandError::NotFound) => {
            base(Status::Unverifiable).note("vulkaninfo is not installed (package vulkan-tools).")
        }
        Err(error) => base(Status::Unverifiable).note(format!("vulkaninfo: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::finding::find;
    use tuxgate_core::testing::{scenarios, Fixture, MockRunner};

    #[test]
    fn lists_only_display_adapters() {
        let scenario = scenarios::cachyos_desktop();
        let gpus = list_gpus(&scenario.context()).expect("gpus");
        // The audio controller in the scenario must be ignored.
        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].vendor, 0x10de);
        assert_eq!(gpus[0].device, 0x2684);
        assert_eq!(gpus[0].driver.as_deref(), Some("nvidia"));
    }

    #[test]
    fn reports_nvidia_adapter_and_driver() {
        let scenario = scenarios::cachyos_desktop();
        let findings = GpuProbe.run(&scenario.context());
        let gpu = find(&findings, "graphics.gpu.0").expect("gpu");
        assert_eq!(
            gpu.value.as_deref(),
            Some("NVIDIA [10de:2684], driver: nvidia")
        );
        let driver = find(&findings, "graphics.nvidia_driver").expect("driver");
        assert_eq!(driver.status, Status::Detected);
        assert_eq!(
            driver.value.as_deref(),
            Some("580.95.05 (open kernel module)")
        );
    }

    #[test]
    fn amd_adapter_has_no_nvidia_finding() {
        let scenario = scenarios::arch_minimal();
        let findings = GpuProbe.run(&scenario.context());
        assert!(find(&findings, "graphics.gpu.0")
            .and_then(|f| f.value.as_deref())
            .is_some_and(|v| v.starts_with("AMD") && v.ends_with("amdgpu")));
        assert!(find(&findings, "graphics.nvidia_driver").is_none());
    }

    #[test]
    fn flags_unbound_and_nouveau_adapters() {
        let fixture = Fixture::new()
            .file("/sys/bus/pci/devices/0000:01:00.0/class", "0x030000\n")
            .file("/sys/bus/pci/devices/0000:01:00.0/vendor", "0x10de\n")
            .file("/sys/bus/pci/devices/0000:01:00.0/device", "0x1c03\n")
            .file(
                "/sys/bus/pci/devices/0000:01:00.0/uevent",
                "DRIVER=nouveau\n",
            )
            .file("/sys/bus/pci/devices/0000:02:00.0/class", "0x030200\n")
            .file("/sys/bus/pci/devices/0000:02:00.0/vendor", "0x8086\n")
            .file("/sys/bus/pci/devices/0000:02:00.0/device", "0x56a0\n")
            .file(
                "/sys/bus/pci/devices/0000:02:00.0/uevent",
                "PCI_SLOT_NAME=x\n",
            );
        let findings = GpuProbe.run(&fixture.context());
        let nouveau = find(&findings, "graphics.gpu.0").expect("first");
        assert!(nouveau.notes.iter().any(|n| n.contains("nouveau")));
        let unbound = find(&findings, "graphics.gpu.1").expect("second");
        assert!(unbound
            .value
            .as_deref()
            .is_some_and(|v| v.ends_with("driver: none")));
        assert!(unbound.notes.iter().any(|n| n.contains("No kernel driver")));
        assert_eq!(
            find(&findings, "graphics.nvidia_driver").map(|f| f.status),
            Some(Status::NotDetected)
        );
    }

    #[test]
    fn no_pci_bus_is_unverifiable() {
        let fixture = Fixture::new();
        let findings = GpuProbe.run(&fixture.context());
        assert_eq!(findings[0].status, Status::Unverifiable);
    }

    #[test]
    fn reports_vulkan_drivers_and_device() {
        let scenario = scenarios::cachyos_desktop();
        let findings = VulkanProbe.run(&scenario.context());
        assert_eq!(
            find(&findings, "graphics.vulkan_drivers").and_then(|f| f.value.as_deref()),
            Some("nvidia_icd")
        );
        assert_eq!(
            find(&findings, "graphics.vulkan_runtime").and_then(|f| f.value.as_deref()),
            Some("NVIDIA GeForce RTX 4090 (Vulkan 1.4.312)")
        );
    }

    #[test]
    fn missing_vulkaninfo_is_unverifiable_not_absent() {
        let scenario = scenarios::arch_minimal();
        let findings = VulkanProbe.run(&scenario.context());
        let runtime = find(&findings, "graphics.vulkan_runtime").expect("runtime");
        assert_eq!(runtime.status, Status::Unverifiable);
        assert!(runtime.notes.iter().any(|n| n.contains("vulkan-tools")));
    }

    #[test]
    fn failing_vulkaninfo_is_not_detected() {
        let fixture = Fixture::new();
        let runner = MockRunner::new().on_exit(
            "vulkaninfo --summary",
            1,
            "",
            "ERROR: [Loader Message] Code 0 : no ICD found\n",
        );
        let findings = VulkanProbe.run(&fixture.context_with(runner, &[]));
        let runtime = find(&findings, "graphics.vulkan_runtime").expect("runtime");
        assert_eq!(runtime.status, Status::NotDetected);
        assert!(runtime.notes.iter().any(|n| n.contains("no ICD found")));
        assert_eq!(
            find(&findings, "graphics.vulkan_drivers").map(|f| f.status),
            Some(Status::NotDetected)
        );
    }
}
