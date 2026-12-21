//! CANVASs SSTG1 series project file (SSTG1Pro, SSTG1Lite, NetSSTG1) - ".sdb".
//! Import only.
//!
//! Port of C# `src/libse/SubtitleFormats/CanvassSstg1.cs`, reading the Jet 4
//! database through [`crate::jet_database`]. The file is a Jet 4 (Access 2000)
//! database whose "Standard Jet DB" header text is replaced by
//! "CANVASs SST FMT". Cues live in the "Track" table with media frame
//! numbers; "Timecodes" maps media frames to programme timecode frames,
//! "Globals" holds the frame type, and "Format" holds per-character markup
//! (ruby, italic, ...).
//!
//! C# references: `CanvassSstg1.cs`, `JetDatabaseReader.cs`,
//! `SubtitleFormat.FramesToMilliseconds`, `HtmlUtil.RemoveOpenCloseTags`.
//!
//! Documented divergences from the C# original:
//! - C# `LoadSubtitle` silently returns with an empty subtitle on a non-Jet,
//!   encrypted, or Track-less file; here those return
//!   [`super::FormatError::LoadFailed`] and leave the subtitle empty, and a
//!   file yielding no cues is also a `LoadFailed`.
//! - C# falls back to the current frame-rate setting when `Globals.iFrameType`
//!   is unknown; here the fallback is 29.97.
//! - C# `ToText` returns the literal string "Not supported!"; here
//!   [`super::BinarySubtitleFormat::to_bytes`] returns `SerializeFailed`.
//! - Token positions are Rust `char` indices; C# uses UTF-16 code units.
//!   Identical for BMP text (the fixture is BMP).
//! - Lines join with `"\n"` ([`super::text::NEWLINE`]) instead of C#'s
//!   `Environment.NewLine` (identical on Linux).
//! - Frame-to-millisecond conversion uses
//!   [`super::text::frames_to_milliseconds_at`], which ports C#'s
//!   `FramesToMilliseconds` exactly: the NTSC rates 23.976/29.97/59.94 are
//!   adjusted to `24000/1001`, `30000/1001`, `60000/1001`, and the result is
//!   rounded (ties away from zero, `MidpointRounding.AwayFromZero`).

use std::cmp::Ordering;
use std::collections::HashMap;

use core::{Paragraph, Subtitle, TimeCode};

use crate::jet_database::{self, JetDatabase, JetValue};
use crate::text::{NEWLINE, frames_to_milliseconds_at};
use crate::{BinarySubtitleFormat, FormatError};

/// Format code in the "Format" table: ruby (furigana) - `strParam` is the ruby text.
const FORMAT_RUBY: i32 = 2;
/// Format code in the "Format" table: italic - `iParam` 1 = on.
const FORMAT_ITALIC: i32 = 8;

/// "CANVASs SST FMT" header signature at offset 4.
const SIGNATURE: &[u8] = b"CANVASs SST FMT";
/// Offset of [`SIGNATURE`] in the file header.
const SIGNATURE_OFFSET: usize = 4;

/// True when the buffer carries the "CANVASs SST FMT" signature at offset 4.
pub fn has_signature(buffer: &[u8]) -> bool {
    let end = SIGNATURE_OFFSET.saturating_add(SIGNATURE.len());
    match buffer.get(SIGNATURE_OFFSET..end) {
        Some(bytes) => bytes == SIGNATURE,
        None => false,
    }
}

/// CANVASs SSTG1 importer (read-only).
pub struct CanvassSstg1;

#[derive(Clone, Copy)]
struct TimecodeSegment {
    start_frame: i32,
    end_frame: i32,
    base_frames: i64,
}

#[derive(Clone)]
struct FormatEntry {
    from: i32,
    to: i32,
    format: i32,
    param: i32,
    text: String,
}

#[derive(Clone)]
struct Token {
    text: String,
    is_new_line: bool,
    italic: bool,
    raw_start: i64,
    raw_end: i64,
}

fn get_int(row: &jet_database::Row, column: &str) -> Option<i32> {
    match jet_database::row_value(row, column) {
        Some(JetValue::Int(value)) => Some(*value),
        Some(JetValue::Real(value)) => Some(value.round_ties_even() as i32),
        _ => None,
    }
}

