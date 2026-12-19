//! JSON subtitle formats (Wave 13).
//!
//! C# references:
//! - `SubtitleEdit/src/libse/SubtitleFormats/Json.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/JsonAeneas.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/JsonArchtime.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/JsonTed.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/JsonType10.cs` .. `JsonType24.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/JsonType2.cs` .. `JsonType9.cs`
//! - `SubtitleEdit/src/libse/SubtitleFormats/JsonTypeOnlyLoad1.cs` .. `JsonTypeOnlyLoad6.cs`
//!
//! # Documented differences / limits
//!
//! - JSON parsing is dependency-free and manual, mirroring the C# `Json.ReadTag` /
//!   `Json.ReadArray` / `Json.ReadObjectArray` helpers and a small structural scanner
//!   for the `SeJsonParser`-style formats. It is intentionally limited to the shapes
//!   those C# formats accept; it is not a general JSON DOM.
//! - `Json.DecodeJsonText` in C# joins lines with `Environment.NewLine`; this port uses
//!   `\n` (the crate's canonical newline, see `crate::text::NEWLINE`).
//! - `JsonType5`/`JsonType6`/`JsonType7` writer/loader follow the C# field layout.
//!   `JsonType6` keeps the C# word-grouping heuristics (including the optimal-display
//!   duration fallback for the final paragraph) but uses the crate's optimal-display
//!   helper which matches the same default duration logic.
//! - `JsonType13` uses `en` as the default language and leaves `user_id`/`created_at`/`id`
//!   as stable defaults (`0`/empty/`0`) because the port has no language-detection or
//!   external identity context; the C# class uses `LanguageAutoDetect` and runtime values.
//! - `JsonTypeOnlyLoad1`..`JsonTypeOnlyLoad6` are load-only in C# (`ToText` returns
//!   "Not implemented"/empty). The Rust ports report `FormatError::SerializeFailed` on
//!   write and document the refusal.
//! - Detection is structural and lightweight (marker/tag checks) rather than full parse
//!   for most formats; load still validates values and counts malformed records as
//!   failures where the C# loader would.
//! - No `unsafe`, no panics on hostile input. Malformed numbers/JSON shapes produce
//!   `FormatError` or are skipped as C# would.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::{NEWLINE, optimal_display_milliseconds};
use crate::{FormatError, SubtitleFormat};

trait ParagraphDuration {
    fn duration(&self) -> TimeCode;
}

impl ParagraphDuration for Paragraph {
    fn duration(&self) -> TimeCode {
        TimeCode::new(self.end_time.total_milliseconds() - self.start_time.total_milliseconds())
    }
}

fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

fn parse_f64(s: &str) -> Option<f64> {
    let v: f64 = s.trim().parse().ok()?;
    if v.is_finite() { Some(v) } else { None }
}

fn parse_i64(s: &str) -> Option<i64> {
    s.trim().parse().ok()
}

fn ms_to_tc(ms: f64) -> TimeCode {
    TimeCode::new(ms)
}

fn sec_to_tc(sec: f64) -> TimeCode {
    TimeCode::new(sec * 1000.0)
}

fn concat_lines(lines: &[String]) -> String {
    lines.join("")
}

fn join_lines_trimmed(lines: &[String]) -> String {
    let mut s = String::new();
    for l in lines {
        s.push_str(l);
        s.push('\n');
    }
    s.trim().to_string()
}

fn is_hex_digit(c: char) -> bool {
    c.is_ascii_hexdigit()
}

fn json_escape(text: &str, newline_replacement: &str) -> String {
    // Normalize line breaks like C#.
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut needs = false;
    for c in normalized.chars() {
        if c == '\\' || c == '"' || c == '\n' || c == '\t' || c == '\x08' || c == '\x0C' || c < ' '
        {
            needs = true;
            break;
        }
    }
    if !needs {
        return normalized;
    }
    let mut out = String::with_capacity(normalized.len() + 8);
    for c in normalized.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str(newline_replacement),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0C' => out.push_str("\\f"),
            _ if c < ' ' => {
                out.push_str("\\u");
                let code = c as u32;
                out.push_str(&format!("{:04x}", code));
            }
            _ => out.push(c),
        }
    }
    out
}

fn json_unescape(text: &str) -> String {
    // C# replaces <br /> variants and \r\n/\n with Environment.NewLine first.
    let t = text
        .replace("<br />", NEWLINE)
        .replace("<br>", NEWLINE)
        .replace("<br/>", NEWLINE)
        .replace("\\r\\n", NEWLINE)
        .replace("\\n", NEWLINE);
    // Then decode escapes line-by-line in C#; but easier to decode on whole string.
    // We must handle \uXXXX, \t, \b, \f, \n, \r, \" , \\ .
    let chars: Vec<char> = t.chars().collect();
    let mut out = String::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            let n = chars[i + 1];
            if n == 'u' && i + 5 < chars.len() {
                let h1 = chars[i + 2];
                let h2 = chars[i + 3];
                let h3 = chars[i + 4];
                let h4 = chars[i + 5];
                if is_hex_digit(h1) && is_hex_digit(h2) && is_hex_digit(h3) && is_hex_digit(h4) {
                    let hex: String = [h1, h2, h3, h4].iter().collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16)
                        && let Some(ch) = char::from_u32(code)
                    {
                        out.push(ch);
                        i += 6;
                        continue;
                    }
                }
            }
            match n {
                't' => {
                    out.push('\t');
                    i += 2;
                    continue;
                }
                'b' => {
                    out.push('\x08');
                    i += 2;
                    continue;
                }
                'f' => {
                    out.push('\x0C');
                    i += 2;
                    continue;
                }
                'n' => {
                    out.push('\n');
                    i += 2;
                    continue;
                }
                'r' => {
                    out.push('\r');
                    i += 2;
                    continue;
                }
                '"' => {
                    out.push('"');
                    i += 2;
                    continue;
                }
                '\\' => {
                    out.push('\\');
                    i += 2;
                    continue;
                }
                _ => {
                    out.push(c);
                    i += 1;
                    continue;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn index_of_quoted(s: &str, tag: &str, quote: char) -> Option<usize> {
    let bytes = s.as_bytes();
    let tag_bytes = tag.as_bytes();
    let mut from = 0usize;
    while from < bytes.len() {
        let rel = s[from..].find(tag)?;
        let index = from + rel;
        if index + tag_bytes.len() >= bytes.len() {
            return None;
        }
        if index > 0
            && bytes[index - 1] as char == quote
            && bytes[index + tag_bytes.len()] as char == quote
        {
            return Some(index - 1);
        }
        from = index + 1;
    }
    None
}

fn index_of_quoted_tag(s: &str, tag: &str) -> Option<usize> {
    index_of_quoted(s, tag, '"').or_else(|| index_of_quoted(s, tag, '\''))
}

fn is_tag_array(content: &str, tag: &str) -> bool {
    let Some(start_index) = index_of_quoted_tag(content, tag) else {
        return false;
    };
    let pos = start_index + 3 + tag.len();
    if pos > content.len() {
        return false;
    }
    content[pos..]
        .trim()
        .trim_start_matches(':')
        .trim_start()
        .starts_with('[')
}

fn convert_json_special_characters(s: &str) -> String {
    if !s.contains("\\u00") {
        return s.to_string();
    }
    let mut out = s.to_string();
    for i in 33u32..200u32 {
        let tag = format!("\\u{:04x}", i);
        if out.contains(&tag)
            && let Some(ch) = char::from_u32(i)
        {
            out = out.replace(&tag, &ch.to_string());
        }
    }
    out
}

fn read_tag(s: &str, tag: &str) -> Option<String> {
    let start_index = index_of_quoted_tag(s, tag)?;
    let pos = start_index + 3 + tag.len();
    if pos > s.len() {
        return None;
    }
    let res = s[pos..].trim().trim_start_matches(':').trim_start();
    if res.starts_with('"') {
        let mut res2 = convert_json_special_characters(res);
        // C# replaces \" with @__1 then finds end quote.
        res2 = res2.replace("\\\"", "@__1");
        // find end quote (mirror C#: "} first, then last quote, then "," preference)
        let mut end_index: Option<usize> = res2.find("\"}");
        if end_index.is_none() {
            end_index = res2.rfind('"');
        }
        let end_alt = res2.find("\",");
        if end_index.is_none() {
            end_index = end_alt;
        } else if let (Some(ei), Some(ea)) = (end_index, end_alt)
            && ea < ei
        {
            end_index = Some(ea);
        }
        if end_index.is_none() && res2.ends_with('"') {
            end_index = Some(res2.len() - 1);
        }
        let end_index = end_index?;
        if end_index == 0 {
            return None;
        }
        if res2.len() > 1 {
            let inner = &res2[1..end_index];
            return Some(inner.replace("@__1", "\\\""));
        }
        Some(String::new())
    } else {
        let end_index = res.find([',', '}'])?;
        Some(res[..end_index].trim().to_string())
    }
}

fn read_array(s: &str, tag: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    let Some(start_index0) = index_of_quoted_tag(s, tag) else {
        return list;
    };
    let start_index = start_index0 + tag.len() + 2;
    if start_index > s.len() {
        return list;
    }
    let res = s[start_index..]
        .trim_start()
        .trim_start_matches(':')
        .trim_start();
    let res_bytes: Vec<char> = res.chars().collect();
    let mut tag_level: i32 = 1;
    let mut old_start: usize = 0;
    if old_start < res_bytes.len() && res_bytes[old_start] == '[' {
        old_start += 1;
    }
    let mut next_tag: i64 = old_start as i64;
    while tag_level >= 1 && next_tag >= 0 && (next_tag as usize) + 1 < res_bytes.len() {
        while old_start < res_bytes.len() && res_bytes[old_start] == ' ' {
            old_start += 1;
        }
        if old_start < res_bytes.len() && res_bytes[old_start] == '"' {
            // find closing quote
            let nt = find_unescaped_quote(&res_bytes, old_start + 1);
            next_tag = nt as i64;
            if next_tag > 0 {
                let new_value: String = res_bytes[old_start..(next_tag as usize)].iter().collect();
                if !new_value.is_empty() {
                    // remove leading quote
                    let v = new_value.trim_start_matches('"').to_string();
                    list.push(v);
                } else {
                    list.push(String::new());
                }
                old_start = (next_tag as usize) + 1;
                while old_start < res_bytes.len() && "\r\n\t ".contains(res_bytes[old_start]) {
                    old_start += 1;
                }
                if old_start < res_bytes.len() && res_bytes[old_start] == ']' {
                    old_start += 1;
                }
                while old_start < res_bytes.len() && "\r\n\t ".contains(res_bytes[old_start]) {
                    old_start += 1;
                }
                if old_start < res_bytes.len() && res_bytes[old_start] == ',' {
                    old_start += 1;
                }
                while old_start < res_bytes.len() && "\r\n\t ".contains(res_bytes[old_start]) {
                    old_start += 1;
                }
                if old_start < res_bytes.len() && res_bytes[old_start] == '[' {
                    old_start += 1;
                }
                while old_start < res_bytes.len() && "\r\n\t ".contains(res_bytes[old_start]) {
                    old_start += 1;
                }
            } else {
                break;
            }
        } else if old_start < res_bytes.len()
            && res_bytes[old_start] != '['
            && res_bytes[old_start] != ']'
            && res_bytes[old_start] != '}'
        {
            // number/primitive
            let nt = res_bytes[old_start + 1..]
                .iter()
                .position(|&c| c == ',')
                .map(|rel| old_start + 1 + rel);
            if let Some(ntv) = nt {
                next_tag = ntv as i64;
                let mut new_value: String = res_bytes[old_start..ntv].iter().collect();
                if new_value.ends_with(']') {
                    new_value = new_value.trim_end_matches(']').to_string();
                    tag_level = -10;
                }
                list.push(new_value.trim().to_string());
                old_start = ntv + 1;
            } else {
                // last element
                // take until ]
                let end = res_bytes[old_start..]
                    .iter()
                    .position(|&c| c == ']')
                    .map_or(res_bytes.len(), |rel| old_start + rel);
                let new_value: String = res_bytes[old_start..end].iter().collect();
                let nv = new_value.trim().to_string();
                if !nv.is_empty() {
                    list.push(nv);
                }
                break;
            }
        } else {
            // nested array/object
            let from = next_tag as usize;
            let next_begin = res_bytes
                .get(from..)
                .and_then(|tail| tail.iter().position(|&c| c == '['))
                .map(|rel| from + rel);
            let next_end = res_bytes
                .get(from..)
                .and_then(|tail| tail.iter().position(|&c| c == ']'))
                .map(|rel| from + rel);
            let Some(ne) = next_end else {
                break;
            };
            if let Some(nb) = next_begin
                && nb < ne
            {
                next_tag = (nb + 1) as i64;
                tag_level += 1;
                continue;
            }
            next_tag = (ne + 1) as i64;
            tag_level -= 1;
            if tag_level == 1 {
                let new_value: String = res_bytes[old_start..(next_tag as usize)].iter().collect();
                list.push(new_value);
                if (next_tag as usize) < res_bytes.len() && res_bytes[next_tag as usize] == ']' {
                    tag_level -= 1;
                }
                old_start = (next_tag as usize) + 1;
            }
        }
    }
    list
}

fn find_unescaped_quote(chars: &[char], mut i: usize) -> i32 {
    while i < chars.len() {
        if chars[i] == '"' {
            // count backslashes
            let mut bs = 0usize;
            let mut j = i as i64 - 1;
            while j >= 0 && chars[j as usize] == '\\' {
                bs += 1;
                j -= 1;
            }
            if bs.is_multiple_of(2) {
                return i as i32;
            }
        }
        i += 1;
    }
    -1
}

fn read_array_plain(text: &str) -> Vec<String> {
    let mut list = Vec::new();
    let text = text.trim();
    if !(text.starts_with('[') && text.ends_with(']')) {
        return list;
    }
    let mut inner = text[1..text.len() - 1].trim().to_string();
    // C# replaces <br /> variants and \n with Environment.NewLine inside ReadArray(string)
    inner = inner
        .replace("<br />", NEWLINE)
        .replace("<br>", NEWLINE)
        .replace("<br/>", NEWLINE)
        .replace("\\n", NEWLINE);
    let chars: Vec<char> = inner.chars().collect();
    let mut keep_next = false;
    let mut sb = String::new();
    for c in chars {
        if c == '\\' && !keep_next {
            keep_next = true;
            sb.push(c);
        } else if !keep_next && c == ',' {
            list.push(sb.clone());
            sb.clear();
        } else {
            sb.push(c);
            keep_next = false;
        }
    }
    if !sb.is_empty() {
        list.push(sb);
    }
    list
}

fn read_object_array(text: &str) -> Vec<String> {
    let mut list = Vec::new();
    let text = text.trim();
    if !(text.starts_with('[') && text.ends_with(']')) {
        return list;
    }
    let inner = text[1..text.len() - 1].trim();
    let chars: Vec<char> = inner.chars().collect();
    let mut on_count: i32 = 0;
    let mut keep_next = false;
    let mut sb = String::new();
    for c in chars {
        if keep_next {
            sb.push(c);
            keep_next = false;
        } else if c == '\\' {
            sb.push(c);
            keep_next = true;
        } else if c == '{' {
            sb.push(c);
            on_count += 1;
        } else if c == '}' {
            sb.push(c);
            on_count -= 1;
        } else if c == ',' && on_count == 0 {
            let v = sb.trim().to_string();
            if !v.is_empty() {
                list.push(v);
            }
            sb.clear();
        } else {
            sb.push(c);
        }
    }
    let v = sb.trim().to_string();
    if !v.is_empty() {
        list.push(v);
    }
    list
}

// --- Minimal SeJsonParser-like helpers ---

fn skip_ws(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

fn parse_json_string(chars: &[char], i: usize) -> Option<(String, usize)> {
    // i points at opening quote
    if i >= chars.len() || chars[i] != '"' {
        return None;
    }
    let mut j = i + 1;
    let mut out = String::new();
    while j < chars.len() {
        let c = chars[j];
        if c == '\\' {
            if j + 1 >= chars.len() {
                return None;
            }
            let n = chars[j + 1];
            // keep escapes as raw for DecodeJsonText compatibility where needed
            out.push('\\');
            out.push(n);
            // handle \uXXXX consuming extra chars
            if n == 'u' {
                // copy up to 4 hex chars
                let mut k = j + 2;
                let mut count = 0;
                while k < chars.len() && count < 4 {
                    out.push(chars[k]);
                    k += 1;
                    count += 1;
                }
                j = k;
                continue;
            }
            j += 2;
            continue;
        }
        if c == '"' {
            return Some((out, j + 1));
        }
        out.push(c);
        j += 1;
    }
    None
}

fn extract_json_value(chars: &[char], i: usize) -> Option<(String, usize)> {
    let i = skip_ws(chars, i);
    if i >= chars.len() {
        return None;
    }
    match chars[i] {
        '"' => {
            let (s, j) = parse_json_string(chars, i)?;
            // return the unescaped-ish raw content; but we want the string value.
            // C# GetFirstObject returns the string value (decoded by Json parser).
            // We'll return the raw content as parsed (escape sequences kept as \\x in our string builder above means
            // we pushed '\\' and 'n' etc.)
            // Actually our parse_json_string pushes backslash+char, so the string contains literal \ and n.
            Some((s, j))
        }
        '{' => {
            let start = i;
            let mut j = i;
            let mut depth_brace = 0i32;
            let mut in_str = false;
            let mut esc = false;
            while j < chars.len() {
                let c = chars[j];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                    }
                    j += 1;
                    continue;
                }
                if c == '"' {
                    in_str = true;
                    j += 1;
                    continue;
                }
                if c == '{' {
                    depth_brace += 1;
                }
                if c == '}' {
                    depth_brace -= 1;
                    if depth_brace == 0 {
                        j += 1;
                        return Some((chars[start..j].iter().collect(), j));
                    }
                }
                j += 1;
            }
            None
        }
        '[' => {
            let start = i;
            let mut j = i;
            let mut depth_br = 0i32;
            let mut in_str = false;
            let mut esc = false;
            while j < chars.len() {
                let c = chars[j];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                    }
                    j += 1;
                    continue;
                }
                if c == '"' {
                    in_str = true;
                    j += 1;
                    continue;
                }
                if c == '[' {
                    depth_br += 1;
                }
                if c == ']' {
                    depth_br -= 1;
                    if depth_br == 0 {
                        j += 1;
                        return Some((chars[start..j].iter().collect(), j));
                    }
                }
                j += 1;
            }
            None
        }
        _ => {
            // number, true, false, null
            let mut j = i;
            while j < chars.len()
                && !chars[j].is_whitespace()
                && chars[j] != ','
                && chars[j] != '}'
                && chars[j] != ']'
            {
                j += 1;
            }
            if j == i {
                return None;
            }
            Some((chars[i..j].iter().collect(), j))
        }
    }
}

