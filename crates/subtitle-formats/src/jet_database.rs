//! Minimal read-only Jet 4 database reader.
//!
//! Port of C# `src/libse/Common/JetDatabaseReader.cs`: catalog (user tables),
//! table definitions, data pages, and the column types long/int/byte/
//! double/float/bool/text/memo. Jet 3 (2 KB pages) and password-encrypted
//! pages are not supported (encrypted databases report [`JetDatabase::is_encrypted`]).
//!
//! C# references: `JetDatabaseReader.cs` (header check, RC4, table definition,
//! usage maps, row cracking, memo chains, compressed-Unicode text).
//!
//! Documented divergences from the C# original:
//! - C# throws `InvalidOperationException` for a non-Jet buffer; here
//!   [`JetDatabase::new`] returns `None`.
//! - C# `ReadUInt16`/`ReadUInt32` index the buffer directly and would throw
//!   on a truncated page; every read here is bounds-checked and yields
//!   `None`/empty instead of panicking.
//! - Table/column lookup is ASCII case-insensitive (C#: `OrdinalIgnoreCase`
//!   dictionaries); keys are stored in their original case and compared
//!   case-insensitively by callers.

use std::collections::{HashMap, HashSet};

/// Page size of a Jet 4 database.
pub const PAGE_SIZE: usize = 4096;
/// Mask for the row-start offset inside a page slot.
pub const OFFSET_MASK: u32 = 0x1FFF;
/// Offset of the row-count word on a data page.
pub const ROW_COUNT_OFFSET: usize = 0x0C;
/// Upper bound on pages followed through any linked list.
pub const MAX_PAGES_TO_FOLLOW: usize = 4096;

/// Data page type byte.
pub const PAGE_TYPE_DATA: u8 = 0x01;
/// Table-definition page type byte.
pub const PAGE_TYPE_TABLE_DEFINITION: u8 = 0x02;
/// Page holding the `MSysObjects` catalog definition.
pub const SYSTEM_OBJECTS_PAGE: i32 = 2;

/// Jet column type: Boolean (stored in the null mask).
pub const COLUMN_TYPE_BOOL: i32 = 1;
/// Jet column type: Byte.
pub const COLUMN_TYPE_BYTE: i32 = 2;
/// Jet column type: 16-bit integer.
pub const COLUMN_TYPE_INT: i32 = 3;
/// Jet column type: 32-bit integer ("long").
pub const COLUMN_TYPE_LONG: i32 = 4;
/// Jet column type: 32-bit float.
pub const COLUMN_TYPE_FLOAT: i32 = 6;
/// Jet column type: 64-bit float.
pub const COLUMN_TYPE_DOUBLE: i32 = 7;
/// Jet column type: short text.
pub const COLUMN_TYPE_TEXT: i32 = 10;
/// Jet column type: memo (long text).
pub const COLUMN_TYPE_MEMO: i32 = 12;

/// Fixed RC4 key protecting page 0 bytes `0x18..0x98`.
const HEADER_KEY: [u8; 4] = [0xC7, 0xDA, 0x39, 0x6B];

/// A value read from a Jet column.
#[derive(Clone, Debug, PartialEq)]
pub enum JetValue {
    /// SQL NULL (or a value too short for its declared type).
    Null,
    /// Boolean (column type [`COLUMN_TYPE_BOOL`]).
    Bool(bool),
    /// Byte / 16-bit / 32-bit integer, widened to `i32`.
    Int(i32),
    /// Float / double, widened to `f64`.
    Real(f64),
    /// Text or memo string.
    Text(String),
    /// Raw bytes for an unrecognised column type.
    Bytes(Vec<u8>),
}

/// One column of a Jet table definition.
#[derive(Clone, Debug)]
pub struct Column {
    /// Column name as stored in the definition.
    pub name: String,
    /// Jet column type code (see the `COLUMN_TYPE_*` constants).
    pub col_type: i32,
    /// Column number (position in the null mask / fixed section order).
    pub column_number: i32,
    /// Index among the variable-length columns.
    pub variable_column_number: i32,
    /// Whether the column lives in the fixed-length section of a row.
    pub is_fixed: bool,
    /// Byte offset inside the fixed section.
    pub fixed_offset: i32,
    /// Declared size in bytes (0 for booleans).
    pub size: i32,
}

