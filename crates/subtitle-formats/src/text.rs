//! Shared text helpers: line splitting, blank/number tests, ASSA tag removal,
//! encoding detection and frame-rate conversion.
//!
//! These are the Rust ports of the C# helpers the format readers lean on:
//! `StringExtensions.SplitToLines`, `Utilities.IsNumber`, `Utilities.IsInteger`,
//! `Utilities.RemoveSsaTags` and `SubtitleFormat.FramesToMillisecondsMax999`.

use std::fmt;

/// The line break the writers emit.
///
/// The C# code writes `Environment.NewLine`. On the platforms the C# test
/// suite runs on that is `"\n"`, and every fixture round-trip in this crate is
/// built for it, so the Rust writers emit `"\n"` everywhere rather than
/// following the host platform.
pub const NEWLINE: &str = "\n";

/// The frame rate the C# `Configuration.Settings.General` starts with
/// (`DefaultFrameRate = 23.976`). Two-digit SubRip milliseconds are read as
/// frames against it (see [`frames_to_milliseconds_max_999`]).
pub const DEFAULT_FRAME_RATE: f64 = 23.976;

/// Split a text into lines the way C# `SplitToLines` does.
///
/// Breaks are `'\r'`, `'\n'` and `'\u{2028}'` (line separator), with `"\r\n"`
/// counting as one break. A lone `"\r"` is a break of its own, so `"\r\r\n"`
/// is two breaks (#8854). A text without any break is one line.
pub fn split_lines(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\r' || c == '\n' || c == '\u{2028}' {
            lines.push(chars[start..i].iter().collect());
            if c == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    lines.push(chars[start..].iter().collect());
    lines
}

/// White space plus the zero-width characters and DEL that turn up around
/// time codes - the C# `SubRip.IsSpace`.
pub fn is_space(c: char) -> bool {
    if c <= ' ' {
        return c == ' '
            || c == '\t'
            || c == '\r'
            || c == '\n'
            || c == '\u{000B}'
            || c == '\u{000C}';
    }
    if c < '\u{007F}' {
        return false;
    }
    c == '\u{007F}' || c == '\u{200B}' || c == '\u{FEFF}' || c.is_whitespace()
}

/// A line with nothing but white space (and NUL) on it - the C# `SubRip.IsBlank`.
pub fn is_blank_line(line: &str) -> bool {
    line.chars().all(|c| is_space(c) || c == '\0')
}

/// True when the text is `^\d+$` or `^\d+x\d+$` - the C# `Utilities.IsNumber`.
///
/// Digits are decimal digits (`char.IsDigit`), the trim set is `$ £ ¥ % *`
/// only - white space is not part of it, so `" 42"` is not a number - and a
/// single trailing line feed is dropped, like the C# regex `$` anchor.
pub fn is_number(text: &str) -> bool {
    let mut chars: Vec<char> = text
        .trim_matches(|c| c == '$' || c == '\u{00A3}' || c == '\u{00A5}' || c == '%' || c == '*')
        .chars()
        .collect();
    if chars.last() == Some(&'\n') {
        chars.pop();
    }
    if chars.is_empty() {
        return false;
    }
    let mut separator: Option<usize> = None;
    for (index, &c) in chars.iter().enumerate() {
        if c.is_ascii_digit() {
            continue;
        }
        if c == 'x' && separator.is_none() {
            separator = Some(index);
            continue;
        }
        return false;
    }
    match separator {
        None => true,
        // A single 'x' needs at least one digit on either side.
        Some(index) => index > 0 && index < chars.len() - 1,
    }
}

/// True when the text parses as a 32-bit integer - the C# `Utilities.IsInteger`.
pub fn is_integer(text: &str) -> bool {
    text.trim().parse::<i32>().is_ok()
}

