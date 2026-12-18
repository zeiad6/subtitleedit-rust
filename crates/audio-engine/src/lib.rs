//! # Audio engine
//!
//! Audio processing utilities for subtitle synchronization, analysis, and enhancement.
//!
//! ## Interface contract
//! - Audio feature extraction (energy, silence detection)
//! - Waveform extraction from a real media file through ffmpeg
//! - Audio-driven subtitle timing adjustment: constant-offset sync and linear
//!   drift measurement against detected speech
//!
//! The waveform decoder runs an installed `ffmpeg` as a child process and reads
//! a mono f32 stream from its standard output. No shell is involved, the output
//! is capped, and a missing binary is reported as a typed error rather than
//! silently returning an empty waveform.
//!
//! `SUBTITLE_RUST_FFMPEG` is a deployment and test seam: the named binary runs
//! with this process's privileges and must already be trusted.
//!
//! [`detect_sync_offset`] compares every timed cue with the speech activity in
//! that waveform and returns the single constant shift (-30 s to +30 s) that
//! puts the most cue time on speech, with coverage and margin figures; it does
//! not change the subtitle. [`analyze_sync_waveform`] runs the same analysis on
//! a waveform the caller already decoded. It is a global-offset aid, not a
//! word-level forced aligner: it never splits or retimes a cue on its own.
//!
//! [`detect_drift`] measures whether that offset changes across the document:
//! it searches the early and late cue halves independently and returns a linear
//! correction between their anchors when it clearly beats the best constant
//! offset. [`analyze_drift_waveform`] runs the same measurement on an already
//! decoded waveform. Drift analysis also never writes the subtitle.
//!
//! # Limits
//!
//! - ffmpeg and the media's demuxer must support the file. This crate bundles
//!   no codecs.
//! - The waveform is sampled at 8 kHz and bucketed at 10 ms; it is for display
//!   and silence analysis, not audio mastering.
//! - Decoding stops after twelve hours by default. A longer file keeps the first
//!   twelve hours and sets [`Waveform::truncated`]. Sync and drift analysis over
//!   a truncated waveform compare only the cues that start inside the prefix.
//! - `align_to_audio` still has no word-level aligner and reports that rather
//!   than pretending to align speech; [`detect_sync_offset`] is the separate
//!   constant-offset analysis.

use core::{Cancel, Subtitle};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

pub mod playback;
mod sync;

pub use playback::{
    AudioSink, FakeAudioSink, PcmQueue, PlaybackClock, PlaybackError, PlaybackState,
    decode_pcm_stream, decode_pcm_stream_cancellable,
};
pub use sync::{
    DriftAnalysis, MAX_SYNC_CUES, MAX_SYNC_OFFSET_MS, SyncAnalysis, analyze_drift_waveform,
    analyze_drift_waveform_cancellable, analyze_sync_waveform, analyze_sync_waveform_cancellable,
    detect_drift, detect_drift_cancellable, detect_sync_offset, detect_sync_offset_cancellable,
    sync_error,
};

/// Frame size `extract_energy` reports: 10 ms of audio per energy value.
pub const ENERGY_FRAME_MS: f64 = 10.0;

/// The sample rate the waveform decoder requests from ffmpeg.
pub const WAVEFORM_SAMPLE_RATE: u32 = 8_000;

/// The most audio a waveform decode keeps unless the caller asks otherwise.
pub const DEFAULT_MAX_DURATION_MS: f64 = 12.0 * 60.0 * 60.0 * 1000.0;

/// The most ffmpeg standard error this crate keeps for an error message.
const MAX_STDERR_BYTES: u64 = 64 * 1024;

/// Waveform display resolution: one bucket per 10 ms of decoded audio.
pub const WAVEFORM_BUCKET_MS: f64 = 10.0;

