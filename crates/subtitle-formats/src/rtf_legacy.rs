//! RTF legacy formats (`.rtf`) — ports of C# `Rtf1` and `Rtf2`.
//!
//! ## Common detection and loading
//!
//! Both formats share the same RTF tokenizer/decoder built from
//! `RichTextToPlainText.ConvertToText` and `FromRtf`:
//! - `StartsWithRtfHeader` checks that lines begin with the RTF header
//!   (`[Header]`, `Frame Rate:`, etc.) or the `{\\rtf1}` control word.
//! - `JoinLinesTrimmed` joins lines while preserving the RTF structure.
//! - Time codes are in the format `\d+ \d\d:\d\d:\d\d:\d\d \d\d:\d\d:\d\d:\d\d`
//!   (Rtf1 also has a trailing `27` for reading speed).
//! - Missing end times are filled with `start + optimal_display_milliseconds`.
//! - Empty lines are removed and paragraphs renumbered.
//!
//! ## Rtf1 vs Rtf2
//!
//! - **Rtf1** includes reading-speed field `27` in the `\pard` line:
//!   `\pard 0001 00:00:30:10 00:00:33:11 27 \par`
//! - **Rtf2** omits the reading-speed field:
//!   `\pard 0001 00:00:30:10 00:00:33:11 \par`

use crate::text::{optimal_display_milliseconds, split_lines, strip_html_tags};
use crate::{FormatError, SubtitleFormat};
use core::{Paragraph, Subtitle, TimeCode};

/// Check that the lines start with an RTF header block.
fn starts_with_rtf_header(lines: &[String]) -> bool {
    if lines.is_empty() {
        return false;
    }
    // C# `StartsWithRtfHeader`: checks for "[Header]", "Frame Rate:", etc.
    // or the `{\\rtf1}` control word after joining.
    let joined = lines.join("\n");
    joined.contains("[Header]") || joined.contains("Frame Rate:") || joined.contains("{\\rtf1")
}

fn extract_timecode_tokens(line: &str) -> Option<Vec<String>> {
    // Work on the raw line but remove \pard/\par tokens to isolate fields.
    let mut s = line.trim().to_string();
    if !s.contains(':') {
        return None;
    }
    // remove common rtf markers
    s = s.replace("\\pard", " ");
    s = s.replace("\\par", " ");
    s = s.replace("\\qc", " ");
    s = s.replace("\\cf1", " ");
    s = s.replace("\\cf0", " ");
    s = s.replace("\\outl0", " ");
    s = s.replace("\\outl", " ");
    let tokens: Vec<String> = s
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| c == '{' || c == '}'))
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect();
    // Expect: index hh:mm:ss:ff hh:mm:ss:ff [27]
    if tokens.len() < 3 {
        return None;
    }
    // find two time tokens
    let time_positions: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.matches(':').count() == 3)
        .map(|(i, _)| i)
        .collect();
    if time_positions.len() < 2 {
        return None;
    }
    Some(tokens)
}

struct RtfTimeLine {
    start_hours: i32,
    start_minutes: i32,
    start_seconds: i32,
    start_frames: i32,
    end_hours: i32,
    end_minutes: i32,
    end_seconds: i32,
    end_frames: i32,
}

/// Parse an RTF time-code line like `1 00:00:30:10 00:00:33:11 27`
fn parse_rtf_time_line(line: &str) -> Option<RtfTimeLine> {
    let tokens = extract_timecode_tokens(line)?;
    let time_positions: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.matches(':').count() == 3)
        .map(|(i, _)| i)
        .collect();
    if time_positions.len() < 2 {
        return None;
    }
    let start_parts: Vec<&str> = tokens[time_positions[0]].split(':').collect();
    let end_parts: Vec<&str> = tokens[time_positions[1]].split(':').collect();
    if start_parts.len() != 4 || end_parts.len() != 4 {
        return None;
    }
    let start_hours = start_parts[0].parse::<i32>().ok()?;
    let start_minutes = start_parts[1].parse::<i32>().ok()?;
    let start_seconds = start_parts[2].parse::<i32>().ok()?;
    let start_frames = start_parts[3].parse::<i32>().ok()?;
    let end_hours = end_parts[0].parse::<i32>().ok()?;
    let end_minutes = end_parts[1].parse::<i32>().ok()?;
    let end_seconds = end_parts[2].parse::<i32>().ok()?;
    let end_frames = end_parts[3].parse::<i32>().ok()?;

    Some(RtfTimeLine {
        start_hours,
        start_minutes,
        start_seconds,
        start_frames,
        end_hours,
        end_minutes,
        end_seconds,
        end_frames,
    })
}

