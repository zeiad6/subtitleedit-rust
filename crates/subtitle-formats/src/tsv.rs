//! The C# TSV format family (`.tsv`) reader/writers.
//!
//! Two C# identifiers share the `.tsv` extension and a tab-separated layout:
//!
//! | C# identifier | cue shape |
//! |---|---|
//! | `Tsv1` | `number<TAB>start ms<TAB>end ms<TAB>text` |
//! | `Tsv2` | `start ms<TAB>end ms<TAB>text` |
//!
//! Both count a line as a cue when it starts with one (Tsv2) or two (Tsv1)
//! optionally quoted integer fields followed by tabs (`^"?\d+"?\t...`). The
//! header line is not a cue, and each format counts its own first line
//! leniently: a non-matching line at index 0 is ignored by `IsMine`.
//!
//! The C# registry lists `Tsv1` before `Tsv2`. Their line patterns overlap:
//! `Tsv2`'s looser two-field prefix also matches a `Tsv1` row (four fields),
//! while `Tsv1` rejects it, so `Tsv1` claims its own files and both claim
//! `Tsv2` files. The reader still decides by row shape once a format is chosen.
//!
//! `Tsv1` splits rows on every tab with empty entries removed and only accepts
//! rows that end up with exactly four fields, so a text containing a tab is
//! silently skipped - the C# behavior, preserved here. `Tsv2` splits into at
//! most three fields, so the text is the rest of the line and may contain tabs.
//! Quoted text left open at the end of a line continues on the next line with a
//! newline in between ("continuation" rows).
//!
//! # Documented differences
//!
//! - The C# regexes spell digits as `\d`, which matches non-ASCII decimal
//!   digits that .NET's `int.Parse` then rejects. This port matches ASCII
//!   digits only.
//! - The Rust `SubtitleFormat` trait has no error-count field. Each reader
//!   tracks the C# `_errorCount` locally for detection, and a load that finds
//!   no paragraphs returns [`FormatError::LoadFailed`] instead of an empty
//!   subtitle.
//! - The C# writer returns `sb.ToString().Trim()`; this port builds the same
//!   text with [`NEWLINE`] and trims the whole output.

use core::{Paragraph, Subtitle, TimeCode};

use crate::csv_family::{fix_quotes, parse_i32};
use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// Skip one `"?\d+"?` field and return the rest of the text.
fn skip_quoted_digits(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('"').unwrap_or(text);
    let bytes = rest.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == 0 {
        return None;
    }
    let rest = &rest[index..];
    Some(rest.strip_prefix('"').unwrap_or(rest))
}

/// The C# `Tsv1` line regex: `^"?\d+"?\t"?\d+"?\t"?\d+"?\t.*$`.
fn is_tsv1_line(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let Some(rest) = skip_quoted_digits(line) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\t') else {
        return false;
    };
    let Some(rest) = skip_quoted_digits(rest) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\t') else {
        return false;
    };
    let Some(rest) = skip_quoted_digits(rest) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\t') else {
        return false;
    };
    !rest.contains('\n')
}

/// The C# `Tsv2` line regex: `^"?\d+"?\t"?\d+"?\t.*$`.
fn is_tsv2_line(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let Some(rest) = skip_quoted_digits(line) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\t') else {
        return false;
    };
    let Some(rest) = skip_quoted_digits(rest) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\t') else {
        return false;
    };
    !rest.contains('\n')
}

/// Shared continuation handling for both TSV readers: append a physical
/// continuation line to the last paragraph while it is under 300 characters
/// and clear the flag once the line ends with a closing quote.
fn append_continuation(
    subtitle: &mut Subtitle,
    current: Option<usize>,
    line: &str,
    continuation: &mut bool,
) {
    if *continuation {
        if let Some(index) = current
            && subtitle.paragraphs[index].text.chars().count() < 300
        {
            let appended = format!(
                "{}{}{}",
                subtitle.paragraphs[index].text,
                NEWLINE,
                line.trim_end_matches('"')
            );
            subtitle.paragraphs[index].text = appended.trim().to_string();
        }
        *continuation = !line.trim_end().ends_with('"');
    }
}

/// Renumber every paragraph in reading order.
fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

// ---------------------------------------------------------------------------
// Tsv1
// ---------------------------------------------------------------------------