/// Remove ASSA override blocks, `\N`, `\n` and `\h` - the C#
/// `Utilities.RemoveSsaTags`.
///
/// `remove_drawing_tags` returns an empty string when what is left is only a
/// drawing (`"m 0 0 l ..."`). `remove_comment_blocks` also removes every other
/// closed `{...}` block; an unclosed `'{'` stays as text.
///
/// The drawing check runs over what is left *after* tag removal, and only on
/// texts that reach it: a text with no `'{'` and no `'\'` is returned
/// unchanged by the C# fast check first, so a tag-less drawing such as
/// `"m 0 0 l 1 1"` is not removed.
pub fn remove_ssa_tags(
    input: &str,
    remove_drawing_tags: bool,
    remove_comment_blocks: bool,
) -> String {
    if input.is_empty() {
        return input.to_string();
    }
    if !input.contains('{') && !input.contains('\\') {
        return input.to_string();
    }

    let mut out = String::with_capacity(input.len() + NEWLINE.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '{' {
            if let Some(offset) = chars.iter().skip(i + 1).position(|c| *c == '}') {
                let end = i + 1 + offset;
                let is_tag = chars.get(i + 1) == Some(&'\\');
                let block: String = chars[i..=end].iter().collect();
                let is_kara = block.starts_with("{Kara Effector");
                if remove_comment_blocks || is_tag || is_kara {
                    i = end + 1;
                    continue;
                }
            }
        } else if c == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next == 'n' || next == 'N' {
                out.push_str(NEWLINE);
                i += 2;
                continue;
            }
            if next == 'h' {
                out.push(' ');
                i += 2;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }

    // A drawing command that survived tag stripping is an SSA vector drawing,
    // not subtitle text: drop the whole line (C# RemoveSsaTags).
    if remove_drawing_tags && out.starts_with("m ") && is_only_drawing_characters(&out[2..]) {
        return String::new();
    }

    if remove_drawing_tags
        && let Some(rest) = out.strip_prefix("m ")
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || "-lm .".contains(c))
    {
        return String::new();
    }
    out
}

/// The text encoding a byte slice was read with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// No BOM (or a UTF-8 BOM): UTF-8, invalid bytes replaced.
    Utf8,
    /// UTF-16 little endian BOM.
    Utf16Le,
    /// UTF-16 big endian BOM.
    Utf16Be,
    /// A single-byte code page chosen by the detector, named as .NET names it.
    Other(String),
}

impl fmt::Display for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The names .NET's `Encoding.WebName` reports, which is what
        // `Subtitle.OriginalEncoding` carries in the C# code.
        let name = match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Utf16Le | Encoding::Utf16Be => "utf-16",
            Encoding::Other(name) => name,
        };
        f.write_str(name)
    }
}

/// Decode subtitle bytes into text and report the encoding used.
///
/// The byte-order mark decides first: UTF-8, UTF-16 LE and UTF-16 BE are
/// honoured and the BOM itself is dropped. Valid UTF-8 without a BOM stays
/// UTF-8. When the bytes are not valid UTF-8, `chardetng` chooses a legacy
/// code page and `encoding_rs` decodes it, so windows-1251, windows-1250,
/// windows-1252 and windows-1256 Arabic files keep their letters instead of
/// becoming replacement characters. An input the detector still reads as
/// UTF-8 falls back to lossy UTF-8, the old behaviour.
pub fn decode(bytes: &[u8]) -> (String, Encoding) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (decode_utf8(&bytes[3..]), Encoding::Utf8);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return (decode_utf16(&bytes[2..], true), Encoding::Utf16Le);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return (decode_utf16(&bytes[2..], false), Encoding::Utf16Be);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return (text.to_string(), Encoding::Utf8);
    }

    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    let encoding = detector.guess(None, chardetng::Utf8Detection::Allow);
    if encoding == encoding_rs::UTF_8 {
        return (decode_utf8(bytes), Encoding::Utf8);
    }
    let (text, _, _) = encoding.decode(bytes);
    (
        text.into_owned(),
        Encoding::Other(encoding.name().to_string()),
    )
}

