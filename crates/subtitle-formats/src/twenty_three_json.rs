//! TwentyThree json (`.json`) reader/writer.
//!
//! C# reference: `TwentyThreeJson`. A JSON document with a `subtitles` array
//! of objects containing a `text` string array and `timestamp_begin` /
//! `timestamp_end` values in seconds.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// TwentyThree json format.
#[derive(Debug)]
pub struct TwentyThreeJson;

fn encode_json_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn decode_json_text(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('b') => out.push('\u{0008}'),
                Some('f') => out.push('\u{000C}'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if hex.len() == 4
                        && let Ok(v) = u16::from_str_radix(&hex, 16)
                        && let Some(ch) = char::from_u32(v as u32)
                    {
                        out.push(ch);
                        continue;
                    }
                    out.push_str("\\u");
                    out.push_str(&hex);
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn skip_ws(s: &str, mut i: usize) -> usize {
    let bytes = s.as_bytes();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn parse_json_string(s: &str, i: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if i >= bytes.len() || bytes[i] != b'"' {
        return None;
    }
    let mut j = i + 1;
    let mut out = String::new();
    while j < bytes.len() {
        let ch = s[j..].chars().next()?;
        if ch == '"' {
            return Some((out, j + 1));
        }
        if ch == '\\' {
            // decode escape by reusing decoder on slice starting at backslash
            let mut tmp = String::new();
            tmp.push('\\');
            // consume escape sequence manually
            let rest = &s[j + 1..];
            let mut it = rest.chars();
            match it.next() {
                Some('"') => {
                    out.push('"');
                    j += 2;
                }
                Some('\\') => {
                    out.push('\\');
                    j += 2;
                }
                Some('/') => {
                    out.push('/');
                    j += 2;
                }
                Some('n') => {
                    out.push('\n');
                    j += 2;
                }
                Some('r') => {
                    out.push('\r');
                    j += 2;
                }
                Some('t') => {
                    out.push('\t');
                    j += 2;
                }
                Some('b') => {
                    out.push('\u{0008}');
                    j += 2;
                }
                Some('f') => {
                    out.push('\u{000C}');
                    j += 2;
                }
                Some('u') => {
                    let hex: String = rest.chars().skip(1).take(4).collect();
                    if hex.len() == 4
                        && let Ok(v) = u16::from_str_radix(&hex, 16)
                        && let Some(ch2) = char::from_u32(v as u32)
                    {
                        out.push(ch2);
                        j += 2 + 4;
                        continue;
                    }
                    out.push_str("\\u");
                    out.push_str(&hex);
                    j += 2 + hex.len();
                }
                Some(other) => {
                    out.push(other);
                    j += 1 + other.len_utf8();
                }
                None => {
                    out.push('\\');
                    j += 1;
                }
            }
            let _ = tmp;
        } else {
            out.push(ch);
            j += ch.len_utf8();
        }
    }
    None
}

fn parse_number(s: &str, i: usize) -> Option<(f64, usize)> {
    let bytes = s.as_bytes();
    let mut j = i;
    if j < bytes.len() && (bytes[j] == b'-' || bytes[j] == b'+') {
        j += 1;
    }
    let start_digits = j;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j < bytes.len() && bytes[j] == b'.' {
        j += 1;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
    }
    if j < bytes.len() && (bytes[j] == b'e' || bytes[j] == b'E') {
        j += 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
    }
    if j == start_digits || (j == start_digits + 1 && (bytes[i] == b'-' || bytes[i] == b'+')) {
        return None;
    }
    let num: f64 = s[i..j].parse().ok()?;
    Some((num, j))
}

fn find_key_value_pos(s: &str, obj_start: usize, obj_end: usize, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let mut i = obj_start;
    while i < obj_end {
        if s[i..].starts_with(&needle) {
            // ensure it's a key (followed by :)
            let mut j = i + needle.len();
            j = skip_ws(s, j);
            if j < obj_end && s.as_bytes()[j] == b':' {
                return Some(j + 1);
            }
        }
        i += 1;
    }
    None
}

fn extract_string_array(s: &str, arr_start: usize) -> Option<(Vec<String>, usize)> {
    let bytes = s.as_bytes();
    if arr_start >= bytes.len() || bytes[arr_start] != b'[' {
        return None;
    }
    let mut i = arr_start + 1;
    let mut out = Vec::new();
    loop {
        i = skip_ws(s, i);
        if i >= bytes.len() {
            return None;
        }
        if bytes[i] == b']' {
            return Some((out, i + 1));
        }
        if bytes[i] == b',' {
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            let (val, next) = parse_json_string(s, i)?;
            out.push(val);
            i = next;
            continue;
        }
        // skip unknown token
        i += 1;
    }
}

fn extract_object_ranges(s: &str, arr_start: usize) -> Vec<(usize, usize)> {
    let bytes = s.as_bytes();
    let mut ranges = Vec::new();
    if arr_start >= bytes.len() || bytes[arr_start] != b'[' {
        return ranges;
    }
    let mut i = arr_start + 1;
    while i < bytes.len() {
        i = skip_ws(s, i);
        if i >= bytes.len() {
            break;
        }
        match bytes[i] {
            b']' => break,
            b'{' => {
                let start = i;
                let mut depth = 0i32;
                let mut in_str = false;
                let mut esc = false;
                while i < bytes.len() {
                    let b = bytes[i];
                    if in_str {
                        if esc {
                            esc = false;
                        } else if b == b'\\' {
                            esc = true;
                        } else if b == b'"' {
                            in_str = false;
                        }
                        i += 1;
                        continue;
                    } else {
                        match b {
                            b'"' => in_str = true,
                            b'{' => depth += 1,
                            b'}' => {
                                depth -= 1;
                                if depth == 0 {
                                    ranges.push((start, i + 1));
                                    i += 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    ranges
}

pub(crate) fn load_twenty_three_json(
    subtitle: &mut Subtitle,
    lines: &[String],
) -> Result<(), FormatError> {
    subtitle.paragraphs.clear();
    let all = lines.join("\n");
    let key = "\"subtitles\"";
    let Some(pos) = all.find(key) else {
        return Err(FormatError::LoadFailed("missing subtitles".to_string()));
    };
    // find array after key
    let mut i = pos + key.len();
    i = skip_ws(&all, i);
    if i >= all.len() || all.as_bytes()[i] != b':' {
        return Err(FormatError::LoadFailed(
            "missing subtitles array".to_string(),
        ));
    }
    i += 1;
    i = skip_ws(&all, i);
    if i >= all.len() || all.as_bytes()[i] != b'[' {
        return Err(FormatError::LoadFailed(
            "missing subtitles array".to_string(),
        ));
    }
    let arr_start = i;

    for (obj_start, obj_end) in extract_object_ranges(&all, arr_start) {
        // text array
        let text_lines = find_key_value_pos(&all, obj_start, obj_end, "text")
            .and_then(|p| {
                let p = skip_ws(&all, p);
                extract_string_array(&all, p)
            })
            .map(|(v, _)| v)
            .unwrap_or_default();
        let begin = find_key_value_pos(&all, obj_start, obj_end, "timestamp_begin").and_then(|p| {
            let p = skip_ws(&all, p);
            parse_number(&all, p).map(|(n, _)| n)
        });
        let end = find_key_value_pos(&all, obj_start, obj_end, "timestamp_end").and_then(|p| {
            let p = skip_ws(&all, p);
            parse_number(&all, p).map(|(n, _)| n)
        });
        if !text_lines.is_empty()
            && let (Some(begin_s), Some(end_s)) = (begin, end)
        {
            let mut text = String::new();
            for (idx, line) in text_lines.iter().enumerate() {
                if idx > 0 {
                    text.push('\n');
                }
                text.push_str(&decode_json_text(line));
            }
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text.trim().to_string(),
                TimeCode::new(begin_s * 1000.0),
                TimeCode::new(end_s * 1000.0),
            ));
        }
    }

    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
    if subtitle.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(
            "no TwentyThree json cues found".to_string(),
        ));
    }
    Ok(())
}

pub(crate) fn to_twenty_three_json(subtitle: &Subtitle) -> String {
    let mut sb = String::new();
    sb.push('{');
    sb.push_str(NEWLINE);
    sb.push_str("\t\"subtitles\": [");
    sb.push_str(NEWLINE);
    for (i, p) in subtitle.paragraphs.iter().enumerate() {
        if i > 0 {
            sb.push_str("\t,");
            sb.push_str(NEWLINE);
        }
        sb.push_str("\t{");
        sb.push_str(NEWLINE);
        sb.push_str("\t\t\"text\": [");
        sb.push_str(NEWLINE);
        let normalized = p.text.replace("\r\n", "\n");
        let lines: Vec<&str> = normalized.split('\n').collect();
        for (j, line) in lines.iter().enumerate() {
            sb.push_str("\t\t");
            sb.push('"');
            sb.push_str(&encode_json_text(line));
            sb.push('"');
            if j + 1 < lines.len() {
                sb.push(',');
            }
            sb.push_str(NEWLINE);
        }
        sb.push_str("\t\t],");
        sb.push_str(NEWLINE);
        sb.push_str(&format!(
            "\t\t\"timestamp_begin\": {}, ",
            format_seconds(p.start_time.total_milliseconds())
        ));
        sb.push_str(NEWLINE);
        sb.push_str(&format!(
            "\t\t\"timestamp_end\": {}",
            format_seconds(p.end_time.total_milliseconds())
        ));
        sb.push_str(NEWLINE);
        sb.push_str("\t}");
        sb.push_str(NEWLINE);
    }
    sb.push_str("\t]");
    sb.push_str(NEWLINE);
    sb.push('}');
    sb.trim().to_string()
}

fn format_seconds(ms: f64) -> String {
    let s = ms / 1000.0;
    // keep simple; JSON number
    let mut out = format!("{s}");
    if out.ends_with(".0") {
        out.truncate(out.len() - 2);
    }
    if out.is_empty() { "0".to_string() } else { out }
}

impl SubtitleFormat for TwentyThreeJson {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "TwentyThree json"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join("\n");
        all.contains("\"timestamp_begin\"") && all.contains("\"subtitles\"")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_twenty_three_json(subtitle, lines)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(to_twenty_three_json(subtitle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn twenty_three_json_round_trips() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello\nWorld".to_string(),
            TimeCode::new(1000.0),
            TimeCode::new(2500.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Bye".to_string(),
            TimeCode::new(3000.0),
            TimeCode::new(4000.0),
        ));
        let written = TwentyThreeJson.to_text(&subtitle, String::new()).unwrap();
        let mut reread = Subtitle::empty();
        TwentyThreeJson
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert_eq!(reread.paragraphs[0].text, "Hello\nWorld");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(reread.paragraphs[1].end_time.total_milliseconds(), 4000.0);
        assert!(TwentyThreeJson.is_mine(&lines(&written), "a.json"));
    }
}