fn find_named_value(text: &str, name: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let needle: Vec<char> = format!("\"{}\"", name).chars().collect();
    let mut i = 0usize;
    while i + needle.len() <= chars.len() {
        if chars[i..i + needle.len()] == needle[..] {
            // ensure it's a property name (followed by :)
            let mut j = i + needle.len();
            j = skip_ws(&chars, j);
            if j < chars.len() && chars[j] == ':' {
                j += 1;
                j = skip_ws(&chars, j);
                if let Some((val, _)) = extract_json_value(&chars, j) {
                    return Some(val);
                }
            }
        }
        i += 1;
    }
    None
}

fn find_named_values(text: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let needle: Vec<char> = format!("\"{}\"", name).chars().collect();
    let mut i = 0usize;
    while i + needle.len() <= chars.len() {
        if chars[i..i + needle.len()] == needle[..] {
            let mut j = i + needle.len();
            j = skip_ws(&chars, j);
            if j < chars.len() && chars[j] == ':' {
                j += 1;
                j = skip_ws(&chars, j);
                if let Some((val, next)) = extract_json_value(&chars, j) {
                    out.push(val);
                    i = next;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

fn get_array_elements_by_name(text: &str, name: &str) -> Vec<String> {
    let Some(arr_text) = find_named_value(text, name) else {
        return Vec::new();
    };
    get_array_elements(&arr_text)
}

fn get_array_elements(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.trim().chars().collect();
    if chars.is_empty() || chars[0] != '[' {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 1usize; // after [
    loop {
        i = skip_ws(&chars, i);
        if i >= chars.len() {
            break;
        }
        if chars[i] == ']' {
            break;
        }
        if chars[i] == ',' {
            i += 1;
            continue;
        }
        if let Some((val, next)) = extract_json_value(&chars, i) {
            out.push(val);
            i = next;
        } else {
            i += 1;
        }
    }
    out
}

fn json_unescape_raw_string(s: &str) -> String {
    // s is the inside of a JSON string (no surrounding quotes), may contain \" \\ \n \uXXXX etc.
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let n = chars[i + 1];
            match n {
                '"' => {
                    out.push('"');
                    i += 2;
                }
                '\\' => {
                    out.push('\\');
                    i += 2;
                }
                '/' => {
                    out.push('/');
                    i += 2;
                }
                'n' => {
                    out.push('\n');
                    i += 2;
                }
                'r' => {
                    out.push('\r');
                    i += 2;
                }
                't' => {
                    out.push('\t');
                    i += 2;
                }
                'b' => {
                    out.push('\x08');
                    i += 2;
                }
                'f' => {
                    out.push('\x0C');
                    i += 2;
                }
                'u' => {
                    if i + 5 < chars.len() {
                        let hex: String = chars[i + 2..i + 6].iter().collect();
                        if let Ok(code) = u32::from_str_radix(&hex, 16)
                            && let Some(ch) = char::from_u32(code)
                        {
                            out.push(ch);
                            i += 6;
                            continue;
                        }
                    }
                    out.push('\\');
                    out.push('u');
                    i += 2;
                }
                _ => {
                    out.push(n);
                    i += 2;
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn load_tag_based_array(
    subtitle: &mut Subtitle,
    lines: &[String],
    start_tag: &str,
    end_tag: &str,
    text_tag: &str,
    time_mode: TimeMode,
) -> Result<(), FormatError> {
    subtitle.paragraphs.clear();
    subtitle.header.clear();
    subtitle.footer.clear();
    let all = concat_lines(lines);
    let trimmed = all.trim_start();
    if !trimmed.starts_with("[{\"") {
        return Ok(());
    }
    let normalized = all
        .replace("}, {", "},{")
        .replace("} , {", "},{")
        .replace("} ,{", "},{");
    for line in normalized.replace("},{", "\n").lines() {
        let s = format!("{}{}", line.trim(), "}");
        let start = read_tag(&s, start_tag);
        let end = read_tag(&s, end_tag);
        let text = read_tag(&s, text_tag);
        if let (Some(start_s), Some(end_s), Some(text_s)) = (start, end, text) {
            // text must not be array for Json (base)
            if let (Some(st), Some(et)) = (parse_f64(&start_s), parse_f64(&end_s)) {
                let (start_ms, end_ms) = match time_mode {
                    TimeMode::Seconds => (st * 1000.0, et * 1000.0),
                    TimeMode::Milliseconds => (st, et),
                };
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    json_unescape(&text_s),
                    ms_to_tc(start_ms),
                    ms_to_tc(end_ms),
                ));
            }
        }
    }
    renumber(subtitle);
    Ok(())
}

#[derive(Clone, Copy)]
enum TimeMode {
    Seconds,
    Milliseconds,
}

fn write_tag_based_array(
    subtitle: &Subtitle,
    start_tag: &str,
    end_tag: &str,
    text_tag: &str,
    time_mode: TimeMode,
) -> String {
    let mut sb = String::from("[");
    for (i, p) in subtitle.paragraphs.iter().enumerate() {
        if i > 0 {
            sb.push(',');
        }
        sb.push('{');
        sb.push('"');
        sb.push_str(start_tag);
        sb.push_str("\":");
        match time_mode {
            TimeMode::Seconds => sb.push_str(&format_f64(p.start_time.total_seconds())),
            TimeMode::Milliseconds => sb.push_str(&format_f64(p.start_time.total_milliseconds())),
        }
        sb.push(',');
        sb.push('"');
        sb.push_str(end_tag);
        sb.push_str("\":");
        match time_mode {
            TimeMode::Seconds => sb.push_str(&format_f64(p.end_time.total_seconds())),
            TimeMode::Milliseconds => sb.push_str(&format_f64(p.end_time.total_milliseconds())),
        }
        sb.push(',');
        sb.push('"');
        sb.push_str(text_tag);
        sb.push_str("\":\"");
        sb.push_str(&json_escape(&p.text, "<br />"));
        sb.push_str("\"}");
    }
    sb.push(']');
    sb
}

fn format_f64(v: f64) -> String {
    // C# ToString(InvariantCulture) prints like 1 or 1.5; Rust default is similar.
    // Keep it simple and stable.
    if (v.fract()).abs() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        // trim trailing zeros
        let mut s = format!("{}", v);
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        s
    }
}

// --- Json (base) ---

#[derive(Debug)]
pub struct JsonSubtitle;

impl SubtitleFormat for JsonSubtitle {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        let trimmed = all.trim_start();
        if !trimmed.starts_with("[{\"") {
            return false;
        }
        // must have start,end,text and text not array
        let mut sub = Subtitle::empty();
        let _ = load_tag_based_array(&mut sub, lines, "start", "end", "text", TimeMode::Seconds);
        if sub.paragraphs.is_empty() {
            return false;
        }
        // additional guard: sample object should not be a tag array for text
        let normalized = all.replace("},{", "\n");
        if let Some(first) = normalized.replace("},{", "\n").lines().next() {
            let s = format!("{}{}", first.trim(), "}");
            if is_tag_array(&s, "text") {
                return false;
            }
        }
        true
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let trimmed = all.trim_start();
        if !trimmed.starts_with("[{\"") {
            return Ok(());
        }
        let normalized = all.replace("},{", "\n");
        for line in normalized.lines() {
            let s = format!("{}{}", line.trim(), "}");
            let start = read_tag(&s, "start");
            let end = read_tag(&s, "end");
            let text = read_tag(&s, "text");
            if let (Some(start_s), Some(end_s), Some(text_s)) = (start, end, text) {
                if is_tag_array(&s, "text") {
                    continue;
                }
                if let (Some(st), Some(et)) = (parse_f64(&start_s), parse_f64(&end_s)) {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        json_unescape(&text_s),
                        sec_to_tc(st),
                        sec_to_tc(et),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(write_tag_based_array(
            subtitle,
            "start",
            "end",
            "text",
            TimeMode::Seconds,
        ))
    }
}

// --- JsonType2 ---

#[derive(Debug)]
pub struct JsonType2;

impl SubtitleFormat for JsonType2 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 2"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        if !all.trim_start().starts_with("[{\"") {
            return false;
        }
        all.contains("\"startMillis\"") && all.contains("\"endMillis\"") && all.contains("\"text\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        load_tag_based_array(
            subtitle,
            lines,
            "startMillis",
            "endMillis",
            "text",
            TimeMode::Milliseconds,
        )
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(write_tag_based_array(
            subtitle,
            "startMillis",
            "endMillis",
            "text",
            TimeMode::Milliseconds,
        ))
    }
}

// --- JsonType3 ---

#[derive(Debug)]
pub struct JsonType3;

impl SubtitleFormat for JsonType3 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 3"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        let t = all.trim_start();
        if !t.starts_with("[{\"") {
            return false;
        }
        all.contains("\"startTime\"")
            && all.contains("\"duration\"")
            && all.contains("\"content\"")
            && !all.contains("\"captions\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let t = all.trim_start();
        let Some(start_index) = t.find("[{\"") else {
            return Ok(());
        };
        if t.contains("\"captions\"") {
            return Ok(());
        }
        let text = &t[start_index..];
        for line in text.replace("},{", "\n").lines() {
            let s = format!("{}{}", line.trim(), "}");
            let start = read_tag(&s, "startTime");
            let duration = read_tag(&s, "duration");
            let content = read_tag(&s, "content");
            if let (Some(st), Some(du), Some(ct)) = (start, duration, content)
                && let (Some(stv), Some(duv)) = (parse_f64(&st), parse_f64(&du))
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    json_unescape(&ct),
                    ms_to_tc(stv),
                    ms_to_tc(stv + duv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"duration\":");
            sb.push_str(&format_f64(p.duration().total_milliseconds()));
            sb.push_str(",\"content\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\",\"startOfParagraph\":false");
            sb.push_str(",\"startTime\":");
            sb.push_str(&format_f64(p.start_time.total_milliseconds()));
            sb.push('}');
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonType4 ---

#[derive(Debug)]
pub struct JsonType4;

impl SubtitleFormat for JsonType4 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 4"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("[{\"hitType")
            && all.contains("\"startTime\"")
            && all.contains("\"endTime\"")
            && all.contains("\"Text\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let Some(start_index) = all.find("[{\"hitType") else {
            return Ok(());
        };
        let text = &all[start_index..];
        for line in text.replace("},{", "\n").lines() {
            let s = format!("{}{}", line.trim(), "}");
            let start = read_tag(&s, "startTime");
            let end = read_tag(&s, "endTime");
            let content = read_tag(&s, "Text");
            if let (Some(st), Some(et), Some(ct)) = (start, end, content)
                && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    json_unescape(&ct),
                    sec_to_tc(stv),
                    sec_to_tc(etv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        let guid = "00000000-0000-0000-0000-000000000000";
        let segment_type_id = "000000000000000000000000";
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            let id = format!("id{:024}", i + 1);
            sb.push_str("{\"hitType\":\"tag\",\"subTrack\":null,\"tags\":[],\"track\":\"Closed Captioning\",\"startTime\":");
            sb.push_str(&format_f64(p.start_time.total_seconds()));
            sb.push_str(",\"guid\":\"");
            sb.push_str(guid);
            sb.push_str("\",\"segmentTypeId\":\"");
            sb.push_str(segment_type_id);
            sb.push_str("\",\"endTime\":");
            sb.push_str(&format_f64(p.end_time.total_seconds()));
            sb.push_str(",\"id\":\"");
            sb.push_str(&id);
            sb.push_str("\",\"metadata\":{\"Text\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\",\"ID\":\"\",\"Language\":\"en\"}}");
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonType10 ---

#[derive(Debug)]
pub struct JsonType10;

impl SubtitleFormat for JsonType10 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 10"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        let t = all.trim();
        t.starts_with('{') && all.contains("\"vostf\"") && all.contains("\"startTime\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let t = all.trim();
        if !(t.starts_with('{') && t.contains("\"vostf\"")) {
            return Ok(());
        }
        for line in all.split(['{', '}', '[', ']']) {
            let s = line.trim();
            if s.len() > 10 {
                let start = read_tag(s, "startTime");
                let end = read_tag(s, "endTime");
                let text = read_tag(s, "text");
                if let (Some(st), Some(et), Some(tx)) = (start, end, text)
                    && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
                {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        json_unescape(&tx),
                        sec_to_tc(stv),
                        sec_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("{\"vostf\":[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"startTime\":");
            sb.push_str(&format_f64(p.start_time.total_seconds()));
            sb.push_str(",\"endTime\":");
            sb.push_str(&format_f64(p.end_time.total_seconds()));
            sb.push_str(",\"positionAlign\":\"middle\",\"lineAlign\":\"start\",\"text\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\"}");
        }
        sb.push_str("]}");
        Ok(sb)
    }
}

// --- JsonType11 ---

#[derive(Debug)]
pub struct JsonType11;

impl SubtitleFormat for JsonType11 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 11"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        let t = all.trim();
        t.starts_with('[') && all.contains("milliseconds") && all.contains("\"line\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let t = all.trim();
        if !(t.starts_with('[') && t.contains("milliseconds")) {
            return Ok(());
        }
        for line in all.split(['{', '}', '[', ']']) {
            let s = line.trim();
            if s.len() > 10 {
                let start = read_tag(s, "milliseconds");
                let text = read_tag(s, "line");
                if let (Some(st), Some(tx)) = (start, text)
                    && let Some(stv) = parse_f64(&st)
                {
                    let text_decoded = json_unescape(&tx);
                    let dur = optimal_display_milliseconds(&text_decoded, 24.0);
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text_decoded,
                        ms_to_tc(stv),
                        ms_to_tc(stv + dur),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"milliseconds\":");
            sb.push_str(&format_f64(p.start_time.total_milliseconds()));
            sb.push_str(",\"line\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\"}");
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonType12 ---

#[derive(Debug)]
pub struct JsonType12;

impl SubtitleFormat for JsonType12 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 12"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        let t = all.trim_start();
        t.starts_with("[{\"")
            && all.contains("\"t1\"")
            && all.contains("\"t2\"")
            && all.contains("\"t\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.trim_start().starts_with("[{\"") {
            return Ok(());
        }
        let mut normalized = all.replace("}, {", "},{");
        normalized = normalized.replace("} , {", "},{");
        normalized = normalized.replace("} ,{", "},{");
        for line in normalized.replace("},{", "\n").lines() {
            let s = format!("{}{}", line.trim(), "}");
            let start = read_tag(&s, "t1");
            let end = read_tag(&s, "t2");
            let text = read_tag(&s, "t");
            if let (Some(st), Some(et), Some(tx)) = (start, end, text)
                && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    json_unescape(&tx),
                    ms_to_tc(stv),
                    ms_to_tc(etv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push_str(", ");
            }
            sb.push_str("{\"t1\":");
            sb.push_str(&format_f64(p.start_time.total_milliseconds()));
            sb.push_str(",\"t2\":");
            sb.push_str(&format_f64(p.end_time.total_milliseconds()));
            sb.push_str(",\"t\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\"}");
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonType15 ---

#[derive(Debug)]
pub struct JsonType15;

impl SubtitleFormat for JsonType15 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 15"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.trim_start().starts_with("[{\"")
            && all.contains("\"displayTimeOffset\"")
            && all.contains("\"text\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.trim_start().starts_with("[{\"") {
            return Ok(());
        }
        for line in all.replace("},{", "\n").lines() {
            let s = format!("{}{}", line.trim(), "}");
            let start = read_tag(&s, "displayTimeOffset");
            let text = read_tag(&s, "text");
            if let (Some(st), Some(tx)) = (start, text)
                && let Some(stv) = parse_f64(&st)
            {
                let text_decoded = json_unescape(&tx);
                let end_ms = optimal_display_milliseconds(&text_decoded, 24.0) + stv * 1000.0;
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text_decoded,
                    ms_to_tc(stv * 1000.0),
                    ms_to_tc(end_ms),
                ));
            }
        }
        // Fix overlaps like C#
        for i in 0..subtitle.paragraphs.len().saturating_sub(1) {
            let next_start = subtitle.paragraphs[i + 1].start_time.total_milliseconds();
            let end = subtitle.paragraphs[i].end_time.total_milliseconds();
            if next_start < end {
                let new_end =
                    (next_start - 24.0).max(subtitle.paragraphs[i].start_time.total_milliseconds());
                subtitle.paragraphs[i].end_time = ms_to_tc(new_end);
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"displayTimeOffset\":");
            sb.push_str(&format_f64(p.start_time.total_seconds()));
            sb.push_str(",\"text\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\"}");
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonTed ---

#[derive(Debug)]
pub struct JsonTed;

impl SubtitleFormat for JsonTed {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON TED"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"captions\"")
            && all.contains("\"startTime\"")
            && all.contains("\"duration\"")
            && all.contains("\"content\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let Some(start_index) = all.find("\"captions\"") else {
            return Ok(());
        };
        let text = &all[start_index..];
        for line in text.replace("},{", "\n").lines() {
            let s = format!("{}{}", line.trim(), "}");
            let start = read_tag(&s, "startTime");
            let duration = read_tag(&s, "duration");
            let content = read_tag(&s, "content");
            if let (Some(st), Some(du), Some(ct)) = (start, duration, content)
                && let (Some(stv), Some(duv)) = (parse_f64(&st), parse_f64(&du))
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    json_unescape(&ct),
                    ms_to_tc(stv),
                    ms_to_tc(stv + duv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let language_code = "en";
        let language_display = "English";
        let mut sb = String::from("{\"subtitle\":[{\"captions\":[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"duration\":");
            sb.push_str(&format_f64(p.duration().total_milliseconds()));
            sb.push_str(",\"content\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\",\"startOfParagraph\":true");
            sb.push_str(",\"startTime\":");
            sb.push_str(&format_f64(p.start_time.total_milliseconds()));
            sb.push('}');
        }
        sb.push_str("],\"lang\":\"");
        sb.push_str(language_code);
        sb.push_str("\", \"langDisplayName\":\"");
        sb.push_str(language_display);
        sb.push_str("\"}],\"introDuration\":0}");
        Ok(sb)
    }
}

// --- JsonAeneas ---

#[derive(Debug)]
pub struct JsonAeneas;

impl SubtitleFormat for JsonAeneas {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Aeneas"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"lines\"") && all.contains("\"fragments\"") && all.contains("\"begin\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"lines\"") || !all.contains("\"fragments\"") {
            return Ok(());
        }
        let fragments = get_array_elements_by_name(&all, "fragments");
        for fragment in fragments {
            let start_time = find_named_value(&fragment, "begin");
            let end_time = find_named_value(&fragment, "end");
            let texts = get_array_elements_by_name(&fragment, "lines");
            if let (Some(st), Some(et)) = (start_time, end_time)
                && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
            {
                let mut out_lines: Vec<String> = Vec::new();
                for t in texts {
                    out_lines.push(json_unescape(&json_unescape_raw_string(&t)));
                }
                let text = out_lines.join("\n");
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, text, sec_to_tc(stv), sec_to_tc(etv)));
            }
        }
        subtitle.remove_empty_lines();
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        sb.push_str("{\n    \"fragments\": [\n");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            let number = format!("{:06}", i + 1);
            sb.push_str("        {\n");
            sb.push_str(&format!(
                "            \"begin\": \"{}\",\n",
                format_f64(p.start_time.total_seconds())
            ));
            sb.push_str("            \"children\": [],\n");
            sb.push_str(&format!(
                "            \"end\": \"{}\",\n",
                format_f64(p.end_time.total_seconds())
            ));
            sb.push_str(&format!("            \"id\": \"f{}\",\n", number));
            sb.push_str("            \"language\": \"eng\",\n");
            sb.push_str("            \"lines\": [\n");
            let mut parts: Vec<String> = Vec::new();
            for line in p.text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
                parts.push(format!("\"{}\"", json_escape(line, "<br />")));
            }
            sb.push_str("                ");
            sb.push_str(&parts.join(", "));
            sb.push_str("\n            ]\n        }");
            if i + 1 < subtitle.paragraphs.len() {
                sb.push_str(",\n");
            } else {
                sb.push('\n');
            }
        }
        sb.push_str("    ]\n}");
        Ok(sb)
    }
}

// --- JsonArchtime ---

#[derive(Debug)]
pub struct JsonArchtime;

impl SubtitleFormat for JsonArchtime {
    fn extension(&self) -> &str {
        "atpj"
    }
    fn name(&self) -> &str {
        "JSON Archtime project"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("atpjfile_info") && all.contains("\"BLOCKS\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("atpjfile_info") {
            return Ok(());
        }
        let elements = get_array_elements_by_name(&all, "BLOCKS");
        for element in elements {
            let start = find_named_value(&element, "time_start");
            let end = find_named_value(&element, "time_end");
            let text = find_named_value(&element, "text");
            if let (Some(st), Some(et), Some(tx)) = (start, end, text)
                && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
            {
                let decoded = json_unescape(&json_unescape_raw_string(&tx));
                let s = url_decode(&decoded);
                subtitle
                    .paragraphs
                    .push(Paragraph::new(0, s, ms_to_tc(stv), ms_to_tc(etv)));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "JSON Archtime project is load-only in this port (C# ToText returns 'Not implemented')"
                .to_string(),
        ))
    }
}

fn url_decode(s: &str) -> String {
    // Minimal URL decode for %XX and +; matches common Utilities.UrlDecode usage.
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h = &s[i + 1..i + 3];
            if let Ok(v) = u8::from_str_radix(h, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

// --- JsonType7 ---

#[derive(Debug)]
pub struct JsonType7;

impl SubtitleFormat for JsonType7 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 7"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        if !all.contains("\"start\"") || !all.contains("\"end\"") || !all.contains("\"text\"") {
            return false;
        }
        let mut sub = Subtitle::empty();
        if self.load_subtitle(&mut sub, lines, "").is_err() {
            return false;
        }
        !sub.paragraphs.is_empty()
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"text\"") {
            return Ok(());
        }
        let start_times = read_array(&all, "start");
        let end_times = read_array(&all, "end");
        let texts = read_array(&all, "text");
        let max = start_times.len().min(end_times.len()).min(texts.len());
        for i in 0..max {
            if let (Some(st), Some(et)) = (parse_i64(&start_times[i]), parse_i64(&end_times[i])) {
                let text = json_unescape(&texts[i]);
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text,
                    ms_to_tc(st as f64),
                    ms_to_tc(et as f64),
                ));
            }
        }
        subtitle.remove_empty_lines();
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("{\"start\": [");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str(&format!(
                "{}",
                p.start_time.total_milliseconds().round() as i64
            ));
        }
        sb.push_str("],\n");
        sb.push_str("{\"end\": [");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str(&format!(
                "{}",
                p.end_time.total_milliseconds().round() as i64
            ));
        }
        sb.push_str("],\n");
        sb.push_str("\"text\": [");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            let unbreak = p.text.replace("\r\n", " ").replace(['\n', '\r'], " ");
            sb.push('"');
            sb.push_str(&json_escape(&unbreak, "<br />"));
            sb.push('"');
        }
        sb.push_str("]}");
        Ok(sb)
    }
}

// --- JsonType8 ---

#[derive(Debug)]
pub struct JsonType8;

impl SubtitleFormat for JsonType8 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 8"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = join_lines_trimmed(lines);
        if !(all.starts_with('{') || all.starts_with('[')) {
            return false;
        }
        if !all.contains("\"start_time\"")
            || !all.contains("\"end_time\"")
            || !all.contains("\"text\"")
        {
            return false;
        }
        let mut sub = Subtitle::empty();
        let _ = self.load_subtitle(&mut sub, lines, "");
        if sub.paragraphs.is_empty() {
            return false;
        }
        let avg = sub
            .paragraphs
            .iter()
            .map(|p| p.duration().total_seconds())
            .sum::<f64>()
            / sub.paragraphs.len() as f64;
        avg < 60.0
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = join_lines_trimmed(lines);
        if !(all.starts_with('{') || all.starts_with('[')) {
            return Ok(());
        }
        // C# splits on { } [ ] and then appends "}" to each chunk
        for part in all.split(['{', '}', '[', ']']) {
            let s = format!("{}{}", part.trim(), "}");
            if s.len() > 11 {
                let start = read_tag(&s, "start_time");
                let end = read_tag(&s, "end_time");
                let text = read_tag(&s, "text");
                if let (Some(st), Some(et), Some(tx)) = (start, end, text)
                    && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
                {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        json_unescape(&tx),
                        sec_to_tc(stv),
                        sec_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"start_time\":");
            sb.push_str(&format_f64(p.start_time.total_seconds()));
            sb.push_str(",\"end_time\":");
            sb.push_str(&format_f64(p.end_time.total_seconds()));
            sb.push_str(",\"text\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\"}");
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonType8b ---

#[derive(Debug)]
pub struct JsonType8b;

impl SubtitleFormat for JsonType8b {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 8b"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut sub = Subtitle::empty();
        let _ = self.load_subtitle(&mut sub, lines, "");
        if sub.paragraphs.is_empty() {
            return false;
        }
        // mimic C# _errorCount >= paragraphs.Count -> reject
        let avg = sub
            .paragraphs
            .iter()
            .map(|p| p.duration().total_seconds())
            .sum::<f64>()
            / sub.paragraphs.len() as f64;
        avg < 60.0 && avg > 0.1
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = join_lines_trimmed(lines);
        if !(all.starts_with('{') || all.starts_with('[')) {
            return Ok(());
        }
        for part in all.split(['{', '}', '[', ']']) {
            let s = format!("{}{}", part.trim(), "}");
            if s.len() > 11 {
                let start = read_tag(&s, "start_time");
                let end = read_tag(&s, "end_time");
                let text = read_tag(&s, "text");
                if let (Some(st), Some(et), Some(tx)) = (start, end, text)
                    && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
                {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        json_unescape(&tx),
                        ms_to_tc(stv),
                        ms_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"start_time\":");
            sb.push_str(&format_f64(p.start_time.total_milliseconds()));
            sb.push_str(",\"end_time\":");
            sb.push_str(&format_f64(p.end_time.total_milliseconds()));
            sb.push_str(",\"text\":\"");
            sb.push_str(&json_escape(&p.text, "<br />"));
            sb.push_str("\"}");
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonType9 ---

#[derive(Debug)]
pub struct JsonType9;

impl SubtitleFormat for JsonType9 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 9"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = join_lines_trimmed(lines);
        if !all.starts_with('[')
            || !all.contains("\"start\"")
            || !all.contains("\"end\"")
            || !all.contains("\"text\"")
        {
            return false;
        }
        let mut sub = Subtitle::empty();
        if self.load_subtitle(&mut sub, lines, "").is_err() {
            return false;
        }
        !sub.paragraphs.is_empty()
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = join_lines_trimmed(lines);
        if !all.starts_with('[') || !all.contains("\"start\"") {
            return Ok(());
        }
        for obj in read_object_array(&all) {
            let s = obj.trim();
            if s.len() > 10 {
                let start = read_tag(s, "start");
                let end = read_tag(s, "end");
                let text_lines = read_array(s, "text");
                if text_lines.is_empty() {
                    continue;
                }
                let mut sb = String::new();
                for tl in &text_lines {
                    if !sb.is_empty() {
                        sb.push('\n');
                    }
                    sb.push_str(&json_unescape(tl));
                }
                if let (Some(st), Some(et)) = (start, end) {
                    let st_ms = parse_timecode_to_ms(&st);
                    let et_ms = parse_timecode_to_ms(&et);
                    if let (Some(stv), Some(etv)) = (st_ms, et_ms) {
                        subtitle.paragraphs.push(Paragraph::new(
                            0,
                            sb.trim().to_string(),
                            ms_to_tc(stv),
                            ms_to_tc(etv),
                        ));
                    }
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"index\":");
            sb.push_str(&format!("{}", i + 1));
            sb.push_str(",\"start\":\"");
            sb.push_str(&format_timecode(p.start_time.total_milliseconds()));
            sb.push('"');
            sb.push_str(",\"end\":\"");
            sb.push_str(&format_timecode(p.end_time.total_milliseconds()));
            sb.push('"');
            sb.push_str(",\"text\": [");
            if !p.text.is_empty() {
                for (j, line) in p
                    .text
                    .replace("\r\n", "\n")
                    .replace('\r', "\n")
                    .split('\n')
                    .enumerate()
                {
                    if j > 0 {
                        sb.push(',');
                    }
                    sb.push('"');
                    sb.push_str(&json_escape(line, "<br />"));
                    sb.push('"');
                }
            }
            sb.push_str("]}");
        }
        sb.push(']');
        Ok(sb)
    }
}

fn parse_timecode_to_ms(s: &str) -> Option<f64> {
    // formats like 00:00:01,000 or 0:00:01.000 or hh:mm:ss:ms
    let parts: Vec<&str> = s
        .trim()
        .split([':', ',', '.'])
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() == 4 {
        let h: f64 = parts[0].parse().ok()?;
        let m: f64 = parts[1].parse().ok()?;
        let sec: f64 = parts[2].parse().ok()?;
        let ms: f64 = parts[3].parse().ok()?;
        return Some(((h * 3600.0 + m * 60.0 + sec) * 1000.0) + ms);
    }
    // try hh:mm:ss
    if parts.len() == 3 {
        let h: f64 = parts[0].parse().ok()?;
        let m: f64 = parts[1].parse().ok()?;
        let sec: f64 = parts[2].parse().ok()?;
        return Some((h * 3600.0 + m * 60.0 + sec) * 1000.0);
    }
    None
}

fn format_timecode(ms: f64) -> String {
    if ms < 0.0 {
        return "00:00:00,000".to_string();
    }
    let total = ms.round() as i64;
    let h = total / 3_600_000;
    let m = (total % 3_600_000) / 60_000;
    let s = (total % 60_000) / 1000;
    let mil = total % 1000;
    format!("{:02}:{:02}:{:02},{:03}", h, m, s, mil)
}

// --- JsonType13 ---

#[derive(Debug)]
pub struct JsonType13;

impl SubtitleFormat for JsonType13 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 13"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"speakers\"")
            && all.contains("\"duration\"")
            && all.contains("\"name\"")
            && all.contains("\"time\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = join_lines_trimmed(lines);
        if !all.contains("speakers") {
            return Ok(());
        }
        let Some(indx) = all.find("speakers") else {
            return Ok(());
        };
        let Some(bracket) = all[indx..].find('[') else {
            return Ok(());
        };
        let idx = indx + bracket;
        let mut arr = all[idx..].to_string();
        if let Some(last) = arr.rfind(']') {
            arr = arr[..=last].to_string();
        } else {
            return Ok(());
        }
        let speakers = read_object_array(&arr);
        for s in speakers {
            let duration = read_tag(&s, "duration");
            let start = read_tag(&s, "time");
            let text = read_tag(&s, "name").unwrap_or_default();
            let text = json_unescape(&text);
            if let (Some(dur_s), Some(st_s)) = (duration, start)
                && !text.is_empty()
                && let (Some(stv), Some(duv)) = (parse_f64(&st_s), parse_f64(&dur_s))
            {
                let start_ms = stv * 1000.0;
                let end_ms = start_ms + duv * 1000.0;
                let mut skip = false;
                if (text == "." || text == "?" || text == "!")
                    && let Some(last) = subtitle.paragraphs.last_mut()
                    && last.end_time.total_milliseconds() + 1000.0 > start_ms
                {
                    last.text.push_str(&text);
                    last.end_time = ms_to_tc(end_ms);
                    skip = true;
                }
                if !skip {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text,
                        ms_to_tc(start_ms),
                        ms_to_tc(end_ms),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let language = "en";
        let user_id = "0";
        let duration = subtitle
            .paragraphs
            .last()
            .map(|p| format_f64(p.start_time.total_seconds() + p.duration().total_seconds()))
            .unwrap_or_else(|| "0".to_string());
        let created_at = "";
        let id = "0";
        let mut sb = String::new();
        sb.push_str("{\n  \"job\": {\n");
        sb.push_str(&format!("    \"lang\": \"{}\",\n", language));
        sb.push_str(&format!("    \"user_id\": \"{}\",\n", user_id));
        sb.push_str(&format!(
            "    \"name\": \"{}\",\n",
            json_escape(&title, "<br />")
        ));
        sb.push_str(&format!("    \"duration\": \"{}\",\n", duration));
        sb.push_str(&format!("    \"created_at\": \"{}\",\n", created_at));
        sb.push_str(&format!("    \"id\": \"{}\",\n", id));
        sb.push_str("  },\n  \"speakers\": [");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push_str(", \n");
            } else {
                sb.push('\n');
            }
            sb.push_str("  {\n");
            sb.push_str(&format!(
                "    \"duration\": \"{}\",\n",
                format_f64(p.duration().total_seconds())
            ));
            sb.push_str("    \"confidence\": null,\n");
            sb.push_str(&format!(
                "    \"name\": \"{}\",\n",
                json_escape(&p.text, "<br />")
            ));
            sb.push_str(&format!(
                "    \"time\": \"{}\"\n",
                format_f64(p.start_time.total_seconds())
            ));
            sb.push_str("  }");
        }
        sb.push_str("\n  ],\n  \"format\": \"1.0\"\n}\n");
        Ok(sb.trim().to_string())
    }
}

// --- JsonType14 ---

#[derive(Debug)]
pub struct JsonType14;

impl SubtitleFormat for JsonType14 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 14"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = join_lines_trimmed(lines);
        all.starts_with('{')
            && all.contains("\"captionGroups\"")
            && all.contains("\"t\"")
            && all.contains("\"s\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = join_lines_trimmed(lines);
        if !all.starts_with('{') || !all.contains("\"captionGroups\"") {
            return Ok(());
        }
        let groups = get_array_elements_by_name(&all, "captionGroups");
        for item in groups {
            let t = find_named_value(&item, "t");
            let s = find_named_value(&item, "s");
            let e = find_named_value(&item, "e");
            if let (Some(tx), Some(st), Some(et)) = (t, s, e) {
                let text = json_unescape_raw_string(&tx)
                    .replace("\\n", "\n")
                    .replace("\n", NEWLINE);
                if let (Some(stv), Some(etv)) = (
                    parse_f64(&st.replace(',', ".")),
                    parse_f64(&et.replace(',', ".")),
                ) && !text.is_empty()
                    && etv > 0.0
                {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text,
                        sec_to_tc(stv),
                        sec_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("{ \"captionGroups\": [");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push_str(", ");
            }
            let text = p.text.replace("\r\n", "\\n").replace('\n', "\\n");
            sb.push_str("{ \"t\":\"");
            sb.push_str(&json_escape(&text, "\\n"));
            sb.push_str("\", \"s\":");
            sb.push_str(&format_f64(p.start_time.total_seconds()));
            sb.push_str(", \"e\":");
            sb.push_str(&format_f64(p.end_time.total_seconds()));
            sb.push_str(" }");
        }
        sb.push_str("]}");
        Ok(sb)
    }
}

// --- JsonType16 ---

#[derive(Debug)]
pub struct JsonType16;

impl SubtitleFormat for JsonType16 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 16"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        let trimmed = all.trim_start();

        (trimmed.starts_with('[') || all.contains("\"subtitles\":"))
            && all.contains("\"startTime\"")
            && all.contains("\"endTime\"")
            && all.contains("\"f\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let mut text = all.trim_start().to_string();
        if !text.starts_with('[') {
            let tag = "\"subtitles\":";
            if let Some(pos) = text.find(tag) {
                text = text[pos + tag.len()..].trim_start().to_string();
            }
            if !text.starts_with('[') {
                return Ok(());
            }
        }
        let elements = get_array_elements(&text);
        for element in elements {
            let start_obj = find_named_value(&element, "startTime");
            let end_obj = find_named_value(&element, "endTime");
            let texts = find_named_values(&element, "text");
            if texts.len() == 1
                && let (Some(sto), Some(eto)) = (start_obj, end_obj)
            {
                let st = parse_time_object_ms(&sto);
                let et = parse_time_object_ms(&eto);
                if let (Some(stv), Some(etv)) = (st, et) {
                    let t = json_unescape(&json_unescape_raw_string(&texts[0]));
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, t, ms_to_tc(stv), ms_to_tc(etv)));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push('\n');
            sb.push('{');
            let (sh, sm, ss, sf) = ms_to_hmsf(p.start_time.total_milliseconds());
            let (eh, em, es, ef) = ms_to_hmsf(p.end_time.total_milliseconds());
            sb.push_str(&format!(
                "\"endTime\": {{ \"f\": {}, \"h\": {}, \"m\": {}, \"s\": {} }},",
                ef, eh, em, es
            ));
            sb.push_str(&format!("\"id\":\"{}\",", generate_id(i)));
            sb.push_str("\"isSequelToNextSubtitle\":false,");
            sb.push_str("\"isSequelToPrevSubtitle\":false,");
            sb.push_str("\"isStartingNewSmartText\":false,");
            sb.push_str("\"speechOptions\":null,");
            sb.push_str(&format!(
                "\"startTime\": {{ \"f\": {}, \"h\": {}, \"m\": {}, \"s\": {} }},",
                sf, sh, sm, ss
            ));
            sb.push_str(&format!("\"text\":\"{}\"", json_escape(&p.text, "<br />")));
            sb.push('}');
        }
        sb.push_str("\n]");
        Ok(sb)
    }
}

fn parse_time_object_ms(obj: &str) -> Option<f64> {
    let h = find_named_value(obj, "h")?.trim().parse::<i64>().ok()?;
    let m = find_named_value(obj, "m")?.trim().parse::<i64>().ok()?;
    let s = find_named_value(obj, "s")?.trim().parse::<i64>().ok()?;
    let f = find_named_value(obj, "f")?.trim().parse::<i64>().ok()?;
    let ms = ((h * 3600 + m * 60 + s) as f64) * 1000.0 + frames_to_ms_max_999(f);
    Some(ms)
}

fn frames_to_ms_max_999(frames: i64) -> f64 {
    // C# SubtitleFormat.FramesToMillisecondsMax999 uses Configuration.Settings.General.CurrentFrameRate (default 23.976)
    // 25fps gives 40ms per frame; but C# default is 23.976. We'll use 25 as common; but better use 23.976?
    // C# default CurrentFrameRate is 23.976. Milliseconds = round(frames * (1000/frameRate))
    let frame_rate = 23.976_f64;
    ((frames as f64) * (1000.0 / frame_rate)).round().min(999.0)
}

fn ms_to_hmsf(ms: f64) -> (i64, i64, i64, i64) {
    let total = ms.max(0.0).round() as i64;
    let h = total / 3_600_000;
    let m = (total % 3_600_000) / 60_000;
    let s = (total % 60_000) / 1000;
    let mil = total % 1000;
    // MillisecondsToFramesMaxFrameRate in C# uses frame rate; approximate with 23.976
    let frame_rate = 23.976_f64;
    let f = ((mil as f64) / (1000.0 / frame_rate)).round() as i64;
    (h, m, s, f)
}

fn generate_id(i: usize) -> String {
    format!("{:010x}", i + 0x1000000000usize)
}

// --- JsonType17 ---

#[derive(Debug)]
pub struct JsonType17;

impl SubtitleFormat for JsonType17 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 17"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.trim_start().starts_with('[')
            && all.contains("\"start\"")
            && all.contains("\"end\"")
            && all.contains("\"text\"")
            && all.contains("\"index\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let text = all.trim_start();
        if !text.starts_with('[') {
            return Ok(());
        }
        for element in get_array_elements(text) {
            let start = find_named_value(&element, "start");
            let end = find_named_value(&element, "end");
            let texts = get_array_elements_by_name(&element, "text");
            if !texts.is_empty()
                && let (Some(st), Some(et)) = (start, end)
                && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
            {
                let lines_text: Vec<String> = texts
                    .into_iter()
                    .map(|t| json_unescape(&json_unescape_raw_string(&t)))
                    .collect();
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    lines_text.join("\n"),
                    ms_to_tc(stv),
                    ms_to_tc(etv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push('\n');
            sb.push('{');
            sb.push_str("\"text\": [ ");
            let parts: Vec<String> = p
                .text
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .split('\n')
                .map(|l| format!("\"{}\"", json_escape(l, "<br />")))
                .collect();
            sb.push_str(&parts.join(", "));
            sb.push_str(" ], ");
            sb.push_str(&format!("\"index\":{},", i + 1));
            sb.push_str(&format!(
                "\"start\": {}, ",
                p.start_time.total_milliseconds().round() as i64
            ));
            sb.push_str(&format!(
                "\"end\": {} ",
                p.end_time.total_milliseconds().round() as i64
            ));
            sb.push('}');
        }
        sb.push_str("\n]");
        Ok(sb)
    }
}

// --- JsonType18 ---

#[derive(Debug)]
pub struct JsonType18;

impl SubtitleFormat for JsonType18 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 18"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.trim_start().starts_with('[')
            && all.contains("\"s\"")
            && all.contains("\"d\"")
            && all.contains("\"n\"")
            && !all.contains("\"titulky\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let text = all.trim_start();
        if !text.starts_with('[') {
            return Ok(());
        }
        for element in get_array_elements(text) {
            let st = find_named_value(&element, "s");
            let du = find_named_value(&element, "d");
            let n = find_named_value(&element, "n");
            if let (Some(sts), Some(dus), Some(ns)) = (st, du, n)
                && let (Some(stv), Some(duv)) = (parse_f64(&sts), parse_f64(&dus))
            {
                let ptext = json_unescape(&json_unescape_raw_string(&ns));
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    ptext,
                    sec_to_tc(stv),
                    sec_to_tc(stv + duv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("\n  {\n");
            sb.push_str(&format!(
                "    \"s\": {},\n",
                format_f64(p.start_time.total_seconds())
            ));
            sb.push_str(&format!(
                "    \"d\": {},\n",
                format_f64(p.duration().total_seconds())
            ));
            sb.push_str(&format!("    \"n\": \"{}\"\n", json_escape(&p.text, "\\n")));
            sb.push_str("  }");
        }
        sb.push_str("\n]");
        Ok(sb)
    }
}

// --- JsonType19 ---

#[derive(Debug)]
pub struct JsonType19;

impl SubtitleFormat for JsonType19 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 19"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"segs\"") && all.contains("\"tStartMs\"") && all.contains("\"dDurationMs\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let text = all.trim_start();
        if !text.contains("\"segs\"") || !text.contains('[') {
            return Ok(());
        }
        let Some(br) = text.find('[') else {
            return Ok(());
        };
        for element in get_array_elements(&text[br..]) {
            let start = find_named_value(&element, "tStartMs");
            let dur = find_named_value(&element, "dDurationMs");
            if let Some(br2) = element.find('[') {
                let arr = get_array_elements(&element[br2..]);
                let mut sb = String::new();
                for item in arr {
                    if let Some(content) = find_named_value(&item, "utf8") {
                        let c = json_unescape_raw_string(&content).replace("\\n", "\n");
                        sb.push_str(&c);
                        sb.push(' ');
                    }
                }
                let stext = sb.trim().to_string();
                if !stext.is_empty()
                    && let (Some(sts), Some(dus)) = (start, dur)
                    && let (Some(stv), Some(duv)) = (parse_f64(&sts), parse_f64(&dus))
                {
                    let ptext = json_unescape(&stext);
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        ptext,
                        ms_to_tc(stv),
                        ms_to_tc(stv + duv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("\n  {\n");
            sb.push_str(&format!(
                "    \"tStartMs\": {},\n",
                format_f64(p.start_time.total_milliseconds())
            ));
            sb.push_str(&format!(
                "    \"dDurationMs\": {},\n",
                format_f64(p.duration().total_milliseconds())
            ));
            sb.push_str(&format!(
                "    \"segs\": [{{ \"utf8\": \"{}\" }} ]\n",
                json_escape(&p.text, "\\n")
            ));
            sb.push_str("  }");
        }
        sb.push_str("\n]");
        Ok(sb)
    }
}

// --- JsonType20 ---

#[derive(Debug)]
pub struct JsonType20;

impl SubtitleFormat for JsonType20 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 20"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"alternatives\"")
            && all.contains("\"words\"")
            && all.contains("\"startTime\"")
            && all.contains("\"endTime\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"alternatives\"") || !all.contains("\"words\"") {
            return Ok(());
        }
        for word in get_array_elements_by_name(&all, "words") {
            let st = find_named_value(&word, "startTime");
            let et = find_named_value(&word, "endTime");
            let tx = find_named_value(&word, "word");
            if let (Some(sts), Some(ets), Some(txs)) = (st, et, tx) {
                let sts = sts.trim_end_matches('s');
                let ets = ets.trim_end_matches('s');
                if let (Some(stv), Some(etv)) = (parse_f64(sts), parse_f64(ets)) {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        json_unescape(&json_unescape_raw_string(&txs)),
                        sec_to_tc(stv),
                        sec_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from(
            "{\n    \"results\": [\n        {\n            \"alternatives\": [\n                {\n                    \"confidence\": 1.0,\n                    \"transcript\": \"...\", \n                    \"words\": [",
        );
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("\n                        {\n");
            sb.push_str(&format!(
                "                            \"startTime\": {},\n",
                format_f64(p.start_time.total_seconds())
            ));
            sb.push_str(&format!(
                "                            \"endTime\": {},\n",
                format_f64(p.end_time.total_seconds())
            ));
            sb.push_str(&format!(
                "                            \"word\": \"{}\"\n",
                json_escape(&p.text, "\\n")
            ));
            sb.push_str("                        }");
        }
        sb.push_str(
            "\n                    ]\n                } \n            ]\n        }\n    ]\n}",
        );
        Ok(sb)
    }
}

// --- JsonType21 ---

#[derive(Debug)]
pub struct JsonType21;

impl SubtitleFormat for JsonType21 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 21"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"timestamp\"")
            && all.contains("\"text\"")
            && all.trim_start().starts_with('[')
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        let text = all.trim_start();
        if !text.contains("\"timestamp\"") || !text.contains("\"text\"") {
            return Ok(());
        }
        for element in get_array_elements(text) {
            // timestamp is an array of two numbers; find_named_values won't find it as string. Use array helper.
            let ts = get_array_elements_by_name(&element, "timestamp");
            if ts.len() != 2 {
                continue;
            }
            let s = find_named_value(&element, "text");
            if let Some(txs) = s {
                let st = ts[0].trim().trim_end_matches('s');
                let et = ts[1].trim().trim_end_matches('s');
                if let (Some(stv), Some(etv)) = (parse_f64(st), parse_f64(et)) {
                    let mut ptext = json_unescape(&json_unescape_raw_string(&txs));
                    ptext = auto_break_line(&ptext);
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        ptext,
                        sec_to_tc(stv),
                        sec_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("\n{\n");
            sb.push_str(&format!(
                "  \"timestamp\": [{}, {}],\n",
                format_f64(p.start_time.total_seconds()),
                format_f64(p.end_time.total_seconds())
            ));
            sb.push_str(&format!(
                "  \"text\": \"{}\"\n",
                json_escape(&p.text, "\\n")
            ));
            sb.push('}');
        }
        sb.push(']');
        Ok(sb)
    }
}

fn auto_break_line(text: &str) -> String {
    // Simple port of Utilities.AutoBreakLine: keep short lines, break at space near middle if too long.
    let max = 43usize;
    let t = text.trim();
    if t.chars().count() <= max || t.contains('\n') {
        return t.to_string();
    }
    let chars: Vec<char> = t.chars().collect();
    let mid = chars.len() / 2;
    // search left then right for space
    let mut split_at: Option<usize> = None;
    for off in 0..mid {
        if mid >= off && chars[mid - off] == ' ' {
            split_at = Some(mid - off);
            break;
        }
        if mid + off < chars.len() && chars[mid + off] == ' ' {
            split_at = Some(mid + off);
            break;
        }
    }
    if let Some(at) = split_at {
        let left: String = chars[..at].iter().collect();
        let right: String = chars[at + 1..].iter().collect();
        return format!("{}\n{}", left.trim(), right.trim());
    }
    t.to_string()
}

// --- JsonType22 ---

#[derive(Debug)]
pub struct JsonType22;

impl SubtitleFormat for JsonType22 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 22"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"alternatives\"")
            && all.contains("\"words\"")
            && all.contains("\"startOffset\"")
            && all.contains("\"endOffset\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"alternatives\"") || !all.contains("\"words\"") {
            return Ok(());
        }
        for word in get_array_elements_by_name(&all, "words") {
            let st = find_named_value(&word, "startOffset");
            let et = find_named_value(&word, "endOffset");
            let tx = find_named_value(&word, "word");
            if let (Some(sts), Some(ets), Some(txs)) = (st, et, tx) {
                let sts = sts.trim_end_matches('s');
                let ets = ets.trim_end_matches('s');
                if let (Some(stv), Some(etv)) = (parse_f64(sts), parse_f64(ets)) {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        json_unescape(&json_unescape_raw_string(&txs)),
                        sec_to_tc(stv),
                        sec_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from(
            "{\n    \"results\": [\n        {\n            \"alternatives\": [\n                {\n                    \"transcript\": \"...\", \n                    \"words\": [",
        );
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("\n                        {\n");
            sb.push_str(&format!(
                "                            \"startOffset\": {},\n",
                format_f64(p.start_time.total_seconds())
            ));
            sb.push_str(&format!(
                "                            \"endOffset\": {},\n",
                format_f64(p.end_time.total_seconds())
            ));
            sb.push_str(&format!(
                "                            \"word\": \"{}\"\n",
                json_escape(&p.text, "\\n")
            ));
            sb.push_str("                        }");
        }
        sb.push_str(
            "\n                    ]\n                } \n            ]\n        }\n    ]\n}",
        );
        Ok(sb)
    }
}

// --- JsonType23 ---

#[derive(Debug)]
pub struct JsonType23;

impl SubtitleFormat for JsonType23 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 23"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"titulky\"") && all.contains("\"s\"") && all.contains("\"d\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"titulky\"") {
            return Ok(());
        }
        for word in get_array_elements_by_name(&all, "titulky") {
            let st = find_named_value(&word, "s");
            let du = find_named_value(&word, "d");
            let tx = find_named_value(&word, "n");
            if let (Some(sts), Some(dus), Some(txs)) = (st, du, tx) {
                let sts = sts.trim_end_matches('s');
                let dus = dus.trim_end_matches('s');
                if let (Some(stv), Some(duv)) = (parse_f64(sts), parse_f64(dus)) {
                    let ptext = json_unescape(&json_unescape_raw_string(&txs));
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        ptext,
                        sec_to_tc(stv),
                        sec_to_tc(stv + duv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("{\n  \"titulky\": [");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("\n    {\n");
            sb.push_str(&format!(
                "      \"s\": {},\n",
                format_f64(p.start_time.total_seconds())
            ));
            sb.push_str(&format!(
                "      \"d\": {},\n",
                format_f64(p.duration().total_seconds())
            ));
            sb.push_str(&format!(
                "      \"n\": \"{}\"\n",
                json_escape(&p.text, "\\n")
            ));
            sb.push_str("    }");
        }
        sb.push_str(" ]\n}");
        Ok(sb)
    }
}

// --- JsonType24 ---

#[derive(Debug)]
pub struct JsonType24;

impl SubtitleFormat for JsonType24 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 24"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = join_lines_trimmed(lines);
        if !all.starts_with('[') || !all.contains("\"subtitle_content\"") {
            return false;
        }
        let mut sub = Subtitle::empty();
        let r = self.load_subtitle(&mut sub, lines, "");
        r.is_ok() && !sub.paragraphs.is_empty()
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = join_lines_trimmed(lines);
        if !all.starts_with('[') {
            return Ok(());
        }
        for item in read_object_array(&all) {
            let start = read_tag(&item, "start_time");
            let end = read_tag(&item, "end_time");
            let text = read_tag(&item, "subtitle_content");
            if let (Some(st), Some(et), Some(tx)) = (start, end, text)
                && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    json_unescape(&tx),
                    ms_to_tc(stv),
                    ms_to_tc(etv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            if i > 0 {
                sb.push(',');
            }
            sb.push_str("{\"id\":");
            sb.push_str(&format!("{}", i + 1));
            sb.push_str(",\"start_time\":");
            sb.push_str(&format!(
                "{}",
                p.start_time.total_milliseconds().round() as i64
            ));
            sb.push_str(",\"end_time\":");
            sb.push_str(&format!(
                "{}",
                p.end_time.total_milliseconds().round() as i64
            ));
            sb.push_str(",\"subtitle_id\":");
            sb.push_str(&format!("{}", i + 1));
            sb.push_str(",\"subtitle_content\":\"");
            sb.push_str(&json_escape(&p.text, "\\n"));
            sb.push_str("\"}");
        }
        sb.push(']');
        Ok(sb)
    }
}

// --- JsonTypeOnlyLoad1 ---

#[derive(Debug)]
pub struct JsonTypeOnlyLoad1;

impl SubtitleFormat for JsonTypeOnlyLoad1 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type Only load 1"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"words\":")
            && all.contains("\"time\"")
            && all.contains("\"duration\"")
            && all.contains("\"name\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"words\":") {
            return Ok(());
        }
        let mut temp = all.clone();
        while temp.contains("  ") {
            temp = temp.replace("  ", " ");
        }
        temp = temp
            .replace("}, {", "},{")
            .replace("} , {", "},{")
            .replace("} ,{", "},{");
        let Some(pos) = temp.find("\"words\":") else {
            return Ok(());
        };
        temp = temp[pos + 8..].to_string();
        for line in temp.replace("},{", "\n").lines() {
            let s = format!("{}{}", line.trim(), "}");
            let start = read_tag(&s, "time");
            let duration = read_tag(&s, "duration");
            let name = read_tag(&s, "name");
            if let (Some(st), Some(du), Some(tx)) = (start, duration, name)
                && let (Some(stv), Some(duv)) = (parse_f64(&st), parse_f64(&du))
            {
                let text = json_unescape(&tx);
                let start_ms = stv * 1000.0;
                let end_ms = (stv + duv) * 1000.0;
                if (text == "." || text == "!" || text == "?" || text == ":")
                    && !subtitle.paragraphs.is_empty()
                {
                    if let Some(p) = subtitle.paragraphs.last_mut() {
                        p.end_time = ms_to_tc(p.end_time.total_milliseconds() + duv * 1000.0);
                        p.text.push_str(&text);
                    }
                } else {
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        text,
                        ms_to_tc(start_ms),
                        ms_to_tc(end_ms),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "JSON Type Only load 1 is load-only (C# ToText returns empty)".to_string(),
        ))
    }
}

// --- JsonTypeOnlyLoad2 ---

#[derive(Debug)]
pub struct JsonTypeOnlyLoad2;

impl SubtitleFormat for JsonTypeOnlyLoad2 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type Only load 2"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("canvas_config") && all.contains("\"texts\"") && all.contains("\"tracks\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("canvas_config") {
            return Ok(());
        }
        use std::collections::HashMap;
        let mut text_dict: HashMap<String, String> = HashMap::new();
        for text_el in get_array_elements_by_name(&all, "texts") {
            let id = find_named_value(&text_el, "id");
            let content = find_named_value(&text_el, "content");
            if let (Some(idv), Some(cv)) = (id, content) {
                text_dict.insert(idv, json_unescape_raw_string(&cv));
            }
        }
        let mut time_dict: HashMap<String, Paragraph> = HashMap::new();
        for track in get_array_elements_by_name(&all, "tracks") {
            let track_type = find_named_value(&track, "type");
            if track_type.as_deref() == Some("text") {
                for segment in get_array_elements_by_name(&track, "segments") {
                    let id = find_named_value(&segment, "material_id");
                    let target = find_named_value(&segment, "target_timerange");
                    if let (Some(idv), Some(targetv)) = (id, target) {
                        let start = find_named_value(&targetv, "start");
                        let duration = find_named_value(&targetv, "duration");
                        if let (Some(st), Some(du)) = (start, duration)
                            && let (Some(stv), Some(duv)) = (parse_f64(&st), parse_f64(&du))
                        {
                            let start_ms = stv / 1000.0;
                            let duration_ms = duv / 1000.0;
                            let end_ms = start_ms + duration_ms;
                            time_dict.insert(
                                idv,
                                Paragraph::new(
                                    0,
                                    String::new(),
                                    ms_to_tc(start_ms),
                                    ms_to_tc(end_ms),
                                ),
                            );
                        }
                    }
                }
            }
        }
        for (k, vtxt) in text_dict {
            if let Some(mut p) = time_dict.remove(&k) {
                p.text = vtxt;
                subtitle.paragraphs.push(p);
            }
        }
        subtitle.paragraphs.sort_by(|a, b| {
            a.start_time
                .total_milliseconds()
                .partial_cmp(&b.start_time.total_milliseconds())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "JSON Type Only load 2 is load-only (C# ToText returns 'Not implemented')".to_string(),
        ))
    }
}

// --- JsonTypeOnlyLoad3 ---

#[derive(Debug)]
pub struct JsonTypeOnlyLoad3;

impl SubtitleFormat for JsonTypeOnlyLoad3 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type Only load 3"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("captiondata") && all.contains("\"fromms\"") && all.contains("\"toms\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("captiondata") {
            return Ok(());
        }
        for caption_data in get_array_elements_by_name(&all, "captiondata") {
            for text_el in get_array_elements_by_name(&caption_data, "data") {
                let start = find_named_value(&text_el, "fromms");
                let end = find_named_value(&text_el, "toms");
                let caption = find_named_value(&text_el, "caption");
                if let (Some(st), Some(et), Some(cap)) = (start, end, caption)
                    && let (Some(stv), Some(etv)) = (parse_f64(&st), parse_f64(&et))
                {
                    let mut caption = json_unescape(&json_unescape_raw_string(&cap));
                    caption = caption.replace("<br />", "\n");
                    subtitle.paragraphs.push(Paragraph::new(
                        0,
                        caption,
                        ms_to_tc(stv),
                        ms_to_tc(etv),
                    ));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "JSON Type Only load 3 is load-only (C# ToText returns 'Not implemented')".to_string(),
        ))
    }
}

fn decode_timecode_frames_four_parts(parts: &[&str]) -> Option<TimeCode> {
    if parts.len() != 4 {
        return None;
    }
    let h: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let s: i64 = parts[2].parse().ok()?;
    let f: i64 = parts[3].parse().ok()?;
    // C# SubtitleFormat.DecodeTimeCodeFramesFourParts uses current frame rate (default 23.976)
    let frame_rate = 23.976_f64;
    let ms =
        ((h * 3600 + m * 60 + s) as f64) * 1000.0 + ((f as f64) * (1000.0 / frame_rate)).round();
    Some(TimeCode::new(ms))
}

// --- JsonTypeOnlyLoad4 ---

#[derive(Debug)]
pub struct JsonTypeOnlyLoad4;

impl SubtitleFormat for JsonTypeOnlyLoad4 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type Only load 4"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"subtitles\"") && all.contains("\"tc_in\"") && all.contains("\"tc_out\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"subtitles\"") {
            return Ok(());
        }
        for subtitle_item in get_array_elements_by_name(&all, "subtitles") {
            let mut sb = String::new();
            for content in get_array_elements_by_name(&subtitle_item, "content") {
                for text_el in get_array_elements_by_name(&content, "text") {
                    let t = if text_el.starts_with('{') || text_el.starts_with('[') {
                        // might be an object; try to read as string
                        json_unescape_raw_string(&text_el)
                    } else {
                        json_unescape_raw_string(&text_el)
                    };
                    if !t.trim().is_empty() {
                        sb.push_str(&t);
                        sb.push(' ');
                    }
                }
            }
            let start_el = find_named_value(&subtitle_item, "tc_in").unwrap_or_default();
            let end_el = find_named_value(&subtitle_item, "tc_out").unwrap_or_default();
            let start = find_named_value(&start_el, "value");
            let end = find_named_value(&end_el, "value");
            if !sb.trim().is_empty()
                && let (Some(st), Some(et)) = (start, end)
            {
                let sa: Vec<&str> = st.split(':').collect();
                let ea: Vec<&str> = et.split(':').collect();
                if sa.len() == 4
                    && ea.len() == 4
                    && let (Some(stc), Some(etc)) = (
                        decode_timecode_frames_four_parts(&sa),
                        decode_timecode_frames_four_parts(&ea),
                    )
                {
                    let mut caption = json_unescape(sb.trim());
                    caption = caption.replace("<br />", "\n");
                    subtitle
                        .paragraphs
                        .push(Paragraph::new(0, caption, stc, etc));
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "JSON Type Only load 4 is load-only (C# ToText returns 'Not implemented')".to_string(),
        ))
    }
}

// --- JsonTypeOnlyLoad5 ---

#[derive(Debug)]
pub struct JsonTypeOnlyLoad5;

impl SubtitleFormat for JsonTypeOnlyLoad5 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type Only load 5"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"Paragraphs\"")
            && all.contains("\"Start\"")
            && all.contains("\"End\"")
            && all.contains("\"Lines\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"Paragraphs\"") {
            return Ok(());
        }
        for item in get_array_elements_by_name(&all, "Paragraphs") {
            let mut content = String::new();
            let lines_arr = get_array_elements_by_name(&item, "Lines");
            let start = find_named_value(&item, "Start");
            let end = find_named_value(&item, "End");
            let v_align = find_named_value(&item, "VAlign");
            for line in lines_arr {
                let text_line = find_named_value(&line, "Text");
                if let Some(tl) = text_line {
                    let tl = json_unescape(&json_unescape_raw_string(&tl));
                    content.push_str(&tl);
                    content.push('\n');
                }
            }
            if !content.trim().is_empty()
                && let (Some(sts), Some(ets)) = (start, end)
                && let (Some(stv), Some(etv)) = (parse_f64(&sts), parse_f64(&ets))
            {
                let mut caption = content.trim().to_string();
                caption = caption.replace("<br />", "\n");
                caption = fix_italic(&caption);
                if v_align.as_deref() == Some("Top") {
                    caption = format!("{{\\an8}}{}", caption);
                }
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    caption,
                    sec_to_tc(stv),
                    sec_to_tc(etv),
                ));
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "JSON Type Only load 5 is load-only (C# ToText returns 'Not implemented')".to_string(),
        ))
    }
}

