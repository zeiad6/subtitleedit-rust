//! # Media pipeline
//!
//! Orchestrates audio, video, and subtitle processing as an integrated pipeline.
//!
//! ## Interface contract
//! - Coordinates audio-engine and video-engine operations on a `core::Subtitle`.
//! - Provides a stage-based pipeline: load → detect → convert → output.
//! - Reads burned-in subtitles back from a video at each cue's own time.
//! - Error handling through `core::error`, with typed errors for tool passes.
//!
//! ## Embedded-subtitle OCR
//!
//! [`ocr_embedded_subtitles`] is the frame-sampling pass: it probes a video
//! once, extracts one PNG at the midpoint of every timed cue, runs the local
//! Tesseract on that frame and replaces the cue's text with what the picture
//! showed. Timing, numbering, styles and every other cue field are preserved.
//! The document is written only after every sampled cue succeeds, so a missing
//! tool, a broken frame or a cancellation leaves the text as it was.
//!
//! The ffmpeg/ffprobe seam is [`video_engine`]'s and the recognition seam is
//! [`ocr_engine::TesseractOcr`]; both are real child processes. Nothing is
//! downloaded, simulated or timed from a heuristic.

use audio_engine::align_to_audio;
use audio_engine::playback::{
    AudioSink, PcmQueue, PlaybackClock, PlaybackError, PlaybackState, decode_pcm_stream_cancellable,
};
use core::{Cancel, Subtitle, error};
use ocr_engine::{OcrResult, TesseractOcr, ocr_error, regions_to_text};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use video_engine::playback::{
    FakeFrameDecoder, FrameQueue, VideoSink, VideoSinkError, decode_frame_stream_cancellable,
};
use video_engine::{Resolution, VideoInfo, position_paragraph, video_error};

/// The most cues one embedded-subtitle OCR pass samples.
///
/// The cap bounds the number of ffmpeg and Tesseract runs a single document
/// can start; cues past it are left untouched and counted as skipped.
pub const MAX_EMBEDDED_OCR_CUES: usize = 500;

/// The widest frame the embedded-subtitle OCR pass requests.
///
/// The source width wins when it is smaller, so this asks for detail rather
/// than upscaling; Tesseract reads the same pixels the video holds.
pub const DEFAULT_OCR_SAMPLE_WIDTH: u32 = 1280;

/// The most characters kept from one cue's recognised text.
pub const MAX_EMBEDDED_OCR_CHARS: usize = 4_000;

/// What an embedded-subtitle OCR pass did, per cue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OcrTimelineSummary {
    /// Paragraphs in the document.
    pub cues: usize,
    /// Frames extracted and recognised.
    pub sampled: usize,
    /// Sampled frames whose recognised text was not empty.
    pub recognized: usize,
    /// Sampled frames whose recognised text was empty.
    pub empty: usize,
    /// Paragraphs left untouched: past the cue cap or with no time inside the
    /// video.
    pub skipped: usize,
}

/// Why an embedded-subtitle OCR pass stopped.
#[derive(Debug, thiserror::Error)]
pub enum OcrTimelineError {
    /// The video could not be probed or a frame could not be read.
    #[error("the video could not be read: {0}")]
    Video(#[from] video_error::Error),
    /// Tesseract could not be found or failed on a frame.
    #[error("OCR could not run: {0}")]
    Ocr(#[from] ocr_error::Error),
    /// The caller cancelled; the document was not changed.
    #[error("the embedded-subtitle OCR pass was cancelled")]
    Cancelled,
}

/// Replace each cue's text with what Tesseract reads in `video_path` at that
/// cue's own midpoint.
///
/// A cue is sampled at `(start + end) / 2`, clamped to zero, and only when the
/// span is positive and the midpoint lies before the video's declared
/// duration. Every other cue is skipped. The extracted frame is encoded as PNG
/// by ffmpeg and recognised by the locally installed Tesseract; the join of
/// its regions, top to bottom, becomes the cue's text.
///
/// # Tool requirements and limits
/// - `ffmpeg`, `ffprobe` and `tesseract` must already be installed. The tools
///   resolve through `SUBTITLE_RUST_FFMPEG`, `SUBTITLE_RUST_FFPROBE` and
///   `SUBTITLE_RUST_TESSERACT`, then `PATH`; nothing is downloaded.
/// - At most [`MAX_EMBEDDED_OCR_CUES`] cues are sampled, in document order.
/// - Frames are at most [`DEFAULT_OCR_SAMPLE_WIDTH`] pixels wide.
/// - A cue's text is capped at [`MAX_EMBEDDED_OCR_CHARS`] characters.
/// - An empty recognition result clears that cue's text and is counted in
///   [`OcrTimelineSummary::empty`]; it is not replaced by a guess.
pub fn ocr_embedded_subtitles(
    subtitle: &mut Subtitle,
    video_path: &Path,
    language: Option<&str>,
) -> Result<OcrTimelineSummary, OcrTimelineError> {
    ocr_embedded_subtitles_impl(subtitle, video_path, language, None)
}

/// [`ocr_embedded_subtitles`] under a cancellation flag.
///
/// The flag is refused before a child process starts and polled before each
/// cue's extraction and inside the tools. A cancelled pass returns
/// [`OcrTimelineError::Cancelled`] and leaves the document unchanged, even if
/// earlier cues had already been recognised.
pub fn ocr_embedded_subtitles_cancellable(
    subtitle: &mut Subtitle,
    video_path: &Path,
    language: Option<&str>,
    cancel: &Cancel,
) -> Result<OcrTimelineSummary, OcrTimelineError> {
    ocr_embedded_subtitles_impl(subtitle, video_path, language, Some(cancel))
}

fn ocr_embedded_subtitles_impl(
    subtitle: &mut Subtitle,
    video_path: &Path,
    language: Option<&str>,
    cancel: Option<&Cancel>,
) -> Result<OcrTimelineSummary, OcrTimelineError> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(OcrTimelineError::Cancelled);
    }
    if subtitle.paragraphs.is_empty() {
        return Ok(OcrTimelineSummary::default());
    }

