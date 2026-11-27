//! Removal of personal identifiers from report data.
//!
//! The first line of defence is not collecting them: Tuxgate never reads
//! the host name, serial numbers, MAC addresses, disk identifiers or the
//! full kernel command line into a finding. This module is the second
//! line. It rewrites what could still identify a person or a machine:
//!
//! - the home directory, replaced by `~`;
//! - any other `/home/<name>` path, replaced by `/home/<user>`;
//! - UUIDs, replaced by `<uuid>` (well-known UEFI vendor GUIDs excepted);
//! - MAC addresses, replaced by `<mac>`.

use tuxgate_bridge::WindowsDetection;
use tuxgate_core::efi::{EFI_GLOBAL_GUID, LOADER_GUID};
use tuxgate_core::{Finding, SystemContext};

/// GUIDs that identify a specification, not a machine.
const PUBLIC_GUIDS: [&str; 2] = [EFI_GLOBAL_GUID, LOADER_GUID];

/// Rewrites strings to remove personal identifiers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Anonymizer {
    home: Option<String>,
}

fn is_hex_run(text: &str, lengths: &[usize], separator: char) -> bool {
    let mut parts = text.split(separator);
    lengths.iter().all(|length| {
        parts.next().is_some_and(|part| {
            part.len() == *length && part.chars().all(|c| c.is_ascii_hexdigit())
        })
    }) && parts.next().is_none()
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36 && is_hex_run(text, &[8, 4, 4, 4, 12], '-')
}

fn is_mac(text: &str) -> bool {
    text.len() == 17 && is_hex_run(text, &[2, 2, 2, 2, 2, 2], ':')
}

/// Replaces UUIDs and MAC addresses that stand as separate tokens.
fn redact_identifiers(text: &str) -> String {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;

    while index < chars.len() {
        let (offset, current) = chars[index];
        let at_boundary = index == 0 || !chars[index - 1].1.is_ascii_alphanumeric();

        if at_boundary && current.is_ascii_hexdigit() {
            let mut replaced = false;
            for (length, placeholder, matches) in [
                (36, "<uuid>", is_uuid as fn(&str) -> bool),
                (17, "<mac>", is_mac as fn(&str) -> bool),
            ] {
                let Some(candidate) = text.get(offset..offset + length) else {
                    continue;
                };
                let followed_by_more = text[offset + length..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric());
                if matches(candidate) && !followed_by_more {
                    if PUBLIC_GUIDS.contains(&candidate.to_ascii_lowercase().as_str()) {
                        output.push_str(candidate);
                    } else {
                        output.push_str(placeholder);
                    }
                    // Candidates are ASCII, so bytes and characters coincide.
                    index += length;
                    replaced = true;
                    break;
                }
            }
            if replaced {
                continue;
            }
        }
        output.push(current);
        index += 1;
    }
    output
}

/// Replaces the user segment of every `/home/<name>` path.
fn redact_home_paths(text: &str) -> String {
    const PREFIX: &str = "/home/";
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find(PREFIX) {
        let after = &rest[position + PREFIX.len()..];
        let name_length = after
            .find(|c: char| c == '/' || c.is_whitespace() || matches!(c, ',' | ')' | '"' | '\''))
            .unwrap_or(after.len());
        output.push_str(&rest[..position]);
        if name_length == 0 {
            output.push_str(PREFIX);
        } else {
            output.push_str("/home/<user>");
        }
        rest = &after[name_length..];
    }
    output.push_str(rest);
    output
}

impl Anonymizer {
    /// Builds an anonymiser knowing the given home directory.
    pub fn new(home: Option<&str>) -> Self {
        Self {
            home: home
                .map(|h| h.trim_end_matches('/').to_string())
                // Never treat "/" or a one-character path as a home directory.
                .filter(|h| h.len() > 1),
        }
    }

    /// Builds an anonymiser from the inspected session's environment.
    pub fn from_context(ctx: &SystemContext) -> Self {
        Self::new(ctx.env("HOME"))
    }

    /// Returns the text with personal identifiers removed.
    pub fn scrub(&self, text: &str) -> String {
        let mut scrubbed = text.to_string();
        if let Some(home) = &self.home {
            scrubbed = scrubbed.replace(home.as_str(), "~");
        }
        scrubbed = redact_home_paths(&scrubbed);
        redact_identifiers(&scrubbed)
    }

    fn scrub_in_place(&self, text: &mut String) {
        *text = self.scrub(text);
    }

    /// Scrubs every free-text field of the findings.
    pub fn scrub_findings(&self, findings: &mut [Finding]) {
        for finding in findings {
            if let Some(value) = &mut finding.value {
                self.scrub_in_place(value);
            }
            for evidence in &mut finding.evidence {
                self.scrub_in_place(&mut evidence.source);
            }
            for note in &mut finding.notes {
                self.scrub_in_place(note);
            }
        }
    }

