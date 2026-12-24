//! DVB Teletext (`.dvbttx`) reader/writer — port of the C# `DvbTeletext` shell
//! over the Manzanita teletext writer and transport-stream parser.
//!
//! A `.dvbttx` file is a Manzanita `<private_stream_1>` XML preamble whose
//! `<data_index>` points at PES payloads carrying EBU teletext data units
//! (ETS 300 706). The page number and language of the subtitle ride on the
//! subtitle header as `<dvbteletext page="888" language="eng" />`; a page can
//! be marked as `type="hearing-impaired"`.
//!
//! # Limits and documented differences from the C# implementation
//!
//! * The reader decompresses and decodes Level 1 teletext, X/26 enhancement
//!   triplets (G2 characters, diacritical marks and foreground colours) and
//!   X/28/0 colour map and national option packets. M/29 national options are
//!   read as well; 8/30 programme information is ignored (it only fed log
//!   lines in C#).
//! * Line breaks in decoded text are `\n` on every platform (C# used
//!   `Environment.NewLine`), and the writer treats all of `\r\n`, `\n` and
//!   `\r` as line separators.
//! * Only teletext PES payloads are read; a stream of type `dvb_subtitle` is
//!   refused by detection, and rows this reader cannot decode are skipped.
//! * The EBU-TT metadata carry-over (`urn:subtitleedit:metadata` `<teletext>`
//!   element, as read by `EbuTt.TryGetTeletextPageAndLanguage`) is recognised
//!   with a name-and-attribute scan instead of a full XML parse; namespace
//!   prefixes are accepted but not validated.
//! * `RemoveNativeFormatting` (which cleared `MarginV` when converting away
//!   from teletext) is not part of the binary-format trait and is not ported.
//! * The writer keeps the C# default frame rate (25 fps) for its XML timing
//!   information and uses the system date (UTC) for the conversion date.

mod hamming;
mod parser;
mod tables;
mod tables_data;
mod teletext;
mod writer;

use crate::Paragraph;
use crate::{BinarySubtitleFormat, FormatError, Subtitle};

pub(crate) use parser::DVB_SUBTITLE_STREAM_TYPE;

/// Header attribute marking a page as subtitles for the hearing impaired.
pub const HEADER_TYPE_HEARING_IMPAIRED: &str = "hearing-impaired";

/// DVB Teletext (`.dvbttx`).
#[derive(Debug, Default, Clone, Copy)]
pub struct DvbTeletext;

/// Create the `<dvbteletext ... />` header for a page.
pub fn create_header(page_number: i32, language_code: &str, hearing_impaired: bool) -> String {
    let mut language = language_code.trim().to_ascii_lowercase();
    if language.chars().count() != 3 {
        language = "eng".to_string();
    }
    let kind = if hearing_impaired {
        format!(" type=\"{HEADER_TYPE_HEARING_IMPAIRED}\"")
    } else {
        String::new()
    };
    format!("<dvbteletext page=\"{page_number}\" language=\"{language}\"{kind} />")
}

/// Parse a `<dvbteletext ... />` header.
///
/// The XML shape is checked by requiring the exact opening tag name, a closing
/// `>` with attribute syntax, and the two mandatory attributes.
pub fn try_parse_header(header: &str) -> Option<(i32, String, bool)> {
    if !header.starts_with("<dvbteletext ") {
        return None;
    }
    let end = header.find('>')?;
    let tag = &header[..=end];
    // Only whitespace may follow the root element.
    if !header[end + 1..].trim().is_empty() {
        return None;
    }
    let page = parser::attribute(tag, "page")?;
    let language = parser::attribute(tag, "language")?;
    let page_number = page.trim().parse::<i32>().ok()?;
    if !(100..=899).contains(&page_number) {
        return None;
    }
    let hearing_impaired = parser::attribute(tag, "type")
        .is_some_and(|value| value.eq_ignore_ascii_case(HEADER_TYPE_HEARING_IMPAIRED));
    Some((page_number, language, hearing_impaired))
}

