//! Scenarist Closed Captions (`.scc`) reader/writer.
//!
//! SCC is a text file of timecodes and CEA-608 byte pairs: a header line, then
//! lines such as `00:00:01:00<TAB>9420 9420 94ae 94ae c8e5 ec6c ef6f 942f`.
//! The first byte pair of a line takes effect at the line's timecode, and each
//! later pair one frame after it. A pop-on caption is loaded into hidden
//! memory, shown by `942f` (End of Caption), and cleared by `942c` (Erase
//! Displayed Memory). The C# implementation is `ScenaristClosedCaptions`.
//!
//! This port decodes the CEA-608 basic, special and extended character sets
//! and assembles pop-on captions with the C# loader's timing model. It ignores
//! the C# reader's colour, italic and alignment markup, which other formats
//! carry as tags; the text is plain here.
//!
//! # Limits
//!
//! - Roll-up captions (`9425`/`9426`/`9427`) are not assembled. A file made
//!   only of roll-up captions loads as an empty subtitle.
//! - The non-drop reader reads the frame field at 30 frames per second, the
//!   SCC/CEA-608 clock, and also accepts a `;` separator. A drop-frame file is
//!   therefore claimed by [`ScenaristClosedCaptionsDropFrame`], which registers
//!   first and reads the labels on the 29.97 clock: 00 and 01 are skipped at
//!   every minute but the tenth, and one frame lasts 1001/30000 s.
//! - The writer emits pop-on captions only, positions each line on the bottom
//!   PAC rows with the C# centering formula, and refuses text that CEA-608
//!   cannot carry instead of dropping or replacing it.
//! - A caption is limited to four lines of 32 columns. Longer text is word
//!   wrapped; a single word wider than 32 columns, or text that still needs a
//!   fifth line, is refused.
//! - A file that never clears its last caption gets a two-second end for that
//!   caption, where the C# reader leaves a zero-length cue.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// The SCC/CEA-608 timecode clock.
const FRAMES_PER_SECOND: u64 = 30;
/// One frame in milliseconds.
const FRAME_MILLISECONDS: f64 = 1000.0 / FRAMES_PER_SECOND as f64;

/// Which clock a file's time codes are labels for.
///
/// Both clocks count 30 frames per second nominally; a drop-frame label skips
/// frame values 00 and 01 at every minute except each tenth, so the label
/// tracks wall-clock time at 30000/1001 frames per second.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clock {
    NonDrop,
    DropFrame,
}

impl Clock {
    fn frame_ms(self) -> f64 {
        match self {
            Self::NonDrop => FRAME_MILLISECONDS,
            Self::DropFrame => 1001.0 / FRAMES_PER_SECOND as f64,
        }
    }

    fn parse(self, text: &str) -> Option<f64> {
        let (hms, frames) = text.split_once(';')?;
        if frames.contains(':') || hms.contains(';') {
            return None;
        }
        let frames: u64 = frames.parse().ok()?;
        let mut parts = hms.split(':');
        let hours: u64 = parts.next()?.parse().ok()?;
        let minutes: u64 = parts.next()?.parse().ok()?;
        let seconds: u64 = parts.next()?.parse().ok()?;
        if parts.next().is_some()
            || frames >= FRAMES_PER_SECOND
            || minutes >= 60
            || seconds >= 60
            || hours > 99
        {
            return None;
        }
        // These two frame values do not exist on a drop-frame clock, except at
        // a tenth minute.
        if !minutes.is_multiple_of(10) && frames < 2 {
            return None;
        }
        let total_minutes = hours * 60 + minutes;
        let nominal = (hours * 3_600 + minutes * 60 + seconds) * FRAMES_PER_SECOND + frames;
        let dropped = 2 * (total_minutes - total_minutes / 10);
        let counted = nominal.checked_sub(dropped)?;
        Some(counted as f64 * self.frame_ms())
    }

    fn frame_of(self, milliseconds: f64) -> u64 {
        if !milliseconds.is_finite() || milliseconds <= 0.0 {
            return 0;
        }
        let last = (99 * 3_600 + 59 * 60 + 59) * FRAMES_PER_SECOND + (FRAMES_PER_SECOND - 1);
        let frame = (milliseconds / self.frame_ms()).round() as u64;
        frame.min(last)
    }

    fn timecode(self, frame: u64) -> String {
        match self {
            Self::NonDrop => ScenaristClosedCaptions::format_frame(frame),
            Self::DropFrame => {
                let frame = frame as i64;
                let tens = frame / 17_982;
                let rest = frame % 17_982;
                let counted = frame + 18 * tens + 2 * ((rest - 2) / 1_798);
                let frames = counted % 30;
                let seconds = (counted / 30) % 60;
                let minutes = (counted / 1_800) % 60;
                let hours = counted / 108_000;
                format!("{hours:02}:{minutes:02}:{seconds:02};{frames:02}")
            }
        }
    }
}
/// CEA-608's line limit.
const MAX_LINES: usize = 4;
/// CEA-608's column limit.
const MAX_COLUMNS: usize = 32;
/// The end given to a caption that the file never clears.
const DEFAULT_END_MILLISECONDS: f64 = 2_000.0;

/// The first byte of the PAC for CEA-608 rows 1-15, parity stripped.
const PAC_ROW_CODES: [u8; 15] = [
    0x11, 0x11, 0x12, 0x12, 0x15, 0x15, 0x16, 0x16, 0x17, 0x17, 0x10, 0x13, 0x13, 0x14, 0x14,
];

/// The second byte of the PAC for each four-column group (0, 4, ... 28) and
/// CEA-608 row 1-15, parity stripped. These are the C# `GetCenterCodes`
/// tables; the second byte carries the row's style bits as well as the
/// column, so it is not a simple base plus an offset.
const PAC_COLUMN_CODES: [[u8; 15]; 8] = [
    [
        0x50, 0x70, 0x50, 0x70, 0x50, 0x70, 0x50, 0x70, 0x50, 0x70, 0x50, 0x50, 0x70, 0x50, 0x70,
    ],
    [
        0x52, 0x72, 0x52, 0x72, 0x52, 0x72, 0x52, 0x72, 0x52, 0x72, 0x52, 0x52, 0x72, 0x52, 0x72,
    ],
    [
        0x54, 0x74, 0x54, 0x74, 0x54, 0x74, 0x54, 0x74, 0x54, 0x74, 0x54, 0x54, 0x74, 0x54, 0x74,
    ],
    [
        0x56, 0x76, 0x56, 0x76, 0x56, 0x76, 0x56, 0x76, 0x56, 0x76, 0x56, 0x56, 0x76, 0x56, 0x76,
    ],
    [
        0x58, 0x78, 0x58, 0x78, 0x58, 0x78, 0x58, 0x78, 0x58, 0x78, 0x58, 0x58, 0x78, 0x58, 0x78,
    ],
    [
        0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x5a, 0x7a, 0x5a, 0x7a,
    ],
    [
        0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x5c, 0x7c, 0x5c, 0x7c,
    ],
    [
        0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x5e, 0x7e, 0x5e, 0x7e,
    ],
];

