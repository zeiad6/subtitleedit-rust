//! EBU STL (EBU Tech 3264) reader/writer.
//!
//! The file is a 1,024-byte General Subtitle Information (GSI) block followed
//! by 128-byte Text and Timing Information (TTI) blocks. This port follows the
//! C# `Ebu` reader and writer for the parts that can be represented by the
//! Rust data model:
//!
//! * the GSI block is preserved byte for byte in [`Subtitle::header`], and the
//!   counts and first-in-cue time code are patched on every save;
//! * TTI blocks carry a group number, subtitle number, extension-block number,
//!   cumulative status, in/out time codes, vertical position, justification,
//!   comment flag and 112 text bytes;
//! * ISO/IEC 6937 is implemented for character table `00`, including the
//!   combining accents and the teletext G2 overrides the C# code applies;
//! * tables `01`-`04` use ISO 8859-5, -6, -7 and -8;
//! * open subtitling (`DSC=0`) maps the 80h-85h italics, underline and box
//!   codes, while teletext (`DSC=1`/`2`) maps the 00h-07h colour codes to
//!   `<font color="...">`;
//! * a subtitle whose text needs more than 112 bytes is written as a chain of
//!   extension blocks and merged back into one cue on load.
//!
//! # Deliberate differences from the C# implementation
//!
//! * The writer refuses text the selected character table cannot represent.
//!   The C# writer silently falls back to a replacement/question-mark encoding.
//! * A combining accent is never split across two TTI blocks: padding is
//!   inserted before the split, and the padding is ignored on load.
//! * Chinese (`LanguageCode=75`) writes 16-bit Unicode in the C# code. This
//!   port refuses such a header instead of writing bytes the reader only
//!   half-understands.
//! * Teletext box/double-height control codes are off by default. The C#
//!   writer defaults `EbuStlTeletextUseBox` and
//!   `EbuStlTeletextUseDoubleHeight` to on; this port defaults
//!   [`EbuStlTeletextOptions`] to off so the written bytes stay identical to
//!   previous releases, and emits the C# sequences only when a caller enables
//!   them through [`EbuStl::to_bytes_with_options`]. The reader accepts and
//!   ignores them either way.
//! * A fresh header says language code `00` (unknown) and uses the current UTC
//!   date. The C# writer auto-detects a language and uses local time; this port
//!   has no dependency-free local-time source and no language-detection engine,
//!   so it keeps the explicit unknown/local-independent values.
//! * Detection rejects a 1,024-byte header-only file, matching the C# detector
//!   (`IsMine` requires at least one 128-byte TTI block). The writer can still
//!   produce a header-only file for an empty subtitle, and the loader still
//!   reads it when asked directly.
//! * A cue that rounds past the last frame of 99:59:59 is refused instead of
//!   wrapping past the hour field; the C# writer writes the byte it computes
//!   without a range check.
//!
//! # Limits shared with the C# implementation
//!
//! * `Đ` is written as the shared `Đ/Ð` code E2h and reads back as `Ð`; the
//!   standard assigns one code to both letters.
//! * Colour tags read from a file whose header says open subtitling are not
//!   written back unless the header says teletext; the colours have no
//!   open-subtitling representation.
//! * An en dash is written to the 0D0h code, which ISO 6937 and the C# reader
//!   define as an em dash, so it reads back as an em dash.

use std::time::{SystemTime, UNIX_EPOCH};

use core::{Paragraph, Subtitle, TimeCode};
use encoding_rs::{ISO_8859_5, ISO_8859_6, ISO_8859_7, ISO_8859_8};

use crate::text;
use crate::{BinarySubtitleFormat, FormatError};

/// The GSI block holds exactly this many bytes.
const HEADER_LEN: usize = 1024;
/// One TTI block holds exactly this many bytes.
const BLOCK_LEN: usize = 128;
/// The text field inside a TTI block.
const TEXT_LEN: usize = 112;
/// Last extension block of a subtitle chain.
const LAST_BLOCK: u8 = 0xff;
/// User-data block; not part of a subtitle chain.
const USER_DATA_BLOCK: u8 = 0xfe;
/// Byte that fills unused space in a text field.
const PADDING: u8 = 0x8f;
/// The C# language code for Chinese, whose text is 16-bit Unicode.
const LANGUAGE_CODE_CHINESE: &str = "75";

/// The eight teletext colours, in control-code order.
const TELETEXT_COLORS: [&str; 8] = [
    "Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White",
];

/// Writer options for the teletext box and double-height control codes.
///
/// The C# writer reads these from `EbuStlTeletextUseBox` and
/// `EbuStlTeletextUseDoubleHeight`, whose defaults are **on**. The Rust
/// default is deliberately **off** for both fields so that
/// [`BinarySubtitleFormat::to_bytes`] (and every existing caller and test)
/// keeps producing exactly the bytes it produced before these options
/// existed; enabling them reproduces the C# emission exactly.
///
/// The codes are only written for a teletext header (display standard code
/// `1`/`2`). For open subtitling (`DSC=0`) the C# writer ignores the settings
/// entirely - no start/end codes and a single `8Ah` line break - and so does
/// this port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EbuStlTeletextOptions {
    /// Start and end each cue with the teletext box codes (`0Bh`/`0Ah`),
    /// matching the C# `EbuStlTeletextUseBox` setting. Default: `false`
    /// (C#: `true`).
    pub use_box: bool,
    /// Write the double-height control codes (`0Dh`), matching the C#
    /// `EbuStlTeletextUseDoubleHeight` setting. Default: `false` (C#:
    /// `true`).
    pub use_double_height: bool,
}

/// EBU STL.
#[derive(Debug)]
pub struct EbuStl;

impl EbuStl {
    /// The ISO 6937 overrides the C# reader applies. These are the teletext
    /// G2 assignments, which differ from the plain ISO/IEC 6937 table.
    const SPECIAL_6937: &[(u8, char)] = &[
        (0xbe, '¾'),
        (0xd3, '©'),
        (0xd4, '™'),
        (0xd5, '♪'),
        (0xd6, '€'),
        (0xd7, '‰'),
        (0xd8, 'α'),
        (0xe0, 'Ω'),
        (0xe1, 'Æ'),
        (0xe2, 'Ð'),
        (0xe3, 'ª'),
        (0xe4, 'Ħ'),
        (0xe6, 'Ĳ'),
        (0xe7, 'Ŀ'),
        (0xe8, 'Ł'),
        (0xe9, 'Ø'),
        (0xea, 'Œ'),
        (0xeb, 'º'),
        (0xec, 'Þ'),
        (0xed, 'Ŧ'),
        (0xee, 'Ŋ'),
        (0xef, 'ŉ'),
        (0xf0, 'ĸ'),
        (0xf1, 'æ'),
        (0xf2, 'đ'),
        (0xf3, 'ð'),
        (0xf4, 'ħ'),
        (0xf5, 'ı'),
        (0xf6, 'ĳ'),
        (0xf7, 'ŀ'),
        (0xf8, 'ł'),
        (0xf9, 'ø'),
        (0xfa, 'œ'),
        (0xfb, 'ß'),
        (0xfc, 'þ'),
        (0xfd, 'ŧ'),
        (0xfe, 'ŋ'),
    ];

    /// ISO/IEC 6937 single-byte characters A0h-FFh. A NUL entry is either a
    /// combining mark (C1h-CFh), handled separately, or unassigned.
    const BASE_6937: [char; 96] = [
        '\u{00a0}', '¡', '¢', '£', '$', '¥', '#', '§', '¤', '‘', '“', '«', '←', '↑', '→', '↓', '°',
        '±', '²', '³', '×', 'µ', '¶', '·', '÷', '’', '”', '»', '¼', '½', '¾', '¿', '\0', '\0',
        '\0', '\0', '\0', '\0', '\0', '\0', '\0', '\0', '\0', '\0', '\0', '\0', '\0', '\0', '—',
        '¹', '®', '©', '™', '♪', '€', '‰', 'α', '\0', '\0', '\0', '⅛', '⅜', '⅝', '⅞', 'Ω', 'Æ',
        'Ð', 'ª', 'Ħ', '\0', 'Ĳ', 'Ŀ', 'Ł', 'Ø', 'Œ', 'º', 'Þ', 'Ŧ', 'Ŋ', 'ŉ', 'ĸ', 'æ', 'đ', 'ð',
        'ħ', 'ı', 'ĳ', 'ŀ', 'ł', 'ø', 'œ', 'ß', 'þ', 'ŧ', 'ŋ', '\u{00ad}',
    ];

    /// The aligned accent tables from the C# reader: lead byte, the composed
    /// characters, and the ASCII base letters in the same order.
    const ACCENTS: &[(u8, &str, &str)] = &[
        (0xc1, "ÀÈÌÒÙàèìòù", "AEIOUaeiou"),
        (
            0xc2,
            "ÁĆÉÍĹŃÓŔŚÚÝŹáćéģíĺńóŕśúýź",
            "ACEILNORSUYZacegilnorsuyz",
        ),
        (0xc3, "ÂĈÊĜĤÎĴÔŜÛŴŶâĉêĝĥĵôŝûŵŷî", "ACEGHIJOSUWYaceghjosuwyi"),
        (0xc4, "ÃĨÑÕŨãĩñõũ", "AINOUainou"),
        (0xc5, "ĀĒĪŌŪāēīōū", "AEIOUaeiou"),
        (0xc6, "ĂĞŬăğŭ", "AGUagu"),
        (0xc7, "ĊĖĠİŻċėġıż", "CEGIZcegiz"),
        (0xc8, "ÄËÏÖÜŸäëïöüÿ", "AEIOUYaeiouy"),
        (0xca, "ÅŮåů", "AUau"),
        (0xcb, "ÇĢĶĻŅŖŞŢçķļņŗşţ", "CGKLNRSTcklnrst"),
        (0xcd, "ŐŰőű", "OUou"),
        (0xce, "ĄĘĮŲąęįų", "AEIUaeiu"),
        (0xcf, "ČĎĚĽŇŘŠŤŽčďěľňřšťž", "CDELNRSTZcdelnrstz"),
    ];