fn is_timecode_line(line: &str, expect_reading_speed_27: Option<bool>) -> bool {
    let Some(tokens) = extract_timecode_tokens(line) else {
        return false;
    };
    let time_positions: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.matches(':').count() == 3)
        .map(|(i, _)| i)
        .collect();
    if time_positions.len() < 2 {
        return false;
    }
    // must have an index-like token before first time
    if time_positions[0] == 0 {
        return false;
    }
    let last = tokens.last().map(|s| s.as_str()).unwrap_or("");
    let last_is_27 = last == "27";
    match expect_reading_speed_27 {
        Some(true) => last_is_27,
        Some(false) => !last_is_27 && tokens.len() == time_positions[1] + 1,
        None => true,
    }
}

fn extract_text_from_line(line: &str) -> Option<String> {
    let s = line.trim();
    if s.is_empty() {
        return None;
    }
    // Text lines in fixtures look like: \pard\qc\cf1\outl Hello world\par
    // or contain \outl
    if let Some(pos) = s.find("\\outl0") {
        // end marker line, no text
        let _ = pos;
        return None;
    }
    if let Some(pos) = s.find("\\outl ") {
        let after = &s[pos + "\\outl ".len()..];
        let cleaned = after.replace("\\par", "");
        let cleaned = cleaned.replace("\\pard", "");
        let cleaned = cleaned.trim().trim_end_matches('}').trim().to_string();
        if cleaned.is_empty() {
            return None;
        }
        return Some(cleaned);
    }
    // Fallback: keep only visible text-ish content
    let stripped = s
        .replace("\\pard", "")
        .replace("\\par", "")
        .replace("\\qc", "")
        .replace("\\cf1", "")
        .replace("\\cf0", "")
        .replace("\\outl0", "")
        .replace("\\outl", "")
        .replace(['{', '}'], "")
        .trim()
        .to_string();
    if stripped.is_empty() {
        return None;
    }
    // Avoid returning header/time-ish junk
    if stripped.contains("[Header]")
        || stripped.contains("Frame Rate:")
        || stripped.contains("TimeCode Format:")
    {
        return None;
    }
    // if it looks like a pure timecode line, skip
    if stripped.matches(':').count() >= 6 {
        return None;
    }
    Some(stripped)
}

/// Decode frames to milliseconds using the ttml helper at default frame rate.
fn frames_to_milliseconds(frames: i32) -> f64 {
    // Use the default frame rate of 23.976 (same as csv_family)
    crate::text::frames_to_milliseconds_max_999(frames as f64)
}

/// Encode a time code as `hh:mm:ss:ff` (SMPTE style).
fn time_code_to_smpte(tc: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = crate::csv_family::time_parts(tc);
    let frames = crate::csv_family::milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{:02}:{:02}:{:02}:{:02}", hours, minutes, seconds, frames)
}

