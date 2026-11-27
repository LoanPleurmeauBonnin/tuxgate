//! Detection of an existing Windows installation. Read-only.
//!
//! Three independent sources are consulted, strongest first: the firmware
//! boot entries, the Windows boot manager file on the EFI System Partition,
//! and systemd-boot's own entry list. Partition types are only a hint.

use serde::Serialize;
use tuxgate_core::efi;
use tuxgate_core::text::sanitize;
use tuxgate_core::{CommandError, FsError, Status, SystemContext};

use crate::efi_boot::{self, EfiBootEntry};

/// Mount points where the EFI System Partition is commonly found.
const ESP_MOUNT_POINTS: [&str; 3] = ["/boot", "/boot/efi", "/efi"];

/// Relative path of the Windows boot manager on the ESP.
const WINDOWS_LOADER_FILE: &str = "EFI/Microsoft/Boot/bootmgfw.efi";

/// What was found about Windows on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WindowsDetection {
    pub status: Status,
    /// Firmware boot entries that start Windows.
    pub efi_entries: Vec<EfiBootEntry>,
    /// Location of the Windows boot manager on the ESP, when visible.
    pub esp_loader: Option<String>,
    /// Identifier of the Windows entry in systemd-boot, when listed.
    pub systemd_boot_entry: Option<String>,
    /// Partitions that look like they belong to Windows. A hint only.
    pub partition_hints: Vec<String>,
    /// Files read and commands run.
    pub evidence: Vec<String>,
    pub notes: Vec<String>,
}

impl WindowsDetection {
    /// One-line summary.
    pub fn summary(&self) -> String {
        match self.status {
            Status::Detected => {
                let mut parts = Vec::new();
                if let Some(entry) = self.efi_entries.first() {
                    parts.push(format!(
                        "firmware entry Boot{} \"{}\"",
                        entry.label(),
                        entry.description
                    ));
                }
                if let Some(id) = &self.systemd_boot_entry {
                    parts.push(format!("systemd-boot entry \"{id}\""));
                }
                if let Some(path) = &self.esp_loader {
                    parts.push(format!("boot manager at {path}"));
                }
                format!("Windows installation found: {}", parts.join(", "))
            }
            Status::NotDetected => "No Windows installation was found.".to_string(),
            _ => "Whether Windows is installed could not be determined.".to_string(),
        }
    }
}

/// Finds the Windows entry in `bootctl list --json=short` output.
///
/// systemd-boot names its automatically discovered Windows entry
/// `auto-windows`; a title match covers manually written entries.
pub fn windows_entry_in_bootctl_json(json: &str) -> Option<String> {
    let entries: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
    entries.iter().find_map(|entry| {
        let id = entry.get("id")?.as_str()?;
        let title = entry.get("title").and_then(|t| t.as_str()).unwrap_or("");
        (id.starts_with("auto-windows") || title.to_lowercase().contains("windows"))
            .then(|| sanitize(id))
    })
}

/// Collects partitions that look like Windows from `lsblk -J` output.
pub fn windows_partitions_in_lsblk_json(json: &str) -> Vec<String> {
    fn walk(node: &serde_json::Value, found: &mut Vec<String>) {
        let text = |key: &str| node.get(key).and_then(|v| v.as_str()).unwrap_or("");
        let name = text("name");
        let fstype = text("fstype");
        let label = text("partlabel");
        let hint = if fstype.eq_ignore_ascii_case("bitlocker") {
            Some("BitLocker volume")
        } else if label.eq_ignore_ascii_case("Microsoft reserved partition") {
            Some("Microsoft reserved partition")
        } else if fstype.eq_ignore_ascii_case("ntfs") {
            Some("NTFS")
        } else {
            None
        };
        if let (Some(hint), false) = (hint, name.is_empty()) {
            found.push(format!("{} ({hint})", sanitize(name)));
        }
        if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
            for child in children {
                walk(child, found);
            }
        }
    }

    let mut found = Vec::new();
    if let Ok(root) = serde_json::from_str::<serde_json::Value>(json) {
        if let Some(devices) = root.get("blockdevices").and_then(|d| d.as_array()) {
            for device in devices {
                walk(device, &mut found);
            }
        }
    }
    found
}

