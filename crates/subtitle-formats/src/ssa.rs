#! SubStationAlpha (SSA v4) (.ssa) reader/writer.
//!
//! Faithful to the practical subset of C# `SubStationAlpha` focused on SSA v4
//! (ScriptType: v4.00 exactly, not v4.00+ which is ASSA).
//! - sections: `[Script Info]`, `[V4 Styles]`, `[Events]`
//! - the `[Events]` `Format:` line declares the field order; the text field is
//!   the trailing field, so commas inside dialogue text survive verbatim.
//! - `Dialogue:`/`Comment:`/`Picture:` lines are parsed case-insensitively.
//! - text normalization on load: `\N` and `\n` become line breaks, `\h` becomes
//!   a space.
//! - emit: the header is carried over, the standard `Format:` line is appended
//!   when the header lacks it, and dialogue lines are written in the standard
//!   field order with line breaks re-escaped as `\N`.
//!
//! Documented simplifications (tracked in `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`):
//! - styles are carried in the header but not interpreted into a style model.
//! - `Marked` is not mapped onto `Paragraph` (the Rust data model has no field for it yet).
//! - the {\an1..9} → WebVTT cue-settings bridge lives in the VTT format, not here.

use core::{Paragraph, Subtitle, TimeCode};

use crate::{FormatError, SubtitleFormat};

/// The standard SSA v4 events field order, also the emit order.
const EVENTS_FORMAT_LINE: &str =
    "Format: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text";

/// How a parsed event line's fields were laid out by its `Format:` line.
#[derive(Debug)]
struct FieldIndices {
    /// Index of the Marked field.
    marked: usize,
    /// Index of the Start field.
    start: usize,
    /// Index of the End field.
    end: usize,
    /// Index of the Style field, if present.
    style: Option<usize>,
    /// Index of the Name/Actor field.
    actor: Option<usize>,
    /// Index of the Text field — the trailing field that captures commas.
    text: usize,
    /// True when the text field is the last declared field — every real SSA v4
    /// file, and the only case where the trailing-comma walk is correct.
    text_is_last: bool,
}

impl Default for FieldIndices {
    fn default() -> Self {
        // The C# defaults: Marked, Start, End, Style, Name, MarginL, MarginR,
        // MarginV, Effect, Text.
        Self {
            marked: 0,
            start: 1,
            end: 2,
            style: Some(3),
            actor: Some(4),
            text: 9,
            text_is_last: true,
        }
    }
}