/// A Jet table definition parsed from its definition pages.
#[derive(Clone, Debug)]
pub struct Table {
    /// Table name (as requested by the caller).
    pub name: String,
    /// Page holding the table definition.
    pub definition_page: i32,
    /// Number of variable-length columns declared by the table.
    pub variable_column_count: i32,
    /// "Page/row" pointer to the usage map.
    pub usage_map_pointer: u32,
    /// Columns, sorted by column number.
    pub columns: Vec<Column>,
}

/// One row: column name → value.
pub type Row = HashMap<String, JetValue>;

/// Read-only view over a Jet 4 database held in memory.
pub struct JetDatabase<'a> {
    data: &'a [u8],
    page_count: usize,
    db_key: u32,
    /// Lower-cased table name → definition page.
    tables: HashMap<String, i32>,
}

/// True when the buffer starts like a Jet 4 file: page type 0 and Jet
/// version 1 at `0x14`. The 16-byte signature at offset 4 ("Standard Jet DB")
/// is deliberately not checked, as applications overwrite it with their own
/// text (CANVASs writes "CANVASs SST FMT").
pub fn is_jet4(bytes: &[u8]) -> bool {
    bytes.len() >= PAGE_SIZE * 3
        && bytes.first() == Some(&0)
        && bytes.get(1) == Some(&1)
        && bytes.get(0x14) == Some(&1)
}

fn read_u16(buffer: &[u8], offset: usize) -> Option<u16> {
    let bytes = buffer.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([
        bytes.first().copied()?,
        bytes.get(1).copied()?,
    ]))
}

fn read_u32(buffer: &[u8], offset: usize) -> Option<u32> {
    let bytes = buffer.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([
        bytes.first().copied()?,
        bytes.get(1).copied()?,
        bytes.get(2).copied()?,
        bytes.get(3).copied()?,
    ]))
}

fn read_i16(buffer: &[u8], offset: usize) -> Option<i16> {
    read_u16(buffer, offset).map(|value| value as i16)
}

fn read_i32(buffer: &[u8], offset: usize) -> Option<i32> {
    read_u32(buffer, offset).map(|value| value as i32)
}

fn read_f32(buffer: &[u8], offset: usize) -> Option<f32> {
    read_u32(buffer, offset).map(f32::from_bits)
}

fn read_f64(buffer: &[u8], offset: usize) -> Option<f64> {
    let bytes = buffer.get(offset..offset.checked_add(8)?)?;
    let mut raw = [0u8; 8];
    raw.copy_from_slice(bytes);
    Some(f64::from_le_bytes(raw))
}

/// RC4 stream cipher applied in place (standard KSA/PRGA).
fn rc4(key: &[u8], data: &mut [u8]) {
    if key.is_empty() {
        return;
    }
    let mut state = [0u8; 256];
    for (index, slot) in state.iter_mut().enumerate() {
        *slot = index as u8;
    }
    let mut j = 0usize;
    for i in 0..256 {
        let key_byte = key.get(i % key.len()).copied().unwrap_or(0) as usize;
        j = (j + state.get(i).copied().unwrap_or(0) as usize + key_byte) & 0xFF;
        let a = state.get(i).copied().unwrap_or(0);
        let b = state.get(j).copied().unwrap_or(0);
        if let Some(slot) = state.get_mut(i) {
            *slot = b;
        }
        if let Some(slot) = state.get_mut(j) {
            *slot = a;
        }
    }
    let (mut x, mut y) = (0usize, 0usize);
    for byte in data.iter_mut() {
        x = (x + 1) & 0xFF;
        let sx = state.get(x).copied().unwrap_or(0) as usize;
        y = (y + sx) & 0xFF;
        let a = state.get(x).copied().unwrap_or(0);
        let b = state.get(y).copied().unwrap_or(0);
        if let Some(slot) = state.get_mut(x) {
            *slot = b;
        }
        if let Some(slot) = state.get_mut(y) {
            *slot = a;
        }
        let index = (a as usize + b as usize) & 0xFF;
        *byte ^= state.get(index).copied().unwrap_or(0);
    }
}

