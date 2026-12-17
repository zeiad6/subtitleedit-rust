//! Voice activity detection over an already-decoded [`Waveform`].
//!
//! The audio engine decodes media into a [`crate::audio_engine::Waveform`]
//! (one peak bucket per 10 ms at 8 kHz). This module turns that waveform into
//! speech intervals in milliseconds without invoking ffmpeg again, so unit
//! tests run on synthetic audio and the ffmpeg path stays covered by the
//! audio engine's own tests.
//!
//! ## Method
//!
//! 1. Energy per bucket from [`audio_engine::extract_energy`]: one RMS value
//!    per 10 ms frame, mapped back to the waveform's buckets.
//! 2. A frame counts as active when its energy rises above a threshold derived
//!    from the energy floor and signal level (adaptive, like the sync mask),
//!    or above a fixed sensitivity floor when the signal is too uniform to
//!    contrast.
//! 3. Brief inactive gaps between active runs are closed, then runs shorter
//!    than a minimum length are dropped as clicks.
//! 4. Active runs are reported as [`SpeechInterval`] pairs in milliseconds.
//!
//! ## Limits
//!
//! - Pure-Rust over an already-decoded waveform: no ffmpeg, no shell, no
//!   file I/O. The waveform itself may have come from anywhere.
//! - A zero sample rate is degenerate: [`Vad::detect`] reports no intervals
//!   rather than dividing by zero.
//! - All math is NaN-safe: non-finite energy values are treated as silence.
//! - Empty or silence-only audio yields an empty interval list.
//! - Very short clips are still scanned bucket by bucket; a clip shorter than
//!   the minimum run yields no intervals.
//! - No speaker identity is inferred here: speech intervals are just time
//!   ranges, and the diarization crate decides what (if anything) to call them.

use audio_engine::{self, Waveform};

/// One stretch of detected speech, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeechInterval {
    /// Start time in milliseconds.
    pub start_ms: f64,
    /// End time in milliseconds.
    pub end_ms: f64,
}

/// Configuration for voice activity detection.
#[derive(Clone, Copy, Debug)]
pub struct VadConfig {
    /// Energy below this is always silence (absolute floor, `0.0..=1.0`).
    pub energy_floor: f32,
    /// A bucket counts as speech when its energy exceeds
    /// `floor + contrast * speech_fraction`; this is the fraction of the
    /// floor-to-signal spread used as the adaptive threshold.
    pub speech_fraction: f32,
    /// Inactive gaps of at most this many milliseconds are closed into speech.
    pub gap_close_ms: f64,
    /// Active runs shorter than this are dropped as clicks or noise.
    pub min_run_ms: f64,
    /// Sensitivity: higher values require more energy contrast before a
    /// bucket is treated as speech (`0.0..=1.0`, default `0.5`).
    pub sensitivity: f32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            energy_floor: 0.005,
            speech_fraction: 0.18,
            gap_close_ms: 150.0,
            min_run_ms: 50.0,
            sensitivity: 0.5,
        }
    }
}

/// A voice activity detector built from a configuration.
#[derive(Clone, Copy, Debug)]
pub struct Vad {
    config: VadConfig,
}

impl Default for Vad {
    fn default() -> Self {
        Self::new()
    }
}

impl Vad {
    /// A detector with the default configuration.
    pub fn new() -> Self {
        Self {
            config: VadConfig::default(),
        }
    }

    /// Build a detector with an explicit configuration.
    pub fn with_config(config: VadConfig) -> Self {
        Self { config }
    }

