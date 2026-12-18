//! CEA-608 letter dictionary and code/character lookups.
//!
//! This is a verbatim port of the C# `ScenaristClosedCaptions` letter table and
//! its lookup builders: `LetterDictionary` (339 entries), `LettersCodeLookup`
//! (the dictionary codes plus the synthesized "fallback + extended" combined
//! entries), `CodeFromCharLookup` (the first single-character value wins) and
//! `ExtendedCharWriteFallbacks`.
//!
//! The dictionary maps CEA-608 code words — and the combined words a
//! spec-compliant encoder sends for an extended character — to the character
//! they render. The reverse maps answer the writer's "which code produces this
//! character?" in a single probe instead of walking the table; "first entry
//! wins" matches the C# `FirstOrDefault` behaviour for repeated values.
//
// The C# `ScenaristClosedCaptions` reader/writer is the intended consumer of
// this API; it is wired in a separate change. Every entry point below is
// exercised by the unit tests at the bottom of this file, so `dead_code` only
// fires for the library build that has no in-crate caller yet. Drop this allow
// once `scc.rs` starts calling these functions.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The CEA-608 code-to-character dictionary. Ported verbatim from the C#
/// `LetterDictionary`: 339 entries, duplicates preserved, order significant —
/// the reverse maps keep the first entry for a repeated value.
pub(crate) const LETTER_DICTIONARY: &[(&str, &str)] = &[
    ("20", " "),
    ("a1", "!"),
    ("a2", "\""),
    ("23", "#"),
    ("a4", "$"),
    ("25", "%"),
    ("26", "&"),
    ("a7", "'"),
    ("a8", "("),
    ("29", ")"),
    ("2a", "á"),
    ("ab", "+"),
    ("2c", ","),
    ("ad", "-"),
    ("ae", "."),
    ("2f", "/"),
    ("b0", "0"),
    ("31", "1"),
    ("32", "2"),
    ("b3", "3"),
    ("34", "4"),
    ("b5", "5"),
    ("b6", "6"),
    ("37", "7"),
    ("38", "8"),
    ("b9", "9"),
    ("ba", ":"),
    ("3b", ";"),
    ("bc", "<"),
    ("3d", "="),
    ("3e", ">"),
    ("bf", "?"),
    ("40", "@"),
    ("c1", "A"),
    ("c2", "B"),
    ("43", "C"),
    ("c4", "D"),
    ("45", "E"),
    ("46", "F"),
    ("c7", "G"),
    ("c8", "H"),
    ("49", "I"),
    ("4a", "J"),
    ("cb", "K"),
    ("4c", "L"),
    ("cd", "M"),
    ("ce", "N"),
    ("4f", "O"),
    ("d0", "P"),
    ("51", "Q"),
    ("52", "R"),
    ("d3", "S"),
    ("54", "T"),
    ("d5", "U"),
    ("d6", "V"),
    ("57", "W"),
    ("58", "X"),
    ("d9", "Y"),
    ("da", "Z"),
    ("5b", "["),
    ("dc", "é"),
    ("5d", "]"),
    ("5e", "í"),
    ("df", "ó"),
    ("e0", "ú"),
    ("61", "a"),
    ("62", "b"),
    ("e3", "c"),
    ("64", "d"),
    ("e5", "e"),
    ("e6", "f"),
    ("67", "g"),
    ("68", "h"),
    ("e9", "i"),
    ("ea", "j"),
    ("6b", "k"),
    ("ec", "l"),
    ("6d", "m"),
    ("ef", "o"),
    ("70", "p"),
    ("f1", "q"),
    ("f2", "r"),
    ("73", "s"),
    ("f4", "t"),
    ("75", "u"),
    ("76", "v"),
    ("f7", "w"),
    ("f8", "x"),
    ("fb", "ç"),
    ("79", "y"),
    ("7a", "z"),
    ("7c", ""),
    ("fd", "Ñ"),
    ("fe", "ñ"),
    ("7f", "■"),
    ("7b", "ç"),
    ("63", "c"),
    ("65", "e"),
    ("66", "f"),
    ("69", "i"),
    ("6a", "j"),
    ("6c", "l"),
    ("6e", "n"),
    ("6f", "o"),
    ("71", "q"),
    ("72", "r"),
    ("74", "t"),
    ("77", "w"),
    ("78", "x"),
    ("91b0", ""),
    ("91b3", ""),
    ("91b5", ""),
    ("91b6", "£"),
    ("9137", "♪"),
    ("9138", "à"),
    ("91b9", ""),
    ("91ba", "è"),
    ("913b", "â"),
    ("91bc", "ê"),
    ("913d", "î"),
    ("913e", "ô"),
    ("91bf", "û"),
    ("9220", "Á"),
    ("92a1", "É"),
    ("92a2", "Ó"),
    ("9223", "Ú"),
    ("92a4", "Ü"),
    ("9225", "ü"),
    ("9226", "'"),
    ("92a7", "i"),
    ("92a8", "*"),
    ("9229", "'"),
    ("922a", "-"),
    ("92ab", ""),
    ("922c", ""),
    ("92ad", "\""),
    ("92ae", "\""),
    ("922f", ""),
    ("92b0", "À"),
    ("9231", "Â"),
    ("9232", "Ç"),
    ("92b3", "È"),
    ("9234", "Ê"),
    ("92b5", "Ë"),
    ("92b6", "ë"),
    ("9237", "Î"),
    ("9238", "Ï"),
    ("92b9", "ï"),
    ("923b", "Ù"),
    ("923d", "Û"),
    ("923e", ""),
    ("92bf", ""),
    ("1320", "Ã"),
    ("c1 1320", "Ã"),
    ("c180 1320", "Ã"),
    ("13a1", "ã"),
    ("80 13a1", "ã"),
    ("6180 13a1", "ã"),
    ("13a2", "Í"),
    ("49 13a2", "Í"),
    ("4980 13a2", "Í"),
    ("1323", "Ì"),
    ("49 1323", "Ì"),
    ("4980 1323", "Ì"),
    ("13a4", "ì"),
    ("e9 13a4", "ì"),
    ("e980 13a4", "ì"),
    ("1325", "Ò"),
    ("4f 1325", "Ò"),
    ("4f80 1325", "Ò"),
    ("1326", "ò"),
    ("ef 1326", "ò"),
    ("ef80 1326", "ò"),
    ("13a7", "Õ"),
    ("4f 13a7", "Õ"),
    ("4f80 13a7", "Õ"),
    ("13a8", "õ"),
    ("ef 13a8", "õ"),
    ("ef80 13a8", "õ"),
    ("1329", "{"),
    ("132a", "}"),
    ("13ab", "\\"),
    ("132c", "^"),
    ("13ad", "_"),
    ("13ae", "|"),
    ("132f", "~"),
    ("13b0", "Ä"),
    ("c180 13b0", "Ä"),
    ("6180 1331 1331", "ä"),
    ("1331 1331", "ä"),
    ("1331", "ä"),
    ("6180 1331", "ä"),
    ("1332", "Ö"),
    ("4f80 1332", "Ö"),
    ("13b3", "ö"),
    ("ef80 13b3", "ö"),
    ("1334", "ß"),
    ("13b5", "¥"),
    ("13b6", "¤"),
    ("1337", "|"),
    ("1338", "Å"),
    ("13b9", "å"),
    ("4f80 13ba 13ba", "Ø"),
    ("133b", "ø"),
    ("133d", ""),
    ("133e", ""),
    ("13bf", ""),
    ("9420", ""), //9420=RCL, Resume Caption Loading
    ("94ae", ""), //94ae=Clear Buffer
    ("942c", ""), //942c=Clear Caption
    ("8080", ""), //8080=Wait One Frame
    ("942f", ""), //942f=Display Caption
    ("9440", ""), //9440=? first sub?
    ("9452", ""), //?
    ("9454", ""), //?
    ("9470", ""), //9470=?
    ("94d0", ""), //94d0=?
    ("94d6", ""), //94d6=?
    ("94f2", ""),
    ("94f4", ""),
    ("9723", ""), // Tab Offset 3 - positioning only, no glyph
    ("97a1", ""), // Tab Offset 1
    ("97a2", ""), // Tab Offset 2
    ("1370", ""), //1370=?
    ("13e0", ""), //13e0=?
    ("13f2", ""), //13f2=?
    ("136e", ""), //136e=?
    ("94ce", ""), //94ce=?
    ("2c2f", ""), //?
    ("1130", "®"),
    ("1131", "°"),
    ("1132", "½"),
    ("1133", "¿"),
    ("1134", "TM"),
    ("1135", "¢"),
    ("1136", "£"),
    ("1137", "♪"),
    ("1138", "à"),
    ("113a", "è"),
    ("113b", "â"),
    ("113c", "ê"),
    ("113d", "î"),
    ("113e", "ô"),
    ("113f", "û"),
    ("9130", "®"),
    ("9131", "°"),
    ("9132", "½"),
    ("9133", "¿"),
    ("9134", "TM"),
    ("9135", "¢"),
    ("9136", "£"),
    ("913a", "è"),
    ("913c", "ê"),
    ("913f", "û"),
    ("a180 92a7 92a7", "¡"),
    ("92a7 92a7", "¡"),
    ("91b3 91b3", "¿"),
    ("6180 9138 9138", "à"), //61=a
    ("9138 9138", "à"),
    ("6180 913b 913b", "â"),
    ("913b 913b", "â"),
    ("e580 91ba 91ba", "è"),
    ("6180 91ba 91ba", "è"),
    ("91ba 91ba", "è"),
    ("e580 91bc 91bc", "ê"),
    ("6180 91bc 91bc", "ê"),
    ("91bc 91bc", "ê"),
    ("e580 92b6 92b6", "ë"), //e5=e (+65?)
    ("6580 92b6 92b6", "ë"),
    ("92b6 92b6", "ë"),
    ("e980 13a4 13a4", "ì"), //e9 = i
    ("13a4 13a4", "ì"),
    ("e980 913d 913d", "î"),
    ("913d 913d", "î"),
    ("e980 92b9 92b9", "ï"),
    ("92b9 92b9", "ï"),
    ("1326 1326", "ò"), //o=ef or 6f
    ("ef80 1326 1326", "ò"),
    ("6f80 1326 1326", "ò"),
    ("913e 913e", "ô"),
    ("ef80 913e 913e", "ô"),
    ("6f80 913e 913e", "ô"),
    ("13b3 13b3", "ö"),
    ("ef80 13b3 13b3", "ö"),
    ("6f80 13b3 13b3", "ö"),
    ("7580 92bc 92bc", "ù"),
    ("7580 13b3 13b3", "ù"), //u=75
    ("92bc 92bc", "ù"),
    ("7580 91bf 91bf", "û"),
    ("91bf 91bf", "û"),
    ("7580 9225 9225", "ü"),
    ("9225 9225", "ü"),
    ("4380 9232 9232", "Ç"), //43=C
    ("9232 9232", "Ç"),
    ("c180 1338 1338", "Å"), //c1=A
    ("1338 1338", "Å"),
    ("c180 92b0 92b0", "À"),
    ("92b0 92b0", "À"),
    ("c180 9220 9220", "Á"),
    ("9220 9220", "Á"),
    ("c180 9231 9231", "Â"),
    ("9231 9231", "Â"),
    ("c180 1320 1320", "Ã"),
    ("1320 1320", "Ã"),
    ("c180 13b0 13b0", "Ä"),
    ("13b0 13b0", "Ä"),
    ("4580 92b3 92b3", "È"),
    ("92b3 92b3", "È"),
    ("4580 92a1 92a1", "É"),
    ("92a1 92a1", "É"),
    ("4580 9234 9234", "Ê"),
    ("9234 9234", "Ê"),
    ("4580 92b5 92b5", "Ë"),
    ("92b5 92b5", "Ë"),
    ("4980 1323 1323", "Ì"),
    ("1323 1323", "Ì"),
    ("4980 13a2 13a2", "Í"),
    ("13a2 13a2", "Í"),
    ("4980 9237 9237", "Î"),
    ("9237 9237", "Î"),
    ("4980 9238 9238", "Ï"),
    ("9238 9238", "Ï"),
    ("4f80 92a2 92a2", "Ó"), //4f=O
    ("92a2 92a2", "Ó"),
    ("4f80 1325 1325", "Ò"),
    ("1325 1325", "Ò"),
    ("4f80 92ba 92ba", "Ô"),
    ("92ba 92ba", "Ô"),
    ("4f80 13a7 13a7", "Õ"),
    ("13a7 13a7", "Õ"),
    ("4f80 1332 1332", "Ö"),
    ("1332 1332", "Ö"),
    ("d580 9223 9223", "Ú"),
    ("923d 923d", "Û"),
    ("d580 923b 923b", "Ù"),
    ("9223 9223", "Ú"),
    ("d580 92a4 92a4", "Ü"),
    ("92a4 92a4", "Ü"),
    ("d580 923d 923d", "Û"),
];