    /// The C# name of a teletext colour code.
    fn color_name(code: u8) -> Option<&'static str> {
        TELETEXT_COLORS.get(usize::from(code)).copied()
    }

    /// The nearest teletext colour for a name or six-digit hex value.
    ///
    /// This follows the C# `GetNearestColorCode` thresholds: a hex value has
    /// to be within 130 of every corner of its cube to snap, and names match
    /// the eight teletext colours exactly.
    fn color_code(color: &str) -> Option<u8> {
        let color = color.trim().trim_start_matches('#').to_ascii_lowercase();
        match color.as_str() {
            "black" | "000000" => return Some(0x00),
            "red" | "ff0000" => return Some(0x01),
            "green" | "00ff00" => return Some(0x02),
            "yellow" | "ffff00" => return Some(0x03),
            "blue" | "0000ff" => return Some(0x04),
            "magenta" | "ff00ff" => return Some(0x05),
            "cyan" | "00ffff" => return Some(0x06),
            "white" | "ffffff" => return Some(0x07),
            _ => {}
        }
        if color.len() != 6 || !color.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let parse = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&color[range], 16).unwrap_or_default()
        };
        let (r, g, b) = (parse(0..2), parse(2..4), parse(4..6));
        const LOW: u8 = 130;
        let high = 255 - LOW;
        if r < LOW && g < LOW && b < LOW {
            return Some(0x00);
        }
        if r > high && g < LOW && b < LOW {
            return Some(0x01);
        }
        if r < LOW && g > high && b < LOW {
            return Some(0x02);
        }
        if r > high && g > high && b < LOW {
            return Some(0x03);
        }
        if r < LOW && g < LOW && b > high {
            return Some(0x04);
        }
        if r > high && g < LOW && b > high {
            return Some(0x05);
        }
        if r < LOW && g > high && b > high {
            return Some(0x06);
        }
        if r > high && g > high && b > high {
            return Some(0x07);
        }
        None
    }

    /// Decode one ISO 6937 field. `index` advances past a combining pair.
    fn decode_6937(field: &[u8], index: &mut usize) -> String {
        let byte = field[*index];
        if let Some((_, character)) = Self::SPECIAL_6937.iter().find(|(code, _)| *code == byte) {
            return character.to_string();
        }
        if (0xc1..=0xcf).contains(&byte) {
            let Some(next) = field.get(*index + 1).copied() else {
                return String::new();
            };
            if !next.is_ascii_alphanumeric() {
                return String::new();
            }
            if let Some((_, originals, bases)) =
                Self::ACCENTS.iter().find(|(code, _, _)| *code == byte)
                && let Some(position) = bases.chars().position(|base| base == char::from(next))
                && let Some(composed) = originals.chars().nth(position)
            {
                *index += 1;
                return composed.to_string();
            }
            return String::new();
        }
        if byte < 0xa0 {
            return char::from(byte).to_string();
        }
        let character = Self::BASE_6937[usize::from(byte - 0xa0)];
        if character == '\0' {
            String::new()
        } else {
            character.to_string()
        }
    }

    /// Encode one character in ISO/IEC 6937, with the C# teletext overrides.
    fn encode_6937(character: char) -> Option<Vec<u8>> {
        if character.is_ascii() {
            if (' '..='~').contains(&character) {
                return Some(vec![character as u8]);
            }
            return None;
        }
        if character == 'Đ' {
            return Some(vec![0xe2]);
        }
        // The C# writer maps an en dash to the 0D0h code, which ISO 6937 and
        // the C# reader define as an em dash, so it reads back as an em dash.
        if character == '–' {
            return Some(vec![0xd0]);
        }
        if let Some((code, _)) = Self::SPECIAL_6937
            .iter()
            .find(|(_, known)| *known == character)
        {
            return Some(vec![*code]);
        }
        for (accent, originals, bases) in Self::ACCENTS {
            if let Some(position) = originals.chars().position(|known| known == character)
                && let Some(base) = bases.chars().nth(position)
                && base.is_ascii()
            {
                return Some(vec![*accent, base as u8]);
            }
        }
        for (position, known) in Self::BASE_6937.iter().enumerate() {
            if *known == character && *known != '\0' {
                return Some(vec![0xa0 + position as u8]);
            }
        }
        None
    }

    /// Decode one character in the selected character table.
    fn decode_character(field: &[u8], index: &mut usize, table: &str) -> String {
        let byte = field[*index];
        let table = match table {
            "00" => return Self::decode_6937(field, index),
            "01" => &ISO_8859_5,
            "02" => &ISO_8859_6,
            "03" => &ISO_8859_7,
            "04" => &ISO_8859_8,
            _ => return String::new(),
        };
        let source = [byte];
        let (decoded, _, _) = table.decode(&source);
        decoded.into_owned()
    }

    /// Encode one character in the selected character table.
    fn encode_character(character: char, table: &str) -> Option<Vec<u8>> {
        match table {
            "00" => Self::encode_6937(character),
            "01" | "02" | "03" | "04" => {
                let encoding = match table {
                    "01" => &ISO_8859_5,
                    "02" => &ISO_8859_6,
                    "03" => &ISO_8859_7,
                    _ => &ISO_8859_8,
                };
                let mut buffer = [0u8; 4];
                let encoded = character.encode_utf8(&mut buffer);
                let (bytes, _, had_errors) = encoding.encode(encoded);
                if had_errors {
                    None
                } else {
                    Some(bytes.into_owned())
                }
            }
            _ => None,
        }
    }

    /// True when a text field uses a teletext colour code.
    fn has_color_codes(bytes: &[u8]) -> bool {
        let mut index = HEADER_LEN;
        while index + BLOCK_LEN <= bytes.len() {
            let block = &bytes[index..index + BLOCK_LEN];
            if block[3] != USER_DATA_BLOCK
                && block[15] == 0
                && block[16..].iter().any(|byte| (0x01..=0x07).contains(byte))
            {
                return true;
            }
            index += BLOCK_LEN;
        }
        false
    }

    /// Decode a 112-byte text field.
    ///
    /// `closed` enables the teletext colour codes; `open` enables the
    /// italics/underline/box codes. The C# reader makes the same distinction
    /// from the display-standard code and the presence of colour codes.
    fn decode_text_field(field: &[u8], table: &str, closed: bool, open: bool) -> String {
        let mut text = String::new();
        let mut index = 0;
        let mut font_open = false;
        let mut italic = false;
        let mut underline = false;
        let mut boxed = false;
        let mut last_was_newline = false;

        while index < field.len() {
            let byte = field[index];
            match byte {
                0x00..=0x07 if closed => {
                    let name = Self::color_name(byte);
                    Self::push_color(&mut text, name, &mut font_open);
                }
                0x00..=0x1f => {}
                0x20..=0x7f => {
                    index = Self::push_decoded(&mut text, field, index, table);
                    last_was_newline = false;
                }
                0x80..=0x85 if open => match byte {
                    0x80 => {
                        text.push_str("<i>");
                        italic = true;
                    }
                    0x81 => {
                        text.push_str("</i>");
                        italic = false;
                    }
                    0x82 => {
                        text.push_str("<u>");
                        underline = true;
                    }
                    0x83 => {
                        text.push_str("</u>");
                        underline = false;
                    }
                    0x84 => {
                        text.push_str("<box>");
                        boxed = true;
                    }
                    _ => {
                        text.push_str("</box>");
                        boxed = false;
                    }
                },
                0x80..=0x85 => {}
                0x8a => {
                    if !last_was_newline {
                        Self::close_font(&mut text, &mut font_open);
                        text.push('\n');
                        last_was_newline = true;
                    }
                }
                0x8f => {}
                0xa0..=0xff => {
                    index = Self::push_decoded(&mut text, field, index, table);
                    last_was_newline = false;
                }
                _ => {}
            }
            index += 1;
        }

        Self::close_font(&mut text, &mut font_open);
        if italic {
            text.push_str("</i>");
        }
        if underline {
            text.push_str("</u>");
        }
        if boxed {
            text.push_str("</box>");
        }
        text.trim().to_string()
    }

    /// Close an open teletext colour tag.
    fn close_font(text: &mut String, font_open: &mut bool) {
        if *font_open {
            text.push_str("</font>");
            *font_open = false;
        }
    }

    /// Apply a teletext colour code, closing the previous colour first.
    ///
    /// This follows the C# `CloseFontTagIfNewColor` spacing: a tag that follows
    /// text directly gets one space in front of it, and closing a tag before
    /// more text on the same line leaves one space after it. Without that,
    /// files written by Subtitle Edit (which drops the source space around a
    /// colour tag) would run the words together when read here.
    fn push_color(text: &mut String, name: Option<&'static str>, font_open: &mut bool) {
        let name = name.filter(|name| *name != "White");
        if *font_open {
            if text.trim_end_matches(' ').ends_with('\n') {
                let length = text.trim_end().len();
                text.truncate(length);
                text.push_str("</font>\n");
            } else if text.ends_with(' ') {
                let length = text.trim_end_matches(' ').len();
                text.truncate(length);
                text.push_str("</font> ");
            } else {
                text.push_str("</font> ");
            }
            *font_open = false;
        } else if name.is_some()
            && !text.is_empty()
            && !text.ends_with(' ')
            && !text.ends_with('\n')
        {
            text.push(' ');
        }

        let Some(name) = name else {
            return;
        };
        text.push_str("<font color=\"");
        text.push_str(name);
        text.push_str("\">");
        *font_open = true;
    }

    /// Push one decoded character and return the next index. A combining pair
    /// consumes the following byte.
    fn push_decoded(text: &mut String, field: &[u8], index: usize, table: &str) -> usize {
        let mut cursor = index;
        let decoded = Self::decode_character(field, &mut cursor, table);
        text.push_str(&decoded);
        cursor
    }

    /// The alignment tag the C# reader puts in front of the first block.
    fn alignment_tag(vertical_position: u8, justification: u8, rows: usize) -> Option<String> {
        let band = if vertical_position < 3 {
            2
        } else if usize::from(vertical_position) <= rows / 2 + 1 {
            1
        } else {
            0
        };
        let position = match (band, justification) {
            (2, 1) => 7,
            (2, 3) => 9,
            (2, _) => 8,
            (1, 1) => 4,
            (1, 3) => 6,
            (1, _) => 5,
            (0, 1) => 1,
            (0, 3) => 3,
            _ => return None,
        };
        Some(format!("{{\\an{position}}}"))
    }

    /// Split a leading `{...}` override block from a cue's text.
    ///
    /// The C# writer drops any override block shorter than ten characters,
    /// not only the `{\anN}` tag, so no ASSA control text ends up in an STL
    /// text field. The alignment is returned when the block carries one.
    fn take_alignment(text: &str) -> (Option<u8>, &str) {
        if let Some(rest) = text.strip_prefix('{')
            && let Some(end) = rest.find('}')
            && end < 10
        {
            let alignment = rest[..end]
                .strip_prefix("\\an")
                .filter(|digits| digits.len() == 1)
                .and_then(|digits| digits.parse::<u8>().ok())
                .filter(|number| (1..=9).contains(number));
            return (alignment, &rest[end + 1..]);
        }
        (None, text)
    }

    /// Convert total milliseconds to the four time bytes of a TTI block.
    fn write_timecode(total_milliseconds: f64, frame_rate: f64) -> Result<[u8; 4], ()> {
        let total = total_milliseconds.max(0.0) as u64;
        let mut hours = total / 3_600_000;
        if hours > 99 {
            return Err(());
        }
        let mut minutes = (total / 60_000) % 60;
        let mut seconds = (total / 1_000) % 60;
        let milliseconds = total % 1_000;
        let mut frames = (milliseconds as f64 / (1_000.0 / frame_rate)).round() as u32;
        if f64::from(frames) >= frame_rate {
            frames = 0;
            seconds += 1;
            if seconds >= 60 {
                seconds = 0;
                minutes += 1;
                if minutes >= 60 {
                    minutes = 0;
                    hours += 1;
                    // The last representable second must not wrap to 99:00:00.
                    if hours > 99 {
                        return Err(());
                    }
                }
            }
        }
        Ok([hours as u8, minutes as u8, seconds as u8, frames as u8])
    }

    /// Read a TTI time code through the crate's frame helper.
    fn read_timecode(bytes: &[u8], frame_rate: f64) -> TimeCode {
        let frames = f64::from(bytes[3]);
        let milliseconds = text::frames_to_milliseconds_max_999_at(frames, frame_rate);
        TimeCode::new(
            f64::from(bytes[0]) * 3_600_000.0
                + f64::from(bytes[1]) * 60_000.0
                + f64::from(bytes[2]) * 1_000.0
                + milliseconds,
        )
    }

    /// True when a line contains a `<font ...>` tag the writer can map to a
    /// teletext colour.
    fn font_color_from_tag(tag: &str) -> Option<u8> {
        let lower = tag.to_ascii_lowercase();
        let start = lower.find("color=")?;
        let rest = tag[start + "color=".len()..].trim_start();
        let value = if let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let end = rest[1..].find(quote)?;
            &rest[1..1 + end]
        } else {
            rest.split(|c: char| c.is_whitespace() || c == '>').next()?
        };
        Self::color_code(value)
    }

    /// True when the text after `index` starts with a font tag (one optional
    /// space is skipped, like the C# writer's look-ahead).
    fn followed_by_font(text: &str, index: usize) -> bool {
        let rest = &text[index..];
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        rest.to_ascii_lowercase().starts_with("<font")
    }

    /// Encode one cue's text into the 112-byte fields of its TTI chain.
    fn encode_text(
        text: &str,
        table: &str,
        teletext: bool,
        cue: usize,
        options: &EbuStlTeletextOptions,
    ) -> Result<Vec<[u8; TEXT_LEN]>, FormatError> {
        if table != "00" && !matches!(table, "01" | "02" | "03" | "04") {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} uses character table {table}, which this writer does not implement",
                cue + 1
            )));
        }
        EbuTextEncoder::new(text, table, teletext, cue, *options).encode()
    }

    /// Split encoded text into 112-byte fields without splitting a combining
    /// accent from its base letter.
    fn split_fields(bytes: &[u8]) -> Result<Vec<[u8; TEXT_LEN]>, FormatError> {
        let mut fields = Vec::new();
        let mut offset = 0;
        while offset < bytes.len() {
            let mut end = (offset + TEXT_LEN).min(bytes.len());
            if end < bytes.len() && (0xc1..=0xcf).contains(&bytes[end - 1]) {
                end -= 1;
            }
            if end == offset {
                return Err(FormatError::SerializeFailed(
                    "a combining accent cannot start a TTI block".to_string(),
                ));
            }
            let mut field = [PADDING; TEXT_LEN];
            field[..end - offset].copy_from_slice(&bytes[offset..end]);
            fields.push(field);
            offset = end;
        }
        if fields.is_empty() {
            fields.push([PADDING; TEXT_LEN]);
        }
        Ok(fields)
    }
}

