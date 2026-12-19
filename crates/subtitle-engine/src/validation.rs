//! Timing and text checks over a subtitle document.
//!
//! The rules mirror the defaults of the C# application's rule profile: 25
//! characters per second, 43 characters per line, two lines, a one-second
//! minimum display time and an eight-second maximum. Nothing here changes the
//! subtitle: the repairs for these findings live in [`crate::repair`].
//!
//! The character counters port every strategy the C# `TextLengthCalculator`
//! offers, including the CJK fractional weights and the Arabic-diacritic
//! variants. A strategy is selected by the editor and used for both line
//! length and reading speed, with the two "cps only" strategies measuring the
//! line with the full count as the C# calculators do.
//!
//! Documented limits:
//!
//! - ASSA brace comments are only removed when the caller says the document is
//!   ASSA/SSA, because a brace block is real text in the other formats;
//! - the desktop shell edits the thresholds and the counting strategy, and its
//!   checks panel can hand the findings to [`crate::repair`], which applies
//!   them as one undo step.

use std::borrow::Cow;
use std::collections::HashMap;

use core::Subtitle;
use subtitle_formats::text::{remove_ssa_tags, strip_html_tags};
use unicode_segmentation::UnicodeSegmentation;

/// How a visible character is counted toward line length and reading speed.
///
/// The names match the C# `TextLengthCalculator` classes, so a stored setting
/// can be read by either edition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharacterCountStrategy {
    /// Count every visible character, including spaces.
    #[default]
    All,
    /// Count every visible character except spaces for reading speed; count all
    /// characters for line length.
    NoSpaceCpsOnly,
    /// Count every visible character except spaces.
    NoSpace,
    /// Weight CJK characters as one and other characters as half.
    Cjk,
    /// Weight CJK characters as one, other characters as half, and skip spaces.
    CjkNoSpace,
    /// Count combining marks separately, showing a text's composition length.
    IncludeCompositionCharacters,
    /// Count combining marks separately and skip spaces.
    IncludeCompositionCharactersNoSpace,
    /// Count neither spaces nor punctuation.
    NoSpaceOrPunctuation,
    /// Count neither spaces nor punctuation for reading speed; count all
    /// characters for line length.
    NoSpaceOrPunctuationCpsOnly,
    /// Ignore Arabic diacritics (U+064B through U+0653).
    IgnoreArabicDiacritics,
    /// Ignore Arabic diacritics and spaces.
    IgnoreArabicDiacriticsNoSpace,
}

impl CharacterCountStrategy {
    /// Every strategy, in the C# factory's order.
    pub const ALL: [Self; 11] = [
        Self::All,
        Self::NoSpaceCpsOnly,
        Self::NoSpace,
        Self::Cjk,
        Self::CjkNoSpace,
        Self::IncludeCompositionCharacters,
        Self::IncludeCompositionCharactersNoSpace,
        Self::NoSpaceOrPunctuation,
        Self::NoSpaceOrPunctuationCpsOnly,
        Self::IgnoreArabicDiacritics,
        Self::IgnoreArabicDiacriticsNoSpace,
    ];

    /// The C# class name, which is the value stored in preferences.
    pub const fn name(self) -> &'static str {
        match self {
            Self::All => "CalcAll",
            Self::NoSpaceCpsOnly => "CalcNoSpaceCpsOnly",
            Self::NoSpace => "CalcNoSpace",
            Self::Cjk => "CalcCjk",
            Self::CjkNoSpace => "CalcCjkNoSpace",
            Self::IncludeCompositionCharacters => "CalcIncludeCompositionCharacters",
            Self::IncludeCompositionCharactersNoSpace => "CalcIncludeCompositionCharactersNotSpace",
            Self::NoSpaceOrPunctuation => "CalcNoSpaceOrPunctuation",
            Self::NoSpaceOrPunctuationCpsOnly => "CalcNoSpaceOrPunctuationCpsOnly",
            Self::IgnoreArabicDiacritics => "CalcIgnoreArabicDiacritics",
            Self::IgnoreArabicDiacriticsNoSpace => "CalcIgnoreArabicDiacriticsNoSpace",
        }
    }

    /// A short label for the preferences panel.
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All characters",
            Self::NoSpaceCpsOnly => "No spaces (CPS only)",
            Self::NoSpace => "No spaces",
            Self::Cjk => "CJK weighted",
            Self::CjkNoSpace => "CJK weighted, no spaces",
            Self::IncludeCompositionCharacters => "Include combining marks",
            Self::IncludeCompositionCharactersNoSpace => "Combining marks, no spaces",
            Self::NoSpaceOrPunctuation => "No spaces or punctuation",
            Self::NoSpaceOrPunctuationCpsOnly => "No spaces/punctuation (CPS only)",
            Self::IgnoreArabicDiacritics => "Ignore Arabic diacritics",
            Self::IgnoreArabicDiacriticsNoSpace => "Arabic diacritics, no spaces",
        }
    }

    /// Parse a stored C# class name or a label, falling back to [`Self::All`].
    pub fn from_name(name: &str) -> Self {
        let trimmed = name.trim();
        Self::ALL
            .into_iter()
            .find(|strategy| strategy.name() == trimmed || strategy.label() == trimmed)
            .unwrap_or_default()
    }

    /// The next strategy, for a cycling control.
    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|strategy| *strategy == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    /// Count the text this strategy sees, after tags are removed.
    ///
    /// `for_cps` selects the reading-speed count for the two strategies that
    /// measure line length differently.
    pub fn count(self, text: &str, for_cps: bool) -> f64 {
        self.count_visible(&visible_text(text, false), for_cps)
    }

    /// Count already tag-free text. Used by validation after one tag pass.
    pub fn count_visible(self, text: &str, for_cps: bool) -> f64 {
        match self {
            Self::All => count_all(text, false),
            Self::NoSpaceCpsOnly => {
                if for_cps {
                    count_all(text, true)
                } else {
                    count_all(text, false)
                }
            }
            Self::NoSpace => count_all(text, true),
            Self::Cjk => count_cjk(text, false, true),
            Self::CjkNoSpace => count_cjk(text, true, false),
            Self::IncludeCompositionCharacters => count_composition(text, false),
            Self::IncludeCompositionCharactersNoSpace => count_composition(text, true),
            Self::NoSpaceOrPunctuation => count_no_space_or_punctuation(text),
            Self::NoSpaceOrPunctuationCpsOnly => {
                if for_cps {
                    count_no_space_or_punctuation(text)
                } else {
                    count_all(text, false)
                }
            }
            Self::IgnoreArabicDiacritics => count_arabic_diacritics(text, false),
            Self::IgnoreArabicDiacriticsNoSpace => count_arabic_diacritics(text, true),
        }
    }
}