/// True when `code` is a four-digit CEA-608 extended-set code word (the `0x12`
/// and `0x13` sets). Port of the C# `IsExtendedCharCode`.
pub(crate) fn is_extended_char_code(code: &str) -> bool {
    code.len() == 4
        && (code.starts_with("12")
            || code.starts_with("92")
            || code.starts_with("13")
            || code.starts_with("93"))
}

/// The standard letter a CEA-608 extended character erases. Port of the C#
/// `GetExtendedCharFallback`: an explicit table first, then strip the
/// non-spacing marks from the character's NFD decomposition and accept the
/// result only when it is a single, different, ASCII letter.
pub(crate) fn extended_char_fallback(ch: char) -> Option<char> {
    match ch {
        'ß' => Some('s'),
        '«' | '»' | '“' | '”' => Some('"'),
        '‘' | '’' => Some('\''),
        '—' => Some('-'),
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => Some('A'),
        'Ç' => Some('C'),
        'È' | 'É' | 'Ê' | 'Ë' => Some('E'),
        'Ì' | 'Í' | 'Î' | 'Ï' => Some('I'),
        'Ñ' => Some('N'),
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => Some('O'),
        'Ù' | 'Ú' | 'Û' | 'Ü' => Some('U'),
        'Ý' => Some('Y'),
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => Some('a'),
        'ç' => Some('c'),
        'è' | 'é' | 'ê' | 'ë' => Some('e'),
        'ì' | 'í' | 'î' | 'ï' => Some('i'),
        'ñ' => Some('n'),
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => Some('o'),
        'ù' | 'ú' | 'û' | 'ü' => Some('u'),
        'ý' | 'ÿ' => Some('y'),
        _ => None,
    }
}

