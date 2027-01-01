//! Adobe Encore (`.txt`) reader/writer family.
//!
//! Six C# identifiers share the same line-oriented idea and differ in the
//! separators and the line-break marker:
//!
//! | C# identifier | cue line |
//! |---|---|
//! | `AdobeEncore` | `hh:mm:ss:ff hh:mm:ss:ff text` |
//! | `AdobeEncoreLineTabNewLine` | `0000 hh:mm:ss:ff hh:mm:ss:ff<TAB>text` |
//! | `AdobeEncoreLineTabs` | `0000<TAB>hh:mm:ss:ff<TAB>hh:mm:ss:ff<TAB>text` |
//! | `AdobeEncoreTabs` | `hh:mm:ss:ff<TAB>hh:mm:ss:ff<TAB>text` |
//! | `AdobeEncoreWithLineNumbers` | `1 hh:mm:ss:ff hh:mm:ss:ff text` |
//! | `AdobeEncoreWithLineNumbersNtsc` | `1 hh;mm;ss;ff hh;mm;ss;ff text` |
//!
//! Times are frames at the C# default 23.976 rate. The writer follows
//! `TimeCode.ToHHMMSSFF`: a frame count that rounds up to the frame rate
//! carries into the next second, and the loader uses the matching
//! `FramesToMillisecondsMax999`. The NTSC variant writes `;` separators and,
//! like its C# writer, clamps the frame field instead of carrying. The crate
//! has no project-wide frame-rate setting (D-051), so a caller that needs
//! another rate passes it per instance through
//! [`AdobeEncore::new_with_frame_rate`]; a non-positive or non-finite value
//! falls back to 23.976.
//!
//! # Documented differences
//!
//! - `AdobeEncoreLineTabNewLine` rebalances a cue with more than two lines
//!   through the C# `Utilities.AutoBreakLineMoreThanTwoLines` port, using
//!   the C# defaults `SubtitleLineMaximumLength` (43) and
//!   `MergeLinesShorterThan` (33). Two-line cues keep the author's line
//!   breaks; three or more lines are merged and re-split so no line exceeds
//!   the maximum, a word longer than the maximum getting a line of its own.
//!   When the merged text fits one or two lines, the port uses the same
//!   balanced partition as the C# `TextPartition` rather than the editor's
//!   `TextSplit` heuristics (and without the editor's `AutoBreakDashEarly`
//!   split inside short cues); the minimum-line budget and length cap match.
//!   The language passed to the port is empty rather than auto-detected, so
//!   the French spacing rule does not fire.
//! - The C# reader repairs an odd `@Italic@` sequence through
//!   `HtmlUtil.FixInvalidItalicTags`. The port alternates the marker into
//!   `<i>`/`</i>` and passes the result to
//!   `crate::scc_html::fix_invalid_italic_tags`.
//! - `AdobeEncoreWithLineNumbers` rejects the C# `UnknownSubtitle66` shape
//!   (a duration column instead of cue text) by matching that shape directly
//!   rather than constructing the other format.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at, remove_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`, used by every variant.
const FRAME_RATE: f64 = 23.976;

/// A cue parsed but not yet added to the subtitle.
type PendingCue = (f64, f64, String);

/// One of the six Adobe Encore line layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdobeEncoreVariant {
    /// `hh:mm:ss:ff hh:mm:ss:ff text`, continuation lines below the cue.
    Standard,
    /// Four-digit index, space-separated times, tab before the text.
    LineTabNewLine,
    /// Four-digit index and tab-separated fields; `//` is a line break.
    LineTabs,
    /// Tab-separated times; a carriage return is a line break.
    Tabs,
    /// Cue number before space-separated times.
    WithLineNumbers,
    /// Cue number and semicolon-separated NTSC times.
    WithLineNumbersNtsc,
}

impl AdobeEncoreVariant {
    /// Every variant, in registry order.
    pub const ALL: [Self; 6] = [
        Self::Standard,
        Self::LineTabNewLine,
        Self::LineTabs,
        Self::Tabs,
        Self::WithLineNumbers,
        Self::WithLineNumbersNtsc,
    ];

    /// The C# `SubtitleFormat.Name` for this layout.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Standard => "Adobe Encore",
            Self::LineTabNewLine => "Adobe Encore (line#/tabs/n)",
            Self::LineTabs => "Adobe Encore (line/tabs)",
            Self::Tabs => "Adobe Encore (tabs)",
            Self::WithLineNumbers => "Adobe Encore w. line#",
            Self::WithLineNumbersNtsc => "Adobe Encore NTSC",
        }
    }
}

/// An Adobe Encore text format.
#[derive(Debug)]
pub struct AdobeEncore {
    variant: AdobeEncoreVariant,
    frame_rate: f64,
}

impl AdobeEncore {
    /// Construct one of the family's variants with the C# default 23.976 fps.
    pub const fn new(variant: AdobeEncoreVariant) -> Self {
        Self {
            variant,
            frame_rate: FRAME_RATE,
        }
    }

    /// Construct with a custom frame rate (e.g. 25.0, 29.97); a
    /// non-positive or non-finite value falls back to 23.976.
    pub fn new_with_frame_rate(variant: AdobeEncoreVariant, frame_rate: f64) -> Self {
        let frame_rate = if frame_rate.is_finite() && frame_rate > 0.0 {
            frame_rate
        } else {
            FRAME_RATE
        };
        Self {
            variant,
            frame_rate,
        }
    }

    /// Parse one cue line for this variant.
    fn parse_cue(&self, line: &str) -> Option<(f64, f64, String)> {
        match self.variant {
            AdobeEncoreVariant::Standard => parse_space_cue(line, ':', self.frame_rate),
            AdobeEncoreVariant::LineTabNewLine => parse_line_tab_new_line(line, self.frame_rate),
            AdobeEncoreVariant::LineTabs => parse_line_tabs(line, self.frame_rate),
            AdobeEncoreVariant::Tabs => parse_tab_cue(line, self.frame_rate),
            AdobeEncoreVariant::WithLineNumbers => parse_numbered_cue(line, ':', self.frame_rate),
            AdobeEncoreVariant::WithLineNumbersNtsc => {
                parse_numbered_cue(line, ';', self.frame_rate)
            }
        }
    }

    /// Apply one non-cue line to the pending cue.
    fn load_continuation_line(
        &self,
        line: &str,
        current: &mut Option<PendingCue>,
        errors: &mut usize,
    ) {
        match self.variant {
            AdobeEncoreVariant::Standard
            | AdobeEncoreVariant::WithLineNumbers
            | AdobeEncoreVariant::WithLineNumbersNtsc => {
                self.load_standard_continuation(line, current, errors);
            }
            AdobeEncoreVariant::Tabs => {
                self.load_tab_continuation(line, current, errors);
            }
            AdobeEncoreVariant::LineTabs => {
                self.load_line_tabs_continuation(line, current, errors);
            }
            AdobeEncoreVariant::LineTabNewLine => {
                self.load_line_tab_new_line_continuation(line, current, errors);
            }
        }
    }