/// Decode subtitle bytes into the lines a format reader takes.
pub fn decode_lines(bytes: &[u8]) -> (Vec<String>, Encoding) {
    let (text, encoding) = decode(bytes);
    (split_lines(&text), encoding)
}

fn decode_utf8(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let (pairs, _remainder) = bytes.as_chunks::<2usize>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Convert frames to milliseconds and cap the result at 999 - the C#
/// `SubtitleFormat.FramesToMillisecondsMax999` at the default frame rate.
///
/// Rounds half away from zero, like the C# `MidpointRounding.AwayFromZero`.
pub fn frames_to_milliseconds_max_999(frames: f64) -> f64 {
    frames_to_milliseconds_max_999_at(frames, DEFAULT_FRAME_RATE)
}

/// [`frames_to_milliseconds_max_999`] at an explicit frame rate.
pub fn frames_to_milliseconds_max_999_at(frames: f64, frame_rate: f64) -> f64 {
    frames_to_milliseconds_at(frames, frame_rate).min(999.0)
}

/// Convert frames to milliseconds - the C# `SubtitleFormat.FramesToMilliseconds`
/// at an explicit frame rate.
///
/// Unlike the Max999 form this does not clamp, so an out-of-range frame field
/// carries into the next second exactly as the C# `TimeCode` constructor does.
pub fn frames_to_milliseconds_at(frames: f64, frame_rate: f64) -> f64 {
    let rate = frame_for_calculation(frame_rate);
    (frames * (core::TimeCode::BASE_UNIT / rate)).round()
}

/// The exact NTSC rate the C# `GetFrameForCalculation` uses for 23.976,
/// 29.97 and 59.94, the frame rate itself otherwise.
fn frame_for_calculation(frame_rate: f64) -> f64 {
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

/// True when a string after the leading `m ` is only drawing coordinates and
/// commands - the C# `IsOnlyDrawingCharacters` allowance.
fn is_only_drawing_characters(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_digit() || "-lm .".contains(c))
}

/// Decode the XML/HTML character references subtitle files carry.
///
/// The five XML entities, `&nbsp;` and numeric references (decimal and hex) are
/// decoded; an unknown or unterminated reference is left byte-for-byte as it
/// appeared, which is what `WebUtility.HtmlDecode` does. Decoding is a single
/// left-to-right pass, so `&amp;lt;` becomes the text `&lt;`, not `<`.
///
/// A numeric reference to NUL becomes U+FFFD: XML forbids NUL and injecting it
/// into an in-memory string would only hide the damage.
pub fn decode_html_entities(input: &str) -> String {
    /// Longest reference accepted: `#x10FFFF` plus the two delimiters.
    const MAX_ENTITY_LENGTH: usize = 12;

    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(ampersand) = rest.find('&') {
        output.push_str(&rest[..ampersand]);
        let after = &rest[ampersand + 1..];
        let semicolon = after
            .char_indices()
            .take(MAX_ENTITY_LENGTH)
            .find(|(_, c)| *c == ';')
            .map(|(index, _)| index);
        if let Some(semicolon) = semicolon
            && let Some(decoded) = decode_entity(&after[..semicolon])
        {
            output.push(decoded);
            rest = &after[semicolon + 1..];
            continue;
        }
        output.push('&');
        rest = after;
    }
    output.push_str(rest);
    output
}

/// The character an entity name stands for, if it is one this decoder knows.
fn decode_entity(entity: &str) -> Option<char> {
    let named = match entity.to_ascii_lowercase().as_str() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{00A0}'),
        _ => None,
    };
    if named.is_some() {
        return named;
    }

    let value = entity.strip_prefix('#')?;
    let code = match value.strip_prefix('x').or_else(|| value.strip_prefix('X')) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => value.parse::<u32>().ok()?,
    };
    if code == 0 {
        Some('\u{FFFD}')
    } else {
        char::from_u32(code)
    }
}

