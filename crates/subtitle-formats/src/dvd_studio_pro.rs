//! DVD Studio Pro text family (`.stl`, text) - the Rust port of the five C#
//! `DvdStudioPro` format classes.
//!
//! The five variants differ only in the line shape: the base class uses
//! `start \t,\t end \t,\t text`, the space class uses `start , end , text`,
//! the "one space" classes use `start,end, text`, and the semicolon class
//! writes the frame field with a `;` before it. The shared machinery is the
//! C# `DvdStudioPro` header, the `$VertAlign`/`$HorzAlign` directives, the
//! `^I`/`^B`/`^U` style toggles and the `|` line break.
//!
//! Documented deviations:
//!
//! - The graphic variant's C# name is "DVD Studio Pro with space", which
//!   collides with the space variant; it is named "DVD Studio Pro with
//!   space (graphic)" here.
//! - The semicolon variant's `// Format: NTSC - 29.97` (or `// Format:
//!   NTSC - 23.9`) comment sets the frame rate used to parse the frame
//!   fields while loading that file; the writer always uses the default
//!   23.976.
//! - A cue text is trimmed with `trim()` on load where the C# uses
//!   `TrimEnd()` for the base and semicolon classes and `Trim()` for the
//!   others; the difference is only visible for texts with trailing
//!   whitespace.
//! - Writers emit `"\n"` (the crate line break) where the C# writes
//!   `Environment.NewLine`.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, is_blank_line, remove_ssa_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# default frame rate.
const DEFAULT_FRAME_RATE: f64 = 23.976;

/// The C# `SubtitleSettings.DvdStudioProHeader` default.
const DVD_STUDIO_PRO_HEADER: &str = "\
$VertAlign          =   Bottom
$Bold               =   FALSE
$Underlined         =   FALSE
$Italic             =   FALSE
$XOffset                =   0
$YOffset                =   -5
$TextContrast           =   15
$Outline1Contrast           =   15
$Outline2Contrast           =   13
$BackgroundContrast     =   0
$ForceDisplay           =   FALSE
$FadeIn             =   0
$FadeOut             =   0
$HorzAlign          =   Center
";

/// Which separator joins the two time codes and the text.
#[derive(Clone, Copy, Debug)]
enum Sep {
    /// `start \t,\t end \t,\t text`
    Tabs,
    /// `start , end , text`
    Space,
    /// `start,end, text`
    Comma,
}

/// Per-variant line shape and load behaviour.
#[derive(Clone, Copy, Debug)]
struct DvdLayout {
    sep: Sep,
    /// The paragraph text must start with `<<Graphic>>`.
    graphic_marker: bool,
    /// The Space variant counts a `<<Graphic>>` paragraph as an error.
    graphic_is_error: bool,
    /// `//` comment lines are skipped instead of counted as errors.
    skip_comments: bool,
    /// The separator before the frame field in a written time code.
    frame_sep: char,
}

const BASE_LAYOUT: DvdLayout = DvdLayout {
    sep: Sep::Tabs,
    graphic_marker: false,
    graphic_is_error: false,
    skip_comments: false,
    frame_sep: ':',
};
const SPACE_LAYOUT: DvdLayout = DvdLayout {
    sep: Sep::Space,
    graphic_marker: false,
    graphic_is_error: true,
    skip_comments: true,
    frame_sep: ':',
};
const SPACE_GRAPHIC_LAYOUT: DvdLayout = DvdLayout {
    sep: Sep::Space,
    graphic_marker: true,
    graphic_is_error: false,
    skip_comments: true,
    frame_sep: ':',
};
const SPACE_ONE_LAYOUT: DvdLayout = DvdLayout {
    sep: Sep::Comma,
    graphic_marker: false,
    graphic_is_error: false,
    skip_comments: true,
    frame_sep: ':',
};
const SEMICOLON_LAYOUT: DvdLayout = DvdLayout {
    sep: Sep::Comma,
    graphic_marker: false,
    graphic_is_error: false,
    skip_comments: true,
    frame_sep: ';',
};

// ---------------------------------------------------------------------------
// Small string helpers (ports of the C# Utilities/DecodeStyles/EncodeStyles)
// ---------------------------------------------------------------------------

/// Count non-overlapping occurrences of `tag` in `text`.
fn count_tag(text: &str, tag: &str) -> usize {
    text.match_indices(tag).count()
}

/// Port of the C# `DvdStudioPro.DecodeStyles`.
///
/// `^I`, `^B` and `^U` toggle italic, bold and underline; the character of
/// the toggle marker after `^` is consumed as part of the marker.
fn decode_styles(text: &str) -> String {
    let mut output = String::new();
    let mut italic = false;
    let mut bold = false;
    let mut underline = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '^' {
            output.push(c);
            continue;
        }
        match chars.peek() {
            Some('I') => {
                output.push_str(if italic { "</i>" } else { "<i>" });
                italic = !italic;
                chars.next();
            }
            Some('B') => {
                output.push_str(if bold { "</b>" } else { "<b>" });
                bold = !bold;
                chars.next();
            }
            Some('U') => {
                output.push_str(if underline { "</u>" } else { "<u>" });
                underline = !underline;
                chars.next();
            }
            _ => output.push(c),
        }
    }
    output
}