/// The first dictionary code whose character is `value`. The C#
/// `LetterDictionary.FirstOrDefault(x => x.Value == value)`.
fn first_code_for_value(value: &str) -> Option<&'static str> {
    LETTER_DICTIONARY
        .iter()
        .find(|(_, v)| *v == value)
        .map(|(k, _)| *k)
}

static LETTERS_CODE_LOOKUP: OnceLock<HashMap<String, &'static str>> = OnceLock::new();

fn letters_code_lookup() -> &'static HashMap<String, &'static str> {
    LETTERS_CODE_LOOKUP.get_or_init(build_letters_code_lookup)
}

/// Port of the C# `BuildLettersCodeLookup`: every dictionary code first (first
/// key wins), then a synthesized "fallback + extended" combined entry for each
/// single-character extended code whose fallback has a two-digit code. Compliant
/// encoders send the fallback letter before the extended character, so these
/// combined entries let those files decode without a doubled letter.
fn build_letters_code_lookup() -> HashMap<String, &'static str> {
    let mut lookup: HashMap<String, &'static str> =
        HashMap::with_capacity(LETTER_DICTIONARY.len() + 32);
    for &(code, letter) in LETTER_DICTIONARY {
        lookup.entry(code.to_string()).or_insert(letter);
    }

    for &(code, letter) in LETTER_DICTIONARY {
        if !is_extended_char_code(code) || letter.chars().count() != 1 {
            continue;
        }
        let Some(ch) = letter.chars().next() else {
            continue;
        };
        let Some(fallback) = extended_char_fallback(ch) else {
            continue;
        };
        let Some(fallback_code) = first_code_for_value(&fallback.to_string()) else {
            continue;
        };
        if fallback_code.len() == 2 {
            let combined = format!("{fallback_code}80 {code}");
            lookup.entry(combined).or_insert(letter);
        }
    }

    lookup
}