/// True when `header` is a DVB Teletext header.
pub fn is_dvb_teletext_header(header: &str) -> bool {
    try_parse_header(header).is_some()
}

/// Teletext page and language carried by an EBU-TT document header
/// (`EbuTt.TryGetTeletextPageAndLanguage`).
fn try_get_teletext_from_ebu_tt(header: &str) -> Option<(i32, String, bool)> {
    const NAMESPACE: &str = "urn:subtitleedit:metadata";
    if !header.contains(NAMESPACE) {
        return None;
    }
    let bytes = header.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = header[from..].find("teletext") {
        let start = from + rel;
        from = start + "teletext".len();
        let preceded = start > 0 && (bytes[start - 1] == b'<' || bytes[start - 1] == b':');
        let followed = matches!(
            bytes.get(from),
            Some(b' ') | Some(b'\n') | Some(b'\r') | Some(b'\t') | Some(b'/') | Some(b'>')
        );
        if !preceded || !followed {
            continue;
        }
        let element_start = if bytes[start - 1] == b'<' {
            start - 1
        } else {
            start
        };
        let Some(tag_end) = header[start..].find('>') else {
            break;
        };
        let tag = &header[element_start..=start + tag_end];
        let Some(page) = parser::attribute(tag, "page") else {
            continue;
        };
        let Ok(page_number) = page.trim().parse::<i32>() else {
            continue;
        };
        if !(100..=899).contains(&page_number) {
            continue;
        }
        let language = parser::attribute(tag, "language").unwrap_or_default();
        let hearing_impaired = parser::attribute(tag, "type")
            .is_some_and(|value| value.eq_ignore_ascii_case(HEADER_TYPE_HEARING_IMPAIRED));
        return Some((page_number, language, hearing_impaired));
    }
    None
}

/// Decode teletext pages from a parsed Manzanita file: ascending page number
/// to its paragraphs.
fn decode_pages(bytes: &[u8], preamble: &parser::Preamble) -> Vec<(i32, Vec<Paragraph>)> {
    use std::collections::BTreeSet;

    let pes_list = parser::read_teletext_pes(bytes, preamble);
    let mut page_numbers: BTreeSet<i32> = BTreeSet::new();
    for pes in &pes_list {
        for page in &pes.pages {
            page_numbers.insert(*page);
        }
    }
    let mut result = Vec::new();
    for page in page_numbers {
        let page_bcd = teletext::dec_to_bcd(page);
        let mut run = teletext::RunSettings::new();
        let mut decoder = teletext::TeletextDecoder::new(page_bcd);
        let mut paragraphs = Vec::new();
        for pes in &pes_list {
            let timestamp = run.timestamp_for(page, Some(pes.pts));
            for (unit_id, unit) in &pes.units {
                decoder.process_packet(*unit_id, unit, timestamp);
            }
            if let Some(paragraph) = decoder.take_paragraph() {
                paragraphs.push(paragraph);
            }
        }
        let pending = run.pending_timestamp(page);
        decoder.flush_pending(pending);
        if let Some(paragraph) = decoder.take_paragraph() {
            paragraphs.push(paragraph);
        }
        if !paragraphs.is_empty() {
            result.push((page, paragraphs));
        }
    }
    result
}

impl BinarySubtitleFormat for DvbTeletext {
    fn extension(&self) -> &str {
        "dvbttx"
    }

    fn name(&self) -> &str {
        "DVB Teletext"
    }

    fn is_mine_bytes(&self, bytes: &[u8], _file_name: &str) -> bool {
        if !parser::has_manzanita_header(bytes) {
            return false;
        }
        parser::parse_preamble(bytes).stream_type != DVB_SUBTITLE_STREAM_TYPE
    }

