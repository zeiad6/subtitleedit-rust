//! Word `.doc` / `.docx` document readers.
//!
//! C# references:
//! - `SubtitleEdit/src/libse/Common/WordDocumentReader.cs` — binary
//!   Word 97-2003 (`.doc`) reader: OLE compound file (header, DIFAT, FAT,
//!   miniFAT, directory), the `WordDocument` stream FIB checks, the CLX
//!   piece table in the `0Table`/`1Table` stream, compressed Cp1252 and
//!   UTF-16 pieces, and `ToLines` table-row flattening.
//! - `SubtitleEdit/src/libse/Common/WordDocxReader.cs` — `.docx` reader:
//!   ZIP entry `word/document.xml`, a walk of `w:body`/`w:p`/`w:tbl`/
//!   `w:sdt`/`w:customXml`/`w:ins`, paragraph runs (`w:t`, `w:tab`, `w:br`,
//!   `w:del` skipped, fields keep their result text).
//! - Tests ported from `WordDocumentReaderTest.cs` and
//!   `WordDocxReaderTest.cs`.
//!
//! The C# tests that load through `UnknownSubtitle108` and assert the
//! parsed subtitle (frame-rate decoding at 25 fps) are ported here as
//! assertions on the exact line output that format consumes; the format
//! itself is wired up by its own module.
//!
//! Documented differences from the C# code:
//! - Malformed input returns `None` instead of throwing (the Rust API has
//!   no exceptions); every slice read is bounds-checked.
//! - Lone UTF-16 surrogates in a `.doc` piece become U+FFFD (a Rust
//!   `String` cannot hold them; C# `char` values could).
//! - ZIP64 archives return `None`. The 50 MB file cap means a conforming
//!   archive never needs ZIP64 offsets or sizes.
//! - The XML parser caps element nesting at 512 levels and returns `None`
//!   beyond that, so a hostile `document.xml` cannot overflow the stack.
//!   An undeclared `w` prefix is treated as the WordprocessingML namespace
//!   (the C# namespace-aware reader would reject it). Entities defined by
//!   a DTD internal subset are not supported (unknown entities are an
//!   error); `document.xml` does not use them.

use std::fs;
use std::io::Read as _;

/// OLE compound-file signature (`D0 CF 11 E0 A1 B1 1A E1`).
const COMPOUND_FILE_SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// C# `MaxFileSize` for both readers.
const MAX_FILE_SIZE: u64 = 50_000_000;
/// C# `MaxDocumentXmlSize` for the `.docx` reader.
const MAX_DOCUMENT_XML_SIZE: u64 = 200_000_000;
/// OLE end-of-chain sector marker.
const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
/// The WordprocessingML namespace (`W` in the C# reader).
const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
/// The predefined `xml` prefix namespace.
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
/// Maximum XML element nesting accepted by the `.docx` parser.
const MAX_XML_DEPTH: usize = 512;

// ---------------------------------------------------------------------------
// Small bounds-checked readers
// ---------------------------------------------------------------------------

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn i16_at(bytes: &[u8], offset: usize) -> Option<i16> {
    Some(u16_at(bytes, offset)? as i16)
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn i32_at(bytes: &[u8], offset: usize) -> Option<i32> {
    Some(u32_at(bytes, offset)? as i32)
}

/// Read a file through a size-capped chunked reader; `None` when the file
/// holds more than `cap` bytes or cannot be read.
fn read_capped(file_name: &str, cap: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(file_name).ok()?;
    let mut reader = file.take(cap.saturating_add(1));
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() as u64 > cap {
            return None;
        }
    }
    Some(bytes)
}

fn has_extension(file_name: &str, extension: &str) -> bool {
    // ASCII case folding is enough for ".doc"/".docx" (matching C#'s ordinal
    // ignore-case check for these ASCII suffixes).
    file_name.to_ascii_lowercase().ends_with(extension)
}