/// Replace every `\n` with `marker`.
fn replace_newlines(text: &str, marker: &str) -> String {
    text.replace('\n', marker)
}

/// Port of the C# `DvdStudioPro.EncodeStyles`.
fn encode_styles(input: &str) -> String {
    // The C# first strips SSA tags (`{\...}` blocks, `\n`, `\h`).
    let mut text = remove_ssa_tags(input, false, false);
    // `RemoveSsaTags` is followed by `<I>`/`</I>` normalization.
    text = text.replace("<I>", "<i>").replace("</I>", "</i>");
    let all_italic =
        text.starts_with("<i>") && text.ends_with("</i>") && count_tag(&text, "<i>") == 1;
    let all_bold =
        text.starts_with("<b>") && text.ends_with("</b>") && count_tag(&text, "<b>") == 1;
    let all_underline =
        text.starts_with("<u>") && text.ends_with("</u>") && count_tag(&text, "<u>") == 1;
    let all_underline_bold_italic = text.starts_with("<u><b><i>")
        && text.ends_with("</i></b></u>")
        && count_tag(&text, "<u>") == 1;
    let all_bold_italic = text.starts_with("<b><i>")
        && text.ends_with("</i></b>")
        && count_tag(&text, "<i>") == 1
        && count_tag(&text, "<b>") == 1;

    // Every style open/close marker becomes the same toggle char.
    text = text.replace("<i>", "^I").replace("</i>", "^I");
    text = text.replace("<b>", "^B").replace("</b>", "^B");
    text = text.replace("<u>", "^U").replace("</u>", "^U");
    // Line breaks are normalized to `\n` before the newline rewrite.
    text = text.replace("\r\n", NEWLINE).replace('\r', NEWLINE);

    if all_underline_bold_italic {
        replace_newlines(&text, "^U^B^I|^I^B^U")
    } else if all_bold_italic {
        replace_newlines(&text, "^B^I|^I^B")
    } else if all_italic {
        replace_newlines(&text, "^I|^I")
    } else if all_bold {
        replace_newlines(&text, "^B|^B")
    } else if all_underline {
        replace_newlines(&text, "^U|^U")
    } else {
        text.replace('\n', "|")
    }
}

// ---------------------------------------------------------------------------
// Frame rate and time code arithmetic (ports of the C# frame helpers)
// ---------------------------------------------------------------------------

/// The frame rate used in frame<->millisecond conversion for NTSC rates.
fn get_frame_for_calculation(frame_rate: f64) -> f64 {
    if (frame_rate - 23.976).abs() < 0.001 {
        24000.0 / 1001.0
    } else if (frame_rate - 29.97).abs() < 0.001 {
        30000.0 / 1001.0
    } else if (frame_rate - 59.94).abs() < 0.001 {
        60000.0 / 1001.0
    } else {
        frame_rate
    }
}

/// The frame rate a frame count is converted with: NTSC rates use the
/// `GetFrameForCalculation` value, whole-number rates pass through.
fn get_time_code_frame_rate(frame_rate: f64) -> f64 {
    get_frame_for_calculation(frame_rate)
}

/// The C# `SubtitleFormat.FramesToMillisecondsMax999(frames, frameRate)`.
fn frames_to_milliseconds_max_999(frames: f64, frame_rate: f64) -> f64 {
    let calc = get_time_code_frame_rate(frame_rate);
    let ms = (frames * (TimeCode::BASE_UNIT / calc)).round();
    ms.min(999.0)
}

/// The frame field for a millisecond value inside its second: the C#
/// `MillisecondsToFramesMaxFrameRate` cap.
fn milliseconds_to_frame_field(ms: f64, frame_rate: f64) -> i64 {
    let calc = get_time_code_frame_rate(frame_rate);
    let frames = (ms / (TimeCode::BASE_UNIT / calc)).round() as i64;
    if (frames as f64) >= frame_rate {
        (frame_rate - 0.01) as i64
    } else {
        frames
    }
}

// ---------------------------------------------------------------------------
// Time code parsing and formatting
// ---------------------------------------------------------------------------

/// Take a leading `\d+:\d+:\d+[:;]\d+` time code; return the consumed text
/// and the rest.
fn take_time_code(input: &str) -> Option<(&str, &str)> {
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut fields = 0usize;
    loop {
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
        fields += 1;
        if fields == 4 {
            break;
        }
        if i >= bytes.len() || (bytes[i] != b':' && bytes[i] != b';') {
            return None;
        }
        i += 1;
    }
    Some((&input[..i], &input[i..]))
}

/// The last `:` or `;` of a time code, if any.
fn last_time_code_separator(text: &str) -> Option<char> {
    let bytes = text.as_bytes();
    let mut last = None;
    for &b in bytes.iter() {
        if b == b':' || b == b';' {
            last = Some(b as char);
        }
    }
    last
}

