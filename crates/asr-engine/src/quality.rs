//! Speech-to-text quality report, ported from the C#
//! `SpeechToTextQualityReport` in
//! `src/ui/Features/Video/SpeechToText/SpeechToTextQualityReport.cs`.
//!
//! The report scans a final subtitle for the five defect classes users keep
//! running into (upstream issue #13973): lines too short to read, suspiciously
//! long lines, overlaps, non-speech descriptions and repeated (looping) lines.
//! Lines dropped by post-processing are kept separately in
//! [`SpeechToTextQualityReport::removed`] so the report can tell "fixed" from
//! "still there".
//!
//! Upstream uses .NET `Regex`, `HtmlUtil.RemoveHtmlTags(text, true)` and
//! `CalcAll.CountCharacters`. This port implements the equivalent matching,
//! tag stripping and character counting locally, with no new crate
//! dependencies.

use core::{Paragraph, Subtitle, TimeCode};
use std::fmt;

/// Category of a quality defect (C# `SpeechToTextQualityIssueType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpeechToTextQualityIssueType {
    /// Display time below the minimum, or reading speed above the maximum.
    TooShort,
    /// Display time above the maximum, or a long span with very little text.
    TooLong,
    /// End time is later than the next line's start time.
    Overlap,
    /// Text is only a sound/music description such as `"[Music]"`.
    NonSpeech,
    /// Same text as the previous line (engine loop).
    Repeated,
}

impl fmt::Display for SpeechToTextQualityIssueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::TooShort => "TooShort",
            Self::TooLong => "TooLong",
            Self::Overlap => "Overlap",
            Self::NonSpeech => "NonSpeech",
            Self::Repeated => "Repeated",
        };
        f.write_str(name)
    }
}

/// One reported defect (C# `SpeechToTextQualityIssue`).
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechToTextQualityIssue {
    /// The defect category.
    pub r#type: SpeechToTextQualityIssueType,
    /// 1-based paragraph number in the analyzed subtitle.
    pub number: i32,
    /// Start time of the offending paragraph.
    pub start_time: TimeCode,
    /// End time of the offending paragraph.
    pub end_time: TimeCode,
    /// Text of the offending paragraph.
    pub text: String,
    /// Short machine-independent detail, e.g. `"0.2 s"` or `"31.5 cps"`.
    pub detail: String,
}

/// Result of checking a speech-to-text transcript for defect classes.
///
/// Mirrors C# `SpeechToTextQualityReport`: [`Self::analyze`] appends to
/// `issues` (it does not clear previous results), `total_lines` is set to the
/// analyzed subtitle's paragraph count, and `removed` is left for callers that
/// drop non-speech/repeated lines during post-processing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpeechToTextQualityReport {
    /// Defects still present in the analyzed subtitle.
    pub issues: Vec<SpeechToTextQualityIssue>,
    /// Lines dropped by post-processing (non-speech / repeats), for the report.
    pub removed: Vec<SpeechToTextQualityIssue>,
    /// Number of paragraphs in the analyzed subtitle.
    pub total_lines: usize,
}

/// Reading speed below this over [`SPARSE_MIN_DURATION_MS`] or more is
/// reported as `TooLong` even when the duration is within the maximum (C#
/// `SparseCharsPerSecond = 2.0`).
pub const SPARSE_CHARS_PER_SECOND: f64 = 2.0;

/// Minimum duration in milliseconds for the sparse-text check (C#
/// `SparseMinDurationMs = 4000`).
pub const SPARSE_MIN_DURATION_MS: i32 = 4000;

const MUSIC_NOTES: [char; 4] = ['♪', '♫', '♬', '¶'];