fn file_length(file_name: &str) -> Option<u64> {
    let metadata = fs::metadata(file_name).ok()?;
    if metadata.is_file() {
        Some(metadata.len())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// True for a binary Word 97-2003 `.doc` or a Word `.docx` file.
pub fn is_word_document(file_name: &str) -> bool {
    is_binary_word_document(file_name) || is_docx(file_name)
}

/// True for a `.docx` file: case-insensitive extension, exists, size in
/// `(100, 50_000_000)`, and the first two bytes are `PK`.
pub fn is_docx(file_name: &str) -> bool {
    if file_name.is_empty() || !has_extension(file_name, ".docx") {
        return false;
    }
    let Some(length) = file_length(file_name) else {
        return false;
    };
    if length <= 100 || length >= MAX_FILE_SIZE {
        return false;
    }
    let mut file = match fs::File::open(file_name) {
        Ok(file) => file,
        Err(_) => return false,
    };
    let mut signature = [0u8; 2];
    file.read_exact(&mut signature).is_ok() && &signature == b"PK"
}

fn is_binary_word_document(file_name: &str) -> bool {
    if file_name.is_empty() || !has_extension(file_name, ".doc") {
        return false;
    }
    let Some(length) = file_length(file_name) else {
        return false;
    };
    if !(1536..=MAX_FILE_SIZE).contains(&length) {
        return false;
    }
    let mut file = match fs::File::open(file_name) {
        Ok(file) => file,
        Err(_) => return false,
    };
    let mut signature = [0u8; 8];
    if file.read_exact(&mut signature).is_err() {
        return false;
    }
    signature == COMPOUND_FILE_SIGNATURE
}

/// Returns the document text as lines, or `None` if the file is not a
/// readable Word document.
pub fn get_lines(file_name: &str) -> Option<Vec<String>> {
    if is_docx(file_name) {
        return get_docx_lines(file_name);
    }
    if !is_binary_word_document(file_name) {
        return None;
    }
    let bytes = read_capped(file_name, MAX_FILE_SIZE)?;
    let text = get_text(&bytes)?;
    Some(to_lines(&text))
}

/// Raw main document text with Word control characters (`\r` paragraph end,
/// `\a` cell/row end, ...), or `None` for an unreadable, encrypted or
/// malformed compound file.
pub fn get_text(file: &[u8]) -> Option<String> {
    let mut compound = CompoundFile::new(file)?;
    let word_document = compound.read_stream("WordDocument")?;
    if word_document.len() < 0x1AA || u16_at(&word_document, 0) != Some(0xA5EC) {
        return None;
    }
    let flags = u16_at(&word_document, 0x0A)?;
    if flags & 0x0100 != 0 {
        return None; // encrypted
    }
    let table = compound.read_stream(if flags & 0x0200 != 0 {
        "1Table"
    } else {
        "0Table"
    })?;
    let ccp_text = i32_at(&word_document, 0x4C)?;
    let fc_clx = i32_at(&word_document, 0x01A2)?;
    let lcb_clx = i32_at(&word_document, 0x01A6)?;
    if ccp_text < 0 || fc_clx < 0 || lcb_clx <= 0 {
        return None;
    }
    let fc_clx = fc_clx as usize;
    let end = fc_clx.checked_add(lcb_clx as usize)?;
    if end > table.len() {
        return None;
    }

    // Clx: skip Prc entries (0x01), find the Pcdt (0x02).
    let mut pos = fc_clx;
    while pos < end && table[pos] == 0x01 {
        let cb = i16_at(&table, pos.checked_add(1)?)? as i64;
        let step = 3 + cb;
        if step <= 0 {
            return None;
        }
        pos = usize::try_from(pos as i64 + step).ok()?;
    }
    if pos >= end || table[pos] != 0x02 {
        return None;
    }
    let lcb = i32_at(&table, pos.checked_add(1)?)? as i64;
    let plc_pcd = pos.checked_add(5)?;
    let piece_count = (lcb - 4) / 12;
    if piece_count <= 0 || plc_pcd as i64 + lcb > table.len() as i64 {
        return None;
    }

    // The builder counts UTF-16 code units, exactly like the C#
    // `StringBuilder.Length` the original loop tests against.
    let mut units: Vec<u16> = Vec::new();
    for piece in 0..piece_count {
        if units.len() as i64 >= ccp_text as i64 {
            break;
        }
        let piece = piece as usize;
        let cp_start = i32_at(&table, plc_pcd.checked_add(piece.checked_mul(4)?)?)? as i64;
        let cp_end = i32_at(&table, plc_pcd.checked_add((piece + 1).checked_mul(4)?)?)? as i64;
        let pcd = plc_pcd
            .checked_add((piece_count as usize + 1).checked_mul(4)?)?
            .checked_add(piece.checked_mul(8)?)?;
        let fc = u32_at(&table, pcd.checked_add(2)?)?;
        let remaining = ccp_text as i64 - units.len() as i64;
        let count = (cp_end - cp_start).min(remaining);
        if count <= 0 {
            continue;
        }
        let count = count as usize;
        if fc & 0x4000_0000 != 0 {
            let offset = ((fc & 0x3FFF_FFFF) / 2) as usize;
            for j in 0..count {
                let Some(byte) = offset.checked_add(j).and_then(|i| word_document.get(i)) else {
                    break;
                };
                units.push(decode_compressed(*byte) as u16);
            }
        } else {
            let offset = fc as usize;
            for j in 0..count {
                let Some(byte_offset) = j
                    .checked_mul(2)
                    .and_then(|double| offset.checked_add(double))
                else {
                    break;
                };
                // C#: `offset + j * 2 + 1 < wordDocument.Length`.
                if byte_offset + 1 >= word_document.len() {
                    break;
                }
                units.push(u16_at(&word_document, byte_offset)?);
            }
        }
    }
    Some(
        char::decode_utf16(units.iter().copied())
            .map(|unit| unit.unwrap_or('\u{FFFD}'))
            .collect(),
    )
}

/// Turns Word text into plain lines. Table rows (cells end with `\a`, a row
/// ends with an extra `\a`) become one line per paragraph index with the
/// cells joined by tabs.
pub fn to_lines(text: &str) -> Vec<String> {
    let text = remove_field_codes(text);
    let mut lines: Vec<String> = Vec::new();
    let mut paragraph = String::new();
    let mut cells: Vec<Vec<String>> = Vec::new();
    let mut cell_paragraphs: Vec<String> = Vec::new();

    for ch in text.chars() {
        match ch {
            '\r' | '\u{000B}' | '\u{000C}' => {
                if !cells.is_empty() || !cell_paragraphs.is_empty() {
                    cell_paragraphs.push(std::mem::take(&mut paragraph));
                } else {
                    lines.push(std::mem::take(&mut paragraph));
                }
            }
            '\u{0007}' => {
                if paragraph.is_empty() && cell_paragraphs.is_empty() && !cells.is_empty() {
                    add_row(&mut lines, &cells); // row end mark
                    cells.clear();
                } else {
                    cell_paragraphs.push(std::mem::take(&mut paragraph));
                    cells.push(std::mem::take(&mut cell_paragraphs));
                }
            }
            '\u{001E}' => paragraph.push('-'),
            '\u{00A0}' => paragraph.push(' '),
            '\t' => paragraph.push('\t'),
            _ => {
                if ch >= ' ' {
                    paragraph.push(ch);
                }
            }
        }
    }

    if !cell_paragraphs.is_empty() || (!paragraph.is_empty() && !cells.is_empty()) {
        cell_paragraphs.push(std::mem::take(&mut paragraph));
        cells.push(std::mem::take(&mut cell_paragraphs));
    }
    if !cells.is_empty() {
        add_row(&mut lines, &cells);
    }
    if !paragraph.is_empty() {
        lines.push(paragraph);
    }
    lines
}

fn add_row(lines: &mut Vec<String>, cells: &[Vec<String>]) {
    let row_lines = cells.iter().map(|cell| cell.len()).max().unwrap_or(0);
    for index in 0..row_lines {
        let parts: Vec<&str> = cells
            .iter()
            .map(|cell| cell.get(index).map_or("", String::as_str))
            .collect();
        lines.push(parts.join("\t"));
    }
    lines.push(String::new());
}

/// Fields are stored as `\x13` code `\x14` result `\x15` — keep the result
/// only.
fn remove_field_codes(text: &str) -> String {
    if !text.contains('\u{0013}') {
        return text.to_string();
    }
    let mut result = String::with_capacity(text.len());
    let mut depth: usize = 0;
    let mut in_code: Vec<bool> = Vec::new();
    for ch in text.chars() {
        if ch == '\u{0013}' {
            depth += 1;
            in_code.push(true);
        } else if ch == '\u{0014}' && depth > 0 {
            in_code.pop();
            in_code.push(false);
        } else if ch == '\u{0015}' && depth > 0 {
            depth -= 1;
            in_code.pop();
        } else if depth == 0 || !in_code.contains(&true) {
            result.push(ch);
        }
    }
    result
}

const CP1252_HIGH: [char; 32] = [
    '€', '\u{0081}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{008D}', 'Ž',
    '\u{008F}', '\u{0090}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{009D}',
    'ž', 'Ÿ',
];

fn decode_compressed(byte: u8) -> char {
    if (0x80..=0x9F).contains(&byte) {
        CP1252_HIGH[(byte - 0x80) as usize]
    } else {
        byte as char
    }
}

// ---------------------------------------------------------------------------
// OLE compound file
// ---------------------------------------------------------------------------

struct DirectoryEntry {
    name: String,
    entry_type: u8,
    start_sector: u32,
    size: u64,
}

struct CompoundFile<'a> {
    file: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_stream_cutoff: u32,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    entries: Vec<DirectoryEntry>,
    mini_stream: Option<Vec<u8>>,
}

fn sector_offset(file_len: usize, sector_size: usize, sector: u32) -> Option<usize> {
    let offset = (sector as usize).checked_add(1)?.checked_mul(sector_size)?;
    if offset.checked_add(sector_size)? <= file_len {
        Some(offset)
    } else {
        None
    }
}

fn read_chain(
    file: &[u8],
    sector_size: usize,
    fat: &[u32],
    start: u32,
    size: Option<usize>,
) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut sector = start;
    let mut guard: usize = 0;
    while sector < END_OF_CHAIN {
        if guard > fat.len() {
            break;
        }
        guard += 1;
        let offset = sector_offset(file.len(), sector_size, sector)?;
        let slice = file.get(offset..offset.checked_add(sector_size)?)?;
        bytes.extend_from_slice(slice);
        let Some(&next) = fat.get(sector as usize) else {
            break;
        };
        sector = next;
    }
    if let Some(size) = size
        && size < bytes.len()
    {
        bytes.truncate(size);
    }
    Some(bytes)
}

impl<'a> CompoundFile<'a> {
    fn new(file: &'a [u8]) -> Option<Self> {
        let sector_shift = u16_at(file, 0x1E)?;
        let sector_size = 1usize.checked_shl(sector_shift as u32)?;
        if sector_size != 512 && sector_size != 4096 {
            return None;
        }
        let mini_shift = u16_at(file, 0x20)?;
        let mini_sector_size = 1usize.checked_shl(mini_shift as u32)?;
        if mini_sector_size == 0 {
            return None;
        }
        let fat_sector_count = u32_at(file, 0x2C)?;
        let directory_start = u32_at(file, 0x30)?;
        let mini_stream_cutoff = u32_at(file, 0x38)?;
        let mini_fat_start = u32_at(file, 0x3C)?;
        let mut difat = u32_at(file, 0x44)?;

        // DIFAT: the first 109 FAT sector numbers are in the header, the
        // rest in a chain of DIFAT sectors.
        let mut fat_sectors: Vec<u32> = Vec::new();
        for index in 0..109 {
            if fat_sectors.len() as u64 >= fat_sector_count as u64 {
                break;
            }
            fat_sectors.push(u32_at(file, 0x4C + index * 4)?);
        }
        let mut guard: usize = 0;
        while (fat_sectors.len() as u64) < fat_sector_count as u64
            && difat < END_OF_CHAIN
            && guard < 100_000
        {
            guard += 1;
            let offset = sector_offset(file.len(), sector_size, difat)?;
            let per_sector = sector_size / 4 - 1;
            for index in 0..per_sector {
                if fat_sectors.len() as u64 >= fat_sector_count as u64 {
                    break;
                }
                fat_sectors.push(u32_at(file, offset + index * 4)?);
            }
            difat = u32_at(file, offset + per_sector * 4)?;
        }

        let mut fat: Vec<u32> = Vec::new();
        for &sector in &fat_sectors {
            let offset = sector_offset(file.len(), sector_size, sector)?;
            for index in 0..sector_size / 4 {
                fat.push(u32_at(file, offset + index * 4)?);
            }
        }

        let directory = read_chain(file, sector_size, &fat, directory_start, None)?;
        let mut entries: Vec<DirectoryEntry> = Vec::new();
        let mut offset: usize = 0;
        while offset + 128 <= directory.len() {
            let name_length = u16_at(&directory, offset + 64).unwrap_or(0) as usize;
            let name = if (2..=64).contains(&name_length) {
                let raw = &directory[offset..offset + name_length - 2];
                let units: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                    .collect();
                char::decode_utf16(units.iter().copied())
                    .map(|unit| unit.unwrap_or('\u{FFFD}'))
                    .collect()
            } else {
                String::new()
            };
            entries.push(DirectoryEntry {
                name,
                entry_type: directory[offset + 66],
                start_sector: u32_at(&directory, offset + 116)?,
                size: u32_at(&directory, offset + 120)? as u64,
            });
            offset += 128;
        }

        let mut mini_fat: Vec<u32> = Vec::new();
        if mini_fat_start < END_OF_CHAIN {
            let mini_fat_bytes = read_chain(file, sector_size, &fat, mini_fat_start, None)?;
            let mut mini_offset: usize = 0;
            while mini_offset + 4 <= mini_fat_bytes.len() {
                mini_fat.push(u32_at(&mini_fat_bytes, mini_offset)?);
                mini_offset += 4;
            }
        }

        Some(Self {
            file,
            sector_size,
            mini_sector_size,
            mini_stream_cutoff,
            fat,
            mini_fat,
            entries,
            mini_stream: None,
        })
    }