/// Decode Jet 4 text: UTF-16LE, optionally "Unicode compressed" — an
/// `FF FE` prefix, then one byte per character while in compressed mode;
/// a `0x00` byte toggles between one- and two-byte mode. Invalid input
/// (out of bounds, odd trailing byte) yields the portion that decodes.
pub fn decode_text(buffer: &[u8], start: usize, length: usize) -> String {
    if length == 0 {
        return String::new();
    }
    let Some(end) = start.checked_add(length) else {
        return String::new();
    };
    let Some(slice) = buffer.get(start..end) else {
        return String::new();
    };

    if length >= 2 && slice.first() == Some(&0xFF) && slice.get(1) == Some(&0xFE) {
        let mut expanded: Vec<u8> = Vec::with_capacity(length.saturating_mul(2));
        let mut compressed = true;
        let mut i = 2usize;
        while i < slice.len() {
            let Some(&b) = slice.get(i) else { break };
            if b == 0 {
                compressed = !compressed;
                i += 1;
            } else if compressed {
                expanded.push(b);
                expanded.push(0);
                i += 1;
            } else if i + 1 < slice.len() {
                expanded.push(b);
                if let Some(&next) = slice.get(i + 1) {
                    expanded.push(next);
                }
                i += 2;
            } else {
                break;
            }
        }
        return decode_utf16le(&expanded);
    }

    let even_length = length - (length % 2);
    match slice.get(..even_length) {
        Some(bytes) => decode_utf16le(bytes),
        None => String::new(),
    }
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        units.push(u16::from_le_bytes(*pair));
    }
    String::from_utf16_lossy(&units)
}

/// Case-insensitive row lookup by column name.
pub fn row_value<'a>(row: &'a Row, column: &str) -> Option<&'a JetValue> {
    row.iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(column))
        .map(|(_, value)| value)
}

impl<'a> JetDatabase<'a> {
    /// Open a Jet 4 database. Returns `None` when [`is_jet4`] fails.
    pub fn new(data: &'a [u8]) -> Option<Self> {
        if !is_jet4(data) {
            return None;
        }
        // Page 0 bytes 0x18..0x98 are RC4 encrypted with a fixed key; the
        // per-page encryption key (non-zero only for "encrypted" databases)
        // lives in the decrypted area at 0x3E.
        let mut header = [0u8; 128];
        {
            let bytes = data.get(0x18..0x98)?;
            header.copy_from_slice(bytes);
        }
        rc4(&HEADER_KEY, &mut header);
        let db_key = read_u32(&header, 0x3E - 0x18).unwrap_or(0);

        let db = Self {
            data,
            page_count: data.len() / PAGE_SIZE,
            db_key,
            tables: HashMap::new(),
        };
        let tables = db.read_catalog();
        Some(Self { tables, ..db })
    }

    /// Whether every page (except the header) is RC4 encrypted - not
    /// supported by this reader.
    pub fn is_encrypted(&self) -> bool {
        self.db_key != 0
    }

    /// User table names (lower-cased) mapped to their definition page.
    pub fn tables(&self) -> &HashMap<String, i32> {
        &self.tables
    }

    /// Whether a user table with this name exists (case-insensitive).
    pub fn has_table(&self, name: &str) -> bool {
        self.tables.contains_key(&name.to_lowercase())
    }

    /// The definition of the named table (case-insensitive), if it parses.
    pub fn get_table(&self, name: &str) -> Option<Table> {
        let page = self.tables.get(&name.to_lowercase()).copied()?;
        self.read_table_definition(page, name)
    }

    /// All rows of a table, each a column name → value map. Returns an empty
    /// list for unknown tables.
    pub fn read_table(&self, name: &str) -> Vec<Row> {
        match self.get_table(name) {
            Some(table) => self.read_rows(&table),
            None => Vec::new(),
        }
    }

