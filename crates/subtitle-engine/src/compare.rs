//! Subtitle comparison: line up two documents and report where they differ.
//!
//! This ports the comparison core of the C# reference feature
//! `src/ui/Features/Files/Compare/`: `CompareAligner.cs` and the counting and
//! row-classification half of `CompareViewModel.cs`. The aligner pairs every
//! cue of the left (current) document with the cue it corresponds to on the
//! right (reference), leaving a blank filler on one side when a cue exists on
//! that side only.
//!
//! The user's sync points split the two files into segments aligned
//! independently, and a forced pair is always a row of its own. Inside a
//! segment, lines whose text occurs exactly once on each side, and lines whose
//! start and end times match exactly one line on the other side, anchor the
//! alignment where they appear in the same order (patience diff); the
//! stretches between anchors are aligned by a scored dynamic program that
//! prefers pairing similar lines, by text (Dice over letter bigrams squared)
//! or by timing (interval overlap), over leaving a line unpaired. A stretch
//! larger than the C# cell ceiling is aligned by time overlap instead.
//!
//! Documented limits:
//!
//! - The C# in-cell character highlighting (`TextDiffHighlighter`) and the
//!   interactive merge actions of the compare window are not part of this
//!   engine; the rows carry the per-cell difference flags the window colours.
//! - The C# `UseTimeFormatHHMMSSFF` display-equality mode is not modelled: the
//!   Rust workspace has no equivalent time-display setting, so times are
//!   compared as milliseconds with the C# 0.1 ms tolerance.
//! - The line-break token for word statistics is `\n`, the workspace's
//!   canonical newline, where a C# build on Windows uses `\r\n`.
//! - Where one side is empty the C# view returns before counting or aligning;
//!   this port still aligns the other side so every cue is reported as a
//!   one-file-only row instead of as "no differences".
//! - Formatting removal uses the workspace's shared text helpers: ASSA tags
//!   are removed by `remove_ssa_tags(text, false, false)` and HTML-style tags
//!   by `strip_html_tags`, which drops any `<...>` sequence where the C#
//!   `HtmlUtil.RemoveHtmlTags` keeps a `<` that does not start a known tag.
//! - Bigram similarity lowercases with Rust's Unicode `str::to_lowercase` and
//!   packs UTF-16 code units; the C# aligner uses `ToLowerInvariant`.

use std::collections::HashMap;

use core::{Paragraph, Subtitle};
use subtitle_formats::text::{NEWLINE, remove_ssa_tags, strip_html_tags};

/// Which difference rows the comparison keeps, matching the C# `CompareVisualType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompareVisual {
    /// Keep every aligned row.
    #[default]
    All,
    /// Keep rows with any difference (text, timing or numbering).
    ShowOnlyDifferences,
    /// Keep rows whose text differs; timing and numbering are left unmarked.
    ShowOnlyDifferencesInText,
}

/// The options the C# compare window reads from its checkboxes and settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareOptions {
    /// Ignore all whitespace when comparing text (`IgnoreWhiteSpace`).
    pub ignore_whitespace: bool,
    /// Strip HTML and ASSA tags before comparing text (`IgnoreFormatting`).
    pub ignore_formatting: bool,
    /// Ignore cue numbers (`IgnoreNumbering`).
    pub ignore_numbering: bool,
    /// Time difference tolerated as equal, in whole milliseconds (`IgnoreTimeDifferenceMs`).
    pub ignore_time_difference_ms: u32,
    /// Split word statistics into letters, for Japanese and Chinese
    /// (`ShouldBreakToLetter`).
    pub break_to_letters: bool,
    /// Which rows the caller sees.
    pub visual: CompareVisual,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            ignore_whitespace: false,
            ignore_formatting: false,
            ignore_numbering: false,
            ignore_time_difference_ms: 0,
            break_to_letters: false,
            visual: CompareVisual::All,
        }
    }
}

/// Which cells of a row differ, matching the background colours the C# view sets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellDiff {
    /// The cue numbers differ.
    pub number: bool,
    /// The start times differ (after the time tolerance).
    pub start_time: bool,
    /// The end times differ (after the time tolerance).
    pub end_time: bool,
    /// The texts differ (after the ignore options).
    pub text: bool,
}

impl CellDiff {
    /// The one-file-only row marks every cell, as the C# red "all" colour does.
    const ALL: Self = Self {
        number: true,
        start_time: true,
        end_time: true,
        text: true,
    };
}

/// How one aligned row relates to its counterpart (`CompareRowKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareRowKind {
    /// The two sides match under the selected options.
    Same,
    /// The row differs in text or timing.
    Changed,
    /// Only the cue numbers differ (and numbering is compared).
    NumberOnly,
    /// The cue exists on the left (current) side only.
    OnlyLeft,
    /// The cue exists on the right (reference) side only.
    OnlyRight,
}

/// One aligned row; a missing side is a blank filler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareRow {
    /// Index into the left subtitle's paragraphs.
    pub left: Option<usize>,
    /// Index into the right subtitle's paragraphs.
    pub right: Option<usize>,
    /// What kind of row this is.
    pub kind: CompareRowKind,
    /// The cells that differ, with timing unmarked in the text-only view.
    pub differs: CellDiff,
    /// The user forced this pair together with a sync point.
    pub is_sync_point: bool,
}

/// The result of comparing two subtitle documents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    /// The aligned rows, filtered by [`CompareOptions::visual`].
    pub rows: Vec<CompareRow>,
    /// The number of aligned rows before filtering (`AllCount`).
    pub all_count: usize,
    /// Rows with any difference (`DifferenceCount`).
    pub difference_count: usize,
    /// Rows with a text difference (`TextDifferenceCount`).
    pub text_difference_count: usize,
    /// Word (or letter) parts counted across all aligned pairs.
    pub total_words: usize,
    /// Parts that changed, by the C# advanced diff (`GetChangesAdvanced`).
    pub words_changed: usize,
}

/// One line as the aligner sees it: normalized text and a millisecond span.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignerLine {
    /// The text after [`normalize_for_compare`] (or whichever normalization the caller chose).
    pub normalized_text: String,
    /// Cue start in milliseconds.
    pub start_ms: f64,
    /// Cue end in milliseconds.
    pub end_ms: f64,
}

impl AlignerLine {
    /// Build an aligner line straight from a paragraph and the comparison options.
    fn from_paragraph(paragraph: &Paragraph, options: &CompareOptions) -> Self {
        Self {
            normalized_text: normalize_text(
                &paragraph.text,
                options.ignore_formatting,
                options.ignore_whitespace,
            ),
            start_ms: paragraph.start_time.total_milliseconds,
            end_ms: paragraph.end_time.total_milliseconds,
        }
    }
}

/// One output row of [`align`]; `None` on a side means a blank filler there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlignedPair {
    /// Index into the left lines.
    pub left: Option<usize>,
    /// Index into the right lines.
    pub right: Option<usize>,
}

