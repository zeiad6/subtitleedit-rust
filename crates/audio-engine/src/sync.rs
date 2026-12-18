//! Audio-based constant-offset subtitle sync.
//!
//! [`detect_sync_offset`] compares the timed span of every cue with the speech
//! activity in a decoded [`Waveform`] and returns the single constant shift
//! that makes the most cue time land on speech. It is a global-offset aid, not
//! a word-level forced aligner: no cue is split, retimed individually or
//! rewritten, and the caller applies the returned offset.
//!
//! # Method
//!
//! 1. Derive an adaptive speech mask from the waveform peaks: the quiet fifth
//!    percentile is the floor, the ninety-ninth is the signal level, and a
//!    bucket is active when its peak is above a threshold between them. Gaps
//!    of 150 ms or less are closed, then runs shorter than 50 ms are dropped,
//!    so words in one phrase stay together while isolated clicks do not become
//!    speech.
//! 2. For every offset from -30 s to +30 s in waveform-bucket steps (10 ms for
//!    the ffmpeg decoder), count how many active speech buckets the shifted cue
//!    spans cover. Out-of-audio cue time counts as silence, so an offset cannot
//!    win by pushing cues past the end.
//! 3. Accept the best offset only when it beats both the average coverage over
//!    the whole range and the best offset more than 500 ms away by a clear
//!    margin. Otherwise the analysis reports [`sync_error::Error::NoClearMatch`]
//!    instead of inventing a shift.
//!
//! # Limits
//!
//! - The result is one constant shift for the whole document. It cannot correct
//!   drift that grows over a file, and it never aligns individual cues.
//! - The speech mask is derived from the same 8 kHz display waveform used by
//!   the media panel. Loud music or effects that occupy more time than the
//!   dialogue can dominate the high percentile and move the match; the margin
//!   and lift checks refuse an unclear peak rather than promise a good one.
//!   The percentile sample is at most 20,000 buckets taken at a regular
//!   stride, and the signal level is the 99th percentile, so dialogue must
//!   occupy roughly one percent or more of the analysed audio; sparser speech
//!   is refused as having no contrast.
//! - The score rewards cue time on any speech. A short, unusually loud block
//!   whose length matches the cue spans can outscore the real dialogue, and
//!   the margin and lift checks cannot tell the content apart. The suggestion
//!   is an aid that the user applies, not a verdict.
//! - The search stops at ±30 s. A larger offset needs to be applied by hand
//!   before this analysis can judge the remainder.
//! - A comparison needs at least two timed cues that overlap the decoded audio
//!   and five seconds of total cue time; a shorter or sparser document is
//!   refused rather than guessed at.
//! - A caller-built waveform is bounded to a 1 ms bucket and 5,000,000 buckets,
//!   so the ±30 s search cannot be turned into an unbounded allocation. It is
//!   also refused when the bucket is so coarse that no lag is left outside the
//!   500 ms second-best guard.
//! - The implementation is tested on synthetic tone bursts and a generated WAV
//!   decoded by ffmpeg. It has not been measured against a corpus of real
//!   films, so a suggestion is offered as an aid and never applied without the
//!   user asking.

use crate::{Waveform, WaveformOptions, audio_error, decode_waveform_cancellable};
use core::{Cancel, Subtitle};
use std::path::Path;

/// The largest offset magnitude the analysis searches, in milliseconds.
pub const MAX_SYNC_OFFSET_MS: f64 = 30_000.0;

/// The most cues one analysis compares; later cues are counted as ignored.
pub const MAX_SYNC_CUES: usize = 5_000;

/// The least total cue time an analysis compares, in milliseconds.
///
/// The acceptance margins are fractions of this total, so a two-second
/// document would let a hundred milliseconds of coincidence look like a
/// confident answer. Five seconds keeps the ten-percent margin at half a
/// second of cue time when the guard can produce that fraction; a document
/// with longer cues uses the attainable cap described on [`SyncAnalysis`].
const MIN_SYNC_CUE_MS: f64 = 5_000.0;

/// The finest bucket an analysis accepts, in milliseconds.
///
/// The decoder produces 10 ms buckets. A caller-built waveform with a finer
/// bucket would turn the ±30 s search into an unbounded allocation, so the
/// public analysis refuses it rather than scaling with the caller's input.
const MIN_ANALYSIS_BUCKET_MS: f64 = 1.0;

/// The most buckets one analysis accepts.
///
/// This is about fourteen hours at the decoder's 10 ms bucket, just above the
/// decoder's twelve-hour cap. A longer caller-built waveform is refused before
/// the mask and prefix sum are allocated.
const MAX_ANALYSIS_BUCKETS: usize = 5_000_000;

/// The most an inactive run between two active runs is closed into speech.
const SPEECH_GAP_CLOSE_MS: f64 = 150.0;

/// Active runs shorter than this are dropped as clicks or noise.
const SPEECH_MIN_RUN_MS: f64 = 50.0;

/// The least amplitude spread between the quiet and loud percentiles that
/// still describes a speech/silence contrast rather than a constant signal.
const MIN_AMPLITUDE_CONTRAST: f32 = 0.0001;

/// The least fraction of the loud percentile the amplitude spread must reach.
const MIN_RELATIVE_CONTRAST: f32 = 0.08;

/// The fraction of the floor-to-signal spread that marks a bucket as speech.
const SPEECH_THRESHOLD_FRACTION: f32 = 0.18;

/// The best offset must beat the second-best offset more than this far away by
/// at least this fraction of the compared cue time.
const SECOND_BEST_GUARD_MS: f64 = 500.0;

/// The least margin over the second-best offset, as a fraction of cue time.
///
/// A shift that beats the best shift at least half a second away by fewer than
/// ten percentage points of cue time is ambiguous: periodic speech, a repeated
/// beat or a cue sheet that already lines up loosely can all produce a peak
/// that is not a unique answer. A document whose cues are longer than the
/// guard cannot reach this fraction even at a perfect alignment, so the
/// requirement is capped at the attainable difference.
const MIN_SYNC_MARGIN: f64 = 0.10;

/// The least lift over the average coverage across the search range.
const MIN_SYNC_LIFT: f64 = 0.03;

/// What a sync analysis found.
///
/// `offset_ms` is the amount to add to every cue time: a positive value moves
/// cues later, a negative value moves them earlier. `coverage` and `margin`
/// are fractions of the compared cue time in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncAnalysis {
    /// The constant shift to add to every cue, in milliseconds.
    pub offset_ms: i64,
    /// The fraction of compared cue time that lands on speech at that shift.
    pub coverage: f32,
    /// The average coverage over every searched shift, for comparison.
    pub baseline: f32,
    /// How much the best shift beats the best shift more than 500 ms away.
    ///
    /// This is a fraction of the compared cue time, capped at the largest
    /// difference a shift of that guard can make: one bucket per cue beyond
    /// the guard. A document whose cues are longer than the guard therefore
    /// needs a smaller fraction at a perfect alignment.
    pub margin: f32,
    /// Timed cues that took part in the comparison.
    pub cues: usize,
    /// Document cues left out: invalid spans, cues past the decoded audio, or
    /// cues past [`MAX_SYNC_CUES`].
    pub ignored_cues: usize,
    /// Duration of the active speech mask, with brief gaps closed.
    pub speech_ms: f64,
    /// Duration of the decoded audio prefix that was analysed.
    pub audio_ms: f64,
    /// Whether the waveform stopped at the decoder's duration cap.
    pub truncated: bool,
}

/// The least cue time each temporal half needs before drift is measured.
const MIN_DRIFT_HALF_CUE_MS: f64 = 5_000.0;

/// The least number of scored cues each temporal half needs.
const MIN_DRIFT_HALF_CUES: usize = 2;

/// The smallest anchor-to-anchor offset change worth correcting.
const MIN_DRIFT_MS: i64 = 100;

/// The least coverage gain over the best constant offset, as a fraction of
/// compared cue time, required before a linear correction is suggested.
const MIN_DRIFT_IMPROVEMENT: f64 = 0.02;

/// What a linear drift analysis found.
///
/// The shift varies linearly between the two measured anchors, clamped
/// outside them. [`offset_at_ms`](Self::offset_at_ms) evaluates it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriftAnalysis {
    /// The shift at `anchor_start_ms`, in milliseconds.
    pub start_offset_ms: i64,
    /// The shift at `anchor_end_ms`, in milliseconds.
    pub end_offset_ms: i64,
    /// Cue-time-weighted midpoint of the early cue half, in milliseconds.
    pub anchor_start_ms: i64,
    /// Cue-time-weighted midpoint of the late cue half, in milliseconds.
    pub anchor_end_ms: i64,
    /// Best single constant offset for the whole document, in milliseconds.
    pub constant_offset_ms: i64,
    /// Fraction of compared cue time on speech under the linear correction.
    pub coverage: f32,
    /// Fraction of compared cue time on speech under the best constant shift.
    pub constant_coverage: f32,
    /// `coverage - constant_coverage`; never negative in a result.
    pub improvement: f32,
    /// Average coverage over the constant-shift search range.
    pub baseline: f32,
    /// Coverage of the clear early-half offset.
    pub early_coverage: f32,
    /// How far the early offset beat the best early shift >500 ms away.
    pub early_margin: f32,
    /// Coverage of the clear late-half offset.
    pub late_coverage: f32,
    /// How far the late offset beat the best late shift >500 ms away.
    pub late_margin: f32,
    /// Timed cues that took part in the comparison.
    pub cues: usize,
    /// Cues left out: invalid, outside the audio, or past the cue cap.
    pub ignored_cues: usize,
    /// Duration of the active speech mask, with brief gaps closed.
    pub speech_ms: f64,
    /// Duration of the decoded audio prefix that was analysed.
    pub audio_ms: f64,
    /// Whether the waveform stopped at the decoder's duration cap.
    pub truncated: bool,
}

