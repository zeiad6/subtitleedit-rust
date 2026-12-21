//! Unknown format family, pack U4: `Unknown 70` ... `Unknown 80`.
//!
//! Ported from the C# reference files in
//! `SubtitleEdit/src/libse/SubtitleFormats/UnknownSubtitle70.cs` ...
//! `UnknownSubtitle80.cs` (classes `UnknownSubtitle70` ... `UnknownSubtitle80`).
//! Every class is registered in the C# `AllSubtitleFormats` list.
//!
//! # Documented differences / limits
//!
//! - Frame-based time codes use the C# default frame rate (23.976 / 24000:1001
//!   for the `MillisecondsToFramesMaxFrameRate` / `FramesToMillisecondsMax999`
//!   arithmetic) because the Rust port has no global configuration object.
//! - `HtmlUtil.RemoveHtmlTags` is the crate's [`strip_html_tags`] /
//!   [`remove_ssa_tags`] helpers (a pragmatic subset). `Utilities.AutoBreakLine`
//!   and `Utilities.RemoveSsaTags` are mirrored with small local helpers that
//!   keep every word and never fabricate text.
//! - Unknown 70 (a MicroDVD-like `[frame][frame]text` format) keeps the C#
//!   styling-tag round-trip for the common `{y:}/{Y:}` italic/bold/underline and
//!   `{c:}/{C:}`, `{f:}/{F:}`, `{s:}/{S:}` font tags. Tag parsing is best-effort
//!   and matches the C# structure; malformed tags are left as visible text rather
//!   than panicking.
//! - Unknown 71 uses a hand-written matcher for the space-separated
//!   `h h : m m : s s : f f` clock instead of .NET `Regex`.
//! - Unknown 72 writes/reads `hh:mm:ss.mmm` (milliseconds). Its writer emits
//!   three fractional digits like `TimeCode.ToString()`; the C# reader flags
//!   two-digit fractions as an error but still parses them, and so does this
//!   port. End times are recomputed on load from `optimal_display_milliseconds`
//!   + 100 ms, clamped before the next cue, matching C#.
//! - Unknown 73 uses a frame clock (`hh:mm:ss:ff`) and a `seconds:frames`
//!   duration field. The leading numeric prefix before the first `:` is the cue
//!   index; it is preserved positionally on read and renumbered on write.
//! - Unknown 74 rounds start seconds up when milliseconds >= 500 on write
//!   (matching C#). End times are derived on load from the next start minus 1 ms
//!   (last cue + 2500 ms).
//! - Unknown 75 uses `seconds+frames` time codes and skips a trailing
//!   `END OF THE FILM` marker, matching C#.
//! - Unknown 76/78 are small XML formats parsed by hand (no XML DOM). They
//!   understand the elements/attributes the C# readers use; namespaces, DTDs and
//!   processing instructions are ignored. Unknown 78 keeps the C# template
//!   structure and writes the subtitle text into the first `<TextBlock>`'s
//!   `<String>`; extra template text blocks are left empty.
//! - Unknown 79 keeps the fixed 33-character `SUB [...]` prefix layout and the
//!   C# vertical-alignment / N|I|B formatting rules.
//! - Unknown 80 is a single-line `[hh:mm:ss.ff]text[hh:mm:ss.ff]` format; `//`
//!   is the line break, matching C#.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{milliseconds_to_frames_max_frame_rate, time_parts};
use crate::text::{
    NEWLINE, is_integer, optimal_display_milliseconds, remove_ssa_tags, split_lines,
    strip_html_tags,
};
use crate::{FormatError, SubtitleFormat};

/// C# `GeneralSettings.SubtitleOptimalCharactersPerSeconds` default.
const OPTIMAL_CPS: f64 = 15.0;

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

fn ms_to_frames(ms: f64) -> i64 {
    crate::csv_family::milliseconds_to_frames(ms)
}

fn frames_to_ms(frames: f64) -> f64 {
    // C# SubtitleFormat.FramesToMilliseconds at default 23.976 (24000/1001 exact).
    // Integer math: ms = frames * 1001 / 24, rounded half away from zero.
    let f = frames as i64;
    let ms = if f >= 0 {
        (f * 1001 + 12) / 24
    } else {
        (f * 1001 - 12) / 24
    };
    ms as f64
}

fn decode_frames_four_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let hours: i64 = parts[0].trim().parse().ok()?;
    let minutes: i64 = parts[1].trim().parse().ok()?;
    let seconds: i64 = parts[2].trim().parse().ok()?;
    let frames: i64 = parts[3].trim().parse().ok()?;
    let frame_ms = ((frames * 1001 + 12) / 24).min(999);
    let millis = (hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + frame_ms) as f64;
    Some(TimeCode::new(millis))
}

fn encode_hhmmssff(tc: &TimeCode) -> String {
    let (hours, minutes, seconds, milliseconds) = time_parts(tc);
    let frames = milliseconds_to_frames_max_frame_rate(milliseconds as f64);
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

fn trim_trailing_newlines(s: &str) -> String {
    s.trim_end_matches(['\r', '\n']).to_string()
}

// ---------------------------------------------------------------------------
// Unknown 70
// ---------------------------------------------------------------------------
// Unknown 70 (`.txt`).
//
// MicroDVD-like frame format: `[startFrame][endFrame]text`. Supports styling
// tags like `{y:i}`, `{Y:b}`, `{c:$bbggrr}`, `{f:name}`, `{s:size}` and `|`
// line breaks. C# reference: `UnknownSubtitle70.cs`.

fn u70_remove_illegal_spaces(line: &str) -> String {
    if line.is_empty() || line.len() > 2000 {
        return line.to_string();
    }
    let mut s = line.to_string();
    if let Some(first) = s.find(']') {
        if let Some(second_rel) = s[first + 1..].find(']') {
            let mut index = first + 1 + second_rel;
            if let Some(brackets) = s.find("[]") {
                if brackets < index {
                    s.insert(brackets + 1, '0');
                    index += 1;
                }
            }
            // remove spaces before the second ']'
            while let Some(space_pos) = s.find(' ') {
                if space_pos < index {
                    s.remove(space_pos);
                    index = index.saturating_sub(1);
                } else {
                    break;
                }
            }
        }
    }
    s
}

fn u70_is_mine_line(line: &str) -> bool {
    // ^\[-?\d+\]\[-?\d+\].*$
    let bytes = line.as_bytes();
    if bytes.is_empty() || bytes[0] != b'[' {
        return false;
    }
    let mut i = 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    let start_digits = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start_digits || i >= bytes.len() || bytes[i] != b']' {
        return false;
    }
    i += 1;
    if i >= bytes.len() || bytes[i] != b'[' {
        return false;
    }
    i += 1;
    if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
    }
    let start_digits2 = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start_digits2 || i >= bytes.len() || bytes[i] != b']' {
        return false;
    }
    // rest can be anything
    true
}

fn u70_text_start_index(line: &str) -> usize {
    let mut i = 0usize;
    let mut tag_count = 0;
    let bytes = line.as_bytes();
    while i < bytes.len() && tag_count < 4 {
        if bytes[i] == b'[' || bytes[i] == b']' {
            tag_count += 1;
        }
        i += 1;
    }
    i
}

fn u70_count_tag(text: &str, tag: &str) -> usize {
    if tag.is_empty() {
        return 0;
    }
    text.match_indices(tag).count()
}

fn u70_strip_angle_tags(s: &str) -> String {
    strip_html_tags(s)
}