/// Parse one `\d+:\d+:\d+[:;]\d+` time code into a `TimeCode`.
///
/// The frame field is converted with `FramesToMillisecondsMax999` at
/// `frame_rate`; a failure (wrong field count, non-numeric fields, or a
/// total past `TimeCode::MAX_SUPPORTED_TOTAL_MILLIS`) is `None`.
fn parse_time_code(text: &str, frame_rate: f64) -> Option<TimeCode> {
    let parts: Vec<&str> = text.split([':', ';']).collect();
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let seconds: i64 = parts[2].parse().ok()?;
    let frames: i64 = parts[3].parse().ok()?;
    let total_seconds = hours
        .checked_mul(3_600)?
        .checked_add(minutes.checked_mul(60)?)?
        .checked_add(seconds)?;
    if total_seconds < 0 {
        return None;
    }
    let base_ms = (total_seconds * 1000) as f64;
    let ms = frames_to_milliseconds_max_999(frames as f64, frame_rate);
    let total_ms = base_ms + ms;
    if total_ms > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return None;
    }
    Some(TimeCode::new(total_ms))
}

/// Format a `TimeCode` with `frame_sep` before the frame field.
fn format_time_code(time: &TimeCode, frame_sep: char) -> String {
    let total = time.total_milliseconds();
    let hours = (total / 3_600_000.0).min(9999.0) as i64;
    let minutes = ((total / 60_000.0).rem_euclid(60.0)) as i64;
    let seconds = ((total / 1_000.0).rem_euclid(60.0)) as i64;
    let ms = total.rem_euclid(1_000.0);
    let frames = milliseconds_to_frame_field(ms, DEFAULT_FRAME_RATE);
    format!("{hours:02}:{minutes:02}:{seconds:02}{frame_sep}{frames:02}")
}

// ---------------------------------------------------------------------------
// Cue line splitting per variant
// ---------------------------------------------------------------------------

/// Split a cue line into `(start time code, end time code, text)`.
///
/// The line must already have passed [`is_cue_line`].
fn split_cue<'a>(line: &'a str, layout: &DvdLayout) -> Option<(&'a str, &'a str, &'a str)> {
    match layout.sep {
        Sep::Tabs => {
            let (start, rest) = take_time_code(line)?;
            let rest = rest.strip_prefix("\t,\t")?;
            let (end, text) = take_time_code(rest)?;
            let text = text.strip_prefix("\t,\t")?;
            check_frame_separators(start, end, layout)?;
            Some((start, end, text))
        }
        Sep::Space => {
            let (start, rest) = take_time_code(line)?;
            let rest = rest.strip_prefix(" , ")?;
            let (end, text) = take_time_code(rest)?;
            let text = text.strip_prefix(" , ")?;
            check_frame_separators(start, end, layout)?;
            Some((start, end, text))
        }
        Sep::Comma => {
            let (start, rest) = take_time_code(line)?;
            let rest = rest.strip_prefix(',')?;
            let (end, rest) = take_time_code(rest)?;
            // The shape is `start,end, text`: the text starts after ", ".
            let text = rest.strip_prefix(", ")?;
            check_frame_separators(start, end, layout)?;
            Some((start, end, text))
        }
    }
}

/// For the variants that pin the frame separator, verify both time codes
/// use it before their frame field.
fn check_frame_separators(start: &str, end: &str, layout: &DvdLayout) -> Option<()> {
    if let Some(expected) = pinned_frame_sep(layout) {
        if last_time_code_separator(start) != Some(expected) {
            return None;
        }
        if last_time_code_separator(end) != Some(expected) {
            return None;
        }
    }
    Some(())
}

/// The frame separator a variant pins, if any.
fn pinned_frame_sep(layout: &DvdLayout) -> Option<char> {
    match layout.sep {
        Sep::Comma => Some(layout.frame_sep),
        _ => None,
    }
}