/// The state used while one cue's editor markup becomes TTI bytes.
///
/// The colour state lives here because it crosses line boundaries: a colour
/// opened on one line is repeated at the start of the next one.
struct EbuTextEncoder<'text, 'table> {
    text: &'text str,
    table: &'table str,
    cue: usize,
    teletext: bool,
    options: EbuStlTeletextOptions,
    bytes: Vec<u8>,
    last_color: Option<u8>,
    last_was_end_color: bool,
    last_was_start_color: bool,
}

impl<'text, 'table> EbuTextEncoder<'text, 'table> {
    fn new(
        text: &'text str,
        table: &'table str,
        teletext: bool,
        cue: usize,
        options: EbuStlTeletextOptions,
    ) -> Self {
        Self {
            text,
            table,
            cue,
            teletext,
            options,
            bytes: Vec::new(),
            last_color: None,
            last_was_end_color: false,
            last_was_start_color: false,
        }
    }

    /// Encode the cue and split the bytes into TTI fields.
    ///
    /// The teletext start-of-text codes go in front of the first line and the
    /// box end codes after the last one, exactly where the C# writer puts
    /// them (before `EncodeText` splits the field at 112 bytes), so the
    /// sequences can straddle a block boundary like the C# overflow does.
    fn encode(mut self) -> Result<Vec<[u8; TEXT_LEN]>, FormatError> {
        if self.teletext {
            self.bytes.extend_from_slice(self.start_sequence());
        }
        let normalized = Self::normalize(self.text);
        let lines = text::split_lines(&normalized);
        for (index, line) in lines.iter().enumerate() {
            self.encode_line(index, line)?;
        }
        if self.teletext && self.options.use_box {
            self.bytes.extend_from_slice(&[0x0a, 0x0a]); // 0a==end box
        }
        EbuStl::split_fields(&self.bytes)
    }

