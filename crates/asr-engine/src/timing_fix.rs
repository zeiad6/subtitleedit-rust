//! Speech-to-text timing fixers, ported from the C# `SpeechToTextTimingFixer`
//! in `src/ui/Features/Video/SpeechToText/SpeechToTextTimingFixer.cs`.
//!
//! Upstream `WavePeakData2` stores one `(short max, short min)` pair per peak
//! bucket, `SampleRate` is the number of peak buckets per second, and
//! `HighestPeak` is the maximum absolute short across all buckets. Here the
//! audio is an [`audio_engine::Waveform`]: `peaks` holds absolute amplitudes
//! for `bucket_ms` buckets, `sample_rate` is the decoded PCM sample rate and
//! is not used to index `peaks`. The peak buckets per second are therefore
//! `1000.0 / waveform.bucket_ms`, and percentages are normalised against the
//! waveform's maximum absolute peak, which is the exact equivalent of dividing
//! C#'s short amplitudes by `WavePeakData2.HighestPeak` (the common scale
//! factor cancels). Scan steps, thresholds, `-1` early exits and the 600 ms
//! minimum-duration guard follow upstream verbatim.

use audio_engine::Waveform;
use core::{Paragraph, Subtitle, TimeCode};

/// Minimum cue duration preserved by [`shorten_via_wave_peaks`] (C#
/// `minDurationMs = 600`).
pub const MIN_DURATION_MS: f64 = 600.0;

/// Peak activity percentage above which a cue edge is considered speech (C#
/// `percentageMax = 7.0`).
pub const PERCENTAGE_MAX: f64 = 7.0;

/// Half-width in seconds of the peak scan window (C# `± 0.05`).
const WINDOW_HALF_SECONDS: f64 = 0.05;

/// Sentinel returned by `FindPercentage` when the window has no peak buckets
/// (C# returns `-1` when `count == 0`).
const NO_PEAKS: f64 = -1.0;

/// Whether a percentage result stands for the upstream `-1` early exit.
fn is_no_peaks(pct: f64) -> bool {
    (pct - NO_PEAKS).abs() < 0.01
}

/// Maximum absolute peak in `waveform`, used as the normalisation denominator.
fn highest_peak(waveform: &Waveform) -> f64 {
    waveform
        .peaks
        .iter()
        .map(|peak| (*peak as f64).abs())
        .fold(0.0_f64, f64::max)
}

/// C# `SecondsToSampleIndex`: round half away from zero.
fn seconds_to_peak_index(seconds: f64, peaks_per_second: f64) -> f64 {
    (seconds * peaks_per_second).round()
}

/// C# `FindPercentage` with the global `HighestPeak` precomputed.
fn find_percentage_with_highest(
    start_seconds: f64,
    end_seconds: f64,
    waveform: &Waveform,
    highest: f64,
) -> f64 {
    if !start_seconds.is_finite()
        || !end_seconds.is_finite()
        || !highest.is_finite()
        || highest <= 0.0
        || !waveform.bucket_ms.is_finite()
        || waveform.bucket_ms <= 0.0
    {
        return NO_PEAKS;
    }

    let peaks_per_second = 1000.0 / waveform.bucket_ms;
    if !peaks_per_second.is_finite() || peaks_per_second <= 0.0 {
        return NO_PEAKS;
    }

    let len = waveform.peaks.len() as f64;
    let min = seconds_to_peak_index(start_seconds, peaks_per_second).max(0.0);
    let max = seconds_to_peak_index(end_seconds, peaks_per_second).min(len);
    if min > max || min >= len {
        return NO_PEAKS;
    }

    let mut max_peak = 0.0_f64;
    let mut total = 0.0_f64;
    let mut count = 0usize;
    for &peak in &waveform.peaks[min as usize..max as usize] {
        let value = (peak as f64).abs();
        count += 1;
        total += value;
        if value > max_peak {
            max_peak = value;
        }
    }

    if count == 0 {
        return NO_PEAKS;
    }

    let pct_avg = (total / count as f64) * 100.0 / highest;
    let pct_max = max_peak * 100.0 / highest;
    (pct_avg + pct_max + pct_max) / 3.0
}

