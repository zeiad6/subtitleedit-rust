//! Teletext packet decoder — port of the C# `Teletext` state machine.
//!
//! The decoder is fed 44-byte teletext data units after the bit order has been
//! reversed by the parser, exactly as the C# `DvbSubPes` does. Only pages that
//! match the requested BCD page number are collected.

use super::hamming::{un_hamming84, un_hamming2418};
use super::tables;
use super::tables_data::{G0_LATIN_NATIONAL_SUBSETS_MAP, PARITY8};
use crate::{Paragraph, TimeCode};

/// A teletext page being assembled (C# `TeletextPage`).
struct PageBuffer {
    show: u64,
    hide: u64,
    text: [[i32; 40]; 25],
    fg: [[i32; 40]; 25],
    tainted: bool,
}

impl PageBuffer {
    fn new() -> Self {
        Self {
            show: 0,
            hide: 0,
            text: [[0; 40]; 25],
            fg: [[-1; 40]; 25],
            tainted: false,
        }
    }

    fn clear(&mut self) {
        self.text = [[0; 40]; 25];
        self.fg = [[-1; 40]; 25];
        self.tainted = false;
    }
}

/// Per-page timestamp bookkeeping (C# `TeletextRunSettings`).
pub(crate) struct RunSettings {
    last_timestamp: std::collections::HashMap<i32, u64>,
    add_timestamp: std::collections::HashMap<i32, u64>,
    subtract: Option<bool>,
    start_ms: u64,
}

impl RunSettings {
    pub(crate) fn new() -> Self {
        Self {
            last_timestamp: std::collections::HashMap::new(),
            add_timestamp: std::collections::HashMap::new(),
            subtract: None,
            start_ms: 0,
        }
    }

    fn subtract_start_ms(&mut self, timestamp: u64) -> u64 {
        let subtract = *self.subtract.get_or_insert_with(|| {
            self.start_ms > 1000
                && (timestamp >= self.start_ms
                    || (timestamp < self.start_ms && timestamp + 500 > self.start_ms))
        });
        if subtract {
            if self.start_ms <= timestamp {
                return timestamp - self.start_ms;
            }
            return 40;
        }
        timestamp
    }

    /// The timestamp a PES packet is processed with (C# `DvbSubPes.GetTeletext`).
    pub(crate) fn timestamp_for(&mut self, page: i32, pts: Option<u64>) -> u64 {
        let mut timestamp = pts.map_or(40, |value| value / 90);
        let last = *self.last_timestamp.get(&page).unwrap_or(&0);
        self.last_timestamp.insert(page, timestamp);
        timestamp += *self.add_timestamp.get(&page).unwrap_or(&0);
        if last > 0 && last > timestamp {
            self.add_timestamp.insert(page, last);
        }
        timestamp = self.subtract_start_ms(timestamp);
        if timestamp < 40 {
            timestamp = 40;
        }
        timestamp
    }

    /// Hide timestamp for a page still waiting for its next header.
    pub(crate) fn pending_timestamp(&mut self, page: i32) -> u64 {
        let last = *self.last_timestamp.get(&page).unwrap_or(&0)
            + *self.add_timestamp.get(&page).unwrap_or(&0);
        self.subtract_start_ms(last)
    }
}

/// BCD page number to decimal (`Teletext.BcdToDec`).
pub(crate) fn bcd_to_dec(bcd: u64) -> i32 {
    let mask = 0x000fu64;
    let mut pwr = 1u64;
    let mut i = bcd & mask;
    let mut bcd = bcd >> 4;
    while bcd > 0 {
        pwr *= 10;
        i += (bcd & mask) * pwr;
        bcd >>= 4;
    }
    i as i32
}

/// Decimal page number to BCD (`Teletext.DecToBec`).
pub(crate) fn dec_to_bcd(dec: i32) -> i32 {
    ((dec / 100) << 8) | ((dec / 10 % 10) << 4) | (dec % 10)
}

fn to_national_option_order(designation: i32) -> i32 {
    (designation & !0x07)
        | ((designation & 0x01) << 2)
        | (designation & 0x02)
        | ((designation & 0x04) >> 2)
}

fn get_color(entry: i32, color_map: &[u16; 32]) -> String {
    if entry >= 0 && (entry as usize) < color_map.len() {
        tables::color_to_html(color_map[entry as usize])
    } else {
        tables::color_to_html(tables::default_color_map()[7])
    }
}

