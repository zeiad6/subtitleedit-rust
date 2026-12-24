//! Video playback: frame queue, sink abstractions and continuous decode.
//!
//! This module provides the video-side counterparts to audio-engine's playback
//! abstractions: a frame queue for decoded frames, a sink trait for presentation,
//! and a fake sink for deterministic testing.
//!
//! `decode_frame_stream` decodes a media file through the installed ffmpeg into
//! raw RGBA frames and pushes each frame with its presentation timestamp into a
//! [`FrameQueue`]. The timestamp comes from ffmpeg's `showinfo` filter, and the
//! `FrameQueue` supplies backpressure so a slow consumer cannot make the decoder
//! buffer the whole file in memory. The fake decoder produces deterministic
//! frames without a tool.

use core::Cancel;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// How often a blocked queue operation re-checks a cancellation flag.
///
/// `Cancel` is a plain flag with no condvar wake-up, so waits that carry one
/// poll it on this interval. Queue progress and generation changes still wake
/// the condition variables immediately.
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// A decoded video frame with presentation timestamp.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedFrame {
    /// Presentation timestamp in milliseconds.
    pub pts_ms: f64,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Raw RGBA pixels (width * height * 4 bytes, row-major).
    pub pixels: Vec<u8>,
    /// Generation at decode time (for invalidation).
    pub generation: u64,
}

impl DecodedFrame {
    /// Create a new decoded frame.
    pub fn new(pts_ms: f64, width: u32, height: u32, pixels: Vec<u8>, generation: u64) -> Self {
        Self {
            pts_ms,
            width,
            height,
            pixels,
            generation,
        }
    }

    /// Check if the frame is well-formed (pixel buffer matches dimensions).
    pub fn is_well_formed(&self) -> bool {
        self.pixels.len() == self.width as usize * self.height as usize * 4
    }
}

/// Errors from the video sink.
#[derive(Debug, thiserror::Error)]
pub enum VideoSinkError {
    /// The sink is paused.
    #[error("the video sink is paused")]
    Paused,
    /// The sink's internal buffer is full.
    #[error("the video sink buffer is full")]
    BufferFull,
    /// The operation was cancelled.
    #[error("the operation was cancelled")]
    Cancelled,
    /// A stale generation was detected.
    #[error("stale generation: expected {expected}, got {actual}")]
    StaleGeneration { expected: u64, actual: u64 },
    /// End of stream.
    #[error("end of stream")]
    EndOfStream,
    /// The frame is malformed.
    #[error("malformed frame: {0}")]
    MalformedFrame(String),
    /// The ffmpeg or ffprobe binary was not found.
    #[error("{tool} was not found at {path}; install it or set {variable}")]
    ToolNotFound {
        /// The tool name ("ffmpeg" or "ffprobe").
        tool: &'static str,
        /// The path that was tried.
        path: PathBuf,
        /// The environment variable that overrides it.
        variable: &'static str,
    },
    /// The ffmpeg process could not decode the file.
    #[error("video decode error: {0}")]
    Decode(String),
}

impl From<crate::video_error::Error> for VideoSinkError {
    fn from(error: crate::video_error::Error) -> Self {
        match error {
            crate::video_error::Error::ToolNotFound {
                tool,
                path,
                variable,
            } => Self::ToolNotFound {
                tool,
                path,
                variable,
            },
            crate::video_error::Error::Cancelled { .. } => Self::Cancelled,
            other => Self::Decode(other.to_string()),
        }
    }
}

/// A bounded frame queue for decoder→sink communication.
///
/// The decoder pushes `DecodedFrame`s; the sink pulls them for presentation.
/// Both ends respect `Cancel` and generation invalidation.
#[derive(Debug)]
pub struct FrameQueue {
    /// Mutable state protected by the mutex.
    state: Mutex<FrameQueueState>,
    /// Generation for invalidation (atomic for fast reads).
    generation: AtomicU64,
    /// Synchronization for blocking operations.
    not_empty: Condvar,
    not_full: Condvar,
}

#[derive(Debug)]
struct FrameQueueState {
    /// Ring buffer storage.
    buffer: Vec<Option<DecodedFrame>>,
    /// Read index (modulo capacity).
    read_idx: usize,
    /// Write index (modulo capacity).
    write_idx: usize,
    /// Number of frames currently in the queue.
    len: usize,
    /// Maximum capacity in frames.
    capacity: usize,
    /// End-of-stream flag.
    eos: bool,
}

impl FrameQueue {
    /// Create a new frame queue with the given capacity (in frames).
    pub fn new(capacity_frames: usize) -> Self {
        let capacity = capacity_frames.max(1);
        Self {
            state: Mutex::new(FrameQueueState {
                buffer: (0..capacity).map(|_| None).collect(),
                read_idx: 0,
                write_idx: 0,
                len: 0,
                capacity,
                eos: false,
            }),
            generation: AtomicU64::new(0),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        }
    }

    /// Capacity in frames.
    pub fn capacity(&self) -> usize {
        self.state.lock().unwrap().capacity
    }