fn u70_decode_line(s: &str) -> String {
    // Port of UnknownSubtitle70.LoadSubtitle per-part decoding.
    let mut parts_out: Vec<String> = Vec::new();
    let parts: Vec<&str> = s.split('|').collect();
    let mut post = String::new();
    for part in parts {
        let mut s = part.trim().to_string();
        let mut pre = String::new();
        let mut single_post = String::new();
        for _ in 0..5 {
            if s.starts_with("{Y:i}") {
                s = s[5..].to_string();
                pre.push_str("<i>");
                post = format!("</i>{post}");
            } else if s.starts_with("{Y:b}") {
                s = s[5..].to_string();
                pre.push_str("<b>");
                post = format!("</b>{post}");
            } else if s.starts_with("{Y:u}") {
                s = s[5..].to_string();
                pre.push_str("<u>");
                post = format!("</u>{post}");
            } else if s.starts_with("{y:i}") {
                s = s[5..].to_string();
                single_post = format!("</i>{single_post}");
                pre.push_str("<i>");
            } else if s.starts_with("{y:b}") {
                s = s[5..].to_string();
                single_post = format!("</b>{single_post}");
                pre.push_str("<b>");
            } else if s.starts_with("{y:u}") {
                s = s[5..].to_string();
                single_post = format!("</u>{single_post}");
                pre.push_str("<u>");
            } else if s.starts_with("{y:b,u}") {
                s = s[7..].to_string();
                single_post = format!("</u></b>{single_post}");
                pre.push_str("<b><u>");
            } else if s.starts_with("{y:u,b}") {
                s = s[7..].to_string();
                single_post = format!("</b></u>{single_post}");
                pre.push_str("<u><b>");
            } else if s.starts_with("{y:b,i}") {
                s = s[7..].to_string();
                single_post = format!("</i></b>{single_post}");
                pre.push_str("<b><i>");
            } else if s.starts_with("{y:i,b}") {
                s = s[7..].to_string();
                single_post = format!("</b></i>{single_post}");
                pre.push_str("<i><b>");
            } else if s.starts_with("{y:i,u}") {
                s = s[7..].to_string();
                single_post = format!("</u></i>{single_post}");
                pre.push_str("<i><u>");
            } else if s.starts_with("{y:u,i}") {
                s = s[7..].to_string();
                // C# has a typo "<><i>" here; we preserve the observable effect
                // by emitting "<u><i>" which is the sane reading of the pair.
                // Divergence documented in module header.
                single_post = format!("</i></u>{single_post}");
                pre.push_str("<u><i>");
            } else if s.starts_with("{Y:b,u}") || s.starts_with("{Y:u,b}") {
                s = s[7..].to_string();
                pre.push_str("<b><u>");
                post = format!("</u></b>{post}");
            } else if s.starts_with("{Y:b,i}") || s.starts_with("{Y:i,b}") {
                s = s[7..].to_string();
                pre.push_str("<b><i>");
                post = format!("</i></b>{post}");
            } else if s.starts_with("{Y:i,u}") || s.starts_with("{Y:u,i}") {
                s = s[7..].to_string();
                pre.push_str("<i><u>");
                post = format!("</u></i>{post}");
            } else if let Some(start) = s.find("{c:$") {
                if let Some(end_rel) = s[start..].find('}') {
                    let end = start + end_rel;
                    let tag = &s[start + 4..end];
                    if tag.len() == 6 {
                        let rr = &tag[4..6];
                        let gg = &tag[2..4];
                        let bb = &tag[0..2];
                        pre.push_str(&format!("<font color=\"#{}{}{}\">", rr, gg, bb));
                        s = format!("{}{}", &s[..start], &s[end + 1..]);
                        single_post = format!("</font>{single_post}");
                        continue;
                    }
                }
                break;
            } else if let Some(start) = s.find("{C:$") {
                if let Some(end_rel) = s[start..].find('}') {
                    let end = start + end_rel;
                    let tag = &s[start + 4..end];
                    if tag.len() == 6 {
                        let rr = &tag[4..6];
                        let gg = &tag[2..4];
                        let bb = &tag[0..2];
                        pre.push_str(&format!("<font color=\"#{}{}{}\">", rr, gg, bb));
                        s = format!("{}{}", &s[..start], &s[end + 1..]);
                        post = format!("</font>{post}");
                        continue;
                    }
                }
                break;
            } else if let Some(start) = s.find("{f:") {
                if let Some(end_rel) = s[start..].find('}') {
                    let end = start + end_rel;
                    let tag = s[start + 3..end].trim().to_string();
                    if !tag.is_empty() {
                        pre.push_str(&format!("<font face=\"{}\">", tag));
                        s = format!("{}{}", &s[..start], &s[end + 1..]);
                        single_post = format!("</font>{single_post}");
                        continue;
                    }
                }
                break;
            } else if let Some(start) = s.find("{F:") {
                if let Some(end_rel) = s[start..].find('}') {
                    let end = start + end_rel;
                    let tag = s[start + 3..end].trim().to_string();
                    if !tag.is_empty() {
                        pre.push_str(&format!("<font face=\"{}\">", tag));
                        s = format!("{}{}", &s[..start], &s[end + 1..]);
                        post = format!("</font>{post}");
                        continue;
                    }
                }
                break;
            } else if let Some(start) = s.find("{s:") {
                if let Some(end_rel) = s[start..].find('}') {
                    let end = start + end_rel;
                    let tag = s[start + 3..end].trim().to_string();
                    if !tag.is_empty() {
                        pre.push_str(&format!("<font size=\"{}\">", tag));
                        s = format!("{}{}", &s[..start], &s[end + 1..]);
                        single_post = format!("</font>{single_post}");
                        continue;
                    }
                }
                break;
            } else if let Some(start) = s.find("{S:") {
                if let Some(end_rel) = s[start..].find('}') {
                    let end = start + end_rel;
                    let tag = s[start + 3..end].trim().to_string();
                    if !tag.is_empty() {
                        pre.push_str(&format!("<font size=\"{}\">", tag));
                        s = format!("{}{}", &s[..start], &s[end + 1..]);
                        post = format!("</font>{post}");
                        continue;
                    }
                }
                break;
            } else {
                break;
            }
        }
        s = s
            .replace("{Y:i}", "")
            .replace("{y:i}", "")
            .replace("{Y:b}", "")
            .replace("{y:b}", "")
            .replace("{Y:u}", "")
            .replace("{y:u}", "");
        parts_out.push(format!("{pre}{s}{single_post}"));
    }
    let mut text = parts_out.join(NEWLINE);
    if !post.is_empty() {
        text.push_str(&post);
    }
    text
}