/// Whether the line is a cue line for this variant's shape.
fn is_cue_line(line: &str, layout: &DvdLayout) -> bool {
    match split_cue(line, layout) {
        Some((_, _, text)) => {
            if layout.graphic_marker {
                text.starts_with("<<Graphic>>")
            } else if layout.graphic_is_error {
                !text.trim_start().starts_with("<<Graphic>>")
            } else {
                true
            }
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Alignment handling (ports of DvdStudioPro.ToTextAlignment/GetAlignment)
// ---------------------------------------------------------------------------

const ALIGNMENT_TAGS: [&str; 9] = [
    "{\\an1}", "{\\an2}", "{\\an3}", "{\\an4}", "{\\an5}", "{\\an6}", "{\\an7}", "{\\an8}",
    "{\\an9}",
];

/// Strip a leading `{\anX}` alignment tag.
fn strip_alignment_tag(text: &str) -> &str {
    for tag in ALIGNMENT_TAGS {
        if let Some(rest) = text.strip_prefix(tag) {
            return rest;
        }
    }
    text
}

/// The `(vertical, horizontal)` directive lines implied by a leading
/// `{\anX}` tag.
fn alignment_directives_of(text: &str) -> Option<(&'static str, &'static str)> {
    for (index, tag) in ALIGNMENT_TAGS.iter().enumerate() {
        if text.starts_with(tag) {
            return Some(VERTICAL_HORIZONTAL[index]);
        }
    }
    None
}

/// `[vertical directive line, horizontal directive line]` per `{\anX}`.
const VERTICAL_HORIZONTAL: [(&str, &str); 9] = [
    ("$VertAlign = Bottom", "$HorzAlign = Left"),
    ("$VertAlign = Bottom", "$HorzAlign = Center"),
    ("$VertAlign = Bottom", "$HorzAlign = Right"),
    ("$VertAlign = Center", "$HorzAlign = Left"),
    ("$VertAlign = Center", "$HorzAlign = Center"),
    ("$VertAlign = Center", "$HorzAlign = Right"),
    ("$VertAlign = Top", "$HorzAlign = Left"),
    ("$VertAlign = Top", "$HorzAlign = Center"),
    ("$VertAlign = Top", "$HorzAlign = Right"),
];

/// The alignment prefix the header state maps to (port of
/// `DvdStudioPro.GetAlignment`).
fn get_alignment(vertical: &str, horizontal: &str) -> String {
    let vertical_top = vertical.eq_ignore_ascii_case("$VertAlign=Top");
    let vertical_center = vertical.eq_ignore_ascii_case("$VertAlign=Center");
    let horizontal_left = horizontal.eq_ignore_ascii_case("$HorzAlign=Left");
    let horizontal_right = horizontal.eq_ignore_ascii_case("$HorzAlign=Right");
    if vertical_top {
        if horizontal_left {
            "{\\an7}".to_string()
        } else if horizontal_right {
            "{\\an9}".to_string()
        } else {
            "{\\an8}".to_string()
        }
    } else if vertical_center {
        if horizontal_left {
            "{\\an4}".to_string()
        } else if horizontal_right {
            "{\\an6}".to_string()
        } else {
            "{\\an5}".to_string()
        }
    } else if horizontal_left {
        "{\\an1}".to_string()
    } else if horizontal_right {
        "{\\an3}".to_string()
    } else {
        String::new()
    }
}

// ---------------------------------------------------------------------------
// The loader
// ---------------------------------------------------------------------------

/// State carried across the lines of one load.
struct Loader {
    paragraphs: Vec<Paragraph>,
    errors: usize,
    vertical: String,
    horizontal: String,
    italic_on: bool,
    bold_on: bool,
    underline_on: bool,
    frame_rate: f64,
}

impl Loader {
    fn new() -> Self {
        Loader {
            paragraphs: Vec::new(),
            errors: 0,
            vertical: "$VertAlign=Bottom".to_string(),
            horizontal: "$HorzAlign=Center".to_string(),
            italic_on: false,
            bold_on: false,
            underline_on: false,
            frame_rate: DEFAULT_FRAME_RATE,
        }
    }

    /// Handle a `$...` directive line.
    fn set_directive(&mut self, line: &str) {
        let trimmed = line.trim_start();
        if trimmed.to_ascii_lowercase().starts_with("$vertalign") {
            self.vertical = line.replace([' ', '\t'], "");
            return;
        }
        if trimmed.to_ascii_lowercase().starts_with("$horzalign") {
            self.horizontal = line.replace([' ', '\t'], "");
            return;
        }
        let compact = line.replace(' ', "");
        if compact.eq_ignore_ascii_case("$Italic=True") {
            self.italic_on = true;
            return;
        }
        if compact.trim().eq_ignore_ascii_case("$Italic=False") {
            self.italic_on = false;
            return;
        }
        if compact.eq_ignore_ascii_case("$Bold=True") {
            self.bold_on = true;
            return;
        }
        if compact.trim().eq_ignore_ascii_case("$Bold=False") {
            self.bold_on = false;
            return;
        }
        if compact.eq_ignore_ascii_case("$Underlined=True") {
            self.underline_on = true;
            return;
        }
        if compact.trim().eq_ignore_ascii_case("$Underlined=False") {
            self.underline_on = false;
        }
    }

    /// Handle one line of a load.
    fn process_line(&mut self, layout: &DvdLayout, line: &str) {
        if is_blank_line(line) {
            return;
        }
        if line.starts_with('$') {
            self.set_directive(line);
            return;
        }
        if line.starts_with("//") {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("// format: ntsc - 29.97") {
                self.frame_rate = 29.97;
                return;
            }
            if lower.starts_with("// format: ntsc - 23.9") {
                self.frame_rate = 23.976;
                return;
            }
            if layout.skip_comments {
                return;
            }
            self.errors += 1;
            return;
        }
        if is_cue_line(line, layout) {
            if let Some((start_text, end_text, text)) = split_cue(line, layout)
                && let (Some(start), Some(end)) = (
                    parse_time_code(start_text, self.frame_rate),
                    parse_time_code(end_text, self.frame_rate),
                )
            {
                self.handle_cue(layout, start, end, text.to_string());
            }
            // A line that matches the cue shape but fails to parse is
            // skipped without an error, like the C#.
            return;
        }
        self.errors += 1;
    }

    /// Turn one parsed cue line into a paragraph.
    fn handle_cue(&mut self, layout: &DvdLayout, start: TimeCode, end: TimeCode, raw_text: String) {
        let mut text = raw_text.trim().to_string();
        text = text.replace(" | ", NEWLINE).replace('|', NEWLINE);
        text = decode_styles(&text);
        if layout.graphic_is_error && text.trim_start().starts_with("<<Graphic>>") {
            self.errors += 1;
        }
        if layout.graphic_marker {
            let trimmed = text.trim_start();
            if let Some(rest) = trimmed.strip_prefix("<<Graphic>>") {
                text = rest.trim_start().to_string();
            }
        }
        if self.italic_on && !text.contains("<i>") {
            text = format!("<i>{text}</i>");
        }
        if self.bold_on && !text.contains("<b>") {
            text = format!("<b>{text}</b>");
        }
        if self.underline_on && !text.contains("<u>") {
            text = format!("<u>{text}</u>");
        }
        let alignment = get_alignment(&self.vertical, &self.horizontal);
        text = format!("{alignment}{text}");
        let number = self.paragraphs.len() as i32 + 1;
        self.paragraphs
            .push(Paragraph::new(number, text, start, end));
    }
}

/// Load the lines into a fresh set of paragraphs plus an error count.
fn load_lines(layout: &DvdLayout, lines: &[String]) -> (Vec<Paragraph>, usize) {
    let mut loader = Loader::new();
    for line in lines {
        loader.process_line(layout, line);
    }
    (loader.paragraphs, loader.errors)
}

// ---------------------------------------------------------------------------
// The format types
// ---------------------------------------------------------------------------

/// DVD Studio Pro.
pub struct DvdStudioPro;
/// DVD Studio Pro with space.
pub struct DvdStudioProSpace;
/// DVD Studio Pro with space (graphic).
pub struct DvdStudioProSpaceGraphic;
/// DVD Studio Pro with one space.
pub struct DvdStudioProSpaceOne;
/// DVD Studio Pro with one space/semicolon.
pub struct DvdStudioProSpaceOneSemicolon;

impl SubtitleFormat for DvdStudioPro {
    fn extension(&self) -> &str {
        "stl"
    }
    fn name(&self) -> &str {
        "DVD Studio Pro"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_cue_line(line, &BASE_LAYOUT))
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = load_lines(&BASE_LAYOUT, lines);
        subtitle.paragraphs.extend(paragraphs);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        to_text(&BASE_LAYOUT, subtitle)
    }
}

impl SubtitleFormat for DvdStudioProSpace {
    fn extension(&self) -> &str {
        "stl"
    }
    fn name(&self) -> &str {
        "DVD Studio Pro with space"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines.iter().any(|line| is_cue_line(line, &SPACE_LAYOUT))
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = load_lines(&SPACE_LAYOUT, lines);
        subtitle.paragraphs.extend(paragraphs);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        to_text(&SPACE_LAYOUT, subtitle)
    }
}

impl SubtitleFormat for DvdStudioProSpaceGraphic {
    fn extension(&self) -> &str {
        "stl"
    }
    fn name(&self) -> &str {
        "DVD Studio Pro with space (graphic)"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| is_cue_line(line, &SPACE_GRAPHIC_LAYOUT))
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = load_lines(&SPACE_GRAPHIC_LAYOUT, lines);
        subtitle.paragraphs.extend(paragraphs);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        to_text(&SPACE_GRAPHIC_LAYOUT, subtitle)
    }
}

impl SubtitleFormat for DvdStudioProSpaceOne {
    fn extension(&self) -> &str {
        "stl"
    }
    fn name(&self) -> &str {
        "DVD Studio Pro with one space"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| is_cue_line(line, &SPACE_ONE_LAYOUT))
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = load_lines(&SPACE_ONE_LAYOUT, lines);
        subtitle.paragraphs.extend(paragraphs);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        to_text(&SPACE_ONE_LAYOUT, subtitle)
    }
}