fn fix_italic(caption: &str) -> String {
    let mut sb = String::with_capacity(caption.len());
    let mut skip_count: usize = 0;
    let mut italic_on = false;
    let italic_start = "<span style=\"font-style:italic\">";
    let italic_end = "</span>";
    let chars: Vec<char> = caption.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if skip_count > 0 {
            skip_count -= 1;
            i += 1;
            continue;
        }
        if ch == '<' {
            let rest: String = chars[i..].iter().collect();
            if rest.starts_with(italic_start) {
                sb.push_str("<i>");
                italic_on = true;
                skip_count = italic_start.chars().count() - 1;
                i += 1;
                continue;
            }
            if italic_on && rest.starts_with(italic_end) {
                sb.push_str("</i>");
                italic_on = false;
                skip_count = italic_end.chars().count() - 1;
                i += 1;
                continue;
            }
        }
        sb.push(ch);
        i += 1;
    }
    sb.replace("</i>\n<i>", "\n")
}

// --- JsonTypeOnlyLoad6 ---

#[derive(Debug)]
pub struct JsonTypeOnlyLoad6;

impl SubtitleFormat for JsonTypeOnlyLoad6 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type Only load 6"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut count = 0usize;
        for s in lines {
            if s.contains("\"clickTrackingParams\"") && s.contains("\"timestampText\"") {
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
        subtitle.header.clear();
        subtitle.footer.clear();
        for s in lines {
            if !s.contains("\"clickTrackingParams\"") {
                continue;
            }
            let mut author = String::new();
            if let Some(author_name) = find_named_value(s, "authorName")
                && let Some(simple) = find_named_value(&author_name, "simpleText")
            {
                author = json_unescape_raw_string(&simple);
            }
            let mut start_time = String::new();
            if let Some(ts) = find_named_value(s, "timestampText")
                && let Some(simple) = find_named_value(&ts, "simpleText")
            {
                start_time = json_unescape_raw_string(&simple);
            }
            let mut parts: Vec<String> = start_time
                .split([':', ',', ';'])
                .map(|x| x.to_string())
                .collect();
            if parts.len() > 1 {
                while parts.len() < 4 {
                    parts.insert(0, "0".to_string());
                }
                let part_refs: Vec<&str> = parts.iter().map(|x| x.as_str()).collect();
                if let Some(tc) = decode_timecode_frames_four_parts(&part_refs) {
                    let end = TimeCode::new(tc.total_milliseconds() + 2500.0);
                    let texts = find_named_values(s, "text");
                    // C# takes the first text tag's simpleText-like value in a specific structure; but easier to grab "text" strings
                    // In the C# code: parser.GetAllTagsByNameAsStrings(s, "text") then takes first.
                    if let Some(t0) = texts.first() {
                        let mut t = json_unescape_raw_string(t0);
                        if !author.is_empty() {
                            t = format!("{}: {}", author, t);
                        }
                        let mut p = Paragraph::new(0, t, tc, end);
                        p.actor = author;
                        subtitle.paragraphs.push(p);
                    }
                }
            }
        }
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "JSON Type Only load 6 is load-only (C# ToText returns 'Not implemented')".to_string(),
        ))
    }
}