    fn read_stream(&mut self, name: &str) -> Option<Vec<u8>> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.entry_type == 2 && entry.name == name)?;
        let (start, size) = (entry.start_sector, entry.size);
        if size < self.mini_stream_cutoff as u64 {
            self.read_mini_chain(start, size)
        } else {
            let size = usize::try_from(size).ok()?;
            read_chain(self.file, self.sector_size, &self.fat, start, Some(size))
        }
    }

    fn read_mini_chain(&mut self, start: u32, size: u64) -> Option<Vec<u8>> {
        if self.mini_stream.is_none() {
            let loaded = match self.entries.first() {
                None => Vec::new(),
                Some(root) => {
                    let root_size = usize::try_from(root.size).ok()?;
                    read_chain(
                        self.file,
                        self.sector_size,
                        &self.fat,
                        root.start_sector,
                        Some(root_size),
                    )?
                }
            };
            self.mini_stream = Some(loaded);
        }
        let mini_stream = self.mini_stream.as_ref()?;
        let mut bytes = Vec::new();
        let mut sector = start;
        let mut guard: usize = 0;
        while sector < END_OF_CHAIN {
            if guard > self.mini_fat.len() {
                break;
            }
            guard += 1;
            let offset = (sector as usize).checked_mul(self.mini_sector_size)?;
            let Some(slice) = self
                .mini_stream
                .as_ref()
                .and_then(|stream| stream.get(offset..offset.checked_add(self.mini_sector_size)?))
            else {
                break;
            };
            if offset + self.mini_sector_size > mini_stream.len() {
                break;
            }
            bytes.extend_from_slice(slice);
            let Some(&next) = self.mini_fat.get(sector as usize) else {
                break;
            };
            sector = next;
        }
        let size = usize::try_from(size).ok()?;
        if size < bytes.len() {
            bytes.truncate(size);
        }
        Some(bytes)
    }
}

// ---------------------------------------------------------------------------
// DOCX: ZIP container
// ---------------------------------------------------------------------------

struct ZipEntry {
    name: String,
    method: u16,
    compressed_size: u64,
    uncompressed_size: u64,
    crc32: u32,
    local_header_offset: u64,
}

fn crc32_of(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (index, entry) in table.iter_mut().enumerate() {
        let mut crc = index as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
        *entry = crc;
    }
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        let slot = ((crc ^ byte as u32) & 0xFF) as usize;
        crc = table[slot] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

fn find_end_of_central_directory(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let earliest = data.len() - 22 - 65_535usize.min(data.len() - 22);
    let mut position = data.len() - 22;
    loop {
        if u32_at(data, position) == Some(0x0605_4B50) {
            let comment_len = u16_at(data, position + 20)? as usize;
            if position + 22 + comment_len == data.len() {
                return Some(position);
            }
        }
        if position == earliest {
            return None;
        }
        position -= 1;
    }
}

fn zip_entries(data: &[u8]) -> Option<Vec<ZipEntry>> {
    let eocd = find_end_of_central_directory(data)?;
    let total = u16_at(data, eocd + 10)? as usize;
    let cd_size = u32_at(data, eocd + 12)?;
    let cd_offset = u32_at(data, eocd + 16)?;
    if total == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        return None; // ZIP64: unsupported (see module header)
    }
    let cd_start = cd_offset as usize;
    if cd_start.checked_add(cd_size as usize)? > eocd {
        return None;
    }
    let mut entries = Vec::new();
    let mut offset = cd_start;
    for _ in 0..total {
        if u32_at(data, offset) != Some(0x0201_4B50) {
            return None;
        }
        let method = u16_at(data, offset + 10)?;
        let crc = u32_at(data, offset + 16)?;
        let compressed_size = u32_at(data, offset + 20)? as u64;
        let uncompressed_size = u32_at(data, offset + 24)? as u64;
        let name_len = u16_at(data, offset + 28)? as usize;
        let extra_len = u16_at(data, offset + 30)? as usize;
        let comment_len = u16_at(data, offset + 32)? as usize;
        let local_header_offset = u32_at(data, offset + 42)? as u64;
        if compressed_size == 0xFFFF_FFFF
            || uncompressed_size == 0xFFFF_FFFF
            || local_header_offset == 0xFFFF_FFFF
        {
            return None;
        }
        let name_start = offset.checked_add(46)?;
        let name_end = name_start.checked_add(name_len)?;
        let name_bytes = data.get(name_start..name_end)?;
        entries.push(ZipEntry {
            name: String::from_utf8_lossy(name_bytes).into_owned(),
            method,
            compressed_size,
            uncompressed_size,
            crc32: crc,
            local_header_offset,
        });
        offset = name_end.checked_add(extra_len)?.checked_add(comment_len)?;
    }
    Some(entries)
}

fn extract_document_xml(data: &[u8]) -> Option<Vec<u8>> {
    let entries = zip_entries(data)?;
    let entry = entries
        .iter()
        .find(|entry| entry.name.eq_ignore_ascii_case("word/document.xml"))
        .or_else(|| {
            entries.iter().find(|entry| {
                let lower = entry.name.to_ascii_lowercase();
                lower.starts_with("word/") && lower.ends_with("document.xml")
            })
        })?;
    if entry.uncompressed_size > MAX_DOCUMENT_XML_SIZE {
        return None;
    }
    let local = usize::try_from(entry.local_header_offset).ok()?;
    if u32_at(data, local) != Some(0x0403_4B50) {
        return None;
    }
    let name_len = u16_at(data, local + 26)? as usize;
    let extra_len = u16_at(data, local + 28)? as usize;
    let data_start = local
        .checked_add(30)?
        .checked_add(name_len)?
        .checked_add(extra_len)?;
    let data_end = data_start.checked_add(usize::try_from(entry.compressed_size).ok()?)?;
    let compressed = data.get(data_start..data_end)?;
    let output: Vec<u8> = match entry.method {
        0 => {
            if entry.compressed_size != entry.uncompressed_size {
                return None;
            }
            compressed.to_vec()
        }
        8 => {
            let limit = usize::try_from(entry.uncompressed_size)
                .ok()?
                .saturating_add(1);
            let decompressed =
                miniz_oxide::inflate::decompress_to_vec_with_limit(compressed, limit).ok()?;
            if decompressed.len() as u64 != entry.uncompressed_size {
                return None;
            }
            decompressed
        }
        _ => return None,
    };
    if crc32_of(&output) != entry.crc32 {
        return None;
    }
    Some(output)
}

// ---------------------------------------------------------------------------
// DOCX: small XML parser (namespace-aware for the subset the reader needs)
// ---------------------------------------------------------------------------

struct XmlAttribute {
    namespace: String,
    local: String,
    value: String,
}

struct XmlElement {
    namespace: String,
    local: String,
    attributes: Vec<XmlAttribute>,
    children: Vec<XmlNode>,
}

enum XmlNode {
    Element(XmlElement),
    Text(String),
}

impl XmlElement {
    fn child_elements(&self) -> impl Iterator<Item = &XmlElement> {
        self.children.iter().filter_map(|node| match node {
            XmlNode::Element(element) => Some(element),
            XmlNode::Text(_) => None,
        })
    }
}

fn is_word(element: &XmlElement, local: &str) -> bool {
    element.namespace == W_NS && element.local == local
}

struct OpenElement {
    qname: String,
    element: XmlElement,
    scope: Vec<(String, String)>,
}

struct XmlParser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
    stack: Vec<OpenElement>,
    root: Option<XmlElement>,
}

fn split_qname(qname: &str) -> Option<(String, String)> {
    match qname.split_once(':') {
        Some((prefix, local)) => {
            if prefix.is_empty() || local.is_empty() {
                None
            } else {
                Some((prefix.to_string(), local.to_string()))
            }
        }
        None => {
            if qname.is_empty() {
                None
            } else {
                Some((String::new(), qname.to_string()))
            }
        }
    }
}

fn lookup_namespace(scope: &[(String, String)], prefix: &str) -> Option<String> {
    scope
        .iter()
        .rev()
        .find(|(candidate, _)| candidate == prefix)
        .map(|(_, uri)| uri.clone())
}

fn resolve_namespace(scope: &[(String, String)], prefix: &str, for_attribute: bool) -> String {
    if prefix.is_empty() {
        if for_attribute {
            String::new()
        } else {
            lookup_namespace(scope, "").unwrap_or_default()
        }
    } else if let Some(uri) = lookup_namespace(scope, prefix) {
        uri
    } else if prefix == "w" {
        // Lenient fallback for an undeclared `w` prefix (module header).
        W_NS.to_string()
    } else {
        String::new()
    }
}