    /// Scrubs every free-text field of the Windows detection.
    pub fn scrub_windows(&self, windows: &mut WindowsDetection) {
        for text in windows
            .evidence
            .iter_mut()
            .chain(windows.notes.iter_mut())
            .chain(windows.partition_hints.iter_mut())
            .chain(windows.esp_loader.iter_mut())
            .chain(windows.systemd_boot_entry.iter_mut())
        {
            self.scrub_in_place(text);
        }
        for entry in &mut windows.efi_entries {
            self.scrub_in_place(&mut entry.description);
            if let Some(path) = &mut entry.file_path {
                self.scrub_in_place(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxgate_core::{Category, Status};

    #[test]
    fn replaces_the_home_directory() {
        let anonymizer = Anonymizer::new(Some("/home/ada/"));
        assert_eq!(
            anonymizer.scrub("/home/ada/.local/share/Steam/steamapps/common/Proton 10.0"),
            "~/.local/share/Steam/steamapps/common/Proton 10.0"
        );
    }

    #[test]
    fn replaces_other_users_home_paths() {
        let anonymizer = Anonymizer::new(Some("/home/ada"));
        assert_eq!(
            anonymizer.scrub("found in /home/grace/games and /home/linus/.steam, see /home/"),
            "found in /home/<user>/games and /home/<user>/.steam, see /home/"
        );
        // Works without knowing any home directory.
        assert_eq!(
            Anonymizer::new(None).scrub("\"/home/ada\""),
            "\"/home/<user>\""
        );
    }

    #[test]
    fn a_root_home_is_not_used_as_a_replacement_pattern() {
        let anonymizer = Anonymizer::new(Some("/"));
        assert_eq!(anonymizer.scrub("/usr/bin/wine"), "/usr/bin/wine");
    }

    #[test]
    fn redacts_uuids_but_keeps_public_guids() {
        let anonymizer = Anonymizer::new(None);
        assert_eq!(
            anonymizer.scrub("root=UUID=3f1c9a52-8d7e-4b1a-9c55-0a6d2f4e7b10 rw"),
            "root=UUID=<uuid> rw"
        );
        let efi_path = "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
        assert_eq!(anonymizer.scrub(efi_path), efi_path);
        assert_eq!(
            anonymizer.scrub("LoaderInfo-4A67B082-0A4C-41CF-B6C7-440B29BB8C4F"),
            "LoaderInfo-4A67B082-0A4C-41CF-B6C7-440B29BB8C4F"
        );
    }

    #[test]
    fn redacts_mac_addresses_only() {
        let anonymizer = Anonymizer::new(None);
        assert_eq!(
            anonymizer.scrub("link/ether 3c:7c:3f:1a:2b:4d brd"),
            "link/ether <mac> brd"
        );
        // A PCI address and a clock time are not MAC addresses.
        assert_eq!(
            anonymizer.scrub("0000:01:00.0 at 12:34:56"),
            "0000:01:00.0 at 12:34:56"
        );
        // Hex runs embedded in longer tokens are left alone.
        assert_eq!(
            anonymizer.scrub("x3c:7c:3f:1a:2b:4d and 3c:7c:3f:1a:2b:4dz"),
            "x3c:7c:3f:1a:2b:4d and 3c:7c:3f:1a:2b:4dz"
        );
    }

    #[test]
    fn handles_non_ascii_text() {
        let anonymizer = Anonymizer::new(Some("/home/zoé"));
        assert_eq!(
            anonymizer.scrub("Détecté dans /home/zoé/jeux — 3c:7c:3f:1a:2b:4d"),
            "Détecté dans ~/jeux — <mac>"
        );
        assert_eq!(anonymizer.scrub("é"), "é");
        assert_eq!(anonymizer.scrub(""), "");
    }

    #[test]
    fn scrubs_every_field_of_a_finding() {
        let mut findings = vec![Finding::new(
            "gaming.proton",
            Category::Gaming,
            "Proton",
            Status::Detected,
        )
        .value("build in /home/ada/x")
        .file("/home/ada/.steam/root")
        .note("disk 3f1c9a52-8d7e-4b1a-9c55-0a6d2f4e7b10")];
        Anonymizer::new(Some("/home/ada")).scrub_findings(&mut findings);
        assert_eq!(findings[0].value.as_deref(), Some("build in ~/x"));
        assert_eq!(findings[0].evidence[0].source, "~/.steam/root");
        assert_eq!(findings[0].notes[0], "disk <uuid>");
    }
}