    /// Append a continuation to the standard and numbered layouts.
    fn load_standard_continuation(
        &self,
        line: &str,
        current: &mut Option<PendingCue>,
        errors: &mut usize,
    ) {
        if line.trim().is_empty() {
            return;
        }
        match current.as_mut() {
            Some((_, _, text)) => append_continuation(text, line),
            None => *errors += 1,
        }
    }

    /// Append a continuation to the tab-separated layout, which permits at
    /// most four lines of text.
    fn load_tab_continuation(
        &self,
        line: &str,
        current: &mut Option<PendingCue>,
        errors: &mut usize,
    ) {
        if line.trim().is_empty() {
            return;
        }
        match current.as_mut() {
            Some((_, _, text)) if text.lines().count() < 5 => {
                append_continuation(text, line);
                *text = text.trim().to_string();
            }
            _ => *errors += 1,
        }
    }

    /// Reject text below a cue in the line-and-tabs layout.
    fn load_line_tabs_continuation(
        &self,
        line: &str,
        current: &mut Option<PendingCue>,
        errors: &mut usize,
    ) {
        if !line.trim().is_empty() && current.is_some() {
            *errors += 1;
        }
    }

    /// Apply the indented continuation used by the line-and-newline layout.
    fn load_line_tab_new_line_continuation(
        &self,
        line: &str,
        current: &mut Option<PendingCue>,
        errors: &mut usize,
    ) {
        if matches!(line, "\t\t\t" | "\t\t\t\t" | "\t\t\t\t\t") {
            return;
        }
        if line.starts_with("\t\t\t\t") {
            if let Some((_, _, text)) = current.as_mut()
                && text.encode_utf16().count() < 200
            {
                append_continuation(text, line.trim());
                *text = text.trim().to_string();
            }
        } else if !line.trim().is_empty() && current.is_some() {
            *errors += 1;
        }
    }

    /// The cue shape this variant detects.
    fn has_cue(&self, lines: &[String]) -> bool {
        lines.iter().any(|line| {
            self.parse_cue(line.strip_prefix('\u{feff}').unwrap_or(line))
                .is_some()
        })
    }

    /// The writer body for one cue, including its trailing line break.
    fn write_cue(&self, output: &mut String, index: usize, paragraph: &Paragraph) {
        let text = normalized_text(&paragraph.text);
        match self.variant {
            AdobeEncoreVariant::Standard => {
                output.push_str(&format_clock(&paragraph.start_time, self.frame_rate));
                output.push(' ');
                output.push_str(&format_clock(&paragraph.end_time, self.frame_rate));
                output.push(' ');
                output.push_str(&remove_html_tags(&text, true));
            }
            AdobeEncoreVariant::LineTabNewLine => {
                let text = remove_html_tags(&italic_markers(&text), true);
                let text = if count_char(&text, '\n') > 1 {
                    auto_break_line_more_than_two_lines(
                        &text,
                        SUBTITLE_LINE_MAX_LENGTH,
                        MERGE_LINES_SHORTER_THAN,
                        AUTO_BREAK_LANGUAGE,
                    )
                } else {
                    text
                };
                let text = text.replace('\n', "\n\t\t\t\t");
                output.push_str(&format!(
                    "{:04} {} {}\t{}",
                    index + 1,
                    format_clock(&paragraph.start_time, self.frame_rate),
                    format_clock(&paragraph.end_time, self.frame_rate),
                    text
                ));
            }
            AdobeEncoreVariant::LineTabs => {
                let text = italic_markers(&text).replace('\n', "//");
                output.push_str(&format!(
                    "{:04}\t{}\t{}\t{}",
                    index + 1,
                    format_clock(&paragraph.start_time, self.frame_rate),
                    format_clock(&paragraph.end_time, self.frame_rate),
                    remove_html_tags(&text, true)
                ));
            }
            AdobeEncoreVariant::Tabs => {
                let text = remove_html_tags(&text, true).replace('\n', "\r");
                output.push_str(&format!(
                    "{}\t{}\t{}",
                    format_clock(&paragraph.start_time, self.frame_rate),
                    format_clock(&paragraph.end_time, self.frame_rate),
                    text
                ));
            }
            AdobeEncoreVariant::WithLineNumbers => {
                output.push_str(&format!(
                    "{} {} {} {}",
                    index + 1,
                    format_clock(&paragraph.start_time, self.frame_rate),
                    format_clock(&paragraph.end_time, self.frame_rate),
                    remove_html_tags(&text, true)
                ));
            }
            AdobeEncoreVariant::WithLineNumbersNtsc => {
                output.push_str(&format!(
                    "{} {} {} {}",
                    index + 1,
                    format_clock_ntsc(&paragraph.start_time, self.frame_rate),
                    format_clock_ntsc(&paragraph.end_time, self.frame_rate),
                    remove_html_tags(&text, true)
                ));
            }
        }
        output.push_str(NEWLINE);
    }

    /// Whether a line is one of the SON headers another Adobe tool writes.
    fn is_son_header(line: &str) -> bool {
        line.contains("SP_NUMBER\tSTART\tEND\tFILE_NAME")
            || line.contains("SP_NUMBER     START        END       FILE_NAME")
    }

    /// Whether a line has the C# `UnknownSubtitle66` shape:
    /// `number<space>start<space>end<space>mm:ss`.
    fn is_unknown_66(line: &str) -> bool {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != 4 {
            return false;
        }
        if fields[0].is_empty() || !fields[0].bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        if parse_clock(fields[1], ':', FRAME_RATE).is_none()
            || parse_clock(fields[2], ':', FRAME_RATE).is_none()
        {
            return false;
        }
        let mut duration = fields[3].split(':');
        let Some(minutes) = duration.next() else {
            return false;
        };
        let Some(seconds) = duration.next() else {
            return false;
        };
        duration.next().is_none()
            && !minutes.is_empty()
            && minutes.bytes().all(|byte| byte.is_ascii_digit())
            && seconds.len() == 2
            && seconds.bytes().all(|byte| byte.is_ascii_digit())
    }

    /// The standard layout's extra rejections from the C# `IsMine`.
    fn standard_is_mine(lines: &[String]) -> bool {
        let all = lines.join("\n");
        let mut cues = 0usize;
        let mut max_frames = 0u32;
        let mut seen_cue = false;
        let mut continuation = false;
        for line in lines {
            if let Some((_, _, _)) = parse_space_cue(line, ':', FRAME_RATE) {
                cues += 1;
                seen_cue = true;
                for range in [9..11, 21..23] {
                    if let Some(frames) = line.get(range).and_then(|value| value.parse().ok()) {
                        max_frames = max_frames.max(frames);
                    }
                }
            } else if seen_cue && !line.trim().is_empty() {
                continuation = true;
            }
        }
        if cues == 0 || all.contains("#INPOINT OUTPOINT PATH") {
            return false;
        }
        if !continuation && all.contains("//") {
            return false;
        }
        !(max_frames > 90 && !continuation)
    }
}