/// Scenarist Closed Captions.
#[derive(Debug)]
pub struct ScenaristClosedCaptions;

/// One CEA-608 transmission cell: a printable byte that may share a word
/// with the next printable byte, or a two-byte control pair that must start
/// its own word.
#[derive(Clone, Copy)]
enum Cell {
    Basic(u8),
    Pair(u8, u8),
}

/// The caption memory and visible caption tracked while loading an SCC file.
struct SccLoadState<'a> {
    subtitle: &'a mut Subtitle,
    loaded_text: Option<String>,
    current: Option<usize>,
}

impl<'a> SccLoadState<'a> {
    fn new(subtitle: &'a mut Subtitle) -> Self {
        Self {
            subtitle,
            loaded_text: None,
            current: None,
        }
    }

    /// Apply one timing control from the current SCC line.
    fn apply_control(&mut self, control: u8, time: f64, displayed: &mut bool, has_text: bool) {
        match control {
            0x2f => {
                // End of Caption: the hidden pop-on caption is shown.
                *displayed = true;
                self.display(time);
            }
            0x2c => {
                // Erase Displayed Memory: the visible caption ends.
                self.erase_displayed(time);
            }
            0x2e => {
                // Erase Non-displayed Memory: a load that never reached the
                // screen is discarded.
                if !*displayed && !has_text {
                    self.loaded_text = None;
                }
            }
            _ => {}
        }
    }

    /// Show the caption in non-displayed memory.
    fn display(&mut self, time: f64) {
        self.finish_current(time);
        if let Some(text) = self.loaded_text.take() {
            let start = TimeCode::new(time);
            self.subtitle
                .paragraphs
                .push(Paragraph::new(0, text, start, start));
            self.current = Some(self.subtitle.paragraphs.len() - 1);
        }
    }

    /// End the visible caption at `time`.
    fn finish_current(&mut self, time: f64) {
        if let Some(current) = self.current {
            let paragraph = &mut self.subtitle.paragraphs[current];
            if paragraph.end_time.total_milliseconds() <= paragraph.start_time.total_milliseconds()
            {
                paragraph.end_time = TimeCode::new(time);
            }
        }
    }

    /// Clear the visible caption at `time`.
    fn erase_displayed(&mut self, time: f64) {
        if let Some(current) = self.current.take() {
            self.subtitle.paragraphs[current].end_time = TimeCode::new(time);
        }
    }
}

impl ScenaristClosedCaptions {
    /// Parse `hh:mm:ss:ff`; `,` is accepted before the frame field.
    fn parse_timecode(text: &str) -> Option<f64> {
        // The C# non-drop regex is `[:,]`: a semicolon is the drop-frame
        // separator and belongs to the drop-frame clock, not here.
        let mut fields = text.split([':', ',']);
        let hours: u64 = fields.next()?.parse().ok()?;
        let minutes: u64 = fields.next()?.parse().ok()?;
        let seconds: u64 = fields.next()?.parse().ok()?;
        let frames: u64 = fields.next()?.parse().ok()?;
        if fields.next().is_some()
            || hours > 99
            || minutes >= 60
            || seconds >= 60
            || frames >= FRAMES_PER_SECOND
        {
            return None;
        }
        let total_seconds = hours * 3_600 + minutes * 60 + seconds;
        Some(total_seconds as f64 * 1000.0 + frames as f64 * FRAME_MILLISECONDS)
    }

    /// Parse a timed line into its time and whitespace-separated byte pairs.
    fn parse_line(line: &str, clock: Clock) -> Option<(f64, Vec<&str>)> {
        let line = line.trim();
        let split = line.find(char::is_whitespace)?;
        let (time, payload) = line.split_at(split);
        let time = match clock {
            Clock::NonDrop => Self::parse_timecode(time.trim())?,
            Clock::DropFrame => Clock::DropFrame.parse(time.trim())?,
        };
        let parts: Vec<&str> = payload.split_whitespace().collect();
        if !parts.iter().any(|part| Self::word_bytes(part).is_some()) {
            return None;
        }
        Some((time, parts))
    }

    /// The two bytes of a four-hex-digit SCC word, parity bit included.
    fn word_bytes(word: &str) -> Option<[u8; 2]> {
        if word.len() != 4 || !word.is_ascii() {
            return None;
        }
        let first = u8::from_str_radix(word.get(0..2)?, 16).ok()?;
        let second = u8::from_str_radix(word.get(2..4)?, 16).ok()?;
        Some([first, second])
    }

    /// The control byte of a CEA-608 command pair, with parity stripped.
    ///
    /// PACs share the `0x14` first byte but use a position byte, so they are
    /// excluded by requiring the command range.
    fn control(word: &str) -> Option<u8> {
        let [first, second] = Self::word_bytes(word)?;
        let first = first & 0x7f;
        let second = second & 0x7f;
        (first == 0x14 && (0x20..=0x2f).contains(&second)).then_some(second)
    }

    /// True when a word repeats the one before it; the repeat is the 608
    /// redundancy copy and must not be applied twice.
    fn is_repeat(parts: &[&str], index: usize) -> bool {
        index > 0 && parts[index - 1].eq_ignore_ascii_case(parts[index])
    }