/// The thresholds a document is checked against.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationRules {
    /// The most characters a viewer should read per second.
    pub max_characters_per_second: f64,
    /// The most counted characters one line should hold.
    pub max_line_length: f64,
    /// The most lines one cue should hold.
    pub max_lines: usize,
    /// The shortest acceptable display time, in milliseconds.
    pub min_duration_ms: f64,
    /// The longest acceptable display time, in milliseconds.
    pub max_duration_ms: f64,
    /// The smallest acceptable gap between neighbouring cues, in milliseconds.
    ///
    /// Defaults to the C# profile's 24 ms (`GeneralSettings`
    /// `MinimumMillisecondsBetweenLines`), which is also the silence a cue
    /// boundary should leave a viewer.
    pub min_gap_ms: f64,
    /// How characters are counted for line length and reading speed.
    pub character_count: CharacterCountStrategy,
    /// Whether `{brace blocks}` are ASSA comments rather than text.
    pub ignore_assa_comment_blocks: bool,
}

impl Default for ValidationRules {
    fn default() -> Self {
        Self {
            max_characters_per_second: 25.0,
            max_line_length: 43.0,
            max_lines: 2,
            min_duration_ms: 1_000.0,
            max_duration_ms: 8_000.0,
            min_gap_ms: 24.0,
            character_count: CharacterCountStrategy::All,
            ignore_assa_comment_blocks: false,
        }
    }
}

/// How serious one finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationSeverity {
    /// A timing conflict or a cue that cannot be displayed as written.
    Error,
    /// A quality rule that the editor reports but does not block.
    Warning,
}

/// What one finding is about.
#[derive(Clone, Debug, PartialEq)]
pub enum ValidationIssueKind {
    /// The cue has no visible text after tags are removed.
    EmptyText,
    /// The end time is before the start time.
    NegativeDuration { milliseconds: f64 },
    /// The cue is shorter than the configured minimum.
    TooShort { milliseconds: f64, minimum: f64 },
    /// The cue is longer than the configured maximum.
    TooLong { milliseconds: f64, maximum: f64 },
    /// The cue starts before the previous cue ends.
    Overlap { milliseconds: f64 },
    /// The cue starts too soon after the previous cue ends.
    GapTooSmall { milliseconds: f64, minimum: f64 },
    /// The cue has more lines than the configured maximum.
    TooManyLines { lines: usize, maximum: usize },
    /// One line has more counted characters than the configured maximum.
    LineTooLong {
        line: usize,
        length: f64,
        maximum: f64,
    },
    /// The reading speed is above the configured maximum.
    ReadingSpeed {
        characters_per_second: f64,
        maximum: f64,
    },
    /// The visible text repeats an earlier cue.
    DuplicateText { earlier_number: i32 },
}

impl ValidationIssueKind {
    /// The severity this kind always carries.
    pub const fn severity(&self) -> ValidationSeverity {
        match self {
            Self::NegativeDuration { .. } | Self::Overlap { .. } => ValidationSeverity::Error,
            Self::EmptyText
            | Self::TooShort { .. }
            | Self::TooLong { .. }
            | Self::GapTooSmall { .. }
            | Self::TooManyLines { .. }
            | Self::LineTooLong { .. }
            | Self::ReadingSpeed { .. }
            | Self::DuplicateText { .. } => ValidationSeverity::Warning,
        }
    }
}

/// One finding, tied to the cue that produced it.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationIssue {
    /// Zero-based index into [`Subtitle::paragraphs`].
    pub paragraph_index: usize,
    /// The cue's own number, which is what the user sees.
    pub paragraph_number: i32,
    /// What is wrong.
    pub kind: ValidationIssueKind,
}

impl ValidationIssue {
    /// The severity of this finding.
    pub const fn severity(&self) -> ValidationSeverity {
        self.kind.severity()
    }

    /// A sentence a user can read, without a UI toolkit.
    pub fn message(&self) -> String {
        let number = self.paragraph_number;
        match &self.kind {
            ValidationIssueKind::EmptyText => format!("Cue {number} has no visible text"),
            ValidationIssueKind::NegativeDuration { milliseconds } => {
                format!("Cue {number} ends {milliseconds:.0} ms before it starts")
            }
            ValidationIssueKind::TooShort {
                milliseconds,
                minimum,
            } => format!("Cue {number} is {milliseconds:.0} ms long (minimum {minimum:.0} ms)"),
            ValidationIssueKind::TooLong {
                milliseconds,
                maximum,
            } => format!("Cue {number} is {milliseconds:.0} ms long (maximum {maximum:.0} ms)"),
            ValidationIssueKind::Overlap { milliseconds } => {
                format!("Cue {number} overlaps the previous cue by {milliseconds:.0} ms")
            }
            ValidationIssueKind::GapTooSmall {
                milliseconds,
                minimum,
            } => format!(
                "Cue {number} starts {milliseconds:.0} ms after the previous cue (minimum gap {minimum:.0} ms)"
            ),
            ValidationIssueKind::TooManyLines { lines, maximum } => {
                format!("Cue {number} has {lines} lines (maximum {maximum})")
            }
            ValidationIssueKind::LineTooLong {
                line,
                length,
                maximum,
            } => format!(
                "Cue {number} line {line} has {} characters (maximum {})",
                format_count(*length),
                format_count(*maximum)
            ),
            ValidationIssueKind::ReadingSpeed {
                characters_per_second,
                maximum,
            } => format!(
                "Cue {number} reads at {characters_per_second:.1} characters per second (maximum {maximum:.1})"
            ),
            ValidationIssueKind::DuplicateText { earlier_number } => {
                format!("Cue {number} repeats the text of cue {earlier_number}")
            }
        }
    }
}