    /// The start-of-text control codes the C# writer prepends to a teletext
    /// cue (`DisplayStandardCode != "0"`): `0Dh` is double height, `0Bh`
    /// starts a box.
    fn start_sequence(&self) -> &'static [u8] {
        match (self.options.use_box, self.options.use_double_height) {
            (true, true) => &[0x0d, 0x0b, 0x0b],
            (true, false) => &[0x0b, 0x0b],
            (false, true) => &[0x0d],
            (false, false) => &[],
        }
    }

    /// The line-break control codes for a teletext cue, ported from the C#
    /// `EncodeText` newline selection (open subtitling never reaches this:
    /// its `DSC=0` forces a single `8Ah` in `start_line`). The box-only case
    /// runs two `8Ah` CR/LFs - the C# `EbuStlNewLineRows` setting at its
    /// default of two, which this port does not expose.
    fn newline_sequence(&self) -> &'static [u8] {
        match (self.options.use_box, self.options.use_double_height) {
            // 0a==end box, 0d==double height, 0b==start box
            (true, true) => &[0x0a, 0x0a, 0x8a, 0x8a, 0x0d, 0x0b, 0x0b],
            // end box, two CR/LFs, start box
            (true, false) => &[0x0a, 0x0a, 0x8a, 0x8a, 0x0b, 0x0b],
            (false, true) => &[0x8a, 0x8a, 0x0d, 0x0d],
            (false, false) => &[0x8a, 0x8a],
        }
    }

    /// Apply the substitutions required by the character tables.
    fn normalize(text: &str) -> String {
        let mut normalized = text.to_string();
        for (from, to) in [
            ("…", "..."),
            ("♫", "♪"),
            ("„", "\""),
            ("‚", "'"),
            ("’", "'"),
            (" </font>", "</font> "),
        ] {
            normalized = normalized.replace(from, to);
        }
        normalized
    }

    /// Encode one logical line of the cue.
    fn encode_line(&mut self, line_index: usize, line: &str) -> Result<(), FormatError> {
        if line_index > 0 {
            self.start_line();
        }
        let mut index = 0;
        while index < line.len() {
            let rest = &line[index..];
            if rest.starts_with('<')
                && let Some(end) = rest.find('>')
            {
                self.encode_tag(line, index, end, &rest[..=end]);
                index += end + 1;
                continue;
            }
            let character = rest.chars().next().expect("a character remains");
            if self.skip_color_space(character) {
                index += 1;
                continue;
            }
            self.last_was_end_color = false;
            self.last_was_start_color = false;
            if self.encode_combining_pair(rest, character, &mut index) {
                continue;
            }
            let encoded = EbuStl::encode_character(character, self.table).ok_or_else(|| {
                FormatError::SerializeFailed(format!(
                    "cue {} contains {character:?}, which character table {} cannot write",
                    self.cue + 1,
                    self.table
                ))
            })?;
            self.bytes.extend_from_slice(&encoded);
            index += character.len_utf8();
        }
        Ok(())
    }

    /// Start another line, retaining the active teletext colour.
    ///
    /// A teletext header breaks the line with the options' sequence (the C#
    /// `EncodeText` newline, default `[8Ah 8Ah]`); open subtitling always
    /// uses the single `8Ah` the C# `DSC=0` override forces.
    fn start_line(&mut self) {
        if self.teletext {
            let newline = self.newline_sequence();
            self.bytes.extend_from_slice(newline);
            if let Some(color) = self.last_color {
                self.bytes.push(color);
            }
        } else {
            self.bytes.push(0x8a);
        }
    }

    /// Encode one markup tag or discard it when the target cannot carry it.
    fn encode_tag(&mut self, line: &str, index: usize, end: usize, tag: &str) {
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("<font") {
            self.encode_font_start(tag);
        } else if lower == "</font>" {
            self.encode_font_end(line, index, end);
        } else {
            self.encode_inline_tag(&lower);
        }
    }

    /// Encode the start of a teletext colour span.
    fn encode_font_start(&mut self, tag: &str) {
        if !self.teletext {
            return;
        }
        if self.bytes.last() == Some(&0x20) {
            self.bytes.pop();
        }
        if let Some(color) = EbuStl::font_color_from_tag(tag) {
            self.bytes.push(color);
            self.last_color = if color == 0x07 { None } else { Some(color) };
        }
        self.last_was_start_color = true;
    }

    /// Encode the end of a teletext colour span.
    fn encode_font_end(&mut self, line: &str, index: usize, end: usize) {
        self.last_color = None;
        if !self.teletext {
            return;
        }
        let after = index + end + 1;
        if after + 1 < line.len() && !EbuStl::followed_by_font(line, after) {
            self.bytes.push(0x07);
        }
        self.last_was_end_color = true;
    }

    /// Encode the open-subtitling style controls.
    fn encode_inline_tag(&mut self, lower: &str) {
        if self.teletext {
            return;
        }
        let code = match lower {
            "<i>" => 0x80,
            "</i>" => 0x81,
            "<u>" => 0x82,
            "</u>" => 0x83,
            "<box>" => 0x84,
            "</box>" => 0x85,
            _ => return,
        };
        self.bytes.push(code);
    }

    /// Drop the source space that followed a teletext colour tag.
    fn skip_color_space(&self, character: char) -> bool {
        self.teletext && character == ' ' && (self.last_was_end_color || self.last_was_start_color)
    }

    /// Encode the dotless i and circumflex pair as the C# writer does.
    fn encode_combining_pair(&mut self, rest: &str, character: char, index: &mut usize) -> bool {
        if character != 'ı' || !rest.starts_with("ı̂") {
            return false;
        }
        self.bytes.extend_from_slice(&[0xc3, b'i']);
        *index += 'ı'.len_utf8() + '̂'.len_utf8();
        true
    }
}

/// A parsed GSI block.
///
/// The whole block is kept as bytes so a load/save round trip preserves the
/// metadata the Rust model has no fields for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EbuHeader {
    bytes: [u8; HEADER_LEN],
}

impl EbuHeader {
    /// Parse the first 1,024 bytes of a file.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let header: [u8; HEADER_LEN] = bytes.get(..HEADER_LEN)?.try_into().ok()?;
        Some(Self { bytes: header })
    }

    /// Recover the header from [`Subtitle::header`].
    pub fn from_subtitle_header(header: &str) -> Option<Self> {
        let mut bytes = [0u8; HEADER_LEN];
        let mut count = 0;
        for character in header.chars() {
            if u32::from(character) > 0xff || count == HEADER_LEN {
                return None;
            }
            bytes[count] = u32::from(character) as u8;
            count += 1;
        }
        if count != HEADER_LEN {
            return None;
        }
        Some(Self { bytes })
    }

    /// The default header the C# writer starts from.
    pub fn default_header() -> Self {
        let mut bytes = [b' '; HEADER_LEN];
        let mut put = |offset: usize, text: &str| {
            bytes[offset..offset + text.len()].copy_from_slice(text.as_bytes());
        };
        put(0, "437");
        put(3, "STL25.01");
        put(11, "0");
        put(12, "00");
        put(14, "00");
        put(16, "No Title");
        put(208, "0");
        put(224, "000000");
        put(230, "000000");
        put(236, "01");
        put(238, "00000");
        put(243, "00000");
        put(248, "001");
        put(251, "40");
        put(253, "23");
        put(255, "1");
        put(256, "00000000");
        put(264, "00000000");
        put(272, "1");
        put(273, "1");
        put(274, "USA");
        Self { bytes }
    }

    /// The raw bytes of the block.
    pub fn as_bytes(&self) -> &[u8; HEADER_LEN] {
        &self.bytes
    }

    /// The header as a 1,024-character string, one byte per character.
    pub fn to_subtitle_header(&self) -> String {
        self.bytes.iter().map(|byte| char::from(*byte)).collect()
    }

    fn text(&self, range: std::ops::Range<usize>) -> String {
        String::from_utf8_lossy(&self.bytes[range]).into_owned()
    }

    /// The three-digit code page number.
    pub fn code_page_number(&self) -> String {
        self.text(0..3)
    }

    /// The eight-character disk format code, e.g. `STL25.01`.
    pub fn disk_format_code(&self) -> String {
        self.text(3..11)
    }

    /// The display standard code: `0` open, `1` teletext level 1, `2` level 2.
    pub fn display_standard_code(&self) -> char {
        char::from(self.bytes[11])
    }

    /// The two-digit character table number.
    pub fn character_code_table(&self) -> String {
        self.text(12..14)
    }

    /// The two-character language code.
    pub fn language_code(&self) -> String {
        self.text(14..16)
    }

    /// The maximum number of displayable rows.
    pub fn maximum_rows(&self) -> usize {
        self.text(253..255).parse().unwrap_or(23)
    }

    /// The number of rows a vertical position counts against, matching
    /// `GetDisplayRowCount`: 23 for teletext, 15 for `DSC=0` with `MNR=02`,
    /// otherwise the header's row count when it is above one.
    pub fn display_row_count(&self) -> usize {
        if matches!(self.display_standard_code(), '1' | '2') {
            return 23;
        }
        let rows = self.text(253..255);
        if self.display_standard_code() == '0' && rows == "02" {
            return 15;
        }
        rows.parse().ok().filter(|rows| *rows > 1).unwrap_or(23)
    }

    /// The frame rate the disk format code names. The C# code uses whole
    /// rates (29 rather than 29.97), and so does this port.
    pub fn frame_rate(&self) -> f64 {
        let code = self.disk_format_code();
        match code.get(3..5) {
            Some("23") => 23.0,
            Some("24") => 24.0,
            Some("25") => 25.0,
            Some("29") => 29.0,
            Some("30") => 30.0,
            Some("35") => 35.0,
            Some("48") => 48.0,
            Some("50") => 50.0,
            Some("60") => 60.0,
            _ => 30.0,
        }
    }

    /// True when this is a teletext header.
    pub fn is_teletext(&self) -> bool {
        matches!(self.display_standard_code(), '1' | '2')
    }

    /// True when the disk format code is present.
    pub fn is_valid(&self) -> bool {
        self.bytes[3..6] == *b"STL"
    }

    fn set_field(&mut self, offset: usize, value: &str) -> bool {
        if !value.is_empty() && offset + value.len() <= HEADER_LEN {
            self.bytes[offset..offset + value.len()].copy_from_slice(value.as_bytes());
            true
        } else {
            false
        }
    }

    fn set_counts(&mut self, blocks: usize, subtitles: usize) -> Result<(), FormatError> {
        let blocks = format!("{blocks:05}");
        let subtitles = format!("{subtitles:05}");
        if blocks.len() != 5 || subtitles.len() != 5 {
            return Err(FormatError::SerializeFailed(
                "EBU STL stores at most 99,999 TTI blocks and subtitles".to_string(),
            ));
        }
        self.set_field(238, &blocks);
        self.set_field(243, &subtitles);
        self.set_field(248, "001");
        Ok(())
    }

    fn set_first_in_cue(&mut self, bytes: [u8; 4]) {
        let text = format!(
            "{:02}{:02}{:02}{:02}",
            bytes[0], bytes[1], bytes[2], bytes[3]
        );
        self.set_field(264, &text);
    }

    fn set_dates(&mut self, date: &str) {
        self.set_field(224, date);
        self.set_field(230, date);
    }
}