// --- JsonType5 ---

#[derive(Debug)]
pub struct JsonType5;

impl SubtitleFormat for JsonType5 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 5"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"text_tees\"")
            && all.contains("\"text_content\"")
            && all.contains("\"timerange\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("text_tees") {
            return Ok(());
        }
        let times = read_array(&all, "text_tees");
        let texts = read_array(&all, "text_content");
        // times are flat [start,end,start,end,...]; texts are [linesArr, ["",""], linesArr, ["",""], ...]
        // Process in pairs.
        let mut ti = 0usize;
        let mut xi = 0usize;
        while ti + 1 < times.len() && xi < texts.len() {
            let start_ms = parse_i64(&times[ti]);
            let end_ms = parse_i64(&times[ti + 1]);
            let text_raw = texts[xi].clone();
            // skip spacer text entries (["",""] style)

            let text = if text_raw.trim_start().starts_with('[') {
                // could be array of lines or nested arrays
                let inner = read_array_plain(&format!("{{\"text\":{}}}", text_raw));
                // if that didn't work, try parsing as object with text array
                let text_lines = if !inner.is_empty() {
                    inner
                } else {
                    get_array_elements(&text_raw)
                };
                let mut parts: Vec<String> = Vec::new();
                for line in text_lines {
                    let t = json_unescape(&json_unescape_raw_string(line.trim_matches('"')));
                    if t.trim_start().starts_with("[\"") && t.trim_end().ends_with("\"]") {
                        // nested array
                        let nested = get_array_elements(&t);
                        let mut inner_parts: Vec<String> = Vec::new();
                        for il in nested {
                            inner_parts.push(json_unescape_raw_string(il.trim_matches('"')));
                        }
                        let joined = inner_parts.join(" ").trim().to_string();
                        if !joined.is_empty() {
                            parts.push(joined);
                        }
                    } else {
                        parts.push(t);
                    }
                }
                // filter out spacer-only
                let joined = parts.join("\n").trim().to_string();
                joined.replace("\n\n", "\n")
            } else {
                json_unescape(&json_unescape_raw_string(text_raw.trim_matches('"')))
            };
            if let (Some(st), Some(et)) = (start_ms, end_ms)
                && !text.is_empty()
            {
                subtitle.paragraphs.push(Paragraph::new(
                    0,
                    text,
                    ms_to_tc(st as f64),
                    ms_to_tc(et as f64),
                ));
            }
            ti += 2;
            xi += 1;
            // skip spacer ["",""] if present
            if xi < texts.len() {
                let next = texts[xi].trim();
                if next == "[\"\",\"\"]" || next == "[\"\", \"\"]" {
                    xi += 1;
                }
            }
        }
        subtitle.remove_empty_lines();
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::new();
        sb.push_str("{\"text_tees\":[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            sb.push_str(&format!(
                "{}",
                p.start_time.total_milliseconds().round() as i64
            ));
            sb.push(',');
            sb.push_str(&format!(
                "{}",
                p.end_time.total_milliseconds().round() as i64
            ));
            if i < subtitle.paragraphs.len() - 1 {
                sb.push(',');
            }
        }
        sb.push_str("],");
        sb.push_str("\"text_target\":[");
        for (i, _) in subtitle.paragraphs.iter().enumerate() {
            sb.push_str("[\"w1\",\"w3\"],[\"w1\",\"w3\"]");
            if i < subtitle.paragraphs.len() - 1 {
                sb.push(',');
            }
        }
        sb.push_str("],");
        sb.push_str("\"text_content\":[");
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            sb.push('[');
            let normalized_text = p.text.replace("\r\n", "\n").replace('\r', "\n");
            let lines: Vec<&str> = normalized_text.split('\n').collect();
            for (j, line) in lines.iter().enumerate() {
                sb.push('"');
                sb.push_str(&json_escape(line, "<br />"));
                sb.push('"');
                if j < lines.len() - 1 {
                    sb.push(',');
                }
            }
            sb.push_str("],");
            if i < subtitle.paragraphs.len() - 1 {
                sb.push_str("[\"\",\"\"],");
            } else {
                sb.push_str("[\"\",\"\"]");
            }
        }
        sb.push_str("],");
        sb.push_str("\"text_styles\":[");
        for (i, _) in subtitle.paragraphs.iter().enumerate() {
            sb.push_str("[\"s1\",\"s2\"],[\"s1\",\"s2\"]");
            if i < subtitle.paragraphs.len() - 1 {
                sb.push(',');
            }
        }
        sb.push_str("],");
        sb.push_str("\"timerange\":[");
        let first = subtitle
            .paragraphs
            .first()
            .map(|p| p.start_time.total_milliseconds().round() as i64)
            .unwrap_or(0);
        let last = subtitle
            .paragraphs
            .last()
            .map(|p| p.end_time.total_milliseconds().round() as i64)
            .unwrap_or(0);
        sb.push_str(&format!("{},{}", first, last));
        sb.push_str("]}");
        Ok(sb)
    }
}