impl SubtitleFormat for AdobeEncore {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        self.variant.name()
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        match self.variant {
            AdobeEncoreVariant::Standard => Self::standard_is_mine(lines),
            AdobeEncoreVariant::LineTabNewLine | AdobeEncoreVariant::LineTabs => {
                !lines.iter().any(|line| Self::is_son_header(line)) && self.has_cue(lines)
            }
            AdobeEncoreVariant::WithLineNumbers => {
                let all = lines.join("\n");
                !all.contains("#INPOINT OUTPOINT PATH")
                    && !lines
                        .first()
                        .is_some_and(|line| line.starts_with("{\\rtf1"))
                    && !lines.iter().any(|line| Self::is_unknown_66(line))
                    && self.has_cue(lines)
            }
            AdobeEncoreVariant::WithLineNumbersNtsc => {
                !lines
                    .iter()
                    .any(|line| line.contains("#INPOINT OUTPOINT PATH"))
                    && self.has_cue(lines)
            }
            AdobeEncoreVariant::Tabs => self.has_cue(lines),
        }
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        let mut current: Option<PendingCue> = None;
        let mut errors = 0usize;

        for raw in lines {
            let line = raw.strip_prefix('\u{feff}').unwrap_or(raw);
            if let Some((start, end, text)) = self.parse_cue(line) {
                flush(&mut current, subtitle);
                current = Some((start, end, text));
                continue;
            }
            self.load_continuation_line(line, &mut current, &mut errors);
        }
        flush(&mut current, subtitle);

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not an Adobe Encore cue"
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            self.write_cue(&mut output, index, paragraph);
        }
        Ok(output)
    }
}

/// Append a continuation line to a pending cue.
fn append_continuation(text: &mut String, continuation: &str) {
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(continuation);
}

/// Add the queued cue to the subtitle and clear the queue.
fn flush(current: &mut Option<PendingCue>, subtitle: &mut Subtitle) {
    if let Some((start, end, text)) = current.take() {
        subtitle.paragraphs.push(Paragraph::new(
            0,
            text,
            TimeCode::new(start),
            TimeCode::new(end),
        ));
    }
}

/// Normalize the internal line-break forms before a writer chooses its own.
fn normalized_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Turn `<i>`/`</i>` into the `@Italic@` marker both marker-based writers use.
fn italic_markers(text: &str) -> String {
    text.replace("<i>", "@Italic@").replace("</i>", "@Italic@")
}

/// Turn alternating `@Italic@` markers back into `<i>`/`</i>` and run the
/// C# `HtmlUtil.FixInvalidItalicTags` repair on the result. The C# readers
/// only call this when the cue line contains at least one marker.
fn restore_italics(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    let mut open = false;
    while let Some(position) = rest.find("@Italic@") {
        output.push_str(&rest[..position]);
        output.push_str(if open { "</i>" } else { "<i>" });
        open = !open;
        rest = &rest[position + "@Italic@".len()..];
    }
    output.push_str(rest);
    crate::scc_html::fix_invalid_italic_tags(&output)
}

