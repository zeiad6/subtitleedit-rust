//! Manzanita teletext writer — port of the C# `ManzanitaTeletextWriter`.
//!
//! Builds a `<private_stream_1>` XML preamble followed by PES payloads that
//! carry Level 1 teletext rows, X/28/0 colour map packets, X/26 enhancement
//! packets and erase packets.

use std::collections::HashMap;

use super::hamming::{hamming84_encode, hamming2418_encode, odd_parity_encode};
use super::tables;
use super::tables_data::REVERSE8;
use super::teletext::dec_to_bcd;
use crate::Subtitle;

const FRAMING_CODE: u8 = 0xe4;
const DATA_IDENTIFIER: u8 = 0x10;
const DATA_UNIT_LENGTH: usize = 44;
const DATA_UNIT_SIZE: usize = DATA_UNIT_LENGTH + 2;
const PES_HEADER_LENGTH: usize = 9 + 0x24;
const STUFFING_DATA_UNIT_ID: u8 = 0xff;
const SUBTITLE_DATA_UNIT_ID: u8 = 0x03;
const FILLER_PAGE_BCD: i32 = 0xfe;
const HIDE_OFFSET_MS: u64 = 40;
const COLUMN_COUNT: usize = 40;
const LAST_ROW: i32 = 23;
const DEFAULT_BOTTOM_ROW: i32 = 22;
const ENHANCEMENT_PACKET_NUMBER: i32 = 26;
const TRIPLETS_PER_PACKET: usize = 13;
const SET_ACTIVE_POSITION_MODE: i32 = 0x04;
const FOREGROUND_COLOR_MODE: i32 = 0x00;
const COLOR_MAP_PACKET_NUMBER: i32 = 28;
const ROW_ADDRESS_GROUP_START: i32 = 40;
const TERMINATION_ADDRESS: i32 = 63;
const TERMINATION_MODE: i32 = 0x1f;
const TERMINATION_DATA: i32 = 0x7f;
const MAX_ENHANCEMENT_PACKETS: usize = 16;
const DOUBLE_HEIGHT: u8 = 0x0d;
const START_BOX: u8 = 0x0b;
const END_BOX: u8 = 0x0a;
const ALPHA_WHITE: u8 = 0x07;
const SPACE: u8 = 0x20;
const FIRST_LINE_OFFSET: i32 = 7;

/// Settings of one write (the C# `ManzanitaTeletextWriter` properties).
#[derive(Debug, Clone)]
pub(crate) struct WriterSettings {
    pub page_number: i32,
    pub language_code: String,
    pub hearing_impaired: bool,
    pub frame_rate: f64,
    pub creator: String,
    pub date: String,
}

impl Default for WriterSettings {
    fn default() -> Self {
        Self {
            page_number: 888,
            language_code: "eng".to_string(),
            hearing_impaired: false,
            frame_rate: 25.0,
            creator: "Subtitle Edit".to_string(),
            date: today(),
        }
    }
}

fn today() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alignment {
    Left,
    Center,
    Right,
}

struct TeletextPacket {
    milliseconds: u64,
    data_units: Vec<[u8; DATA_UNIT_SIZE]>,
}

#[derive(Clone, Copy)]
struct Cell {
    value: u8,
    mode: u8,
    data: u8,
    color_entry: i32,
}

impl Cell {
    fn value(value: u8) -> Self {
        Self {
            value,
            mode: 0,
            data: 0,
            color_entry: -1,
        }
    }

    fn enhanced(value: u8, mode: u8, data: u8) -> Self {
        Self {
            value,
            mode,
            data,
            color_entry: -1,
        }
    }

    fn colored(mut self, color_entry: i32) -> Self {
        self.color_entry = color_entry;
        self
    }
}

struct Enhancement {
    row: i32,
    column: i32,
    mode: i32,
    data: i32,
}

/// Port of `TeletextColorMap`: resolves 12-bit colours to a Level 1 spacing
/// attribute and, when needed, a colour map entry carried by X/28/0 + X/26.
pub(crate) struct ColorMap {
    map: [u16; 32],
    assigned: HashMap<u16, i32>,
    next_free: usize,
    needs_color_map_packet: bool,
}

pub(crate) struct ResolvedColor {
    pub spacing_attribute: u8,
    pub entry: i32,
}

