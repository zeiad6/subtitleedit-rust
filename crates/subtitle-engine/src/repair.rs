//! Auto-fixes for the findings `crate::validation` reports.
//!
//! The checks in `validation` never change a document; this module is the
//! repair half. It ports the default behaviour of the C# "fix common errors"
//! rules the checks are named after: `FixOverlappingDisplayTimes`,
//! `FixShortDisplayTimes`, `FixLongDisplayTimes`, `FixShortGaps` and
//! `FixEmptyLines`.
//!
//! Where the C# rules depend on a setting that defaults to off, this port keeps
//! the default and says so:
//!
//! - a short cue is only ever made longer. The C#
//!   `FixShortDisplayTimesAllowMoveStartTime` branch moves start times, and it
//!   defaults to false, so nothing here moves a start time except the
//!   negative-duration rule, whose C# code also moves it;
//! - `min_gap_ms` defaults to the C# profile's 24 ms
//!   (`GeneralSettings.MinimumMillisecondsBetweenLines`), so the short-gap pass
//!   runs unless the threshold is edited to 0. The pass walks the cues in
//!   start-time order, the order [`crate::validation`] measures the gap in, so a
//!   finding the checks report is a finding the repair can reach;
//! - the line-shape repair is this port's own, not the C#
//!   `Utilities.AutoBreakLine`, which needs a language for dialog detection and
//!   keeps continuation styles. It splits a long line at the space nearest the
//!   middle and merges surplus lines onto the last kept one, and it only
//!   rewrites a cue whose text carries no tags, so no styling is lost.
//!
//! A cue whose visible text is empty is skipped by every timing pass: it cannot
//! be timed, and it is removed at the end, which is last because it renumbers
//! nothing but does move the paragraphs after it.

use core::{Paragraph, Subtitle, TimeCode};

use crate::validation::{ValidationRules, visible_text};

/// The C# profile's optimal characters per second, the rate
/// `GetOptimalDisplayMilliseconds` measures a cue against.
const OPTIMAL_CHARACTERS_PER_SECOND: f64 = 15.0;

/// The rate the C# helper falls back to when a configured one is out of range.
const FALLBACK_CHARACTERS_PER_SECOND: f64 = 14.7;

/// What one applied repair was about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairKind {
    /// A cue that ended before it starts was given a usable span.
    NegativeDuration,
    /// Two cues overlapped; one of them moved to clear the other.
    Overlap,
    /// The gap to the previous cue was smaller than the minimum and that cue
    /// was pulled back.
    ShortGap,
    /// A cue shorter than the minimum, or reading too fast, was extended.
    ShortDuration,
    /// A cue longer than the maximum was shortened.
    LongDuration,
    /// Empty lines at the top or bottom of a cue were removed, or a doubled
    /// line break inside one was collapsed.
    EmptyLines,
    /// A cue with more lines than the maximum was rebalanced.
    TooManyLines,
    /// A line longer than the maximum was split.
    LineTooLong,
    /// A cue whose visible text was empty was removed.
    EmptyCue,
}

/// One repair that was applied to a cue.
#[derive(Clone, Debug, PartialEq)]
pub struct Repair {
    /// Zero-based index into `Subtitle::paragraphs` before the repair pass.
    pub paragraph_index: usize,
    /// The cue's own number, which is what the user sees.
    pub paragraph_number: i32,
    /// What was repaired.
    pub kind: RepairKind,
}

impl Repair {
    /// A sentence a user can read, without a UI toolkit.
    pub fn message(&self) -> String {
        let number = self.paragraph_number;
        match self.kind {
            RepairKind::NegativeDuration => {
                format!("Cue {number} ended before it started: span repaired")
            }
            RepairKind::Overlap => {
                format!("Cue {number} overlapped the previous cue: timing repaired")
            }
            RepairKind::ShortGap => {
                format!("Cue {number} sat too close to the previous cue: gap repaired")
            }
            RepairKind::ShortDuration => {
                format!("Cue {number} was too short: display time extended")
            }
            RepairKind::LongDuration => {
                format!("Cue {number} was too long: display time shortened")
            }
            RepairKind::EmptyLines => format!("Cue {number} had empty lines: removed"),
            RepairKind::TooManyLines => format!("Cue {number} had too many lines: rebalanced"),
            RepairKind::LineTooLong => format!("Cue {number} had a long line: split"),
            RepairKind::EmptyCue => format!("Cue {number} had no visible text: removed"),
        }
    }
}

/// A finding the repair pass could not fix, with the reason it gave up.
#[derive(Clone, Debug, PartialEq)]
pub struct UnresolvedRepair {
    /// Zero-based index into `Subtitle::paragraphs` before the repair pass.
    pub paragraph_index: usize,
    /// The cue's own number.
    pub paragraph_number: i32,
    /// What could not be repaired.
    pub kind: RepairKind,
    /// Why no repair was possible.
    pub reason: UnresolvedReason,
}