/// Activity percentage for a time window in seconds, matching C#
/// `SpeechToTextTimingFixer.FindPercentage` (`WavePeakData2.HighestPeak`
/// replaced by the waveform's maximum absolute peak).
///
/// Returns `-1.0` when the window covers no peak buckets, or when the waveform
/// is silent/empty (no usable normalisation peak); callers treat both as the
/// upstream `-1` early exit.
pub fn find_percentage(start_seconds: f64, end_seconds: f64, waveform: &Waveform) -> f64 {
    find_percentage_with_highest(start_seconds, end_seconds, waveform, highest_peak(waveform))
}

fn duration_ms(paragraph: &Paragraph) -> f64 {
    paragraph.end_time.total_milliseconds - paragraph.start_time.total_milliseconds
}

fn duration_seconds(paragraph: &Paragraph) -> f64 {
    duration_ms(paragraph) / TimeCode::BASE_UNIT
}

fn set_start_seconds(paragraph: &mut Paragraph, seconds: f64) {
    paragraph.start_time = TimeCode::new(seconds * TimeCode::BASE_UNIT);
}

fn shift_start_seconds(paragraph: &mut Paragraph, delta_seconds: f64) {
    let seconds = paragraph.start_time.total_seconds() + delta_seconds;
    set_start_seconds(paragraph, seconds);
}

