//! Wave 15 miscellaneous legacy subtitle formats (E2).
//!
//! Ported from the C# reference files in
//! `/root/Downloads/Subtitle/src/libse/SubtitleFormats/`:
//! - `FinalDraftTemplate2.cs` (`.fdx`, "Final Draft Template 2")
//! - `VideoCdDat.cs` (`.dat`, "Video CD DAT")
//! - `SamiModern.cs` (`.smi`, "SAMI modern")
//! - `SamiAvDicPlayer.cs` (`.smi`, "SAMI AVDicPlayer")
//! - `Idx.cs` (`.idx`, "VobSub index file")
//! - `Smil30.cs` (`.xml`, "SMIL 3.0")
//!
//! # Registration
//!
//! `VideoCdDat` (binary), `SamiModern` and `SamiAvDicPlayer` are registered in
//! this build. `FinalDraftTemplate2`, `Idx` and `Smil30` are implemented here
//! with tests but deliberately left **unregistered** to match the active C#
//! `AllSubtitleFormats` registry: `FinalDraftTemplate2` is not referenced from
//! that list, and `// new Idx()` and `// new Smil30()` are commented out.
//!
//! # Documented differences / limits
//!
//! - `VideoCdDat` is load-only: the C# `ToText` throws `NotImplementedException`,
//!   so [`VideoCdDat::to_bytes`] returns [`FormatError::SerializeFailed`].
//! - `FinalDraftTemplate2` is read/write. Its writer emits each paragraph's text
//!   separated by a blank line (the C# `ToText` appends `Text` + blank line per
//!   paragraph, then trims). The C# `AutoBreakLine` is approximated with a small
//!   midpoint space split; HTML-tag/dialog balancing is not reproduced. The
//!   class exists in C# but is not referenced from the active
//!   `AllSubtitleFormats` registry, so it is left unregistered here too; the
//!   implementation and tests remain available.
//! - `SamiModern` and `SamiAvDicPlayer` delegate reading/writing to
//!   [`crate::sami::Sami`]; only the name, detection and (for AVDicPlayer) the
//!   `<AVDicPlayer` → `<SYNC` rewrite are specific.
//! - `Idx` and `Smil30` follow their C# references directly. Both are commented
//!   out of the active C# registry, so they stay unregistered here as well.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_tag_end};
use crate::text::{NEWLINE, decode_html_entities, optimal_display_milliseconds, split_lines};
use crate::{BinarySubtitleFormat, FormatError, SubtitleFormat};

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

// ---------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------

/// Find the next open tag `<name` where `name` is immediately followed by
/// whitespace, `>` or `/`. Case-sensitive.
fn find_open_tag(text: &str, mut pos: usize, name: &str) -> Option<usize> {
    let needle = format!("<{name}");
    let nlen = needle.len();
    while let Some(found) = text[pos..].find(&needle) {
        let found = pos + found;
        let after = found + nlen;
        match text.as_bytes().get(after) {
            Some(b) if b.is_ascii_whitespace() || *b == b'>' || *b == b'/' => {
                return Some(found);
            }
            _ => {
                pos = after;
            }
        }
    }
    None
}

/// Find `</name>` starting at `pos`, returning the index of its closing `>`.
fn find_close_tag(text: &str, pos: usize, name: &str) -> Option<usize> {
    let needle = format!("</{name}>");
    let f = text[pos..].find(&needle)?;
    Some(pos + f)
}

/// Lowercase the active paragraph type list once for case-insensitive matching.
fn lowercased_types(types: &[String]) -> Vec<String> {
    types.iter().map(|t| t.to_ascii_lowercase()).collect()
}

/// Approximation of C# `Utilities.AutoBreakLine`: trim, collapse internal
/// whitespace to single spaces, and split a long line once near the middle
/// space. Short lines pass through unchanged.
fn auto_break_line(text: &str) -> String {
    const MAX_LENGTH: usize = 43;
    const MERGE_LINES_SHORTER_THAN: usize = 33;

    if text.is_empty() {
        return String::new();
    }
    let replaced = text.replace('\u{00A0}', " ");
    if !replaced.contains(' ') && !replaced.contains('\n') {
        return replaced;
    }
    let mut single_line = replaced
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', " ");
    while single_line.contains("  ") {
        single_line = single_line.replace("  ", " ");
    }
    single_line = single_line.trim().to_string();
    if single_line.is_empty() {
        return single_line;
    }
    if single_line.chars().count() < MERGE_LINES_SHORTER_THAN {
        return single_line;
    }
    let chars: Vec<char> = single_line.chars().collect();
    if chars.len() <= MAX_LENGTH {
        if let Some(split_at) = nearest_space(&chars, chars.len() / 2) {
            let left: String = chars[..split_at].iter().collect();
            let right: String = chars[split_at + 1..].iter().collect();
            return format!(
                "{}\n{}",
                left.trim_end_matches(' '),
                right.trim_start_matches(' ')
            );
        }
        return single_line;
    }
    if let Some(split_at) = nearest_space(&chars, chars.len() / 2) {
        let left: String = chars[..split_at].iter().collect();
        let right: String = chars[split_at + 1..].iter().collect();
        return format!(
            "{}\n{}",
            left.trim_end_matches(' '),
            right.trim_start_matches(' ')
        );
    }
    single_line
}

fn nearest_space(chars: &[char], middle: usize) -> Option<usize> {
    for offset in 0..=middle {
        let left = middle.checked_sub(offset)?;
        if chars.get(left) == Some(&' ') {
            return Some(left);
        }
        let right = middle.checked_add(offset)?;
        if chars.get(right) == Some(&' ') {
            return Some(right);
        }
    }
    None
}