fn u70_encode_text(text: &str) -> String {
    // Port of UnknownSubtitle70.ToText's per-paragraph encoding.
    // Split by newlines (C# SplitToLines).
    let parts = split_lines(text);
    let mut count = 0usize;
    let mut italic_on = false;
    let mut bold_on = false;
    let mut underline_on = false;
    let mut line_sb = String::new();
    for line in &parts {
        if count > 0 {
            line_sb.push('|');
        }
        let mut already_italic = italic_on;
        let already_bold = bold_on;
        let already_underline = underline_on;
        let mut pre = String::new();
        let mut s = line.to_string();
        for i in 0..5 {
            if already_italic && i == 0 {
                italic_on = true;
                bold_on = false;
                underline_on = false;
                pre.push_str("{y:i}");
                already_italic = false;
            } else if s.to_lowercase().starts_with("<i>") {
                italic_on = true;
                bold_on = false;
                underline_on = false;
                if pre != "{y:i}" {
                    pre.push_str("{y:i}");
                }
                s = s[3..].to_string();
            } else if already_bold && i == 0 {
                italic_on = false;
                bold_on = true;
                underline_on = false;
                pre.push_str("{y:b}");
            } else if s.to_lowercase().starts_with("<b>") {
                italic_on = false;
                bold_on = true;
                underline_on = false;
                if pre != "{y:b}" {
                    pre.push_str("{y:b}");
                }
                s = s[3..].to_string();
            } else if already_underline && i == 0 {
                italic_on = false;
                bold_on = false;
                underline_on = true;
                pre.push_str("{y:u}");
            } else if s.to_lowercase().starts_with("<u>") {
                italic_on = false;
                bold_on = false;
                underline_on = true;
                if pre != "{y:u}" {
                    pre.push_str("{y:u}");
                }
                s = s[3..].to_string();
            }

            if s.to_lowercase().starts_with("<font ") {
                if let Some(end) = s.find('>') {
                    let tag = s[..end].to_string();
                    let lower = tag.to_lowercase();
                    let s_lower = s.to_lowercase();
                    let is_all_lines = s.contains('\n') && s_lower.contains("</font>\n");
                    if let Some(color_start) = lower.find(" color=") {
                        let after = color_start + " color=".len();
                        let rest = &tag[after..];
                        let quote = rest.chars().next().unwrap_or('"');
                        if quote == '"' || quote == '\'' {
                            if let Some(color_end_rel) = rest[1..].find(quote) {
                                let mut color = rest[1..1 + color_end_rel].to_string();
                                color = color.trim_start_matches('#').to_string();
                                if color.len() == 6 {
                                    let rr = &color[0..2];
                                    let gg = &color[2..4];
                                    let bb = &color[4..6];
                                    if is_all_lines {
                                        pre.push_str(
                                            &format!("{{c:${}{ }{}}}", bb, gg, rr).replace(' ', ""),
                                        );
                                    } else {
                                        pre.push_str(
                                            &format!("{{C:${}{ }{}}}", bb, gg, rr).replace(' ', ""),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    if let Some(face_start) = lower.find(" face=") {
                        let after = face_start + " face=".len();
                        let rest = &tag[after..];
                        let quote = rest.chars().next().unwrap_or('"');
                        if quote == '"' || quote == '\'' {
                            if let Some(face_end_rel) = rest[1..].find(quote) {
                                let font_name = rest[1..1 + face_end_rel].trim().to_string();
                                if !font_name.is_empty() {
                                    if is_all_lines {
                                        pre.push_str(&format!("{{f:{}}}", font_name));
                                    } else {
                                        pre.push_str(&format!("{{F:{}}}", font_name));
                                    }
                                }
                            }
                        }
                    }
                    if let Some(size_start) = lower.find(" size=") {
                        let after = size_start + " size=".len();
                        let rest = &tag[after..];
                        let quote = rest.chars().next().unwrap_or('"');
                        if quote == '"' || quote == '\'' {
                            if let Some(size_end_rel) = rest[1..].find(quote) {
                                let font_size = rest[1..1 + size_end_rel].trim().to_string();
                                if !font_size.is_empty() {
                                    if is_all_lines {
                                        pre.push_str(&format!("{{s:{}}}", font_size));
                                    } else {
                                        pre.push_str(&format!("{{S:{}}}", font_size));
                                    }
                                }
                            }
                        }
                    }
                    s = s[end + 1..].to_string();
                }
            }
        }

        let lower_s = s.to_lowercase();
        if lower_s.contains("</i>") {
            italic_on = false;
        }
        if lower_s.contains("</b>") {
            bold_on = false;
        }
        if lower_s.contains("</u>") {
            underline_on = false;
        }

        // C# appends HtmlUtil.RemoveHtmlTags(pre + line) (uses original line) then increments count
        // but also builds lineSb with pre+line stripped. We'll follow the observable shape:
        // it pushes HtmlUtil.RemoveHtmlTags(pre + line) (original line variable name reused in C#)
        // Actually C#: lineSb.Append(HtmlUtil.RemoveHtmlTags(pre + line)); count++;
        // where 'line' is the original loop variable (unmodified by tag stripping above except through 's').
        // That means it appends pre + original line (with tags) then strips tags. We'll mimic that.
        let combined = format!("{}{}", pre, line);
        line_sb.push_str(&u70_strip_angle_tags(&combined));
        count += 1;
    }

    let mut text = line_sb;
    let no_of_lines = u70_count_tag(&text, "|") + 1;
    if u70_count_tag(&text, "{y:i}") == no_of_lines && text.starts_with("{y:i}") {
        text = format!("{{Y:i}}{}", text.replace("{y:i}", ""));
    } else if u70_count_tag(&text, "{y:b}") == no_of_lines && text.starts_with("{y:b}") {
        text = format!("{{Y:b}}{}", text.replace("{y:b}", ""));
    } else if u70_count_tag(&text, "{y:u}") == no_of_lines && text.starts_with("{y:u}") {
        text = format!("{{Y:u}}{}", text.replace("{y:u}", ""));
    } else if u70_count_tag(&text, "{y:u}{y:i}") == no_of_lines && text.starts_with("{y:u}{y:i}") {
        text = format!(
            "{{Y:u}}{{Y:i}}{}",
            text.replace("{y:u}", "").replace("{y:i}", "")
        );
    } else if u70_count_tag(&text, "{y:i}{y:u}") == no_of_lines && text.starts_with("{y:i}{y:u}") {
        text = format!(
            "{{Y:i}}{{Y:u}}{}",
            text.replace("{y:i}", "").replace("{y:u}", "")
        );
    } else if u70_count_tag(&text, "{y:i}{y:b}") == no_of_lines && text.starts_with("{y:i}{y:b}") {
        text = format!(
            "{{Y:i}}{{Y:b}}{}",
            text.replace("{y:i}", "").replace("{y:b}", "")
        );
    } else if u70_count_tag(&text, "{y:b}{y:i}") == no_of_lines && text.starts_with("{y:b}{y:i}") {
        text = format!(
            "{{Y:b}}{{Y:i}}{}",
            text.replace("{y:i}", "").replace("{y:b}", "")
        );
    } else if u70_count_tag(&text, "{y:b}{y:u}") == no_of_lines && text.starts_with("{y:b}{y:u}") {
        text = format!(
            "{{Y:b}}{{Y:u}}{}",
            text.replace("{y:b}", "").replace("{y:u}", "")
        );
    } else if u70_count_tag(&text, "{y:u}{y:b}") == no_of_lines && text.starts_with("{y:u}{y:b}") {
        text = format!(
            "{{Y:u}}{{Y:b}}{}",
            text.replace("{y:u}", "").replace("{y:b}", "")
        );
    }

    if u70_count_tag(&text, "{y:i}") == 1 && no_of_lines == 1 {
        text = text.replacen("{y:i}", "{Y:i}", 1);
    }
    if u70_count_tag(&text, "{y:b}") == 1 && no_of_lines == 1 {
        text = text.replacen("{y:b}", "{Y:b}", 1);
    }
    if u70_count_tag(&text, "{y:u}") == 1 && no_of_lines == 1 {
        text = text.replacen("{y:u}", "{Y:u}", 1);
    }

    u70_strip_angle_tags(&text)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle70;

impl SubtitleFormat for UnknownSubtitle70 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 70"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut trimmed_count = 0i32;
        let mut errors = 0i32;
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            if line.contains('[') {
                let s = u70_remove_illegal_spaces(line);
                if u70_is_mine_line(&s) {
                    trimmed_count += 1;
                } else {
                    errors += 1;
                }
            } else {
                errors += 1;
            }
        }
        trimmed_count > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut errors = 0i32;
        for line in lines {
            let s = u70_remove_illegal_spaces(line);
            if u70_is_mine_line(&s) {
                let text_index = u70_text_start_index(&s);
                if text_index < s.len() {
                    let text = &s[text_index..];
                    let temp = &s[..text_index.saturating_sub(1)];
                    let frames_str = temp.replace("][", ":").replace('[', "").replace(']', "");
                    let frames: Vec<&str> = frames_str.split(':').collect();
                    if frames.len() >= 2 {
                        if let (Ok(start_frame), Ok(end_frame)) = (
                            frames[0].trim().parse::<i64>(),
                            frames[1].trim().parse::<i64>(),
                        ) {
                            let decoded = u70_decode_line(text);
                            let p = Paragraph::new(
                                0,
                                decoded,
                                TimeCode::new(frames_to_ms(start_frame as f64)),
                                TimeCode::new(frames_to_ms(end_frame as f64)),
                            );
                            subtitle.paragraphs.push(p);
                            continue;
                        }
                    }
                }
                errors += 1;
            } else if !line.trim().is_empty() {
                errors += 1;
            }
        }

        // C# post pass: fix 0 start/end times based on previous.
        for j in 0..subtitle.paragraphs.len() {
            let prev_end = if j > 0 {
                subtitle.paragraphs[j - 1].end_time.total_milliseconds()
            } else {
                0.0
            };
            let p = &mut subtitle.paragraphs[j];
            if p.start_time.total_milliseconds() == 0.0 && j > 0 {
                p.start_time = TimeCode::new(prev_end + 1.0);
            }
            if p.end_time.total_milliseconds() == 0.0 {
                p.end_time = TimeCode::new(p.start_time.total_milliseconds());
            }
        }

        renumber(subtitle);
        if subtitle.paragraphs.is_empty() && errors > 0 {
            return Err(FormatError::LoadFailed(
                "No valid Unknown 70 cues parsed".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        for p in &subtitle.paragraphs {
            sb.push('[');
            sb.push_str(&ms_to_frames(p.start_time.total_milliseconds()).to_string());
            sb.push_str("][");
            sb.push_str(&ms_to_frames(p.end_time.total_milliseconds()).to_string());
            sb.push(']');
            sb.push_str(&u70_encode_text(&p.text));
            sb.push_str(NEWLINE);
        }
        Ok(trim_trailing_newlines(&sb))
    }
}

// ---------------------------------------------------------------------------
// Unknown 71
// ---------------------------------------------------------------------------
// Unknown 71 (`.txt`).
//
// Numbered paragraphs with space-separated time codes:
// `1 .`
// ` 0 0 : 0 0 : 0 4 : 1 2`
// ` 0 0 : 0 0 : 0 6 : 0 5`
// ` H a l l o !`
// C# reference: `UnknownSubtitle71.cs`.

fn u71_add_spaces(text: &str) -> String {
    if text.is_empty() {
        return " ".to_string();
    }
    let mut sb = String::from(" ");
    for ch in text.chars() {
        sb.push(ch);
        sb.push(' ');
    }
    sb
}

fn u71_remove_spaces(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let trimmed = text.trim();
    let bytes: Vec<char> = trimmed.chars().collect();
    for (i, ch) in bytes.iter().enumerate() {
        if i % 2 == 1 && *ch != ' ' {
            return trimmed.to_string();
        }
    }
    let mut sb = String::new();
    for (i, ch) in bytes.iter().enumerate() {
        if i % 2 == 0 {
            sb.push(*ch);
        }
    }
    sb
}

fn u71_is_timecode(line: &str) -> bool {
    // Matches " 0 0 : 0 0 : 0 4 : 1 2 " or "0 0 : 0 0 : 0 4 : 1 2" (trimmed form)
    let s = line;
    let trimmed = s.trim();
    let form = if u71_match_spaced_timecode(s) {
        Some(s)
    } else if u71_match_spaced_timecode_trimmed(trimmed) {
        Some(trimmed)
    } else {
        None
    };
    form.is_some()
}

fn u71_match_spaced_timecode(s: &str) -> bool {
    // ^ \d \d : \d \d : \d \d : \d \d $
    let b: Vec<char> = s.chars().collect();
    b.len() == 23
        && b[0] == ' '
        && b[1].is_ascii_digit()
        && b[2] == ' '
        && b[3].is_ascii_digit()
        && b[4] == ' '
        && b[5] == ':'
        && b[6] == ' '
        && b[7].is_ascii_digit()
        && b[8] == ' '
        && b[9].is_ascii_digit()
        && b[10] == ' '
        && b[11] == ':'
        && b[12] == ' '
        && b[13].is_ascii_digit()
        && b[14] == ' '
        && b[15].is_ascii_digit()
        && b[16] == ' '
        && b[17] == ':'
        && b[18] == ' '
        && b[19].is_ascii_digit()
        && b[20] == ' '
        && b[21].is_ascii_digit()
        && b[22] == ' '
}

fn u71_match_spaced_timecode_trimmed(s: &str) -> bool {
    // ^\d \d : \d \d : \d \d : \d \d$
    let b: Vec<char> = s.chars().collect();
    b.len() == 21
        && b[0].is_ascii_digit()
        && b[1] == ' '
        && b[2].is_ascii_digit()
        && b[3] == ' '
        && b[4] == ':'
        && b[5] == ' '
        && b[6].is_ascii_digit()
        && b[7] == ' '
        && b[8].is_ascii_digit()
        && b[9] == ' '
        && b[10] == ':'
        && b[11] == ' '
        && b[12].is_ascii_digit()
        && b[13] == ' '
        && b[14].is_ascii_digit()
        && b[15] == ' '
        && b[16] == ':'
        && b[17] == ' '
        && b[18].is_ascii_digit()
        && b[19] == ' '
        && b[20].is_ascii_digit()
}

fn u71_encode_time(tc: &TimeCode) -> String {
    u71_add_spaces(&encode_hhmmssff(tc))
}

fn u71_decode_time(line: &str) -> Option<TimeCode> {
    let compact = u71_remove_spaces(line.trim());
    let parts: Vec<&str> = compact.split(':').collect();
    decode_frames_four_parts(&parts)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle71;

impl SubtitleFormat for UnknownSubtitle71 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 71"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        let mut errors = 0i32;
        let mut saw_number = false;
        let mut saw_time = false;
        for line in lines {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            let no_dot = t.trim_end_matches('.').trim();
            let no_dot = u71_remove_spaces(no_dot);
            if is_integer(&no_dot) {
                saw_number = true;
                count += 1;
            } else if u71_is_timecode(line) {
                saw_time = true;
                count += 1;
            } else if saw_number || saw_time {
                // text line is fine
                count += 1;
            } else {
                errors += 1;
            }
        }
        saw_number && saw_time && count > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        #[derive(Clone, Copy, PartialEq)]
        enum Expecting {
            Number,
            TimeStart,
            TimeEnd,
            Text,
        }
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        let mut expecting = Expecting::Number;
        let mut _error_count: i32 = 0;

        for line in lines {
            let trimmed = line.trim();
            let trimmed_end = line.trim_end();

            if expecting == Expecting::Number && u71_is_timecode(line) {
                _error_count += 1;
                if let Some(p) = paragraph.take() {
                    subtitle.paragraphs.push(p);
                }
                paragraph = Some(Paragraph::new(
                    0,
                    "",
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                expecting = Expecting::TimeStart;
            }

            let number_candidate = u71_remove_spaces(trimmed.trim_end_matches('.').trim());
            if trimmed_end.ends_with('.') && is_integer(&number_candidate) {
                if let Some(p) = paragraph.take() {
                    subtitle.paragraphs.push(p);
                }
                paragraph = Some(Paragraph::new(
                    0,
                    "",
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
                expecting = Expecting::TimeStart;
            } else if expecting == Expecting::TimeStart && u71_is_timecode(line) {
                if let Some(ref mut p) = paragraph {
                    if let Some(tc) = u71_decode_time(line) {
                        p.start_time = tc;
                        expecting = Expecting::TimeEnd;
                    } else {
                        _error_count += 1;
                        expecting = Expecting::Number;
                    }
                }
            } else if expecting == Expecting::TimeEnd && u71_is_timecode(line) {
                if let Some(ref mut p) = paragraph {
                    if let Some(tc) = u71_decode_time(line) {
                        p.end_time = tc;
                        expecting = Expecting::Text;
                    } else {
                        _error_count += 1;
                        expecting = Expecting::Number;
                    }
                }
            } else {
                if line == " " || trimmed == "...........\\..........." {
                    // skip
                } else if line == "*END*" {
                    _error_count += 1;
                    if let Some(p) = paragraph.take() {
                        subtitle.paragraphs.push(p);
                    }
                    paragraph = Some(Paragraph::new(
                        0,
                        "",
                        TimeCode::new(0.0),
                        TimeCode::new(0.0),
                    ));
                    expecting = Expecting::Number;
                } else if expecting == Expecting::Text {
                    if let Some(ref mut p) = paragraph {
                        if !line.is_empty() {
                            let s = u71_remove_spaces(line);
                            if p.text.is_empty() {
                                p.text = s;
                            } else {
                                p.text.push_str(NEWLINE);
                                p.text.push_str(&s);
                            }
                            if p.text.len() > 2000 {
                                _error_count += 100;
                                break;
                            }
                        }
                    }
                } else if line.len() > 1 {
                    _error_count += 1;
                    if _error_count > 200 && subtitle.paragraphs.is_empty() {
                        return Err(FormatError::LoadFailed(
                            "Unknown 71: too many errors".to_string(),
                        ));
                    }
                }
            }
        }

        if let Some(p) = paragraph {
            if !p.text.is_empty() {
                subtitle.paragraphs.push(p);
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        let mut count = 0usize;
        for p in &subtitle.paragraphs {
            count += 1;
            let text = u71_add_spaces(&strip_html_tags(&remove_ssa_tags(&p.text, false, true)));
            sb.push_str(&format!(
                "{count} . {nl}{nl}{start}{nl}{nl}{end}{nl}{nl}{text}{nl}{nl}",
                count = count,
                nl = NEWLINE,
                start = u71_encode_time(&p.start_time),
                end = u71_encode_time(&p.end_time),
                text = text
            ));
        }
        Ok(sb.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 72
// ---------------------------------------------------------------------------
// Unknown 72 (`.txt`).
//
// `hh:mm:ss.mmm` start-only timestamp followed by one or more text lines.
// C# reference: `UnknownSubtitle72.cs`.

fn u72_is_timestamp(line: &str) -> bool {
    // ^\d\d:\d\d:\d\d.\d{1,3}$
    let b = line.as_bytes();
    if b.len() < 10 || b.len() > 12 {
        return false;
    }
    b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2] == b':'
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
        && b[5] == b':'
        && b[6].is_ascii_digit()
        && b[7].is_ascii_digit()
        && b[8] == b'.'
        && b[9..].iter().all(|c| c.is_ascii_digit())
}

fn u72_parse_timestamp(line: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = line.trim().split([':', '.']).collect();
    if parts.len() != 4 {
        return None;
    }
    let h: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let s: i64 = parts[2].parse().ok()?;
    let ms_str = parts[3];
    let ms: i64 = match ms_str.len() {
        1 => ms_str.parse::<i64>().ok()? * 100,
        2 => ms_str.parse::<i64>().ok()? * 10,
        3 => ms_str.parse().ok()?,
        _ => return None,
    };
    Some(TimeCode::new(
        (h * 3_600_000 + m * 60_000 + s * 1_000 + ms) as f64,
    ))
}

fn u72_encode_timestamp(tc: &TimeCode) -> String {
    let total = tc.total_milliseconds().max(0.0).round() as i64;
    let ms = total % 1000;
    let sec = total / 1000;
    let h = sec / 3600;
    let m = (sec / 60) % 60;
    let s = sec % 60;
    format!("{h:02}:{m:02}:{s:02}.{ms:03}")
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle72;

impl SubtitleFormat for UnknownSubtitle72 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 72"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        let mut saw_first = false;
        for line in lines {
            let t = line.trim_end();
            if t.is_empty() {
                continue;
            }
            if !saw_first {
                saw_first = true;
                if !u72_is_timestamp(t) {
                    return false;
                }
            }
            if u72_is_timestamp(t) {
                count += 1;
            }
        }
        count > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let line_trim_end = line.trim_end().to_string();
            if line_trim_end.contains(':') && u72_is_timestamp(&line_trim_end) {
                // C# increments _errorCount when previous paragraph text is empty but still proceeds.
                let mut p = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
                if let Some(tc) = u72_parse_timestamp(&line_trim_end) {
                    p.start_time = tc;
                    subtitle.paragraphs.push(p);
                }
            } else if !subtitle.paragraphs.is_empty() {
                let last = subtitle.paragraphs.last_mut().unwrap();
                if last.text.chars().count() < 1000 {
                    if last.text.is_empty() {
                        last.text = line_trim_end.trim().to_string();
                    } else {
                        last.text.push_str(NEWLINE);
                        last.text.push_str(line_trim_end.trim());
                    }
                }
            }
        }

        // Post pass: compute end times
        let count = subtitle.paragraphs.len();
        for index in 0..count {
            let text = subtitle.paragraphs[index]
                .text
                .replace(&format!("{NEWLINE}{NEWLINE}"), NEWLINE);
            subtitle.paragraphs[index].text = text;
            let next_start = if index + 1 < count {
                Some(
                    subtitle.paragraphs[index + 1]
                        .start_time
                        .total_milliseconds(),
                )
            } else {
                None
            };
            let start = subtitle.paragraphs[index].start_time.total_milliseconds();
            let mut end = start
                + optimal_display_milliseconds(&subtitle.paragraphs[index].text, OPTIMAL_CPS)
                + 100.0;
            if let Some(ns) = next_start {
                if end >= ns {
                    end = ns - 1.0;
                }
            }
            subtitle.paragraphs[index].end_time = TimeCode::new(end);
        }

        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        for p in &subtitle.paragraphs {
            sb.push_str(&u72_encode_timestamp(&p.start_time));
            sb.push_str(NEWLINE);
            sb.push_str(&p.text);
            sb.push_str(NEWLINE);
            sb.push_str(NEWLINE);
        }
        Ok(sb.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 73
// ---------------------------------------------------------------------------
// Unknown 73 (`.txt`).
//
// `index:HH:MM:SS:FF HH:MM:SS:FF SS:FF` followed by text lines.
// C# reference: `UnknownSubtitle73.cs`.

fn u73_is_timecode_line(line: &str) -> bool {
    // ^\d+:\d\d:\d\d:\d\d:\d\d \d\d:\d\d:\d\d:\d\d \d\d:\d\d$
    let b = line.as_bytes();
    // minimum: "0:00:00:00:00 00:00:00:00 00:00" = 31 chars
    if b.len() < 31 {
        return false;
    }
    let mut i = 0usize;
    let digit_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == digit_start || i >= b.len() || b[i] != b':' {
        return false;
    }
    i += 1;
    // HH:MM:SS:FF
    let rest = &line[i..];
    let rb = rest.as_bytes();
    // expected "00:00:00:00 00:00:00:00 00:00" = 29 chars
    if rb.len() != 29 {
        return false;
    }
    let check = |idx: usize, ch: u8| rb.get(idx).copied() == Some(ch);
    let isd = |idx: usize| rb.get(idx).map(|c| c.is_ascii_digit()).unwrap_or(false);
    isd(0)
        && isd(1)
        && check(2, b':')
        && isd(3)
        && isd(4)
        && check(5, b':')
        && isd(6)
        && isd(7)
        && check(8, b':')
        && isd(9)
        && isd(10)
        && check(11, b' ')
        && isd(12)
        && isd(13)
        && check(14, b':')
        && isd(15)
        && isd(16)
        && check(17, b':')
        && isd(18)
        && isd(19)
        && check(20, b':')
        && isd(21)
        && isd(22)
        && check(23, b' ')
        && isd(24)
        && isd(25)
        && check(26, b':')
        && isd(27)
        && isd(28)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle73;

impl SubtitleFormat for UnknownSubtitle73 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 73"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        for line in lines {
            let s = line.trim();
            if s.is_empty() {
                continue;
            }
            if u73_is_timecode_line(s) {
                count += 1;
            }
        }
        count > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let s = line.to_string();
            if u73_is_timecode_line(s.trim()) {
                let s_trim = s.trim();
                if let Some(colon_pos) = s_trim.find(':') {
                    let rest = s_trim[colon_pos + 1..].trim();
                    let temp: Vec<&str> = rest.split_whitespace().collect();
                    if temp.len() > 1 {
                        let start_parts: Vec<&str> = temp[0].split(':').collect();
                        let end_parts: Vec<&str> = temp[1].split(':').collect();
                        if start_parts.len() == 4 && end_parts.len() == 4 {
                            if let (Some(start), Some(end)) = (
                                decode_frames_four_parts(&start_parts),
                                decode_frames_four_parts(&end_parts),
                            ) {
                                let para = Paragraph::new(0, "", start, end);
                                subtitle.paragraphs.push(para);
                                continue;
                            }
                        }
                    }
                }
                // if parse failed, skip
            } else if line.trim().is_empty() {
                // skip empty lines
            } else if subtitle.paragraphs.is_empty() {
                // error but continue
            } else {
                let last = subtitle.paragraphs.last_mut().unwrap();
                if last.text.is_empty() {
                    last.text = line.to_string();
                } else {
                    last.text.push_str(NEWLINE);
                    last.text.push_str(line);
                }
                last.text = last.text.trim().to_string();
                if last.text.chars().count() > 1000 {
                    return Err(FormatError::LoadFailed(
                        "Unknown 73: text too long".to_string(),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        let mut index = 0usize;
        for p in &subtitle.paragraphs {
            index += 1;
            let mut text = strip_html_tags(&p.text);
            // C# replaces Environment.NewLine with "\n\n"
            text = text.replace("\r\n", "\n").replace('\n', "\n\n");
            let dur_total =
                (p.end_time.total_milliseconds() - p.start_time.total_milliseconds()).max(0.0);
            let dur_sec = (dur_total / 1000.0).trunc() as i64;
            let dur_frames = milliseconds_to_frames_max_frame_rate(dur_total % 1000.0);
            sb.push_str(&format!(
                "{index}:{start} {end} {dur_sec:02}:{dur_frames:02}\n{text}\n\n",
                index = index,
                start = encode_hhmmssff(&p.start_time),
                end = encode_hhmmssff(&p.end_time),
                dur_sec = dur_sec,
                dur_frames = dur_frames,
                text = text
            ));
        }
        Ok(sb.trim_end_matches('\n').trim_end_matches('\r').to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 74
// ---------------------------------------------------------------------------
// Unknown 74 (`.txt`).
//
// `HH:MM:SS` start-only timestamp followed by text lines until next timestamp.
// C# reference: `UnknownSubtitle74.cs`.

fn u74_is_timecode(line: &str) -> bool {
    // ^\d\d:\d\d:\d\d$
    let b = line.as_bytes();
    b.len() == 8
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2] == b':'
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
        && b[5] == b':'
        && b[6].is_ascii_digit()
        && b[7].is_ascii_digit()
}

fn u74_parse_time(line: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = line.trim().split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let s: i64 = parts[2].parse().ok()?;
    Some(TimeCode::new((h * 3600 + m * 60 + s) as f64 * 1000.0))
}

fn u74_encode_time(p: &Paragraph) -> String {
    // Mirrors C#: uses Hours/Minutes components and Seconds component (+1 if ms>=500),
    // without carry-over (literal C# behavior).
    let (hours, minutes, mut seconds, milliseconds) = time_parts(&p.start_time);
    if milliseconds >= 500 {
        seconds += 1;
    }
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle74;

impl SubtitleFormat for UnknownSubtitle74 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 74"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        let mut i = 0usize;
        while i < lines.len() {
            let line = lines[i].trim_end();
            let next = if i + 1 < lines.len() {
                lines[i + 1].trim_end()
            } else {
                ""
            };
            if line.len() == 8
                && line.as_bytes().get(2) == Some(&b':')
                && u74_is_timecode(line)
                && !u74_is_timecode(next)
            {
                count += 1;
                i += 2;
                continue;
            }
            i += 1;
        }
        count > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut i = 0usize;
        let mut paragraph: Option<Paragraph> = None;
        while i < lines.len() {
            let line = lines[i].trim_end().to_string();
            let next = if i + 1 < lines.len() {
                lines[i + 1].to_string()
            } else {
                String::new()
            };
            let is_time = line.len() == 8
                && line.as_bytes().get(2) == Some(&b':')
                && u74_is_timecode(&line)
                && !u74_is_timecode(&next);
            if is_time {
                let mut p = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
                if let Some(tc) = u74_parse_time(&line) {
                    p.start_time = tc;
                    p.text = next.clone();
                    if !p.text.trim().is_empty() {
                        subtitle.paragraphs.push(p.clone());
                        paragraph = Some(p);
                        i += 1; // consumed next
                    }
                }
            } else {
                if let Some(ref mut p) = paragraph {
                    if p.text.chars().count() < 500 {
                        if !p.text.is_empty() {
                            p.text.push_str(NEWLINE);
                        }
                        p.text.push_str(&line);
                        // update last in subtitle
                        if let Some(last) = subtitle.paragraphs.last_mut() {
                            last.text = p.text.clone();
                        }
                    } else {
                        return Err(FormatError::LoadFailed(
                            "Unknown 74: text too long".to_string(),
                        ));
                    }
                }
            }
            i += 1;
        }

        // clean double newlines and set end times
        for p in subtitle.paragraphs.iter_mut() {
            while p.text.contains(&format!("{NEWLINE}{NEWLINE}")) {
                p.text = p.text.replace(&format!("{NEWLINE}{NEWLINE}"), NEWLINE);
            }
        }
        let count = subtitle.paragraphs.len();
        for idx in 0..count {
            let next_start = if idx + 1 < count {
                Some(subtitle.paragraphs[idx + 1].start_time.total_milliseconds())
            } else {
                None
            };
            let end = if let Some(ns) = next_start {
                ns - 1.0
            } else {
                subtitle.paragraphs[idx].start_time.total_milliseconds() + 2500.0
            };
            subtitle.paragraphs[idx].end_time = TimeCode::new(end);
            while subtitle.paragraphs[idx]
                .text
                .contains(&format!("{NEWLINE}{NEWLINE}"))
            {
                subtitle.paragraphs[idx].text = subtitle.paragraphs[idx]
                    .text
                    .replace(&format!("{NEWLINE}{NEWLINE}"), NEWLINE);
            }
        }

        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        for p in &subtitle.paragraphs {
            sb.push_str(&u74_encode_time(p));
            sb.push_str(NEWLINE);
            sb.push_str(&p.text);
            sb.push_str(NEWLINE);
            sb.push_str(NEWLINE);
        }
        Ok(sb.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 75
// ---------------------------------------------------------------------------
// Unknown 75 (`.txt`).
//
// `0001:   124+12    127+12` followed by text lines; times are `seconds+frames`.
// C# reference: `UnknownSubtitle75.cs`.

fn u75_is_timecode(line: &str) -> bool {
    // ^\d\d\d\d:\s+\d+\+\d+\s+\d+\+\d+$
    let b = line.as_bytes();
    if b.len() < 12 {
        return false;
    }
    if !(b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4] == b':')
    {
        return false;
    }
    let mut i = 5;
    // whitespace
    let ws_start = i;
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    if i == ws_start {
        return false;
    }
    // digits
    let d1 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d1 || i >= b.len() || b[i] != b'+' {
        return false;
    }
    i += 1;
    let d2 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d2 {
        return false;
    }
    // whitespace
    let ws2 = i;
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    if i == ws2 {
        return false;
    }
    let d3 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d3 || i >= b.len() || b[i] != b'+' {
        return false;
    }
    i += 1;
    let d4 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d4 {
        return false;
    }
    i == b.len()
}

fn u75_parse_seconds_frames(token: &str) -> Option<TimeCode> {
    let mut it = token.split('+');
    let sec: i64 = it.next()?.trim().parse().ok()?;
    let frames: i64 = it.next()?.trim().parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    let frame_ms = ((frames * 1001 + 12) / 24).min(999);
    Some(TimeCode::new(sec as f64 * 1000.0 + frame_ms as f64))
}

fn u75_encode_tc(tc: &TimeCode) -> String {
    let seconds = (tc.total_milliseconds() / 1000.0).trunc() as i64;
    let (_h, _m, _s, ms) = time_parts(tc);
    let frames = milliseconds_to_frames_max_frame_rate(ms as f64);
    format!("{seconds:00}+{frames:00}")
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle75;

impl SubtitleFormat for UnknownSubtitle75 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 75"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        for line in lines {
            let t = line.trim_end();
            if t.len() > 8 && t.as_bytes().get(4) == Some(&b':') && u75_is_timecode(t) {
                count += 1;
            }
        }
        count > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        for line in lines {
            let line_trim_end = line.trim_end().to_string();
            if line_trim_end.len() > 8
                && line_trim_end.as_bytes().get(4) == Some(&b':')
                && u75_is_timecode(&line_trim_end)
            {
                if let Some(p) = paragraph.take() {
                    if !p.text.trim().is_empty() {
                        subtitle.paragraphs.push(p);
                    }
                }
                let mut p = Paragraph::new(0, "", TimeCode::new(0.0), TimeCode::new(0.0));
                let arr: Vec<&str> = line_trim_end.split_whitespace().collect();
                if arr.len() == 3 {
                    if let (Some(st), Some(et)) = (
                        u75_parse_seconds_frames(arr[1]),
                        u75_parse_seconds_frames(arr[2]),
                    ) {
                        p.start_time = st;
                        p.end_time = et;
                    }
                }
                paragraph = Some(p);
            } else if let Some(ref mut p) = paragraph {
                if p.text.chars().count() < 500 {
                    if p.text.is_empty() {
                        p.text = line_trim_end.trim().to_string();
                    } else {
                        p.text.push_str(NEWLINE);
                        p.text.push_str(line_trim_end.trim());
                    }
                } else {
                    return Err(FormatError::LoadFailed(
                        "Unknown 75: text too long".to_string(),
                    ));
                }
            }
        }
        if let Some(p) = paragraph {
            if !p.text.trim().is_empty() && p.text != "END OF THE FILM" {
                subtitle.paragraphs.push(p);
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        let header = if title.is_empty() {
            "Subtitle".to_string()
        } else {
            title
        };
        sb.push_str(&header);
        sb.push_str(NEWLINE);
        sb.push_str("REEL 1                                ");
        sb.push_str(NEWLINE);
        for (index, p) in subtitle.paragraphs.iter().enumerate() {
            sb.push_str(&format!(
                "{:04}:   {}    {}{}{}{}",
                index + 1,
                u75_encode_tc(&p.start_time),
                u75_encode_tc(&p.end_time),
                NEWLINE,
                p.text,
                NEWLINE
            ));
        }
        Ok(sb.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 76
// ---------------------------------------------------------------------------
// Unknown 76 (`.xml`).
//
// `<timedtext><text t="ms" d="ms">...</text></timedtext>`
// C# reference: `UnknownSubtitle76.cs`.

fn u76_find_attr(tag: &str, name: &str) -> Option<String> {
    // very small attribute finder: name="value" or name='value'
    let needle1 = format!("{name}=\"");
    let needle2 = format!("{name}='");
    if let Some(pos) = tag.find(&needle1) {
        let rest = &tag[pos + needle1.len()..];
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    if let Some(pos) = tag.find(&needle2) {
        let rest = &tag[pos + needle2.len()..];
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    None
}

fn u76_unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn u76_escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle76;

impl SubtitleFormat for UnknownSubtitle76 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 76"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let xml = lines.join("\n");
        let lower = xml.to_lowercase();
        if !lower.contains("<timedtext") {
            return false;
        }
        // Must have root-like timedtext and at least one <text node
        let has_text = lower.contains("<text");
        if !has_text {
            return false;
        }
        // crude root check: <timedtext appears
        true
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = lines.join("\n");
        let mut pos = 0usize;
        while let Some(start_rel) = xml[pos..].find("<text") {
            let start = pos + start_rel;
            // find end of opening tag
            let Some(gt_rel) = xml[start..].find('>') else {
                break;
            };
            let gt = start + gt_rel;
            let tag = &xml[start..=gt];
            // self-closing?
            let (inner, next_pos) = if tag.ends_with("/>") {
                (String::new(), gt + 1)
            } else {
                let close_tag = "</text>";
                if let Some(end_rel) = xml[gt + 1..].to_lowercase().find(close_tag) {
                    let end = gt + 1 + end_rel;
                    let inner = xml[gt + 1..end].to_string();
                    (inner, end + close_tag.len())
                } else {
                    (String::new(), gt + 1)
                }
            };
            let t_attr = u76_find_attr(tag, "t");
            let d_attr = u76_find_attr(tag, "d");
            if let (Some(t), Some(d)) = (t_attr, d_attr) {
                if let (Ok(t_ms), Ok(d_ms)) = (t.trim().parse::<f64>(), d.trim().parse::<f64>()) {
                    let start_tc = TimeCode::new(t_ms);
                    let end_tc = TimeCode::new(t_ms + d_ms);
                    let mut text = u76_unescape_xml(&inner);
                    text = text.replace("   ", " ").replace("  ", " ");
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, text, start_tc, end_tc));
                }
            }
            pos = next_pos;
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        sb.push_str("<?xml version=\"1.0\" encoding=\"utf-8\" ?>");
        sb.push_str(NEWLINE);
        sb.push_str("<timedtext>");
        for p in &subtitle.paragraphs {
            let dur = (p.end_time.total_milliseconds() - p.start_time.total_milliseconds()).round()
                as i64;
            let start = p.start_time.total_milliseconds().round() as i64;
            sb.push_str(&format!(
                "<text d=\"{}\" t=\"{}\">{}</text>",
                dur,
                start,
                u76_escape_xml(&p.text)
            ));
        }
        sb.push_str("</timedtext>");
        Ok(sb)
    }
}

// ---------------------------------------------------------------------------
// Unknown 77
// ---------------------------------------------------------------------------
// Unknown 77 (`.txt`).
//
// `HH:MM:SS:FF -> HH:MM:SS:FF` followed by text lines.
// C# reference: `UnknownSubtitle77.cs`.

fn u77_is_timecode(line: &str) -> bool {
    // ^\d\d:\d\d:\d\d:\d\d\s+->\s+\d\d:\d\d:\d\d:\d\d$
    let s = line.trim();
    // find ->
    let Some(arrow) = s.find("->") else {
        return false;
    };
    let left = s[..arrow].trim();
    let right = s[arrow + 2..].trim();
    let lp: Vec<&str> = left.split(':').collect();
    let rp: Vec<&str> = right.split(':').collect();
    if lp.len() != 4 || rp.len() != 4 {
        return false;
    }
    lp.iter()
        .chain(rp.iter())
        .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_digit()))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle77;

impl SubtitleFormat for UnknownSubtitle77 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 77"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        for line in lines {
            if u77_is_timecode(line) {
                count += 1;
            }
        }
        count > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut p: Option<Paragraph> = None;
        for line in lines {
            if u77_is_timecode(line) {
                let s = line.trim();
                if let Some(arrow) = s.find("->") {
                    let start = s[..arrow].trim();
                    let end = s[arrow + 2..].trim();
                    let sp: Vec<&str> = start.split(':').collect();
                    let ep: Vec<&str> = end.split(':').collect();
                    if sp.len() == 4 && ep.len() == 4 {
                        if let (Some(st), Some(et)) =
                            (decode_frames_four_parts(&sp), decode_frames_four_parts(&ep))
                        {
                            let para = Paragraph::new(0, "", st, et);
                            subtitle.paragraphs.push(para);
                            p = subtitle.paragraphs.last().cloned();
                            continue;
                        }
                    }
                }
                p = None;
            } else if line.trim().is_empty() {
                // skip
            } else if let Some(last) = subtitle.paragraphs.last_mut() {
                if last.text.is_empty() {
                    last.text = line.to_string();
                } else {
                    last.text.push_str(NEWLINE);
                    last.text.push_str(line);
                }
                let _ = p.as_ref();
            }
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        for p in &subtitle.paragraphs {
            sb.push_str(&format!(
                "{} -> {}{}{}{}",
                encode_hhmmssff(&p.start_time),
                encode_hhmmssff(&p.end_time),
                NEWLINE,
                strip_html_tags(&remove_ssa_tags(&p.text, false, true)),
                NEWLINE
            ));
        }
        Ok(sb.to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 78
// ---------------------------------------------------------------------------
// Unknown 78 (`.xml`).
//
// CCTV/Jetsen-style XML with `<TextSection><TextScreen>` entries.
// C# reference: `UnknownSubtitle78.cs`.

fn u78_extract_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(u76_unescape_xml(&xml[start..end]))
}

fn u78_extract_all_blocks(xml: &str, tag: &str) -> Vec<String> {
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(srel) = xml[pos..].find(&open_pat) {
        let s = pos + srel;
        let Some(gt_rel) = xml[s..].find('>') else {
            break;
        };
        let gt = s + gt_rel;
        if let Some(erel) = xml[gt + 1..].find(&close_pat) {
            let e = gt + 1 + erel;
            out.push(xml[s..e + close_pat.len()].to_string());
            pos = e + close_pat.len();
        } else {
            break;
        }
    }
    out
}

fn u78_decode_timecode(value: &str) -> Option<TimeCode> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    if parts.len() != 4 {
        return None;
    }
    decode_frames_four_parts(&parts)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle78;

impl SubtitleFormat for UnknownSubtitle78 {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Unknown 78"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let xml = lines.join("\n");
        xml.contains("<TextSection>") && xml.contains("<TextScreen>")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = lines.join("\n");
        if !xml.contains("<TextSection>") || !xml.contains("<TextScreen>") {
            return Ok(());
        }
        for screen in u78_extract_all_blocks(&xml, "TextScreen") {
            let Some(tc_in) = u78_extract_tag_text(&screen, "TimeCodeIn") else {
                continue;
            };
            let Some(tc_out) = u78_extract_tag_text(&screen, "TimeCodeOut") else {
                continue;
            };
            let Some(start) = u78_decode_timecode(&tc_in) else {
                continue;
            };
            let Some(end) = u78_decode_timecode(&tc_out) else {
                continue;
            };
            let mut texts: Vec<String> = Vec::new();
            for block in u78_extract_all_blocks(&screen, "TextBlock") {
                if let Some(s) = u78_extract_tag_text(&block, "String") {
                    if !s.is_empty() {
                        texts.push(s);
                    }
                }
            }
            let text = texts.join(NEWLINE).trim().to_string();
            subtitle
                .paragraphs
                .push(Paragraph::new(0, text, start, end));
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let first = subtitle
            .paragraphs
            .first()
            .map(|p| encode_hhmmssff(&p.start_time))
            .unwrap_or_else(|| "00:00:00:00".to_string());
        let last = subtitle
            .paragraphs
            .last()
            .map(|p| encode_hhmmssff(&p.start_time))
            .unwrap_or_else(|| "00:00:00:00".to_string());
        let today = "2026-01-01".to_string();
        let mut sb = String::new();
        sb.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        sb.push_str("<Document version=\"1.0\">\n");
        sb.push_str("  <FileInfo>\n");
        sb.push_str("    <FileID>CCTV Subtitle Sequence File</FileID>\n");
        sb.push_str("    <FileVersion>1.0</FileVersion>\n");
        sb.push_str("    <CodePage>1</CodePage>\n");
        sb.push_str("    <Program>CG1</Program>\n");
        sb.push_str("    <Author>Jetsen</Author>\n");
        sb.push_str("    <Description>CCTV Subtitle Sequence Generate by Jetsen</Description>\n");
        sb.push_str(&format!("    <CreationDate>{today}</CreationDate>\n"));
        sb.push_str(&format!("    <RevisionDate>{today}</RevisionDate>\n"));
        sb.push_str("    <RevisionNumber>1</RevisionNumber>\n");
        sb.push_str("    <Language>\n      <Primary>0</Primary>\n      <Secondary>0</Secondary>\n    </Language>\n");
        sb.push_str("    <VideoStandard>HD_1080_25i</VideoStandard>\n");
        sb.push_str("    <SectionCount>1</SectionCount>\n");
        sb.push_str("  </FileInfo>\n");
        sb.push_str("  <TextSection>\n");
        sb.push_str("    <SectionInfo>\n");
        sb.push_str(&format!(
            "      <ScreenCount>{}</ScreenCount>\n",
            subtitle.paragraphs.len()
        ));
        sb.push_str("      <BlockCount>2</BlockCount>\n");
        sb.push_str("      <TimeCodeMode>2</TimeCodeMode>\n");
        sb.push_str(&format!("      <StartTimeCode>{first}</StartTimeCode>\n"));
        sb.push_str(&format!("      <EndTimeCode>{last}</EndTimeCode>\n"));
        sb.push_str("      <TrimCodeIn>0</TrimCodeIn>\n");
        sb.push_str("      <TrimCodeOut>66373</TrimCodeOut>\n");
        sb.push_str("    </SectionInfo>\n");
        for p in &subtitle.paragraphs {
            sb.push_str("    <TextScreen>\n");
            sb.push_str(&format!(
                "      <TimeCodeIn>{}</TimeCodeIn>\n",
                encode_hhmmssff(&p.start_time)
            ));
            sb.push_str(&format!(
                "      <TimeCodeOut>{}</TimeCodeOut>\n",
                encode_hhmmssff(&p.end_time)
            ));
            sb.push_str("      <TextBlock>\n");
            sb.push_str(&format!(
                "        <String>{}</String>\n",
                u76_escape_xml(&p.text)
            ));
            sb.push_str("      </TextBlock>\n");
            sb.push_str("      <TextBlock>\n");
            sb.push_str("        <String></String>\n");
            sb.push_str("      </TextBlock>\n");
            sb.push_str("    </TextScreen>\n");
        }
        sb.push_str("  </TextSection>\n");
        sb.push_str("</Document>");
        Ok(sb)
    }
}

// ---------------------------------------------------------------------------
// Unknown 79
// ---------------------------------------------------------------------------
// Unknown 79 (`.txt`).
//
// `SUB [0 N 00:00:00:00>00:00:00:00]` followed by text.
// C# reference: `UnknownSubtitle79.cs`.

fn u79_is_timecode_line(line: &str) -> bool {
    // ^SUB \[\d [NIB] \d\d:\d\d:\d\d:\d\d>\d\d:\d\d:\d\d\:\d\d\]
    let b = line.as_bytes();
    if b.len() < 33 {
        return false;
    }
    // "SUB [0 N 00:00:00:00>00:00:00:00]"
    //  012345678901234567890123456789012
    b.starts_with(b"SUB [")
        && b.get(5).map(|c| c.is_ascii_digit()).unwrap_or(false)
        && b.get(6) == Some(&b' ')
        && matches!(b.get(7), Some(b'N') | Some(b'I') | Some(b'B'))
        && b.get(8) == Some(&b' ')
        && b.get(11) == Some(&b':')
        && b.get(14) == Some(&b':')
        && b.get(17) == Some(&b':')
        && b.get(20) == Some(&b'>')
        && b.get(23) == Some(&b':')
        && b.get(26) == Some(&b':')
        && b.get(29) == Some(&b':')
        && b.get(32) == Some(&b']')
        && b[9].is_ascii_digit()
        && b[10].is_ascii_digit()
        && b[12].is_ascii_digit()
        && b[13].is_ascii_digit()
        && b[15].is_ascii_digit()
        && b[16].is_ascii_digit()
        && b[18].is_ascii_digit()
        && b[19].is_ascii_digit()
        && b[21].is_ascii_digit()
        && b[22].is_ascii_digit()
        && b[24].is_ascii_digit()
        && b[25].is_ascii_digit()
        && b[27].is_ascii_digit()
        && b[28].is_ascii_digit()
        && b[30].is_ascii_digit()
        && b[31].is_ascii_digit()
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle79;

impl SubtitleFormat for UnknownSubtitle79 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 79"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        for line in lines {
            let s = line.trim();
            if s.is_empty() {
                continue;
            }
            if s.len() >= 33 && u79_is_timecode_line(s) {
                count += 1;
            }
        }
        count > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut paragraph: Option<Paragraph> = None;
        let mut formatting = "N".to_string();
        let mut vertical_alignment = "0".to_string();
        for line in lines {
            let s = line.trim().to_string();
            if s.len() >= 33 && u79_is_timecode_line(&s) {
                // flush previous
                if let Some(mut p) = paragraph.take() {
                    // apply formatting/alignment
                    if formatting == "I" {
                        p.text = format!("<i>{}</i>", p.text);
                    } else if formatting == "B" {
                        p.text = format!("<b>{}</b>", p.text);
                    }
                    if matches!(vertical_alignment.as_str(), "7" | "8" | "9") {
                        p.text = format!("{{\\an8}}{}", p.text);
                    } else if matches!(vertical_alignment.as_str(), "3" | "4" | "5" | "6") {
                        p.text = format!("{{\\an5}}{}", p.text);
                    }
                    subtitle.paragraphs.push(p);
                }
                let parts: Vec<&str> = s.split([' ', '>']).collect();
                if parts.len() == 5 {
                    vertical_alignment = parts[1].trim_start_matches('[').to_string();
                    formatting = parts[2].to_string();
                    if let (Some(st), Some(et)) = (
                        decode_frames_four_parts(&parts[3].split(':').collect::<Vec<_>>()),
                        decode_frames_four_parts(
                            &parts[4]
                                .trim_end_matches(']')
                                .split(':')
                                .collect::<Vec<_>>(),
                        ),
                    ) {
                        paragraph = Some(Paragraph::new(0, "", st, et));
                    } else {
                        paragraph = None;
                    }
                }
            } else if let Some(ref mut p) = paragraph {
                if p.text.lines().count() < 15 {
                    if p.text.is_empty() {
                        p.text = line.to_string();
                    } else {
                        p.text.push_str(NEWLINE);
                        p.text.push_str(line);
                    }
                    p.text = p.text.trim().to_string();
                }
            }
        }
        if let Some(mut p) = paragraph.take() {
            if formatting == "I" {
                p.text = format!("<i>{}</i>", p.text);
            } else if formatting == "B" {
                p.text = format!("<b>{}</b>", p.text);
            }
            if matches!(vertical_alignment.as_str(), "7" | "8" | "9") {
                p.text = format!("{{\\an8}}{}", p.text);
            } else if matches!(vertical_alignment.as_str(), "3" | "4" | "5" | "6") {
                p.text = format!("{{\\an5}}{}", p.text);
            }
            subtitle.paragraphs.push(p);
        }
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        for p in &subtitle.paragraphs {
            let mut text = p.text.trim().to_string();
            let mut vertical_alignment = "0";
            if text.starts_with("{\\an7}")
                || text.starts_with("{\\an8}")
                || text.starts_with("{\\an9}")
            {
                vertical_alignment = "9";
            } else if text.starts_with("{\\an4}")
                || text.starts_with("{\\an5}")
                || text.starts_with("{\\an6}")
            {
                vertical_alignment = "5";
            }
            // Remove SSA tags (simple)
            let mut cleaned = String::new();
            let mut chars = text.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '{' {
                    // skip until }
                    for ch in chars.by_ref() {
                        if ch == '}' {
                            break;
                        }
                    }
                } else {
                    cleaned.push(c);
                }
            }
            text = cleaned;
            let mut formatting = "N";
            let lower = text.to_lowercase();
            if lower.starts_with("<i>") {
                formatting = "I";
            } else if lower.starts_with("<b>") {
                formatting = "B";
            }
            let plain = strip_html_tags(&text);
            sb.push_str(&format!(
                "SUB [{va} {fmt} {start}>{end}]{nl}{plain}{nl}{nl}",
                va = vertical_alignment,
                fmt = formatting,
                start = encode_hhmmssff(&p.start_time),
                end = encode_hhmmssff(&p.end_time),
                nl = NEWLINE,
                plain = plain
            ));
        }
        Ok(sb.to_string())
    }
}

// ---------------------------------------------------------------------------
// Unknown 80
// ---------------------------------------------------------------------------
// Unknown 80 (`.txt`).
//
// `[00:02:08.21]text[00:02:13.01]` (single line per cue, `//` = line break).
// C# reference: `UnknownSubtitle80.cs`.

fn u80_is_match(line: &str) -> bool {
    // ^\[\d\d:\d\d:\d\d.\d\d\].*\[\d\d:\d\d:\d\d.\d\d\]$
    let s = line.trim();
    let b = s.as_bytes();
    if b.len() < 26 {
        return false;
    }
    // [00:02:08.21] = 13 chars
    if b[0] != b'[' || b[3] != b':' || b[6] != b':' || b[9] != b'.' || b[12] != b']' {
        return false;
    }
    if !(b[1].is_ascii_digit()
        && b[2].is_ascii_digit()
        && b[4].is_ascii_digit()
        && b[5].is_ascii_digit()
        && b[7].is_ascii_digit()
        && b[8].is_ascii_digit()
        && b[10].is_ascii_digit()
        && b[11].is_ascii_digit())
    {
        return false;
    }
    // end [..] last 13 chars
    let n = b.len();
    let e = n - 13;
    if b[e] != b'[' || b[e + 3] != b':' || b[e + 6] != b':' || b[e + 9] != b'.' || b[e + 12] != b']'
    {
        return false;
    }
    if !(b[e + 1].is_ascii_digit()
        && b[e + 2].is_ascii_digit()
        && b[e + 4].is_ascii_digit()
        && b[e + 5].is_ascii_digit()
        && b[e + 7].is_ascii_digit()
        && b[e + 8].is_ascii_digit()
        && b[e + 10].is_ascii_digit()
        && b[e + 11].is_ascii_digit())
    {
        return false;
    }
    true
}

fn u80_parse_time(s: &str) -> Option<TimeCode> {
    // format 00:02:08.21 (hh:mm:ss.ff)
    let parts: Vec<&str> = s.split([':', '.']).collect();
    if parts.len() != 4 {
        return None;
    }
    decode_frames_four_parts(&parts)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UnknownSubtitle80;

impl SubtitleFormat for UnknownSubtitle80 {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "Unknown 80"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0i32;
        for line in lines {
            let s = line.trim();
            if s.is_empty() {
                continue;
            }
            if s.len() > 25 && u80_is_match(s) {
                count += 1;
            }
        }
        count > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        for line in lines {
            let s = line.trim();
            if s.len() > 25 && u80_is_match(s) {
                // C# does: text = line.Substring(13, line.Length - 26).Replace("//", Environment.NewLine)
                // start = line.Substring(1, 11); end = line.Substring(line.Length - 12, 11)
                let chars: Vec<char> = s.chars().collect();
                if chars.len() < 26 {
                    continue;
                }
                let start_str: String = chars[1..12].iter().collect();
                let end_str: String = chars[chars.len() - 12..chars.len() - 1].iter().collect();
                let text_str: String = chars[13..chars.len() - 13].iter().collect();
                let text_str = text_str.replace("//", NEWLINE);
                if let (Some(st), Some(et)) = (u80_parse_time(&start_str), u80_parse_time(&end_str))
                {
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, text_str, st, et));
                }
            }
        }
        // RemoveEmptyLines + Renumber
        subtitle.paragraphs.retain(|p| !p.text.trim().is_empty());
        renumber(subtitle);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        for p in &subtitle.paragraphs {
            let text = strip_html_tags(p.text.trim())
                .replace("\r\n", "//")
                .replace('\n', "//");
            // C# EncodeTimeCode: "[" + time.ToHHMMSSFF().Remove(8, 1).Insert(8, ".") + "]"
            // "00:02:08:21" -> "00:02:08.21"
            let start_fixed = {
                let s = encode_hhmmssff(&p.start_time);
                let mut c: Vec<char> = s.chars().collect();
                if c.len() >= 9 {
                    c[8] = '.';
                }
                format!("[{}]", c.into_iter().collect::<String>())
            };
            let end_fixed = {
                let s = encode_hhmmssff(&p.end_time);
                let mut c: Vec<char> = s.chars().collect();
                if c.len() >= 9 {
                    c[8] = '.';
                }
                format!("[{}]", c.into_iter().collect::<String>())
            };
            sb.push_str(&start_fixed);
            sb.push_str(&text);
            sb.push_str(&end_fixed);
            sb.push_str(NEWLINE);
        }
        Ok(sb.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn load_with<F: SubtitleFormat>(format: &F, text: &str) -> Subtitle {
        let mut sub = Subtitle::empty();
        format.load_subtitle(&mut sub, &lines(text), "").unwrap();
        sub
    }

    #[test]
    fn unknown70_detect_parse_roundtrip_and_malformed() {
        let fmt = UnknownSubtitle70;
        let sample = "[24][48]Hello world\n[72][96]Line two";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        // 24 frames at default 23.976 => 1001ms
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds().round() as i64,
            1001
        );
        assert_eq!(
            sub.paragraphs[0].end_time.total_milliseconds().round() as i64,
            2002
        );

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs[0].text, "Hello world");
        assert_eq!(sub2.paragraphs[1].text, "Line two");

        // malformed: not matching brackets
        let mut bad = Subtitle::empty();
        let res = fmt.load_subtitle(&mut bad, &lines("hello"), "");
        assert!(res.is_err() || bad.paragraphs.is_empty());

        // edge: pipe line break
        let sub3 = load_with(&fmt, "[0][24]Hello|World");
        assert_eq!(sub3.paragraphs[0].text, "Hello\nWorld");
    }

    #[test]
    fn unknown71_detect_parse_write_roundtrip_and_edge() {
        let fmt = UnknownSubtitle71;
        let sample = "1 . \n 0 0 : 0 0 : 0 4 : 1 2 \n 0 0 : 0 0 : 0 6 : 0 5 \n H a l l o ! \n\n2. \n 0 0 : 0 0 : 0 6 : 1 6 \n 0 0 : 0 0 : 0 7 : 2 0 \n B y e";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("just text\nnothing here"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hallo!");
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds().round() as i64,
            4501
        );

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("1 ."));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs[1].text, "Bye");

        // malformed: missing end time -> should not panic
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("1.\n 0 0 : 0 0 : 0 1 : 0 0 \n"), "");
        // edge: spaced text preserved
        let sub3 = load_with(
            &fmt,
            "1 . \n 0 0 : 0 0 : 0 1 : 0 0 \n 0 0 : 0 0 : 0 2 : 0 0 \n A   B",
        );
        assert_eq!(sub3.paragraphs[0].text, "A B");
    }

    #[test]
    fn unknown72_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle72;
        let sample =
            "00:00:02.000\nJunior Semifinal, part 1\nLine2\n\n00:04:41.480\nG. Zhubanova\n";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("random\ntext"), ""));
        assert!(!fmt.is_mine(&lines("00:00:01,000 --> 00:00:02,000\nHi"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds().round() as i64,
            2000
        );
        assert!(sub.paragraphs[0].text.contains("Junior Semifinal"));
        assert!(
            sub.paragraphs[0].end_time.total_milliseconds()
                < sub.paragraphs[1].start_time.total_milliseconds()
        );

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("00:00:02.000"));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs.len(), 2);

        // malformed
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("nope"), "");
        assert!(bad.paragraphs.is_empty());
    }

    #[test]
    fn unknown73_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle73;
        let sample = "59:00:22:09:14 00:22:12:04 02:15\n\nLÕaria fresca arriva\n\ndai monti di Petr—polis\n\n60:00:22:13:13 00:22:15:18 02:05\n\nSecond\n";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("00:00:01,000 --> 00:00:02,000"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert!(sub.paragraphs[0].text.contains("LÕaria fresca arriva"));
        assert!(sub.paragraphs[0].text.contains("dai monti di Petr—polis"));

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("1:00:22:09:14"));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs.len(), 2);

        // malformed line ignored
        let mut bad = Subtitle::empty();
        let res = fmt.load_subtitle(&mut bad, &lines("garbage\n\ntext"), "");
        assert!(res.is_ok());
    }

    #[test]
    fn unknown74_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle74;
        let sample = "07:02:27\nGOOD MORNING\n07:02:43\nWELCOME\n07:02:54\nEND\n";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("hello world"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 3);
        assert_eq!(sub.paragraphs[0].text, "GOOD MORNING");
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds().round() as i64,
            ((7 * 3600 + 2 * 60 + 27) * 1000) as i64
        );
        assert!(
            sub.paragraphs[0].end_time.total_milliseconds()
                < sub.paragraphs[1].start_time.total_milliseconds()
        );

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs.len(), 3);

        // edge: milliseconds rounding on write
        let mut one = Subtitle::empty();
        one.paragraphs.push(Paragraph::new(
            0,
            "Hi".to_string(),
            TimeCode::new(1500.0),
            TimeCode::new(2500.0),
        ));
        let out2 = fmt.to_text(&one, "".to_string()).unwrap();
        assert!(out2.starts_with("00:00:02"));
    }

    #[test]
    fn unknown75_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle75;
        let sample = "BOSTA - English\nREEL 1\n0001:   124+12    127+12\nGet going, you idiot!\n0002:   139+13    143+07\nThey scorn it, but they don't\nknow its true value.\n";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("nope"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert!(sub.paragraphs[1].text.contains("true value."));
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds().round() as i64,
            124501
        );

        let out = fmt.to_text(&sub, "BOSTA - English".to_string()).unwrap();
        assert!(out.contains("0001:"));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs.len(), 2);

        // malformed
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("0001: bad"), "");
        assert!(bad.paragraphs.is_empty());
    }

    #[test]
    fn unknown76_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle76;
        let sample = "<?xml version=\"1.0\" encoding=\"utf-8\" ?><timedtext><text d=\"1000\" t=\"2000\">Hello</text><text d=\"500\" t=\"4000\">World &amp; co</text></timedtext>";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("<root><x/></root>"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(
            sub.paragraphs[0].start_time.total_milliseconds().round() as i64,
            2000
        );
        assert_eq!(
            sub.paragraphs[0].end_time.total_milliseconds().round() as i64,
            3000
        );
        assert_eq!(sub.paragraphs[1].text, "World & co");

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs[1].text, "World & co");

        // malformed/empty
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("<timedtext></timedtext>"), "");
        assert!(bad.paragraphs.is_empty());
    }

    #[test]
    fn unknown77_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle77;
        let sample = "00:50:34:22 -> 00:50:39:13\nIch muss dafür sorgen,\ndass die Epsteins weiterleben\n\n00:50:39:13 -> 00:50:41:09\nSecond\n";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("1\n00:00:01,000 --> 00:00:02,000\nHi"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert!(sub.paragraphs[0].text.contains("Ich muss"));

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("->"));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs.len(), 2);

        // malformed
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("bad -> bad"), "");
        assert!(bad.paragraphs.is_empty());
    }

    #[test]
    fn unknown78_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle78;
        let sample = r#"<?xml version="1.0" encoding="utf-8"?>
