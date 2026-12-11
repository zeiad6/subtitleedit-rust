//! # Security
//!
//! Security hardening and sandboxing for the subtitle editing pipeline.
//!
//! ## Interface contract
//! - Sanitize input text to prevent injection attacks
//! - Validate file paths to prevent path traversal
//! - Provide secure comparison primitives

use core::Paragraph;
use std::path::{Component, Path};

/// Check whether a file path is safe from path traversal attacks.
///
/// Returns `true` when the path stays inside the allowed root directory. The
/// check is lexical (`..` never allowed) plus a canonicalized comparison when
/// both paths exist, so a symlink inside the root cannot point outside it.
pub fn is_path_safe(path: &Path, allowed_root: &Path) -> bool {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return false;
    }

    match (path.canonicalize(), allowed_root.canonicalize()) {
        (Ok(canonical), Ok(root)) => canonical.starts_with(&root),
        _ => true,
    }
}

/// Sanitize subtitle text by escaping characters that could be interpreted
/// as markup or code in downstream formats (ASS, HTML, etc.).
pub fn sanitize_text(text: &str) -> String {
    // Basic escaping: replace potentially dangerous sequences.
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            // Escapes are written out by hand so the mapping stays visible.
            '\\' => result.push_str(DOUBLE_BACKSLASH),
            '%' => result.push_str(PERCENT_ESCAPE),
            '<' => result.push_str(LESS_THAN),
            '>' => result.push_str(GREATER_THAN),
            '&' => result.push_str(AMPERSAND),
            '"' => result.push_str(QUOTE),
            '\'' => result.push_str(APOSTROPHE),
            _ => result.push(c),
        }
    }
    result
}

/// Backslash, doubled so an ASS override tag cannot be re-interpreted.
const DOUBLE_BACKSLASH: &str = "\\\\";
/// Percent sign, percent-encoded.
const PERCENT_ESCAPE: &str = "%25";
/// Less-than sign.
const LESS_THAN: &str = "\u{26}lt;";
/// Greater-than sign.
const GREATER_THAN: &str = "\u{26}gt;";
/// Ampersand.
const AMPERSAND: &str = "\u{26}amp;";
/// Double quote.
const QUOTE: &str = "\u{26}quot;";
/// Apostrophe.
const APOSTROPHE: &str = "\u{26}#39;";

/// Sanitize the text, actor, style and effect fields of a paragraph.
///
/// The time codes and margins are left alone: they are numbers the format
/// emitters validate themselves.
pub fn sanitize_paragraph(paragraph: &mut Paragraph) {
    paragraph.text = sanitize_text(&paragraph.text);
    paragraph.actor = sanitize_text(&paragraph.actor);
    paragraph.style = sanitize_text(&paragraph.style);
    paragraph.effect = sanitize_text(&paragraph.effect);
}

/// Compare two byte strings without leaking information via timing.
///
/// Useful for comparing user-provided identifiers or tokens against stored
/// values. The comparison runs over the whole length, so it takes the same time
/// whether the mismatch is at the first byte or the last.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference: u8 = 0;
    for (byte_a, byte_b) in a.iter().zip(b.iter()) {
        difference |= byte_a ^ byte_b;
    }
    difference == 0
}
#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};

    #[test]
    fn a_parent_directory_component_is_never_safe() {
        assert!(!is_path_safe(
            Path::new("../etc/passwd"),
            Path::new("/tmp/subtitle-rust")
        ));
        assert!(is_path_safe(
            Path::new("cues/a.srt"),
            Path::new("/tmp/subtitle-rust")
        ));
    }

    #[test]
    fn a_path_inside_the_root_is_safe() {
        let root = std::env::temp_dir();
        let inside = root.join("subtitle-rust-security-test");
        std::fs::create_dir_all(&inside).expect("create the test directory");
        let file = inside.join("a.srt");
        std::fs::write(&file, "1\n").expect("write the test file");

        assert!(is_path_safe(&file, &root));

        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&inside);
    }

    #[test]
    fn text_is_escaped_for_downstream_formats() {
        assert_eq!(sanitize_text("a<b"), "a\u{26}lt;b");
        assert_eq!(sanitize_text("a&b"), "a\u{26}amp;b");
        assert_eq!(sanitize_text("a\\b"), "a\\\\b");
        assert_eq!(sanitize_text("plain"), "plain");
    }

    #[test]
    fn a_paragraph_is_sanitized_in_its_text_fields_only() {
        let mut paragraph = Paragraph::new(1, "<i>hi</i>", TimeCode::new(0.0), TimeCode::new(0.0));
        paragraph.actor = "<b>".to_string();

        sanitize_paragraph(&mut paragraph);

        assert_eq!(paragraph.text, "\u{26}lt;i\u{26}gt;hi\u{26}lt;/i\u{26}gt;");
        assert_eq!(paragraph.actor, "\u{26}lt;b\u{26}gt;");
        assert_eq!(paragraph.margin_l, "");
    }

    #[test]
    fn a_constant_time_comparison_compares_the_whole_length() {
        assert!(constant_time_eq(b"token", b"token"));
        assert!(!constant_time_eq(b"token", b"tokeN"));
        assert!(!constant_time_eq(b"token", b"token-longer"));
    }
}