// ===========================================================================
// FinalDraftTemplate2 - .fdx "Final Draft Template 2"
// ===========================================================================

/// Final Draft Template 2 (`.fdx`) — "Final Draft Template 2".
///
/// An XML document whose captions live in
/// `<FinalDraft><Content><Paragraph Type="..."><Text>...</Text></Paragraph>`.
/// A paragraph whose `Type` is `Character` sets the current actor (uppercased,
/// `CONT'D` stripped); a paragraph whose type is one of the active paragraph
/// types (`Dialogue`, `Parenthetical` by default) becomes a cue carrying that
/// actor. Read/write.
#[derive(Debug)]
pub struct FinalDraftTemplate2 {
    pub active_paragraph_types: Vec<String>,
}

impl Default for FinalDraftTemplate2 {
    fn default() -> Self {
        Self::new_with_types(Self::DEFAULT_TYPES.map(str::to_string))
    }
}

impl FinalDraftTemplate2 {
    const DEFAULT_TYPES: [&str; 2] = ["Dialogue", "Parenthetical"];

    fn new_with_types(types: impl IntoIterator<Item = String>) -> Self {
        Self {
            active_paragraph_types: types.into_iter().collect(),
        }
    }

    fn parse_paragraphs(&self, xml: &str) -> Vec<(String, String)> {
        // Vec<(paragraph type, text)> in document order.
        let mut out = Vec::new();
        let mut pos = 0usize;
        while let Some(start) = find_open_tag(xml, pos, "Paragraph") {
            let Some(tag_end) = find_tag_end(xml, start) else {
                break;
            };
            let ptype = attribute(&xml[start..=tag_end], "Type")
                .unwrap_or("")
                .to_string();
            let paragraph_close =
                find_close_tag(xml, tag_end + 1, "Paragraph").unwrap_or(xml.len());
            let mut text = String::new();
            let mut search = tag_end + 1;
            while search < paragraph_close {
                let Some(text_start) = find_open_tag(xml, search, "Text") else {
                    break;
                };
                if text_start >= paragraph_close {
                    break;
                }
                let Some(text_tag_end) = find_tag_end(xml, text_start) else {
                    break;
                };
                let Some(close) = find_close_tag(xml, text_tag_end + 1, "Text") else {
                    break;
                };
                if text_tag_end < close && close <= paragraph_close {
                    text.push_str(&xml[text_tag_end + 1..close]);
                }
                text.push('\n');
                search = close + 1;
            }
            while text.ends_with('\n') {
                text.pop();
            }
            out.push((ptype, text));
            pos = paragraph_close.saturating_add("</Paragraph>".len());
        }
        out
    }
}

impl SubtitleFormat for FinalDraftTemplate2 {
    fn extension(&self) -> &str {
        "fdx"
    }

    fn name(&self) -> &str {
        "Final Draft Template 2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join(NEWLINE);
        let lower = all.to_ascii_lowercase();
        lower.contains("<finaldraft") && lower.contains("<paragraph")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join(NEWLINE);
        let lower = all.to_ascii_lowercase();
        if !lower.contains("<finaldraft") || !lower.contains("<paragraph") {
            return Err(FormatError::LoadFailed(
                "not a Final Draft Template 2 document".to_string(),
            ));
        }
        let active = lowercased_types(&self.active_paragraph_types);
        let mut actor = String::new();
        subtitle.paragraphs.clear();
        for (ptype, text) in self.parse_paragraphs(&all) {
            let key = ptype.to_ascii_lowercase();
            if key == "character" {
                actor = text
                    .replace('\r', "")
                    .replace("( CONT'D )", "")
                    .replace("( CONT’D )", "")
                    .replace("(CONT'D)", "")
                    .replace("(CONT’D)", "")
                    .trim()
                    .to_ascii_uppercase();
                continue;
            }
            if !active.contains(&key) {
                continue;
            }
            let mut p = Paragraph::new(
                0,
                auto_break_line(&text),
                TimeCode::new(0.0),
                TimeCode::new(0.0),
            );
            if !actor.is_empty() {
                p.actor = actor.clone();
            }
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no active paragraph cues were found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let texts: Vec<String> = subtitle
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .map(str::to_string)
            .collect();
        Ok(texts
            .join(&format!("{NEWLINE}{NEWLINE}"))
            .trim()
            .to_string())
    }
}

// ===========================================================================
// VideoCdDat - .dat "Video CD DAT" (binary, load-only)
// ===========================================================================

/// Video CD DAT (`.dat`) — "Video CD DAT".
///
/// Binary load-only format. Each 2048-byte segment carries a header followed by
/// subtitle records: a 2-byte zero flag, a 2-byte multiline flag, 2-byte x/y
/// positions, 4-byte start/end times (big-endian, 22.5 kHz clock units), a
/// 2-byte text length, ISO-8859-1 text and a trailing byte. Times are converted
/// with `time / 22500 * 1000`. Records at `yPosition <= 200` get a `{\an8}`
/// placement prefix. Runs sharing a start time are merged into the first cue.
/// The C# `ToText` throws `NotImplementedException`, so this port is
/// read-only: [`VideoCdDat::to_bytes`] returns [`FormatError::SerializeFailed`].
#[derive(Debug, Default)]
pub struct VideoCdDat;

const VCD_SEGMENT: usize = 2048;
const VCD_RECORD_TAIL: usize = 18;
const VCD_MAX_TEXT_LENGTH: usize = 200;
const VCD_CLOCK_TO_MS: f64 = 1000.0 / 22500.0;

struct Seg<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl<'a> Seg<'a> {
    fn read_u8(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.index)?;
        self.index += 1;
        Some(*b)
    }

