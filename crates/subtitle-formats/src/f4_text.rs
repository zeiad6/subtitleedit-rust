//! F4 transcript formats: plain text (`.txt`), RTF (`.rtf`) and XML (`.xml`).
//!
//! The C# references are `SubtitleFormats/F4Text.cs`, `SubtitleFormats/F4Rtf.cs`
//! and `SubtitleFormats/F4Xml.cs` (`http://www.audiotranskription.de`).
//! All three share the same F4 inline time-code text, only the container differs:
//!
//! | format | C# `Name` | C# `Extension` | container |
//! | --- | --- | --- | --- |
//! | [`F4Text`] | `F4 Text` | `.txt` | plain text |
//! | [`F4Rtf`] | `F4 Rich Text Format` | `.rtf` | RTF document wrapping the F4 text |
//! | [`F4Xml`] | `F4 Xml` | `.xml` | `<transcript><content content="..."/></transcript>` |
//!
//! A cue is written as its text followed by its end time:
//! `Hello world #00:00:06-8# `. The time code is `HH:MM:SS-d` where `d` is a
//! single decisecond digit (the tenth of a second). The stamp is the cue's END
//! time; a stamp before the first text is that utterance's end time, and
//! subsequent stamps close the current cue (or open the next start when no text
//! has accumulated yet).
//!
//! # Compatibility notes
//!
//! - Detection mirrors the C# `IsMine`: the file name must end with the
//!   format's own extension (case-insensitive) when a name is given, then the
//!   file is loaded and accepted only when `paragraphs > _errorCount`. The Rust
//!   trait has no error count field, so the parser returns an error count and
//!   `is_mine` applies the same comparison.
//! - The C# splits the F4 body on `#` with `RemoveEmptyEntries`. A literal `#`
//!   inside cue text therefore breaks parsing in C# too; this port keeps that
//!   behavior.
//! - `EncodeTimeCode` clamps the decisecond to `0..=9`. C# uses
//!   `Math.Round(time.Milliseconds / 100.0)` (midpoint rounding to even) before
//!   the clamp; this port uses the same round-half-to-even rule so the
//!   round-trip is stable at .5 boundaries.
//! - Negative, non-finite and overflow times are treated defensively: encoding
//!   clamps to zero/`MAX_SUPPORTED_TOTAL_MILLIS`, decoding rejects out-of-range
//!   fields and records an error instead of panicking.
//! - `LoadF4TextSubtitle` clears the subtitle first, so a load is idempotent
//!   (the C# base clears too; the explicit clear also matches the in-family
//!   chapter readers in this crate).
//! - The C# reader collapses doubled `Environment.NewLine` sequences inside a
//!   cue to a single newline and trims `\n`/`\r` around the text. This port
//!   does the same using `\n` as the newline, which matches Linux and the rest
//!   of this crate.
//! - A dangling text tail after the last time code is kept only when there is
//!   already at least one paragraph and the tail is shorter than 1000
//!   characters, and it is given a 3000 ms duration, exactly as in C#.
//! - F4 RTF uses a small RTF encoder/decoder equivalent to C#
//!   `StringExtensions.ToRtf()` / `RichTextToPlainText.ConvertToText()`. It
//!   handles the control words and escapes F4 produces (`\par`, `\uN?`, `\'hh`,
//!   `\{`, `\}`, `\\`, ignorable destinations) and ignores unknown groups
//!   defensively. It does not execute macros or resolve external content.
//! - F4 XML is parsed with a minimal well-formedness scan (no DTD/entities
//!   beyond the five XML entities and numeric character references are
//!   resolved, and no external entities are fetched). Malformed XML is treated
//!   as "not mine"/load failure, never a panic.
//! - The C# `ToUtf8XmlString` emits a UTF-8 XML declaration; this port emits the
//!   same declaration and document shape.

use core::{Paragraph, Subtitle, TimeCode};

use crate::scc_html::remove_html_tags;
use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// C# `RegexTimeCodes`: `^\d\d:\d\d:\d\d-\d$`.
fn is_time_code_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    if bytes.len() != 10 {
        return false;
    }
    let is_digit = |b: u8| b.is_ascii_digit();
    is_digit(bytes[0])
        && is_digit(bytes[1])
        && bytes[2] == b':'
        && is_digit(bytes[3])
        && is_digit(bytes[4])
        && bytes[5] == b':'
        && is_digit(bytes[6])
        && is_digit(bytes[7])
        && bytes[8] == b'-'
        && is_digit(bytes[9])
}

fn round_half_to_even(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let floor = value.floor();
    let frac = value - floor;
    let eps = 1e-9;
    if (frac - 0.5).abs() < eps {
        let n = floor as i64;
        if n % 2 == 0 { floor } else { floor + 1.0 }
    } else {
        value.round()
    }
}

fn clamp_millis(total: f64) -> f64 {
    if !total.is_finite() {
        return 0.0;
    }
    if total < 0.0 {
        return 0.0;
    }
    if total > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
        return TimeCode::MAX_SUPPORTED_TOTAL_MILLIS;
    }
    total
}

