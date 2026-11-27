//! Read-only decoding of UEFI boot entries (`Boot####`, `BootOrder`,
//! `BootCurrent`, `BootNext`) from efivarfs.

use serde::Serialize;
use tuxgate_core::efi::{self, EFIVARS_DIR, EFI_GLOBAL_GUID};
use tuxgate_core::text::sanitize;
use tuxgate_core::{FsError, SystemContext};

/// Path of the Windows boot manager on an EFI System Partition.
pub const WINDOWS_LOADER: &str = "\\EFI\\Microsoft\\Boot\\bootmgfw.efi";

/// One firmware boot entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EfiBootEntry {
    /// The `####` of `Boot####`.
    pub number: u16,
    pub description: String,
    /// File the entry starts, when the entry carries a file path.
    pub file_path: Option<String>,
    /// False when the entry is disabled in the firmware.
    pub active: bool,
}

impl EfiBootEntry {
    /// The entry number as firmware tools print it, for example `0003`.
    pub fn label(&self) -> String {
        format!("{:04X}", self.number)
    }

    /// True when the entry starts the Windows boot manager.
    pub fn is_windows(&self) -> bool {
        let starts_windows_loader = self
            .file_path
            .as_deref()
            .is_some_and(|path| path.eq_ignore_ascii_case(WINDOWS_LOADER));
        starts_windows_loader
            || self
                .description
                .to_lowercase()
                .contains("windows boot manager")
    }
}

/// Decodes an `EFI_LOAD_OPTION` (the variable data, without the efivarfs
/// attribute prefix). Returns `None` when the data is malformed.
pub fn parse_load_option(number: u16, data: &[u8]) -> Option<EfiBootEntry> {
    let attributes = u32::from_le_bytes(data.get(0..4)?.try_into().ok()?);
    let path_length = usize::from(u16::from_le_bytes(data.get(4..6)?.try_into().ok()?));

    // The description is a NUL-terminated UTF-16 string.
    let rest = data.get(6..)?;
    let description_units = rest.chunks_exact(2).position(|pair| pair == [0, 0])?;
    let description_end = description_units * 2;
    // The description is whatever the firmware stores; neutralise it.
    let description = sanitize(&efi::utf16le_to_string(&rest[..description_end]));

    let path_start = description_end + 2;
    let device_path = rest.get(path_start..path_start.checked_add(path_length)?)?;

    Some(EfiBootEntry {
        number,
        description,
        file_path: file_path_of(device_path),
        active: attributes & 1 == 1,
    })
}

/// Walks a device path and returns its file path node, if any.
fn file_path_of(mut device_path: &[u8]) -> Option<String> {
    const MEDIA_DEVICE_PATH: u8 = 0x04;
    const MEDIA_FILE_PATH: u8 = 0x04;
    const END_OF_PATH: u8 = 0x7f;

    while device_path.len() >= 4 {
        let node_type = device_path[0];
        let subtype = device_path[1];
        let length = usize::from(u16::from_le_bytes([device_path[2], device_path[3]]));
        if length < 4 || length > device_path.len() {
            return None;
        }
        if node_type == END_OF_PATH {
            return None;
        }
        if node_type == MEDIA_DEVICE_PATH && subtype == MEDIA_FILE_PATH {
            let path = sanitize(&efi::utf16le_to_string(&device_path[4..length]));
            return (!path.is_empty()).then_some(path);
        }
        device_path = &device_path[length..];
    }
    None
}

/// Extracts the entry number from an efivarfs file name such as
/// `Boot0003-8be4df61-93ca-11d2-aa0d-00e098032b8c`.
fn boot_number(file_name: &str) -> Option<u16> {
    let suffix = format!("-{EFI_GLOBAL_GUID}");
    let name = file_name.strip_suffix(suffix.as_str())?;
    let digits = name.strip_prefix("Boot")?;
    (digits.len() == 4 && digits.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| u16::from_str_radix(digits, 16).ok())
        .flatten()
}

/// Lists the firmware boot entries, ordered by number. Entries that cannot
/// be read or decoded are skipped.
pub fn list_boot_entries(ctx: &SystemContext) -> Result<Vec<EfiBootEntry>, FsError> {
    let mut entries: Vec<EfiBootEntry> = ctx
        .list_dir(EFIVARS_DIR)?
        .iter()
        .filter_map(|name| boot_number(name))
        .filter_map(|number| {
            let data = efi::read_var(ctx, &format!("Boot{number:04X}"), EFI_GLOBAL_GUID).ok()?;
            parse_load_option(number, &data)
        })
        .collect();
    entries.sort_by_key(|e| e.number);
    Ok(entries)
}

fn read_u16_list(ctx: &SystemContext, name: &str) -> Option<Vec<u16>> {
    let data = efi::read_var(ctx, name, EFI_GLOBAL_GUID).ok()?;
    Some(
        data.chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect(),
    )
}