    /// The 1-based CEA-608 row a Preamble Address Code selects.
    fn pac_row(first: u8, second: u8) -> u8 {
        match first {
            0x11 => {
                if second < 0x60 {
                    1
                } else {
                    2
                }
            }
            0x12 => {
                if second < 0x60 {
                    3
                } else {
                    4
                }
            }
            0x15 => {
                if second < 0x60 {
                    5
                } else {
                    6
                }
            }
            0x16 => {
                if second < 0x60 {
                    7
                } else {
                    8
                }
            }
            0x17 => {
                if second < 0x60 {
                    9
                } else {
                    10
                }
            }
            0x10 => 11,
            0x13 => {
                if second < 0x60 {
                    12
                } else {
                    13
                }
            }
            0x14 => {
                if second < 0x60 {
                    14
                } else {
                    15
                }
            }
            _ => 0,
        }
    }

    /// Decode one SCC line's printable text, keeping row changes as line
    /// breaks and dropping commands, tab offsets and mid-row style codes.
    fn decode_text(parts: &[&str]) -> String {
        let mut output = String::new();
        let mut last_row = 0;
        for word in parts {
            let Some([raw_first, raw_second]) = Self::word_bytes(word) else {
                continue;
            };
            let first = raw_first & 0x7f;
            let second = raw_second & 0x7f;
            if first == 0 && second == 0 {
                continue;
            }
            if (0x10..=0x17).contains(&first) {
                Self::decode_control(&mut output, &mut last_row, first, second);
                continue;
            }
            Self::push_basic_characters(&mut output, first, second);
        }
        Self::clean_text(&output)
    }

    /// Apply one CEA-608 control pair to the decoded text.
    fn decode_control(output: &mut String, last_row: &mut u8, first: u8, second: u8) {
        if (0x40..=0x7f).contains(&second) {
            let row = Self::pac_row(first, second);
            if !output.is_empty() && row > *last_row && !output.ends_with('\n') {
                output.push('\n');
            }
            *last_row = row;
            return;
        }
        if first == 0x14 && second == 0x2d {
            // Carriage return: a line break in a roll-up caption. The writer
            // does not produce it, but older files use it.
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            return;
        }
        if first == 0x11 && (0x30..=0x3f).contains(&second) {
            if let Some(text) = Self::special_char(second) {
                output.push_str(text);
            }
            return;
        }
        if (first == 0x12 || first == 0x13)
            && let Some(character) = Self::extended_char(first, second)
        {
            Self::push_extended(output, character);
        }
    }

    /// Push the printable bytes from one CEA-608 word.
    fn push_basic_characters(output: &mut String, first: u8, second: u8) {
        if (0x20..=0x7f).contains(&first)
            && let Some(character) = Self::basic_char(first)
        {
            output.push(character);
        }
        if second != 0
            && (0x20..=0x7f).contains(&second)
            && let Some(character) = Self::basic_char(second)
        {
            output.push(character);
        }
    }

    /// Drop the empty lines a row change can leave and normalize spacing the
    /// way the C# reader does.
    fn clean_text(text: &str) -> String {
        let mut cleaned = String::with_capacity(text.len());
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if !cleaned.is_empty() {
                cleaned.push('\n');
            }
            cleaned.push_str(&line.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        cleaned
    }

    /// The CEA-608 basic character set.
    fn basic_char(byte: u8) -> Option<char> {
        Some(match byte {
            0x2a => 'á',
            0x5c => 'é',
            0x5e => 'í',
            0x5f => 'ó',
            0x60 => 'ú',
            0x7b => 'ç',
            0x7c => '÷',
            0x7d => 'Ñ',
            0x7e => 'ñ',
            0x7f => '♪',
            0x20..=0x7e => char::from(byte),
            _ => return None,
        })
    }

    /// The CEA-608 special character set (`0x11 0x30`..`0x3f`).
    fn special_char(second: u8) -> Option<&'static str> {
        Some(match second {
            0x30 => "®",
            0x31 => "°",
            0x32 => "½",
            0x33 => "¿",
            0x34 => "TM",
            0x35 => "¢",
            0x36 => "£",
            0x37 => "♪",
            0x38 => "à",
            0x39 => " ",
            0x3a => "è",
            0x3b => "â",
            0x3c => "ê",
            0x3d => "î",
            0x3e => "ô",
            0x3f => "û",
            _ => return None,
        })
    }

    /// The CEA-608 extended sets (`0x12` Spanish/French, `0x13`
    /// Portuguese/German/Danish).
    fn extended_char(first: u8, second: u8) -> Option<char> {
        Some(match (first, second) {
            (0x12, 0x20) => 'Á',
            (0x12, 0x21) => 'É',
            (0x12, 0x22) => 'Ó',
            (0x12, 0x23) => 'Ú',
            (0x12, 0x24) => 'Ü',
            (0x12, 0x25) => 'ü',
            (0x12, 0x26) => '‘',
            (0x12, 0x27) => '¡',
            (0x12, 0x28) => '*',
            (0x12, 0x29) => '’',
            (0x12, 0x2a) => '—',
            (0x12, 0x2b) => '©',
            (0x12, 0x2c) => '℠',
            (0x12, 0x2d) => '•',
            (0x12, 0x2e) => '“',
            (0x12, 0x2f) => '”',
            (0x12, 0x30) => 'À',
            (0x12, 0x31) => 'Â',
            (0x12, 0x32) => 'Ç',
            (0x12, 0x33) => 'È',
            (0x12, 0x34) => 'Ê',
            (0x12, 0x35) => 'Ë',
            (0x12, 0x36) => 'ë',
            (0x12, 0x37) => 'Î',
            (0x12, 0x38) => 'Ï',
            (0x12, 0x39) => 'ï',
            (0x12, 0x3a) => 'Ô',
            (0x12, 0x3b) => 'Ù',
            (0x12, 0x3c) => 'ù',
            (0x12, 0x3d) => 'Û',
            (0x12, 0x3e) => '«',
            (0x12, 0x3f) => '»',
            (0x13, 0x20) => 'Ã',
            (0x13, 0x21) => 'ã',
            (0x13, 0x22) => 'Í',
            (0x13, 0x23) => 'Ì',
            (0x13, 0x24) => 'ì',
            (0x13, 0x25) => 'Ò',
            (0x13, 0x26) => 'ò',
            (0x13, 0x27) => 'Õ',
            (0x13, 0x28) => 'õ',
            (0x13, 0x29) => '{',
            (0x13, 0x2a) => '}',
            (0x13, 0x2b) => '\\',
            (0x13, 0x2c) => '^',
            (0x13, 0x2d) => '_',
            (0x13, 0x2e) => '|',
            (0x13, 0x2f) => '~',
            (0x13, 0x30) => 'Ä',
            (0x13, 0x31) => 'ä',
            (0x13, 0x32) => 'Ö',
            (0x13, 0x33) => 'ö',
            (0x13, 0x34) => 'ß',
            (0x13, 0x35) => '¥',
            (0x13, 0x36) => '¤',
            (0x13, 0x37) => '│',
            (0x13, 0x38) => 'Å',
            (0x13, 0x39) => 'å',
            (0x13, 0x3a) => 'Ø',
            (0x13, 0x3b) => 'ø',
            (0x13, 0x3c) => '┌',
            (0x13, 0x3d) => '┐',
            (0x13, 0x3e) => '└',
            (0x13, 0x3f) => '┘',
            _ => return None,
        })
    }