fn parse_rtf_subtitles(
    lines: &[String],
    expect_reading_speed_27: Option<bool>,
) -> Result<Vec<Paragraph>, FormatError> {
    if !starts_with_rtf_header(lines) {
        return Err(FormatError::NotDetected);
    }

    let rtf = lines.join("\n");
    if !rtf.contains("{\\rtf") {
        return Err(FormatError::NotDetected);
    }

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut current: Option<Paragraph> = None;
    let split = split_lines(&rtf);

    for line in &split {
        let s = line.trim_end();
        if s.trim().is_empty() {
            continue;
        }

        if is_timecode_line(s, expect_reading_speed_27)
            && let Some(tc) = parse_rtf_time_line(s)
        {
            if let Some(p) = current.take() {
                paragraphs.push(p);
            }
            let start_millis = (tc.start_hours as f64 * 3600.0
                + tc.start_minutes as f64 * 60.0
                + tc.start_seconds as f64)
                * 1000.0
                + frames_to_milliseconds(tc.start_frames);
            let end_millis = (tc.end_hours as f64 * 3600.0
                + tc.end_minutes as f64 * 60.0
                + tc.end_seconds as f64)
                * 1000.0
                + frames_to_milliseconds(tc.end_frames);
            current = Some(Paragraph::new(
                0,
                String::new(),
                TimeCode::new(start_millis),
                TimeCode::new(end_millis),
            ));
            continue;
        }

        // Skip header/control lines
        let trimmed = s.trim();
        if trimmed.starts_with("{\\rtf")
            || trimmed.starts_with("[Header]")
            || trimmed.starts_with("[/Header]")
            || trimmed.starts_with("Max Characters Per Line:")
            || trimmed.starts_with("Frame Rate:")
            || trimmed.starts_with("TimeCode Format:")
            || trimmed == "\\par"
            || trimmed == "}"
        {
            continue;
        }

        // If this is a text line, append to current paragraph
        if let Some(paragraph) = current.as_mut()
            && let Some(text) = extract_text_from_line(s)
        {
            if paragraph.text.is_empty() {
                paragraph.text = text;
            } else {
                paragraph.text.push('\n');
                paragraph.text.push_str(&text);
            }
        }
    }

    if let Some(p) = current {
        paragraphs.push(p);
    }

    // Fill in missing end times
    if !paragraphs.is_empty() {
        let last_idx = paragraphs.len() - 1;
        let last_duration = paragraphs[last_idx].end_time.total_milliseconds()
            - paragraphs[last_idx].start_time.total_milliseconds();
        if last_duration < 0.01 {
            let start = paragraphs[last_idx].start_time.total_milliseconds();
            let text = paragraphs[last_idx].text.clone();
            paragraphs[last_idx].end_time =
                TimeCode::new(start + optimal_display_milliseconds(&text, 14.7));
        }
    }

    // Remove empty lines and renumber
    let mut subtitle = Subtitle::new(paragraphs);
    subtitle.remove_empty_lines();
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
    Ok(subtitle.paragraphs)
}

pub struct Rtf1;

impl SubtitleFormat for Rtf1 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "RTF 1"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !starts_with_rtf_header(lines) {
            return false;
        }
        lines.iter().any(|line| is_timecode_line(line, Some(true)))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = parse_rtf_subtitles(lines, Some(true))?;
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        sb.push_str(
            r#"{\rtf1\ansi\ansicpg1252\deff0\deflang1039{\fonttbl{\f0\fnil Arial;}}
{\colortbl ;\red0\green0\blue0;}
\viewkind4\uc1\pard\b\f0\fs24 [Header]\par
Max Characters Per Line: 36\par
Frame Rate: 23.976 fps\par
TimeCode Format: 23.976 frames/sec\par
[/Header]\par
\par
\par"#,
        );

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text);
            let start_smpte = time_code_to_smpte(&paragraph.start_time);
            let end_smpte = time_code_to_smpte(&paragraph.end_time);
            // Rtf1 includes reading-speed field 27
            sb.push_str(&format!(
                "\\pard {count:0000} {start} {end} 27 \\par\n\\pard\\qc\\cf1\\outl {text}\\par\n\\cf0\\outl0\\par\n",
                count = index + 1,
                start = start_smpte,
                end = end_smpte,
                text = text
                    .replace('\\', "\\\\")
                    .replace('{', "\\{")
                    .replace('}', "\\}")
            ));
        }
        sb.push('}');
        Ok(sb)
    }
}

pub struct Rtf2;

