//! Manzanita `private_stream_1` preamble parser (port of
//! `ManzanitaTransportStreamParser`).
//!
//! The preamble is a small XML document followed by one `\n` and the binary PES
//! payloads the `<data_index>` entries point into. This reader scans the XML by
//! element name; it does not need a general XML parser because only a handful
//! of attributes and elements are read.

use super::teletext::bcd_to_dec;

/// Byte prefix every Manzanita file starts with (`FileUtil.IsManzanita`).
const STREAM_HEADER: &[u8] = b"<private_stream_1";
const END_TAG: &[u8] = b"</private_stream_1>";
/// The stream type of the files this format handles.
pub(crate) const TELETEXT_STREAM_TYPE: &str = "dvb_teletext";
/// The stream type of DVB bitmap subtitles, which DVB Teletext refuses.
pub(crate) const DVB_SUBTITLE_STREAM_TYPE: &str = "dvb_subtitle";

/// A `<dvb_teletext_content />` descriptor entry.
#[derive(Debug, Clone)]
pub(crate) struct TeletextDescriptor {
    pub page_number: i32,
    pub language_code: String,
    pub is_hearing_impaired: bool,
}

/// A `<packet />` entry of the data index.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DataIndex {
    pub pts: u64,
    pub offset: usize,
    pub length: usize,
}

/// Everything read from the XML preamble.
#[derive(Debug, Default)]
pub(crate) struct Preamble {
    pub stream_type: String,
    pub descriptors: Vec<TeletextDescriptor>,
    pub indices: Vec<DataIndex>,
    /// Absolute byte offset of the first PES payload, or `0` when unusable.
    pub binary_start: usize,
    /// True when the end tag was found.
    pub valid: bool,
}

/// True when `bytes` starts like a Manzanita file.
pub(crate) fn has_manzanita_header(bytes: &[u8]) -> bool {
    bytes.starts_with(STREAM_HEADER)
}

/// Look up an attribute in the text of an opening tag.
pub(crate) fn attribute(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let needle = name.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = tag[from..].find(name) {
        let start = from + rel;
        from = start + needle.len();
        // An attribute name must start after whitespace or tag name end.
        if start > 0 {
            let prev = bytes[start - 1];
            if !prev.is_ascii_whitespace() {
                continue;
            }
        }
        let mut i = start + needle.len();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        i += 1;
        let value_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        return Some(tag[value_start..i].to_string());
    }
    None
}

/// Visit every opening tag named `element` (case-sensitive) in `xml`.
fn tags<'a>(xml: &'a str, element: &str) -> Vec<&'a str> {
    let pattern = format!("<{element}");
    let mut result = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = xml[from..].find(&pattern) {
        let start = from + rel;
        let after = start + pattern.len();
        let next = xml.as_bytes().get(after).copied();
        if next.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            from = after;
            continue;
        }
        let Some(end_rel) = xml[after..].find('>') else {
            break;
        };
        let end = after + end_rel;
        result.push(&xml[start..=end]);
        from = end + 1;
    }
    result
}