    /// CEA-608 extended characters overwrite the standard fallback sent
    /// before them, so decode the pair as one character.
    fn push_extended(output: &mut String, character: char) {
        if let Some(fallback) = Self::extended_fallback(character)
            && output.ends_with(fallback)
        {
            output.pop();
        }
        output.push(character);
    }

    /// The standard letter a compliant encoder sends before an extended
    /// character; CEA-608 erases it when the extended code arrives.
    fn extended_fallback(character: char) -> Option<char> {
        Some(match character {
            'À'..='Å' => 'A',
            'È'..='Ë' => 'E',
            'Ì'..='Ï' => 'I',
            'Ò'..='Ö' => 'O',
            'Ø' => 'O',
            'Ù'..='Ü' => 'U',
            'à'..='å' if character != 'á' && character != 'â' => 'a',
            'è'..='ë' if character != 'é' => 'e',
            'ì'..='ï' if character != 'í' => 'i',
            'ò'..='ö' if character != 'ó' && character != 'õ' => 'o',
            'ø' => 'o',
            'ù'..='ü' if character != 'ú' => 'u',
            'Ç' => 'C',
            'ß' => 's',
            '‘' | '’' => '\'',
            '“' | '”' | '«' | '»' => '"',
            '—' => '-',
            '¡' => '!',
            '¥' => 'Y',
            '│' => '|',
            '┌' | '┐' | '└' | '┘' => '+',
            _ => return None,
        })
    }

    /// The basic character set, reversed for the writer.
    ///
    /// Ten of the printable ASCII bytes are not themselves in CEA-608: the
    /// standard reassigns them to accented letters and symbols. Those
    /// characters are written through their special or extended codes instead.
    fn basic_byte(character: char) -> Option<u8> {
        Some(match character {
            'á' => 0x2a,
            'é' => 0x5c,
            'í' => 0x5e,
            'ó' => 0x5f,
            'ú' => 0x60,
            'ç' => 0x7b,
            '÷' => 0x7c,
            'Ñ' => 0x7d,
            'ñ' => 0x7e,
            '♪' => 0x7f,
            ' '..='~'
                if !matches!(
                    character,
                    '*' | '\\' | '^' | '_' | '`' | '{' | '|' | '}' | '~'
                ) =>
            {
                character as u8
            }
            _ => return None,
        })
    }

    /// The special character set, reversed for the writer. `TM` and the
    /// transparent space have no one-character inverse and are not written.
    fn special_byte(character: char) -> Option<u8> {
        Some(match character {
            '®' => 0x30,
            '°' => 0x31,
            '½' => 0x32,
            '¿' => 0x33,
            '¢' => 0x35,
            '£' => 0x36,
            'à' => 0x38,
            'è' => 0x3a,
            'â' => 0x3b,
            'ê' => 0x3c,
            'î' => 0x3d,
            'ô' => 0x3e,
            'û' => 0x3f,
            _ => return None,
        })
    }

    /// The extended character sets, reversed for the writer.
    fn extended_code(character: char) -> Option<(u8, u8)> {
        Some(match character {
            'Á' => (0x12, 0x20),
            'É' => (0x12, 0x21),
            'Ó' => (0x12, 0x22),
            'Ú' => (0x12, 0x23),
            'Ü' => (0x12, 0x24),
            'ü' => (0x12, 0x25),
            '‘' => (0x12, 0x26),
            '¡' => (0x12, 0x27),
            '*' => (0x12, 0x28),
            '’' => (0x12, 0x29),
            '—' => (0x12, 0x2a),
            '©' => (0x12, 0x2b),
            '℠' => (0x12, 0x2c),
            '•' => (0x12, 0x2d),
            '“' => (0x12, 0x2e),
            '”' => (0x12, 0x2f),
            'À' => (0x12, 0x30),
            'Â' => (0x12, 0x31),
            'Ç' => (0x12, 0x32),
            'È' => (0x12, 0x33),
            'Ê' => (0x12, 0x34),
            'Ë' => (0x12, 0x35),
            'ë' => (0x12, 0x36),
            'Î' => (0x12, 0x37),
            'Ï' => (0x12, 0x38),
            'ï' => (0x12, 0x39),
            'Ô' => (0x12, 0x3a),
            'Ù' => (0x12, 0x3b),
            'ù' => (0x12, 0x3c),
            'Û' => (0x12, 0x3d),
            '«' => (0x12, 0x3e),
            '»' => (0x12, 0x3f),
            'Ã' => (0x13, 0x20),
            'ã' => (0x13, 0x21),
            'Í' => (0x13, 0x22),
            'Ì' => (0x13, 0x23),
            'ì' => (0x13, 0x24),
            'Ò' => (0x13, 0x25),
            'ò' => (0x13, 0x26),
            'Õ' => (0x13, 0x27),
            'õ' => (0x13, 0x28),
            '{' => (0x13, 0x29),
            '}' => (0x13, 0x2a),
            '\\' => (0x13, 0x2b),
            '^' => (0x13, 0x2c),
            '_' => (0x13, 0x2d),
            '|' => (0x13, 0x2e),
            '~' => (0x13, 0x2f),
            'Ä' => (0x13, 0x30),
            'ä' => (0x13, 0x31),
            'Ö' => (0x13, 0x32),
            'ö' => (0x13, 0x33),
            'ß' => (0x13, 0x34),
            '¥' => (0x13, 0x35),
            '¤' => (0x13, 0x36),
            '│' => (0x13, 0x37),
            'Å' => (0x13, 0x38),
            'å' => (0x13, 0x39),
            'Ø' => (0x13, 0x3a),
            'ø' => (0x13, 0x3b),
            '┌' => (0x13, 0x3c),
            '┐' => (0x13, 0x3d),
            '└' => (0x13, 0x3e),
            '┘' => (0x13, 0x3f),
            _ => return None,
        })
    }