/// The C# `Tsv1`: `number<TAB>start ms<TAB>end ms<TAB>text`.
#[derive(Debug)]
pub struct Tsv1;

impl Tsv1 {
    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let mut continuation = false;
        let mut current: Option<usize> = None;
        for line in lines {
            if is_tsv1_line(line) {
                let parts: Vec<&str> = line.split('\t').filter(|part| !part.is_empty()).collect();
                if parts.len() == 4 {
                    let parsed = (|| {
                        let start = parse_i32(&fix_quotes(parts[1]))?;
                        let end = parse_i32(&fix_quotes(parts[2]))?;
                        let text = fix_quotes(parts[3]);
                        Some((start, end, text))
                    })();
                    match parsed {
                        Some((start, end, text)) => {
                            subtitle.paragraphs.push(Paragraph::new(
                                0,
                                text,
                                TimeCode::new(start as f64),
                                TimeCode::new(end as f64),
                            ));
                            current = Some(subtitle.paragraphs.len() - 1);
                            continuation = parts[3].starts_with('"') && !parts[3].ends_with('"');
                        }
                        None => errors += 1,
                    }
                }
            } else if continuation {
                append_continuation(subtitle, current, line, &mut continuation);
            } else {
                errors += 1;
            }
        }
        renumber(subtitle);
        errors
    }
}

impl SubtitleFormat for Tsv1 {
    fn extension(&self) -> &str {
        "tsv"
    }

    fn name(&self) -> &str {
        "Tsv1"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut fine = 0usize;
        let mut failed = 0usize;
        for (index, line) in lines.iter().enumerate() {
            if is_tsv1_line(line) {
                fine += 1;
            } else if index > 0 {
                failed += 1;
            }
        }
        fine > failed
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a {} cue",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output =
            String::from("Number\tStart time in milliseconds\tEnd time in milliseconds\tText");
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_milliseconds().round() as i64;
            let end = paragraph.end_time.total_milliseconds().round() as i64;
            let text = paragraph.text.replace(NEWLINE, " ");
            output.push_str(NEWLINE);
            output.push_str(&format!(
                "{}\t{}\t{}\t{}",
                paragraph.number, start, end, text
            ));
        }
        Ok(output.trim().to_string())
    }
}

// ---------------------------------------------------------------------------
// Tsv2
// ---------------------------------------------------------------------------

/// The C# `Tsv2`: `start ms<TAB>end ms<TAB>text`.
#[derive(Debug)]
pub struct Tsv2;

impl Tsv2 {
    fn load_errors(&self, subtitle: &mut Subtitle, lines: &[String]) -> usize {
        let mut errors = 0usize;
        let mut continuation = false;
        let mut current: Option<usize> = None;
        for line in lines {
            if is_tsv2_line(line) {
                let parts: Vec<&str> = line.splitn(3, '\t').collect();
                if parts.len() == 3 {
                    let parsed = (|| {
                        let start = parse_i32(&fix_quotes(parts[0]))?;
                        let end = parse_i32(&fix_quotes(parts[1]))?;
                        let text = fix_quotes(parts[2]);
                        Some((start, end, text))
                    })();
                    match parsed {
                        Some((start, end, text)) => {
                            subtitle.paragraphs.push(Paragraph::new(
                                0,
                                text,
                                TimeCode::new(start as f64),
                                TimeCode::new(end as f64),
                            ));
                            current = Some(subtitle.paragraphs.len() - 1);
                            continuation = parts[2].starts_with('"') && !parts[2].ends_with('"');
                        }
                        None => errors += 1,
                    }
                }
            } else if continuation {
                append_continuation(subtitle, current, line, &mut continuation);
            } else {
                errors += 1;
            }
        }
        renumber(subtitle);
        errors
    }
}

impl SubtitleFormat for Tsv2 {
    fn extension(&self) -> &str {
        "tsv"
    }