impl ColorMap {
    pub(crate) fn new() -> Self {
        Self {
            map: tables::default_color_map(),
            assigned: HashMap::new(),
            next_free: 16,
            needs_color_map_packet: false,
        }
    }

    pub(crate) fn resolve(&mut self, rgb12: u16) -> ResolvedColor {
        let spacing = Self::nearest_spacing_attribute(rgb12);
        if self.map[usize::from(spacing)] == rgb12 {
            return ResolvedColor {
                spacing_attribute: spacing,
                entry: -1,
            };
        }
        if let Some(assigned) = self.assigned.get(&rgb12) {
            return ResolvedColor {
                spacing_attribute: spacing,
                entry: *assigned,
            };
        }
        for entry in 8..self.map.len() {
            if self.map[entry] == rgb12 {
                self.assigned.insert(rgb12, entry as i32);
                return ResolvedColor {
                    spacing_attribute: spacing,
                    entry: entry as i32,
                };
            }
        }
        if self.next_free < self.map.len() {
            let entry = self.next_free;
            self.next_free += 1;
            self.map[entry] = rgb12;
            self.assigned.insert(rgb12, entry as i32);
            self.needs_color_map_packet = true;
            return ResolvedColor {
                spacing_attribute: spacing,
                entry: entry as i32,
            };
        }
        let nearest = self.nearest_entry(rgb12);
        let entry = if nearest < 8 { -1 } else { nearest as i32 };
        self.assigned.insert(rgb12, entry);
        ResolvedColor {
            spacing_attribute: spacing,
            entry,
        }
    }

    fn nearest_spacing_attribute(rgb12: u16) -> u8 {
        let r = (rgb12 >> 8) & 0x0f;
        let g = (rgb12 >> 4) & 0x0f;
        let b = rgb12 & 0x0f;
        (u8::from(r >= 8)) | (u8::from(g >= 8) << 1) | (u8::from(b >= 8) << 2)
    }

    fn nearest_entry(&self, rgb12: u16) -> usize {
        let mut best = 7usize;
        let mut best_distance = i32::MAX;
        let target_r = i32::from((rgb12 >> 8) & 0x0f);
        let target_g = i32::from((rgb12 >> 4) & 0x0f);
        let target_b = i32::from(rgb12 & 0x0f);
        for (entry, value) in self.map.iter().enumerate() {
            let r = i32::from((value >> 8) & 0x0f) - target_r;
            let g = i32::from((value >> 4) & 0x0f) - target_g;
            let b = i32::from(value & 0x0f) - target_b;
            let distance = r * r + g * g + b * b;
            if distance < best_distance {
                best_distance = distance;
                best = entry;
            }
        }
        best
    }

    /// The 40-byte X/28/0 packet body carrying the sixteen redefinable entries.
    fn color_map_packet_data(&self) -> [u8; COLUMN_COUNT] {
        let mut stream = [false; 216];
        const FIRST_COLOR_MAP_BIT: usize = 10;
        for entry in 0..16 {
            let rgb12 = self.map[16 + entry];
            let value = ((rgb12 >> 8) & 0x00f) | (rgb12 & 0x0f0) | ((rgb12 & 0x00f) << 8);
            for bit in 0..12 {
                stream[FIRST_COLOR_MAP_BIT + entry * 12 + bit] = (value >> bit) & 1 != 0;
            }
        }
        let mut data = [0u8; COLUMN_COUNT];
        data[0] = hamming84_encode(0);
        write_triplet(&mut data, 1, 0);
        for triplet in 0..12 {
            let mut value = 0u32;
            for bit in 0..18 {
                if stream[triplet * 18 + bit] {
                    value |= 1 << bit;
                }
            }
            write_triplet(&mut data, 4 + triplet * 3, value);
        }
        data
    }
}

fn write_triplet(data: &mut [u8; COLUMN_COUNT], index: usize, value: u32) {
    let encoded = hamming2418_encode(value);
    data[index] = encoded as u8;
    data[index + 1] = (encoded >> 8) as u8;
    data[index + 2] = (encoded >> 16) as u8;
}

fn get_triplet(address: i32, mode: i32, data: i32) -> u32 {
    ((address & 0x3f) | ((mode & 0x1f) << 6) | ((data & 0x7f) << 11)) as u32
}