    /// Current length in frames.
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
        state.len == state.capacity
    }

    /// Whether end-of-stream has been signaled.
    pub fn is_eos(&self) -> bool {
        self.state.lock().unwrap().eos
    }

    /// Current generation.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// Push a frame into the queue, blocking until space is available or cancelled.
    ///
    /// Returns `Ok(())` on success, or an error if cancelled, generation changed, or EOS.
    pub fn push(
        &self,
        frame: DecodedFrame,
        cancel: Option<&Cancel>,
        expected_gen: u64,
    ) -> Result<(), VideoSinkError> {
        if self.generation.load(Ordering::Relaxed) != expected_gen {
            return Err(VideoSinkError::StaleGeneration {
                expected: expected_gen,
                actual: self.generation.load(Ordering::Relaxed),
            });
        }

        let mut state = self.state.lock().unwrap();
        if state.eos {
            return Err(VideoSinkError::EndOfStream);
        }

        while state.len == state.capacity {
            if cancel.is_some_and(Cancel::is_cancelled) {
                return Err(VideoSinkError::Cancelled);
            }
            if self.generation.load(Ordering::Relaxed) != expected_gen {
                return Err(VideoSinkError::StaleGeneration {
                    expected: expected_gen,
                    actual: self.generation.load(Ordering::Relaxed),
                });
            }
            state = match cancel {
                Some(_) => {
                    let (next, _) = self
                        .not_full
                        .wait_timeout(state, CANCEL_POLL_INTERVAL)
                        .unwrap();
                    next
                }
                None => self.not_full.wait(state).unwrap(),
            };
            if cancel.is_some_and(Cancel::is_cancelled) {
                return Err(VideoSinkError::Cancelled);
            }
            if self.generation.load(Ordering::Relaxed) != expected_gen {
                return Err(VideoSinkError::StaleGeneration {
                    expected: expected_gen,
                    actual: self.generation.load(Ordering::Relaxed),
                });
            }
        }

        let write_idx = state.write_idx;
        state.buffer[write_idx] = Some(frame);
        state.write_idx = (write_idx + 1) % state.capacity;
        state.len += 1;

        self.not_empty.notify_one();
        Ok(())
    }

    /// Try to push a frame without blocking.
    pub fn try_push(&self, frame: DecodedFrame, expected_gen: u64) -> Result<(), VideoSinkError> {
        if self.generation.load(Ordering::Relaxed) != expected_gen {
            return Err(VideoSinkError::StaleGeneration {
                expected: expected_gen,
                actual: self.generation.load(Ordering::Relaxed),
            });
        }

        let mut state = self.state.lock().unwrap();
        if state.eos {
            return Err(VideoSinkError::EndOfStream);
        }
        if state.len == state.capacity {
            return Err(VideoSinkError::BufferFull);
        }

        let write_idx = state.write_idx;
        state.buffer[write_idx] = Some(frame);
        state.write_idx = (write_idx + 1) % state.capacity;
        state.len += 1;

        self.not_empty.notify_one();
        Ok(())
    }

    /// Pop a frame from the queue, blocking until a frame is available or cancelled.
    pub fn pop(
        &self,
        cancel: Option<&Cancel>,
        expected_gen: u64,
    ) -> Result<DecodedFrame, VideoSinkError> {
        if self.generation.load(Ordering::Relaxed) != expected_gen {
            return Err(VideoSinkError::StaleGeneration {
                expected: expected_gen,
                actual: self.generation.load(Ordering::Relaxed),
            });
        }

        let mut state = self.state.lock().unwrap();

        loop {
            if cancel.is_some_and(Cancel::is_cancelled) {
                return Err(VideoSinkError::Cancelled);
            }
            if self.generation.load(Ordering::Relaxed) != expected_gen {
                return Err(VideoSinkError::StaleGeneration {
                    expected: expected_gen,
                    actual: self.generation.load(Ordering::Relaxed),
                });
            }

            if state.len > 0 {
                let read_idx = state.read_idx;
                let frame = state.buffer[read_idx].take().expect("frame exists");
                state.read_idx = (read_idx + 1) % state.capacity;
                state.len -= 1;
                self.not_full.notify_one();
                return Ok(frame);
            }

            if state.eos {
                return Err(VideoSinkError::EndOfStream);
            }

            state = match cancel {
                Some(_) => {
                    let (next, _) = self
                        .not_empty
                        .wait_timeout(state, CANCEL_POLL_INTERVAL)
                        .unwrap();
                    next
                }
                None => self.not_empty.wait(state).unwrap(),
            };
        }
    }

    /// Try to pop a frame without blocking.
    pub fn try_pop(&self, expected_gen: u64) -> Result<DecodedFrame, VideoSinkError> {
        if self.generation.load(Ordering::Relaxed) != expected_gen {
            return Err(VideoSinkError::StaleGeneration {
                expected: expected_gen,
                actual: self.generation.load(Ordering::Relaxed),
            });
        }

        let mut state = self.state.lock().unwrap();
        if state.len == 0 {
            if state.eos {
                return Err(VideoSinkError::EndOfStream);
            }
            return Err(VideoSinkError::BufferFull); // using BufferFull as "empty"
        }

        let read_idx = state.read_idx;
        let frame = state.buffer[read_idx].take().expect("frame exists");
        state.read_idx = (read_idx + 1) % state.capacity;
        state.len -= 1;

        self.not_full.notify_one();
        Ok(frame)
    }

    /// Signal end of stream.
    pub fn signal_eos(&self) {
        let mut state = self.state.lock().unwrap();
        state.eos = true;
        self.not_empty.notify_all();
        self.not_full.notify_all();
    }

    /// Invalidate current generation (e.g., on seek).
    ///
    /// Wakes all waiters so they can observe the stale generation.
    pub fn invalidate(&self) -> u64 {
        let new_gen = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.not_empty.notify_all();
        self.not_full.notify_all();
        new_gen
    }

    /// Clear the queue without changing generation.
    pub fn clear(&self) {
        let mut state = self.state.lock().unwrap();
        state.buffer.fill(None);
        state.read_idx = 0;
        state.write_idx = 0;
        state.len = 0;
        state.eos = false;
        self.not_empty.notify_all();
        self.not_full.notify_all();
    }
}

/// Video output sink trait.
///
/// Implementors receive decoded frames and are responsible for presenting them
/// at the correct time (or recording them for tests).
pub trait VideoSink: Send + Sync {
    /// Present a frame at its PTS.
    ///
    /// The sink should schedule presentation for `frame.pts_ms`. Returns
    /// `Ok(())` if accepted, or an error if paused, buffer full, etc.
    fn present(&self, frame: DecodedFrame) -> Result<(), VideoSinkError>;

    /// Flush any pending frames (block until presented or cancelled).
    fn flush(&self, cancel: Option<&Cancel>) -> Result<(), VideoSinkError>;

    /// Pause the sink (stop presenting, preserve queue).
    fn pause(&self) -> Result<(), VideoSinkError>;

    /// Resume the sink after pause.
    fn resume(&self) -> Result<(), VideoSinkError>;

    /// Reset the sink (clear buffers, stop).
    fn reset(&self) -> Result<(), VideoSinkError>;
}

/// A fake video sink for deterministic testing.
///
/// Records all presented frames and simulates configurable behavior.
#[derive(Debug, Default)]
pub struct FakeVideoSink {
    /// All frames presented, in order.
    presented: Mutex<Vec<DecodedFrame>>,
    /// Whether the sink is paused.
    paused: Mutex<bool>,
    /// Simulate buffer full after this many frames.
    buffer_limit: Mutex<Option<usize>>,
}

impl FakeVideoSink {
    /// Create a new fake sink with no limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a fake sink with a buffer limit.
    pub fn with_buffer_limit(limit: usize) -> Self {
        Self {
            buffer_limit: Mutex::new(Some(limit)),
            ..Default::default()
        }
    }

    /// Get all frames presented so far.
    pub fn presented_frames(&self) -> Vec<DecodedFrame> {
        self.presented.lock().unwrap().clone()
    }

    /// Get the number of frames presented.
    pub fn presented_count(&self) -> usize {
        self.presented.lock().unwrap().len()
    }

    /// Clear recorded frames.
    pub fn clear(&self) {
        self.presented.lock().unwrap().clear();
    }
}

impl VideoSink for FakeVideoSink {
    fn present(&self, frame: DecodedFrame) -> Result<(), VideoSinkError> {
        if *self.paused.lock().unwrap() {
            return Err(VideoSinkError::Paused);
        }
        if let Some(limit) = *self.buffer_limit.lock().unwrap()
            && self.presented.lock().unwrap().len() >= limit
        {
            return Err(VideoSinkError::BufferFull);
        }
        if !frame.is_well_formed() {
            return Err(VideoSinkError::MalformedFrame(
                "pixel buffer size does not match dimensions".to_string(),
            ));
        }
        self.presented.lock().unwrap().push(frame);
        Ok(())
    }

    fn flush(&self, _cancel: Option<&Cancel>) -> Result<(), VideoSinkError> {
        Ok(())
    }