    fn name(&self) -> &str {
        "Tsv2"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let mut fine = 0usize;
        let mut failed = 0usize;
        for (index, line) in lines.iter().enumerate() {
            if is_tsv2_line(line) {
                fine += 1;
            } else if index > 0 {
                failed += 1;
            }
        }
        fine > failed
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let errors = self.load_errors(subtitle, lines);
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "{errors} lines were not a {} cue",
                self.name()
            )));
        }
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut output = String::from("Start time in milliseconds\tEnd time in milliseconds\tText");
        for paragraph in &subtitle.paragraphs {
            let start = paragraph.start_time.total_milliseconds().round() as i64;
            let end = paragraph.end_time.total_milliseconds().round() as i64;
            let text = paragraph.text.replace(NEWLINE, " ").replace('\t', " ");
            output.push_str(NEWLINE);
            output.push_str(&format!("{}\t{}\t{}", start, end, text));
        }
        Ok(output.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::split_lines;

    fn lines(text: &str) -> Vec<String> {
        split_lines(text)
    }

    fn cue(number: i32, text: &str, start_ms: f64, end_ms: f64) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start_ms), TimeCode::new(end_ms))
    }

    fn subtitle(paragraphs: Vec<Paragraph>) -> Subtitle {
        Subtitle::new(paragraphs)
    }

    fn load(format: &dyn SubtitleFormat, text: &str) -> Subtitle {
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(text), "test.tsv")
            .expect("load should succeed");
        subtitle
    }

    fn roundtrip(format: &dyn SubtitleFormat, source: &Subtitle) -> Subtitle {
        let text = format.to_text(source, "title".to_string()).expect("write");
        load(format, &text)
    }

    #[test]
    fn identifiers_match_the_csharp_formats() {
        assert_eq!(Tsv1.name(), "Tsv1");
        assert_eq!(Tsv1.extension(), "tsv");
        assert_eq!(Tsv2.name(), "Tsv2");
        assert_eq!(Tsv2.extension(), "tsv");
    }

    #[test]
    fn tsv1_detects_rows_and_rejects_other_text() {
        let tsv = lines(
            "Number\tStart time in milliseconds\tEnd time in milliseconds\tText\n1\t0\t1000\tHello",
        );
        assert!(Tsv1.is_mine(&tsv, "test.tsv"));
        // The header at index 0 is ignored when it does not match.
        assert!(!Tsv1.is_mine(&lines("Hello world\nJust some text"), "test.tsv"));
        assert!(!Tsv1.is_mine(&lines("1\t0\t1000\tHello\nnot a row"), "test.tsv"));
        // Quoted numeric fields are accepted.
        assert!(Tsv1.is_mine(&lines("\"1\"\t\"0\"\t\"1000\"\tHello"), "test.tsv"));
        // Tsv2 rows have only three fields and are not Tsv1.
        assert!(!Tsv1.is_mine(&lines("0\t1000\tHello\n1000\t2000\tWorld"), "test.tsv"));
    }

    #[test]
    fn tsv2_detects_rows_and_rejects_other_text() {
        let tsv =
            lines("Start time in milliseconds\tEnd time in milliseconds\tText\n0\t1000\tHello");
        assert!(Tsv2.is_mine(&tsv, "test.tsv"));
        assert!(!Tsv2.is_mine(&lines("Hello world\nJust some text"), "test.tsv"));
        assert!(Tsv2.is_mine(&lines("\"0\"\t\"1000\"\tHello"), "test.tsv"));
        // A non-matching line after a matching one is a failure, but more
        // matching lines still win (fine > failed).
        assert!(Tsv2.is_mine(&lines("0\t1000\tA\n1000\t2000\tB\nnot a row"), "test.tsv"));
    }

    #[test]
    fn tsv1_parses_realistic_input_and_writes_it_back() {
        let source = lines(
            "Number\tStart time in milliseconds\tEnd time in milliseconds\tText\n\
             1\t1000\t2000\tFirst line\n\
             2\t2500\t3000\tSecond line",
        );
        let mut parsed = Subtitle::empty();
        Tsv1.load_subtitle(&mut parsed, &source, "test.tsv")
            .expect("load");
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].number, 1);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert_eq!(parsed.paragraphs[0].text, "First line");
        assert_eq!(parsed.paragraphs[1].number, 2);
        assert_eq!(parsed.paragraphs[1].text, "Second line");

        let output = Tsv1.to_text(&parsed, "title".to_string()).expect("write");
        assert_eq!(
            output,
            "Number\tStart time in milliseconds\tEnd time in milliseconds\tText\n\
             1\t1000\t2000\tFirst line\n\
             2\t2500\t3000\tSecond line"
        );
    }

    #[test]
    fn tsv1_roundtrip_keeps_cues_and_quotes() {
        let source = subtitle(vec![
            cue(7, "He said \"go\" and left", 1000.0, 2000.0),
            cue(9, "Next cue", 2500.0, 3000.0),
        ]);
        let result = roundtrip(&Tsv1, &source);
        assert_eq!(result.paragraphs.len(), 2);
        // The writer emits p.Number, but the loader renumbers in reading order.
        assert_eq!(result.paragraphs[0].number, 1);
        assert_eq!(result.paragraphs[0].text, "He said \"go\" and left");
        assert_eq!(result.paragraphs[1].number, 2);
        assert_eq!(result.paragraphs[1].text, "Next cue");

        let written = Tsv1.to_text(&source, "title".to_string()).expect("write");
        assert!(written.contains("\n7\t1000\t2000\tHe said \"go\" and left"));
    }

    #[test]
    fn tsv1_newlines_become_spaces_and_tabs_drop_the_row() {
        let source = subtitle(vec![
            cue(1, "Line one\nLine two", 0.0, 1000.0),
            cue(2, "Has\ttab", 1000.0, 2000.0),
        ]);
        let written = Tsv1.to_text(&source, "title".to_string()).expect("write");
        assert!(written.contains("1\t0\t1000\tLine one Line two"));
        // Tsv1 splits on every tab with empty entries removed and requires
        // exactly four fields, so the row whose text holds a tab is skipped.
        let loaded = load(&Tsv1, &written);
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "Line one Line two");
    }

    #[test]
    fn tsv1_continuation_row_is_appended_to_quoted_text() {
        let input = "Number\tStart time\tEnd time\tText\n\
1\t0\t1000\t\"first line\n\
second line\"\n\
2\t1000\t2000\tplain";
        let loaded = load(&Tsv1, input);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "first line\nsecond line");
        assert_eq!(loaded.paragraphs[1].text, "plain");
    }

    #[test]
    fn tsv1_fix_quotes_handles_quoted_numbers_and_doubled_quotes() {
        let input = "\"1\"\t\"0\"\t\"1500\"\t\"say \"\"hi\"\"\"";
        let loaded = load(&Tsv1, input);
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 1500.0);
        assert_eq!(loaded.paragraphs[0].text, "say \"hi\"");
    }

    #[test]
    fn tsv1_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = Tsv1
            .load_subtitle(&mut subtitle, &lines("not a tsv file at all"), "test.tsv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));
        assert!(subtitle.paragraphs.is_empty());

        // A matching row whose number overflows i32 is an error, not a cue.
        let mut subtitle = Subtitle::empty();
        let error = Tsv1
            .load_subtitle(&mut subtitle, &lines("1\t0\t99999999999\ttext"), "test.tsv")
            .expect_err("must fail");
        match error {
            FormatError::LoadFailed(message) => assert!(message.contains('1')),
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(subtitle.paragraphs.is_empty());
    }

    #[test]
    fn tsv2_parses_realistic_input_and_writes_it_back() {
        let source = lines(
            "Start time in milliseconds\tEnd time in milliseconds\tText\n\
             0\t1000\tHello\n\
             1000\t2500\tWorld",
        );
        let mut parsed = Subtitle::empty();
        Tsv2.load_subtitle(&mut parsed, &source, "test.tsv")
            .expect("load");
        assert_eq!(parsed.paragraphs.len(), 2);
        assert_eq!(parsed.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(parsed.paragraphs[0].end_time.total_milliseconds(), 1000.0);
        assert_eq!(parsed.paragraphs[0].text, "Hello");
        assert_eq!(parsed.paragraphs[1].text, "World");
        assert_eq!(parsed.paragraphs[1].number, 2);

        let output = Tsv2.to_text(&parsed, "title".to_string()).expect("write");
        assert_eq!(
            output,
            "Start time in milliseconds\tEnd time in milliseconds\tText\n\
             0\t1000\tHello\n\
             1000\t2500\tWorld"
        );
    }

    #[test]
    fn tsv2_tab_in_text_does_not_drop_the_cue() {
        let source = subtitle(vec![
            cue(1, "Yes\tNo", 0.0, 1000.0),
            cue(2, "", 1000.0, 2000.0),
            cue(3, "last", 2000.0, 3000.0),
        ]);
        let written = Tsv2.to_text(&source, "title".to_string()).expect("write");
        // The writer turns a tab in the text into a space.
        assert!(written.contains("0\t1000\tYes No"));
        let loaded = load(&Tsv2, &written);
        assert_eq!(loaded.paragraphs.len(), 3);
        assert_eq!(loaded.paragraphs[0].text, "Yes No");
        assert_eq!(loaded.paragraphs[1].text, "");
        assert_eq!(loaded.paragraphs[2].text, "last");

        // A hand-written file may still hold a tab in the text: Tsv2 splits
        // into at most three fields, so the rest of the line is the text.
        let hand_written = load(&Tsv2, "0\t1000\tYes\tNo");
        assert_eq!(hand_written.paragraphs.len(), 1);
        assert_eq!(hand_written.paragraphs[0].text, "Yes\tNo");
    }

    #[test]
    fn tsv2_text_with_quotes_and_multiline_roundtrip() {
        let source = subtitle(vec![cue(1, "He said \"go\"\nand left", 0.0, 1234.0)]);
        let written = Tsv2.to_text(&source, "title".to_string()).expect("write");
        assert_eq!(
            written,
            "Start time in milliseconds\tEnd time in milliseconds\tText\n\
             0\t1234\tHe said \"go\" and left"
        );
        let loaded = load(&Tsv2, &written);
        assert_eq!(loaded.paragraphs.len(), 1);
        assert_eq!(loaded.paragraphs[0].text, "He said \"go\" and left");
        assert_eq!(loaded.paragraphs[0].end_time.total_milliseconds(), 1234.0);
    }

    #[test]
    fn tsv2_continuation_and_fix_quotes() {
        // The text field must end mid-quote for the next physical line to
        // continue it: a field that ends with a closing quote (as the C#
        // `EndsWith('"')` check sees) leaves continuation off, and the next
        // line counts as an error instead.
        let input = "Start time\tEnd time\tText\n\
\"0\"\t\"1000\"\t\"say \"\"hi\n\
part two\"\n\
1000\t2000\t\"done\"";
        let loaded = load(&Tsv2, input);
        assert_eq!(loaded.paragraphs.len(), 2);
        assert_eq!(loaded.paragraphs[0].text, "say \"hi\npart two");
        assert_eq!(loaded.paragraphs[1].text, "done");
    }

    #[test]
    fn tsv2_malformed_input_returns_load_failed() {
        let mut subtitle = Subtitle::empty();
        let error = Tsv2
            .load_subtitle(&mut subtitle, &lines("only text"), "test.tsv")
            .expect_err("must fail");
        assert!(matches!(error, FormatError::LoadFailed(_)));

        // A non-numeric first field does not match the line regex, so it is
        // counted as an error rather than parsed.
        let mut subtitle = Subtitle::empty();
        let error = Tsv2
            .load_subtitle(&mut subtitle, &lines("abc\t1000\ttext"), "test.tsv")
            .expect_err("must fail");
        match error {
            FormatError::LoadFailed(message) => assert!(message.contains('1')),
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(subtitle.paragraphs.is_empty());
        // A three-field line is still not a four-field Tsv1 row.
        assert!(!Tsv1.is_mine(&lines("abc\t1000\ttext"), "test.tsv"));
    }

    #[test]
    fn tsv1_does_not_claim_tsv2_rows_but_tsv2_accepts_tsv1_rows() {
        // The C# Tsv2 regex only pins two leading integer fields and a tab,
        // so it also matches a Tsv1 row; Tsv1 requires four fields.
        let tsv1_rows = lines("1\t0\t1000\tHello\n2\t1000\t2000\tWorld");
        assert!(Tsv1.is_mine(&tsv1_rows, "test.tsv"));
        assert!(Tsv2.is_mine(&tsv1_rows, "test.tsv"));
    }

    #[test]
    fn writers_round_away_from_zero_and_trim_the_whole_output() {
        let source = subtitle(vec![cue(1, "x", 1000.5, 2000.5)]);
        let output = Tsv1.to_text(&source, "title".to_string()).expect("write");
        assert!(output.ends_with("1\t1001\t2001\tx"), "got: {output}");
        let output = Tsv2.to_text(&source, "title".to_string()).expect("write");
        assert!(output.ends_with("1001\t2001\tx"), "got: {output}");
    }
}
