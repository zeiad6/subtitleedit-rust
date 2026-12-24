//! The C# CSV format family (`.csv`) reader/writers.
//!
//! Eight C# identifiers share the `.csv` extension but differ in their columns,
//! time representation and quoting rules:
//!
//! | C# identifier | separator | cue shape |
//! |---|---|---|
//! | `Csv` | `;` | `number;start ms;end ms;"text"` |
//! | `Csv2` | `,` | `number,hh:mm:ss:ff,hh:mm:ss:ff,"text"` |
//! | `Csv3` | `,` | `hh:mm:ss:ff,hh:mm:ss:ff,"line 1","line 2"` |
//! | `Csv4` | `,` | `hh:mm:ss:ff,hh:mm:ss:ff,text` with `///` line breaks |
//! | `Csv5` | `,` | `hh:mm:ss.ff,hh:mm:ss.ff,text` with `///` line breaks |
//! | `Csv DaVinci` | `,` | `"n","in","out","actor","text","True"/"False"` |
//! | `Csv Excel` | `,` | `"Number","Start time","End time","Text","Actor","Forced"` |
//! | `Csv Nuendo` | `,` | `"Character","Timecode In","Timecode Out","Dialogue"` |
//!
//! The frame-based times are read with `FramesToMillisecondsMax999` at the C#
//! default 23.976 rate (the exact 24000/1001 NTSC rate). `Csv2`–`Csv5` write
//! frames through `MillisecondsToFramesMaxFrameRate`, which clamps a full frame
//! count to 23; `Csv DaVinci` and `Csv Nuendo` write through
//! `TimeCode.ToHHMMSSFF`, which carries a frame count that rounds up to the
//! frame rate into the next second.
//!
//! The quote-aware field splitter is a direct port of `CsvUtil.CsvSplit` and the
//! multiline row joiner of `CsvUtil.CsvSplitLines`. A quoted field that is left
//! open at the end of a line continues on the next line, with the physical line
//! break kept as a newline inside the field.
//!
//! # Detection order and collisions
//!
//! The C# registry lists the eight readers in this order: `Csv`, `Csv2`,
//! `Csv3`, `Csv4`, `Csv5`, `Csv DaVinci`, `Csv Excel`, `Csv Nuendo`. The
//! checks below keep the dialects from claiming each other:
//!
//! - `Csv`, `Csv2` and `Csv3` count matching lines against failed lines and
//!   claim the file only when `fine > failed`. `Csv` requires `;` separators,
//!   `Csv2` requires an unquoted number column before two time codes, and
//!   `Csv3` requires two time code columns plus at most four CSV fields;
//!   `Csv3` also rejects `$FontName`/`$ColorIndex1` lines (ASS/SSA files) and
//!   more than 20 failed lines.
//! - `Csv4`, `Csv5` and `Csv Excel` require a `.csv` file name (case-insensitive)
//!   when a name is given. `Csv4` rejects any line that splits into more than
//!   three fields (a multi-column CSV); `Csv5` skips that check and is told
//!   apart by its `.` frame separator. `Csv Excel` additionally requires the
//!   first non-blank line to be the six-column header.
//! - `Csv DaVinci` has no `IsMine` override in C#: detection runs the loader
//!   into a fresh subtitle and requires `paragraphs > errors`. A row needs at
//!   least five fields and two parseable four-part time codes; fewer fields or
//!   bad time codes count as errors (the loader stops after 10 errors).
//! - `Csv Nuendo` needs at least one matching cue line (`fine > 0`) and the
//!   normalized `Character,TimecodeIn,TimecodeOut,Dialogue` header among the
//!   non-blank lines, and rejects an XML document as its first line.
//!
//! # Documented differences
//!
//! - The C# `Csv3` writer rebalances a cue with more than two lines through
//!   `Utilities.AutoBreakLine`, which depends on editor settings (line length,
//!   dialog style, language). This port keeps the first line in `Line 1` and
//!   joins the remaining lines with spaces in `Line 2`, so no text is dropped
//!   and the result does not depend on editor configuration.
//! - The Rust `SubtitleFormat` trait has no error-count field. Each reader
//!   tracks the C# `_errorCount` locally to implement the load-based detection
//!   (`paragraphs > errors`), and a load that produces no paragraphs returns
//!   [`FormatError::LoadFailed`] while the partial result (if any) is kept.
//! - `Csv DaVinci` has no `IsMine` override in C#: detection runs the loader
//!   into a fresh subtitle and requires `paragraphs.Count > _errorCount`, which
//!   this port does too.
//! - `Csv` and `Csv2` read `\d` as ASCII digits; C# regexes also match
//!   non-ASCII decimal digits, which .NET's integer parser then rejects.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, frames_to_milliseconds_max_999_at, split_lines};
use crate::{FormatError, SubtitleFormat};

/// The C# `GeneralSettings.DefaultFrameRate`.
const FRAME_RATE: f64 = 23.976;

/// The C# `GetFrameForCalculation`: the exact NTSC rate for 23.976, the rate
/// itself otherwise.
fn exact_frame_rate(frame_rate: f64) -> f64 {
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

/// The C# `SubtitleFormat.MillisecondsToFramesMaxFrameRate` at the default
/// rate: round away from zero to the exact NTSC clock, clamp a full frame count
/// to `(int)(23.976 - 0.01)` = 23.
pub(crate) fn milliseconds_to_frames(milliseconds: f64) -> i64 {
    (milliseconds / (TimeCode::BASE_UNIT / exact_frame_rate(FRAME_RATE))).round() as i64
}

pub(crate) fn milliseconds_to_frames_max_frame_rate(milliseconds: f64) -> i64 {
    let frames = (milliseconds / (TimeCode::BASE_UNIT / exact_frame_rate(FRAME_RATE))).round();
    if frames >= FRAME_RATE {
        (FRAME_RATE - 0.01) as i64
    } else {
        frames as i64
    }
}

/// Split a `TimeCode` into the whole clock components C# reads through
/// `TimeSpan`: total hours, minutes, seconds and milliseconds.
pub(crate) fn time_parts(time: &TimeCode) -> (i64, i64, i64, i64) {
    let total = time.total_milliseconds();
    if !total.is_finite() || total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return (0, 0, 0, 0);
    }
    if total < -TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return (0, 0, 0, 0);
    }
    let total_ms = total.trunc() as i64;
    let milliseconds = total_ms % 1_000;
    let total_seconds = total_ms / 1_000;
    let seconds = total_seconds % 60;
    let total_minutes = total_seconds / 60;
    let minutes = total_minutes % 60;
    let hours = total_minutes / 60;
    (hours, minutes, seconds, milliseconds)
}

/// Format an integer with C# `WriteInt`/`{0:00}` semantics: a sign followed by
/// at least `min_digits` decimal digits.
pub(crate) fn format_min_digits(value: i64, min_digits: usize) -> String {
    let magnitude = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{magnitude:0width$}", width = min_digits)
}

/// The C# `MillisecondsToFramesMaxFrameRate`: `hh:mm:ss:ff` (or with another
/// separator before the frames), clamping frames instead of carrying.
fn encode_time_code(time: &TimeCode, frame_separator: char) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!(
        "{}:{}:{}{}{}",
        format_min_digits(hours, 2),
        format_min_digits(minutes, 2),
        format_min_digits(seconds, 2),
        frame_separator,
        format_min_digits(frames, 2),
    )
}

/// The C# `TimeCode.ToHHMMSSFF` (`ToFrameString(':')`): rounds the milliseconds
/// against the nominal frame rate, carries a rounded-up full frame into the
/// next second, and otherwise writes the frame through
/// `MillisecondsToFramesMaxFrameRate`.
fn to_hhmmssff(time: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(time);
    let frames = (milliseconds as f64 / (TimeCode::BASE_UNIT / FRAME_RATE)).round_ties_even();
    if frames >= FRAME_RATE - 0.001 {
        let total_seconds = hours * 3600 + minutes * 60 + seconds + 1;
        let new_hours = total_seconds / 3600;
        let new_minutes = (total_seconds / 60) % 60;
        let new_seconds = total_seconds % 60;
        format!(
            "{}:{}:{}:00",
            format_min_digits(new_hours, 2),
            format_min_digits(new_minutes, 2),
            format_min_digits(new_seconds, 2),
        )
    } else {
        let frame_component = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
        format!(
            "{}:{}:{}:{}",
            format_min_digits(hours, 2),
            format_min_digits(minutes, 2),
            format_min_digits(seconds, 2),
            format_min_digits(frame_component, 2),
        )
    }
}

/// The C# `TimeCode(int hours, int minutes, int seconds, int milliseconds)`
/// constructor.
fn time_code_from_parts(hours: i32, minutes: i32, seconds: i32, milliseconds: f64) -> TimeCode {
    let total = (hours as f64) * 60.0 * 60.0 * TimeCode::BASE_UNIT
        + (minutes as f64) * 60.0 * TimeCode::BASE_UNIT
        + (seconds as f64) * TimeCode::BASE_UNIT
        + milliseconds;
    TimeCode::new(total)
}

/// The C# `Utilities.FixQuotes`: strip one leading quote, one trailing quote,
/// then collapse doubled quotes.
pub(crate) fn fix_quotes(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut result = text;
    if result.starts_with('"') && result.len() > 1 {
        result = &result[1..];
    }
    if result.ends_with('"') {
        result = &result[..result.len() - 1];
    }
    result.replace("\"\"", "\"")
}

/// Parse a whole-number field the way C# `Convert.ToInt32(string)` and
/// `int.Parse(..., CultureInfo.InvariantCulture)` do: optional surrounding
/// white space, an optional sign and ASCII digits, within 32-bit range.
pub(crate) fn parse_i32(text: &str) -> Option<i32> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<i32>().ok()
}