/// The spacing findings for every cue, keyed by paragraph index.
///
/// The C# profile compares neighbouring paragraphs in list order, which is
/// start-time order for every document its loaders produce. A hand-edited or
/// malformed file can be out of order, and a viewer still sees the overlap, so
/// the comparison walks a stable sort by start time and reports against the
/// later cue. A document that is already in order gets exactly the findings the
/// list-order walk produced, so nothing that used to be quiet becomes loud.
///
/// Documents from the loaders are already in start-time order, so the sort is
/// skipped when the spans are already sorted by `(start, index)`. That walk is
/// identical to sorting first, so validation output is unchanged, and the
/// common case avoids both the `O(n log n)` sort and its allocation.
fn spacing_findings(subtitle: &Subtitle, rules: &ValidationRules) -> Vec<Vec<ValidationIssueKind>> {
    let spans: Vec<(f64, f64, usize, i32)> = subtitle
        .paragraphs
        .iter()
        .enumerate()
        .filter(|(_, paragraph)| !paragraph.is_comment)
        .map(|(index, paragraph)| {
            (
                paragraph.start_time.total_milliseconds(),
                paragraph.end_time.total_milliseconds(),
                index,
                paragraph.number,
            )
        })
        .collect();
    compute_spacing_findings(&spans, rules.min_gap_ms, subtitle.paragraphs.len())
}

/// Compute the spacing findings from already-collected spans.
///
/// When `spans` is already in `(start, index)` order it is walked directly;
/// otherwise it is sorted into that order first. Both paths produce identical
/// findings because the sort is a stable order by `(start, index)`.
fn compute_spacing_findings(
    spans: &[(f64, f64, usize, i32)],
    min_gap_ms: f64,
    paragraph_count: usize,
) -> Vec<Vec<ValidationIssueKind>> {
    let mut per_paragraph: Vec<Vec<ValidationIssueKind>> = vec![Vec::new(); paragraph_count];

    // The same comparator the sort uses, so "already sorted" here means exactly
    // the order the sort would produce — skipping it cannot change output.
    let already_sorted = spans
        .windows(2)
        .all(|pair| match pair[0].0.total_cmp(&pair[1].0) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Greater => false,
            std::cmp::Ordering::Equal => pair[0].2 <= pair[1].2,
        });

    let walk: Cow<[(f64, f64, usize, i32)]> = if already_sorted {
        Cow::Borrowed(spans)
    } else {
        let mut ordered: Vec<(f64, f64, usize, i32)> = spans.to_vec();
        ordered.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        Cow::Owned(ordered)
    };

    let mut previous_end: Option<f64> = None;
    for &(start, end, index, _number) in walk.as_ref() {
        if let Some(previous_end) = previous_end {
            if start < previous_end {
                per_paragraph[index].push(ValidationIssueKind::Overlap {
                    milliseconds: previous_end - start,
                });
            } else if start - previous_end < min_gap_ms {
                per_paragraph[index].push(ValidationIssueKind::GapTooSmall {
                    milliseconds: start - previous_end,
                    minimum: min_gap_ms,
                });
            }
        }
        previous_end = Some(end);
    }
    per_paragraph
}

/// Check a subtitle against the default rules.
pub fn validate(subtitle: &Subtitle) -> Vec<ValidationIssue> {
    validate_with(subtitle, &ValidationRules::default())
}

/// Check a subtitle against explicit rules.
///
/// Findings are ordered by paragraph, then by the order the checks run:
/// duration, spacing, emptiness, line shape, reading speed and duplication.
pub fn validate_with(subtitle: &Subtitle, rules: &ValidationRules) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let mut first_text: HashMap<String, i32> = HashMap::new();
    let spacing = spacing_findings(subtitle, rules);

    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        if paragraph.is_comment {
            continue;
        }
        let number = paragraph.number;
        let start = paragraph.start_time.total_milliseconds();
        let end = paragraph.end_time.total_milliseconds();
        let duration = end - start;

        issues.extend(
            duration_findings(duration, rules)
                .into_iter()
                .map(|kind| issue(index, number, kind)),
        );
        for kind in &spacing[index] {
            issues.push(issue(index, number, kind.clone()));
        }

        let text = visible_text(&paragraph.text, rules.ignore_assa_comment_blocks);
        issues.extend(
            content_findings(text, duration, rules, number, &mut first_text)
                .into_iter()
                .map(|kind| issue(index, number, kind)),
        );
    }

    issues
}

/// The duration findings for one cue.
fn duration_findings(duration: f64, rules: &ValidationRules) -> Vec<ValidationIssueKind> {
    let mut findings = Vec::new();
    if duration < 0.0 {
        findings.push(ValidationIssueKind::NegativeDuration {
            milliseconds: -duration,
        });
    } else {
        if duration < rules.min_duration_ms {
            findings.push(ValidationIssueKind::TooShort {
                milliseconds: duration,
                minimum: rules.min_duration_ms,
            });
        }
        if duration > rules.max_duration_ms {
            findings.push(ValidationIssueKind::TooLong {
                milliseconds: duration,
                maximum: rules.max_duration_ms,
            });
        }
    }
    findings
}

/// The line-shape findings for one cue.
fn line_findings(text: &str, rules: &ValidationRules) -> Vec<ValidationIssueKind> {
    let mut findings = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > rules.max_lines {
        findings.push(ValidationIssueKind::TooManyLines {
            lines: lines.len(),
            maximum: rules.max_lines,
        });
    }
    for (line_index, line) in lines.iter().enumerate() {
        let length = rules.character_count.count_visible(line, false);
        if length > rules.max_line_length {
            findings.push(ValidationIssueKind::LineTooLong {
                line: line_index + 1,
                length,
                maximum: rules.max_line_length,
            });
        }
    }
    findings
}

