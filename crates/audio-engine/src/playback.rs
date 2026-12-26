//! Playback clock and PCM queue for audio output.
//!
//! This module provides the core abstractions for audio playback without
//! requiring a real audio device. The design separates:
//! - **PlaybackClock**: monotonic position, pause/resume, seek, speed, generation
//! - **PcmQueue**: bounded ring buffer between decoder and sink
//! - **AudioSink**: trait for output (real or fake)
//! - **FakeAudioSink**: deterministic sink for tests
//!
//! The ffmpeg child-process seam is preserved via `decode_pcm_stream`, which
//! streams raw f32le mono samples into a `PcmQueue` instead of computing peaks.

use core::Cancel;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use crate::audio_error;

/// How often a blocked queue operation re-checks a cancellation flag.
///
/// `Cancel` is a plain flag with no condvar wake-up, so waits that carry one
/// poll it on this interval. Queue progress and generation changes still wake
/// the condition variables immediately.
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Playback state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    /// Not started or stopped at zero.
    Stopped,
    /// Actively playing.
    Playing,
    /// Paused at a position.
    Paused,
    /// End of stream reached.
    EndOfStream,
}

/// Errors from the playback engine.
#[derive(Debug, thiserror::Error)]
pub enum PlaybackError {
    /// The ffmpeg binary was not found.
    #[error("ffmpeg was not found at {0}; install ffmpeg or set SUBTITLE_RUST_FFMPEG")]
    ToolNotFound(PathBuf),
    /// The ffmpeg process could not be started.
    #[error("ffmpeg could not be started: {0}")]
    Spawn(String),
    /// The decode failed.
    #[error("Audio decode error: {0}")]
    Decode(String),
    /// The operation was cancelled.
    #[error("the operation was cancelled")]
    Cancelled,
    /// The queue is full and the operation would block.
    #[error("the PCM queue is full")]
    QueueFull,
    /// The queue is empty and the operation would block.
    #[error("the PCM queue is empty")]
    QueueEmpty,
    /// End of stream reached.
    #[error("end of stream")]
    EndOfStream,
    /// A stale generation was detected (superseded seek/decode).
    #[error("stale generation: expected {expected}, got {actual}")]
    StaleGeneration { expected: u64, actual: u64 },
    /// The audio output sink failed.
    #[error("audio output error: {0}")]
    Sink(String),
}

impl From<audio_error::Error> for PlaybackError {
    fn from(error: audio_error::Error) -> Self {
        match error {
            audio_error::Error::ToolNotFound(p) => Self::ToolNotFound(p),
            audio_error::Error::Spawn(s) => Self::Spawn(s),
            audio_error::Error::Decode(s) => Self::Decode(s),
            audio_error::Error::Layout(s) => Self::Decode(s),
            audio_error::Error::Cancelled => Self::Cancelled,
        }
    }
}

/// A monotonically increasing generation counter for invalidating stale work.
///
/// Each seek or pipeline reset increments the generation. Decoders and sinks
/// capture the generation at start and abort if it changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Generation(u64);

impl Generation {
    /// Create a new generation at zero.
    pub fn new() -> Self {
        Self(0)
    }

    /// Increment to the next generation.
    pub fn increment(&mut self) -> Self {
        self.0 = self.0.wrapping_add(1);
        *self
    }

    /// Current value.
    pub fn value(&self) -> u64 {
        self.0
    }

    /// Check if this generation matches another.
    pub fn matches(&self, other: Generation) -> bool {
        self.0 == other.0
    }
}

/// Playback clock: monotonic position with pause/resume/seek/speed.
///
/// The clock tracks a logical position in milliseconds. When playing, it
/// advances at `speed` × real time. Pausing freezes the position. Seeking
/// jumps the position and increments the generation to invalidate in-flight
/// decode work.
#[derive(Debug)]
pub struct PlaybackClock {
    /// Base position at the last state change (ms).
    base_ms: f64,
    /// Monotonic instant when the clock last entered Playing state.
    started_at: Option<std::time::Instant>,
    /// Current playback speed (1.0 = normal).
    speed: f64,
    /// Current state.
    state: PlaybackState,
    /// Generation counter for invalidation.
    generation: Generation,
    /// Total duration if known (ms).
    duration_ms: Option<f64>,
}

impl PlaybackClock {
    /// Create a new clock at position 0, stopped.
    pub fn new() -> Self {
        Self {
            base_ms: 0.0,
            started_at: None,
            speed: 1.0,
            state: PlaybackState::Stopped,
            generation: Generation::new(),
            duration_ms: None,
        }
    }

    /// Create a clock with a known duration.
    pub fn with_duration(duration_ms: f64) -> Self {
        let mut clock = Self::new();
        clock.duration_ms = Some(duration_ms.max(0.0));
        clock
    }

    /// Current playback state.
    pub fn state(&self) -> PlaybackState {
        self.state
    }

    /// Current playback speed.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Current generation.
    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// Known duration, if any.
    pub fn duration_ms(&self) -> Option<f64> {
        self.duration_ms
    }

    /// Current position in milliseconds.
    ///
    /// When Playing, advances at `speed` × real time since `started_at`.
    /// When Paused or Stopped, returns the frozen `base_ms`.
    /// Clamped to `duration_ms` if known.
    pub fn position_ms(&self) -> f64 {
        let pos = match self.state {
            PlaybackState::Playing => {
                if let Some(started) = self.started_at {
                    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
                    self.base_ms + elapsed * self.speed
                } else {
                    self.base_ms
                }
            }
            PlaybackState::Paused | PlaybackState::Stopped => self.base_ms,
            PlaybackState::EndOfStream => self.duration_ms.unwrap_or(self.base_ms),
        };
        if let Some(dur) = self.duration_ms {
            pos.clamp(0.0, dur)
        } else {
            pos.max(0.0)
        }
    }

    /// Start or resume playback.
    ///
    /// If Playing, nothing changes. From Paused or Stopped it continues at the
    /// current position: a fresh clock is at zero, and a seek made while
    /// stopped must not be undone by pressing play.
    /// Returns the new generation.
    pub fn play(&mut self) -> Generation {
        if self.state == PlaybackState::EndOfStream {
            return self.generation;
        }
        self.state = PlaybackState::Playing;
        self.started_at = Some(std::time::Instant::now());
        self.generation.increment()
    }

    /// Pause playback, freezing the current position.
    ///
    /// Returns the new generation.
    pub fn pause(&mut self) -> Generation {
        if self.state != PlaybackState::Playing {
            return self.generation;
        }
        self.base_ms = self.position_ms();
        self.state = PlaybackState::Paused;
        self.started_at = None;
        self.generation.increment()
    }

    /// Stop playback and reset position to zero.
    ///
    /// Returns the new generation.
    pub fn stop(&mut self) -> Generation {
        self.base_ms = 0.0;
        self.state = PlaybackState::Stopped;
        self.started_at = None;
        self.generation.increment()
    }

    /// Seek to a position in milliseconds.
    ///
    /// Clamps to [0, duration_ms]. Returns the new generation to invalidate
    /// any in-flight decode work.
    pub fn seek(&mut self, ms: f64) -> Generation {
        let target = if let Some(dur) = self.duration_ms {
            ms.clamp(0.0, dur)
        } else {
            ms.max(0.0)
        };
        self.base_ms = target;
        self.started_at = if self.state == PlaybackState::Playing {
            Some(std::time::Instant::now())
        } else {
            None
        };
        // Clear EndOfStream state when seeking to a valid position.
        if target >= self.duration_ms.unwrap_or(f64::INFINITY) {
            self.state = PlaybackState::EndOfStream;
        } else if self.state == PlaybackState::EndOfStream {
            self.state = PlaybackState::Stopped;
        }
        self.generation.increment()
    }

    /// Re-anchor the clock to a run's start position when decoder startup
    /// latency has pushed the clock past it.
    ///
    /// When playing and the current position is more than `tolerance_ms` past
    /// `position_ms` — which happens when a slow decoder (ffprobe plus ffmpeg
    /// with `-ss`) starts after the clock has already advanced toward the
    /// run's end — the clock is re-anchored to `position_ms`, clamped to
    /// `[0, duration_ms]` the same way [`Self::seek`] clamps, and `started_at`
    /// is reset to now while the state stays `Playing`. A startup-delayed
    /// first frame is then presented instead of dropped as late.
    ///
    /// Returns `true` when the clock was re-anchored, `false` otherwise — also
    /// `false` for non-finite `position_ms` or `tolerance_ms`, and whenever
    /// the state is not `Playing`. The state is not changed for `Stopped`,
    /// `Paused` or `EndOfStream`.
    pub fn align_run_start(&mut self, position_ms: f64, tolerance_ms: f64) -> bool {
        if !position_ms.is_finite() || !tolerance_ms.is_finite() {
            return false;
        }
        if self.state != PlaybackState::Playing {
            return false;
        }
        if self.position_ms() <= position_ms + tolerance_ms {
            return false;
        }
        let target = if let Some(duration) = self.duration_ms {
            position_ms.clamp(0.0, duration)
        } else {
            position_ms.max(0.0)
        };
        self.base_ms = target;
        self.started_at = Some(std::time::Instant::now());
        true
    }