impl SubtitleFormat for DvdStudioProSpaceOneSemicolon {
    fn extension(&self) -> &str {
        "stl"
    }
    fn name(&self) -> &str {
        "DVD Studio Pro with one space/semicolon"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        lines
            .iter()
            .any(|line| is_cue_line(line, &SEMICOLON_LAYOUT))
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let (paragraphs, _errors) = load_lines(&SEMICOLON_LAYOUT, lines);
        subtitle.paragraphs.extend(paragraphs);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        to_text(&SEMICOLON_LAYOUT, subtitle)
    }
}

// ---------------------------------------------------------------------------
// Shared writer
// ---------------------------------------------------------------------------

/// The header with its trailing newline (the C# adds one more when it calls
/// `AppendLine` on a header that already ends with a newline).
fn dvd_header() -> String {
    let mut header = DVD_STUDIO_PRO_HEADER.trim_end().to_string();
    header.push_str(NEWLINE);
    header
}

/// The separator between the start and the end time code.
fn cue_sep_start_end(layout: &DvdLayout) -> &'static str {
    match layout.sep {
        Sep::Tabs => "\t,\t",
        Sep::Space => " , ",
        Sep::Comma => ",",
    }
}

/// The separator between the end time code and the text.
fn cue_sep_end_text(layout: &DvdLayout) -> &'static str {
    match layout.sep {
        Sep::Tabs => "\t,\t",
        Sep::Space => " , ",
        Sep::Comma => ", ",
    }
}