fn split_to_lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|line| line.to_string())
        .collect()
}

fn remove_open_close_tags(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<'
            && let Some(rel) = chars[i..].iter().position(|&c| c == '>')
        {
            let end = i + rel;
            let inner: String = chars[i + 1..end].iter().collect();
            let lower = inner.to_ascii_lowercase();
            if matches!(lower.as_str(), "i" | "/i" | "b" | "/b" | "u" | "/u") {
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Simplified `Utilities.RemoveSsaTags`: drops `{...}` blocks that carry a
/// backslash tag, and turns `\N`/`\n` into newlines and `\h` into a space.
fn remove_ssa_tags(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{'
            && let Some(rel) = chars[i..].iter().position(|&c| c == '}')
            && chars[i..=i + rel].contains(&'\\')
        {
            i = i + rel + 1;
            continue;
        }
        if chars[i] == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                'N' | 'n' => {
                    out.push('\n');
                    i += 2;
                    continue;
                }
                'h' => {
                    out.push(' ');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn get_alignment(text: &mut String) -> (Alignment, bool) {
    let mut top_aligned = false;
    let mut alignment = Alignment::Center;
    let prefix: String = text.chars().take(6).collect();
    if prefix.chars().count() == 6 && prefix.starts_with("{\\") && prefix.ends_with('}') {
        match prefix.as_str() {
            "{\\an1}" | "{\\an4}" => alignment = Alignment::Left,
            "{\\an7}" => {
                alignment = Alignment::Left;
                top_aligned = true;
            }
            "{\\an3}" | "{\\an6}" => alignment = Alignment::Right,
            "{\\an9}" => {
                alignment = Alignment::Right;
                top_aligned = true;
            }
            "{\\an8}" => top_aligned = true,
            _ => {}
        }
        if prefix.starts_with("{\\an") {
            *text = text.chars().skip(6).collect();
        }
    }
    (alignment, top_aligned)
}

fn is_teletext_row(margin_v: &str) -> bool {
    margin_v
        .trim()
        .parse::<i32>()
        .is_ok_and(|row| (1..=LAST_ROW).contains(&row))
}

fn get_start_row(line_count: i32, margin_v: &str, spacing: i32) -> i32 {
    let mut start = if is_teletext_row(margin_v) {
        margin_v.trim().parse::<i32>().unwrap_or(0)
    } else {
        DEFAULT_BOTTOM_ROW - (line_count - 1) * spacing
    };
    if start + (line_count - 1) * spacing > LAST_ROW {
        start = LAST_ROW - (line_count - 1) * spacing;
    }
    start
}

fn get_row_numbers(line_count: usize, margin_v: &str, top_aligned: bool) -> (Vec<usize>, bool) {
    let count = line_count as i32;
    let mut double_height = true;
    if top_aligned && !is_teletext_row(margin_v) {
        let rows: Vec<i32> = (0..count).map(|i| 1 + i * 2).collect();
        if rows.last().copied().unwrap_or(0) <= LAST_ROW {
            return (rows.into_iter().map(|row| row as usize).collect(), true);
        }
    }
    let mut spacing = 2;
    let mut start = get_start_row(count, margin_v, spacing);
    if start < 1 {
        spacing = 1;
        double_height = false;
        start = get_start_row(count, margin_v, spacing);
    }
    start = start.max(1);
    let rows = (0..count)
        .map(|i| (start + i * spacing).clamp(1, LAST_ROW) as usize)
        .collect();
    (rows, double_height)
}

fn get_row(
    line: &str,
    alignment: Alignment,
    double_height: bool,
    row: usize,
    enhancements: &mut Vec<Enhancement>,
    color_map: &mut ColorMap,
) -> [u8; COLUMN_COUNT] {
    let mut lead: Vec<u8> = Vec::new();
    let mut body: Vec<Cell> = Vec::new();
    append_text(line, &mut lead, &mut body, color_map);

    let attributes: Vec<u8> = if double_height {
        vec![DOUBLE_HEIGHT, START_BOX, START_BOX]
    } else {
        vec![START_BOX, START_BOX]
    };
    let max_body = COLUMN_COUNT
        .saturating_sub(lead.len())
        .saturating_sub(attributes.len());
    if body.len() > max_body {
        body.truncate(max_body);
    }
    let end_box_count = 2usize.min(
        COLUMN_COUNT
            .saturating_sub(lead.len())
            .saturating_sub(attributes.len())
            .saturating_sub(body.len()),
    );
    let used = lead.len() + attributes.len() + body.len() + end_box_count;
    let left_pad = match alignment {
        Alignment::Center => (COLUMN_COUNT.saturating_sub(used)) / 2,
        Alignment::Right => COLUMN_COUNT.saturating_sub(used),
        Alignment::Left => 0,
    };
    let mut cells: Vec<u8> = Vec::with_capacity(COLUMN_COUNT);
    cells.resize(left_pad, SPACE);
    cells.extend_from_slice(&lead);
    cells.extend_from_slice(&attributes);
    let body_start = cells.len();
    for (i, cell) in body.iter().enumerate() {
        cells.push(cell.value);
        let column = (body_start + i) as i32;
        if cell.color_entry >= 0 {
            enhancements.push(Enhancement {
                row: row as i32,
                column,
                mode: FOREGROUND_COLOR_MODE,
                data: cell.color_entry,
            });
        }
        if cell.mode != 0 {
            enhancements.push(Enhancement {
                row: row as i32,
                column,
                mode: i32::from(cell.mode),
                data: i32::from(cell.data),
            });
        }
    }
    cells.extend(std::iter::repeat_n(END_BOX, end_box_count));
    while cells.len() < COLUMN_COUNT {
        cells.push(SPACE);
    }
    let mut result = [SPACE; COLUMN_COUNT];
    result[..COLUMN_COUNT].copy_from_slice(&cells[..COLUMN_COUNT]);
    result
}

fn append_text(line: &str, lead: &mut Vec<u8>, body: &mut Vec<Cell>, color_map: &mut ColorMap) {
    let chars: Vec<char> = line.chars().collect();
    let mut pending_color_entry = -1i32;
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '<'
            && let Some(rel) = chars[i..].iter().position(|&c| c == '>')
        {
            let end = i + rel;
            let tag: String = chars[i..=end].iter().collect();
            if tag
                .get(..5)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("<font"))
            {
                if let Some(rgb12) = try_parse_color(&tag) {
                    let resolved = color_map.resolve(rgb12);
                    pending_color_entry = resolved.entry;
                    if body.is_empty() && lead.is_empty() {
                        lead.push(resolved.spacing_attribute);
                    } else {
                        body.push(Cell::value(resolved.spacing_attribute));
                    }
                }
                i = end + 1;
                continue;
            }
            if tag.eq_ignore_ascii_case("</font>") {
                pending_color_entry = -1;
                if !body.is_empty() && end + 1 < chars.len() {
                    body.push(Cell::value(ALPHA_WHITE));
                }
                i = end + 1;
                continue;
            }
        }
        for cell in get_teletext_cells(chars[i]) {
            if pending_color_entry >= 0 {
                body.push(cell.colored(pending_color_entry));
                pending_color_entry = -1;
            } else {
                body.push(cell);
            }
        }
        i += 1;
    }
}

fn level1_fallback(c: char) -> Option<char> {
    Some(match c {
        '♪' => '#',
        '€' => 'E',
        '©' => 'C',
        '®' => 'R',
        '™' => 'T',
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        '¡' => '!',
        '¿' => '?',
        '―' => '-',
        '_' => '-',
        '°' => 'o',
        '×' => 'x',
        'Æ' => 'A',
        'æ' => 'a',
        'Ø' => 'O',
        'ø' => 'o',
        'Œ' => 'O',
        'œ' => 'o',
        'ß' => 's',
        'Ł' => 'L',
        'ł' => 'l',
        'Þ' => 'P',
        'þ' => 'p',
        'Đ' => 'D',
        'đ' | 'ð' => 'd',
        'Ħ' => 'H',
        'ħ' => 'h',
        'ı' => 'i',
        'Ĳ' => 'I',
        'ĳ' => 'i',
        'Ŧ' => 'T',
        'ŧ' => 't',
        'Ŋ' => 'N',
        'ŋ' => 'n',
        'ª' => 'a',
        'º' => 'o',
        'µ' => 'u',
        'Ω' => 'O',
        'α' => 'a',
        _ => return None,
    })
}

fn substitute(c: char) -> Option<&'static str> {
    Some(match c {
        '[' => "(",
        ']' => ")",
        '{' => "(",
        '}' => ")",
        '\\' => "/",
        '|' => "/",
        '`' => "'",
        '~' => "-",
        '—' | '–' | '‒' | '−' | '‐' => "-",
        '…' => "...",
        '\u{00a0}' => " ",
        '′' => "'",
        '″' => "\"",
        '„' => "\"",
        '‚' => "'",
        '‹' => "<",
        '›' => ">",
        _ => return None,
    })
}

fn get_level1_fallback(c: char, mode: u8, data: u8) -> u8 {
    if mode != tables::G2_MODE {
        return data;
    }
    if let Some(fallback) = level1_fallback(c)
        && let Some(code) = tables::latin_g0_code(fallback as u32)
    {
        return code;
    }
    SPACE
}

fn get_teletext_cells(c: char) -> Vec<Cell> {
    if let Some(code) = tables::latin_g0_code(c as u32) {
        return vec![Cell::value(code)];
    }
    if let Some((mode, data)) = tables::g2_replacement(c as u32) {
        let fallback = get_level1_fallback(c, mode, data);
        return vec![Cell::enhanced(fallback, mode, data)];
    }
    if let Some(substitute_text) = substitute(c) {
        let mut cells = Vec::new();
        for s in substitute_text.chars() {
            if let Some(code) = tables::latin_g0_code(s as u32) {
                cells.push(Cell::value(code));
            }
        }
        return cells;
    }
    if let Some(code) = tables::fold_base(c as u32) {
        return vec![Cell::value(code)];
    }
    vec![Cell::value(b'?')]
}

fn try_parse_color(font_tag: &str) -> Option<u16> {
    let lower = font_tag.to_ascii_lowercase();
    let color_start = lower.find("color=")?;
    let rest = &font_tag[color_start + "color=".len()..];
    let rest = rest.trim_start().trim_end_matches(['>', '/', ' ']);
    let color = rest
        .trim_matches(['"', '\''])
        .trim()
        .trim_matches('#')
        .to_ascii_lowercase();
    if color.is_empty() {
        return None;
    }
    match color.as_str() {
        "black" => return Some(0x000),
        "red" => return Some(0xf00),
        "lime" | "green" => return Some(0x0f0),
        "yellow" => return Some(0xff0),
        "blue" => return Some(0x00f),
        "magenta" | "fuchsia" => return Some(0xf0f),
        "cyan" | "aqua" => return Some(0x0ff),
        "white" => return Some(0xfff),
        _ => {}
    }
    if color.len() == 6 && color.is_ascii() {
        let r = i32::from_str_radix(&color[0..2], 16).ok()?;
        let g = i32::from_str_radix(&color[2..4], 16).ok()?;
        let b = i32::from_str_radix(&color[4..6], 16).ok()?;
        return Some(tables::quantize_rgb(r, g, b));
    }
    None
}

fn get_enhancement_packets(enhancements: &[Enhancement]) -> Vec<[u8; COLUMN_COUNT]> {
    if enhancements.is_empty() {
        return Vec::new();
    }
    let mut rows: std::collections::BTreeMap<i32, Vec<&Enhancement>> =
        std::collections::BTreeMap::new();
    for enhancement in enhancements {
        rows.entry(enhancement.row).or_default().push(enhancement);
    }
    let mut triplets: Vec<Vec<u32>> = vec![Vec::new()];
    for (row, mut ordered) in rows {
        ordered.sort_by_key(|enhancement| enhancement.column);
        let mut index = 0usize;
        while index < ordered.len() {
            let full = {
                let current = triplets.last().expect("at least one packet");
                TRIPLETS_PER_PACKET - current.len() < 2
            };
            if full {
                if triplets.len() == MAX_ENHANCEMENT_PACKETS {
                    return get_enhancement_packet_bytes(&triplets);
                }
                triplets.push(Vec::new());
            }
            let (count, first_column) = {
                let current = triplets.last().expect("at least one packet");
                let count = (ordered.len() - index).min(TRIPLETS_PER_PACKET - current.len() - 1);
                (count, ordered[index].column)
            };
            if let Some(current) = triplets.last_mut() {
                current.push(get_triplet(
                    ROW_ADDRESS_GROUP_START + row,
                    SET_ACTIVE_POSITION_MODE,
                    first_column,
                ));
                for i in 0..count {
                    let enhancement = ordered[index + i];
                    current.push(get_triplet(
                        enhancement.column,
                        enhancement.mode,
                        enhancement.data,
                    ));
                }
            }
            index += count;
        }
    }
    get_enhancement_packet_bytes(&triplets)
}

fn get_enhancement_packet_bytes(triplets: &[Vec<u32>]) -> Vec<[u8; COLUMN_COUNT]> {
    let mut packets = Vec::with_capacity(triplets.len());
    for (i, packet) in triplets.iter().enumerate() {
        let mut data = [0u8; COLUMN_COUNT];
        data[0] = hamming84_encode(i as u8);
        for t in 0..TRIPLETS_PER_PACKET {
            let value = packet.get(t).copied().unwrap_or_else(|| {
                get_triplet(TERMINATION_ADDRESS, TERMINATION_MODE, TERMINATION_DATA)
            });
            let encoded = hamming2418_encode(value);
            data[1 + t * 3] = encoded as u8;
            data[2 + t * 3] = (encoded >> 8) as u8;
            data[3 + t * 3] = (encoded >> 16) as u8;
        }
        packets.push(data);
    }
    packets
}

fn to_milliseconds(milliseconds: f64) -> u64 {
    if milliseconds <= 0.0 {
        0
    } else {
        milliseconds.round() as u64
    }
}

fn get_page_header_data_unit(
    magazine: i32,
    page_bcd: i32,
    unit_index: i32,
    erase_page: bool,
) -> [u8; DATA_UNIT_SIZE] {
    let mut data = [0u8; COLUMN_COUNT];
    data[0] = hamming84_encode((page_bcd & 0x0f) as u8);
    data[1] = hamming84_encode(((page_bcd >> 4) & 0x0f) as u8);
    data[2] = hamming84_encode(0);
    data[3] = hamming84_encode(if erase_page { 0x08 } else { 0x00 });
    data[4] = hamming84_encode(0);
    data[5] = hamming84_encode(0x08);
    data[6] = hamming84_encode(0x07);
    data[7] = hamming84_encode(0x01);
    for cell in data.iter_mut().skip(8) {
        *cell = odd_parity_encode(SPACE);
    }
    get_data_unit(magazine, 0, &data, unit_index, true)
}

fn get_text_data_units(
    paragraph: &crate::Paragraph,
    magazine: i32,
    first_unit_index: i32,
    color_map: &mut ColorMap,
) -> Vec<[u8; DATA_UNIT_SIZE]> {
    let mut result = Vec::new();
    let mut text = paragraph.text.clone();
    let (alignment, top_aligned) = get_alignment(&mut text);
    let cleaned = remove_ssa_tags(&remove_open_close_tags(&text));
    let lines: Vec<String> = split_to_lines(&cleaned)
        .into_iter()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return result;
    }
    let (rows, double_height) = get_row_numbers(lines.len(), &paragraph.margin_v, top_aligned);
    let mut enhancements = Vec::new();
    let mut row_data = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        row_data.push(get_row(
            line,
            alignment,
            double_height,
            rows[i],
            &mut enhancements,
            color_map,
        ));
    }
    if color_map.needs_color_map_packet {
        result.push(get_data_unit(
            magazine,
            COLOR_MAP_PACKET_NUMBER,
            &color_map.color_map_packet_data(),
            first_unit_index + result.len() as i32,
            true,
        ));
    }
    for packet in get_enhancement_packets(&enhancements) {
        result.push(get_data_unit(
            magazine,
            ENHANCEMENT_PACKET_NUMBER,
            &packet,
            first_unit_index + result.len() as i32,
            true,
        ));
    }
    for (i, row) in row_data.iter().enumerate() {
        result.push(get_data_unit(
            magazine,
            rows[i] as i32,
            row,
            first_unit_index + result.len() as i32,
            false,
        ));
    }
    result
}

fn build_packets(subtitle: &Subtitle, settings: &WriterSettings) -> Vec<TeletextPacket> {
    let mut packets: Vec<TeletextPacket> = Vec::new();
    let magazine = settings.page_number / 100 % 8;
    let page_bcd = dec_to_bcd(settings.page_number) & 0xff;
    let mut color_map = ColorMap::new();
    for (i, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let mut show = TeletextPacket {
            milliseconds: to_milliseconds(paragraph.start_time.total_milliseconds),
            data_units: Vec::new(),
        };
        show.data_units
            .push(get_page_header_data_unit(magazine, page_bcd, 0, true));
        let text_units = get_text_data_units(
            paragraph,
            magazine,
            show.data_units.len() as i32,
            &mut color_map,
        );
        show.data_units.extend(text_units);
        let filler_index = show.data_units.len() as i32;
        show.data_units.push(get_page_header_data_unit(
            magazine,
            FILLER_PAGE_BCD,
            filler_index,
            false,
        ));
        packets.push(show);

        let erase_ms = to_milliseconds(paragraph.end_time.total_milliseconds) + HIDE_OFFSET_MS;
        if let Some(next) = subtitle.paragraphs.get(i + 1)
            && to_milliseconds(next.start_time.total_milliseconds) <= erase_ms
        {
            continue;
        }
        let mut erase = TeletextPacket {
            milliseconds: erase_ms,
            data_units: Vec::new(),
        };
        erase
            .data_units
            .push(get_page_header_data_unit(magazine, page_bcd, 0, true));
        erase.data_units.push(get_page_header_data_unit(
            magazine,
            FILLER_PAGE_BCD,
            1,
            false,
        ));
        packets.push(erase);
    }
    packets.sort_by_key(|packet| packet.milliseconds);
    packets
}

/// Number of 46-byte data units that fill whole 184-byte transport packets
/// after the 45-byte PES header, the data identifier and the header row.
pub(crate) fn get_data_units_per_packet(max_data_units: usize) -> usize {
    let transport_packets = ((max_data_units + 4) / 4).max(1);
    transport_packets * 4 - 1
}

fn get_xml(data_index: &str, payload_length: usize, settings: &WriterSettings) -> String {
    let transport_packets = ((payload_length + PES_HEADER_LENGTH) as f64 / 184.0).ceil() as i64;
    let rate = transport_packets as f64 * 188.0 * 8.0 * settings.frame_rate;
    let magazine = settings.page_number / 100 % 8;
    let page_bcd = dec_to_bcd(settings.page_number) & 0xff;
    let language = language_code_for(&settings.language_code);
    let teletext_type = if settings.hearing_impaired {
        "subtitle_for_hearing_impaired"
    } else {
        "subtitle"
    };
    let mut sb = String::new();
    sb.push_str("<private_stream_1\n");
    sb.push_str("  xmlns=\"http://www.manzanitasystems.com/schema/v1.03/private_stream_1\"\n");
    sb.push_str("  xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"\n");
    sb.push_str(
        "  xsi:schemaLocation=\"http://www.manzanitasystems.com/schema/v1.03/private_stream_1\"\n",
    );
    sb.push_str("  version=\"1.03\"\n");
    sb.push_str("  type=\"");
    sb.push_str(super::parser::TELETEXT_STREAM_TYPE);
    sb.push_str("\">\n\n");
    sb.push_str("  <preamble>\n");
    sb.push_str("    <conversion_data\n");
    sb.push_str("      creator=\"");
    sb.push_str(&xml_escape(&settings.creator));
    sb.push_str("\"\n");
    sb.push_str("      date=\"");
    sb.push_str(&settings.date);
    sb.push_str("\"\n");
    sb.push_str("      source_format=\"demux\"\n");
    sb.push_str("    />\n");
    sb.push_str("    <descriptors>\n");
    sb.push_str("      <dvb_teletext_descriptor>\n");
    sb.push_str("        <dvb_teletext_content\n");
    sb.push_str("          ISO_639_language_code=\"");
    sb.push_str(&xml_escape(&language));
    sb.push_str("\"\n");
    sb.push_str("          teletext_type=\"");
    sb.push_str(teletext_type);
    sb.push_str("\"\n");
    sb.push_str("          teletext_magazine_number=\"");
    sb.push_str(&magazine.to_string());
    sb.push_str("\"\n");
    sb.push_str("          teletext_page_number=\"");
    sb.push_str(&page_bcd.to_string());
    sb.push_str("\"\n");
    sb.push_str("        />\n");
    sb.push_str("      </dvb_teletext_descriptor>\n");
    sb.push_str("    </descriptors>\n");
    sb.push_str("    <pes_header\n");
    sb.push_str("      PES_priority=\"0\"\n");
    sb.push_str("      copyright=\"0\"\n");
    sb.push_str("      original_or_copy=\"0\"\n");
    sb.push_str("      stream_id=\"189\"\n");
    sb.push_str("    />\n");
    sb.push_str("    <timing_information\n");
    sb.push_str("      average_rate=\"");
    sb.push_str(&format!("{rate:.3}"));
    sb.push_str("\"\n");
    sb.push_str("      max_rate=\"");
    sb.push_str(&format!("{rate:.3}"));
    sb.push_str("\"\n");
    sb.push_str("      min_advance_time=\"3600\"\n");
    sb.push_str("      max_advance_time=\"7200\"\n");
    sb.push_str("    />\n");
    sb.push_str("  </preamble>\n\n");
    sb.push_str("  <data_index>\n");
    sb.push_str(data_index);
    sb.push_str("  </data_index>\n\n");
    sb.push_str("</private_stream_1>\n");
    sb
}

fn language_code_for(language: &str) -> String {
    let code = language.trim();
    if code.len() == 3 {
        code.to_ascii_lowercase()
    } else {
        "eng".to_string()
    }
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn get_stuffing_data_unit() -> [u8; DATA_UNIT_SIZE] {
    let mut unit = [0xffu8; DATA_UNIT_SIZE];
    unit[0] = STUFFING_DATA_UNIT_ID;
    unit[1] = DATA_UNIT_LENGTH as u8;
    unit
}

fn get_data_unit(
    magazine: i32,
    packet_number: i32,
    data: &[u8; COLUMN_COUNT],
    unit_index: i32,
    already_encoded: bool,
) -> [u8; DATA_UNIT_SIZE] {
    let mut unit = [0u8; DATA_UNIT_SIZE];
    unit[0] = SUBTITLE_DATA_UNIT_ID;
    unit[1] = DATA_UNIT_LENGTH as u8;
    let line_offset = 22.min(FIRST_LINE_OFFSET + unit_index.max(0));
    unit[2] = 0xc0 | line_offset as u8;
    unit[3] = FRAMING_CODE;
    let address = ((packet_number & 0x1f) << 3) | (magazine & 0x07);
    unit[4] = REVERSE8[usize::from(hamming84_encode((address & 0x0f) as u8))];
    unit[5] = REVERSE8[usize::from(hamming84_encode(((address >> 4) & 0x0f) as u8))];
    for i in 0..COLUMN_COUNT {
        let value = if already_encoded {
            data[i]
        } else {
            odd_parity_encode(data[i])
        };
        unit[6 + i] = REVERSE8[usize::from(value)];
    }
    unit
}

/// Serialize a subtitle as a Manzanita `.dvbttx` file.
pub(crate) fn write_subtitle(subtitle: &Subtitle, settings: &WriterSettings) -> Vec<u8> {
    let packets = build_packets(subtitle, settings);
    let max_data_units = packets
        .iter()
        .map(|packet| packet.data_units.len())
        .max()
        .unwrap_or(0);
    let data_units_per_packet = get_data_units_per_packet(max_data_units);
    let payload_length = 1 + data_units_per_packet * DATA_UNIT_SIZE;

    let mut binary: Vec<u8> = Vec::with_capacity(payload_length * packets.len().max(1));
    let mut index = String::new();
    let mut offset = 0usize;
    for packet in &packets {
        binary.push(DATA_IDENTIFIER);
        for unit in &packet.data_units {
            binary.extend_from_slice(unit);
        }
        for _ in packet.data_units.len()..data_units_per_packet {
            binary.extend_from_slice(&get_stuffing_data_unit());
        }
        index.push_str(&format!(
            "    <packet pts=\"{}\" offset=\"{}\" length=\"{}\" />\n",
            packet.milliseconds * 90,
            offset,
            payload_length
        ));
        offset += payload_length;
    }
    let mut result = get_xml(&index, payload_length, settings).into_bytes();
    result.extend_from_slice(&binary);
    result
}