    fn read_catalog(&self) -> HashMap<String, i32> {
        let mut tables = HashMap::new();
        let Some(system_objects) = self.read_table_definition(SYSTEM_OBJECTS_PAGE, "MSysObjects")
        else {
            return tables;
        };
        for row in self.read_rows(&system_objects) {
            let (
                Some(&JetValue::Int(table_type)),
                Some(&JetValue::Int(id)),
                Some(JetValue::Text(name)),
            ) = (
                row_value(&row, "Type"),
                row_value(&row, "Id"),
                row_value(&row, "Name"),
            )
            else {
                continue;
            };
            let flags = match row_value(&row, "Flags") {
                Some(JetValue::Int(f)) => *f,
                _ => 0,
            };
            if (table_type & 0x7F) == 1 && (flags & 0x8000_0002u32 as i32) == 0 && !name.is_empty()
            {
                tables.insert(name.to_lowercase(), id & 0x00FF_FFFF);
            }
        }
        tables
    }

    fn get_page(&self, page_number: i32) -> Option<Vec<u8>> {
        if page_number < 0 {
            return None;
        }
        let page_number = page_number as usize;
        if page_number >= self.page_count {
            return None;
        }
        let start = page_number.checked_mul(PAGE_SIZE)?;
        let mut page = self
            .data
            .get(start..start.checked_add(PAGE_SIZE)?)?
            .to_vec();
        if page_number != 0 && self.db_key != 0 {
            let key = (self.db_key ^ page_number as u32).to_le_bytes();
            rc4(&key, &mut page);
        }
        Some(page)
    }

    fn read_table_definition(&self, page_number: i32, name: &str) -> Option<Table> {
        let first = self.get_page(page_number)?;
        if first.first() != Some(&PAGE_TYPE_TABLE_DEFINITION) {
            return None;
        }

        // A long definition continues on further pages, linked via the
        // pointer at offset 4; continuation pages contribute bytes from 8.
        let mut stream: Vec<u8> = first.clone();
        let mut visited: HashSet<i32> = HashSet::new();
        visited.insert(page_number);
        let mut next = read_u32(&first, 4).map(|value| value as i32).unwrap_or(0);
        while next != 0 && visited.insert(next) && visited.len() < MAX_PAGES_TO_FOLLOW {
            let page = match self.get_page(next) {
                Some(page) => page,
                None => break,
            };
            stream.extend_from_slice(page.get(8..)?);
            next = read_u32(&page, 4).map(|value| value as i32).unwrap_or(0);
        }

        let buffer = stream.as_slice();
        let variable_column_count = read_u16(buffer, 43)? as i32;
        let usage_map_pointer = read_u32(buffer, 55)?;
        let column_count = read_u16(buffer, 45)? as usize;
        let real_index_count = read_i32(buffer, 51)? as i64;
        let mut pos_i64 = 63i64.checked_add(real_index_count.checked_mul(12)?)?;
        if pos_i64 < 0 {
            return None;
        }
        let mut pos = pos_i64 as usize;

        let mut columns: Vec<Column> = Vec::new();
        for _ in 0..column_count {
            if pos.checked_add(25)? > buffer.len() {
                return None;
            }
            let col_type = buffer.get(pos).copied()? as i32;
            columns.push(Column {
                name: String::new(),
                col_type,
                column_number: buffer.get(pos.checked_add(5)?).copied()? as i32,
                variable_column_number: read_u16(buffer, pos.checked_add(7)?)? as i32,
                is_fixed: (buffer.get(pos.checked_add(15)?).copied()? & 0x01) != 0,
                fixed_offset: read_u16(buffer, pos.checked_add(21)?)? as i32,
                size: if col_type == COLUMN_TYPE_BOOL {
                    0
                } else {
                    read_u16(buffer, pos.checked_add(23)?)? as i32
                },
            });
            pos = pos.checked_add(25)?;
        }

        for column in &mut columns {
            if pos.checked_add(2)? > buffer.len() {
                return None;
            }
            let name_length = read_u16(buffer, pos)? as usize;
            pos = pos.checked_add(2)?;
            if pos.checked_add(name_length)? > buffer.len() {
                return None;
            }
            column.name = decode_text(buffer, pos, name_length);
            pos = pos.checked_add(name_length)?;
        }
        let _ = &mut pos_i64;

        columns.sort_by_key(|column| column.column_number);
        Some(Table {
            name: name.to_string(),
            definition_page: page_number,
            variable_column_count,
            usage_map_pointer,
            columns,
        })
    }