/// Exactly two ASCII digits.
fn parse_two(text: &str) -> Option<i64> {
    if text.len() != 2 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Parse `hh:mm:ss:ff`, `hh;mm;ss;ff` or another four-field clock.
fn parse_clock(text: &str, separator: char, frame_rate: f64) -> Option<f64> {
    let mut fields = text.split(separator);
    let hours = parse_two(fields.next()?)?;
    let minutes = parse_two(fields.next()?)?;
    let seconds = parse_two(fields.next()?)?;
    let frames = parse_two(fields.next()?)?;
    if fields.next().is_some() {
        return None;
    }
    let whole = hours * 3_600_000 + minutes * 60_000 + seconds * 1_000;
    Some(whole as f64 + frames_to_milliseconds_max_999_at(frames as f64, frame_rate))
}

/// `hh:mm:ss:ff hh:mm:ss:ff text` (the separator is `:` or `;`).
fn parse_space_cue(line: &str, separator: char, frame_rate: f64) -> Option<(f64, f64, String)> {
    let start_text = line.get(0..11)?;
    let end_text = line.get(12..23)?;
    if line.as_bytes().get(11) != Some(&b' ') || line.as_bytes().get(23) != Some(&b' ') {
        return None;
    }
    Some((
        parse_clock(start_text, separator, frame_rate)?,
        parse_clock(end_text, separator, frame_rate)?,
        line.get(24..).unwrap_or_default().trim().to_string(),
    ))
}

/// `hh:mm:ss:ff<TAB>hh:mm:ss:ff<TAB>text`.
fn parse_tab_cue(line: &str, frame_rate: f64) -> Option<(f64, f64, String)> {
    let start_text = line.get(0..11)?;
    let end_text = line.get(12..23)?;
    if line.as_bytes().get(11) != Some(&b'\t') || line.as_bytes().get(23) != Some(&b'\t') {
        return None;
    }
    Some((
        parse_clock(start_text, ':', frame_rate)?,
        parse_clock(end_text, ':', frame_rate)?,
        line.get(24..).unwrap_or_default().trim().to_string(),
    ))
}

/// `0000<TAB>hh:mm:ss:ff<TAB>hh:mm:ss:ff<TAB>text`.
///
/// The C# reader first replaces seven spaces with a tab, which is how some
/// exporters write the same row.
fn parse_line_tabs(line: &str, frame_rate: f64) -> Option<(f64, f64, String)> {
    let normalized = line.replace("       ", "\t");
    let bytes = normalized.as_bytes();
    if bytes.len() < 29
        || !bytes[0..4].iter().all(u8::is_ascii_digit)
        || bytes[4] != b'\t'
        || bytes[16] != b'\t'
        || bytes[28] != b'\t'
    {
        return None;
    }
    let start = parse_clock(normalized.get(5..16)?, ':', frame_rate)?;
    let end = parse_clock(normalized.get(17..28)?, ':', frame_rate)?;
    let mut text = normalized.get(29..).unwrap_or_default().trim().to_string();
    if !text.contains('\n') {
        text = text.replace("//", "\n");
    }
    if text.contains("@Italic@") {
        text = restore_italics(&text);
    }
    Some((start, end, text))
}

/// `0000 hh:mm:ss:ff hh:mm:ss:ff<TAB>text`.
fn parse_line_tab_new_line(line: &str, frame_rate: f64) -> Option<(f64, f64, String)> {
    let bytes = line.as_bytes();
    if bytes.len() < 29
        || !bytes[0..4].iter().all(u8::is_ascii_digit)
        || bytes[4] != b' '
        || bytes[16] != b' '
        || bytes[28] != b'\t'
    {
        return None;
    }
    let mut text = line.get(29..).unwrap_or_default().trim().to_string();
    if !text.contains('\n') {
        text = text.replace("//", "\n");
    }
    if text.contains("@Italic@") {
        text = restore_italics(&text);
    }
    Some((
        parse_clock(line.get(5..16)?, ':', frame_rate)?,
        parse_clock(line.get(17..28)?, ':', frame_rate)?,
        text,
    ))
}

/// `number<space>hh:mm:ss:ff<space>hh:mm:ss:ff<space>text`.
fn parse_numbered_cue(line: &str, separator: char, frame_rate: f64) -> Option<(f64, f64, String)> {
    let first_space = line.find(' ')?;
    if first_space == 0
        || !line[..first_space]
            .bytes()
            .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let start_text = line.get(first_space + 1..first_space + 12)?;
    let end_text = line.get(first_space + 13..first_space + 24)?;
    if line.as_bytes().get(first_space + 12) != Some(&b' ')
        || line.as_bytes().get(first_space + 24) != Some(&b' ')
    {
        return None;
    }
    Some((
        parse_clock(start_text, separator, frame_rate)?,
        parse_clock(end_text, separator, frame_rate)?,
        line.get(first_space + 25..)
            .unwrap_or_default()
            .trim()
            .to_string(),
    ))
}

/// Split a time code into whole hours, minutes, seconds and milliseconds.
fn split_clock(time: &TimeCode) -> (i64, i64, i64, f64) {
    // TimeCode.TimeSpan rounds to a tick before the components are read.
    let total = (time.total_milliseconds().max(0.0) * 10_000.0).round() / 10_000.0;
    let total = total.trunc();
    let hours = (total / 3_600_000.0) as i64;
    let minutes = ((total / 60_000.0) as i64) % 60;
    let seconds = ((total / 1_000.0) as i64) % 60;
    let milliseconds = total - ((total / 1_000.0) as i64) as f64 * 1_000.0;
    (hours, minutes, seconds, milliseconds)
}

/// The C# `ToHHMMSSFF` shape, including its carry into the next second.
fn format_clock(time: &TimeCode, frame_rate: f64) -> String {
    let (mut hours, mut minutes, mut seconds, milliseconds) = split_clock(time);
    let mut frames = (milliseconds / (1_000.0 / frame_rate)).round() as i64;
    if frames as f64 >= frame_rate - 0.001 {
        frames = 0;
        seconds += 1;
        if seconds == 60 {
            seconds = 0;
            minutes += 1;
            if minutes == 60 {
                minutes = 0;
                hours += 1;
            }
        }
    }
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// The NTSC writer: semicolons, and the frame field clamped at 23 rather than
/// carried (the C# `MillisecondsToFramesMaxFrameRate` call in that writer).
fn format_clock_ntsc(time: &TimeCode, frame_rate: f64) -> String {
    let (hours, minutes, seconds, milliseconds) = split_clock(time);
    let frames =
        ((milliseconds / (1_000.0 / frame_rate)).round() as i64).min((frame_rate - 0.01) as i64);
    format!("{hours:02};{minutes:02};{seconds:02};{frames:02}")
}

// ===== C# `Utilities.AutoBreakLineMoreThanTwoLines` port =====

/// C# `GeneralSettings.Default.SubtitleLineMaximumLength`.
const SUBTITLE_LINE_MAX_LENGTH: i32 = 43;
/// C# `GeneralSettings.Default.MergeLinesShorterThan`.
const MERGE_LINES_SHORTER_THAN: i32 = 33;
/// Stand-in for the C# detected language (only the French rule reads it).
const AUTO_BREAK_LANGUAGE: &str = "";

/// `Utilities.NoBreakCost`.
const NO_BREAK_COST: f64 = 1_000_000.0;
/// `Utilities.BreakBeforeDialogBonus`.
const BREAK_BEFORE_DIALOG_BONUS: f64 = 100.0;
/// `Utilities.BreakAfterSentenceEndBonus`.
const BREAK_AFTER_SENTENCE_END_BONUS: f64 = 50.0;
/// `Utilities.BreakAfterCommaBonus`.
const BREAK_AFTER_COMMA_BONUS: f64 = 20.0;

/// Count the occurrences of one character.
fn count_char(text: &str, c: char) -> usize {
    text.chars().filter(|ch| *ch == c).count()
}

/// Whether the ASCII-or-Unicode uppercase tag spelling C#
/// `HtmlUtil.FixUpperTags` lowercases starts at this byte offset.
fn starts_with_uppercase_tag(bytes: &[u8], index: usize) -> bool {
    let remaining = bytes.len() - index;
    if remaining < 3 {
        return false;
    }
    let c1 = bytes[index + 1];
    if c1 == b'I' || c1 == b'U' || c1 == b'B' {
        return bytes[index + 2] == b'>';
    }
    if c1 == b'F' {
        return remaining >= 5
            && bytes[index + 2] == b'O'
            && bytes[index + 3] == b'N'
            && bytes[index + 4] == b'T';
    }
    if c1 == b'/' && remaining >= 4 {
        let c2 = bytes[index + 2];
        if c2 == b'I' || c2 == b'U' || c2 == b'B' {
            return bytes[index + 3] == b'>';
        }
        if c2 == b'F' {
            return remaining >= 7
                && bytes[index + 3] == b'O'
                && bytes[index + 4] == b'N'
                && bytes[index + 5] == b'T'
                && bytes[index + 6] == b'>';
        }
    }
    false
}

/// Port of `HtmlUtil.FixUpperTags`: a single forward pass lowercasing the
/// uppercase tag spellings (`<I>`, `<FONT ...>`, `</I>`, ...) up to `>`.
fn fix_upper_tags(input: &str) -> String {
    if input.is_empty() || !input.contains('<') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut chars: Option<Vec<u8>> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' && starts_with_uppercase_tag(bytes, i) {
            let Some(end_idx) = input[i + 2..].find('>').map(|offset| i + 2 + offset) else {
                break;
            };
            let lower = input[i..end_idx].to_ascii_lowercase();
            let buffer = chars.get_or_insert_with(|| bytes.to_vec());
            buffer[i..end_idx].copy_from_slice(lower.as_bytes());
            i = end_idx + 1;
            continue;
        }
        i += 1;
    }
    match chars {
        Some(buffer) => String::from_utf8(buffer).unwrap_or_else(|_| input.to_string()),
        None => input.to_string(),
    }
}