impl DriftAnalysis {
    /// The linear shift this analysis applies at `time_ms` (document time).
    ///
    /// Times outside the two anchors clamp to the nearest anchor's offset.
    pub fn offset_at_ms(&self, time_ms: i64) -> i64 {
        let span = self.anchor_end_ms.saturating_sub(self.anchor_start_ms);
        if span <= 0 || time_ms <= self.anchor_start_ms {
            return self.start_offset_ms;
        }
        if time_ms >= self.anchor_end_ms {
            return self.end_offset_ms;
        }
        let progress = (time_ms - self.anchor_start_ms) as f64 / span as f64;
        let delta = (self.end_offset_ms - self.start_offset_ms) as f64;
        self.start_offset_ms + (delta * progress).round() as i64
    }

    /// The shifts to add to a cue's start and end times.
    pub fn offsets_for_span(&self, start_ms: i64, end_ms: i64) -> (i64, i64) {
        (self.offset_at_ms(start_ms), self.offset_at_ms(end_ms))
    }
}

/// Why a sync analysis stopped.
pub mod sync_error {
    use super::audio_error;

    /// The audio or the document could not be compared, or no clear shift was
    /// found. No cue times are changed by these errors.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The audio could not be decoded.
        #[error("the audio could not be decoded: {0}")]
        Audio(audio_error::Error),
        /// There were no decoded samples to analyse.
        #[error("the audio has no decoded samples to compare against")]
        NoAudio,
        /// The signal is too uniform to tell speech from silence.
        #[error("the audio has no clear speech/silence contrast to match against")]
        NoSpeechContrast,
        /// Fewer than two valid timed cues were available.
        #[error("at least two timed cues are needed, found {cues}")]
        TooFewCues {
            /// How many valid timed cues were found.
            cues: usize,
        },
        /// The document has timed cues, but fewer than two overlap the audio.
        #[error(
            "at least two timed cues must overlap the decoded audio, found {cues}; \
             move the cues earlier or use media that covers them"
        )]
        CuesOutsideAudio {
            /// How many timed cues overlapped the decoded audio.
            cues: usize,
        },
        /// The valid cues cover less than the minimum cue time.
        #[error("at least 5 s of cue time is needed to compare, found {cue_ms:.0} ms")]
        TooLittleCueTime {
            /// Total cue time found, in milliseconds.
            cue_ms: f64,
        },
        /// The best shift did not stand out clearly enough to be suggested.
        #[error(
            "no clear offset was found (best {offset_ms:+} ms, coverage {coverage:.1}%, margin {margin:.1}%)"
        )]
        NoClearMatch {
            /// The shift with the highest score, offered only for diagnosis.
            offset_ms: i64,
            /// The best coverage as a fraction of cue time.
            coverage: f32,
            /// The margin over the second-best offset as a fraction.
            margin: f32,
        },
        /// Each temporal half needs at least two cues and five seconds of cue
        /// time before a drift can be measured between them.
        #[error(
            "each half of the document needs at least two cues and 5 s of cue time \
             to measure drift, found {cues} cue(s) and {cue_ms:.0} ms in the weaker half"
        )]
        InsufficientDriftEvidence {
            /// Cues in the weaker half.
            cues: usize,
            /// Cue time in the weaker half, in milliseconds.
            cue_ms: f64,
        },
        /// The linear correction did not improve on the best constant offset
        /// clearly enough to be suggested.
        #[error(
            "no clear drift was found (drift {drift_ms:+} ms, linear coverage \
             {coverage:.1}% vs constant {constant_coverage:.1}%, improvement \
             {improvement:.1}%)"
        )]
        NoClearDrift {
            /// Offset change between the late and early anchors, in ms.
            drift_ms: i64,
            /// Linear-model coverage as a fraction of cue time.
            coverage: f32,
            /// Best constant-offset coverage as a fraction.
            constant_coverage: f32,
            /// Coverage gain of the linear model as a fraction.
            improvement: f32,
        },
        /// The caller cancelled; the analysis stopped early.
        #[error("the sync analysis was cancelled")]
        Cancelled,
        /// A caller-built waveform is outside the bounds the analysis accepts.
        #[error("the waveform cannot be analysed: {reason}")]
        UnsupportedWaveform {
            /// Why the waveform was refused.
            reason: &'static str,
        },
    }

    impl From<audio_error::Error> for Error {
        fn from(error: audio_error::Error) -> Self {
            match error {
                audio_error::Error::Cancelled => Self::Cancelled,
                other => Self::Audio(other),
            }
        }
    }
}

/// Decode `media_path`'s audio and find the constant offset that best lines
/// the subtitle's cues up with detected speech.
///
/// The media path may be video or audio: ffmpeg decodes its first mono stream
/// up to the decoder's duration cap. Nothing is written to the subtitle; apply
/// [`SyncAnalysis::offset_ms`] to all cues yourself.
pub fn detect_sync_offset(
    subtitle: &Subtitle,
    media_path: &Path,
) -> Result<SyncAnalysis, sync_error::Error> {
    detect_sync_offset_impl(subtitle, media_path, None)
}

/// [`detect_sync_offset`] under a cancellation flag.
///
/// The flag is refused before the decoder starts, passed to the ffmpeg wrapper
/// so a cancelled decode kills its child, and polled while the offsets are
/// scored.
pub fn detect_sync_offset_cancellable(
    subtitle: &Subtitle,
    media_path: &Path,
    cancel: &Cancel,
) -> Result<SyncAnalysis, sync_error::Error> {
    detect_sync_offset_impl(subtitle, media_path, Some(cancel))
}

fn detect_sync_offset_impl(
    subtitle: &Subtitle,
    media_path: &Path,
    cancel: Option<&Cancel>,
) -> Result<SyncAnalysis, sync_error::Error> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(sync_error::Error::Cancelled);
    }
    // Fail before starting ffmpeg when the document has no timed cue at all.
    let timed = subtitle
        .paragraphs
        .iter()
        .filter(|paragraph| {
            let start = paragraph.start_time.total_milliseconds();
            let end = paragraph.end_time.total_milliseconds();
            start.is_finite() && end.is_finite() && end > start
        })
        .count();
    if timed < 2 {
        return Err(sync_error::Error::TooFewCues { cues: timed });
    }

    let options = WaveformOptions::default();
    let waveform = match cancel {
        Some(cancel) => decode_waveform_cancellable(media_path, &options, cancel)?,
        None => crate::decode_waveform(media_path, &options)?,
    };
    analyze_sync_waveform_impl(subtitle, &waveform, cancel)
}

/// Find the constant offset that best lines `subtitle`'s cues up with the
/// speech in an already decoded waveform.
///
/// This is the pure analysis half of [`detect_sync_offset`]: the desktop panel
/// already holds the media's waveform and calls this so the audio is not
/// decoded twice. The waveform used by the ffmpeg decoder has a 10 ms bucket.
///
/// A caller-built waveform is bounded so a hostile or mistaken input cannot
/// turn the search into an unbounded allocation: its bucket must be at least
/// 1 ms, it may hold at most 5,000,000 buckets (about fourteen hours at
/// 10 ms), and it must be fine enough to leave a lag outside the 500 ms
/// second-best guard. The decoder's twelve-hour cap keeps decoded files inside
/// these bounds.
pub fn analyze_sync_waveform(
    subtitle: &Subtitle,
    waveform: &Waveform,
) -> Result<SyncAnalysis, sync_error::Error> {
    analyze_sync_waveform_impl(subtitle, waveform, None)
}

/// [`analyze_sync_waveform`] under a cancellation flag.
pub fn analyze_sync_waveform_cancellable(
    subtitle: &Subtitle,
    waveform: &Waveform,
    cancel: &Cancel,
) -> Result<SyncAnalysis, sync_error::Error> {
    analyze_sync_waveform_impl(subtitle, waveform, Some(cancel))
}

struct PreparedAnalysis {
    bucket_ms: f64,
    audio_len: i64,
    spans: Vec<(i64, i64)>,
    total_cue_buckets: u64,
    ignored_cues: usize,
    prefix: Vec<u32>,
    speech_ms: f64,
    audio_ms: f64,
    truncated: bool,
    max_lag: i64,
    guard: i64,
}