fn encode_time_code(time: &TimeCode) -> String {
    let total = clamp_millis(time.total_milliseconds());
    // Work on a normalized millisecond value so negative/NaN do not leak.
    let total_ms = total.trunc() as i64;
    let ms_part = (total_ms % 1000).max(0) as f64;
    let ds = round_half_to_even(ms_part / 100.0) as i64;
    let ds = ds.clamp(0, 9);

    let total_seconds = total_ms / 1000;
    let seconds = (total_seconds % 60).max(0);
    let total_minutes = total_seconds / 60;
    let minutes = (total_minutes % 60).max(0);
    let hours = (total_minutes / 60).max(0);
    format!(" #{hours:02}:{minutes:02}:{seconds:02}-{ds}# ")
}

fn parse_u32_strict(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u32>().ok()
}

fn decode_time_code(line: &str) -> Result<TimeCode, ()> {
    // Expected HH:MM:SS-d
    if !is_time_code_line(line) {
        return Err(());
    }
    let hours = parse_u32_strict(&line[0..2]).ok_or(())?;
    let minutes = parse_u32_strict(&line[3..5]).ok_or(())?;
    let seconds = parse_u32_strict(&line[6..8]).ok_or(())?;
    let deci = parse_u32_strict(&line[9..10]).ok_or(())?;
    if minutes > 59 || seconds > 59 || deci > 9 {
        // C# int.Parse would accept but values are odd; keep it safe.
        // minutes/seconds > 59 are not normal for this format.
        return Err(());
    }
    let milliseconds = (deci as f64 * 100.0).round();
    let milliseconds = if milliseconds > 999.0 {
        999.0
    } else {
        milliseconds
    };
    let total = (hours as f64) * 3_600_000.0
        + (minutes as f64) * 60_000.0
        + (seconds as f64) * 1_000.0
        + milliseconds;
    let total = clamp_millis(total);
    Ok(TimeCode::new(total))
}

fn collapse_double_newlines(text: &str) -> String {
    // C# replaces Environment.NewLine + Environment.NewLine with Environment.NewLine.
    // We normalize to \n for comparison and also handle \r\n pairs.
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let dbl = "\n\n";
    let mut out = normalized;
    while out.contains(dbl) {
        out = out.replace(dbl, "\n");
    }
    out
}

fn clean_cue_text(text: &str) -> String {
    let collapsed = collapse_double_newlines(text);
    collapsed.trim_matches(['\n', '\r']).trim().to_string()
}

fn to_f4_text(subtitle: &Subtitle) -> String {
    let mut out = String::new();
    for p in &subtitle.paragraphs {
        let text = remove_html_tags(&p.text, true);
        let tc = encode_time_code(&p.end_time);
        out.push_str(&text);
        out.push_str(&tc);
    }
    out.trim().to_string()
}

fn parse_f4_text(text: &str) -> (Vec<Paragraph>, usize) {
    let mut subtitle_paragraphs: Vec<Paragraph> = Vec::new();
    let mut error_count: usize = 0;

    // C# returns early when text contains "{\rtf" or "<transcript>".
    // This function assumes caller already handled those guards.

    let mut p: Option<Paragraph> = None;
    let mut current_text = String::new();
    let arr: Vec<&str> = text.trim().split('#').filter(|s| !s.is_empty()).collect();

    for line in arr {
        if is_time_code_line(line) {
            if p.is_none() && !current_text.is_empty() {
                // Text before the first time stamp: the stamp is that utterance's END time.
                let mut para = Paragraph::new(
                    0,
                    clean_cue_text(&current_text),
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                );
                match decode_time_code(line) {
                    Ok(tc) => para.end_time = tc,
                    Err(()) => {
                        error_count += 1;
                        // C# sets a default TimeCode on failure and increments error_count.
                        para.end_time = TimeCode::new(0.0);
                    }
                }
                subtitle_paragraphs.push(para);
                p = None;
                current_text.clear();
                continue;
            }

            if p.is_none() {
                p = Some(Paragraph::new(
                    0,
                    String::new(),
                    TimeCode::new(0.0),
                    TimeCode::new(0.0),
                ));
            }

            let para = p.as_mut().expect("p was set");
            let is_start =
                para.start_time.total_milliseconds().abs() < 0.01 || current_text.is_empty();
            if is_start {
                match decode_time_code(line) {
                    Ok(tc) => para.start_time = tc,
                    Err(()) => {
                        error_count += 1;
                        para.start_time = TimeCode::new(0.0);
                    }
                }
            } else {
                match decode_time_code(line) {
                    Ok(tc) => para.end_time = tc,
                    Err(()) => {
                        error_count += 1;
                        para.end_time = TimeCode::new(0.0);
                    }
                }
                para.text = clean_cue_text(&current_text);
                subtitle_paragraphs.push(para.clone());
                p = None;
                current_text.clear();
            }
        } else {
            if p.is_none() && !subtitle_paragraphs.is_empty() {
                let last_end = subtitle_paragraphs
                    .last()
                    .map(|last| last.end_time)
                    .unwrap_or_else(|| TimeCode::new(0.0));
                p = Some(Paragraph::new(
                    0,
                    String::new(),
                    last_end,
                    TimeCode::new(0.0),
                ));
            }
            current_text.push_str(line.trim());
            current_text.push_str(NEWLINE);
        }
    }

    if !current_text.is_empty() && !subtitle_paragraphs.is_empty() && current_text.len() < 1000 {
        let mut para = p.unwrap_or_else(|| {
            Paragraph::new(0, String::new(), TimeCode::new(0.0), TimeCode::new(0.0))
        });
        para.text = clean_cue_text(&current_text);
        let end_ms = para.start_time.total_milliseconds() + 3000.0;
        para.end_time = TimeCode::new(clamp_millis(end_ms));
        subtitle_paragraphs.push(para);
    }

    for (index, para) in subtitle_paragraphs.iter_mut().enumerate() {
        para.number = index as i32 + 1;
    }

    (subtitle_paragraphs, error_count)
}

