//! Advanced SubStation Alpha (.ass) / SubStation Alpha (.ssa) reader/writer —
//! the Rust port of the practical subset of the C# `AdvancedSubStationAlpha`.
//!
//! Ported behavior (verified against `src/src/libse/SubtitleFormats/AdvancedSubStationAlpha.cs`):
//! - sections: `[Script Info]`, `[V4+ Styles]`, `[V4 Styles]`, `[Events]`,
//!   `[Fonts]`, `[Graphics]`; non-event lines accumulate into the header (and
//!   `[Fonts]`/`[Graphics]` into the footer).
//! - the `[Events]` `Format:` line declares the field order; the text field is
//!   the trailing field, so commas inside dialogue text survive verbatim.
//! - `Dialogue:`/`Comment:`/`Picture:` lines are parsed case-insensitively and
//!   also start the event section when no header precedes them (clipboard
//!   payloads).
//! - text normalization on load: `\N` and `\n` become line breaks, `\h` becomes
//!   a space.
//! - emit: the header is carried over, the standard `Format:` line is appended
//!   when the header lacks it, and dialogue lines are written in the standard
//!   field order with line breaks re-escaped as `\N`.
//!
//! Documented simplifications (tracked in `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`):
//! - styles are carried in the header but not interpreted into a style model.
//! - `Layer` and `Effect` are not mapped onto `Paragraph` (the Rust data model
//!   has no field for them yet).
//! - the {\an1..9} → WebVTT cue-settings bridge lives in the VTT format, not here.

use core::{Paragraph, Subtitle, TimeCode};

use crate::{FormatError, SubtitleFormat};

/// The standard ASSA `[Events]` field order, also the emit order.
const EVENTS_FORMAT_LINE: &str =
    "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text";

/// The header template the C# writes when a subtitle has no valid ASSA header.
const HEADER_TEMPLATE: &str = "[Script Info]\n; This is an Advanced Sub Station Alpha v4+ script.\nTitle: {title}\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,2,2,10,10,10,1\n\n[Events]\n";

/// Advanced SubStation Alpha (ASS) format.
#[derive(Debug)]
pub struct Ass;

/// How a parsed event line's fields were laid out by its `Format:` line.
#[derive(Debug)]
struct FieldIndices {
    start: usize,
    end: usize,
    style: Option<usize>,
    actor: Option<usize>,
    text: usize,
    /// True when the text field is the last declared field — every real ASSA
    /// file, and the only case where the trailing-comma walk is correct.
    text_is_last: bool,
}

impl Default for FieldIndices {
    fn default() -> Self {
        // The C# defaults: Layer, Start, End, Style, Name, MarginL, MarginR,
        // MarginV, Effect, Text.
        Self {
            start: 1,
            end: 2,
            style: Some(3),
            actor: Some(4),
            text: 9,
            text_is_last: true,
        }
    }
}

/// The event fields after the keyword's colon.
///
/// The keyword is not always nine bytes: `Dialogue:` is, but `Comment:` and
/// `Picture:` are eight, and the payload may begin with a multibyte character.
/// Slicing a fixed offset would therefore drop a byte or split a character.
fn event_payload(line: &str) -> Option<&str> {
    let (_, payload) = line.split_once(':')?;
    Some(payload.trim_start())
}

/// Split one event payload into fields by commas, walking exactly `text_index`
/// fields and leaving the rest (the text, commas included) as the final field.
fn split_event_line(payload: &str, text_index: usize) -> Option<Vec<String>> {
    let mut fields: Vec<String> = Vec::with_capacity(text_index + 1);
    let mut rest = payload;
    for i in 0..text_index {
        match rest.find(',') {
            Some(comma) => {
                fields.push(rest[..comma].trim().to_string());
                rest = &rest[comma + 1..];
            }
            None => {
                if i + 1 == text_index {
                    // The text field itself is missing: the line ends before it.
                    return None;
                }
                fields.push(rest.trim().to_string());
                rest = "";
            }
        }
    }
    fields.push(rest.to_string());
    Some(fields)
}