/// Parse a `NumberStyles.None` integer field (digits only, no sign or space).
fn parse_digits_i32(text: &str) -> Option<i32> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<i32>().ok()
}

/// The C# `bool.TryParse`: `True` or `False`, case-insensitive, optionally
/// surrounded by white space.
fn parse_csharp_bool(text: &str) -> Option<bool> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        Some(true)
    } else if trimmed.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// The C# `SubtitleFormat.DecodeTimeCodeFramesFourParts`.
fn decode_time_code_frames_four_parts(tokens: &[&str]) -> Option<TimeCode> {
    if tokens.len() != 4 {
        return None;
    }
    if tokens.iter().all(|token| *token == "--") || tokens.iter().all(|token| *token == "-") {
        return Some(TimeCode::new(TimeCode::MAX_TIME));
    }
    let hours = parse_i32(tokens[0])?;
    let minutes = parse_i32(tokens[1])?;
    let seconds = parse_i32(tokens[2])?;
    let frames = parse_i32(tokens[3])?;
    let milliseconds = frames_to_milliseconds_max_999_at(frames as f64, FRAME_RATE);
    Some(time_code_from_parts(hours, minutes, seconds, milliseconds))
}

/// The C# `SubtitleFormat.DecodeTimeCodeFrames(timestamp, splitChars)`:
/// empties removed before splitting into the four clock fields.
fn decode_time_code_frames(timestamp: &str, split_chars: &[char]) -> Option<TimeCode> {
    let parts: Vec<&str> = timestamp
        .split(|c| split_chars.contains(&c))
        .filter(|part| !part.is_empty())
        .collect();
    decode_time_code_frames_four_parts(&parts)
}

/// The C# `CsvUtil.CsvSplit`. Returns the fields and the `continuation` flag
/// (true when a quoted field is still open at the end of the line).
fn csv_split(line: &str, quote_on: bool, separator: char) -> (Vec<String>, bool) {
    let chars: Vec<char> = line.chars().collect();
    let mut lines = Vec::new();
    let mut string_on = quote_on;
    let mut quote_on = quote_on;
    let mut item = String::new();
    let mut saw_separator = false;
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        let next = chars.get(index + 1).copied();

        if string_on {
            if !quote_on && ch == separator {
                lines.push(std::mem::take(&mut item));
                saw_separator = true;
                index += 1;
                string_on = false;
                continue;
            } else if ch == '"' && !quote_on {
                item.push(ch);
                index += 1;
                continue;
            } else if ch == '"' {
                if next == Some('"') {
                    item.push(ch);
                    index += 1;
                } else {
                    quote_on = false;
                }
                index += 1;
                continue;
            } else {
                item.push(ch);
            }
        } else if ch == '"' && !quote_on {
            string_on = true;
            quote_on = true;
            index += 1;
            continue;
        } else if ch == separator {
            lines.push(std::mem::take(&mut item));
            saw_separator = true;
            index += 1;
            continue;
        } else {
            item.push(ch);
            string_on = true;
            index += 1;
            continue;
        }

        index += 1;
    }

    if !item.is_empty() || saw_separator {
        lines.push(item);
    }

    (lines, quote_on)
}