fn telx_to_ucs2(c: u8, latin_g0: &[u32; 96]) -> u32 {
    if PARITY8[usize::from(c)] == 0 {
        return 0x20;
    }
    let r = c & 0x7f;
    if r >= 0x20 {
        latin_g0[usize::from(r - 0x20)]
    } else {
        u32::from(r)
    }
}

/// Turn a completed page into a paragraph, formatted as the C# `ProcessPage` does.
#[allow(clippy::needless_range_loop)]
fn process_page(page: &mut PageBuffer, color_map: &[u16; 32]) -> Option<Paragraph> {
    let mut page_is_empty = true;
    'search: for col in 0..40 {
        for row in 1..25 {
            if page.text[row][col] == 0x0b {
                page_is_empty = false;
                break 'search;
            }
        }
    }
    if page_is_empty {
        return None;
    }
    if page.show > page.hide {
        page.hide = page.show;
    }
    let start = page.show;
    let end = page.hide;

    let mut sb = String::new();
    let mut used_lines = Vec::new();
    for row in 1..25 {
        let mut col_start = 40usize;
        let mut col_stop = 40usize;
        let mut box_open = false;
        for col in 0..40 {
            let v = page.text[row][col];
            if v == 0x0b {
                if col_start == 40 {
                    col_start = col;
                } else {
                    page.text[row][col] = 0x20;
                }
                box_open = true;
            } else if v == 0x0a {
                page.text[row][col] = 0x20;
                box_open = false;
            } else if !box_open && col_start < 40 && v > 0x20 {
                page.text[row][col] = 0x20;
            }
        }
        if col_start > 39 {
            continue;
        }
        let mut col = col_start + 1;
        while col <= 39 {
            let v = page.text[row][col];
            if v > 0x20 {
                if col_stop > 39 {
                    col_start = col;
                }
                col_stop = col;
            }
            if v == 0x0a {
                break;
            }
            col += 1;
        }
        if col_stop > 39 {
            continue;
        }

        let mut foreground_color = 0x7i32;
        let mut font_tag_opened = false;
        for col in 0..=col_stop {
            let v = page.text[row][col];
            let enhanced_color = page.fg[row][col];
            if col < col_start {
                if enhanced_color >= 0 {
                    foreground_color = enhanced_color;
                } else if v <= 0x7 {
                    foreground_color = v;
                }
            }
            if col == col_start {
                if enhanced_color >= 0 {
                    foreground_color = enhanced_color;
                }
                if foreground_color != 0x7 {
                    sb.push_str(&format!(
                        "<font color=\"{}\">",
                        get_color(foreground_color, color_map)
                    ));
                    font_tag_opened = true;
                }
            }
            if col >= col_start {
                if enhanced_color >= 0 && col > col_start {
                    if font_tag_opened {
                        sb.push_str("</font>");
                        font_tag_opened = false;
                    }
                    if enhanced_color != 0x7 {
                        sb.push_str(&format!(
                            "<font color=\"{}\">",
                            get_color(enhanced_color, color_map)
                        ));
                        font_tag_opened = true;
                    }
                }
                if v <= 0x7 {
                    if font_tag_opened {
                        sb.push_str("</font> ");
                        font_tag_opened = false;
                    }
                    if v > 0x0 && v < 0x7 {
                        sb.push_str(&format!("<font color=\"{}\">", get_color(v, color_map)));
                        font_tag_opened = true;
                    }
                }
                if v >= 0x20
                    && let Some(ch) = u32::try_from(v).ok().and_then(char::from_u32)
                {
                    sb.push(ch);
                }
            }
        }
        if font_tag_opened {
            sb.push_str("</font>");
        }
        sb.push('\n');
        used_lines.push(row);
    }
    sb.push('\n');
    let top_align = !used_lines.is_empty() && used_lines.iter().all(|&row| row < 6);
    let trimmed = sb.trim_end();
    let text = if top_align {
        format!("{{\\an8}}{trimmed}")
    } else {
        trimmed.to_string()
    };
    Some(Paragraph::new(
        0,
        text,
        TimeCode::new(start as f64),
        TimeCode::new(end as f64),
    ))
}

/// Target page and language descriptor of a Manzanita preamble.
pub(crate) struct TeletextDecoder {
    target_bcd: i32,
    current_charset: i32,
    g0_m29: i32,
    g0_x28: i32,
    serial: bool,
    receiving: bool,
    page: PageBuffer,
    color_map: [u16; 32],
    latin_g0: [u32; 96],
    paragraph: Option<Paragraph>,
}