    /// Set playback speed (1.0 = normal, 0.5 = half, 2.0 = double).
    ///
    /// Speed must be positive. Returns the new generation if speed changed.
    pub fn set_speed(&mut self, speed: f64) -> Generation {
        if !speed.is_finite() || speed <= 0.0 {
            return self.generation;
        }
        if (speed - self.speed).abs() < f64::EPSILON {
            return self.generation;
        }
        // Adjust base_ms so position is continuous across speed change.
        self.base_ms = self.position_ms();
        self.speed = speed;
        self.started_at = if self.state == PlaybackState::Playing {
            Some(std::time::Instant::now())
        } else {
            None
        };
        self.generation.increment()
    }

    /// Mark end of stream reached.
    pub fn mark_end_of_stream(&mut self) -> Generation {
        self.state = PlaybackState::EndOfStream;
        self.started_at = None;
        self.generation.increment()
    }

    /// Check if the current generation matches `expected`.
    ///
    /// Returns `Ok(())` if current, `Err(PlaybackError::StaleGeneration)` if stale.
    pub fn check_generation(&self, expected: Generation) -> Result<(), PlaybackError> {
        if self.generation.matches(expected) {
            Ok(())
        } else {
            Err(PlaybackError::StaleGeneration {
                expected: expected.value(),
                actual: self.generation.value(),
            })
        }
    }
}

impl Default for PlaybackClock {
    fn default() -> Self {
        Self::new()
    }
}

/// A bounded PCM sample queue (ring buffer) for decoder→sink communication.
///
/// The queue holds mono f32 samples at a fixed sample rate. The decoder pushes
/// samples; the sink pulls them. Both ends respect `Cancel` and generation
/// invalidation.
#[derive(Debug)]
pub struct PcmQueue {
    /// Immutable configuration.
    capacity: usize,
    sample_rate: u32,
    /// Synchronization primitives.
    not_empty: Condvar,
    not_full: Condvar,
    /// Mutable state protected by the mutex.
    state: Mutex<PcmQueueState>,
}

#[derive(Debug)]
struct PcmQueueState {
    buffer: Vec<f32>,
    read_idx: usize,
    write_idx: usize,
    len: usize,
    eos: bool,
    generation: Generation,
}

impl PcmQueue {
    /// Create a new PCM queue with the given capacity (in samples) and sample rate.
    pub fn new(capacity_samples: usize, sample_rate: u32) -> Self {
        let capacity = capacity_samples.max(1);
        Self {
            capacity,
            sample_rate,
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
            state: Mutex::new(PcmQueueState {
                buffer: vec![0.0; capacity],
                read_idx: 0,
                write_idx: 0,
                len: 0,
                eos: false,
                generation: Generation::new(),
            }),
        }
    }

    /// Sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Capacity in samples.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Current length in samples.
    pub fn len(&self) -> usize {
        self.state.lock().unwrap().len
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.state.lock().unwrap().len == 0
    }

    /// Whether the queue is full.
    pub fn is_full(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.len == self.capacity
    }

    /// Whether end-of-stream has been signaled.
    pub fn is_eos(&self) -> bool {
        self.state.lock().unwrap().eos
    }

    /// Current generation.
    pub fn generation(&self) -> Generation {
        self.state.lock().unwrap().generation
    }

    /// Push samples into the queue, blocking until space is available or cancelled.
    ///
    /// Returns the number of samples written (may be less than `samples.len()` if
    /// cancelled or EOS). Returns `Err(PlaybackError::StaleGeneration)` if the
    /// generation changed during the call.
    pub fn push(
        &self,
        samples: &[f32],
        cancel: Option<&Cancel>,
        expected_gen: Generation,
    ) -> Result<usize, PlaybackError> {
        let mut written = 0;
        let mut guard = self.state.lock().unwrap();

        // Check generation and EOS upfront
        if !guard.generation.matches(expected_gen) {
            return Err(PlaybackError::StaleGeneration {
                expected: expected_gen.value(),
                actual: guard.generation.value(),
            });
        }
        if guard.eos {
            return Err(PlaybackError::EndOfStream);
        }

        while written < samples.len() {
            if cancel.is_some_and(Cancel::is_cancelled) {
                break;
            }
            if !guard.generation.matches(expected_gen) {
                return Err(PlaybackError::StaleGeneration {
                    expected: expected_gen.value(),
                    actual: guard.generation.value(),
                });
            }

            let space = self.capacity - guard.len;
            if space == 0 {
                // Wait for space, but respect cancel and generation.
                guard = match cancel {
                    Some(_) => {
                        let (next, _) = self
                            .not_full
                            .wait_timeout(guard, CANCEL_POLL_INTERVAL)
                            .unwrap();
                        next
                    }
                    None => self.not_full.wait(guard).unwrap(),
                };
                // Re-check after wake.
                if cancel.is_some_and(Cancel::is_cancelled) {
                    break;
                }
                if !guard.generation.matches(expected_gen) {
                    return Err(PlaybackError::StaleGeneration {
                        expected: expected_gen.value(),
                        actual: guard.generation.value(),
                    });
                }
                continue;
            }

            let to_write = (samples.len() - written).min(space);
            let write_idx = guard.write_idx;
            let first_chunk = (self.capacity - write_idx).min(to_write);
            guard.buffer[write_idx..write_idx + first_chunk]
                .copy_from_slice(&samples[written..written + first_chunk]);
            if first_chunk < to_write {
                guard.buffer[..to_write - first_chunk]
                    .copy_from_slice(&samples[written + first_chunk..written + to_write]);
            }
            guard.write_idx = (write_idx + to_write) % self.capacity;
            guard.len += to_write;
            written += to_write;

            self.not_empty.notify_one();
        }

        Ok(written)
    }

    /// Try to push samples without blocking.
    ///
    /// Returns the number of samples written (0 if full). Returns
    /// `Err(PlaybackError::StaleGeneration)` if generation changed.
    pub fn try_push(
        &self,
        samples: &[f32],
        expected_gen: Generation,
    ) -> Result<usize, PlaybackError> {
        let mut guard = self.state.lock().unwrap();

        if !guard.generation.matches(expected_gen) {
            return Err(PlaybackError::StaleGeneration {
                expected: expected_gen.value(),
                actual: guard.generation.value(),
            });
        }
        if guard.eos {
            return Err(PlaybackError::EndOfStream);
        }

        let space = self.capacity - guard.len;
        if space == 0 {
            return Ok(0);
        }

        let to_write = samples.len().min(space);
        let write_idx = guard.write_idx;
        let first_chunk = (self.capacity - write_idx).min(to_write);
        guard.buffer[write_idx..write_idx + first_chunk].copy_from_slice(&samples[..first_chunk]);
        if first_chunk < to_write {
            guard.buffer[..to_write - first_chunk].copy_from_slice(&samples[first_chunk..to_write]);
        }
        guard.write_idx = (write_idx + to_write) % self.capacity;
        guard.len += to_write;

        self.not_empty.notify_one();
        Ok(to_write)
    }

    /// Pop samples from the queue, blocking until samples are available or cancelled.
    ///
    /// Returns the number of samples read (may be less than `out.len()` if EOS or
    /// cancelled). Returns `Err(PlaybackError::StaleGeneration)` if generation
    /// changed.
    pub fn pop(
        &self,
        out: &mut [f32],
        cancel: Option<&Cancel>,
        expected_gen: Generation,
    ) -> Result<usize, PlaybackError> {
        let mut read = 0;
        let mut guard = self.state.lock().unwrap();

        if !guard.generation.matches(expected_gen) {
            return Err(PlaybackError::StaleGeneration {
                expected: expected_gen.value(),
                actual: guard.generation.value(),
            });
        }

        while read < out.len() {
            if cancel.is_some_and(Cancel::is_cancelled) {
                break;
            }
            if !guard.generation.matches(expected_gen) {
                return Err(PlaybackError::StaleGeneration {
                    expected: expected_gen.value(),
                    actual: guard.generation.value(),
                });
            }

            if guard.len == 0 {
                if guard.eos {
                    break;
                }
                guard = match cancel {
                    Some(_) => {
                        let (next, _) = self
                            .not_empty
                            .wait_timeout(guard, CANCEL_POLL_INTERVAL)
                            .unwrap();
                        next
                    }
                    None => self.not_empty.wait(guard).unwrap(),
                };
                if cancel.is_some_and(Cancel::is_cancelled) {
                    break;
                }
                if !guard.generation.matches(expected_gen) {
                    return Err(PlaybackError::StaleGeneration {
                        expected: expected_gen.value(),
                        actual: guard.generation.value(),
                    });
                }
                continue;
            }

            let to_read = (out.len() - read).min(guard.len);
            let first_chunk = (self.capacity - guard.read_idx).min(to_read);
            out[read..read + first_chunk]
                .copy_from_slice(&guard.buffer[guard.read_idx..guard.read_idx + first_chunk]);
            if first_chunk < to_read {
                out[read + first_chunk..read + to_read]
                    .copy_from_slice(&guard.buffer[..to_read - first_chunk]);
            }
            guard.read_idx = (guard.read_idx + to_read) % self.capacity;
            guard.len -= to_read;
            read += to_read;

            self.not_full.notify_one();
        }

        Ok(read)
    }