fn decode_entities(raw: &str) -> Option<String> {
    if !raw.contains('&') {
        return Some(raw.to_string());
    }
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(index) = rest.find('&') {
        output.push_str(&rest[..index]);
        let after = &rest[index + 1..];
        let semicolon = after.find(';')?;
        if semicolon > 32 {
            return None;
        }
        let token = &after[..semicolon];
        match token {
            "amp" => output.push('&'),
            "lt" => output.push('<'),
            "gt" => output.push('>'),
            "quot" => output.push('"'),
            "apos" => output.push('\''),
            _ if token.starts_with("#x") || token.starts_with("#X") => {
                let value = u32::from_str_radix(&token[2..], 16).ok()?;
                push_char_reference(&mut output, value)?;
            }
            _ if token.starts_with('#') => {
                let value: u32 = token[1..].parse().ok()?;
                push_char_reference(&mut output, value)?;
            }
            _ => return None,
        }
        rest = &after[semicolon + 1..];
    }
    output.push_str(rest);
    Some(output)
}

fn push_char_reference(output: &mut String, value: u32) -> Option<()> {
    if value == 0 {
        return None;
    }
    output.push(char::from_u32(value)?);
    Some(())
}

impl<'a> XmlParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
            stack: Vec::new(),
            root: None,
        }
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.input[self.pos..].starts_with(prefix)
    }

    fn find_from(&self, needle: &str, from: usize) -> Option<usize> {
        self.input
            .get(from..)?
            .find(needle)
            .map(|index| from + index)
    }

    fn skip_whitespace(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn append_text(&mut self, text: String) -> Option<()> {
        if let Some(top) = self.stack.last_mut() {
            if !text.is_empty() {
                top.element.children.push(XmlNode::Text(text));
            }
            Some(())
        } else if text.trim().is_empty() {
            Some(())
        } else {
            None
        }
    }

    fn append_element(&mut self, element: XmlElement) -> Option<()> {
        if let Some(top) = self.stack.last_mut() {
            top.element.children.push(XmlNode::Element(element));
            Some(())
        } else if self.root.is_none() {
            self.root = Some(element);
            Some(())
        } else {
            None
        }
    }

    fn skip_declaration(&mut self) -> Option<()> {
        self.pos += 2;
        let mut bracket_depth: i32 = 0;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'[' => bracket_depth += 1,
                b']' => bracket_depth -= 1,
                b'>' if bracket_depth <= 0 => {
                    self.pos += 1;
                    return Some(());
                }
                _ => {}
            }
            self.pos += 1;
        }
        None
    }

    fn parse_end_tag(&mut self) -> Option<()> {
        self.pos += 2;
        let start = self.pos;
        while self.pos < self.bytes.len()
            && !self.bytes[self.pos].is_ascii_whitespace()
            && self.bytes[self.pos] != b'>'
        {
            self.pos += 1;
        }
        let name = &self.input[start..self.pos];
        if name.is_empty() {
            return None;
        }
        self.skip_whitespace();
        if self.bytes.get(self.pos) != Some(&b'>') {
            return None;
        }
        self.pos += 1;
        let frame = self.stack.pop()?;
        if frame.qname != name {
            return None;
        }
        self.append_element(frame.element)
    }

    fn parse_start_tag(&mut self) -> Option<()> {
        self.pos += 1; // consume '<'
        let name_start = self.pos;
        while self.pos < self.bytes.len()
            && !self.bytes[self.pos].is_ascii_whitespace()
            && self.bytes[self.pos] != b'/'
            && self.bytes[self.pos] != b'>'
        {
            self.pos += 1;
        }
        let qname = self.input[name_start..self.pos].to_string();
        if qname.is_empty() {
            return None;
        }
        let mut raw_attributes: Vec<(String, String)> = Vec::new();
        let mut self_closing = false;
        loop {
            self.skip_whitespace();
            let byte = *self.bytes.get(self.pos)?;
            if byte == b'>' {
                self.pos += 1;
                break;
            }
            if byte == b'/' {
                if self.bytes.get(self.pos + 1) != Some(&b'>') {
                    return None;
                }
                self.pos += 2;
                self_closing = true;
                break;
            }
            let attr_start = self.pos;
            while self.pos < self.bytes.len()
                && !self.bytes[self.pos].is_ascii_whitespace()
                && self.bytes[self.pos] != b'='
                && self.bytes[self.pos] != b'/'
                && self.bytes[self.pos] != b'>'
            {
                self.pos += 1;
            }
            let attr_name = self.input[attr_start..self.pos].to_string();
            if attr_name.is_empty() {
                return None;
            }
            self.skip_whitespace();
            if self.bytes.get(self.pos) != Some(&b'=') {
                return None;
            }
            self.pos += 1;
            self.skip_whitespace();
            let quote = *self.bytes.get(self.pos)?;
            if quote != b'"' && quote != b'\'' {
                return None;
            }
            self.pos += 1;
            let value_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos] != quote {
                if self.bytes[self.pos] == b'<' {
                    return None;
                }
                self.pos += 1;
            }
            if self.pos >= self.bytes.len() {
                return None;
            }
            let raw_value = &self.input[value_start..self.pos];
            self.pos += 1;
            raw_attributes.push((attr_name, decode_entities(raw_value)?));
        }

        if !self_closing && self.stack.len() >= MAX_XML_DEPTH {
            return None;
        }
        let mut scope: Vec<(String, String)> = match self.stack.last() {
            Some(top) => top.scope.clone(),
            None => vec![("xml".to_string(), XML_NS.to_string())],
        };
        for (attr_name, attr_value) in &raw_attributes {
            let declared_prefix = if attr_name == "xmlns" {
                Some(String::new())
            } else {
                attr_name
                    .strip_prefix("xmlns:")
                    .map(|prefix| prefix.to_string())
            };
            if let Some(prefix) = declared_prefix {
                if let Some(existing) = scope.iter_mut().find(|(candidate, _)| *candidate == prefix)
                {
                    existing.1.clone_from(attr_value);
                } else {
                    scope.push((prefix, attr_value.clone()));
                }
            }
        }

        let (prefix, local) = split_qname(&qname)?;
        let namespace = resolve_namespace(&scope, &prefix, false);
        let mut attributes: Vec<XmlAttribute> = Vec::new();
        for (attr_name, attr_value) in &raw_attributes {
            if attr_name == "xmlns" || attr_name.starts_with("xmlns:") {
                continue;
            }
            let (attr_prefix, attr_local) = split_qname(attr_name)?;
            attributes.push(XmlAttribute {
                namespace: resolve_namespace(&scope, &attr_prefix, true),
                local: attr_local,
                value: attr_value.clone(),
            });
        }
        let element = XmlElement {
            namespace,
            local,
            attributes,
            children: Vec::new(),
        };
        if self_closing {
            self.append_element(element)
        } else {
            self.stack.push(OpenElement {
                qname,
                element,
                scope,
            });
            Some(())
        }
    }

    fn parse(mut self) -> Option<XmlElement> {
        while self.pos < self.bytes.len() {
            if self.starts_with("<!--") {
                let end = self.find_from("-->", self.pos + 4)?;
                self.pos = end + 3;
            } else if self.starts_with("<![CDATA[") {
                let start = self.pos + 9;
                let end = self.find_from("]]>", start)?;
                let text = self.input[start..end].to_string();
                self.pos = end + 3;
                self.append_text(text)?;
            } else if self.starts_with("<?") {
                let end = self.find_from("?>", self.pos + 2)?;
                self.pos = end + 2;
            } else if self.starts_with("<!") {
                self.skip_declaration()?;
            } else if self.starts_with("</") {
                self.parse_end_tag()?;
            } else if self.starts_with("<") {
                self.parse_start_tag()?;
            } else {
                let start = self.pos;
                let mut end = start;
                while end < self.bytes.len() && self.bytes[end] != b'<' {
                    end += 1;
                }
                let text = decode_entities(&self.input[start..end])?;
                self.pos = end;
                self.append_text(text)?;
            }
        }
        if !self.stack.is_empty() {
            return None;
        }
        self.root
    }
}

fn parse_xml(input: &str) -> Option<XmlElement> {
    XmlParser::new(input).parse()
}

fn decode_utf16_bytes(bytes: &[u8], little_endian: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    char::decode_utf16(units.iter().copied())
        .collect::<Result<String, _>>()
        .ok()
}

fn decode_xml_bytes(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8(rest.to_vec()).ok()
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        decode_utf16_bytes(rest, true)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        decode_utf16_bytes(rest, false)
    } else if bytes.len() >= 4 && bytes[0] == 0x3C && bytes[1] == 0 {
        decode_utf16_bytes(bytes, true)
    } else if bytes.len() >= 4 && bytes[0] == 0 && bytes[1] == 0x3C {
        decode_utf16_bytes(bytes, false)
    } else {
        String::from_utf8(bytes.to_vec()).ok()
    }
}

// ---------------------------------------------------------------------------
// DOCX: document walk (C# AddBlocks / AddTable / GetParagraphLines)
// ---------------------------------------------------------------------------