/// Remove the HTML-style tags the internal paragraph text uses.
///
/// A `<` without a following `>` is literal text, not a tag, so a cue that
/// genuinely contains a comparison keeps it.
pub fn strip_html_tags(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        output.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('>') {
            Some(close) => rest = &after[close + 1..],
            None => {
                output.push_str(&rest[open..]);
                return output;
            }
        }
    }
    output.push_str(rest);
    output
}

/// Remove HTML tags the way C# `HtmlUtil.RemoveHtmlTags(input, alsoSsaTags)` does:
/// ASSA tags first when `also_ssa_tags` is set, then only recognised HTML tags,
/// leaving a stray `<` that does not open a known tag as literal text.
pub fn remove_html_tags(input: &str, also_ssa_tags: bool) -> String {
    crate::scc_html::remove_html_tags(input, also_ssa_tags)
}

/// The number of characters a viewer reads, for a reading-speed estimate.
///
/// Tags and line breaks do not consume reading time; ordinary characters and
/// spaces do. This is the C# `Utilities.CountCharacters(true)` shape with the
/// default calculator.
pub fn visible_character_count(text: &str) -> usize {
    strip_html_tags(text)
        .chars()
        .filter(|c| !c.is_control() && *c != '\u{200B}' && *c != '\u{FEFF}')
        .count()
}