    /// Page numbers owned by a table, from its usage map (type 0: inline
    /// bitmap, type 1: bitmap pages).
    fn get_usage_pages(&self, usage_map_pointer: u32) -> Vec<i32> {
        let mut pages = Vec::new();
        let Some((buffer, start, length)) = self.try_find_row(usage_map_pointer) else {
            return pages;
        };
        if length < 1 {
            return pages;
        }
        let Some(&map_type) = buffer.get(start) else {
            return pages;
        };

        if map_type == 0 {
            if length < 5 {
                return pages;
            }
            let Some(base_page) = read_u32(&buffer, start.saturating_add(1)).map(|v| v as i32)
            else {
                return pages;
            };
            let bit_count = (length - 5).saturating_mul(8);
            for i in 0..bit_count {
                let byte_index = start.saturating_add(5).saturating_add(i / 8);
                let Some(&byte) = buffer.get(byte_index) else {
                    continue;
                };
                if byte & (1u8 << (i % 8)) != 0
                    && let Some(page) = base_page.checked_add(i as i32)
                {
                    pages.push(page);
                }
            }
        } else if map_type == 1 {
            let bits_per_map_page = (PAGE_SIZE - 4) * 8;
            let map_page_count = (length - 1) / 4;
            for map_index in 0..map_page_count {
                let offset = start
                    .saturating_add(1)
                    .saturating_add(map_index.saturating_mul(4));
                let Some(map_page_number) = read_u32(&buffer, offset).map(|value| value as i32)
                else {
                    continue;
                };
                if map_page_number == 0 {
                    continue;
                }
                let Some(map_page) = self.get_page(map_page_number) else {
                    continue;
                };
                for i in 0..bits_per_map_page {
                    let byte_index = 4 + i / 8;
                    let Some(&byte) = map_page.get(byte_index) else {
                        continue;
                    };
                    if byte & (1u8 << (i % 8)) != 0 {
                        pages.push((map_index * bits_per_map_page + i) as i32);
                    }
                }
            }
        }

        pages
    }

    fn read_rows(&self, table: &Table) -> Vec<Row> {
        let mut rows = Vec::new();
        for page_number in self.get_usage_pages(table.usage_map_pointer) {
            let Some(page) = self.get_page(page_number) else {
                continue;
            };
            if page.first() != Some(&PAGE_TYPE_DATA) {
                continue;
            }
            if read_u32(&page, 4) != Some(table.definition_page as u32) {
                continue;
            }
            let Some(row_count) = read_u16(&page, ROW_COUNT_OFFSET) else {
                continue;
            };
            for row_index in 0..row_count as usize {
                let Some((flags, start, length)) = try_find_row_on_page(&page, row_index) else {
                    continue;
                };
                if length == 0 {
                    continue;
                }
                // 0x8000: deleted row, 0x4000: moved to an overflow page.
                if flags & 0xC000 != 0 {
                    continue;
                }
                if let Some(row) = self.crack_row(table, &page, start, length) {
                    rows.push(row);
                }
            }
        }
        rows
    }

    /// Resolves a "page/row" pointer (row number in the low byte, page
    /// number above it) to a copied page plus the row's start and length.
    fn try_find_row(&self, page_row: u32) -> Option<(Vec<u8>, usize, usize)> {
        let page_number = (page_row >> 8) as i32;
        let page = self.get_page(page_number)?;
        let row_index = (page_row & 0xFF) as usize;
        let (_, start, length) = try_find_row_on_page(&page, row_index)?;
        Some((page, start, length))
    }