impl Ass {
    /// The C# detection surface: a `[... Styles]` section, an `[Events]` section,
    /// or a bare event line (clipboard payloads).
    pub fn is_mine(lines: &[String], file_name: &str) -> bool {
        let lower = file_name.to_lowercase();
        if lower.ends_with(".ass") || lower.ends_with(".ssa") {
            return true;
        }
        lines.iter().any(|line| {
            let t = line.trim();
            t.eq_ignore_ascii_case("[V4+ Styles]")
                || t.eq_ignore_ascii_case("[V4 Styles]")
                || t.eq_ignore_ascii_case("[Events]")
                || t.to_lowercase().starts_with("dialogue:")
        })
    }
}

impl SubtitleFormat for Ass {
    fn extension(&self) -> &str {
        "ass"
    }

    fn name(&self) -> &str {
        "Advanced SubStation Alpha"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Ass::is_mine(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.header.clear();
        subtitle.footer.clear();

        let mut indices = FieldIndices::default();
        let mut events_started = false;
        let mut in_footer = false;
        let mut header_lines: Vec<String> = Vec::new();

        for raw in lines {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') {
                // Blank and comment lines carry no events, but a blank line
                // inside the header must survive the round trip, so headers are
                // accumulated verbatim below; only trailing scanner state skips.
                if !events_started {
                    header_lines.push(raw.clone());
                }
                continue;
            }

            let lower = line.to_lowercase();
            if lower.starts_with("dialogue:")
                || lower.starts_with("comment:")
                || lower.starts_with("picture:")
            {
                events_started = true;
            } else if lower.starts_with("[events]") {
                events_started = true;
                header_lines.push(line.to_string());
                continue;
            } else if lower.starts_with("format:") && events_started {
                // Field order declaration inside [Events].
                let names: Vec<String> = event_payload(line)
                    .unwrap_or_default()
                    .split(',')
                    .map(|s| s.trim().to_lowercase())
                    .collect();
                let mut resolved = FieldIndices::default();
                for (i, name) in names.iter().enumerate() {
                    match name.as_str() {
                        "start" => resolved.start = i,
                        "end" => resolved.end = i,
                        "style" => resolved.style = Some(i),
                        "name" | "actor" => resolved.actor = Some(i),
                        "text" => resolved.text = i,
                        _ => {}
                    }
                }
                resolved.text_is_last = names.last().map(|n| n == "text").unwrap_or(false);
                indices = resolved;
                if !events_started {
                    header_lines.push(line.to_string());
                }
                continue;
            } else if line.starts_with('[')
                && (lower.starts_with("[fonts]") || lower.starts_with("[graphics]"))
            {
                in_footer = true;
                subtitle.footer.push_str(line);
                subtitle.footer.push('\n');
                continue;
            } else if line.starts_with('[') {
                in_footer = false;
                header_lines.push(line.to_string());
                continue;
            }

            if !events_started {
                // Everything before the first event is header content.
                header_lines.push(line.to_string());
                continue;
            }

            if in_footer {
                subtitle.footer.push_str(line);
                subtitle.footer.push('\n');
                continue;
            }

            // Event line: when the text field is trailing (every real ASSA/SSA file) the
            // commas walk keeps the text's own commas verbatim; otherwise every
            // field is split on commas, like the C# fallback.
            let payload = event_payload(line).unwrap_or_default();
            let fields = if indices.text_is_last {
                split_event_line(payload, indices.text).ok_or_else(|| {
                    FormatError::LoadFailed(format!("Line - event line has too few fields: {line}"))
                })?
            } else {
                payload.split(',').map(|s| s.trim().to_string()).collect()
            };
            if fields.len() <= indices.text.max(indices.start).max(indices.end) {
                return Err(FormatError::LoadFailed(format!(
                    "Line - event line is missing time codes: {line}"
                )));
            }

            let start = parse_ass_time(&fields[indices.start]).ok_or_else(|| {
                FormatError::LoadFailed(format!(
                    "Line - error reading start time code: {}",
                    fields[indices.start]
                ))
            })?;
            let end = parse_ass_time(&fields[indices.end]).ok_or_else(|| {
                FormatError::LoadFailed(format!(
                    "Line - error reading end time code: {}",
                    fields[indices.end]
                ))
            })?;

            let mut text = fields[indices.text].clone();
            text = text
                .replace("\\N", "\n")
                .replace("\\n", "\n")
                .replace("\\h", " ");
            let style = indices
                .style
                .and_then(|i| fields.get(i))
                .cloned()
                .unwrap_or_default();
            let actor = indices
                .actor
                .and_then(|i| fields.get(i))
                .cloned()
                .unwrap_or_default();

            let mut paragraph =
                Paragraph::new(subtitle.paragraphs.len() as i32 + 1, text, start, end);
            paragraph.extra = style;
            paragraph.actor = actor;
            paragraph.forced = line.to_lowercase().starts_with("picture:");
            paragraph.is_comment = line.to_lowercase().starts_with("comment:");
            subtitle.paragraphs.push(paragraph);
        }

        subtitle.header = header_lines.join("\n");
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();
        if subtitle.header.contains("[V4+ Styles]") || subtitle.header.contains("[V4 Styles]") {
            out.push_str(subtitle.header.trim());
            out.push('\n');
            let events_index = subtitle.header.rfind("[Events]").unwrap_or(0);
            if !subtitle.header[events_index..].contains(EVENTS_FORMAT_LINE) {
                out.push_str(EVENTS_FORMAT_LINE);
                out.push('\n');
            }
        } else {
            out.push_str(&HEADER_TEMPLATE.replace("{title}", &title));
            out.push_str(EVENTS_FORMAT_LINE);
            out.push('\n');
        }

        for p in &subtitle.paragraphs {
            let style = if p.extra.is_empty() {
                "Default"
            } else {
                p.extra.as_str()
            };
            let text = p.text.replace('\n', "\\N");
            out.push_str(&format!(
                "Dialogue: 0,{},{},{style},{},0,0,0,,{text}\n",
                format_ass_time(p.start_time),
                format_ass_time(p.end_time),
                p.actor,
            ));
        }

        if !subtitle.footer.trim().is_empty() {
            out.push('\n');
            out.push_str(subtitle.footer.trim());
        }
        Ok(out)
    }
}