fn get_string(row: &jet_database::Row, column: &str) -> String {
    match jet_database::row_value(row, column) {
        Some(JetValue::Text(value)) => value.clone(),
        _ => String::new(),
    }
}

/// `Globals.iFrameType` per the catalog description: 0 = NTSC (drop frame is
/// the separate `bDropFrame` flag), 1 = PAL, 2 = 24F, 4 = FILM. Unknown or
/// missing values fall back to 29.97 (divergence: C# uses the current setting).
fn get_frame_rate(db: &JetDatabase) -> f64 {
    let frame_type = db
        .read_table("Globals")
        .first()
        .and_then(|row| get_int(row, "iFrameType"));
    match frame_type {
        Some(0) => 29.97,
        Some(1) => 25.0,
        Some(2) => 24.0,
        Some(4) => 23.976,
        _ => 29.97,
    }
}

fn read_timecodes(db: &JetDatabase) -> Vec<TimecodeSegment> {
    let mut segments = Vec::new();
    for row in db.read_table("Timecodes") {
        let (Some(start), Some(end), Some(base)) = (
            get_int(&row, "iStartFrame"),
            get_int(&row, "iEndFrame"),
            get_int(&row, "iBaseFrames"),
        ) else {
            continue;
        };
        segments.push(TimecodeSegment {
            start_frame: start,
            end_frame: end,
            base_frames: i64::from(base),
        });
    }
    segments.sort_by_key(|segment| segment.start_frame);
    segments
}

/// Media frames are 1-based. `Timecodes.iBaseFrames` is the cumulative frame
/// count of the programme timecode at the segment's first media frame, so a
/// cue's timecode frame is `base + (frame - segment start)`. Without any
/// timecode segment the media frame is used as is (`frame - 1`).
fn to_timecode_frames(frame: i32, segments: &[TimecodeSegment]) -> i64 {
    let frame = i64::from(frame);
    let Some(first) = segments.first() else {
        return (frame - 1).max(0);
    };

    let mut nearest: Option<&TimecodeSegment> = None;
    for segment in segments {
        if frame >= i64::from(segment.start_frame) && frame <= i64::from(segment.end_frame) {
            return segment.base_frames + (frame - i64::from(segment.start_frame));
        }
        if i64::from(segment.start_frame) <= frame {
            nearest = Some(segment);
        }
    }

    let segment = nearest.unwrap_or(first);
    (segment.base_frames + (frame - i64::from(segment.start_frame))).max(0)
}

/// Per-cue markup entries; the ones with `iRubyID` set style a ruby run and
/// are skipped.
fn read_formats(db: &JetDatabase) -> HashMap<i32, Vec<FormatEntry>> {
    let mut result: HashMap<i32, Vec<FormatEntry>> = HashMap::new();
    for row in db.read_table("Format") {
        let (Some(subtitle_id), Some(from), Some(to), Some(format)) = (
            get_int(&row, "iSubtitleID"),
            get_int(&row, "iFrom"),
            get_int(&row, "iTo"),
            get_int(&row, "iFormat"),
        ) else {
            continue;
        };
        if get_int(&row, "iRubyID").unwrap_or(0) != 0 {
            continue;
        }
        result.entry(subtitle_id).or_default().push(FormatEntry {
            from,
            to,
            format,
            param: get_int(&row, "iParam").unwrap_or(0),
            text: get_string(&row, "strParam"),
        });
    }
    result
}