    fn crack_row(
        &self,
        table: &Table,
        page: &[u8],
        row_start: usize,
        row_length: usize,
    ) -> Option<Row> {
        let row_end = row_start.checked_add(row_length)?.checked_sub(1)?;
        if row_start.checked_add(row_length)? > page.len() {
            return None;
        }
        let row_column_count = read_u16(page, row_start)? as usize;
        let null_mask_size = row_column_count.checked_add(7)? / 8;
        if null_mask_size.checked_add(1)? >= row_length {
            return None;
        }
        let null_mask_start = row_end.checked_sub(null_mask_size)?.checked_add(1)?;

        let mut row_variable_column_count: i64 = 0;
        let mut variable_offsets: Option<Vec<i64>> = None;
        if table.variable_column_count > 0 {
            if null_mask_size.checked_add(3)? > row_length {
                return None;
            }
            let var_offset_pos = row_end.checked_sub(null_mask_size)?.checked_sub(1)?;
            row_variable_column_count = read_u16(page, var_offset_pos)? as i64;
            let needed = null_mask_size
                .checked_add(3)?
                .checked_add((row_variable_column_count as usize).checked_mul(2)?)?
                .checked_add(2)?;
            if needed > row_length {
                return None;
            }
            let mut offsets = Vec::with_capacity((row_variable_column_count + 1) as usize);
            for i in 0..=(row_variable_column_count as usize) {
                let offset_pos = row_end
                    .checked_sub(null_mask_size)?
                    .checked_sub(3)?
                    .checked_sub(i.checked_mul(2)?)?;
                offsets.push(read_u16(page, offset_pos)? as i64);
            }
            variable_offsets = Some(offsets);
        }

        let row_fixed_column_count = row_column_count as i64 - row_variable_column_count;
        let mut fixed_columns_found: i64 = 0;
        let mut row: Row = HashMap::new();

        for column in &table.columns {
            let mask_byte = (column.column_number.max(0) / 8) as usize;
            let mut not_null = false;
            if mask_byte < null_mask_size
                && let Some(&mask) = page.get(null_mask_start.checked_add(mask_byte)?)
            {
                not_null = mask & (1u8 << (column.column_number.max(0) % 8)) != 0;
            }

            if column.col_type == COLUMN_TYPE_BOOL {
                // Booleans live in the null mask.
                row.insert(column.name.clone(), JetValue::Bool(not_null));
                continue;
            }

            let (mut start, size);
            if column.is_fixed && fixed_columns_found < row_fixed_column_count {
                start = i64::try_from(row_start).ok()?.checked_add(2)?;
                start = start.checked_add(i64::from(column.fixed_offset))?;
                size = i64::from(column.size);
                fixed_columns_found += 1;
            } else if !column.is_fixed
                && variable_offsets.is_some()
                && i64::from(column.variable_column_number) < row_variable_column_count
            {
                let offsets = variable_offsets.as_ref()?;
                let var_index = column.variable_column_number.max(0) as usize;
                let base = *offsets.get(var_index)?;
                let next = *offsets.get(var_index.checked_add(1)?)?;
                start = i64::try_from(row_start).ok()?.checked_add(base)?;
                size = next.checked_sub(base)?;
            } else {
                not_null = false;
                start = 0;
                size = 0;
            }

            let row_limit = (row_start.checked_add(row_length)?) as i64;
            if !not_null || size < 0 || start < 0 || start.checked_add(size)? > row_limit {
                row.insert(column.name.clone(), JetValue::Null);
                continue;
            }

            let value = self.read_value(
                column.col_type,
                page,
                usize::try_from(start).ok()?,
                usize::try_from(size).ok()?,
            );
            row.insert(column.name.clone(), value);
        }

        Some(row)
    }

    fn read_value(&self, col_type: i32, page: &[u8], start: usize, size: usize) -> JetValue {
        match col_type {
            COLUMN_TYPE_BYTE => {
                if size >= 1 {
                    match page.get(start) {
                        Some(&byte) => JetValue::Int(i32::from(byte)),
                        None => JetValue::Null,
                    }
                } else {
                    JetValue::Null
                }
            }
            COLUMN_TYPE_INT => {
                if size >= 2 {
                    read_i16(page, start).map_or(JetValue::Null, |v| JetValue::Int(i32::from(v)))
                } else {
                    JetValue::Null
                }
            }
            COLUMN_TYPE_LONG => {
                if size >= 4 {
                    read_i32(page, start).map_or(JetValue::Null, JetValue::Int)
                } else {
                    JetValue::Null
                }
            }
            COLUMN_TYPE_FLOAT => {
                if size >= 4 {
                    read_f32(page, start).map_or(JetValue::Null, |v| JetValue::Real(f64::from(v)))
                } else {
                    JetValue::Null
                }
            }
            COLUMN_TYPE_DOUBLE => {
                if size >= 8 {
                    read_f64(page, start).map_or(JetValue::Null, JetValue::Real)
                } else {
                    JetValue::Null
                }
            }
            COLUMN_TYPE_TEXT => JetValue::Text(decode_text(page, start, size)),
            COLUMN_TYPE_MEMO => JetValue::Text(self.read_memo(page, start, size)),
            _ => match start.checked_add(size).and_then(|end| page.get(start..end)) {
                Some(bytes) => JetValue::Bytes(bytes.to_vec()),
                None => JetValue::Null,
            },
        }
    }