/// Parse `H:MM:SS.cc` (centiseconds; hours optional, dot separator).
pub fn parse_ass_time(token: &str) -> Option<TimeCode> {
    let token = token.trim();
    let (hms, cs) = token.rsplit_once('.')?;
    let cs: f64 = if cs.len() > 2 {
        // The first two bytes are used only when they form one character
        // each; a multibyte character must fail the parse, not the slice.
        cs.get(..2)?.parse().ok()?
    } else if cs.len() == 1 {
        cs.parse::<f64>().ok()? * 10.0
    } else {
        cs.parse().ok()?
    };
    let mut parts = hms.split(':');
    let hours: f64 = match (parts.clone().count(), parts.next()) {
        (3, Some(h)) => h.parse().ok()?,
        _ => 0.0,
    };
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    let total = hours * 3_600_000.0 + minutes * 60_000.0 + seconds * 1_000.0 + cs * 10.0;
    Some(TimeCode::new(total))
}

/// `H:MM:SS.cc` — the ASSA time code form.
pub fn format_ass_time(tc: TimeCode) -> String {
    let total = tc.total_milliseconds().trunc();
    let ms = total.rem_euclid(1000.0) as i64;
    let sec = (total / 1000.0).rem_euclid(60.0) as i64;
    let min = (total / 60_000.0).rem_euclid(60.0) as i64;
    let hours = (total / 3_600_000.0) as i64;
    format!("{hours}:{min:02}:{sec:02}.{:02}", ms / 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Subtitle {
        let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let mut subtitle = Subtitle::empty();
        Ass.load_subtitle(&mut subtitle, &lines, "test.ass")
            .unwrap();
        subtitle
    }

    const SAMPLE: &str = "[Script Info]\n; Script generated by a test\nTitle: test\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour\nStyle: Default,Arial,20,&H00FFFFFF\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:04.00,Default,Alice,0,0,0,,Hello, world!\nDialogue: 0,0:00:05.00,0:00:08.00,Default,Bob,0,0,0,,Second line\n";

    #[test]
    fn a_basic_ass_file_loads_with_style_and_actor() {
        let subtitle = load(SAMPLE);
        assert_eq!(subtitle.len(), 2);
        let first = subtitle.get_paragraph(0).unwrap();
        assert_eq!(first.text, "Hello, world!");
        assert_eq!(first.extra, "Default");
        assert_eq!(first.actor, "Alice");
        assert_eq!(first.start_time.total_milliseconds(), 1_000.0);
        assert_eq!(first.end_time.total_milliseconds(), 4_000.0);
    }

    #[test]
    fn the_header_is_carried_on_a_round_trip() {
        let subtitle = load(SAMPLE);
        let text = Ass.to_text(&subtitle, "test".to_string()).unwrap();
        assert!(text.contains("[Script Info]"), "{text}");
        assert!(text.contains("Style: Default,Arial,20,&H00FFFFFF"));
        // The Format line is written once (from the header), not duplicated.
        assert_eq!(text.matches(EVENTS_FORMAT_LINE).count(), 1);
    }

    #[test]
    fn hard_newlines_and_hard_spaces_normalize_on_load() {
        let subtitle = load(
            "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,line one\\Nline two\\hthree\n",
        );
        assert_eq!(
            subtitle.get_paragraph(0).unwrap().text,
            "line one\nline two three"
        );
    }

    #[test]
    fn a_nonstandard_field_order_is_honored() {
        // Text first, start second, end third - the Format line reorders the parse.
        let subtitle = load(
            "[Events]\nFormat: Text, Start, End, Style\nDialogue: Hi there,0:00:01.00,0:00:02.00,Default\n",
        );
        assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Hi there");
        assert_eq!(
            subtitle
                .get_paragraph(0)
                .unwrap()
                .start_time
                .total_milliseconds(),
            1_000.0
        );
    }

    #[test]
    fn event_lines_without_a_header_parse_like_the_c_sharp_clipboard_case() {
        let subtitle = load("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Bare event\n");
        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Bare event");
    }

    #[test]
    fn time_codes_round_trip() {
        assert_eq!(format_ass_time(TimeCode::new(61_230.0)), "0:01:01.23");
        assert_eq!(
            parse_ass_time("0:01:01.23").unwrap().total_milliseconds(),
            61_230.0
        );
        assert_eq!(
            parse_ass_time("1:00:00.00").unwrap().total_milliseconds(),
            3_600_000.0
        );
    }

    #[test]
    fn a_multibyte_fraction_is_rejected_without_panicking() {
        // The fraction parser used to slice the first two bytes; on a
        // character like '§' that byte index is inside the character.
        assert_eq!(parse_ass_time("0:00:01.§x"), None);
        assert_eq!(parse_ass_time("0:00:01.1§"), None);
    }

    #[test]
    fn an_event_keyword_followed_by_a_multibyte_character_does_not_panic() {
        // Hosted fuzz crash: the decoder turns these bytes into
        // "picture:§}ù". Slicing at byte 9 would cut through '§'.
        let (text, _) = crate::text::decode(b"picture:\xa7}\xf9");
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        let result = Ass.load_subtitle(&mut subtitle, &lines, "crash.ass");
        assert!(
            result.is_err(),
            "a picture line without time codes is rejected, not parsed"
        );
    }

    #[test]
    fn an_eight_byte_event_keyword_keeps_its_first_field() {
        // `Picture:` and `Comment:` are one byte shorter than `Dialogue:`.
        // Without a space after the colon, a fixed nine-byte slice ate the
        // first character of the payload.
        let subtitle = load(
            "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nPicture:0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Image text\n",
        );
        let paragraph = subtitle.get_paragraph(0).unwrap();
        assert_eq!(paragraph.text, "Image text");
        assert_eq!(paragraph.start_time.total_milliseconds(), 1_000.0);
        assert!(paragraph.forced);
    }

    #[test]
    fn fonts_and_graphics_sections_land_in_the_footer() {
        let subtitle = load(
            "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hi\n\n[Fonts]\nfontname: Arial\n",
        );
        assert!(
            subtitle.footer.contains("fontname: Arial"),
            "{}",
            subtitle.footer
        );
    }
}