/// Move cue starts to the onset of speech in `waveform`, ported from C#
/// `SpeechToTextTimingFixer.ShortenViaWavePeaks`.
///
/// Returns a new [`Subtitle`] and leaves `subtitle` untouched, as upstream
/// copies the subtitle before scanning. The 0.05 / 0.025 / 0.05 second scan
/// steps and `-1` early exits are preserved: an early exit stops adjusting all
/// following paragraphs, and a paragraph whose duration falls below
/// [`MIN_DURATION_MS`] is restored to its original timing.
pub fn shorten_via_wave_peaks(subtitle: &Subtitle, waveform: &Waveform) -> Subtitle {
    let mut result = subtitle.clone();
    let highest = highest_peak(waveform);
    let find = |start: f64, end: f64| find_percentage_with_highest(start, end, waveform, highest);

    for index in 0..result.paragraphs.len() {
        let old_paragraph = result.paragraphs[index].clone();
        let prev_end_secs = if index > 0 {
            result.paragraphs[index - 1].end_time.total_seconds()
        } else {
            -1.0
        };

        // Find nearest silence before the start.
        let mut start_pos = result.paragraphs[index].start_time.total_seconds();
        let mut pct_here = find(
            start_pos - WINDOW_HALF_SECONDS,
            start_pos + WINDOW_HALF_SECONDS,
        );
        if is_no_peaks(pct_here) {
            if duration_ms(&result.paragraphs[index]) < MIN_DURATION_MS {
                result.paragraphs[index] = old_paragraph;
            }
            return result;
        }

        if pct_here > PERCENTAGE_MAX {
            let mut start_pos_back = start_pos;
            let mut start_pos_forward = start_pos;
            // C# `for (var ms = 50; ms < 255; ms += 50)`: five scan steps.
            for _ in (50..255).step_by(50) {
                let pct = find(
                    start_pos_back - WINDOW_HALF_SECONDS,
                    start_pos_back + WINDOW_HALF_SECONDS,
                );
                if is_no_peaks(pct) {
                    if duration_ms(&result.paragraphs[index]) < MIN_DURATION_MS {
                        result.paragraphs[index] = old_paragraph;
                    }
                    return result;
                }

                if pct < PERCENTAGE_MAX + 1.0 && duration_seconds(&result.paragraphs[index]) < 5.0 {
                    start_pos_back -= 0.025;
                    let pct2 = find(
                        start_pos_back - WINDOW_HALF_SECONDS,
                        start_pos_back + WINDOW_HALF_SECONDS,
                    );
                    if pct2 < pct && pct2 >= 0.0 {
                        let x = start_pos_back.max(0.0);
                        if x > prev_end_secs {
                            set_start_seconds(&mut result.paragraphs[index], x);
                        }
                    } else {
                        let x = (start_pos_back + 0.025).max(0.0);
                        if x > prev_end_secs {
                            set_start_seconds(&mut result.paragraphs[index], x);
                        }
                    }
                    break;
                }

                start_pos_back -= 0.05;

                let pct_forward = find(
                    start_pos_forward - WINDOW_HALF_SECONDS,
                    start_pos_forward + WINDOW_HALF_SECONDS,
                );
                if is_no_peaks(pct_forward) {
                    if duration_ms(&result.paragraphs[index]) < MIN_DURATION_MS {
                        result.paragraphs[index] = old_paragraph;
                    }
                    return result;
                }

                if pct_forward < PERCENTAGE_MAX {
                    start_pos_forward -= 0.025;
                    let pct2 = find(
                        start_pos_forward - WINDOW_HALF_SECONDS,
                        start_pos_forward + WINDOW_HALF_SECONDS,
                    );
                    if pct2 < pct_forward && pct2 >= 0.0 {
                        set_start_seconds(&mut result.paragraphs[index], start_pos_forward);
                    } else {
                        set_start_seconds(&mut result.paragraphs[index], start_pos_forward + 0.025);
                    }
                    break;
                }

                start_pos_forward += 0.05;
            }
        }

        // Find the next non-silence (speech onset).
        start_pos = result.paragraphs[index].start_time.total_seconds();
        pct_here = find(
            start_pos - WINDOW_HALF_SECONDS,
            start_pos + WINDOW_HALF_SECONDS,
        );
        if is_no_peaks(pct_here) {
            if duration_ms(&result.paragraphs[index]) < MIN_DURATION_MS {
                result.paragraphs[index] = old_paragraph;
            }
            return result;
        }

        if pct_here < PERCENTAGE_MAX {
            let mut start_pos_forward = result.paragraphs[index].start_time.total_seconds();
            while pct_here < PERCENTAGE_MAX
                && start_pos_forward < result.paragraphs[index].end_time.total_seconds() - 1.0
            {
                pct_here = find(
                    start_pos_forward - WINDOW_HALF_SECONDS,
                    start_pos_forward + WINDOW_HALF_SECONDS,
                );
                if is_no_peaks(pct_here) {
                    if duration_ms(&result.paragraphs[index]) < 1000.0 {
                        result.paragraphs[index] = old_paragraph;
                    }
                    return result;
                }

                set_start_seconds(&mut result.paragraphs[index], start_pos_forward);
                if pct_here >= PERCENTAGE_MAX {
                    start_pos_forward -= 0.025;
                    let mut pct2 = find(
                        start_pos_forward - WINDOW_HALF_SECONDS,
                        start_pos_forward + WINDOW_HALF_SECONDS,
                    );
                    if pct2 < pct_here && pct2 >= 0.0 {
                        shift_start_seconds(&mut result.paragraphs[index], -0.025);
                        pct_here = pct2;
                        start_pos_forward -= 0.025;
                        pct2 = find(
                            start_pos_forward - WINDOW_HALF_SECONDS,
                            start_pos_forward + WINDOW_HALF_SECONDS,
                        );
                        if pct2 < pct_here && pct2 >= 0.0 {
                            shift_start_seconds(&mut result.paragraphs[index], -0.025);
                        }
                    }
                    break;
                }

                start_pos_forward += 0.05;
            }
        }

        if duration_ms(&result.paragraphs[index]) < MIN_DURATION_MS {
            result.paragraphs[index] = old_paragraph;
        }
    }

    result
}