    /// A memo value is a 12-byte header (length + flags, page/row pointer,
    /// unused) followed by inline text (flag `0x80`), or a pointer to one
    /// LVAL page row (flag `0x40`), or to a chain of LVAL rows that each
    /// start with the pointer to the next one (no flag).
    fn read_memo(&self, page: &[u8], start: usize, size: usize) -> String {
        if size < 12 {
            return String::new();
        }
        let Some(length_and_flags) = read_u32(page, start) else {
            return String::new();
        };
        let Some(pointer) = read_u32(page, start.saturating_add(4)) else {
            return String::new();
        };

        if length_and_flags & 0x8000_0000 != 0 {
            return decode_text(page, start.saturating_add(12), size.saturating_sub(12));
        }
        if length_and_flags & 0x4000_0000 != 0 {
            return match self.try_find_row(pointer) {
                Some((lval_page, lval_start, lval_length)) => {
                    decode_text(&lval_page, lval_start, lval_length)
                }
                None => String::new(),
            };
        }
        if length_and_flags & 0xFF00_0000 != 0 {
            return String::new();
        }

        let total = (length_and_flags & 0x00FF_FFFF) as usize;
        let mut chunks: Vec<u8> = Vec::new();
        let mut visited: HashSet<u32> = HashSet::new();
        let mut pointer = pointer;
        while pointer != 0 && visited.insert(pointer) && visited.len() < MAX_PAGES_TO_FOLLOW {
            let Some((lval_page, lval_start, lval_length)) = self.try_find_row(pointer) else {
                break;
            };
            if lval_length < 4 {
                break;
            }
            if chunks.len().saturating_add(lval_length.saturating_sub(4)) > total {
                break;
            }
            let chunk_start = lval_start.saturating_add(4);
            let chunk_end = lval_start.saturating_add(lval_length);
            match lval_page.get(chunk_start..chunk_end) {
                Some(bytes) => chunks.extend_from_slice(bytes),
                None => break,
            }
            pointer = read_u32(&lval_page, lval_start).unwrap_or(0);
        }

        decode_text(&chunks, 0, chunks.len())
    }
}