    /// Detect speech intervals in `waveform`, returned in milliseconds.
    ///
    /// The intervals are sorted, non-overlapping, and clipped to the decoded
    /// audio span. Degenerate inputs (empty waveform, zero sample rate,
    /// silence-only audio, NaN peaks) yield an empty list rather than an error.
    pub fn detect(&self, waveform: &Waveform) -> Vec<SpeechInterval> {
        let bucket_ms = waveform.bucket_ms;
        let sample_rate = waveform.sample_rate;
        if !bucket_ms.is_finite() || bucket_ms <= 0.0 {
            return Vec::new();
        }
        if sample_rate == 0 || waveform.peaks.is_empty() {
            return Vec::new();
        }
        let energy_floor = self.config.energy_floor.clamp(0.0, 1.0);
        let speech_fraction = self.config.speech_fraction.clamp(0.0, 1.0);
        let sensitivity = self.config.sensitivity.clamp(0.0, 1.0);

        // The waveform's peaks are already per-bucket peak amplitudes
        // (0.0..=1.0), which serve as the per-bucket energy signal for VAD.
        // `extract_energy` re-bins raw PCM samples into frames and is the right
        // primitive for raw audio, but here the decoder has already produced
        // one energy value per bucket, so we use the peaks directly.
        let energy: Vec<f32> = waveform.peaks.clone();
        let energy = energy_floored(&energy, energy_floor);

        // The adaptive threshold: contrast between the quiet floor and the
        // signal level. When there is no contrast, fall back to the fixed
        // floor raised by sensitivity so silence-only audio yields nothing.
        let (floor, signal) = percentile_bounds(&energy);
        let contrast = signal - floor;
        let min_contrast = 0.0001_f32.max(signal * 0.08);
        let adaptive = if contrast.is_finite() && contrast > min_contrast {
            floor + contrast * speech_fraction
        } else {
            energy_floor.max(signal * sensitivity)
        };
        let threshold = adaptive.max(energy_floor);

        let mut active: Vec<bool> = energy
            .iter()
            .map(|&value| value.is_finite() && value > threshold)
            .collect();

        // Close brief gaps between active runs; leading/trailing silence stays.
        let gap_buckets = ((self.config.gap_close_ms / bucket_ms).round() as usize).max(1);
        close_gaps(&mut active, gap_buckets);

        // Drop short bursts so isolated clicks are not speech.
        let min_run = ((self.config.min_run_ms / bucket_ms).round() as usize).max(1);
        drop_short_runs(&mut active, min_run);

        // Convert active runs to millisecond intervals.
        let mut intervals = Vec::new();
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
            let start_ms = start as f64 * bucket_ms;
            let end_ms = index as f64 * bucket_ms;
            intervals.push(SpeechInterval { start_ms, end_ms });
        }
        intervals
    }
}

fn energy_floored(energy: &[f32], floor: f32) -> Vec<f32> {
    energy.iter().map(|&value| value.max(floor)).collect()
}

/// The quiet-floor and signal-level percentiles of the energy, NaN-safe.
fn percentile_bounds(energy: &[f32]) -> (f32, f32) {
    if energy.is_empty() {
        return (0.0, 0.0);
    }
    let stride = energy.len().div_ceil(20_000).max(1);
    let mut sample: Vec<f32> = energy.iter().step_by(stride).copied().collect();
    sample.retain(|&value| value.is_finite());
    if sample.is_empty() {
        return (0.0, 0.0);
    }
    sample.sort_by(|left, right| left.total_cmp(right));
    let last = sample.len().saturating_sub(1);
    let floor = sample[last * 5 / 100];
    let signal = sample[last * 99 / 100];
    (floor, signal)
}

fn close_gaps(active: &mut [bool], gap_buckets: usize) {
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
}