<Document version="1.0">
  <TextSection>
    <SectionInfo>
      <StartTimeCode>00:00:00:00</StartTimeCode>
      <EndTimeCode>00:00:01:00</EndTimeCode>
    </SectionInfo>
    <TextScreen>
      <TimeCodeIn>00:00:01:00</TimeCodeIn>
      <TimeCodeOut>00:00:02:00</TimeCodeOut>
      <TextBlock><String>Hello</String></TextBlock>
      <TextBlock><String></String></TextBlock>
    </TextScreen>
  </TextSection>
</Document>"#;
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("<timedtext></timedtext>"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 1);
        assert_eq!(sub.paragraphs[0].text, "Hello");

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("<TextScreen>"));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs[0].text, "Hello");

        // malformed
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("<TextSection></TextSection>"), "");
        assert!(bad.paragraphs.is_empty());
    }

    #[test]
    fn unknown79_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle79;
        let sample = "SUB [0 N 00:00:01:00>00:00:02:00]\nHello world\n\nSUB [9 I 00:00:03:00>00:00:04:00]\nTop italic\n";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("00:00:01:00 Hello"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "Hello world");
        assert!(sub.paragraphs[1].text.contains("{\\an8}"));
        assert!(sub.paragraphs[1].text.contains("<i>"));

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("SUB ["));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs.len(), 2);

        // malformed
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("SUB [x]"), "");
        assert!(bad.paragraphs.is_empty());
    }

    #[test]
    fn unknown80_detect_parse_write_and_edge() {
        let fmt = UnknownSubtitle80;
        let sample = "[00:02:08.21]abc 123[00:02:13.01]\n[00:02:14.00]line2//line3[00:02:15.00]\n";
        assert!(fmt.is_mine(&lines(sample), ""));
        assert!(!fmt.is_mine(&lines("[00:00:01]"), ""));

        let sub = load_with(&fmt, sample);
        assert_eq!(sub.paragraphs.len(), 2);
        assert_eq!(sub.paragraphs[0].text, "abc 123");
        assert!(sub.paragraphs[1].text.contains("line2"));
        assert!(sub.paragraphs[1].text.contains("line3"));

        let out = fmt.to_text(&sub, "".to_string()).unwrap();
        assert!(out.contains("[00:02:08.21]"));
        let sub2 = load_with(&fmt, &out);
        assert_eq!(sub2.paragraphs[0].text, "abc 123");
        assert!(sub2.paragraphs[1].text.contains("line2\nline3"));

        // malformed
        let mut bad = Subtitle::empty();
        let _ = fmt.load_subtitle(&mut bad, &lines("nope"), "");
        assert!(bad.paragraphs.is_empty());
    }
}