/// Validate the waveform and document, then build the shared speech mask,
/// prefix sum and bounded cue spans both analyses score against.
fn prepare_analysis(
    subtitle: &Subtitle,
    waveform: &Waveform,
    cancel: Option<&Cancel>,
) -> Result<PreparedAnalysis, sync_error::Error> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(sync_error::Error::Cancelled);
    }
    let bucket_ms = waveform.bucket_ms;
    let bucket_count = waveform.peaks.len();
    if bucket_count == 0 || !bucket_ms.is_finite() || bucket_ms <= 0.0 {
        return Err(sync_error::Error::NoAudio);
    }
    if bucket_ms < MIN_ANALYSIS_BUCKET_MS {
        return Err(sync_error::Error::UnsupportedWaveform {
            reason: "the bucket size is below the 1 ms analysis floor",
        });
    }
    if bucket_count > MAX_ANALYSIS_BUCKETS {
        return Err(sync_error::Error::UnsupportedWaveform {
            reason: "the waveform has more than 5,000,000 buckets",
        });
    }
    let audio_ms = waveform.duration_ms();
    if !audio_ms.is_finite() {
        return Err(sync_error::Error::UnsupportedWaveform {
            reason: "the decoded duration is not finite",
        });
    }

    // Cue spans in waveform buckets, clipped only when they are scored: the
    // denominator is the full cue span so a shift cannot win by leaving audio.
    // A cue that starts before the audio but ends inside it contributes its
    // whole span to the denominator and only its in-audio part to the
    // numerator; a cue entirely outside the audio is ignored altogether.
    let mut spans: Vec<(i64, i64)> = Vec::new();
    let mut total_cue_buckets: u64 = 0;
    let mut timed_cues: usize = 0;
    for paragraph in &subtitle.paragraphs {
        if spans.len() >= MAX_SYNC_CUES {
            break;
        }
        let start_ms = paragraph.start_time.total_milliseconds();
        let end_ms = paragraph.end_time.total_milliseconds();
        if !start_ms.is_finite() || !end_ms.is_finite() || end_ms <= start_ms {
            continue;
        }
        timed_cues += 1;
        if start_ms >= audio_ms || end_ms <= 0.0 {
            continue;
        }
        let start_bucket = floor_bucket(start_ms, bucket_ms);
        let end_bucket = ceil_bucket(end_ms, bucket_ms).max(start_bucket.saturating_add(1));
        spans.push((start_bucket, end_bucket));
        total_cue_buckets =
            total_cue_buckets.saturating_add(end_bucket.saturating_sub(start_bucket).max(1) as u64);
    }
    if spans.len() < 2 {
        return Err(if timed_cues >= 2 {
            sync_error::Error::CuesOutsideAudio { cues: spans.len() }
        } else {
            sync_error::Error::TooFewCues { cues: timed_cues }
        });
    }
    let cue_ms = total_cue_buckets as f64 * bucket_ms;
    if cue_ms < MIN_SYNC_CUE_MS {
        return Err(sync_error::Error::TooLittleCueTime { cue_ms });
    }

    // The lag step is the bucket, so floor the search and the guard into
    // whole buckets. A bucket coarser than the guard leaves no lag outside
    // the guard to compare against, and one coarser than the search would
    // return an offset beyond the documented range.
    let max_lag = ((MAX_SYNC_OFFSET_MS / bucket_ms).floor() as i64).max(1);
    let guard = ((SECOND_BEST_GUARD_MS / bucket_ms).round() as i64).max(1);
    if max_lag <= guard {
        return Err(sync_error::Error::UnsupportedWaveform {
            reason: "the bucket is too coarse for a distinct second-best offset",
        });
    }
    let audio_len = bucket_count as i64;

    let active = speech_mask(waveform, bucket_ms)?;
    let mut prefix: Vec<u32> = Vec::with_capacity(bucket_count + 1);
    let mut running: u32 = 0;
    prefix.push(0);
    for is_active in &active {
        if *is_active {
            running = running.saturating_add(1);
        }
        prefix.push(running);
    }
    if running == 0 {
        return Err(sync_error::Error::NoSpeechContrast);
    }
    let speech_ms = running as f64 * bucket_ms;

    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(sync_error::Error::Cancelled);
    }

    let ignored_cues = subtitle.paragraphs.len().saturating_sub(spans.len());
    Ok(PreparedAnalysis {
        bucket_ms,
        audio_len,
        spans,
        total_cue_buckets,
        ignored_cues,
        prefix,
        speech_ms,
        audio_ms,
        truncated: waveform.truncated,
        max_lag,
        guard,
    })
}

/// The margin over the second-best shift required for a set of spans.
///
/// A shift of the guard changes at most one guard of cue time per cue, and a
/// cue shorter than the guard cannot lose more than its own length. Cap the
/// requirement at the sum of those per-cue maxima rather than at
/// (guard + 1) times the cue count: a long document with one short cue would
/// otherwise demand a margin that no alignment can produce.
fn required_margin_buckets(spans: &[(i64, i64)], total_cue_f: f64, guard: i64) -> u64 {
    let per_cue_margin = guard.saturating_add(1) as u64;
    let attainable_margin = spans
        .iter()
        .map(|&(start, end)| (end.saturating_sub(start) as u64).min(per_cue_margin))
        .sum::<u64>();
    ((MIN_SYNC_MARGIN * total_cue_f).ceil() as u64).min(attainable_margin)
}

struct ShiftSearch {
    best_lag: i64,
    best_active: u64,
    second_active: u64,
    sum: u64,
    lag_count: usize,
}

fn score_spans(spans: &[(i64, i64)], prefix: &[u32], audio_len: i64, lag: i64) -> u64 {
    let mut covered = 0u64;
    for &(start, end) in spans {
        let clipped_start = start.saturating_add(lag).clamp(0, audio_len);
        let clipped_end = end.saturating_add(lag).clamp(0, audio_len);
        if clipped_end > clipped_start {
            let inside = prefix[clipped_end as usize] - prefix[clipped_start as usize];
            covered = covered.saturating_add(inside as u64);
        }
    }
    covered
}

/// Score every shift in `-max_lag..=max_lag` and keep the best, its runner-up
/// outside the guard, the summed coverage and the number of shifts.
fn search_shifts(
    spans: &[(i64, i64)],
    prefix: &[u32],
    audio_len: i64,
    max_lag: i64,
    guard: i64,
    cancel: Option<&Cancel>,
) -> Result<ShiftSearch, sync_error::Error> {
    // At the 1 ms bucket floor this is 60,001 entries (about 960 KiB), bounded
    // by MIN_ANALYSIS_BUCKET_MS.
    let lag_count = (max_lag * 2 + 1) as usize;
    let mut scores: Vec<(i64, u64)> = Vec::with_capacity(lag_count);
    let mut best_lag: i64 = 0;
    let mut best_active: u64 = 0;
    for lag in -max_lag..=max_lag {
        if cancel.is_some_and(Cancel::is_cancelled) {
            return Err(sync_error::Error::Cancelled);
        }
        let covered = score_spans(spans, prefix, audio_len, lag);
        scores.push((lag, covered));
        if covered > best_active || (covered == best_active && lag.abs() < best_lag.abs()) {
            best_active = covered;
            best_lag = lag;
        }
    }

    let mut sum: u64 = 0;
    let mut second_active: u64 = 0;
    for &(lag, covered) in &scores {
        sum = sum.saturating_add(covered);
        if (lag - best_lag).abs() > guard && covered > second_active {
            second_active = covered;
        }
    }
    Ok(ShiftSearch {
        best_lag,
        best_active,
        second_active,
        sum,
        lag_count,
    })
}

fn analyze_sync_waveform_impl(
    subtitle: &Subtitle,
    waveform: &Waveform,
    cancel: Option<&Cancel>,
) -> Result<SyncAnalysis, sync_error::Error> {
    let prepared = prepare_analysis(subtitle, waveform, cancel)?;
    let total_cue_f = prepared.total_cue_buckets as f64;
    let search = search_shifts(
        &prepared.spans,
        &prepared.prefix,
        prepared.audio_len,
        prepared.max_lag,
        prepared.guard,
        cancel,
    )?;

    let coverage_f = search.best_active as f64 / total_cue_f;
    let baseline_f = (search.sum as f64 / search.lag_count as f64) / total_cue_f;
    let margin_buckets = search.best_active.saturating_sub(search.second_active);
    let margin_f = margin_buckets as f64 / total_cue_f;
    let required_margin = required_margin_buckets(&prepared.spans, total_cue_f, prepared.guard);
    let offset_ms = (search.best_lag as f64 * prepared.bucket_ms).round() as i64;

    if margin_buckets < required_margin || coverage_f - baseline_f < MIN_SYNC_LIFT {
        return Err(sync_error::Error::NoClearMatch {
            offset_ms,
            coverage: coverage_f as f32,
            margin: margin_f as f32,
        });
    }

    Ok(SyncAnalysis {
        offset_ms,
        coverage: coverage_f as f32,
        baseline: baseline_f as f32,
        margin: margin_f as f32,
        cues: prepared.spans.len(),
        ignored_cues: prepared.ignored_cues,
        speech_ms: prepared.speech_ms,
        audio_ms: prepared.audio_ms,
        truncated: prepared.truncated,
    })
}