    /// Encode one character as cells. An extended character carries the
    /// standard fallback CEA-608 erases, or a decoder would drop the letter
    /// before it.
    fn encode_character(character: char) -> Option<Vec<Cell>> {
        if let Some(byte) = Self::basic_byte(character) {
            return Some(vec![Cell::Basic(byte)]);
        }
        if let Some(second) = Self::special_byte(character) {
            return Some(vec![Cell::Pair(0x11, second)]);
        }
        if let Some((first, second)) = Self::extended_code(character) {
            let mut cells = Vec::with_capacity(2);
            if let Some(fallback) = Self::extended_fallback(character)
                && let Some(byte) = Self::basic_byte(fallback)
            {
                cells.push(Cell::Basic(byte));
            }
            cells.push(Cell::Pair(first, second));
            return Some(cells);
        }
        None
    }

    /// Apply the odd parity CEA-608 uses to a seven-bit byte.
    fn with_parity(byte: u8) -> u8 {
        let byte = byte & 0x7f;
        if byte.count_ones().is_multiple_of(2) {
            byte | 0x80
        } else {
            byte
        }
    }

    /// Pack cells into SCC words. A control pair always starts its own word;
    /// printable bytes share words and are padded with `0x80`.
    fn pack_cells(cells: &[Cell]) -> String {
        let mut words: Vec<[u8; 2]> = Vec::new();
        let mut pending: Option<u8> = None;
        for cell in cells {
            match *cell {
                Cell::Basic(byte) => {
                    if let Some(first) = pending.take() {
                        words.push([Self::with_parity(first), Self::with_parity(byte)]);
                    } else {
                        pending = Some(byte);
                    }
                }
                Cell::Pair(first, second) => {
                    if let Some(byte) = pending.take() {
                        words.push([Self::with_parity(byte), 0x80]);
                    }
                    words.push([Self::with_parity(first), Self::with_parity(second)]);
                }
            }
        }
        if let Some(byte) = pending {
            words.push([Self::with_parity(byte), 0x80]);
        }
        words
            .iter()
            .map(|word| format!("{:02x}{:02x}", word[0], word[1]))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The PAC that puts `line` on `line_number` of `total_lines`, centered
    /// on the four-column grid the C# `GetCenterCodes` uses.
    fn center_codes(line: &str, line_number: usize, total_lines: usize) -> String {
        let row = 14usize.saturating_sub(total_lines.saturating_sub(line_number));
        let left = (MAX_COLUMNS.saturating_sub(line.chars().count())) / 2;
        let column = left - left % 4;
        let group = (column / 4).min(PAC_COLUMN_CODES.len() - 1);
        let pac = format!(
            "{:02x}{:02x}",
            Self::with_parity(PAC_ROW_CODES[row]),
            Self::with_parity(PAC_COLUMN_CODES[group][row])
        );

        let mut codes = format!("{pac} {pac}");
        let tab = match left % 4 {
            1 => Some("97a1"),
            2 => Some("97a2"),
            3 => Some("9723"),
            _ => None,
        };
        if let Some(tab) = tab {
            codes.push_str(&format!(" {tab} {tab}"));
        }
        codes
    }

    /// CEA-608 has no code for a few characters that common text uses. The C#
    /// writer replaces them with their ASCII spelling before measuring lines;
    /// do the same rather than refusing a caption over an ellipsis.
    fn transliterate(text: &str) -> String {
        text.replace('…', "...")
            .replace('Æ', "AE")
            .replace('æ', "ae")
            .replace('Œ', "OE")
            .replace('œ', "oe")
            .replace('€', "EUR")
    }

    /// Split and, when needed, word wrap a cue into CEA-608 lines.
    fn wrap_lines(text: &str, cue: usize) -> Result<Vec<String>, FormatError> {
        let normalized = Self::transliterate(text)
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let explicit: Vec<String> = normalized
            .lines()
            .map(|line| line.trim_end().to_string())
            .filter(|line| !line.is_empty())
            .collect();
        if explicit.is_empty() {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} has no text for an SCC caption",
                cue + 1
            )));
        }
        if explicit.len() <= MAX_LINES
            && explicit
                .iter()
                .all(|line| line.chars().count() <= MAX_COLUMNS)
        {
            return Ok(explicit);
        }

        let mut lines = Vec::new();
        let mut current = String::new();
        for word in normalized.split_whitespace() {
            let width = word.chars().count();
            if width > MAX_COLUMNS {
                return Err(FormatError::SerializeFailed(format!(
                    "cue {} has a word {width} columns wide; CEA-608 allows {MAX_COLUMNS}",
                    cue + 1
                )));
            }
            if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + width <= MAX_COLUMNS {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        if lines.len() > MAX_LINES {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} needs {} lines; CEA-608 allows {MAX_LINES}",
                cue + 1,
                lines.len()
            )));
        }
        Ok(lines)
    }

    /// Encode a cue's text as PACs and CEA-608 text words.
    fn encode_caption(text: &str, cue: usize) -> Result<String, FormatError> {
        let lines = Self::wrap_lines(text, cue)?;
        let total = lines.len();
        let mut codes = String::new();
        for (index, line) in lines.iter().enumerate() {
            let mut cells = Vec::new();
            for character in line.chars() {
                let Some(mut encoded) = Self::encode_character(character) else {
                    return Err(FormatError::SerializeFailed(format!(
                        "cue {} contains {character:?}, which CEA-608 cannot carry",
                        cue + 1
                    )));
                };
                cells.append(&mut encoded);
            }
            if !codes.is_empty() {
                codes.push(' ');
            }
            codes.push_str(&Self::center_codes(line, index + 1, total));
            codes.push(' ');
            codes.push_str(&Self::pack_cells(&cells));
        }
        Ok(codes)
    }

    /// Format a frame as `hh:mm:ss:ff`.
    fn format_frame(frame: u64) -> String {
        let seconds = frame / FRAMES_PER_SECOND;
        let frames = frame % FRAMES_PER_SECOND;
        format!(
            "{:02}:{:02}:{:02}:{:02}",
            seconds / 3_600,
            seconds / 60 % 60,
            seconds % 60,
            frames
        )
    }

    /// Append one timed code line and the blank line after it.
    fn append_line(output: &mut String, clock: Clock, frame: u64, codes: &str) {
        output.push_str(&clock.timecode(frame));
        output.push('\t');
        output.push_str(codes);
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
    }

    /// Keep a loaded time inside the displayable range.
    fn clamp_time(milliseconds: f64) -> f64 {
        if !milliseconds.is_finite() {
            return 0.0;
        }
        milliseconds.clamp(0.0, TimeCode::MAX_TIME_CODE_TOTAL_MILLIS)
    }

    /// Give every paragraph a positive end. Adjacent paragraphs lose the
    /// one-millisecond overlap the C# loader removes.
    fn finish_timing(paragraphs: &mut [Paragraph]) {
        for index in 0..paragraphs.len() {
            let start = paragraphs[index].start_time.total_milliseconds();
            let end = paragraphs[index].end_time.total_milliseconds();
            if end <= start {
                let next = paragraphs
                    .get(index + 1)
                    .map(|paragraph| paragraph.start_time.total_milliseconds())
                    .filter(|next| *next > start)
                    .unwrap_or(start + DEFAULT_END_MILLISECONDS);
                paragraphs[index].end_time = TimeCode::new(Self::clamp_time(next));
            }
        }
        for index in 0..paragraphs.len().saturating_sub(1) {
            let end = paragraphs[index].end_time.total_milliseconds();
            let start = paragraphs[index].start_time.total_milliseconds();
            let next_start = paragraphs[index + 1].start_time.total_milliseconds();
            if (end - next_start).abs() < 0.01 && end - 1.0 > start {
                paragraphs[index].end_time = TimeCode::new(end - 1.0);
            }
        }
    }
    /// Decode an SCC document on the given clock.
    pub(crate) fn load_with(
        subtitle: &mut Subtitle,
        lines: &[String],
        clock: Clock,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut state = SccLoadState::new(subtitle);
        let mut timed_lines = 0usize;
        let mut had_header = false;

        for line in lines {
            let trimmed = line.trim();
            if trimmed.eq_ignore_ascii_case("Scenarist_SCC V1.0")
                || trimmed.to_ascii_lowercase().starts_with("scenarist_scc")
            {
                had_header = true;
                continue;
            }
            let Some((line_time, parts)) = Self::parse_line(line, clock) else {
                continue;
            };
            timed_lines += 1;

            let text = Self::decode_text(&parts);
            let has_text = !text.is_empty();
            if has_text {
                state.loaded_text = Some(text);
            }

            let mut displayed = false;
            for (index, part) in parts.iter().enumerate() {
                if Self::is_repeat(&parts, index) {
                    continue;
                }
                let Some(control) = Self::control(part) else {
                    continue;
                };
                let time = Self::clamp_time(line_time + index as f64 * clock.frame_ms());
                state.apply_control(control, time, &mut displayed, has_text);
            }
        }

        Self::finish_timing(&mut state.subtitle.paragraphs);
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() && !had_header {
            return Err(FormatError::LoadFailed(if timed_lines == 0 {
                "no SCC header or timed caption line".to_string()
            } else {
                "no pop-on caption was displayed".to_string()
            }));
        }
        Ok(())
    }

    /// Encode an SCC document on the given clock.
    pub(crate) fn write_with(subtitle: &Subtitle, clock: Clock) -> Result<String, FormatError> {
        let mut output = String::from("Scenarist_SCC V1.0");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);

        // One byte pair is sent per frame, so everything is scheduled on a
        // frame grid. A caption is loaded into non-displayed memory while the
        // previous one is still on screen, flipped by 942f, then cleared by
        // 942c; the C# writer keeps a cursor of the first unused frame and the
        // frame of the clear still owed to the previous caption.
        let mut cursor = 0u64;
        let mut pending_clear: Option<u64> = None;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let caption = Self::encode_caption(&paragraph.text, index)?;
            let load = format!("94ae 94ae 9420 9420 {caption}");
            let load_length = load.split_whitespace().count() as u64;
            let start = clock.frame_of(paragraph.start_time.total_milliseconds());
            let end = clock.frame_of(paragraph.end_time.total_milliseconds());
            let start_frame = start.max(cursor);

            // No room for the pending clear before this caption is flipped on
            // screen: the flip replaces the displayed caption anyway.
            if pending_clear.is_some_and(|clear| clear + 2 > start_frame) {
                pending_clear = None;
            }

            let load_start = start_frame.saturating_sub(load_length + 2).max(cursor);
            let load_end = if pending_clear.is_none_or(|clear| load_start >= clear + 2) {
                if let Some(clear) = pending_clear.take() {
                    Self::append_line(&mut output, clock, clear, "942c 942c");
                }
                Self::append_line(&mut output, clock, load_start, &load);
                load_start + load_length
            } else {
                // The previous caption is cleared while this one loads: send
                // the load first, before the clear. A load is never split.
                let clear = pending_clear.expect("checked above");
                let early_start = clear.saturating_sub(load_length).max(cursor);
                Self::append_line(&mut output, clock, early_start, &load);
                let mut load_end = early_start + load_length;
                let clear_frame = clear.max(load_end);
                if clear_frame + 2 <= start_frame {
                    Self::append_line(&mut output, clock, clear_frame, "942c 942c");
                    load_end = clear_frame + 2;
                }
                load_end
            };

            let display = start_frame.max(load_end);
            Self::append_line(&mut output, clock, display, "942f 942f");
            cursor = display + 2;
            pending_clear = Some(end.max(cursor));
        }

        if let Some(clear) = pending_clear {
            Self::append_line(&mut output, clock, clear, "942c 942c");
        }
        Ok(output)
    }
}

