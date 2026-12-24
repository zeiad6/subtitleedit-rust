//! TwentyThree json embed (`.json`) reader/writer.
//!
//! C# reference: `TwentyThreeJsonEmbed`. Wraps the TwentyThree json payload as
//! a JSON string in `{ "data": "..." }`.

use core::Subtitle;

use crate::text::NEWLINE;
use crate::twenty_three_json::{load_twenty_three_json, to_twenty_three_json};
use crate::{FormatError, SubtitleFormat};

/// TwentyThree json embed format.
#[derive(Debug)]
pub struct TwentyThreeJsonEmbed;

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
    let mut chars = text.chars().peekable();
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

fn extract_json_string_value(src: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut pos = 0usize;
    while let Some(i) = src[pos..].find(&needle) {
        let i = pos + i;
        let mut j = i + needle.len();
        while j < src.len() && src.as_bytes()[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= src.len() || src.as_bytes()[j] != b':' {
            pos = i + 1;
            continue;
        }
        j += 1;
        while j < src.len() && src.as_bytes()[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= src.len() || src.as_bytes()[j] != b'"' {
            pos = i + 1;
            continue;
        }
        // parse string
        j += 1;
        let mut out = String::new();
        let bytes = src.as_bytes();
        while j < bytes.len() {
            let ch = src[j..].chars().next()?;
            if ch == '"' {
                return Some(out);
            }
            if ch == '\\' {
                // capture raw escape and decode
                let mut esc = String::new();
                esc.push('\\');
                let rest = &src[j + 1..];
                let mut it = rest.chars();
                match it.next() {
                    Some('"') => {
                        out.push('"');
                        j += 2;
                        continue;
                    }
                    Some('\\') => {
                        out.push('\\');
                        j += 2;
                        continue;
                    }
                    Some('/') => {
                        out.push('/');
                        j += 2;
                        continue;
                    }
                    Some('n') => {
                        out.push('\n');
                        j += 2;
                        continue;
                    }
                    Some('r') => {
                        out.push('\r');
                        j += 2;
                        continue;
                    }
                    Some('t') => {
                        out.push('\t');
                        j += 2;
                        continue;
                    }
                    Some('b') => {
                        out.push('\u{0008}');
                        j += 2;
                        continue;
                    }
                    Some('f') => {
                        out.push('\u{000C}');
                        j += 2;
                        continue;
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
                        continue;
                    }
                    Some(other) => {
                        out.push(other);
                        j += 1 + other.len_utf8();
                        continue;
                    }
                    None => {
                        out.push('\\');
                        j += 1;
                        continue;
                    }
                }
            } else {
                out.push(ch);
                j += ch.len_utf8();
            }
        }
        pos = i + 1;
    }
    None
}

impl SubtitleFormat for TwentyThreeJsonEmbed {
    fn extension(&self) -> &str {
        "json"
    }

    fn name(&self) -> &str {
        "TwentyThree json embed"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join("\n");
        all.contains("\"data\"") && all.contains("timestamp_begin")
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let all = lines.join("\n");
        let data = extract_json_string_value(&all, "data")
            .ok_or_else(|| FormatError::LoadFailed("missing data".to_string()))?;
        let inner = decode_json_text(&data);
        let inner_lines: Vec<String> = inner.lines().map(str::to_string).collect();
        load_twenty_three_json(subtitle, &inner_lines)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let data = to_twenty_three_json(subtitle);
        let data = data.replace("\r\n", " ").replace(['\n', '\t'], " ");
        let encoded = encode_json_text(&data);
        let mut sb = String::new();
        sb.push('{');
        sb.push_str(NEWLINE);
        sb.push_str("  \"data\": \"");
        sb.push_str(&encoded);
        sb.push('"');
        sb.push_str(NEWLINE);
        sb.push('}');
        Ok(sb.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn twenty_three_json_embed_round_trips() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello".to_string(),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let written = TwentyThreeJsonEmbed
            .to_text(&subtitle, String::new())
            .unwrap();
        let mut reread = Subtitle::empty();
        TwentyThreeJsonEmbed
            .load_subtitle(&mut reread, &lines(&written), "a.json")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Hello");
        assert!(TwentyThreeJsonEmbed.is_mine(&lines(&written), "a.json"));
    }
}