impl UnresolvedRepair {
    /// A sentence a user can read, without a UI toolkit.
    pub fn message(&self) -> String {
        let number = self.paragraph_number;
        match (self.kind, self.reason) {
            (RepairKind::NegativeDuration, UnresolvedReason::NoRoom) => format!(
                "Cue {number} ends before it starts and the neighbouring cues leave no room to repair it"
            ),
            (RepairKind::Overlap, UnresolvedReason::NoRoom) => format!(
                "Cue {number} overlaps the previous cue and neither can give up time without breaking its own limits"
            ),
            (RepairKind::ShortDuration, UnresolvedReason::NoRoom) => format!(
                "Cue {number} is still too short: the next cue starts before the minimum display time"
            ),
            (RepairKind::ShortDuration, UnresolvedReason::StillTooFast) => format!(
                "Cue {number} still reads too fast: the next cue leaves no room to extend it"
            ),
            (RepairKind::LineTooLong | RepairKind::TooManyLines, UnresolvedReason::NoBreak) => {
                format!("Cue {number} has a line with no space to break at, so it cannot be split")
            }
            (
                RepairKind::LineTooLong | RepairKind::TooManyLines,
                UnresolvedReason::TagsUnsupported,
            ) => format!(
                "Cue {number} carries tags: the line-shape repair only rewrites plain text, so it was left alone"
            ),
            (kind, reason) => {
                format!("Cue {number} could not be repaired: {kind:?} ({reason:?})")
            }
        }
    }
}

/// Why a repair was not applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnresolvedReason {
    /// The neighbouring cues leave no room for the change.
    NoRoom,
    /// The cue reads too fast even at the longest duration available.
    StillTooFast,
    /// A line has no space to break at.
    NoBreak,
    /// The cue carries tags, and this repair only rewrites plain text.
    TagsUnsupported,
}

/// The outcome of one [`repair`] pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepairReport {
    /// Every repair that was applied, in the order it happened.
    pub applied: Vec<Repair>,
    /// Findings that stayed unfixed, with the reason.
    pub unresolved: Vec<UnresolvedRepair>,
}

impl RepairReport {
    /// Whether anything was changed or reported.
    pub fn is_empty(&self) -> bool {
        self.applied.is_empty() && self.unresolved.is_empty()
    }

    /// How many repairs were applied.
    pub fn applied_count(&self) -> usize {
        self.applied.len()
    }

    /// How many findings could not be repaired.
    pub fn unresolved_count(&self) -> usize {
        self.unresolved.len()
    }
}

/// Repair a document in place, then report what changed.
///
/// The passes run in a fixed order, each reading the times and text the
/// previous pass wrote: empty lines inside a cue, negative durations,
/// overlaps, short gaps, short durations, long durations, line shapes, and
/// finally empty-cue removal, which is last because it moves the paragraphs
/// after it.
///
/// Comment cues are never touched, and a cue that is already clean keeps its
/// text byte for byte.
pub fn repair(subtitle: &mut Subtitle, rules: &ValidationRules) -> RepairReport {
    let mut report = RepairReport::default();
    fix_empty_lines_inside_cues(subtitle, rules, &mut report);
    fix_negative_durations(subtitle, rules, &mut report);
    fix_overlaps(subtitle, rules, &mut report);
    fix_short_gaps(subtitle, rules, &mut report);
    fix_short_durations(subtitle, rules, &mut report);
    fix_long_durations(subtitle, rules, &mut report);
    fix_line_shapes(subtitle, rules, &mut report);
    remove_empty_cues(subtitle, rules, &mut report);
    report
}

/// The C# `GetOptimalDisplayMilliseconds`: characters over a rate, with the
/// 1.2 short-text stretch, the 1680 ms flat middle band, the 0.96 long-text
/// compression and the configured duration limits.
fn optimal_display_ms(text: &str, characters_per_second: f64, rules: &ValidationRules) -> f64 {
    let rate = if !(2.0..=100.0).contains(&characters_per_second) {
        FALLBACK_CHARACTERS_PER_SECOND
    } else {
        characters_per_second
    };
    let characters = rules.character_count.count(text, true);
    let mut duration = characters / rate * TimeCode::BASE_UNIT;
    if duration < 1_400.0 {
        duration *= 1.2;
    } else if duration < 1_400.0 * 1.2 {
        duration = 1_400.0 * 1.2;
    } else if duration > 2_900.0 {
        duration = (duration * 0.96).max(2_900.0);
    }
    duration.clamp(rules.min_duration_ms, rules.max_duration_ms)
}

/// The visible text of a cue, or `None` when the cue is a comment or has no
/// visible text at all, which every text and timing pass skips.
fn repairable_text(paragraph: &Paragraph, rules: &ValidationRules) -> Option<String> {
    if paragraph.is_comment {
        return None;
    }
    let text = visible_text(&paragraph.text, rules.ignore_assa_comment_blocks);
    if text.trim().is_empty() {
        return None;
    }
    Some(text)
}

fn is_sentinel(paragraph: &Paragraph) -> bool {
    paragraph.start_time.is_max_time() || paragraph.end_time.is_max_time()
}

fn set_end(paragraph: &mut Paragraph, milliseconds: f64) {
    paragraph.end_time = TimeCode::new(milliseconds);
}

fn set_start(paragraph: &mut Paragraph, milliseconds: f64) {
    paragraph.start_time = TimeCode::new(milliseconds);
}

fn start_of(paragraph: &Paragraph) -> f64 {
    paragraph.start_time.total_milliseconds()
}

fn end_of(paragraph: &Paragraph) -> f64 {
    paragraph.end_time.total_milliseconds()
}

/// The start time of the next cue, ignoring the "no time" sentinel.
fn next_start_of(subtitle: &Subtitle, index: usize) -> Option<f64> {
    subtitle
        .paragraphs
        .get(index + 1)
        .filter(|next| !is_sentinel(next))
        .map(start_of)
}