/// The firmware boot order.
pub fn boot_order(ctx: &SystemContext) -> Option<Vec<u16>> {
    read_u16_list(ctx, "BootOrder")
}

/// The entry the firmware used for the current boot.
pub fn boot_current(ctx: &SystemContext) -> Option<u16> {
    read_u16_list(ctx, "BootCurrent")?.first().copied()
}

/// The entry already selected for the next boot, if any.
pub fn boot_next(ctx: &SystemContext) -> Option<u16> {
    read_u16_list(ctx, "BootNext")?.first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::testing::{efi_load_option, efi_var_u16_list, scenarios, Fixture};

    fn option_data(description: &str, path: Option<&str>) -> Vec<u8> {
        efi_load_option(description, path)[4..].to_vec()
    }

    #[test]
    fn decodes_a_windows_entry() {
        let data = option_data("Windows Boot Manager", Some(WINDOWS_LOADER));
        let entry = parse_load_option(0, &data).expect("entry");
        assert_eq!(entry.description, "Windows Boot Manager");
        assert_eq!(entry.file_path.as_deref(), Some(WINDOWS_LOADER));
        assert!(entry.active);
        assert!(entry.is_windows());
        assert_eq!(entry.label(), "0000");
    }

    #[test]
    fn recognises_windows_by_loader_path_even_when_renamed() {
        let data = option_data("My other OS", Some("\\efi\\microsoft\\boot\\BOOTMGFW.EFI"));
        assert!(parse_load_option(7, &data).expect("entry").is_windows());

        let linux = option_data(
            "Linux Boot Manager",
            Some("\\EFI\\systemd\\systemd-bootx64.efi"),
        );
        assert!(!parse_load_option(1, &linux).expect("entry").is_windows());
    }

    #[test]
    fn an_entry_without_file_path_is_decoded() {
        let data = option_data("UEFI: PXE IPv4", None);
        let entry = parse_load_option(0x10, &data).expect("entry");
        assert_eq!(entry.file_path, None);
        assert_eq!(entry.label(), "0010");
    }

    #[test]
    fn hostile_descriptions_are_neutralised() {
        let data = option_data("Windows\x1b[2J Boot Manager", Some("\\EFI\\x\x1b[31m.efi"));
        let entry = parse_load_option(0, &data).expect("entry");
        assert!(!entry.description.chars().any(char::is_control));
        assert!(!entry
            .file_path
            .as_deref()
            .unwrap_or_default()
            .chars()
            .any(char::is_control));
    }

    #[test]
    fn malformed_data_is_rejected_without_panicking() {
        assert_eq!(parse_load_option(0, &[]), None);
        assert_eq!(parse_load_option(0, &[1, 0, 0, 0, 4]), None);
        // No NUL terminator on the description.
        assert_eq!(
            parse_load_option(0, &[1, 0, 0, 0, 4, 0, 0x41, 0x00, 0x42, 0x00]),
            None
        );
        // Declared path length runs past the end of the data.
        let mut truncated = option_data("X", Some("\\a"));
        truncated.truncate(truncated.len() - 3);
        assert_eq!(parse_load_option(0, &truncated), None);
        // A device path node claiming a zero length must not loop forever.
        assert_eq!(file_path_of(&[0x04, 0x04, 0x00, 0x00, 0xff, 0xff]), None);
    }

    #[test]
    fn extracts_boot_numbers_from_file_names() {
        let guid = EFI_GLOBAL_GUID;
        assert_eq!(boot_number(&format!("Boot0003-{guid}")), Some(3));
        assert_eq!(boot_number(&format!("Boot00AF-{guid}")), Some(0xAF));
        assert_eq!(boot_number(&format!("BootOrder-{guid}")), None);
        assert_eq!(boot_number(&format!("BootCurrent-{guid}")), None);
        assert_eq!(
            boot_number("Boot0003-00000000-0000-0000-0000-000000000000"),
            None
        );
    }

    #[test]
    fn lists_entries_and_order_from_a_scenario() {
        let scenario = scenarios::cachyos_desktop();
        let ctx = scenario.context();
        let entries = list_boot_entries(&ctx).expect("entries");
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_windows());
        assert_eq!(entries[1].description, "Linux Boot Manager");
        assert_eq!(boot_order(&ctx), Some(vec![1, 0]));
        assert_eq!(boot_current(&ctx), Some(1));
        assert_eq!(boot_next(&ctx), None);
    }

    #[test]
    fn reports_a_pending_boot_next() {
        let fixture = Fixture::new().bytes(
            &efi::var_path("BootNext", EFI_GLOBAL_GUID),
            &efi_var_u16_list(&[4]),
        );
        assert_eq!(boot_next(&fixture.context()), Some(4));
    }

    #[test]
    fn missing_efivars_is_an_error_not_an_empty_list() {
        let fixture = Fixture::new();
        assert_eq!(
            list_boot_entries(&fixture.context()),
            Err(FsError::NotFound)
        );
    }
}