/// How often a decode looks at the cancel flag and the child's exit while
/// ffmpeg still works.
const DECODE_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Options for [`decode_waveform`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveformOptions {
    /// Sample rate ffmpeg is asked to resample to.
    pub sample_rate: u32,
    /// The longest audio span to keep, in milliseconds.
    pub max_duration_ms: f64,
}

impl Default for WaveformOptions {
    fn default() -> Self {
        Self {
            sample_rate: WAVEFORM_SAMPLE_RATE,
            max_duration_ms: DEFAULT_MAX_DURATION_MS,
        }
    }
}

/// A peak waveform, one bucket per ten milliseconds of decoded audio.
///
/// `peaks` holds the largest absolute sample in each bucket in the range
/// `0.0..=1.0` for normalised audio. A silent bucket is zero. Values are not
/// normalised against the file's global maximum, so two files can be compared
/// on an absolute scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waveform {
    /// Peak amplitude per bucket.
    pub peaks: Vec<f32>,
    /// Milliseconds represented by each bucket.
    pub bucket_ms: f64,
    /// Sample rate of the decoded stream.
    pub sample_rate: u32,
    /// Whether decoding stopped at the duration cap.
    pub truncated: bool,
}

impl Waveform {
    /// Whether no audio bucket was decoded.
    pub fn is_empty(&self) -> bool {
        self.peaks.is_empty()
    }

    /// The decoded duration in milliseconds.
    ///
    /// This is the duration actually read, not the container's declared
    /// duration. For a truncated decode it stops at the cap.
    pub fn duration_ms(&self) -> f64 {
        self.peaks.len() as f64 * self.bucket_ms
    }

    /// The peak amplitude at `milliseconds`, or zero outside the waveform.
    pub fn peak_at_ms(&self, milliseconds: f64) -> f32 {
        if !milliseconds.is_finite() || milliseconds < 0.0 || self.bucket_ms <= 0.0 {
            return 0.0;
        }
        let index = (milliseconds / self.bucket_ms) as usize;
        self.peaks.get(index).copied().unwrap_or(0.0)
    }

    /// Resample the peaks to `width` display columns.
    ///
    /// Every output value is the maximum of the buckets it covers, so a short
    /// transient is not lost when a long file is drawn in a few hundred pixels.
    /// A zero width returns no columns; an empty waveform returns `width`
    /// zeros, which lets a caller draw a flat line without a special case.
    pub fn peaks_for_width(&self, width: usize) -> Vec<f32> {
        if width == 0 {
            return Vec::new();
        }
        if self.peaks.is_empty() {
            return vec![0.0; width];
        }
        let mut columns = Vec::with_capacity(width);
        for column in 0..width {
            let start = column * self.peaks.len() / width;
            let end = ((column + 1) * self.peaks.len() / width).max(start + 1);
            let peak = self.peaks[start..end]
                .iter()
                .copied()
                .fold(0.0_f32, f32::max);
            columns.push(peak);
        }
        columns
    }
}

/// Extract basic audio energy metrics from a raw audio buffer.
///
/// # Arguments
/// - `samples`: interleaved PCM samples (f32 or f64)
/// - `sample_rate`: samples per second
///
/// Returns one RMS value per energy frame (10 ms), so the result maps directly
/// onto millisecond offsets: frame `i` starts at `i * ENERGY_FRAME_MS`.
pub fn extract_energy(samples: &[f32], sample_rate: u32) -> Vec<f32> {
    let frame_size = ((sample_rate as f64 * ENERGY_FRAME_MS) / 1000.0).round() as usize;
    if frame_size == 0 {
        return Vec::new();
    }

    samples
        .chunks(frame_size)
        .map(|frame| {
            let sum: f32 = frame.iter().map(|s| s * s).sum();
            (sum / frame.len() as f32).sqrt()
        })
        .collect()
}

/// Detect silent periods in an audio stream based on energy threshold.
///
/// # Arguments
/// - `energy`: per-frame energy values from `extract_energy`
/// - `threshold`: energy threshold below which a frame is considered silent
/// - `min_silent_frames`: minimum consecutive silent frames to count as a silence period
///
/// Returns (start_frame, end_frame) pairs in sample frames.
pub fn detect_silence(
    energy: &[f32],
    threshold: f32,
    min_silent_frames: usize,
) -> Vec<(usize, usize)> {
    let mut silences = Vec::new();
    let mut start: Option<usize> = None;

    for (index, value) in energy.iter().enumerate() {
        match start {
            None => {
                if *value < threshold {
                    start = Some(index);
                }
            }
            Some(silence_start) => {
                if *value >= threshold {
                    if index - silence_start >= min_silent_frames {
                        silences.push((silence_start, index));
                    }
                    start = None;
                }
            }
        }
    }

    if let Some(silence_start) = start
        && energy.len() - silence_start >= min_silent_frames
    {
        silences.push((silence_start, energy.len()));
    }

    silences
}