    /// Big-endian unsigned 16-bit (C# `ReadTwoByteInt`, always >= 0).
    fn read_u16_be(&mut self) -> Option<u32> {
        let b0 = self.read_u8()? as u32;
        let b1 = self.read_u8()? as u32;
        Some((b0 << 8) | b1)
    }

    /// Big-endian signed 32-bit (C# `ReadFourByteInt`; may be `-1`).
    fn read_i32_be(&mut self) -> Option<i32> {
        let b0 = self.read_u8()? as i32;
        let b1 = self.read_u8()? as i32;
        let b2 = self.read_u8()? as i32;
        let b3 = self.read_u8()? as i32;
        Some((b0 << 24) | (b1 << 16) | (b2 << 8) | b3)
    }
}

fn parse_video_cd_dat(bytes: &[u8]) -> Vec<Paragraph> {
    let mut paragraphs: Vec<Paragraph> = Vec::new();

    let mut index = 0usize;
    while index + VCD_SEGMENT <= bytes.len() {
        let buffer = &bytes[index..index + VCD_SEGMENT];
        index += VCD_SEGMENT;

        let mut s = Seg {
            bytes: buffer,
            index: 0,
        };
        // firstTimeIn / lastTimeOut are read by C# but unused; advance past them.
        let _ = s.read_i32_be();
        let _ = s.read_i32_be();

        let mut last_p: Option<usize> = None;
        let mut last_multiline = false;
        while s.index < buffer.len().saturating_sub(VCD_RECORD_TAIL) {
            let Some(_zero_byte) = s.read_u8() else {
                break;
            };
            let Some(multiple_line_flag) = s.read_u8() else {
                break;
            };
            let Some(_x_position) = s.read_u16_be() else {
                break;
            };
            let Some(y_position) = s.read_u16_be() else {
                break;
            };
            let Some(start_time) = s.read_i32_be() else {
                break;
            };
            let Some(end_time) = s.read_i32_be() else {
                break;
            };
            let Some(text_length) = s.read_u16_be() else {
                break;
            };
            let text_length = text_length as usize;

            if s.index + text_length >= buffer.len() {
                break;
            }
            if text_length > VCD_MAX_TEXT_LENGTH || (start_time == -1 && end_time == -1) {
                break;
            }

            if text_length == 0 {
                // skip one padding byte
                let _ = s.read_u8();
                last_multiline = last_p.is_some() && multiple_line_flag == 1;
                continue;
            }

            // drop a single trailing padding byte
            let mut text_length = text_length;
            if s.bytes.get(s.index + text_length).is_some_and(|&b| b == 0) {
                text_length -= 1;
            }

            let text: String = s.bytes[s.index..s.index + text_length]
                .iter()
                .map(|&b| b as char)
                .collect();
            s.index += text_length;

            let Some(_last) = s.read_u8() else {
                break;
            };

            let start_ms = start_time as f64 * VCD_CLOCK_TO_MS;
            let end_ms = end_time as f64 * VCD_CLOCK_TO_MS;

            if last_multiline {
                if let Some(idx) = last_p {
                    paragraphs[idx].text.push('\n');
                    paragraphs[idx].text.push_str(&text);
                    paragraphs[idx].end_time = TimeCode::new(end_ms);
                }
            } else {
                let mut p = Paragraph::new(0, text, TimeCode::new(start_ms), TimeCode::new(end_ms));
                if y_position <= 200 {
                    p.text = format!("{{\\an8}}{}", p.text);
                }
                paragraphs.push(p);
                last_p = Some(paragraphs.len() - 1);
            }

            last_multiline = multiple_line_flag == 1;
        }
    }

    merge_same_timecodes(&mut paragraphs);
    paragraphs.retain(|p| !p.text.trim().is_empty());
    renumber_paragraphs(&mut paragraphs);
    paragraphs
}

fn merge_same_timecodes(paragraphs: &mut [Paragraph]) {
    if paragraphs.len() < 2 {
        return;
    }
    // Walk backwards so a run of three or more records with the same start
    // folds into the FIRST one (mirrors the C# backward walk).
    let mut index = paragraphs.len() - 2;
    loop {
        let next_start = paragraphs[index + 1].start_time.total_milliseconds();
        let start = paragraphs[index].start_time.total_milliseconds();
        if (start - next_start).abs() < 0.01 {
            let next_end = paragraphs[index + 1].end_time.total_milliseconds();
            paragraphs[index].text =
                format!("{}\n{}", paragraphs[index].text, paragraphs[index + 1].text);
            paragraphs[index].end_time = TimeCode::new(next_end);
            paragraphs[index + 1].text = String::new();
        }
        if index == 0 {
            break;
        }
        index -= 1;
    }
}

fn renumber_paragraphs(paragraphs: &mut [Paragraph]) {
    for (i, p) in paragraphs.iter_mut().enumerate() {
        p.number = i as i32 + 1;
    }
}

fn has_control_chars(text: &str) -> bool {
    for c in text.chars() {
        if (c < ' ' && c != '\0' && c != '\r' && c != '\n')
            || ('\u{007F}'..='\u{009F}').contains(&c)
        {
            return true;
        }
    }
    false
}

impl BinarySubtitleFormat for VideoCdDat {
    fn extension(&self) -> &str {
        "dat"
    }