impl SubtitleFormat for ScenaristClosedCaptions {
    fn extension(&self) -> &str {
        "scc"
    }

    fn name(&self) -> &str {
        "Scenarist Closed Captions"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        // A `;` time code is the drop-frame variant's file. This reader stays
        // first so it remains the `.scc` writer, so it must hand those files
        // over explicitly.
        let has_drop_line = lines.iter().any(|line| {
            line.contains(';')
                && ScenaristClosedCaptions::parse_line(line, Clock::DropFrame).is_some()
        });
        if has_drop_line {
            return false;
        }
        let has_header = lines.iter().any(|line| {
            let line = line.trim();
            line.eq_ignore_ascii_case("Scenarist_SCC V1.0")
                || line.to_ascii_lowercase().starts_with("scenarist_scc")
        });
        if has_header {
            return true;
        }
        file_name.to_ascii_lowercase().ends_with(".scc")
            && lines
                .iter()
                .filter(|line| Self::parse_line(line, Clock::NonDrop).is_some())
                .count()
                > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        Self::load_with(subtitle, lines, Clock::NonDrop)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Self::write_with(subtitle, Clock::NonDrop)
    }
}

/// Scenarist SCC written on the 29.97 drop-frame clock.
///
/// The C# subclass only flips a flag; the separator before the frame field is
/// the on-disk difference: `;` means the labels skip 00 and 01 at every minute
/// but the tenth. It registers before the non-drop reader, which accepts `;`
/// as a separator and would otherwise claim these files.
#[derive(Debug)]
pub struct ScenaristClosedCaptionsDropFrame;

