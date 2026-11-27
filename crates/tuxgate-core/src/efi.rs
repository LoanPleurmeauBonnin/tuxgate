//! Read-only access to UEFI variables through efivarfs.
//!
//! Each file under `/sys/firmware/efi/efivars` is named `Name-GUID` and holds
//! four bytes of attributes, little endian, followed by the variable data.

use crate::context::{FsError, SystemContext};

/// Directory where efivarfs is mounted.
pub const EFIVARS_DIR: &str = "/sys/firmware/efi/efivars";

/// Directory that exists when the system was booted through UEFI.
pub const EFI_DIR: &str = "/sys/firmware/efi";

/// GUID of the variables defined by the UEFI specification.
pub const EFI_GLOBAL_GUID: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";

/// GUID of the systemd Boot Loader Interface variables.
pub const LOADER_GUID: &str = "4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";

/// Path of a variable file.
pub fn var_path(name: &str, guid: &str) -> String {
    format!("{EFIVARS_DIR}/{name}-{guid}")
}

/// Reads the data of a variable, without its attribute prefix.
pub fn read_var(ctx: &SystemContext, name: &str, guid: &str) -> Result<Vec<u8>, FsError> {
    let bytes = ctx.read_bytes(&var_path(name, guid))?;
    if bytes.len() < 4 {
        return Err(FsError::Other(format!(
            "variable {name} is truncated ({} bytes)",
            bytes.len()
        )));
    }
    Ok(bytes[4..].to_vec())
}

/// Reads a variable holding a single byte, such as `SecureBoot`.
pub fn read_u8(ctx: &SystemContext, name: &str, guid: &str) -> Result<u8, FsError> {
    let data = read_var(ctx, name, guid)?;
    data.first()
        .copied()
        .ok_or_else(|| FsError::Other(format!("variable {name} is empty")))
}

/// Decodes a UTF-16LE string, stopping at the first NUL.
pub fn utf16le_to_string(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// True when the system exposes UEFI runtime information.
pub fn booted_with_uefi(ctx: &SystemContext) -> bool {
    ctx.is_dir(EFI_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{efi_var_u8, efi_var_utf16, Fixture};

    #[test]
    fn reads_a_byte_variable() {
        let fixture =
            Fixture::new().bytes(&var_path("SecureBoot", EFI_GLOBAL_GUID), &efi_var_u8(1));
        let ctx = fixture.context();
        assert_eq!(read_u8(&ctx, "SecureBoot", EFI_GLOBAL_GUID), Ok(1));
    }

    #[test]
    fn rejects_truncated_variables() {
        let fixture = Fixture::new().bytes(&var_path("SecureBoot", EFI_GLOBAL_GUID), &[0x06, 0x00]);
        let ctx = fixture.context();
        assert!(matches!(
            read_var(&ctx, "SecureBoot", EFI_GLOBAL_GUID),
            Err(FsError::Other(_))
        ));
    }

    #[test]
    fn missing_variable_is_not_found() {
        let fixture = Fixture::new();
        let ctx = fixture.context();
        assert_eq!(
            read_var(&ctx, "SecureBoot", EFI_GLOBAL_GUID),
            Err(FsError::NotFound)
        );
    }

    #[test]
    fn decodes_utf16_strings() {
        let raw = efi_var_utf16("systemd-boot 258.2-1-arch");
        assert_eq!(utf16le_to_string(&raw[4..]), "systemd-boot 258.2-1-arch");
        assert_eq!(
            utf16le_to_string(&[0x41, 0x00, 0x00, 0x00, 0x42, 0x00]),
            "A"
        );
        assert_eq!(utf16le_to_string(&[]), "");
    }
}