/// Locate a row on a data page. Returns (slot flags, row start, row length).
fn try_find_row_on_page(page: &[u8], row_index: usize) -> Option<(u32, usize, usize)> {
    let slot = ROW_COUNT_OFFSET
        .checked_add(2)?
        .checked_add(row_index.checked_mul(2)?)?;
    if slot.checked_add(2)? > PAGE_SIZE {
        return None;
    }
    let raw = read_u16(page, slot)? as u32;
    let flags = raw & !OFFSET_MASK;
    let start = (raw & OFFSET_MASK) as usize;
    let end = if row_index == 0 {
        PAGE_SIZE
    } else {
        (read_u16(page, slot.checked_sub(2)?)? as u32 & OFFSET_MASK) as usize
    };
    if start >= PAGE_SIZE || start > end || end > PAGE_SIZE {
        return None;
    }
    Some((flags, start, end.checked_sub(start)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    static FIXTURE: &[u8] = include_bytes!("../tests/fixtures/sample_SSTG1.sdb");

    fn value<'a>(row: &'a Row, column: &str) -> Option<&'a JetValue> {
        row_value(row, column)
    }

    #[test]
    fn is_jet4_header_check() {
        assert!(is_jet4(FIXTURE));
        assert!(!is_jet4(&[]));
        assert!(!is_jet4(&[0u8; 12287]));
        let mut mutated = FIXTURE.to_vec();
        // Signature at offset 4 is deliberately not checked.
        if let Some(bytes) = mutated.get_mut(4..20) {
            bytes.fill(b'X');
        }
        assert!(is_jet4(&mutated));
        let mut bad = FIXTURE.to_vec();
        if let Some(byte) = bad.get_mut(0x14) {
            *byte = 9;
        }
        assert!(!is_jet4(&bad));
    }

    #[test]
    fn catalog_lists_user_tables_only() {
        let Some(db) = JetDatabase::new(FIXTURE) else {
            panic!("fixture must open");
        };
        assert!(!db.is_encrypted());
        assert!(db.has_table("Track"));
        assert!(db.has_table("format"));
        assert!(db.has_table("GLOBALS"));
        assert!(db.has_table("Timecodes"));
        assert!(!db.has_table("MSysObjects"));
        assert!(db.tables().contains_key("track"));
        assert!(!db.tables().contains_key("msysobjects"));
    }

    #[test]
    fn globals_row_typed_columns() {
        let Some(db) = JetDatabase::new(FIXTURE) else {
            panic!("fixture must open");
        };
        let rows = db.read_table("Globals");
        assert_eq!(rows.len(), 1);
        let Some(row) = rows.first() else {
            panic!("one globals row");
        };
        assert_eq!(
            value(row, "strGlobFontName"),
            Some(&JetValue::Text("ＭＳ ゴシック".to_string()))
        );
        assert_eq!(value(row, "bDropFrame"), Some(&JetValue::Bool(true)));
        assert_eq!(value(row, "iFrameType"), Some(&JetValue::Int(0)));
        assert_eq!(value(row, "iSourceWidth"), Some(&JetValue::Real(1920.0)));
        assert_eq!(
            value(row, "strGlobPresetName"),
            Some(&JetValue::Text(String::new()))
        );
    }

    #[test]
    fn version_and_timecode_rows() {
        let Some(db) = JetDatabase::new(FIXTURE) else {
            panic!("fixture must open");
        };
        let version = db.read_table("Version");
        assert_eq!(version.len(), 1);
        if let Some(row) = version.first() {
            assert_eq!(value(row, "Version"), Some(&JetValue::Int(3003)));
            assert_eq!(value(row, "Revision"), Some(&JetValue::Int(7)));
        }

        let timecodes = db.read_table("Timecodes");
        assert_eq!(timecodes.len(), 2);
        if let (Some(first), Some(second)) = (timecodes.first(), timecodes.get(1)) {
            assert_eq!(value(first, "iStartFrame"), Some(&JetValue::Int(1)));
            assert_eq!(value(first, "iBaseFrames"), Some(&JetValue::Int(106848)));
            assert_eq!(value(second, "iStartFrame"), Some(&JetValue::Int(16186)));
            assert_eq!(value(second, "iBaseFrames"), Some(&JetValue::Int(123034)));
        }
    }

    #[test]
    fn unknown_table_is_empty() {
        let Some(db) = JetDatabase::new(FIXTURE) else {
            panic!("fixture must open");
        };
        assert!(db.read_table("NoSuchTable").is_empty());
        assert!(db.get_table("NoSuchTable").is_none());
    }

    #[test]
    fn compressed_and_plain_unicode() {
        let compressed = [0xFFu8, 0xFE, 0x41, 0x42, 0x00, 0x42, 0x30];
        assert_eq!(decode_text(&compressed, 0, compressed.len()), "ABあ");

        let mut plain: Vec<u8> = Vec::new();
        for unit in "テスト".encode_utf16() {
            plain.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_text(&plain, 0, plain.len()), "テスト");
    }

    #[test]
    fn malformed_inputs_do_not_panic() {
        assert!(JetDatabase::new(&[0u8; 64]).is_none());
        let mut tiny_jet = vec![0u8; PAGE_SIZE * 3];
        if let Some(b) = tiny_jet.get_mut(1) {
            *b = 1;
        }
        if let Some(b) = tiny_jet.get_mut(0x14) {
            *b = 1;
        }
        // Opens (header check passes) but has no catalog pages to read.
        if let Some(db) = JetDatabase::new(&tiny_jet) {
            assert!(db.read_table("Track").is_empty());
        }
        assert_eq!(decode_text(&[0xFF], 0, 1), "");
        assert_eq!(decode_text(&[0x41, 0x00], 5, 2), "");
        assert_eq!(decode_text(&[], 0, 0), "");
        let page = vec![0u8; PAGE_SIZE];
        assert!(try_find_row_on_page(&page, 99999).is_none());
    }
}