    /// Try to pop samples without blocking.
    ///
    /// Returns the number of samples read (0 if empty and not EOS). Returns
    /// `Err(PlaybackError::StaleGeneration)` if generation changed.
    pub fn try_pop(
        &self,
        out: &mut [f32],
        expected_gen: Generation,
    ) -> Result<usize, PlaybackError> {
        let mut guard = self.state.lock().unwrap();

        if !guard.generation.matches(expected_gen) {
            return Err(PlaybackError::StaleGeneration {
                expected: expected_gen.value(),
                actual: guard.generation.value(),
            });
        }

        if guard.len == 0 {
            if guard.eos {
                return Err(PlaybackError::EndOfStream);
            }
            return Ok(0);
        }

        let to_read = out.len().min(guard.len);
        let first_chunk = (self.capacity - guard.read_idx).min(to_read);
        out[..first_chunk]
            .copy_from_slice(&guard.buffer[guard.read_idx..guard.read_idx + first_chunk]);
        if first_chunk < to_read {
            out[first_chunk..to_read].copy_from_slice(&guard.buffer[..to_read - first_chunk]);
        }
        guard.read_idx = (guard.read_idx + to_read) % self.capacity;
        guard.len -= to_read;

        self.not_full.notify_one();
        Ok(to_read)
    }

    /// Signal end of stream.
    ///
    /// Wakes all waiters. Returns the current generation (unchanged).
    pub fn signal_eos(&self) -> Generation {
        let mut guard = self.state.lock().unwrap();
        guard.eos = true;
        self.not_empty.notify_all();
        self.not_full.notify_all();
        guard.generation
    }

    /// Invalidate current generation (e.g., on seek).
    ///
    /// Wakes all waiters so they can observe the stale generation.
    pub fn invalidate(&self) -> Generation {
        let mut guard = self.state.lock().unwrap();
        let new_gen = guard.generation.increment();
        self.not_empty.notify_all();
        self.not_full.notify_all();
        new_gen
    }

    /// Clear the queue without changing generation.
    pub fn clear(&self) {
        let mut guard = self.state.lock().unwrap();
        guard.read_idx = 0;
        guard.write_idx = 0;
        guard.len = 0;
        guard.eos = false;
        self.not_empty.notify_all();
        self.not_full.notify_all();
    }

    /// Duration of queued audio in milliseconds.
    pub fn queued_duration_ms(&self) -> f64 {
        let guard = self.state.lock().unwrap();
        (guard.len as f64 / self.sample_rate as f64) * 1000.0
    }
}

/// Audio output sink trait.
///
/// Implementors receive decoded PCM samples and are responsible for delivering
/// them to the audio hardware (or recording them for tests). The sink is
/// pull-based: the playback engine calls `write` with available samples.
pub trait AudioSink: Send + Sync {
    /// Write samples to the sink.
    ///
    /// Returns the number of samples consumed (may be less than `samples.len()`
    /// if the sink's internal buffer is full). The caller should retry the
    /// remaining samples.
    fn write(&self, samples: &[f32]) -> Result<usize, PlaybackError>;

    /// Pause the sink (stop pulling, preserve buffers).
    fn pause(&self) -> Result<(), PlaybackError>;

    /// Resume the sink after pause.
    fn resume(&self) -> Result<(), PlaybackError>;

    /// Flush any buffered samples (block until played or cancelled).
    fn flush(&self, cancel: Option<&Cancel>) -> Result<(), PlaybackError>;

    /// Current sink latency in milliseconds (estimated).
    fn latency_ms(&self) -> f64;

    /// Reset the sink (clear buffers, stop).
    fn reset(&self) -> Result<(), PlaybackError>;
}

/// A fake audio sink for deterministic testing.
///
/// Records all written buffers and simulates configurable latency/underrun
/// behavior without any real audio device.
#[derive(Debug, Default)]
pub struct FakeAudioSink {
    /// All samples written, in order.
    written: Mutex<Vec<f32>>,
    /// Simulated latency in ms.
    latency_ms: Mutex<f64>,
    /// Whether the sink is paused.
    paused: Mutex<bool>,
    /// Simulate underrun: fail writes after this many samples.
    underrun_after: Mutex<Option<usize>>,
    /// Samples written since last reset.
    written_count: Mutex<usize>,
}

impl FakeAudioSink {
    /// Create a new fake sink with zero latency.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a fake sink with simulated latency.
    pub fn with_latency(latency_ms: f64) -> Self {
        Self {
            latency_ms: Mutex::new(latency_ms.max(0.0)),
            ..Default::default()
        }
    }

    /// Configure simulated underrun after N samples.
    pub fn with_underrun_after(self, samples: usize) -> Self {
        *self.underrun_after.lock().unwrap() = Some(samples);
        self
    }

    /// Get all samples written so far.
    pub fn written_samples(&self) -> Vec<f32> {
        self.written.lock().unwrap().clone()
    }

    /// Get the number of samples written.
    pub fn written_count(&self) -> usize {
        *self.written_count.lock().unwrap()
    }

    /// Clear recorded samples.
    pub fn clear(&self) {
        self.written.lock().unwrap().clear();
        *self.written_count.lock().unwrap() = 0;
    }

    /// Set simulated latency.
    pub fn set_latency(&self, ms: f64) {
        *self.latency_ms.lock().unwrap() = ms.max(0.0);
    }
}

impl AudioSink for FakeAudioSink {
    fn write(&self, samples: &[f32]) -> Result<usize, PlaybackError> {
        let mut written = self.written.lock().unwrap();
        let mut count = self.written_count.lock().unwrap();

        if *self.paused.lock().unwrap() {
            return Ok(0);
        }

        if let Some(limit) = *self.underrun_after.lock().unwrap() {
            if *count >= limit {
                return Err(PlaybackError::QueueFull);
            }
            let allowed = (limit - *count).min(samples.len());
            written.extend_from_slice(&samples[..allowed]);
            *count += allowed;
            return Ok(allowed);
        }

        written.extend_from_slice(samples);
        *count += samples.len();
        Ok(samples.len())
    }

    fn pause(&self) -> Result<(), PlaybackError> {
        *self.paused.lock().unwrap() = true;
        Ok(())
    }

    fn resume(&self) -> Result<(), PlaybackError> {
        *self.paused.lock().unwrap() = false;
        Ok(())
    }

    fn flush(&self, _cancel: Option<&Cancel>) -> Result<(), PlaybackError> {
        Ok(())
    }

    fn latency_ms(&self) -> f64 {
        *self.latency_ms.lock().unwrap()
    }

    fn reset(&self) -> Result<(), PlaybackError> {
        self.clear();
        *self.paused.lock().unwrap() = false;
        *self.underrun_after.lock().unwrap() = None;
        Ok(())
    }
}

/// An audio sink with no output device: it accepts every sample and drops it.
///
/// The playback clock still paces presentation, so a headless machine plays
/// video in real time without pretending it made a sound. Pause and resume are
/// honoured so the transport behaves the same with or without a device.
#[derive(Debug, Default)]
pub struct NullAudioSink {
    paused: AtomicBool,
}

impl NullAudioSink {
    /// Create a null sink.
    pub fn new() -> Self {
        Self::default()
    }
}

impl AudioSink for NullAudioSink {
    fn write(&self, samples: &[f32]) -> Result<usize, PlaybackError> {
        if self.paused.load(Ordering::Relaxed) {
            return Ok(0);
        }
        Ok(samples.len())
    }