/// The end time of the previous cue, ignoring the "no time" sentinel.
fn previous_end_of(subtitle: &Subtitle, index: usize) -> Option<f64> {
    if index == 0 {
        return None;
    }
    subtitle
        .paragraphs
        .get(index - 1)
        .filter(|previous| !is_sentinel(previous))
        .map(end_of)
}

/// `FixEmptyLines`, text half: drop leading and trailing line breaks and
/// collapse a doubled break inside a cue. Tags are left alone, because only
/// line breaks move.
fn fix_empty_lines_inside_cues(
    subtitle: &mut Subtitle,
    _rules: &ValidationRules,
    report: &mut RepairReport,
) {
    for index in 0..subtitle.paragraphs.len() {
        let paragraph = &subtitle.paragraphs[index];
        if paragraph.is_comment || paragraph.text.is_empty() {
            continue;
        }
        let original = paragraph.text.clone();
        let mut text = original.trim_matches('\n').to_string();
        while text.contains("\n\n") {
            text = text.replace("\n\n", "\n");
        }
        if text != original {
            subtitle.paragraphs[index].text = text;
            report.applied.push(Repair {
                paragraph_index: index,
                paragraph_number: subtitle.paragraphs[index].number,
                kind: RepairKind::EmptyLines,
            });
        }
    }
}

/// `FixOverlappingDisplayTimes`, negative-duration half.
///
/// A cue that ends before it starts gets 90% of the span its text reads in at
/// the optimal rate; failing that, 500 ms; failing that, it is moved to end one
/// millisecond before the next cue.
fn fix_negative_durations(
    subtitle: &mut Subtitle,
    rules: &ValidationRules,
    report: &mut RepairReport,
) {
    for index in 0..subtitle.paragraphs.len() {
        let paragraph = &subtitle.paragraphs[index];
        if repairable_text(paragraph, rules).is_none() || is_sentinel(paragraph) {
            continue;
        }
        if end_of(paragraph) >= start_of(paragraph) {
            continue;
        }

        let start = start_of(paragraph);
        let wanted =
            optimal_display_ms(&paragraph.text, OPTIMAL_CHARACTERS_PER_SECOND, rules) * 0.9;
        let next_start = next_start_of(subtitle, index);
        let previous_end = previous_end_of(subtitle, index);
        let mut repaired: Option<f64> = None;
        let mut moved: Option<(f64, f64)> = None;

        if next_start.is_none_or(|next| next > start + wanted) {
            repaired = Some(start + wanted);
        } else if next_start.is_some_and(|next| next > start + 500.0) {
            repaired = Some(start + 500.0);
        } else if let Some(next) = next_start
            && previous_end.is_none_or(|end| next - wanted > end)
        {
            moved = Some((next - wanted, next - 1.0));
        }

        let number = subtitle.paragraphs[index].number;
        if let Some(end) = repaired {
            set_end(&mut subtitle.paragraphs[index], end);
            report.applied.push(Repair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::NegativeDuration,
            });
        } else if let Some((start, end)) = moved {
            set_start(&mut subtitle.paragraphs[index], start);
            set_end(&mut subtitle.paragraphs[index], end);
            report.applied.push(Repair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::NegativeDuration,
            });
        } else {
            report.unresolved.push(UnresolvedRepair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::NegativeDuration,
                reason: UnresolvedReason::NoRoom,
            });
        }
    }
}

/// `FixOverlappingDisplayTimes`, overlap half.
///
/// Cues are compared with the previous cue in document order, the same order
/// the overlap check uses. The ladder is the C# one: shorten the previous cue
/// when its own optimal time already fits before the next start, otherwise
/// split the overlap between the two when both still fit, otherwise push the
/// later cue after the previous one, and report the pair when none of that
/// leaves both cues displayable.
fn fix_overlaps(subtitle: &mut Subtitle, rules: &ValidationRules, report: &mut RepairReport) {
    for index in 1..subtitle.paragraphs.len() {
        let paragraph = &subtitle.paragraphs[index];
        if repairable_text(paragraph, rules).is_none() || is_sentinel(paragraph) {
            continue;
        }
        let previous = &subtitle.paragraphs[index - 1];
        if repairable_text(previous, rules).is_none() || is_sentinel(previous) {
            continue;
        }

        let overlap = end_of(previous) - start_of(paragraph);
        if overlap <= 0.0 {
            continue;
        }

        let previous_text = previous.text.clone();
        let current_text = paragraph.text.clone();
        let previous_optimal =
            optimal_display_ms(&previous_text, OPTIMAL_CHARACTERS_PER_SECOND, rules);
        let current_optimal =
            optimal_display_ms(&current_text, OPTIMAL_CHARACTERS_PER_SECOND, rules);
        let previous_wanted =
            optimal_display_ms(&previous_text, rules.max_characters_per_second, rules);
        let current_wanted =
            optimal_display_ms(&current_text, rules.max_characters_per_second, rules);
        let previous_duration = end_of(previous) - start_of(previous);
        let current_duration = end_of(paragraph) - start_of(paragraph);
        let half = overlap / 2.0;
        let room_before = start_of(paragraph) - start_of(previous);
        let room_after = end_of(paragraph) - end_of(previous);
        let previous_end = end_of(previous);
        let current_start = start_of(paragraph);
        let number = paragraph.number;

        enum Move {
            PreviousEnd(f64),
            Split,
            CurrentStart(f64),
        }

        let action = if previous_optimal <= room_before {
            Some(Move::PreviousEnd(current_start - 1.0))
        } else if current_optimal <= current_duration - half
            && previous_optimal <= previous_duration - half
        {
            Some(Move::Split)
        } else if current_optimal <= room_after {
            Some(Move::CurrentStart(previous_end + 1.0))
        } else if current_wanted <= current_duration - half
            && previous_wanted <= previous_duration - half
        {
            Some(Move::Split)
        } else if previous_wanted <= room_before {
            Some(Move::PreviousEnd(current_start - 1.0))
        } else if current_wanted <= room_after {
            Some(Move::CurrentStart(previous_end + 1.0))
        } else if (current_start - previous_end).abs() < 10.0 && current_duration > 1.0 {
            Some(Move::Split)
        } else {
            None
        };

        match action {
            Some(Move::PreviousEnd(end)) => {
                set_end(&mut subtitle.paragraphs[index - 1], end);
                report.applied.push(Repair {
                    paragraph_index: index,
                    paragraph_number: number,
                    kind: RepairKind::Overlap,
                });
            }
            Some(Move::CurrentStart(start)) => {
                set_start(&mut subtitle.paragraphs[index], start);
                report.applied.push(Repair {
                    paragraph_index: index,
                    paragraph_number: number,
                    kind: RepairKind::Overlap,
                });
            }
            Some(Move::Split) => {
                let split_end = previous_end - half;
                set_end(&mut subtitle.paragraphs[index - 1], split_end);
                set_start(&mut subtitle.paragraphs[index], split_end + 1.0);
                report.applied.push(Repair {
                    paragraph_index: index,
                    paragraph_number: number,
                    kind: RepairKind::Overlap,
                });
            }
            None => report.unresolved.push(UnresolvedRepair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::Overlap,
                reason: UnresolvedReason::NoRoom,
            }),
        }
    }
}