    let info = match cancel {
        Some(cancel) => video_engine::probe_video_cancellable(video_path, cancel),
        None => video_engine::probe_video(video_path),
    }
    .map_err(map_video_error)?;

    let provider = TesseractOcr::discover().map_err(OcrTimelineError::Ocr)?;
    let ffmpeg = video_engine::ffmpeg_path();
    let width = DEFAULT_OCR_SAMPLE_WIDTH;
    let mut extract = |time_ms: f64| {
        video_engine::extract_frame_png_with(&ffmpeg, video_path, &info, time_ms, width, cancel)
    };
    let mut recognize = |png: &[u8]| provider.ocr_bytes(png, language, cancel);
    ocr_embedded_with(subtitle, &info, cancel, &mut extract, &mut recognize)
}

/// The frame-sampling pass over already-probed metadata, with the two tool
/// calls left as closures so the ordering, caps and all-or-nothing write can
/// be tested without ffmpeg or Tesseract.
fn ocr_embedded_with<F, G>(
    subtitle: &mut Subtitle,
    info: &VideoInfo,
    cancel: Option<&Cancel>,
    mut extract: F,
    mut recognize: G,
) -> Result<OcrTimelineSummary, OcrTimelineError>
where
    F: FnMut(f64) -> Result<Vec<u8>, video_error::Error>,
    G: FnMut(&[u8]) -> Result<OcrResult, ocr_error::Error>,
{
    let plan = sample_plan(subtitle, info.duration_ms);
    let mut replacements = Vec::with_capacity(plan.len());
    let mut recognized = 0usize;
    let mut empty = 0usize;

    for (index, time_ms) in &plan {
        if cancel.is_some_and(Cancel::is_cancelled) {
            return Err(OcrTimelineError::Cancelled);
        }
        let png = extract(*time_ms).map_err(map_video_error)?;
        let result = recognize(&png).map_err(map_ocr_error)?;
        let text = truncate_chars(&regions_to_text(&result.regions), MAX_EMBEDDED_OCR_CHARS);
        if text.trim().is_empty() {
            empty += 1;
        } else {
            recognized += 1;
        }
        replacements.push((*index, text));
    }

    for (index, text) in replacements {
        subtitle.paragraphs[index].text = text;
    }

    let cues = subtitle.paragraphs.len();
    let sampled = plan.len();
    Ok(OcrTimelineSummary {
        cues,
        sampled,
        recognized,
        empty,
        skipped: cues - sampled,
    })
}

/// The cue indexes to sample and each cue's midpoint, in document order.
///
/// A non-finite or non-positive span has no midpoint, and a cue whose midpoint
/// is at or past the declared duration yields no frame, so both are skipped
/// rather than becoming tool errors.
fn sample_plan(subtitle: &Subtitle, duration_ms: Option<f64>) -> Vec<(usize, f64)> {
    let duration = duration_ms.filter(|duration| duration.is_finite() && *duration > 0.0);
    let mut plan = Vec::new();
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        if plan.len() >= MAX_EMBEDDED_OCR_CUES {
            break;
        }
        let Some(time_ms) = cue_sample_time(
            paragraph.start_time.total_milliseconds(),
            paragraph.end_time.total_milliseconds(),
            duration,
        ) else {
            continue;
        };
        plan.push((index, time_ms));
    }
    plan
}

fn cue_sample_time(start_ms: f64, end_ms: f64, duration_ms: Option<f64>) -> Option<f64> {
    if !start_ms.is_finite() || !end_ms.is_finite() {
        return None;
    }
    let start = start_ms.max(0.0);
    let end = end_ms.max(0.0);
    if end <= start {
        return None;
    }
    let midpoint = start + (end - start) / 2.0;
    if duration_ms.is_some_and(|duration| midpoint >= duration) {
        return None;
    }
    Some(midpoint)
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn map_video_error(error: video_error::Error) -> OcrTimelineError {
    match error {
        video_error::Error::Cancelled { .. } => OcrTimelineError::Cancelled,
        other => OcrTimelineError::Video(other),
    }
}

fn map_ocr_error(error: ocr_error::Error) -> OcrTimelineError {
    match error {
        ocr_error::Error::Cancelled => OcrTimelineError::Cancelled,
        other => OcrTimelineError::Ocr(other),
    }
}

/// A stage in the media pipeline, representing a step from load to output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineStage {
    /// Subtitle data has been loaded and format detected.
    Loaded,
    /// Timing has been adjusted (frame-rate conversion, offsetting).
    TimingAdjusted,
    /// Audio alignment has been applied.
    AudioAligned,
    /// Paragraph positions have been computed for video rendering.
    Positioned,
    /// Pipeline complete; ready for output/serialization.
    Complete,
}

/// A media pipeline that processes a `core::Subtitle` through coordinated stages.
///
/// The pipeline does not own the audio/video assets; it coordinates operations
/// on the subtitle data model and delegates to the audio-engine and video-engine
/// crates for actual processing.
pub struct MediaPipeline {
    /// Current pipeline stage.
    stage: PipelineStage,
    /// The subtitle being processed.
    subtitle: Subtitle,
}