    fn pause(&self) -> Result<(), VideoSinkError> {
        *self.paused.lock().unwrap() = true;
        Ok(())
    }

    fn resume(&self) -> Result<(), VideoSinkError> {
        *self.paused.lock().unwrap() = false;
        Ok(())
    }

    fn reset(&self) -> Result<(), VideoSinkError> {
        self.clear();
        *self.paused.lock().unwrap() = false;
        *self.buffer_limit.lock().unwrap() = None;
        Ok(())
    }
}

/// A video sink that keeps only the newest frame.
///
/// A player presents faster than a user interface redraws, and a queue of
/// unshown frames would grow without bound. This sink holds one frame: a new
/// presentation replaces the old one and counts a drop. The UI takes the
/// latest frame when it redraws, so it always draws current pixels and never
/// blocks the presentation thread.
#[derive(Debug, Default)]
pub struct LatestFrameSink {
    /// The newest frame, if one has not been taken yet.
    latest: Mutex<Option<DecodedFrame>>,
    /// Frames replaced before the UI took them.
    dropped: AtomicU64,
    /// Whether the sink is paused.
    paused: Mutex<bool>,
}

impl LatestFrameSink {
    /// Create an empty sink.
    pub fn new() -> Self {
        Self::default()
    }

    /// Take the newest frame, leaving the sink empty.
    pub fn take(&self) -> Option<DecodedFrame> {
        self.latest.lock().unwrap().take()
    }