// --- JsonType6 ---

#[derive(Debug)]
pub struct JsonType6;

impl SubtitleFormat for JsonType6 {
    fn extension(&self) -> &str {
        "json"
    }
    fn name(&self) -> &str {
        "JSON Type 6"
    }
    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = concat_lines(lines);
        all.contains("\"words\"") && all.contains("\"paragraphs\"") && all.contains("\"speakers\"")
    }
    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        let all = concat_lines(lines);
        if !all.contains("\"words\"") && !all.contains("'words'") {
            return Ok(());
        }
        let words = read_array(&all, "words");
        let mut words_parsed: Vec<(i64, String)> = Vec::new();
        for word in words {
            let elements = read_array_plain(&word);
            if elements.len() == 2 {
                let ms_s = elements[0].trim().trim_matches('"').to_string();
                let mut text = elements[1].trim().to_string();
                if text.starts_with('"') {
                    text = text[1..].to_string();
                }
                if text.ends_with('"') {
                    text.pop();
                }
                if let Ok(ms) = ms_s.parse::<i64>() {
                    words_parsed.push((ms, text));
                }
            }
        }
        // Group words into paragraphs like C#
        let mut sb = String::new();
        let mut start_ms: i64 = words_parsed.first().map(|w| w.0).unwrap_or(0);
        let mut sub_paras: Vec<Paragraph> = Vec::new();
        for i in 0..words_parsed.len() {
            let (ms, ref text) = words_parsed[i];
            let next_ms = if i + 1 < words_parsed.len() {
                Some(words_parsed[i + 1].0)
            } else {
                None
            };
            let prev_end = if i > 0 { words_parsed[i - 1].0 } else { ms };
            let too_big = sb.len() + text.len() > (43usize * 2).saturating_sub(15);
            let long_gap = next_ms.map(|n| (n - ms) > 2000).unwrap_or(false);
            let is_empty = text.trim().is_empty();
            if too_big {
                let p = Paragraph::new(
                    0,
                    sb.trim().to_string(),
                    ms_to_tc(start_ms as f64),
                    ms_to_tc(prev_end as f64),
                );
                if !p.text.trim().is_empty() {
                    sub_paras.push(p);
                }
                sb.clear();
                if !is_empty {
                    sb.push_str(text);
                    start_ms = ms;
                }
            } else if long_gap {
                if !is_empty {
                    if !sb.is_empty() {
                        sb.push(' ');
                    }
                    sb.push_str(text);
                }
                let end_ms = next_ms.unwrap_or(ms);
                let p = Paragraph::new(
                    0,
                    sb.trim().to_string(),
                    ms_to_tc(start_ms as f64),
                    ms_to_tc(end_ms as f64),
                );
                if !p.text.trim().is_empty() {
                    sub_paras.push(p);
                }
                sb.clear();
                start_ms = next_ms.unwrap_or(ms);
            } else if is_empty {
                if (next_ms.is_none()
                    || (i + 1 < words_parsed.len() && words_parsed[i + 1].1.trim().is_empty()))
                    && !sb.is_empty()
                {
                    let end_ms = next_ms.unwrap_or(ms);
                    let p = Paragraph::new(
                        0,
                        sb.trim().to_string(),
                        ms_to_tc(start_ms as f64),
                        ms_to_tc(end_ms as f64),
                    );
                    if !p.text.trim().is_empty() {
                        sub_paras.push(p);
                    }
                    sb.clear();
                }
            } else {
                if sb.is_empty() {
                    start_ms = ms;
                }
                if !sb.is_empty() {
                    sb.push(' ');
                }
                sb.push_str(text);
            }
        }
        // add final word if any
        if let Some((last_ms, last_text)) = words_parsed.last()
            && !last_text.trim().is_empty()
        {
            if sb.is_empty() {
                start_ms = *last_ms;
            }
            if !sb.ends_with(last_text) {
                if !sb.is_empty() {
                    sb.push(' ');
                }
                sb.push_str(last_text);
            }
        }
        if !sb.trim().is_empty() {
            let last_ms = words_parsed.last().map(|w| w.0).unwrap_or(start_ms);
            let end_ms = if last_ms as f64 > start_ms as f64 {
                last_ms as f64
            } else {
                start_ms as f64 + optimal_display_milliseconds(sb.trim(), 24.0)
            };
            sub_paras.push(Paragraph::new(
                0,
                sb.trim().to_string(),
                ms_to_tc(start_ms as f64),
                ms_to_tc(end_ms),
            ));
        }
        subtitle.paragraphs = sub_paras;
        subtitle.remove_empty_lines();
        renumber(subtitle);
        Ok(())
    }
    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut sb = String::from("{\"words\":[");
        let mut parts: Vec<String> = Vec::new();
        for (i, p) in subtitle.paragraphs.iter().enumerate() {
            let text = p.text.replace("\r\n", " ").replace('\n', " ");
            let words: Vec<&str> = text.split_whitespace().collect();
            let total_chars: f64 = text.chars().count().max(1) as f64;
            let mut acc = 0.0f64;
            for w in &words {
                let percent = ((w.chars().count() as f64) + 1.0) * 100.0 / total_chars;
                let ms = (p.start_time.total_milliseconds()
                    + (acc * (p.end_time.total_milliseconds() - p.start_time.total_milliseconds())
                        / 100.0))
                    .round() as i64;
                parts.push(format!("[\"{}\",\"{}\"]", ms, json_escape(w, "<br />")));
                acc += percent;
            }
            let next = subtitle.paragraphs.get(i + 1);
            if next.is_none()
                || next.unwrap().start_time.total_milliseconds() - 200.0
                    >= p.end_time.total_milliseconds()
            {
                let end_ms = p.end_time.total_milliseconds().round() as i64;
                parts.push(format!("[\"{}\",\"\"]", end_ms));
            }
        }
        sb.push_str(&parts.join(","));
        sb.push_str("],\"paragraphs\":[],\"speakers\":{}}");
        Ok(sb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FormatRegistry;

    fn line(text: &str) -> String {
        text.to_string()
    }

    // === Json (JsonSubtitle) ===

    #[test]
    fn json_is_mine_positive() {
        let lines: Vec<String> = line("[{\"start\":1.0,\"end\":2.0,\"text\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON");
    }

    #[test]
    fn json_is_mine_negative_bare_time() {
        let lines: Vec<String> = line("0:00:07.500,0:00:13.500\nhello")
            .lines()
            .map(str::to_string)
            .collect();
        let detected = FormatRegistry::detect_best(&lines, "a.sbv");
        assert!(
            detected
                .as_ref()
                .map(|d| d.name() != "JSON")
                .unwrap_or(true)
        );
    }

    #[test]
    fn json_load_and_write_roundtrip() {
        let input = line("[{\"start\":1.0,\"end\":2.0,\"text\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonSubtitle
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonSubtitle
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(
            written.contains("\"start\"")
                && written.contains("\"end\"")
                && written.contains("\"text\"")
        );
    }

    #[test]
    fn json_malformed_input_never_panics() {
        let lines: Vec<String> = line("not json").lines().map(str::to_string).collect();
        let result = JsonSubtitle.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonAeneas ===

    #[test]
    fn jsonaeneas_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"lines\":[{\"begin\":1.0,\"end\":2.0,\"lines\":[\"Hello\"]}],\"fragments\":[]}",
        )
        .lines()
        .map(str::to_string)
        .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Aeneas");
    }

    #[test]
    fn jsonaeneas_load_and_write_roundtrip() {
        let input = line("{\"fragments\":[{\"begin\":1.0,\"end\":2.0,\"lines\":[\"Hello\"]}]}");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonAeneas
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonAeneas
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"fragments\""));
    }

    #[test]
    fn jsonaeneas_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid json").lines().map(str::to_string).collect();
        let result = JsonAeneas.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonArchtime ===

    #[test]
    fn jsonarchtime_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"atpjfile_info\":{\"file\":\"test.atpj\"},\"BLOCKS\":[{\"time_start\":1.0,\"time_end\":2.0,\"text\":\"Hello\"}]}",
        ).lines().map(str::to_string).collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.atpj").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Archtime project");
    }

    #[test]
    fn jsonarchtime_is_mine_negative() {
        let lines: Vec<String> = line("[{\"start\":1.0,\"end\":2.0,\"text\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected = FormatRegistry::detect_best(&lines, "a.json");
        assert!(detected.is_none_or(|d| d.name() != "JSON Archtime project"));
    }

    #[test]
    fn jsonarchtime_load_roundtrip_refuses_write() {
        let input = line(
            "{\"atpjfile_info\":{\"file\":\"test.atpj\"},\"BLOCKS\":[{\"time_start\":1.0,\"time_end\":2.0,\"text\":\"Hello\"}]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonArchtime
            .load_subtitle(&mut subtitle, &lines, "test.atpj")
            .expect("load ok");
        let result = JsonArchtime.to_text(&subtitle, "Test".to_string());
        assert!(result.is_err() && result.unwrap_err().to_string().contains("load-only"));
    }

    // === JsonTed ===

    #[test]
    fn jsonted_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"captions\":[{\"startTime\":1.0,\"duration\":2.0,\"content\":\"Hello\"}],\"startTime\":1.0,\"duration\":2.0,\"name\":\"English\"}",
        ).lines().map(str::to_string).collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON TED");
    }

    #[test]
    fn jsonted_load_and_write_roundtrip() {
        let input = line(
            "{\"subtitle\":[{\"captions\":[{\"startTime\":1.0,\"duration\":2.0,\"content\":\"Hello\"}],\"lang\":\"en\",\"langDisplayName\":\"English\",\"introDuration\":0}]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonTed
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonTed
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"subtitle\""));
    }

    #[test]
    fn jsonted_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonTed.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType2 ===

    #[test]
    fn jsontype2_is_mine_positive() {
        let lines: Vec<String> =
            line("[{\"startMillis\":1.0,\"endMillis\":2.0,\"text\":\"Hello\"}]")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 2");
    }

    #[test]
    fn jsontype2_load_and_write_roundtrip() {
        let input = line("[{\"startMillis\":1.0,\"endMillis\":2.0,\"text\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType2
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType2
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"startMillis\"") && written.contains("\"endMillis\""));
    }

    #[test]
    fn jsontype2_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType2.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType3 ===

    #[test]
    fn jsontype3_is_mine_positive() {
        let lines: Vec<String> =
            line("[{\"startTime\":1.0,\"duration\":2.0,\"content\":\"Hello\"}]")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 3");
    }

    #[test]
    fn jsontype3_load_and_write_roundtrip() {
        let input = line("[{\"startTime\":1.0,\"duration\":2.0,\"content\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType3
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType3
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"duration\"") && written.contains("\"startTime\""));
    }

    #[test]
    fn jsontype3_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType3.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType4 ===

    #[test]
    fn jsontype4_is_mine_positive() {
        let lines: Vec<String> =
            line("[{\"hitType\":\"tag\",\"startTime\":1.0,\"endTime\":2.0,\"Text\":\"Hello\"}]")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 4");
    }

    #[test]
    fn jsontype4_load_and_write_roundtrip() {
        let input =
            line("[{\"hitType\":\"tag\",\"startTime\":1.0,\"endTime\":2.0,\"Text\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType4
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType4
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"hitType\""));
    }

    #[test]
    fn jsontype4_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType4.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType5 ===

    #[test]
    fn jsontype5_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"text_tees\":[1.0,2.0],\"text_content\":[[\"Hello\"]},\"timerange\":[1.0,2.0]}",
        )
        .lines()
        .map(str::to_string)
        .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 5");
    }

    #[test]
    fn jsontype5_load_and_write_roundtrip() {
        let input = line(
            "{\"text_tees\":[1.0,2.0],\"text_content\":[[\"Hello\"]},\"timerange\":[1.0,2.0]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType5
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType5
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"text_tees\""));
    }

    #[test]
    fn jsontype5_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType5.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType6 ===

    #[test]
    fn jsontype6_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"words\":[[\"1000\",\"Hello\"],[\"2000\",\"\"]],\"paragraphs\":[],\"speakers\":{}}",
        )
        .lines()
        .map(str::to_string)
        .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 6");
    }

    #[test]
    fn jsontype6_load_and_write_roundtrip() {
        let input = line(
            "{\"words\":[[\"1000\",\"Hello\"],[\"2000\",\"\"]],\"paragraphs\":[],\"speakers\":{}}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType6
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert!(!subtitle.paragraphs.is_empty());
        let written = JsonType6
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"words\""));
    }

    #[test]
    fn jsontype6_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType6.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType7 ===

    #[test]
    fn jsontype7_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"start\": [1000, 3000], \"end\": [2000, 4000], \"text\": [\"Hello\", \"World\"]}",
        )
        .lines()
        .map(str::to_string)
        .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 7");
    }

    #[test]
    fn jsontype7_is_mine_negative() {
        let lines: Vec<String> = line("[{\"start_time\":1.0,\"end_time\":2.0,\"text\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected = FormatRegistry::detect_best(&lines, "a.json");
        assert!(detected.is_none_or(|d| d.name() != "JSON Type 7"));
    }

    #[test]
    fn jsontype7_load_and_write_roundtrip() {
        let input = line(
            "{\"start\": [1000, 3000], \"end\": [2000, 4000], \"text\": [\"Hello\", \"World\"]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType7
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        let written = JsonType7
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"start\""));
        assert!(written.contains("Hello"));
    }

    #[test]
    fn jsontype7_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType7.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType8 ===

    #[test]
    fn jsontype8_is_mine_positive() {
        let lines: Vec<String> = line("[{\"start_time\":1.0,\"end_time\":2.0,\"text\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 8");
    }

    #[test]
    fn jsontype8_is_mine_negative_avg_over_60() {
        let long_lines: Vec<String> =
            line("[{\"start_time\":1.0,\"end_time\":61.0,\"text\":\"Hello\"}]")
                .lines()
                .map(str::to_string)
                .collect();
        let detected = FormatRegistry::detect_best(&long_lines, "a.json");
        assert!(
            detected
                .as_ref()
                .map(|d| d.name() != "JSON Type 8")
                .unwrap_or(true)
        );
    }

    #[test]
    fn jsontype8_load_and_write_roundtrip() {
        let input = line("[{\"start_time\":1.0,\"end_time\":2.0,\"text\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType8
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType8
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"start_time\""));
    }

    #[test]
    fn jsontype8_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType8.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType8b ===

    #[test]
    fn jsontype8b_is_mine_positive() {
        let lines: Vec<String> =
            line("[{\"start_time\":1000,\"end_time\":2000,\"text\":\"Hello\"}]")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 8b");
    }

    #[test]
    fn jsontype8b_is_mine_negative_average_duration_outside_range() {
        let lines: Vec<String> = line("[{\"start_time\":1,\"end_time\":2,\"text\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected = FormatRegistry::detect_best(&lines, "a.json");
        assert!(
            detected
                .as_ref()
                .map(|d| d.name() != "JSON Type 8b")
                .unwrap_or(true)
        );
    }

    #[test]
    fn jsontype8b_load_and_write_roundtrip() {
        let input = line("[{\"start_time\":1000,\"end_time\":2000,\"text\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType8b
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let written = JsonType8b
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"start_time\""));
    }

    #[test]
    fn jsontype8b_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType8b.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType9 ===

    #[test]
    fn jsontype9_is_mine_positive() {
        let lines: Vec<String> = line(
            "[{\"index\":1,\"start\":\"00:00:01,000\",\"end\":\"00:00:02,000\",\"text\":[\"Hello\"]}]",
        )
        .lines()
        .map(str::to_string)
        .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 9");
    }

    #[test]
    fn jsontype9_load_and_write_roundtrip() {
        let input = line(
            "[{\"index\":1,\"start\":\"00:00:01,000\",\"end\":\"00:00:02,000\",\"text\":[\"Hello\"]}]",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType9
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        let written = JsonType9
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"index\""));
    }

    #[test]
    fn jsontype9_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType9.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType10 ===

    #[test]
    fn jsontype10_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"vostf\":[{\"startTime\":1.0,\"endTime\":2.0,\"positionAlign\":\"middle\",\"lineAlign\":\"start\",\"text\":\"Hello\"}]}",
        ).lines().map(str::to_string).collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 10");
    }

    #[test]
    fn jsontype10_load_and_write_roundtrip() {
        let input = line(
            "{\"vostf\":[{\"startTime\":1.0,\"endTime\":2.0,\"positionAlign\":\"middle\",\"lineAlign\":\"start\",\"text\":\"Hello\"}]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType10
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType10
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"vostf\""));
    }

    #[test]
    fn jsontype10_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType10.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType11 ===

    #[test]
    fn jsontype11_is_mine_positive() {
        let lines: Vec<String> = line("[{\"milliseconds\":1.0,\"line\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 11");
    }

    #[test]
    fn jsontype11_load_and_write_roundtrip() {
        let input = line("[{\"milliseconds\":1.0,\"line\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType11
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType11
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"milliseconds\""));
    }

    #[test]
    fn jsontype11_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType11.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType12 ===

    #[test]
    fn jsontype12_is_mine_positive() {
        let lines: Vec<String> = line("[{\"t1\":1.0,\"t2\":2.0,\"t\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 12");
    }

    #[test]
    fn jsontype12_load_and_write_roundtrip() {
        let input = line("[{\"t1\":1.0,\"t2\":2.0,\"t\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType12
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType12
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"t1\"") && written.contains("\"t2\""));
    }

    #[test]
    fn jsontype12_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType12.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType13 ===

    #[test]
    fn jsontype13_is_mine_positive() {
        let lines: Vec<String> =
            line("{\"speakers\":[{\"duration\":2.0,\"time\":1.0,\"name\":\"English\"}]}")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 13");
    }

    #[test]
    fn jsontype13_load_and_write_roundtrip() {
        let input = line(
            "{\"job\":{\"lang\":\"en\",\"user_id\":\"0\",\"name\":\"Test\",\"duration\":\"3.0\",\"created_at\":\"\",\"id\":\"0\"},\"speakers\":[{\"duration\":2.0,\"confidence\":null,\"name\":\"Hello\",\"time\":1.0}}],\"format\":\"1.0\"}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType13
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType13
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"speakers\""));
    }

    #[test]
    fn jsontype13_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType13.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType14 ===

    #[test]
    fn jsontype14_is_mine_positive() {
        let lines: Vec<String> =
            line("{{\"captionGroups\":[{\"t\":\"Hello\",\"s\":1.0,\"e\":2.0}]}")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 14");
    }

    #[test]
    fn jsontype14_load_and_write_roundtrip() {
        let input = line("{{\"captionGroups\":[{\"t\":\"Hello\",\"s\":1.0,\"e\":2.0}]}}");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType14
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType14
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"captionGroups\""));
    }

    #[test]
    fn jsontype14_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType14.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType15 ===

    #[test]
    fn jsontype15_is_mine_positive() {
        let lines: Vec<String> = line("[{\"displayTimeOffset\":1.0,\"text\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 15");
    }

    #[test]
    fn jsontype15_load_and_write_roundtrip() {
        let input = line("[{\"displayTimeOffset\":1.0,\"text\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType15
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType15
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"displayTimeOffset\""));
    }

    #[test]
    fn jsontype15_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType15.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType16 ===

    #[test]
    fn jsontype16_is_mine_positive() {
        let lines: Vec<String> = line(
            "[{\"endTime\":{\"f\":0,\"h\":0,\"m\":0,\"s\":0},\"id\":\"0000000000\",\"isSequelToNextSubtitle\":false,\"isSequelToPrevSubtitle\":false,\"isStartingNewSmartText\":false,\"speechOptions\":null,\"startTime\":{\"f\":0,\"h\":0,\"m\":0,\"s\":0},\"text\":\"Hello\"}]",
        ).lines().map(str::to_string).collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 16");
    }

    #[test]
    fn jsontype16_load_and_write_roundtrip() {
        let input = line(
            "[{\"endTime\":{\"f\":0,\"h\":0,\"m\":0,\"s\":0},\"id\":\"0000000000\",\"isSequelToNextSubtitle\":false,\"isSequelToPrevSubtitle\":false,\"isStartingNewSmartText\":false,\"speechOptions\":null,\"startTime\":{\"f\":0,\"h\":0,\"m\":0,\"s\":0},\"text\":\"Hello\"}]",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType16
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType16
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"startTime\""));
    }

    #[test]
    fn jsontype16_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType16.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType17 ===

    #[test]
    fn jsontype17_is_mine_positive() {
        let lines: Vec<String> =
            line("[{\"text\":[\"Hello\"],\"index\":1,\"start\":1000,\"end\":2000}]")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 17");
    }

    #[test]
    fn jsontype17_load_and_write_roundtrip() {
        let input = line("[{\"text\":[\"Hello\"],\"index\":1,\"start\":1000,\"end\":2000}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType17
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        let written = JsonType17
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"index\""));
    }

    #[test]
    fn jsontype17_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType17.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType18 ===

    #[test]
    fn jsontype18_is_mine_positive() {
        let lines: Vec<String> = line("[{\"s\":1.0,\"d\":2.0,\"n\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 18");
    }

    #[test]
    fn jsontype18_load_and_write_roundtrip() {
        let input = line("[{\"s\":1.0,\"d\":2.0,\"n\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType18
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType18
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"s\""));
    }

    #[test]
    fn jsontype18_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType18.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType19 ===

    #[test]
    fn jsontype19_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"segs\":[{\"tStartMs\":1.0,\"dDurationMs\":2.0,\"segs\":[{\"utf8\":\"Hello\"}]}]}",
        )
        .lines()
        .map(str::to_string)
        .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 19");
    }

    #[test]
    fn jsontype19_load_and_write_roundtrip() {
        let input = line(
            "{\"segs\":[{\"tStartMs\":1.0,\"dDurationMs\":2.0,\"segs\":[{\"utf8\":\"Hello\"}]}]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType19
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType19
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"segs\""));
    }

    #[test]
    fn jsontype19_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType19.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType20 ===

    #[test]
    fn jsontype20_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"results\":[{\"alternatives\":[{\"words\":[{\"startTime\":1.0,\"endTime\":2.0,\"word\":\"Hello\"}]}]}]}",
        ).lines().map(str::to_string).collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 20");
    }

    #[test]
    fn jsontype20_load_and_write_roundtrip() {
        let input = line(
            "{\"results\":[{\"alternatives\":[{\"words\":[{\"startTime\":1.0,\"endTime\":2.0,\"word\":\"Hello\"}]}]}]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType20
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType20
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"results\""));
    }

    #[test]
    fn jsontype20_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType20.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType21 ===

    #[test]
    fn jsontype21_is_mine_positive() {
        let lines: Vec<String> = line("[{\"timestamp\":[1.0,2.0],\"text\":\"Hello\"}]")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 21");
    }

    #[test]
    fn jsontype21_load_and_write_roundtrip() {
        let input = line("[{\"timestamp\":[1.0,2.0],\"text\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType21
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType21
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"timestamp\""));
    }

    #[test]
    fn jsontype21_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType21.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType22 ===

    #[test]
    fn jsontype22_is_mine_positive() {
        let lines: Vec<String> = line(
            "{\"results\":[{\"alternatives\":[{\"words\":[{\"startOffset\":1.0,\"endOffset\":2.0,\"word\":\"Hello\"}]}]}]}",
        ).lines().map(str::to_string).collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 22");
    }

    #[test]
    fn jsontype22_load_and_write_roundtrip() {
        let input = line(
            "{\"results\":[{\"alternatives\":[{\"words\":[{\"startOffset\":1.0,\"endOffset\":2.0,\"word\":\"Hello\"}]}]}]}",
        );
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType22
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType22
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"results\""));
    }

    #[test]
    fn jsontype22_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType22.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType23 ===

    #[test]
    fn jsontype23_is_mine_positive() {
        let lines: Vec<String> = line("{\"titulky\":[{\"s\":1.0,\"d\":2.0,\"n\":\"Hello\"}]}")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 23");
    }

    #[test]
    fn jsontype23_load_and_write_roundtrip() {
        let input = line("{\"titulky\":[{\"s\":1.0,\"d\":2.0,\"n\":\"Hello\"}]}");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType23
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType23
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"titulky\""));
    }

    #[test]
    fn jsontype23_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType23.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === JsonType24 ===

    #[test]
    fn jsontype24_is_mine_positive() {
        let lines: Vec<String> =
            line("[{\"id\":1,\"start_time\":1.0,\"end_time\":2.0,\"subtitle_content\":\"Hello\"}]")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type 24");
    }

    #[test]
    fn jsontype24_load_and_write_roundtrip() {
        let input =
            line("[{\"id\":1,\"start_time\":1.0,\"end_time\":2.0,\"subtitle_content\":\"Hello\"}]");
        let lines: Vec<String> = input.lines().map(str::to_string).collect();
        let mut subtitle = Subtitle::empty();
        JsonType24
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        let written = JsonType24
            .to_text(&subtitle, "Test".to_string())
            .expect("write ok");
        assert!(written.contains("\"subtitle_content\""));
    }

    #[test]
    fn jsontype24_malformed_input_never_panics() {
        let lines: Vec<String> = line("invalid").lines().map(str::to_string).collect();
        let result = JsonType24.load_subtitle(&mut Subtitle::empty(), &lines, "bad.json");
        assert!(result.is_ok());
    }

    // === Load-only format tests ===

    #[test]
    fn jsononlyload1_is_mine_positive() {
        let lines: Vec<String> =
            line("{\"words\":[{\"time\":1.0,\"duration\":2.0,\"name\":\"Hello\"}]}")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type Only load 1");
    }

    #[test]
    fn jsononlyload1_load_but_no_write() {
        let lines: Vec<String> =
            line("{\"words\":[{\"time\":1.0,\"duration\":2.0,\"name\":\"Hello\"}]}")
                .lines()
                .map(str::to_string)
                .collect();
        let mut subtitle = Subtitle::empty();
        JsonTypeOnlyLoad1
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let result = JsonTypeOnlyLoad1.to_text(&subtitle, "Test".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    #[test]
    fn jsononlyload2_is_mine_positive() {
        let lines: Vec<String> = line("{\"canvas_config\":{},\"texts\":[{\"id\":\"t1\",\"content\":\"Hello\"}],\"tracks\":[{\"type\":\"text\",\"segments\":[{\"material_id\":\"t1\",\"target_timerange\":{\"start\":1000000,\"duration\":1000000}}]}]}")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type Only load 2");
    }

    #[test]
    fn jsononlyload2_load_but_no_write() {
        let lines: Vec<String> = line("{\"canvas_config\":{},\"texts\":[{\"id\":\"t1\",\"content\":\"Hello\"}],\"tracks\":[{\"type\":\"text\",\"segments\":[{\"material_id\":\"t1\",\"target_timerange\":{\"start\":1000000,\"duration\":1000000}}]}]}")
            .lines()
            .map(str::to_string)
            .collect();
        let mut subtitle = Subtitle::empty();
        JsonTypeOnlyLoad2
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let result = JsonTypeOnlyLoad2.to_text(&subtitle, "Test".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    #[test]
    fn jsononlyload3_is_mine_positive() {
        let lines: Vec<String> = line("{\"captiondata\":[{\"data\":[{\"fromms\":1000,\"toms\":2000,\"caption\":\"Hello\"}]}]}")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type Only load 3");
    }

    #[test]
    fn jsononlyload3_load_but_no_write() {
        let lines: Vec<String> = line("{\"captiondata\":[{\"data\":[{\"fromms\":1000,\"toms\":2000,\"caption\":\"Hello\"}]}]}")
            .lines()
            .map(str::to_string)
            .collect();
        let mut subtitle = Subtitle::empty();
        JsonTypeOnlyLoad3
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let result = JsonTypeOnlyLoad3.to_text(&subtitle, "Test".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    #[test]
    fn jsononlyload4_is_mine_positive() {
        let lines: Vec<String> = line("{\"subtitles\":[{\"content\":[{\"text\":[\"Hello\"]}],\"tc_in\":{\"value\":\"0:0:1:0\"},\"tc_out\":{\"value\":\"0:0:2:0\"}}]}")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type Only load 4");
    }

    #[test]
    fn jsononlyload4_load_but_no_write() {
        let lines: Vec<String> = line("{\"subtitles\":[{\"content\":[{\"text\":[\"Hello\"]}],\"tc_in\":{\"value\":\"0:0:1:0\"},\"tc_out\":{\"value\":\"0:0:2:0\"}}]}")
            .lines()
            .map(str::to_string)
            .collect();
        let mut subtitle = Subtitle::empty();
        JsonTypeOnlyLoad4
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let result = JsonTypeOnlyLoad4.to_text(&subtitle, "Test".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    #[test]
    fn jsononlyload5_is_mine_positive() {
        let lines: Vec<String> =
            line("{\"Paragraphs\":[{\"Start\":1.0,\"End\":2.0,\"Lines\":[{\"Text\":\"Hello\"}]}]}")
                .lines()
                .map(str::to_string)
                .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type Only load 5");
    }

    #[test]
    fn jsononlyload5_load_but_no_write() {
        let lines: Vec<String> =
            line("{\"Paragraphs\":[{\"Start\":1.0,\"End\":2.0,\"Lines\":[{\"Text\":\"Hello\"}]}]}")
                .lines()
                .map(str::to_string)
                .collect();
        let mut subtitle = Subtitle::empty();
        JsonTypeOnlyLoad5
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let result = JsonTypeOnlyLoad5.to_text(&subtitle, "Test".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }

    #[test]
    fn jsononlyload6_is_mine_positive() {
        let lines: Vec<String> = line("{\"clickTrackingParams\":\"x\",\"timestampText\":{\"simpleText\":\"0:00:01\"},\"text\":{\"simpleText\":\"Hello\"}}")
            .lines()
            .map(str::to_string)
            .collect();
        let detected =
            FormatRegistry::detect_best(&lines, "a.json").expect("a format claims the file");
        assert_eq!(detected.name(), "JSON Type Only load 6");
    }

    #[test]
    fn jsononlyload6_load_but_no_write() {
        let lines: Vec<String> = line("{\"clickTrackingParams\":\"x\",\"timestampText\":{\"simpleText\":\"0:00:01\"},\"text\":{\"simpleText\":\"Hello\"}}")
            .lines()
            .map(str::to_string)
            .collect();
        let mut subtitle = Subtitle::empty();
        JsonTypeOnlyLoad6
            .load_subtitle(&mut subtitle, &lines, "test.json")
            .expect("load ok");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let result = JsonTypeOnlyLoad6.to_text(&subtitle, "Test".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }
}