/// `FixShortGaps`: pull the earlier cue back so the gap reaches the configured
/// minimum.
///
/// The pass walks the cues in start-time order, the order
/// [`crate::validation`] measures the gap in, so an out-of-order document
/// reports a gap the repair can actually reach. The rules default the minimum
/// to the C# profile's 24 ms; set it to 0 to leave tight joins alone.
fn fix_short_gaps(subtitle: &mut Subtitle, rules: &ValidationRules, report: &mut RepairReport) {
    if rules.min_gap_ms <= 0.0 {
        return;
    }
    let order = start_time_order(subtitle);
    for pair in order.windows(2) {
        let (index, next_index) = (pair[0], pair[1]);
        let paragraph = &subtitle.paragraphs[index];
        let next = &subtitle.paragraphs[next_index];
        if repairable_text(paragraph, rules).is_none() || is_sentinel(paragraph) {
            continue;
        }
        if repairable_text(next, rules).is_none() || is_sentinel(next) {
            continue;
        }
        let gap = start_of(next) - end_of(paragraph);
        if !(0.0..rules.min_gap_ms).contains(&gap) {
            continue;
        }
        let wanted_end = start_of(next) - rules.min_gap_ms;
        let number = paragraph.number;
        let start = start_of(paragraph);
        if wanted_end >= start {
            set_end(&mut subtitle.paragraphs[index], wanted_end);
            report.applied.push(Repair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::ShortGap,
            });
        }
    }
}

/// Paragraph indices in start-time order, with document order breaking ties.
///
/// Comments are skipped: they carry no time a viewer sees and cannot be
/// repaired. This is the order the spacing check measures in, so the check and
/// the repair agree on which cue follows which.
fn start_time_order(subtitle: &Subtitle) -> Vec<usize> {
    let mut ordered: Vec<(f64, usize)> = subtitle
        .paragraphs
        .iter()
        .enumerate()
        .filter(|(_, paragraph)| !paragraph.is_comment)
        .map(|(index, paragraph)| (paragraph.start_time.total_milliseconds(), index))
        .collect();
    ordered.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    ordered.into_iter().map(|(_, index)| index).collect()
}

/// `FixShortDisplayTimes`, without the start-time branch the C# setting keeps
/// off by default: a cue is extended to the minimum duration, or to the
/// duration its reading speed allows, when the next cue leaves the room.
fn fix_short_durations(
    subtitle: &mut Subtitle,
    rules: &ValidationRules,
    report: &mut RepairReport,
) {
    for index in 0..subtitle.paragraphs.len() {
        let paragraph = &subtitle.paragraphs[index];
        let Some(text) = repairable_text(paragraph, rules) else {
            continue;
        };
        if is_sentinel(paragraph) {
            continue;
        }
        let duration = end_of(paragraph) - start_of(paragraph);
        if duration < 0.0 {
            continue;
        }

        let characters = rules.character_count.count_visible(text.trim(), true);
        let fastest = (characters / rules.max_characters_per_second * TimeCode::BASE_UNIT).ceil();
        let wanted = rules.min_duration_ms.max(fastest);
        if duration >= wanted {
            continue;
        }

        let wanted_end = start_of(paragraph) + wanted;
        let number = paragraph.number;
        let room = next_start_of(subtitle, index)
            .is_none_or(|start| wanted_end + rules.min_gap_ms < start);
        if room {
            set_end(&mut subtitle.paragraphs[index], wanted_end);
            report.applied.push(Repair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::ShortDuration,
            });
        } else {
            let reason = if duration < rules.min_duration_ms {
                UnresolvedReason::NoRoom
            } else {
                UnresolvedReason::StillTooFast
            };
            report.unresolved.push(UnresolvedRepair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::ShortDuration,
                reason,
            });
        }
    }
}