/// Normalize text the way C# `CompareViewModel.NormalizeForCompare` does.
///
/// Formatting removal runs the C# `HtmlUtil.RemoveHtmlTags(text, true)` path:
/// ASSA tags (`{\...}`, `\N`, `\h`) are removed first, then HTML-style tags.
/// Whitespace removal drops every Unicode whitespace character; without it the
/// text is only trimmed, as C# `string.Trim` does.
pub fn normalize_for_compare(
    text: &str,
    ignore_formatting: bool,
    ignore_whitespace: bool,
) -> String {
    normalize_text(text, ignore_formatting, ignore_whitespace)
}

fn normalize_text(text: &str, ignore_formatting: bool, ignore_whitespace: bool) -> String {
    let text = if ignore_formatting {
        strip_html_tags(&remove_ssa_tags(text, false, false))
    } else {
        text.to_string()
    };
    if ignore_whitespace {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    } else {
        text.trim().to_string()
    }
}

/// C# `CompareViewModel.IsTimeEqual`: within 0.1 ms (`<`, not `<=`).
pub fn time_equal(first_ms: f64, second_ms: f64) -> bool {
    (first_ms - second_ms).abs() < 0.1
}

/// C# `CompareViewModel.IsTimeSame`: the exact check widened by the user's tolerance.
pub fn time_same(first_ms: f64, second_ms: f64, ignore_time_difference_ms: u32) -> bool {
    time_equal(first_ms, second_ms)
        || (ignore_time_difference_ms > 0
            && (first_ms - second_ms).abs() <= f64::from(ignore_time_difference_ms) + 0.1)
}

/// Milliseconds to .NET `TimeSpan` ticks (100 ns), the unit the aligner arithmetic uses.
fn ticks(milliseconds: f64) -> i64 {
    (milliseconds * 10_000.0).round() as i64
}

/// The sync points in file order; any that cross an earlier-sorted one are dropped.
///
/// Port of `CompareAligner.GetOrderedSyncPoints`: out-of-range points are
/// discarded, the rest sorted by left index and then right index, and a point
/// is kept only when both indices are strictly greater than the previous kept
/// point's.
pub fn get_ordered_sync_points(
    sync_points: &[(usize, usize)],
    left_count: usize,
    right_count: usize,
) -> Vec<(usize, usize)> {
    let mut sorted: Vec<(usize, usize)> = sync_points
        .iter()
        .copied()
        .filter(|&(left, right)| left < left_count && right < right_count)
        .collect();
    sorted.sort_unstable();
    let mut result: Vec<(usize, usize)> = Vec::new();
    for point in sorted {
        match result.last() {
            Some(&(left, right)) if point.0 <= left || point.1 <= right => {}
            _ => result.push(point),
        }
    }
    result
}

// Leaving a line unpaired costs this; pairing costs PairWeight * similarity - PairOffset. Two
// unrelated lines (similarity 0) score -1.5, better than two blanks at -2, so they pair up,
// while a real match next door (similarity ~1, +1.5) easily pays for a blank row to reach it.
const GAP_SCORE: f64 = -1.0;
const PAIR_WEIGHT: f64 = 3.0;
const PAIR_OFFSET: f64 = 1.5;

// The dynamic program is O(n*m) in time and memory; beyond this a stretch is aligned by time.
const MAX_CELLS: i64 = 250_000;

// A line pair whose start and end differ by no more than this (or that the equality callback
// calls equal) has the same timing - covers the rounding of centisecond or frame formats.
const SAME_TIME_TOLERANCE_TICKS: u64 = 100_000;
const SAME_TIME_SEARCH_TICKS: i64 = 1_000_000;

// A unique text whose two lines are further apart in time than this is only trusted when a
// neighbouring text anchor has about the same offset.
const FAR_APART_TICKS: u64 = 100_000_000;
const SAME_OFFSET_TICKS: u64 = 30_000_000;

// Where text anchors and timing anchors disagree, the same text is the stronger evidence.
const TEXT_ANCHOR_WEIGHT: i64 = 2;
const TIMING_ANCHOR_WEIGHT: i64 = 1;

/// Align two subtitle sides, appending one row per output line.
///
/// Port of `CompareAligner.Align`. `is_time_equal` is the callback C# calls `isTimeEqual`:
/// it receives two times in milliseconds and decides whether they count as the same time
/// (`compare` passes [`time_same`] with the user's tolerance). `sync_points` are 0-based
/// indices into `left` and `right`; each kept point forces a row of its own, and crossing or
/// out-of-range points are dropped by [`get_ordered_sync_points`].
pub fn align(
    left: &[AlignerLine],
    right: &[AlignerLine],
    is_time_equal: &dyn Fn(f64, f64) -> bool,
    sync_points: &[(usize, usize)],
) -> Vec<AlignedPair> {
    let context = Context::new(left, right, is_time_equal);
    let mut result = Vec::with_capacity(left.len().max(right.len()));

    let fixed_pairs = get_ordered_sync_points(sync_points, left.len(), right.len());
    let mut l = 0;
    let mut r = 0;
    for &(sl, sr) in &fixed_pairs {
        context.align_segment(l, sl, r, sr, &mut result);
        result.push(AlignedPair {
            left: Some(sl),
            right: Some(sr),
        });
        l = sl + 1;
        r = sr + 1;
    }

    context.align_segment(l, left.len(), r, right.len(), &mut result);
    result
}

struct Context<'a> {
    left: &'a [AlignerLine],
    right: &'a [AlignerLine],
    left_ticks: Vec<(i64, i64)>,
    right_ticks: Vec<(i64, i64)>,
    is_time_equal: &'a dyn Fn(f64, f64) -> bool,
}

impl<'a> Context<'a> {
    fn new(
        left: &'a [AlignerLine],
        right: &'a [AlignerLine],
        is_time_equal: &'a dyn Fn(f64, f64) -> bool,
    ) -> Self {
        Self {
            left,
            right,
            left_ticks: left
                .iter()
                .map(|line| (ticks(line.start_ms), ticks(line.end_ms)))
                .collect(),
            right_ticks: right
                .iter()
                .map(|line| (ticks(line.start_ms), ticks(line.end_ms)))
                .collect(),
            is_time_equal,
        }
    }

    /// Aligns `left[l0..l1)` with `right[r0..r1)`, appending the rows to `result`.
    fn align_segment(
        &self,
        l0: usize,
        l1: usize,
        r0: usize,
        r1: usize,
        result: &mut Vec<AlignedPair>,
    ) {
        let mut l = l0;
        let mut r = r0;
        for (al, ar) in self.find_anchors(l0, l1, r0, r1) {
            self.align_stretch(l, al, r, ar, result);
            result.push(AlignedPair {
                left: Some(al),
                right: Some(ar),
            });
            l = al + 1;
            r = ar + 1;
        }

        self.align_stretch(l, l1, r, r1, result);
    }