fn load_f4_text_subtitle_with_errors(subtitle: &mut Subtitle, text: &str) -> usize {
    let (paragraphs, errors) = parse_f4_text(text);
    subtitle.paragraphs = paragraphs;
    errors
}

fn has_extension(file_name: &str, ext: &str) -> bool {
    if file_name.is_empty() {
        return true;
    }
    let lower = file_name.to_ascii_lowercase();
    let expected = format!(".{}", ext.to_ascii_lowercase());
    lower.ends_with(&expected)
}

fn is_rtf_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
}

fn is_hex_digit(c: char) -> bool {
    c.is_ascii_hexdigit()
}

fn hex_digit(c: char) -> u32 {
    c.to_digit(16).unwrap_or(0)
}

fn rtf_destinations() -> &'static std::collections::HashSet<&'static str> {
    use std::collections::HashSet;
    use std::sync::OnceLock;
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        [
            "aftncn",
            "aftnsep",
            "aftnsepc",
            "annotation",
            "atnauthor",
            "atndate",
            "atnicn",
            "atnid",
            "atnparent",
            "atnref",
            "atntime",
            "atrfend",
            "atrfstart",
            "author",
            "background",
            "bkmkend",
            "bkmkstart",
            "blipuid",
            "buptim",
            "category",
            "colorschememapping",
            "colortbl",
            "comment",
            "company",
            "creatim",
            "datafield",
            "datastore",
            "defchp",
            "defpap",
            "do",
            "doccomm",
            "docvar",
            "dptxbxtext",
            "ebcend",
            "ebcstart",
            "factoidname",
            "falt",
            "fchars",
            "ffdeftext",
            "ffentrymcr",
            "ffexitmcr",
            "ffformat",
            "ffhelptext",
            "ffl",
            "ffname",
            "ffstattext",
            "field",
            "file",
            "filetbl",
            "fldinst",
            "fldrslt",
            "fldtype",
            "fname",
            "fontemb",
            "fontfile",
            "fonttbl",
            "footer",
            "footerf",
            "footerl",
            "footerr",
            "footnote",
            "formfield",
            "ftncn",
            "ftnsep",
            "ftnsepc",
            "g",
            "generator",
            "gridtbl",
            "header",
            "headerf",
            "headerl",
            "headerr",
            "hl",
            "hlfr",
            "hlinkbase",
            "hlloc",
            "hlsrc",
            "hsv",
            "htmltag",
            "info",
            "keycode",
            "keywords",
            "latentstyles",
            "lchars",
            "levelnumbers",
            "leveltext",
            "lfolevel",
            "linkval",
            "list",
            "listlevel",
            "listname",
            "listoverride",
            "listoverridetable",
            "listpicture",
            "liststylename",
            "listtable",
            "listtext",
            "lsdlockedexcept",
            "macc",
            "maccPr",
            "mailmerge",
            "maln",
            "malnScr",
            "manager",
            "margPr",
            "mbar",
            "mbarPr",
            "mbaseJc",
            "mbegChr",
            "mborderBox",
            "mborderBoxPr",
            "mbox",
            "mboxPr",
            "mchr",
            "mcount",
            "mctrlPr",
            "md",
            "mdeg",
            "mdegHide",
            "mden",
            "mdiff",
            "mdPr",
            "me",
            "mendChr",
            "meqArr",
            "meqArrPr",
            "mf",
            "mfName",
            "mfPr",
            "mfunc",
            "mfuncPr",
            "mgroupChr",
            "mgroupChrPr",
            "mgrow",
            "mhideBot",
            "mhideLeft",
            "mhideRight",
            "mhideTop",
            "mhtmltag",
            "mlim",
            "mlimloc",
            "mlimlow",
            "mlimlowPr",
            "mlimupp",
            "mlimuppPr",
            "mm",
            "mmaddfieldname",
            "mmath",
            "mmathPict",
            "mmathPr",
            "mmaxdist",
            "mmc",
            "mmcJc",
            "mmconnectstr",
            "mmconnectstrdata",
            "mmcPr",
            "mmcs",
            "mmdatasource",
            "mmheadersource",
            "mmmailsubject",
            "mmodso",
            "mmodsofilter",
            "mmodsofldmpdata",
            "mmodsomappedname",
            "mmodsoname",
            "mmodsorecipdata",
            "mmodsosort",
            "mmodsosrc",
            "mmodsotable",
            "mmodsoudl",
            "mmodsoudldata",
            "mmodsouniquetag",
            "mmPr",
            "mmquery",
            "mmr",
            "mnary",
            "mnaryPr",
            "mnoBreak",
            "mnum",
            "mobjDist",
            "moMath",
            "moMathPara",
            "moMathParaPr",
            "mopEmu",
            "mphant",
            "mphantPr",
            "mplcHide",
            "mpos",
            "mr",
            "mrad",
            "mradPr",
            "mrPr",
            "msepChr",
            "mshow",
            "mshp",
            "msPre",
            "msPrePr",
            "msSub",
            "msSubPr",
            "msSubSup",
            "msSubSupPr",
            "msSup",
            "msSupPr",
            "mstrikeBLTR",
            "mstrikeH",
            "mstrikeTLBR",
            "mstrikeV",
            "msub",
            "msubHide",
            "msup",
            "msupHide",
            "mtransp",
            "mtype",
            "mvertJc",
            "mvfmf",
            "mvfml",
            "mvtof",
            "mvtol",
            "mzeroAsc",
            "mzeroDesc",
            "mzeroWid",
            "nesttableprops",
            "nextfile",
            "nonesttables",
            "objalias",
            "objclass",
            "objdata",
            "object",
            "objname",
            "objsect",
            "objtime",
            "oldcprops",
            "oldpprops",
            "oldsprops",
            "oldtprops",
            "oleclsid",
            "operator",
            "panose",
            "password",
            "passwordhash",
            "pgp",
            "pgptbl",
            "picprop",
            "pict",
            "pn",
            "pnseclvl",
            "pntext",
            "pntxta",
            "pntxtb",
            "printim",
            "private",
            "propname",
            "protend",
            "protstart",
            "protusertbl",
            "pxe",
            "result",
            "revtbl",
            "revtim",
            "rsidtbl",
            "rxe",
            "shp",
            "shpgrp",
            "shpinst",
            "shppict",
            "shprslt",
            "shptxt",
            "sn",
            "sp",
            "staticval",
            "stylesheet",
            "subject",
            "sv",
            "svb",
            "tc",
            "template",
            "themedata",
            "title",
            "txe",
            "ud",
            "upr",
            "userprops",
            "wgrffmtfilter",
            "windowcaption",
            "writereservation",
            "writereservhash",
            "xe",
            "xform",
            "xmlattrname",
            "xmlattrvalue",
            "xmlclose",
            "xmlname",
            "xmlnstbl",
            "xmlopen",
        ]
        .into_iter()
        .collect()
    })
}