    fn load_subtitle_bytes(
        &self,
        subtitle: &mut Subtitle,
        bytes: &[u8],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let preamble = parser::parse_preamble(bytes);
        if !preamble.valid {
            return Err(FormatError::LoadFailed(
                "missing </private_stream_1> end tag".to_string(),
            ));
        }
        let pages = decode_pages(bytes, &preamble);
        let mut best: Option<(i32, Vec<Paragraph>)> = None;
        for (page, paragraphs) in pages {
            if best
                .as_ref()
                .is_none_or(|(_, current)| paragraphs.len() > current.len())
            {
                best = Some((page, paragraphs));
            }
        }
        let Some((page, paragraphs)) = best else {
            return Ok(());
        };
        subtitle.paragraphs.clear();
        for (index, mut paragraph) in paragraphs.into_iter().enumerate() {
            paragraph.number = index as i32 + 1;
            subtitle.paragraphs.push(paragraph);
        }
        let descriptor = preamble
            .descriptors
            .iter()
            .find(|descriptor| descriptor.page_number == page)
            .or_else(|| preamble.descriptors.first());
        let (language, hearing_impaired) = descriptor
            .map(|descriptor| {
                (
                    descriptor.language_code.as_str(),
                    descriptor.is_hearing_impaired,
                )
            })
            .unwrap_or(("", false));
        subtitle.header = create_header(page, language, hearing_impaired);
        Ok(())
    }

    fn to_bytes(&self, subtitle: &Subtitle) -> Result<Vec<u8>, FormatError> {
        let mut page_number = 888;
        let mut language_code = "eng".to_string();
        let mut hearing_impaired = false;
        if let Some((page, language, impaired)) = try_parse_header(&subtitle.header) {
            page_number = page;
            language_code = language;
            hearing_impaired = impaired;
        } else if let Some((page, language, impaired)) =
            try_get_teletext_from_ebu_tt(&subtitle.header)
        {
            page_number = page;
            hearing_impaired = impaired;
            if !language.is_empty() {
                language_code = language;
            }
        }
        let settings = writer::WriterSettings {
            page_number,
            language_code,
            hearing_impaired,
            ..writer::WriterSettings::default()
        };
        Ok(writer::write_subtitle(subtitle, &settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TimeCode;

    fn make_subtitle(cues: &[(&str, f64, f64)]) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        for (index, (text, start, end)) in cues.iter().enumerate() {
            subtitle.paragraphs.push(Paragraph::new(
                index as i32 + 1,
                *text,
                TimeCode::new(*start),
                TimeCode::new(*end),
            ));
        }
        subtitle
    }

    fn write_with(subtitle: &Subtitle, page: i32) -> Vec<u8> {
        let settings = writer::WriterSettings {
            page_number: page,
            language_code: "eng".to_string(),
            hearing_impaired: false,
            frame_rate: 25.0,
            creator: "Subtitle Edit".to_string(),
            date: "2026-01-01".to_string(),
        };
        writer::write_subtitle(subtitle, &settings)
    }

    fn read_pages(bytes: &[u8]) -> Vec<(i32, Vec<Paragraph>)> {
        let preamble = parser::parse_preamble(bytes);
        decode_pages(bytes, &preamble)
    }

    fn write_and_read(subtitle: &Subtitle, page: i32) -> Vec<(i32, Vec<Paragraph>)> {
        read_pages(&write_with(subtitle, page))
    }

    fn page_paragraphs(subtitle: &Subtitle, page: i32) -> Vec<Paragraph> {
        write_and_read(subtitle, page)
            .into_iter()
            .find(|(number, _)| *number == page)
            .map(|(_, paragraphs)| paragraphs)
            .unwrap_or_default()
    }

    #[test]
    fn round_trip_keeps_text_and_time_codes() {
        let subtitle = make_subtitle(&[
            ("Hello world!", 1000.0, 3000.0),
            ("Two lines\nof text.", 5000.0, 8500.0),
        ]);
        let pages = write_and_read(&subtitle, 888);
        let paragraphs = pages
            .iter()
            .find(|(page, _)| *page == 888)
            .map(|(_, paragraphs)| paragraphs)
            .expect("page 888");
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].text, "Hello world!");
        assert_eq!(paragraphs[0].start_time.total_milliseconds, 1000.0);
        assert_eq!(paragraphs[0].end_time.total_milliseconds, 3000.0);
        assert_eq!(paragraphs[1].text, "Two lines\nof text.");
        assert_eq!(paragraphs[1].start_time.total_milliseconds, 5000.0);
        assert_eq!(paragraphs[1].end_time.total_milliseconds, 8500.0);
    }

