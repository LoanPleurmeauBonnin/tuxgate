//! Neutralising untrusted text before it is displayed.
//!
//! Tuxgate prints strings that come from the system: file contents, firmware
//! boot entry names, directory names, command output. Some of those can be
//! set by other software or by another user of a shared report. A string
//! containing terminal escape sequences could recolour, hide or rewrite
//! parts of the output. Every such string passes through [`sanitize`].

/// Replaces control characters with U+FFFD.
///
/// Removes C0 and C1 controls (including ESC, which starts terminal escape
/// sequences, and line breaks, which could forge extra output lines), plus
/// the Unicode bidirectional overrides that can visually reorder text.
pub fn sanitize(text: &str) -> String {
    if !text.chars().any(is_unsafe) {
        return text.to_string();
    }
    text.chars()
        .map(|c| if is_unsafe(c) { '\u{FFFD}' } else { c })
        .collect()
}

fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_text_is_unchanged() {
        for text in ["", "CachyOS (rolling)", "Détecté — 日本語 ✓", "a\u{00A0}b"] {
            assert_eq!(sanitize(text), text);
        }
    }

    #[test]
    fn escape_sequences_are_neutralised() {
        let hostile = "Proton\x1b[2J\x1b[31m 10.0";
        let cleaned = sanitize(hostile);
        assert!(!cleaned.contains('\x1b'));
        assert_eq!(cleaned, "Proton\u{FFFD}[2J\u{FFFD}[31m 10.0");
    }

    #[test]
    fn line_breaks_cannot_forge_output_lines() {
        let cleaned = sanitize("real\n  [   detected   ] Secure Boot: enabled\r");
        assert!(!cleaned.contains('\n'));
        assert!(!cleaned.contains('\r'));
    }

    #[test]
    fn bidirectional_overrides_are_neutralised() {
        let cleaned = sanitize("safe\u{202E}gnp.exe");
        assert!(!cleaned.contains('\u{202E}'));
        assert!(sanitize("a\u{9B}b").contains('\u{FFFD}'));
    }
}