/// The text, reading-speed and duplication findings for one cue.
fn content_findings(
    text: String,
    duration: f64,
    rules: &ValidationRules,
    number: i32,
    first_text: &mut HashMap<String, i32>,
) -> Vec<ValidationIssueKind> {
    let mut findings = Vec::new();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        findings.push(ValidationIssueKind::EmptyText);
        return findings;
    }

    findings.extend(line_findings(&text, rules));
    if duration > 0.0 {
        let characters = rules.character_count.count_visible(trimmed, true);
        let characters_per_second = characters / (duration / 1_000.0);
        if characters_per_second > rules.max_characters_per_second {
            findings.push(ValidationIssueKind::ReadingSpeed {
                characters_per_second,
                maximum: rules.max_characters_per_second,
            });
        }
    }

    let key = trimmed.to_string();
    if let Some(earlier_number) = first_text.get(&key) {
        findings.push(ValidationIssueKind::DuplicateText {
            earlier_number: *earlier_number,
        });
    } else {
        first_text.insert(key, number);
    }
    findings
}

fn issue(index: usize, number: i32, kind: ValidationIssueKind) -> ValidationIssue {
    ValidationIssue {
        paragraph_index: index,
        paragraph_number: number,
        kind,
    }
}

/// The visible text of a cue: SSA override blocks and HTML tags removed,
/// `\N`/`\h` normalized.
///
/// A literal `{hello}` is text in a non-ASSA document. When the document is
/// ASSA/SSA and `ignore_assa_comment_blocks` is set, brace blocks are comments
/// and disappear, matching the C# counter.
pub(crate) fn visible_text(text: &str, ignore_assa_comment_blocks: bool) -> String {
    strip_html_tags(&remove_ssa_tags(text, false, ignore_assa_comment_blocks))
}