/// Put transcription results in time order and remove overlaps between
/// neighbours, ported from C# `SpeechToTextTimingFixer.SortAndRemoveOverlaps`.
///
/// Sorts by start time and then end time; when a paragraph overlaps its
/// predecessor the earlier paragraph is truncated at the later start time,
/// unless they share a start time, in which case the later paragraph is
/// shifted to the earlier end time while keeping its duration. Paragraph
/// numbers are renumbered from 1. Subtitles with fewer than two paragraphs
/// are returned unchanged (including their numbering), as in C#.
pub fn sort_and_remove_overlaps(subtitle: &Subtitle) -> Subtitle {
    let mut result = subtitle.clone();
    if result.paragraphs.len() < 2 {
        return result;
    }

    result.paragraphs.sort_by(|a, b| {
        let by_start = a
            .start_time
            .total_milliseconds
            .total_cmp(&b.start_time.total_milliseconds);
        if by_start != std::cmp::Ordering::Equal {
            return by_start;
        }
        a.end_time
            .total_milliseconds
            .total_cmp(&b.end_time.total_milliseconds)
    });

    for i in 1..result.paragraphs.len() {
        let prev_start = result.paragraphs[i - 1].start_time.total_milliseconds;
        let prev_end = result.paragraphs[i - 1].end_time.total_milliseconds;
        let start = result.paragraphs[i].start_time.total_milliseconds;
        let end = result.paragraphs[i].end_time.total_milliseconds;
        if start >= prev_end {
            continue;
        }

        if start > prev_start {
            result.paragraphs[i - 1].end_time = TimeCode::new(start);
        } else {
            let duration = (end - start).max(0.0);
            result.paragraphs[i].start_time = TimeCode::new(prev_end);
            result.paragraphs[i].end_time = TimeCode::new(prev_end + duration);
        }
    }

    for (index, paragraph) in result.paragraphs.iter_mut().enumerate() {
        paragraph.number = (index + 1) as i32;
    }

    result
}