/// Decode `media_path`'s audio and measure whether the sync offset changes
/// linearly across the document.
///
/// The early and late halves of the cues are searched independently for their
/// best shift; the returned [`DriftAnalysis`] interpolates between the two
/// anchors and clamps outside them. Nothing is written to the subtitle.
pub fn detect_drift(
    subtitle: &Subtitle,
    media_path: &Path,
) -> Result<DriftAnalysis, sync_error::Error> {
    detect_drift_impl(subtitle, media_path, None)
}

/// [`detect_drift`] under a cancellation flag.
pub fn detect_drift_cancellable(
    subtitle: &Subtitle,
    media_path: &Path,
    cancel: &Cancel,
) -> Result<DriftAnalysis, sync_error::Error> {
    detect_drift_impl(subtitle, media_path, Some(cancel))
}

fn detect_drift_impl(
    subtitle: &Subtitle,
    media_path: &Path,
    cancel: Option<&Cancel>,
) -> Result<DriftAnalysis, sync_error::Error> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(sync_error::Error::Cancelled);
    }
    let timed = subtitle
        .paragraphs
        .iter()
        .filter(|paragraph| {
            let start = paragraph.start_time.total_milliseconds();
            let end = paragraph.end_time.total_milliseconds();
            start.is_finite() && end.is_finite() && end > start
        })
        .count();
    if timed < 2 {
        return Err(sync_error::Error::TooFewCues { cues: timed });
    }

    let options = WaveformOptions::default();
    let waveform = match cancel {
        Some(cancel) => decode_waveform_cancellable(media_path, &options, cancel)?,
        None => crate::decode_waveform(media_path, &options)?,
    };
    analyze_drift_waveform_impl(subtitle, &waveform, cancel)
}

/// Measure linear drift in an already decoded waveform.
///
/// This is the pure analysis half of [`detect_drift`]. The waveform bounds
/// and minimum cue time are the same as [`analyze_sync_waveform`].
pub fn analyze_drift_waveform(
    subtitle: &Subtitle,
    waveform: &Waveform,
) -> Result<DriftAnalysis, sync_error::Error> {
    analyze_drift_waveform_impl(subtitle, waveform, None)
}

/// [`analyze_drift_waveform`] under a cancellation flag.
pub fn analyze_drift_waveform_cancellable(
    subtitle: &Subtitle,
    waveform: &Waveform,
    cancel: &Cancel,
) -> Result<DriftAnalysis, sync_error::Error> {
    analyze_drift_waveform_impl(subtitle, waveform, Some(cancel))
}

fn weighted_anchor_ms(spans: &[(i64, i64)], bucket_ms: f64) -> i64 {
    let mut weight = 0.0f64;
    let mut sum = 0.0f64;
    for &(start, end) in spans {
        let start_ms = start as f64 * bucket_ms;
        let end_ms = end as f64 * bucket_ms;
        let duration = end_ms - start_ms;
        weight += duration;
        sum += (start_ms + end_ms) / 2.0 * duration;
    }
    if weight > 0.0 {
        (sum / weight).round() as i64
    } else {
        0
    }
}

fn analyze_drift_waveform_impl(
    subtitle: &Subtitle,
    waveform: &Waveform,
    cancel: Option<&Cancel>,
) -> Result<DriftAnalysis, sync_error::Error> {
    let prepared = prepare_analysis(subtitle, waveform, cancel)?;
    let total_cue_f = prepared.total_cue_buckets as f64;

    let full = search_shifts(
        &prepared.spans,
        &prepared.prefix,
        prepared.audio_len,
        prepared.max_lag,
        prepared.guard,
        cancel,
    )?;
    let constant_offset_ms = (full.best_lag as f64 * prepared.bucket_ms).round() as i64;
    let constant_coverage_f = full.best_active as f64 / total_cue_f;
    let baseline_f = (full.sum as f64 / full.lag_count as f64) / total_cue_f;

    // Split at a cue boundary near half of the cue time so both anchors come
    // from independent spans; order by span midpoint so completions cannot
    // put a late cue into the early half.
    let mut ordered = prepared.spans.clone();
    ordered.sort_by_key(|&(start, end)| (start.saturating_add(end), start));
    let half_target: i64 = ordered.iter().map(|&(start, end)| end - start).sum::<i64>() / 2;
    let mut split = 0usize;
    let mut accumulated: i64 = 0;
    for (index, &(start, end)) in ordered.iter().enumerate() {
        accumulated += end - start;
        split = index + 1;
        if accumulated >= half_target {
            break;
        }
    }
    if ordered.len() >= 2 * MIN_DRIFT_HALF_CUES {
        split = split.clamp(MIN_DRIFT_HALF_CUES, ordered.len() - MIN_DRIFT_HALF_CUES);
    } else {
        split = ordered.len() / 2;
    }
    let early = &ordered[..split];
    let late = &ordered[split..];
    let early_buckets: i64 = early.iter().map(|&(start, end)| end - start).sum();
    let late_buckets: i64 = late.iter().map(|&(start, end)| end - start).sum();
    let early_ms = early_buckets as f64 * prepared.bucket_ms;
    let late_ms = late_buckets as f64 * prepared.bucket_ms;
    if early.len() < MIN_DRIFT_HALF_CUES || early_ms < MIN_DRIFT_HALF_CUE_MS {
        return Err(sync_error::Error::InsufficientDriftEvidence {
            cues: early.len(),
            cue_ms: early_ms,
        });
    }
    if late.len() < MIN_DRIFT_HALF_CUES || late_ms < MIN_DRIFT_HALF_CUE_MS {
        return Err(sync_error::Error::InsufficientDriftEvidence {
            cues: late.len(),
            cue_ms: late_ms,
        });
    }

    let early_search = search_shifts(
        early,
        &prepared.prefix,
        prepared.audio_len,
        prepared.max_lag,
        prepared.guard,
        cancel,
    )?;
    let late_search = search_shifts(
        late,
        &prepared.prefix,
        prepared.audio_len,
        prepared.max_lag,
        prepared.guard,
        cancel,
    )?;

    let early_total_f = early_buckets as f64;
    let early_coverage = early_search.best_active as f64 / early_total_f;
    let early_baseline = (early_search.sum as f64 / early_search.lag_count as f64) / early_total_f;
    let early_margin_buckets = early_search
        .best_active
        .saturating_sub(early_search.second_active);
    let early_margin = early_margin_buckets as f64 / early_total_f;
    let early_clear = early_margin_buckets
        >= required_margin_buckets(early, early_total_f, prepared.guard)
        && early_coverage - early_baseline >= MIN_SYNC_LIFT;

    let late_total_f = late_buckets as f64;
    let late_coverage = late_search.best_active as f64 / late_total_f;
    let late_baseline = (late_search.sum as f64 / late_search.lag_count as f64) / late_total_f;
    let late_margin_buckets = late_search
        .best_active
        .saturating_sub(late_search.second_active);
    let late_margin = late_margin_buckets as f64 / late_total_f;
    let late_clear = late_margin_buckets
        >= required_margin_buckets(late, late_total_f, prepared.guard)
        && late_coverage - late_baseline >= MIN_SYNC_LIFT;

    let anchor_start_ms = weighted_anchor_ms(early, prepared.bucket_ms);
    let anchor_end_ms = weighted_anchor_ms(late, prepared.bucket_ms);
    let start_offset_ms = (early_search.best_lag as f64 * prepared.bucket_ms).round() as i64;
    let end_offset_ms = (late_search.best_lag as f64 * prepared.bucket_ms).round() as i64;
    let drift_ms = end_offset_ms - start_offset_ms;

    let mut analysis = DriftAnalysis {
        start_offset_ms,
        end_offset_ms,
        anchor_start_ms,
        anchor_end_ms,
        constant_offset_ms,
        coverage: 0.0,
        constant_coverage: constant_coverage_f as f32,
        improvement: 0.0,
        baseline: baseline_f as f32,
        early_coverage: early_coverage as f32,
        early_margin: early_margin as f32,
        late_coverage: late_coverage as f32,
        late_margin: late_margin as f32,
        cues: prepared.spans.len(),
        ignored_cues: prepared.ignored_cues,
        speech_ms: prepared.speech_ms,
        audio_ms: prepared.audio_ms,
        truncated: prepared.truncated,
    };

    let mut linear_covered = 0u64;
    for &(start, end) in &prepared.spans {
        let start_time_ms = (start as f64 * prepared.bucket_ms).round() as i64;
        let end_time_ms = (end as f64 * prepared.bucket_ms).round() as i64;
        let (start_offset, end_offset) = analysis.offsets_for_span(start_time_ms, end_time_ms);
        let start_lag = (start_offset as f64 / prepared.bucket_ms).round() as i64;
        let end_lag = (end_offset as f64 / prepared.bucket_ms).round() as i64;
        let clipped_start = start.saturating_add(start_lag).clamp(0, prepared.audio_len);
        let clipped_end = end.saturating_add(end_lag).clamp(0, prepared.audio_len);
        if clipped_end > clipped_start {
            let inside =
                prepared.prefix[clipped_end as usize] - prepared.prefix[clipped_start as usize];
            linear_covered = linear_covered.saturating_add(inside as u64);
        }
    }
    let linear_coverage = linear_covered as f64 / total_cue_f;
    let improvement = linear_coverage - constant_coverage_f;
    analysis.coverage = linear_coverage as f32;
    analysis.improvement = improvement as f32;

    if !early_clear
        || !late_clear
        || drift_ms.abs() < MIN_DRIFT_MS
        || linear_coverage - constant_coverage_f < MIN_DRIFT_IMPROVEMENT
    {
        return Err(sync_error::Error::NoClearDrift {
            drift_ms,
            coverage: linear_coverage as f32,
            constant_coverage: constant_coverage_f as f32,
            improvement: improvement as f32,
        });
    }

    Ok(analysis)
}

