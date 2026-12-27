//! Subtitle linting: a port of the C# `seconv` linter.
//!
//! `SubtitleLinter.cs` checks every paragraph for empty text, too many lines,
//! lines longer than the limit once HTML is stripped, unbalanced `<i>`/`<b>`
//! tags, bad display durations and overlaps or too-small gaps with the next
//! paragraph. Thresholds and message strings come from the same upstream
//! `GeneralSettings` defaults (43 / 2 / 1000 ms / 8000 ms / 24 ms).
//!
//! Length checks count UTF-16 code units like C# `string.Length`, not Unicode
//! scalars, so a message reports the same number the C# tool reports.

use std::path::Path;

use serde::Serialize;
use subtitle_formats::Subtitle;
use subtitle_formats::text::{remove_html_tags, split_lines};

use crate::CliError;

/// Upstream `GeneralSettings.SubtitleLineMaximumLength` default.
pub const DEFAULT_MAX_LINE_LENGTH: usize = 43;
/// Upstream `GeneralSettings.MaxNumberOfLines` default.
pub const DEFAULT_MAX_LINES: usize = 2;
/// Upstream `GeneralSettings.SubtitleMinimumDisplayMilliseconds` default.
pub const DEFAULT_MIN_DISPLAY_MS: i64 = 1000;
/// Upstream `GeneralSettings.SubtitleMaximumDisplayMilliseconds` default.
pub const DEFAULT_MAX_DISPLAY_MS: i64 = 8000;
/// Upstream `GeneralSettings.MinimumMillisecondsBetweenLines` default.
pub const DEFAULT_MIN_GAP_MS: i64 = 24;

/// The limits a lint run enforces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LintThresholds {
    /// Maximum characters per line after HTML removal.
    pub max_line_length: usize,
    /// Maximum lines per paragraph.
    pub max_lines: usize,
    /// Minimum display time, in whole milliseconds.
    pub min_display_ms: i64,
    /// Maximum display time, in whole milliseconds.
    pub max_display_ms: i64,
    /// Minimum gap to the next paragraph, in whole milliseconds.
    pub min_gap_ms: i64,
}

impl Default for LintThresholds {
    fn default() -> Self {
        Self {
            max_line_length: DEFAULT_MAX_LINE_LENGTH,
            max_lines: DEFAULT_MAX_LINES,
            min_display_ms: DEFAULT_MIN_DISPLAY_MS,
            max_display_ms: DEFAULT_MAX_DISPLAY_MS,
            min_gap_ms: DEFAULT_MIN_GAP_MS,
        }
    }
}

/// One finding in a subtitle file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LintIssue {
    /// Finding kind, e.g. `overlap` or `load-error`.
    #[serde(rename = "type")]
    pub kind: String,
    /// 1-based paragraph number; 0 for a file-level load error.
    #[serde(rename = "paragraphNumber")]
    pub paragraph_number: usize,
    /// Human-readable description (upstream text).
    pub message: String,
}

/// All findings for one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LintReport {
    /// The path as the pattern expansion produced it.
    pub path: String,
    /// Findings in paragraph order.
    pub issues: Vec<LintIssue>,
}

