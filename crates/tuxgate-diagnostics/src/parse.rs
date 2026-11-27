//! Small parsers for the text formats found under `/etc`, `/proc` and `/sys`.

use std::collections::BTreeMap;

/// Parses `KEY=value` lines as found in `/etc/os-release` and sysfs `uevent`
/// files. Surrounding quotes are removed; comments and blank lines ignored.
pub fn key_values(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| {
            let value = value.trim();
            let unquoted = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                .unwrap_or(value);
            (key.trim().to_string(), unquoted.to_string())
        })
        .collect()
}

/// Returns the first value of a `key : value` field in `/proc/cpuinfo`.
pub fn cpuinfo_field(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Returns the CPU feature flags of the first processor.
pub fn cpu_flags(text: &str) -> Vec<String> {
    cpuinfo_field(text, "flags")
        .or_else(|| cpuinfo_field(text, "Features"))
        .map(|flags| flags.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

/// Returns the bracketed choice of a sysfs selector such as
/// `none [integrity] confidentiality`.
pub fn bracketed(text: &str) -> Option<&str> {
    let start = text.find('[')?;
    let end = text[start..].find(']')? + start;
    let inner = text[start + 1..end].trim();
    (!inner.is_empty()).then_some(inner)
}

/// Returns the value of a `key=value` kernel command line parameter. The
/// last occurrence wins, as in the kernel.
pub fn cmdline_value<'a>(cmdline: &'a str, key: &str) -> Option<&'a str> {
    cmdline
        .split_whitespace()
        .filter_map(|param| param.split_once('='))
        .filter(|(name, _)| *name == key)
        .map(|(_, value)| value)
        .next_back()
}

/// Parses a sysfs hexadecimal identifier such as `0x10de`.
pub fn hex_id(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    u32::from_str_radix(digits, 16).ok()
}

/// Finds the first dotted version number (`580.95.05`, `10.0`) in a text.
pub fn first_version(text: &str) -> Option<&str> {
    text.split(|c: char| c.is_whitespace())
        .map(|token| token.trim_matches(|c: char| !c.is_ascii_digit()))
        .find(|token| {
            token.contains('.')
                && token.chars().all(|c| c.is_ascii_digit() || c == '.')
                && token.split('.').all(|part| !part.is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release() {
        let map = key_values(
            "# comment\nNAME=\"CachyOS Linux\"\nID=cachyos\nID_LIKE='arch'\n\nBROKEN LINE\nEMPTY=\n",
        );
        assert_eq!(map.get("NAME").map(String::as_str), Some("CachyOS Linux"));
        assert_eq!(map.get("ID").map(String::as_str), Some("cachyos"));
        assert_eq!(map.get("ID_LIKE").map(String::as_str), Some("arch"));
        assert_eq!(map.get("EMPTY").map(String::as_str), Some(""));
        assert!(!map.contains_key("BROKEN LINE"));
    }

    #[test]
    fn reads_cpuinfo_fields() {
        let text = "processor\t: 0\nmodel name\t: AMD Ryzen 7\nflags\t\t: fpu svm\n\nprocessor\t: 1\nmodel name\t: other\n";
        assert_eq!(
            cpuinfo_field(text, "model name").as_deref(),
            Some("AMD Ryzen 7")
        );
        assert_eq!(cpuinfo_field(text, "missing"), None);
        assert_eq!(cpu_flags(text), ["fpu", "svm"]);
        assert!(cpu_flags("processor: 0\n").is_empty());
    }

    #[test]
    fn finds_the_bracketed_choice() {
        assert_eq!(
            bracketed("none [integrity] confidentiality\n"),
            Some("integrity")
        );
        assert_eq!(bracketed("[none] integrity confidentiality"), Some("none"));
        assert_eq!(bracketed("none integrity"), None);
        assert_eq!(bracketed("[] x"), None);
    }

    #[test]
    fn reads_command_line_parameters() {
        let cmdline = "root=/dev/sda2 rw iommu=off lockdown=integrity iommu=pt quiet";
        assert_eq!(cmdline_value(cmdline, "lockdown"), Some("integrity"));
        assert_eq!(cmdline_value(cmdline, "iommu"), Some("pt"));
        assert_eq!(cmdline_value(cmdline, "quiet"), None);
        assert_eq!(cmdline_value(cmdline, "root"), Some("/dev/sda2"));
    }

    #[test]
    fn parses_hex_identifiers() {
        assert_eq!(hex_id("0x10de\n"), Some(0x10de));
        assert_eq!(hex_id("030000"), Some(0x03_0000));
        assert_eq!(hex_id("nope"), None);
    }

    #[test]
    fn extracts_versions() {
        assert_eq!(
            first_version(
                "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  580.95.05  Release Build"
            ),
            Some("580.95.05")
        );
        assert_eq!(first_version("wine-10.19 (Staging)"), Some("10.19"));
        assert_eq!(first_version("no version here"), None);
        assert_eq!(first_version("x86_64 build"), None);
    }
}