/// Parse every cue. `None` means the buffer is not a readable, unencrypted
/// Jet database with a "Track" table; `Some(vec)` may still be empty.
fn parse_cues(bytes: &[u8]) -> Option<Vec<(i32, Paragraph)>> {
    let db = JetDatabase::new(bytes)?;
    if db.is_encrypted() || !db.has_table("Track") {
        return None;
    }

    let frame_rate = get_frame_rate(&db);
    let segments = read_timecodes(&db);
    let formats = read_formats(&db);

    let mut paragraphs: Vec<(i32, Paragraph)> = Vec::new();
    for row in db.read_table("Track") {
        let (Some(in_frame), Some(out_frame)) =
            (get_int(&row, "iInFrame"), get_int(&row, "iOutFrame"))
        else {
            continue;
        };

        let mut text = get_string(&row, "strTranslation");
        if text.trim().is_empty() {
            text = get_string(&row, "strOriginal");
        }
        if text.trim().is_empty() {
            continue;
        }

        let id = get_int(&row, "iID").unwrap_or(0);
        let entries = formats.get(&id);
        text = apply_formatting(&text, entries);

        let start =
            frames_to_milliseconds_at(to_timecode_frames(in_frame, &segments) as f64, frame_rate);
        let end =
            frames_to_milliseconds_at(to_timecode_frames(out_frame, &segments) as f64, frame_rate);
        paragraphs.push((
            id,
            Paragraph::new(0, text, TimeCode::new(start), TimeCode::new(end)),
        ));
    }

    // Rows are stored in editing order, not in time order; a second track
    // (signs on top of dialogue) is simply merged in by time.
    paragraphs.sort_by(|a, b| {
        a.1.start_time
            .total_milliseconds()
            .partial_cmp(&b.1.start_time.total_milliseconds())
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    Some(paragraphs)
}

fn renumber(paragraphs: &mut [Paragraph]) {
    for (index, paragraph) in paragraphs.iter_mut().enumerate() {
        paragraph.number = (index + 1) as i32;
    }
}

/// Character positions in the Format table index the raw text with "\r\n"
/// counting as two characters. Ruby becomes the same ruby-container markup
/// the Lambda Cap and Netflix IMSC 1.1 Japanese formats use; italic becomes
/// \<i\> runs. An italic run that crosses a line break is taken as "the
/// whole cue" - the editor's selection ranges are not reliable across lines.
fn apply_formatting(raw_text: &str, entries: Option<&Vec<FormatEntry>>) -> String {
    let trimmed = raw_text.trim_end_matches(['\r', '\n']);
    let mut tokens = tokenize(trimmed);

    if let Some(entries) = entries {
        let mut ruby_entries: Vec<&FormatEntry> = entries
            .iter()
            .filter(|entry| entry.format == FORMAT_RUBY && !entry.text.is_empty())
            .collect();
        ruby_entries.sort_by_key(|entry| entry.from);
        for ruby in ruby_entries {
            merge_ruby(&mut tokens, ruby);
        }

        for italic in entries
            .iter()
            .filter(|entry| entry.format == FORMAT_ITALIC && entry.param != 0)
        {
            apply_italic(&mut tokens, italic);
        }
    }

    let mut lines: Vec<String> = Vec::new();
    let mut all_italic = true;
    let mut line_tokens: Vec<Token> = Vec::new();
    let sentinel = Token {
        text: String::new(),
        is_new_line: true,
        italic: false,
        raw_start: 0,
        raw_end: 0,
    };
    for token in tokens.iter().cloned().chain(std::iter::once(sentinel)) {
        if token.is_new_line {
            let (line, line_italic) = build_line(&line_tokens);
            lines.push(line);
            all_italic &= line_italic;
            line_tokens.clear();
        } else {
            line_tokens.push(token);
        }
    }

    if all_italic && !lines.is_empty() {
        let stripped: Vec<String> = lines.iter().map(|line| remove_italic_tags(line)).collect();
        return format!("<i>{}</i>", stripped.join(NEWLINE));
    }

    lines.join(NEWLINE)
}

fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let Some(&c) = chars.get(i) else { break };
        if c == '\r' && chars.get(i + 1) == Some(&'\n') {
            tokens.push(Token {
                text: String::new(),
                is_new_line: true,
                italic: false,
                raw_start: i as i64,
                raw_end: (i + 1) as i64,
            });
            i += 2;
        } else if c == '\r' || c == '\n' {
            tokens.push(Token {
                text: String::new(),
                is_new_line: true,
                italic: false,
                raw_start: i as i64,
                raw_end: i as i64,
            });
            i += 1;
        } else {
            tokens.push(Token {
                text: c.to_string(),
                is_new_line: false,
                italic: false,
                raw_start: i as i64,
                raw_end: i as i64,
            });
            i += 1;
        }
    }
    tokens
}