/// Port of `Utilities.RemoveLineBreaks`.
fn remove_line_breaks(input: &str) -> String {
    let s = fix_upper_tags(input);
    if !s.contains('\n') {
        return s.trim().to_string();
    }
    let s = s
        .replace("</i> \n<i>", "\n")
        .replace("</i>\n <i>", "\n")
        .replace("</i>\n<i>", "\n")
        .replace("\n </i>", "</i>\n")
        .replace("\n </b>", "</b>\n")
        .replace("\n </u>", "</u>\n")
        .replace("\n </font>", "</font>\n")
        .replace(" \n</i>", "</i>\n")
        .replace(" \n</b>", "</b>\n")
        .replace(" \n</u>", "</u>\n")
        .replace(" \n</font>", "</font>\n")
        .replace("\n</i>", "</i>\n")
        .replace("\n</b>", "</b>\n")
        .replace("\n</u>", "</u>\n")
        .replace("\n</font>", "</font>\n");
    let mut s = s;
    while s.contains(" \n") {
        s = s.replace(" \n", "\n");
    }
    while s.contains("\n ") {
        s = s.replace("\n ", "\n");
    }
    s = s.replace('\n', " ");
    s.trim().to_string()
}

/// Port of `Utilities.CollapseSpaceRuns`.
fn collapse_space_runs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut previous_was_space = false;
    for ch in s.chars() {
        if ch == ' ' {
            if previous_was_space {
                continue;
            }
            previous_was_space = true;
        } else {
            previous_was_space = false;
        }
        out.push(ch);
    }
    out
}

/// Whether the characters at `offset` start one of the markup tags the C#
/// auto-break code extracts (`<font`, `</font`, `<u`, `</u`, `<b`,
/// `</b`, `<i`, `</i`, case-insensitively).
fn is_markup_tag_start(chars: &[char]) -> bool {
    if chars.first() != Some(&'<') {
        return false;
    }
    let mut probe = String::new();
    for &ch in &chars[..chars.len().min(6)] {
        probe.push(ch.to_ascii_lowercase());
    }
    ["<font", "</font", "<u", "</u", "<b", "</b", "<i", "</i"]
        .iter()
        .any(|prefix| probe.starts_with(prefix))
}

fn add_or_append_tag(tags: &mut Vec<(usize, String)>, index: usize, tag: String) {
    if let Some(entry) = tags.iter_mut().find(|(i, _)| *i == index) {
        entry.1.push_str(&tag);
    } else {
        tags.push((index, tag));
    }
}

/// Port of the tag-extraction loop in `AutoBreakLineMoreThanTwoLines` and
/// `AutoBreakLinePrivate`: markup tags are lifted out of the text and their
/// positions recorded so they can be reinserted at the same offsets.
fn extract_markup_tags(s: &str) -> (String, Vec<(usize, String)>) {
    let mut rest: Vec<char> = s.chars().collect();
    let mut kept: Vec<char> = Vec::new();
    let mut tags: Vec<(usize, String)> = Vec::new();
    let mut six = 0usize;
    while six < rest.len() {
        if rest[six] == '<'
            && is_markup_tag_start(&rest[six..])
            && let Some(offset) = rest[six + 1..].iter().position(|&ch| ch == '>')
        {
            let end = six + 1 + offset;
            let tag: String = rest[six..=end].iter().collect();
            add_or_append_tag(&mut tags, six, tag);
            rest.drain(six..=end);
            continue;
        }
        kept.push(rest[six]);
        six += 1;
    }
    (kept.into_iter().collect(), tags)
}

/// Port of `Utilities.ReInsertHtmlTags`.
fn reinsert_html_tags(input: &str, tags: &[(usize, String)]) -> String {
    if tags.is_empty() {
        return input.to_string();
    }
    let mut result: Vec<char> = Vec::new();
    let mut six = 0usize;
    for ch in input.chars() {
        if ch == '\n' || ch == '\r' {
            result.push(ch);
        } else {
            if let Some(tag) = tags.iter().find(|(index, _)| *index == six) {
                result.extend(tag.1.chars());
            }
            result.push(ch);
            six += 1;
        }
    }
    for i in 0..15usize {
        if let Some(tag) = tags.iter().find(|(index, _)| *index == six + i) {
            result.extend(tag.1.chars());
        }
    }
    result.into_iter().collect()
}

/// Port of `Utilities.ReInsertHtmlTagsAndCleanUp`.
fn reinsert_html_tags_and_cleanup(input: &str, tags: &[(usize, String)]) -> String {
    let s = reinsert_html_tags(input, tags);
    let s = s.replace(" \n", "\n");
    let s = s.replace("\n ", "\n");
    let mut s = s;
    for tag in ["</i>", "</b>", "</u>", "</font>"] {
        s = s.replace(&format!("\n{tag}"), &format!("{tag}\n"));
    }
    s.trim_end().to_string()
}

/// Port of the C# `CanBreak` without the `UseNoLineBreakAfter` lists.
fn can_break(chars: &[char], index: usize, language: &str) -> bool {
    if index >= chars.len() {
        return false;
    }
    let next = chars[index];
    if next != ' ' && next != '\r' && next != '\n' && next != '\t' {
        return false;
    }
    let head = &chars[..index];
    if head.ends_with(&['?', ' ', '-'])
        || head.ends_with(&['!', ' ', '-'])
        || head.ends_with(&['.', ' ', '-'])
    {
        return false;
    }
    if head.len() >= 4 {
        let suffix: String = head[head.len() - 4..].iter().collect();
        let lowercase = suffix.to_lowercase();
        if lowercase == " mr." || lowercase == " dr." {
            return false;
        }
    }
    !(next == ' '
        && language == "fr"
        && index + 1 < chars.len()
        && matches!(chars[index + 1], '?' | '!' | '.'))
}

/// Port of the C# `GetBreakCost`.
fn break_cost(chars: &[char], index: usize, language: &str) -> f64 {
    if !can_break(chars, index, language) {
        return NO_BREAK_COST;
    }
    if index + 2 < chars.len() && chars[index + 1] == '-' && chars[index + 2] == ' ' {
        return -BREAK_BEFORE_DIALOG_BONUS;
    }
    if index == 0 {
        return 0.0;
    }
    let mut i = index - 1;
    while i > 0 && matches!(chars[i], '"' | '\'' | '”' | '’' | '»' | ')' | ']' | '♪') {
        i -= 1;
    }
    match chars[i] {
        '.' | '?' | '!' | '…' | '。' | '؟' => -BREAK_AFTER_SENTENCE_END_BONUS,
        ',' | ';' | ':' | '،' | '、' => -BREAK_AFTER_COMMA_BONUS,
        _ => 0.0,
    }
}

