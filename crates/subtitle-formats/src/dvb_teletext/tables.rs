//! Teletext character sets, colour map and the reverse lookups the writer needs.
//!
//! Ported from the C# `TeletextTables` and `TeletextColorMap`.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::tables_data::{
    DEFAULT_COLOR_MAP, FOLD_BASE, G0, G0_LATIN_NATIONAL_SUBSETS, G0_LATIN_NATIONAL_SUBSETS_MAP,
    G0_LATIN_NATIONAL_SUBSETS_POSITIONS, G2, G2_ACCENTS,
};

/// X/26 mode for a character taken from the G2 supplementary set.
pub(crate) const G2_MODE: u8 = 0x0f;
/// First of the fifteen X/26 modes that put a diacritical mark on a G0 letter.
pub(crate) const FIRST_DIACRITICAL_MARK_MODE: u8 = 0x11;

/// Fresh copy of the default Latin G0 row.
pub(crate) fn default_latin_g0() -> [u32; 96] {
    G0[0]
}

/// Patch a national option sub-set into a copy of the Latin G0 row.
///
/// `c` is the designation the packet carried; `None` means the C# rejected it
/// as unknown and left the row unchanged.
pub(crate) fn apply_latin_national_subset(row: &mut [u32; 96], c: usize) -> Option<usize> {
    let subset = *G0_LATIN_NATIONAL_SUBSETS_MAP.get(c)?;
    if subset == 0xff {
        return None;
    }
    let subset = subset as usize;
    if subset >= G0_LATIN_NATIONAL_SUBSETS.len() {
        return None;
    }
    for (j, position) in G0_LATIN_NATIONAL_SUBSETS_POSITIONS.iter().enumerate() {
        row[usize::from(*position)] = G0_LATIN_NATIONAL_SUBSETS[subset][j];
    }
    Some(c)
}

/// The pristine Latin G0 character for a seven-bit code (X/26 mode 0x10).
pub(crate) fn default_latin_g0_char(code: u8) -> u32 {
    if code >= 0x20 {
        let index = usize::from(code - 0x20);
        if index < G0[0].len() {
            return G0[0][index];
        }
    }
    0x20
}

/// Character from the G2 supplementary set by its seven-bit code.
pub(crate) fn g2_char(code: u8) -> Option<u32> {
    let index = usize::from(code.checked_sub(0x20)?);
    G2.get(index).copied()
}

/// A letter with a diacritical mark: X/26 mode 0x11-0x1f and the plain letter.
pub(crate) fn g2_accent(mode: u8, data: u8) -> Option<u32> {
    let mark = usize::from(mode.checked_sub(FIRST_DIACRITICAL_MARK_MODE)?);
    let row = G2_ACCENTS.get(mark)?;
    let index = if (65..=90).contains(&data) {
        usize::from(data - 65)
    } else if (97..=122).contains(&data) {
        usize::from(data - 71)
    } else {
        return None;
    };
    row.get(index).copied()
}

/// A fresh copy of the default 32-entry colour map.
pub(crate) fn default_color_map() -> [u16; 32] {
    DEFAULT_COLOR_MAP
}

/// Spells a 12-bit colour entry as `#rrggbb`.
pub(crate) fn color_to_html(entry: u16) -> String {
    let r = ((entry >> 8) & 0x0f) * 0x11;
    let g = ((entry >> 4) & 0x0f) * 0x11;
    let b = (entry & 0x0f) * 0x11;
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Quantize 8-bit RGB components to four bits each.
pub(crate) fn quantize_rgb(r: i32, g: i32, b: i32) -> u16 {
    ((((r * 15 + 127) / 255) << 8) | (((g * 15 + 127) / 255) << 4) | ((b * 15 + 127) / 255)) as u16
}

/// Seven-bit code of a character in the default Latin G0 set.
pub(crate) fn latin_g0_code(code_point: u32) -> Option<u8> {
    static CODES: OnceLock<HashMap<u32, u8>> = OnceLock::new();
    let map = CODES.get_or_init(|| {
        let mut result = HashMap::new();
        for (i, cp) in G0[0].iter().enumerate() {
            if *cp != 0 {
                result.entry(*cp).or_insert((0x20 + i) as u8);
            }
        }
        result
    });
    map.get(&code_point).copied()
}

/// The X/26 triplet that puts a character on screen: `(mode, data)`.
pub(crate) fn g2_replacement(code_point: u32) -> Option<(u8, u8)> {
    static MAP: OnceLock<HashMap<u32, (u8, u8)>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut result = HashMap::new();
        for (mark, row) in G2_ACCENTS.iter().enumerate() {
            for (i, cp) in row.iter().enumerate() {
                if *cp != 0 {
                    let letter = if i < 26 {
                        b'A' + i as u8
                    } else {
                        b'a' + (i - 26) as u8
                    };
                    result
                        .entry(*cp)
                        .or_insert((FIRST_DIACRITICAL_MARK_MODE + mark as u8, letter));
                }
            }
        }
        for (i, cp) in G2.iter().enumerate() {
            if *cp == 0 || *cp == 0x20 || (0x0300..=0x036f).contains(cp) {
                continue;
            }
            result.entry(*cp).or_insert((G2_MODE, (0x20 + i) as u8));
        }
        result
    });
    map.get(&code_point).copied()
}

/// NFD base letter as a Latin G0 code for a precomposed character that has no
/// direct G0 or X/26 code of its own.
pub(crate) fn fold_base(code_point: u32) -> Option<u8> {
    FOLD_BASE
        .binary_search_by_key(&code_point, |&(cp, _)| cp)
        .ok()
        .map(|index| FOLD_BASE[index].1)
}