    fn name(&self) -> &str {
        "Video CD DAT"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        if file_name.is_empty() || !file_name.to_ascii_lowercase().ends_with(".dat") {
            return false;
        }
        let paragraphs = parse_video_cd_dat(bytes);
        if paragraphs.is_empty() {
            return false;
        }
        let plausible = paragraphs
            .iter()
            .filter(|p| {
                p.end_time.total_milliseconds() >= p.start_time.total_milliseconds()
                    && !has_control_chars(&p.text)
            })
            .count();
        plausible as f64 >= paragraphs.len() as f64 * 0.9
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let paragraphs = parse_video_cd_dat(bytes);
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_bytes(&self, _subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        Err(FormatError::SerializeFailed(
            "Video CD DAT export is not implemented".to_string(),
        ))
    }
}

// ===========================================================================
// SamiModern - .smi "SAMI modern" (reuses crate::sami::Sami)
// ===========================================================================

/// SAMI modern (`.smi`) — "SAMI modern".
///
/// The C# `SamiModern` subclasses `Sami` and only changes `Name`. This port
/// reuses [`crate::sami::Sami`] for detection, load and write; the name is the
/// only difference.
#[derive(Debug, Default)]
pub struct SamiModern;

impl SubtitleFormat for SamiModern {
    fn extension(&self) -> &str {
        "smi"
    }

    fn name(&self) -> &str {
        "SAMI modern"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        // C# `SamiModern` derives from `Sami` and only overrides `Name`; the
        // base closed-form rejection applies only when `Name == "SAMI"`, so
        // this variant accepts both open and `</SYNC>`-closed forms.
        crate::sami::Sami::detects_any_form(lines)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        crate::sami::Sami.load_subtitle(subtitle, lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        crate::sami::Sami.to_text(subtitle, title)
    }
}

// ===========================================================================
// SamiAvDicPlayer - .smi "SAMI AVDicPlayer" (reuses crate::sami::Sami)
// ===========================================================================

/// SAMI AVDicPlayer (`.smi`) — "SAMI AVDicPlayer".
///
/// The C# `SamiAvDicPlayer` subclasses `Sami`. Files carry an
/// `<AVDicPlayer_TEDSYNⓒ_VER1.1>` marker which is rewritten to `<SYNC` before
/// being handed to the Sami reader. The writer emits Sami then rewrites
/// `<SYNC` back to `<AVDicPlayer_TEDSYNⓒ_VER1.1`.
#[derive(Debug, Default)]
pub struct SamiAvDicPlayer;

const AVDIC_PLAYER_REPLACEMENT: &str = "<AVDicPlayer_TEDSYN\u{24C9}_VER1.1";

fn avdic_to_sami_text(lines: &[String]) -> String {
    let all = lines.join(NEWLINE);
    let mut out = String::with_capacity(all.len());
    let mut pos = 0usize;
    while let Some(found) = all[pos..].find("<AVDicPlayer") {
        let found = pos + found;
        out.push_str(&all[pos..found]);
        out.push_str("<SYNC");
        // Skip the rest of the marker up to the next whitespace (mirrors the
        // C# regex `<AVDicPlayer[^\s]*`).
        let mut end = found + "<AVDicPlayer".len();
        while end < all.len() && !all.as_bytes()[end].is_ascii_whitespace() {
            end += 1;
        }
        pos = end;
    }
    out.push_str(&all[pos..]);
    out
}

impl SubtitleFormat for SamiAvDicPlayer {
    fn extension(&self) -> &str {
        "smi"
    }

    fn name(&self) -> &str {
        "SAMI AVDicPlayer"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let all = lines.join(NEWLINE);
        let has_avdic = all.contains("<AVDicPlayer");
        let lower = all.to_ascii_lowercase();
        let has_sync = crate::sami::Sami::has_usable_sync(&all, &lower);
        if !has_avdic && !has_sync {
            return false;
        }
        // Without an AVDicPlayer tag the text is not rewritten, so it has to be
        // SAMI as is: SamiModern (which accepts both forms) claims it first.
        if crate::sami::Sami::detects_any_form(lines) {
            return false;
        }
        let sami_lines: Vec<String> = split_lines(&avdic_to_sami_text(lines));
        let mut subtitle = Subtitle::empty();
        matches!(
            crate::sami::Sami.load_subtitle(&mut subtitle, &sami_lines, file_name),
            Ok(()) if !subtitle.paragraphs.is_empty()
        )
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        let sami_lines: Vec<String> = split_lines(&avdic_to_sami_text(lines));
        crate::sami::Sami.load_subtitle(subtitle, &sami_lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let sami_text = crate::sami::Sami.to_text(subtitle, title)?;
        Ok(sami_text.replace("<SYNC", AVDIC_PLAYER_REPLACEMENT))
    }
}

// ===========================================================================
// Idx - .idx "VobSub index file" (implemented, deliberately unregistered)
// ===========================================================================

/// VobSub index file (`.idx`) — "VobSub index file".
///
/// Implemented but **not registered**: `new Idx()` is commented out of the
/// active C# `AllSubtitleFormats` registry. A `.idx` file lists
/// `timestamp: HH:MM:SS:mmm, filepos: 000000000` lines plus non-timestamp
/// lines. Read/write.
///
/// # Documented difference
///
/// The writer emits `HH:MM:SS:mmm` (colons, 3-digit ms) so a round-trip
/// reproduces the input shape; the C# writer uses the default `TimeSpan` string
/// form (`HH:MM:SS.ffffff`), which is a different shape. Because the Rust
/// `SubtitleFormat` trait is stateless, the non-timestamp side-table that C#
/// keeps on the format instance is folded into each cue's text: the text
/// following a timestamp (up to the next timestamp) becomes that cue's text.
#[derive(Debug, Default)]
pub struct Idx;

impl Idx {
    fn parse_time(parts: &[&str]) -> Option<TimeCode> {
        if parts.len() != 4 {
            return None;
        }
        let hours: i64 = parts[0].trim().parse().ok()?;
        let minutes: i64 = parts[1].trim().parse().ok()?;
        let seconds: i64 = parts[2].trim().parse().ok()?;
        let millis: i64 = parts[3].trim().parse().ok()?;
        let total = hours
            .checked_mul(3_600_000)?
            .checked_add(minutes.checked_mul(60_000)?)?
            .checked_add(seconds.checked_mul(1_000)?)?
            .checked_add(millis)? as f64;
        Some(TimeCode::new(total))
    }