/// Build the adaptive speech mask: one bool per waveform bucket.
fn speech_mask(waveform: &Waveform, bucket_ms: f64) -> Result<Vec<bool>, sync_error::Error> {
    let clean = |peak: f32| if peak.is_finite() { peak.abs() } else { 0.0 };
    let peak_count = waveform.peaks.len();
    // The percentile sort is bounded at 20,000 samples; a regular stride keeps
    // the sample cheap but means the estimate assumes the activity is spread
    // across the file rather than concentrated in one sampled phase.
    let stride = peak_count.div_ceil(20_000).max(1);
    let mut sample: Vec<f32> = waveform
        .peaks
        .iter()
        .step_by(stride)
        .map(|&peak| clean(peak))
        .collect();
    sample.sort_by(|left, right| left.total_cmp(right));
    let last = sample.len().saturating_sub(1);
    let floor = sample[last * 5 / 100];
    // The signal level is a high percentile rather than the median: dialogue
    // can occupy only a few percent of a sparse recording, and the level must
    // still come from the speech rather than from the surrounding silence.
    // The 99th percentile makes roughly one percent the practical floor; a
    // sparser file reports no contrast instead of guessing.
    let signal = sample[last * 99 / 100];
    let contrast = signal - floor;
    let min_contrast = MIN_AMPLITUDE_CONTRAST.max(signal * MIN_RELATIVE_CONTRAST);
    if !contrast.is_finite() || contrast <= min_contrast {
        return Err(sync_error::Error::NoSpeechContrast);
    }
    let threshold = floor + contrast * SPEECH_THRESHOLD_FRACTION;

    let mut active: Vec<bool> = waveform
        .peaks
        .iter()
        .map(|&peak| clean(peak) > threshold)
        .collect();

    // Close brief gaps between active runs that sit inside the audio; leading
    // and trailing silence stays silent.
    let gap_buckets = ((SPEECH_GAP_CLOSE_MS / bucket_ms).round() as usize).max(1);
    let mut index = 0;
    while index < active.len() {
        if active[index] {
            index += 1;
            continue;
        }
        let start = index;
        while index < active.len() && !active[index] {
            index += 1;
        }
        if start > 0 && index < active.len() && index - start <= gap_buckets {
            active[start..index].fill(true);
        }
    }

    // Drop short bursts so isolated clicks are not treated as speech.
    let min_run = ((SPEECH_MIN_RUN_MS / bucket_ms).round() as usize).max(1);
    let mut index = 0;
    while index < active.len() {
        if !active[index] {
            index += 1;
            continue;
        }
        let start = index;
        while index < active.len() && active[index] {
            index += 1;
        }
        if index - start < min_run {
            active[start..index].fill(false);
        }
    }

    // With no contrast at all the threshold sits on the signal itself; the
    // caller reports the lack of contrast when no bucket is active.
    Ok(active)
}

fn floor_bucket(milliseconds: f64, bucket_ms: f64) -> i64 {
    (milliseconds / bucket_ms).floor().clamp(-1.0e15, 1.0e15) as i64
}