/// Decode `path` through ffmpeg and return a display waveform.
///
/// The binary is `SUBTITLE_RUST_FFMPEG` when that variable names one, otherwise
/// `ffmpeg` on `PATH`. The variable is a deployment and test seam: the named
/// binary runs with this process's privileges and must already be trusted.
pub fn decode_waveform(
    path: &Path,
    options: &WaveformOptions,
) -> Result<Waveform, audio_error::Error> {
    let binary = std::env::var_os("SUBTITLE_RUST_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    decode_waveform_with(&binary, path, options, None)
}

/// Decode `path` under a cancellation flag.
///
/// The flag is polled while ffmpeg decodes, so a superseded task kills the
/// child instead of draining a waveform nobody will look at.
pub fn decode_waveform_cancellable(
    path: &Path,
    options: &WaveformOptions,
    cancel: &Cancel,
) -> Result<Waveform, audio_error::Error> {
    let binary = std::env::var_os("SUBTITLE_RUST_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    decode_waveform_with(&binary, path, options, Some(cancel))
}

/// Decode `path` with an explicit ffmpeg binary.
///
/// This is the testable entry point: a test can point at a known binary or at a
/// path that does not exist without mutating the process environment.
pub fn decode_waveform_with(
    ffmpeg: &Path,
    path: &Path,
    options: &WaveformOptions,
    cancel: Option<&Cancel>,
) -> Result<Waveform, audio_error::Error> {
    if !options.max_duration_ms.is_finite() || options.max_duration_ms <= 0.0 {
        return Err(audio_error::Error::Decode(
            "the waveform duration cap must be a positive number".to_string(),
        ));
    }
    let sample_rate = options.sample_rate.max(1);
    let sample_rate_text = sample_rate.to_string();
    let mut command = Command::new(ffmpeg);
    command
        .arg("-nostdin")
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar"])
        .arg(&sample_rate_text)
        .args(["-f", "f32le", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        // Lead a private Unix process group so cancellation can signal any
        // helper ffmpeg spawned together with the direct child.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let child = command
        .spawn()
        .map_err(|error| spawn_error(ffmpeg, &error))?;

    decode_stream(child, sample_rate, options.max_duration_ms, cancel)
}

/// Signal an entire Unix process group, ignoring failures.
///
/// The standard library has no signal API and the workspace adds no `libc`
/// dependency, so the group signal goes through the `kill` command. A failed
/// spawn or signal is harmless here: [`terminate_ffmpeg`] still kills and reaps
/// the direct child afterwards.
#[cfg(unix)]
fn kill_process_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-9", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Kill and reap an ffmpeg child that will not be awaited normally.
///
/// On Unix the whole process group is signalled first: an ffmpeg child that
/// spawned helpers leaves them holding the inherited stdout/stderr pipes, and
/// reader threads would stay blocked past the deadline until those helpers
/// exit. The child leads its own group by construction, so signalling the group
/// also reaches the direct child; the direct kill below stays as the fallback
/// for a missing `kill` command and for non-Unix platforms.
fn terminate_ffmpeg(child: &mut Child) {
    #[cfg(unix)]
    kill_process_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

fn spawn_error(ffmpeg: &Path, error: &std::io::Error) -> audio_error::Error {
    if error.kind() == std::io::ErrorKind::NotFound {
        audio_error::Error::ToolNotFound(ffmpeg.to_path_buf())
    } else {
        audio_error::Error::Spawn(format!("{}: {error}", ffmpeg.display()))
    }
}

/// Read ffmpeg's stdout, keeping at most the configured duration.
///
/// The child's stderr is drained on its own thread: an unconsumed pipe would
/// deadlock as soon as ffmpeg logged more than the pipe buffer.
///
/// The cancel flag is polled between reads: a decode the caller stopped kills
/// the child and answers [`audio_error::Error::Cancelled`] rather than holding
/// a pipe open for a run nobody wants.
fn decode_stream(
    mut child: Child,
    sample_rate: u32,
    max_duration_ms: f64,
    cancel: Option<&Cancel>,
) -> Result<Waveform, audio_error::Error> {
    let stderr = child.stderr.take().map(drain_stderr);
    let Some(stdout) = child.stdout.take() else {
        return Err(audio_error::Error::Spawn(
            "ffmpeg has no standard output".to_string(),
        ));
    };

    let frames_per_bucket = ((sample_rate as f64 * WAVEFORM_BUCKET_MS) / 1000.0).round() as usize;
    let frames_per_bucket = frames_per_bucket.max(1);
    let max_buckets = (max_duration_ms / WAVEFORM_BUCKET_MS) as usize;
    let capped = Arc::new(AtomicBool::new(false));
    thread::scope(|scope| -> Result<Waveform, audio_error::Error> {
        // Peak collection reads on a thread of its own: a quiet ffmpeg blocks
        // that read, and the loop below has to poll the cancel flag and the
        // child's exit without waiting behind it. Killing the child closes the
        // pipe, so the reader thread finishes and the scope joins it on the
        // way out.
        let capped_reader = Arc::clone(&capped);
        let reader = scope
            .spawn(move || collect_peaks(stdout, frames_per_bucket, max_buckets, &capped_reader));

        loop {
            if capped.load(Ordering::Relaxed) {
                // The duration cap ended the decode: stop the child that would
                // otherwise block writing into a pipe nobody reads. The helper
                // signals any Unix helper group before reaping the direct child;
                // a failed kill can mean it already exited, which the wait below
                // resolves.
                terminate_ffmpeg(&mut child);
                break;
            }
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {}
                Err(error) => {
                    return Err(audio_error::Error::Decode(format!(
                        "waiting for ffmpeg: {error}"
                    )));
                }
            }
            if cancel.is_some_and(Cancel::is_cancelled) {
                terminate_ffmpeg(&mut child);
                return match child.wait() {
                    Ok(_) => Err(audio_error::Error::Cancelled),
                    Err(error) => Err(audio_error::Error::Decode(format!(
                        "cancelling ffmpeg: {error}"
                    ))),
                };
            }
            thread::sleep(DECODE_POLL_INTERVAL);
        }

        let (peaks, truncated) = reader
            .join()
            .map_err(|_| audio_error::Error::Decode("the peak reader panicked".to_string()))??;
        let status = child
            .wait()
            .map_err(|error| audio_error::Error::Decode(format!("waiting for ffmpeg: {error}")))?;
        let stderr = stderr
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        if !status.success() && !truncated {
            let message = String::from_utf8_lossy(&stderr).trim().to_string();
            return Err(audio_error::Error::Decode(if message.is_empty() {
                format!("ffmpeg exited with {status}")
            } else {
                message
            }));
        }

        Ok(Waveform {
            peaks,
            bucket_ms: WAVEFORM_BUCKET_MS,
            sample_rate,
            truncated,
        })
    })
}

/// Read ffmpeg's f32le samples into ten-millisecond peak buckets, stopping at
/// the duration cap.
///
/// The cap is reported rather than hidden: a decode cut short by the cap is a
/// waveform of what was read, which the caller marks as truncated.
fn collect_peaks(
    mut stdout: impl Read,
    frames_per_bucket: usize,
    max_buckets: usize,
    capped: &AtomicBool,
) -> Result<(Vec<f32>, bool), audio_error::Error> {
    let mut peaks = Vec::with_capacity(max_buckets.min(4096));
    let mut pending = Vec::with_capacity(8192);
    let mut bucket_peak = 0.0_f32;
    let mut bucket_frames = 0usize;
    let mut truncated = false;
    let mut buffer = [0u8; 8192];

    loop {
        let read = stdout
            .read(&mut buffer)
            .map_err(|error| audio_error::Error::Decode(format!("reading ffmpeg: {error}")))?;
        if read == 0 {
            break;
        }
        pending.extend_from_slice(&buffer[..read]);
        let mut offset = 0;
        while offset + 4 <= pending.len() {
            let sample = f32::from_le_bytes([
                pending[offset],
                pending[offset + 1],
                pending[offset + 2],
                pending[offset + 3],
            ]);
            offset += 4;
            if sample.is_finite() {
                bucket_peak = bucket_peak.max(sample.abs().min(1.0));
            }
            bucket_frames += 1;
            if bucket_frames == frames_per_bucket {
                peaks.push(bucket_peak);
                bucket_peak = 0.0;
                bucket_frames = 0;
                if peaks.len() >= max_buckets {
                    truncated = true;
                    capped.store(true, Ordering::Relaxed);
                    break;
                }
            }
        }
        pending.drain(..offset);
        if truncated {
            break;
        }
    }

    if bucket_frames > 0 && !truncated {
        peaks.push(bucket_peak);
    }
    Ok((peaks, truncated))
}

fn drain_stderr(mut stderr: std::process::ChildStderr) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buffer = [0u8; 4096];
        while (kept.len() as u64) < MAX_STDERR_BYTES {
            match stderr.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    let room = (MAX_STDERR_BYTES as usize - kept.len()).min(read);
                    kept.extend_from_slice(&buffer[..room]);
                }
                Err(_) => break,
            }
        }
        kept
    })
}