/// Cap display duration at `max_display_ms`, ported from C#
/// `SpeechToTextTimingFixer.ShortenLongDuration` (which reads
/// `Configuration.Settings.General.SubtitleMaximumDisplayMilliseconds`).
///
/// Returns a new [`Subtitle`]; only cues whose duration exceeds the cap have
/// their start moved forward so their duration equals `max_display_ms`.
pub fn shorten_long_duration(subtitle: &Subtitle, max_display_ms: f64) -> Subtitle {
    let mut result = subtitle.clone();
    for paragraph in &mut result.paragraphs {
        if duration_ms(paragraph) > max_display_ms {
            paragraph.start_time =
                TimeCode::new(paragraph.end_time.total_milliseconds - max_display_ms);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(number: i32, start_ms: f64, end_ms: f64, text: &str) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start_ms), TimeCode::new(end_ms))
    }

    fn assert_ms(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected} ms, got {actual} ms"
        );
    }

    fn waveform_with(bucket_ms: f64, quiet: usize, loud: usize, quiet_peak: f32) -> Waveform {
        let mut peaks = vec![quiet_peak; quiet];
        peaks.extend(std::iter::repeat_n(1.0_f32, loud));
        Waveform {
            peaks,
            bucket_ms,
            sample_rate: 8_000,
            truncated: false,
        }
    }

    #[test]
    fn find_percentage_uses_avg_and_double_max_over_the_window() {
        // bucket 50 ms => 20 peaks/s; window [0.95, 1.05] covers buckets 19, 20.
        let wave = Waveform {
            peaks: vec![
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.25, 1.0,
            ],
            bucket_ms: 50.0,
            sample_rate: 8_000,
            truncated: false,
        };
        // HighestPeak = 1.0; window at 1.0 s covers 0.25 and 1.0:
        // pctAvg = ((0.25 + 1.0) / 2) * 100 = 62.5, pctMax = 100 => (62.5+100+100)/3.
        let pct = find_percentage(1.0 - 0.05, 1.0 + 0.05, &wave);
        assert!((pct - 87.5).abs() < 1e-9, "{pct}");
    }

    #[test]
    fn find_percentage_returns_minus_one_outside_the_waveform_or_on_silence() {
        let wave = waveform_with(10.0, 100, 0, 0.0);
        assert_eq!(find_percentage(-1.0, -0.9, &wave), -1.0);
        assert_eq!(find_percentage(20.0, 20.1, &wave), -1.0);
        assert_eq!(find_percentage(f64::NAN, 1.0, &wave), -1.0);
        let silent = Waveform {
            peaks: vec![0.0; 10],
            bucket_ms: 10.0,
            sample_rate: 8_000,
            truncated: false,
        };
        assert_eq!(find_percentage(0.0, 0.1, &silent), -1.0);
    }

    #[test]
    fn wave_peaks_shortens_to_speech_onset_with_two_refinements() {
        // 10 ms buckets, quiet 0.01 until index 20 (0.20 s), then full-scale
        // speech from index 21 (0.21 s). HighestPeak = 1.0.
        let wave = waveform_with(10.0, 21, 80, 0.01);
        let input = Subtitle::new(vec![paragraph(1, 0.0, 3_000.0, "hello")]);

        let output = shorten_via_wave_peaks(&input, &wave);
        // Forward scan reaches t=0.20: window [0.15, 0.25] => indices 15..25
        // (6 quiet + 4 loud) => pct = (50.5 + 200)/3 = 83.5 >= 7; start = 200 ms.
        // First refinement at 0.175: indices 13..23 (8 quiet + 2 loud) =>
        // 73.6 < 83.5 => start = 175 ms, pctHere = 73.6.
        // Second refinement at 0.150: indices 10..20 (all quiet) => 1.0 < 73.6
        // => start = 150 ms.
        assert_ms(output.paragraphs[0].start_time.total_milliseconds, 150.0);
        assert_eq!(output.paragraphs[0].end_time.total_milliseconds, 3_000.0);
        assert_eq!(input.paragraphs[0].start_time.total_milliseconds, 0.0);
    }

    #[test]
    fn wave_peaks_backward_scan_runs_then_forward_scan_refines() {
        // Quiet until index 30 (0.30 s), loud from index 30 onwards.
        let wave = waveform_with(10.0, 30, 100, 0.01);
        let input = Subtitle::new(vec![paragraph(1, 350.0, 3_000.0, "hello")]);

        let output = shorten_via_wave_peaks(&input, &wave);
        // Backward scan: ms=50 => 100; ms=100 => find(0.25,0.35)=83.5;
        // ms=150 => find(0.20,0.30)=1.0 < 8 and duration 2.65 s < 5:
        // startPosBack=0.225, pct2=find(0.175,0.275)=1.0 (not < pct) =>
        // x = 0.225 + 0.025 = 0.25 => start = 250 ms; break.
        // Second phase: pctHere(0.25)=1.0 < 7, forward scan reaches 0.30:
        // pct=83.5 => start=300 ms; refine at 0.275 => pct2=77.0 < 83.5 =>
        // start=275 ms; refine at 0.25 => pct2=1.0 < 77.0 => start=250 ms.
        assert_ms(output.paragraphs[0].start_time.total_milliseconds, 250.0);
    }

    #[test]
    fn wave_peaks_early_exit_leaves_later_paragraphs_untouched() {
        let wave = waveform_with(10.0, 21, 80, 0.01);
        let input = Subtitle::new(vec![
            paragraph(1, 5_000.0, 5_500.0, "late"),
            paragraph(2, 0.0, 3_000.0, "would shift"),
        ]);

        let output = shorten_via_wave_peaks(&input, &wave);
        // Paragraph 1's start window is beyond the waveform => -1, duration
        // 500 ms < 600 ms => restore and return immediately.
        assert_eq!(output.paragraphs[0].start_time.total_milliseconds, 5_000.0);
        assert_eq!(output.paragraphs[1].start_time.total_milliseconds, 0.0);
    }

    #[test]
    fn wave_peaks_restores_cues_that_would_fall_below_600_ms() {
        let wave = waveform_with(10.0, 30, 100, 0.01);
        let below = Subtitle::new(vec![paragraph(1, 350.0, 840.0, "short")]);
        // Backward scan moves start to 250 ms, giving 590 ms (< 600) => restore.
        let output = shorten_via_wave_peaks(&below, &wave);
        assert_eq!(output.paragraphs[0].start_time.total_milliseconds, 350.0);

        let at_limit = Subtitle::new(vec![paragraph(1, 350.0, 850.0, "exact")]);
        // Backward scan moves start to 250 ms, giving 600 ms (not < 600) => keep.
        let output = shorten_via_wave_peaks(&at_limit, &wave);
        assert_ms(output.paragraphs[0].start_time.total_milliseconds, 250.0);
    }

    #[test]
    fn sort_and_remove_overlaps_sorts_truncates_and_renumbers() {
        let input = Subtitle::new(vec![
            paragraph(9, 2_000.0, 3_000.0, "B"),
            paragraph(7, 1_000.0, 2_500.0, "A"),
        ]);
        let output = sort_and_remove_overlaps(&input);

        assert_eq!(output.paragraphs.len(), 2);
        assert_eq!(output.paragraphs[0].text, "A");
        assert_eq!(output.paragraphs[0].number, 1);
        assert_eq!(output.paragraphs[0].start_time.total_milliseconds, 1_000.0);
        assert_eq!(output.paragraphs[0].end_time.total_milliseconds, 2_000.0);
        assert_eq!(output.paragraphs[1].text, "B");
        assert_eq!(output.paragraphs[1].number, 2);
        assert_eq!(output.paragraphs[1].start_time.total_milliseconds, 2_000.0);
        assert_eq!(output.paragraphs[1].end_time.total_milliseconds, 3_000.0);
    }

    #[test]
    fn sort_and_remove_overlaps_shifts_equal_starts_preserving_duration() {
        // Same start: C# sorts by start then end, so the shorter (B) comes
        // first. The later one (A) is then shifted to B's end while keeping
        // its duration (it is not truncated, which would leave nothing of B).
        let input = Subtitle::new(vec![
            paragraph(1, 1_000.0, 2_000.0, "A"),
            paragraph(2, 1_000.0, 1_500.0, "B"),
        ]);
        let output = sort_and_remove_overlaps(&input);

        assert_eq!(output.paragraphs[0].text, "B");
        assert_eq!(output.paragraphs[0].number, 1);
        assert_eq!(output.paragraphs[0].start_time.total_milliseconds, 1_000.0);
        assert_eq!(output.paragraphs[0].end_time.total_milliseconds, 1_500.0);
        assert_eq!(output.paragraphs[1].text, "A");
        assert_eq!(output.paragraphs[1].number, 2);
        assert_eq!(output.paragraphs[1].start_time.total_milliseconds, 1_500.0);
        assert_eq!(output.paragraphs[1].end_time.total_milliseconds, 2_500.0);
    }

    #[test]
    fn sort_and_remove_overlaps_handles_chains_and_single_paragraphs() {
        let input = Subtitle::new(vec![
            paragraph(1, 0.0, 2_000.0, "A"),
            paragraph(2, 1_000.0, 3_000.0, "B"),
            paragraph(3, 2_500.0, 4_000.0, "C"),
        ]);
        let output = sort_and_remove_overlaps(&input);
        let spans: Vec<(f64, f64)> = output
            .paragraphs
            .iter()
            .map(|p| {
                (
                    p.start_time.total_milliseconds,
                    p.end_time.total_milliseconds,
                )
            })
            .collect();
        assert_eq!(
            spans,
            vec![(0.0, 1_000.0), (1_000.0, 2_500.0), (2_500.0, 4_000.0)]
        );

        let single = Subtitle::new(vec![paragraph(42, 0.0, 1_000.0, "one")]);
        assert_eq!(sort_and_remove_overlaps(&single), single);
    }

    #[test]
    fn shorten_long_duration_respects_the_cap_boundaries() {
        let input = Subtitle::new(vec![
            paragraph(1, 0.0, 10_000.0, "too long"),
            paragraph(2, 1_000.0, 8_000.0, "exact"),
            paragraph(3, 500.0, 6_000.0, "short"),
        ]);
        let output = shorten_long_duration(&input, 7_000.0);

        assert_eq!(output.paragraphs[0].start_time.total_milliseconds, 3_000.0);
        assert_eq!(output.paragraphs[0].end_time.total_milliseconds, 10_000.0);
        assert_eq!(output.paragraphs[1], input.paragraphs[1]);
        assert_eq!(output.paragraphs[2], input.paragraphs[2]);
        assert_eq!(input.paragraphs[0].start_time.total_milliseconds, 0.0);
    }
}
