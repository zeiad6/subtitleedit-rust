//! Parsing of Tesseract's TSV output into line-level regions.
//!
//! Only TSV word rows are consumed: rows with `level == 5` that carry a
//! non-empty text field and a confidence of at least zero. Words are grouped by
//! page, block, paragraph and line; each group becomes one [`OcrRegion`] whose
//! text is the words joined by spaces, whose box is the union of the word boxes,
//! and whose confidence is the mean word confidence divided by 100 and clamped
//! to `[0.0, 1.0]`.
//!
//! Malformed, overflowing or negative coordinates are dropped rather than
//! wrapped, so hostile TSV input cannot panic the parser or produce a box that
//! overflows when consumers add the origin and the size.

use crate::{OcrRegion, OcrResult};
use std::collections::BTreeMap;

/// Tesseract page row, used for the image dimensions.
const PAGE_LEVEL: u32 = 1;
/// Tesseract word row.
const WORD_LEVEL: u32 = 5;

/// Grouping key for one visual line of text.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct LineKey {
    page: u32,
    block: u32,
    paragraph: u32,
    line: u32,
}

/// Accumulated words of one visual line.
struct LineAccumulator {
    words: Vec<String>,
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
    confidence_sum: f64,
    word_count: u64,
}

/// One successfully parsed TSV row.
struct Row<'a> {
    level: u32,
    page: u32,
    block: u32,
    paragraph: u32,
    line: u32,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    confidence: f32,
    text: &'a str,
}

impl<'a> Row<'a> {
    /// Parse one row, returning `None` when it is not a well-formed TSV row.
    ///
    /// The header row, truncated rows, non-numeric fields and negative
    /// coordinates all take this path.
    fn parse(line: &'a str) -> Option<Self> {
        let mut fields = line.splitn(12, '\t');
        let level = parse_u32(fields.next()?)?;
        let page = parse_u32(fields.next()?)?;
        let block = parse_u32(fields.next()?)?;
        let paragraph = parse_u32(fields.next()?)?;
        let line_number = parse_u32(fields.next()?)?;
        let _word_number = parse_u32(fields.next()?)?;
        let left = parse_coordinate(fields.next()?)?;
        let top = parse_coordinate(fields.next()?)?;
        let width = parse_u32(fields.next()?)?;
        let height = parse_u32(fields.next()?)?;
        // Tesseract writes fractional confidences such as `92.143494`; page
        // and block rows carry `-1`, which the word filter rejects.
        let confidence = fields.next()?.trim().parse::<f32>().ok()?;
        // `splitn` keeps any tabs that follow the twelfth field inside the text.
        let text = fields.next()?.trim();

        Some(Self {
            level,
            page,
            block,
            paragraph,
            line: line_number,
            left,
            top,
            width,
            height,
            confidence,
            text,
        })
    }
}

fn parse_u32(field: &str) -> Option<u32> {
    field.trim().parse().ok()
}

fn parse_coordinate(field: &str) -> Option<i32> {
    let value = field.trim().parse::<i32>().ok()?;
    (value >= 0).then_some(value)
}