    #[test]
    fn data_units_per_packet_fill_whole_transport_packets() {
        for (max_data_units, expected) in [(0, 3), (3, 3), (4, 7), (5, 7), (7, 7), (8, 11)] {
            let data_units = writer::get_data_units_per_packet(max_data_units);
            assert_eq!(data_units, expected);
            assert_eq!((45 + 1 + data_units * 46) % 184, 0);
        }
    }

    #[test]
    fn four_line_subtitle_keeps_pes_packets_transport_aligned() {
        let subtitle = make_subtitle(&[("One\nTwo\nThree\nFour", 1000.0, 3000.0)]);
        let bytes = write_with(&subtitle, 888);
        let xml = String::from_utf8_lossy(&bytes[..bytes.len().min(3000)]).to_string();
        let mut lengths = Vec::new();
        let mut from = 0usize;
        while let Some(rel) = xml[from..].find("length=\"") {
            let start = from + rel + "length=\"".len();
            let end = start + xml[start..].find('"').unwrap();
            lengths.push(xml[start..end].parse::<usize>().unwrap());
            from = end;
        }
        assert!(!lengths.is_empty());
        assert!(lengths.iter().all(|length| *length == 323));
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "One\nTwo\nThree\nFour"
        );
    }

    #[test]
    fn round_trip_keeps_teletext_colors() {
        let subtitle =
            make_subtitle(&[("<font color=\"#00ff00\">Green line</font>", 1000.0, 3000.0)]);
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "<font color=\"#00ff00\">Green line</font>"
        );
    }

    #[test]
    fn round_trip_keeps_level25_colors() {
        for text in [
            "<font color=\"#ff8822\">Level 2.5 orange</font>",
            "<font color=\"#8833ee\">A softer violet</font>",
            "<font color=\"#770000\">Half red</font>",
            "<font color=\"#777777\">Half white</font>",
            "<font color=\"#00ff00\">Green line</font>",
        ] {
            let subtitle = make_subtitle(&[(text, 1000.0, 3000.0)]);
            assert_eq!(page_paragraphs(&subtitle, 888)[0].text, text);
        }
    }

    #[test]
    fn level25_colors_survive_on_later_subtitles_and_other_rows() {
        let subtitle = make_subtitle(&[
            ("<font color=\"#ff8822\">First</font>", 1000.0, 3000.0),
            ("Plain middle", 5000.0, 7000.0),
            (
                "<font color=\"#ff8822\">Same orange</font>\n<font color=\"#22ccff\">New sky blue</font>",
                9000.0,
                11000.0,
            ),
        ]);
        let paragraphs = page_paragraphs(&subtitle, 888);
        assert_eq!(paragraphs.len(), 3);
        assert_eq!(paragraphs[0].text, "<font color=\"#ff8822\">First</font>");
        assert_eq!(paragraphs[1].text, "Plain middle");
        assert_eq!(
            paragraphs[2].text,
            "<font color=\"#ff8822\">Same orange</font>\n<font color=\"#22ccff\">New sky blue</font>"
        );
    }

    #[test]
    fn level25_color_on_an_enhanced_character_keeps_both() {
        let subtitle = make_subtitle(&[("<font color=\"#ff8822\">♪ La la</font>", 1000.0, 3000.0)]);
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "<font color=\"#ff8822\">♪ La la</font>"
        );
    }

    #[test]
    fn more_custom_colors_than_entries_snap_to_the_nearest() {
        let mut subtitle = Subtitle::empty();
        for i in 0..16 {
            let text = format!("<font color=\"#{i:x}{i:x}1133\">Line {i}</font>");
            subtitle.paragraphs.push(Paragraph::new(
                i + 1,
                text,
                TimeCode::new(i as f64 * 3000.0 + 1000.0),
                TimeCode::new(i as f64 * 3000.0 + 2500.0),
            ));
        }
        subtitle.paragraphs.push(Paragraph::new(
            17,
            "<font color=\"#ee1122\">Line 16</font>",
            TimeCode::new(49000.0),
            TimeCode::new(50500.0),
        ));
        let paragraphs = page_paragraphs(&subtitle, 888);
        assert_eq!(paragraphs.len(), 17);
        for (i, paragraph) in paragraphs.iter().enumerate().take(16) {
            assert_eq!(
                paragraph.text,
                format!("<font color=\"#{i:x}{i:x}1133\">Line {i}</font>")
            );
        }
        assert_eq!(
            paragraphs[16].text,
            "<font color=\"#ee1133\">Line 16</font>"
        );
    }

    #[test]
    fn round_trip_keeps_top_alignment() {
        let subtitle = make_subtitle(&[("{\\an8}Up here", 1000.0, 3000.0)]);
        assert_eq!(page_paragraphs(&subtitle, 888)[0].text, "{\\an8}Up here");
    }

    fn with_margin_v(mut subtitle: Subtitle, margin: &str) -> Subtitle {
        subtitle.paragraphs[0].margin_v = margin.to_string();
        subtitle
    }

    #[test]
    fn teletext_row_is_the_first_line_and_the_block_grows_downwards() {
        let subtitle = with_margin_v(
            make_subtitle(&[("First line\nSecond line", 1000.0, 3000.0)]),
            "5",
        );
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "First line\nSecond line"
        );
    }

    #[test]
    fn teletext_row_at_the_top_of_the_page_keeps_every_line() {
        let subtitle = with_margin_v(
            make_subtitle(&[("First line\nSecond line", 1000.0, 3000.0)]),
            "1",
        );
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "{\\an8}First line\nSecond line"
        );
    }

    #[test]
    fn teletext_row_too_low_for_every_line_is_pulled_up_to_fit() {
        let subtitle = with_margin_v(
            make_subtitle(&[("First line\nSecond line", 1000.0, 3000.0)]),
            "23",
        );
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "First line\nSecond line"
        );
    }

    #[test]
    fn without_a_teletext_row_the_block_stays_bottom_anchored() {
        let subtitle = make_subtitle(&[("First line\nSecond line", 1000.0, 3000.0)]);
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "First line\nSecond line"
        );
    }

    #[test]
    fn writes_the_requested_page() {
        let subtitle = make_subtitle(&[("On page 801", 1000.0, 3000.0)]);
        let pages = write_and_read(&subtitle, 801);
        assert_eq!(
            pages.iter().map(|(page, _)| *page).collect::<Vec<_>>(),
            vec![801]
        );
    }

    #[test]
    fn subtitle_type_is_written_to_the_descriptor_and_read_back() {
        for hearing_impaired in [false, true] {
            let subtitle = make_subtitle(&[("Typed", 1000.0, 3000.0)]);
            let settings = writer::WriterSettings {
                page_number: 888,
                language_code: "fre".to_string(),
                hearing_impaired,
                frame_rate: 25.0,
                creator: "Subtitle Edit".to_string(),
                date: "2026-01-01".to_string(),
            };
            let bytes = writer::write_subtitle(&subtitle, &settings);
            let preamble = String::from_utf8_lossy(&bytes[..bytes.len().min(3000)]).to_string();
            let expected = if hearing_impaired {
                "teletext_type=\"subtitle_for_hearing_impaired\""
            } else {
                "teletext_type=\"subtitle\""
            };
            assert!(preamble.contains(expected));
            let parsed = parser::parse_preamble(&bytes);
            assert_eq!(parsed.descriptors.len(), 1);
            assert_eq!(parsed.descriptors[0].page_number, 888);
            assert_eq!(parsed.descriptors[0].language_code, "fre");
            assert_eq!(parsed.descriptors[0].is_hearing_impaired, hearing_impaired);
        }
    }

    #[test]
    fn descriptor_entries_are_read_per_page() {
        const PREAMBLE: &str = "<private_stream_1\n\
            xmlns=\"http://www.manzanitasystems.com/schema/v1.03/private_stream_1\"\n\
            version=\"1.03\"\n\
            type=\"dvb_teletext\">\n\
            <preamble><descriptors><dvb_teletext_descriptor>\n\
            <dvb_teletext_content ISO_639_language_code=\"fre\" teletext_type=\"subtitle\" teletext_magazine_number=\"1\" teletext_page_number=\"137\" />\n\
            <dvb_teletext_content ISO_639_language_code=\"fre\" teletext_type=\"subtitle_for_hearing_impaired\" teletext_magazine_number=\"1\" teletext_page_number=\"136\" />\n\
            </dvb_teletext_descriptor></descriptors></preamble>\n\
            <data_index>\n</data_index>\n</private_stream_1>\n";
        let parsed = parser::parse_preamble(PREAMBLE.as_bytes());
        assert_eq!(parsed.descriptors.len(), 2);
        assert_eq!(parsed.descriptors[0].page_number, 189);
        assert!(!parsed.descriptors[0].is_hearing_impaired);
        assert_eq!(parsed.descriptors[1].page_number, 188);
        assert!(parsed.descriptors[1].is_hearing_impaired);
        assert_eq!(parsed.descriptors[1].language_code, "fre");
    }

    #[test]
    fn subtitles_following_each_other_keep_their_own_end_time() {
        let subtitle = make_subtitle(&[("First", 1000.0, 2000.0), ("Second", 2040.0, 4000.0)]);
        let paragraphs = page_paragraphs(&subtitle, 888);
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].end_time.total_milliseconds, 2000.0);
        assert_eq!(paragraphs[1].start_time.total_milliseconds, 2040.0);
    }

    #[test]
    fn italic_is_dropped_but_accents_survive() {
        let subtitle = make_subtitle(&[("<i>Voilà</i>", 1000.0, 3000.0)]);
        assert_eq!(page_paragraphs(&subtitle, 888)[0].text, "Voilà");
    }

    #[test]
    fn round_trip_keeps_non_ascii_characters() {
        for text in [
            "♪ La la la ♪",
            "Il coûte 5 €",
            "© Nikse, ® and ™",
            "«Bonjour» ¿Qué? ¡Vaya!",
            "Œuvre, œuf, Ærø, ø and ß",
            "Voilà, très élégant",
            "Größe, Übermäßig, schön",
            "Zażółć gęślą jaźń",
            "Příliš žluťoučký kůň",
            "# is not £, and @ is @",
        ] {
            let subtitle = make_subtitle(&[(text, 1000.0, 3000.0)]);
            assert_eq!(page_paragraphs(&subtitle, 888)[0].text, text);
        }
    }

    #[test]
    fn enhanced_characters_survive_on_every_row() {
        let subtitle = make_subtitle(&[(
            "♪ Hey, es klingt ein bisschen weirdo\nDoch ich soll deine Nummer klären. ♪",
            1000.0,
            3000.0,
        )]);
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "♪ Hey, es klingt ein bisschen weirdo\nDoch ich soll deine Nummer klären. ♪"
        );
    }

    #[test]
    fn more_enhancements_than_one_packet_holds_are_all_written() {
        let text = "é".repeat(30);
        let subtitle = make_subtitle(&[(&text, 1000.0, 3000.0)]);
        assert_eq!(page_paragraphs(&subtitle, 888)[0].text, text);
    }

    const X26_FIXTURE: &[u8] =
        include_bytes!("../../tests/fixtures/teletext_x26_enhancements.dvbttx");
    const X28_NATIONAL_FIXTURE: &[u8] =
        include_bytes!("../../tests/fixtures/teletext_x28_national_option.dvbttx");
    const X28_COLOUR_FIXTURE: &[u8] =
        include_bytes!("../../tests/fixtures/teletext_x28_colour_map.dvbttx");

    fn fixture_text(bytes: &[u8]) -> String {
        let pages = read_pages(bytes);
        pages
            .iter()
            .find(|(page, _)| *page == 888)
            .map(|(_, paragraphs)| paragraphs[0].text.clone())
            .expect("page 888 in fixture")
    }

    #[test]
    fn x26_enhancements_are_read() {
        assert_eq!(fixture_text(X26_FIXTURE), "mail@se.org ♪ note");
    }

    #[test]
    fn x28_national_option_is_read() {
        assert_eq!(fixture_text(X28_NATIONAL_FIXTURE), "On est déjà allés");
    }

    #[test]
    fn x28_colour_map_and_x26_foreground_colour_are_read() {
        assert_eq!(
            fixture_text(X28_COLOUR_FIXTURE),
            "<font color=\"#ff8822\">Level 2.5 orange</font>"
        );
    }

    #[test]
    fn unsupported_characters_are_still_folded() {
        let subtitle = make_subtitle(&[("[Привет] and 日本", 1000.0, 3000.0)]);
        assert_eq!(page_paragraphs(&subtitle, 888)[0].text, "(??????) and ??");
    }

    #[test]
    fn a_full_width_line_is_not_clipped() {
        let subtitle = make_subtitle(&[("Dave's lying was a terrible burden...", 1000.0, 3000.0)]);
        assert_eq!(
            page_paragraphs(&subtitle, 888)[0].text,
            "Dave's lying was a terrible burden..."
        );
    }

    #[test]
    fn written_file_is_recognized_as_manzanita() {
        let subtitle = make_subtitle(&[("Hello", 1000.0, 3000.0)]);
        let bytes = write_with(&subtitle, 888);
        assert!(parser::has_manzanita_header(&bytes));
        assert!(DvbTeletext.is_mine_bytes(&bytes, "round-trip.dvbttx"));
    }

    #[test]
    fn empty_subtitle_writes_no_packets() {
        let pages = write_and_read(&Subtitle::empty(), 888);
        assert!(pages.is_empty());
    }

    #[test]
    fn a_file_with_no_end_tag_is_not_read() {
        let bytes = vec![0u8; 500_000];
        let preamble = parser::parse_preamble(&bytes);
        assert!(!preamble.valid);
        assert!(parser::read_teletext_pes(&bytes, &preamble).is_empty());
        assert!(read_pages(&bytes).is_empty());
    }

    #[test]
    fn a_feature_length_file_is_read_back_whole() {
        let mut subtitle = Subtitle::empty();
        for i in 0..2000 {
            subtitle.paragraphs.push(Paragraph::new(
                i + 1,
                format!("Line {i}"),
                TimeCode::new(i as f64 * 3000.0),
                TimeCode::new(i as f64 * 3000.0 + 2000.0),
            ));
        }
        let paragraphs = page_paragraphs(&subtitle, 888);
        assert_eq!(paragraphs.len(), 2000);
        assert_eq!(paragraphs[0].text, "Line 0");
        assert_eq!(paragraphs[1999].text, "Line 1999");
    }

    #[test]
    fn header_round_trips_page_language_and_type() {
        let header = create_header(771, "ger", false);
        assert_eq!(header, "<dvbteletext page=\"771\" language=\"ger\" />");
        assert_eq!(
            try_parse_header(&header),
            Some((771, "ger".to_string(), false))
        );
        let header = create_header(777, "FRE", true);
        assert_eq!(
            header,
            "<dvbteletext page=\"777\" language=\"fre\" type=\"hearing-impaired\" />"
        );
        assert_eq!(
            try_parse_header(&header),
            Some((777, "fre".to_string(), true))
        );
        assert_eq!(
            create_header(888, "eng", false),
            "<dvbteletext page=\"888\" language=\"eng\" />"
        );
    }

    #[test]
    fn headers_of_other_shapes_are_not_dvb_teletext_headers() {
        for header in [
            "",
            "<dvbteletext page=\"1200\" language=\"eng\" />",
            "some 1024 byte STL header",
            "<dvbteletext page=\"888\" />",
        ] {
            assert!(!is_dvb_teletext_header(header));
            assert!(try_parse_header(header).is_none());
        }
    }

    fn load_format(bytes: &[u8]) -> Subtitle {
        let mut loaded = Subtitle::empty();
        DvbTeletext
            .load_subtitle_bytes(&mut loaded, bytes, "test.dvbttx")
            .expect("load dvbttx");
        loaded
    }

    #[test]
    fn save_and_load_round_trips_text_colors_and_page() {
        let mut subtitle = make_subtitle(&[
            ("Hello world!", 1000.0, 3000.0),
            (
                "<font color=\"#ff8822\">Level 2.5 orange</font>",
                5000.0,
                8000.0,
            ),
        ]);
        subtitle.header = create_header(771, "ger", false);
        let bytes = DvbTeletext.to_bytes(&subtitle).expect("serialize");
        assert!(DvbTeletext.is_mine_bytes(&bytes, "test.dvbttx"));
        let loaded = load_format(&bytes);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "Hello world!");
        assert_eq!(
            loaded.paragraphs[1].text,
            "<font color=\"#ff8822\">Level 2.5 orange</font>"
        );
        assert_eq!(
            try_parse_header(&loaded.header),
            Some((771, "ger".to_string(), false))
        );
    }

    #[test]
    fn save_and_load_round_trips_the_hearing_impaired_type() {
        let mut subtitle = make_subtitle(&[("Hello", 1000.0, 3000.0)]);
        subtitle.header = create_header(777, "fre", true);
        let bytes = DvbTeletext.to_bytes(&subtitle).expect("serialize");
        let loaded = load_format(&bytes);
        assert_eq!(
            try_parse_header(&loaded.header),
            Some((777, "fre".to_string(), true))
        );
    }

    #[test]
    fn save_without_header_uses_the_format_defaults() {
        let subtitle = make_subtitle(&[("Hello", 1000.0, 3000.0)]);
        let bytes = DvbTeletext.to_bytes(&subtitle).expect("serialize");
        let loaded = load_format(&bytes);
        assert_eq!(
            try_parse_header(&loaded.header),
            Some((888, "eng".to_string(), false))
        );
    }

    #[test]
    fn is_mine_rejects_foreign_bytes() {
        assert!(
            !DvbTeletext.is_mine_bytes(b"1\n00:00:01,000 --> 00:00:03,000\nHello\n", "x.dvbttx")
        );
        assert!(!DvbTeletext.is_mine_bytes(b"", "x.dvbttx"));
    }

    #[test]
    fn ebu_tt_header_carries_the_teletext_page_over() {
        let header = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><metadata><sem:teletext xmlns:sem=\"urn:subtitleedit:metadata\" page=\"771\" language=\"ger\" /></metadata></tt>";
        assert_eq!(
            try_get_teletext_from_ebu_tt(header),
            Some((771, "ger".to_string(), false))
        );
        let mut subtitle = make_subtitle(&[("Carried", 1000.0, 3000.0)]);
        subtitle.header = header.to_string();
        let bytes = DvbTeletext.to_bytes(&subtitle).expect("serialize");
        let loaded = load_format(&bytes);
        assert_eq!(
            try_parse_header(&loaded.header),
            Some((771, "ger".to_string(), false))
        );
    }
}