/// Port of `TextPartition.Split`.
fn text_partition_split(
    text: &[char],
    parts: usize,
    max_length: i32,
    break_cost: &dyn Fn(usize) -> f64,
) -> Option<Vec<usize>> {
    if text.is_empty() || parts < 2 {
        return None;
    }
    let len = text.len();
    let mut boundaries: Vec<i64> = Vec::new();
    boundaries.push(-1);
    let mut i = 1;
    while i < len.saturating_sub(1) {
        if text[i] == ' ' && text[i - 1] != ' ' {
            boundaries.push(i as i64);
        }
        i += 1;
    }
    boundaries.push(len as i64);
    let last = boundaries.len() - 1;
    if last < parts {
        return None;
    }
    let mut costs = vec![0.0; last + 1];
    for i in 1..last {
        costs[i] = break_cost(boundaries[i] as usize);
    }
    let target = (len as f64 - (parts as f64 - 1.0)) / parts as f64;
    let mut best = vec![vec![f64::INFINITY; last + 1]; parts + 1];
    let mut from = vec![vec![0usize; last + 1]; parts + 1];
    best[0][0] = 0.0;
    for k in 1..=parts {
        let end_limit = last - (parts - k);
        let mut end = k;
        while end <= end_limit {
            let mut start: i64 = end as i64 - 1;
            loop {
                let length = boundaries[end] - boundaries[start as usize] - 1;
                if max_length > 0 && length > max_length as i64 && start < end as i64 - 1 {
                    break;
                }
                let previous = best[k - 1][start as usize];
                if !previous.is_infinite() {
                    let deviation = length as f64 - target;
                    let cost = previous + deviation * deviation + costs[end];
                    if cost < best[k][end] {
                        best[k][end] = cost;
                        from[k][end] = start as usize;
                    }
                }
                if start == k as i64 - 1 {
                    break;
                }
                start -= 1;
            }
            end += 1;
        }
    }
    if best[parts][last].is_infinite() {
        return None;
    }
    let mut result = vec![0usize; parts - 1];
    let mut boundary = last;
    for k in (2..=parts).rev() {
        boundary = from[k][boundary];
        result[k - 2] = boundaries[boundary] as usize;
    }
    Some(result)
}

/// Port of the joining half of C# `AutoBreakLinePrivate`: non-break spaces
/// are replaced, line breaks are removed, runs of spaces collapse and short
/// lines return early. The dialog/music guards, the `AutoBreakDashEarly`
/// branch and `TextSplit.AutoBreak` are not ported; the balanced
/// `TextPartition` split below stands in for them at this call site (which
/// only receives cues with more than two lines).
fn preprocess_auto_break(input: &str, merge_lines_shorter_than: i32) -> String {
    let text = input.replace('\u{00a0}', " ");
    if !(text.contains(' ') || text.contains('\n')) {
        return input.to_string();
    }
    let s = remove_line_breaks(&text);
    if s.contains("  ") {
        return collapse_space_runs(&s);
    }
    let count = s.chars().filter(|ch| !ch.is_control()).count();
    if count < merge_lines_shorter_than.max(0) as usize {
        return s;
    }
    s
}