impl ScenaristClosedCaptionsDropFrame {
    /// A drop-frame file carries at least one decodable `;` time code.
    pub fn detects(lines: &[String], file_name: &str) -> bool {
        let has_drop_line = lines.iter().any(|line| {
            line.contains(';')
                && ScenaristClosedCaptions::parse_line(line, Clock::DropFrame).is_some()
        });
        if !has_drop_line {
            return false;
        }
        let has_header = lines.iter().any(|line| {
            let line = line.trim();
            line.eq_ignore_ascii_case("Scenarist_SCC V1.0")
                || line.to_ascii_lowercase().starts_with("scenarist_scc")
        });
        has_header || file_name.to_ascii_lowercase().ends_with(".scc")
    }
}

impl SubtitleFormat for ScenaristClosedCaptionsDropFrame {
    fn extension(&self) -> &str {
        "scc"
    }

    fn name(&self) -> &str {
        "Scenarist Closed Captions Drop Frame"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Self::detects(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        ScenaristClosedCaptions::load_with(subtitle, lines, Clock::DropFrame)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        ScenaristClosedCaptions::write_with(subtitle, Clock::DropFrame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample() -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello, world!",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        subtitle
    }

    #[test]
    fn a_pop_on_caption_is_decoded_with_its_display_time() {
        let source = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9420 9420 94ae 94ae 9470 9470 c8e5 ec6c ef80 942f 942f\n\n\
            00:00:03:00\t942c 942c\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(source), "sample.scc")
            .expect("the caption loads");

        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0 + 9.0 * FRAME_MILLISECONDS
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn a_second_caption_ends_at_its_clear_and_a_missing_clear_gets_an_end() {
        let source = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9420 9420 94ae 94ae 9470 9470 c1c2 942f 942f\n\n\
            00:00:02:00\t942c 942c\n\n\
            00:00:03:00\t9420 9420 94ae 94ae 9470 9470 c3c4 942f 942f\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(source), "sample.scc")
            .expect("both captions load");

        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "AB");
        assert_eq!(subtitle.paragraphs[1].text, "CD");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert!(
            subtitle.paragraphs[1].end_time.total_milliseconds()
                > subtitle.paragraphs[1].start_time.total_milliseconds(),
            "a caption the file never clears still gets a positive end"
        );
    }