/// The C# `CsvUtil.CsvSplitLines`: rows from lines, joining a quoted field
/// left open across physical line breaks with `NEWLINE`.
fn csv_split_lines(lines: &[String], separator: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut continuation = false;
    let mut row: Vec<String> = Vec::new();
    for line in lines {
        if !continuation {
            let (parts, con) = csv_split(line, false, separator);
            continuation = con;
            row.extend(parts);
            if !continuation {
                rows.push(std::mem::take(&mut row));
            }
        } else {
            let (parts, con) = csv_split(line, true, separator);
            continuation = con;
            if !parts.is_empty() {
                let mut parts = parts.into_iter();
                let first = parts.next().expect("parts is non-empty");
                if let Some(last) = row.last_mut() {
                    last.push_str(NEWLINE);
                    last.push_str(&first);
                } else {
                    row.push(first);
                }
                row.extend(parts);
            }
            if !continuation {
                rows.push(std::mem::take(&mut row));
            }
        }
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// Skip one `"?\d+"?` field and return the remainder, or `None` when it does
/// not match.
fn skip_quoted_digits(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('"').unwrap_or(text);
    let bytes = rest.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == 0 {
        return None;
    }
    let rest = &rest[index..];
    Some(rest.strip_prefix('"').unwrap_or(rest))
}

/// Match the two-digit `dd:dd:dd:dd` time code at the start of `line` and
/// return the byte index just past it.
fn scan_time_code_dd_colon_dd(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut index = 0;
    for group in 0..4 {
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index - start != 2 {
            return None;
        }
        if group < 3 {
            if bytes.get(index) != Some(&b':') {
                return None;
            }
            index += 1;
        }
    }
    Some(index)
}

fn is_time_code_dd_colon_dd(text: &str, frame_separator: char) -> bool {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() != 11 {
        return false;
    }
    for (index, ch) in chars.iter().enumerate() {
        let expected = match index {
            2 | 5 => Some(':'),
            8 => Some(frame_separator),
            0 | 1 | 3 | 4 | 6 | 7 | 9 | 10 => None,
            _ => return false,
        };
        if let Some(separator) = expected {
            if *ch != separator {
                return false;
            }
        } else if !ch.is_ascii_digit() {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Csv (semicolon, milliseconds)
// ---------------------------------------------------------------------------

/// The C# `Csv`: `number;start ms;end ms;"text"` with `;` separators.
#[derive(Debug)]
pub struct Csv;

impl Csv {
    fn is_csv_line(line: &str) -> bool {
        let line = line.strip_suffix('\n').unwrap_or(line);
        let Some(rest) = skip_quoted_digits(line) else {
            return false;
        };
        let Some(rest) = rest.strip_prefix(';') else {
            return false;
        };
        let Some(rest) = skip_quoted_digits(rest) else {
            return false;
        };
        let Some(rest) = rest.strip_prefix(';') else {
            return false;
        };
        let Some(rest) = skip_quoted_digits(rest) else {
            return false;
        };
        let Some(rest) = rest.strip_prefix(';') else {
            return false;
        };
        !rest.contains('\n')
    }

    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let mut continuation = false;
        let mut current: Option<usize> = None;
        for line in lines {
            if Self::is_csv_line(line) {
                let parts: Vec<&str> = line.splitn(4, ';').collect();
                if parts.len() == 4 {
                    let parsed = (|| {
                        let start = parse_i32(&fix_quotes(parts[1]))?;
                        let end = parse_i32(&fix_quotes(parts[2]))?;
                        let text = fix_quotes(parts[3]).replace("\"\"", "\"");
                        Some((start, end, text))
                    })();
                    match parsed {
                        Some((start, end, text)) => {
                            let paragraph = Paragraph::new(
                                0,
                                text,
                                TimeCode::new(start as f64),
                                TimeCode::new(end as f64),
                            );
                            subtitle.paragraphs.push(paragraph);
                            current = Some(subtitle.paragraphs.len() - 1);
                            continuation = parts[3].starts_with('"') && !parts[3].ends_with('"');
                        }
                        None => errors += 1,
                    }
                }
            } else if continuation {
                if let Some(index) = current
                    && subtitle.paragraphs[index].text.chars().count() < 300
                {
                    let appended = format!(
                        "{}{}{}",
                        subtitle.paragraphs[index].text,
                        NEWLINE,
                        line.trim_end_matches('"').replace("\"\"", "\"")
                    );
                    subtitle.paragraphs[index].text = appended.trim().to_string();
                }
                continuation = !line.trim_end().ends_with('"');
            } else {
                errors += 1;
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        errors
    }
}

impl SubtitleFormat for Csv {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut fine = 0usize;
        let mut failed = 0usize;
        for line in lines {
            if Self::is_csv_line(line) {
                fine += 1;
            } else {
                failed += 1;
            }
        }
        fine > failed
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a {0} cue",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output =
            String::from("Number;Start time in milliseconds;End time in milliseconds;\"Text\"");
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_milliseconds().round() as i64;
            let end = paragraph.end_time.total_milliseconds().round() as i64;
            let text = paragraph.text.replace('"', "\"\"").replace(NEWLINE, "\n");
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "{};{};{};\"{}\"",
                paragraph.number, start, end, text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Csv2 (comma, number + hh:mm:ss:ff start/end, quoted text)
// ---------------------------------------------------------------------------

/// The C# `Csv2`: `number,hh:mm:ss:ff,hh:mm:ss:ff,"text"`.
#[derive(Debug)]
pub struct Csv2;

impl Csv2 {
    fn match_prefix(line: &str) -> Option<usize> {
        let bytes = line.as_bytes();
        let mut index = 0;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == 0 || bytes.get(index) != Some(&b',') {
            return None;
        }
        index += 1;
        for _ in 0..2 {
            index += scan_time_code_dd_colon_dd(&line[index..])?;
            if bytes.get(index) != Some(&b',') {
                return None;
            }
            index += 1;
        }
        Some(index)
    }

    fn decode_time_code(part: &str) -> Option<TimeCode> {
        let parts: Vec<&str> = part
            .split(['.', ':'])
            .filter(|piece| !piece.is_empty())
            .collect();
        if parts.len() < 4 {
            return None;
        }
        let hours = parse_i32(parts[0])?;
        let minutes = parse_i32(parts[1])?;
        let seconds = parse_i32(parts[2])?;
        let frames = parse_i32(parts[3])?;
        let milliseconds = frames_to_milliseconds_max_999_at(frames as f64, FRAME_RATE);
        Some(time_code_from_parts(hours, minutes, seconds, milliseconds))
    }

    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let mut continuation = false;
        let mut current: Option<usize> = None;
        for line in lines {
            if let Some(match_length) = Self::match_prefix(line) {
                let matched = &line[..match_length];
                let parts: Vec<&str> = matched.split(',').filter(|part| !part.is_empty()).collect();
                if parts.len() == 3 {
                    let decoded =
                        Self::decode_time_code(parts[1]).zip(Self::decode_time_code(parts[2]));
                    match decoded {
                        Some((start, end)) => {
                            let remainder = &line[match_length..];
                            continuation = remainder.starts_with('"') && !remainder.ends_with('"');
                            let text = remainder.trim_matches('"').to_string();
                            subtitle
                                .paragraphs
                                .push(Paragraph::new(0, text, start, end));
                            current = Some(subtitle.paragraphs.len() - 1);
                        }
                        None => errors += 1,
                    }
                }
            } else if !line.trim().is_empty() {
                if continuation {
                    if let Some(index) = current
                        && subtitle.paragraphs[index].text.chars().count() < 300
                    {
                        let appended = format!(
                            "{}{}{}",
                            subtitle.paragraphs[index].text,
                            NEWLINE,
                            line.trim_end_matches('"')
                        );
                        subtitle.paragraphs[index].text = appended.trim().to_string();
                    }
                    continuation = !line.trim_end().ends_with('"');
                } else {
                    errors += 1;
                }
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        errors
    }
}

impl SubtitleFormat for Csv2 {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut fine = 0usize;
        let mut failed = 0usize;
        let mut continuation = false;
        for line in lines {
            if let Some(match_length) = Self::match_prefix(line) {
                fine += 1;
                let rest = &line[match_length..];
                continuation = rest.starts_with('"');
            } else if !line.trim().is_empty() {
                if continuation {
                    continuation = false;
                } else {
                    failed += 1;
                }
            }
        }
        fine > failed
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a {0} cue",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output =
            String::from("Number,Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Text\"");
        for paragraph in &subtitle.paragraphs {
            let text = paragraph.text.replace(NEWLINE, "\n");
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "{},{},{},\"{}\"",
                paragraph.number,
                encode_time_code(&paragraph.start_time, ':'),
                encode_time_code(&paragraph.end_time, ':'),
                text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Csv3 (comma, hh:mm:ss:ff start/end, two quoted text columns)
// ---------------------------------------------------------------------------

/// The C# `Csv3`: `hh:mm:ss:ff,hh:mm:ss:ff,"Line 1","Line 2"`.
#[derive(Debug)]
pub struct Csv3;

impl Csv3 {
    fn match_prefix(line: &str) -> Option<usize> {
        let bytes = line.as_bytes();
        let mut index = 0;
        for _ in 0..2 {
            index += scan_time_code_dd_colon_dd(&line[index..])?;
            if bytes.get(index) != Some(&b',') {
                return None;
            }
            index += 1;
        }
        Some(index)
    }

    fn read_text(csv: &str) -> String {
        if csv.is_empty() {
            return String::new();
        }
        let trimmed = csv.trim();
        if trimmed == "\"\",\"\"" {
            return String::new();
        }
        let mut s = trimmed.to_string();
        if s.starts_with('"') {
            s.remove(0);
        }
        if s.ends_with('"') {
            s.pop();
        }
        let chars: Vec<char> = s.chars().collect();
        let mut sb = String::new();
        let mut is_break = false;
        let mut index = 0;
        while index < chars.len() {
            let ch = chars[index];
            if ch == '"' && index + 1 < chars.len() && chars[index + 1] == '"' {
                sb.push('"');
                index += 2;
                continue;
            }
            if ch == '"' {
                if is_break {
                    is_break = false;
                } else if index == 0 || index == chars.len() - 1 || sb.ends_with(NEWLINE) {
                    sb.push('"');
                } else {
                    is_break = true;
                }
            } else if is_break && ch == ' ' {
                // Swallowed while waiting for the separator.
            } else if is_break && ch == ',' {
                sb.push_str(NEWLINE);
            } else {
                is_break = false;
                sb.push(ch);
            }
            index += 1;
        }
        sb.trim().to_string()
    }

    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let split_chars = ['.', ':'];
        for line in lines {
            if let Some(match_length) = Self::match_prefix(line) {
                let matched = &line[..match_length];
                let parts: Vec<&str> = matched.split(',').filter(|part| !part.is_empty()).collect();
                if parts.len() == 2 {
                    let decoded = decode_time_code_frames(parts[0], &split_chars)
                        .zip(decode_time_code_frames(parts[1], &split_chars));
                    match decoded {
                        Some((start, end)) => {
                            let text = Self::read_text(&line[match_length..]);
                            subtitle
                                .paragraphs
                                .push(Paragraph::new(0, text, start, end));
                        }
                        None => errors += 1,
                    }
                }
            } else if !line.trim().is_empty() {
                errors += 1;
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        errors
    }
}

impl SubtitleFormat for Csv3 {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv3"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut fine = 0usize;
        let mut failed = 0usize;
        let mut continuation = false;
        for line in lines {
            if line.starts_with("$FontName") || line.starts_with("$ColorIndex1") {
                return false;
            }

            let matched = if line.chars().count() > 8 && line.chars().nth(2) == Some(':') {
                Self::match_prefix(line)
            } else {
                None
            };

            if let Some(match_length) = matched {
                let fields = csv_split(line, false, ',');
                if fields.0.len() > 4 {
                    return false;
                }
                fine += 1;
                let rest = &line[match_length..];
                continuation = rest.starts_with('"');
            } else if !line.trim().is_empty() {
                if continuation {
                    continuation = false;
                } else {
                    failed += 1;
                }
            }
        }
        if failed > 20 {
            return false;
        }
        fine > failed
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a {0} cue",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output =
            String::from("Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Line 1\",\"Line 2\"");
        for paragraph in &subtitle.paragraphs {
            // Documented divergence: C# runs Utilities.AutoBreakLine on a cue
            // with more than two lines, which depends on editor settings.
            // Keeping the first line and joining the rest preserves every word.
            let arr = split_lines(paragraph.text.trim());
            let line1 = arr.first().cloned().unwrap_or_default();
            let line2 = if arr.len() > 1 {
                arr[1..].join(" ")
            } else {
                String::new()
            };
            let line1 = line1.replace('"', "\"\"");
            let line2 = line2.replace('"', "\"\"");
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "{},{},\"{}\",\"{}\"",
                encode_time_code(&paragraph.start_time, ':'),
                encode_time_code(&paragraph.end_time, ':'),
                line1,
                line2
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Csv4 / Csv5 (comma, time codes, /// line breaks)
// ---------------------------------------------------------------------------

/// Shared implementation for the C# `Csv4` (`hh:mm:ss:ff`) and `Csv5`
/// (`hh:mm:ss.ff`) formats.
#[derive(Debug)]
struct Csv4Or5 {
    frame_separator: char,
    name: &'static str,
    check_field_count: bool,
}

impl Csv4Or5 {
    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let split_chars = [':', self.frame_separator];
        for line in lines {
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() >= 3 {
                let start: String = parts[0]
                    .chars()
                    .filter(|c| *c != ' ' && *c != '-')
                    .collect();
                let end: String = parts[1]
                    .chars()
                    .filter(|c| *c != ' ' && *c != '-')
                    .collect();
                let skip = parts[0].chars().count() + 1 + parts[1].chars().count();
                let remainder: String = line.chars().skip(skip).collect();
                let mut text = remainder
                    .replace("///", NEWLINE)
                    .replace('"', "")
                    .trim()
                    .to_string();
                if let Some(rest) = text.strip_prefix(',') {
                    text = rest.to_string();
                    if is_time_code_dd_colon_dd(&start, self.frame_separator)
                        && is_time_code_dd_colon_dd(&end, self.frame_separator)
                    {
                        let decoded = decode_time_code_frames(&start, &split_chars)
                            .zip(decode_time_code_frames(&end, &split_chars));
                        match decoded {
                            Some((start_time, end_time)) => {
                                subtitle
                                    .paragraphs
                                    .push(Paragraph::new(0, text, start_time, end_time));
                            }
                            None => errors += 1,
                        }
                    }
                } else {
                    errors += 1;
                }
            } else if !line.trim().is_empty() {
                errors += 1;
                if line.starts_with('$') {
                    errors += 500;
                }
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        errors
    }
}

impl SubtitleFormat for Csv4Or5 {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        self.name
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() && !file_name.to_lowercase().ends_with(".csv") {
            return false;
        }
        if self.check_field_count {
            for line in lines {
                if line.trim().is_empty() {
                    continue;
                }
                let fields = csv_split(line, false, ',');
                if fields.0.len() > 3 {
                    return false;
                }
            }
        }
        let mut subtitle = Subtitle::empty();
        let errors = self.load_errors(&mut subtitle, lines);
        subtitle.paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a {0} cue",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let mut text = paragraph.text.replace(NEWLINE, "///").replace('"', "");
            if text.contains(',') {
                text = format!("\"{text}\"");
            }
            if index > 0 {
                output.push_str(NEWLINE);
            }
            output.push_str(&format!(
                "{},{},{}",
                encode_time_code(&paragraph.start_time, self.frame_separator),
                encode_time_code(&paragraph.end_time, self.frame_separator),
                text
            ));
        }
        Ok(output.trim().to_string())
    }
}

/// The C# `Csv4`: `hh:mm:ss:ff,hh:mm:ss:ff,text` (with `///` line breaks).
#[derive(Debug)]
pub struct Csv4;

impl SubtitleFormat for Csv4 {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv4"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Csv4Or5 {
            frame_separator: ':',
            name: "Csv4",
            check_field_count: true,
        }
        .is_mine(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        Csv4Or5 {
            frame_separator: ':',
            name: "Csv4",
            check_field_count: true,
        }
        .load_subtitle(subtitle, lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        Csv4Or5 {
            frame_separator: ':',
            name: "Csv4",
            check_field_count: true,
        }
        .to_text(subtitle, title)
    }
}

/// The C# `Csv5`: `hh:mm:ss.ff,hh:mm:ss.ff,text` (with `///` line breaks).
#[derive(Debug)]
pub struct Csv5;

impl SubtitleFormat for Csv5 {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv5"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Csv4Or5 {
            frame_separator: '.',
            name: "Csv5",
            check_field_count: false,
        }
        .is_mine(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        Csv4Or5 {
            frame_separator: '.',
            name: "Csv5",
            check_field_count: false,
        }
        .load_subtitle(subtitle, lines, file_name)
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        Csv4Or5 {
            frame_separator: '.',
            name: "Csv5",
            check_field_count: false,
        }
        .to_text(subtitle, title)
    }
}

// ---------------------------------------------------------------------------
// Csv DaVinci
// ---------------------------------------------------------------------------

/// The C# `CsvDaVinci`:
/// `"n","Start","End","Actor","Text","True"/"False"`.
#[derive(Debug)]
pub struct CsvDaVinci;

impl CsvDaVinci {
    fn parse_time_code(text: Option<&str>) -> Option<TimeCode> {
        let text = text?;
        if text.is_empty() {
            return None;
        }
        let parts: Vec<&str> = text
            .split([':', ';'])
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() != 4 {
            return None;
        }
        decode_time_code_frames_four_parts(&parts)
    }

    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let filtered: Vec<String> = lines
            .iter()
            .filter(|line| !line.is_empty())
            .cloned()
            .collect();
        let rows = csv_split_lines(&filtered, ',');
        for fields in rows {
            if fields.len() <= 4 {
                errors += 1;
                if errors > 10 {
                    return errors;
                }
                continue;
            }
            let start = Self::parse_time_code(fields.get(1).map(String::as_str));
            let end = Self::parse_time_code(fields.get(2).map(String::as_str));
            match (start, end) {
                (Some(start), Some(end)) => {
                    let mut paragraph = Paragraph::new(0, fields[4].clone(), start, end);
                    paragraph.actor = fields[3].clone();
                    let play = fields
                        .get(5)
                        .and_then(|value| parse_csharp_bool(value))
                        .unwrap_or(false);
                    paragraph.effect = if play {
                        "True".to_string()
                    } else {
                        "False".to_string()
                    };
                    subtitle.paragraphs.push(paragraph);
                }
                _ => {
                    errors += 1;
                    if errors > 10 {
                        return errors;
                    }
                }
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        errors
    }
}

impl SubtitleFormat for CsvDaVinci {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv DaVinci"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut subtitle = Subtitle::empty();
        let errors = self.load_errors(&mut subtitle, lines);
        subtitle.paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} rows were not a {0} row",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::new();
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let text = if paragraph.text.is_empty() {
                String::new()
            } else {
                paragraph.text.replace('"', "\"\"")
            };
            let actor = if paragraph.actor.is_empty() {
                String::new()
            } else {
                paragraph.actor.replace(',', " ").replace('"', "")
            };
            let play = parse_csharp_bool(&paragraph.effect).unwrap_or(false);
            if index > 0 {
                output.push_str(NEWLINE);
            }
            output.push_str(&format!(
                "\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"",
                index + 1,
                to_hhmmssff(&paragraph.start_time),
                to_hhmmssff(&paragraph.end_time),
                actor,
                text,
                if play { "True" } else { "False" }
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Csv Excel
// ---------------------------------------------------------------------------

/// The C# `CsvExcel`: every field quoted, header row, millisecond time codes.
#[derive(Debug)]
pub struct CsvExcel;

const EXCEL_HEADER_FIELDS: [&str; 6] = [
    "Number",
    "Start time",
    "End time",
    "Text",
    "Actor",
    "Forced",
];

impl CsvExcel {
    fn quote(value: &str) -> String {
        format!("\"{}\"", value.replace('"', "\"\""))
    }

    fn is_header_row(fields: &[String]) -> bool {
        if fields.len() < EXCEL_HEADER_FIELDS.len() {
            return false;
        }
        EXCEL_HEADER_FIELDS
            .iter()
            .enumerate()
            .all(|(index, expected)| fields[index].trim().eq_ignore_ascii_case(expected))
    }

    fn is_header_line(line: &str) -> bool {
        let (fields, _) = csv_split(line, false, ',');
        Self::is_header_row(&fields)
    }

    fn is_true(value: &str) -> bool {
        let trimmed = value.trim();
        trimmed.eq_ignore_ascii_case("True")
            || trimmed.eq_ignore_ascii_case("Yes")
            || trimmed.eq_ignore_ascii_case("Forced")
            || trimmed == "1"
    }

    fn parse_time_code(text: &str) -> Option<TimeCode> {
        if text.trim().is_empty() {
            return None;
        }
        let trimmed = text.trim();
        let parts: Vec<&str> = trimmed.split([':', ';', '.', ',']).collect();
        if parts.len() != 4 {
            return None;
        }
        let hours = parse_digits_i32(parts[0])?;
        let minutes = parse_digits_i32(parts[1])?;
        let seconds = parse_digits_i32(parts[2])?;
        let last = parse_digits_i32(parts[3])?;
        let separator_index = trimmed.len() - parts[3].len() - 1;
        let separator = trimmed.as_bytes()[separator_index] as char;
        let milliseconds = if separator == ':' || separator == ';' {
            frames_to_milliseconds_max_999_at(last as f64, FRAME_RATE)
        } else {
            let fraction = if parts[3].len() > 3 {
                parts[3][..3].to_string()
            } else {
                let mut padded = parts[3].to_string();
                while padded.len() < 3 {
                    padded.push('0');
                }
                padded
            };
            parse_digits_i32(&fraction)? as f64
        };
        Some(time_code_from_parts(hours, minutes, seconds, milliseconds))
    }

    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let rows = csv_split_lines(lines, ',');
        for fields in rows {
            if fields.is_empty() {
                continue;
            }
            if Self::is_header_row(&fields) {
                continue;
            }
            let start = fields.get(1).and_then(|value| Self::parse_time_code(value));
            let end = fields.get(2).and_then(|value| Self::parse_time_code(value));
            if fields.len() <= 2 || start.is_none() || end.is_none() {
                errors += 1;
                if errors > 20 {
                    return errors;
                }
                continue;
            }
            let text = fields.get(3).cloned().unwrap_or_default();
            let mut paragraph =
                Paragraph::new(0, text, start.expect("checked"), end.expect("checked"));
            if fields.len() > 4 && !fields[4].trim().is_empty() {
                paragraph.actor = fields[4].clone();
            }
            if fields.len() > 5 {
                paragraph.forced = Self::is_true(&fields[5]);
            }
            subtitle.paragraphs.push(paragraph);
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        errors
    }
}

impl SubtitleFormat for CsvExcel {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv Excel"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() && !file_name.to_lowercase().ends_with(".csv") {
            return false;
        }
        let first = lines.iter().find(|line| !line.trim().is_empty());
        let Some(first) = first else {
            return false;
        };
        if !Self::is_header_line(first) {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        let errors = self.load_errors(&mut subtitle, lines);
        subtitle.paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} rows were not a {0} row",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let header: Vec<String> = EXCEL_HEADER_FIELDS
            .iter()
            .map(|field| Self::quote(field))
            .collect();
        let mut output = header.join(",");
        for paragraph in &subtitle.paragraphs {
            let (hours, minutes, seconds, milliseconds) = time_parts(&paragraph.start_time);
            let start = format!(
                "{}:{}:{}.{}",
                format_min_digits(hours, 2),
                format_min_digits(minutes, 2),
                format_min_digits(seconds, 2),
                format_min_digits(milliseconds, 3)
            );
            let (hours, minutes, seconds, milliseconds) = time_parts(&paragraph.end_time);
            let end = format!(
                "{}:{}:{}.{}",
                format_min_digits(hours, 2),
                format_min_digits(minutes, 2),
                format_min_digits(seconds, 2),
                format_min_digits(milliseconds, 3)
            );
            let fields = [
                Self::quote(&paragraph.number.to_string()),
                Self::quote(&start),
                Self::quote(&end),
                Self::quote(&paragraph.text),
                Self::quote(&paragraph.actor),
                Self::quote(if paragraph.forced { "True" } else { "False" }),
            ];
            output.push_str(NEWLINE);
            output.push_str(&fields.join(","));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Csv Nuendo
// ---------------------------------------------------------------------------

/// The C# `CsvNuendo`:
/// `"Character","Timecode In","Timecode Out","Dialogue"`.
#[derive(Debug)]
pub struct CsvNuendo;

const NUENDO_HEADER: &str = "\"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\"";

impl CsvNuendo {
    /// Parse `digits+( ':' digits+ ){3}` and return the position after the
    /// fourth group.
    fn parse_timecode(chars: &[char], start: usize) -> Option<usize> {
        let mut index = start;
        for group in 0..4 {
            let digits_start = index;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
            if index == digits_start {
                return None;
            }
            if group < 3 {
                if chars.get(index) != Some(&':') {
                    return None;
                }
                index += 1;
            }
        }
        Some(index)
    }

    fn matches_quoted_prefix(chars: &[char], end: usize) -> bool {
        end >= 2
            && chars.first() == Some(&'"')
            && chars.get(end - 1) == Some(&'"')
            && !chars[..end].contains(&'\n')
    }

    /// The common prefix of `CsvLine` / `CsvLineAllQuotes`:
    /// `^("(.*)")*,` then the caller matches the time code fields.
    fn prefix_comma_positions(chars: &[char]) -> Vec<usize> {
        let mut positions = Vec::new();
        if chars.first() == Some(&',') {
            positions.push(0);
        }
        if chars.first() == Some(&'"') {
            for end in 2..chars.len() {
                if chars[end] == ',' && Self::matches_quoted_prefix(chars, end) {
                    positions.push(end);
                }
            }
        }
        positions
    }

    fn matches_unquoted_timecode_pair(chars: &[char], comma: usize) -> bool {
        if chars.get(comma) != Some(&',') {
            return false;
        }
        let Some(first_end) = Self::parse_timecode(chars, comma + 1) else {
            return false;
        };
        if chars.get(first_end) != Some(&',') {
            return false;
        }
        let Some(second_end) = Self::parse_timecode(chars, first_end + 1) else {
            return false;
        };
        chars.get(second_end) == Some(&',')
    }

    fn matches_quoted_timecode_pair(chars: &[char], comma: usize) -> bool {
        if chars.get(comma) != Some(&',') {
            return false;
        }
        let mut index = comma + 1;
        if chars.get(index) != Some(&'"') {
            return false;
        }
        index += 1;
        let Some(first_end) = Self::parse_timecode(chars, index) else {
            return false;
        };
        if chars.get(first_end) != Some(&'"') || chars.get(first_end + 1) != Some(&',') {
            return false;
        }
        index = first_end + 2;
        if chars.get(index) != Some(&'"') {
            return false;
        }
        index += 1;
        let Some(second_end) = Self::parse_timecode(chars, index) else {
            return false;
        };
        chars.get(second_end) == Some(&'"') && chars.get(second_end + 1) == Some(&',')
    }

    /// The C# `CsvLine` regex: `^("(.*)")*,\d+:\d+:\d+:\d+,\d+:\d+:\d+:\d+,`.
    fn matches_regex_quoted_or_empty_actor(chars: &[char]) -> bool {
        Self::prefix_comma_positions(chars)
            .into_iter()
            .any(|comma| Self::matches_unquoted_timecode_pair(chars, comma))
    }

    /// The C# `CsvLineAllQuotes` regex:
    /// `^("(.*)")*,"\d+:\d+:\d+:\d+","\d+:\d+:\d+:\d+",`.
    fn matches_regex_all_quotes(chars: &[char]) -> bool {
        Self::prefix_comma_positions(chars)
            .into_iter()
            .any(|comma| Self::matches_quoted_timecode_pair(chars, comma))
    }

    /// True when a token matching `[^"][^,]+[^"]` ends right before the comma
    /// at `comma`.
    fn matches_unquoted_token_before(chars: &[char], comma: usize) -> bool {
        if comma < 3 || chars.get(comma - 1) == Some(&'"') {
            return false;
        }
        let mut run_start = comma - 1;
        while run_start > 0 && chars[run_start - 1] != ',' {
            run_start -= 1;
        }
        let lower = run_start.saturating_sub(1);
        let upper = comma - 3;
        if lower > upper {
            return false;
        }
        (lower..=upper).any(|start| chars[start] != '"')
    }

    /// The C# `CsvLineNoQuotesFirst` regex (unanchored):
    /// `[^"][^,]+[^"],\d+:\d+:\d+:\d+,\d+:\d+:\d+:\d+,`.
    ///
    /// `CsvLineNoQuotes` needs a further non-empty token after the final comma
    /// and is therefore subsumed by this one.
    fn matches_regex_no_quotes_first(chars: &[char]) -> bool {
        for comma in 0..chars.len() {
            if chars[comma] != ',' {
                continue;
            }
            if !Self::matches_unquoted_timecode_pair(chars, comma) {
                continue;
            }
            if Self::matches_unquoted_token_before(chars, comma) {
                return true;
            }
        }
        false
    }

    fn matches_line(line: &str) -> bool {
        let chars: Vec<char> = line.chars().collect();
        Self::matches_regex_quoted_or_empty_actor(&chars)
            || Self::matches_regex_all_quotes(&chars)
            || Self::matches_regex_no_quotes_first(&chars)
    }

    fn has_time_code_field(line: &str) -> bool {
        let chars: Vec<char> = line.chars().collect();
        let mut comma = chars.iter().position(|c| *c == ',');
        while let Some(comma_index) = comma {
            let mut index = comma_index + 1;
            let quoted = chars.get(index) == Some(&'"');
            if quoted {
                index += 1;
            }
            let mut groups = 0usize;
            loop {
                let digits_start = index;
                while index < chars.len() && chars[index].is_ascii_digit() {
                    index += 1;
                }
                if index == digits_start {
                    break;
                }
                groups += 1;
                if groups == 4 || index >= chars.len() || chars[index] != ':' {
                    break;
                }
                index += 1;
            }
            if groups == 4 {
                let expected = if quoted { '"' } else { ',' };
                if chars.get(index) == Some(&expected) {
                    return true;
                }
            }
            comma = chars
                .iter()
                .enumerate()
                .skip(comma_index + 1)
                .find(|(_, c)| **c == ',')
                .map(|(index, _)| index);
        }
        false
    }

    fn decode_time(text: &str) -> Option<TimeCode> {
        let tokens: Vec<&str> = text.split(':').collect();
        decode_time_code_frames_four_parts(&tokens)
    }

    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let mut continuation = false;
        let mut current: Option<usize> = None;
        for line in lines {
            if Self::matches_line(line) {
                let (parts, con) = csv_split(line, false, ',');
                continuation = false;
                if parts.len() == 4 {
                    let decoded = Self::decode_time(&parts[1]).zip(Self::decode_time(&parts[2]));
                    match decoded {
                        Some((start, end)) => {
                            let mut paragraph = Paragraph::new(0, parts[3].clone(), start, end);
                            if !parts[0].is_empty() {
                                paragraph.actor = parts[0].clone();
                            }
                            subtitle.paragraphs.push(paragraph);
                            current = Some(subtitle.paragraphs.len() - 1);
                            continuation = con;
                        }
                        None => errors += 1,
                    }
                }
            } else if continuation {
                let (parts, con) = csv_split(line, true, ',');
                continuation = con;
                if parts.len() == 1
                    && let Some(index) = current
                    && subtitle.paragraphs[index].text.chars().count() < 300
                {
                    let appended =
                        format!("{}{}{}", subtitle.paragraphs[index].text, NEWLINE, parts[0]);
                    subtitle.paragraphs[index].text = appended.trim().to_string();
                }
            } else {
                errors += 1;
            }
        }
        subtitle
            .paragraphs
            .iter_mut()
            .enumerate()
            .for_each(|(index, paragraph)| paragraph.number = index as i32 + 1);
        errors
    }
}

impl SubtitleFormat for CsvNuendo {
    fn extension(&self) -> &str {
        "csv"
    }

    fn name(&self) -> &str {
        "Csv Nuendo"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut fine = 0usize;
        let mut errors = 0usize;
        let mut collected = String::new();
        for (index, line) in lines.iter().enumerate() {
            if index == 0 && (line.starts_with("<tt xmlns") || line.starts_with("<?xml version")) {
                return false;
            }
            if line.trim().is_empty() {
                continue;
            }
            collected.push_str(line);
            let colon_ok = line.find(':').is_some_and(|position| position > 0);
            if colon_ok && Self::has_time_code_field(line) && Self::matches_line(line) {
                fine += 1;
            } else {
                errors += 1;
                if fine == 0 && errors > 10 {
                    return false;
                }
            }
        }
        let normalized = collected.replace(['"', ' '], "");
        fine > 0 && normalized.contains("Character,TimecodeIn,TimecodeOut,Dialogue")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a {0} cue",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from(NUENDO_HEADER);
        for paragraph in &subtitle.paragraphs {
            let text = if paragraph.text.is_empty() {
                String::new()
            } else {
                format!(
                    "\"{}\"",
                    paragraph.text.replace('"', "\"\"").replace(NEWLINE, "\n")
                )
            };
            let actor = if paragraph.actor.is_empty() {
                String::new()
            } else {
                format!("\"{}\"", paragraph.actor.replace(',', " ").replace('"', ""))
            };
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "{},{},{},{}",
                actor,
                to_hhmmssff(&paragraph.start_time),
                to_hhmmssff(&paragraph.end_time),
                text
            ));
        }
        Ok(output.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn cue(number: i32, text: &str, start_ms: f64, end_ms: f64) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start_ms), TimeCode::new(end_ms))
    }

    fn subtitle(paragraphs: Vec<Paragraph>) -> Subtitle {
        Subtitle::new(paragraphs)
    }

    fn load(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "test.csv")
            .expect("load should succeed");
        subtitle
    }

    fn roundtrip(format: &dyn SubtitleFormat, source: &Subtitle) -> Subtitle {
        let text = format.to_text(source, "title".to_string()).expect("write");
        let mut target = Subtitle::empty();
        format
            .load_subtitle(&mut target, &lines(&text), "test.csv")
            .expect("load");
        target
    }

    // --- shared helpers -------------------------------------------------

    #[test]
    fn csv_split_keeps_trailing_empty_field_and_continuation() {
        let (fields, con) = csv_split("a,b,", false, ',');
        assert_eq!(fields, vec!["a", "b", ""]);
        assert!(!con);

        let (fields, con) = csv_split("\"a,b\",c", false, ',');
        assert_eq!(fields, vec!["a,b", "c"]);
        assert!(!con);

        let (fields, con) = csv_split("\"line one", false, ',');
        assert_eq!(fields, vec!["line one"]);
        assert!(con);

        let (fields, con) = csv_split("line two\",x", true, ',');
        assert_eq!(fields, vec!["line two", "x"]);
        assert!(!con);

        let (fields, con) = csv_split("\"a\"\"b\"", false, ',');
        assert_eq!(fields, vec!["a\"b"]);
        assert!(!con);

        let (fields, con) = csv_split("", false, ',');
        assert!(fields.is_empty());
        assert!(!con);
    }

    #[test]
    fn csv_split_lines_joins_an_open_quoted_field_with_newline() {
        let rows = csv_split_lines(
            &["1,\"first line".to_string(), "second line\",x".to_string()],
            ',',
        );
        assert_eq!(rows, vec![vec!["1", "first line\nsecond line", "x"]]);
    }

    #[test]
    fn fix_quotes_strips_one_quote_each_side_and_unescapes() {
        assert_eq!(fix_quotes(""), "");
        assert_eq!(fix_quotes("\"hello\""), "hello");
        assert_eq!(fix_quotes("\"a\"\"b\""), "a\"b");
        assert_eq!(fix_quotes("\""), "");
        assert_eq!(fix_quotes("a\"\"b"), "a\"b");
    }

    #[test]
    fn time_encoding_of_the_two_branches() {
        // 500 ms is 12 frames on the exact NTSC clock.
        assert_eq!(encode_time_code(&TimeCode::new(500.0), ':'), "00:00:00:12");
        // 999 ms clamps to frame 23 (no carry) in Csv2-Csv5.
        assert_eq!(encode_time_code(&TimeCode::new(999.0), ':'), "00:00:00:23");
        // ToHHMMSSFF carries into the next second instead.
        assert_eq!(to_hhmmssff(&TimeCode::new(999.0)), "00:00:01:00");
        assert_eq!(to_hhmmssff(&TimeCode::new(544_959.0)), "00:09:04:23");
        // Whole frames stay put; the clock keeps its components.
        assert_eq!(to_hhmmssff(&TimeCode::new(3_661_417.0)), "01:01:01:10");
        assert_eq!(
            encode_time_code(&TimeCode::new(3_661_417.0), ':'),
            "01:01:01:10"
        );
        // A full second of frames clamps to 23 in both branches.
        assert_eq!(
            encode_time_code(&TimeCode::new(1_000.0), ':'),
            "00:00:01:00"
        );
        assert_eq!(to_hhmmssff(&TimeCode::new(1_000.0)), "00:00:01:00");
    }

    #[test]
    fn time_parts_splits_a_time_code_into_clock_components() {
        assert_eq!(time_parts(&TimeCode::new(3_661_417.0)), (1, 1, 1, 417));
        assert_eq!(time_parts(&TimeCode::new(0.0)), (0, 0, 0, 0));
        // Out of the supported range the components collapse to zero.
        assert_eq!(time_parts(&TimeCode::new(f64::NAN)), (0, 0, 0, 0));
        assert_eq!(
            time_parts(&TimeCode::new(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS + 1.0)),
            (0, 0, 0, 0)
        );
    }

    // --- Csv -------------------------------------------------------------

    #[test]
    fn csv_identifiers_match_the_csharp_format() {
        assert_eq!(Csv.name(), "Csv");
        assert_eq!(Csv.extension(), "csv");
    }

    #[test]
    fn csv_detects_semicolon_cues_and_rejects_other_text() {
        let csv = lines(
            "Number;Start time in milliseconds;End time in milliseconds;\"Text\"\n\
             1;1000;4000;Hello world\n\
             2;5000;8000;Goodbye world",
        );
        assert!(Csv.is_mine(&csv, "a.csv"));
        assert!(!Csv.is_mine(&lines("Hello world\nJust some text"), "a.csv"));
        // Quoted numeric fields are accepted by the line regex.
        assert!(Csv.is_mine(&lines("\"1\";\"0\";\"1000\";Hello"), "a.csv"));
        // A file that is mostly junk fails the fine > failed rule.
        assert!(!Csv.is_mine(&lines("junk\nmore junk\n1;0;1000;Hi"), "a.csv"));
    }

    #[test]
    fn csv_parses_realistic_input_and_writes_it_back() {
        let source = "Number;Start time in milliseconds;End time in milliseconds;\"Text\"\n\
             1;1000;4000;Hello world\n\
             2;5000;8000;Goodbye world";
        let parsed = load(&Csv, source);
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].number, 1);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 4000.0);
        assert_eq!(parsed.paragraphs[0].text, "Hello world");
        assert_eq!(parsed.paragraphs[1].text, "Goodbye world");

        let output = Csv.to_text(&parsed, "title".to_string()).expect("write");
        assert_eq!(
            output,
            "Number;Start time in milliseconds;End time in milliseconds;\"Text\"\n\
             1;1000;4000;\"Hello world\"\n\
             2;5000;8000;\"Goodbye world\""
        );
    }

    #[test]
    fn csv_roundtrip_keeps_cues_and_doubled_quotes() {
        let source = subtitle(vec![
            cue(7, "He said \"go\" and left", 1000.0, 2000.0),
            cue(9, "Next cue", 2500.0, 3000.0),
        ]);
        let result = roundtrip(&Csv, &source);
        assert_eq!(result.paragraphs.len(), 2);
        // The writer emits p.Number, but the loader renumbers in reading order.
        assert_eq!(result.paragraphs[0].number, 1);
        assert_eq!(result.paragraphs[0].text, "He said \"go\" and left");
        assert_eq!(result.paragraphs[1].number, 2);
        assert_eq!(result.paragraphs[1].text, "Next cue");

        let written = Csv.to_text(&source, "title".to_string()).expect("write");
        assert!(written.contains("7;1000;2000;\"He said \"\"go\"\" and left\""));
    }

    #[test]
    fn csv_continuation_row_is_appended_to_quoted_text() {
        let input = "Number;Start time in milliseconds;End time in milliseconds;\"Text\"\n\
1;0;1000;\"first line\n\
second line\"\n\
2;1000;2000;plain";
        let loaded = load(&Csv, input);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "first line\nsecond line");
        assert_eq!(loaded.paragraphs[1].text, "plain");
    }

    #[test]
    fn csv_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = Csv
            .load_subtitle(&mut subtitle, &lines("not a csv file at all"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());

        // The number column is never parsed (C# reads only parts[1] and
        // parts[2]); a start field that overflows i32 is an error, not a cue.
        let mut subtitle = Subtitle::empty();
        let error = Csv
            .load_subtitle(&mut subtitle, &lines("1;99999999999;1000;text"), "a.csv")
            .expect_err("must fail");
        match error {
            FormatError::LoadFailed(message) => assert!(message.contains('1')),
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(subtitle.paragraphs.is_empty());
    }

    // --- Csv2 -------------------------------------------------------------

    #[test]
    fn csv2_identifiers_match_the_csharp_format() {
        assert_eq!(Csv2.name(), "Csv2");
        assert_eq!(Csv2.extension(), "csv");
    }

    #[test]
    fn csv2_detects_numbered_frame_rows_and_rejects_other_text() {
        // The header line counts as a failure (it has no number column), so
        // the cues must outnumber it: fine > failed.
        let csv = lines(
            "Number,Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Text\"\n\
             1,00:00:01:06,00:00:02:20,Hello world\n\
             2,00:00:05:10,00:00:08:00,Goodbye world",
        );
        assert!(Csv2.is_mine(&csv, "a.csv"));
        assert!(!Csv2.is_mine(&lines("Hello world"), "a.csv"));
        // The number column is required: a bare time-code pair is Csv3's.
        assert!(!Csv2.is_mine(&lines("00:00:01:06,00:00:02:20,Hello"), "a.csv"));
        // Quoted numeric-free rows with bad time codes fail the prefix scan.
        assert!(!Csv2.is_mine(&lines("1,not-a-time,00:00:02:00,text"), "a.csv"));
    }

    #[test]
    fn csv2_parses_frame_times_at_the_ntsc_rate_and_writes_them_back() {
        let source = "Number,Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Text\"\n\
             1,00:00:01:06,00:00:02:20,Hello world\n\
             2,00:00:05:10,00:00:08:00,Goodbye world";
        let parsed = load(&Csv2, source);
        assert_eq!(parsed.paragraphs.len(), 2);
        // 6 frames are 250 ms and 20 frames 834 ms on the 24000/1001 clock.
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1250.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 2834.0);
        assert_eq!(parsed.paragraphs[1].start_time.total_milliseconds(), 5417.0);
        assert_eq!(parsed.paragraphs[1].end_time.total_milliseconds(), 8000.0);
        assert_eq!(parsed.paragraphs[0].text, "Hello world");

        let output = Csv2.to_text(&parsed, "title".to_string()).expect("write");
        assert_eq!(
            output,
            "Number,Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Text\"\n\
             1,00:00:01:06,00:00:02:20,\"Hello world\"\n\
             2,00:00:05:10,00:00:08:00,\"Goodbye world\""
        );
    }

    #[test]
    fn csv2_roundtrip_keeps_quotes_via_trim() {
        let source = subtitle(vec![cue(1, "He said \"go\" and left", 1250.0, 2834.0)]);
        let written = Csv2.to_text(&source, "title".to_string()).expect("write");
        // Csv2 wraps the text in quotes but does not double embedded ones.
        assert!(written.ends_with("1,00:00:01:06,00:00:02:20,\"He said \"go\" and left\""));
        let result = roundtrip(&Csv2, &source);
        assert_eq!(result.paragraphs.len(), 1);
        // The reader trims every quote at the field edges (the C#
        // `Trim('"')`), so interior quotes survive; a text that ends with a
        // quote would lose it, which is the C# behaviour, preserved here.
        assert_eq!(result.paragraphs[0].text, "He said \"go\" and left");
        assert_eq!(result.paragraphs[0].start_time.total_milliseconds(), 1250.0);
    }

    #[test]
    fn csv2_continuation_row_is_appended_to_quoted_text() {
        let input = "1,00:00:01:06,00:00:02:20,\"first line\n\
second line\"\n\
2,00:00:05:10,00:00:08:00,plain";
        let loaded = load(&Csv2, input);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "first line\nsecond line");
        assert_eq!(loaded.paragraphs[1].text, "plain");
    }

    #[test]
    fn csv2_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = Csv2
            .load_subtitle(&mut subtitle, &lines("only text"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());

        // The trailing comma after the second time code is part of the shape.
        let mut subtitle = Subtitle::empty();
        let error = Csv2
            .load_subtitle(&mut subtitle, &lines("1,00:00:01:06,00:00:02:20"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());
    }

    // --- Csv3 -------------------------------------------------------------

    #[test]
    fn csv3_identifiers_match_the_csharp_format() {
        assert_eq!(Csv3.name(), "Csv3");
        assert_eq!(Csv3.extension(), "csv");
    }

    #[test]
    fn csv3_detects_two_time_columns_and_rejects_other_shapes() {
        // The header line does not match the two-time-code prefix, so it
        // counts as a failure and the cues must outnumber it.
        let csv = lines(
            "Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Line 1\",\"Line 2\"\n\
             00:00:01:06,00:00:02:20,\"Hello\",\"World\"\n\
             00:00:05:10,00:00:08:00,\"\",\"\"",
        );
        assert!(Csv3.is_mine(&csv, "a.csv"));
        assert!(!Csv3.is_mine(&lines("Hello world"), "a.csv"));
        // ASS/SSA headers are rejected outright.
        assert!(!Csv3.is_mine(
            &lines("$FontName = Arial\n00:00:01:06,00:00:02:20,Hello"),
            "a.csv"
        ));
        assert!(!Csv3.is_mine(
            &lines("$ColorIndex1 = 1\n00:00:01:06,00:00:02:20,Hello"),
            "a.csv"
        ));
        // More than four CSV fields is a multi-column CSV, not Csv3.
        assert!(!Csv3.is_mine(&lines("00:00:01:06,00:00:02:20,\"a\",\"b\",\"c\""), "a.csv"));
        // More than 20 failed lines rejects the file even when the cues
        // outnumber them (25 cues, 23 junk lines: one junk line is consumed
        // as a continuation, leaving 22 failed).
        let mut many_failed = Vec::new();
        for minute in 0..25 {
            many_failed.push(format!("00:00:{minute:02}:06,00:00:02:20,\"a\",\"b\""));
        }
        for _ in 0..23 {
            many_failed.push("junk line".to_string());
        }
        assert!(!Csv3.is_mine(&many_failed, "a.csv"));
    }

    #[test]
    fn csv3_parses_two_time_columns_and_joins_the_text_columns() {
        let source = "Start time (hh:mm:ss:ff),End time (hh:mm:ss:ff),\"Line 1\",\"Line 2\"\n\
             00:00:01:06,00:00:02:20,\"Hello\",\"World\"\n\
             00:00:05:10,00:00:08:00,\"\",\"\"";
        let parsed = load(&Csv3, source);
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1250.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 2834.0);
        // A quoted comma between the columns becomes a line break.
        assert_eq!(parsed.paragraphs[0].text, "Hello\nWorld");
        // Two empty quoted cells are an empty text.
        assert_eq!(parsed.paragraphs[1].text, "");
        assert_eq!(parsed.paragraphs[1].number, 2);
    }

    #[test]
    fn csv3_roundtrip_writes_line_one_and_line_two() {
        let source = subtitle(vec![cue(1, "Hello\nWorld", 1250.0, 2834.0)]);
        let result = roundtrip(&Csv3, &source);
        assert_eq!(result.paragraphs.len(), 1);
        assert_eq!(result.paragraphs[0].text, "Hello\nWorld");

        // Documented divergence: three or more lines keep the first line in
        // Line 1 and join the rest into Line 2 (C# runs AutoBreakLine, which
        // depends on editor settings). Reading the two columns back joins
        // them with a newline, so the round trip yields "A\nB C".
        let source = subtitle(vec![cue(1, "A\nB\nC", 0.0, 1000.0)]);
        let result = roundtrip(&Csv3, &source);
        assert_eq!(result.paragraphs.len(), 1);
        assert_eq!(result.paragraphs[0].text, "A\nB C");
    }

    #[test]
    fn csv3_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = Csv3
            .load_subtitle(&mut subtitle, &lines("not a csv3 file"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());
    }

    // --- Csv4 / Csv5 ------------------------------------------------------

    #[test]
    fn csv4_and_csv5_identifiers_match_the_csharp_formats() {
        assert_eq!(Csv4.name(), "Csv4");
        assert_eq!(Csv4.extension(), "csv");
        assert_eq!(Csv5.name(), "Csv5");
        assert_eq!(Csv5.extension(), "csv");
    }

    #[test]
    fn csv4_is_gated_by_the_csv_extension_and_the_field_count() {
        let csv = lines(
            "00:00:01:06,00:00:02:20,Hello world\n\
             00:00:05:10,00:00:08:00,Goodbye world",
        );
        assert!(Csv4.is_mine(&csv, "a.csv"));
        assert!(Csv4.is_mine(&csv, "A.CSV"));
        // No file name given: the gate is skipped.
        assert!(Csv4.is_mine(&csv, ""));
        // A foreign extension is refused.
        assert!(!Csv4.is_mine(&csv, "a.txt"));
        // Four fields is a multi-column CSV: Csv4 refuses it.
        assert!(!Csv4.is_mine(&lines("00:00:01:06,00:00:02:20,Hello,World"), "a.csv"));
        // An ASS/SSA `$` line poisons the error count.
        assert!(!Csv4.is_mine(
            &lines("$ScriptType: v4.00+\n00:00:01:06,00:00:02:20,Hello"),
            "a.csv"
        ));
    }

    #[test]
    fn csv4_parses_triple_slash_line_breaks_and_writes_them_back() {
        let source = "00:00:01:06,00:00:02:20,Line one///Line two\n\
             00:00:05:10,00:00:08:00,Goodbye world";
        let parsed = load(&Csv4, source);
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1250.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 2834.0);
        assert_eq!(parsed.paragraphs[0].text, "Line one\nLine two");
        assert_eq!(parsed.paragraphs[1].text, "Goodbye world");

        let output = Csv4.to_text(&parsed, "title".to_string()).expect("write");
        assert_eq!(
            output,
            "00:00:01:06,00:00:02:20,Line one///Line two\n\
             00:00:05:10,00:00:08:00,Goodbye world"
        );

        // Csv4 strips quotes on read and never writes them unless the text
        // holds a comma, which it then quotes as a whole.
        let source = subtitle(vec![cue(1, "He said \"go\"", 0.0, 1000.0)]);
        let written = Csv4.to_text(&source, "title".to_string()).expect("write");
        assert_eq!(written, "00:00:00:00,00:00:01:00,He said go");
        let source = subtitle(vec![cue(1, "a,b", 0.0, 1000.0)]);
        let written = Csv4.to_text(&source, "title".to_string()).expect("write");
        assert_eq!(written, "00:00:00:00,00:00:01:00,\"a,b\"");
    }

    #[test]
    fn csv4_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = Csv4
            .load_subtitle(&mut subtitle, &lines("only text"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());

        // A row whose time fields are not `dd:dd:dd:dd` is skipped silently
        // (neither cue nor error), so nothing loads.
        let mut subtitle = Subtitle::empty();
        let error = Csv4
            .load_subtitle(&mut subtitle, &lines("aa,bb,cc"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn csv5_uses_the_dot_frame_separator_and_takes_extra_fields() {
        let csv = lines(
            "00:00:01.06,00:00:02.20,Hello world\n\
             00:00:05.10,00:00:08.00,Goodbye world",
        );
        assert!(Csv5.is_mine(&csv, "a.csv"));
        assert!(!Csv5.is_mine(&csv, "a.txt"));
        // Csv4 refuses this file (four fields); Csv5 skips that check.
        let four_fields_text = "00:00:01.06,00:00:02.20,Hello,World";
        let four_fields = lines(four_fields_text);
        assert!(!Csv4.is_mine(&four_fields, "a.csv"));
        assert!(Csv5.is_mine(&four_fields, "a.csv"));

        let parsed = load(&Csv5, four_fields_text);
        assert_eq!(parsed.paragraphs.len(), 1);
        // 6 frames after the dot are 250 ms on the NTSC clock; 20 frames
        // are 834 ms, so the end sits at 2834 ms.
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1250.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 2834.0);
        assert_eq!(parsed.paragraphs[0].text, "Hello,World");

        let output = Csv5.to_text(&parsed, "title".to_string()).expect("write");
        assert_eq!(output, "00:00:01.06,00:00:02.20,\"Hello,World\"");
    }

    #[test]
    fn csv5_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = Csv5
            .load_subtitle(&mut subtitle, &lines("only text"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());
    }

    // --- Csv DaVinci ------------------------------------------------------

    #[test]
    fn csv_davinci_identifiers_match_the_csharp_format() {
        assert_eq!(CsvDaVinci.name(), "Csv DaVinci");
        assert_eq!(CsvDaVinci.extension(), "csv");
    }

    #[test]
    fn csv_davinci_detects_by_loading_and_rejects_junk() {
        let csv = lines(
            "\"1\",\"00:00:01:00\",\"00:00:04:00\",\"Bob\",\"Hello world\",\"True\"\n\
             \"2\",\"00:00:05:00\",\"00:00:08:00\",\"\",\"Goodbye\",\"False\"",
        );
        assert!(CsvDaVinci.is_mine(&csv, "a.csv"));
        assert!(!CsvDaVinci.is_mine(&lines("Hello world\nJust text"), "a.csv"));
        // A row with fewer than five fields has no text column and is an error.
        assert!(!CsvDaVinci.is_mine(
            &lines("\"1\",\"00:00:01:00\",\"00:00:04:00\",\"Bob\""),
            "a.csv"
        ));
    }

    #[test]
    fn csv_davinci_parses_actor_effect_and_writes_it_back() {
        let source = "\"1\",\"00:00:01:00\",\"00:00:04:00\",\"Bob\",\"Hello world\",\"True\"\n\
             \"2\",\"00:00:05:00\",\"00:00:08:00\",\"\",\"Goodbye\",\"False\"";
        let parsed = load(&CsvDaVinci, source);
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 4000.0);
        assert_eq!(parsed.paragraphs[0].text, "Hello world");
        assert_eq!(parsed.paragraphs[0].actor, "Bob");
        assert_eq!(parsed.paragraphs[0].effect, "True");
        assert_eq!(parsed.paragraphs[1].actor, "");
        assert_eq!(parsed.paragraphs[1].effect, "False");

        let output = CsvDaVinci
            .to_text(&parsed, "title".to_string())
            .expect("write");
        assert_eq!(
            output,
            "\"1\",\"00:00:01:00\",\"00:00:04:00\",\"Bob\",\"Hello world\",\"True\"\n\
             \"2\",\"00:00:05:00\",\"00:00:08:00\",\"\",\"Goodbye\",\"False\""
        );
    }

    #[test]
    fn csv_davinci_roundtrip_keeps_quotes_and_carries_rounded_frames() {
        let source = subtitle(vec![cue(1, "He said \"go\"", 1000.0, 2000.0)]);
        let result = roundtrip(&CsvDaVinci, &source);
        assert_eq!(result.paragraphs.len(), 1);
        assert_eq!(result.paragraphs[0].text, "He said \"go\"");

        // ToHHMMSSFF carries a rounded-up full frame into the next second.
        let source = subtitle(vec![cue(1, "x", 0.0, 999.0)]);
        let written = CsvDaVinci
            .to_text(&source, "title".to_string())
            .expect("write");
        assert!(written.contains("\"00:00:01:00\""), "got: {written}");
    }

    #[test]
    fn csv_davinci_reads_the_dash_time_code_as_max_time() {
        // DecodeTimeCodeFramesFourParts maps `--:--:--:--` to MaxTime; the
        // four dashes must sit in one field so the split yields four tokens.
        let input = "\"1\",\"--:--:--:--\",\"--:--:--:--\",\"Bob\",\"text\",\"True\"";
        let loaded = load(&CsvDaVinci, input);
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(
            loaded.paragraphs[0].start_time.total_milliseconds(),
            TimeCode::MAX_TIME
        );
        assert_eq!(loaded.paragraphs[0].actor, "Bob");
    }

    #[test]
    fn csv_davinci_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = CsvDaVinci
            .load_subtitle(&mut subtitle, &lines("only text"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());

        // Bad time codes in an otherwise full row are errors too.
        let mut subtitle = Subtitle::empty();
        let error = CsvDaVinci
            .load_subtitle(
                &mut subtitle,
                &lines("\"1\",\"nope\",\"nope\",\"Bob\",\"text\",\"True\""),
                "a.csv",
            )
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());
    }

    // --- Csv Excel --------------------------------------------------------

    #[test]
    fn csv_excel_identifiers_match_the_csharp_format() {
        assert_eq!(CsvExcel.name(), "Csv Excel");
        assert_eq!(CsvExcel.extension(), "csv");
    }

    #[test]
    fn csv_excel_requires_the_six_column_header() {
        let csv = lines(
            "\"Number\",\"Start time\",\"End time\",\"Text\",\"Actor\",\"Forced\"\n\
             \"1\",\"00:00:01.417\",\"00:00:04.000\",\"Hello world\",\"Bob\",\"True\"",
        );
        assert!(CsvExcel.is_mine(&csv, "a.csv"));
        assert!(CsvExcel.is_mine(&csv, "A.CSV"));
        assert!(!CsvExcel.is_mine(&csv, "a.txt"));
        // No header: not Csv Excel.
        assert!(!CsvExcel.is_mine(
            &lines("\"1\",\"00:00:01.417\",\"00:00:04.000\",\"Hello\",\"\",\"True\""),
            "a.csv"
        ));
    }

    #[test]
    fn csv_excel_parses_millisecond_and_frame_times_and_writes_them_back() {
        let source = "\"Number\",\"Start time\",\"End time\",\"Text\",\"Actor\",\"Forced\"\n\
             \"1\",\"00:00:01.417\",\"00:00:04.000\",\"Hello world\",\"Bob\",\"True\"\n\
             \"2\",\"00:00:05.000\",\"00:00:08.000\",\"Goodbye\",\"\",\"1\"";
        let parsed = load(&CsvExcel, source);
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1417.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 4000.0);
        assert_eq!(parsed.paragraphs[0].text, "Hello world");
        assert_eq!(parsed.paragraphs[0].actor, "Bob");
        assert!(parsed.paragraphs[0].forced);
        // "1" is a forced marker too.
        assert!(parsed.paragraphs[1].forced);
        assert_eq!(parsed.paragraphs[1].actor, "");

        let output = CsvExcel
            .to_text(&parsed, "title".to_string())
            .expect("write");
        assert_eq!(
            output,
            "\"Number\",\"Start time\",\"End time\",\"Text\",\"Actor\",\"Forced\"\n\
             \"1\",\"00:00:01.417\",\"00:00:04.000\",\"Hello world\",\"Bob\",\"True\"\n\
             \"2\",\"00:00:05.000\",\"00:00:08.000\",\"Goodbye\",\"\",\"True\""
        );
    }

    #[test]
    fn csv_excel_time_code_shapes() {
        // A colon before the fourth group reads frames, not milliseconds.
        let input = "\"Number\",\"Start time\",\"End time\",\"Text\",\"Actor\",\"Forced\"\n\
                     \"1\",\"00:00:01:06\",\"00:00:02:00\",\"t\",\"\",\"False\"";
        let loaded = load(&CsvExcel, input);
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1250.0);

        // A short fractional part is zero-padded to milliseconds.
        let input = "\"Number\",\"Start time\",\"End time\",\"Text\",\"Actor\",\"Forced\"\n\
                     \"1\",\"00:00:01.5\",\"00:00:02.25\",\"t\",\"\",\"False\"";
        let loaded = load(&CsvExcel, input);
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1500.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 2250.0);

        // An empty time code is an error, not a cue.
        let mut subtitle = Subtitle::empty();
        let error = CsvExcel
            .load_subtitle(
                &mut subtitle,
                &lines(
                    "\"Number\",\"Start time\",\"End time\",\"Text\",\"Actor\",\"Forced\"\n\
                     \"1\",\"\",\"\",\"t\",\"\",\"False\"",
                ),
                "a.csv",
            )
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
    }

    #[test]
    fn csv_excel_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = CsvExcel
            .load_subtitle(&mut subtitle, &lines("garbage"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());
    }

    // --- Csv Nuendo -------------------------------------------------------

    #[test]
    fn csv_nuendo_identifiers_match_the_csharp_format() {
        assert_eq!(CsvNuendo.name(), "Csv Nuendo");
        assert_eq!(CsvNuendo.extension(), "csv");
    }

    #[test]
    fn csv_nuendo_requires_the_normalized_header_and_a_cue() {
        let csv = lines(
            "\"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\"\n\
             ,00:00:01:00,00:00:04:00,\"Hello world\"\n\
             \"Bob\",00:00:05:00,00:00:08:00,\"Goodbye\"",
        );
        assert!(CsvNuendo.is_mine(&csv, "a.csv"));
        // No cue line: the header alone is not enough.
        assert!(!CsvNuendo.is_mine(
            &lines("\"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\""),
            "a.csv"
        ));
        // No header: not Nuendo even with cue-shaped rows.
        assert!(!CsvNuendo.is_mine(&lines(",00:00:01:00,00:00:04:00,\"Hello world\""), "a.csv"));
        // An XML document is rejected on its first line.
        assert!(!CsvNuendo.is_mine(
            &lines(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
                 \"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\"\n\
                 ,00:00:01:00,00:00:04:00,\"Hello\""
            ),
            "a.csv"
        ));
        assert!(!CsvNuendo.is_mine(
            &lines(
                "<tt xmlns=\"http://www.w3.org/ns/ttml\">\n\
                 \"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\""
            ),
            "a.csv"
        ));
    }

    #[test]
    fn csv_nuendo_parses_actor_dialogue_and_writes_them_back() {
        let source = "\"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\"\n\
             ,00:00:01:00,00:00:04:00,\"Hello world\"\n\
             \"Bob\",00:00:05:00,00:00:08:00,\"Goodbye\"";
        let parsed = load(&CsvNuendo, source);
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 4000.0);
        assert_eq!(parsed.paragraphs[0].text, "Hello world");
        assert_eq!(parsed.paragraphs[0].actor, "");
        assert_eq!(parsed.paragraphs[1].actor, "Bob");
        assert_eq!(parsed.paragraphs[1].text, "Goodbye");

        let output = CsvNuendo
            .to_text(&parsed, "title".to_string())
            .expect("write");
        assert_eq!(
            output,
            "\"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\"\n\
             ,00:00:01:00,00:00:04:00,\"Hello world\"\n\
             \"Bob\",00:00:05:00,00:00:08:00,\"Goodbye\""
        );
    }

    #[test]
    fn csv_nuendo_roundtrip_keeps_quotes_and_continuations() {
        let source = subtitle(vec![cue(1, "He said \"go\"", 1000.0, 2000.0)]);
        let result = roundtrip(&CsvNuendo, &source);
        assert_eq!(result.paragraphs.len(), 1);
        assert_eq!(result.paragraphs[0].text, "He said \"go\"");

        // An empty text is written as an empty field and reads back empty.
        let source = subtitle(vec![cue(1, "", 0.0, 1000.0)]);
        let result = roundtrip(&CsvNuendo, &source);
        assert_eq!(result.paragraphs.len(), 1);
        assert_eq!(result.paragraphs[0].text, "");
    }

    #[test]
    fn csv_nuendo_continuation_row_is_appended_to_quoted_text() {
        let input = "\"Character\",\"Timecode In\",\"Timecode Out\",\"Dialogue\"\n\
,00:00:01:00,00:00:04:00,\"first line\n\
second line\"";
        let loaded = load(&CsvNuendo, input);
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "first line\nsecond line");
    }

    #[test]
    fn csv_nuendo_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = CsvNuendo
            .load_subtitle(&mut subtitle, &lines("only text"), "a.csv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());
    }
}