/// How long a cue should stay on screen, from its reading speed.
///
/// Mirrors `Utilities.GetOptimalDisplayMilliseconds`: a short cue is given
/// extra time, a long one is not stretched, and the result is clamped to the
/// default display bounds.
pub fn optimal_display_milliseconds(text: &str, characters_per_second: f64) -> f64 {
    let cps = if (2.0..=100.0).contains(&characters_per_second) {
        characters_per_second
    } else {
        14.7
    };
    let mut duration = visible_character_count(text) as f64 / cps * core::TimeCode::BASE_UNIT;
    if duration < 1400.0 {
        duration *= 1.2;
    } else if duration < 1400.0 * 1.2 {
        duration = 1400.0 * 1.2;
    } else if duration > 2900.0 {
        duration = (duration * 0.96).max(2900.0);
    }
    duration.clamp(1000.0, 8000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_every_line_break_and_keeps_a_trailing_line() {
        assert_eq!(split_lines("a\nb"), vec!["a", "b"]);
        assert_eq!(split_lines("a\r\nb"), vec!["a", "b"]);
        assert_eq!(split_lines("a\rb"), vec!["a", "b"]);
        assert_eq!(split_lines("a\n"), vec!["a", ""]);
        assert_eq!(split_lines("a\u{2028}b"), vec!["a", "b"]);
        assert_eq!(split_lines(""), vec![""]);
    }

    #[test]
    fn a_carriage_return_pair_is_two_breaks() {
        assert_eq!(split_lines("a\r\r\nb"), vec!["a", "", "b"]);
    }

    #[test]
    fn blank_lines_are_whitespace_and_nul_only() {
        assert!(is_blank_line("  \t "));
        assert!(is_blank_line("\0"));
        assert!(!is_blank_line(" x"));
    }

    #[test]
    fn numbers_are_digits_or_a_dimension_without_space() {
        assert!(is_number("42"));
        assert!(is_number("42\n"));
        assert!(is_number("640x480"));
        assert!(is_number("42%"));
        assert!(is_number("0000"));
        assert!(!is_number(" 42 "));
        assert!(!is_number("42a"));
        assert!(!is_number("x480"));
        assert!(!is_number("640x"));
        assert!(!is_number(""));
    }

    #[test]
    fn integers_accept_a_sign_and_surrounding_space() {
        assert!(is_integer(" 10 "));
        assert!(is_integer("-10"));
        assert!(!is_integer("10.5"));
        assert!(!is_integer(""));
    }

    #[test]
    fn ssa_tags_line_breaks_and_hard_spaces_are_rewritten() {
        assert_eq!(remove_ssa_tags("{\\i1}Hello", false, false), "Hello");
        assert_eq!(
            remove_ssa_tags("a\\Nb", false, false),
            format!("a{NEWLINE}b")
        );
        assert_eq!(remove_ssa_tags("a\\hb", false, false), "a b");
        assert_eq!(remove_ssa_tags("{note}keep", false, false), "{note}keep");
        assert_eq!(remove_ssa_tags("{note}keep", false, true), "keep");
        assert_eq!(remove_ssa_tags("no tags", false, false), "no tags");
        // A drawing only reaches the drawing check when a tag was stripped
        // first: brace-free input takes the C# fast path and is returned
        // unchanged (verified against Utilities.RemoveSsaTags).
        assert_eq!(remove_ssa_tags("m 0 0 l 1 1", true, false), "m 0 0 l 1 1");
        assert_eq!(remove_ssa_tags("{\\p1}m 0 0 l 1 1", true, false), "");
    }

    #[test]
    fn html_entities_decode_once_and_unknown_references_survive() {
        assert_eq!(
            decode_html_entities("&lt;b&gt;Tom &amp; Jerry&lt;/b&gt;"),
            "<b>Tom & Jerry</b>"
        );
        assert_eq!(decode_html_entities("&amp;lt;"), "&lt;");
        assert_eq!(
            decode_html_entities("&quot;x&quot; &apos;y&apos;"),
            "\"x\" 'y'"
        );
        assert_eq!(decode_html_entities("a&nbsp;b"), "a\u{00A0}b");
        assert_eq!(decode_html_entities("&#65;&#x62;&#X63;"), "Abc");
        assert_eq!(decode_html_entities("&#0;"), "\u{FFFD}");
        assert_eq!(decode_html_entities("&#x110000;"), "&#x110000;");
        assert_eq!(decode_html_entities("&unknown; &#; &;"), "&unknown; &#; &;");
        assert_eq!(decode_html_entities("5 & 6"), "5 & 6");
        assert_eq!(decode_html_entities("&"), "&");
    }

    #[test]
    fn a_bom_selects_the_encoding_and_is_dropped() {
        let (text, encoding) = decode(b"1\nHi");
        assert_eq!(text, "1\nHi");
        assert_eq!(encoding, Encoding::Utf8);
        assert_eq!(encoding.to_string(), "utf-8");

        let utf8_bom = [0xEF, 0xBB, 0xBF, b'1', b'\n', b'H', b'i'];
        assert_eq!(decode(&utf8_bom), ("1\nHi".to_string(), Encoding::Utf8));

        let utf16_le = [0xFF, 0xFE, b'1', 0, b'\n', 0];
        assert_eq!(decode(&utf16_le).1, Encoding::Utf16Le);
        assert_eq!(decode(&utf16_le).0, "1\n");

        let utf16_be = [0xFE, 0xFF, 0, b'1', 0, b'\n'];
        assert_eq!(decode(&utf16_be).1, Encoding::Utf16Be);
        assert_eq!(decode(&utf16_be).0, "1\n");
    }

    #[test]
    fn invalid_utf8_falls_back_to_a_legacy_code_page_without_replacement() {
        let (text, encoding) = decode(&[b'a', 0xFF, b'b']);
        assert_eq!(text, "aÿb");
        assert_eq!(encoding.to_string(), "windows-1252");
        assert!(!text.contains('\u{FFFD}'));
    }

    #[test]
    fn two_digit_frames_convert_at_the_default_rate() {
        // 12 frames at 23.976 -> 12 * 1001/24 = 500.5 ms in exact math, but the
        // same double arithmetic the C# uses lands at 500.49999999999994, so
        // MidpointRounding.AwayFromZero gives 500. Verified against
        // SubtitleFormat.FramesToMillisecondsMax999.
        assert_eq!(frames_to_milliseconds_max_999(12.0), 500.0);
        assert_eq!(frames_to_milliseconds_max_999(1200.0), 999.0);
    }
}