fn merge_ruby(tokens: &mut Vec<Token>, ruby: &FormatEntry) {
    let from = i64::from(ruby.from);
    let to = i64::from(ruby.to);
    let mut first: Option<usize> = None;
    let mut last: Option<usize> = None;
    for (index, token) in tokens.iter().enumerate() {
        if token.is_new_line || token.raw_start < from || token.raw_end > to {
            continue;
        }
        if first.is_none() {
            first = Some(index);
        }
        last = Some(index);
    }

    let (Some(first), Some(last)) = (first, last) else {
        return;
    };

    let mut base_text = String::new();
    for token in tokens.iter().skip(first).take(last - first + 1) {
        base_text.push_str(&token.text);
    }
    let merged = Token {
        text: format!(
            "<ruby-container><ruby-base>{base_text}</ruby-base><ruby-text>{}</ruby-text></ruby-container>",
            ruby.text
        ),
        is_new_line: false,
        italic: tokens.get(first).is_some_and(|token| token.italic),
        raw_start: tokens.get(first).map_or(0, |token| token.raw_start),
        raw_end: tokens.get(last).map_or(0, |token| token.raw_end),
    };
    tokens.drain(first..=last);
    tokens.insert(first, merged);
}

fn apply_italic(tokens: &mut [Token], italic: &FormatEntry) {
    let from = i64::from(italic.from);
    let to = i64::from(italic.to);
    let crosses_line_break = tokens
        .iter()
        .any(|token| token.is_new_line && token.raw_start <= to && token.raw_end >= from);
    if crosses_line_break {
        for token in tokens.iter_mut() {
            token.italic = true;
        }
        return;
    }
    for token in tokens.iter_mut() {
        if !token.is_new_line && token.raw_end >= from && token.raw_start <= to {
            token.italic = true;
        }
    }
}

fn build_line(tokens: &[Token]) -> (String, bool) {
    let mut line = String::new();
    let mut in_italic = false;
    let mut all_italic = !tokens.is_empty();
    for token in tokens {
        if token.italic && !in_italic {
            line.push_str("<i>");
            in_italic = true;
        } else if !token.italic && in_italic {
            line.push_str("</i>");
            in_italic = false;
        }
        all_italic &= token.italic;
        line.push_str(&token.text);
    }
    if in_italic {
        line.push_str("</i>");
    }
    (line, all_italic)
}

/// Port of `HtmlUtil.RemoveOpenCloseTags` for the single "i" tag: matches
/// `<\s*(/\s*)?\w+[^>]*>`, compares the tag name case-insensitively, and
/// drops the whole match when it is `i`.
fn remove_italic_tags(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut result = String::with_capacity(source.len());
    let mut index = 0usize;
    while index < chars.len() {
        if chars.get(index) != Some(&'<') {
            if let Some(&c) = chars.get(index) {
                result.push(c);
            }
            index += 1;
            continue;
        }

        let mut cursor = index + 1;
        while chars.get(cursor).is_some_and(|c| c.is_whitespace()) {
            cursor += 1;
        }
        if chars.get(cursor) == Some(&'/') {
            cursor += 1;
            while chars.get(cursor).is_some_and(|c| c.is_whitespace()) {
                cursor += 1;
            }
        }
        let name_start = cursor;
        while chars
            .get(cursor)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_')
        {
            cursor += 1;
        }
        if cursor == name_start {
            result.push('<');
            index += 1;
            continue;
        }
        let name: String = chars
            .get(name_start..cursor)
            .map_or_else(String::new, |s| s.iter().collect());

        let mut end = cursor;
        while chars.get(end).is_some_and(|&c| c != '>') {
            end += 1;
        }
        if chars.get(end) != Some(&'>') {
            result.push('<');
            index += 1;
            continue;
        }

        if !name.eq_ignore_ascii_case("i") {
            for position in index..=end {
                if let Some(&c) = chars.get(position) {
                    result.push(c);
                }
            }
        }
        index = end + 1;
    }
    result
}

impl BinarySubtitleFormat for CanvassSstg1 {
    fn extension(&self) -> &str {
        "sdb"
    }