impl TeletextDecoder {
    pub(crate) fn new(page_bcd: i32) -> Self {
        Self {
            target_bcd: page_bcd,
            current_charset: 0,
            g0_m29: -1,
            g0_x28: -1,
            serial: true,
            receiving: false,
            page: PageBuffer::new(),
            color_map: tables::default_color_map(),
            latin_g0: tables::default_latin_g0(),
            paragraph: None,
        }
    }

    /// Page number of the packet header, or `-1` when it is not one.
    pub(crate) fn packet_page_number(packet: &[u8; 44]) -> i32 {
        let address = (un_hamming84(packet[3]) << 4) | un_hamming84(packet[2]);
        let mut m = address & 0x7;
        if m == 0 {
            m = 8;
        }
        let y = (address >> 3) & 0x1f;
        if y == 0 {
            let data = &packet[4..];
            let i = (un_hamming84(data[1]) << 4) | un_hamming84(data[0]);
            let flag_subtitle = (un_hamming84(data[5]) & 0x08) >> 3;
            if flag_subtitle == 1 && i < 0xff {
                let bcd_page = (i32::from(m) << 8)
                    | (i32::from(un_hamming84(data[1])) << 4)
                    | i32::from(un_hamming84(data[0]));
                return bcd_to_dec(bcd_page as u64);
            }
        }
        -1
    }

    fn remap_g0(&mut self, c: i32) {
        if c == self.current_charset {
            return;
        }
        if c < 0 || (c as usize) >= G0_LATIN_NATIONAL_SUBSETS_MAP.len() {
            return;
        }
        if let Some(applied) = tables::apply_latin_national_subset(&mut self.latin_g0, c as usize) {
            self.current_charset = applied as i32;
        }
    }

    fn read_color_map(&mut self, data: &[u8]) {
        let mut stream = [false; 216];
        for triplet in 0..12 {
            let i = 4 + triplet * 3;
            let encoded =
                u32::from(data[i + 2]) << 16 | u32::from(data[i + 1]) << 8 | u32::from(data[i]);
            let Some(value) = un_hamming2418(encoded) else {
                return;
            };
            for bit in 0..18 {
                stream[triplet * 18 + bit] = (value >> bit) & 1 != 0;
            }
        }
        const FIRST_COLOR_MAP_BIT: usize = 10;
        for entry in 0..16 {
            let mut value = 0u32;
            for bit in 0..12 {
                if stream[FIRST_COLOR_MAP_BIT + entry * 12 + bit] {
                    value |= 1 << bit;
                }
            }
            self.color_map[16 + entry] =
                (((value & 0x00f) << 8) | (value & 0x0f0) | ((value >> 8) & 0x00f)) as u16;
        }
    }

    fn emit_page(&mut self) {
        if let Some(paragraph) = process_page(&mut self.page, &self.color_map)
            && self.paragraph.is_none()
        {
            self.paragraph = Some(paragraph);
        }
    }

    /// Take the paragraph completed by this PES packet, if any.
    pub(crate) fn take_paragraph(&mut self) -> Option<Paragraph> {
        self.paragraph.take()
    }

    /// Flush a page that is still waiting for its next page header.
    pub(crate) fn flush_pending(&mut self, hide_timestamp: u64) {
        if self.page.tainted {
            self.page.hide = hide_timestamp;
            self.emit_page();
        }
    }