    fn pause(&self) -> Result<(), PlaybackError> {
        self.paused.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn resume(&self) -> Result<(), PlaybackError> {
        self.paused.store(false, Ordering::Relaxed);
        Ok(())
    }

    fn flush(&self, _cancel: Option<&Cancel>) -> Result<(), PlaybackError> {
        Ok(())
    }

    fn latency_ms(&self) -> f64 {
        0.0
    }

    fn reset(&self) -> Result<(), PlaybackError> {
        self.paused.store(false, Ordering::Relaxed);
        Ok(())
    }
}

/// How many sample chunks wait between the playback thread and the player
/// process before a write reports backpressure.
const SINK_BUFFER_CHUNKS: usize = 8;

/// A real audio sink that streams mono f32 PCM into an external player.
///
/// The player is the platform's own command (`aplay`, `paplay` or `pw-play` on
/// Linux), discovered on `PATH`; nothing is linked into the binary and no
/// `unsafe` is needed. A writer thread drains a bounded in-process buffer into
/// the child's standard input, which blocks at the device's rate. That
/// backpressure is what paces playback, and the fixed buffer is what keeps
/// memory bounded when the device is slower than the decoder.
///
/// The child is killed and reaped by [`AudioSink::reset`] or on drop, so a
/// stopped playback leaves no process writing to a dead pipe. Pause signals the
/// child with `SIGSTOP` on Unix (through the `kill` command, as the decoders do)
/// and resume continues it; elsewhere pause only stops accepting samples and
/// the device finishes what it already buffered.
pub struct ProcessAudioSink {
    sample_rate: u32,
    program: PathBuf,
    args: Vec<String>,
    state: Mutex<ProcessState>,
    paused: AtomicBool,
}

struct ProcessState {
    child: Option<Child>,
    writer: Option<thread::JoinHandle<()>>,
    sender: Option<mpsc::SyncSender<Vec<f32>>>,
    /// Samples the writer thread has handed to the player.
    played: Arc<AtomicU64>,
    /// Samples accepted by [`ProcessAudioSink::write`].
    written: u64,
    /// Set by the writer thread when the player's pipe closed.
    writer_done: Arc<AtomicBool>,
}

impl ProcessAudioSink {
    /// A sink that streams into `program args...`.
    ///
    /// The command must read raw mono f32le samples from standard input. The
    /// explicit form exists for tests (a script that records its input) and for
    /// deployments with a player outside `PATH`.
    pub fn with_command(program: impl Into<PathBuf>, args: Vec<String>, sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            program: program.into(),
            args,
            state: Mutex::new(ProcessState {
                child: None,
                writer: None,
                sender: None,
                played: Arc::new(AtomicU64::new(0)),
                written: 0,
                writer_done: Arc::new(AtomicBool::new(false)),
            }),
            paused: AtomicBool::new(false),
        }
    }

    /// The first installed player on this host, configured for `sample_rate`.
    ///
    /// Returns `None` when no supported player is on `PATH`: the caller then
    /// plays silently with [`NullAudioSink`] instead of failing.
    pub fn discover(sample_rate: u32) -> Option<Self> {
        for name in ["aplay", "paplay", "pw-play"] {
            let Some(program) = find_in_path(name) else {
                continue;
            };
            return Some(Self::with_command(
                program,
                player_args(name, sample_rate),
                sample_rate,
            ));
        }
        None
    }

    /// Sample rate the sink was configured for.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The player command this sink drives, for a status line.
    pub fn program(&self) -> &Path {
        &self.program
    }