impl MediaPipeline {
    /// Create a new pipeline with the given subtitle.
    pub fn new(subtitle: Subtitle) -> Self {
        Self {
            stage: PipelineStage::Loaded,
            subtitle,
        }
    }

    /// Get the current pipeline stage.
    pub fn stage(&self) -> &PipelineStage {
        &self.stage
    }

    /// Advance the pipeline to the next stage.
    pub fn next_stage(&mut self) {
        self.stage = match self.stage {
            PipelineStage::Loaded => PipelineStage::TimingAdjusted,
            PipelineStage::TimingAdjusted => PipelineStage::AudioAligned,
            PipelineStage::AudioAligned => PipelineStage::Positioned,
            PipelineStage::Positioned | PipelineStage::Complete => PipelineStage::Complete,
        };
    }

    /// Borrow the subtitle being processed.
    pub fn subtitle(&self) -> &Subtitle {
        &self.subtitle
    }

    /// Apply audio-driven timing alignment to the subtitle.
    ///
    /// Delegates to `audio_engine::align_to_audio`.
    pub fn align_to_audio(&mut self, audio_path: &std::path::Path) -> Result<(), error::Error> {
        align_to_audio(&mut self.subtitle, audio_path)
            .map_err(|e| error::Error::Io(e.to_string()))?;
        self.next_stage();
        Ok(())
    }

    /// Compute paragraph positions for the given video resolution.
    ///
    /// Delegates to `video_engine::position_paragraph` for each paragraph. The
    /// positions are returned because `core::Paragraph` carries no position
    /// field; a later wave adds one when burn-in lands.
    pub fn paragraph_positions(&self, resolution: &Resolution) -> Vec<(i32, i32)> {
        self.subtitle
            .paragraphs
            .iter()
            .map(|p| position_paragraph(p, resolution))
            .collect()
    }

    /// Consume the pipeline, returning the processed subtitle.
    pub fn finish(self) -> Subtitle {
        self.subtitle
    }
}