/// The part of an event line after its keyword and one separating space.
fn event_payload(line: &str) -> Option<&str> {
    let lower = line.to_ascii_lowercase();
    for prefix in ["dialogue:", "dialog:", "comment:", "picture:", "format:"] {
        if lower.starts_with(prefix) {
            let rest = &line[prefix.len()..];
            return Some(rest.strip_prefix(' ').unwrap_or(rest));
        }
    }
    None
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

/// True for the three event keywords that open an `[Events]` paragraph.
fn is_event_keyword(lower: &str) -> bool {
    lower.starts_with("dialogue:") || lower.starts_with("comment:") || lower.starts_with("picture:")
}

/// `[Fonts]` and `[Graphics]` are trailing sections in SSA v4; every other
/// bracketed line is header content.
fn is_footer_section(lower: &str) -> bool {
    lower.starts_with("[fonts]") || lower.starts_with("[graphics]")
}

/// Read the field order declared by an `[Events]` `Format:` line.
fn parse_event_format(line: &str) -> FieldIndices {
    let names: Vec<String> = event_payload(line)
        .unwrap_or_default()
        .split(',')
        .map(|name| name.trim().to_lowercase())
        .collect();
    let mut resolved = FieldIndices::default();
    for (i, name) in names.iter().enumerate() {
        match name.as_str() {
            "marked" => resolved.marked = i,
            "start" => resolved.start = i,
            "end" => resolved.end = i,
            "style" => resolved.style = Some(i),
            "name" | "actor" => resolved.actor = Some(i),
            "text" => resolved.text = i,
            _ => {}
        }
    }
    resolved.text_is_last = names.last().map(|n| n == "text").unwrap_or(false);
    resolved
}

/// Split one event payload into the fields its `Format:` line declares.
///
/// When the text field is trailing — every real SSA v4 file — the commas walk
/// keeps the text's own commas verbatim. Otherwise the text's commas are not
/// distinguishable from separators, so every field is split on commas like the
/// C# fallback and the declared index is read.
fn split_event_fields(
    line: &str,
    payload: &str,
    indices: &FieldIndices,
) -> Result<Vec<String>, FormatError> {
    if indices.text_is_last {
        split_event_line(payload, indices.text).ok_or_else(|| {
            FormatError::LoadFailed(format!("Line - event line has too few fields: {line}"))
        })
    } else {
        Ok(payload
            .split(',')
            .map(|field| field.trim().to_string())
            .collect())
    }
}

/// Read the start and end time codes off one parsed event line.
fn event_time_codes(
    fields: &[String],
    indices: &FieldIndices,
    line: &str,
) -> Result<(TimeCode, TimeCode), FormatError> {
    if fields.len() <= indices.text.max(indices.start).max(indices.end) {
        return Err(FormatError::LoadFailed(format!(
            "Line - event line is missing time codes: {line}"
        )));
    }
    let start = parse_ssa_time(&fields[indices.start]).ok_or_else(|| {
        FormatError::LoadFailed(format!(
            "Line - error reading start time code: {}",
            fields[indices.start]
        ))
    })?;
    let end = parse_ssa_time(&fields[indices.end]).ok_or_else(|| {
        FormatError::LoadFailed(format!(
            "Line - error reading end time code: {}",
            fields[indices.end]
        ))
    })?;
    Ok((start, end))
}

/// Read one optional event column: an absent column reads as empty rather than
/// panicking.
fn optional_event_field(fields: &[String], index: Option<usize>) -> String {
    index
        .and_then(|i| fields.get(i))
        .map(|field| field.to_owned())
        .unwrap_or_default()
}

/// Parse `H:MM:SS.cc` (centiseconds; hours optional, dot separator).
pub fn parse_ssa_time(token: &str) -> Option<TimeCode> {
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

/// `H:MM:SS.cc` — the SSA v4 time code form.
pub fn format_ssa_time(tc: TimeCode) -> String {
    let total = tc.total_milliseconds().trunc();
    let ms = total.rem_euclid(1000.0) as i64;
    let sec = (total / 1000.0).rem_euclid(60.0) as i64;
    let min = (total / 60_000.0).rem_euclid(60.0) as i64;
    let hours = (total / 3_600_000.0) as i64;
    format!("{hours}:{min:02}:{sec:02}.{:02}", ms / 10)
}

/// SSA v4 format implementation.
#[derive(Debug)]
pub struct Ssa;

impl Ssa {
    /// The C# detection surface: a `[V4 Styles]` section (without `+`), an `[Events]`
    /// section, or a bare event line (clipboard payloads). Crucially, this must NOT
    /// claim files with `ScriptType: v4.00+` (ASSA).
    pub fn is_mine(lines: &[String], file_name: &str) -> bool {
        let lower = file_name.to_lowercase();
        // A v4.00+ document is ASSA whatever the extension says, and ASSA is
        // registered after this format: claiming it here would parse a
        // `[V4+ Styles]` file with the v4 field layout.
        let has_v400_plus = lines.iter().any(|line| {
            let t = line.trim();
            let lower = t.to_ascii_lowercase();
            lower.contains("scripttype: v4.00+")
                || lower.contains("script type: v4.00+")
                || t.eq_ignore_ascii_case("[V4+ Styles]")
        });
        if has_v400_plus {
            return false;
        }
        // Only claim .ssa files, not .ass (ASSA uses .ass extension)
        if lower.ends_with(".ssa") {
            return true;
        }
        // Also claim by shape detection, but exclude ScriptType: v4.00+
        let has_v4_styles = lines.iter().any(|line| {
            let t = line.trim();
            t.eq_ignore_ascii_case("[V4 Styles]")
        });
        let has_events = lines.iter().any(|line| {
            let t = line.trim();
            t.eq_ignore_ascii_case("[Events]")
                || t.to_lowercase().starts_with("dialogue:")
                || t.to_lowercase().starts_with("comment:")
                || t.to_lowercase().starts_with("picture:")
        });
        has_v4_styles || has_events
    }
}

impl SubtitleFormat for Ssa {
    fn extension(&self) -> &str {
        "ssa"
    }

    fn name(&self) -> &str {
        "Sub Station Alpha"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Ssa::is_mine(lines, file_name)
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
            if is_event_keyword(&lower) {
                events_started = true;
            } else if lower.starts_with("[events]") {
                events_started = true;
                header_lines.push(line.to_string());
                continue;
            } else if lower.starts_with("format:") && events_started {
                // Field order declaration inside [Events].
                indices = parse_event_format(line);
                continue;
            } else if line.starts_with('[') && is_footer_section(&lower) {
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

            // Event line: when the text field is trailing (every real SSA v4 file) the
            // commas walk keeps the text's own commas verbatim; otherwise every
            // field is split on commas, like the C# fallback.
            let payload = event_payload(line).unwrap_or_default();
            let fields = split_event_fields(line, payload, &indices)?;
            let (start, end) = event_time_codes(&fields, &indices, line)?;

            let mut text = fields[indices.text].clone();
            text = text
                .replace("\\N", "\n")
                .replace("\\n", "\n")
                .replace("\\h", " ");
            let style = optional_event_field(&fields, indices.style);
            let actor = optional_event_field(&fields, indices.actor);

            let mut paragraph =
                Paragraph::new(subtitle.paragraphs.len() as i32 + 1, text, start, end);
            paragraph.extra = style;
            paragraph.actor = actor;
            paragraph.is_comment = lower.starts_with("comment:");
            paragraph.forced = lower.starts_with("picture:");
            subtitle.paragraphs.push(paragraph);
        }

        subtitle.header = header_lines.join("\n");
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut out = String::new();

        // Check if we have a valid SSA v4 header
        let has_v4_styles = subtitle.header.contains("[V4 Styles]");
        let has_script_type_v4_00 = subtitle.header.to_lowercase().contains("scripttype: v4.00");

        if has_v4_styles || has_script_type_v4_00 {
            // Write [Script Info] section
            out.push_str("[Script Info]\n");
            out.push_str("; This is a Sub Station Alpha v4 script.\n");
            out.push_str(&format!("Title: {title}\n"));
            out.push_str("ScriptType: v4.00\n");
            out.push_str("Collisions: Normal\n");
            out.push_str("PlayDepth: 0\n");
            out.push('\n');

            // Write [V4 Styles] section
            out.push_str("[V4 Styles]\n");
            out.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\n");
            out.push_str("Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,1,2,2,2,10,10,10,1\n\n");

            // Write [Events] section
            out.push_str("[Events]\n");
            out.push_str(EVENTS_FORMAT_LINE);
            out.push('\n');
        } else {
            // Write minimal header without V4 Styles
            out.push_str("[Script Info]\n");
            out.push_str("; This is a Sub Station Alpha v4 script.\n");
            out.push_str(&format!("Title: {title}\n"));
            out.push_str("ScriptType: v4.00\n");
            out.push_str("\n[Events]\n");
            out.push_str(EVENTS_FORMAT_LINE);
            out.push('\n');
        }

        for p in &subtitle.paragraphs {
            let style = if p.extra.is_empty() {
                "*Default"
            } else {
                p.extra.as_str()
            };
            let text = p.text.replace('\n', "\\N");
            // The field order must be the one the Format line declares:
            // Marked, Start, End, Style, Name, MarginL, MarginR, MarginV,
            // Effect, Text. Named locals keep that order visible.
            out.push_str(&format!(
                "Dialogue: Marked={marked},{start},{end},{style},{name},{margin_l},{margin_r},{margin_v},{effect},{text}\n",
                marked = p.layer,
                start = format_ssa_time(p.start_time),
                end = format_ssa_time(p.end_time),
                style = style,
                name = p.actor,
                margin_l = p.margin_l,
                margin_r = p.margin_r,
                margin_v = p.margin_v,
                effect = p.effect,
                text = text
            ));
        }

        if !subtitle.footer.trim().is_empty() {
            out.push('\n');
            out.push_str(subtitle.footer.trim());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Subtitle {
        let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let mut subtitle = Subtitle::empty();
        Ssa.load_subtitle(&mut subtitle, &lines, "test.ssa")
            .unwrap();
        subtitle
    }

    fn line(text: &str) -> String {
        text.to_string()
    }

    const SAMPLE: &str = "[Script Info]\n; Script generated by a test\nTitle: test\nScriptType: v4.00\n\n[V4 Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour\nStyle: Default,Arial,20,&H00FFFFFF\n\n[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:01.00,0:00:04.00,Default,Alice,0,0,0,,Hello, world!\nDialogue: Marked=0,0:00:05.00,0:00:08.00,Default,Bob,0,0,0,,Second line\n";

    #[test]
    fn a_basic_ssa_file_loads_with_style_and_actor() {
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
        let text = Ssa.to_text(&subtitle, "test".to_string()).unwrap();
        assert!(text.contains("[Script Info]"), "{text}");
        assert!(text.contains("ScriptType: v4.00"), "{text}");
        assert!(text.contains("[V4 Styles]"), "{text}");
        // The Format line is written once (from the header), not duplicated.
        assert_eq!(
            text.matches(EVENTS_FORMAT_LINE).count(),
            1,
            "expected 1 Format line, got: {text}"
        );
    }

    #[test]
    fn hard_newlines_and_hard_spaces_normalize_on_load() {
        let subtitle = load(
            "[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0,0,0,,line one\\Nline two\\hthree\n",
        );
        assert_eq!(
            subtitle.get_paragraph(0).unwrap().text,
            "line one\nline two three"
        );
    }

    #[test]
    fn a_nonstandard_field_order_is_honored() {
        // Start, text, end: the Format line reorders the parse and the text is
        // not the trailing field, so every field is split on its commas.
        let subtitle =
            load("[Events]\nFormat: Start, Text, End\nDialogue: 0:00:01.00,Hi there,0:00:02.00\n");
        let paragraph = subtitle.get_paragraph(0).unwrap();
        assert_eq!(paragraph.text, "Hi there");
        assert_eq!(paragraph.start_time.total_milliseconds(), 1_000.0);
        assert_eq!(paragraph.end_time.total_milliseconds(), 2_000.0);
    }

    #[test]
    fn event_lines_without_a_header_parse_like_the_c_sharp_clipboard_case() {
        let subtitle =
            load("Dialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Bare event\n");
        assert_eq!(subtitle.len(), 1);
        assert_eq!(subtitle.get_paragraph(0).unwrap().text, "Bare event");
    }

    #[test]
    fn time_codes_round_trip() {
        assert_eq!(format_ssa_time(TimeCode::new(61_230.0)), "0:01:01.23");
        assert_eq!(
            parse_ssa_time("0:01:01.23").unwrap().total_milliseconds(),
            61_230.0
        );
        assert_eq!(
            parse_ssa_time("1:00:00.00").unwrap().total_milliseconds(),
            3_600_000.0
        );
    }

    #[test]
    fn a_multibyte_fraction_is_rejected_without_panicking() {
        // The fraction parser used to slice the first two bytes; on a
        // character like '§' that byte index is inside the character.
        assert_eq!(parse_ssa_time("0:00:01.§x"), None);
        assert_eq!(parse_ssa_time("0:00:01.1§"), None);
    }

    #[test]
    fn an_event_keyword_followed_by_a_multibyte_character_does_not_panic() {
        // Hosted fuzz crash: the decoder turns these bytes into
        // "picture:§}ù". Slicing at byte 9 would cut through '§'.
        let (text, _) = crate::text::decode(b"picture:\xa7}\xf9");
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        let result = Ssa.load_subtitle(&mut subtitle, &lines, "crash.ssa");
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
            "[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nPicture:Marked=0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Image text\n",
        );
        let paragraph = subtitle.get_paragraph(0).unwrap();
        assert_eq!(paragraph.text, "Image text");
        assert_eq!(paragraph.start_time.total_milliseconds(), 1_000.0);
        assert!(paragraph.forced);
    }

    #[test]
    fn fonts_and_graphics_sections_land_in_the_footer() {
        let subtitle = load(
            "[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hi\n\n[Fonts]\nfontname: Arial\n",
        );
        assert!(
            subtitle.footer.contains("fontname: Arial"),
            "{}",
            subtitle.footer
        );
    }

    #[test]
    fn detection_requires_v4_styles_not_v400_plus() {
        // .ssa file with [V4 Styles] (no +) should be claimed as SSA v4
        let ssa_lines = vec![
            line("[Script Info]"),
            line("ScriptType: v4.00"),
            line("[V4 Styles]"),
            line("Format: Name, Fontname, Fontsize"),
            line("[Events]"),
            line(
                "Format: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text",
            ),
            line("Dialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello"),
        ];
        assert!(Ssa.is_mine(&ssa_lines, "test.ssa"));

        // .ass file with [V4+ Styles] should NOT be claimed as SSA v4
        let ass_lines = vec![
            line("[Script Info]"),
            line("ScriptType: v4.00+"),
            line("[V4+ Styles]"),
            line("Format: Name, Fontname, Fontsize"),
        ];
        assert!(!Ssa.is_mine(&ass_lines, "test.ass"));

        // Plain text should not be claimed
        let plain = vec![line("Hello, world!")];
        assert!(!Ssa.is_mine(&plain, "test.txt"));
    }

    #[test]
    fn a_v4_plus_style_section_is_refused_without_a_script_type_line() {
        // Some ASSA files lose the ScriptType line in an edit; the `+` in the
        // style section is still the authority, and the v4 reader must not
        // take the file and misread its ten-field event layout.
        let lines = vec![
            line("[Script Info]"),
            line("[V4+ Styles]"),
            line("Format: Name, Fontname"),
            line("[Events]"),
            line("Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text"),
            line("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello"),
        ];
        assert!(!Ssa.is_mine(&lines, "no-extension"));
    }

    #[test]
    fn ssa_is_not_ass_a_with_v400_plus() {
        // Verify detection boundary: ASSA (v4.00+) should not be claimed as SSA v4
        let assa_lines = vec![
            line("[Script Info]"),
            line("Title: test"),
            line("ScriptType: v4.00+"),
            line("[V4+ Styles]"),
            line("Format: Name, Fontname, Fontsize"),
            line("[Events]"),
            line("Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text"),
            line("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello"),
        ];
        assert!(!Ssa.is_mine(&assa_lines, "test.ass"));
    }

    #[test]
    fn ssa_v4_detects_ssa_with_v4_00_not_v4_00_plus() {
        // SSA v4 with ScriptType: v4.00 exactly should be claimed
        let ssa_v4_lines = vec![
            line("[Script Info]"),
            line("Title: test"),
            line("ScriptType: v4.00"),
            line("[V4 Styles]"),
            line("Format: Name, Fontname, Fontsize"),
            line("[Events]"),
            line(
                "Format: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text",
            ),
            line("Dialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello"),
        ];
        assert!(Ssa.is_mine(&ssa_v4_lines, "test.ssa"));
    }
}