    /// How many frames were replaced before they could be drawn.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl VideoSink for LatestFrameSink {
    fn present(&self, frame: DecodedFrame) -> Result<(), VideoSinkError> {
        if *self.paused.lock().unwrap() {
            return Err(VideoSinkError::Paused);
        }
        let mut latest = self.latest.lock().unwrap();
        if latest.replace(frame).is_some() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    fn flush(&self, _cancel: Option<&Cancel>) -> Result<(), VideoSinkError> {
        Ok(())
    }

    fn pause(&self) -> Result<(), VideoSinkError> {
        *self.paused.lock().unwrap() = true;
        Ok(())
    }

    fn resume(&self) -> Result<(), VideoSinkError> {
        *self.paused.lock().unwrap() = false;
        Ok(())
    }

    fn reset(&self) -> Result<(), VideoSinkError> {
        *self.latest.lock().unwrap() = None;
        *self.paused.lock().unwrap() = false;
        Ok(())
    }
}

/// How often the stream decoder re-checks cancellation and generation while
/// waiting on a pipe or a full queue.
const STREAM_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Bytes read from ffmpeg's stdout in one chunk.
const FRAME_CHUNK_BYTES: usize = 8192;

/// Chunks buffered between the stdout reader and the frame assembler before
/// backpressure reaches ffmpeg.
const STREAM_CHUNK_CAPACITY: usize = 8;

/// Timestamps buffered between the stderr parser and the frame assembler.
const PTS_CAPACITY: usize = 64;

/// Diagnostic text kept from ffmpeg's stderr for failure messages.
const MAX_STREAM_DIAGNOSTIC_BYTES: usize = 64 * 1024;

/// Frame duration assumed when the media declares no usable frame rate.
const DEFAULT_FRAME_DURATION_MS: f64 = 40.0;

/// Decode `path` to a continuous stream of raw RGBA frames via ffmpeg,
/// pushing each frame with its presentation timestamp into `queue`.
///
/// The first video stream is probed, scaled to at most `max_width` while
/// keeping the source aspect ratio (never upscaled), and decoded with
/// `-fps_mode passthrough` so the timestamp of every decoded frame is reported
/// by ffmpeg's `showinfo` filter rather than resampled to a constant rate.
/// Frames whose timestamp reaches `max_duration_ms` are not pushed; the child
/// is stopped and end-of-stream is signalled once the cap is reached.
///
/// The ffmpeg binary is `SUBTITLE_RUST_FFMPEG` when set, otherwise `ffmpeg` on
/// `PATH`; ffprobe resolves the same way through `SUBTITLE_RUST_FFPROBE`.
///
/// The function blocks until the stream ends (or the duration cap is reached),
/// so callers that need non-blocking playback run it on a worker thread. The
/// queue is bounded: once it is full the decoder waits for the consumer, and
/// both the wait and the frame delivery observe cancellation and generation
/// invalidation.
pub fn decode_frame_stream(
    path: &Path,
    queue: &FrameQueue,
    max_width: u32,
    max_duration_ms: f64,
) -> Result<(), VideoSinkError> {
    let ffmpeg = crate::ffmpeg_path();
    let ffprobe = crate::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe");
    decode_frame_stream_with(
        &ffmpeg,
        &ffprobe,
        path,
        queue,
        max_width,
        max_duration_ms,
        None,
    )
}

/// Decode with cancellation support: the flag is polled while probing, while
/// the queue blocks, and while ffmpeg runs. A cancelled run kills and reaps
/// its child and returns [`VideoSinkError::Cancelled`].
pub fn decode_frame_stream_cancellable(
    path: &Path,
    queue: &FrameQueue,
    max_width: u32,
    max_duration_ms: f64,
    cancel: &Cancel,
) -> Result<(), VideoSinkError> {
    let ffmpeg = crate::ffmpeg_path();
    let ffprobe = crate::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe");
    decode_frame_stream_with(
        &ffmpeg,
        &ffprobe,
        path,
        queue,
        max_width,
        max_duration_ms,
        Some(cancel),
    )
}

/// Decode the part of `path` between `start_ms` and `end_ms` under a cancel
/// flag, resolving the tools the way the other entry points do.
pub fn decode_frame_stream_range_cancellable(
    path: &Path,
    queue: &FrameQueue,
    max_width: u32,
    start_ms: f64,
    end_ms: f64,
    cancel: &Cancel,
) -> Result<(), VideoSinkError> {
    let ffmpeg = crate::ffmpeg_path();
    let ffprobe = crate::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe");
    decode_frame_stream_range_with(
        &ffmpeg,
        &ffprobe,
        path,
        queue,
        max_width,
        start_ms,
        end_ms,
        Some(cancel),
    )
}

/// Decode with explicit ffmpeg and ffprobe binaries.
///
/// The explicit-tool entry point lets tests pass a fake or missing binary
/// without mutating process environment variables.
pub fn decode_frame_stream_with(
    ffmpeg: &Path,
    ffprobe: &Path,
    path: &Path,
    queue: &FrameQueue,
    max_width: u32,
    max_duration_ms: f64,
    cancel: Option<&Cancel>,
) -> Result<(), VideoSinkError> {
    decode_frame_stream_range_with(
        ffmpeg,
        ffprobe,
        path,
        queue,
        max_width,
        0.0,
        max_duration_ms,
        cancel,
    )
}

/// Decode the part of `path` between `start_ms` and `end_ms`.
///
/// ffmpeg seeks before opening the input (`-ss` ahead of `-i`), so decoding
/// starts near the requested position instead of reading the file from zero.
/// The presentation timestamps ffmpeg reports after such a seek are relative
/// to the seek point, so every frame is stamped with `start_ms + pts` and the
/// queue carries absolute media times, comparable with the playback clock and
/// with the audio queue's own position.
///
/// Frames whose absolute timestamp reaches `end_ms` are not pushed: the child
/// is stopped and end-of-stream is signalled, exactly like the duration cap of
/// [`decode_frame_stream`]. `start_ms` must be finite and non-negative, and
/// `end_ms` finite and greater than `start_ms`.
#[allow(clippy::too_many_arguments)]
pub fn decode_frame_stream_range_with(
    ffmpeg: &Path,
    ffprobe: &Path,
    path: &Path,
    queue: &FrameQueue,
    max_width: u32,
    start_ms: f64,
    end_ms: f64,
    cancel: Option<&Cancel>,
) -> Result<(), VideoSinkError> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(VideoSinkError::Cancelled);
    }
    if !start_ms.is_finite() || start_ms < 0.0 {
        return Err(VideoSinkError::Decode(
            "the start position must be a finite non-negative number".to_string(),
        ));
    }
    if !end_ms.is_finite() || end_ms <= start_ms {
        return Err(VideoSinkError::Decode(
            "the duration cap must be a positive number".to_string(),
        ));
    }
    let info = crate::probe_video_with(ffprobe, path, cancel)?;
    let requested_width = max_width.max(1).min(info.width);
    let (width, height) = crate::fit_frame(info.width, info.height, requested_width)?;
    let frame_bytes = checked_frame_bytes(width, height)?;
    let frame_duration_ms = info
        .frame_rate
        .filter(|rate| *rate > 0.0)
        .map_or(DEFAULT_FRAME_DURATION_MS, |rate| 1000.0 / rate);

    let filter = format!("scale={width}:{height},showinfo");
    let mut command = Command::new(ffmpeg);
    command.args(["-nostdin", "-hide_banner", "-nostats", "-loglevel", "info"]);
    if start_ms > 0.0 {
        // Seek before opening the input: ffmpeg then decodes from the nearest
        // keyframe and discards up to the target, which is cheaper than
        // reading the file from zero.
        command.args(["-ss", &format!("{:.3}", start_ms / 1000.0)]);
    }
    command
        .arg("-i")
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-sn"])
        .args(["-vf", &filter])
        .args(["-fps_mode", "passthrough"])
        .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Let cancellation signal any helper process together with ffmpeg.
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            VideoSinkError::ToolNotFound {
                tool: "ffmpeg",
                path: ffmpeg.to_path_buf(),
                variable: "SUBTITLE_RUST_FFMPEG",
            }
        } else {
            VideoSinkError::Decode(format!(
                "could not start ffmpeg at {}: {error}",
                ffmpeg.display()
            ))
        }
    })?;
    let Some(stdout) = child.stdout.take() else {
        terminate_ffmpeg(&mut child);
        return Err(VideoSinkError::Decode(
            "ffmpeg has no standard output".to_string(),
        ));
    };
    let Some(stderr) = child.stderr.take() else {
        terminate_ffmpeg(&mut child);
        return Err(VideoSinkError::Decode(
            "ffmpeg has no standard error".to_string(),
        ));
    };

    let (chunk_sender, chunk_receiver) =
        mpsc::sync_channel::<std::io::Result<Vec<u8>>>(STREAM_CHUNK_CAPACITY);
    let stdout_reader = thread::spawn(move || read_video_chunks(stdout, chunk_sender));
    let (pts_sender, pts_receiver) = mpsc::sync_channel::<Option<f64>>(PTS_CAPACITY);
    let stderr_reader = thread::spawn(move || parse_showinfo_lines(stderr, pts_sender));

    let expected_gen = queue.generation();
    let mut pending: Vec<u8> = Vec::with_capacity(frame_bytes);
    let mut last_pts: Option<f64> = None;
    let mut frame_index = 0u64;
    let mut stream_eof = false;

    let loop_result = (|| -> Result<StreamOutcome, VideoSinkError> {
        loop {
            check_stream_control(cancel, queue, expected_gen)?;
            while pending.len() >= frame_bytes {
                let pts_ms = match next_frame_pts(&pts_receiver, cancel, queue, expected_gen)? {
                    PtsRead::Timestamp(Some(pts_ms)) => pts_ms,
                    PtsRead::Timestamp(None) => last_pts.map_or(
                        start_ms + frame_index as f64 * frame_duration_ms,
                        |previous| previous + frame_duration_ms,
                    ),
                    PtsRead::Closed => return Ok(StreamOutcome::MissingTimestamp),
                };
                frame_index += 1;
                // ffmpeg restarts its timestamps at the seek point, so the
                // position in the media is the offset plus the reported time.
                let pts_ms = (pts_ms + start_ms).max(0.0);
                if pts_ms >= end_ms {
                    return Ok(StreamOutcome::Capped);
                }
                let pixels: Vec<u8> = pending.drain(..frame_bytes).collect();
                let frame = DecodedFrame::new(pts_ms, width, height, pixels, expected_gen);
                queue.push(frame, cancel, expected_gen)?;
                last_pts = Some(pts_ms);
            }
            if stream_eof {
                return Ok(if pending.is_empty() {
                    StreamOutcome::Eof
                } else {
                    StreamOutcome::Truncated(pending.len())
                });
            }
            match chunk_receiver.recv_timeout(STREAM_POLL_INTERVAL) {
                Ok(Ok(chunk)) => pending.extend_from_slice(&chunk),
                Ok(Err(error)) => {
                    return Err(VideoSinkError::Decode(format!(
                        "reading ffmpeg's frame stream: {error}"
                    )));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => stream_eof = true,
            }
        }
    })();

    // Drop both receivers before joining the readers. The stderr parser keeps
    // draining its pipe after a failed send, and the stdout reader exits when
    // its send fails; neither can stay blocked on backpressure during cleanup.
    drop(chunk_receiver);
    drop(pts_receiver);

    let mut exit_status: Option<ExitStatus> = None;
    let mut wait_error: Option<VideoSinkError> = None;
    if matches!(
        loop_result,
        Ok(StreamOutcome::Eof | StreamOutcome::Truncated(_))
    ) {
        match wait_until_exit(&mut child, cancel, queue, expected_gen) {
            Ok(status) => exit_status = Some(status),
            Err(error) => {
                terminate_ffmpeg(&mut child);
                wait_error = Some(error);
            }
        }
    } else {
        terminate_ffmpeg(&mut child);
    }
    let _ = stdout_reader.join();
    let diagnostics = stderr_reader.join().unwrap_or_default();

    if let Some(error) = wait_error {
        return Err(error);
    }
    match loop_result? {
        StreamOutcome::Capped => {
            check_stream_control(cancel, queue, expected_gen)?;
            queue.signal_eos();
            Ok(())
        }
        StreamOutcome::MissingTimestamp => {
            check_stream_control(cancel, queue, expected_gen)?;
            Err(VideoSinkError::Decode(
                "ffmpeg ended its timestamp stream before the video ended".to_string(),
            ))
        }
        StreamOutcome::Truncated(trailing) => {
            check_stream_control(cancel, queue, expected_gen)?;
            match exit_status {
                Some(status) if !status.success() => Err(decode_failure(status, &diagnostics)),
                Some(_) => Err(VideoSinkError::Decode(format!(
                    "ffmpeg returned {trailing} trailing bytes after complete frames"
                ))),
                None => Err(VideoSinkError::Decode(
                    "ffmpeg did not report an exit status".to_string(),
                )),
            }
        }
        StreamOutcome::Eof => {
            check_stream_control(cancel, queue, expected_gen)?;
            match exit_status {
                Some(status) if !status.success() => Err(decode_failure(status, &diagnostics)),
                Some(_) => {
                    queue.signal_eos();
                    Ok(())
                }
                None => Err(VideoSinkError::Decode(
                    "ffmpeg did not report an exit status".to_string(),
                )),
            }
        }
    }
}