impl SubtitleFormat for Rtf2 {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "RTF 2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        if !starts_with_rtf_header(lines) {
            return false;
        }
        // Rtf2 has time-code lines without the trailing 27 reading speed
        lines.iter().any(|line| is_timecode_line(line, Some(false)))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = parse_rtf_subtitles(lines, Some(false))?;
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        sb.push_str(
            r#"{\rtf1\ansi\ansicpg1252\deff0\deflang1039{\fonttbl{\f0\fnil Arial;}}
{\colortbl ;\red0\green0\blue0;}
\viewkind4\uc1\pard\b\f0\fs24 [Header]\par
Max Characters Per Line: 36\par
Frame Rate: 23.976 fps\par
TimeCode Format: 23.976 frames/sec\par
[/Header]\par
\par
\par"#,
        );

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = strip_html_tags(&paragraph.text);
            let start_smpte = time_code_to_smpte(&paragraph.start_time);
            let end_smpte = time_code_to_smpte(&paragraph.end_time);
            // Rtf2 omits the reading-speed field 27
            sb.push_str(&format!(
                "\\pard {index:0000} {start} {end} \\par\n\\pard\\qc\\cf1\\outl {text}\\par\n\\cf0\\outl0\\par\n",
                index = index + 1,
                start = start_smpte,
                end = end_smpte,
                text = text
                    .replace('\\', "\\\\")
                    .replace('{', "\\{")
                    .replace('}', "\\}")
            ));
        }
        sb.push('}');
        Ok(sb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RTF fixture with header and two subtitles
    const FIXTURE_RTF: &str = r#"{\rtf1\ansi\ansicpg1252\deff0\deflang1039{\fonttbl{\f0\fnil Arial;}}
{\colortbl ;\red0\green0\blue0;}
\viewkind4\uc1\pard\b\f0\fs24 [Header]\par
Max Characters Per Line: 36\par
Frame Rate: 23.976 fps\par
TimeCode Format: 23.976 frames/sec\par
[/Header]\par
\par
\pard 1 00:00:30:10 00:00:33:11 27 \par
\pard\qc\cf1\outl Hello world\par
\cf0\outl0\par
\pard 2 00:00:35:00 00:00:38:00 27 \par
\pard\qc\cf1\outl Second subtitle text here\par
\cf0\outl0\par
}"#;

    const FIXTURE_RTF2: &str = r#"{\rtf1\ansi\ansicpg1252\deff0\deflang1039{\fonttbl{\f0\fnil Arial;}}
{\colortbl ;\red0\green0\blue0;}
\viewkind4\uc1\pard\b\f0\fs24 [Header]\par
Max Characters Per Line: 36\par
Frame Rate: 23.976 fps\par
TimeCode Format: 23.976 frames/sec\par
[/Header]\par
\par
\pard 1 00:00:30:10 00:00:33:11 \par
\pard\qc\cf1\outl Hello world\par
\cf0\outl0\par
\pard 2 00:00:35:00 00:00:38:00 \par
\pard\qc\cf1\outl Second subtitle text here\par
\cf0\outl0\par
}"#;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn rtf1_detection_positive() {
        let format = Rtf1;
        let lines = lines(FIXTURE_RTF);
        assert!(format.is_mine(&lines, "file.rtf"));
    }

    #[test]
    fn rtf1_detection_negative_no_header() {
        let format = Rtf1;
        let lines = lines(r#"\pard 1 00:00:30:10 00:00:33:11 27 \par"#);
        assert!(!format.is_mine(&lines, "file.rtf"));
    }

    #[test]
    fn rtf1_load_fixture() {
        let mut subtitle = crate::Subtitle::empty();
        let format = Rtf1;
        format
            .load_subtitle(&mut subtitle, &lines(FIXTURE_RTF), "file.rtf")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(subtitle.paragraphs[1].text, "Second subtitle text here");
    }

    #[test]
    fn rtf1_write_round_trip() {
        let mut subtitle = crate::Subtitle::empty();
        subtitle.paragraphs.push(crate::Paragraph::new(
            1,
            "Hello world".to_string(),
            crate::TimeCode::new(1000.0),
            crate::TimeCode::new(4000.0),
        ));
        subtitle.paragraphs.push(crate::Paragraph::new(
            2,
            "Second subtitle text here".to_string(),
            crate::TimeCode::new(5000.0),
            crate::TimeCode::new(8000.0),
        ));

        let format = Rtf1;
        let written = format.to_text(&subtitle, "Test".to_string()).unwrap();
        assert!(written.contains("\\pard"));
        assert!(written.contains("27 \\par")); // Rtf1 has reading speed 27
        assert!(written.contains("\\cf1\\outl"));
    }

    #[test]
    fn rtf2_detection_positive() {
        let format = Rtf2;
        let lines = lines(FIXTURE_RTF2);
        assert!(format.is_mine(&lines, "file.rtf"));
    }

    #[test]
    fn rtf2_detection_negative_has_27() {
        let format = Rtf2;
        // A file with reading speed 27 should not be claimed as Rtf2
        let lines = lines(FIXTURE_RTF);
        assert!(!format.is_mine(&lines, "file.rtf"));
    }

    #[test]
    fn rtf2_load_fixture() {
        let mut subtitle = crate::Subtitle::empty();
        let format = Rtf2;
        format
            .load_subtitle(&mut subtitle, &lines(FIXTURE_RTF2), "file.rtf")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert_eq!(subtitle.paragraphs[1].text, "Second subtitle text here");
    }

    #[test]
    fn rtf2_write_round_trip() {
        let mut subtitle = crate::Subtitle::empty();
        subtitle.paragraphs.push(crate::Paragraph::new(
            1,
            "Hello world".to_string(),
            crate::TimeCode::new(1000.0),
            crate::TimeCode::new(4000.0),
        ));
        subtitle.paragraphs.push(crate::Paragraph::new(
            2,
            "Second subtitle text here".to_string(),
            crate::TimeCode::new(5000.0),
            crate::TimeCode::new(8000.0),
        ));

        let format = Rtf2;
        let written = format.to_text(&subtitle, "Test".to_string()).unwrap();
        assert!(written.contains("\\pard"));
        // Rtf2 should NOT have "27 \\par" (no reading speed field)
        assert!(!written.contains("27 \\par"));
        assert!(written.contains("\\cf1\\outl"));
    }

    #[test]
    fn rtf2_missing_end_time_fills_with_optimal_display() {
        let mut subtitle = crate::Subtitle::empty();
        // First paragraph has end time, second doesn't
        subtitle.paragraphs.push(crate::Paragraph::new(
            1,
            "Only start time".to_string(),
            crate::TimeCode::new(1000.0),
            crate::TimeCode::new(2000.0),
        ));
        // Second paragraph has a start but no real end (end == start)
        subtitle.paragraphs.push(crate::Paragraph::new(
            2,
            "Missing end time".to_string(),
            crate::TimeCode::new(3000.0),
            crate::TimeCode::new(3000.0),
        ));

        // Serialize and reload through Rtf2 logic path by simulating load behavior
        // We directly test the helper behavior by constructing a subtitle and using load on a crafted RTF.
        let format = Rtf2;
        // Build an RTF2-like input with a missing end time (same as start)
        let rtf = r#"{\rtf1\ansi
[Header]
Frame Rate: 23.976 fps
[/Header]
\pard 1 00:00:01:00 00:00:02:00 \par
\pard\qc\cf1\outl Only start time\par
\cf0\outl0\par
\pard 2 00:00:03:00 00:00:03:00 \par
\pard\qc\cf1\outl Missing end time\par
\cf0\outl0\par
}"#;
        let mut loaded = crate::Subtitle::empty();
        format
            .load_subtitle(&mut loaded, &lines(rtf), "file.rtf")
            .unwrap();
        assert_eq!(loaded.paragraphs.len(), 2);
        // Second paragraph should have end time > start time
        assert!(
            loaded.paragraphs[1].end_time.total_milliseconds()
                > loaded.paragraphs[1].start_time.total_milliseconds()
        );
    }

    #[test]
    fn hostile_input_never_panics() {
        let rtf1 = Rtf1;
        let rtf2 = Rtf2;
        // Malformed inputs
        let inputs: &[&str] = &[
            "",
            r#"{\rtf1\ansi invalid"#,
            r#"\pard 1 00:00:30:10 00:00:33:11 27 \par"#,
            r#"\pard 1 00:00:30:10 00:00:33:11 \par"#,
        ];
        for input in inputs {
            let l = lines(input);
            let _ = rtf1.load_subtitle(&mut crate::Subtitle::empty(), &l, "hostile.rtf");
            let _ = rtf2.load_subtitle(&mut crate::Subtitle::empty(), &l, "hostile.rtf");
        }
        // Writers should also not panic
        let _ = rtf1.to_text(&crate::Subtitle::empty(), "title".to_string());
        let _ = rtf2.to_text(&crate::Subtitle::empty(), "title".to_string());
    }
}
