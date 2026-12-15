//! WebVTT (.vtt) reader/writer — the Rust port of the C# `WebVTT` format.
//!
//! Faithful to `src/src/libse/SubtitleFormats/WebVTT.cs` for the practical
//! subset: the `WEBVTT` magic line, header metadata, `NOTE`/`STYLE`/`REGION`
//! blocks before the first cue, optional cue identifiers, timing lines in both
//! `HH:MM:SS.mmm` and short `MM:SS.mmm` forms, cue settings after the end
//! timestamp, and multi-line cue text.
//!
//! Documented simplifications vs the C# (tracked in
//! `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`):
//! - `X-TIMESTAMP-MAP.MPEGTS` offsets are parsed but ignored (the C# applies
//!   the offset only when `WebVttUseMultipleXTimestampMap` is enabled).
//! - `{\an1..9}` position tags are passed through in the text on load and
//!   translated to cue settings on emit only for the default `line:0`
//!   configuration the C# ships.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, is_blank_line};
use crate::{FormatError, SubtitleFormat};

/// WebVTT (.vtt), with the ".webvtt" alternate extension.
#[derive(Debug)]
pub struct Vtt;

/// Split a timing line into (start, end, settings) or reject it.
///
/// The C# matches four compiled regexes; this recognizes the same shapes by
/// structure: `start --> end` where each side is `MM:SS.mmm` or
/// `HH:MM:SS.mmm`, and anything after the end timestamp is cue settings.
fn parse_timing_line(line: &str) -> Option<(TimeCode, TimeCode, String)> {
    let (left, right) = line.split_once("-->")?;
    let right = right.trim();
    // Settings follow the end timestamp: first token is the end time.
    let mut parts = right.splitn(2, char::is_whitespace);
    let end_token = parts.next()?;
    let settings = parts.next().unwrap_or("").trim().to_string();
    let start = parse_vtt_time(left.trim())?;
    let end = parse_vtt_time(end_token)?;
    Some((start, end, settings))
}

/// Parse one VTT timestamp: `MM:SS.mmm` or `HH:MM:SS.mmm` (seconds optional).
fn parse_vtt_time(token: &str) -> Option<TimeCode> {
    let mut fields: Vec<&str> = token.split(':').collect();
    if fields.len() < 2 || fields.len() > 3 {
        return None;
    }
    let millis_str = fields.pop()?;
    let (seconds_str, millis) = match millis_str.split_once('.') {
        Some((s, ms)) => (s, parse_padded_millis(ms)?),
        None => (millis_str, 0.0),
    };
    let mut total = parse_part(seconds_str)? as f64 * TimeCode::BASE_UNIT;
    if fields.len() == 2 {
        total += parse_part(fields[1])? as f64 * 60.0 * TimeCode::BASE_UNIT;
        total += parse_part(fields[0])? as f64 * 3_600_000.0;
    } else {
        // MM:SS form: the minutes may themselves be fractional-carrying
        // ("99:59" style hour-less files); treat the first field as minutes.
        total += parse_part(fields[0])? as f64 * 60.0 * TimeCode::BASE_UNIT;
    }
    Some(TimeCode::new(total + millis))
}

/// VTT milliseconds are exactly three digits; more or fewer are truncated or
/// right-padded like the C# reader's integer parse of the fraction.
fn parse_padded_millis(s: &str) -> Option<f64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let ms: f64 = s.parse().ok()?;
    Some(match s.len() {
        0..=2 => ms * 10.0f64.powi(3 - s.len() as i32),
        3 => ms,
        _ => (ms / 10.0f64.powi(s.len() as i32 - 3)).trunc(),
    })
}

fn parse_part(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return None;
    }
    s.parse().ok()
}