/// Strip HTML, SSA/ASS and WebVTT `v`/`c` tags, ported from the subset of
/// `HtmlUtil.RemoveHtmlTags(text, alsoSsaTags: true)` used by the report.
///
/// A `<` that does not start a recognised tag is kept verbatim, matching C#.
fn remove_html_tags(input: &str) -> String {
    if input.len() < 3 {
        return input.to_string();
    }

    let mut chars: Vec<char> = input.chars().collect();
    // C# `Utilities.RemoveSsaTags` handles `{...}` overrides and the ASS
    // `\N`/`\n`/`\h` escapes, so it must run when either opener is present.
    if chars.contains(&'{') || chars.contains(&'\\') {
        chars = remove_ssa_tags(&chars);
    }
    if !chars.contains(&'<') {
        return chars.into_iter().collect();
    }
    if chars.windows(2).any(|w| w[0] == '<' && w[1] == ' ') {
        chars = fix_invalid_italic_tags(&chars);
    }

    let mut has_b = false;
    let mut has_v = false;
    let mut has_c = false;
    let mut i = 0;
    while i + 1 < chars.len() {
        if chars[i] == '<' {
            let mut next = chars[i + 1];
            if next == '/' && i + 2 < chars.len() {
                next = chars[i + 2];
            }
            match next.to_ascii_lowercase() {
                'b' => has_b = true,
                'v' => has_v = true,
                'c' => has_c = true,
                _ => {}
            }
        }
        i += 1;
    }

    if has_b {
        remove_literal(&mut chars, "<box>");
        remove_literal(&mut chars, "</box>");
    }
    if has_v {
        remove_prefixed_tags(&mut chars, &["<v ", "<v."], "</v>");
    }
    if has_c {
        remove_prefixed_tags(&mut chars, &["<c."], "</c>");
    }

    remove_common_html_tags(&chars).into_iter().collect()
}

/// C# `Utilities.RemoveSsaTags(input, removeDrawingTags: false,
/// removeCommentBlocks: false)`.
fn remove_ssa_tags(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' => {
                let close = chars[i + 1..].iter().position(|&c| c == '}');
                if let Some(offset) = close {
                    let close = i + 1 + offset;
                    let is_override = chars.get(i + 1) == Some(&'\\');
                    let is_kara = chars[i..=close]
                        .iter()
                        .collect::<String>()
                        .starts_with("{Kara Effector");
                    if is_override || is_kara {
                        i = close + 1;
                        continue;
                    }
                }
                out.push(chars[i]);
                i += 1;
            }
            '\\' if i + 1 < chars.len() => match chars[i + 1] {
                'n' | 'N' => {
                    out.push('\n');
                    i += 2;
                }
                'h' => {
                    out.push(' ');
                    i += 2;
                }
                _ => {
                    out.push(chars[i]);
                    i += 1;
                }
            },
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn remove_literal(chars: &mut Vec<char>, literal: &str) {
    let needle: Vec<char> = literal.chars().collect();
    if needle.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i..].starts_with(&needle) {
            i += needle.len();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    *chars = out;
}