/// How the frame assembly loop ended.
enum StreamOutcome {
    /// Every frame was delivered and ffmpeg closed its output cleanly.
    Eof,
    /// The duration cap was reached before the next frame's timestamp.
    Capped,
    /// ffmpeg closed stdout with bytes that do not make a complete frame.
    Truncated(usize),
    /// ffmpeg closed its timestamp stream while stdout still had frames.
    MissingTimestamp,
}

/// One read from the timestamp channel.
enum PtsRead {
    /// A timestamp line was read; `None` means ffmpeg printed `NOPTS`.
    Timestamp(Option<f64>),
    /// The stderr parser finished and every timestamp was consumed.
    Closed,
}

fn checked_frame_bytes(width: u32, height: u32) -> Result<usize, VideoSinkError> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .filter(|bytes| *bytes > 0)
        .ok_or_else(|| VideoSinkError::Decode("the frame size overflows".to_string()))
}

fn check_stream_control(
    cancel: Option<&Cancel>,
    queue: &FrameQueue,
    expected_gen: u64,
) -> Result<(), VideoSinkError> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(VideoSinkError::Cancelled);
    }
    let actual = queue.generation();
    if actual != expected_gen {
        return Err(VideoSinkError::StaleGeneration {
            expected: expected_gen,
            actual,
        });
    }
    Ok(())
}

fn next_frame_pts(
    receiver: &Receiver<Option<f64>>,
    cancel: Option<&Cancel>,
    queue: &FrameQueue,
    expected_gen: u64,
) -> Result<PtsRead, VideoSinkError> {
    loop {
        check_stream_control(cancel, queue, expected_gen)?;
        match receiver.recv_timeout(STREAM_POLL_INTERVAL) {
            Ok(timestamp) => return Ok(PtsRead::Timestamp(timestamp)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(PtsRead::Closed),
        }
    }
}

fn read_video_chunks(mut stdout: ChildStdout, sender: SyncSender<std::io::Result<Vec<u8>>>) {
    let mut buffer = [0u8; FRAME_CHUNK_BYTES];
    loop {
        match stdout.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if sender.send(Ok(buffer[..read].to_vec())).is_err() {
                    break;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => {
                let _ = sender.send(Err(error));
                break;
            }
        }
    }
}

fn parse_showinfo_lines(stderr: ChildStderr, pts_sender: SyncSender<Option<f64>>) -> Vec<u8> {
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();
    let mut diagnostics = Vec::new();
    let mut receiver_open = true;
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                if let Some(timestamp) = parse_showinfo_timestamp(text.trim_end()) {
                    if receiver_open && pts_sender.send(timestamp).is_err() {
                        receiver_open = false;
                    }
                } else {
                    append_diagnostic(&mut diagnostics, &line);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    diagnostics
}

/// Parse a `showinfo` frame line into its presentation timestamp in ms.
///
/// The outer `None` means the line is not a `showinfo` frame line; the inner
/// `None` means ffmpeg printed a non-numeric timestamp (`NOPTS`), which the
/// frame assembler replaces with the previous timestamp plus one frame.
fn parse_showinfo_timestamp(line: &str) -> Option<Option<f64>> {
    let (_, rest) = line.split_once("Parsed_showinfo")?;
    let (_, tail) = rest.split_once("pts_time:")?;
    let token = tail.split_whitespace().next()?;
    let seconds = token
        .parse::<f64>()
        .ok()
        .filter(|seconds| seconds.is_finite());
    Some(seconds.map(|seconds| seconds * 1000.0))
}

fn append_diagnostic(diagnostics: &mut Vec<u8>, line: &[u8]) {
    diagnostics.extend_from_slice(line);
    if diagnostics.len() > MAX_STREAM_DIAGNOSTIC_BYTES {
        let excess = diagnostics.len() - MAX_STREAM_DIAGNOSTIC_BYTES;
        diagnostics.drain(..excess);
    }
}

fn decode_failure(status: ExitStatus, diagnostics: &[u8]) -> VideoSinkError {
    let message = String::from_utf8_lossy(diagnostics).trim().to_string();
    VideoSinkError::Decode(if message.is_empty() {
        format!("ffmpeg exited with {status}")
    } else {
        message
    })
}

fn wait_until_exit(
    child: &mut Child,
    cancel: Option<&Cancel>,
    queue: &FrameQueue,
    expected_gen: u64,
) -> Result<ExitStatus, VideoSinkError> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                check_stream_control(cancel, queue, expected_gen)?;
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                return Err(VideoSinkError::Decode(format!(
                    "waiting for ffmpeg: {error}"
                )));
            }
        }
    }
}

/// Signal an entire Unix process group, ignoring failures.
///
/// The standard library has no signal API and the workspace adds no `libc`
/// dependency, so the group signal goes through the `kill` command; the direct
/// kill in [`terminate_ffmpeg`] remains the fallback.
#[cfg(unix)]
fn kill_process_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-9", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn terminate_ffmpeg(child: &mut Child) {
    #[cfg(unix)]
    kill_process_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// A fake frame decoder for deterministic testing.
///
/// Produces frames with known PTS, dimensions, and pixel patterns without
/// requiring ffmpeg.
pub struct FakeFrameDecoder {
    /// Frames to produce, in order.
    frames: Vec<DecodedFrame>,
    /// Generation to stamp on frames.
    generation: u64,
}

impl FakeFrameDecoder {
    /// Create a fake decoder producing `frame_count` frames at `fps` with given dimensions.
    pub fn new(frame_count: usize, fps: f64, width: u32, height: u32, generation: u64) -> Self {
        let mut frames = Vec::with_capacity(frame_count);
        let frame_duration_ms = 1000.0 / fps;
        for i in 0..frame_count {
            let pts_ms = i as f64 * frame_duration_ms;
            // Create a distinctive pattern: each frame has a different solid color
            let color = (i * 37) % 256;
            let mut pixels = vec![color as u8; (width * height * 4) as usize];
            // Set alpha to 255
            for chunk in pixels.as_chunks_mut::<4>().0 {
                chunk[3] = 255;
            }
            frames.push(DecodedFrame::new(pts_ms, width, height, pixels, generation));
        }
        Self { frames, generation }
    }