/// Read the XML preamble. Returns an empty (invalid) preamble when the end tag
/// is missing, mirroring the C# reader that then reports no packets.
pub(crate) fn parse_preamble(bytes: &[u8]) -> Preamble {
    let Some(end_pos) = find_end_tag(bytes) else {
        return Preamble::default();
    };
    let xml_end = end_pos + END_TAG.len();
    let xml = String::from_utf8_lossy(&bytes[..xml_end]);
    let binary_start = if bytes.get(xml_end) == Some(&0x0a) {
        xml_end + 1
    } else {
        0
    };

    let mut preamble = Preamble {
        binary_start,
        valid: true,
        ..Preamble::default()
    };
    if let Some(root) = tags(&xml, "private_stream_1").first() {
        preamble.stream_type = attribute(root, "type")
            .unwrap_or_default()
            .trim()
            .to_string();
    }
    for tag in tags(&xml, "dvb_teletext_content") {
        preamble.descriptors.push(read_teletext_descriptor(tag));
    }
    let index_section = xml
        .find("<data_index")
        .map(|start| &xml[start..])
        .unwrap_or("");
    for tag in tags(index_section, "packet") {
        let Some(length_text) = attribute(tag, "length") else {
            continue;
        };
        let Ok(length) = length_text.trim().parse::<usize>() else {
            continue;
        };
        let pts = attribute(tag, "pts")
            .and_then(|text| text.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let offset = attribute(tag, "offset")
            .and_then(|text| text.trim().parse::<usize>().ok())
            .unwrap_or(0);
        preamble.indices.push(DataIndex {
            pts,
            offset,
            length,
        });
    }
    preamble
}

fn find_end_tag(bytes: &[u8]) -> Option<usize> {
    const MAX_PREAMBLE_SIZE: usize = 64 * 1024 * 1024;
    let limit = bytes.len().min(MAX_PREAMBLE_SIZE);
    if limit < END_TAG.len() {
        return None;
    }
    bytes[..limit]
        .windows(END_TAG.len())
        .position(|window| window == END_TAG)
}

fn read_teletext_descriptor(tag: &str) -> TeletextDescriptor {
    let language_code = attribute(tag, "ISO_639_language_code").unwrap_or_default();
    let is_hearing_impaired = attribute(tag, "teletext_type").is_some_and(|value| {
        value
            .trim()
            .eq_ignore_ascii_case("subtitle_for_hearing_impaired")
    });
    let mut page_number = 0;
    let magazine = attribute(tag, "teletext_magazine_number")
        .and_then(|value| value.trim().parse::<i32>().ok());
    let page =
        attribute(tag, "teletext_page_number").and_then(|value| value.trim().parse::<i32>().ok());
    if let (Some(magazine), Some(page_bcd)) = (magazine, page)
        && (0..=7).contains(&magazine)
        && (0..=0x99).contains(&page_bcd)
        && (page_bcd & 0x0f) <= 9
        && (page_bcd >> 4) <= 9
    {
        page_number =
            (if magazine == 0 { 8 } else { magazine }) * 100 + bcd_to_dec(page_bcd as u64);
    }
    TeletextDescriptor {
        page_number,
        language_code,
        is_hearing_impaired,
    }
}

/// True when a PES payload starts with an EBU teletext data_identifier and a
/// teletext or stuffing data unit of the mandatory 44-byte size.
pub(crate) fn is_teletext_payload(buffer: &[u8]) -> bool {
    buffer.len() >= 46
        && (0x10..=0x1f).contains(&buffer[0])
        && matches!(buffer[1], 0x02 | 0x03 | 0xff)
        && buffer[2] == 44
}

/// One PES payload carrying teletext data units whose 44 payload bytes have
/// already been bit-reversed.
pub(crate) struct TeletextPes {
    pub pts: u64,
    pub units: Vec<(u8, [u8; 44])>,
    /// Page numbers announced by the packet headers in this payload.
    pub pages: Vec<i32>,
}

/// Extract the teletext data units from a PES payload, reversing bit order
/// inside each unit payload as ETS 300 706 chapter 7.1 requires.
pub(crate) fn parse_teletext_payload(payload: &[u8], pts: u64) -> TeletextPes {
    let mut pes = TeletextPes {
        pts,
        units: Vec::new(),
        pages: Vec::new(),
    };
    if payload.len() < 7 {
        return pes;
    }
    let mut i = 1usize;
    while i + 6 <= payload.len() {
        let unit_id = payload[i];
        i += 1;
        let unit_len = usize::from(payload[i]);
        i += 1;
        if (unit_id == 0x02 || unit_id == 0x03) && unit_len == 44 && payload.len() > i + 43 {
            let mut unit = [0u8; 44];
            for j in 0..44 {
                unit[j] = super::tables_data::REVERSE8[usize::from(payload[i + j])];
            }
            let page = super::teletext::TeletextDecoder::packet_page_number(&unit);
            if page > 0 && !pes.pages.contains(&page) {
                pes.pages.push(page);
            }
            pes.units.push((unit_id, unit));
        }
        i += unit_len;
    }
    pes
}

/// Read the teletext PES payloads referenced by the data index, in the order
/// they appear in the preamble.
pub(crate) fn read_teletext_pes(bytes: &[u8], preamble: &Preamble) -> Vec<TeletextPes> {
    let mut result = Vec::new();
    if preamble.binary_start == 0 {
        return result;
    }
    for index in &preamble.indices {
        let start = preamble.binary_start.saturating_add(index.offset);
        let end = start.saturating_add(index.length);
        if end > bytes.len() || start >= end {
            break;
        }
        let payload = &bytes[start..end];
        // A teletext stream in a shape this reader cannot decode, or a
        // non-teletext stream (DVB bitmap subtitles) is skipped.
        if !is_teletext_payload(payload) {
            continue;
        }
        result.push(parse_teletext_payload(payload, index.pts));
    }
    result
}