/// `FixLongDisplayTimes`: cap a cue at the configured maximum, or at the
/// optimal time its text needs, whichever is shorter.
fn fix_long_durations(subtitle: &mut Subtitle, rules: &ValidationRules, report: &mut RepairReport) {
    for index in 0..subtitle.paragraphs.len() {
        let paragraph = &subtitle.paragraphs[index];
        if repairable_text(paragraph, rules).is_none() || is_sentinel(paragraph) {
            continue;
        }
        let duration = end_of(paragraph) - start_of(paragraph);
        let optimal = optimal_display_ms(&paragraph.text, OPTIMAL_CHARACTERS_PER_SECOND, rules);
        let number = paragraph.number;
        if duration > rules.max_duration_ms {
            let end = start_of(paragraph) + rules.max_duration_ms;
            set_end(&mut subtitle.paragraphs[index], end);
            report.applied.push(Repair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::LongDuration,
            });
        } else if optimal < duration {
            let end = start_of(paragraph) + optimal;
            set_end(&mut subtitle.paragraphs[index], end);
            report.applied.push(Repair {
                paragraph_index: index,
                paragraph_number: number,
                kind: RepairKind::LongDuration,
            });
        }
    }
}

/// The line-shape repair: surplus lines are merged onto the last kept one and a
/// long line is split at the space nearest its middle.
///
/// The cue is only rewritten when its text carries no tags, because the repair
/// works on the visible lines; a tagged cue is reported unfixed instead of
/// losing its styling.
fn fix_line_shapes(subtitle: &mut Subtitle, rules: &ValidationRules, report: &mut RepairReport) {
    for index in 0..subtitle.paragraphs.len() {
        let paragraph = &subtitle.paragraphs[index];
        let Some(text) = repairable_text(paragraph, rules) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        let kind = if lines.len() > rules.max_lines {
            RepairKind::TooManyLines
        } else {
            RepairKind::LineTooLong
        };
        if kind == RepairKind::LineTooLong {
            let longest = lines
                .iter()
                .map(|line| rules.character_count.count_visible(line, false))
                .fold(0.0, f64::max);
            if longest <= rules.max_line_length {
                continue;
            }
        }

        let number = paragraph.number;
        if paragraph.text != text {
            report.unresolved.push(UnresolvedRepair {
                paragraph_index: index,
                paragraph_number: number,
                kind,
                reason: UnresolvedReason::TagsUnsupported,
            });
            continue;
        }

        // Both halves of the repair stand on their own: a merge that brings the
        // cue inside the line limit is applied even when no split is left.
        let mut merged = merge_lines(&lines, rules.max_lines);
        let merged_lines = merged != paragraph.text;
        let split = split_longest(&mut merged, rules);

        if merged_lines || split {
            subtitle.paragraphs[index].text = merged;
            if merged_lines {
                report.applied.push(Repair {
                    paragraph_index: index,
                    paragraph_number: number,
                    kind: RepairKind::TooManyLines,
                });
            }
            if split {
                report.applied.push(Repair {
                    paragraph_index: index,
                    paragraph_number: number,
                    kind: RepairKind::LineTooLong,
                });
            }
            // A merge can still leave a line the split could not break: report
            // that rather than presenting the merge as the whole repair.
            if !split
                && let Some(longest) = subtitle.paragraphs[index]
                    .text
                    .lines()
                    .map(|line| rules.character_count.count_visible(line, false))
                    .max_by(|left, right| {
                        left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal)
                    })
                && longest > rules.max_line_length
            {
                report.unresolved.push(UnresolvedRepair {
                    paragraph_index: index,
                    paragraph_number: number,
                    kind: RepairKind::LineTooLong,
                    reason: UnresolvedReason::NoBreak,
                });
            }
        } else {
            report.unresolved.push(UnresolvedRepair {
                paragraph_index: index,
                paragraph_number: number,
                kind,
                reason: UnresolvedReason::NoBreak,
            });
        }
    }
}

/// Keep the first `maximum` lines and join the rest onto the last one.
fn merge_lines(lines: &[&str], maximum: usize) -> String {
    if lines.len() <= maximum {
        return lines.join("\n");
    }
    let kept = lines.len().min(maximum);
    let mut merged: Vec<String> = lines[..kept]
        .iter()
        .map(|line| (*line).to_string())
        .collect();
    let extra = lines[kept..].join(" ");
    if !extra.trim().is_empty() {
        let last = merged.last_mut().expect("kept at least one line");
        if last.trim().is_empty() {
            *last = extra;
        } else {
            last.push(' ');
            last.push_str(&extra);
        }
    }
    merged.join("\n")
}