/// Format a possibly fractional count without a trailing `.0`.
fn format_count(value: f64) -> String {
    if (value.fract()).abs() < f64::EPSILON {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// A character that no counter should count: controls, zero-width and BiDi
/// controls. This is the C# list.
fn is_ignored_char(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{200B}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

fn is_arabic_diacritic(character: char) -> bool {
    ('\u{064B}'..='\u{0653}').contains(&character)
}

fn single_char(element: &str) -> Option<char> {
    let mut characters = element.chars();
    let first = characters.next()?;
    if characters.next().is_some() {
        None
    } else {
        Some(first)
    }
}

/// `CalcAll` and `CalcNoSpace`: one per text element, optionally skipping the
/// ASCII space. CRLF is not counted because a cue has no visible line break
/// character.
fn count_all(text: &str, skip_space: bool) -> f64 {
    let mut length = 0.0;
    for element in text.graphemes(true) {
        if element == "\r\n" {
            continue;
        }
        if let Some(character) = single_char(element) {
            if !is_ignored_char(character) && !(skip_space && character == ' ') {
                length += 1.0;
            }
        } else {
            length += 1.0;
        }
    }
    length
}

/// Arabic-diacritic variants: a standalone haraka is invisible to the count,
/// while a letter carrying one is still one text element.
fn count_arabic_diacritics(text: &str, skip_space: bool) -> f64 {
    let mut length = 0.0;
    for element in text.graphemes(true) {
        if let Some(character) = single_char(element) {
            if !is_ignored_char(character)
                && !is_arabic_diacritic(character)
                && !(skip_space && character == ' ')
            {
                length += 1.0;
            }
        } else {
            length += 1.0;
        }
    }
    length
}

/// Composition variants: a multi-character grapheme contributes its length in
/// UTF-16 code units, which is what the C# `StringInfo` element exposes.
///
/// A standalone Arabic diacritic is explicitly not counted, matching the C#
/// composition calculators; a diacritic attached to its letter is still part
/// of the two-unit cluster and counts through it.
fn count_composition(text: &str, skip_space: bool) -> f64 {
    let mut length = 0.0;
    for element in text.graphemes(true) {
        if let Some(character) = single_char(element) {
            if !is_ignored_char(character)
                && !is_arabic_diacritic(character)
                && !(skip_space && character == ' ')
            {
                length += 1.0;
            }
        } else {
            length += element.encode_utf16().count() as f64;
        }
    }
    length
}

/// The punctuation the C# no-space-or-punctuation counter drops.
fn is_counted_without_punctuation(character: char) -> bool {
    !is_ignored_char(character)
        && !matches!(
            character,
            ' ' | '\t'
                | '\u{02F8}'
                | '\u{FF1A}'
                | '\u{FE13}'
                | '\u{2043}'
                | '\u{2010}'
                | '\u{2012}'
                | '\u{2013}'
                | '-'
                | '\''
                | '"'
                | ':'
                | '('
                | ')'
                | '{'
                | '}'
                | '['
                | ']'
                | '…'
                | ','
                | '.'
                | '!'
                | '?'
                | '¡'
                | '¿'
        )
}

fn count_no_space_or_punctuation(text: &str) -> f64 {
    let mut length = 0.0;
    for element in text.graphemes(true) {
        if let Some(character) = single_char(element) {
            if is_counted_without_punctuation(character) {
                length += 1.0;
            }
        } else {
            length += 1.0;
        }
    }
    length
}

const JAPANESE_HALF_WIDTH: &str = "｡｢｣､･ｦｧｨｩｪｫｬｭｮｯｰｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾖﾗﾘﾙﾚﾛﾜﾝﾞﾟ";
const JAPANESE_FULL_WIDTH: &str = "ぁあぃいぅうぇえぉおァアィイゥウェエォオㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹ一二三四五六七八九十学校日本、。・「」々〆〇";
const CHINESE_FULL_WIDTH_PUNCTUATION: &str = "，。、：；？！…“”—‘’（）【】「」『』〔〕《》〈〉";

/// The C# CJK block ranges plus Hiragana.
fn is_cjk(character: char) -> bool {
    let value = character as u32;
    (0x1100..=0x11FF).contains(&value)        // Hangul Jamo
        || (0x2E80..=0x2EFF).contains(&value) // CJK Radicals Supplement
        || (0x3000..=0x303F).contains(&value) // CJK Symbols and Punctuation
        || (0x3040..=0x309F).contains(&value) // Hiragana
        || (0x3200..=0x32FF).contains(&value) // Enclosed CJK Letters and Months
        || (0x3300..=0x33FF).contains(&value) // CJK Compatibility
        || (0x3400..=0x4DBF).contains(&value) // CJK Unified Ideographs Extension A
        || (0x4E00..=0x9FFF).contains(&value) // CJK Unified Ideographs
        || (0xAC00..=0xD7AF).contains(&value) // Hangul Syllables
        || (0xFE30..=0xFE4F).contains(&value) // CJK Compatibility Forms
}

fn cjk_char_weight(character: char, skip_space: bool, include_japanese_full_width: bool) -> f64 {
    if is_ignored_char(character) || (skip_space && character == ' ') {
        return 0.0;
    }
    if JAPANESE_HALF_WIDTH.contains(character) {
        return 0.5;
    }
    let full_width = CHINESE_FULL_WIDTH_PUNCTUATION.contains(character)
        || (include_japanese_full_width && JAPANESE_FULL_WIDTH.contains(character))
        || is_cjk(character);
    if full_width { 1.0 } else { 0.5 }
}

fn cjk_element_weight(element: &str, include_japanese_full_width: bool) -> f64 {
    if JAPANESE_HALF_WIDTH.contains(element) {
        return 0.5;
    }
    let full_width = CHINESE_FULL_WIDTH_PUNCTUATION.contains(element)
        || (include_japanese_full_width && JAPANESE_FULL_WIDTH.contains(element))
        || element.chars().any(is_cjk);
    if full_width { 1.0 } else { 0.5 }
}

/// The CJK variants: full-width characters weigh one, everything else a half.
fn count_cjk(text: &str, skip_space: bool, include_japanese_full_width: bool) -> f64 {
    let mut length = 0.0;
    for element in text.graphemes(true) {
        if let Some(character) = single_char(element) {
            length += cjk_char_weight(character, skip_space, include_japanese_full_width);
        } else {
            length += cjk_element_weight(element, include_japanese_full_width);
        }
    }
    length
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};
    use std::time::Instant;

    fn paragraph(number: i32, text: &str, start: f64, end: f64) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start), TimeCode::new(end))
    }

    fn subtitle(paragraphs: Vec<Paragraph>) -> Subtitle {
        Subtitle::new(paragraphs)
    }

    #[test]
    fn a_clean_document_has_no_findings() {
        let document = subtitle(vec![
            paragraph(1, "Hello there", 0.0, 2_000.0),
            paragraph(2, "Second line", 2_024.0, 4_024.0),
        ]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn an_overlap_is_an_error_with_the_measured_milliseconds() {
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 1_500.0, 3_500.0),
        ]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity(), ValidationSeverity::Error);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::Overlap {
                milliseconds: 500.0
            }
        );
        assert!(issues[0].message().contains("overlaps"));
    }

    #[test]
    fn a_short_and_a_long_cue_are_warnings() {
        let document = subtitle(vec![
            paragraph(1, "Short", 0.0, 500.0),
            paragraph(2, "Long", 1_000.0, 10_000.0),
        ]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 2);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::TooShort {
                milliseconds: 500.0,
                minimum: 1_000.0
            }
        );
        assert_eq!(
            issues[1].kind,
            ValidationIssueKind::TooLong {
                milliseconds: 9_000.0,
                maximum: 8_000.0
            }
        );
        assert!(
            issues
                .iter()
                .all(|issue| issue.severity() == ValidationSeverity::Warning)
        );
    }

    #[test]
    fn a_negative_duration_is_an_error_not_a_short_cue() {
        let document = subtitle(vec![paragraph(1, "Backwards", 2_000.0, 1_000.0)]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::NegativeDuration {
                milliseconds: 1_000.0
            }
        );
        assert_eq!(issues[0].severity(), ValidationSeverity::Error);
    }

    #[test]
    fn a_configured_gap_flags_two_cues_that_are_too_close() {
        let rules = ValidationRules {
            min_gap_ms: 100.0,
            ..ValidationRules::default()
        };
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_100.0, 4_000.0),
        ]);
        assert!(validate_with(&document, &rules).is_empty());

        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_050.0, 3_900.0),
        ]);
        let closer = ValidationRules {
            min_gap_ms: 60.0,
            ..ValidationRules::default()
        };
        let issues = validate_with(&document, &closer);
        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::GapTooSmall {
                milliseconds: 50.0,
                minimum: 60.0
            }
        );
    }

    #[test]
    fn tags_do_not_count_toward_line_length_or_reading_speed() {
        let document = subtitle(vec![paragraph(
            1,
            "<i>Hello</i> {\\an8}there",
            0.0,
            2_000.0,
        )]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn an_override_only_cue_is_empty() {
        let document = subtitle(vec![paragraph(1, "{\\an8}", 0.0, 2_000.0)]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, ValidationIssueKind::EmptyText);
    }

    #[test]
    fn a_literal_brace_block_is_still_text() {
        // The C# default count removes ASSA override blocks, not every brace
        // block: "{hello}" is visible text in a non-ASSA document.
        let document = subtitle(vec![paragraph(1, "{hello}", 0.0, 2_000.0)]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn an_assa_comment_block_is_ignored_only_when_the_source_is_assa() {
        // The note is long enough that counting it trips the reading-speed
        // rule; removing it leaves "Hi!", which does not.
        let document = subtitle(vec![paragraph(
            1,
            "{a note that is far longer than the cue itself, and then some}Hi!",
            0.0,
            2_000.0,
        )]);
        let counted = validate(&document);
        assert!(
            counted
                .iter()
                .any(|issue| matches!(issue.kind, ValidationIssueKind::ReadingSpeed { .. }))
        );

        let rules = ValidationRules {
            ignore_assa_comment_blocks: true,
            ..ValidationRules::default()
        };
        assert!(validate_with(&document, &rules).is_empty());
    }

    #[test]
    fn three_lines_and_a_long_line_are_reported() {
        let document = subtitle(vec![paragraph(1, "one\ntwo\nthree", 0.0, 3_000.0)]);
        let issues = validate(&document);
        assert!(issues.contains(&issue(
            0,
            1,
            ValidationIssueKind::TooManyLines {
                lines: 3,
                maximum: 2
            }
        )));

        let line = "x".repeat(44);
        let document = subtitle(vec![paragraph(1, &line, 0.0, 3_000.0)]);
        let issues = validate(&document);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::LineTooLong {
                line: 1,
                length: 44.0,
                maximum: 43.0
            }
        );
        assert!(issues[0].message().contains("44 characters"));
    }

    #[test]
    fn arabic_is_counted_in_graphemes_not_bytes_or_utf16_units() {
        // 43 Arabic letters, each two bytes in UTF-8: a byte count would call
        // this long, a grapheme count must not.
        let arabic = "ا".repeat(43);
        assert_eq!(arabic.len(), 86);
        assert_eq!(count_all(&arabic, false), 43.0);
        let document = subtitle(vec![paragraph(1, &arabic, 0.0, 3_000.0)]);
        assert!(
            validate(&document).is_empty(),
            "43 letters fit the line limit"
        );

        // A base letter with a combining mark is one text element.
        let combining = "a\u{0301}".repeat(43);
        assert_eq!(combining.chars().count(), 86);
        assert_eq!(count_all(&combining, false), 43.0);
        let document = subtitle(vec![paragraph(1, &combining, 0.0, 3_000.0)]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn reading_speed_uses_the_visible_graphemes_and_the_duration() {
        let text = "x".repeat(100);
        let document = subtitle(vec![paragraph(1, &text, 0.0, 2_000.0)]);
        let issues = validate(&document);
        let speed = issues
            .iter()
            .find_map(|issue| match issue.kind {
                ValidationIssueKind::ReadingSpeed {
                    characters_per_second,
                    ..
                } => Some(characters_per_second),
                _ => None,
            })
            .expect("100 characters in two seconds is above 25 per second");
        assert!((speed - 50.0).abs() < 0.001);
    }

    #[test]
    fn a_custom_rule_appears_in_its_message() {
        let rules = ValidationRules {
            max_characters_per_second: 5.0,
            ..ValidationRules::default()
        };
        let document = subtitle(vec![paragraph(1, "twelve chars", 0.0, 1_000.0)]);
        let issues = validate_with(&document, &rules);
        let reading_speed = issues
            .iter()
            .find(|issue| matches!(issue.kind, ValidationIssueKind::ReadingSpeed { .. }))
            .expect("twelve characters in one second is above five per second");
        assert!(
            reading_speed.message().contains("maximum 5.0"),
            "{}",
            reading_speed.message()
        );
    }

    #[test]
    fn duplicate_text_points_at_the_first_cue() {
        let document = subtitle(vec![
            paragraph(1, "Same words", 0.0, 2_000.0),
            paragraph(2, "Same words", 2_024.0, 4_024.0),
            paragraph(3, "Same words", 4_048.0, 6_048.0),
        ]);
        let issues = validate(&document);
        let duplicates: Vec<&ValidationIssueKind> = issues
            .iter()
            .map(|issue| &issue.kind)
            .filter(|kind| matches!(kind, ValidationIssueKind::DuplicateText { .. }))
            .collect();
        assert_eq!(
            duplicates,
            vec![
                &ValidationIssueKind::DuplicateText { earlier_number: 1 },
                &ValidationIssueKind::DuplicateText { earlier_number: 1 },
            ]
        );
    }

    #[test]
    fn the_default_minimum_gap_is_the_c_sharp_profiles_twenty_four_milliseconds() {
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_020.0, 4_000.0),
        ]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::GapTooSmall {
                milliseconds: 20.0,
                minimum: 24.0,
            }
        );
    }

    #[test]
    fn spacing_is_measured_in_start_time_order_not_document_order() {
        // Cue 3 starts inside cue 1's span, which puts it out of order in the
        // file. In document order the third cue is compared with the second,
        // which ends at 5,000 ms, so the report would blame cue 3 for a
        // 2,500 ms overlap. In start-time order cue 3 follows cue 1 with a
        // 500 ms gap, and the 1,500 ms overlap is cue 2's, against cue 3's end.
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 3_000.0, 5_000.0),
            paragraph(3, "Third", 2_500.0, 4_500.0),
        ]);
        let mut found: Vec<(i32, f64)> = validate(&document)
            .into_iter()
            .filter_map(|issue| match issue.kind {
                ValidationIssueKind::Overlap { milliseconds } => {
                    Some((issue.paragraph_number, milliseconds))
                }
                _ => None,
            })
            .collect();
        found.sort_by_key(|(number, _)| *number);
        assert_eq!(found, vec![(2, 1_500.0)]);
    }

    #[test]
    fn comments_are_not_checked() {
        let mut comment = paragraph(1, "", 0.0, 0.0);
        comment.is_comment = true;
        let document = subtitle(vec![comment]);
        assert!(validate(&document).is_empty());
    }

    #[test]
    fn every_message_names_the_cue_and_the_problem() {
        let document = subtitle(vec![
            paragraph(1, &"x".repeat(50), 0.0, 500.0),
            paragraph(2, &"x".repeat(50), 400.0, 900.0),
        ]);
        for finding in validate(&document) {
            let message = finding.message();
            assert!(message.contains(&format!("Cue {}", finding.paragraph_number)));
            assert!(!message.is_empty());
        }
    }

    #[test]
    fn every_strategy_has_a_unique_name_and_parses_back() {
        let mut names = std::collections::BTreeSet::new();
        for strategy in CharacterCountStrategy::ALL {
            assert!(names.insert(strategy.name()), "{:?}", strategy.name());
            assert_eq!(CharacterCountStrategy::from_name(strategy.name()), strategy);
            assert_eq!(
                CharacterCountStrategy::from_name(strategy.label()),
                strategy
            );
        }
        assert_eq!(
            CharacterCountStrategy::from_name("not a strategy"),
            CharacterCountStrategy::All
        );
        assert_eq!(
            CharacterCountStrategy::from_name("CalcCjk").next(),
            CharacterCountStrategy::CjkNoSpace
        );
    }

    #[test]
    fn the_all_and_no_space_strategies_match_the_csharp_counts() {
        assert_eq!(
            CharacterCountStrategy::All.count(" Hallo  world! ", false),
            15.0
        );
        assert_eq!(
            CharacterCountStrategy::NoSpace.count(" Hallo\nworld! ", false),
            11.0
        );
        assert_eq!(
            CharacterCountStrategy::NoSpaceCpsOnly.count("A, B", true),
            3.0
        );
        assert_eq!(
            CharacterCountStrategy::NoSpaceCpsOnly.count("A, B", false),
            4.0
        );
        assert_eq!(
            CharacterCountStrategy::NoSpaceOrPunctuation.count("A, B", true),
            2.0
        );
        assert_eq!(
            CharacterCountStrategy::NoSpaceOrPunctuationCpsOnly.count("A, B", true),
            2.0
        );
        assert_eq!(
            CharacterCountStrategy::NoSpaceOrPunctuationCpsOnly.count("A, B", false),
            4.0
        );
        assert_eq!(
            CharacterCountStrategy::All.count("{\\an1}Hallo", false),
            5.0
        );
        assert_eq!(
            CharacterCountStrategy::All.count("<i>Hallo</i>", false),
            5.0
        );
        assert_eq!(
            CharacterCountStrategy::NoSpace.count(
                "<font color=\"red\"><i>Hal lo<i></font>\n<i>Bye!</i>",
                false
            ),
            9.0
        );
    }

    #[test]
    fn cjk_weights_full_width_characters_as_one_and_latin_as_a_half() {
        assert_eq!(CharacterCountStrategy::Cjk.count("日本", false), 2.0);
        assert_eq!(CharacterCountStrategy::Cjk.count("ab", false), 1.0);
        assert_eq!(
            CharacterCountStrategy::Cjk.count("日a", false),
            1.5,
            "one full-width and one half-width"
        );
        assert_eq!(
            CharacterCountStrategy::Cjk.count("日 a", false),
            2.0,
            "a space weighs half"
        );
        assert_eq!(CharacterCountStrategy::CjkNoSpace.count("日 a", false), 1.5);
        assert_eq!(
            CharacterCountStrategy::Cjk.count("ｱ", false),
            0.5,
            "a half-width katakana weighs half"
        );
        assert_eq!(
            CharacterCountStrategy::Cjk.count("，", false),
            1.0,
            "full-width punctuation is one"
        );
    }

    #[test]
    fn arabic_diacritics_are_ignored_by_their_own_and_composition_strategies() {
        let with_harakat = "مَرْحَبًا";
        // A haraka attached to its letter is one text element in both counts.
        assert_eq!(CharacterCountStrategy::All.count(with_harakat, false), 5.0);
        assert_eq!(
            CharacterCountStrategy::IgnoreArabicDiacritics.count(with_harakat, false),
            5.0,
            "five base letters"
        );
        // A standalone diacritic is a character to CalcAll, invisible to the
        // Arabic-diacritic strategies, and invisible to the composition ones.
        assert_eq!(CharacterCountStrategy::All.count("\u{064B}", false), 1.0);
        assert_eq!(
            CharacterCountStrategy::IgnoreArabicDiacritics.count("\u{064B}", false),
            0.0
        );
        assert_eq!(
            CharacterCountStrategy::IncludeCompositionCharacters.count("\u{064B}", false),
            0.0
        );
        assert_eq!(
            CharacterCountStrategy::IgnoreArabicDiacriticsNoSpace.count("مرحبا", false),
            5.0
        );
        assert_eq!(
            CharacterCountStrategy::IncludeCompositionCharacters.count("a\u{0301}", false),
            2.0,
            "the combining mark is counted on its own"
        );
        assert_eq!(
            CharacterCountStrategy::IncludeCompositionCharacters.count(with_harakat, false),
            9.0,
            "four letter-and-mark clusters of two units, plus the alef"
        );
        assert_eq!(
            CharacterCountStrategy::IncludeCompositionCharactersNoSpace.count("a b", false),
            2.0,
            "the space is skipped"
        );
        assert_eq!(
            CharacterCountStrategy::IncludeCompositionCharactersNoSpace.count("a\u{0301} b", false),
            3.0,
            "the two-unit cluster plus the b; the space is skipped"
        );
    }

    #[test]
    fn zero_width_and_bidi_controls_are_skipped_by_every_counter() {
        let hidden = "a\u{200B}b\u{FEFF}c\u{200F}d";
        for strategy in CharacterCountStrategy::ALL {
            if matches!(
                strategy,
                CharacterCountStrategy::Cjk | CharacterCountStrategy::CjkNoSpace
            ) {
                // The CJK counters see the same four letters but weight each
                // Latin letter a half.
                assert_eq!(strategy.count(hidden, false), 2.0, "{:?}", strategy.name());
                continue;
            }
            assert_eq!(
                strategy.count(hidden, false),
                4.0,
                "{:?} must see the four letters, not the controls",
                strategy.name()
            );
        }
    }

    #[test]
    fn a_strategy_changes_the_finding_without_changing_the_document() {
        let document = subtitle(vec![paragraph(1, &"x".repeat(30), 0.0, 2_000.0)]);
        let all = ValidationRules {
            character_count: CharacterCountStrategy::All,
            ..ValidationRules::default()
        };
        assert!(validate_with(&document, &all).is_empty());

        let no_punctuation = ValidationRules {
            character_count: CharacterCountStrategy::NoSpaceOrPunctuation,
            max_line_length: 29.0,
            ..ValidationRules::default()
        };
        let issues = validate_with(&document, &no_punctuation);
        assert!(issues.iter().any(|issue| matches!(
            issue.kind,
            ValidationIssueKind::LineTooLong { length, .. } if length == 30.0
        )));
        assert_eq!(document.paragraphs[0].text.len(), 30);
    }

    /// Measures the cost of the spacing walk being re-run on every render.
    /// Run with `--nocapture` to see the timing; the assertions below are the
    /// regression part and must hold whether or not the walk is cached.
    #[test]
    fn measure_spacing_findings_cost_is_repeatable() {
        let mut paragraphs = Vec::new();
        let mut t = 0.0_f64;
        for i in 0..4000 {
            let start = t;
            let end = start + 1200.0;
            paragraphs.push(paragraph(i + 1, "measure cue", start, end));
            t = end
                + match i % 3 {
                    0 => -400.0, // overlaps the previous cue
                    1 => 8.0,    // gap far below the 24 ms default minimum
                    _ => 50.0,   // clean gap
                };
        }
        let cue_count = paragraphs.len();
        let document = subtitle(paragraphs);
        let rules = ValidationRules::default();

        let iterations = 200;
        let started = Instant::now();
        for _ in 0..iterations {
            spacing_findings(&document, &rules);
        }
        let elapsed = started.elapsed();
        let per_call = elapsed / iterations as u32;

        eprintln!(
            "SPACING-COST: cues={} iterations={} total={:?} per_call={:?}",
            cue_count, iterations, elapsed, per_call
        );

        // Regression: the mixed fixture must deterministically produce both
        // overlaps and undersized gaps, cached or not.
        let findings = spacing_findings(&document, &rules);
        let overlap_count = findings
            .iter()
            .flatten()
            .filter(|kind| matches!(kind, ValidationIssueKind::Overlap { .. }))
            .count();
        let gap_count = findings
            .iter()
            .flatten()
            .filter(|kind| matches!(kind, ValidationIssueKind::GapTooSmall { .. }))
            .count();
        eprintln!(
            "SPACING-COST: overlap={} gap_too_small={}",
            overlap_count, gap_count
        );
        assert!(overlap_count > 0, "fixture must contain overlaps");
        assert!(gap_count > 0, "fixture must contain undersized gaps");
    }

    /// Spacing output must be identical whether cues are validated once,
    /// repeatedly, or interleaved with other documents that flush the cache.
    #[test]
    fn spacing_output_is_identical_across_repeated_and_interleaved_calls() {
        fn spaced_subtitle(offset_ms: f64) -> Subtitle {
            subtitle(vec![
                paragraph(1, "A", offset_ms, offset_ms + 1000.0),
                paragraph(2, "B", offset_ms + 500.0, offset_ms + 1500.0),
            ])
        }

        let first = validate(&spaced_subtitle(0.0));

        // Interleave many distinct documents to apply cache pressure.
        for i in 1..=100 {
            let _ = validate(&spaced_subtitle(i as f64 * 10.0));
        }

        let again = validate(&spaced_subtitle(0.0));
        assert_eq!(first, again);
        assert_eq!(again.len(), 1);
        assert_eq!(
            again[0].kind,
            ValidationIssueKind::Overlap {
                milliseconds: 500.0
            }
        );
    }

    /// Overlap, gap-too-small, and clean-spacing cues produce exactly the
    /// expected findings, including the 24 ms default minimum gap boundary.
    #[test]
    fn spacing_overlap_gap_and_clean_are_reported_exactly() {
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 1_500.0, 3_500.0),
            paragraph(3, "Third", 3_510.0, 5_000.0),
            paragraph(4, "Fourth", 5_024.0, 6_024.0),
        ]);
        let issues = validate(&document);
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].paragraph_number, 2);
        assert_eq!(
            issues[0].kind,
            ValidationIssueKind::Overlap {
                milliseconds: 500.0
            }
        );
        assert_eq!(issues[1].paragraph_number, 3);
        assert_eq!(
            issues[1].kind,
            ValidationIssueKind::GapTooSmall {
                milliseconds: 10.0,
                minimum: 24.0
            }
        );
    }

    /// Validation never mutates the input subtitle.
    #[test]
    fn validation_does_not_mutate_the_input_subtitle() {
        let document = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 1_500.0, 3_500.0),
        ]);
        let before = document.clone();
        let _issues = validate(&document);
        assert_eq!(document, before);
    }

    /// A gap at or above the minimum is "cancelled" (no finding); a gap below
    /// it is reported. This locks the boundary behaviour of the spacing walk.
    #[test]
    fn gap_at_or_above_minimum_is_cancelled_below_is_reported() {
        let rules = ValidationRules {
            min_gap_ms: 24.0,
            ..ValidationRules::default()
        };

        let touching = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_024.0, 4_000.0),
        ]);
        assert!(validate_with(&touching, &rules).is_empty());

        let clean = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_100.0, 4_000.0),
        ]);
        assert!(validate_with(&clean, &rules).is_empty());

        let too_close = subtitle(vec![
            paragraph(1, "First", 0.0, 2_000.0),
            paragraph(2, "Second", 2_023.9, 4_000.0),
        ]);
        let issues = validate_with(&too_close, &rules);
        assert_eq!(issues.len(), 1);
        let kind = &issues[0].kind;
        assert!(
            matches!(kind, ValidationIssueKind::GapTooSmall { minimum, .. } if *minimum == 24.0)
        );
        if let ValidationIssueKind::GapTooSmall { milliseconds, .. } = kind {
            assert!((milliseconds - 23.9).abs() < 0.001, "got {milliseconds}");
        } else {
            panic!("expected GapTooSmall, got {kind:?}");
        }
    }
}