    fn format_time(time: &TimeCode) -> String {
        let total = time.total_milliseconds();
        let mut remaining = total as i64;
        if remaining < 0 {
            remaining = 0;
        }
        let hours = remaining / 3_600_000;
        remaining %= 3_600_000;
        let minutes = remaining / 60_000;
        remaining %= 60_000;
        let seconds = remaining / 1_000;
        let millis = remaining % 1_000;
        format!("{hours:02}:{minutes:02}:{seconds:02}:{millis:03}")
    }
}

impl SubtitleFormat for Idx {
    fn extension(&self) -> &str {
        "idx"
    }

    fn name(&self) -> &str {
        "VobSub index file"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0usize;
        for line in lines {
            if line.starts_with("timestamp: ") {
                count += 1;
                if count > 10 {
                    return true;
                }
            }
        }
        false
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        // Split lines into timestamp cues and the non-timestamp text that
        // follows each one.
        let mut cues: Vec<(TimeCode, Vec<String>)> = Vec::new();
        let mut current: Option<(TimeCode, Vec<String>)> = None;
        for line in lines {
            if let Some(rest) = line.strip_prefix("timestamp: ") {
                let rest = rest.trim();
                let comma = rest.find(',').unwrap_or(rest.len());
                let time_part = rest[..comma].trim();
                let parts: Vec<&str> = time_part.split(':').collect();
                if let Some(time) = Idx::parse_time(&parts) {
                    if let Some((previous_time, text)) = current.take() {
                        cues.push((previous_time, text));
                    }
                    current = Some((time, Vec::new()));
                }
            } else if let Some((_, text)) = current.as_mut() {
                text.push(line.clone());
            }
        }
        if let Some((time, text)) = current.take() {
            cues.push((time, text));
        }
        for (index, (start, text_lines)) in cues.iter().enumerate() {
            let end = cues
                .get(index + 1)
                .map(|(next_start, _)| *next_start)
                .unwrap_or_else(|| {
                    TimeCode::new(
                        start.total_milliseconds()
                            + optimal_display_milliseconds(&text_lines.join(NEWLINE), 14.7),
                    )
                });
            let text = text_lines.join(NEWLINE).trim().to_string();
            if text.is_empty() {
                continue;
            }
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text, *start, end));
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no timestamp cues were found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        for (index, p) in subtitle.paragraphs.iter().enumerate() {
            let start = Idx::format_time(&p.start_time);
            // The non-timestamp text that followed this timestamp in the source
            // is carried in the cue's text.
            let text = &p.text;
            if index > 0 {
                out.push_str(NEWLINE);
            }
            out.push_str(&format!("timestamp: {start}, filepos: {index:09}"));
            if !text.is_empty() {
                out.push_str(NEWLINE);
                out.push_str(text);
            }
        }
        Ok(out.trim().to_string())
    }
}

// ===========================================================================
// Smil30 - .xml "SMIL 3.0" (implemented, deliberately unregistered)
// ===========================================================================

/// SMIL 3.0 (`.xml`) — "SMIL 3.0".
///
/// Implemented but **not registered**: `new Smil30()` is commented out of the
/// active C# `AllSubtitleFormats` registry. A SMIL 3.0 document carries cues as
/// `<par><text src="..."><audio clipBegin="..." clipEnd="..."/>` elements.
/// Read/write.
///
/// # Documented difference
///
/// Times are written as `HH:MM:SS.mmm` and read back with the C# splitter on
/// `;`, `:`, `.` and `,`. Audio source is fixed to `audio.mp3` and text source
/// to `text.xhtml#paraN` as in the C# reference.
#[derive(Debug, Default)]
pub struct Smil30;

const SMIL_NS: &str = "http://www.w3.org/ns/SMIL";

fn smil_parse_time(s: &str) -> Option<f64> {
    // C#: split on ';', ':', '.', ',' and use the four-part decoder.
    let parts: Vec<&str> = s
        .split([';', ':', '.', ','])
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: f64 = parts[0].parse().ok()?;
    let minutes: f64 = parts[1].parse().ok()?;
    let seconds: f64 = parts[2].parse().ok()?;
    let frames: f64 = parts[3].parse().ok()?;
    Some(hours * 3_600_000.0 + minutes * 60_000.0 + seconds * 1_000.0 + frames)
}

impl SubtitleFormat for Smil30 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "SMIL 3.0"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        let all = lines.join(NEWLINE);
        let lower = all.to_ascii_lowercase();
        file_name.to_ascii_lowercase().ends_with(".xml")
            && lower.contains("<smil")
            && lower.contains("</smil>")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join(NEWLINE);
        let lower = all.to_ascii_lowercase();
        if !lower.contains("<smil") || !lower.contains("</smil>") {
            return Err(FormatError::LoadFailed(
                "not a SMIL 3.0 document".to_string(),
            ));
        }
        subtitle.paragraphs.clear();
        // Find each <par ...> ... </par> block, then the <text> and <audio>
        // inside it.
        let mut pos = 0usize;
        while let Some(par_start) = find_open_tag(&all, pos, "par") {
            let Some(par_tag_end) = find_tag_end(&all, par_start) else {
                break;
            };
            let Some(par_close) = find_close_tag(&all, par_tag_end + 1, "par") else {
                break;
            };
            let block = &all[par_tag_end + 1..par_close];
            let text = extract_smil_child(block, "text");
            let audio_block = extract_smil_first_child(block, "audio");
            let start = audio_block
                .as_deref()
                .and_then(|b| attribute(b, "clipBegin"))
                .and_then(smil_parse_time);
            let end = audio_block
                .as_deref()
                .and_then(|b| attribute(b, "clipEnd"))
                .and_then(smil_parse_time);
            let text = decode_html_entities(&text);
            if let (Some(start), Some(end)) = (start, end)
                && !text.is_empty()
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text,
                    TimeCode::new(start),
                    TimeCode::new(end),
                ));
            }
            pos = par_close + 1;
        }
        renumber(subtitle);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no <par> cues were found".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str(&format!(
            "<smil xmlns=\"{SMIL_NS}\" xmlns:epub=\"http://www.idpf.org/2007/ops\" version=\"3.0\">\n<head>\n<title>{}</title>\n</head>\n<body>\n",
            title.replace('&', "&amp;").replace('<', "&lt;")
        ));
        for (count, p) in subtitle.paragraphs.iter().enumerate() {
            let n = count + 1;
            let start = format_time_code_smil(&p.start_time);
            let end = format_time_code_smil(&p.end_time);
            let text = p
                .text
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            out.push_str(&format!(
                "<par>\n  <text src=\"text.xhtml#para{n}\">{text}</text>\n  <audio clipBegin=\"{start}\" clipEnd=\"{end}\" src=\"audio.mp3\"/>\n</par>\n"
            ));
        }
        out.push_str("</body>\n</smil>");
        Ok(out)
    }
}