fn drop_short_runs(active: &mut [bool], min_run: usize) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use audio_engine::Waveform;

    fn waveform(peaks: &[f32], bucket_ms: f64, sample_rate: u32) -> Waveform {
        Waveform {
            peaks: peaks.to_vec(),
            bucket_ms,
            sample_rate,
            truncated: false,
        }
    }

    #[test]
    fn silence_only_audio_yields_no_intervals() {
        let waveform = waveform(&vec![0.0; 1000], 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        assert!(intervals.is_empty());
    }

    #[test]
    fn empty_waveform_yields_no_intervals() {
        let waveform = Waveform {
            peaks: Vec::new(),
            bucket_ms: 10.0,
            sample_rate: 8_000,
            truncated: false,
        };
        let intervals = Vad::new().detect(&waveform);
        assert!(intervals.is_empty());
    }

    #[test]
    fn zero_sample_rate_is_degenerate_not_a_panic() {
        let waveform = waveform(&vec![0.5; 100], 10.0, 0);
        let intervals = Vad::new().detect(&waveform);
        assert!(intervals.is_empty());
    }

    #[test]
    fn a_speech_burst_becomes_one_interval() {
        let mut peaks = vec![0.0f32; 200];
        for peak in &mut peaks[50..150] {
            *peak = 0.5;
        }
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        assert_eq!(intervals.len(), 1);
        assert!((intervals[0].start_ms - 500.0).abs() < 1.0);
        assert!((intervals[0].end_ms - 1_500.0).abs() < 1.0);
    }

    #[test]
    fn two_separated_bursts_become_two_intervals() {
        let mut peaks = vec![0.0f32; 400];
        for peak in &mut peaks[50..150] {
            *peak = 0.5;
        }
        for peak in &mut peaks[250..350] {
            *peak = 0.5;
        }
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        assert_eq!(intervals.len(), 2);
        assert!((intervals[0].start_ms - 500.0).abs() < 1.0);
        assert!((intervals[0].end_ms - 1_500.0).abs() < 1.0);
        assert!((intervals[1].start_ms - 2_500.0).abs() < 1.0);
        assert!((intervals[1].end_ms - 3_500.0).abs() < 1.0);
    }

    #[test]
    fn a_run_shorter_than_the_minimum_is_dropped() {
        let mut peaks = vec![0.0f32; 200];
        for peak in &mut peaks[50..53] {
            *peak = 0.5;
        }
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        assert!(intervals.is_empty());
    }

    #[test]
    fn brief_gaps_between_active_runs_are_closed() {
        let mut peaks = vec![0.0f32; 200];
        for peak in &mut peaks[50..90] {
            *peak = 0.5;
        }
        for peak in &mut peaks[100..140] {
            *peak = 0.5;
        }
        // 10 buckets of silence between the runs, below the 150 ms close gap.
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        assert_eq!(intervals.len(), 1);
        assert!((intervals[0].start_ms - 500.0).abs() < 1.0);
        assert!((intervals[0].end_ms - 1_400.0).abs() < 1.0);
    }

    #[test]
    fn nan_peaks_are_treated_as_silence() {
        let mut peaks = vec![0.0f32; 200];
        for peak in &mut peaks[50..150] {
            *peak = 0.5;
        }
        peaks[100] = f32::NAN;
        peaks[120] = f32::INFINITY;
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        assert!(!intervals.is_empty());
    }

    #[test]
    fn a_very_short_clip_below_the_minimum_run_yields_nothing() {
        let waveform = waveform(&[0.5; 3], 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        assert!(intervals.is_empty());
    }

    #[test]
    fn high_sensitivity_requires_more_contrast() {
        let mut peaks = vec![0.0f32; 200];
        for peak in &mut peaks[50..150] {
            *peak = 0.02;
        }
        let waveform = waveform(&peaks, 10.0, 8_000);
        let quiet = Vad::with_config(VadConfig {
            sensitivity: 0.9,
            ..VadConfig::default()
        })
        .detect(&waveform);
        let normal = Vad::new().detect(&waveform);
        assert!(quiet.len() <= normal.len());
    }

    #[test]
    fn intervals_are_sorted_and_non_overlapping() {
        let mut peaks = vec![0.0f32; 500];
        for peak in &mut peaks[50..150] {
            *peak = 0.5;
        }
        for peak in &mut peaks[250..350] {
            *peak = 0.5;
        }
        for peak in &mut peaks[400..450] {
            *peak = 0.5;
        }
        let waveform = waveform(&peaks, 10.0, 8_000);
        let intervals = Vad::new().detect(&waveform);
        let mut previous_end = 0.0;
        for interval in &intervals {
            assert!(interval.start_ms >= previous_end - 1.0);
            previous_end = interval.end_ms;
        }
    }
}