/// Split the longest over-long line at the space closest to its middle.
///
/// Returns whether the text changed.
fn split_longest(text: &mut String, rules: &ValidationRules) -> bool {
    let longest = text
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            rules.character_count.count_visible(line, false) > rules.max_line_length
        })
        .max_by(|left, right| {
            let left_length = rules.character_count.count_visible(left.1, false);
            let right_length = rules.character_count.count_visible(right.1, false);
            left_length
                .partial_cmp(&right_length)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index);
    let Some(longest) = longest else {
        return false;
    };

    let lines: Vec<&str> = text.lines().collect();
    let line = lines[longest];
    let middle = line.chars().count() / 2;
    let mut best: Option<(usize, usize)> = None;
    for (offset, _) in line.char_indices() {
        if !line[offset..].starts_with(' ') {
            continue;
        }
        // Distance from the middle in characters, not bytes: a byte offset
        // would bias the break toward the ASCII half of the line.
        let position = line[..offset].chars().count();
        let distance = position.abs_diff(middle);
        if best.is_none_or(|(_, closest)| distance < closest) {
            best = Some((offset, distance));
        }
    }
    let Some((offset, _)) = best else {
        return false;
    };

    let head = line[..offset].trim_end();
    let tail = line[offset..].trim_start();
    if head.is_empty() || tail.is_empty() {
        return false;
    }
    let mut rebuilt: Vec<String> = Vec::with_capacity(lines.len() + 1);
    for (index, existing) in lines.iter().enumerate() {
        if index == longest {
            rebuilt.push(head.to_string());
            rebuilt.push(tail.to_string());
        } else {
            rebuilt.push((*existing).to_string());
        }
    }
    *text = rebuilt.join("\n");
    true
}