    /// The patience diff anchors: unique texts and unique timing matches, kept where they
    /// appear in the same order, with text matches weighing twice a timing match.
    fn find_anchors(&self, l0: usize, l1: usize, r0: usize, r1: usize) -> Vec<(usize, usize)> {
        let mut candidates: Vec<(usize, usize, i64)> = Vec::new();
        for (l, r) in self.find_text_candidates(l0, l1, r0, r1) {
            candidates.push((l, r, TEXT_ANCHOR_WEIGHT));
        }
        for (l, r) in self.find_timing_candidates(l0, l1, r0, r1) {
            candidates.push((l, r, TIMING_ANCHOR_WEIGHT));
        }

        // By left, and by right descending for the same left, so the strictly increasing run
        // can never take two pairs of one left line; the same pair found twice adds up.
        candidates.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut merged: Vec<(usize, usize, i64)> = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            match merged.last_mut() {
                Some(last) if last.0 == candidate.0 && last.1 == candidate.1 => {
                    last.2 += candidate.2;
                }
                _ => merged.push(candidate),
            }
        }

        heaviest_increasing_by_right(&merged, r0, r1)
    }

    fn find_text_candidates(
        &self,
        l0: usize,
        l1: usize,
        r0: usize,
        r1: usize,
    ) -> Vec<(usize, usize)> {
        let left_counts = count_texts(self.left, l0, l1);
        let right_counts = count_texts(self.right, r0, r1);

        let mut candidates = Vec::new();
        for (offset, line) in self.left[l0..l1].iter().enumerate() {
            let i = l0 + offset;
            let text = line.normalized_text.as_str();
            if text.is_empty() {
                continue;
            }
            if let (Some(&(1, _)), Some(&(1, right_index))) =
                (left_counts.get(text), right_counts.get(text))
            {
                candidates.push((i, right_index));
            }
        }

        // A pair far apart in time needs a neighbour with about the same offset to vouch for it.
        let mut result = Vec::with_capacity(candidates.len());
        for k in 0..candidates.len() {
            let (cl, cr) = candidates[k];
            let far_apart = self.is_far_apart(cl, cr);
            let neighbour_offset = (k > 0 && self.is_same_offset(candidates[k - 1], candidates[k]))
                || (k + 1 < candidates.len()
                    && self.is_same_offset(candidates[k + 1], candidates[k]));
            if !far_apart || neighbour_offset {
                result.push((cl, cr));
            }
        }

        result
    }

    fn is_far_apart(&self, left_index: usize, right_index: usize) -> bool {
        !self.overlaps(left_index, right_index)
            && self.left_ticks[left_index]
                .0
                .abs_diff(self.right_ticks[right_index].0)
                > FAR_APART_TICKS
    }

    fn is_same_offset(&self, a: (usize, usize), b: (usize, usize)) -> bool {
        let offset_a = self.right_ticks[a.1].0 - self.left_ticks[a.0].0;
        let offset_b = self.right_ticks[b.1].0 - self.left_ticks[b.0].0;
        offset_a.abs_diff(offset_b) <= SAME_OFFSET_TICKS
    }

    fn overlaps(&self, left_index: usize, right_index: usize) -> bool {
        let (left_start, left_end) = self.left_ticks[left_index];
        let (right_start, right_end) = self.right_ticks[right_index];
        left_end.min(right_end) > left_start.max(right_start)
    }

    /// Pairs whose start and end both match, where neither line matches any other line that way.
    fn find_timing_candidates(
        &self,
        l0: usize,
        l1: usize,
        r0: usize,
        r1: usize,
    ) -> Vec<(usize, usize)> {
        let mut result = Vec::new();
        if l0 >= l1 || r0 >= r1 {
            return result;
        }

        let mut right_by_start: Vec<usize> = (r0..r1).collect();
        right_by_start.sort_by(|&a, &b| self.right_ticks[a].0.cmp(&self.right_ticks[b].0));

        let mut right_match_count = vec![0usize; r1 - r0];
        let mut left_match: Vec<Option<usize>> = vec![None; l1 - l0];
        for i in l0..l1 {
            let (start, end) = self.left_ticks[i];
            let mut matched = None;
            let mut count = 0usize;
            let mut k = self.lower_bound_by_start(
                &right_by_start,
                start.saturating_sub(SAME_TIME_SEARCH_TICKS),
            );
            while k < right_by_start.len() {
                let candidate = right_by_start[k];
                let (other_start, other_end) = self.right_ticks[candidate];
                if other_start > start.saturating_add(SAME_TIME_SEARCH_TICKS) {
                    break;
                }
                if self.is_same_time(start, other_start) && self.is_same_time(end, other_end) {
                    matched = Some(candidate);
                    count += 1;
                    right_match_count[candidate - r0] += 1;
                }
                k += 1;
            }

            if count == 1 {
                left_match[i - l0] = matched;
            }
        }

        for i in l0..l1 {
            if let Some(matched) = left_match[i - l0]
                && right_match_count[matched - r0] == 1
            {
                result.push((i, matched));
            }
        }

        result
    }

    fn lower_bound_by_start(&self, right_by_start: &[usize], start_ticks: i64) -> usize {
        let mut lo = 0;
        let mut hi = right_by_start.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.right_ticks[right_by_start[mid]].0 < start_ticks {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    fn is_same_time(&self, first_ticks: i64, second_ticks: i64) -> bool {
        first_ticks.abs_diff(second_ticks) <= SAME_TIME_TOLERANCE_TICKS
            || self.time_equal_ticks(first_ticks, second_ticks)
    }

    /// The callback receives milliseconds, the unit `.NET` `TimeSpan.TotalMilliseconds` yields.
    fn time_equal_ticks(&self, first_ticks: i64, second_ticks: i64) -> bool {
        (self.is_time_equal)(
            first_ticks as f64 / 10_000.0,
            second_ticks as f64 / 10_000.0,
        )
    }

    /// The scored alignment of a stretch with no anchors inside.
    fn align_stretch(
        &self,
        l0: usize,
        l1: usize,
        r0: usize,
        r1: usize,
        result: &mut Vec<AlignedPair>,
    ) {
        let n = l1 - l0;
        let m = r1 - r0;
        if n == 0 || m == 0 || (n as i64 + 1) * (m as i64 + 1) > MAX_CELLS {
            self.align_by_time(l0, l1, r0, r1, result);
            return;
        }

        let left_bigrams: Vec<Vec<i32>> = self.left[l0..l1]
            .iter()
            .map(|line| get_bigrams(&line.normalized_text))
            .collect();
        let right_bigrams: Vec<Vec<i32>> = self.right[r0..r1]
            .iter()
            .map(|line| get_bigrams(&line.normalized_text))
            .collect();

        // score[i, j] = best score of left[l0..l0+i) against right[r0..r0+j).
        let width = m + 1;
        let cells = (n + 1) * width;
        let mut score = vec![0.0f64; cells];
        let mut moves = vec![0u8; cells]; // 0 = pair, 1 = left only, 2 = right only
        for i in 1..=n {
            score[i * width] = i as f64 * GAP_SCORE;
            moves[i * width] = 1;
        }
        for j in 1..=m {
            score[j] = j as f64 * GAP_SCORE;
            moves[j] = 2;
        }

        for i in 1..=n {
            let left_index = l0 + i - 1;
            for j in 1..=m {
                let right_index = r0 + j - 1;
                let pair = score[(i - 1) * width + j - 1]
                    + PAIR_WEIGHT
                        * self.similarity(
                            left_index,
                            right_index,
                            &left_bigrams[i - 1],
                            &right_bigrams[j - 1],
                        )
                    - PAIR_OFFSET;
                let left_only = score[(i - 1) * width + j] + GAP_SCORE;
                let right_only = score[i * width + j - 1] + GAP_SCORE;

                // Ties go to the pair, so equal-length stretches keep lining up by position.
                let mut best = pair;
                let mut best_move = 0u8;
                if left_only > best {
                    best = left_only;
                    best_move = 1;
                }
                if right_only > best {
                    best = right_only;
                    best_move = 2;
                }
                score[i * width + j] = best;
                moves[i * width + j] = best_move;
            }
        }

        let mut rows = Vec::with_capacity(n + m);
        let mut a = n;
        let mut b = m;
        while a > 0 || b > 0 {
            match moves[a * width + b] {
                0 => {
                    rows.push(AlignedPair {
                        left: Some(l0 + a - 1),
                        right: Some(r0 + b - 1),
                    });
                    a -= 1;
                    b -= 1;
                }
                1 => {
                    rows.push(AlignedPair {
                        left: Some(l0 + a - 1),
                        right: None,
                    });
                    a -= 1;
                }
                _ => {
                    rows.push(AlignedPair {
                        left: None,
                        right: Some(r0 + b - 1),
                    });
                    b -= 1;
                }
            }
        }

        rows.reverse();
        result.extend(rows);
    }

    /// The cheap alignment of a stretch too big for the dynamic program: walks both sides in
    /// step, pairing lines that overlap in time; a line is left alone only when it comes first
    /// and the next line on its own side overlaps the other side's line instead.
    fn align_by_time(
        &self,
        l0: usize,
        l1: usize,
        r0: usize,
        r1: usize,
        result: &mut Vec<AlignedPair>,
    ) {
        let mut i = l0;
        let mut j = r0;
        while i < l1 && j < r1 {
            let left_start = self.left_ticks[i].0;
            let right_start = self.right_ticks[j].0;
            if !self.overlaps(i, j) {
                if left_start < right_start && i + 1 < l1 && self.overlaps(i + 1, j) {
                    result.push(AlignedPair {
                        left: Some(i),
                        right: None,
                    });
                    i += 1;
                    continue;
                }
                if right_start < left_start && j + 1 < r1 && self.overlaps(i, j + 1) {
                    result.push(AlignedPair {
                        left: None,
                        right: Some(j),
                    });
                    j += 1;
                    continue;
                }
            }

            result.push(AlignedPair {
                left: Some(i),
                right: Some(j),
            });
            i += 1;
            j += 1;
        }

        while i < l1 {
            result.push(AlignedPair {
                left: Some(i),
                right: None,
            });
            i += 1;
        }
        while j < r1 {
            result.push(AlignedPair {
                left: None,
                right: Some(j),
            });
            j += 1;
        }
    }

    /// 0..1.1: the better of the text and timing likeness, plus a little of the other.
    fn similarity(
        &self,
        left_index: usize,
        right_index: usize,
        left_bigrams: &[i32],
        right_bigrams: &[i32],
    ) -> f64 {
        let text = self.text_similarity(left_index, right_index, left_bigrams, right_bigrams);
        let time = self.time_similarity(left_index, right_index);
        text.max(time) + 0.1 * text.min(time)
    }

    fn text_similarity(
        &self,
        left_index: usize,
        right_index: usize,
        left_bigrams: &[i32],
        right_bigrams: &[i32],
    ) -> f64 {
        let left_text = &self.left[left_index].normalized_text;
        let right_text = &self.right[right_index].normalized_text;
        if left_text == right_text {
            return 1.0;
        }
        if left_text.is_empty() || right_text.is_empty() {
            return 0.0;
        }

        // A fixed typo or a reworded line still reads as the same line: Dice over letter pairs,
        // squared so only close matches count for much.
        let dice = dice(left_bigrams, right_bigrams);
        dice * dice
    }

    fn time_similarity(&self, left_index: usize, right_index: usize) -> f64 {
        let (left_start, left_end) = self.left_ticks[left_index];
        let (right_start, right_end) = self.right_ticks[right_index];
        let start_equal = self.time_equal_ticks(left_start, right_start);
        let end_equal = self.time_equal_ticks(left_end, right_end);
        if start_equal && end_equal {
            return 1.0;
        }

        let overlap = left_end.min(right_end) - left_start.max(right_start);
        let union = left_end.max(right_end) - left_start.min(right_start);
        let iou = if overlap > 0 && union > 0 {
            overlap as f64 / union as f64
        } else {
            0.0
        };
        if start_equal || end_equal {
            iou.max(0.5)
        } else {
            iou
        }
    }
}

fn count_texts(lines: &[AlignerLine], from: usize, to: usize) -> HashMap<&str, (usize, usize)> {
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for (index, line) in lines.iter().enumerate().take(to).skip(from) {
        counts
            .entry(line.normalized_text.as_str())
            .and_modify(|entry| entry.0 += 1)
            .or_insert((1, index));
    }
    counts
}

/// Candidates come sorted by left index (right descending within one); keeps the heaviest
/// subsequence strictly increasing in right index too - a Fenwick tree of the best chain
/// ending at or before each right index makes it O(n log n).
fn heaviest_increasing_by_right(
    candidates: &[(usize, usize, i64)],
    r0: usize,
    r1: usize,
) -> Vec<(usize, usize)> {
    let mut result = Vec::new();
    if candidates.is_empty() {
        return result;
    }

    let size = r1 - r0;
    let mut tree_weight = vec![0i64; size + 1];
    let mut tree_index = vec![-1isize; size + 1];
    let mut previous = vec![-1isize; candidates.len()];
    let mut best_weight = 0i64;
    let mut best_index: isize = -1;
    for (i, &(_, right, weight_value)) in candidates.iter().enumerate() {
        let position = right - r0; // chains ending at a right index < right
        let mut before = 0i64;
        let mut before_index: isize = -1;
        let mut k = position;
        while k > 0 {
            if tree_weight[k] > before {
                before = tree_weight[k];
                before_index = tree_index[k];
            }
            k -= k.isolate_lowest_one();
        }

        previous[i] = before_index;
        let weight = before + weight_value;
        if weight > best_weight {
            best_weight = weight;
            best_index = i as isize;
        }

        let mut k = position + 1;
        while k <= size {
            if weight > tree_weight[k] {
                tree_weight[k] = weight;
                tree_index[k] = i as isize;
            }
            k += k.isolate_lowest_one();
        }
    }

    let mut i = best_index;
    while i >= 0 {
        let index = i as usize;
        result.push((candidates[index].0, candidates[index].1));
        i = previous[index];
    }
    result.reverse();
    result
}

/// Lower-cased UTF-16 code-unit pairs, packed the way the C# aligner packs its `char` pairs.
fn get_bigrams(text: &str) -> Vec<i32> {
    let lowered = text.to_lowercase();
    let units: Vec<i32> = lowered.encode_utf16().map(i32::from).collect();
    let mut bigrams: Vec<i32> = if units.len() >= 2 {
        units
            .windows(2)
            .map(|pair| (pair[0] << 16) | pair[1])
            .collect()
    } else {
        Vec::new()
    };
    if bigrams.is_empty() && units.len() == 1 {
        bigrams = vec![units[0]];
    }
    bigrams.sort_unstable();
    bigrams
}

/// Dice coefficient of two sorted multisets.
fn dice(first: &[i32], second: &[i32]) -> f64 {
    if first.len() + second.len() == 0 {
        return 0.0;
    }

    let mut i = 0;
    let mut j = 0;
    let mut common = 0usize;
    while i < first.len() && j < second.len() {
        if first[i] == second[j] {
            common += 1;
            i += 1;
            j += 1;
        } else if first[i] < second[j] {
            i += 1;
        } else {
            j += 1;
        }
    }

    2.0 * common as f64 / (first.len() + second.len()) as f64
}

/// Compare two subtitle documents and report the aligned rows and difference counts.
///
/// Port of the comparison half of the C# `CompareViewModel`: `InsertMissingLines` (through
/// [`align`]), `AddColoringAndCountDifferences`, `BuildRows`/`GetRowKind` and the word
/// statistics. `sync_points` are 0-based paragraph indices on each side, the equivalent of
/// the C# view's id lookup (`GetSyncPointIndexes`).
///
/// Unlike the C# view, an empty side is still aligned: every cue of the other side becomes a
/// one-file-only row (`OnlyLeft` or `OnlyRight`) and counts as a difference, instead of the
/// view returning early with zero differences.
pub fn compare(
    left: &Subtitle,
    right: &Subtitle,
    options: &CompareOptions,
    sync_points: &[(usize, usize)],
) -> Comparison {
    let left_lines: Vec<AlignerLine> = left
        .paragraphs
        .iter()
        .map(|paragraph| AlignerLine::from_paragraph(paragraph, options))
        .collect();
    let right_lines: Vec<AlignerLine> = right
        .paragraphs
        .iter()
        .map(|paragraph| AlignerLine::from_paragraph(paragraph, options))
        .collect();

    let time_is_same =
        |first: f64, second: f64| time_same(first, second, options.ignore_time_difference_ms);
    let aligned = align(&left_lines, &right_lines, &time_is_same, sync_points);
    let only_show_text_diff = options.visual == CompareVisual::ShowOnlyDifferencesInText;

    let mut rows = Vec::new();
    let mut difference_count = 0usize;
    let mut text_difference_count = 0usize;
    let mut total_words = 0usize;
    let mut words_changed = 0usize;

    for pair in &aligned {
        let (pair_total, pair_changed) = get_total_and_changed_words(
            pair.left
                .map_or("", |index| left.paragraphs[index].text.as_str()),
            pair.right
                .map_or("", |index| right.paragraphs[index].text.as_str()),
            options.ignore_whitespace,
            options.ignore_formatting,
            options.break_to_letters,
        );
        total_words += pair_total;
        words_changed += pair_changed;

        let (differs, is_difference, is_text_difference) = match (pair.left, pair.right) {
            (Some(left_index), Some(right_index)) => {
                let left_item = &left.paragraphs[left_index];
                let right_item = &right.paragraphs[right_index];
                let start_match = time_is_same(
                    left_lines[left_index].start_ms,
                    right_lines[right_index].start_ms,
                );
                let end_match = time_is_same(
                    left_lines[left_index].end_ms,
                    right_lines[right_index].end_ms,
                );
                let texts_match = left_lines[left_index].normalized_text
                    == right_lines[right_index].normalized_text;
                let numbers_match =
                    options.ignore_numbering || left_item.number == right_item.number;

                let mut differs = CellDiff {
                    text: !texts_match,
                    ..CellDiff::default()
                };
                if !only_show_text_diff {
                    differs.start_time = !start_match;
                    differs.end_time = !end_match;
                    differs.number = !numbers_match;
                }

                let is_text_difference = !texts_match;
                let is_difference = !start_match || !end_match || !texts_match || !numbers_match;
                (differs, is_difference, is_text_difference)
            }
            _ => (CellDiff::ALL, true, true),
        };

        if is_difference {
            difference_count += 1;
        }
        if is_text_difference {
            text_difference_count += 1;
        }

        let keep = match options.visual {
            CompareVisual::All => true,
            CompareVisual::ShowOnlyDifferences => is_difference,
            CompareVisual::ShowOnlyDifferencesInText => is_text_difference,
        };
        if !keep {
            continue;
        }

        let kind = if !is_difference {
            CompareRowKind::Same
        } else if pair.left.is_none() {
            CompareRowKind::OnlyRight
        } else if pair.right.is_none() {
            CompareRowKind::OnlyLeft
        } else if differs.text || differs.start_time || differs.end_time {
            CompareRowKind::Changed
        } else {
            CompareRowKind::NumberOnly
        };
        let is_sync_point = match (pair.left, pair.right) {
            (Some(l), Some(r)) => sync_points.contains(&(l, r)),
            _ => false,
        };
        rows.push(CompareRow {
            left: pair.left,
            right: pair.right,
            kind,
            differs,
            is_sync_point,
        });
    }

    Comparison {
        rows,
        all_count: aligned.len(),
        difference_count,
        text_difference_count,
        total_words,
        words_changed,
    }
}

/// C# `Utilities.GetTotalAndChangedWords`: `(total, changed)` word parts for one line pair.
///
/// `ignore_line_breaks` is the C# parameter that drops line-break parts; the compare view
/// passes its `IgnoreWhiteSpace` there. `ignore_formatting` removes ASSA and HTML tags before
/// splitting, and `break_to_letters` emits one part per UTF-16 code unit for Japanese and
/// Chinese. The line-break part is `\n`, the workspace's canonical newline.
pub fn get_total_and_changed_words(
    first: &str,
    second: &str,
    ignore_line_breaks: bool,
    ignore_formatting: bool,
    break_to_letters: bool,
) -> (usize, usize) {
    let first_parts = split_for_changed_calc(
        first,
        ignore_line_breaks,
        ignore_formatting,
        break_to_letters,
    );
    let second_parts = split_for_changed_calc(
        second,
        ignore_line_breaks,
        ignore_formatting,
        break_to_letters,
    );
    let total = first_parts.len().max(second_parts.len());
    let changed = get_changes_advanced(&first_parts, &second_parts);
    (total, changed)
}

/// The separators that keep a trailing `!?.,` attached to its word (`Utilities.SplitForChangedCalc`).
const END_CHARS: &[u16] = &[
    b'!' as u16,
    b'?' as u16,
    b'.' as u16,
    0x2026,
    b':' as u16,
    b';' as u16,
    b',' as u16,
    b'#' as u16,
    b'%' as u16,
    b'$' as u16,
    0x00A3,
];

fn is_end_char(unit: u16) -> bool {
    END_CHARS.contains(&unit)
}

fn split_for_changed_calc(
    text: &str,
    ignore_line_breaks: bool,
    ignore_formatting: bool,
    break_to_letters: bool,
) -> Vec<Vec<u16>> {
    let formatted;
    let source = if ignore_formatting {
        formatted = strip_html_tags(&remove_ssa_tags(text, false, false));
        formatted.as_str()
    } else {
        text
    };
    let units: Vec<u16> = source.encode_utf16().collect();
    let mut parts = Vec::new();

    if break_to_letters {
        for unit in units {
            parts.push(vec![unit]);
        }
        return parts;
    }

    let newline: Vec<u16> = NEWLINE.encode_utf16().collect();
    let mut word: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < units.len() {
        if units[i..].starts_with(&newline) {
            if !word.is_empty() {
                parts.push(std::mem::take(&mut word));
            }
            if !ignore_line_breaks {
                parts.push(newline.clone());
            }
            i += newline.len();
        } else if units[i] == u16::from(b' ') {
            if !word.is_empty() {
                parts.push(std::mem::take(&mut word));
            }
            i += 1;
        } else if is_end_char(units[i]) && (word.is_empty() || is_end_char(word[0])) {
            word.push(units[i]);
            i += 1;
        } else if is_end_char(units[i]) {
            if !word.is_empty() {
                parts.push(std::mem::take(&mut word));
            }
            word.push(units[i]);
            i += 1;
        } else {
            word.push(units[i]);
            i += 1;
        }
    }
    if !word.is_empty() {
        parts.push(word);
    }
    parts
}

fn get_changes_advanced(first_parts: &[Vec<u16>], second_parts: &[Vec<u16>]) -> usize {
    let mut i1 = 0;
    let mut i2 = 0;
    let mut i = 0;
    let mut changed = 0;
    let max = first_parts.len().max(second_parts.len());
    while i < max && i1 < first_parts.len() && i2 < second_parts.len() {
        if first_parts[i1] == second_parts[i2] {
            i1 += 1;
            i2 += 1;
        } else {
            let i1_next = find_next(&second_parts[i2], first_parts, i1);
            let i2_next = find_next(&first_parts[i1], second_parts, i2);
            if i1_next < i2_next {
                changed += i1_next - i1;
                i1 = i1_next + 1;
                i2 += 1;
            } else if i2_next < i1_next {
                changed += i2_next - i2;
                i1 += 1;
                i2 = i2_next + 1;
            } else {
                i1 += 1;
                i2 += 1;
                changed += 1;
            }
        }
        i += 1;
    }
    if i1 == first_parts.len() && i2 == second_parts.len() {
        return changed;
    }

    changed + first_parts.len().abs_diff(second_parts.len())
}

fn find_next(target: &[u16], parts: &[Vec<u16>], start_index: usize) -> usize {
    let mut index = start_index;
    while index < parts.len() {
        if parts[index].as_slice() == target {
            return index;
        }
        index += 1;
    }
    usize::MAX
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};

    fn paragraph(number: i32, text: &str, start: f64, end: f64) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start), TimeCode::new(end))
    }

    fn subtitle(paragraphs: Vec<Paragraph>) -> Subtitle {
        Subtitle::new(paragraphs)
    }

    fn kinds(comparison: &Comparison) -> Vec<CompareRowKind> {
        comparison.rows.iter().map(|row| row.kind).collect()
    }

    #[test]
    fn identical_documents_have_no_differences() {
        let document = subtitle(vec![
            paragraph(1, "Hello there", 0.0, 2_000.0),
            paragraph(2, "Second line", 2_024.0, 4_024.0),
        ]);
        let comparison = compare(&document, &document, &CompareOptions::default(), &[]);
        assert_eq!(comparison.all_count, 2);
        assert_eq!(comparison.difference_count, 0);
        assert_eq!(comparison.text_difference_count, 0);
        assert_eq!(comparison.words_changed, 0);
        assert_eq!(kinds(&comparison), vec![CompareRowKind::Same; 2]);
        assert!(
            comparison
                .rows
                .iter()
                .all(|row| row.differs == CellDiff::default() && !row.is_sync_point)
        );
    }

    #[test]
    fn an_inserted_line_becomes_a_right_only_row_in_order() {
        let left = subtitle(vec![
            paragraph(1, "First", 0.0, 1_000.0),
            paragraph(2, "Second", 2_000.0, 3_000.0),
            paragraph(3, "Third", 4_000.0, 5_000.0),
        ]);
        let right = subtitle(vec![
            paragraph(1, "First", 0.0, 1_000.0),
            paragraph(2, "Inserted", 1_500.0, 1_800.0),
            paragraph(3, "Second", 2_000.0, 3_000.0),
            paragraph(4, "Third", 4_000.0, 5_000.0),
        ]);
        let comparison = compare(
            &left,
            &right,
            &CompareOptions {
                ignore_numbering: true,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(
            kinds(&comparison),
            vec![
                CompareRowKind::Same,
                CompareRowKind::OnlyRight,
                CompareRowKind::Same,
                CompareRowKind::Same,
            ]
        );
        assert_eq!(comparison.rows[1].left, None);
        assert_eq!(comparison.rows[1].right, Some(1));
        assert_eq!(comparison.rows[1].differs, CellDiff::ALL);
        assert_eq!(comparison.difference_count, 1);
        assert_eq!(comparison.text_difference_count, 1);
    }

    #[test]
    fn a_typo_still_pairs_by_position_through_the_scored_alignment() {
        let left = subtitle(vec![
            paragraph(1, "Oh.", 0.0, 1_000.0),
            paragraph(2, "Hello world", 2_000.0, 3_000.0),
            paragraph(3, "Oh.", 4_000.0, 5_000.0),
        ]);
        let right = subtitle(vec![
            paragraph(1, "Oh.", 50.0, 1_050.0),
            paragraph(2, "Hallo world", 2_050.0, 3_050.0),
            paragraph(3, "Oh.", 4_050.0, 5_050.0),
        ]);
        let comparison = compare(&left, &right, &CompareOptions::default(), &[]);
        assert_eq!(comparison.all_count, 3);
        assert_eq!(comparison.rows.len(), 3);
        for (index, row) in comparison.rows.iter().enumerate() {
            assert_eq!(row.left, Some(index));
            assert_eq!(row.right, Some(index));
        }
        assert_eq!(comparison.rows[1].kind, CompareRowKind::Changed);
        assert!(comparison.rows[1].differs.text);
        assert!(!comparison.rows[0].differs.text);
        assert!(comparison.rows[0].differs.start_time);
        assert!(comparison.rows[0].differs.end_time);
        assert_eq!(comparison.difference_count, 3);
        assert_eq!(comparison.text_difference_count, 1);
    }

    #[test]
    fn repeated_text_uses_the_matching_timing_as_an_anchor() {
        let left = subtitle(vec![
            paragraph(1, "Yes.", 0.0, 1_000.0),
            paragraph(2, "Yes.", 5_000.0, 6_000.0),
        ]);
        let right = subtitle(vec![paragraph(1, "Yes.", 5_000.0, 6_000.0)]);
        let comparison = compare(
            &left,
            &right,
            &CompareOptions {
                ignore_numbering: true,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(
            kinds(&comparison),
            vec![CompareRowKind::OnlyLeft, CompareRowKind::Same]
        );
        assert_eq!(comparison.rows[0].left, Some(0));
        assert_eq!(comparison.rows[1].left, Some(1));
        assert_eq!(comparison.rows[1].right, Some(0));
    }

    #[test]
    fn timing_only_change_is_a_changed_row_unless_text_only_view() {
        let left = subtitle(vec![paragraph(1, "Same text", 0.0, 1_000.0)]);
        let right = subtitle(vec![paragraph(1, "Same text", 200.0, 1_500.0)]);
        let options = CompareOptions::default();
        let all = compare(&left, &right, &options, &[]);
        assert_eq!(kinds(&all), vec![CompareRowKind::Changed]);
        assert!(!all.rows[0].differs.text);
        assert!(all.rows[0].differs.start_time);
        assert!(all.rows[0].differs.end_time);
        assert_eq!(all.difference_count, 1);
        assert_eq!(all.text_difference_count, 0);

        let text_only = CompareOptions {
            visual: CompareVisual::ShowOnlyDifferencesInText,
            ..CompareOptions::default()
        };
        let filtered = compare(&left, &right, &text_only, &[]);
        assert!(filtered.rows.is_empty());
        assert_eq!(filtered.all_count, 1);
        assert_eq!(filtered.difference_count, 1);
        assert_eq!(filtered.text_difference_count, 0);
    }

    #[test]
    fn visual_filters_keep_rows_but_never_change_the_counts() {
        let left = subtitle(vec![
            paragraph(1, "Same", 0.0, 1_000.0),
            paragraph(2, "Alpha", 2_000.0, 3_000.0),
            paragraph(3, "Number", 4_000.0, 5_000.0),
        ]);
        let right = subtitle(vec![
            paragraph(1, "Same", 0.0, 1_000.0),
            paragraph(2, "Beta", 2_000.0, 3_000.0),
            paragraph(9, "Number", 4_000.0, 5_000.0),
        ]);

        let all = compare(&left, &right, &CompareOptions::default(), &[]);
        assert_eq!(
            kinds(&all),
            vec![
                CompareRowKind::Same,
                CompareRowKind::Changed,
                CompareRowKind::NumberOnly,
            ]
        );
        assert!(all.rows[2].differs.number);
        assert!(!all.rows[2].differs.text);
        assert_eq!(all.difference_count, 2);
        assert_eq!(all.text_difference_count, 1);

        let only_diff = compare(
            &left,
            &right,
            &CompareOptions {
                visual: CompareVisual::ShowOnlyDifferences,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(
            kinds(&only_diff),
            vec![CompareRowKind::Changed, CompareRowKind::NumberOnly]
        );
        assert_eq!(only_diff.all_count, 3);
        assert_eq!(only_diff.difference_count, 2);
        assert_eq!(only_diff.text_difference_count, 1);

        let only_text = compare(
            &left,
            &right,
            &CompareOptions {
                visual: CompareVisual::ShowOnlyDifferencesInText,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(kinds(&only_text), vec![CompareRowKind::Changed]);
        assert_eq!(only_text.rows[0].left, Some(1));
        assert_eq!(only_text.rows[0].right, Some(1));
        assert!(only_text.rows[0].differs.text);
        assert!(!only_text.rows[0].differs.number);
        assert_eq!(only_text.difference_count, 2);
        assert_eq!(only_text.text_difference_count, 1);

        let ignore_numbers = compare(
            &left,
            &right,
            &CompareOptions {
                ignore_numbering: true,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(ignore_numbers.difference_count, 1);
        assert_eq!(kinds(&ignore_numbers)[2], CompareRowKind::Same);
    }

    #[test]
    fn time_tolerance_widens_the_equality_check() {
        assert!(time_equal(10.0, 10.05));
        assert!(!time_equal(10.0, 10.2));
        assert!(time_same(0.0, 10.0, 10));
        assert!(time_same(0.0, 10.1, 10));
        assert!(!time_same(0.0, 10.2, 10));
        assert!(!time_same(0.0, 10.2, 0));

        let left = subtitle(vec![paragraph(1, "Line", 0.0, 1_000.0)]);
        let right = subtitle(vec![paragraph(1, "Line", 5.0, 1_005.0)]);
        let strict = compare(&left, &right, &CompareOptions::default(), &[]);
        assert_eq!(strict.difference_count, 1);
        let tolerant = compare(
            &left,
            &right,
            &CompareOptions {
                ignore_time_difference_ms: 10,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(tolerant.difference_count, 0);
        assert_eq!(kinds(&tolerant), vec![CompareRowKind::Same]);
    }

    #[test]
    fn normalization_strips_formatting_and_whitespace_as_configured() {
        assert_eq!(
            normalize_for_compare(" <i>Hello</i>  world ", false, false),
            "<i>Hello</i>  world"
        );
        assert_eq!(
            normalize_for_compare(" <i>Hello</i>  world ", true, false),
            "Hello  world"
        );
        assert_eq!(
            normalize_for_compare(" <i>Hello</i>  world ", true, true),
            "Helloworld"
        );
        assert_eq!(
            normalize_for_compare("{\\an8}Hello\\Nworld", true, false),
            "Hello\nworld"
        );

        let left = subtitle(vec![paragraph(1, "<i>Hello</i> world", 0.0, 1_000.0)]);
        let right = subtitle(vec![paragraph(1, "Hello world", 0.0, 1_000.0)]);
        let literal = compare(&left, &right, &CompareOptions::default(), &[]);
        assert_eq!(literal.difference_count, 1);
        let ignore_formatting = compare(
            &left,
            &right,
            &CompareOptions {
                ignore_formatting: true,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(ignore_formatting.difference_count, 0);

        let spaced = subtitle(vec![paragraph(1, "Hello   world", 0.0, 1_000.0)]);
        let plain = subtitle(vec![paragraph(1, "Hello world", 0.0, 1_000.0)]);
        let strict = compare(&spaced, &plain, &CompareOptions::default(), &[]);
        assert_eq!(strict.difference_count, 1);
        let ignore_ws = compare(
            &spaced,
            &plain,
            &CompareOptions {
                ignore_whitespace: true,
                ..CompareOptions::default()
            },
            &[],
        );
        assert_eq!(ignore_ws.difference_count, 0);
    }

    #[test]
    fn an_empty_side_reports_every_cue_as_one_file_only() {
        let right = subtitle(vec![
            paragraph(1, "Hello world", 0.0, 1_000.0),
            paragraph(2, "Second line", 2_000.0, 3_000.0),
        ]);
        let comparison = compare(
            &subtitle(Vec::new()),
            &right,
            &CompareOptions::default(),
            &[],
        );
        assert_eq!(comparison.all_count, 2);
        assert_eq!(
            kinds(&comparison),
            vec![CompareRowKind::OnlyRight, CompareRowKind::OnlyRight]
        );
        assert_eq!(comparison.difference_count, 2);
        assert_eq!(comparison.text_difference_count, 2);
        assert_eq!(comparison.total_words, 4);
        assert_eq!(comparison.words_changed, 4);
        assert!(comparison.rows.iter().all(|row| row.left.is_none()));
        assert!(
            comparison
                .rows
                .iter()
                .all(|row| row.differs == CellDiff::ALL)
        );

        let both_empty = compare(
            &subtitle(Vec::new()),
            &subtitle(Vec::new()),
            &CompareOptions::default(),
            &[],
        );
        assert!(both_empty.rows.is_empty());
        assert_eq!(both_empty.all_count, 0);
        assert_eq!(both_empty.difference_count, 0);
    }

    #[test]
    fn ordered_sync_points_drop_out_of_range_and_crossing_entries() {
        let points = [(2, 1), (0, 0), (0, 2), (1, 1), (5, 5), (2, 2)];
        assert_eq!(
            get_ordered_sync_points(&points, 3, 3),
            vec![(0, 0), (1, 1), (2, 2)]
        );
        assert!(get_ordered_sync_points(&[], 3, 3).is_empty());
    }

    #[test]
    fn sync_points_force_a_pair_and_mark_the_row() {
        let left = subtitle(vec![
            paragraph(1, "Alpha", 0.0, 1_000.0),
            paragraph(2, "Beta", 2_000.0, 3_000.0),
        ]);
        let right = subtitle(vec![
            paragraph(1, "Beta", 0.0, 1_000.0),
            paragraph(2, "Alpha", 2_000.0, 3_000.0),
        ]);

        let unforced = compare(&left, &right, &CompareOptions::default(), &[]);
        assert_eq!(unforced.rows.len(), 3);
        assert_eq!(unforced.difference_count, 3);
        assert!(unforced.rows.iter().all(|row| !row.is_sync_point));

        let forced = compare(&left, &right, &CompareOptions::default(), &[(1, 0)]);
        assert_eq!(
            kinds(&forced),
            vec![
                CompareRowKind::OnlyLeft,
                CompareRowKind::Changed,
                CompareRowKind::OnlyRight,
            ]
        );
        assert_eq!(forced.rows[1].left, Some(1));
        assert_eq!(forced.rows[1].right, Some(0));
        assert!(forced.rows[1].is_sync_point);
        assert!(!forced.rows[0].is_sync_point);
        assert!(!forced.rows[2].is_sync_point);
    }

    #[test]
    fn word_statistics_follow_the_csharp_split_and_advanced_diff() {
        assert_eq!(
            get_total_and_changed_words("Hello world", "Hello brave world", false, false, false),
            (3, 1)
        );
        assert_eq!(
            get_total_and_changed_words("Hello!", "Hello?", false, false, false),
            (2, 1)
        );
        assert_eq!(
            get_total_and_changed_words("one\ntwo", "one\ntwo", false, false, false),
            (3, 0)
        );
        assert_eq!(
            get_total_and_changed_words("one\ntwo", "one\ntwo", true, false, false),
            (2, 0)
        );
        assert_eq!(
            get_total_and_changed_words("ab", "ac", false, false, true),
            (2, 1)
        );
        assert_eq!(
            get_total_and_changed_words("<i>Hello</i> world", "Hello world", false, true, false),
            (2, 0)
        );
        assert_eq!(
            get_total_and_changed_words("", "Hello world", false, false, false),
            (2, 2)
        );
    }

    #[test]
    fn a_stretch_over_the_cell_cap_falls_back_to_time_alignment() {
        let left_paragraphs: Vec<Paragraph> = (0..501)
            .map(|i| {
                let start = i as f64 * 2_000.0;
                paragraph(i + 1, "same", start, start + 1_000.0)
            })
            .collect();
        let right_paragraphs: Vec<Paragraph> = (0..501)
            .map(|i| {
                let start = i as f64 * 2_000.0 + 200.0;
                paragraph(i + 1, "same", start, start + 1_600.0)
            })
            .collect();
        let comparison = compare(
            &subtitle(left_paragraphs),
            &subtitle(right_paragraphs),
            &CompareOptions::default(),
            &[],
        );
        assert_eq!(comparison.all_count, 501);
        for (index, row) in comparison.rows.iter().enumerate() {
            assert_eq!(row.left, Some(index));
            assert_eq!(row.right, Some(index));
            assert_eq!(row.kind, CompareRowKind::Changed);
            assert!(!row.differs.text);
            assert!(row.differs.start_time);
        }
        assert_eq!(comparison.text_difference_count, 0);
    }

    #[test]
    fn missing_row_kind_uses_side_and_letter_break_changes_words() {
        let left = subtitle(vec![paragraph(1, "ab", 0.0, 1_000.0)]);
        let right = subtitle(vec![paragraph(1, "ac", 0.0, 1_000.0)]);
        let options = CompareOptions {
            break_to_letters: true,
            ..CompareOptions::default()
        };
        let comparison = compare(&left, &right, &options, &[]);
        assert_eq!(comparison.total_words, 2);
        assert_eq!(comparison.words_changed, 1);
        assert_eq!(comparison.rows[0].kind, CompareRowKind::Changed);
    }
}