/// Inner text of the first direct child element named `name` within `block`.
fn extract_smil_child(block: &str, name: &str) -> String {
    let Some(start) = find_open_tag(block, 0, name) else {
        return String::new();
    };
    let Some(tag_end) = find_tag_end(block, start) else {
        return String::new();
    };
    let Some(close) = find_close_tag(block, tag_end + 1, name) else {
        return String::new();
    };
    block[tag_end + 1..close].to_string()
}

/// The opening tag slice of the first direct child element named `name`.
fn extract_smil_first_child(block: &str, name: &str) -> Option<String> {
    let start = find_open_tag(block, 0, name)?;
    let tag_end = find_tag_end(block, start)?;
    Some(block[start..=tag_end].to_string())
}

fn format_time_code_smil(time: &TimeCode) -> String {
    let total = time.total_milliseconds() as i64;
    let mut remaining = total.max(0);
    let hours = remaining / 3_600_000;
    remaining %= 3_600_000;
    let minutes = remaining / 60_000;
    remaining %= 60_000;
    let seconds = remaining / 1_000;
    let millis = remaining % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    // --- FinalDraftTemplate2 ---

    const FDX: &str = "<?xml version=\"1.0\"?>\n<FinalDraft>\n<Content>\n<Paragraph Type=\"Character\">\n<Text>HERO</Text>\n</Paragraph>\n<Paragraph Type=\"Dialogue\">\n<Text>Hello world</Text>\n</Paragraph>\n<Paragraph Type=\"Parenthetical\">\n<Text>(whispering)</Text>\n</Paragraph>\n<Paragraph Type=\"Scene\">\n<Text>ignored</Text>\n</Paragraph>\n</Content>\n</FinalDraft>";

    #[test]
    fn final_draft_template2_detection_positive_negative() {
        let fmt = FinalDraftTemplate2::default();
        assert!(fmt.is_mine(&lines(FDX), "a.fdx"));
        assert!(!fmt.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi\n"), "a.srt"));
        assert!(!fmt.is_mine(&lines("<html><body>nope</body></html>"), "a.fdx"));
    }

    #[test]
    fn final_draft_template2_loads_character_and_dialogue() {
        let fmt = FinalDraftTemplate2::default();
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(FDX), "a.fdx").unwrap();
        // Only the active paragraph types (Dialogue, Parenthetical) become
        // cues; Character sets the actor and Scene is ignored.
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        assert_eq!(sub.paragraphs[0].actor, "HERO");
        assert_eq!(sub.paragraphs[1].text, "(whispering)");
        assert_eq!(sub.paragraphs[1].actor, "HERO");
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn final_draft_template2_round_trip_and_strips_contd() {
        let fmt = FinalDraftTemplate2::default();
        let contd = "<?xml version=\"1.0\"?>\n<FinalDraft><Content>\n<Paragraph Type=\"Character\"><Text>Bob (CONT'D)</Text></Paragraph>\n<Paragraph Type=\"Dialogue\"><Text>Hi there</Text></Paragraph>\n</Content></FinalDraft>";
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(contd), "a.fdx").unwrap();
        assert_eq!(sub.paragraphs[0].actor, "BOB");
        let written = fmt.to_text(&sub, "t".to_string()).unwrap();
        // C# `ToText` writes plain text lines separated by blank lines, not an
        // XML document, so its own writer output is not a valid `.fdx` load.
        assert_eq!(written, "Hi there");
    }

    #[test]
    fn final_draft_template2_auto_break_splits_long_line() {
        let fmt = FinalDraftTemplate2::default();
        let long = "<?xml version=\"1.0\"?>\n<FinalDraft><Content>\n<Paragraph Type=\"Dialogue\"><Text>This is a quite long line that should break near the middle</Text></Paragraph>\n</Content></FinalDraft>";
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(long), "a.fdx").unwrap();
        // Over 43 chars after trim -> split into two lines.
        assert!(sub.paragraphs[0].text.contains('\n'));
    }

    #[test]
    fn final_draft_template2_rejects_non_fdx() {
        let fmt = FinalDraftTemplate2::default();
        let mut sub = Subtitle::empty();
        let err = fmt
            .load_subtitle(&mut sub, &lines("<html>nope</html>"), "a.fdx")
            .unwrap_err();
        assert!(err.to_string().contains("not a Final Draft"));
    }

    // --- VideoCdDat ---

    fn vcd_segment_with_record(start: i32, end: i32, text: &str, y: u32) -> Vec<u8> {
        // Build one 2048-byte segment with a single record.
        let mut seg = vec![0u8; VCD_SEGMENT];
        let mut i = 0usize;
        // firstTimeIn / lastTimeOut (unused)
        seg[i..i + 4].copy_from_slice(&0i32.to_be_bytes());
        i += 4;
        seg[i..i + 4].copy_from_slice(&0i32.to_be_bytes());
        i += 4;
        // zeroByte
        seg[i] = 0;
        i += 1;
        // multipleLineFlag
        seg[i] = 0;
        i += 1;
        // xPosition
        seg[i..i + 2].copy_from_slice(&0u16.to_be_bytes());
        i += 2;
        // yPosition
        seg[i..i + 2].copy_from_slice(&(y as u16).to_be_bytes());
        i += 2;
        // startTime
        seg[i..i + 4].copy_from_slice(&start.to_be_bytes());
        i += 4;
        // endTime
        seg[i..i + 4].copy_from_slice(&end.to_be_bytes());
        i += 4;
        let text_bytes: Vec<u8> = text
            .chars()
            .map(|c| if (c as u32) <= 0xFF { c as u8 } else { b'?' })
            .collect();
        let text_len = text_bytes.len();
        // textLength
        seg[i..i + 2].copy_from_slice(&(text_len as u16).to_be_bytes());
        i += 2;
        // text
        seg[i..i + text_len].copy_from_slice(&text_bytes);
        i += text_len;
        // trailing byte (non-zero: a zero here is padding and C# drops the
        // byte before it from the text span)
        seg[i] = 1;
        seg
    }

    #[test]
    fn video_cd_dat_detection_positive_negative() {
        let fmt = VideoCdDat;
        let seg = vcd_segment_with_record(22500, 45000, "Hello", 100);
        assert!(fmt.is_mine_bytes(&seg, "movie.dat"));
        assert!(fmt.is_mine_bytes(&seg, "MOVIE.DAT"));
        assert!(!fmt.is_mine_bytes(&seg, "movie.txt"));
        assert!(!fmt.is_mine_bytes(&seg, ""));
        assert!(!fmt.is_mine_bytes(b"not a dat", "x.dat"));
    }

    #[test]
    fn video_cd_dat_loads_records_and_an8_prefix() {
        let fmt = VideoCdDat;
        let seg1 = vcd_segment_with_record(22500, 45000, "First", 100); // y<=200 -> {\an8}
        let seg2 = vcd_segment_with_record(90000, 112500, "Second", 250); // y>200 -> no prefix
        let mut bytes = seg1;
        bytes.extend_from_slice(&seg2);
        let mut sub = Subtitle::empty();
        fmt.load_subtitle_bytes(&mut sub, &bytes, "movie.dat")
            .unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "{\\an8}First");
        assert!((sub.paragraphs[0].start_time.total_milliseconds() - 1000.0).abs() < 1e-9);
        assert!((sub.paragraphs[0].end_time.total_milliseconds() - 2000.0).abs() < 1e-9);
        assert_eq!(sub.paragraphs[1].text, "Second");
        assert!((sub.paragraphs[1].start_time.total_milliseconds() - 4000.0).abs() < 1e-9);
        assert_eq!(sub.paragraphs[1].number, 2);
    }

    #[test]
    fn video_cd_dat_merges_same_start_and_removes_empty() {
        let fmt = VideoCdDat;
        let seg1 = vcd_segment_with_record(22500, 45000, "A", 250);
        let seg2 = vcd_segment_with_record(22500, 67500, "B", 250); // same start -> merge
        let mut bytes = seg1;
        bytes.extend_from_slice(&seg2);
        let mut sub = Subtitle::empty();
        fmt.load_subtitle_bytes(&mut sub, &bytes, "movie.dat")
            .unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "A\nB");
        assert!((sub.paragraphs[0].end_time.total_milliseconds() - 3000.0).abs() < 1e-9);
    }

    #[test]
    fn video_cd_dat_refuses_write() {
        let result = VideoCdDat.to_bytes(&Subtitle::empty());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    // --- SamiModern ---

    const SAMI_MODERN: &str = "<SAMI><BODY>\n<SYNC Start=1000><P Class=ENCC>One</P>\n<SYNC Start=2000><P Class=ENCC>&nbsp;\n</BODY></SAMI>";

    #[test]
    fn sami_modern_delegates_to_sami_and_has_own_name() {
        let fmt = SamiModern;
        assert_eq!(fmt.name(), "SAMI modern");
        assert_eq!(fmt.extension(), "smi");
        assert!(fmt.is_mine(&lines(SAMI_MODERN), "a.smi"));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(SAMI_MODERN), "a.smi")
            .unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "One");
    }

    // --- SamiAvDicPlayer ---

    const AVDIC: &str = "<SAMI><BODY>\n<AVDicPlayer_TEDSYN\u{24C9}_VER1.1 Start=1000><P>Hello</P>\n<AVDicPlayer_TEDSYN\u{24C9}_VER1.1 Start=2000><P>&nbsp;\n</BODY></SAMI>";

    #[test]
    fn sami_avdic_player_rewrites_marker_and_detects() {
        let fmt = SamiAvDicPlayer;
        assert_eq!(fmt.name(), "SAMI AVDicPlayer");
        assert!(fmt.is_mine(&lines(AVDIC), "a.smi"));
        // Plain SAMI (no AVDicPlayer) is claimed by SamiModern, not this one.
        assert!(!fmt.is_mine(&lines(SAMI_MODERN), "a.smi"));
        // AVDicPlayer marker present but no usable sync -> not mine.
        assert!(!fmt.is_mine(
            &lines("<SAMI><BODY><AVDicPlayer_XYZ>no sync</BODY></SAMI>"),
            "a.smi"
        ));
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(AVDIC), "a.smi").unwrap();
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");
    }

    #[test]
    fn sami_avdic_player_writer_restores_marker() {
        let fmt = SamiAvDicPlayer;
        let mut sub = Subtitle::empty();
        sub.paragraphs.push(Paragraph::new(
            1,
            "Hi",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = fmt.to_text(&sub, "t".to_string()).unwrap();
        assert!(written.contains("<AVDicPlayer_TEDSYN\u{24C9}_VER1.1 Start=1000>"));
        assert!(!written.contains("<SYNC Start=1000>"));
    }

    // --- Idx ---

    const IDX_SRC: &str = "timestamp: 00:00:01:401, filepos: 000000000\nFirst line\nsecond line\ntimestamp: 00:00:03:200, filepos: 000000001\nThird cue\n";

    #[test]
    fn idx_detection_positive_negative() {
        let fmt = Idx;
        // C# `IsMine` requires more than 10 timestamp lines.
        assert!(!fmt.is_mine(&lines(IDX_SRC), "a.idx"));
        let mut few = "timestamp: 00:00:01:000, filepos: 0\n".to_string();
        for _ in 0..10 {
            few.push_str("timestamp: 00:00:01:000, filepos: 0\n");
        }
        // 11 total -> true
        let total = few.lines().count();
        assert!(total >= 11);
        assert!(fmt.is_mine(&lines(&few), "a.idx"));
        assert!(!fmt.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi\n"), "a.idx"));
    }

    #[test]
    fn idx_loads_cues_and_text() {
        let fmt = Idx;
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(IDX_SRC), "a.idx")
            .unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "First line\nsecond line");
        assert!((sub.paragraphs[0].start_time.total_milliseconds() - 1401.0).abs() < 1e-9);
        assert!((sub.paragraphs[0].end_time.total_milliseconds() - 3200.0).abs() < 1e-9);
        assert_eq!(sub.paragraphs[1].text, "Third cue");
        assert!((sub.paragraphs[1].start_time.total_milliseconds() - 3200.0).abs() < 1e-9);
    }

    #[test]
    fn idx_round_trip_writes_colon_timestamps() {
        let fmt = Idx;
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(IDX_SRC), "a.idx")
            .unwrap();
        let written = fmt.to_text(&sub, "t".to_string()).unwrap();
        assert!(written.contains("timestamp: 00:00:01:401,"));
        assert!(written.contains("timestamp: 00:00:03:200,"));
        assert!(written.contains("First line"));
    }

    #[test]
    fn idx_rejects_no_timestamps() {
        let fmt = Idx;
        let mut sub = Subtitle::empty();
        let err = fmt
            .load_subtitle(&mut sub, &lines("just some text\nno timestamps"), "a.idx")
            .unwrap_err();
        assert!(err.to_string().contains("no timestamp"));
    }

    // --- Smil30 ---

    const SMIL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<smil xmlns=\"http://www.w3.org/ns/SMIL\" version=\"3.0\"><body>\n<par>\n  <text src=\"text.xhtml#para1\">Hello world</text>\n  <audio clipBegin=\"00:00:01.000\" clipEnd=\"00:00:03.000\" src=\"audio.mp3\"/>\n</par>\n<par>\n  <text src=\"text.xhtml#para2\">Second &amp; last</text>\n  <audio clipBegin=\"00:00:03.000\" clipEnd=\"00:00:05.500\" src=\"audio.mp3\"/>\n</par>\n</body>\n</smil>";

    #[test]
    fn smil30_detection_positive_negative() {
        let fmt = Smil30;
        assert!(fmt.is_mine(&lines(SMIL), "a.xml"));
        assert!(!fmt.is_mine(&lines(SMIL), "a.txt"));
        assert!(!fmt.is_mine(&lines("<html><body>no smil</body></html>"), "a.xml"));
    }

    #[test]
    fn smil30_loads_par_cues() {
        let fmt = Smil30;
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(SMIL), "a.xml").unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        assert!((sub.paragraphs[0].start_time.total_milliseconds() - 1000.0).abs() < 1e-9);
        assert!((sub.paragraphs[0].end_time.total_milliseconds() - 3000.0).abs() < 1e-9);
        assert_eq!(sub.paragraphs[1].text, "Second & last");
        assert!((sub.paragraphs[1].end_time.total_milliseconds() - 5500.0).abs() < 1e-9);
    }

    #[test]
    fn smil30_round_trip_writes_smil() {
        let fmt = Smil30;
        let mut sub = Subtitle::empty();
        fmt.load_subtitle(&mut sub, &lines(SMIL), "a.xml").unwrap();
        let written = fmt.to_text(&sub, "Title".to_string()).unwrap();
        assert!(written.contains("<smil xmlns=\"http://www.w3.org/ns/SMIL\""));
        assert!(written.contains("<title>Title</title>"));
        assert!(written.contains("clipBegin=\"00:00:01.000\""));
        assert!(written.contains("text.xhtml#para1"));
        let mut again = Subtitle::empty();
        fmt.load_subtitle(&mut again, &split_lines(&written), "a.xml")
            .unwrap();
        assert_eq!(again.paragraphs.len(), 2);
    }

    #[test]
    fn smil30_rejects_non_smil() {
        let fmt = Smil30;
        let mut sub = Subtitle::empty();
        let err = fmt
            .load_subtitle(&mut sub, &lines("<tt>nope</tt>"), "a.xml")
            .unwrap_err();
        assert!(err.to_string().contains("not a SMIL"));
    }
}