/// Parse a complete Tesseract TSV document into line-level regions.
///
/// Invalid UTF-8 is replaced lossily so a damaged text field cannot abort the
/// parse; every other malformed numeric field simply drops its row.
pub(crate) fn parse_tsv(bytes: &[u8]) -> OcrResult {
    let text = String::from_utf8_lossy(bytes);
    let mut lines: BTreeMap<LineKey, LineAccumulator> = BTreeMap::new();
    let mut image_width = 0u32;
    let mut image_height = 0u32;
    let mut extent_right = 0i64;
    let mut extent_bottom = 0i64;

    for raw_line in text.lines() {
        if raw_line.is_empty() {
            continue;
        }
        let Some(row) = Row::parse(raw_line) else {
            continue;
        };

        if row.level == PAGE_LEVEL && image_width == 0 && image_height == 0 && row.width > 0 {
            image_width = row.width;
            image_height = row.height;
        }
        if row.level != WORD_LEVEL {
            continue;
        }
        if !row.confidence.is_finite() || row.confidence < 0.0 {
            continue;
        }
        if row.text.is_empty() || row.width == 0 || row.height == 0 {
            continue;
        }

        let Some(right) = i64::from(row.left).checked_add(i64::from(row.width)) else {
            continue;
        };
        let Some(bottom) = i64::from(row.top).checked_add(i64::from(row.height)) else {
            continue;
        };
        // Keep boxes within the coordinate range of `OcrRegion`: origin i32,
        // size u32. A word beyond that cannot come from a real image.
        let coordinate_limit = i64::from(i32::MAX);
        if right > coordinate_limit || bottom > coordinate_limit {
            continue;
        }

        extent_right = extent_right.max(right);
        extent_bottom = extent_bottom.max(bottom);

        let key = LineKey {
            page: row.page,
            block: row.block,
            paragraph: row.paragraph,
            line: row.line,
        };
        let accumulator = lines.entry(key).or_insert_with(|| LineAccumulator {
            words: Vec::new(),
            left: i64::from(row.left),
            top: i64::from(row.top),
            right,
            bottom,
            confidence_sum: 0.0,
            word_count: 0,
        });
        accumulator.words.push(row.text.to_string());
        accumulator.left = accumulator.left.min(i64::from(row.left));
        accumulator.top = accumulator.top.min(i64::from(row.top));
        accumulator.right = accumulator.right.max(right);
        accumulator.bottom = accumulator.bottom.max(bottom);
        accumulator.confidence_sum += f64::from(row.confidence);
        accumulator.word_count += 1;
    }

    // The page row normally carries the image size. If it is missing, fall back
    // to the extent of the words that survived validation.
    if image_width == 0 || image_height == 0 {
        image_width = u32::try_from(extent_right).unwrap_or(0);
        image_height = u32::try_from(extent_bottom).unwrap_or(0);
    }

    let mut regions = Vec::with_capacity(lines.len());
    for accumulator in lines.into_values() {
        let (Ok(left), Ok(top)) = (
            i32::try_from(accumulator.left),
            i32::try_from(accumulator.top),
        ) else {
            continue;
        };
        let width = accumulator
            .right
            .checked_sub(accumulator.left)
            .and_then(|value| u32::try_from(value).ok());
        let height = accumulator
            .bottom
            .checked_sub(accumulator.top)
            .and_then(|value| u32::try_from(value).ok());
        let (Some(width), Some(height)) = (width, height) else {
            continue;
        };
        if accumulator.word_count == 0 {
            continue;
        }

        let mean = accumulator.confidence_sum / accumulator.word_count as f64 / 100.0;
        regions.push(OcrRegion {
            text: accumulator.words.join(" "),
            bounding_box: (left, top, width, height),
            confidence: mean.clamp(0.0, 1.0) as f32,
        });
    }

    OcrResult {
        image_width,
        image_height,
        regions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";

    fn document(rows: &[&str]) -> Vec<u8> {
        let mut text = String::from(HEADER);
        for row in rows {
            text.push('\n');
            text.push_str(row);
        }
        text.into_bytes()
    }

    fn close(actual: f32, expected: f32) -> bool {
        (actual - expected).abs() < 1e-6
    }

    #[test]
    fn words_of_one_line_are_joined_with_a_union_box_and_mean_confidence() {
        let bytes = document(&[
            "1\t1\t0\t0\t0\t0\t0\t0\t640\t120\t-1\t",
            "5\t1\t1\t1\t1\t1\t10\t20\t100\t18\t90\tHELLO",
            "5\t1\t1\t1\t1\t2\t115\t21\t80\t17\t80\tWORLD",
            "5\t1\t1\t1\t2\t1\t20\t60\t60\t18\t70\tSECOND",
        ]);

        let result = parse_tsv(&bytes);
        assert_eq!(result.image_width, 640);
        assert_eq!(result.image_height, 120);
        assert_eq!(result.regions.len(), 2);
        assert_eq!(result.regions[0].text, "HELLO WORLD");
        assert_eq!(result.regions[0].bounding_box, (10, 20, 185, 18));
        assert!(close(result.regions[0].confidence, 0.85));
        assert_eq!(result.regions[1].text, "SECOND");
        assert_eq!(result.regions[1].bounding_box, (20, 60, 60, 18));
        assert!(close(result.regions[1].confidence, 0.70));
    }

    #[test]
    fn empty_or_header_only_tsv_has_no_regions_or_dimensions() {
        for bytes in [Vec::new(), HEADER.as_bytes().to_vec()] {
            let result = parse_tsv(&bytes);
            assert!(result.regions.is_empty());
            assert_eq!(result.image_width, 0);
            assert_eq!(result.image_height, 0);
        }
    }

    #[test]
    fn malformed_rows_are_skipped() {
        let bytes = document(&[
            "not\ta\ttsv\trow",
            "5\t1\t1\t1\t1\t1\t10\t20\t100\t18\t90", // no text field
            "5\t1\t1\t1\t2\t1\tten\t20\t100\t18\t90\tBAD_LEFT",
            "5\t1\t1\t1\t3\t1\t10\t20\t100\t18\t-1\tNEGATIVE_CONF",
            "5\t1\t1\t1\t4\t1\t10\t20\t0\t18\t90\tZERO_WIDTH",
            "5\t1\t1\t1\t5\t1\t10\t20\t100\t18\tNaN\tNOT_A_NUMBER",
            "5\t1\t1\t1\t6\t1\t10\t20\t100\t18\t90\t",
            "five\t1\t1\t1\t7\t1\t10\t20\t100\t18\t90\tBAD_LEVEL",
        ]);

        assert!(parse_tsv(&bytes).regions.is_empty());
    }

    #[test]
    fn hostile_numbers_are_dropped_without_panicking_or_wrapping() {
        let bytes = document(&[
            "5\t1\t1\t1\t1\t1\t2147483648\t20\t100\t18\t90\tTOO_FAR",
            "5\t1\t1\t1\t2\t1\t-10\t20\t100\t18\t90\tNEGATIVE",
            "5\t1\t1\t1\t3\t1\t10\t20\t99999999999999999999\t18\t90\tHUGE",
            "5\t1\t1\t1\t4\t1\t2147483647\t2147483647\t4294967295\t4294967295\t90\tEDGE",
            "5\t1\t1\t1\t5\t1\t10\t20\t100\t18\tinf\tINFINITE",
            "5\t1\t1\t1\t6\t1\t10\t18446744073709551616\t100\t18\t90\tHUGE_TOP",
        ]);

        let result = parse_tsv(&bytes);
        assert!(result.regions.is_empty());
        assert_eq!(result.image_width, 0);
        assert_eq!(result.image_height, 0);
    }

    #[test]
    fn non_utf8_text_is_replaced_lossily_instead_of_aborting() {
        let mut bytes = document(&["5\t1\t1\t1\t1\t1\t10\t10\t90\t20\t95\tHELLO"]);
        bytes.push(0xFF);

        let result = parse_tsv(&bytes);
        assert_eq!(result.regions.len(), 1);
        assert!(result.regions[0].text.starts_with("HELLO"));
        assert!(result.regions[0].text.contains('\u{FFFD}'));
        assert_eq!(result.regions[0].bounding_box, (10, 10, 90, 20));
    }

    #[test]
    fn confidence_above_one_hundred_is_clamped() {
        let bytes = document(&["5\t1\t1\t1\t1\t1\t0\t0\t10\t10\t250\tOVER"]);

        let result = parse_tsv(&bytes);
        assert_eq!(result.regions.len(), 1);
        assert!(close(result.regions[0].confidence, 1.0));
    }

    #[test]
    fn missing_page_row_falls_back_to_the_word_extent() {
        let bytes = document(&["5\t1\t1\t1\t1\t1\t10\t20\t100\t18\t90\tTEXT"]);

        let result = parse_tsv(&bytes);
        assert_eq!(result.regions.len(), 1);
        assert_eq!(result.image_width, 110);
        assert_eq!(result.image_height, 38);
    }

    #[test]
    fn rows_are_grouped_per_line_not_per_block_or_page() {
        let bytes = document(&[
            "5\t1\t1\t1\t1\t1\t0\t0\t30\t10\t90\tONE",
            "5\t1\t1\t1\t2\t1\t0\t20\t30\t10\t90\tTWO",
            "5\t1\t2\t1\t1\t1\t0\t40\t30\t10\t90\tTHREE",
            "5\t2\t1\t1\t1\t1\t0\t60\t30\t10\t90\tFOUR",
        ]);

        let result = parse_tsv(&bytes);
        let texts: Vec<&str> = result
            .regions
            .iter()
            .map(|region| region.text.as_str())
            .collect();
        assert_eq!(texts, ["ONE", "TWO", "THREE", "FOUR"]);
    }
}