    fn name(&self) -> &str {
        "CANVASs SSTG1"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        const MAX_SIZE: usize = 512 * 1024 * 1024;
        if bytes.len() < 3 * jet_database::PAGE_SIZE || bytes.len() > MAX_SIZE {
            return false;
        }
        if !has_signature(bytes) && !file_name.to_lowercase().ends_with(".sdb") {
            return false;
        }
        match parse_cues(bytes) {
            Some(paragraphs) => !paragraphs.is_empty(),
            None => false,
        }
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();

        if !jet_database::is_jet4(bytes) {
            return Err(FormatError::LoadFailed("Not a Jet 4 database".to_string()));
        }

        let Some(parsed) = parse_cues(bytes) else {
            return Err(FormatError::LoadFailed(
                "CANVASs SSTG1 database could not be read (encrypted or missing Track table)"
                    .to_string(),
            ));
        };
        if parsed.is_empty() {
            return Err(FormatError::LoadFailed(
                "No CANVASs SSTG1 cues parsed".to_string(),
            ));
        }

        subtitle.paragraphs = parsed.into_iter().map(|(_, paragraph)| paragraph).collect();
        renumber(&mut subtitle.paragraphs);
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "CANVASs SSTG1 is import-only (C# ToText returns 'Not supported!')".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static FIXTURE: &[u8] = include_bytes!("../tests/fixtures/sample_SSTG1.sdb");

    fn load(bytes: &[u8]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        let result = CanvassSstg1.load_subtitle_bytes(&mut subtitle, bytes, "sample_SSTG1.sdb");
        assert!(result.is_ok(), "fixture must load: {result:?}");
        subtitle
    }

    #[test]
    fn is_mine_detection() {
        let format = CanvassSstg1;
        assert!(format.is_mine_bytes(FIXTURE, "sample.sdb"));
        // Signature branch: no .sdb extension needed.
        assert!(format.is_mine_bytes(FIXTURE, ""));
        assert!(format.is_mine_bytes(FIXTURE, "renamed.txt"));

        // Non-Jet bytes never claim, whichever name they carry.
        let junk = vec![b'x'; 20_000];
        assert!(!format.is_mine_bytes(&junk, "sample.sdb"));
        assert!(!format.is_mine_bytes(&junk, "sample.txt"));
        assert!(!format.is_mine_bytes(&[], "sample.sdb"));
        // Undersized Jet-shaped buffer cannot parse a Track table.
        let mut tiny = vec![0u8; 3 * jet_database::PAGE_SIZE];
        if let Some(b) = tiny.get_mut(1) {
            *b = 1;
        }
        if let Some(b) = tiny.get_mut(0x14) {
            *b = 1;
        }
        assert!(!format.is_mine_bytes(&tiny, "sample.sdb"));
    }

    #[test]
    fn signature_helper() {
        assert!(has_signature(FIXTURE));
        assert!(!has_signature(&[]));
        assert!(!has_signature(b"CANVASs SST FMT"));
        assert!(!has_signature(&[0u8; 64]));
    }

    #[test]
    fn loads_rows_in_time_order() {
        let subtitle = load(FIXTURE);
        assert_eq!(subtitle.paragraphs.len(), 7);
        assert_eq!(
            subtitle.paragraphs.first().map(|p| p.text.as_str()),
            Some("最後に追加")
        );
        assert!(
            !subtitle
                .paragraphs
                .iter()
                .any(|p| p.text.contains("削除済み"))
        );
        for pair in subtitle.paragraphs.windows(2) {
            if let [a, b] = pair {
                assert!(a.start_time.total_milliseconds() <= b.start_time.total_milliseconds());
            }
        }
        // Renumbered from one.
        assert_eq!(subtitle.paragraphs.first().map(|p| p.number), Some(1));
    }

    #[test]
    fn times_come_from_timecode_segments() {
        let subtitle = load(FIXTURE);
        let first = subtitle
            .paragraphs
            .iter()
            .find(|p| p.text == "テスト　１行目")
            .expect("segment 1 cue");
        assert_eq!(
            first.start_time.total_milliseconds(),
            frames_to_milliseconds_at(106848.0 + 2438.0 - 1.0, 29.97)
        );
        assert_eq!(
            first.end_time.total_milliseconds(),
            frames_to_milliseconds_at(106848.0 + 2523.0 - 1.0, 29.97)
        );

        let second = subtitle
            .paragraphs
            .iter()
            .find(|p| p.text == "オリジナルのみ")
            .expect("segment 2 cue");
        assert_eq!(
            second.start_time.total_milliseconds(),
            frames_to_milliseconds_at(123034.0, 29.97)
        );
        assert_eq!(second.start_time.total_milliseconds() as i64, 4_105_234);
    }

    #[test]
    fn falls_back_to_original_text() {
        let subtitle = load(FIXTURE);
        assert!(
            subtitle
                .paragraphs
                .iter()
                .any(|p| p.text == "オリジナルのみ")
        );
    }

    #[test]
    fn italic_and_ruby_formatting() {
        let subtitle = load(FIXTURE);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect();
        assert!(texts.contains(&"<i>こんにちは！</i>"));
        assert!(texts.contains(&"<i>あいうえおか\nきくけこさしすせそた</i>"));
        assert!(texts.contains(&"<i>スタッフぼしゅう中</i>"));

        let expected_ruby = "きょうは<ruby-container><ruby-base>訛</ruby-base>\
            <ruby-text>なま</ruby-text></ruby-container>りだ\n二行目";
        assert!(texts.contains(&expected_ruby));
    }

    #[test]
    fn to_bytes_is_serialize_failed() {
        let subtitle = Subtitle::empty();
        match CanvassSstg1.to_bytes(&subtitle) {
            Err(FormatError::SerializeFailed(message)) => {
                assert!(message.contains("import-only"));
            }
            other => panic!("expected SerializeFailed, got {other:?}"),
        }
    }

    #[test]
    fn malformed_and_encrypted_buffers_fail() {
        let format = CanvassSstg1;

        let mut subtitle = Subtitle::empty();
        subtitle.header = "stale".to_string();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "stale",
            TimeCode::new(0.0),
            TimeCode::new(1000.0),
        ));
        let junk = vec![b'x'; 20_000];
        assert!(matches!(
            format.load_subtitle_bytes(&mut subtitle, &junk, "x.sdb"),
            Err(FormatError::LoadFailed(_))
        ));
        assert!(subtitle.paragraphs.is_empty());
        assert!(subtitle.header.is_empty());