impl LintReport {
    /// True when the file has no findings.
    pub fn is_clean(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Lint one file through the CLI loader.
pub fn lint_file(path: &Path, thresholds: &LintThresholds) -> Result<LintReport, CliError> {
    let loaded = crate::load(path)?;
    Ok(lint_subtitle(
        &path.to_string_lossy(),
        &loaded.subtitle,
        thresholds,
    ))
}

/// Lint an already-loaded subtitle.
pub fn lint_subtitle(path: &str, subtitle: &Subtitle, thresholds: &LintThresholds) -> LintReport {
    let mut issues = Vec::new();
    let paragraphs = &subtitle.paragraphs;
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let number = index + 1;
        check_text(paragraph.text.as_str(), number, thresholds, &mut issues);
        check_timing(
            paragraph,
            paragraphs.get(index + 1),
            number,
            thresholds,
            &mut issues,
        );
    }
    LintReport {
        path: path.to_string(),
        issues,
    }
}

fn check_text(text: &str, number: usize, thresholds: &LintThresholds, issues: &mut Vec<LintIssue>) {
    if text.trim().is_empty() {
        push(
            issues,
            "empty",
            number,
            "Paragraph has no text.".to_string(),
        );
        return;
    }

    let lines = split_lines(text);
    if lines.len() > thresholds.max_lines {
        push(
            issues,
            "too-many-lines",
            number,
            format!("{} lines (max {}).", lines.len(), thresholds.max_lines),
        );
    }
    for (line_index, line) in lines.iter().enumerate() {
        // Stripping tags can only shorten a line, so skip the allocation when
        // the raw line already fits, matching upstream SubtitleLinter.
        if utf16_len(line) <= thresholds.max_line_length {
            continue;
        }
        let stripped = remove_html_tags(line, true);
        let length = utf16_len(&stripped);
        if length > thresholds.max_line_length {
            push(
                issues,
                "line-too-long",
                number,
                format!(
                    "Line {} is {} chars (max {}).",
                    line_index + 1,
                    length,
                    thresholds.max_line_length
                ),
            );
        }
    }

    let tags = count_tags(text);
    check_tag_balance(
        tags.open_italic,
        tags.close_italic,
        number,
        "<i>",
        "</i>",
        "italic",
        issues,
    );
    check_tag_balance(
        tags.open_bold,
        tags.close_bold,
        number,
        "<b>",
        "</b>",
        "bold",
        issues,
    );
}

#[allow(clippy::too_many_arguments)]
fn check_tag_balance(
    opens: usize,
    closes: usize,
    number: usize,
    open: &str,
    close: &str,
    label: &str,
    issues: &mut Vec<LintIssue>,
) {
    if opens != closes {
        push(
            issues,
            &format!("mismatched-{label}"),
            number,
            format!("{opens} '{open}' vs {closes} '{close}' tags."),
        );
    }
}

fn check_timing(
    paragraph: &subtitle_formats::Paragraph,
    next: Option<&subtitle_formats::Paragraph>,
    number: usize,
    thresholds: &LintThresholds,
    issues: &mut Vec<LintIssue>,
) {
    let duration =
        paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
    if duration < 0.0 {
        push(
            issues,
            "negative-duration",
            number,
            format!(
                "End time precedes start time ({} ms).",
                format_whole(duration)
            ),
        );
    } else if duration == 0.0 {
        push(
            issues,
            "zero-duration",
            number,
            "Start and end time are equal.".to_string(),
        );
    } else {
        if duration < thresholds.min_display_ms as f64 {
            push(
                issues,
                "display-time-too-short",
                number,
                format!(
                    "Duration {} ms (min {} ms).",
                    format_whole(duration),
                    thresholds.min_display_ms
                ),
            );
        }
        if duration > thresholds.max_display_ms as f64 {
            push(
                issues,
                "display-time-too-long",
                number,
                format!(
                    "Duration {} ms (max {} ms).",
                    format_whole(duration),
                    thresholds.max_display_ms
                ),
            );
        }
    }

    let Some(next) = next else {
        return;
    };
    let gap = next.start_time.total_milliseconds() - paragraph.end_time.total_milliseconds();
    if gap < 0.0 {
        push(
            issues,
            "overlap",
            number,
            format!("Overlaps next paragraph by {} ms.", format_whole(-gap)),
        );
    } else if gap < thresholds.min_gap_ms as f64 {
        push(
            issues,
            "gap-too-short",
            number,
            format!(
                "Gap to next is {} ms (min {} ms).",
                format_whole(gap),
                thresholds.min_gap_ms
            ),
        );
    }
}

fn push(issues: &mut Vec<LintIssue>, kind: &str, paragraph_number: usize, message: String) {
    issues.push(LintIssue {
        kind: kind.to_string(),
        paragraph_number,
        message,
    });
}

/// UTF-16 code-unit length, matching C# `string.Length`.
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Format a millisecond value with C#'s `{value:0}` rounding (half away from
/// zero).
fn format_whole(value: f64) -> String {
    if value.is_finite() {
        format!("{}", value.round() as i64)
    } else {
        format!("{value}")
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct TagCounts {
    open_italic: usize,
    close_italic: usize,
    open_bold: usize,
    close_bold: usize,
}

/// Count `<i>`, `</i>`, `<b>` and `</b>` like `SubtitleLinter.CountTags`.
///
/// The upstream scan inspects UTF-16 positions, but every tag it matches is
/// pure ASCII, so the same positions in UTF-8 bytes carry the same answer.
fn count_tags(text: &str) -> TagCounts {
    let bytes = text.as_bytes();
    let mut counts = TagCounts::default();
    let mut offset = 0;
    while let Some(relative) = bytes[offset..].iter().position(|&byte| byte == b'<') {
        let remaining = &bytes[offset + relative..];
        if remaining.len() >= 3 && remaining[2] == b'>' {
            if matches!(remaining[1], b'i' | b'I') {
                counts.open_italic += 1;
            } else if matches!(remaining[1], b'b' | b'B') {
                counts.open_bold += 1;
            }
        } else if remaining.len() >= 4 && remaining[1] == b'/' && remaining[3] == b'>' {
            if matches!(remaining[2], b'i' | b'I') {
                counts.close_italic += 1;
            } else if matches!(remaining[2], b'b' | b'B') {
                counts.close_bold += 1;
            }
        }
        offset += relative + 1;
    }
    counts
}

/// Expand file or glob patterns like `seconv`'s `ExpandPatterns`.
///
/// A bare existing file is used as written. Anything else is split into a
/// directory (the current directory when absent) and a file pattern; matching
/// file names in that directory are returned as directory-relative (or
/// absolute, for a bare pattern) paths. Duplicates are dropped
/// case-insensitively, matching C# `StringComparer.OrdinalIgnoreCase`.
pub fn expand_patterns(patterns: &[String]) -> Vec<String> {
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let current_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    for pattern in patterns {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = Path::new(trimmed);
        if path.is_file() {
            if seen.insert(trimmed.to_lowercase()) {
                files.push(trimmed.to_string());
            }
            continue;
        }
        let directory = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => current_dir.clone(),
        };
        if !directory.is_dir() {
            continue;
        }
        let file_pattern = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if file_pattern.is_empty() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        let mut matches: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if !entry_path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if match_file_pattern(&name, &file_pattern) {
                matches.push(entry_path.to_string_lossy().into_owned());
            }
        }
        matches.sort();
        for matched in matches {
            if seen.insert(matched.to_lowercase()) {
                files.push(matched);
            }
        }
    }
    files
}

/// Match a file name against a `*`/`?` wildcard pattern.
///
/// `*` matches any run of characters (including none) and `?` matches one
/// character. Matching is case-sensitive except on Windows, where
/// `Directory.GetFiles` ignores case.
pub fn match_file_pattern(name: &str, pattern: &str) -> bool {
    #[cfg(windows)]
    {
        return match_chars(
            &name.to_lowercase().chars().collect::<Vec<_>>(),
            &pattern.to_lowercase().chars().collect::<Vec<_>>(),
        );
    }
    #[cfg(not(windows))]
    {
        match_chars(
            &name.chars().collect::<Vec<_>>(),
            &pattern.chars().collect::<Vec<_>>(),
        )
    }
}

fn match_chars(name: &[char], pattern: &[char]) -> bool {
    let mut name_index = 0;
    let mut pattern_index = 0;
    let mut star: Option<usize> = None;
    let mut star_name = 0;
    while name_index < name.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == '?' || pattern[pattern_index] == name[name_index])
        {
            name_index += 1;
            pattern_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
            star = Some(pattern_index);
            star_name = name_index;
            pattern_index += 1;
        } else if let Some(star_index) = star {
            pattern_index = star_index + 1;
            star_name += 1;
            name_index = star_name;
        } else {
            return false;
        }
    }
    while pattern_index < pattern.len() && pattern[pattern_index] == '*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