/// Whether `ffmpeg` can be started from the configured location.
///
/// The probe runs `ffmpeg -version` and keeps no output. It answers "is a tool
/// present", not "can this file decode".
pub fn ffmpeg_available() -> bool {
    ffmpeg_available_at(
        &std::env::var_os("SUBTITLE_RUST_FFMPEG")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("ffmpeg")),
    )
}

/// Whether an explicit ffmpeg binary can be started.
pub fn ffmpeg_available_at(ffmpeg: &Path) -> bool {
    Command::new(ffmpeg)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Adjust subtitle timing based on audio analysis (e.g., align to speech onset/offset).
///
/// # Arguments
/// - `subtitle`: the subtitle to adjust
/// - `audio_path`: path to the audio file for analysis
///
/// No forced aligner is registered in this build, so the call reports that
/// instead of silently leaving the subtitle untouched. Waveform decoding is a
/// separate operation and does not pretend to align speech.
pub fn align_to_audio(
    _subtitle: &mut Subtitle,
    _audio_path: &Path,
) -> Result<(), audio_error::Error> {
    Err(audio_error::Error::Decode(
        "no forced aligner is registered in this build".to_string(),
    ))
}

/// Error type for audio engine operations.
pub mod audio_error {
    use std::path::PathBuf;

    /// The audio file could not be decoded or is unsupported.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The ffmpeg binary is not installed or not on `PATH`.
        #[error("ffmpeg was not found at {0}; install ffmpeg or set SUBTITLE_RUST_FFMPEG")]
        ToolNotFound(PathBuf),
        /// The ffmpeg process could not be started.
        #[error("ffmpeg could not be started: {0}")]
        Spawn(String),
        /// The audio file could not be decoded or is unsupported.
        #[error("Audio decode error: {0}")]
        Decode(String),
        /// The sample rate or channel layout is not supported.
        #[error("Unsupported audio layout: {0}")]
        Layout(String),
        /// The decode was cancelled: the caller's flag was set while ffmpeg
        /// was still decoding, and the child was killed and reaped.
        #[error("the decode was cancelled")]
        Cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_is_reported_per_ten_millisecond_frame() {
        let samples = vec![1.0f32; 4410]; // 100 ms at 44.1 kHz
        let energy = extract_energy(&samples, 44100);

        assert_eq!(energy.len(), 10);
        for value in &energy {
            assert!(
                (value - 1.0).abs() < 0.001,
                "a constant signal has constant energy"
            );
        }
    }

    #[test]
    fn a_zero_sample_rate_reports_nothing_rather_than_panicking() {
        assert!(extract_energy(&[1.0, 2.0], 0).is_empty());
    }

    #[test]
    fn silence_is_a_run_of_frames_below_the_threshold() {
        let mut energy = Vec::new();
        energy.extend(std::iter::repeat_n(1.0, 10));
        energy.extend(std::iter::repeat_n(0.0, 5));
        energy.extend(std::iter::repeat_n(1.0, 10));

        assert_eq!(detect_silence(&energy, 0.5, 5), vec![(10, 15)]);
    }

    #[test]
    fn a_run_shorter_than_the_minimum_is_not_a_silence() {
        let mut energy = Vec::new();
        energy.extend(std::iter::repeat_n(1.0, 3));
        energy.extend(std::iter::repeat_n(0.0, 2));
        energy.extend(std::iter::repeat_n(1.0, 3));

        assert!(detect_silence(&energy, 0.5, 3).is_empty());
    }

    #[test]
    fn alignment_reports_a_missing_aligner_instead_of_succeeding() {
        let mut subtitle = core::Subtitle::empty();
        let error = align_to_audio(&mut subtitle, Path::new("a.wav"))
            .expect_err("no aligner is registered");
        assert!(matches!(error, audio_error::Error::Decode(_)));
        assert!(subtitle.is_empty());
    }

    #[test]
    fn an_empty_waveform_has_no_duration_and_draws_a_flat_line() {
        let waveform = Waveform::default();
        assert!(waveform.is_empty());
        assert_eq!(waveform.duration_ms(), 0.0);
        assert_eq!(waveform.peak_at_ms(100.0), 0.0);
        assert_eq!(waveform.peaks_for_width(3), vec![0.0, 0.0, 0.0]);
        assert!(waveform.peaks_for_width(0).is_empty());
    }

    #[test]
    fn waveform_columns_take_the_maximum_of_the_buckets_they_cover() {
        let waveform = Waveform {
            peaks: vec![0.1, 0.9, 0.2, 0.3, 0.0, 0.8],
            bucket_ms: WAVEFORM_BUCKET_MS,
            sample_rate: WAVEFORM_SAMPLE_RATE,
            truncated: false,
        };
        assert_eq!(waveform.duration_ms(), 60.0);
        assert_eq!(waveform.peaks_for_width(3), vec![0.9, 0.3, 0.8]);
        assert_eq!(waveform.peak_at_ms(25.0), 0.2);
        assert_eq!(waveform.peak_at_ms(-1.0), 0.0);
        assert_eq!(waveform.peak_at_ms(f64::NAN), 0.0);
    }

    #[test]
    fn a_missing_ffmpeg_is_a_typed_error() {
        let options = WaveformOptions::default();
        let error = decode_waveform_with(
            Path::new("subtitle-rust-definitely-not-ffmpeg"),
            Path::new("anything.wav"),
            &options,
            None,
        )
        .expect_err("the binary does not exist");
        assert!(matches!(error, audio_error::Error::ToolNotFound(_)));
        assert!(!ffmpeg_available_at(Path::new(
            "subtitle-rust-definitely-not-ffmpeg"
        )));
    }

    #[test]
    fn an_invalid_duration_cap_is_refused() {
        let options = WaveformOptions {
            max_duration_ms: f64::NAN,
            ..WaveformOptions::default()
        };
        let error = decode_waveform_with(
            Path::new("ffmpeg"),
            Path::new("anything.wav"),
            &options,
            None,
        )
        .expect_err("a non-finite cap is invalid");
        assert!(matches!(error, audio_error::Error::Decode(_)));
    }

    /// Write a mono 16-bit PCM WAV with a constant sine, so a decode test needs
    /// no checked-in media and no encoder library.
    fn write_wav(path: &Path, sample_rate: u32, milliseconds: u32) {
        let samples = sample_rate * milliseconds / 1000;
        let mut data = Vec::with_capacity(samples as usize * 2);
        for index in 0..samples {
            let phase = 2.0 * std::f64::consts::PI * 440.0 * index as f64 / sample_rate as f64;
            let value = (phase.sin() * 12_000.0) as i16;
            data.extend_from_slice(&value.to_le_bytes());
        }
        let data_len = data.len() as u32;
        let mut wav = Vec::with_capacity(44 + data.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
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
    fn a_real_wav_decodes_to_a_waveform_when_ffmpeg_is_installed() {
        if !ffmpeg_available() {
            test_support::external_tool_unavailable(
                "ffmpeg waveform test: ffmpeg is not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("tone.wav");
        write_wav(&path, 8_000, 500);

        let waveform = decode_waveform(&path, &WaveformOptions::default())
            .expect("ffmpeg decodes a plain PCM WAV");
        assert!(
            (waveform.duration_ms() - 500.0).abs() <= 20.0,
            "about half a second decodes: {} ms",
            waveform.duration_ms()
        );
        assert!(
            waveform.peaks.iter().any(|peak| *peak > 0.1),
            "the sine has visible amplitude"
        );
        assert!(!waveform.truncated);
    }

    #[test]
    fn a_decode_cap_keeps_the_prefix_and_marks_it_truncated() {
        if !ffmpeg_available() {
            test_support::external_tool_unavailable(
                "ffmpeg waveform cap test: ffmpeg is not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("tone.wav");
        write_wav(&path, 8_000, 1_000);
        let options = WaveformOptions {
            max_duration_ms: 100.0,
            ..WaveformOptions::default()
        };

        let waveform = decode_waveform(&path, &options).expect("the capped decode completes");
        assert!(waveform.truncated);
        assert!(waveform.duration_ms() <= 110.0);
        assert!(!waveform.is_empty());
    }

    /// Read the pid a slow tool recorded, bounded like every other read: a
    /// pid is under 64 bytes, so one fill is the whole answer.
    #[cfg(unix)]
    fn read_pid(path: &Path) -> String {
        use std::io::Read as _;
        let mut file = std::fs::File::open(path).expect("the slow tool recorded its pid");
        let mut buffer = [0u8; 64];
        let read = file.read(&mut buffer).expect("the pid file reads");
        String::from_utf8_lossy(&buffer[..read]).trim().to_string()
    }

    /// Publish an executable script a child will exec moments later.
    ///
    /// The script is staged beside its final name, synced and closed, made
    /// executable, and only then renamed into place. The published inode has
    /// never been open for writing under its final name and the rename is
    /// atomic, so an exec that races the publish sees either nothing or the
    /// complete script — writing in place could still answer `ETXTBSY` on a
    /// hosted runner's overlay filesystem. The remaining transient is retried
    /// by [`test_support::retry_while_text_busy`] at the call sites.
    #[cfg(unix)]
    fn write_script(path: &Path, contents: &str) {
        use std::io::Write as _;
        use std::os::unix::fs::PermissionsExt;

        let staged = path.with_extension("staged");
        let mut file = std::fs::File::create(&staged).expect("the script stages");
        file.write_all(contents.as_bytes())
            .expect("the script writes");
        file.sync_all().expect("the script reaches storage");
        drop(file);
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
            .expect("the script is executable");
        std::fs::rename(&staged, path).expect("the script publishes");
    }

    /// A tool that sleeps until it is killed, recording its pid so the test
    /// can prove the run stopped the process and not merely stopped reading.
    #[cfg(unix)]
    fn slow_tool(directory: &Path, name: &str) -> (PathBuf, PathBuf) {
        let tool = directory.join(name);
        let pid_file = directory.join(format!("{name}.pid"));
        write_script(
            &tool,
            &format!(
                "#!/bin/sh\necho $$ > {}\nexec sleep 30\n",
                pid_file.display()
            ),
        );
        (tool, pid_file)
    }

    /// Whether a spawn error is the overlay-filesystem transient a hosted
    /// runner can answer for a just-published script.
    #[cfg(unix)]
    fn is_text_busy_spawn(error: &audio_error::Error) -> bool {
        matches!(error, audio_error::Error::Spawn(message) if message.contains("Text file busy"))
    }

    #[cfg(unix)]
    #[test]
    fn a_cancelled_decode_stops_ffmpeg_and_kills_it() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let (tool, pid_file) = slow_tool(directory.path(), "slowffmpeg");
        let audio = directory.path().join("tone.wav");
        write_wav(&audio, 8_000, 1_000);

        let cancel = Cancel::new();
        let worker = cancel.clone();
        let decode = std::thread::spawn(move || {
            test_support::retry_while_text_busy(
                || decode_waveform_with(&tool, &audio, &WaveformOptions::default(), Some(&worker)),
                is_text_busy_spawn,
            )
        });

        for _ in 0..500 {
            if pid_file.is_file() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        cancel.cancel();

        let started = std::time::Instant::now();
        let error = decode
            .join()
            .expect("the worker returns")
            .expect_err("the cancelled decode answers");
        assert!(matches!(error, audio_error::Error::Cancelled), "{error:?}");
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        let pid = read_pid(&pid_file);
        let alive = Command::new("kill")
            .arg("-0")
            .arg(&pid)
            .status()
            .is_ok_and(|status| status.success());
        assert!(!alive, "the tool {pid} is still running");
    }
}