/// Looks for Windows. Never modifies anything and never asks for privileges.
pub fn detect_windows(ctx: &SystemContext) -> WindowsDetection {
    let mut detection = WindowsDetection {
        status: Status::Unverifiable,
        efi_entries: Vec::new(),
        esp_loader: None,
        systemd_boot_entry: None,
        partition_hints: Vec::new(),
        evidence: Vec::new(),
        notes: Vec::new(),
    };

    // 1. Firmware boot entries.
    let uefi = efi::booted_with_uefi(ctx);
    let mut firmware_readable = false;
    if uefi {
        match efi_boot::list_boot_entries(ctx) {
            Ok(entries) => {
                firmware_readable = true;
                detection.evidence.push(efi::EFIVARS_DIR.to_string());
                detection.efi_entries = entries
                    .into_iter()
                    .filter(EfiBootEntry::is_windows)
                    .collect();
            }
            Err(error) => detection
                .notes
                .push(format!("UEFI boot entries could not be read: {error}.")),
        }
    } else {
        detection.notes.push(
            "The system was not booted through UEFI, so firmware boot entries are not available."
                .to_string(),
        );
    }

    // 2. The Windows boot manager on the ESP.
    let mut esp_visible = false;
    let mut esp_denied = false;
    for mount in ESP_MOUNT_POINTS {
        let candidate = format!("{mount}/{WINDOWS_LOADER_FILE}");
        match ctx.stat(&candidate) {
            Ok(_) => {
                detection.evidence.push(candidate.clone());
                detection.esp_loader = Some(candidate);
                esp_visible = true;
                break;
            }
            Err(FsError::PermissionDenied) => esp_denied = true,
            Err(_) => {
                // Distinguish "ESP readable, no Windows there" from "ESP
                // not listable".
                match ctx.list_dir(&format!("{mount}/EFI")) {
                    Ok(_) => esp_visible = true,
                    Err(FsError::PermissionDenied) => esp_denied = true,
                    Err(_) => {}
                }
            }
        }
    }
    if esp_denied && detection.esp_loader.is_none() {
        detection.notes.push(
            "The EFI System Partition is not readable without administrator rights, so the \
             Windows boot manager file could not be looked for."
                .to_string(),
        );
    }

    // 3. systemd-boot's entry list.
    match ctx.run("bootctl", &["list", "--json=short"]) {
        Ok(output) if output.success() => {
            detection
                .evidence
                .push("bootctl list --json=short".to_string());
            detection.systemd_boot_entry = windows_entry_in_bootctl_json(&output.stdout);
        }
        Ok(_) => detection.notes.push(
            "bootctl could not list boot entries (this is normal when the ESP is not \
             readable or systemd-boot is not installed)."
                .to_string(),
        ),
        Err(CommandError::NotFound | CommandError::Disabled) => {}
        Err(error) => detection.notes.push(format!("bootctl: {error}.")),
    }

    // 4. Partition hints. Never enough on their own.
    if let Ok(output) = ctx.run("lsblk", &["-J", "-o", "NAME,FSTYPE,PARTLABEL"]) {
        if output.success() {
            detection
                .evidence
                .push("lsblk -J -o NAME,FSTYPE,PARTLABEL".to_string());
            detection.partition_hints = windows_partitions_in_lsblk_json(&output.stdout);
        }
    }

    let found = !detection.efi_entries.is_empty()
        || detection.esp_loader.is_some()
        || detection.systemd_boot_entry.is_some();

    detection.status = if found {
        Status::Detected
    } else if firmware_readable || esp_visible {
        Status::NotDetected
    } else {
        Status::Unverifiable
    };

    if !found && !detection.partition_hints.is_empty() {
        detection.notes.push(format!(
            "Partitions that may belong to Windows exist ({}), but no Windows boot entry was \
             found. They may be data disks.",
            detection.partition_hints.join(", ")
        ));
    }
    if detection.status == Status::NotDetected {
        detection.notes.push(
            "Tuxgate remains fully usable without Windows; only `tuxgate windows reboot` \
             needs it."
                .to_string(),
        );
    }
    detection
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::testing::{scenarios, Fixture, MockRunner};

    #[test]
    fn dual_boot_is_detected_from_three_sources() {
        let scenario = scenarios::cachyos_desktop();
        let detection = detect_windows(&scenario.context());
        assert_eq!(detection.status, Status::Detected);
        assert_eq!(detection.efi_entries.len(), 1);
        assert_eq!(detection.efi_entries[0].label(), "0000");
        assert_eq!(
            detection.esp_loader.as_deref(),
            Some("/boot/EFI/Microsoft/Boot/bootmgfw.efi")
        );
        assert_eq!(
            detection.systemd_boot_entry.as_deref(),
            Some("auto-windows")
        );
        assert!(detection.summary().contains("Boot0000"));
    }

    #[test]
    fn linux_only_machine_is_not_detected() {
        let scenario = scenarios::arch_minimal();
        let detection = detect_windows(&scenario.context());
        assert_eq!(detection.status, Status::NotDetected);
        assert!(detection.efi_entries.is_empty());
        assert!(detection.notes.iter().any(|n| n.contains("fully usable")));
    }

    #[test]
    fn bios_machine_is_unverifiable() {
        let scenario = scenarios::vm_guest();
        let detection = detect_windows(&scenario.context());
        assert_eq!(detection.status, Status::Unverifiable);
        assert!(detection
            .notes
            .iter()
            .any(|n| n.contains("not booted through UEFI")));
    }

    #[test]
    fn ntfs_partitions_alone_do_not_count_as_windows() {
        let scenario = scenarios::arch_minimal();
        let runner = MockRunner::new().on(
            "lsblk -J -o NAME,FSTYPE,PARTLABEL",
            r#"{"blockdevices":[{"name":"sda","fstype":null,"partlabel":null,"children":[{"name":"sda1","fstype":"ntfs","partlabel":"Basic data partition"}]}]}"#,
        );
        let ctx = scenario.fixture.context_with(runner, &scenario.env);
        let detection = detect_windows(&ctx);
        assert_eq!(detection.status, Status::NotDetected);
        assert_eq!(detection.partition_hints, ["sda1 (NTFS)"]);
        assert!(detection
            .notes
            .iter()
            .any(|n| n.contains("may be data disks")));
    }

    #[test]
    fn esp_loader_alone_is_enough() {
        let fixture = Fixture::new().file("/boot/efi/EFI/Microsoft/Boot/bootmgfw.efi", "");
        let detection = detect_windows(&fixture.context());
        assert_eq!(detection.status, Status::Detected);
        assert!(detection.efi_entries.is_empty());
    }

    #[test]
    fn parses_bootctl_json() {
        assert_eq!(
            windows_entry_in_bootctl_json(scenarios::BOOTCTL_LIST_WITH_WINDOWS).as_deref(),
            Some("auto-windows")
        );
        assert_eq!(
            windows_entry_in_bootctl_json(r#"[{"id":"win.conf","title":"Windows 11"}]"#).as_deref(),
            Some("win.conf")
        );
        assert_eq!(
            windows_entry_in_bootctl_json(r#"[{"id":"linux.conf","title":"CachyOS"}]"#),
            None
        );
        assert_eq!(windows_entry_in_bootctl_json("not json"), None);
        assert_eq!(windows_entry_in_bootctl_json("{}"), None);
    }

    #[test]
    fn parses_lsblk_json() {
        let json = r#"{"blockdevices":[
            {"name":"nvme0n1","fstype":null,"partlabel":null,"children":[
                {"name":"nvme0n1p1","fstype":"vfat","partlabel":"EFI system partition"},
                {"name":"nvme0n1p2","fstype":null,"partlabel":"Microsoft reserved partition"},
                {"name":"nvme0n1p3","fstype":"BitLocker","partlabel":"Basic data partition"},
                {"name":"nvme0n1p4","fstype":"btrfs","partlabel":"root"}
            ]}]}"#;
        assert_eq!(
            windows_partitions_in_lsblk_json(json),
            [
                "nvme0n1p2 (Microsoft reserved partition)",
                "nvme0n1p3 (BitLocker volume)"
            ]
        );
        assert!(windows_partitions_in_lsblk_json("garbage").is_empty());
    }
}