#[derive(Debug, Serialize)]
struct LintPayload<'a> {
    #[serde(rename = "totalFiles")]
    total_files: usize,
    #[serde(rename = "cleanFiles")]
    clean_files: usize,
    #[serde(rename = "totalIssues")]
    total_issues: usize,
    files: Vec<LintFileJson<'a>>,
}

#[derive(Debug, Serialize)]
struct LintFileJson<'a> {
    path: &'a str,
    #[serde(rename = "issueCount")]
    issue_count: usize,
    issues: &'a [LintIssue],
}

/// Render the lint reports as the C# tool's camelCase, indented JSON.
pub fn render_lint_json(reports: &[LintReport]) -> Result<String, CliError> {
    let total_issues: usize = reports.iter().map(|report| report.issues.len()).sum();
    let payload = LintPayload {
        total_files: reports.len(),
        clean_files: reports.iter().filter(|report| report.is_clean()).count(),
        total_issues,
        files: reports
            .iter()
            .map(|report| LintFileJson {
                path: &report.path,
                issue_count: report.issues.len(),
                issues: &report.issues,
            })
            .collect(),
    };
    serde_json::to_string_pretty(&payload).map_err(|error| CliError::Json(error.to_string()))
}

/// Render the lint reports as plain text.
pub fn render_lint_text(reports: &[LintReport]) -> String {
    let mut output = String::new();
    for report in reports {
        if report.is_clean() {
            output.push_str(&format!("✓ {} (clean)\n", report.path));
            continue;
        }
        output.push_str(&format!(
            "⚠ {} ({} issues)\n",
            report.path,
            report.issues.len()
        ));
        output.push_str("  #   Type                     Message\n");
        for issue in &report.issues {
            output.push_str(&format!(
                "  {:<3} {:<24} {}\n",
                issue.paragraph_number, issue.kind, issue.message
            ));
        }
    }
    let total_issues: usize = reports.iter().map(|report| report.issues.len()).sum();
    output.push('\n');
    if total_issues == 0 {
        output.push_str(&format!("All {} file(s) clean.\n", reports.len()));
    } else {
        output.push_str(&format!(
            "{total_issues} issue(s) across {} file(s).\n",
            reports.len()
        ));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use subtitle_formats::{Paragraph, TimeCode};

    fn paragraph(start_ms: f64, end_ms: f64, text: &str) -> Paragraph {
        Paragraph::new(0, text, TimeCode::new(start_ms), TimeCode::new(end_ms))
    }

    fn subtitle(paragraphs: Vec<Paragraph>) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs = paragraphs;
        subtitle
    }

    fn kinds(report: &LintReport) -> Vec<&str> {
        report
            .issues
            .iter()
            .map(|issue| issue.kind.as_str())
            .collect()
    }

    #[test]
    fn clean_subtitle_has_no_issues() {
        let report = lint_subtitle(
            "clean.srt",
            &subtitle(vec![paragraph(500.0, 2500.0, "Hello world")]),
            &LintThresholds::default(),
        );
        assert!(report.is_clean(), "{:?}", report.issues);
    }

    #[test]
    fn reports_empty_text_and_too_many_lines() {
        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![
                paragraph(0.0, 2000.0, "   "),
                paragraph(3000.0, 5000.0, "one\ntwo\nthree"),
            ]),
            &LintThresholds::default(),
        );
        assert_eq!(kinds(&report), vec!["empty", "too-many-lines"]);
        assert_eq!(report.issues[0].message, "Paragraph has no text.");
        assert_eq!(report.issues[1].message, "3 lines (max 2).");
    }

    #[test]
    fn line_too_long_strips_html_before_measuring() {
        let fifty = "a".repeat(44);
        let tagged = format!("<i>{}</i>", "b".repeat(43));
        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![paragraph(0.0, 2000.0, &fifty)]),
            &LintThresholds::default(),
        );
        assert_eq!(kinds(&report), vec!["line-too-long"]);
        assert_eq!(report.issues[0].message, "Line 1 is 44 chars (max 43).");

        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![paragraph(0.0, 2000.0, &tagged)]),
            &LintThresholds::default(),
        );
        assert!(report.is_clean(), "{:?}", report.issues);
    }

    #[test]
    fn counts_utf16_units_like_csharp() {
        let emoji_line = "😀".repeat(22);
        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![paragraph(0.0, 2000.0, &emoji_line)]),
            &LintThresholds::default(),
        );
        assert_eq!(kinds(&report), vec!["line-too-long"]);
        assert_eq!(report.issues[0].message, "Line 1 is 44 chars (max 43).");
    }

    #[test]
    fn reports_mismatched_italic_then_bold() {
        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![paragraph(0.0, 2000.0, "<i>Hello</b>")]),
            &LintThresholds::default(),
        );
        assert_eq!(kinds(&report), vec!["mismatched-italic", "mismatched-bold"]);
        assert_eq!(report.issues[0].message, "1 '<i>' vs 0 '</i>' tags.");
        assert_eq!(report.issues[1].message, "0 '<b>' vs 1 '</b>' tags.");
    }

    #[test]
    fn tag_count_is_case_insensitive_like_upstream() {
        let tags = count_tags("<I>a</i><B>b</b>");
        assert_eq!(
            tags,
            TagCounts {
                open_italic: 1,
                close_italic: 1,
                open_bold: 1,
                close_bold: 1,
            }
        );
    }

    #[test]
    fn reports_duration_problems_in_upstream_order() {
        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![
                paragraph(2000.0, 1000.0, "backwards"),
                paragraph(3000.0, 3000.0, "zero"),
                paragraph(5000.0, 5500.0, "short"),
                paragraph(8000.0, 17000.0, "long"),
            ]),
            &LintThresholds::default(),
        );
        assert_eq!(
            kinds(&report),
            vec![
                "negative-duration",
                "zero-duration",
                "display-time-too-short",
                "display-time-too-long",
            ]
        );
        assert_eq!(
            report.issues[0].message,
            "End time precedes start time (-1000 ms)."
        );
        assert_eq!(report.issues[1].message, "Start and end time are equal.");
        assert_eq!(report.issues[2].message, "Duration 500 ms (min 1000 ms).");
        assert_eq!(report.issues[3].message, "Duration 9000 ms (max 8000 ms).");
    }

    #[test]
    fn reports_overlap_and_short_gap() {
        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![
                paragraph(0.0, 2000.0, "first"),
                paragraph(1500.0, 4000.0, "second"),
                paragraph(4010.0, 7000.0, "third"),
            ]),
            &LintThresholds::default(),
        );
        assert_eq!(kinds(&report), vec!["overlap", "gap-too-short"]);
        assert_eq!(
            report.issues[0].message,
            "Overlaps next paragraph by 500 ms."
        );
        assert_eq!(
            report.issues[1].message,
            "Gap to next is 10 ms (min 24 ms)."
        );
    }

    #[test]
    fn threshold_overrides_change_findings() {
        let thresholds = LintThresholds {
            max_line_length: 5,
            max_lines: 1,
            min_display_ms: 200,
            max_display_ms: 300,
            min_gap_ms: 100,
        };
        let report = lint_subtitle(
            "x.srt",
            &subtitle(vec![
                paragraph(0.0, 250.0, "ab\ncd"),
                paragraph(400.0, 800.0, "hello world"),
            ]),
            &thresholds,
        );
        assert_eq!(
            kinds(&report),
            vec!["too-many-lines", "line-too-long", "display-time-too-long"]
        );
    }

    #[test]
    fn format_whole_rounds_half_away_from_zero() {
        assert_eq!(format_whole(2.5), "3");
        assert_eq!(format_whole(-2.5), "-3");
        assert_eq!(format_whole(1499.6), "1500");
    }

    #[test]
    fn wildcard_matching() {
        assert!(match_file_pattern("movie.srt", "*.srt"));
        assert!(match_file_pattern("a.srt", "?.srt"));
        assert!(match_file_pattern("movie.srt", "movie.srt"));
        assert!(!match_file_pattern("movie.srt", "*.vtt"));
        assert!(!match_file_pattern("long.srt", "?.srt"));
        assert!(match_file_pattern("abc", "*"));
        assert!(match_file_pattern("abc", "a*c"));
        assert!(!match_file_pattern("ab", "*c"));
        assert!(match_file_pattern("axxb", "a*b"));
        assert!(match_file_pattern("ab", "a*b"));
    }

    #[test]
    fn expand_patterns_handles_bare_files_and_globs() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let first = directory.path().join("a.srt");
        let second = directory.path().join("b.srt");
        let other = directory.path().join("c.vtt");
        std::fs::write(&first, "x").expect("first writes");
        std::fs::write(&second, "x").expect("second writes");
        std::fs::write(&other, "x").expect("other writes");

        let bare = first.to_string_lossy().into_owned();
        let glob = format!("{}/*.srt", directory.path().display());
        let files = expand_patterns(&[bare.clone(), "  ".to_string(), glob, bare.clone()]);
        assert_eq!(files.len(), 2);
        assert!(files.contains(&bare));
        assert!(files.iter().any(|file| file.ends_with("a.srt")));
        assert!(files.iter().any(|file| file.ends_with("b.srt")));
        assert!(expand_patterns(&[format!("{}/*.nope", directory.path().display())]).is_empty());
    }

    #[test]
    fn json_payload_matches_upstream_shape() {
        let report = LintReport {
            path: "x.srt".to_string(),
            issues: vec![LintIssue {
                kind: "empty".to_string(),
                paragraph_number: 1,
                message: "Paragraph has no text.".to_string(),
            }],
        };
        let json = render_lint_json(&[report]).expect("json serializes");
        let value: serde_json::Value = serde_json::from_str(&json).expect("json parses");
        assert_eq!(value["totalFiles"], 1);
        assert_eq!(value["cleanFiles"], 0);
        assert_eq!(value["totalIssues"], 1);
        assert_eq!(value["files"][0]["path"], "x.srt");
        assert_eq!(value["files"][0]["issueCount"], 1);
        assert_eq!(value["files"][0]["issues"][0]["type"], "empty");
        assert_eq!(value["files"][0]["issues"][0]["paragraphNumber"], 1);
        assert_eq!(
            value["files"][0]["issues"][0]["message"],
            "Paragraph has no text."
        );
    }
}