    /// Process one 44-byte teletext data unit at `timestamp` milliseconds.
    pub(crate) fn process_packet(&mut self, data_unit_id: u8, packet: &[u8; 44], timestamp: u64) {
        let address = (un_hamming84(packet[3]) << 4) | un_hamming84(packet[2]);
        let mut m = i32::from(address & 0x7);
        if m == 0 {
            m = 8;
        }
        let y = i32::from((address >> 3) & 0x1f);
        let data = &packet[4..];
        let designation_code = if y > 25 { un_hamming84(data[0]) } else { 0 };
        let target_magazine = (self.target_bcd >> 8) & 0x0f;

        if y == 0 {
            let page_number = (m << 8)
                | (i32::from(un_hamming84(data[1])) << 4)
                | i32::from(un_hamming84(data[0]));
            let charset = (((un_hamming84(data[7]) & 0x08)
                | (un_hamming84(data[7]) & 0x04)
                | (un_hamming84(data[7]) & 0x02))
                >> 1) as i32;
            self.serial = (un_hamming84(data[7]) & 0x01) != 0;
            if !self.serial && data_unit_id != 0x03 {
                return;
            }
            if self.receiving
                && (self.serial && (page_number & 0xff) != (self.target_bcd & 0xff)
                    || !self.serial
                        && (page_number & 0xff) != (self.target_bcd & 0xff)
                        && m == target_magazine)
            {
                self.receiving = false;
                return;
            }
            if self.target_bcd != page_number {
                return;
            }
            if self.page.tainted {
                self.page.hide = timestamp.saturating_sub(40);
                self.emit_page();
            }
            self.page.show = timestamp;
            self.page.hide = 0;
            self.page.clear();
            self.receiving = true;
            self.g0_x28 = -1;
            let c = if self.g0_m29 != -1 {
                self.g0_m29
            } else {
                charset
            };
            self.remap_g0(c);
        } else if m == target_magazine && (1..=23).contains(&y) && self.receiving {
            for i in 0..40 {
                if self.page.text[y as usize][i] == 0 {
                    self.page.text[y as usize][i] = telx_to_ucs2(data[i], &self.latin_g0) as i32;
                }
            }
            self.page.tainted = true;
        } else if m == target_magazine && y == 26 && self.receiving {
            self.process_x26(data);
        } else if m == target_magazine && y == 28 && self.receiving {
            self.process_national(data, designation_code, 28);
        } else if m == target_magazine && y == 29 {
            self.process_national(data, designation_code, 29);
        }
    }

    fn process_national(&mut self, data: &[u8], designation_code: u8, packet_number: i32) {
        if designation_code != 0 && designation_code != 4 {
            return;
        }
        let encoded = u32::from(data[3]) << 16 | u32::from(data[2]) << 8 | u32::from(data[1]);
        let Some(triplet0) = un_hamming2418(encoded) else {
            return;
        };
        if packet_number == 28 {
            if triplet0 & 0x0f != 0 {
                return;
            }
            let designation = to_national_option_order(((triplet0 & 0x3f80) >> 7) as i32);
            self.g0_x28 = designation;
            self.remap_g0(designation);
            if designation_code == 0 {
                self.read_color_map(data);
            }
        } else {
            if triplet0 & 0xff != 0 {
                return;
            }
            let designation = to_national_option_order(((triplet0 & 0x3f80) >> 7) as i32);
            self.g0_m29 = designation;
            if self.g0_x28 == -1 {
                self.remap_g0(designation);
            }
            if designation_code == 0 {
                self.read_color_map(data);
            }
        }
    }

    fn process_x26(&mut self, data: &[u8]) {
        let mut triplets: Vec<Option<u32>> = Vec::with_capacity(13);
        let mut i = 1;
        while i + 2 < 40 {
            let encoded =
                u32::from(data[i + 2]) << 16 | u32::from(data[i + 1]) << 8 | u32::from(data[i]);
            triplets.push(un_hamming2418(encoded));
            i += 3;
        }
        let mut x26_row = 0usize;
        for triplet in triplets {
            let Some(t) = triplet else { continue };
            let value = (t & 0x3f800) >> 11;
            let mode = (t & 0x7c0) >> 6;
            let addr = (t & 0x3f) as usize;
            let row_group = (40..=63).contains(&addr);
            if mode == 0x04 && row_group {
                x26_row = addr - 40;
                if x26_row == 0 {
                    x26_row = 24;
                }
            }
            if (0x11..=0x1f).contains(&mode) && row_group {
                break;
            }
            if x26_row >= 25 || addr >= 40 {
                continue;
            }
            if mode == 0x00 && !row_group {
                self.page.fg[x26_row][addr] = (value & 0x1f) as i32;
            }
            if mode == 0x0f
                && !row_group
                && value > 31
                && let Some(ch) = tables::g2_char(value as u8)
            {
                self.page.text[x26_row][addr] = ch as i32;
            }
            if mode == 0x10 && !row_group && value >= 0x20 {
                self.page.text[x26_row][addr] = tables::default_latin_g0_char(value as u8) as i32;
            }
            if (0x11..=0x1f).contains(&mode) && !row_group {
                let ch = tables::g2_accent(mode as u8, value as u8)
                    .unwrap_or_else(|| tables::default_latin_g0_char(value as u8));
                self.page.text[x26_row][addr] = ch as i32;
            }
        }
    }
}