    #[test]
    fn preamble_rows_become_line_breaks() {
        let source = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9420 9420 94ae 94ae 94d0 94d0 c1c2 9470 9470 c3c4 942f 942f\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(source), "rows.scc")
            .expect("the two-row caption loads");
        assert_eq!(subtitle.paragraphs[0].text, "AB\nCD");
    }

    #[test]
    fn special_and_extended_characters_decode_and_round_trip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Café à la carte — ¡Sí!",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));

        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the accented line writes");
        assert!(written.contains("Scenarist_SCC V1.0"));

        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "round.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Café à la carte — ¡Sí!");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn ascii_characters_cea_608_reassigns_use_their_extended_codes() {
        let text = r#"* \ ^ _ { | } ~"#;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            text,
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));

        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the ASCII line writes");
        // `{` is 0x7b in ASCII, but 0x7b decodes as `ç` in CEA-608, so the
        // writer must not send the raw byte for any reassigned character.
        assert!(!written.contains("7b80"), "no raw `{{` byte: {written}");

        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "ascii.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs[0].text, text);
    }

    #[test]
    fn the_csharp_centering_pacs_are_reproduced() {
        assert_eq!(
            ScenaristClosedCaptions::center_codes("AB", 1, 2),
            "94d6 94d6 9723 9723"
        );
        assert_eq!(
            ScenaristClosedCaptions::center_codes("AB", 2, 2),
            "9476 9476 9723 9723"
        );
    }

    #[test]
    fn the_writer_transliterates_characters_cea_608_cannot_carry() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Wait… Æsir œuvre €5",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the transliterated line writes");
        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "translit.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs[0].text, "Wait... AEsir oeuvre EUR5");
    }

    #[test]
    fn a_multiline_caption_round_trips_through_its_pacs() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "First line\nSecond line",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));

        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the two-line caption writes");
        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "lines.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs[0].text, "First line\nSecond line");
    }

    #[test]
    fn detection_requires_the_header_or_the_extension() {
        let header = lines("Scenarist_SCC V1.0\n");
        assert!(ScenaristClosedCaptions.is_mine(&header, "empty.scc"));
        assert!(ScenaristClosedCaptions.is_mine(&header, "empty.txt"));

        let body = lines("00:00:01:00\t9420 9420 94ae 94ae 9470 9470 c1c2 942f 942f\n");
        assert!(ScenaristClosedCaptions.is_mine(&body, "headerless.scc"));
        assert!(!ScenaristClosedCaptions.is_mine(&body, "headerless.srt"));

        let srt = lines("1\n00:00:01,000 --> 00:00:02,000\nHello\n");
        assert!(!ScenaristClosedCaptions.is_mine(&srt, "sample.srt"));
        assert!(!ScenaristClosedCaptions.is_mine(&srt, "sample.scc"));
    }

    #[test]
    fn a_broken_timecode_is_not_a_timed_line() {
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:99:00\t942f 942f", Clock::NonDrop).is_none()
        );
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:01:30\t942f 942f", Clock::NonDrop).is_none()
        );
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:01:00\thello", Clock::NonDrop).is_none()
        );
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:01:00\t942f 942f", Clock::NonDrop).is_some()
        );
    }

    #[test]
    fn the_non_drop_clock_refuses_the_drop_frame_separator() {
        // The C# base regex is `[:,]`. Accepting `;` here made this reader
        // claim drop-frame files and become their writer.
        assert_eq!(ScenaristClosedCaptions::parse_timecode("00:00:01;15"), None);
        assert_eq!(
            ScenaristClosedCaptions::parse_timecode("00:00:01,15"),
            Some(1500.0)
        );
    }

    #[test]
    fn an_unsupported_character_is_refused_instead_of_dropped() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "مرحبا",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let error = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect_err("Arabic has no CEA-608 encoding");
        assert!(
            error.to_string().contains("CEA-608"),
            "the error names the character set: {error}"
        );
    }

    #[test]
    fn an_overlong_word_is_refused_and_long_text_is_wrapped() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "x".repeat(MAX_COLUMNS + 1),
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        assert!(
            ScenaristClosedCaptions
                .to_text(&subtitle, String::new())
                .is_err(),
            "a word wider than the row is refused"
        );

        subtitle.paragraphs[0].text = "word ".repeat(20).trim_end().to_string();
        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the long text wraps");
        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "wrapped.scc")
            .expect("the wrapped file loads");
        let lines = reread.paragraphs[0].text.lines().count();
        assert!(lines <= MAX_LINES, "the writer respects the line limit");
        assert!(
            reread.paragraphs[0]
                .text
                .lines()
                .all(|line| line.chars().count() <= MAX_COLUMNS)
        );
    }

    #[test]
    fn the_written_header_and_pacs_match_the_format_shape() {
        let written = ScenaristClosedCaptions
            .to_text(&sample(), String::new())
            .expect("the sample writes");
        assert!(written.starts_with("Scenarist_SCC V1.0\n\n"));
        let timed = written
            .lines()
            .find(|line| line.starts_with("00:"))
            .expect("a timed line is written");
        assert!(timed.contains("94ae 94ae 9420 9420"));
        assert!(!timed.contains("942f 942f"), "the display is its own line");
        assert!(written.contains("\t942f 942f\n"));
        assert!(written.contains("\t942c 942c\n"));
    }
    #[test]
    fn drop_frame_labels_that_do_not_exist_are_refused() {
        // A minute that is not a tenth skips frame values 00 and 01.
        assert!(Clock::DropFrame.parse("00:01:00;00").is_none());
        assert!(Clock::DropFrame.parse("00:01:00;01").is_none());
        assert!(Clock::DropFrame.parse("00:01:00;02").is_some());
        // Every tenth minute keeps them.
        assert!(Clock::DropFrame.parse("00:10:00;00").is_some());
        // The label must carry the separator this clock is defined by.
        assert!(Clock::DropFrame.parse("00:00:01:00").is_none());
    }

    #[test]
    fn every_valid_drop_frame_label_round_trips_through_milliseconds() {
        let labels = [
            "00:00:00;00",
            "00:00:59;29",
            "00:01:00;02",
            "00:09:59;29",
            "00:10:00;00",
            "00:59:59;29",
            "01:00:00;00",
            "09:59:59;29",
            "10:00:00;00",
        ];
        for label in labels {
            let millis = Clock::DropFrame.parse(label).expect(label);
            let frame = Clock::DropFrame.frame_of(millis);
            assert_eq!(Clock::DropFrame.timecode(frame), label, "{label}");
        }
    }

    #[test]
    fn one_hour_of_drop_frame_labels_is_one_hour_of_wall_clock() {
        // 01:00:00;00 counts 107_892 frames, which at 30000/1001 is within a
        // few milliseconds of one hour: the 108 labels the drop skips are
        // exactly the frames that the slower clock does not use. Reading the
        // label as a non-drop count at 30 fps leaves a difference of about
        // 3.6 ms, not 3.6 s.
        let drop = Clock::DropFrame.parse("01:00:00;00").unwrap();
        assert!((drop - 3_600_000.0).abs() < 5.0, "{drop}");
        let non_drop = ScenaristClosedCaptions::parse_timecode("01:00:00:00").unwrap();
        let difference = non_drop - drop;
        assert!((0.0..10.0).contains(&difference), "{difference}");
    }

    #[test]
    fn the_drop_frame_detector_needs_the_semicolon() {
        let drop = vec![
            "Scenarist_SCC V1.0".to_string(),
            "00:00:01;02\t942f 942f".to_string(),
        ];
        assert!(ScenaristClosedCaptionsDropFrame::detects(&drop, "a.scc"));
        // The non-drop clock refuses the separator, and its detector hands
        // the file over, so registration order cannot decide ownership.
        assert!(ScenaristClosedCaptions::parse_line(&drop[1], Clock::NonDrop).is_none());
        assert!(!ScenaristClosedCaptions.is_mine(&drop, "a.scc"));

        let non_drop = vec![
            "Scenarist_SCC V1.0".to_string(),
            "00:00:01:02\t942f 942f".to_string(),
        ];
        assert!(!ScenaristClosedCaptionsDropFrame::detects(
            &non_drop, "a.scc"
        ));
    }

    #[test]
    fn the_drop_frame_writer_emits_semicolons_and_reloads() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Drop frame",
            TimeCode::new(3_600_000.0),
            TimeCode::new(3_602_000.0),
        ));
        let text = ScenaristClosedCaptionsDropFrame
            .to_text(&subtitle, "test".to_string())
            .unwrap();
        assert!(text.contains(';'), "{text}");
        assert!(text.contains("01:00:00;00"), "{text}");
        assert!(!text.contains("01:00:00:00"), "{text}");

        let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let mut reloaded = Subtitle::empty();
        ScenaristClosedCaptionsDropFrame
            .load_subtitle(&mut reloaded, &lines, "a.scc")
            .unwrap();
        assert_eq!(reloaded.len(), 1);
        let start = reloaded.paragraphs[0].start_time.total_milliseconds();
        assert!((start - 3_600_000.0).abs() < 34.0, "{start}");
    }
}