fn ceil_bucket(milliseconds: f64, bucket_ms: f64) -> i64 {
    (milliseconds / bucket_ms).ceil().clamp(-1.0e15, 1.0e15) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};

    const BUCKET_MS: f64 = 10.0;

    fn speech_spans() -> Vec<(f64, f64)> {
        vec![
            (2_000.0, 3_500.0),
            (5_000.0, 6_200.0),
            (8_000.0, 9_800.0),
            (12_000.0, 13_000.0),
            (15_500.0, 17_200.0),
        ]
    }

    fn burst_waveform(spans: &[(f64, f64)], total_ms: f64) -> Waveform {
        burst_waveform_with_bucket(spans, total_ms, BUCKET_MS)
    }

    fn burst_waveform_with_bucket(spans: &[(f64, f64)], total_ms: f64, bucket_ms: f64) -> Waveform {
        let buckets = (total_ms / bucket_ms).round() as usize;
        let mut peaks = vec![0.0f32; buckets];
        for &(start_ms, end_ms) in spans {
            let start = ((start_ms / bucket_ms).round() as usize).min(buckets);
            let end = ((end_ms / bucket_ms).round() as usize).min(buckets);
            for peak in &mut peaks[start..end] {
                *peak = 0.5;
            }
        }
        Waveform {
            peaks,
            bucket_ms,
            sample_rate: 8_000,
            truncated: false,
        }
    }

    fn cue_subtitle(spans: &[(f64, f64)], shift_ms: f64) -> Subtitle {
        Subtitle::new(
            spans
                .iter()
                .enumerate()
                .map(|(index, &(start, end))| {
                    Paragraph::new(
                        index as i32 + 1,
                        "cue",
                        TimeCode::new(start + shift_ms),
                        TimeCode::new(end + shift_ms),
                    )
                })
                .collect(),
        )
    }

    #[test]
    fn an_early_document_is_shifted_later() {
        let spans = speech_spans();
        let waveform = burst_waveform(&spans, 20_000.0);
        let subtitle = cue_subtitle(&spans, -1_500.0);

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("a clear offset is found");

        assert_eq!(analysis.offset_ms, 1_500);
        assert!(analysis.coverage > 0.99, "{}", analysis.coverage);
        assert!(analysis.margin > 0.3, "{}", analysis.margin);
        assert_eq!(analysis.cues, 5);
        assert_eq!(analysis.ignored_cues, 0);
        assert!(
            (analysis.speech_ms - 7_200.0).abs() <= 10.0,
            "{}",
            analysis.speech_ms
        );
        assert!(
            (analysis.audio_ms - 20_000.0).abs() <= 10.0,
            "{}",
            analysis.audio_ms
        );
        assert!(!analysis.truncated);
    }

    #[test]
    fn a_late_document_is_shifted_earlier() {
        let spans = speech_spans();
        let waveform = burst_waveform(&spans, 24_000.0);
        let subtitle = cue_subtitle(&spans, 2_200.0);

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("a clear offset is found");

        assert_eq!(analysis.offset_ms, -2_200);
        assert!(analysis.coverage > 0.99, "{}", analysis.coverage);
    }

    #[test]
    fn aligned_cues_report_zero_offset() {
        let spans = speech_spans();
        let waveform = burst_waveform(&spans, 20_000.0);
        let subtitle = cue_subtitle(&spans, 0.0);

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("a clear offset is found");

        assert_eq!(analysis.offset_ms, 0);
        assert!(analysis.coverage > 0.99, "{}", analysis.coverage);
        assert!(analysis.margin > 0.3, "{}", analysis.margin);
    }

    #[test]
    fn empty_or_invalid_audio_is_refused() {
        let subtitle = cue_subtitle(&speech_spans(), 0.0);
        let empty = Waveform {
            peaks: Vec::new(),
            bucket_ms: BUCKET_MS,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_sync_waveform(&subtitle, &empty),
            Err(sync_error::Error::NoAudio)
        ));

        let bad_bucket = Waveform {
            peaks: vec![0.5; 100],
            bucket_ms: 0.0,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_sync_waveform(&subtitle, &bad_bucket),
            Err(sync_error::Error::NoAudio)
        ));
    }

    #[test]
    fn a_waveform_outside_the_analysis_bounds_is_refused() {
        let subtitle = cue_subtitle(&speech_spans(), 0.0);

        let tiny_bucket = Waveform {
            peaks: vec![0.5; 100],
            bucket_ms: 0.001,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_sync_waveform(&subtitle, &tiny_bucket),
            Err(sync_error::Error::UnsupportedWaveform { reason })
                if reason.contains("1 ms")
        ));

        let huge = Waveform {
            peaks: vec![0.0; MAX_ANALYSIS_BUCKETS + 1],
            bucket_ms: BUCKET_MS,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_sync_waveform(&subtitle, &huge),
            Err(sync_error::Error::UnsupportedWaveform { reason })
                if reason.contains("5,000,000")
        ));

        let infinite_duration = Waveform {
            peaks: vec![0.5; 100],
            bucket_ms: 1.0e308,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_sync_waveform(&subtitle, &infinite_duration),
            Err(sync_error::Error::UnsupportedWaveform { reason })
                if reason.contains("duration")
        ));

        let coarse_bucket = Waveform {
            peaks: vec![0.5; 100],
            bucket_ms: 20_000.0,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_sync_waveform(&subtitle, &coarse_bucket),
            Err(sync_error::Error::UnsupportedWaveform { reason })
                if reason.contains("coarse")
        ));
    }

    #[test]
    fn long_cues_are_not_refused_for_an_unreachable_margin() {
        // Two 30 s cues: a 500 ms shift can change at most one guard of each
        // cue, so the fractional margin cannot reach ten percent even at a
        // perfect alignment. The capped requirement must still accept it.
        let waveform = burst_waveform(&[(0.0, 30_000.0), (40_000.0, 70_000.0)], 80_000.0);
        let subtitle = Subtitle::new(vec![
            Paragraph::new(1, "a", TimeCode::new(0.0), TimeCode::new(30_000.0)),
            Paragraph::new(2, "b", TimeCode::new(40_000.0), TimeCode::new(70_000.0)),
        ]);

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("the perfect alignment is accepted");

        assert_eq!(analysis.offset_ms, 0);
        assert!(analysis.coverage > 0.99, "{}", analysis.coverage);
        assert!(
            analysis.margin < MIN_SYNC_MARGIN as f32,
            "{}",
            analysis.margin
        );
    }

    #[test]
    fn a_long_document_with_one_short_cue_is_not_refused_for_an_unreachable_margin() {
        // 99 six-second cues and one 300 ms cue, each in its own burst more
        // than 30 s apart so no competing lag can align one cue to another.
        // A 510 ms shift costs 51 buckets of each long cue and the whole short
        // cue: the capped margin must use that per-cue sum, not (guard + 1)
        // times the cue count, or a perfect alignment would be refused.
        let mut spans = Vec::new();
        let mut paragraphs = Vec::new();
        for index in 0..99 {
            let start = 10_000.0 + index as f64 * 40_000.0;
            spans.push((start, start + 6_000.0));
            paragraphs.push(Paragraph::new(
                index + 1,
                "long",
                TimeCode::new(start),
                TimeCode::new(start + 6_000.0),
            ));
        }
        let short_start = 10_000.0 + 99.0 * 40_000.0;
        spans.push((short_start, short_start + 300.0));
        paragraphs.push(Paragraph::new(
            100,
            "short",
            TimeCode::new(short_start),
            TimeCode::new(short_start + 300.0),
        ));
        let waveform = burst_waveform(&spans, short_start + 30_000.0);

        let analysis = analyze_sync_waveform(&Subtitle::new(paragraphs), &waveform)
            .expect("the per-cue cap accepts a perfect alignment");

        assert_eq!(analysis.offset_ms, 0);
        assert_eq!(analysis.cues, 100);
        assert!(analysis.coverage > 0.99, "{}", analysis.coverage);
    }

    #[test]
    fn a_cue_ending_before_the_audio_is_ignored() {
        let spans = speech_spans();
        let waveform = burst_waveform(&spans, 20_000.0);
        let mut subtitle = cue_subtitle(&spans, -1_500.0);
        subtitle.paragraphs.insert(
            0,
            Paragraph::new(
                0,
                "before",
                TimeCode::new(-9_000.0),
                TimeCode::new(-8_000.0),
            ),
        );

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("the real cues still align");

        assert_eq!(analysis.offset_ms, 1_500);
        assert_eq!(analysis.cues, spans.len());
        assert_eq!(analysis.ignored_cues, 1);
    }

    #[test]
    fn a_document_entirely_before_the_audio_is_reported_outside() {
        let waveform = burst_waveform(&speech_spans(), 20_000.0);
        let subtitle = Subtitle::new(vec![
            Paragraph::new(1, "a", TimeCode::new(-9_000.0), TimeCode::new(-8_000.0)),
            Paragraph::new(2, "b", TimeCode::new(-7_000.0), TimeCode::new(-6_000.0)),
        ]);

        assert!(matches!(
            analyze_sync_waveform(&subtitle, &waveform),
            Err(sync_error::Error::CuesOutsideAudio { cues: 0 })
        ));
    }

    #[test]
    fn the_cue_cap_and_the_stride_path_still_find_a_perfect_alignment() {
        // 5,001 one-second cues 32 s apart: the last is past the 5,000-cue
        // cap, and the 100 ms bucket keeps the 1,600,400-bucket waveform under
        // the analysis cap while still leaving lags outside the 500 ms guard.
        // The gaps exceed the 30 s search, so no far lag can align one cue to
        // another, and the strided percentile sample replaces the full sort.
        let mut paragraphs = Vec::new();
        let mut spans = Vec::new();
        for index in 0..=5_000 {
            let start = 10_000.0 + index as f64 * 32_000.0;
            spans.push((start, start + 1_000.0));
            paragraphs.push(Paragraph::new(
                index + 1,
                "cue",
                TimeCode::new(start),
                TimeCode::new(start + 1_000.0),
            ));
        }
        let waveform = burst_waveform_with_bucket(&spans, 160_040_000.0, 100.0);

        let analysis = analyze_sync_waveform(&Subtitle::new(paragraphs), &waveform)
            .expect("a perfect alignment inside the cue cap is accepted");

        assert_eq!(analysis.offset_ms, 0);
        assert_eq!(analysis.cues, MAX_SYNC_CUES);
        assert_eq!(analysis.ignored_cues, 1);
        assert!(analysis.coverage > 0.99, "{}", analysis.coverage);
    }

    #[test]
    fn a_non_default_bucket_uses_its_own_step_and_guard() {
        let spans = speech_spans();
        let bucket_ms = 25.0;
        let waveform = burst_waveform_with_bucket(&spans, 20_000.0, bucket_ms);
        let subtitle = cue_subtitle(&spans, -1_500.0);

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("a clear offset is found");

        assert!(
            (analysis.offset_ms - 1_500).abs() <= bucket_ms as i64,
            "expected +1500 ms, got {} ms",
            analysis.offset_ms
        );
        assert!(
            analysis.offset_ms.unsigned_abs() <= MAX_SYNC_OFFSET_MS as u64,
            "{}",
            analysis.offset_ms
        );
        assert!(analysis.coverage > 0.9, "{}", analysis.coverage);
        assert!(
            (analysis.audio_ms - 20_000.0).abs() <= bucket_ms,
            "{}",
            analysis.audio_ms
        );
    }

    #[test]
    fn non_finite_peaks_are_treated_as_silence() {
        let spans = speech_spans();
        let mut waveform = burst_waveform(&spans, 20_000.0);
        // Silence buckets only: the mask must not lose a burst because a
        // decoder emitted a NaN or infinite sample there.
        waveform.peaks[100] = f32::NAN;
        waveform.peaks[450] = f32::INFINITY;
        waveform.peaks[1_950] = f32::NEG_INFINITY;
        let subtitle = cue_subtitle(&spans, -1_500.0);

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("a clear offset is found");

        assert_eq!(analysis.offset_ms, 1_500);
        assert!(analysis.coverage > 0.99, "{}", analysis.coverage);
    }

    #[test]
    fn a_cue_straddling_the_audio_end_counts_its_silent_tail() {
        // The third cue runs one second past the decoded audio. Its full span
        // is the denominator, so shifting the cues to leave more of that tail
        // outside the audio cannot improve the score.
        let waveform = burst_waveform(
            &[(2_000.0, 4_000.0), (6_000.0, 8_000.0), (18_000.0, 19_500.0)],
            20_000.0,
        );
        let subtitle = Subtitle::new(vec![
            Paragraph::new(1, "a", TimeCode::new(2_000.0), TimeCode::new(4_000.0)),
            Paragraph::new(2, "b", TimeCode::new(6_000.0), TimeCode::new(8_000.0)),
            Paragraph::new(3, "c", TimeCode::new(18_000.0), TimeCode::new(21_000.0)),
        ]);

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("the aligned spans still win");

        assert_eq!(analysis.offset_ms, 0);
        assert_eq!(analysis.cues, 3);
        assert_eq!(analysis.ignored_cues, 0);
        assert!(
            (analysis.audio_ms - 20_000.0).abs() <= 10.0,
            "{}",
            analysis.audio_ms
        );
        assert!(
            (analysis.coverage - 5.5 / 7.0).abs() < 0.02,
            "the silent tail must stay in the denominator: {}",
            analysis.coverage
        );
    }

    #[test]
    fn cues_that_all_start_past_the_audio_are_reported_as_such() {
        let waveform = burst_waveform(&speech_spans(), 20_000.0);
        let subtitle = Subtitle::new(vec![
            Paragraph::new(1, "a", TimeCode::new(25_000.0), TimeCode::new(26_000.0)),
            Paragraph::new(2, "b", TimeCode::new(30_000.0), TimeCode::new(31_000.0)),
        ]);

        let error = analyze_sync_waveform(&subtitle, &waveform)
            .expect_err("no cue overlaps the decoded audio");
        assert!(
            matches!(error, sync_error::Error::CuesOutsideAudio { cues: 0 }),
            "{error:?}"
        );
    }

    #[test]
    fn a_uniform_signal_has_no_speech_contrast() {
        let waveform = Waveform {
            peaks: vec![0.5; 2_000],
            bucket_ms: BUCKET_MS,
            sample_rate: 8_000,
            truncated: false,
        };
        let subtitle = cue_subtitle(&speech_spans(), 0.0);

        assert!(matches!(
            analyze_sync_waveform(&subtitle, &waveform),
            Err(sync_error::Error::NoSpeechContrast)
        ));

        let silent = Waveform {
            peaks: vec![0.0; 2_000],
            ..waveform
        };
        assert!(matches!(
            analyze_sync_waveform(&subtitle, &silent),
            Err(sync_error::Error::NoSpeechContrast)
        ));
    }

    #[test]
    fn too_few_cues_or_too_little_cue_time_is_refused() {
        let waveform = burst_waveform(&speech_spans(), 20_000.0);
        let two_cues = cue_subtitle(&speech_spans()[..2], 0.0);
        let one = Subtitle::new(vec![two_cues.paragraphs[0].clone()]);
        assert!(matches!(
            analyze_sync_waveform(&one, &waveform),
            Err(sync_error::Error::TooFewCues { cues: 1 })
        ));

        let short = Subtitle::new(vec![
            Paragraph::new(1, "a", TimeCode::new(0.0), TimeCode::new(100.0)),
            Paragraph::new(2, "b", TimeCode::new(200.0), TimeCode::new(300.0)),
        ]);
        assert!(matches!(
            analyze_sync_waveform(&short, &waveform),
            Err(sync_error::Error::TooLittleCueTime { .. })
        ));
    }

    #[test]
    fn a_periodic_pattern_with_no_unique_peak_is_refused() {
        let mut spans = Vec::new();
        for step in 0..20 {
            // Keep the bursts away from both audio edges: a shift of one
            // period must still score as well as no shift, or the edge would
            // manufacture the only difference between them.
            let start = 30_000.0 + step as f64 * 1_000.0;
            spans.push((start, start + 300.0));
        }
        let waveform = burst_waveform(&spans, 80_000.0);
        let subtitle = cue_subtitle(&spans, 0.0);

        let error = analyze_sync_waveform(&subtitle, &waveform)
            .expect_err("every whole-second shift scores the same");
        assert!(
            matches!(error, sync_error::Error::NoClearMatch { margin, .. } if margin < 0.10),
            "{error:?}"
        );
    }

    #[test]
    fn cues_past_the_decoded_audio_are_ignored_and_truncation_is_reported() {
        let spans = speech_spans();
        let mut waveform = burst_waveform(&spans, 20_000.0);
        waveform.truncated = true;
        let mut subtitle = cue_subtitle(&spans, -1_500.0);
        subtitle.paragraphs.push(Paragraph::new(
            99,
            "late",
            TimeCode::new(25_000.0),
            TimeCode::new(26_000.0),
        ));

        let analysis =
            analyze_sync_waveform(&subtitle, &waveform).expect("the audio prefix still matches");

        assert_eq!(analysis.offset_ms, 1_500);
        assert_eq!(analysis.cues, 5);
        assert_eq!(analysis.ignored_cues, 1);
        assert!(analysis.truncated);
    }

    #[test]
    fn a_cancelled_analysis_is_refused_before_decoding() {
        let subtitle = cue_subtitle(&speech_spans(), 0.0);
        let cancel = Cancel::new();
        cancel.cancel();

        let error = detect_sync_offset_cancellable(
            &subtitle,
            Path::new("subtitle-rust-no-such-media.wav"),
            &cancel,
        )
        .expect_err("a cancelled call does not decode");
        assert!(matches!(error, sync_error::Error::Cancelled));

        let waveform = burst_waveform(&speech_spans(), 20_000.0);
        let error = analyze_sync_waveform_cancellable(&subtitle, &waveform, &cancel)
            .expect_err("a cancelled waveform analysis stops");
        assert!(matches!(error, sync_error::Error::Cancelled));
    }

    #[test]
    fn cancellation_during_scoring_stops_the_analysis() {
        // Five thousand cue spans make the lag loop long enough that the
        // cancellation lands inside it rather than at the pre-loop check.
        let mut paragraphs = Vec::with_capacity(MAX_SYNC_CUES);
        for index in 0..MAX_SYNC_CUES {
            let start = index as f64 * 2_000.0;
            paragraphs.push(Paragraph::new(
                index as i32 + 1,
                "cue",
                TimeCode::new(start),
                TimeCode::new(start + 1_000.0),
            ));
        }
        let subtitle = Subtitle::new(paragraphs);

        let bucket_ms = 10.0;
        let total_ms = MAX_SYNC_CUES as f64 * 2_000.0;
        let buckets = (total_ms / bucket_ms) as usize;
        let mut peaks = vec![0.0f32; buckets];
        for index in 0..MAX_SYNC_CUES {
            let start = index * 200;
            peaks[start..start + 100].fill(0.5);
        }
        let waveform = Waveform {
            peaks,
            bucket_ms,
            sample_rate: 8_000,
            truncated: false,
        };

        let cancel = Cancel::new();
        let flag = cancel.clone();
        let waiter = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2));
            flag.cancel();
        });
        let error = analyze_sync_waveform_cancellable(&subtitle, &waveform, &cancel)
            .expect_err("the scoring loop observes the cancellation");
        waiter.join().expect("the cancelling thread finishes");

        assert!(matches!(error, sync_error::Error::Cancelled), "{error:?}");
    }

    #[test]
    fn a_document_without_timed_cues_is_refused_before_decoding() {
        let subtitle = Subtitle::empty();
        let error = detect_sync_offset(&subtitle, Path::new("subtitle-rust-no-such-media.wav"))
            .expect_err("a missing media path is not reached for an untimed document");
        assert!(
            matches!(error, sync_error::Error::TooFewCues { cues: 0 }),
            "{error:?}"
        );
    }

    /// Write a mono 16-bit PCM WAV with tone bursts at the given spans and
    /// silence elsewhere, so the real ffmpeg path needs no fixture file.
    fn write_burst_wav(path: &Path, spans: &[(f64, f64)], total_ms: f64) {
        let sample_rate = 8_000u32;
        let samples = (sample_rate as f64 * total_ms / 1_000.0).round() as u32;
        let mut data = Vec::with_capacity(samples as usize * 2);
        for index in 0..samples {
            let time_ms = index as f64 * 1_000.0 / sample_rate as f64;
            let active = spans
                .iter()
                .any(|&(start, end)| time_ms >= start && time_ms < end);
            let value = if active {
                let phase = 2.0 * std::f64::consts::PI * 440.0 * index as f64 / sample_rate as f64;
                (phase.sin() * 12_000.0) as i16
            } else {
                0
            };
            data.extend_from_slice(&value.to_le_bytes());
        }
        let data_len = data.len() as u32;
        let mut wav = Vec::with_capacity(44 + data.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.extend_from_slice(&data);
        std::fs::write(path, wav).expect("the test WAV writes");
    }

    #[test]
    fn a_real_wav_finds_the_offset_with_ffmpeg() {
        if !crate::ffmpeg_available() {
            test_support::external_tool_unavailable("audio sync test: ffmpeg is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("bursts.wav");
        let spans = speech_spans();
        write_burst_wav(&path, &spans, 20_000.0);
        let subtitle = cue_subtitle(&spans, -1_500.0);

        let analysis =
            detect_sync_offset(&subtitle, &path).expect("ffmpeg decodes the WAV and finds the gap");

        assert!(
            (analysis.offset_ms - 1_500).abs() <= 10,
            "expected +1500 ms, got {} ms",
            analysis.offset_ms
        );
        assert!(analysis.coverage > 0.9, "{}", analysis.coverage);
        assert!(analysis.margin > 0.3, "{}", analysis.margin);
        assert!(
            (analysis.speech_ms - 7_200.0).abs() <= 100.0,
            "{}",
            analysis.speech_ms
        );
        assert!(!analysis.truncated);
    }

    fn drift_speech_spans() -> Vec<(f64, f64)> {
        vec![
            (5_000.0, 8_000.0),
            (18_000.0, 21_000.0),
            (60_000.0, 63_000.0),
            (73_000.0, 76_000.0),
        ]
    }

    fn drifting_subtitle(speech: &[(f64, f64)], early_ms: f64, late_ms: f64) -> Subtitle {
        let half = speech.len() / 2;
        Subtitle::new(
            speech
                .iter()
                .enumerate()
                .map(|(index, &(start, end))| {
                    let shift = if index < half { early_ms } else { late_ms };
                    Paragraph::new(
                        index as i32 + 1,
                        "cue",
                        TimeCode::new(start - shift),
                        TimeCode::new(end - shift),
                    )
                })
                .collect(),
        )
    }

    #[test]
    fn a_linear_drift_is_measured_and_interpolated() {
        let speech = drift_speech_spans();
        let waveform = burst_waveform(&speech, 82_000.0);
        let subtitle = drifting_subtitle(&speech, 400.0, 1_400.0);

        let analysis = analyze_drift_waveform(&subtitle, &waveform).expect("drift is measurable");

        assert!(
            (analysis.start_offset_ms - 400).abs() <= 10,
            "{}",
            analysis.start_offset_ms
        );
        assert!(
            (analysis.end_offset_ms - 1_400).abs() <= 10,
            "{}",
            analysis.end_offset_ms
        );
        assert_eq!(
            analysis.offset_at_ms(analysis.anchor_end_ms)
                - analysis.offset_at_ms(analysis.anchor_start_ms),
            analysis.end_offset_ms - analysis.start_offset_ms
        );
        assert!(analysis.coverage > 0.95, "{}", analysis.coverage);
        assert!(
            analysis.improvement > 0.05,
            "{} improvement",
            analysis.improvement
        );
        assert!(analysis.coverage > analysis.constant_coverage);
        assert!(
            analysis.early_coverage > 0.95,
            "{}",
            analysis.early_coverage
        );
        assert!(analysis.late_coverage > 0.95, "{}", analysis.late_coverage);
        assert!(analysis.early_margin > 0.1, "{}", analysis.early_margin);
        assert!(analysis.late_margin > 0.1, "{}", analysis.late_margin);
        assert_eq!(analysis.cues, 4);
        assert_eq!(analysis.ignored_cues, 0);
        assert!(!analysis.truncated);
        assert!(analysis.speech_ms > 11_000.0, "{}", analysis.speech_ms);
        assert!(
            (analysis.audio_ms - 82_000.0).abs() <= 10.0,
            "{}",
            analysis.audio_ms
        );

        let mid = (analysis.anchor_start_ms + analysis.anchor_end_ms) / 2;
        let expected_mid = (analysis.start_offset_ms + analysis.end_offset_ms) / 2;
        assert!(
            (analysis.offset_at_ms(mid) - expected_mid).abs() <= 1,
            "{} vs {}",
            analysis.offset_at_ms(mid),
            expected_mid
        );
        assert_eq!(analysis.offset_at_ms(0), analysis.start_offset_ms);
        assert_eq!(analysis.offset_at_ms(1_000_000), analysis.end_offset_ms);
    }

    #[test]
    fn an_aligned_document_reports_no_clear_drift() {
        let speech = drift_speech_spans();
        let waveform = burst_waveform(&speech, 82_000.0);
        let subtitle = drifting_subtitle(&speech, 0.0, 0.0);

        match analyze_drift_waveform(&subtitle, &waveform)
            .expect_err("an aligned document has no drift to correct")
        {
            sync_error::Error::NoClearDrift {
                drift_ms,
                coverage,
                constant_coverage,
                improvement,
            } => {
                assert!(drift_ms.abs() < MIN_DRIFT_MS, "{drift_ms}");
                assert!(coverage > 0.95, "{coverage}");
                assert!(constant_coverage > 0.95, "{constant_coverage}");
                assert!(improvement < MIN_DRIFT_IMPROVEMENT as f32, "{improvement}");
            }
            other => panic!("expected NoClearDrift, got {other:?}"),
        }
    }

    #[test]
    fn drift_needs_two_cues_and_five_seconds_in_each_half() {
        let speech = vec![
            (5_000.0, 8_000.0),
            (18_000.0, 21_000.0),
            (60_000.0, 61_000.0),
            (65_000.0, 66_000.0),
        ];
        let waveform = burst_waveform(&speech, 70_000.0);
        let subtitle = Subtitle::new(
            speech
                .iter()
                .enumerate()
                .map(|(index, &(start, end))| {
                    Paragraph::new(
                        index as i32 + 1,
                        "cue",
                        TimeCode::new(start),
                        TimeCode::new(end),
                    )
                })
                .collect(),
        );

        match analyze_drift_waveform(&subtitle, &waveform)
            .expect_err("the late half has only 2 s of cue time")
        {
            sync_error::Error::InsufficientDriftEvidence { cues, cue_ms } => {
                assert_eq!(cues, 2);
                assert!((cue_ms - 2_000.0).abs() <= 20.0, "{cue_ms}");
            }
            other => panic!("expected InsufficientDriftEvidence, got {other:?}"),
        }

        let three_speech = vec![
            (5_000.0, 8_000.0),
            (18_000.0, 21_000.0),
            (60_000.0, 63_000.0),
        ];
        let waveform = burst_waveform(&three_speech, 70_000.0);
        let subtitle = Subtitle::new(
            three_speech
                .iter()
                .enumerate()
                .map(|(index, &(start, end))| {
                    Paragraph::new(
                        index as i32 + 1,
                        "cue",
                        TimeCode::new(start),
                        TimeCode::new(end),
                    )
                })
                .collect(),
        );
        match analyze_drift_waveform(&subtitle, &waveform)
            .expect_err("three cues cannot give two cues to each half")
        {
            sync_error::Error::InsufficientDriftEvidence { cues, .. } => {
                assert!(cues < MIN_DRIFT_HALF_CUES);
            }
            other => panic!("expected InsufficientDriftEvidence, got {other:?}"),
        }
    }

    #[test]
    fn drift_offsets_interpolate_between_anchors_and_clamp_outside() {
        let analysis = DriftAnalysis {
            start_offset_ms: -300,
            end_offset_ms: 700,
            anchor_start_ms: 1_000,
            anchor_end_ms: 11_000,
            constant_offset_ms: 0,
            coverage: 1.0,
            constant_coverage: 0.5,
            improvement: 0.5,
            baseline: 0.0,
            early_coverage: 1.0,
            early_margin: 0.5,
            late_coverage: 1.0,
            late_margin: 0.5,
            cues: 4,
            ignored_cues: 0,
            speech_ms: 0.0,
            audio_ms: 0.0,
            truncated: false,
        };

        assert_eq!(analysis.offset_at_ms(0), -300);
        assert_eq!(analysis.offset_at_ms(1_000), -300);
        assert_eq!(analysis.offset_at_ms(6_000), 200);
        assert_eq!(analysis.offset_at_ms(11_000), 700);
        assert_eq!(analysis.offset_at_ms(99_000), 700);
        assert_eq!(analysis.offsets_for_span(6_000, 9_000), (200, 500));

        let flat = DriftAnalysis {
            anchor_end_ms: 1_000,
            ..analysis
        };
        assert_eq!(flat.offset_at_ms(5_000), -300);
    }

    #[test]
    fn drift_analysis_respects_cancellation_and_waveform_bounds() {
        let speech = drift_speech_spans();
        let waveform = burst_waveform(&speech, 82_000.0);
        let subtitle = drifting_subtitle(&speech, 400.0, 1_400.0);
        let cancel = Cancel::new();
        cancel.cancel();

        let error = analyze_drift_waveform_cancellable(&subtitle, &waveform, &cancel)
            .expect_err("a cancelled drift analysis stops");
        assert!(matches!(error, sync_error::Error::Cancelled));

        let error = detect_drift_cancellable(
            &subtitle,
            Path::new("subtitle-rust-no-such-drift-media.wav"),
            &cancel,
        )
        .expect_err("a cancelled drift call does not decode");
        assert!(matches!(error, sync_error::Error::Cancelled));

        let empty = Waveform {
            peaks: Vec::new(),
            bucket_ms: BUCKET_MS,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_drift_waveform(&subtitle, &empty),
            Err(sync_error::Error::NoAudio)
        ));

        let coarse = Waveform {
            peaks: vec![0.5; 100],
            bucket_ms: 20_000.0,
            sample_rate: 8_000,
            truncated: false,
        };
        assert!(matches!(
            analyze_drift_waveform(&subtitle, &coarse),
            Err(sync_error::Error::UnsupportedWaveform { reason })
                if reason.contains("coarse")
        ));
    }

    #[test]
    fn drift_without_timed_cues_is_refused_before_decoding() {
        let error = detect_drift(
            &Subtitle::empty(),
            Path::new("subtitle-rust-no-such-media.wav"),
        )
        .expect_err("no timed cues means no drift can be measured");
        assert!(
            matches!(error, sync_error::Error::TooFewCues { cues: 0 }),
            "{error:?}"
        );
    }

    #[test]
    fn a_real_wav_measures_linear_drift_with_ffmpeg() {
        if !crate::ffmpeg_available() {
            test_support::external_tool_unavailable("audio drift test: ffmpeg is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("drift.wav");
        let speech = drift_speech_spans();
        write_burst_wav(&path, &speech, 82_000.0);
        let subtitle = drifting_subtitle(&speech, 400.0, 1_400.0);

        let analysis =
            detect_drift(&subtitle, &path).expect("ffmpeg decodes the WAV and measures drift");

        assert!(
            (analysis.start_offset_ms - 400).abs() <= 20,
            "{}",
            analysis.start_offset_ms
        );
        assert!(
            (analysis.end_offset_ms - 1_400).abs() <= 20,
            "{}",
            analysis.end_offset_ms
        );
        assert!(analysis.coverage > 0.9, "{}", analysis.coverage);
        assert!(analysis.improvement > 0.04, "{}", analysis.improvement);
    }
}