/// `FixEmptyLines`, cue half: remove a cue whose visible text is empty.
///
/// Removal runs last and walks backwards, so the paragraph indices the earlier
/// passes recorded are the ones the caller saw.
fn remove_empty_cues(subtitle: &mut Subtitle, rules: &ValidationRules, report: &mut RepairReport) {
    for index in (0..subtitle.paragraphs.len()).rev() {
        let paragraph = &subtitle.paragraphs[index];
        if repairable_text(paragraph, rules).is_some() {
            continue;
        }
        if paragraph.is_comment {
            continue;
        }
        let number = paragraph.number;
        subtitle.paragraphs.remove(index);
        report.applied.push(Repair {
            paragraph_index: index,
            paragraph_number: number,
            kind: RepairKind::EmptyCue,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validation::{CharacterCountStrategy, ValidationIssueKind, validate_with};

    fn cue(number: i32, text: &str, start: f64, end: f64) -> Paragraph {
        Paragraph {
            number,
            ..Paragraph::new(
                number,
                text.to_string(),
                TimeCode::new(start),
                TimeCode::new(end),
            )
        }
    }

    fn subtitle(paragraphs: Vec<Paragraph>) -> Subtitle {
        Subtitle::new(paragraphs)
    }

    fn times(subtitle: &Subtitle) -> Vec<(f64, f64)> {
        subtitle
            .paragraphs
            .iter()
            .map(|p| {
                (
                    p.start_time.total_milliseconds(),
                    p.end_time.total_milliseconds(),
                )
            })
            .collect()
    }

    fn kinds(report: &RepairReport) -> Vec<RepairKind> {
        report.applied.iter().map(|repair| repair.kind).collect()
    }

    #[test]
    fn a_clean_document_is_left_alone() {
        let mut document = subtitle(vec![
            cue(1, "Hello there", 0.0, 1_000.0),
            cue(2, "General Kenobi", 2_000.0, 3_120.0),
        ]);
        let before = document.clone();
        let report = repair(&mut document, &ValidationRules::default());
        assert!(report.is_empty());
        assert_eq!(document, before);
    }

    #[test]
    fn a_negative_duration_is_given_the_span_its_text_reads_in() {
        let mut document = subtitle(vec![cue(1, "Hello there now", 4_000.0, 1_000.0)]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::NegativeDuration]);
        // Fifteen characters at the 15 cps optimal rate read as 1200 ms, and
        // the negative rule takes 90% of it, which is already above the
        // one-second minimum so no duration pass follows.
        assert_eq!(times(&document), vec![(4_000.0, 5_080.0)]);
        assert!(
            validate_with(&document, &ValidationRules::default())
                .iter()
                .all(|issue| !matches!(issue.kind, ValidationIssueKind::NegativeDuration { .. }))
        );
    }

    #[test]
    fn a_negative_duration_boxed_in_by_neighbours_is_reported_unfixed() {
        let mut document = subtitle(vec![
            cue(1, "First", 0.0, 1_000.0),
            cue(2, "Second", 1_100.0, 1_050.0),
            cue(3, "Third and final", 1_100.0, 2_300.0),
        ]);
        let report = repair(&mut document, &ValidationRules::default());
        assert!(report.applied.is_empty());
        assert_eq!(report.unresolved.len(), 1);
        assert_eq!(report.unresolved[0].reason, UnresolvedReason::NoRoom);
    }

    #[test]
    fn an_overlap_is_cleared_when_the_previous_cue_fits_the_room_before_it() {
        let mut document = subtitle(vec![
            cue(1, "Hello", 0.0, 1_000.0),
            cue(2, "General Kenobi", 999.0, 2_112.0),
        ]);
        // Clearing the overlap leaves the cues touching, and the C# profile's
        // 24 ms minimum gap then pulls the first cue back once more.
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(
            kinds(&report),
            vec![RepairKind::Overlap, RepairKind::ShortGap]
        );
        let (_, previous_end) = times(&document)[0];
        let (current_start, _) = times(&document)[1];
        assert!(previous_end < current_start);
        assert!(
            validate_with(&document, &ValidationRules::default())
                .iter()
                .all(|issue| !matches!(issue.kind, ValidationIssueKind::Overlap { .. }))
        );
    }

    #[test]
    fn an_overlap_that_neither_cue_can_give_up_is_reported_unfixed() {
        // The previous cue is already at its one-second minimum, the overlap is
        // more than ten milliseconds, and the later cue's own optimal time is
        // longer than either the room it has left or half of its duration.
        let mut document = subtitle(vec![
            cue(1, "Hello there", 0.0, 1_000.0),
            cue(2, "General Kenobi is here", 985.0, 1_985.0),
        ]);
        let report = repair(&mut document, &ValidationRules::default());
        assert!(report.applied.is_empty());
        assert_eq!(report.unresolved.len(), 1);
        assert_eq!(report.unresolved[0].kind, RepairKind::Overlap);
        assert_eq!(report.unresolved[0].reason, UnresolvedReason::NoRoom);
    }

    #[test]
    fn a_short_cue_is_extended_when_the_next_one_leaves_room() {
        let mut document = subtitle(vec![
            cue(1, "Hi", 0.0, 200.0),
            cue(2, "Next", 5_000.0, 6_000.0),
        ]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::ShortDuration]);
        assert_eq!(times(&document)[0], (0.0, 1_000.0));
    }

    #[test]
    fn a_short_cue_boxed_in_by_the_next_one_is_reported_unfixed() {
        let mut document = subtitle(vec![
            cue(1, "Hi", 0.0, 200.0),
            cue(2, "Next", 300.0, 1_300.0),
        ]);
        let report = repair(&mut document, &ValidationRules::default());
        assert!(report.applied.is_empty());
        assert_eq!(report.unresolved[0].kind, RepairKind::ShortDuration);
        assert_eq!(report.unresolved[0].reason, UnresolvedReason::NoRoom);
    }

    #[test]
    fn a_fast_cue_is_extended_to_the_duration_its_reading_speed_allows() {
        // Thirty-six characters at the 25 cps limit need 1440 ms; the cue has
        // 800 ms, and its own 2400 ms optimal time is longer than either, so
        // no duration pass follows the extension.
        let mut document = subtitle(vec![
            cue(1, "Thirty characters of text right here", 0.0, 800.0),
            cue(2, "Next", 9_000.0, 10_000.0),
        ]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::ShortDuration]);
        assert_eq!(times(&document)[0], (0.0, 1_440.0));
    }

    #[test]
    fn a_long_cue_is_capped_at_the_configured_maximum() {
        let mut document = subtitle(vec![cue(1, "Hello", 0.0, 20_000.0)]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::LongDuration]);
        assert_eq!(times(&document), vec![(0.0, 8_000.0)]);
    }

    #[test]
    fn a_long_cue_is_capped_at_its_optimal_time_before_the_maximum() {
        // Two characters read as 1000 ms optimal, well under the 8 s maximum.
        let mut document = subtitle(vec![cue(1, "Hi", 0.0, 6_000.0)]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::LongDuration]);
        assert_eq!(times(&document), vec![(0.0, 1_000.0)]);
    }

    #[test]
    fn a_short_gap_is_only_repaired_when_the_minimum_is_configured() {
        // Both cues hold twenty-one characters, which read as 1680 ms at the
        // optimal rate, so no duration pass fires and only the gap can change.
        let mut document = subtitle(vec![
            cue(1, "Twenty chars here now", 0.0, 1_680.0),
            cue(2, "Twenty chars here now", 1_690.0, 3_370.0),
        ]);
        // With the minimum switched off the gap is left alone, which is what a
        // profile that sets `min_gap_ms` to 0 asks for.
        let rules = ValidationRules {
            min_gap_ms: 0.0,
            ..ValidationRules::default()
        };
        let report = repair(&mut document, &rules);
        assert_eq!(report.applied.len(), 0);
        assert_eq!(times(&document), vec![(0.0, 1_680.0), (1_690.0, 3_370.0)]);

        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::ShortGap]);
        assert_eq!(times(&document), vec![(0.0, 1_666.0), (1_690.0, 3_370.0)]);
    }

    #[test]
    fn a_long_line_is_split_at_the_space_nearest_its_middle() {
        let mut document = subtitle(vec![cue(
            1,
            "This single line holds far more characters than one line should",
            0.0,
            4_000.0,
        )]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::LineTooLong]);
        let text = &document.paragraphs[0].text;
        assert_eq!(text.lines().count(), 2);
        let rules = ValidationRules::default();
        let lengths: Vec<f64> = text
            .lines()
            .map(|line| rules.character_count.count_visible(line, false))
            .collect();
        assert!(
            lengths
                .iter()
                .all(|length| *length <= rules.max_line_length)
        );
        assert!(
            validate_with(&document, &rules)
                .iter()
                .all(|issue| !matches!(issue.kind, ValidationIssueKind::LineTooLong { .. }))
        );
    }

    #[test]
    fn a_line_with_no_space_cannot_be_split_and_is_reported_unfixed() {
        let unbroken = "a".repeat(50);
        // Fifty characters read as 3200 ms optimal, so the cue already sits at
        // its longest sensible time and only the line shape is left.
        let mut document = subtitle(vec![cue(1, &unbroken, 0.0, 3_200.0)]);
        let report = repair(&mut document, &ValidationRules::default());
        assert!(report.applied.is_empty());
        assert_eq!(report.unresolved[0].kind, RepairKind::LineTooLong);
        assert_eq!(report.unresolved[0].reason, UnresolvedReason::NoBreak);
    }

    #[test]
    fn a_tagged_cue_with_a_long_line_keeps_its_tags() {
        // The visible line is long, but the cue's text carries an SSA override
        // block the repair cannot rewrite without dropping it.
        let mut document = subtitle(vec![cue(
            1,
            "{\\i1}This single line holds far more characters than one line should{\\i0}",
            0.0,
            4_000.0,
        )]);
        let report = repair(&mut document, &ValidationRules::default());
        assert!(report.applied.is_empty());
        assert_eq!(report.unresolved[0].kind, RepairKind::LineTooLong);
        assert_eq!(
            report.unresolved[0].reason,
            UnresolvedReason::TagsUnsupported
        );
        assert_eq!(
            document.paragraphs[0].text,
            "{\\i1}This single line holds far more characters than one line should{\\i0}"
        );
    }

    #[test]
    fn surplus_lines_are_merged_onto_the_last_kept_one() {
        let mut document = subtitle(vec![cue(1, "One\nTwo\nThree", 0.0, 1_000.0)]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::TooManyLines]);
        assert_eq!(document.paragraphs[0].text, "One\nTwo Three");
    }

    #[test]
    fn leading_and_trailing_line_breaks_and_doubled_breaks_go() {
        let mut document = subtitle(vec![
            cue(1, "\nHello", 0.0, 1_000.0),
            cue(2, "General\n\nKenobi", 1_024.0, 2_040.0),
            cue(3, "Trailing\n", 3_064.0, 4_064.0),
        ]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(kinds(&report), vec![RepairKind::EmptyLines; 3]);
        assert_eq!(document.paragraphs[0].text, "Hello");
        assert_eq!(document.paragraphs[1].text, "General\nKenobi");
        assert_eq!(document.paragraphs[2].text, "Trailing");
        assert_eq!(
            times(&document),
            vec![(0.0, 1_000.0), (1_024.0, 2_040.0), (3_064.0, 4_064.0)]
        );
    }

    #[test]
    fn a_cue_with_no_visible_text_is_removed_and_its_neighbour_is_kept() {
        let mut document = subtitle(vec![
            cue(1, "Hello", 0.0, 1_000.0),
            cue(2, "{\\an8}", 2_000.0, 4_000.0),
            cue(3, "General Kenobi", 4_000.0, 5_120.0),
        ]);
        let rules = ValidationRules {
            ignore_assa_comment_blocks: true,
            ..ValidationRules::default()
        };
        let report = repair(&mut document, &rules);
        assert_eq!(kinds(&report), vec![RepairKind::EmptyCue]);
        assert_eq!(document.paragraphs.len(), 2);
        assert_eq!(document.paragraphs[1].number, 3);
        assert_eq!(times(&document), vec![(0.0, 1_000.0), (4_000.0, 5_120.0)]);
    }

    #[test]
    fn comment_cues_are_never_repaired_or_removed() {
        let mut comment = cue(2, "", 2_000.0, 1_000.0);
        comment.is_comment = true;
        let mut document = subtitle(vec![cue(1, "Hello", 0.0, 1_000.0), comment]);
        let report = repair(&mut document, &ValidationRules::default());
        assert!(report.is_empty());
        assert_eq!(document.paragraphs.len(), 2);
        assert_eq!(document.paragraphs[1].text, "");
    }

    #[test]
    fn repair_is_idempotent_on_a_document_it_has_already_repaired() {
        let mut document = subtitle(vec![
            cue(1, "Hello", 0.0, 1_000.0),
            cue(2, "General Kenobi", 1_500.0, 2_500.0),
            cue(3, "\nHello", 3_000.0, 3_400.0),
        ]);
        let rules = ValidationRules::default();
        let first = repair(&mut document, &rules);
        assert_eq!(
            kinds(&first),
            vec![RepairKind::EmptyLines, RepairKind::ShortDuration]
        );
        let after_first = document.clone();
        let second = repair(&mut document, &rules);
        assert!(
            second.is_empty(),
            "the second pass changed the document: {second:?}"
        );
        assert_eq!(document, after_first);
    }

    #[test]
    fn a_short_arabic_cue_is_extended_to_the_minimum() {
        // "سلامًا" counts as five graphemes whichever strategy reads it: the
        // diacritic rides on its letter. The repair is the same either way.
        let mut document = subtitle(vec![
            cue(1, "سلامًا", 0.0, 300.0),
            cue(2, "بعد", 9_000.0, 10_000.0),
        ]);
        let rules = ValidationRules {
            character_count: CharacterCountStrategy::IgnoreArabicDiacriticsNoSpace,
            ..ValidationRules::default()
        };
        let report = repair(&mut document, &rules);
        assert_eq!(kinds(&report), vec![RepairKind::ShortDuration]);
        assert_eq!(times(&document)[0], (0.0, 1_000.0));
        assert_eq!(document.paragraphs[0].text, "سلامًا");
    }

    #[test]
    fn an_applied_repair_carries_the_number_the_user_sees() {
        let mut document = subtitle(vec![cue(7, "Hello", 0.0, 20_000.0)]);
        let report = repair(&mut document, &ValidationRules::default());
        assert_eq!(report.applied[0].paragraph_number, 7);
        assert!(report.applied[0].message().contains("Cue 7"));
    }
}