fn to_text(layout: &DvdLayout, subtitle: &Subtitle) -> Result<String, FormatError> {
    let mut output = dvd_header();
    // The C# `StringBuilder.AppendLine(header)` on a header that already
    // ends with a newline leaves a blank line after the header.
    output.push('\n');
    let mut last_vertical = "$VertAlign = Bottom".to_string();
    let mut last_horizontal = "$HorzAlign = Center".to_string();
    for paragraph in &subtitle.paragraphs {
        let (vertical_line, horizontal_line) = alignment_directives_of(&paragraph.text)
            .unwrap_or(("$VertAlign = Bottom", "$HorzAlign = Center"));
        if last_vertical != vertical_line {
            output.push_str(vertical_line);
            output.push('\n');
        }
        if last_horizontal != horizontal_line {
            output.push_str(horizontal_line);
            output.push('\n');
        }
        last_vertical = vertical_line.to_string();
        last_horizontal = horizontal_line.to_string();
        let text = strip_alignment_tag(&paragraph.text);
        let start = format_time_code(&paragraph.start_time, layout.frame_sep);
        let end = format_time_code(&paragraph.end_time, layout.frame_sep);
        output.push_str(&start);
        output.push_str(cue_sep_start_end(layout));
        output.push_str(&end);
        output.push_str(cue_sep_end_text(layout));
        if layout.graphic_marker {
            output.push_str("<<Graphic>>");
        }
        output.push_str(&encode_styles(text));
        output.push_str(NEWLINE);
    }
    Ok(output.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BinaryFormatRegistry, BinarySubtitleFormat, FormatRegistry};

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn load(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "test.stl")
            .expect("load should succeed");
        subtitle
    }

    fn all_five() -> Vec<&'static dyn SubtitleFormat> {
        vec![
            &DvdStudioPro,
            &DvdStudioProSpace,
            &DvdStudioProSpaceGraphic,
            &DvdStudioProSpaceOne,
            &DvdStudioProSpaceOneSemicolon,
        ]
    }

    #[test]
    fn identifiers_match_the_csharp_variants() {
        assert_eq!(DvdStudioPro.name(), "DVD Studio Pro");
        assert_eq!(DvdStudioProSpace.name(), "DVD Studio Pro with space");
        // Documented distinct name: the C# graphic variant shares the
        // space variant's name.
        assert_eq!(
            DvdStudioProSpaceGraphic.name(),
            "DVD Studio Pro with space (graphic)"
        );
        assert_ne!(DvdStudioProSpaceGraphic.name(), DvdStudioProSpace.name());
        assert_eq!(DvdStudioProSpaceOne.name(), "DVD Studio Pro with one space");
        assert_eq!(
            DvdStudioProSpaceOneSemicolon.name(),
            "DVD Studio Pro with one space/semicolon"
        );
        for format in all_five() {
            assert_eq!(format.extension(), "stl", "{}", format.name());
        }
    }

    #[test]
    fn detection_is_exact_per_variant() {
        let formats = all_five();
        let samples = [
            "00:00:01:00\t,\t00:00:03:00\t,\tHello",
            "00:00:01:00 , 00:00:03:00 , Hello",
            "00:00:01:00 , 00:00:03:00 , <<Graphic>>Hello",
            "00:00:01:00,00:00:03:00, Hello",
            "00:00:01;00,00:00:03;00, Hello",
        ];
        for (owner, sample) in formats.iter().zip(samples.iter()) {
            let sample_lines = lines(sample);
            assert!(sample_lines.len() == 1);
            for format in &formats {
                assert_eq!(
                    format.is_mine(&sample_lines, "test.stl"),
                    format.name() == owner.name(),
                    "{} against sample for {}: {sample:?}",
                    format.name(),
                    owner.name()
                );
            }
        }
    }

    #[test]
    fn unrelated_and_spruce_inputs_are_rejected_by_all_five() {
        let cases = [
            "",
            "Hello world\nJust some text",
            "1\n00:00:01,000 --> 00:00:04,000\nHello",
            "{\"cue\": true}",
            // Spruce compact, and Spruce with space: both share `.stl` and a
            // `hh:mm:ss:ff` clock, but neither is a DVD Studio Pro shape.
            "00:00:01:00,00:00:03:00,Hello",
            "00:00:01:00, 00:00:03:00, Hello",
        ];
        for format in all_five() {
            for case in cases {
                assert!(
                    !format.is_mine(&lines(case), "test.stl"),
                    "{} must not claim {case:?}",
                    format.name()
                );
            }
            assert!(!format.is_mine(&[], "test.stl"), "{}", format.name());
        }
    }

    #[test]
    fn registry_keeps_the_spruce_and_ebu_stl_claims() {
        // The first `.stl` text writer stays Spruce: the DVD variants were
        // appended after all earlier formats, so extension-based writer
        // lookup is unchanged. Later Wave 12 families extend the registry
        // after this block, which stays contiguous and in C# order.
        let first_stl = FormatRegistry::all()
            .into_iter()
            .find(|format| format.extension() == "stl")
            .expect("an STL writer is registered");
        assert_eq!(first_stl.name(), "Spruce Subtitle File");

        const EXPECTED: [&str; 5] = [
            "DVD Studio Pro",
            "DVD Studio Pro with space",
            "DVD Studio Pro with space (graphic)",
            "DVD Studio Pro with one space",
            "DVD Studio Pro with one space/semicolon",
        ];
        let names: Vec<String> = FormatRegistry::all()
            .iter()
            .map(|format| format.name().to_string())
            .collect();
        assert!(
            names
                .windows(EXPECTED.len())
                .any(|window| window == EXPECTED),
            "DVD Studio Pro block missing or reordered in registry: {names:?}"
        );

        for (source, expected) in [
            ("00:00:01:00,00:00:03:00,Hello", "Spruce Subtitle File"),
            (
                "00:00:01:00, 00:00:03:00, Hello",
                "Spruce Subtitle With Space",
            ),
        ] {
            let detected = FormatRegistry::detect_best(&lines(source), "a.stl")
                .expect("Spruce claims its own shape");
            assert_eq!(detected.name(), expected, "source: {source:?}");
        }

        // Binary EBU STL keeps its own claim over the shared extension.
        let mut ebu_subtitle = Subtitle::empty();
        ebu_subtitle.paragraphs.push(Paragraph::new(
            1,
            "EBU",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let ebu_bytes = crate::binary_formats::EbuStl
            .to_bytes(&ebu_subtitle)
            .expect("the EBU sample writes");
        let detected = BinaryFormatRegistry::detect_best(&ebu_bytes, "a.stl")
            .expect("EBU claims its own bytes");
        assert_eq!(detected.name(), "EBU STL");
    }

    #[test]
    fn parse_and_write_round_trip_per_variant() {
        let formats = all_five();
        let expected_cues = [
            "00:00:01:00\t,\t00:00:03:00\t,\tHello",
            "00:00:01:00 , 00:00:03:00 , Hello",
            "00:00:01:00 , 00:00:03:00 , <<Graphic>>Hello",
            "00:00:01:00,00:00:03:00, Hello",
            "00:00:01;00,00:00:03;00, Hello",
        ];
        let source = Subtitle::new(vec![
            Paragraph::new(1, "Hello", TimeCode::new(1000.0), TimeCode::new(3000.0)),
            Paragraph::new(
                2,
                "<i>Italic</i>",
                TimeCode::new(4000.0),
                TimeCode::new(5000.0),
            ),
        ]);
        for (format, expected_cue) in formats.iter().zip(expected_cues.iter()) {
            let written = format
                .to_text(&source, "title".to_string())
                .expect("write should succeed");
            assert!(
                written.contains("$VertAlign"),
                "{} header: {written:?}",
                format.name()
            );
            assert!(
                written.contains(expected_cue),
                "{} cue {expected_cue:?} in {written:?}",
                format.name()
            );
            assert!(
                format.is_mine(&lines(&written), "test.stl"),
                "{} must claim its own output",
                format.name()
            );
            let reread = load(*format, &written);
            assert_eq!(reread.paragraphs.len(), 2, "{}", format.name());
            assert_eq!(reread.paragraphs[0].text, "Hello", "{}", format.name());
            assert_eq!(
                reread.paragraphs[1].text,
                "<i>Italic</i>",
                "{}",
                format.name()
            );
            assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1000.0);
            assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 3000.0);
            assert_eq!(reread.paragraphs[1].start_time.total_milliseconds(), 4000.0);
            assert_eq!(reread.paragraphs[1].end_time.total_milliseconds(), 5000.0);
        }
    }

    #[test]
    fn style_toggles_decode_and_encode() {
        let format = DvdStudioProSpaceOne;
        let subtitle = load(
            &format,
            "00:00:01:00,00:00:03:00, ^IHello^I ^Bbold^B ^Uunder^U",
        );
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].text,
            "<i>Hello</i> <b>bold</b> <u>under</u>"
        );
        let written = format
            .to_text(&subtitle, "title".to_string())
            .expect("write should succeed");
        assert!(
            written.contains("^IHello^I ^Bbold^B ^Uunder^U"),
            "{written:?}"
        );

        // A multiline all-italic paragraph is joined with `^I|^I`-style
        // toggles around the `|` line break on write.
        let multiline = Subtitle::new(vec![Paragraph::new(
            1,
            "<i>One\nTwo</i>",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        )]);
        let written = format
            .to_text(&multiline, "title".to_string())
            .expect("write should succeed");
        assert!(written.contains("^IOne^I|^ITwo^I"), "{written:?}");

        // Header style directives wrap plain text on load.
        let directed = load(
            &DvdStudioProSpace,
            "$Italic = True\n$Bold = False\n00:00:01:00 , 00:00:03:00 , Plain",
        );
        assert_eq!(directed.paragraphs[0].text, "<i>Plain</i>");
    }

    #[test]
    fn alignment_directives_round_trip() {
        let format = DvdStudioProSpace;
        let subtitle = load(
            &format,
            "$VertAlign = Top\n$HorzAlign = Left\n00:00:01:00 , 00:00:03:00 , Top left",
        );
        assert_eq!(subtitle.paragraphs[0].text, r"{\an7}Top left");

        for tag in [r"{\an7}", r"{\an8}", r"{\an4}"] {
            let source = Subtitle::new(vec![Paragraph::new(
                1,
                format!("{tag}Aligned"),
                TimeCode::new(1000.0),
                TimeCode::new(3000.0),
            )]);
            let written = format
                .to_text(&source, "title".to_string())
                .expect("write should succeed");
            let reread = load(&format, &written);
            assert_eq!(
                reread.paragraphs[0].text,
                format!("{tag}Aligned"),
                "{written:?}"
            );
        }

        let written = format
            .to_text(
                &Subtitle::new(vec![Paragraph::new(
                    1,
                    r"{\an7}Top left",
                    TimeCode::new(1000.0),
                    TimeCode::new(3000.0),
                )]),
                "title".to_string(),
            )
            .expect("write should succeed");
        assert!(written.contains("$VertAlign = Top"), "{written:?}");
        assert!(written.contains("$HorzAlign = Left"), "{written:?}");

        // Bottom/center (the header default) carries no alignment tag.
        let plain = load(&format, "00:00:01:00 , 00:00:03:00 , Plain");
        assert_eq!(plain.paragraphs[0].text, "Plain");
    }

    #[test]
    fn graphic_marker_is_stripped_on_load_and_written_back() {
        let graphic = DvdStudioProSpaceGraphic;
        let subtitle = load(&graphic, "00:00:01:00 , 00:00:03:00 , <<Graphic>>Chart");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Chart");

        let written = graphic
            .to_text(&subtitle, "title".to_string())
            .expect("write should succeed");
        assert!(written.contains("<<Graphic>>Chart"), "{written:?}");
        assert!(graphic.is_mine(&lines(&written), "test.stl"));
        let reread = load(&graphic, &written);
        assert_eq!(reread.paragraphs[0].text, "Chart");

        // The plain space variant must not claim a graphic-only file.
        let graphic_lines = lines("00:00:01:00 , 00:00:03:00 , <<Graphic>>Chart");
        assert!(!DvdStudioProSpace.is_mine(&graphic_lines, "test.stl"));
        let mut space_subtitle = Subtitle::empty();
        DvdStudioProSpace
            .load_subtitle(&mut space_subtitle, &graphic_lines, "test.stl")
            .expect("load should succeed");
        assert!(space_subtitle.paragraphs.is_empty());
    }

    #[test]
    fn semicolon_variant_honours_the_ntsc_comment_frame_rate() {
        let subtitle = load(
            &DvdStudioProSpaceOneSemicolon,
            "// Format: NTSC - 29.97\n00:00:01;15,00:00:03;00, Hello",
        );
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        let start_ms = subtitle.paragraphs[0].start_time.total_milliseconds();
        assert!(
            (start_ms - 1500.0).abs() <= 1.0,
            "15 frames at 29.97 is about 500 ms into the second, got {start_ms}"
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn hostile_inputs_do_not_panic() {
        let long_digits = "0".repeat(5000);
        let inputs: Vec<String> = vec![
            String::new(),
            "00:00:01:00".to_string(),
            "99:99:99:99 , 99:99:99:99 , boom".to_string(),
            format!("{}:00:00:00\t,\t00:00:03:00\t,\tboom", "9".repeat(40)),
            "^^^^ , ,, ;;; <<Graphic>> ^I^B^U".to_string(),
            "\u{0}💥 , , ^".to_string(),
            "00:00:01:00 , 00:00:03:00 , \u{0}💥".to_string(),
            "\t,\t , ,, ;;;".to_string(),
            format!("{long_digits} , {long_digits} , boom"),
            "00:00:01:00\t,\t00:00:03:00\t,\t".to_string(),
        ];
        for format in all_five() {
            for input in &inputs {
                let input_lines = vec![input.clone()];
                let _ = format.is_mine(&input_lines, "hostile.stl");
                let mut subtitle = Subtitle::empty();
                format
                    .load_subtitle(&mut subtitle, &input_lines, "hostile.stl")
                    .expect("hostile load must not fail");
                format
                    .to_text(&subtitle, "hostile".to_string())
                    .expect("hostile write must not fail");
            }

            let hostile_subtitle = Subtitle::new(vec![
                Paragraph::new(
                    1,
                    "\u{0}💥 ^I not a toggle",
                    TimeCode::new(f64::NAN),
                    TimeCode::new(f64::INFINITY),
                ),
                Paragraph::new(2, "x".repeat(5000), TimeCode::new(-1.0), TimeCode::new(0.0)),
            ]);
            format
                .to_text(&hostile_subtitle, "hostile".to_string())
                .expect("write of hostile times/text must not panic");
        }
    }

    #[test]
    fn empty_subtitle_writes_a_header_only_document() {
        for format in all_five() {
            let written = format
                .to_text(&Subtitle::empty(), "title".to_string())
                .expect("write should succeed");
            assert!(
                written.contains("$VertAlign"),
                "{}: {written:?}",
                format.name()
            );
            assert!(
                !format.is_mine(&lines(&written), "test.stl"),
                "{} must not claim a cue-less document",
                format.name()
            );
            let reread = load(format, &written);
            assert!(reread.paragraphs.is_empty(), "{}", format.name());
            assert!(load(format, "").paragraphs.is_empty(), "{}", format.name());
        }
    }
}