/// The `.docx` part of [`get_lines`]: `None` when the file is not a readable
/// `.docx`.
pub fn get_docx_lines(file_name: &str) -> Option<Vec<String>> {
    if !is_docx(file_name) {
        return None;
    }
    let data = read_capped(file_name, MAX_FILE_SIZE)?;
    let xml_bytes = extract_document_xml(&data)?;
    if xml_bytes.len() as u64 > MAX_DOCUMENT_XML_SIZE {
        return None;
    }
    let xml_text = decode_xml_bytes(&xml_bytes)?;
    let root = parse_xml(&xml_text)?;
    let body = root.child_elements().find(|child| is_word(child, "body"))?;
    let mut lines = Vec::new();
    add_blocks(body, &mut lines);
    Some(lines)
}

/// Paragraphs, tables and content controls in document order.
fn add_blocks(container: &XmlElement, lines: &mut Vec<String>) {
    for element in container.child_elements() {
        if is_word(element, "p") {
            lines.extend(get_paragraph_lines(element));
        } else if is_word(element, "tbl") {
            add_table(element, lines);
        } else if is_word(element, "sdt") {
            if let Some(content) = element
                .child_elements()
                .find(|child| is_word(child, "sdtContent"))
            {
                add_blocks(content, lines);
            }
        } else if is_word(element, "customXml") || is_word(element, "ins") {
            add_blocks(element, lines);
        }
    }
}

fn add_table(table: &XmlElement, lines: &mut Vec<String>) {
    for row in table.child_elements().filter(|child| is_word(child, "tr")) {
        let mut cells: Vec<Vec<String>> = Vec::new();
        for cell in row.child_elements().filter(|child| is_word(child, "tc")) {
            let mut cell_lines: Vec<String> = Vec::new();
            add_blocks(cell, &mut cell_lines);
            // A nested table ends with an empty separator line — empty
            // paragraphs before text are kept, they place the text on the
            // right line (start/end rows).
            while cell_lines.len() > 1 && cell_lines.last().is_some_and(|last| last.is_empty()) {
                cell_lines.pop();
            }
            if cell_lines.is_empty() {
                cell_lines.push(String::new());
            }
            cells.push(cell_lines);
        }
        if !cells.is_empty() {
            add_row(lines, &cells);
        }
    }
}

struct ParagraphState {
    lines: Vec<String>,
    text: String,
    in_field_code: bool,
}

fn element_text(element: &XmlElement) -> String {
    let mut text = String::new();
    for child in &element.children {
        match child {
            XmlNode::Text(value) => text.push_str(value),
            XmlNode::Element(child_element) => text.push_str(&element_text(child_element)),
        }
    }
    text
}

/// Skip tracked deletions and text from text boxes etc. that hold their own
/// paragraphs (C# `IsInsideDeletionOrNestedParagraph`).
fn inside_bad_ancestor(ancestors: &[&XmlElement]) -> bool {
    ancestors.iter().any(|ancestor| {
        is_word(ancestor, "del") || is_word(ancestor, "moveFrom") || is_word(ancestor, "p")
    })
}

fn visit_paragraph_descendant<'a>(
    element: &'a XmlElement,
    ancestors: &mut Vec<&'a XmlElement>,
    parent: &'a XmlElement,
    state: &mut ParagraphState,
) {
    let inside_bad = inside_bad_ancestor(ancestors);
    if !inside_bad && element.namespace == W_NS {
        match element.local.as_str() {
            "fldChar" => {
                let field_type = element
                    .attributes
                    .iter()
                    .find(|attribute| {
                        attribute.namespace == W_NS && attribute.local == "fldCharType"
                    })
                    .map(|attribute| attribute.value.as_str());
                match field_type {
                    Some("begin") => state.in_field_code = true,
                    Some("separate" | "end") => state.in_field_code = false,
                    _ => {}
                }
            }
            "t" => {
                if !state.in_field_code {
                    state.text.push_str(&element_text(element));
                }
            }
            "tab" => {
                if is_word(parent, "r") {
                    state.text.push('\t');
                }
            }
            "br" | "cr" => {
                if is_word(parent, "r") {
                    state.lines.push(std::mem::take(&mut state.text));
                }
            }
            "noBreakHyphen" => state.text.push('-'),
            _ => {}
        }
    }
    if inside_bad {
        return;
    }
    ancestors.push(element);
    for child in element.child_elements() {
        visit_paragraph_descendant(child, ancestors, element, state);
    }
    ancestors.pop();
}