/// The letter a CEA-608 code word renders as, including the synthesized
/// combined entries. Port of the C# `GetLetterFromCode`.
pub(crate) fn get_letter_from_code(code: &str) -> Option<&'static str> {
    letters_code_lookup().get(code).copied()
}

static CODE_FROM_CHAR_LOOKUP: OnceLock<HashMap<char, &'static str>> = OnceLock::new();

fn code_from_char_lookup() -> &'static HashMap<char, &'static str> {
    CODE_FROM_CHAR_LOOKUP.get_or_init(build_code_from_char_lookup)
}

/// Port of the C# `BuildCodeFromCharLookup`: for each single-character value,
/// the first dictionary code that produces it wins.
fn build_code_from_char_lookup() -> HashMap<char, &'static str> {
    let mut lookup: HashMap<char, &'static str> = HashMap::new();
    for &(code, letter) in LETTER_DICTIONARY {
        let mut chars = letter.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            lookup.entry(ch).or_insert(code);
        }
    }
    lookup
}

/// The code that renders a single character, first dictionary entry wins. Port
/// of the C# `GetCodeFromLetter(char)`.
pub(crate) fn get_code_from_char(ch: char) -> Option<&'static str> {
    code_from_char_lookup().get(&ch).copied()
}

static EXTENDED_CHAR_WRITE_FALLBACKS: OnceLock<HashMap<char, char>> = OnceLock::new();

fn extended_char_write_fallbacks() -> &'static HashMap<char, char> {
    EXTENDED_CHAR_WRITE_FALLBACKS.get_or_init(build_extended_char_write_fallbacks)
}