fn remove_prefixed_tags(chars: &mut Vec<char>, prefixes: &[&str], closing: &str) {
    let prefixes: Vec<Vec<char>> = prefixes.iter().map(|p| p.chars().collect()).collect();
    let close_tag: Vec<char> = closing.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let prefix = prefixes
            .iter()
            .find(|p| chars[i..].starts_with(p.as_slice()));
        if let Some(prefix) = prefix
            && let Some(offset) = chars[i + prefix.len()..].iter().position(|&c| c == '>')
        {
            i += prefix.len() + offset + 1;
            continue;
        }
        if chars[i..].starts_with(&close_tag) {
            i += close_tag.len();
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    *chars = out;
}

/// Normalise malformed whitespace inside italic tags when `"< "` is present
/// (C# `HtmlUtil.FixInvalidItalicTags`, practical subset).
fn fix_invalid_italic_tags(chars: &[char]) -> Vec<char> {
    let text: String = chars.iter().collect();
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let rest = &bytes[i..];
            let tag_end = rest.iter().position(|&b| b == b'>');
            if let Some(end) = tag_end {
                let inside = &rest[1..end];
                let letters: Vec<u8> = inside
                    .iter()
                    .copied()
                    .filter(|b| b.is_ascii_alphabetic())
                    .collect();
                let is_italic = letters.len() == 1
                    && letters[0].eq_ignore_ascii_case(&b'i')
                    && inside
                        .iter()
                        .all(|&b| matches!(b, b' ' | b'/' | b'i' | b'I'));
                if is_italic {
                    if inside.contains(&b'/') {
                        out.push_str("</i>");
                    } else {
                        out.push_str("<i>");
                    }
                    i += end + 1;
                    continue;
                }
            }
        }
        // Copy the original-case character so non-tag text is untouched.
        let ch = text[i..]
            .chars()
            .next()
            .expect("index is on a char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out.chars().collect()
}

fn starts_with_ignore_ascii_case(chars: &[char], literal: &str) -> bool {
    let needle: Vec<char> = literal.chars().collect();
    chars.len() >= needle.len()
        && chars
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

fn remove_common_html_tags(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '<' {
            out.push(chars[i]);
            i += 1;
            continue;
        }

        let rest = &chars[i..];
        let short_tag = if rest.len() >= 3
            && rest[2] == '>'
            && matches!(rest[1].to_ascii_lowercase(), 'i' | 'b' | 'u')
        {
            Some(3)
        } else if rest.len() >= 4
            && rest[3] == '>'
            && ((rest[1] == '/' && matches!(rest[2].to_ascii_lowercase(), 'i' | 'b' | 'u'))
                || (rest[2] == '/' && matches!(rest[1].to_ascii_lowercase(), 'i' | 'b' | 'u')))
        {
            Some(4)
        } else {
            None
        };
        if let Some(len) = short_tag {
            i += len;
            continue;
        }

        if starts_with_ignore_ascii_case(rest, "<font")
            && let Some(offset) = rest.iter().position(|&c| c == '>')
        {
            i += offset + 1;
            continue;
        }
        if starts_with_ignore_ascii_case(rest, "</font>") {
            i += 7;
            continue;
        }
        if starts_with_ignore_ascii_case(rest, "< /font>")
            || starts_with_ignore_ascii_case(rest, "</ font>")
        {
            i += 8;
            continue;
        }

        out.push('<');
        i += 1;
    }
    out
}

/// C# `CalcAll.CountCharacters(text, forCps: true)`: visible characters
/// including spaces, excluding tags, control characters and zero-width /
/// BiDi overrides, with multi-character grapheme elements counted once.
///
/// The ASCII/Latin fast path matches `CalcAll.cs` exactly; for characters at
/// or above U+0300 (outside U+2010..=U+2027) it approximates .NET
/// `StringInfo.GetTextElementEnumerator` using combining-mark runs.
pub fn count_characters_calc_all(text: &str) -> usize {
    let stripped = remove_html_tags(text);
    let chars: Vec<char> = stripped.chars().collect();
    let simple = chars
        .iter()
        .all(|&c| c <= '\u{02FF}' || ('\u{2010}'..='\u{2027}').contains(&c));
    if simple {
        return chars.iter().filter(|c| !c.is_control()).count();
    }

    let mut count = 0usize;
    let mut iter = chars.iter().peekable();
    while let Some(&ch) = iter.next() {
        if is_ignored_char(ch) {
            continue;
        }
        if ch == '\r' && iter.peek() == Some(&&'\n') {
            iter.next();
            continue;
        }
        count += 1;
        while iter.peek().is_some_and(|&&c| is_combining_mark(c)) {
            iter.next();
        }
    }
    count
}

fn is_ignored_char(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{200B}'
                | '\u{FEFF}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{202A}'
                | '\u{202B}'
                | '\u{202C}'
                | '\u{202D}'
                | '\u{202E}'
                | '\u{2060}'
                | '\u{2066}'
                | '\u{2067}'
                | '\u{2068}'
                | '\u{2069}'
        )
}