fn get_paragraph_lines(paragraph: &XmlElement) -> Vec<String> {
    let mut state = ParagraphState {
        lines: Vec::new(),
        text: String::new(),
        in_field_code: false,
    };
    let mut ancestors: Vec<&XmlElement> = Vec::new();
    for child in paragraph.child_elements() {
        visit_paragraph_descendant(child, &mut ancestors, paragraph, &mut state);
    }
    // The C# code replaces non-breaking spaces only in the final segment.
    state.lines.push(state.text.replace('\u{00A0}', " "));
    state.lines
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    // ----- temp files -------------------------------------------------------

    fn write_temp(extension: &str, bytes: &[u8]) -> (PathBuf, String) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "subtitleedit-word-{}-{nanos}.{extension}",
            std::process::id()
        ));
        std::fs::write(&path, bytes).expect("write temp fixture");
        let name = path.to_string_lossy().into_owned();
        (path, name)
    }

    fn remove(path: &PathBuf) {
        let _ = std::fs::remove_file(path);
    }

    // ----- synthetic OLE compound file builder ------------------------------
    //
    // A minimal but spec-shaped CFB: 512-byte sectors, one FAT sector, one
    // directory sector. Streams are either stored in regular FAT chains
    // (padded to at least the 4096-byte mini-stream cutoff) or, with
    // `use_mini`, in 64-byte mini sectors reached through a miniFAT and the
    // root entry's mini stream.

    fn put_u16(buffer: &mut [u8], offset: usize, value: u16) {
        buffer[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u32(buffer: &mut [u8], offset: usize, value: u32) {
        buffer[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_i32(buffer: &mut [u8], offset: usize, value: i32) {
        put_u32(buffer, offset, value as u32);
    }

    /// CLX (Pcdt) table stream: one `0x02` record at offset 0 holding the
    /// given `(cp_start, cp_end, fc)` pieces.
    fn make_table_stream(pieces: &[(i32, i32, u32)]) -> Vec<u8> {
        let count = pieces.len();
        let lcb = (4 * (count + 1) + 8 * count) as i32;
        let mut buffer = vec![0u8; 5 + lcb as usize];
        buffer[0] = 0x02;
        put_i32(&mut buffer, 1, lcb);
        let plc_pcd = 5;
        for index in 0..=count {
            let cp = if index < count {
                pieces[index].0
            } else {
                pieces[count - 1].1
            };
            put_i32(&mut buffer, plc_pcd + index * 4, cp);
        }
        let pcd_base = plc_pcd + (count + 1) * 4;
        for (index, piece) in pieces.iter().enumerate() {
            put_u32(&mut buffer, pcd_base + index * 8 + 2, piece.2);
        }
        buffer
    }

    fn make_word_stream(
        ccp_text: i32,
        flags: u16,
        fc_clx: i32,
        lcb_clx: i32,
        len: usize,
    ) -> Vec<u8> {
        let mut buffer = vec![0u8; len];
        put_u16(&mut buffer, 0, 0xA5EC);
        put_u16(&mut buffer, 0x0A, flags);
        put_i32(&mut buffer, 0x4C, ccp_text);
        put_i32(&mut buffer, 0x01A2, fc_clx);
        put_i32(&mut buffer, 0x01A6, lcb_clx);
        buffer
    }

    fn build_cfb(streams: &[(&str, &[u8])], use_mini: bool) -> Vec<u8> {
        const FREE: u32 = 0xFFFF_FFFF;
        const END: u32 = 0xFFFF_FFFE;
        const FAT_SECT: u32 = 0xFFFF_FFFD;

        // Mini-stream layout (when requested).
        let mut mini_stream: Vec<u8> = Vec::new();
        let mut mini_fat: Vec<u32> = Vec::new();
        let mut mini_starts: Vec<u32> = Vec::new();
        if use_mini {
            for (_, data) in streams {
                let start = mini_fat.len() as u32;
                mini_starts.push(start);
                let count = data.len().div_ceil(64).max(1);
                for index in 0..count {
                    if index + 1 < count {
                        mini_fat.push(start + index as u32 + 1);
                    } else {
                        mini_fat.push(END);
                    }
                    let from = index * 64;
                    let to = ((index + 1) * 64).min(data.len());
                    let mut chunk = vec![0u8; 64];
                    if from < data.len() {
                        chunk[..to - from].copy_from_slice(&data[from..to]);
                    }
                    mini_stream.extend_from_slice(&chunk);
                }
            }
        }

        let mut next_sector: u32 = 0;
        let mut allocate = |count: usize| -> Vec<u32> {
            let sectors: Vec<u32> = (0..count as u32).map(|i| next_sector + i).collect();
            next_sector += count as u32;
            sectors
        };

        let root_sectors = if use_mini {
            allocate(mini_stream.len().div_ceil(512).max(1))
        } else {
            Vec::new()
        };
        let mini_fat_sectors = if use_mini {
            allocate((mini_fat.len() * 4).div_ceil(512).max(1))
        } else {
            Vec::new()
        };
        let mut stream_sectors: Vec<Vec<u32>> = Vec::new();
        let mut stream_padded: Vec<Vec<u8>> = Vec::new();
        if !use_mini {
            for (_, data) in streams {
                let padded_len = data.len().div_ceil(512).max(8) * 512;
                let sectors = allocate(padded_len / 512);
                let mut padded = data.to_vec();
                padded.resize(padded_len, 0);
                stream_sectors.push(sectors);
                stream_padded.push(padded);
            }
        }
        let directory_sector = allocate(1)[0];
        let fat_sector = allocate(1)[0];
        let total_sectors = next_sector as usize;

        let mut fat = vec![FREE; total_sectors.max(128)];
        let mut link_chain = |chain: &[u32]| {
            for (index, &sector) in chain.iter().enumerate() {
                fat[sector as usize] = if index + 1 < chain.len() {
                    chain[index + 1]
                } else {
                    END
                };
            }
        };
        link_chain(&root_sectors);
        link_chain(&mini_fat_sectors);
        link_chain(&[directory_sector]);
        for chain in &stream_sectors {
            link_chain(chain);
        }
        fat[fat_sector as usize] = FAT_SECT;

        let mut file = vec![0u8; 512 + total_sectors * 512];
        let sector_offset = |sector: u32| (sector as usize + 1) * 512;
        let write_at_sector = |file: &mut Vec<u8>, sector: u32, data: &[u8]| {
            let offset = sector_offset(sector);
            file[offset..offset + data.len()].copy_from_slice(data);
        };

        // Header.
        file[..8].copy_from_slice(&COMPOUND_FILE_SIGNATURE);
        put_u16(&mut file, 0x18, 0x003E);
        put_u16(&mut file, 0x1A, 3);
        put_u16(&mut file, 0x1C, 0xFFFE);
        put_u16(&mut file, 0x1E, 9);
        put_u16(&mut file, 0x20, 6);
        put_u32(&mut file, 0x2C, 1);
        put_u32(&mut file, 0x30, directory_sector);
        put_u32(&mut file, 0x38, 4096);
        if use_mini {
            put_u32(&mut file, 0x3C, mini_fat_sectors[0]);
            put_u32(&mut file, 0x40, mini_fat_sectors.len() as u32);
        } else {
            put_u32(&mut file, 0x3C, END);
        }
        put_u32(&mut file, 0x44, END);
        for index in 0..109 {
            put_u32(
                &mut file,
                0x4C + index * 4,
                if index == 0 { fat_sector } else { FREE },
            );
        }

        // Stream contents.
        if use_mini {
            let mut root_padded = mini_stream.clone();
            root_padded.resize(root_sectors.len() * 512, 0);
            write_at_sector(&mut file, root_sectors[0], &root_padded);
            let mut mini_fat_bytes = vec![0xFFu8; mini_fat_sectors.len() * 512];
            for (index, entry) in mini_fat.iter().enumerate() {
                put_u32(&mut mini_fat_bytes, index * 4, *entry);
            }
            write_at_sector(&mut file, mini_fat_sectors[0], &mini_fat_bytes);
        } else {
            for (chain, padded) in stream_sectors.iter().zip(&stream_padded) {
                write_at_sector(&mut file, chain[0], padded);
            }
        }

        // Directory.
        let mut entries: Vec<(String, u8, u32, u32)> = Vec::new();
        entries.push((
            "Root Entry".to_string(),
            5,
            if use_mini { root_sectors[0] } else { END },
            if use_mini {
                mini_stream.len() as u32
            } else {
                0
            },
        ));
        for (index, (name, data)) in streams.iter().enumerate() {
            let start = if use_mini {
                mini_starts[index]
            } else {
                stream_sectors[index][0]
            };
            let recorded_size = if use_mini {
                data.len()
            } else {
                stream_padded[index].len()
            };
            entries.push((name.to_string(), 2, start, recorded_size as u32));
        }
        let dir_offset = sector_offset(directory_sector);
        for (index, (name, entry_type, start, size)) in entries.iter().enumerate() {
            let base = dir_offset + index * 128;
            let mut name_units: Vec<u16> = name.encode_utf16().collect();
            name_units.push(0);
            for (position, unit) in name_units.iter().enumerate() {
                put_u16(&mut file, base + position * 2, *unit);
            }
            put_u16(&mut file, base + 64, (name_units.len() * 2) as u16);
            file[base + 66] = *entry_type;
            put_u32(&mut file, base + 116, *start);
            put_u32(&mut file, base + 120, *size);
        }

        // FAT.
        let mut fat_bytes = vec![0xFFu8; 512];
        for (index, entry) in fat.iter().take(128).enumerate() {
            put_u32(&mut fat_bytes, index * 4, *entry);
        }
        write_at_sector(&mut file, fat_sector, &fat_bytes);
        file
    }

    /// Raw Word text mirroring the C# `unknown108_word_table.doc` fixture:
    /// two table rows (cells end `\a`, rows end with an extra `\a`).
    fn fixture_raw_text() -> String {
        let cell_end = '\u{0007}';
        let mut text = String::new();
        // Row 1.
        text.push('1');
        text.push(cell_end);
        text.push_str("00:00:01:00\r00:00:03:12");
        text.push(cell_end);
        text.push_str("2:12");
        text.push(cell_end);
        text.push_str("Hello there\u{2026}\r\u{2013} General test line");
        text.push(cell_end);
        text.push(cell_end); // row end
        // Row 2: empty first cell, empty third cell (`\r\a`).
        text.push(cell_end);
        text.push_str("00:00:05:00");
        text.push(cell_end);
        text.push('\r');
        text.push(cell_end);
        text.push_str("Only one line (ćčž)");
        text.push(cell_end);
        text.push(cell_end); // row end
        text
    }

    fn fixture_expected_lines() -> Vec<String> {
        vec![
            "1\t00:00:01:00\t2:12\tHello there\u{2026}".to_string(),
            "\t00:00:03:12\t\t\u{2013} General test line".to_string(),
            String::new(),
            "\t00:00:05:00\t\tOnly one line (ćčž)".to_string(),
            // The mid-row empty cell is encoded "\r\a", which C# ToLines
            // reads as two empty cell paragraphs — hence one extra row line.
            "\t\t\t".to_string(),
            String::new(),
        ]
    }

    fn build_utf16_doc(text: &str, one_table: bool, use_mini: bool) -> Vec<u8> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let ccp = units.len() as i32;
        let text_offset = 0x200usize;
        let table = make_table_stream(&[(0, ccp, text_offset as u32)]);
        let mut word = make_word_stream(
            ccp,
            if one_table { 0x0200 } else { 0 },
            0,
            (table.len()) as i32,
            text_offset + units.len() * 2,
        );
        for (index, unit) in units.iter().enumerate() {
            put_u16(&mut word, text_offset + index * 2, *unit);
        }
        let table_name = if one_table { "1Table" } else { "0Table" };
        build_cfb(&[("WordDocument", &word), (table_name, &table)], use_mini)
    }

    // ----- synthetic ZIP builder -------------------------------------------

    fn push_u16(buffer: &mut Vec<u8>, value: u16) {
        buffer.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u32(buffer: &mut Vec<u8>, value: u32) {
        buffer.extend_from_slice(&value.to_le_bytes());
    }

    fn build_zip(entries: &[(&str, u16, &[u8])]) -> Vec<u8> {
        struct Local {
            name: String,
            method: u16,
            crc: u32,
            compressed: Vec<u8>,
            uncompressed_len: u32,
            offset: u32,
        }
        let mut out: Vec<u8> = Vec::new();
        let mut locals: Vec<Local> = Vec::new();
        for (name, method, data) in entries {
            let compressed = if *method == 8 {
                miniz_oxide::deflate::compress_to_vec(data, 6)
            } else {
                data.to_vec()
            };
            let offset = out.len() as u32;
            push_u32(&mut out, 0x0403_4B50);
            push_u16(&mut out, 20);
            push_u16(&mut out, 0);
            push_u16(&mut out, *method);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u32(&mut out, crc32_of(data));
            push_u32(&mut out, compressed.len() as u32);
            push_u32(&mut out, data.len() as u32);
            push_u16(&mut out, name.len() as u16);
            push_u16(&mut out, 0);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&compressed);
            locals.push(Local {
                name: name.to_string(),
                method: *method,
                crc: crc32_of(data),
                compressed,
                uncompressed_len: data.len() as u32,
                offset,
            });
        }
        let cd_offset = out.len() as u32;
        for local in &locals {
            push_u32(&mut out, 0x0201_4B50);
            push_u16(&mut out, 20);
            push_u16(&mut out, 20);
            push_u16(&mut out, 0);
            push_u16(&mut out, local.method);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u32(&mut out, local.crc);
            push_u32(&mut out, local.compressed.len() as u32);
            push_u32(&mut out, local.uncompressed_len);
            push_u16(&mut out, local.name.len() as u16);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u16(&mut out, 0);
            push_u32(&mut out, 0);
            push_u32(&mut out, local.offset);
            out.extend_from_slice(local.name.as_bytes());
        }
        let cd_size = out.len() as u32 - cd_offset;
        push_u32(&mut out, 0x0605_4B50);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, locals.len() as u16);
        push_u16(&mut out, locals.len() as u16);
        push_u32(&mut out, cd_size);
        push_u32(&mut out, cd_offset);
        push_u16(&mut out, 0);
        out
    }

    fn wp(runs: &str) -> String {
        format!("<w:p>{runs}</w:p>")
    }

    fn wr(inner: &str) -> String {
        format!("<w:r>{inner}</w:r>")
    }

    fn wt(text: &str) -> String {
        format!("<w:t xml:space=\"preserve\">{text}</w:t>")
    }

    fn docx_xml(body: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
             <w:body>{body}<w:sectPr/></w:body></w:document>"
        )
    }

    fn write_docx(xml: &str, method: u16) -> (PathBuf, String) {
        let zip = build_zip(&[("word/document.xml", method, xml.as_bytes())]);
        write_temp("docx", &zip)
    }

    // ----- C# WordDocumentReaderTest ports ----------------------------------

    #[test]
    fn field_codes_are_dropped() {
        let lines = to_lines("Page \u{0013} PAGE \u{0014}5\u{0015} end\r");
        assert_eq!(lines, vec!["Page 5 end".to_string()]);
    }

    #[test]
    fn field_codes_nested_and_unmatched_markers() {
        // Nested field: only the outer result ("kept") survives.
        let lines = to_lines(
            "A \u{0013}outer \u{0013}inner \u{0014}bad\u{0015}bad\u{0014}kept\u{0015} B\r",
        );
        assert_eq!(lines, vec!["A kept B".to_string()]);
        // Unmatched result/end markers at depth 0 are dropped as controls.
        let lines = to_lines("x\u{0014}y\u{0015}z\r");
        assert_eq!(lines, vec!["xyz".to_string()]);
    }

    #[test]
    fn to_lines_table_rows_from_raw_text() {
        let lines = to_lines(&fixture_raw_text());
        assert_eq!(lines, fixture_expected_lines());
    }

    #[test]
    fn binary_doc_reads_word_table_as_tab_lines() {
        let raw = fixture_raw_text();
        let bytes = build_utf16_doc(&raw, true, false);
        let (path, name) = write_temp("doc", &bytes);
        let is_word = is_word_document(&name);
        let text = get_text(&bytes);
        let lines = get_lines(&name);
        remove(&path);

        assert!(is_word);
        assert_eq!(text.as_deref(), Some(raw.as_str()));
        // The exact C# fixture assertions (WordDocumentReaderTest.cs:20-23).
        let lines = lines.expect("readable .doc");
        assert!(
            lines
                .iter()
                .any(|line| line == "1\t00:00:01:00\t2:12\tHello there\u{2026}")
        );
        assert!(
            lines
                .iter()
                .any(|line| line == "\t00:00:03:12\t\t\u{2013} General test line")
        );
        assert!(
            lines
                .iter()
                .any(|line| line == "\t00:00:05:00\t\tOnly one line (ćčž)")
        );
        assert_eq!(lines, fixture_expected_lines());
    }

    #[test]
    fn binary_doc_uses_0table_and_mini_stream() {
        // 0Table selected by a clear 0x0200 FIB flag.
        let bytes = build_utf16_doc("Hi\r", false, false);
        let (path, name) = write_temp("doc", &bytes);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(lines, Some(vec!["Hi".to_string()]));

        // Same fixture text through the miniFAT / root mini stream path.
        let bytes = build_utf16_doc("Mini\rSecond\u{0007}", true, true);
        let (path, name) = write_temp("doc", &bytes);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(
            lines,
            Some(vec![
                "Mini".to_string(),
                "Second".to_string(),
                String::new()
            ])
        );
    }

    #[test]
    fn binary_doc_compressed_piece_uses_cp1252_high_map() {
        // Bytes: 'H','i',' ',0x85 ('…'),0x96 ('–'),0x80 ('€'),' ',0x81, '\r'.
        let raw_bytes: [u8; 8] = [b'H', b'i', b' ', 0x85, 0x96, 0x80, b' ', 0x81];
        let mut payload = raw_bytes.to_vec();
        payload.push(b'\r');
        let ccp = payload.len() as i32;
        let offset = 0x200usize;
        let fc = 0x4000_0000u32 | ((offset * 2) as u32);
        let table = make_table_stream(&[(0, ccp, fc)]);
        let mut word = make_word_stream(ccp, 0x0200, 0, table.len() as i32, offset + payload.len());
        word[offset..offset + payload.len()].copy_from_slice(&payload);
        let bytes = build_cfb(&[("WordDocument", &word), ("1Table", &table)], false);

        let text = get_text(&bytes);
        assert_eq!(
            text.as_deref(),
            Some("Hi \u{2026}\u{2013}\u{20AC} \u{0081}\r")
        );
        let (path, name) = write_temp("doc", &bytes);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(
            lines,
            Some(vec!["Hi \u{2026}\u{2013}\u{20AC} \u{0081}".to_string()])
        );
    }

    #[test]
    fn binary_doc_mixed_pieces() {
        // Piece 1 (UTF-16): "A\r"; piece 2 (compressed): "B\r".
        let utf16_offset = 0x200usize;
        let compressed_offset = 0x200usize + 4;
        let ccp = 4;
        let pieces = [
            (0, 2, utf16_offset as u32),
            (2, 4, 0x4000_0000u32 | ((compressed_offset * 2) as u32)),
        ];
        let table = make_table_stream(&pieces);
        let mut word = make_word_stream(ccp, 0x0200, 0, table.len() as i32, compressed_offset + 2);
        put_u16(&mut word, utf16_offset, 'A' as u16);
        put_u16(&mut word, utf16_offset + 2, '\r' as u16);
        word[compressed_offset] = b'B';
        word[compressed_offset + 1] = b'\r';
        let bytes = build_cfb(&[("WordDocument", &word), ("1Table", &table)], false);

        assert_eq!(get_text(&bytes).as_deref(), Some("A\rB\r"));
        assert_eq!(to_lines("A\rB\r"), vec!["A".to_string(), "B".to_string()]);
    }

    #[test]
    fn binary_doc_encrypted_or_bad_fib_returns_none() {
        let units: Vec<u16> = "Hi\r".encode_utf16().collect();
        let ccp = units.len() as i32;
        let offset = 0x200usize;
        let table = make_table_stream(&[(0, ccp, offset as u32)]);

        // Encrypted flag 0x0100 (plus 1Table flag 0x0200).
        let mut word =
            make_word_stream(ccp, 0x0300, 0, table.len() as i32, offset + units.len() * 2);
        for (index, unit) in units.iter().enumerate() {
            put_u16(&mut word, offset + index * 2, *unit);
        }
        let bytes = build_cfb(&[("WordDocument", &word), ("1Table", &table)], false);
        assert_eq!(get_text(&bytes), None);
        let (path, name) = write_temp("doc", &bytes);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(lines, None);

        // Bad FIB magic 0xA5EC.
        let mut word =
            make_word_stream(ccp, 0x0200, 0, table.len() as i32, offset + units.len() * 2);
        put_u16(&mut word, 0, 0x1234);
        for (index, unit) in units.iter().enumerate() {
            put_u16(&mut word, offset + index * 2, *unit);
        }
        let bytes = build_cfb(&[("WordDocument", &word), ("1Table", &table)], false);
        assert_eq!(get_text(&bytes), None);
    }

    #[test]
    fn not_word_document() {
        // C# NotWordDocument: plain text in a .doc file.
        let (path, name) = write_temp("doc", b"1\t00:00:01:00\tText\r\n\t00:00:02:00\tmore\r\n");
        let is_word = is_word_document(&name);
        let lines = get_lines(&name);
        remove(&path);
        assert!(!is_word);
        assert_eq!(lines, None);
    }

    #[test]
    fn broken_compound_file_returns_none() {
        // C# BrokenCompoundFileReturnsNull: OLE signature, sector size 9,
        // everything else zero.
        let mut bytes = vec![0u8; 4096];
        bytes[..8].copy_from_slice(&COMPOUND_FILE_SIGNATURE);
        bytes[0x1E] = 9;
        let (path, name) = write_temp("doc", &bytes);
        let is_word = is_word_document(&name);
        let lines = get_lines(&name);
        let text = get_text(&bytes);
        remove(&path);
        assert!(is_word);
        assert_eq!(lines, None);
        assert_eq!(text, None);
    }

    // ----- C# WordDocxReaderTest ports --------------------------------------

    #[test]
    fn docx_paragraphs_tabs_breaks_deletions_and_fields() {
        // Mirrors the C# fixture: tab/break inside the same run as the text.
        let body = format!(
            "{}{}{}{}",
            wp(&wr(&format!("{}<w:tab/>{}", wt("One"), wt("two")))),
            wp(&wr(&format!("{}<w:br/>{}", wt("Line"), wt("break")))),
            wp(&format!(
                "{}<w:del><w:r><w:delText>gone</w:delText></w:r></w:del><w:ins>{}</w:ins>",
                wr(&wt("Kept")),
                wr(&wt(" added"))
            )),
            wp(&format!(
                "{}{}{}{}{}{}",
                wr(&wt("Page ")),
                wr("<w:fldChar w:fldCharType=\"begin\"/>"),
                wr("<w:instrText> PAGE </w:instrText>"),
                wr("<w:fldChar w:fldCharType=\"separate\"/>"),
                wr(&wt("5")),
                wr("<w:fldChar w:fldCharType=\"end\"/>")
            ))
        );
        let xml = docx_xml(&body);
        let (path, name) = write_docx(&xml, 0);
        let lines = get_lines(&name);
        let docx_lines = get_docx_lines(&name);
        let is_word = is_word_document(&name);
        let is_docx_result = is_docx(&name);
        remove(&path);

        let expected = vec![
            "One\ttwo".to_string(),
            "Line".to_string(),
            "break".to_string(),
            "Kept added".to_string(),
            "Page 5".to_string(),
        ];
        assert!(is_word);
        assert!(is_docx_result);
        assert_eq!(lines, Some(expected.clone()));
        assert_eq!(docx_lines, Some(expected));
    }

    #[test]
    fn docx_table_rows_become_tab_lines() {
        let tc = |paragraphs: &[String]| format!("<w:tc><w:tcPr/>{}</w:tc>", paragraphs.concat());
        let row1 = format!(
            "<w:tr>{}{}{}</w:tr>",
            tc(&[wp(&wr(&wt("1")))]),
            tc(&[wp(&wr(&wt("00:00:01:00"))), wp(&wr(&wt("00:00:03:12")))]),
            tc(&[
                wp(&wr(&wt("Hello there\u{2026}"))),
                wp(&wr(&wt("\u{2013} second line")))
            ])
        );
        let row2 = format!(
            "<w:tr>{}{}{}</w:tr>",
            tc(&[wp(&wr(&wt("2")))]),
            tc(&[wp(&wr(&wt("00:00:04:00"))), wp(&wr(&wt("00:00:05:00")))]),
            tc(&[wp(""), wp(&wr(&wt("Only one line (ćčž)")))])
        );
        let body = format!("<w:tbl><w:tblPr/>{row1}{row2}</w:tbl>");
        let xml = docx_xml(&body);
        let (path, name) = write_docx(&xml, 0);
        let is_word = is_word_document(&name);
        let lines = get_lines(&name);
        remove(&path);

        assert!(is_word);
        let lines = lines.expect("readable .docx table");
        // C# Contains assertions (WordDocxReaderTest.cs:66-68).
        assert!(
            lines
                .iter()
                .any(|line| line == "1\t00:00:01:00\tHello there\u{2026}")
        );
        assert!(
            lines
                .iter()
                .any(|line| line == "\t00:00:03:12\t\u{2013} second line")
        );
        assert!(lines.iter().any(|line| line == "2\t00:00:04:00\t"));
        assert_eq!(
            lines,
            vec![
                "1\t00:00:01:00\tHello there\u{2026}".to_string(),
                "\t00:00:03:12\t\u{2013} second line".to_string(),
                String::new(),
                "2\t00:00:04:00\t".to_string(),
                "\t00:00:05:00\tOnly one line (ćčž)".to_string(),
                String::new(),
            ]
        );
    }

    #[test]
    fn docx_deflated_entry_with_case_insensitive_fallback_name() {
        let xml = docx_xml(&wp(&wr(&wt("Deflated paragraph text"))));
        // Entry name only matches the `word/*document.xml` fallback.
        let zip = build_zip(&[("Word/AlternateDocument.XML", 8, xml.as_bytes())]);
        let (path, name) = write_temp("docx", &zip);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(lines, Some(vec!["Deflated paragraph text".to_string()]));
    }

    #[test]
    fn docx_blocks_sdt_customxml_ins_and_entities() {
        let body = format!(
            "<w:sdt><w:sdtContent>{}</w:sdtContent></w:sdt>\
             <w:customXml>{}</w:customXml>\
             <w:ins>{}</w:ins>\
             {}",
            wp(&wr(&wt("Sdt text"))),
            wp(&wr(&wt("Custom text"))),
            wp(&wr(&wt("Inserted text"))),
            wp(&format!(
                "{}<w:noBreakHyphen/>{}",
                wr(&wt("A &amp; B &#8212; &#x2013;")),
                wr(&format!("{}<w:cr/>{}", wt("C"), wt("D")))
            ))
        );
        let xml = docx_xml(&body);
        let (path, name) = write_docx(&xml, 8);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(
            lines,
            Some(vec![
                "Sdt text".to_string(),
                "Custom text".to_string(),
                "Inserted text".to_string(),
                "A & B \u{2014} \u{2013}-C".to_string(),
                "D".to_string(),
            ])
        );
    }

    #[test]
    fn docx_nested_paragraph_text_is_skipped() {
        let body = wp(&format!(
            "{}<w:r><w:txbxContent>{}</w:txbxContent></w:r>",
            wr(&wt("Outer")),
            wp(&wr(&wt("Inner")))
        ));
        let xml = docx_xml(&body);
        let (path, name) = write_docx(&xml, 0);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(lines, Some(vec!["Outer".to_string()]));
    }

    #[test]
    fn not_a_zip_returns_none() {
        // C# NotAZipReturnsNull.
        let (path, name) = write_temp("docx", &vec![b'x'; 500]);
        let is_word = is_word_document(&name);
        let lines = get_lines(&name);
        remove(&path);
        assert!(!is_word);
        assert_eq!(lines, None);

        let mut pk_payload = b"PK".to_vec();
        pk_payload.extend_from_slice(&vec![b'x'; 500]);
        let (path, name) = write_temp("docx", &pk_payload);
        let is_docx_result = is_docx(&name);
        let lines = get_lines(&name);
        remove(&path);
        assert!(is_docx_result);
        assert_eq!(lines, None);
    }

    // ----- malformed-input and edge-case coverage ---------------------------

    #[test]
    fn malformed_inputs_never_panic() {
        assert_eq!(get_text(&[]), None);
        assert_eq!(get_text(&[0xD0, 0xCF]), None);
        assert_eq!(get_text(&vec![0u8; 600]), None);

        let valid = build_utf16_doc(&fixture_raw_text(), true, false);
        for length in [0usize, 10, 100, 511, 512, 1000, 2048, 4096] {
            let truncated = &valid[..length.min(valid.len())];
            // Any result is acceptable; a panic is not.
            if let Some(text) = get_text(truncated) {
                let _ = to_lines(&text);
            }
        }
        // Random-ish garbage with a valid signature and sector size.
        let mut garbage = vec![0xA5u8; 8192];
        garbage[..8].copy_from_slice(&COMPOUND_FILE_SIGNATURE);
        garbage[0x1E] = 9;
        garbage[0x20] = 6;
        let _ = get_text(&garbage);

        // Control-character soup through to_lines.
        let _ = to_lines(
            "\u{0}\u{7}\u{1F}\u{13}code\u{14}res\u{15}\u{B}\u{C}\u{1E}\u{A0}\u{85}\r\u{0007}",
        );
    }

    #[test]
    fn truncated_and_malformed_docx_returns_none() {
        let xml = docx_xml(&wp(&wr(&wt("Truncated zip test paragraph"))));
        let zip = build_zip(&[("word/document.xml", 0, xml.as_bytes())]);
        let truncated = &zip[..zip.len() / 2];
        let (path, name) = write_temp("docx", truncated);
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(lines, None);

        // Malformed XML (unclosed elements) inside a well-formed ZIP.
        let (path, name) = write_docx(
            "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
             <w:body><w:p><w:r><w:t>never closed",
            0,
        );
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(lines, None);

        // No w:body.
        let (path, name) = write_docx(
            "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"/>",
            0,
        );
        let lines = get_lines(&name);
        remove(&path);
        assert_eq!(lines, None);
    }

    #[test]
    fn extension_and_size_edges() {
        assert!(!is_word_document(""));
        assert!(!is_docx(""));
        assert!(!is_word_document("/nonexistent/missing.docx"));
        assert_eq!(get_lines("/nonexistent/missing.docx"), None);
        assert_eq!(get_docx_lines("/nonexistent/missing.doc"), None);

        // Uppercase extensions are accepted.
        let bytes = build_utf16_doc("Hi\r", true, false);
        let (path, name) = write_temp("DOC", &bytes);
        let detected = is_word_document(&name);
        remove(&path);
        assert!(detected);

        let xml = docx_xml(&wp(&wr(&wt("Uppercase extension paragraph"))));
        let zip = build_zip(&[("word/document.xml", 0, xml.as_bytes())]);
        let (path, name) = write_temp("DOCX", &zip);
        let detected = is_docx(&name) && is_word_document(&name);
        remove(&path);
        assert!(detected);

        // A .docx at or under 100 bytes is refused even with a PK prefix.
        let (path, name) = write_temp("docx", b"PKshort");
        let detected = is_docx(&name);
        remove(&path);
        assert!(!detected);
    }
}