/// Port of `Utilities.AutoBreakLineMoreThanTwoLines`.
fn auto_break_line_more_than_two_lines(
    text: &str,
    max_length: i32,
    merge_lines_shorter_than: i32,
    language: &str,
) -> String {
    if text.len() < 3 || !(text.contains(' ') || text.contains('\n')) {
        return text.to_string();
    }
    let s = preprocess_auto_break(text, merge_lines_shorter_than);
    if s.chars().count() <= max_length.max(0) as usize {
        return s;
    }
    let s = remove_line_breaks(text);
    let (s, tags) = extract_markup_tags(&s);
    let chars: Vec<char> = s.chars().collect();
    let word_count = s.split(' ').filter(|word| !word.is_empty()).count();
    if word_count == 0 {
        return text.to_string();
    }
    let minimum_lines = if max_length > 0 {
        std::cmp::max(
            2,
            (chars.len() + max_length as usize) / (max_length as usize + 1),
        )
    } else {
        2
    };
    let minimum_lines = minimum_lines.min(word_count);
    for number_of_lines in minimum_lines..=word_count {
        let cost = |index: usize| break_cost(&chars, index, language);
        if let Some(breaks) = text_partition_split(&chars, number_of_lines, max_length, &cost) {
            let mut result = String::new();
            let mut start = 0usize;
            for &break_index in &breaks {
                for &ch in &chars[start..=break_index] {
                    result.push(ch);
                }
                result.push('\n');
                start = break_index + 1;
            }
            for &ch in &chars[start..] {
                result.push(ch);
            }
            return reinsert_html_tags_and_cleanup(&result, &tags);
        }
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        for (index, (text, start, end)) in cues.iter().enumerate() {
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                *text,
                TimeCode::new(*start),
                TimeCode::new(*end),
            ));
        }
        subtitle
    }

    fn load(format: &AdobeEncore, text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines, "clip.txt")
            .expect("the writer's output loads");
        subtitle
    }

    #[test]
    fn every_variant_round_trips_unicode_and_timing() {
        for variant in AdobeEncoreVariant::ALL {
            let format = AdobeEncore::new(variant);
            let original = subtitle(&[
                ("Très bien\n第二行", 1_000.0, 3_000.0),
                ("مرحبا", 4_000.0, 6_500.0),
            ]);
            let text = format
                .to_text(&original, "clip".to_string())
                .expect("the cue writes");
            let reloaded = load(&format, &text);

            assert_eq!(reloaded.paragraphs.len(), 2, "{variant:?} wrote {text:?}");
            assert_eq!(
                reloaded.paragraphs[0].text, "Très bien\n第二行",
                "{variant:?}"
            );
            assert_eq!(reloaded.paragraphs[1].text, "مرحبا", "{variant:?}");
            assert_eq!(
                reloaded.paragraphs[0].start_time.total_milliseconds(),
                1_000.0,
                "{variant:?}"
            );
            assert_eq!(
                reloaded.paragraphs[0].end_time.total_milliseconds(),
                3_000.0,
                "{variant:?}"
            );
            assert_eq!(
                reloaded.paragraphs[1].end_time.total_milliseconds(),
                6_500.0,
                "{variant:?}"
            );
        }
    }

    #[test]
    fn every_variant_detects_its_own_output() {
        let original = subtitle(&[("hello", 1_000.0, 2_000.0)]);
        for variant in AdobeEncoreVariant::ALL {
            let format = AdobeEncore::new(variant);
            let text = format
                .to_text(&original, "clip".to_string())
                .expect("the cue writes");
            let lines = crate::text::split_lines(&text);
            assert!(format.is_mine(&lines, "clip.txt"), "{variant:?}: {text:?}");
        }
    }

    #[test]
    fn custom_frame_rate_parses_and_writes_frames_at_that_rate() {
        let format = AdobeEncore::new_with_frame_rate(AdobeEncoreVariant::Standard, 25.0);
        let mut parsed = Subtitle::empty();
        format
            .load_subtitle(
                &mut parsed,
                &crate::text::split_lines("00:00:01:10 00:00:02:00 Hi"),
                "clip.txt",
            )
            .unwrap();
        assert!((parsed.paragraphs[0].start_time.total_milliseconds() - 1_400.0).abs() < 0.01);

        let default = AdobeEncore::new(AdobeEncoreVariant::Standard);
        let mut parsed_default = Subtitle::empty();
        default
            .load_subtitle(
                &mut parsed_default,
                &crate::text::split_lines("00:00:01:10 00:00:02:00 Hi"),
                "clip.txt",
            )
            .unwrap();
        assert!(
            (parsed_default.paragraphs[0].start_time.total_milliseconds() - 1_417.0).abs() < 0.01
        );

        let original = subtitle(&[("hello", 1_500.0, 2_000.0)]);
        let written = format.to_text(&original, String::new()).unwrap();
        assert!(
            written.starts_with("00:00:01:13 00:00:02:00 hello"),
            "{written:?}"
        );
        assert_eq!(format_clock(&TimeCode::new(1_500.0), 25.0), "00:00:01:13");
        assert_eq!(
            format_clock_ntsc(&TimeCode::new(1_999.0), 29.97),
            "00;00;01;29"
        );
    }

    #[test]
    fn non_positive_frame_rate_falls_back_to_default() {
        for invalid in [0.0, -25.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                AdobeEncore::new_with_frame_rate(AdobeEncoreVariant::Standard, invalid).frame_rate,
                FRAME_RATE,
                "{invalid}"
            );
        }
        assert_eq!(
            AdobeEncore::new_with_frame_rate(AdobeEncoreVariant::Standard, 25.0).frame_rate,
            25.0
        );
    }

    #[test]
    fn the_frame_field_carries_into_the_next_second() {
        assert_eq!(
            format_clock(&TimeCode::new(1_000.0), FRAME_RATE),
            "00:00:01:00"
        );
        assert_eq!(
            format_clock(&TimeCode::new(1_500.0), FRAME_RATE),
            "00:00:01:12"
        );
        assert_eq!(
            format_clock(&TimeCode::new(1_999.0), FRAME_RATE),
            "00:00:02:00"
        );
        assert_eq!(
            format_clock(&TimeCode::new(59_999.0), FRAME_RATE),
            "00:01:00:00"
        );
    }

    #[test]
    fn the_ntsc_writer_clamps_the_frame_field() {
        assert_eq!(
            format_clock_ntsc(&TimeCode::new(999.0), FRAME_RATE),
            "00;00;00;23"
        );
        assert_eq!(
            format_clock_ntsc(&TimeCode::new(1_500.0), FRAME_RATE),
            "00;00;01;12"
        );
    }

    #[test]
    fn the_standard_layout_keeps_continuation_lines() {
        let format = AdobeEncore::new(AdobeEncoreVariant::Standard);
        let text = "00:00:01:00 00:00:02:00 First\nSecond\n\n00:00:03:00 00:00:04:00 Third\n";
        let reloaded = load(&format, text);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "First\nSecond");
        assert_eq!(reloaded.paragraphs[1].text, "Third");
    }

    #[test]
    fn the_standard_detection_rejects_the_dvd_and_pinnacle_shapes() {
        let format = AdobeEncore::new(AdobeEncoreVariant::Standard);
        let dvd = vec![
            "00:00:01:00 00:00:02:00 one".to_string(),
            "00:00:03:00 00:00:04:00 two // not a break".to_string(),
        ];
        assert!(!format.is_mine(&dvd, "clip.txt"));
        let pinnacle = vec![
            "#INPOINT OUTPOINT PATH".to_string(),
            "00:00:01:00 00:00:02:00 one".to_string(),
        ];
        assert!(!format.is_mine(&pinnacle, "clip.txt"));
        let impossible_frames = vec!["00:00:01:99 00:00:02:00 one".to_string()];
        assert!(!format.is_mine(&impossible_frames, "clip.txt"));
    }

    #[test]
    fn the_line_tab_new_line_layout_restores_italics_and_indentation() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabNewLine);
        let original = subtitle(&[("<i>first</i>\nsecond", 1_000.0, 2_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(text.contains("@Italic@first@Italic@"));
        let reloaded = load(&format, &text);
        assert_eq!(reloaded.paragraphs[0].text, "<i>first</i>\nsecond");
    }

    #[test]
    fn the_line_tabs_layout_uses_double_slash_for_a_line_break() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabs);
        let original = subtitle(&[("<i>first</i>\nsecond", 1_000.0, 2_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(text.contains("@Italic@first@Italic@//second"), "{text:?}");
        let reloaded = load(&format, &text);
        assert_eq!(reloaded.paragraphs[0].text, "<i>first</i>\nsecond");
    }

    #[test]
    fn the_line_tabs_reader_accepts_seven_spaces_instead_of_tabs() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabs);
        let line = "0001       00:00:01:00       00:00:02:00       hello";
        let lines = vec![line.to_string()];
        assert!(format.is_mine(&lines, "clip.txt"));
        let reloaded = load(&format, line);
        assert_eq!(reloaded.paragraphs[0].text, "hello");
    }

    #[test]
    fn the_tabs_layout_uses_carriage_returns_for_line_breaks() {
        let format = AdobeEncore::new(AdobeEncoreVariant::Tabs);
        let original = subtitle(&[("first\nsecond", 1_000.0, 2_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(text.contains("first\rsecond"), "{text:?}");
        let reloaded = load(&format, &text);
        assert_eq!(reloaded.paragraphs[0].text, "first\nsecond");
    }

    #[test]
    fn the_tabs_reader_stops_a_cue_at_five_lines() {
        let format = AdobeEncore::new(AdobeEncoreVariant::Tabs);
        let text = "00:00:01:00\t00:00:02:00\tone\ntwo\nthree\nfour\nfive\nsix\n";
        let reloaded = load(&format, text);
        assert_eq!(reloaded.paragraphs[0].text, "one\ntwo\nthree\nfour\nfive");
    }

    #[test]
    fn the_numbered_layout_indexes_from_one() {
        let format = AdobeEncore::new(AdobeEncoreVariant::WithLineNumbers);
        let original = subtitle(&[("first", 1_000.0, 2_000.0), ("second", 3_000.0, 4_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cues write");
        assert!(
            text.starts_with("1 00:00:01:00 00:00:02:00 first\n"),
            "{text:?}"
        );
        assert!(
            text.contains("\n2 00:00:03:00 00:00:04:00 second"),
            "{text:?}"
        );
        let reloaded = load(&format, &text);
        assert_eq!(reloaded.paragraphs[1].text, "second");
    }

    #[test]
    fn the_ntsc_layout_uses_semicolons_and_detects_its_shape() {
        let format = AdobeEncore::new(AdobeEncoreVariant::WithLineNumbersNtsc);
        let original = subtitle(&[("first", 1_000.0, 2_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(
            text.starts_with("1 00;00;01;00 00;00;02;00 first"),
            "{text:?}"
        );
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        assert!(format.is_mine(&lines, "clip.txt"));
        let reloaded = load(&format, &text);
        assert_eq!(reloaded.paragraphs[0].text, "first");
    }

    #[test]
    fn the_numbered_detection_rejects_unknown_66_and_rtf() {
        let format = AdobeEncore::new(AdobeEncoreVariant::WithLineNumbers);
        let unknown = vec!["   24       10:08:57:17   10:08:59:15       01:23".to_string()];
        assert!(!format.is_mine(&unknown, "clip.txt"));
        let rtf = vec![
            "{\\rtf1".to_string(),
            "1 00:00:01:00 00:00:02:00 text".to_string(),
        ];
        assert!(!format.is_mine(&rtf, "clip.txt"));
    }

    #[test]
    fn the_marker_layouts_reject_the_son_header() {
        for variant in [
            AdobeEncoreVariant::LineTabNewLine,
            AdobeEncoreVariant::LineTabs,
        ] {
            let format = AdobeEncore::new(variant);
            let lines = vec![
                "SP_NUMBER\tSTART\tEND\tFILE_NAME".to_string(),
                "0001\t00:00:01:00\t00:00:02:00\thello".to_string(),
            ];
            assert!(!format.is_mine(&lines, "clip.txt"), "{variant:?}");
        }
    }

    #[test]
    fn garbage_is_not_detected_and_does_not_load() {
        for variant in AdobeEncoreVariant::ALL {
            let format = AdobeEncore::new(variant);
            let lines = vec!["not a cue".to_string(), "still not a cue".to_string()];
            assert!(!format.is_mine(&lines, "clip.txt"), "{variant:?}");
            let mut subtitle = Subtitle::empty();
            assert!(
                format
                    .load_subtitle(&mut subtitle, &lines, "clip.txt")
                    .is_err()
            );
        }
    }

    #[test]
    fn the_writer_strips_other_html_but_keeps_the_marker_italics() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabs);
        let original = subtitle(&[("<font color=\"red\"><i>red</i></font>", 1_000.0, 2_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(text.contains("@Italic@red@Italic@"), "{text:?}");
        assert!(!text.contains("<font"), "{text:?}");
        let reloaded = load(&format, &text);
        assert_eq!(reloaded.paragraphs[0].text, "<i>red</i>");
    }

    #[test]
    fn the_line_tab_new_line_reader_converts_double_slash_to_a_line_break() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabNewLine);
        let lines = vec!["0001 00:00:01:00 00:00:02:00\tfirst//second".to_string()];
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines, "clip.txt")
            .expect("the cue loads");
        assert_eq!(subtitle.paragraphs[0].text, "first\nsecond");
    }

    #[test]
    fn the_writer_strips_ssa_and_html_tags_like_c_sharp() {
        let format = AdobeEncore::new(AdobeEncoreVariant::Standard);
        let original = subtitle(&[("{\\an8}<font color=\"red\">Hi</font>", 1_000.0, 2_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(text.contains(" Hi"), "{text:?}");
        assert!(!text.contains("an8"), "{text:?}");
        assert!(!text.contains("<font"), "{text:?}");
    }

    #[test]
    fn remove_line_breaks_lowercases_upper_tags_with_attributes() {
        let merged = remove_line_breaks("<FONT color=\"red\">a</FONT>\nb");
        assert_eq!(merged, "<font color=\"red\">a</font> b");
    }

    #[test]
    fn line_tab_new_line_writer_rebalances_three_short_lines_into_two() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabNewLine);
        let original = subtitle(&[(
            "one two three\nfour five six\nseven eight nine ten eleven",
            1_000.0,
            2_000.0,
        )]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        let body = text
            .split_once('\t')
            .expect("tab before text")
            .1
            .trim_end_matches('\n');
        let lines: Vec<&str> = body.split("\n\t\t\t\t").collect();
        assert_eq!(
            lines,
            vec!["one two three four five six", "seven eight nine ten eleven"],
            "{text:?}"
        );
        let reloaded = load(&format, &text);
        assert_eq!(
            reloaded.paragraphs[0].text,
            "one two three four five six\nseven eight nine ten eleven"
        );
    }

    #[test]
    fn line_tab_new_line_writer_keeps_two_line_cues_as_authored() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabNewLine);
        let original = subtitle(&[("first short line\nsecond short line", 1_000.0, 2_000.0)]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        assert!(
            text.contains("first short line\n\t\t\t\tsecond short line"),
            "{text:?}"
        );
    }

    #[test]
    fn line_tab_new_line_writer_breaks_long_lines_at_the_maximum_length() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabNewLine);
        let original = subtitle(&[(
            "This line is definitely much longer than the forty three character limit for subtitles\nsecond\nthird",
            1_000.0,
            2_000.0,
        )]);
        let text = format
            .to_text(&original, "clip".to_string())
            .expect("the cue writes");
        let body = text
            .split_once('\t')
            .expect("tab before text")
            .1
            .trim_end_matches('\n');
        let lines: Vec<&str> = body.split("\n\t\t\t\t").collect();
        assert!(lines.len() >= 3, "{text:?}");
        for line in &lines {
            assert!(line.chars().count() <= 43, "line too long: {line:?}");
        }
        let reloaded = load(&format, &text);
        let wording: String = reloaded.paragraphs[0]
            .text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            wording,
            "This line is definitely much longer than the forty three character limit for subtitles second third"
        );
    }

    #[test]
    fn line_tab_new_line_reader_repairs_an_odd_italic_marker_run() {
        let format = AdobeEncore::new(AdobeEncoreVariant::LineTabNewLine);
        let lines = vec!["0001 00:00:01:00 00:00:02:00\t@Italic@a@Italic@@Italic@b".to_string()];
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines, "clip.txt")
            .expect("the cue loads");
        assert_eq!(subtitle.paragraphs[0].text, "<i>a</i>b");
    }

    #[test]
    fn auto_break_does_not_break_after_an_abbreviation_with_a_leading_space() {
        let chars: Vec<char> = "Hello Mr. Smith".chars().collect();
        assert!(!can_break(&chars, 9, ""));
        assert!(can_break(&chars, 5, ""));
        let chars: Vec<char> = "Hello DR. Smith".chars().collect();
        assert!(!can_break(&chars, 9, ""));
        let chars: Vec<char> = "Hello mr. Smith".chars().collect();
        assert!(!can_break(&chars, 9, ""));
    }
}