/// Playback engine errors.
#[derive(Debug, thiserror::Error)]
pub enum PlaybackEngineError {
    /// Audio error.
    #[error("audio error: {0}")]
    Audio(#[from] PlaybackError),
    /// Video error.
    #[error("video error: {0}")]
    Video(#[from] VideoSinkError),
    /// The operation was cancelled.
    #[error("the operation was cancelled")]
    Cancelled,
    /// Pipeline not initialized with media.
    #[error("playback engine not initialized with media")]
    NotInitialized,
    /// No audio stream available.
    #[error("no audio stream available")]
    NoAudioStream,
    /// No video stream available.
    #[error("no video stream available")]
    NoVideoStream,
}

/// The playback engine coordinates audio and video playback with A/V sync.
///
/// Audio clock is the master; video frames are presented at their PTS aligned
/// to the audio clock. The engine manages:
/// - `PlaybackClock` for position, speed, pause/resume, seek
/// - `PcmQueue` for decoded audio samples
/// - `FrameQueue` for decoded video frames
/// - `AudioSink` and `VideoSink` traits for output (real or fake)
/// - Generation counters for stale-work invalidation on seek
pub struct PlaybackEngine {
    /// Shared playback clock.
    clock: Arc<Mutex<PlaybackClock>>,
    /// Audio sample queue.
    audio_queue: Arc<PcmQueue>,
    /// Video frame queue.
    video_queue: Arc<FrameQueue>,
    /// Audio sink (optional).
    audio_sink: Option<Arc<dyn AudioSink>>,
    /// Video sink (optional).
    video_sink: Option<Arc<dyn VideoSink>>,
    /// Audio decode thread handle.
    audio_thread: Mutex<Option<thread::JoinHandle<Result<(), PlaybackError>>>>,
    /// Video decode thread handle.
    video_thread: Mutex<Option<thread::JoinHandle<Result<(), VideoSinkError>>>>,
    /// Audio presentation thread handle.
    audio_present_thread: Mutex<Option<thread::JoinHandle<Result<(), PlaybackError>>>>,
    /// Video presentation thread handle.
    video_present_thread: Mutex<Option<thread::JoinHandle<Result<(), PlaybackEngineError>>>>,
    /// Current generation (shared with threads).
    generation: Arc<Mutex<u64>>,
    /// Media duration if known.
    duration_ms: Option<f64>,
}

impl PlaybackEngine {
    /// Create a new playback engine with the given media duration.
    pub fn new(duration_ms: Option<f64>) -> Self {
        let clock = Arc::new(Mutex::new(PlaybackClock::with_duration(
            duration_ms.unwrap_or(0.0),
        )));
        if duration_ms.is_none() {
            // If no duration, create clock without duration and set later
            *clock.lock().unwrap() = PlaybackClock::new();
        }
        let generation = Arc::new(Mutex::new(0u64));
        Self {
            clock,
            audio_queue: Arc::new(PcmQueue::new(48000 * 2, 48000)), // 2 seconds at 48kHz
            video_queue: Arc::new(FrameQueue::new(60)),             // ~2 seconds at 30fps
            audio_sink: None,
            video_sink: None,
            audio_thread: Mutex::new(None),
            video_thread: Mutex::new(None),
            audio_present_thread: Mutex::new(None),
            video_present_thread: Mutex::new(None),
            generation,
            duration_ms,
        }
    }

    /// Create a playback engine with default settings (no duration known).
    pub fn new_default() -> Self {
        Self::new(None)
    }

    /// Set the audio sink.
    pub fn set_audio_sink(&mut self, sink: Arc<dyn AudioSink>) {
        self.audio_sink = Some(sink);
    }

    /// Set the video sink.
    pub fn set_video_sink(&mut self, sink: Arc<dyn VideoSink>) {
        self.video_sink = Some(sink);
    }

    /// Get a reference to the playback clock.
    pub fn clock(&self) -> Arc<Mutex<PlaybackClock>> {
        Arc::clone(&self.clock)
    }

    /// Get the audio queue.
    pub fn audio_queue(&self) -> Arc<PcmQueue> {
        Arc::clone(&self.audio_queue)
    }

    /// Get the video queue.
    pub fn video_queue(&self) -> Arc<FrameQueue> {
        Arc::clone(&self.video_queue)
    }

    /// Current playback state.
    pub fn state(&self) -> PlaybackState {
        self.clock.lock().unwrap().state()
    }

    /// Current position in milliseconds.
    pub fn position_ms(&self) -> f64 {
        self.clock.lock().unwrap().position_ms()
    }

    /// Current playback speed.
    pub fn speed(&self) -> f64 {
        self.clock.lock().unwrap().speed()
    }

    /// Media duration if known.
    pub fn duration_ms(&self) -> Option<f64> {
        self.duration_ms
    }

    /// Start or resume playback.
    pub fn play(&self) -> Result<(), PlaybackEngineError> {
        let mut clock = self.clock.lock().unwrap();
        let new_gen = clock.play();
        self.invalidate_generation(new_gen.value());
        Ok(())
    }

    /// Pause playback.
    pub fn pause(&self) -> Result<(), PlaybackEngineError> {
        let mut clock = self.clock.lock().unwrap();
        let new_gen = clock.pause();
        self.invalidate_generation(new_gen.value());
        Ok(())
    }

    /// Stop playback and reset to zero.
    pub fn stop(&self) -> Result<(), PlaybackEngineError> {
        let mut clock = self.clock.lock().unwrap();
        let new_gen = clock.stop();
        self.invalidate_generation(new_gen.value());
        // Clear queues on stop
        self.audio_queue.clear();
        self.video_queue.clear();
        Ok(())
    }

    /// Seek to a position in milliseconds.
    pub fn seek(&self, ms: f64) -> Result<(), PlaybackEngineError> {
        let mut clock = self.clock.lock().unwrap();
        let new_gen = clock.seek(ms);
        self.invalidate_generation(new_gen.value());
        // Clear queues on seek (stale data)
        self.audio_queue.clear();
        self.video_queue.clear();
        Ok(())
    }

    /// Set playback speed.
    pub fn set_speed(&self, speed: f64) -> Result<(), PlaybackEngineError> {
        let mut clock = self.clock.lock().unwrap();
        let new_gen = clock.set_speed(speed);
        self.invalidate_generation(new_gen.value());
        Ok(())
    }

    /// Initialize and start audio decoding from a media file.
    ///
    /// Spawns a background thread that runs `decode_pcm_stream_cancellable`
    /// and feeds the audio queue. Requires an audio sink to be set.
    pub fn start_audio_decode(
        &self,
        media_path: &Path,
        sample_rate: u32,
        max_duration_ms: f64,
        cancel: Cancel,
    ) -> Result<(), PlaybackEngineError> {
        if self.audio_sink.is_none() {
            return Err(PlaybackEngineError::NoAudioStream);
        }

        let queue = Arc::clone(&self.audio_queue);
        let generation = Arc::clone(&self.generation);
        let cancel_flag = cancel;
        let media_path = media_path.to_path_buf();

        let handle = thread::spawn(move || {
            let _expected_gen = *generation.lock().unwrap();
            decode_pcm_stream_cancellable(
                &media_path,
                &queue,
                sample_rate,
                max_duration_ms,
                &cancel_flag,
            )
        });

        *self.audio_thread.lock().unwrap() = Some(handle);
        Ok(())
    }

    /// Initialize and start real continuous video decoding from a media file.
    ///
    /// Spawns a background thread that runs `decode_frame_stream_cancellable`
    /// and feeds the video queue with raw RGBA frames and their ffmpeg
    /// timestamps. Requires a video sink to be set; the queue supplies
    /// backpressure and observes generation invalidation.
    pub fn start_video_decode(
        &self,
        media_path: &Path,
        max_width: u32,
        max_duration_ms: f64,
        cancel: Cancel,
    ) -> Result<(), PlaybackEngineError> {
        if self.video_sink.is_none() {
            return Err(PlaybackEngineError::NoVideoStream);
        }

        let queue = Arc::clone(&self.video_queue);
        let cancel_flag = cancel;
        let media_path = media_path.to_path_buf();

        let handle = thread::spawn(move || {
            decode_frame_stream_cancellable(
                &media_path,
                &queue,
                max_width,
                max_duration_ms,
                &cancel_flag,
            )
        });

        *self.video_thread.lock().unwrap() = Some(handle);
        Ok(())
    }

    /// Start the deterministic fake video decoder for tests and UI wiring.
    ///
    /// Use [`Self::start_video_decode`] to decode a real media file.
    pub fn start_video_decode_fake(
        &self,
        frame_count: usize,
        fps: f64,
        width: u32,
        height: u32,
        cancel: Cancel,
    ) -> Result<(), PlaybackEngineError> {
        if self.video_sink.is_none() {
            return Err(PlaybackEngineError::NoVideoStream);
        }

        let queue = Arc::clone(&self.video_queue);
        let generation = Arc::clone(&self.generation);
        let cancel_flag = cancel;

        let handle = thread::spawn(move || {
            let expected_gen = *generation.lock().unwrap();
            let decoder = FakeFrameDecoder::new(frame_count, fps, width, height, expected_gen);
            decoder.run(&queue, Some(&cancel_flag))
        });

        *self.video_thread.lock().unwrap() = Some(handle);
        Ok(())
    }

    /// Start audio presentation thread (pulls from queue, writes to sink).
    pub fn start_audio_presentation(&self, cancel: Cancel) -> Result<(), PlaybackEngineError> {
        let sink = self
            .audio_sink
            .as_ref()
            .ok_or(PlaybackEngineError::NoAudioStream)?
            .clone();
        let queue = Arc::clone(&self.audio_queue);
        let clock = Arc::clone(&self.clock);
        let generation = Arc::clone(&self.generation);
        let cancel_flag = cancel;

        let handle = thread::spawn(move || {
            let mut buffer = vec![0.0f32; 4096];
            loop {
                if cancel_flag.is_cancelled() {
                    return Err(PlaybackError::Cancelled);
                }
                let current_gen = *generation.lock().unwrap();
                let clock_gen = clock.lock().unwrap().generation().value();
                if clock_gen != current_gen {
                    return Err(PlaybackError::StaleGeneration {
                        expected: current_gen,
                        actual: clock_gen,
                    });
                }

                let state = clock.lock().unwrap().state();
                if state == PlaybackState::Paused || state == PlaybackState::Stopped {
                    thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
                if state == PlaybackState::EndOfStream {
                    break;
                }

                let current_gen_val = queue.generation();
                match queue.pop(&mut buffer, Some(&cancel_flag), current_gen_val) {
                    Ok(read) => {
                        if read > 0 {
                            let mut written = 0;
                            while written < read {
                                match sink.write(&buffer[written..read]) {
                                    Ok(w) => {
                                        if w > 0 {
                                            written += w;
                                        } else {
                                            thread::sleep(std::time::Duration::from_millis(1));
                                        }
                                    }
                                    Err(e) => return Err(e),
                                }
                            }
                        } else {
                            thread::sleep(std::time::Duration::from_millis(1));
                        }
                    }
                    Err(PlaybackError::EndOfStream) => break,
                    Err(PlaybackError::Cancelled) => return Err(PlaybackError::Cancelled),
                    Err(PlaybackError::StaleGeneration { .. }) => {
                        return Err(PlaybackError::StaleGeneration {
                            expected: current_gen,
                            actual: clock.lock().unwrap().generation().value(),
                        });
                    }
                    Err(e) => return Err(e),
                }
            }
            sink.flush(Some(&cancel_flag))
        });

        *self.audio_present_thread.lock().unwrap() = Some(handle);
        Ok(())
    }

    /// Start video presentation thread (pulls from queue, presents to sink).
    pub fn start_video_presentation(&self, cancel: Cancel) -> Result<(), PlaybackEngineError> {
        let sink = self
            .video_sink
            .as_ref()
            .ok_or(PlaybackEngineError::NoVideoStream)?
            .clone();
        let queue = Arc::clone(&self.video_queue);
        let clock = Arc::clone(&self.clock);
        let generation = Arc::clone(&self.generation);
        let cancel_flag = cancel;

        let handle = thread::spawn(move || -> Result<(), PlaybackEngineError> {
            loop {
                if cancel_flag.is_cancelled() {
                    return Err(PlaybackEngineError::Cancelled);
                }
                let current_gen = *generation.lock().unwrap();
                let clock_gen = clock.lock().unwrap().generation().value();
                if clock_gen != current_gen {
                    return Err(PlaybackEngineError::Video(
                        VideoSinkError::StaleGeneration {
                            expected: current_gen,
                            actual: clock_gen,
                        },
                    ));
                }

                let state = clock.lock().unwrap().state();
                if state == PlaybackState::Paused || state == PlaybackState::Stopped {
                    thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
                if state == PlaybackState::EndOfStream {
                    break;
                }

                match queue.pop(Some(&cancel_flag), current_gen) {
                    Ok(frame) => {
                        // A/V sync: wait until frame's PTS (aligned to audio clock)
                        let now = clock.lock().unwrap().position_ms();
                        if frame.pts_ms > now {
                            let wait_ms = (frame.pts_ms - now).max(0.0) as u64;
                            thread::sleep(std::time::Duration::from_millis(wait_ms.min(100)));
                        }
                        sink.present(frame).map_err(PlaybackEngineError::Video)?;
                    }
                    Err(VideoSinkError::EndOfStream) => break,
                    Err(VideoSinkError::Cancelled) => return Err(PlaybackEngineError::Cancelled),
                    Err(VideoSinkError::StaleGeneration { .. }) => {
                        return Err(PlaybackEngineError::Video(
                            VideoSinkError::StaleGeneration {
                                expected: current_gen,
                                actual: clock.lock().unwrap().generation().value(),
                            },
                        ));
                    }
                    Err(e) => return Err(PlaybackEngineError::Video(e)),
                }
            }
            sink.flush(Some(&cancel_flag))
                .map_err(PlaybackEngineError::Video)
        });

        *self.video_present_thread.lock().unwrap() = Some(handle);
        Ok(())
    }

    /// Wait for all background threads to finish.
    pub fn wait(&self) -> Result<(), PlaybackEngineError> {
        if let Some(handle) = self.audio_thread.lock().unwrap().take() {
            handle.join().unwrap()?;
        }
        if let Some(handle) = self.video_thread.lock().unwrap().take() {
            handle.join().unwrap()?;
        }
        if let Some(handle) = self.audio_present_thread.lock().unwrap().take() {
            handle.join().unwrap()?;
        }
        if let Some(handle) = self.video_present_thread.lock().unwrap().take() {
            handle.join().unwrap()?;
        }
        Ok(())
    }

    /// Invalidate the current generation (called on seek/stop).
    fn invalidate_generation(&self, new_gen: u64) {
        *self.generation.lock().unwrap() = new_gen;
        self.audio_queue.invalidate();
        self.video_queue.invalidate();
    }
}

/// Re-export playback types for convenience.
pub mod playback {
    pub use super::{PlaybackEngine, PlaybackEngineError};
    pub use audio_engine::playback::{
        AudioSink, FakeAudioSink, PcmQueue, PlaybackClock, PlaybackError, PlaybackState,
        decode_pcm_stream, decode_pcm_stream_cancellable,
    };
    pub use video_engine::playback::{
        DecodedFrame, FakeFrameDecoder, FakeVideoSink, FrameQueue, VideoSink, VideoSinkError,
        decode_frame_stream, decode_frame_stream_cancellable,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};
    use ocr_engine::OcrRegion;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    fn subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(1, "one", TimeCode::new(1000.0), TimeCode::new(2000.0)),
            Paragraph::new(2, "two", TimeCode::new(3000.0), TimeCode::new(4000.0)),
        ])
    }

    fn info(duration_ms: Option<f64>) -> VideoInfo {
        VideoInfo {
            width: 320,
            height: 240,
            duration_ms,
            frame_rate: Some(25.0),
        }
    }

    fn region(text: &str) -> OcrRegion {
        OcrRegion {
            text: text.to_string(),
            bounding_box: (0, 0, 10, 10),
            confidence: 0.9,
        }
    }

    #[test]
    fn a_pipeline_starts_with_a_loaded_subtitle() {
        let pipeline = MediaPipeline::new(subtitle());
        assert_eq!(pipeline.stage(), &PipelineStage::Loaded);
        assert_eq!(pipeline.subtitle().len(), 2);
    }

    #[test]
    fn the_stages_run_in_order_and_stop_at_complete() {
        let mut pipeline = MediaPipeline::new(subtitle());
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::TimingAdjusted);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::AudioAligned);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::Positioned);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::Complete);
        pipeline.next_stage();
        assert_eq!(pipeline.stage(), &PipelineStage::Complete);
    }

    #[test]
    fn audio_alignment_reports_a_missing_decoder() {
        let mut pipeline = MediaPipeline::new(subtitle());
        let error = pipeline
            .align_to_audio(std::path::Path::new("a.wav"))
            .expect_err("no decoder");

        assert!(matches!(error, error::Error::Io(_)));
        assert_eq!(pipeline.stage(), &PipelineStage::Loaded);
    }

    #[test]
    fn paragraph_positions_are_positions_for_every_paragraph() {
        let pipeline = MediaPipeline::new(subtitle());
        let resolution = Resolution::new(1920, 1080);

        let positions = pipeline.paragraph_positions(&resolution);
        assert_eq!(positions.len(), 2);
        assert_eq!(positions[0], (960, 972));
    }

    #[test]
    fn finishing_gives_the_subtitle_back() {
        let pipeline = MediaPipeline::new(subtitle());
        assert_eq!(pipeline.finish().len(), 2);
    }

    #[test]
    fn a_cue_is_sampled_at_its_midpoint_and_invalid_spans_are_skipped() {
        let subtitle = Subtitle::new(vec![
            Paragraph::new(1, "a", TimeCode::new(1_000.0), TimeCode::new(2_000.0)),
            Paragraph::new(2, "b", TimeCode::new(3_000.0), TimeCode::new(3_000.0)),
            Paragraph::new(3, "c", TimeCode::new(f64::NAN), TimeCode::new(4_000.0)),
            Paragraph::new(4, "d", TimeCode::new(4_500.0), TimeCode::new(5_500.0)),
            Paragraph::new(5, "e", TimeCode::new(5_000.0), TimeCode::new(6_000.0)),
        ]);

        assert_eq!(
            sample_plan(&subtitle, Some(5_000.0)),
            vec![(0, 1_500.0)],
            "only the cue whose midpoint is inside the video is sampled"
        );
    }

    #[test]
    fn a_negative_start_is_clamped_and_a_missing_duration_is_unknown() {
        let paragraph = Paragraph::new(1, "a", TimeCode::new(-100.0), TimeCode::new(1_000.0));
        let subtitle = Subtitle::new(vec![paragraph]);

        assert_eq!(sample_plan(&subtitle, None), vec![(0, 500.0)]);
        assert_eq!(sample_plan(&subtitle, Some(0.0)), vec![(0, 500.0)]);
        assert_eq!(sample_plan(&subtitle, Some(f64::NAN)), vec![(0, 500.0)]);
    }

    #[test]
    fn a_pass_samples_no_more_than_the_cue_cap() {
        let paragraphs = (0..MAX_EMBEDDED_OCR_CUES + 10)
            .map(|index| {
                Paragraph::new(
                    index as i32 + 1,
                    "x",
                    TimeCode::new(index as f64 * 1_000.0),
                    TimeCode::new(index as f64 * 1_000.0 + 500.0),
                )
            })
            .collect();
        let subtitle = Subtitle::new(paragraphs);

        assert_eq!(sample_plan(&subtitle, None).len(), MAX_EMBEDDED_OCR_CUES);
    }

    #[test]
    fn recognised_text_replaces_only_the_text_and_preserves_timing() {
        let mut subtitle = subtitle();
        let mut sampled = Vec::new();

        let summary = ocr_embedded_with(
            &mut subtitle,
            &info(Some(10_000.0)),
            None,
            |time_ms| {
                sampled.push(time_ms);
                Ok(vec![b'p', b'n', b'g'])
            },
            |_| {
                Ok(OcrResult {
                    image_width: 320,
                    image_height: 240,
                    regions: vec![region("read")],
                })
            },
        )
        .expect("the fake pass succeeds");

        assert_eq!(sampled, vec![1_500.0, 3_500.0]);
        assert_eq!(
            summary,
            OcrTimelineSummary {
                cues: 2,
                sampled: 2,
                recognized: 2,
                empty: 0,
                skipped: 0,
            }
        );
        assert_eq!(subtitle.paragraphs[0].text, "read");
        assert_eq!(subtitle.paragraphs[1].text, "read");
        assert_eq!(subtitle.paragraphs[0].start_time, TimeCode::new(1000.0));
        assert_eq!(subtitle.paragraphs[0].end_time, TimeCode::new(2000.0));
    }

    #[test]
    fn an_empty_read_clears_the_cue_and_is_counted() {
        let mut subtitle = subtitle();

        let summary = ocr_embedded_with(
            &mut subtitle,
            &info(Some(10_000.0)),
            None,
            |_| Ok(vec![b'p']),
            |_| Ok(OcrResult::empty(320, 240)),
        )
        .expect("the fake pass succeeds");

        assert_eq!(summary.empty, 2);
        assert_eq!(summary.recognized, 0);
        assert!(subtitle.paragraphs.iter().all(|p| p.text.is_empty()));
    }

    #[test]
    fn a_failed_frame_leaves_the_document_unchanged() {
        let mut subtitle = subtitle();
        let before = subtitle.clone();
        let mut calls = 0usize;

        let error = ocr_embedded_with(
            &mut subtitle,
            &info(Some(10_000.0)),
            None,
            |_| {
                calls += 1;
                if calls == 2 {
                    Err(video_error::Error::NoVideoStream)
                } else {
                    Ok(vec![b'p'])
                }
            },
            |_| {
                Ok(OcrResult {
                    image_width: 320,
                    image_height: 240,
                    regions: vec![region("read")],
                })
            },
        )
        .expect_err("the second frame fails");

        assert!(matches!(error, OcrTimelineError::Video(_)), "{error:?}");
        assert_eq!(
            subtitle, before,
            "a failure after the first cue does not keep a partial edit"
        );
    }

    #[test]
    fn cancelling_mid_pass_stops_and_leaves_the_document_unchanged() {
        let cancel = Cancel::new();
        let flag = cancel.clone();
        let mut subtitle = subtitle();
        let before = subtitle.clone();

        let error = ocr_embedded_with(
            &mut subtitle,
            &info(Some(10_000.0)),
            Some(&cancel),
            |_| {
                flag.cancel();
                Ok(vec![b'p'])
            },
            |_| Ok(OcrResult::empty(320, 240)),
        )
        .expect_err("the flag is set after the first frame");

        assert!(matches!(error, OcrTimelineError::Cancelled));
        assert_eq!(subtitle, before);
    }

    #[test]
    fn skipped_cues_are_counted_when_a_sample_time_does_not_exist() {
        let mut subtitle = Subtitle::new(vec![
            Paragraph::new(1, "a", TimeCode::new(0.0), TimeCode::new(1_000.0)),
            Paragraph::new(2, "b", TimeCode::new(1_000.0), TimeCode::new(1_000.0)),
        ]);

        let summary = ocr_embedded_with(
            &mut subtitle,
            &info(Some(500.0)),
            None,
            |_| Ok(vec![b'p']),
            |_| Ok(OcrResult::empty(320, 240)),
        )
        .expect("the fake pass succeeds");

        assert_eq!(summary.sampled, 0);
        assert_eq!(summary.skipped, 2);
        assert_eq!(subtitle.paragraphs[0].text, "a");
    }

    #[test]
    fn a_pre_cancelled_pass_refuses_before_probing_the_video() {
        let cancel = Cancel::new();
        cancel.cancel();
        let mut subtitle = subtitle();
        let before = subtitle.clone();

        let error = ocr_embedded_subtitles_cancellable(
            &mut subtitle,
            Path::new("definitely-missing.mp4"),
            Some("eng"),
            &cancel,
        )
        .expect_err("the flag was set before the call");

        assert!(matches!(error, OcrTimelineError::Cancelled));
        assert_eq!(subtitle, before);
    }

    #[test]
    fn an_empty_document_needs_no_video_or_ocr_tool() {
        let mut subtitle = Subtitle::empty();

        let summary = ocr_embedded_subtitles(&mut subtitle, Path::new("missing.mp4"), Some("eng"))
            .expect("there is nothing to sample");

        assert_eq!(summary, OcrTimelineSummary::default());
    }

    #[test]
    fn a_missing_video_is_a_typed_video_error() {
        let mut subtitle = subtitle();
        let before = subtitle.clone();

        let error = ocr_embedded_subtitles(&mut subtitle, Path::new("missing.mp4"), Some("eng"))
            .expect_err("the video does not exist");

        assert!(matches!(error, OcrTimelineError::Video(_)), "{error:?}");
        assert_eq!(subtitle, before);
    }

    fn tool_available(binary: &str) -> bool {
        Command::new(binary)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn tesseract_reads_english() -> bool {
        let Ok(provider) = TesseractOcr::discover() else {
            return false;
        };
        provider
            .installed_languages()
            .is_ok_and(|languages| languages.iter().any(|language| language == "eng"))
    }

    fn has_subtitles_filter() -> bool {
        Command::new(video_engine::ffmpeg_path())
            .args(["-hide_banner", "-filters"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|output| {
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .any(|line| line.split_whitespace().any(|word| word == "subtitles"))
            })
    }

    fn make_black_video(directory: &Path) -> Option<PathBuf> {
        let path = directory.join("black.mp4");
        let status = Command::new(video_engine::ffmpeg_path())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:size=320x240:rate=25:duration=3",
                "-c:v",
                "mpeg4",
                "-y",
            ])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        (status.is_ok_and(|status| status.success()) && path.is_file()).then_some(path)
    }

    #[test]
    fn burned_in_captions_are_read_back_at_each_cue_time_when_the_tools_are_installed() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "embedded OCR test: ffmpeg/ffprobe are not installed",
            );
            return;
        }
        if !tesseract_reads_english() {
            test_support::external_tool_unavailable(
                "embedded OCR test: tesseract or eng.traineddata is missing",
            );
            return;
        }
        if !has_subtitles_filter() {
            test_support::external_tool_unavailable(
                "embedded OCR test: this ffmpeg has no subtitles filter",
            );
            return;
        }

        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(video) = make_black_video(directory.path()) else {
            test_support::external_tool_unavailable(
                "embedded OCR test: this ffmpeg cannot encode mpeg4",
            );
            return;
        };
        let subtitles = directory.path().join("captions.srt");
        std::fs::write(
            &subtitles,
            "1\n00:00:00,200 --> 00:00:01,200\nHELLO WORLD\n\n\
             2\n00:00:01,500 --> 00:00:02,500\nSECOND LINE\n",
        )
        .expect("the caption file writes");
        let burned = directory.path().join("burned.mp4");
        if let Err(error) = video_engine::burn_subtitles(&video, &subtitles, &burned) {
            test_support::external_tool_unavailable(&format!(
                "embedded OCR test: the burn failed: {error}"
            ));
            return;
        }

        let mut subtitle = Subtitle::new(vec![
            Paragraph::new(
                1,
                "placeholder one",
                TimeCode::new(200.0),
                TimeCode::new(1_200.0),
            ),
            Paragraph::new(
                2,
                "placeholder two",
                TimeCode::new(1_500.0),
                TimeCode::new(2_500.0),
            ),
        ]);
        let summary =
            ocr_embedded_subtitles_cancellable(&mut subtitle, &burned, Some("eng"), &Cancel::new())
                .expect("the burned captions are recognised");

        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(
            summary,
            OcrTimelineSummary {
                cues: 2,
                sampled: 2,
                recognized: 2,
                empty: 0,
                skipped: 0,
            },
            "recognised texts: {texts:?}"
        );
        let first = texts[0].to_uppercase();
        assert!(
            first.contains("HELLO") && first.contains("WORLD"),
            "first cue: {first:?}"
        );
        let second = texts[1].to_uppercase();
        assert!(
            second.contains("SECOND") && second.contains("LINE"),
            "second cue: {second:?}"
        );
        assert_eq!(subtitle.paragraphs[0].start_time, TimeCode::new(200.0));
        assert_eq!(subtitle.paragraphs[0].end_time, TimeCode::new(1_200.0));
        assert_eq!(subtitle.paragraphs[1].start_time, TimeCode::new(1_500.0));
        assert_eq!(subtitle.paragraphs[1].end_time, TimeCode::new(2_500.0));
    }

    #[test]
    fn a_real_video_decode_needs_a_video_sink() {
        let engine = PlaybackEngine::new(Some(200.0));
        let error = engine
            .start_video_decode(Path::new("missing.mp4"), 160, 1_000.0, Cancel::new())
            .expect_err("a sink is required");
        assert!(
            matches!(error, PlaybackEngineError::NoVideoStream),
            "{error:?}"
        );
    }

    #[test]
    fn the_playback_engine_presents_real_decoded_frames() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "playback real-decode test: ffmpeg/ffprobe are not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let clip = directory.path().join("two-frames.avi");
        let status = Command::new(video_engine::ffmpeg_path())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=160x120:rate=10:duration=0.2",
                "-c:v",
                "mpeg4",
                "-y",
            ])
            .arg(&clip)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !status.is_ok_and(|status| status.success()) || !clip.is_file() {
            test_support::external_tool_unavailable(
                "playback real-decode test: this build cannot encode mpeg4",
            );
            return;
        }

        let mut engine = PlaybackEngine::new(Some(200.0));
        let sink = Arc::new(video_engine::playback::FakeVideoSink::new());
        engine.set_video_sink(Arc::clone(&sink) as Arc<dyn VideoSink>);
        engine.play().expect("playback starts");
        let cancel = Cancel::new();
        engine
            .start_video_decode(&clip, 80, 1_000.0, cancel.clone())
            .expect("the real decoder starts");
        engine
            .start_video_presentation(cancel)
            .expect("presentation starts");
        engine.wait().expect("both threads finish cleanly");

        let frames = sink.presented_frames();
        assert_eq!(frames.len(), 2, "both decoded frames reach the sink");
        assert!(
            frames
                .iter()
                .all(|frame| frame.width == 80 && frame.height == 60 && frame.is_well_formed())
        );
        assert!(frames[0].pts_ms < frames[1].pts_ms);
    }
}