impl BinarySubtitleFormat for EbuStl {
    fn extension(&self) -> &str {
        "stl"
    }

    fn name(&self) -> &str {
        "EBU STL"
    }

    fn is_mine_bytes(&self, bytes: &[u8], file_name: &str) -> bool {
        if bytes.len() < HEADER_LEN {
            return false;
        }
        let Some(header) = EbuHeader::parse(bytes) else {
            return false;
        };
        if !header.is_valid() {
            return false;
        }
        let code = header.disk_format_code();
        let rate = [
            "STL23", "STL24", "STL25", "STL29", "STL30", "STL35", "STL48", "STL50", "STL60",
        ]
        .iter()
        .any(|prefix| code.starts_with(prefix));
        let code_page = header.code_page_number();
        let fallback = "012 ".contains(header.display_standard_code())
            && ["437", "850", "860", "863", "865"].contains(&code_page.as_str());
        if !(rate || fallback) {
            return false;
        }
        // C# IsMine rejects a 1,024-byte header-only file (it requires at least
        // one TTI block). Keep detection faithful to that lower bound.
        let size_ok = (HEADER_LEN + BLOCK_LEN..2_048_000).contains(&bytes.len());
        let integer_code_page = !code_page.is_empty()
            && code_page
                .chars()
                .all(|character| character.is_ascii_digit());
        size_ok && (integer_code_page || file_name.to_ascii_lowercase().ends_with(".stl"))
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let header = EbuHeader::parse(bytes).ok_or_else(|| {
            FormatError::LoadFailed("the file is shorter than its 1,024-byte GSI block".to_string())
        })?;
        if !header.is_valid() {
            return Err(FormatError::LoadFailed(
                "the GSI disk format code is missing".to_string(),
            ));
        }
        if header.language_code() == LANGUAGE_CODE_CHINESE {
            return Err(FormatError::LoadFailed(
                "Chinese EBU STL text is 16-bit Unicode, which this reader does not implement"
                    .to_string(),
            ));
        }
        subtitle.paragraphs.clear();
        subtitle.header = header.to_subtitle_header();

        let table = header.character_code_table();
        let teletext = header.is_teletext();
        // Open subtitling (DSC=0) is read without colour codes unless the file
        // contains them anyway - some tools stamp teletext-coded text as open.
        let closed = header.display_standard_code() != '0' || Self::has_color_codes(bytes);
        let open = !teletext;
        // The C# reader derives the alignment band from the MNR field itself,
        // not from the display row count the writer uses for placement.
        let rows = header.maximum_rows();
        let frame_rate = header.frame_rate();
        let mut previous_extension = LAST_BLOCK;
        let mut index = HEADER_LEN;

        while index + BLOCK_LEN <= bytes.len() {
            let block = &bytes[index..index + BLOCK_LEN];
            let extension = block[3];
            if extension != USER_DATA_BLOCK {
                let text = Self::decode_text_field(&block[16..], &table, closed, open);
                let start = Self::read_timecode(&block[5..9], frame_rate);
                let end = Self::read_timecode(&block[9..13], frame_rate);
                let continuation = previous_extension != LAST_BLOCK;
                if continuation {
                    if let Some(last) = subtitle.paragraphs.last_mut() {
                        last.text.push_str(&text);
                    }
                } else {
                    let tag = Self::alignment_tag(block[13], block[14], rows);
                    let text = match tag {
                        Some(tag) => format!("{tag}{text}"),
                        None => text,
                    };
                    let mut paragraph = Paragraph::new(1, text, start, end);
                    paragraph.margin_v = block[13].to_string();
                    if start.total_milliseconds().abs() < 0.01
                        && end.total_milliseconds().abs() < 0.01
                    {
                        paragraph.start_time = TimeCode::new(TimeCode::MAX_TIME);
                        paragraph.end_time = TimeCode::new(TimeCode::MAX_TIME);
                    }
                    subtitle.paragraphs.push(paragraph);
                }
                previous_extension = extension;
            }
            index += BLOCK_LEN;
        }

        subtitle
            .paragraphs
            .retain(|paragraph| !paragraph.text.is_empty());
        for (number, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = i32::try_from(number + 1).unwrap_or(i32::MAX);
        }
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        self.write(subtitle, &EbuStlTeletextOptions::default())
    }
}

impl EbuStl {
    /// Write `subtitle` as EBU STL bytes with the given teletext box and
    /// double-height control-code options.
    ///
    /// [`BinarySubtitleFormat::to_bytes`] delegates to this method with
    /// [`EbuStlTeletextOptions::default()`] (both options off), so plain
    /// writes stay byte-identical to earlier releases. With the options
    /// enabled for a teletext header (`DSC=1`/`2`) the writer emits the same
    /// start-of-text, line-break and box-end sequences as the C# `Ebu`
    /// writer; an open-subtitling header (`DSC=0`) ignores the options exactly
    /// as C# does.
    pub fn to_bytes_with_options(
        &self,
        subtitle: &Subtitle,
        options: &EbuStlTeletextOptions,
    ) -> Result<Vec<u8>, FormatError> {
        self.write(subtitle, options)
    }

    /// The writer behind [`BinarySubtitleFormat::to_bytes`] and
    /// [`EbuStl::to_bytes_with_options`].
    fn write(
        &self,
        subtitle: &Subtitle,
        options: &EbuStlTeletextOptions,
    ) -> Result<Vec<u8>, FormatError> {
        if subtitle.paragraphs.len() > 99_999 {
            return Err(FormatError::SerializeFailed(
                "EBU STL stores at most 99,999 subtitles".to_string(),
            ));
        }
        let saved_header =
            EbuHeader::from_subtitle_header(&subtitle.header).filter(EbuHeader::is_valid);
        // Only a header read from an STL file makes MarginV a teletext row.
        // Other formats put their own meaning in it (ASSA pixel margins).
        let teletext_row_source = saved_header.is_some();
        let mut header =
            match saved_header {
                Some(header) => header,
                None => {
                    let mut header = EbuHeader::default_header();
                    // Colours only exist as teletext control codes. A fresh header
                    // for coloured text has to say teletext or every colour is lost.
                    if subtitle.paragraphs.iter().any(|paragraph| {
                        paragraph.text.to_ascii_lowercase().contains("<font color")
                    }) {
                        header.set_field(11, "1");
                    }
                    header
                }
            };
        if header.language_code() == LANGUAGE_CODE_CHINESE {
            return Err(FormatError::SerializeFailed(
                "Chinese EBU STL text is 16-bit Unicode, which this writer does not implement"
                    .to_string(),
            ));
        }
        header.set_dates(&utc_date_yymmdd());

        let table = header.character_code_table();
        let teletext = header.is_teletext();
        let rows = header.display_row_count();
        let frame_rate = header.frame_rate();
        let mut blocks: Vec<[u8; BLOCK_LEN]> = Vec::new();
        let mut first_in_cue = [0u8; 4];

        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let (alignment, text) = Self::take_alignment(&paragraph.text);
            let text = text.trim();
            let fields = Self::encode_text(text, &table, teletext, index, options)?;
            let (vertical_position, justification) = Self::position_for(
                paragraph,
                alignment,
                rows,
                teletext,
                teletext_row_source,
                text,
            );
            let start = if paragraph.start_time.is_max_time() {
                [0, 0, 0, 0]
            } else {
                Self::write_timecode(paragraph.start_time.total_milliseconds(), frame_rate)
                    .map_err(|()| {
                        FormatError::SerializeFailed(format!(
                            "cue {} starts after 99:59:59",
                            index + 1
                        ))
                    })?
            };
            let end = if paragraph.end_time.is_max_time() {
                [0, 0, 0, 0]
            } else {
                Self::write_timecode(paragraph.end_time.total_milliseconds(), frame_rate).map_err(
                    |()| {
                        FormatError::SerializeFailed(format!(
                            "cue {} ends after 99:59:59",
                            index + 1
                        ))
                    },
                )?
            };
            if index == 0 && start != [0, 0, 0, 0] {
                first_in_cue = start;
            }

            for (field_index, field) in fields.iter().enumerate() {
                let mut block = [0u8; BLOCK_LEN];
                block[0] = 0;
                block[1..3].copy_from_slice(&(index as u16).to_le_bytes());
                block[3] = if field_index + 1 == fields.len() {
                    LAST_BLOCK
                } else if field_index == 0 {
                    0
                } else {
                    u8::try_from(field_index).unwrap_or(0xef).min(0xef)
                };
                block[4] = 0;
                block[5..9].copy_from_slice(&start);
                block[9..13].copy_from_slice(&end);
                block[13] = vertical_position;
                block[14] = justification;
                block[15] = 0;
                block[16..].copy_from_slice(field);
                blocks.push(block);
            }
        }

        header.set_counts(blocks.len(), subtitle.paragraphs.len())?;
        header.set_first_in_cue(first_in_cue);
        let mut bytes = Vec::with_capacity(HEADER_LEN + blocks.len() * BLOCK_LEN);
        bytes.extend_from_slice(header.as_bytes());
        for block in blocks {
            bytes.extend_from_slice(&block);
        }
        Ok(bytes)
    }
}

/// The current UTC date as YYMMDD, the format the GSI creation fields use.
fn utc_date_yymmdd() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let (year, month, day) = civil_from_days(days);
    format!("{:02}{month:02}{day:02}", year.rem_euclid(100))
}

