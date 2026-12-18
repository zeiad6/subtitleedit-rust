//! Video playback: frame queue and sink abstractions.
//!
//! This module provides the video-side counterparts to audio-engine's playback
//! abstractions: a frame queue for decoded frames, a sink trait for presentation,
//! and a fake sink for deterministic testing.
//!
//! The real continuous ffmpeg decode (`decode_frame_stream`) is stubbed to return
//! an error indicating that real video decode requires additional dependencies
//! (ffmpeg-next, gstreamer, or similar). The fake decoder in tests produces
//! deterministic frames.

use core::Cancel;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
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

/// Decode a media file to a continuous stream of frames via ffmpeg, pushing into a `FrameQueue`.
///
/// **Note:** This is a stub implementation. Real continuous video decode with
/// frame-accurate PTS requires additional dependencies (e.g., `ffmpeg-next`,
/// `gstreamer`, or a custom ffmpeg pipe with `-vf showinfo` for PTS). The
/// current ffmpeg child-process seam in this crate only supports single-frame
/// extraction (`extract_frame`). A production implementation would need:
/// - A persistent ffmpeg process outputting raw frames with PTS metadata
/// - Hardware decode support (`-hwaccel`)
/// - Proper backpressure and frame dropping
/// - Keyframe-aligned seek (restart ffmpeg at target keyframe)
///
/// For now, this function returns `Err(VideoSinkError::MalformedFrame(
/// "real continuous video decode not implemented; use fake decoder for tests"
/// ))`. Tests should use `fake_decode_frames` instead.
pub fn decode_frame_stream(
    _path: &Path,
    _queue: &FrameQueue,
    _max_width: u32,
    _max_duration_ms: f64,
) -> Result<(), VideoSinkError> {
    Err(VideoSinkError::MalformedFrame(
        "real continuous video decode not implemented; use fake decoder for tests".to_string(),
    ))
}

/// Decode with cancellation support (stub).
pub fn decode_frame_stream_cancellable(
    _path: &Path,
    _queue: &FrameQueue,
    _max_width: u32,
    _max_duration_ms: f64,
    _cancel: &Cancel,
) -> Result<(), VideoSinkError> {
    Err(VideoSinkError::MalformedFrame(
        "real continuous video decode not implemented; use fake decoder for tests".to_string(),
    ))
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
    fn decode_frame_stream_stub_returns_error() {
        let queue = FrameQueue::new(10);
        let result = decode_frame_stream(Path::new("dummy.mp4"), &queue, 640, 10000.0);
        assert!(
            matches!(result, Err(VideoSinkError::MalformedFrame(msg)) if msg.contains("not implemented"))
        );
    }
}