    fn ensure_started(&self, state: &mut ProcessState) -> Result<(), PlaybackError> {
        if state.child.is_some() {
            return Ok(());
        }
        let mut child = Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                PlaybackError::Sink(format!(
                    "could not start {}: {error}",
                    self.program.display()
                ))
            })?;
        let Some(mut stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PlaybackError::Sink(
                "the audio player has no standard input".to_string(),
            ));
        };
        let (sender, receiver) = mpsc::sync_channel::<Vec<f32>>(SINK_BUFFER_CHUNKS);
        let played = Arc::clone(&state.played);
        let writer_done = Arc::clone(&state.writer_done);
        writer_done.store(false, Ordering::Relaxed);
        state.writer = Some(thread::spawn(move || {
            while let Ok(samples) = receiver.recv() {
                let mut bytes = Vec::with_capacity(samples.len() * 4);
                for sample in &samples {
                    bytes.extend_from_slice(&sample.to_le_bytes());
                }
                if stdin.write_all(&bytes).is_err() {
                    break;
                }
                played.fetch_add(samples.len() as u64, Ordering::Relaxed);
            }
            let _ = stdin.flush();
            writer_done.store(true, Ordering::Relaxed);
            // Dropping stdin closes the pipe, so the player can finish.
        }));
        state.sender = Some(sender);
        state.child = Some(child);
        Ok(())
    }

    #[cfg(unix)]
    fn signal(&self, signal: &str) {
        if let Some(child) = self.state.lock().unwrap().child.as_ref() {
            let _ = Command::new("kill")
                .args([signal, &child.id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    #[cfg(not(unix))]
    fn signal(&self, _signal: &str) {}
}

impl Drop for ProcessAudioSink {
    fn drop(&mut self) {
        let _ = self.reset();
    }
}

impl AudioSink for ProcessAudioSink {
    fn write(&self, samples: &[f32]) -> Result<usize, PlaybackError> {
        if samples.is_empty() || self.paused.load(Ordering::Relaxed) {
            return Ok(0);
        }
        let mut state = self.state.lock().unwrap();
        self.ensure_started(&mut state)?;
        if state.writer_done.load(Ordering::Relaxed) {
            return Err(PlaybackError::Sink(
                "the audio player stopped reading".to_string(),
            ));
        }
        let Some(sender) = state.sender.as_ref() else {
            return Err(PlaybackError::Sink(
                "the audio writer is not running".to_string(),
            ));
        };
        let chunk = samples.to_vec();
        let length = chunk.len();
        match sender.try_send(chunk) {
            Ok(()) => {
                state.written += length as u64;
                Ok(length)
            }
            // The device is behind: the caller retries the same samples.
            Err(mpsc::TrySendError::Full(_)) => Ok(0),
            Err(mpsc::TrySendError::Disconnected(_)) => {
                Err(PlaybackError::Sink("the audio player exited".to_string()))
            }
        }
    }

    fn pause(&self) -> Result<(), PlaybackError> {
        self.paused.store(true, Ordering::Relaxed);
        self.signal("-STOP");
        Ok(())
    }

    fn resume(&self) -> Result<(), PlaybackError> {
        self.paused.store(false, Ordering::Relaxed);
        self.signal("-CONT");
        Ok(())
    }

    fn flush(&self, cancel: Option<&Cancel>) -> Result<(), PlaybackError> {
        loop {
            if cancel.is_some_and(Cancel::is_cancelled) {
                return Err(PlaybackError::Cancelled);
            }
            let (played, written, done) = {
                let state = self.state.lock().unwrap();
                (
                    state.played.load(Ordering::Relaxed),
                    state.written,
                    state.writer_done.load(Ordering::Relaxed),
                )
            };
            if played >= written {
                return Ok(());
            }
            if done {
                return Err(PlaybackError::Sink(
                    "the audio player stopped before the buffer drained".to_string(),
                ));
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn latency_ms(&self) -> f64 {
        let state = self.state.lock().unwrap();
        let pending = state
            .written
            .saturating_sub(state.played.load(Ordering::Relaxed));
        pending as f64 * 1000.0 / self.sample_rate as f64
    }

    fn reset(&self) -> Result<(), PlaybackError> {
        let mut state = self.state.lock().unwrap();
        if let Some(mut child) = state.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        state.sender.take();
        if let Some(writer) = state.writer.take() {
            let _ = writer.join();
        }
        state.written = 0;
        state.played.store(0, Ordering::Relaxed);
        state.writer_done.store(false, Ordering::Relaxed);
        self.paused.store(false, Ordering::Relaxed);
        Ok(())
    }
}

/// The default sink for this host: a real player when one is installed, the
/// silent sink otherwise.
pub fn default_audio_sink(sample_rate: u32) -> Arc<dyn AudioSink> {
    match ProcessAudioSink::discover(sample_rate) {
        Some(sink) => Arc::new(sink),
        None => Arc::new(NullAudioSink::new()),
    }
}

/// The arguments that make `name` play raw mono f32le from standard input.
fn player_args(name: &str, sample_rate: u32) -> Vec<String> {
    let rate = sample_rate.max(1).to_string();
    match name {
        "aplay" => [
            "-q", "-f", "FLOAT_LE", "-r", &rate, "-c", "1", "-t", "raw", "-",
        ]
        .iter()
        .map(|arg| arg.to_string())
        .collect(),
        "paplay" => vec![
            "--raw".to_string(),
            "--format=float32le".to_string(),
            format!("--rate={rate}"),
            "--channels=1".to_string(),
        ],
        "pw-play" => vec![
            "--format=f32".to_string(),
            format!("--rate={rate}"),
            "--channels=1".to_string(),
            "-".to_string(),
        ],
        _ => vec![format!("--rate={rate}")],
    }
}

/// The first executable named `name` in `PATH`.
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|directory| {
        let candidate = directory.join(name);
        is_executable(&candidate).then_some(candidate)
    })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && std::fs::metadata(path)
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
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
/// On Unix the whole process group is signalled first so helper processes cannot
/// outlive a cancelled or stale-generation decode while holding its pipes. The
/// child leads its own group by construction; the direct kill below remains as
/// the fallback for a missing `kill` command and non-Unix platforms.
fn terminate_ffmpeg(child: &mut Child) {
    #[cfg(unix)]
    kill_process_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// Decode a media file to raw PCM samples (f32le mono) via ffmpeg, pushing into a `PcmQueue`.
///
/// This is the playback counterpart to `decode_waveform`: instead of computing
/// display peaks, it streams raw samples to the queue for real-time playback.
///
/// The binary is `SUBTITLE_RUST_FFMPEG` when that variable names one, otherwise
/// `ffmpeg` on `PATH`.
pub fn decode_pcm_stream(
    path: &Path,
    queue: &PcmQueue,
    sample_rate: u32,
    max_duration_ms: f64,
) -> Result<(), PlaybackError> {
    let binary = std::env::var_os("SUBTITLE_RUST_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    decode_pcm_stream_with(&binary, path, queue, sample_rate, max_duration_ms, None)
}

/// Decode with cancellation support.
pub fn decode_pcm_stream_cancellable(
    path: &Path,
    queue: &PcmQueue,
    sample_rate: u32,
    max_duration_ms: f64,
    cancel: &Cancel,
) -> Result<(), PlaybackError> {
    let binary = std::env::var_os("SUBTITLE_RUST_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    decode_pcm_stream_with(
        &binary,
        path,
        queue,
        sample_rate,
        max_duration_ms,
        Some(cancel),
    )
}

/// Decode from `start_ms` for at most `max_duration_ms` under a cancel flag.
pub fn decode_pcm_stream_range_cancellable(
    path: &Path,
    queue: &PcmQueue,
    sample_rate: u32,
    start_ms: f64,
    max_duration_ms: f64,
    cancel: &Cancel,
) -> Result<(), PlaybackError> {
    let binary = std::env::var_os("SUBTITLE_RUST_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    decode_pcm_stream_range_with(
        &binary,
        path,
        queue,
        sample_rate,
        start_ms,
        max_duration_ms,
        Some(cancel),
    )
}

/// Decode with explicit ffmpeg binary (testable entry point).
pub fn decode_pcm_stream_with(
    ffmpeg: &Path,
    path: &Path,
    queue: &PcmQueue,
    sample_rate: u32,
    max_duration_ms: f64,
    cancel: Option<&Cancel>,
) -> Result<(), PlaybackError> {
    decode_pcm_stream_range_with(
        ffmpeg,
        path,
        queue,
        sample_rate,
        0.0,
        max_duration_ms,
        cancel,
    )
}

/// Decode the audio between `start_ms` and `start_ms + max_duration_ms`.
///
/// ffmpeg seeks before opening the input (`-ss` ahead of `-i`), so the decoder
/// starts near the requested position instead of reading the file from zero.
/// The samples carry no timestamp of their own: the caller knows the queue
/// starts at `start_ms` and tracks the media time from the sample count. The
/// span cap keeps the same positive-number rule as the unpositioned decode.
pub fn decode_pcm_stream_range_with(
    ffmpeg: &Path,
    path: &Path,
    queue: &PcmQueue,
    sample_rate: u32,
    start_ms: f64,
    max_duration_ms: f64,
    cancel: Option<&Cancel>,
) -> Result<(), PlaybackError> {
    if !start_ms.is_finite() || start_ms < 0.0 {
        return Err(PlaybackError::Decode(
            "the start position must be a finite non-negative number".to_string(),
        ));
    }
    if !max_duration_ms.is_finite() || max_duration_ms <= 0.0 {
        return Err(PlaybackError::Decode(
            "the duration cap must be a positive number".to_string(),
        ));
    }
    let sample_rate = sample_rate.max(1);
    let sample_rate_text = sample_rate.to_string();
    let max_samples = ((sample_rate as f64 * max_duration_ms) / 1000.0) as usize;

    let mut command = Command::new(ffmpeg);
    command.arg("-nostdin").arg("-v").arg("error");
    if start_ms > 0.0 {
        command.args(["-ss", &format!("{:.3}", start_ms / 1000.0)]);
    }
    command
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
        // Lead a private Unix process group so cancellation/stale-generation
        // cleanup can signal helper processes together with ffmpeg itself.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            PlaybackError::ToolNotFound(ffmpeg.to_path_buf())
        } else {
            PlaybackError::Spawn(format!("{}: {error}", ffmpeg.display()))
        }
    })?;

    let stderr = child.stderr.take().map(drain_stderr);
    let Some(stdout) = child.stdout.take() else {
        return Err(PlaybackError::Spawn(
            "ffmpeg has no standard output".to_string(),
        ));
    };

    let generation = queue.generation();
    let mut total_samples = 0usize;
    let mut pending = Vec::with_capacity(8192);

    let (sender, receiver) = mpsc::channel::<std::io::Result<Vec<u8>>>();
    let reader = thread::spawn(move || {
        let mut stdout = stdout;
        let mut buffer = [0u8; 8192];
        loop {
            match stdout.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if sender.send(Ok(buffer[..read].to_vec())).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = sender.send(Err(error));
                    break;
                }
            }
        }
    });

    let mut stdout_done = false;
    let mut capped = false;
    let mut push_error: Option<PlaybackError> = None;
    'stream: while !stdout_done {
        if cancel.is_some_and(Cancel::is_cancelled) {
            terminate_ffmpeg(&mut child);
            let _ = reader.join();
            return Err(PlaybackError::Cancelled);
        }
        if !queue.generation().matches(generation) {
            terminate_ffmpeg(&mut child);
            let _ = reader.join();
            return Err(PlaybackError::StaleGeneration {
                expected: generation.value(),
                actual: queue.generation().value(),
            });
        }

        match receiver.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(Ok(chunk)) => {
                pending.extend_from_slice(&chunk);

                let mut offset = 0;
                while offset + 4 <= pending.len() && total_samples < max_samples {
                    let chunk_end = ((pending.len() - offset) / 4 * 4 + offset).min(offset + 4096);
                    let sample_count = (chunk_end - offset) / 4;
                    let mut samples = Vec::with_capacity(sample_count);
                    for i in 0..sample_count {
                        let base = offset + i * 4;
                        let sample = f32::from_le_bytes([
                            pending[base],
                            pending[base + 1],
                            pending[base + 2],
                            pending[base + 3],
                        ]);
                        if sample.is_finite() {
                            samples.push(sample.clamp(-1.0, 1.0));
                        } else {
                            samples.push(0.0);
                        }
                    }
                    offset = chunk_end;

                    // Never queue past the cap: a block is often larger than
                    // what is left of it.
                    let remaining = max_samples - total_samples;
                    if samples.len() > remaining {
                        samples.truncate(remaining);
                    }
                    let written = match queue.push(&samples, cancel, generation) {
                        Ok(written) => written,
                        Err(error) => {
                            push_error = Some(error);
                            break 'stream;
                        }
                    };
                    total_samples += written;
                    if written < samples.len() {
                        break;
                    }
                }
                pending.drain(..offset);

                if total_samples >= max_samples {
                    capped = true;
                    break;
                }
            }
            Ok(Err(error)) => {
                terminate_ffmpeg(&mut child);
                let _ = reader.join();
                return Err(PlaybackError::Decode(format!("reading ffmpeg: {error}")));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => stdout_done = true,
        }
    }
    if let Some(error) = push_error {
        terminate_ffmpeg(&mut child);
        drop(receiver);
        let _ = reader.join();
        return Err(error);
    }
    if capped {
        // Nobody reads the pipe past the cap: stop the child so the rest of
        // the file is neither decoded nor buffered.
        terminate_ffmpeg(&mut child);
    }
    // Drop the receiver before joining: the reader then stops at its next
    // send instead of buffering whatever the child still writes.
    drop(receiver);
    let _ = reader.join();
    if capped {
        queue.signal_eos();
        return Ok(());
    }

    // Wait for ffmpeg to exit.
    let status = child
        .wait()
        .map_err(|error| PlaybackError::Decode(format!("waiting for ffmpeg: {error}")))?;
    let stderr = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
    if !status.success() {
        let message = String::from_utf8_lossy(&stderr).trim().to_string();
        return Err(PlaybackError::Decode(if message.is_empty() {
            format!("ffmpeg exited with {status}")
        } else {
            message
        }));
    }

    // Signal EOS to the queue.
    queue.signal_eos();
    Ok(())
}

/// Drain ffmpeg stderr on a background thread (capped).
fn drain_stderr(mut stderr: std::process::ChildStderr) -> thread::JoinHandle<Vec<u8>> {
    const MAX_STDERR_BYTES: u64 = 64 * 1024;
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

#[cfg(test)]
mod tests {
    use super::*;
    use core::Cancel;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn playback_clock_starts_at_zero_stopped() {
        let clock = PlaybackClock::new();
        assert_eq!(clock.state(), PlaybackState::Stopped);
        assert_eq!(clock.position_ms(), 0.0);
        assert_eq!(clock.speed(), 1.0);
    }

    #[test]
    fn playback_clock_play_advances_position() {
        let mut clock = PlaybackClock::new();
        clock.play();
        assert_eq!(clock.state(), PlaybackState::Playing);
        let pos1 = clock.position_ms();
        thread::sleep(Duration::from_millis(50));
        let pos2 = clock.position_ms();
        assert!(pos2 > pos1);
    }

    #[test]
    fn playback_clock_pause_freezes_position() {
        let mut clock = PlaybackClock::new();
        clock.play();
        thread::sleep(Duration::from_millis(30));
        let pos = clock.position_ms();
        clock.pause();
        assert_eq!(clock.state(), PlaybackState::Paused);
        thread::sleep(Duration::from_millis(30));
        // Use epsilon comparison for floating point
        assert!((clock.position_ms() - pos).abs() < 1.0);
    }

    #[test]
    fn playback_clock_resume_continues_from_paused_position() {
        let mut clock = PlaybackClock::new();
        clock.play();
        thread::sleep(Duration::from_millis(20));
        let pos1 = clock.position_ms();
        clock.pause();
        thread::sleep(Duration::from_millis(20));
        clock.play();
        thread::sleep(Duration::from_millis(20));
        let pos2 = clock.position_ms();
        // pos2 should be > pos1 (advanced during second play)
        assert!(pos2 > pos1);
    }

    #[test]
    fn playback_clock_seek_changes_position_and_generation() {
        let mut clock = PlaybackClock::with_duration(10_000.0);
        let gen0 = clock.generation();
        clock.play();
        thread::sleep(Duration::from_millis(10));
        let gen1 = clock.seek(5_000.0);
        assert!((clock.position_ms() - 5_000.0).abs() < 1.0);
        assert_ne!(gen1.value(), gen0.value());
    }

    #[test]
    fn playback_clock_seek_clamped_to_duration() {
        let mut clock = PlaybackClock::with_duration(5_000.0);
        clock.seek(10_000.0);
        assert_eq!(clock.position_ms(), 5_000.0);
        assert_eq!(clock.state(), PlaybackState::EndOfStream);

        clock.seek(-1_000.0);
        assert_eq!(clock.position_ms(), 0.0);
    }

    #[test]
    fn playback_clock_speed_changes_rate() {
        let mut clock = PlaybackClock::new();
        clock.play();
        thread::sleep(Duration::from_millis(50));
        let pos1 = clock.position_ms();
        clock.set_speed(2.0);
        thread::sleep(Duration::from_millis(50));
        let pos2 = clock.position_ms();
        // At 2x speed, should advance ~2x faster
        assert!((pos2 - pos1) > 80.0); // ~100ms at 2x
    }

    #[test]
    fn playback_clock_generation_increments_on_state_change() {
        let mut clock = PlaybackClock::new();
        let g0 = clock.generation();
        clock.play();
        assert_ne!(clock.generation().value(), g0.value());
        clock.pause();
        assert_ne!(clock.generation().value(), g0.value());
        clock.stop();
        assert_ne!(clock.generation().value(), g0.value());
    }

    #[test]
    fn playback_clock_check_generation_detects_stale() {
        let mut clock = PlaybackClock::new();
        let gen_ = clock.generation();
        assert!(clock.check_generation(gen_).is_ok());
        clock.play();
        assert!(matches!(
            clock.check_generation(gen_),
            Err(PlaybackError::StaleGeneration { .. })
        ));
    }

    #[test]
    fn playback_clock_play_continues_from_a_seek_made_while_stopped() {
        let mut clock = PlaybackClock::with_duration(10_000.0);
        clock.seek(4_000.0);
        assert_eq!(clock.state(), PlaybackState::Stopped);
        clock.play();
        thread::sleep(Duration::from_millis(20));
        assert!(
            clock.position_ms() >= 4_000.0,
            "play continues from the seek, not from zero: {}",
            clock.position_ms()
        );
    }

    #[test]
    fn playback_clock_align_run_start_reanchors_a_late_clock() {
        let mut clock = PlaybackClock::with_duration(10_000.0);
        clock.play();
        let started = std::time::Instant::now();
        while clock.position_ms() < 400.0 && started.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(1));
        }
        let before = clock.position_ms();
        assert!(before > 400.0, "the clock advanced: {before}");
        assert!(clock.align_run_start(0.0, 250.0));
        assert_eq!(clock.state(), PlaybackState::Playing);
        // Re-anchored to the run start and restarted: position runs from zero again.
        let after = clock.position_ms();
        assert!(after < before, "re-anchor pulled the clock back: {after}");
        thread::sleep(Duration::from_millis(30));
        assert!(clock.position_ms() > after, "the clock keeps advancing");
    }

    #[test]
    fn playback_clock_align_run_start_leaves_an_on_time_clock_untouched() {
        let mut clock = PlaybackClock::with_duration(10_000.0);
        clock.play();
        assert!(!clock.align_run_start(0.0, 250.0));
        assert_eq!(clock.state(), PlaybackState::Playing);
    }

    #[test]
    fn playback_clock_align_run_start_reanchors_with_duration_set() {
        let mut clock = PlaybackClock::with_duration(10_000.0);
        clock.play();
        let started = std::time::Instant::now();
        while clock.position_ms() < 400.0 && started.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(clock.position_ms() > 350.0, "the clock advanced");
        assert!(clock.align_run_start(100.0, 250.0));
        assert_eq!(clock.state(), PlaybackState::Playing);
        // Re-anchored to the in-range run start (clamping keeps it in range).
        let after = clock.position_ms();
        assert!(
            (after - 100.0).abs() < 50.0,
            "re-anchored to the run start: {after}"
        );
    }

    #[test]
    fn playback_clock_align_run_start_ignores_non_playing_states() {
        let mut clock = PlaybackClock::with_duration(10_000.0);
        clock.play();
        thread::sleep(Duration::from_millis(50));
        clock.pause();
        assert!(!clock.align_run_start(0.0, 250.0));
        assert_eq!(clock.state(), PlaybackState::Paused);
        clock.stop();
        assert!(!clock.align_run_start(0.0, 250.0));
        assert_eq!(clock.state(), PlaybackState::Stopped);
        clock.mark_end_of_stream();
        assert!(!clock.align_run_start(0.0, 250.0));
        assert_eq!(clock.state(), PlaybackState::EndOfStream);
    }

    #[test]
    fn playback_clock_align_run_start_rejects_non_finite_inputs() {
        let mut clock = PlaybackClock::with_duration(10_000.0);
        clock.play();
        assert!(!clock.align_run_start(f64::NAN, 250.0));
        assert!(!clock.align_run_start(0.0, f64::NAN));
        assert!(!clock.align_run_start(f64::INFINITY, 250.0));
        assert_eq!(clock.state(), PlaybackState::Playing);
    }

    #[test]
    fn pcm_queue_push_pop_roundtrip() {
        let queue = PcmQueue::new(1000, 48000);
        let samples = vec![0.1, 0.2, 0.3, 0.4, 0.5];
        let gen_ = queue.generation();
        assert_eq!(queue.try_push(&samples, gen_).unwrap(), 5);
        let mut out = vec![0.0; 5];
        assert_eq!(queue.try_pop(&mut out, gen_).unwrap(), 5);
        assert_eq!(out, samples);
    }

    #[test]
    fn pcm_queue_blocks_when_full() {
        let queue = Arc::new(PcmQueue::new(10, 48000));
        let gen_ = queue.generation();
        let samples = vec![0.5; 10];
        assert_eq!(queue.try_push(&samples, gen_).unwrap(), 10);
        assert!(queue.is_full());

        let queue_clone = Arc::clone(&queue);
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            queue_clone.invalidate();
        });
        let cancel = Cancel::new();
        let result = queue.push(&[0.1; 5], Some(&cancel), gen_);
        assert!(matches!(result, Err(PlaybackError::StaleGeneration { .. })));
        handle.join().unwrap();
    }

    #[test]
    fn pcm_queue_blocks_when_empty() {
        let queue = Arc::new(PcmQueue::new(100, 48000));
        let gen_ = queue.generation();

        let queue_clone = Arc::clone(&queue);
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            queue_clone.invalidate();
        });
        let cancel = Cancel::new();
        let mut out = vec![0.0; 10];
        let result = queue.pop(&mut out, Some(&cancel), gen_);
        assert!(matches!(result, Err(PlaybackError::StaleGeneration { .. })));
        handle.join().unwrap();
    }

    #[test]
    fn pcm_queue_push_stops_waiting_when_cancelled() {
        let queue = Arc::new(PcmQueue::new(10, 48000));
        let gen_ = queue.generation();
        assert_eq!(queue.try_push(&[0.5; 10], gen_).unwrap(), 10);
        assert!(queue.is_full());

        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        let queue_clone = Arc::clone(&queue);
        let (sender, receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            let result = queue_clone.push(&[0.1; 5], Some(&worker_cancel), gen_);
            let _ = sender.send(result);
        });

        thread::sleep(Duration::from_millis(30));
        cancel.cancel();
        let result = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("a cancelled push must stop waiting for space");
        assert_eq!(result.unwrap(), 0);
        handle.join().unwrap();
    }

    #[test]
    fn pcm_queue_pop_stops_waiting_when_cancelled() {
        let queue = Arc::new(PcmQueue::new(100, 48000));
        let gen_ = queue.generation();

        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        let queue_clone = Arc::clone(&queue);
        let (sender, receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            let mut out = vec![0.0; 10];
            let result = queue_clone.pop(&mut out, Some(&worker_cancel), gen_);
            let _ = sender.send(result);
        });

        thread::sleep(Duration::from_millis(30));
        cancel.cancel();
        let result = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("a cancelled pop must stop waiting for samples");
        assert_eq!(result.unwrap(), 0);
        handle.join().unwrap();
    }

    #[test]
    fn pcm_queue_eos_signals_end_of_stream() {
        let queue = PcmQueue::new(100, 48000);
        let gen_ = queue.generation();
        queue.signal_eos();
        assert!(queue.is_eos());

        let mut out = vec![0.0; 10];
        assert!(matches!(
            queue.try_pop(&mut out, gen_),
            Err(PlaybackError::EndOfStream)
        ));
    }

    #[test]
    fn pcm_queue_invalidate_wakes_waiters() {
        let queue = PcmQueue::new(100, 48000);
        let gen_ = queue.generation();

        let cancel = Cancel::new();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            cancel.cancel();
        });
        let mut out = vec![0.0; 10];
        // This would block, but invalidate wakes it with StaleGeneration
        queue.invalidate();
        let result = queue.try_pop(&mut out, gen_);
        assert!(matches!(result, Err(PlaybackError::StaleGeneration { .. })));
        handle.join().unwrap();
    }

    #[test]
    fn pcm_queue_queued_duration_ms() {
        let queue = PcmQueue::new(48000, 48000); // 1 second capacity
        let gen_ = queue.generation();
        queue.try_push(&vec![0.0; 24000], gen_).unwrap(); // 0.5 seconds
        assert!((queue.queued_duration_ms() - 500.0).abs() < 1.0);
    }

    #[test]
    fn fake_audio_sink_records_writes() {
        let sink = FakeAudioSink::new();
        let samples = vec![0.1, 0.2, 0.3];
        assert_eq!(sink.write(&samples).unwrap(), 3);
        assert_eq!(sink.written_samples(), samples);
        assert_eq!(sink.written_count(), 3);
    }

    #[test]
    fn fake_audio_sink_pause_resume() {
        let sink = FakeAudioSink::new();
        sink.pause().unwrap();
        assert_eq!(sink.write(&[0.1, 0.2]).unwrap(), 0);
        sink.resume().unwrap();
        assert_eq!(sink.write(&[0.1, 0.2]).unwrap(), 2);
    }

    #[test]
    fn fake_audio_sink_underrun_simulation() {
        let sink = FakeAudioSink::new().with_underrun_after(5);
        assert_eq!(sink.write(&[0.1; 3]).unwrap(), 3);
        assert_eq!(sink.write(&[0.1; 3]).unwrap(), 2); // only 2 more allowed
        assert!(matches!(sink.write(&[0.1]), Err(PlaybackError::QueueFull)));
    }

    #[test]
    fn fake_audio_sink_latency() {
        let sink = FakeAudioSink::with_latency(15.5);
        assert!((sink.latency_ms() - 15.5).abs() < 0.001);
        sink.set_latency(20.0);
        assert!((sink.latency_ms() - 20.0).abs() < 0.001);
    }

    #[test]
    fn decode_pcm_stream_missing_ffmpeg_is_typed_error() {
        let queue = PcmQueue::new(1000, 8000);
        let error = decode_pcm_stream_with(
            Path::new("subtitle-rust-definitely-not-ffmpeg"),
            Path::new("anything.wav"),
            &queue,
            8000,
            1000.0,
            None,
        )
        .expect_err("the binary does not exist");
        assert!(matches!(error, PlaybackError::ToolNotFound(_)));
    }

    #[test]
    fn decode_pcm_stream_invalid_duration_cap_refused() {
        let queue = PcmQueue::new(1000, 8000);
        let error = decode_pcm_stream_with(
            Path::new("ffmpeg"),
            Path::new("anything.wav"),
            &queue,
            8000,
            f64::NAN,
            None,
        )
        .expect_err("a non-finite cap is invalid");
        assert!(matches!(error, PlaybackError::Decode(_)));
    }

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
    fn a_real_wav_decodes_pcm_when_ffmpeg_installed() {
        if !crate::ffmpeg_available() {
            test_support::external_tool_unavailable("ffmpeg pcm test: ffmpeg is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("tone.wav");
        write_wav(&path, 8_000, 500);

        let queue = PcmQueue::new(50000, 8000);
        decode_pcm_stream(&path, &queue, 8000, 1000.0).expect("ffmpeg decodes PCM");

        assert!(queue.is_eos());
        assert!(!queue.is_empty());
        // ~500ms at 8kHz = ~4000 samples
        let expected_samples = 8000 * 500 / 1000;
        assert!((queue.len() as isize - expected_samples as isize).abs() <= 200);
    }

    #[test]
    fn decode_pcm_stream_cancellation_stops_ffmpeg() {
        if !crate::ffmpeg_available() {
            test_support::external_tool_unavailable("ffmpeg cancel test: ffmpeg is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let path = directory.path().join("long.wav");
        write_wav(&path, 8_000, 10_000); // 10 seconds

        let queue = PcmQueue::new(10000, 8000);
        // Start full so the decoder must stop inside its blocking queue push
        // rather than racing ffmpeg startup against the cancellation delay.
        assert_eq!(
            queue
                .try_push(&vec![0.0; 10000], queue.generation())
                .unwrap(),
            10000
        );
        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();

        let handle = thread::spawn(move || {
            decode_pcm_stream_cancellable(&path, &queue, 8000, 20000.0, &worker_cancel)
        });

        thread::sleep(Duration::from_millis(50));
        cancel.cancel();

        let result = handle.join().expect("worker returns");
        assert!(matches!(result, Err(PlaybackError::Cancelled)));
    }

    #[test]
    fn decode_pcm_stream_stale_generation_aborts() {
        if !crate::ffmpeg_available() {
            test_support::external_tool_unavailable(
                "ffmpeg stale gen test: ffmpeg is not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let path = directory.path().join("tone.wav");
        write_wav(&path, 8_000, 2000);

        let queue = Arc::new(PcmQueue::new(10000, 8000));
        let cancel = Cancel::new();
        let queue_clone = Arc::clone(&queue);

        // Start decode, then immediately invalidate generation
        let handle = thread::spawn(move || {
            decode_pcm_stream_cancellable(&path, &queue_clone, 8000, 5000.0, &cancel)
        });

        // Wait until the decoder has actually queued PCM data before
        // invalidating it. A fixed sleep made the regression depend on CPU
        // scheduling under libtest's parallel test runner.
        let started = std::time::Instant::now();
        while queue.len() < 4096 && started.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(
            !queue.is_empty(),
            "ffmpeg should have queued samples before the stale generation is set"
        );
        queue.invalidate(); // This should cause the decode to abort

        let result = handle.join().expect("worker returns");
        assert!(matches!(result, Err(PlaybackError::StaleGeneration { .. })));
    }

    #[test]
    fn the_null_sink_accepts_samples_and_drops_them() {
        let sink = NullAudioSink::new();
        assert_eq!(sink.write(&[0.1, -0.2, 0.3]).unwrap(), 3);
        assert_eq!(sink.latency_ms(), 0.0);
        sink.pause().unwrap();
        assert_eq!(
            sink.write(&[0.1]).unwrap(),
            0,
            "a paused sink takes nothing"
        );
        sink.resume().unwrap();
        assert_eq!(sink.write(&[0.1]).unwrap(), 1);
        sink.flush(None).unwrap();
        sink.reset().unwrap();
        assert_eq!(sink.write(&[0.1]).unwrap(), 1);
    }

    #[test]
    fn the_player_arguments_name_the_raw_stream_each_program_reads() {
        let aplay = player_args("aplay", 48_000);
        assert!(aplay.contains(&"FLOAT_LE".to_string()), "{aplay:?}");
        assert!(aplay.contains(&"48000".to_string()), "{aplay:?}");
        assert!(aplay.contains(&"-".to_string()), "{aplay:?}");

        let paplay = player_args("paplay", 44_100);
        assert!(
            paplay.contains(&"--format=float32le".to_string()),
            "{paplay:?}"
        );
        assert!(paplay.contains(&"--rate=44100".to_string()), "{paplay:?}");

        let pw = player_args("pw-play", 8_000);
        assert!(pw.contains(&"--format=f32".to_string()), "{pw:?}");
        assert!(
            pw.contains(&"8000".to_string()) || pw.contains(&"--rate=8000".to_string()),
            "{pw:?}"
        );
    }

    #[test]
    fn a_missing_program_is_not_found_in_path() {
        assert!(find_in_path("subtitle-rust-definitely-not-audio-player").is_none());
        #[cfg(unix)]
        assert!(find_in_path("sh").is_some(), "a shell is on PATH on unix");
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

    /// Whether a sink error is the overlay-filesystem transient a hosted
    /// runner can answer for a just-published script.
    #[cfg(unix)]
    fn is_text_busy(error: &PlaybackError) -> bool {
        matches!(error, PlaybackError::Sink(message) if message.contains("Text file busy"))
    }

    #[cfg(unix)]
    #[test]
    fn the_process_sink_delivers_pcm_to_a_real_player_child() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let output = directory.path().join("played.raw");
        let script = directory.path().join("player.sh");
        write_script(&script, "#!/bin/sh\ncat > \"$1\"\n");
        let sink =
            ProcessAudioSink::with_command(&script, vec![output.display().to_string()], 8000);

        let samples = [0.25f32, -0.5, 1.0, 0.0];
        let mut offset = 0;
        while offset < samples.len() {
            let written = test_support::retry_while_text_busy(
                || sink.write(&samples[offset..]),
                is_text_busy,
            )
            .expect("the child accepts");
            if written == 0 {
                thread::sleep(Duration::from_millis(1));
            } else {
                offset += written;
            }
        }
        sink.flush(None).expect("the child drains");
        assert!(sink.latency_ms() >= 0.0);

        // The writer thread has handed the bytes to the pipe; the script may
        // still be copying them, so wait for the file before reaping it.
        let expected = (samples.len() * 4) as u64;
        let started = std::time::Instant::now();
        while std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0) < expected
            && started.elapsed() < Duration::from_secs(5)
        {
            thread::sleep(Duration::from_millis(5));
        }
        sink.reset().expect("the child is reaped");

        let mut bytes = vec![0u8; expected as usize];
        let mut file = std::fs::File::open(&output).expect("the child wrote its input");
        std::io::Read::read_exact(&mut file, &mut bytes).expect("the child wrote every sample");
        let (chunks, _) = bytes.as_chunks::<4>();
        let decoded: Vec<f32> = chunks
            .iter()
            .map(|chunk| f32::from_le_bytes(*chunk))
            .collect();
        assert_eq!(decoded, samples);
    }

    #[cfg(unix)]
    #[test]
    fn the_process_sink_accepts_nothing_while_paused() {
        let sink = ProcessAudioSink::with_command("cat", Vec::new(), 8000);
        sink.pause().unwrap();
        assert_eq!(
            sink.write(&[0.1, 0.2]).unwrap(),
            0,
            "a paused sink starts no child and takes nothing"
        );
        sink.resume().unwrap();
        assert_eq!(sink.write(&[0.1, 0.2]).unwrap(), 2);
        sink.reset().unwrap();
    }

    #[test]
    fn the_default_sink_selects_the_first_installed_player_or_none() {
        let rate = 44_100;
        let expected = ["aplay", "paplay", "pw-play"]
            .iter()
            .find_map(|name| find_in_path(name).map(|program| (*name, program)));
        match (ProcessAudioSink::discover(rate), expected) {
            (Some(sink), Some((name, program))) => {
                assert_eq!(sink.program(), program);
                assert_eq!(sink.sample_rate(), rate);
                assert_eq!(sink.args, player_args(name, rate));
            }
            (None, None) => {}
            (Some(sink), None) => panic!(
                "discovered {} with no supported player on PATH",
                sink.program().display()
            ),
            (None, Some((name, program))) => {
                panic!("missed {name} at {}", program.display())
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_started_process_sink_pauses_and_resumes_its_child() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let output = directory.path().join("played.raw");
        let script = directory.path().join("player.sh");
        write_script(&script, "#!/bin/sh\ncat > \"$1\"\n");
        let sink =
            ProcessAudioSink::with_command(&script, vec![output.display().to_string()], 8000);

        assert_eq!(
            test_support::retry_while_text_busy(|| sink.write(&[0.25, -0.5]), is_text_busy)
                .unwrap(),
            2
        );
        sink.pause().unwrap();
        assert_eq!(
            sink.write(&[9.0]).unwrap(),
            0,
            "a paused started sink takes nothing"
        );
        sink.resume().unwrap();
        assert_eq!(sink.write(&[0.75, 0.0]).unwrap(), 2);
        sink.flush(None).expect("the child drains");

        let expected = 16u64;
        let started = std::time::Instant::now();
        while std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0) < expected
            && started.elapsed() < Duration::from_secs(5)
        {
            thread::sleep(Duration::from_millis(5));
        }
        sink.reset().unwrap();

        let mut bytes = Vec::new();
        let mut reader = std::fs::File::open(&output)
            .expect("the child wrote its input")
            .take(expected + 1);
        let mut chunk = [0u8; 64];
        loop {
            let read = std::io::Read::read(&mut reader, &mut chunk).expect("the output reads");
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
        }
        assert_eq!(bytes.len(), expected as usize);
        let (chunks, _) = bytes.as_chunks::<4>();
        let decoded: Vec<f32> = chunks
            .iter()
            .map(|chunk| f32::from_le_bytes(*chunk))
            .collect();
        assert_eq!(decoded, [0.25, -0.5, 0.75, 0.0]);
    }

    #[test]
    fn decode_pcm_stream_range_starts_at_the_requested_position() {
        if !crate::ffmpeg_available() {
            test_support::external_tool_unavailable("ffmpeg range test: ffmpeg is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let path = directory.path().join("two-seconds.wav");
        write_wav(&path, 8_000, 2_000);

        let queue = PcmQueue::new(8000, 8000);
        decode_pcm_stream_range_cancellable(&path, &queue, 8000, 1_000.0, 500.0, &Cancel::new())
            .expect("ffmpeg decodes the range");

        assert!(queue.is_eos());
        let expected = 8000 * 500 / 1000;
        assert!(
            (queue.len() as isize - expected as isize).abs() <= 200,
            "half a second from the offset: {} samples",
            queue.len()
        );
    }

    #[test]
    fn decode_pcm_stream_range_stops_at_the_cap_without_draining_the_file() {
        if !crate::ffmpeg_available() {
            test_support::external_tool_unavailable("ffmpeg cap test: ffmpeg is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let path = directory.path().join("ten-seconds.wav");
        write_wav(&path, 8_000, 10_000);

        // Room for the cap plus slack: a queue exactly the size of the cap
        // would block the decoder forever with nobody consuming it.
        let queue = PcmQueue::new(1600, 8000);
        let started = std::time::Instant::now();
        decode_pcm_stream_range_cancellable(&path, &queue, 8000, 0.0, 100.0, &Cancel::new())
            .expect("the capped decode returns");

        assert!(queue.is_eos(), "a capped stream still ends");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the rest of the file is not decoded"
        );
        assert!(queue.len() <= 800);
    }

    #[test]
    fn decode_pcm_stream_range_refuses_an_invalid_range() {
        let queue = PcmQueue::new(100, 8000);
        for (start, cap) in [
            (-1.0, 100.0),
            (f64::NAN, 100.0),
            (0.0, 0.0),
            (0.0, f64::NAN),
        ] {
            let error = decode_pcm_stream_range_with(
                Path::new("ffmpeg"),
                Path::new("anything.wav"),
                &queue,
                8000,
                start,
                cap,
                None,
            )
            .expect_err("the range is invalid");
            assert!(matches!(error, PlaybackError::Decode(_)), "{error:?}");
        }
    }
}