fn is_combining_mark(ch: char) -> bool {
    let code = ch as u32;
    (0x0300..=0x036F).contains(&code)
        || (0x1AB0..=0x1AFF).contains(&code)
        || (0x1DC0..=0x1DFF).contains(&code)
        || (0x20D0..=0x20FF).contains(&code)
        || (0xFE20..=0xFE2F).contains(&code)
}

/// C# `Paragraph.GetCharactersPerSecond` with the default `CalcAll`
/// calculator, implemented locally in this module.
///
/// Returns `999.0` for durations below 1 ms, matching upstream's guard against
/// division by zero / infinite reading speed.
pub fn characters_per_second(text: &str, duration_ms: f64) -> f64 {
    if duration_ms < 1.0 {
        return 999.0;
    }
    count_characters_calc_all(text) as f64 / (duration_ms / TimeCode::BASE_UNIT)
}

fn is_separator(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '.' | ',' | '!' | '?' | '-' | '\u{2013}' | '\u{2014}' | '\u{2026}'
        )
}

/// Whether a line is only a sound/music description, matching C#
/// `SpeechToTextQualityReport.IsNonSpeechLine` and its `NonSpeechRegex`:
/// `^\s*(?:(?:\[[^\]]*\]|\([^)]*\)|\*[^*]*\*|<[^>]*>|[♪♫♬¶]+)[\s.,!?\-–—…]*)+$`.
///
/// HTML/SSA tags are stripped first, so `"<i>x</i>"` becomes `"x"` and is
/// speech. Empty or whitespace-only lines are not non-speech lines.
pub fn is_non_speech_line(text: &str) -> bool {
    if text.trim().is_empty() {
        return false;
    }

    let no_html = remove_html_tags(text);
    let trimmed = no_html.trim();
    if trimmed.is_empty() {
        return false;
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;
    let mut groups = 0usize;
    while i < chars.len() {
        let delimiter = match chars[i] {
            '[' => Some(']'),
            '(' => Some(')'),
            '*' => Some('*'),
            '<' => Some('>'),
            _ => None,
        };
        if let Some(close) = delimiter {
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == close {
                    i += 1;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return false;
            }
        } else if MUSIC_NOTES.contains(&chars[i]) {
            while i < chars.len() && MUSIC_NOTES.contains(&chars[i]) {
                i += 1;
            }
        } else {
            return false;
        }

        while i < chars.len() && is_separator(chars[i]) {
            i += 1;
        }
        groups += 1;
    }

    groups > 0
}

/// C# `SpeechToTextQualityReport.NormalizeForRepeat`: strip HTML/SSA tags,
/// lowercase invariantly and keep letters and digits only.
pub fn normalize_for_repeat(text: &str) -> String {
    remove_html_tags(text)
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

/// C# `SpeechToTextQualityReport.IsRepeatOf`: whether `text` has the same
/// normalised letters/digits as `previous_text` (and is not empty).
pub fn is_repeat_of(text: &str, previous_text: &str) -> bool {
    let normalized = normalize_for_repeat(text);
    !normalized.is_empty() && normalized == normalize_for_repeat(previous_text)
}

/// Build one issue from a paragraph, matching C#
/// `SpeechToTextQualityReport.MakeIssue`.
pub fn make_issue(
    issue_type: SpeechToTextQualityIssueType,
    paragraph: &Paragraph,
    number: i32,
    detail: impl Into<String>,
) -> SpeechToTextQualityIssue {
    SpeechToTextQualityIssue {
        r#type: issue_type,
        number,
        start_time: TimeCode::new(paragraph.start_time.total_milliseconds),
        end_time: TimeCode::new(paragraph.end_time.total_milliseconds),
        text: paragraph.text.clone(),
        detail: detail.into(),
    }
}

fn format_seconds(ms: f64) -> String {
    format!("{:.1} s", ms / TimeCode::BASE_UNIT)
}

fn format_cps(cps: f64) -> String {
    format!("{:.1} cps", cps)
}

impl SpeechToTextQualityReport {
    /// Whether any issue is recorded in [`Self::issues`] or [`Self::removed`]
    /// (C# `HasIssues`).
    pub fn has_issues(&self) -> bool {
        !self.issues.is_empty() || !self.removed.is_empty()
    }

    /// Number of issues of `issue_type` still present (C# `Count`).
    pub fn count(&self, issue_type: SpeechToTextQualityIssueType) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.r#type == issue_type)
            .count()
    }

    /// Number of issues of `issue_type` removed by post-processing (C#
    /// `RemovedCount`).
    pub fn removed_count(&self, issue_type: SpeechToTextQualityIssueType) -> usize {
        self.removed
            .iter()
            .filter(|issue| issue.r#type == issue_type)
            .count()
    }

    /// Scan `subtitle` and append defects, ported from C#
    /// `SpeechToTextQualityReport.Analyze`.
    ///
    /// Check order per paragraph (1-based `number = i + 1`):
    /// `NonSpeech` or `Repeated`, `TooShort` (duration below `min_display_ms`,
    /// else reading speed above `max_chars_per_second`), `TooLong` (duration
    /// above `max_display_ms`, else sparse text over at least
    /// [`SPARSE_MIN_DURATION_MS`]), and `Overlap` with the next paragraph when
    /// the end is more than 0.5 ms past the next start. Like upstream, this
    /// method appends to `issues` and does not clear prior results.
    pub fn analyze(
        &mut self,
        subtitle: &Subtitle,
        min_display_ms: f64,
        max_display_ms: f64,
        max_chars_per_second: f64,
    ) {
        self.total_lines = subtitle.paragraphs.len();

        for (i, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let number = (i + 1) as i32;
            let duration_ms =
                paragraph.end_time.total_milliseconds - paragraph.start_time.total_milliseconds;
            let text_no_html = remove_html_tags(&paragraph.text);
            let cps = characters_per_second(&paragraph.text, duration_ms);

            if is_non_speech_line(&paragraph.text) {
                self.issues.push(make_issue(
                    SpeechToTextQualityIssueType::NonSpeech,
                    paragraph,
                    number,
                    "",
                ));
            } else if i > 0
                && is_repeat_of(&paragraph.text, subtitle.paragraphs[i - 1].text.as_str())
            {
                self.issues.push(make_issue(
                    SpeechToTextQualityIssueType::Repeated,
                    paragraph,
                    number,
                    format!("= #{i}"),
                ));
            }

            if duration_ms < min_display_ms {
                self.issues.push(make_issue(
                    SpeechToTextQualityIssueType::TooShort,
                    paragraph,
                    number,
                    format_seconds(duration_ms),
                ));
            } else if cps > max_chars_per_second {
                self.issues.push(make_issue(
                    SpeechToTextQualityIssueType::TooShort,
                    paragraph,
                    number,
                    format_cps(cps),
                ));
            }

            if duration_ms > max_display_ms {
                self.issues.push(make_issue(
                    SpeechToTextQualityIssueType::TooLong,
                    paragraph,
                    number,
                    format_seconds(duration_ms),
                ));
            } else if duration_ms >= SPARSE_MIN_DURATION_MS as f64
                && !text_no_html.trim().is_empty()
                && cps < SPARSE_CHARS_PER_SECOND
            {
                self.issues.push(make_issue(
                    SpeechToTextQualityIssueType::TooLong,
                    paragraph,
                    number,
                    format!("{}, {}", format_seconds(duration_ms), format_cps(cps)),
                ));
            }

            if let Some(next) = subtitle.paragraphs.get(i + 1)
                && paragraph.end_time.total_milliseconds > next.start_time.total_milliseconds + 0.5
            {
                let overlap_ms =
                    paragraph.end_time.total_milliseconds - next.start_time.total_milliseconds;
                self.issues.push(make_issue(
                    SpeechToTextQualityIssueType::Overlap,
                    paragraph,
                    number,
                    format!("{overlap_ms:.0} ms"),
                ));
            }
        }
    }

    /// Format the report for logging, ported from C#
    /// `SpeechToTextQualityReport.ToLogString`.
    ///
    /// Categories are emitted in enum declaration order (`TooShort`,
    /// `TooLong`, `Overlap`, `NonSpeech`, `Repeated`) and only when their count
    /// or removed count is non-zero.
    pub fn to_log_string(&self) -> String {
        let mut parts = Vec::new();
        for issue_type in [
            SpeechToTextQualityIssueType::TooShort,
            SpeechToTextQualityIssueType::TooLong,
            SpeechToTextQualityIssueType::Overlap,
            SpeechToTextQualityIssueType::NonSpeech,
            SpeechToTextQualityIssueType::Repeated,
        ] {
            let n = self.count(issue_type);
            let r = self.removed_count(issue_type);
            if n > 0 || r > 0 {
                if r > 0 {
                    parts.push(format!("{issue_type}: {n} (removed {r})"));
                } else {
                    parts.push(format!("{issue_type}: {n}"));
                }
            }
        }

        if parts.is_empty() {
            format!(
                "Quality check: no issues found in {} lines",
                self.total_lines
            )
        } else {
            format!(
                "Quality check ({} lines): {}",
                self.total_lines,
                parts.join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(start_ms: f64, end_ms: f64, text: &str) -> Paragraph {
        Paragraph::new(1, text, TimeCode::new(start_ms), TimeCode::new(end_ms))
    }

    fn analyze(subtitle: &Subtitle) -> SpeechToTextQualityReport {
        let mut report = SpeechToTextQualityReport::default();
        report.analyze(subtitle, 1_000.0, 7_000.0, 30.0);
        report
    }

    #[test]
    fn non_speech_matcher_covers_every_upstream_group() {
        for text in [
            "[music]",
            "(laughs)",
            "*applause*",
            "♪♫",
            "¶",
            "[Música] (risas)",
            "[a]. ",
            "[a] (b) *c* ♪ <x>, … —",
            "   [music]   ",
            "<unknown>",
            "[].!?,-–—…",
            // C# strips HTML tags before matching, so this becomes "[music]".
            "<i>[music]</i>",
        ] {
            assert!(is_non_speech_line(text), "expected non-speech: {text:?}");
        }
        for text in [
            "",
            "   ",
            "hello",
            "hello [x]",
            "[a] hello [b]",
            // HTML-stripped to "x" which is real speech.
            "<i>x</i>",
            "[a]]",
            "[[a]]",
            "*a*b*",
            "-",
            "♪ hello",
        ] {
            assert!(!is_non_speech_line(text), "expected speech: {text:?}");
        }
    }

    #[test]
    fn repeat_normalization_strips_tags_punctuation_and_case() {
        assert_eq!(normalize_for_repeat("<i>Hello, world!</i>"), "helloworld");
        assert_eq!(normalize_for_repeat("HELLO WORLD"), "helloworld");
        // ASS escapes are stripped even without a {...} override block.
        assert_eq!(normalize_for_repeat("Hello\\Nworld"), "helloworld");
        assert_eq!(characters_per_second("Hello\\Nworld", 2_000.0), 5.0);
        assert_eq!(normalize_for_repeat("!!!"), "");
        assert!(is_repeat_of("<i>Hi!</i>", "hi"));
        assert!(!is_repeat_of("!!!", "!!!"));
        assert!(!is_repeat_of("hello", "world"));
    }

    #[test]
    fn characters_per_second_follows_calc_all() {
        assert_eq!(characters_per_second("hello world", 2_000.0), 5.5);
        assert_eq!(characters_per_second("<i>hello</i> world", 2_000.0), 5.5);
        assert_eq!(characters_per_second("a b", 1_000.0), 3.0);
        assert_eq!(characters_per_second("Música", 1_000.0), 6.0);
        assert_eq!(characters_per_second("hello", 0.0), 999.0);
        assert_eq!(characters_per_second("hello", 0.5), 999.0);
        assert_eq!(characters_per_second("a\nb", 1_000.0), 2.0);
        assert_eq!(
            count_characters_calc_all("<font color=\"red\">a</font> b"),
            3
        );
    }

    #[test]
    fn analyze_reports_all_issue_types_in_upstream_order() {
        let subtitle = Subtitle::new(vec![
            // NonSpeech + TooShort (0.5 s duration < 1000 ms) + Overlap (end 500 > 0.5)
            paragraph(0.0, 500.0, "[Music]"),
            // Repeated (= #1) — same normalized text as previous.
            paragraph(0.0, 1_000.0, "[music]"),
            // TooLong by sparse cps (4.0 s, 2 chars => 0.5 cps < 2.0).
            paragraph(2_000.0, 6_000.0, "ab"),
        ]);
        let mut report = SpeechToTextQualityReport::default();
        report.analyze(&subtitle, 1_000.0, 7_000.0, 30.0);

        assert_eq!(report.total_lines, 3);
        let found: Vec<(SpeechToTextQualityIssueType, i32, &str)> = report
            .issues
            .iter()
            .map(|i| (i.r#type, i.number, i.detail.as_str()))
            .collect();
        assert_eq!(
            found,
            vec![
                (SpeechToTextQualityIssueType::NonSpeech, 1, ""),
                (SpeechToTextQualityIssueType::TooShort, 1, "0.5 s"),
                (SpeechToTextQualityIssueType::Overlap, 1, "500 ms"),
                (SpeechToTextQualityIssueType::NonSpeech, 2, ""),
                (SpeechToTextQualityIssueType::TooLong, 3, "4.0 s, 0.5 cps"),
            ]
        );
        assert_eq!(report.issues[0].start_time, TimeCode::new(0.0));
        assert_eq!(report.issues[0].end_time, TimeCode::new(500.0));
        assert_eq!(report.issues[0].text, "[Music]");
    }

    #[test]
    fn analyze_distinguishes_too_short_by_duration_and_cps() {
        let subtitle = Subtitle::new(vec![
            paragraph(0.0, 500.0, "short"),
            // 46 visible characters over 1.0 s => 46.0 cps (> 30.0).
            paragraph(
                1_000.0,
                2_000.0,
                "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrst",
            ),
        ]);
        let report = analyze(&subtitle);
        let details: Vec<&str> = report.issues.iter().map(|i| i.detail.as_str()).collect();
        assert_eq!(details, vec!["0.5 s", "46.0 cps"]);
        assert_eq!(report.count(SpeechToTextQualityIssueType::TooShort), 2);
    }

    #[test]
    fn analyze_reports_too_long_by_duration_and_sparse_text() {
        let subtitle = Subtitle::new(vec![
            paragraph(0.0, 8_000.0, "a long line"),
            paragraph(9_000.0, 13_000.0, "abcd"),
        ]);
        let report = analyze(&subtitle);
        let found: Vec<(SpeechToTextQualityIssueType, &str)> = report
            .issues
            .iter()
            .map(|i| (i.r#type, i.detail.as_str()))
            .collect();
        assert_eq!(
            found,
            vec![
                (SpeechToTextQualityIssueType::TooLong, "8.0 s"),
                (SpeechToTextQualityIssueType::TooLong, "4.0 s, 1.0 cps"),
            ]
        );
    }

    #[test]
    fn analyze_detects_repeat_with_normalization() {
        let subtitle = Subtitle::new(vec![
            paragraph(0.0, 1_500.0, "Hello,  world!"),
            paragraph(2_000.0, 3_000.0, "<i>hello world</i>"),
            paragraph(4_000.0, 5_000.0, "different"),
        ]);
        let report = analyze(&subtitle);
        let repeats: Vec<(i32, &str)> = report
            .issues
            .iter()
            .filter(|i| i.r#type == SpeechToTextQualityIssueType::Repeated)
            .map(|i| (i.number, i.detail.as_str()))
            .collect();
        assert_eq!(repeats, vec![(2, "= #1")]);
    }

    #[test]
    fn analyze_overlap_boundary_is_strictly_greater_than_half_ms() {
        let at_boundary = Subtitle::new(vec![
            paragraph(0.0, 1_000.5, "first"),
            paragraph(1_000.0, 2_000.0, "second"),
        ]);
        assert_eq!(
            analyze(&at_boundary).count(SpeechToTextQualityIssueType::Overlap),
            0
        );

        let past_boundary = Subtitle::new(vec![
            paragraph(0.0, 1_000.6, "first"),
            paragraph(1_000.0, 2_000.0, "second"),
        ]);
        let report = analyze(&past_boundary);
        assert_eq!(report.count(SpeechToTextQualityIssueType::Overlap), 1);
        assert_eq!(report.issues[0].detail, "1 ms");
    }

    #[test]
    fn analyze_sparse_cps_boundaries() {
        // Duration < 4000 ms: no sparse check.
        let short = Subtitle::new(vec![paragraph(0.0, 3_999.0, "a")]);
        assert!(analyze(&short).issues.is_empty());

        // Duration exactly 4000 ms, cps exactly 2.0: not < 2.0.
        let exact = Subtitle::new(vec![paragraph(0.0, 4_000.0, "abcdefgh")]);
        assert!(analyze(&exact).issues.is_empty());

        // Duration exactly 4000 ms, cps 1.75 (< 2.0): sparse TooLong.
        let sparse = Subtitle::new(vec![paragraph(0.0, 4_000.0, "abcdefg")]);
        let report = analyze(&sparse);
        assert_eq!(report.issues.len(), 1);
        assert_eq!(
            report.issues[0].r#type,
            SpeechToTextQualityIssueType::TooLong
        );
        assert_eq!(report.issues[0].detail, "4.0 s, 1.8 cps");

        // Empty after tag removal: no sparse check (duration within max).
        let empty = Subtitle::new(vec![paragraph(0.0, 6_000.0, "<i></i>")]);
        assert!(analyze(&empty).issues.is_empty());
    }

    #[test]
    fn report_counts_removed_and_logs_both_branches() {
        let empty = SpeechToTextQualityReport {
            total_lines: 3,
            ..Default::default()
        };
        assert!(!empty.has_issues());
        assert_eq!(
            empty.to_log_string(),
            "Quality check: no issues found in 3 lines"
        );

        let mut report = SpeechToTextQualityReport::default();
        report.removed.push(make_issue(
            SpeechToTextQualityIssueType::NonSpeech,
            &paragraph(0.0, 1_000.0, "[Music]"),
            1,
            "",
        ));
        report.removed.push(make_issue(
            SpeechToTextQualityIssueType::Repeated,
            &paragraph(1_000.0, 2_000.0, "Hello"),
            2,
            "= #1",
        ));
        report.issues.push(make_issue(
            SpeechToTextQualityIssueType::TooLong,
            &paragraph(2_000.0, 9_000.0, "text"),
            3,
            "7.0 s",
        ));
        report.total_lines = 3;

        assert!(report.has_issues());
        assert_eq!(report.count(SpeechToTextQualityIssueType::TooLong), 1);
        assert_eq!(
            report.removed_count(SpeechToTextQualityIssueType::NonSpeech),
            1
        );
        assert_eq!(
            report.removed_count(SpeechToTextQualityIssueType::Repeated),
            1
        );
        assert_eq!(
            report.to_log_string(),
            "Quality check (3 lines): TooLong: 1, NonSpeech: 0 (removed 1), Repeated: 0 (removed 1)"
        );
    }
}