/// Howard Hinnant's days-to-civil-date algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (year + i64::from(month <= 2), month, day)
}

impl EbuStl {
    /// The vertical position and justification code for a cue.
    fn position_for(
        paragraph: &Paragraph,
        alignment: Option<u8>,
        rows: usize,
        teletext: bool,
        teletext_row_source: bool,
        text: &str,
    ) -> (u8, u8) {
        let justification = match alignment {
            Some(1 | 4 | 7) => 1,
            Some(3 | 6 | 9) => 3,
            _ => 2,
        };
        let lines = text::split_lines(text).len().max(1);
        let line_breaks = lines.saturating_sub(1);
        let saved_position =
            paragraph.margin_v.parse::<usize>().ok().filter(|position| {
                teletext_row_source && teletext && (1..=rows).contains(position)
            });
        let position = if let Some(position) = saved_position {
            let extra = line_breaks * 2;
            if position + extra > rows {
                rows.saturating_sub(extra).max(1)
            } else {
                position
            }
        } else {
            match alignment {
                Some(7..=9) => {
                    if teletext {
                        1
                    } else {
                        0
                    }
                }
                Some(4..=6) => rows / 2,
                _ => rows.saturating_sub(2 + line_breaks * 2),
            }
        };
        (u8::try_from(position).unwrap_or(0), justification)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello, world!",
            TimeCode::new(1042.0),
            TimeCode::new(3042.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            2,
            "Line one\nLine two",
            TimeCode::new(4042.0),
            TimeCode::new(6042.0),
        ));
        subtitle
    }

    fn block(bytes: &[u8], index: usize) -> &[u8] {
        let offset = HEADER_LEN + index * BLOCK_LEN;
        &bytes[offset..offset + BLOCK_LEN]
    }

    #[test]
    fn the_default_header_is_a_valid_ebu_gsi_block() {
        let header = EbuHeader::default_header();
        assert_eq!(header.as_bytes().len(), HEADER_LEN);
        assert_eq!(header.code_page_number(), "437");
        assert_eq!(header.disk_format_code(), "STL25.01");
        assert_eq!(header.display_standard_code(), '0');
        assert_eq!(header.character_code_table(), "00");
        assert_eq!(header.frame_rate(), 25.0);
        assert_eq!(header.display_row_count(), 23);
    }

    #[test]
    fn the_written_file_has_a_gsi_header_and_one_tti_block_per_cue() {
        let bytes = EbuStl.to_bytes(&sample()).expect("the sample writes");
        assert_eq!(bytes.len(), HEADER_LEN + 2 * BLOCK_LEN);
        assert_eq!(&bytes[3..11], b"STL25.01");
        assert_eq!(&bytes[238..243], b"00002");
        assert_eq!(&bytes[243..248], b"00002");
        assert_eq!(&bytes[248..251], b"001");
        assert_eq!(&bytes[264..272], b"00000101");

        let first = block(&bytes, 0);
        assert_eq!(&first[1..3], &[0, 0]);
        assert_eq!(first[3], LAST_BLOCK);
        assert_eq!(&first[5..9], &[0, 0, 1, 1], "1,042 ms at 25 fps");
        assert_eq!(&first[9..13], &[0, 0, 3, 1], "3,042 ms at 25 fps");
        assert_eq!(first[14], 2);
        assert!(first[16..].starts_with(b"Hello, world!"));
        assert_eq!(
            first[16 + "Hello, world!".len()],
            PADDING,
            "the rest of the field is 8Fh"
        );
    }

    #[test]
    fn a_round_trip_keeps_text_timing_and_position() {
        let mut source = sample();
        source.header = {
            let mut header = EbuHeader::default_header();
            header.set_field(11, "1");
            header.to_subtitle_header()
        };
        source.paragraphs[0].margin_v = "6".to_string();
        source.paragraphs[1].text = "{\\an8}Top\nLine".to_string();
        let bytes = EbuStl.to_bytes(&source).expect("the sample writes");

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "sample.stl")
            .expect("the written bytes load");

        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].margin_v, "6");
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 1040.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 3040.0);
        assert_eq!(
            loaded.paragraphs[0].text, "{\\an5}Hello, world!",
            "a saved teletext row and centred justification read back"
        );
        assert_eq!(
            loaded.paragraphs[1].text, "{\\an8}Top\nLine",
            "top alignment and line breaks survive"
        );
    }

    #[test]
    fn the_header_round_trips_and_preserves_non_ascii_bytes() {
        let mut bytes = EbuStl.to_bytes(&sample()).expect("the sample writes");
        bytes[16] = 0x80;
        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "sample.stl")
            .expect("the header loads");
        assert_eq!(loaded.header.chars().count(), HEADER_LEN);
        assert_eq!(loaded.header.as_bytes()[16], 0xc2);
        let written = EbuStl.to_bytes(&loaded).expect("the loaded header writes");
        assert_eq!(written[16], 0x80);
    }

    #[test]
    fn iso_6937_special_characters_survive_a_round_trip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "© ™ ♪ € ‰ α Æ Œ ß ¾",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = EbuStl.to_bytes(&subtitle).expect("the sample writes");
        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "special.stl")
            .expect("the sample loads");
        assert_eq!(loaded.paragraphs[0].text, "© ™ ♪ € ‰ α Æ Œ ß ¾");
    }

    #[test]
    fn the_dash_code_is_an_em_dash_and_accepts_an_en_dash() {
        assert_eq!(EbuStl::decode_text_field(b"\xd0", "00", false, true), "—");
        let fields = EbuStl::encode_text("— –", "00", false, 0, &EbuStlTeletextOptions::default())
            .expect("both dashes encode");
        assert_eq!(&fields[0][..3], b"\xd0 \xd0");
    }

    #[test]
    fn combining_accents_decode_from_two_bytes_and_write_back() {
        let mut header = EbuHeader::default_header();
        let fields = EbuStl::encode_text(
            "Àé Ć ñ Ğ Č",
            "00",
            false,
            0,
            &EbuStlTeletextOptions::default(),
        )
        .expect("text encodes");
        header.set_counts(1, 1).expect("counts fit");
        let mut bytes = header.as_bytes().to_vec();
        let mut tti = [0u8; BLOCK_LEN];
        tti[3] = LAST_BLOCK;
        tti[13] = 21;
        tti[14] = 2;
        tti[16..].copy_from_slice(&fields[0]);
        bytes.extend_from_slice(&tti);

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "accents.stl")
            .expect("the sample loads");
        assert_eq!(loaded.paragraphs[0].text, "Àé Ć ñ Ğ Č");
    }

    #[test]
    fn italics_underline_and_box_tags_round_trip_for_open_subtitling() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "<i>italic</i> <u>under</u> <box>boxed</box>",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = EbuStl.to_bytes(&subtitle).expect("the sample writes");
        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "styles.stl")
            .expect("the sample loads");
        assert_eq!(
            loaded.paragraphs[0].text,
            "<i>italic</i> <u>under</u> <box>boxed</box>"
        );
    }

    #[test]
    fn teletext_colours_become_font_tags_and_write_back() {
        let mut subtitle = Subtitle::empty();
        subtitle.header = {
            let mut header = EbuHeader::default_header();
            header.set_field(11, "1");
            header.to_subtitle_header()
        };
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "plain <font color=\"Red\">red</font> plain",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = EbuStl.to_bytes(&subtitle).expect("the sample writes");
        assert_eq!(bytes[11], b'1');
        assert!(
            block(&bytes, 0)[16..].contains(&0x01),
            "the red teletext code is present"
        );

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "teletext.stl")
            .expect("the sample loads");
        assert!(
            loaded.paragraphs[0]
                .text
                .contains("<font color=\"Red\">red</font>")
        );
    }

    #[test]
    fn a_cue_longer_than_one_field_is_split_and_merged() {
        let text = "A".repeat(200);
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            text.clone(),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = EbuStl.to_bytes(&subtitle).expect("the long cue writes");
        assert_eq!(bytes.len(), HEADER_LEN + 2 * BLOCK_LEN);
        assert_eq!(block(&bytes, 0)[3], 0, "the first block continues");
        assert_eq!(block(&bytes, 1)[3], LAST_BLOCK);
        assert_eq!(&bytes[238..243], b"00002");

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "long.stl")
            .expect("the long cue loads");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, text);
    }

    #[test]
    fn a_combining_accent_is_not_split_across_blocks() {
        let text = format!("{}À", "A".repeat(111));
        let fields = EbuStl::encode_text(&text, "00", false, 0, &EbuStlTeletextOptions::default())
            .expect("text encodes");
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0][TEXT_LEN - 1], PADDING);
        assert_eq!(fields[1][0], 0xc1);
        assert_eq!(fields[1][1], b'A');
    }

    #[test]
    fn detection_accepts_ebu_and_rejects_avid() {
        let bytes = EbuStl.to_bytes(&sample()).expect("the sample writes");
        assert!(EbuStl.is_mine_bytes(&bytes, "sample.stl"));
        assert!(EbuStl.is_mine_bytes(&bytes, "sample.bin"));

        let mut avid = vec![0u8; HEADER_LEN];
        avid[0..3].copy_from_slice(b"850");
        assert!(!EbuStl.is_mine_bytes(&avid, "sample.stl"));
        assert!(
            !EbuStl.is_mine_bytes(b"1\n00:00:01,000 --> 00:00:02,000\nHi\n", "x.stl"),
            "text is not an EBU STL file"
        );
    }

    #[test]
    fn a_truncated_tail_and_user_data_blocks_are_ignored() {
        let mut bytes = EbuStl.to_bytes(&sample()).expect("the sample writes");
        let mut user_data = [0u8; BLOCK_LEN];
        user_data[3] = USER_DATA_BLOCK;
        bytes.extend_from_slice(&user_data);
        bytes.extend_from_slice(&[0xaa; 50]);

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "padded.stl")
            .expect("the padded file loads");
        assert_eq!(loaded.paragraphs.len(), 2);
    }

    #[test]
    fn a_short_file_is_refused_by_the_loader() {
        let mut loaded = Subtitle::empty();
        let error = EbuStl
            .load_subtitle_bytes(&mut loaded, b"short", "short.stl")
            .expect_err("a short file is not a subtitle");
        assert!(error.to_string().contains("1,024-byte"));
        assert!(!EbuStl.is_mine_bytes(b"short", "short.stl"));
    }

    #[test]
    fn an_empty_subtitle_writes_a_header_only_file_that_the_detector_rejects() {
        let bytes = EbuStl
            .to_bytes(&Subtitle::empty())
            .expect("an empty subtitle writes");
        assert_eq!(bytes.len(), HEADER_LEN);
        // C# IsMine requires at least one TTI block; a 1024-byte header-only
        // file is not detected as an EBU STL file.
        assert!(!EbuStl.is_mine_bytes(&bytes, "empty.stl"));
        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "empty.stl")
            .expect("the header still loads when read directly");
        assert!(loaded.paragraphs.is_empty());
        assert_eq!(&bytes[238..243], b"00000");
    }

    #[test]
    fn an_unsupported_character_is_refused_instead_of_becoming_a_question_mark() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "مرحبا",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let error = EbuStl.to_bytes(&subtitle).expect_err("Arabic is refused");
        assert!(
            error.to_string().contains("character table 00"),
            "the error names the table: {error}"
        );
    }

    #[test]
    fn a_rounded_frame_carries_through_minutes_and_hours() {
        assert_eq!(
            EbuStl::write_timecode(3_599_999.0, 25.0),
            Ok([1, 0, 0, 0]),
            "59:59.999 rounds up into the next hour, not back to 00:00"
        );
        assert_eq!(
            EbuStl::write_timecode(99.0 * 3_600_000.0 + 59.0 * 60_000.0 + 59_999.0, 25.0),
            Err(()),
            "a carry past 99 hours is refused instead of wrapping"
        );
    }

    #[test]
    fn the_frame_rate_comes_from_the_disk_format_code() {
        let mut header = EbuHeader::default_header();
        header.set_field(3, "STL30.01");
        assert_eq!(header.frame_rate(), 30.0);
        header.set_field(3, "STL24.01");
        assert_eq!(header.frame_rate(), 24.0);
        header.set_field(3, "STL99.01");
        assert_eq!(header.frame_rate(), 30.0);
    }

    #[test]
    fn the_teletext_row_and_justification_are_used_for_alignment() {
        let mut header = EbuHeader::default_header();
        header.set_field(11, "1");
        let rows = header.display_row_count();
        assert_eq!(rows, 23);
        assert_eq!(
            EbuStl::alignment_tag(22, 2, rows).as_deref(),
            None,
            "bottom centred has no tag, like the C# reader"
        );
        assert_eq!(
            EbuStl::alignment_tag(1, 1, rows).as_deref(),
            Some("{\\an7}")
        );
        assert_eq!(
            EbuStl::alignment_tag(5, 3, rows).as_deref(),
            Some("{\\an6}")
        );
    }

    #[test]
    fn every_circumflex_letter_maps_back_to_itself() {
        let text = "ÂĈÊĜĤÎĴÔŜÛŴŶâĉêĝĥĵôŝûŵŷî";
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            text,
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = EbuStl.to_bytes(&subtitle).expect("the text encodes");
        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "circumflex.stl")
            .expect("the text decodes");
        assert_eq!(loaded.paragraphs[0].text, text);
    }

    #[test]
    fn a_teletext_colour_change_keeps_the_words_apart() {
        let mut header = EbuHeader::default_header();
        header.set_field(11, "1");
        header.set_counts(1, 1).expect("counts fit");
        let mut bytes = header.as_bytes().to_vec();
        let field = b"plain\x01red\x07tail";
        let mut tti = [0u8; BLOCK_LEN];
        tti[3] = LAST_BLOCK;
        tti[13] = 21;
        tti[14] = 2;
        tti[16..].fill(PADDING);
        tti[16..16 + field.len()].copy_from_slice(field);
        bytes.extend_from_slice(&tti);

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "colour.stl")
            .expect("the file loads");
        assert_eq!(
            loaded.paragraphs[0].text,
            "plain <font color=\"Red\">red</font> tail"
        );

        let written = EbuStl.to_bytes(&loaded).expect("the loaded text writes");
        assert_eq!(
            &block(&written, 0)[16..16 + field.len()],
            field,
            "the source spaces around the colour codes do not grow"
        );
    }

    #[test]
    fn a_leading_override_block_is_stripped_but_its_alignment_is_kept() {
        assert_eq!(EbuStl::take_alignment("{\\an8}Top"), (Some(8), "Top"));
        assert_eq!(
            EbuStl::take_alignment("{\\an8\\i1}Top"),
            (None, "Top"),
            "the C# writer only reads a bare alignment block as one"
        );
        assert_eq!(
            EbuStl::take_alignment("{\\i1}Top"),
            (None, "Top"),
            "a non-alignment override is still dropped"
        );
        assert_eq!(
            EbuStl::take_alignment("plain {text}"),
            (None, "plain {text}"),
            "only a block at the very start is an override"
        );

        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "{\\an8}Top",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = EbuStl.to_bytes(&subtitle).expect("the cue writes");
        assert_eq!(block(&bytes, 0)[13], 0, "top of an open subtitle");
        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "alignment.stl")
            .expect("the cue loads");
        assert_eq!(loaded.paragraphs[0].text, "{\\an8}Top");
    }

    #[test]
    fn the_dotless_i_circumflex_pair_is_written_like_subtitle_edit() {
        let fields = EbuStl::encode_text("ı̂", "00", false, 0, &EbuStlTeletextOptions::default())
            .expect("the pair encodes");
        assert_eq!(&fields[0][..2], &[0xc3, b'i']);
        assert_eq!(
            EbuStl::decode_text_field(&fields[0], "00", false, true),
            "î",
            "the C# writer reduces the pair to a plain circumflex"
        );
    }

    #[test]
    fn a_fresh_header_turns_teletext_for_coloured_text() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "<font color=\"Red\">red</font>",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let bytes = EbuStl.to_bytes(&subtitle).expect("the cue writes");
        assert_eq!(bytes[11], b'1', "a fresh header is teletext for colour");
        assert!(
            block(&bytes, 0)[16..].contains(&0x01),
            "the red colour code is written"
        );

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "colour.stl")
            .expect("the cue loads");
        assert_eq!(loaded.paragraphs[0].text, "<font color=\"Red\">red</font>");
    }

    #[test]
    fn margin_v_is_a_teletext_row_only_when_the_header_came_from_stl() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "<font color=\"Red\">red</font>",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs[0].margin_v = "6".to_string();
        let bytes = EbuStl.to_bytes(&subtitle).expect("the cue writes");
        assert_eq!(bytes[11], b'1');
        assert_eq!(
            block(&bytes, 0)[13],
            21,
            "a foreign MarginV is not a teletext row"
        );
    }

    #[test]
    fn the_alignment_band_follows_the_header_row_count() {
        let mut header = EbuHeader::default_header();
        header.set_field(11, "0");
        header.set_field(253, "02");
        header.set_counts(2, 2).expect("counts fit");
        let mut bytes = header.as_bytes().to_vec();
        for (index, (vertical_position, text)) in
            [(3u8, "Bottom"), (2u8, "Top")].into_iter().enumerate()
        {
            let mut tti = [0u8; BLOCK_LEN];
            tti[1..3].copy_from_slice(&(index as u16).to_le_bytes());
            tti[3] = LAST_BLOCK;
            tti[13] = vertical_position;
            tti[14] = 2;
            tti[16..].fill(PADDING);
            tti[16..16 + text.len()].copy_from_slice(text.as_bytes());
            bytes.extend_from_slice(&tti);
        }

        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "rows.stl")
            .expect("the file loads");
        assert_eq!(
            loaded.paragraphs[0].text, "Bottom",
            "row 3 is the bottom band on a two-row page"
        );
        assert_eq!(
            loaded.paragraphs[1].text, "{\\an8}Top",
            "row 2 is the top band on a two-row page"
        );
    }

    #[test]
    fn the_iso_8859_character_tables_round_trip() {
        for (table, text) in [
            ("01", "Привет"),
            ("02", "مرحبا"),
            ("03", "Γειά"),
            ("04", "שלום"),
        ] {
            let mut header = EbuHeader::default_header();
            header.set_field(12, table);
            let mut subtitle = Subtitle::empty();
            subtitle.header = header.to_subtitle_header();
            subtitle.paragraphs.push(Paragraph::new(
                1,
                text,
                TimeCode::new(1000.0),
                TimeCode::new(2000.0),
            ));
            let bytes = EbuStl
                .to_bytes(&subtitle)
                .unwrap_or_else(|error| panic!("table {table}: {error}"));
            let mut loaded = Subtitle::empty();
            EbuStl
                .load_subtitle_bytes(&mut loaded, &bytes, "table.stl")
                .unwrap_or_else(|error| panic!("table {table}: {error}"));
            assert_eq!(loaded.paragraphs[0].text, text, "table {table}");
        }
    }

    /// A one-cue subtitle whose header says teletext (`DSC=1`).
    fn teletext_subtitle(text: &str) -> Subtitle {
        let mut header = EbuHeader::default_header();
        header.set_field(11, "1");
        let mut subtitle = Subtitle::empty();
        subtitle.header = header.to_subtitle_header();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            text,
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle
    }

    /// Zero the two GSI creation/modification dates (bytes 224..236), which
    /// the writer stamps with the current UTC date on every save.
    fn without_dates(mut bytes: Vec<u8>) -> Vec<u8> {
        bytes[224..236].fill(0);
        bytes
    }

    /// True when `field` contains `sequence` as one run of bytes.
    fn field_contains(field: &[u8], sequence: &[u8]) -> bool {
        field
            .windows(sequence.len())
            .any(|window| window == sequence)
    }

    /// Assert `field` starts with `expected` and is padding right after it.
    fn assert_field_prefix(field: &[u8], expected: &[u8]) {
        assert_eq!(&field[..expected.len()], expected);
        assert_eq!(field[expected.len()], PADDING, "padding follows the text");
    }

    #[test]
    fn teletext_options_default_to_off_and_keep_the_plain_bytes() {
        // Deliberate Rust/C# difference: C# defaults both settings on, this
        // port defaults both off so plain writes stay byte-identical.
        let options = EbuStlTeletextOptions::default();
        assert_eq!(options, EbuStlTeletextOptions::default());
        assert!(!options.use_box);
        assert!(!options.use_double_height);
        assert_eq!(
            options,
            EbuStlTeletextOptions {
                use_box: false,
                use_double_height: false,
            }
        );

        let subtitle = teletext_subtitle("Hello\nWorld");
        let plain = EbuStl.to_bytes(&subtitle).expect("the cue writes");
        let with_default = EbuStl
            .to_bytes_with_options(&subtitle, &options)
            .expect("the cue writes");
        assert_eq!(without_dates(plain.clone()), without_dates(with_default));

        // No start codes: the field opens with the text itself, and the
        // default teletext line break is still the plain double 8Ah.
        let field = &block(&plain, 0)[16..];
        assert!(field.starts_with(b"Hello"));
        assert!(field_contains(field, &[0x8a, 0x8a]));
        assert!(!field.contains(&0x0b), "no box start code by default");
        assert!(!field.contains(&0x0a), "no box end code by default");
    }

    #[test]
    fn teletext_box_and_double_height_emit_the_csharp_sequences() {
        let subtitle = teletext_subtitle("Hello\nWorld");
        let options = EbuStlTeletextOptions {
            use_box: true,
            use_double_height: true,
        };
        let bytes = EbuStl
            .to_bytes_with_options(&subtitle, &options)
            .expect("the cue writes");
        // Start: 0Dh double height, 0Bh 0Bh start box. Newline: end box,
        // two 8Ah, double height again, start box. End: 0Ah 0Ah, then padding.
        let mut expected = vec![0x0d, 0x0b, 0x0b];
        expected.extend_from_slice(b"Hello");
        expected.extend_from_slice(&[0x0a, 0x0a, 0x8a, 0x8a, 0x0d, 0x0b, 0x0b]);
        expected.extend_from_slice(b"World");
        expected.extend_from_slice(&[0x0a, 0x0a]);
        assert_field_prefix(&block(&bytes, 0)[16..], &expected);
    }

    #[test]
    fn teletext_box_only_emits_the_csharp_sequences() {
        let subtitle = teletext_subtitle("Hello\nWorld");
        let options = EbuStlTeletextOptions {
            use_box: true,
            use_double_height: false,
        };
        let bytes = EbuStl
            .to_bytes_with_options(&subtitle, &options)
            .expect("the cue writes");
        // Box-only newline: end box, two 8Ah (the C# EbuStlNewLineRows
        // default of two), start box. No double-height code anywhere.
        let mut expected = vec![0x0b, 0x0b];
        expected.extend_from_slice(b"Hello");
        expected.extend_from_slice(&[0x0a, 0x0a, 0x8a, 0x8a, 0x0b, 0x0b]);
        expected.extend_from_slice(b"World");
        expected.extend_from_slice(&[0x0a, 0x0a]);
        let field = &block(&bytes, 0)[16..];
        assert_field_prefix(field, &expected);
        assert!(!field.contains(&0x0d), "no double-height code");
    }

    #[test]
    fn teletext_double_height_only_emits_the_csharp_sequences() {
        let subtitle = teletext_subtitle("Hello\nWorld");
        let options = EbuStlTeletextOptions {
            use_box: false,
            use_double_height: true,
        };
        let bytes = EbuStl
            .to_bytes_with_options(&subtitle, &options)
            .expect("the cue writes");
        // Double-height-only newline repeats 0Dh twice, and with no box
        // there is no end-box code after the last line.
        let mut expected = vec![0x0d];
        expected.extend_from_slice(b"Hello");
        expected.extend_from_slice(&[0x8a, 0x8a, 0x0d, 0x0d]);
        expected.extend_from_slice(b"World");
        let field = &block(&bytes, 0)[16..];
        assert_field_prefix(field, &expected);
        assert!(!field.contains(&0x0a), "no end-box code");
        assert!(!field.contains(&0x0b), "no start-box code");
    }

    #[test]
    fn teletext_colour_is_repeated_after_the_newline_sequence() {
        // The C# writer prepends the start codes before EncodeText sees the
        // first colour, and re-emits the active colour after a newline.
        let subtitle = teletext_subtitle("<font color=\"Red\">red\nplain</font>");
        let options = EbuStlTeletextOptions {
            use_box: true,
            use_double_height: true,
        };
        let bytes = EbuStl
            .to_bytes_with_options(&subtitle, &options)
            .expect("the cue writes");
        let mut expected = vec![0x0d, 0x0b, 0x0b, 0x01];
        expected.extend_from_slice(b"red");
        expected.extend_from_slice(&[0x0a, 0x0a, 0x8a, 0x8a, 0x0d, 0x0b, 0x0b, 0x01]);
        expected.extend_from_slice(b"plain");
        expected.extend_from_slice(&[0x0a, 0x0a]);
        assert_field_prefix(&block(&bytes, 0)[16..], &expected);
    }

    #[test]
    fn open_subtitling_ignores_the_teletext_options() {
        let mut header = EbuHeader::default_header();
        header.set_field(11, "0");
        let mut subtitle = Subtitle::empty();
        subtitle.header = header.to_subtitle_header();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Line one\nLine two",
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        let options = EbuStlTeletextOptions {
            use_box: true,
            use_double_height: true,
        };
        let bytes = EbuStl
            .to_bytes_with_options(&subtitle, &options)
            .expect("the cue writes");
        assert_eq!(bytes[11], b'0');

        // DSC=0 forces a single 8Ah line break and no box/double-height
        // codes at all, so the bytes match a plain write exactly.
        let plain = EbuStl.to_bytes(&subtitle).expect("the cue writes");
        assert_eq!(without_dates(bytes.clone()), without_dates(plain));
        let field = &block(&bytes, 0)[16..];
        assert_field_prefix(field, b"Line one\x8aLine two");
        assert!(!field.contains(&0x0a), "no end-box code");
        assert!(!field.contains(&0x0b), "no start-box code");
        assert!(!field.contains(&0x0d), "no double-height code");
        assert!(
            !field_contains(field, &[0x8a, 0x8a]),
            "open subtitling breaks lines with a single 8Ah"
        );
    }

    #[test]
    fn a_long_teletext_cue_with_box_spans_blocks_and_reads_back() {
        let text = format!("{}\n{}", "A".repeat(100), "B".repeat(100));
        let subtitle = teletext_subtitle(&text);
        let options = EbuStlTeletextOptions {
            use_box: true,
            use_double_height: true,
        };
        let bytes = EbuStl
            .to_bytes_with_options(&subtitle, &options)
            .expect("the cue writes");

        // 3 start bytes + 100 + 7 newline + 100 + 2 end-box bytes = 212,
        // split over two TTI blocks like the C# overflow stream.
        assert_eq!(bytes.len(), HEADER_LEN + 2 * BLOCK_LEN);
        assert_eq!(&bytes[238..243], b"00002", "two TTI blocks");
        assert_eq!(&bytes[243..248], b"00001", "one subtitle");
        let first = block(&bytes, 0);
        let second = block(&bytes, 1);
        assert_eq!(&first[1..3], &[0, 0]);
        assert_eq!(&second[1..3], &[0, 0]);
        assert_eq!(first[3], 0, "the first block continues");
        assert_eq!(second[3], LAST_BLOCK);
        assert_eq!(&first[5..13], &second[5..13], "one timing for the cue");
        assert!(first[16..].starts_with(&[0x0d, 0x0b, 0x0b]));
        assert!(field_contains(
            &first[16..],
            &[0x0a, 0x0a, 0x8a, 0x8a, 0x0d, 0x0b, 0x0b]
        ));
        assert!(
            field_contains(&second[16..], &[0x0a, 0x0a, PADDING]),
            "the end-box codes close the text before the padding"
        );

        // The reader ignores 0Ah/0Bh/0Dh and collapses the repeated 8Ah,
        // so the two blocks merge back into the original two lines.
        let mut loaded = Subtitle::empty();
        EbuStl
            .load_subtitle_bytes(&mut loaded, &bytes, "boxed.stl")
            .expect("the boxed cue loads");
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, text);
    }
}