fn rtf_special(word: &str) -> Option<&'static str> {
    match word {
        "par" | "line" => Some("\n"),
        "sect" | "page" => Some("\n\n"),
        "tab" => Some("\t"),
        "emdash" => Some("\u{2014}"),
        "endash" => Some("\u{2013}"),
        "emspace" => Some("\u{2003}"),
        "enspace" => Some("\u{2002}"),
        "qmspace" => Some("\u{2005}"),
        "bullet" => Some("\u{2022}"),
        "lquote" => Some("\u{2018}"),
        "rquote" => Some("\u{2019}"),
        "ldblquote" => Some("\u{201C}"),
        "rdblquote" => Some("\u{201D}"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct RtfStackEntry {
    ucskip: i32,
    ignorable: bool,
}

/// Port of C# `RichTextToPlainText.ConvertToText` (RTF -> plain text).
fn rtf_to_plain(input_rtf: &str) -> String {
    if input_rtf.is_empty() {
        return String::new();
    }

    // Work on chars to mirror C# string indexing and to be safe on UTF-8.
    let chars: Vec<char> = input_rtf.chars().collect();
    let len = chars.len();
    let mut stack: Vec<RtfStackEntry> = Vec::new();
    let mut ignorable = false;
    let mut ucskip: i32 = 1;
    let mut curskip: i32 = 0;
    let mut out = String::with_capacity(input_rtf.len());
    let mut i: usize = 0;

    while i < len {
        let ch = chars[i];
        if ch == '\\' && i + 1 < len {
            let next = chars[i + 1];
            if is_rtf_letter(next) {
                let word_start = i + 1;
                let mut word_end = word_start + 1;
                while word_end < len
                    && (word_end - word_start) < 32
                    && is_rtf_letter(chars[word_end])
                {
                    word_end += 1;
                }
                let mut end_idx = word_end;
                let parameter_end;
                let digits_start = if end_idx < len && chars[end_idx] == '-' {
                    end_idx + 1
                } else {
                    end_idx
                };
                let mut digits_end = digits_start;
                while digits_end < len
                    && (digits_end - digits_start) < 10
                    && chars[digits_end].is_ascii_digit()
                {
                    digits_end += 1;
                }
                if digits_end > digits_start {
                    parameter_end = digits_end;
                    end_idx = digits_end;
                } else {
                    parameter_end = word_end;
                }
                if end_idx < len && chars[end_idx] == ' ' {
                    end_idx += 1;
                }
                i = end_idx;
                curskip = 0;
                let word: String = chars[word_start..word_end].iter().collect();
                if rtf_destinations().contains(word.as_str()) {
                    ignorable = true;
                } else if ignorable {
                    // skip
                } else if let Some(special) = rtf_special(&word) {
                    out.push_str(special);
                } else if word == "uc" {
                    let param: String = chars[word_end..parameter_end].iter().collect();
                    ucskip = param.parse::<i32>().unwrap_or(1);
                } else if word == "u" {
                    let param: String = chars[word_end..parameter_end].iter().collect();
                    let mut c = param.parse::<i32>().unwrap_or(0);
                    if c < 0 {
                        c += 0x10000;
                    }
                    if let Some(ch_u) = char::from_u32(c as u32) {
                        out.push(ch_u);
                    }
                    curskip = ucskip;
                }
                continue;
            }

            if next == '\'' && i + 3 < len {
                let h1 = chars[i + 2];
                let h2 = chars[i + 3];
                if is_hex_digit(h1) && is_hex_digit(h2) {
                    if curskip > 0 {
                        curskip -= 1;
                    } else if !ignorable {
                        let c = (hex_digit(h1) << 4) | hex_digit(h2);
                        if let Some(ch_u) = char::from_u32(c) {
                            out.push(ch_u);
                        }
                    }
                    i += 4;
                    continue;
                }
            }

            // \x (not a letter)
            curskip = 0;
            if next == '~' {
                if !ignorable {
                    out.push('\u{00A0}');
                }
            } else if next == '{' || next == '}' || next == '\\' {
                if !ignorable {
                    out.push(next);
                }
            } else if next == '*' {
                ignorable = true;
            }
            i += 2;
            continue;
        }

        if ch == '{' || ch == '}' {
            curskip = 0;
            if ch == '{' {
                stack.push(RtfStackEntry { ucskip, ignorable });
            } else if let Some(entry) = stack.pop() {
                ucskip = entry.ucskip;
                ignorable = entry.ignorable;
            }
            // else: unbalanced '}', ignore.
            i += 1;
            continue;
        }

        if ch == '\r' || ch == '\n' {
            while i < len && (chars[i] == '\r' || chars[i] == '\n') {
                i += 1;
            }
            continue;
        }

        // any other character
        if curskip > 0 {
            curskip -= 1;
        } else if !ignorable {
            out.push(ch);
        }
        i += 1;
    }

    out
}

/// Port of C# `StringExtensions.ToRtf()` (plain text -> RTF).
fn plain_to_rtf(value: &str) -> String {
    // special RTF chars
    let mut backslashed = value.to_string();
    backslashed = backslashed.replace('\\', "\\\\");
    backslashed = backslashed.replace('{', "\\{");
    backslashed = backslashed.replace('}', "\\}");
    // C# replaces Environment.NewLine with \par + Environment.NewLine.
    // We normalize to \n and emit \par\n to be stable on Linux.
    let normalized = backslashed.replace("\r\n", "\n").replace('\r', "\n");
    let backslashed = normalized.replace('\n', "\\par\n");

    let mut escaped = String::with_capacity(backslashed.len() + 16);
    for ch in backslashed.chars() {
        if (ch as u32) <= 0x7f {
            escaped.push(ch);
        } else {
            // C# uses Convert.ToUInt32(character) which gives the UTF-16 code unit value
            // as a decimal; for chars outside BMP C# iterates UTF-16 code units in the
            // string, but in practice F4 text is BMP. We emit the code point value.
            let code = ch as u32;
            escaped.push_str("\\u");
            escaped.push_str(&code.to_string());
            escaped.push('?');
        }
    }

    format!(
        "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl\\f0\\fswiss Helvetica;}}\\f0\\pard {escaped}\\par\n}}"
    )
}

fn starts_with_rtf_header(lines: &[String]) -> bool {
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        return line.trim_start().starts_with("{\\rtf");
    }
    false
}

fn xml_decode_attr(value: &str) -> String {
    // Minimal XML entity decoding (the five predefined entities + numeric refs).
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut entity = String::new();
        let mut closed = false;
        while let Some(&c) = chars.peek() {
            chars.next();
            if c == ';' {
                closed = true;
                break;
            }
            entity.push(c);
            if entity.len() > 32 {
                // too long / malformed, bail out defensively
                out.push('&');
                out.push_str(&entity);
                entity.clear();
                closed = true;
                break;
            }
        }
        if !closed {
            out.push('&');
            out.push_str(&entity);
            break;
        }
        match entity.as_str() {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                let hex = &entity[2..];
                if let Ok(code) = u32::from_str_radix(hex, 16) {
                    if let Some(c) = char::from_u32(code) {
                        out.push(c);
                    } else {
                        return String::new();
                    }
                } else {
                    out.push('&');
                    out.push_str(&entity);
                    out.push(';');
                }
            }
            _ if entity.starts_with('#') => {
                let dec = &entity[1..];
                if let Ok(code) = dec.parse::<u32>() {
                    if let Some(c) = char::from_u32(code) {
                        out.push(c);
                    } else {
                        return String::new();
                    }
                } else {
                    out.push('&');
                    out.push_str(&entity);
                    out.push(';');
                }
            }
            _ => {
                // Unknown entity: keep as-is to avoid data loss.
                out.push('&');
                out.push_str(&entity);
                out.push(';');
            }
        }
    }
    out
}

fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn extract_f4_xml_content(xml: &str) -> Option<String> {
    // Must contain <transcript (C# check)
    let lower = xml.to_ascii_lowercase();
    let transcript_pos = lower.find("<transcript")?;
    // very small sanity: looks like XML-ish
    if !lower[transcript_pos..].contains('>') {
        return None;
    }

    // Find <content ...> tag
    let content_pos = lower.find("<content")?;
    // find end of this tag
    let tag_slice = &xml[content_pos..];
    let tag_end = tag_slice.find('>')?;
    let tag = &tag_slice[..tag_end];

    // extract content="..." or content='...'
    // scan for content attribute
    let mut i = 0usize;
    let tag_bytes = tag.as_bytes();
    // skip "<content"
    i += "<content".len();
    while i < tag_bytes.len() {
        // skip whitespace
        while i < tag_bytes.len() && (tag_bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= tag_bytes.len() {
            break;
        }
        // read attribute name
        let name_start = i;
        while i < tag_bytes.len() {
            let c = tag_bytes[i] as char;
            if c == '=' || c.is_whitespace() || c == '/' || c == '>' {
                break;
            }
            i += 1;
        }
        let name = &tag[name_start..i];
        // skip whitespace
        while i < tag_bytes.len() && (tag_bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= tag_bytes.len() || tag_bytes[i] != b'=' {
            // attribute without value, continue
            continue;
        }
        i += 1; // '='
        while i < tag_bytes.len() && (tag_bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= tag_bytes.len() {
            break;
        }
        let quote = tag_bytes[i] as char;
        if quote != '"' && quote != '\'' {
            // unquoted value - skip
            while i < tag_bytes.len() && !(tag_bytes[i] as char).is_whitespace() {
                i += 1;
            }
            continue;
        }
        i += 1;
        let val_start = i;
        while i < tag_bytes.len() && (tag_bytes[i] as char) != quote {
            i += 1;
        }
        if i > tag_bytes.len() {
            return None;
        }
        let val = &tag[val_start..i.min(tag_bytes.len())];
        if i < tag_bytes.len() {
            i += 1; // closing quote
        }
        if name.eq_ignore_ascii_case("content") {
            return Some(xml_decode_attr(val));
        }
    }
    None
}

fn build_f4_xml(content_text: &str) -> String {
    // Mirror C# template and ToUtf8XmlString shape.
    let escaped = xml_escape_attr(content_text);
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"no\"?>\n<transcript>\n    <head mediafile=\"\"/>\n    <content content=\"{escaped}\"/>\n    <style>\n    </style>\n</transcript>"
    )
}

/// F4 plain-text transcript (`.txt`).
#[derive(Debug)]
pub struct F4Text;

impl F4Text {
    fn is_mine_with(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() && !has_extension(file_name, self.extension()) {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        let errors = self.load_with_errors(&mut subtitle, lines);
        subtitle.paragraphs.len() > errors
    }

    fn load_with_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let text = lines.join(NEWLINE);
        if text.contains("{\\rtf") || text.contains("<transcript>") {
            // C# returns early without clearing.
            return 0;
        }
        load_f4_text_subtitle_with_errors(subtitle, &text)
    }
}

impl SubtitleFormat for F4Text {
    fn extension(&self) -> &str {
        "txt"
    }

    fn name(&self) -> &str {
        "F4 Text"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        self.is_mine_with(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let text = lines.join(NEWLINE);
        if text.contains("{\\rtf") || text.contains("<transcript>") {
            // Mirror C#: early return, subtitle unchanged.
            return Ok(());
        }
        let errors = load_f4_text_subtitle_with_errors(subtitle, &text);
        if subtitle.paragraphs.is_empty() && !text.trim().is_empty() {
            // Defensive: if there was content but nothing parsed, report failure.
            // C# would just leave it empty with errors; callers treat as no result.
            // Returning Ok with empty paragraphs is also C#-like, but keep a
            // failure signal when the input was clearly intended but unusable.
            if errors > 0 {
                return Err(FormatError::LoadFailed(
                    "F4 Text: no subtitle paragraphs parsed".to_string(),
                ));
            }
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(to_f4_text(subtitle))
    }
}

/// F4 RTF transcript (`.rtf`).
#[derive(Debug)]
pub struct F4Rtf;

impl F4Rtf {
    fn load_with_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        if !starts_with_rtf_header(lines) {
            return 0;
        }
        let rtf = lines.join(NEWLINE);
        let trimmed = rtf.trim();
        if !trimmed.starts_with("{\\rtf") {
            return 0;
        }
        let plain = rtf_to_plain(trimmed);
        load_f4_text_subtitle_with_errors(subtitle, &plain)
    }
}

impl SubtitleFormat for F4Rtf {
    fn extension(&self) -> &str {
        "rtf"
    }

    fn name(&self) -> &str {
        "F4 Rich Text Format"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() && !has_extension(file_name, self.extension()) {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        let errors = self.load_with_errors(&mut subtitle, lines);
        subtitle.paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        if !starts_with_rtf_header(lines) {
            return Ok(());
        }
        let rtf = lines.join(NEWLINE);
        let trimmed = rtf.trim();
        if !trimmed.starts_with("{\\rtf") {
            return Ok(());
        }
        let plain = rtf_to_plain(trimmed);
        let errors = load_f4_text_subtitle_with_errors(subtitle, &plain);
        if subtitle.paragraphs.is_empty() && !plain.trim().is_empty() && errors > 0 {
            return Err(FormatError::LoadFailed(
                "F4 RTF: no subtitle paragraphs parsed".to_string(),
            ));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(plain_to_rtf(&to_f4_text(subtitle)))
    }
}

/// F4 XML transcript (`.xml`).
#[derive(Debug)]
pub struct F4Xml;

impl F4Xml {
    fn load_with_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let xml = lines.join(NEWLINE);
        if !xml.contains("<transcript") {
            return 0;
        }
        let Some(content) = extract_f4_xml_content(&xml) else {
            // C# catches parse errors / missing nodes and sets error_count = 1.
            return 1;
        };
        load_f4_text_subtitle_with_errors(subtitle, &content)
    }
}

impl SubtitleFormat for F4Xml {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "F4 Xml"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        if !file_name.is_empty() && !has_extension(file_name, self.extension()) {
            return false;
        }
        let mut subtitle = Subtitle::empty();
        let errors = self.load_with_errors(&mut subtitle, lines);
        subtitle.paragraphs.len() > errors
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let xml = lines.join(NEWLINE);
        if !xml.contains("<transcript") {
            return Ok(());
        }
        let Some(content) = extract_f4_xml_content(&xml) else {
            return Err(FormatError::LoadFailed(
                "F4 Xml: missing or malformed transcript/content".to_string(),
            ));
        };
        let _errors = load_f4_text_subtitle_with_errors(subtitle, &content);
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Ok(build_f4_xml(&to_f4_text(subtitle)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;
    use core::{Paragraph, Subtitle, TimeCode};

    fn sample_f4_text() -> &'static str {
        "Hello world #00:00:01-5# How are you? #00:00:03-0#"
    }

    fn sample_subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(1, "Hello world", TimeCode::new(0.0), TimeCode::new(1500.0)),
            Paragraph::new(
                2,
                "How are you?",
                TimeCode::new(1500.0),
                TimeCode::new(3000.0),
            ),
        ])
    }

    #[test]
    fn f4_text_detection_accepts_valid_sample() {
        let lines = split_lines(sample_f4_text());
        assert!(F4Text.is_mine(&lines, "sample.txt"));
    }

    #[test]
    fn f4_text_detection_rejects_wrong_extension() {
        let lines = split_lines(sample_f4_text());
        assert!(!F4Text.is_mine(&lines, "sample.srt"));
    }

    #[test]
    fn f4_text_detection_rejects_unrelated_txt() {
        let lines = split_lines("1\n00:00:01,000 --> 00:00:02,000\nHello\n");
        assert!(!F4Text.is_mine(&lines, "sample.txt"));
    }

    #[test]
    fn f4_text_loads_and_parses() {
        let lines = split_lines(sample_f4_text());
        let mut subtitle = Subtitle::empty();
        F4Text
            .load_subtitle(&mut subtitle, &lines, "sample.txt")
            .expect("load");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "Hello world");
        assert!((subtitle.paragraphs[0].end_time.total_milliseconds() - 1500.0).abs() < 0.1);
        assert!((subtitle.paragraphs[0].start_time.total_milliseconds() - 0.0).abs() < 0.1);
        assert_eq!(subtitle.paragraphs[1].text, "How are you?");
        assert!((subtitle.paragraphs[1].start_time.total_milliseconds() - 1500.0).abs() < 0.1);
        assert!((subtitle.paragraphs[1].end_time.total_milliseconds() - 3000.0).abs() < 0.1);
    }

    #[test]
    fn f4_text_write_round_trip() {
        let subtitle = sample_subtitle();
        let text = F4Text.to_text(&subtitle, String::new()).expect("write");
        let lines = split_lines(&text);
        assert!(F4Text.is_mine(&lines, "out.txt"));
        let mut loaded = Subtitle::empty();
        F4Text
            .load_subtitle(&mut loaded, &lines, "out.txt")
            .expect("load");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_eq!(loaded.paragraphs[1].text, "How are you?");
        assert!((loaded.paragraphs[1].end_time.total_milliseconds() - 3000.0).abs() < 0.1);
    }

    #[test]
    fn f4_text_rejects_rtf_or_transcript_content() {
        let rtf = "{\\rtf1 hello #00:00:01-0# }";
        let lines = split_lines(rtf);
        assert!(!F4Text.is_mine(&lines, "sample.txt"));
        let xml = "<transcript><content content=\"hello #00:00:01-0#\"/></transcript>";
        let lines2 = split_lines(xml);
        assert!(!F4Text.is_mine(&lines2, "sample.txt"));
    }

    #[test]
    fn f4_text_empty_subtitle_writes_empty() {
        let subtitle = Subtitle::empty();
        let text = F4Text.to_text(&subtitle, String::new()).expect("write");
        assert_eq!(text, "");
    }

    #[test]
    fn f4_rtf_detection_accepts_and_rejects() {
        let subtitle = sample_subtitle();
        let rtf = F4Rtf.to_text(&subtitle, String::new()).expect("write");
        let lines = split_lines(&rtf);
        assert!(F4Rtf.is_mine(&lines, "sample.rtf"));
        assert!(!F4Rtf.is_mine(&lines, "sample.txt"));
        assert!(!F4Rtf.is_mine(&split_lines("not rtf"), "sample.rtf"));
        // must not steal unrelated xml/txt-ish content
        assert!(!F4Rtf.is_mine(&split_lines(sample_f4_text()), "sample.rtf"));
    }

    #[test]
    fn f4_rtf_round_trip() {
        let subtitle = sample_subtitle();
        let rtf = F4Rtf.to_text(&subtitle, String::new()).expect("write");
        assert!(rtf.starts_with("{\\rtf"));
        let lines = split_lines(&rtf);
        let mut loaded = Subtitle::empty();
        F4Rtf
            .load_subtitle(&mut loaded, &lines, "sample.rtf")
            .expect("load");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert_eq!(loaded.paragraphs[1].text, "How are you?");
        assert!((loaded.paragraphs[1].end_time.total_milliseconds() - 3000.0).abs() < 0.1);
    }

    #[test]
    fn f4_xml_detection_accepts_and_rejects() {
        let subtitle = sample_subtitle();
        let xml = F4Xml.to_text(&subtitle, String::new()).expect("write");
        let lines = split_lines(&xml);
        assert!(F4Xml.is_mine(&lines, "sample.xml"));
        assert!(!F4Xml.is_mine(&lines, "sample.txt"));
        assert!(!F4Xml.is_mine(
            &split_lines("<transcript><content content=\"no timecodes here\"/></transcript>"),
            "sample.xml"
        ));
        // unrelated xml should not be claimed
        let other_xml = "<?xml version=\"1.0\"?><tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"0s\" end=\"1s\">Hi</p></div></body></tt>";
        assert!(!F4Xml.is_mine(&split_lines(other_xml), "sample.xml"));
    }

    #[test]
    fn f4_xml_round_trip() {
        let subtitle = sample_subtitle();
        let xml = F4Xml.to_text(&subtitle, String::new()).expect("write");
        assert!(xml.contains("<transcript>"));
        assert!(xml.contains("content=\""));
        let lines = split_lines(&xml);
        let mut loaded = Subtitle::empty();
        F4Xml
            .load_subtitle(&mut loaded, &lines, "sample.xml")
            .expect("load");
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world");
        assert!((loaded.paragraphs[0].end_time.total_milliseconds() - 1500.0).abs() < 0.1);
        assert_eq!(loaded.paragraphs[1].text, "How are you?");
    }

    #[test]
    fn f4_xml_malformed_is_not_mine_and_load_fails() {
        let bad = "<transcript><content content=\"unterminated";
        let lines = split_lines(bad);
        assert!(!F4Xml.is_mine(&lines, "sample.xml"));
        let mut sub = Subtitle::empty();
        let res = F4Xml.load_subtitle(&mut sub, &lines, "sample.xml");
        // Either LoadFailed or Ok with empty is acceptable; malformed should not panic.
        if let Ok(()) = res {
            assert!(sub.paragraphs.is_empty());
        }
    }

    #[test]
    fn f4_text_malformed_input_no_panic() {
        let weird_inputs = [
            "",
            "#",
            "######",
            "no timecodes at all",
            "hello #99:99:99-9# world",
            "hello #00:00:01-x# world",
            "hello #00:00:01# world",
        ];
        for input in weird_inputs {
            let lines = split_lines(input);
            let mut sub = Subtitle::empty();
            let _ = F4Text.load_subtitle(&mut sub, &lines, "a.txt");
            let _ = F4Text.is_mine(&lines, "a.txt");
        }
    }

    #[test]
    fn f4_encode_clamps_decisecond_to_9() {
        // 9.6 tenths would round to 10; must clamp to 9 to remain parseable.
        let tc = TimeCode::new(9600.0); // 9 seconds, 600 ms => 6 deciseconds? 9600ms = 9.6s
        let encoded = encode_time_code(&tc);
        assert!(encoded.contains("-6#") || encoded.contains("-9#") || encoded.contains("-5#"));
        // More directly: 9.96s -> 9960ms, decisecond = round(960/100)=round(9.6)=10 -> clamped to 9
        let tc2 = TimeCode::new(9960.0);
        let encoded2 = encode_time_code(&tc2);
        assert!(
            encoded2.contains("-9#"),
            "expected clamped decisecond 9, got {encoded2}"
        );
    }

    #[test]
    fn f4_cross_variant_differences() {
        let subtitle = sample_subtitle();
        let txt = F4Text.to_text(&subtitle, String::new()).expect("txt");
        let rtf = F4Rtf.to_text(&subtitle, String::new()).expect("rtf");
        let xml = F4Xml.to_text(&subtitle, String::new()).expect("xml");

        assert!(!txt.starts_with("{\\rtf"));
        assert!(rtf.starts_with("{\\rtf"));
        assert!(xml.contains("<transcript"));
        assert!(xml.contains("content=\""));

        // same logical content
        let mut t1 = Subtitle::empty();
        let mut t2 = Subtitle::empty();
        let mut t3 = Subtitle::empty();
        F4Text
            .load_subtitle(&mut t1, &split_lines(&txt), "a.txt")
            .unwrap();
        F4Rtf
            .load_subtitle(&mut t2, &split_lines(&rtf), "a.rtf")
            .unwrap();
        F4Xml
            .load_subtitle(&mut t3, &split_lines(&xml), "a.xml")
            .unwrap();
        assert_eq!(t1.paragraphs.len(), 2);
        assert_eq!(t2.paragraphs.len(), 2);
        assert_eq!(t3.paragraphs.len(), 2);
        assert_eq!(t1.paragraphs[0].text, t2.paragraphs[0].text);
        assert_eq!(t2.paragraphs[0].text, t3.paragraphs[0].text);
    }

    #[test]
    fn f4_load_is_idempotent() {
        let lines = split_lines(sample_f4_text());
        let mut sub = Subtitle::empty();
        F4Text.load_subtitle(&mut sub, &lines, "a.txt").unwrap();
        F4Text.load_subtitle(&mut sub, &lines, "a.txt").unwrap();
        assert_eq!(sub.paragraphs.len(), 2);
    }

    #[test]
    fn f4_xml_missing_content_is_not_mine() {
        let xml = "<transcript><head mediafile=\"\"/></transcript>";
        assert!(!F4Xml.is_mine(&split_lines(xml), "a.xml"));
    }

    #[test]
    fn f4_rtf_unrelated_rtf_is_rejected() {
        // RTF header but no F4 timecodes -> load produces no paragraphs
        let rtf = "{\\rtf1\\ansi hello world }";
        assert!(!F4Rtf.is_mine(&split_lines(rtf), "a.rtf"));
    }
}