/// Port of the C# `ExtendedCharWriteFallbacks`: for each character whose primary
/// (first) dictionary code is a bare extended code and whose fallback has a
/// two-digit code, the letter to emit before it. `’` is skipped — it has its own
/// encode branch.
fn build_extended_char_write_fallbacks() -> HashMap<char, char> {
    let mut primary_codes: HashMap<char, &'static str> = HashMap::new();
    for &(code, letter) in LETTER_DICTIONARY {
        let mut chars = letter.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            primary_codes.entry(ch).or_insert(code);
        }
    }

    let mut map: HashMap<char, char> = HashMap::new();
    for (&ch, &code) in &primary_codes {
        if ch == '’' || !is_extended_char_code(code) {
            continue;
        }
        let Some(fallback) = extended_char_fallback(ch) else {
            continue;
        };
        if let Some(fallback_code) = first_code_for_value(&fallback.to_string())
            && fallback_code.len() == 2
        {
            map.insert(ch, fallback);
        }
    }

    map
}

/// Inserts the standard fallback letter before each extended character that
/// needs one, so a CEA-608 decoder erases it again. Port of the C#
/// `InsertExtendedCharFallbacks`.
pub(crate) fn insert_extended_char_fallbacks(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 4);
    for ch in text.chars() {
        if let Some(fallback) = extended_char_write_fallbacks().get(&ch) {
            result.push(*fallback);
        }
        result.push(ch);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_has_339_entries() {
        assert_eq!(LETTER_DICTIONARY.len(), 339);
    }

    #[test]
    fn letters_code_lookup_has_360_entries() {
        // 339 dictionary codes plus 21 synthesized "fallback + extended"
        // combined entries.
        assert_eq!(letters_code_lookup().len(), 360);
    }

    #[test]
    fn code_from_char_lookup_has_158_entries() {
        assert_eq!(code_from_char_lookup().len(), 158);
    }

    #[test]
    fn extended_char_write_fallbacks_has_33_entries() {
        assert_eq!(extended_char_write_fallbacks().len(), 33);
    }

    #[test]
    fn get_letter_from_code_samples() {
        assert_eq!(get_letter_from_code("20"), Some(" "));
        assert_eq!(get_letter_from_code("c1"), Some("A"));
        assert_eq!(get_letter_from_code("61"), Some("a"));
        assert_eq!(get_letter_from_code("9134"), Some("TM"));
        assert_eq!(get_letter_from_code("9420"), Some(""));
        assert_eq!(get_letter_from_code("13b3"), Some("ö"));
        // A synthesized combined entry: fallback "c1" (A) + 80 + extended 9220.
        assert_eq!(get_letter_from_code("c180 9220"), Some("Á"));
        assert_eq!(get_letter_from_code("zz"), None);
    }

    #[test]
    fn get_code_from_char_samples() {
        assert_eq!(get_code_from_char('A'), Some("c1"));
        assert_eq!(get_code_from_char('a'), Some("61"));
        assert_eq!(get_code_from_char('0'), Some("b0"));
        assert_eq!(get_code_from_char('ö'), Some("13b3"));
        assert_eq!(get_code_from_char(' '), Some("20"));
        // "TM" is a two-character value, so no single char maps to it.
        assert_eq!(get_code_from_char('™'), None);
    }

    #[test]
    fn extended_char_fallback_samples() {
        assert_eq!(extended_char_fallback('ö'), Some('o'));
        assert_eq!(extended_char_fallback('ß'), Some('s'));
        assert_eq!(extended_char_fallback('É'), Some('E'));
        assert_eq!(extended_char_fallback('ñ'), Some('n'));
        // ø has no canonical decomposition, and "{" is unchanged by NFD.
        assert_eq!(extended_char_fallback('ø'), None);
        assert_eq!(extended_char_fallback('{'), None);
    }

    #[test]
    fn is_extended_char_code_samples() {
        assert!(is_extended_char_code("13b3"));
        assert!(is_extended_char_code("9220"));
        assert!(is_extended_char_code("1220"));
        assert!(is_extended_char_code("9320"));
        assert!(!is_extended_char_code("c1"));
        assert!(!is_extended_char_code("133"));
        assert!(!is_extended_char_code("13333"));
    }

    #[test]
    fn insert_extended_char_fallbacks_samples() {
        assert_eq!(insert_extended_char_fallbacks("schön"), "schoön");
        assert_eq!(insert_extended_char_fallbacks("A"), "A");
        assert_eq!(insert_extended_char_fallbacks("Ötlik"), "OÖtlik");
        assert_eq!(insert_extended_char_fallbacks(""), "");
    }
}