    /// Run the decoder, pushing frames into the queue.
    pub fn run(&self, queue: &FrameQueue, cancel: Option<&Cancel>) -> Result<(), VideoSinkError> {
        let expected_gen = self.generation;
        for frame in &self.frames {
            if cancel.is_some_and(Cancel::is_cancelled) {
                return Err(VideoSinkError::Cancelled);
            }
            if queue.generation() != expected_gen {
                return Err(VideoSinkError::StaleGeneration {
                    expected: expected_gen,
                    actual: queue.generation(),
                });
            }
            queue.push(frame.clone(), cancel, expected_gen)?;
        }
        queue.signal_eos();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::Cancel;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn frame_queue_push_pop_roundtrip() {
        let queue = FrameQueue::new(10);
        let frame = DecodedFrame::new(100.0, 320, 240, vec![0u8; 320 * 240 * 4], 1);
        let r#gen = queue.generation();
        queue.try_push(frame.clone(), r#gen).unwrap();
        assert_eq!(queue.len(), 1);
        let popped = queue.try_pop(r#gen).unwrap();
        assert_eq!(popped, frame);
        assert!(queue.is_empty());
    }

    #[test]
    fn frame_queue_blocks_when_full() {
        let queue = Arc::new(FrameQueue::new(2));
        let r#gen = queue.generation();
        let frame = DecodedFrame::new(0.0, 10, 10, vec![0u8; 400], r#gen);
        queue.try_push(frame.clone(), r#gen).unwrap();
        queue.try_push(frame.clone(), r#gen).unwrap();
        assert!(queue.is_full());

        let queue_clone = Arc::clone(&queue);
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            queue_clone.invalidate();
        });
        let cancel = Cancel::new();
        let result = queue.push(frame, Some(&cancel), r#gen);
        assert!(matches!(
            result,
            Err(VideoSinkError::StaleGeneration { .. })
        ));
        handle.join().unwrap();
    }

    #[test]
    fn frame_queue_blocks_when_empty() {
        let queue = Arc::new(FrameQueue::new(10));
        let r#gen = queue.generation();

        let queue_clone = Arc::clone(&queue);
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            queue_clone.invalidate();
        });
        let cancel = Cancel::new();
        let result = queue.pop(Some(&cancel), r#gen);
        assert!(matches!(
            result,
            Err(VideoSinkError::StaleGeneration { .. })
        ));
        handle.join().unwrap();
    }

    #[test]
    fn frame_queue_push_stops_waiting_when_cancelled() {
        let queue = Arc::new(FrameQueue::new(2));
        let r#gen = queue.generation();
        let frame = DecodedFrame::new(0.0, 10, 10, vec![0u8; 400], r#gen);
        queue.try_push(frame.clone(), r#gen).unwrap();
        queue.try_push(frame.clone(), r#gen).unwrap();
        assert!(queue.is_full());

        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        let queue_clone = Arc::clone(&queue);
        let (sender, receiver) = std::sync::mpsc::channel();
        let handle = thread::spawn(move || {
            let result = queue_clone.push(frame, Some(&worker_cancel), r#gen);
            let _ = sender.send(result);
        });

        thread::sleep(Duration::from_millis(30));
        cancel.cancel();
        let result = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("a cancelled push must stop waiting for space");
        assert!(matches!(result, Err(VideoSinkError::Cancelled)));
        handle.join().unwrap();
    }

    #[test]
    fn frame_queue_pop_stops_waiting_when_cancelled() {
        let queue = Arc::new(FrameQueue::new(2));
        let r#gen = queue.generation();

        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        let queue_clone = Arc::clone(&queue);
        let (sender, receiver) = std::sync::mpsc::channel();
        let handle = thread::spawn(move || {
            let result = queue_clone.pop(Some(&worker_cancel), r#gen);
            let _ = sender.send(result);
        });

        thread::sleep(Duration::from_millis(30));
        cancel.cancel();
        let result = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("a cancelled pop must stop waiting for a frame");
        assert!(matches!(result, Err(VideoSinkError::Cancelled)));
        handle.join().unwrap();
    }

    #[test]
    fn frame_queue_eos() {
        let queue = FrameQueue::new(10);
        let r#gen = queue.generation();
        queue.signal_eos();
        assert!(queue.is_eos());
        assert!(matches!(
            queue.try_pop(r#gen),
            Err(VideoSinkError::EndOfStream)
        ));
    }

    #[test]
    fn frame_queue_invalidate_wakes_waiters() {
        let queue = FrameQueue::new(10);
        let r#gen = queue.generation();

        let cancel = Cancel::new();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            cancel.cancel();
        });
        queue.invalidate();
        let result = queue.try_pop(r#gen);
        assert!(matches!(
            result,
            Err(VideoSinkError::StaleGeneration { .. })
        ));
        handle.join().unwrap();
    }

    #[test]
    fn decoded_frame_well_formed() {
        let frame = DecodedFrame::new(0.0, 10, 10, vec![0u8; 400], 1);
        assert!(frame.is_well_formed());

        let bad = DecodedFrame::new(0.0, 10, 10, vec![0u8; 399], 1);
        assert!(!bad.is_well_formed());
    }

    #[test]
    fn fake_video_sink_records_presents() {
        let sink = FakeVideoSink::new();
        let frame = DecodedFrame::new(100.0, 320, 240, vec![0u8; 320 * 240 * 4], 1);
        sink.present(frame.clone()).unwrap();
        assert_eq!(sink.presented_count(), 1);
        assert_eq!(sink.presented_frames()[0], frame);
    }

    #[test]
    fn fake_video_sink_pause_resume() {
        let sink = FakeVideoSink::new();
        let frame = DecodedFrame::new(100.0, 10, 10, vec![0u8; 400], 1);
        sink.pause().unwrap();
        assert!(matches!(
            sink.present(frame.clone()),
            Err(VideoSinkError::Paused)
        ));
        sink.resume().unwrap();
        sink.present(frame).unwrap();
        assert_eq!(sink.presented_count(), 1);
    }

    #[test]
    fn fake_video_sink_buffer_limit() {
        let sink = FakeVideoSink::with_buffer_limit(2);
        let frame = DecodedFrame::new(0.0, 10, 10, vec![0u8; 400], 1);
        sink.present(frame.clone()).unwrap();
        sink.present(frame.clone()).unwrap();
        assert!(matches!(
            sink.present(frame),
            Err(VideoSinkError::BufferFull)
        ));
    }

    #[test]
    fn fake_video_sink_rejects_malformed() {
        let sink = FakeVideoSink::new();
        let bad = DecodedFrame::new(0.0, 10, 10, vec![0u8; 399], 1);
        assert!(matches!(
            sink.present(bad),
            Err(VideoSinkError::MalformedFrame(_))
        ));
    }

    #[test]
    fn the_latest_frame_sink_keeps_only_the_newest_frame() {
        let sink = LatestFrameSink::new();
        let first = DecodedFrame::new(0.0, 4, 4, vec![1u8; 64], 1);
        let second = DecodedFrame::new(40.0, 4, 4, vec![2u8; 64], 1);
        sink.present(first).unwrap();
        sink.present(second.clone()).unwrap();
        assert_eq!(sink.dropped(), 1, "the replaced frame is counted");
        assert_eq!(sink.take(), Some(second));
        assert_eq!(sink.take(), None, "a taken frame is gone");

        sink.pause().unwrap();
        assert!(matches!(
            sink.present(DecodedFrame::new(80.0, 4, 4, vec![3u8; 64], 1)),
            Err(VideoSinkError::Paused)
        ));
        sink.resume().unwrap();
        sink.reset().unwrap();
        assert_eq!(sink.take(), None);
    }

    #[test]
    fn fake_frame_decoder_produces_frames() {
        let queue = FrameQueue::new(100);
        let gen_ = queue.generation();
        let decoder = FakeFrameDecoder::new(10, 25.0, 320, 240, gen_);
        decoder.run(&queue, None).unwrap();

        assert!(queue.is_eos());
        assert_eq!(queue.len(), 10);

        let frames = (0..10)
            .map(|_| queue.try_pop(gen_).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(frames.len(), 10);
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!(frame.generation, gen_);
            assert!((frame.pts_ms - i as f64 * 40.0).abs() < 0.001);
            assert_eq!(frame.width, 320);
            assert_eq!(frame.height, 240);
            assert!(frame.is_well_formed());
        }
    }

    #[test]
    fn fake_frame_decoder_respects_cancel() {
        // Start full so the decoder must stop inside its blocking queue push
        // rather than racing frame production against the cancellation delay.
        let queue = FrameQueue::new(2);
        let gen_ = queue.generation();
        let fill = DecodedFrame::new(0.0, 4, 4, vec![0u8; 4 * 4 * 4], gen_);
        queue.try_push(fill.clone(), gen_).unwrap();
        queue.try_push(fill, gen_).unwrap();
        let decoder = FakeFrameDecoder::new(1000, 25.0, 320, 240, gen_);
        let cancel = Cancel::new();
        let cancel_clone = cancel.clone();

        let handle = thread::spawn(move || decoder.run(&queue, Some(&cancel_clone)));

        thread::sleep(Duration::from_millis(30));
        cancel.cancel();

        let result = handle.join().unwrap();
        assert!(matches!(result, Err(VideoSinkError::Cancelled)));
    }

    #[test]
    fn fake_frame_decoder_respects_generation() {
        let queue = FrameQueue::new(100);
        let gen_ = queue.generation();
        let decoder = FakeFrameDecoder::new(10, 25.0, 320, 240, gen_);
        let cancel = Cancel::new();

        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(10));
            queue.invalidate();
            decoder.run(&queue, Some(&cancel))
        });

        let result = handle.join().unwrap();
        assert!(matches!(
            result,
            Err(VideoSinkError::StaleGeneration { .. })
        ));
    }

    #[test]
    fn the_public_decode_refuses_an_invalid_duration_cap_before_probing() {
        let queue = FrameQueue::new(10);
        for cap in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let error = decode_frame_stream(Path::new("dummy.mp4"), &queue, 640, cap)
                .expect_err("an invalid cap is refused");
            assert!(
                matches!(
                    &error,
                    VideoSinkError::Decode(message) if message.contains("positive")
                ),
                "{cap}: {error:?}"
            );
        }
    }

    #[test]
    fn the_public_cancellable_decode_refuses_before_probing() {
        let cancel = Cancel::new();
        cancel.cancel();
        let queue = FrameQueue::new(10);
        let error =
            decode_frame_stream_cancellable(Path::new("dummy.mp4"), &queue, 640, 10_000.0, &cancel)
                .expect_err("a pre-cancelled decode stops before ffprobe");
        assert!(matches!(error, VideoSinkError::Cancelled), "{error:?}");
    }

    #[test]
    fn decode_frame_stream_reports_a_missing_ffprobe() {
        let queue = FrameQueue::new(10);
        let error = decode_frame_stream_with(
            Path::new("ffmpeg"),
            Path::new("subtitle-rust-no-such-ffprobe"),
            Path::new("anything.mp4"),
            &queue,
            640,
            10_000.0,
            None,
        )
        .expect_err("the probe binary does not exist");
        assert!(
            matches!(
                error,
                VideoSinkError::ToolNotFound {
                    tool: "ffprobe",
                    ..
                }
            ),
            "{error:?}"
        );
    }

    fn tool_available(binary: &Path) -> bool {
        Command::new(binary)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Build a short clip with the installed ffmpeg, or report the missing
    /// tooling through the workspace's external-tool policy.
    fn media_clip(directory: &Path, name: &str, source: &str) -> Option<PathBuf> {
        let ffmpeg = crate::ffmpeg_path();
        let ffprobe = crate::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe");
        if !tool_available(&ffmpeg) || !tool_available(&ffprobe) {
            test_support::external_tool_unavailable(
                "video stream decode test: ffmpeg and ffprobe are not installed",
            );
            return None;
        }
        let path = directory.join(name);
        let status = Command::new(&ffmpeg)
            .args([
                "-nostdin", "-v", "error", "-f", "lavfi", "-i", source, "-c:v", "mpeg4", "-y",
            ])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !(status.is_ok_and(|status| status.success()) && path.is_file()) {
            test_support::external_tool_unavailable(
                "video stream decode test: this build cannot encode mpeg4",
            );
            return None;
        }
        Some(path)
    }

    fn drain_frames(queue: &FrameQueue) -> Vec<DecodedFrame> {
        let generation = queue.generation();
        let mut frames = Vec::new();
        while let Ok(frame) = queue.try_pop(generation) {
            frames.push(frame);
        }
        frames
    }

    #[test]
    fn decode_frame_stream_decodes_real_rgba_frames_with_timestamps() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let source = "testsrc=size=160x120:rate=10:duration=0.5";
        let Some(clip) = media_clip(directory.path(), "five.avi", source) else {
            return;
        };
        let queue = FrameQueue::new(16);
        let generation = queue.generation();

        decode_frame_stream_with(
            Path::new("ffmpeg"),
            Path::new("ffprobe"),
            &clip,
            &queue,
            80,
            10_000.0,
            None,
        )
        .expect("the clip decodes");

        assert!(queue.is_eos(), "a completed stream signals end of stream");
        let frames = drain_frames(&queue);
        assert_eq!(frames.len(), 5, "every frame of the half-second clip");
        for (index, frame) in frames.iter().enumerate() {
            assert!(frame.is_well_formed());
            assert_eq!(frame.width, 80);
            assert_eq!(frame.height, 60);
            assert_eq!(frame.pixels.len(), 80 * 60 * 4);
            assert_eq!(frame.generation, generation);
            let expected_pts = index as f64 * 100.0;
            assert!(
                (frame.pts_ms - expected_pts).abs() < 1.0,
                "frame {index} has pts {} instead of {expected_pts}",
                frame.pts_ms
            );
        }
        assert!(
            frames
                .iter()
                .any(|frame| frame.pixels.iter().any(|&byte| byte != 0)),
            "the decoded testsrc frames carry pixel data"
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn decode_frame_stream_never_upscales_past_the_source_width() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let source = "testsrc=size=160x120:rate=10:duration=0.2";
        let Some(clip) = media_clip(directory.path(), "two.avi", source) else {
            return;
        };
        let queue = FrameQueue::new(8);

        decode_frame_stream_with(
            Path::new("ffmpeg"),
            Path::new("ffprobe"),
            &clip,
            &queue,
            640,
            10_000.0,
            None,
        )
        .expect("the clip decodes");

        let frames = drain_frames(&queue);
        assert_eq!(frames.len(), 2);
        assert!(
            frames
                .iter()
                .all(|frame| frame.width == 160 && frame.height == 120)
        );
    }

    #[test]
    fn decode_frame_stream_stops_at_the_duration_cap_and_signals_eos() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let source = "testsrc=size=160x120:rate=10:duration=1";
        let Some(clip) = media_clip(directory.path(), "ten.avi", source) else {
            return;
        };
        let queue = FrameQueue::new(64);

        decode_frame_stream_with(
            Path::new("ffmpeg"),
            Path::new("ffprobe"),
            &clip,
            &queue,
            80,
            350.0,
            None,
        )
        .expect("the capped stream decodes");

        assert!(queue.is_eos());
        let frames = drain_frames(&queue);
        assert_eq!(
            frames.len(),
            4,
            "frames at 0, 100, 200 and 300 ms fit the cap"
        );
        assert!(frames.iter().all(|frame| frame.pts_ms < 350.0));
    }

    #[test]
    fn decode_frame_stream_range_starts_at_the_requested_position() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let source = "testsrc=size=160x120:rate=10:duration=1";
        let Some(clip) = media_clip(directory.path(), "seek.avi", source) else {
            return;
        };
        let queue = FrameQueue::new(64);

        decode_frame_stream_range_with(
            Path::new("ffmpeg"),
            Path::new("ffprobe"),
            &clip,
            &queue,
            80,
            300.0,
            10_000.0,
            None,
        )
        .expect("the sought stream decodes");

        assert!(queue.is_eos());
        let frames = drain_frames(&queue);
        assert_eq!(frames.len(), 7, "0.3 s to 1.0 s of a ten fps clip");
        for (index, frame) in frames.iter().enumerate() {
            let expected = 300.0 + index as f64 * 100.0;
            assert!(
                (frame.pts_ms - expected).abs() < 1.0,
                "frame {index} is stamped {} instead of {expected}",
                frame.pts_ms
            );
            assert!(frame.is_well_formed());
        }
    }

    #[test]
    fn decode_frame_stream_range_stops_at_its_end() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let source = "testsrc=size=160x120:rate=10:duration=1";
        let Some(clip) = media_clip(directory.path(), "range.avi", source) else {
            return;
        };
        let queue = FrameQueue::new(64);

        decode_frame_stream_range_with(
            Path::new("ffmpeg"),
            Path::new("ffprobe"),
            &clip,
            &queue,
            80,
            200.0,
            450.0,
            None,
        )
        .expect("the ranged stream decodes");

        let frames = drain_frames(&queue);
        assert_eq!(frames.len(), 3, "frames at 200, 300 and 400 ms");
        assert!(
            frames
                .iter()
                .all(|frame| frame.pts_ms >= 200.0 && frame.pts_ms < 450.0)
        );
    }

    #[test]
    fn decode_frame_stream_range_refuses_an_invalid_range_before_probing() {
        let queue = FrameQueue::new(8);
        for (start, end) in [
            (-1.0, 100.0),
            (f64::NAN, 100.0),
            (100.0, 100.0),
            (100.0, 50.0),
            (0.0, f64::INFINITY),
        ] {
            let error = decode_frame_stream_range_with(
                Path::new("ffmpeg"),
                Path::new("ffprobe"),
                Path::new("anything.mp4"),
                &queue,
                80,
                start,
                end,
                None,
            )
            .expect_err("the range is invalid");
            assert!(matches!(error, VideoSinkError::Decode(_)), "{error:?}");
        }
    }

    #[test]
    fn decode_frame_stream_reports_a_missing_ffmpeg_after_probing() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(clip) = media_clip(
            directory.path(),
            "probe-only.avi",
            "testsrc=size=160x120:rate=10:duration=0.1",
        ) else {
            return;
        };
        let queue = FrameQueue::new(8);

        let error = decode_frame_stream_with(
            Path::new("subtitle-rust-no-such-ffmpeg"),
            Path::new("ffprobe"),
            &clip,
            &queue,
            80,
            10_000.0,
            None,
        )
        .expect_err("the decode binary does not exist");
        assert!(
            matches!(error, VideoSinkError::ToolNotFound { tool: "ffmpeg", .. }),
            "{error:?}"
        );
    }

    #[test]
    fn decode_frame_stream_cancellation_unblocks_a_full_queue() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let source = "testsrc=size=160x120:rate=25:duration=1";
        let Some(clip) = media_clip(directory.path(), "slow.avi", source) else {
            return;
        };
        let queue = Arc::new(FrameQueue::new(1));
        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        let worker_queue = Arc::clone(&queue);
        let handle = thread::spawn(move || {
            decode_frame_stream_with(
                Path::new("ffmpeg"),
                Path::new("ffprobe"),
                &clip,
                &worker_queue,
                80,
                10_000.0,
                Some(&worker_cancel),
            )
        });

        for _ in 0..1000 {
            if queue.len() == 1 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(queue.len(), 1, "the decoder fills the queue and blocks");
        cancel.cancel();

        let started = std::time::Instant::now();
        let error = handle
            .join()
            .expect("the worker returns")
            .expect_err("the cancelled decode stops");
        assert!(matches!(error, VideoSinkError::Cancelled), "{error:?}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "cancellation returns promptly"
        );
    }

    #[test]
    fn decode_frame_stream_stops_when_the_generation_changes() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let source = "testsrc=size=160x120:rate=25:duration=1";
        let Some(clip) = media_clip(directory.path(), "stale.avi", source) else {
            return;
        };
        let queue = Arc::new(FrameQueue::new(1));
        let expected = queue.generation();
        let worker_queue = Arc::clone(&queue);
        let handle = thread::spawn(move || {
            decode_frame_stream_with(
                Path::new("ffmpeg"),
                Path::new("ffprobe"),
                &clip,
                &worker_queue,
                80,
                10_000.0,
                None,
            )
        });

        for _ in 0..1000 {
            if queue.len() == 1 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(queue.len(), 1, "the decoder fills the queue and blocks");
        queue.invalidate();

        let error = handle
            .join()
            .expect("the worker returns")
            .expect_err("the invalidated decode stops");
        assert!(
            matches!(
                error,
                VideoSinkError::StaleGeneration { expected: got, actual }
                    if got == expected && actual == expected + 1
            ),
            "{error:?}"
        );
    }
}