        // Jet-shaped but no catalog: header passes, Track never parses.
        let mut tiny = vec![0u8; 3 * jet_database::PAGE_SIZE];
        if let Some(b) = tiny.get_mut(1) {
            *b = 1;
        }
        if let Some(b) = tiny.get_mut(0x14) {
            *b = 1;
        }
        let mut subtitle = Subtitle::empty();
        assert!(matches!(
            format.load_subtitle_bytes(&mut subtitle, &tiny, "x.sdb"),
            Err(FormatError::LoadFailed(_))
        ));
        assert!(subtitle.paragraphs.is_empty());

        // Encrypted header: flipping a byte inside the RC4-protected header
        // area changes the decrypted db_key to a non-zero value.
        let mut encrypted = FIXTURE.to_vec();
        if let Some(byte) = encrypted.get_mut(0x3E) {
            *byte ^= 0xFF;
        }
        let mut subtitle = Subtitle::empty();
        assert!(matches!(
            format.load_subtitle_bytes(&mut subtitle, &encrypted, "x.sdb"),
            Err(FormatError::LoadFailed(_))
        ));
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn empty_track_yields_load_failed() {
        // A readable Jet header with no Track cues parses to zero paragraphs.
        let mut tiny = vec![0u8; 3 * jet_database::PAGE_SIZE];
        if let Some(b) = tiny.get_mut(1) {
            *b = 1;
        }
        if let Some(b) = tiny.get_mut(0x14) {
            *b = 1;
        }
        let mut subtitle = Subtitle::empty();
        let result = CanvassSstg1.load_subtitle_bytes(&mut subtitle, &tiny, "empty.sdb");
        assert!(result.is_err());
        assert!(subtitle.paragraphs.is_empty());
    }
}