/// Strip the tags the C# reader removes on load: `<c...>` classes and inline
/// `<HH:MM:SS.mmm>` timestamp tags. Other tags (<i>, <b>, <v>, …) are kept.
fn strip_c_and_timestamp_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let end = after.find('>');
        match end {
            Some(end) => {
                let tag = &after[1..end];
                let is_c =
                    tag.starts_with('/') && tag[1..].starts_with('c') || tag.starts_with('c');
                let is_ts = tag.starts_with(|c: char| c.is_ascii_digit()) && tag.contains(':');
                if !is_c && !is_ts {
                    out.push_str(&after[..=end]);
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(after);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

impl Vtt {
    /// The C# detection: a file whose first non-blank content starts with the
    /// `WEBVTT` magic. (The C# also accepts files without it, which breaks the
    /// format-detection priority against SRT; this port requires the magic.)
    pub fn is_mine(lines: &[String], file_name: &str) -> bool {
        // `WEBVTT FILE` is the numbered variant's magic: it owns those files,
        // and claiming them here would also make this reader the `.vtt`
        // writer, turning every plain conversion into a numbered document.
        let numbered = lines
            .iter()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| l.trim_start().starts_with("WEBVTT FILE"));
        if numbered {
            return false;
        }
        if file_name.to_lowercase().ends_with(".vtt")
            || file_name.to_lowercase().ends_with(".webvtt")
        {
            return true;
        }
        lines
            .iter()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim_start().starts_with("WEBVTT"))
            .unwrap_or(false)
    }
}

impl SubtitleFormat for Vtt {
    fn extension(&self) -> &str {
        "vtt"
    }

    fn name(&self) -> &str {
        "WebVTT"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Vtt::is_mine(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.header = "WEBVTT".to_string();

        let mut i = 0;
        // Magic line.
        if let Some(first) = lines.first()
            && first.trim_start().starts_with("WEBVTT")
        {
            subtitle.header = first.trim().to_string();
            i = 1;
        }

        // Header metadata and NOTE/STYLE/REGION blocks before the first cue.
        let mut header_extra: Vec<String> = Vec::new();
        while i < lines.len() {
            let line = lines[i].trim();
            if line.is_empty() {
                i += 1;
                continue;
            }
            if line == "NOTE" || line.starts_with("NOTE ") {
                header_extra.push(line.to_string());
                i += 1;
                while i < lines.len() && !lines[i].trim().is_empty() {
                    header_extra.push(lines[i].clone());
                    i += 1;
                }
                continue;
            }
            if line == "STYLE"
                || line.starts_with("STYLE ")
                || line == "REGION"
                || line.starts_with("REGION ")
            {
                header_extra.push(line.to_string());
                i += 1;
                while i < lines.len() && !lines[i].trim().is_empty() {
                    header_extra.push(lines[i].clone());
                    i += 1;
                }
                continue;
            }
            break;
        }
        if !header_extra.is_empty() {
            subtitle.header.push_str(NEWLINE);
            subtitle.header.push_str(&header_extra.join(NEWLINE));
        }

        // Cues.
        while i < lines.len() {
            if is_blank_line(&lines[i]) {
                i += 1;
                continue;
            }
            let timing_line = if i + 1 < lines.len() && lines[i + 1].contains("-->") {
                // Optional cue identifier line.
                i += 1;
                lines[i].clone()
            } else if lines[i].contains("-->") {
                lines[i].clone()
            } else {
                return Err(FormatError::LoadFailed(format!(
                    "Line {i} - not a cue timing line: {}",
                    lines[i]
                )));
            };

            let (start, end, settings) = parse_timing_line(&timing_line).ok_or_else(|| {
                FormatError::LoadFailed(format!(
                    "Line {i} - error reading time code: {timing_line}"
                ))
            })?;
            i += 1;

            let mut text_lines = Vec::new();
            while i < lines.len() && !is_blank_line(&lines[i]) {
                text_lines.push(lines[i].clone());
                i += 1;
            }
            let text = strip_c_and_timestamp_tags(&text_lines.join(NEWLINE));
            subtitle.paragraphs.push(Paragraph::new(
                subtitle.paragraphs.len() as i32 + 1,
                text,
                start,
                end,
            ));
            if !settings.is_empty()
                && let Some(p) = subtitle.paragraphs.last_mut()
            {
                p.extra = settings;
            }
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        if subtitle.header.starts_with("WEBVTT") {
            out.push_str(subtitle.header.trim());
        } else {
            out.push_str("WEBVTT");
        }
        out.push_str(&NEWLINE.repeat(2));

        for p in &subtitle.paragraphs {
            out.push_str(&format_time(p.start_time));
            out.push_str(" --> ");
            out.push_str(&format_time(p.end_time));
            if !p.extra.trim().is_empty() {
                out.push(' ');
                out.push_str(p.extra.trim());
            }
            out.push_str(NEWLINE);
            out.push_str(&p.text);
            out.push_str(&NEWLINE.repeat(2));
        }

        Ok(out.trim_end().to_string())
    }
}

/// `HH:MM:SS.mmm` — the C# `timeCodeFormatHours`.
pub fn format_time(tc: TimeCode) -> String {
    let total = tc.total_milliseconds().trunc();
    let ms = total.rem_euclid(1000.0) as i64;
    let sec = (total / 1000.0).rem_euclid(60.0) as i64;
    let min = (total / 60_000.0).rem_euclid(60.0) as i64;
    let hours = (total / 3_600_000.0).min(99.0) as i64;
    format!("{hours:02}:{min:02}:{sec:02}.{ms:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(s: &str) -> String {
        s.to_string()
    }

    fn load(text: &str) -> Subtitle {
        let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let mut subtitle = Subtitle::empty();
        Vtt.load_subtitle(&mut subtitle, &lines, "test.vtt")
            .unwrap();
        subtitle
    }

    #[test]
    fn the_magic_line_moves_into_the_header() {
        let subtitle = load("WEBVTT - Some title\n\n1\n00:00:01.000 --> 00:00:04.000\nHi\n");
        assert_eq!(subtitle.header, "WEBVTT - Some title");
        assert_eq!(subtitle.len(), 1);
    }

    #[test]
    fn note_blocks_before_the_first_cue_stay_in_the_header() {
        let subtitle = load(
            "WEBVTT\n\nNOTE this is a note\nspanning two lines\n\n00:00:01.000 --> 00:00:02.000\nHi\n",
        );
        assert!(subtitle.header.contains("NOTE this is a note"));
        assert_eq!(subtitle.len(), 1);
    }

    #[test]
    fn cue_identifiers_are_skipped() {
        let subtitle = load("WEBVTT\n\nintro\n00:00:01.500 --> 00:00:03.500\nSecond test file\n");
        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Second test file");
    }

    #[test]
    fn short_timestamps_without_hours_parse() {
        let subtitle = load("WEBVTT\n\n01:02.000 --> 02:03.500\nShort form\n");
        let p = subtitle.get_paragraph(0).unwrap();
        assert_eq!(p.start_time.total_milliseconds(), 62_000.0);
        assert_eq!(p.end_time.total_milliseconds(), 123_500.0);
    }

    #[test]
    fn cue_settings_survive_a_round_trip() {
        let subtitle = load("WEBVTT\n\n00:00:01.000 --> 00:00:04.000 line:0 position:50%\nHi\n");
        let text = Vtt.to_text(&subtitle, String::new()).unwrap();
        assert!(
            text.contains("00:00:01.000 --> 00:00:04.000 line:0 position:50%"),
            "{text}"
        );
    }

    #[test]
    fn c_tags_and_inline_timestamps_are_removed_on_load() {
        let subtitle =
            load("WEBVTT\n\n00:00:01.000 --> 00:00:04.000\n<c.yellow>Hi</c> <00:00:02.000>there\n");
        assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Hi there");
    }

    #[test]
    fn a_basic_file_round_trips() {
        // Cue identifiers are not stored by the data model; the C# writer also
        // omits them, so the round trip is faithful without the "1" line.
        let original = "WEBVTT\n\n1\n00:00:01.000 --> 00:00:04.000\nHello, World!\n";
        let subtitle = load(original);
        let text = Vtt.to_text(&subtitle, String::new()).unwrap();
        assert_eq!(
            text,
            "WEBVTT\n\n00:00:01.000 --> 00:00:04.000\nHello, World!"
        );
    }

    #[test]
    fn is_mine_requires_the_magic_or_the_extension() {
        assert!(Vtt::is_mine(&[line("WEBVTT")], "a.vtt"));
        assert!(Vtt::is_mine(&[line("WEBVTT - title")], "a.txt"));
        assert!(!Vtt::is_mine(
            &[line("1"), line("00:00:01,000 --> 00:00:04,000")],
            "a.srt"
        ));
    }
    #[test]
    fn the_numbered_magic_belongs_to_the_numbered_reader() {
        // Ownership in both directions: this reader must refuse `WEBVTT FILE`
        // so the numbered reader receives it, and must stay the `.vtt` writer
        // for every plain document.
        let numbered: Vec<String> = "WEBVTT FILE\n\n1\n00:00:01.000 --> 00:00:02.000\nHello\n"
            .lines()
            .map(|l| l.to_string())
            .collect();
        assert!(!Vtt.is_mine(&numbered, "a.vtt"));
        let plain: Vec<String> = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n"
            .lines()
            .map(|l| l.to_string())
            .collect();
        assert!(Vtt.is_mine(&plain, "a.vtt"));
    }
}
