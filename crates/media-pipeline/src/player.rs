//! The playback transport: decoders, presenters and the clock behind one
//! non-blocking control surface.
//!
//! [`PlaybackEngine`] owns a supervisor thread. The user interface only sends
//! short commands (play, pause, seek, stop, speed) and reads the clock, so no
//! call it makes can wait on ffmpeg, a full frame queue or a slow audio device.
//! The supervisor starts and stops the real worker threads:
//!
//! - one ffmpeg child per stream decodes the part of the file being played
//!   into a bounded [`PcmQueue`] or [`FrameQueue`] (backpressure, not growth);
//! - one audio presenter pulls PCM and paces it against the playback clock
//!   while writing to an [`AudioSink`];
//! - one video presenter pulls frames and presents each one when the clock
//!   reaches its timestamp, dropping frames the display is too late for.
//!
//! A seek or pause cancels the running workers, invalidates the queues so any
//! blocked push or pop wakes, and a seek while playing restarts the decoders
//! at the new position (`-ss` in ffmpeg) with the same sinks. Every generation
//! of workers is bounded and joined by the supervisor, never by the caller.

use audio_engine::playback::{
    AudioSink, PcmQueue, PlaybackClock, PlaybackError, PlaybackState,
    decode_pcm_stream_range_cancellable,
};
use core::Cancel;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use video_engine::playback::{
    FakeFrameDecoder, FrameQueue, VideoSink, VideoSinkError, decode_frame_stream_range_cancellable,
};

/// The audio sample rate the playback engine's queue is sized for.
pub const PLAYBACK_SAMPLE_RATE: u32 = 48_000;

/// The span a run decodes when the media's duration is unknown.
const UNKNOWN_DURATION_CAP_MS: f64 = 12.0 * 60.0 * 60.0 * 1000.0;

/// How often the supervisor thread looks at its workers and its commands.
const SUPERVISOR_POLL: Duration = Duration::from_millis(20);

/// Sleep granularity while a presenter paces itself against the clock.
const PACING_STEP: Duration = Duration::from_millis(5);

/// How late a video frame may be before it is dropped instead of presented.
///
/// A software renderer on a busy machine can fall behind; presenting every
/// late frame would make playback slower than real time forever. Dropping one
/// that the display can no longer use keeps the stream aligned with the clock.
const LATE_FRAME_DROP_MS: f64 = 250.0;

/// Samples one audio pop moves at a time.
const AUDIO_BLOCK_SAMPLES: usize = 4096;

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
    /// A background worker failed; the message is already user-readable.
    #[error("{0}")]
    Worker(String),
}

/// The media a transport plays, remembered so play and seek can restart the
/// decoders at the right position.
#[derive(Clone, Debug)]
struct MediaSource {
    path: PathBuf,
    max_width: u32,
    sample_rate: u32,
}

/// What the engine has to say about itself between commands.
#[derive(Default)]
struct EngineStatus {
    media: Option<MediaSource>,
    /// The first worker failure since the last run started, if any.
    error: Option<String>,
    /// Whether a run's workers are alive.
    running: bool,
}

/// State shared between the caller and the supervisor thread.
struct EngineShared {
    clock: Arc<Mutex<PlaybackClock>>,
    audio_queue: Arc<PcmQueue>,
    video_queue: Arc<FrameQueue>,
    audio_sink: Mutex<Option<Arc<dyn AudioSink>>>,
    video_sink: Mutex<Option<Arc<dyn VideoSink>>>,
    status: Mutex<EngineStatus>,
}

/// A control message for the supervisor.
enum EngineCommand {
    Play,
    Pause,
    Seek(f64),
    Stop,
    SetSpeed,
    SetMedia(MediaSource),
    StartAudioDecode {
        path: PathBuf,
        sample_rate: u32,
        max_duration_ms: f64,
        cancel: Cancel,
    },
    StartVideoDecode {
        path: PathBuf,
        max_width: u32,
        max_duration_ms: f64,
        cancel: Cancel,
    },
    StartFakeVideoDecode {
        frame_count: usize,
        fps: f64,
        width: u32,
        height: u32,
        cancel: Cancel,
    },
    StartAudioPresentation {
        cancel: Cancel,
    },
    StartVideoPresentation {
        cancel: Cancel,
    },
    Wait(Sender<Result<(), PlaybackEngineError>>),
    Shutdown,
}

struct AudioWorker {
    cancel: Cancel,
    handle: JoinHandle<Result<(), PlaybackError>>,
}

struct VideoWorker {
    cancel: Cancel,
    handle: JoinHandle<Result<(), VideoSinkError>>,
}

struct AudioPresenter {
    cancel: Cancel,
    handle: JoinHandle<Result<(), PlaybackError>>,
}

struct VideoPresenter {
    cancel: Cancel,
    handle: JoinHandle<Result<(), PlaybackEngineError>>,
}

/// The playback engine: a clock, bounded queues and the workers behind them.
///
/// Control methods (`play`, `pause`, `seek`, `stop`, `set_speed`) only send a
/// command and return; decoding and presentation run on background threads
/// owned by a supervisor. `state`, `position_ms`, `speed` and `duration_ms`
/// read the shared clock directly and never wait on a worker.
pub struct PlaybackEngine {
    shared: Arc<EngineShared>,
    commands: Sender<EngineCommand>,
}

impl PlaybackEngine {
    /// Create a new playback engine with the given media duration.
    pub fn new(duration_ms: Option<f64>) -> Self {
        let duration = duration_ms.filter(|duration| duration.is_finite() && *duration > 0.0);
        let clock = match duration {
            Some(duration) => PlaybackClock::with_duration(duration),
            None => PlaybackClock::new(),
        };
        let shared = Arc::new(EngineShared {
            clock: Arc::new(Mutex::new(clock)),
            audio_queue: Arc::new(PcmQueue::new(
                PLAYBACK_SAMPLE_RATE as usize * 2,
                PLAYBACK_SAMPLE_RATE,
            )),
            video_queue: Arc::new(FrameQueue::new(60)),
            audio_sink: Mutex::new(None),
            video_sink: Mutex::new(None),
            status: Mutex::new(EngineStatus::default()),
        });
        let (commands, receiver) = mpsc::channel();
        let supervisor = Supervisor {
            shared: Arc::clone(&shared),
            commands: receiver,
            run_cancel: None,
            run_started: false,
            audio_decoder: None,
            video_decoder: None,
            audio_presenter: None,
            video_presenter: None,
            waiters: Vec::new(),
        };
        // The supervisor is detached on purpose: dropping the engine never
        // blocks the caller, and the supervisor cancels and joins its own
        // workers when the command channel closes.
        thread::spawn(move || supervisor.run());
        Self { shared, commands }
    }

    /// Create a playback engine with default settings (no duration known).
    pub fn new_default() -> Self {
        Self::new(None)
    }

    /// Remember the media that `play` and `seek` should decode.
    ///
    /// A run in flight is stopped first, because its decoders read the file
    /// that is being replaced.
    pub fn set_media(&mut self, path: impl Into<PathBuf>, max_width: u32, sample_rate: u32) {
        let media = MediaSource {
            path: path.into(),
            max_width: max_width.max(1),
            sample_rate: sample_rate.max(1),
        };
        let _ = self.commands.send(EngineCommand::SetMedia(media));
    }

    /// Set the audio sink.
    pub fn set_audio_sink(&mut self, sink: Arc<dyn AudioSink>) {
        *self.shared.audio_sink.lock().unwrap() = Some(sink);
    }

    /// Set the video sink.
    pub fn set_video_sink(&mut self, sink: Arc<dyn VideoSink>) {
        *self.shared.video_sink.lock().unwrap() = Some(sink);
    }

    /// Get a reference to the playback clock.
    pub fn clock(&self) -> Arc<Mutex<PlaybackClock>> {
        Arc::clone(&self.shared.clock)
    }

    /// Get the audio queue.
    pub fn audio_queue(&self) -> Arc<PcmQueue> {
        Arc::clone(&self.shared.audio_queue)
    }

    /// Get the video queue.
    pub fn video_queue(&self) -> Arc<FrameQueue> {
        Arc::clone(&self.shared.video_queue)
    }

    /// Current playback state.
    pub fn state(&self) -> PlaybackState {
        self.shared.clock.lock().unwrap().state()
    }

    /// Current position in milliseconds.
    pub fn position_ms(&self) -> f64 {
        self.shared.clock.lock().unwrap().position_ms()
    }

    /// Current playback speed.
    pub fn speed(&self) -> f64 {
        self.shared.clock.lock().unwrap().speed()
    }

    /// Media duration if known.
    pub fn duration_ms(&self) -> Option<f64> {
        self.shared.clock.lock().unwrap().duration_ms()
    }

    /// Whether a run's workers are alive.
    pub fn is_running(&self) -> bool {
        self.shared.status.lock().unwrap().running
    }

    /// Take the first worker failure since the last run started.
    pub fn take_error(&self) -> Option<String> {
        self.shared.status.lock().unwrap().error.take()
    }

    /// Start or resume playback.
    ///
    /// With media set, this starts decoding and presentation at the clock's
    /// position; a paused transport resumes there. The clock moves here, in
    /// the caller; the workers are started by the supervisor, so the call
    /// returns at once.
    pub fn play(&self) -> Result<(), PlaybackEngineError> {
        {
            let mut clock = self.shared.clock.lock().unwrap();
            if clock.state() == PlaybackState::EndOfStream {
                return Ok(());
            }
            clock.play();
        }
        self.send(EngineCommand::Play)
    }

    /// Pause playback.
    pub fn pause(&self) -> Result<(), PlaybackEngineError> {
        self.shared.clock.lock().unwrap().pause();
        self.send(EngineCommand::Pause)
    }

    /// Stop playback and reset to zero.
    pub fn stop(&self) -> Result<(), PlaybackEngineError> {
        self.shared.clock.lock().unwrap().stop();
        self.send(EngineCommand::Stop)
    }

    /// Seek to a position in milliseconds.
    ///
    /// While playing, the decoders restart at the new position; the call
    /// returns before they do.
    pub fn seek(&self, ms: f64) -> Result<(), PlaybackEngineError> {
        if !ms.is_finite() {
            return Ok(());
        }
        let position = {
            let mut clock = self.shared.clock.lock().unwrap();
            clock.seek(ms);
            clock.position_ms()
        };
        self.send(EngineCommand::Seek(position))
    }

    /// Set playback speed.
    pub fn set_speed(&self, speed: f64) -> Result<(), PlaybackEngineError> {
        self.shared.clock.lock().unwrap().set_speed(speed);
        self.send(EngineCommand::SetSpeed)
    }

    /// Initialize and start audio decoding from a media file.
    ///
    /// Spawns a background thread that runs the range decoder and feeds the
    /// audio queue. Requires an audio sink to be set. The explicit form is
    /// for embedding the primitives; [`Self::set_media`] plus [`Self::play`]
    /// is the transport that restarts across seeks.
    pub fn start_audio_decode(
        &self,
        media_path: &Path,
        sample_rate: u32,
        max_duration_ms: f64,
        cancel: Cancel,
    ) -> Result<(), PlaybackEngineError> {
        if self.shared.audio_sink.lock().unwrap().is_none() {
            return Err(PlaybackEngineError::NoAudioStream);
        }
        self.send(EngineCommand::StartAudioDecode {
            path: media_path.to_path_buf(),
            sample_rate,
            max_duration_ms,
            cancel,
        })
    }

    /// Initialize and start continuous video decoding from a media file.
    ///
    /// Spawns a background thread that runs the frame decoder and feeds the
    /// video queue with raw RGBA frames and their ffmpeg timestamps.
    pub fn start_video_decode(
        &self,
        media_path: &Path,
        max_width: u32,
        max_duration_ms: f64,
        cancel: Cancel,
    ) -> Result<(), PlaybackEngineError> {
        if self.shared.video_sink.lock().unwrap().is_none() {
            return Err(PlaybackEngineError::NoVideoStream);
        }
        self.send(EngineCommand::StartVideoDecode {
            path: media_path.to_path_buf(),
            max_width,
            max_duration_ms,
            cancel,
        })
    }

    /// Start the deterministic fake video decoder for tests and UI wiring.
    pub fn start_video_decode_fake(
        &self,
        frame_count: usize,
        fps: f64,
        width: u32,
        height: u32,
        cancel: Cancel,
    ) -> Result<(), PlaybackEngineError> {
        if self.shared.video_sink.lock().unwrap().is_none() {
            return Err(PlaybackEngineError::NoVideoStream);
        }
        self.send(EngineCommand::StartFakeVideoDecode {
            frame_count,
            fps,
            width,
            height,
            cancel,
        })
    }

    /// Start audio presentation (pulls from the queue, writes to the sink).
    pub fn start_audio_presentation(&self, cancel: Cancel) -> Result<(), PlaybackEngineError> {
        if self.shared.audio_sink.lock().unwrap().is_none() {
            return Err(PlaybackEngineError::NoAudioStream);
        }
        self.send(EngineCommand::StartAudioPresentation { cancel })
    }

    /// Start video presentation (pulls from the queue, presents to the sink).
    pub fn start_video_presentation(&self, cancel: Cancel) -> Result<(), PlaybackEngineError> {
        if self.shared.video_sink.lock().unwrap().is_none() {
            return Err(PlaybackEngineError::NoVideoStream);
        }
        self.send(EngineCommand::StartVideoPresentation { cancel })
    }

    /// Wait until every worker started through this engine has finished.
    ///
    /// A transport that is still playing does not finish by itself: call
    /// `stop` or seek past the end first. This is the test and batch entry
    /// point; the user interface never waits on workers.
    pub fn wait(&self) -> Result<(), PlaybackEngineError> {
        let (sender, receiver) = mpsc::channel();
        self.commands
            .send(EngineCommand::Wait(sender))
            .map_err(|_| PlaybackEngineError::NotInitialized)?;
        match receiver.recv() {
            Ok(result) => result,
            Err(_) => Err(PlaybackEngineError::NotInitialized),
        }
    }

    fn send(&self, command: EngineCommand) -> Result<(), PlaybackEngineError> {
        self.commands
            .send(command)
            .map_err(|_| PlaybackEngineError::NotInitialized)
    }
}

impl Drop for PlaybackEngine {
    fn drop(&mut self) {
        let _ = self.commands.send(EngineCommand::Shutdown);
    }
}

struct Supervisor {
    shared: Arc<EngineShared>,
    commands: Receiver<EngineCommand>,
    run_cancel: Option<Cancel>,
    run_started: bool,
    audio_decoder: Option<AudioWorker>,
    video_decoder: Option<VideoWorker>,
    audio_presenter: Option<AudioPresenter>,
    video_presenter: Option<VideoPresenter>,
    waiters: Vec<Sender<Result<(), PlaybackEngineError>>>,
}

impl Supervisor {
    fn run(mut self) {
        loop {
            self.reap();
            self.check_end_of_stream();
            self.answer_waiters();
            match self.commands.recv_timeout(SUPERVISOR_POLL) {
                Ok(EngineCommand::Shutdown) => break,
                Ok(command) => self.handle(command),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        self.shutdown();
    }

    fn handle(&mut self, command: EngineCommand) {
        match command {
            EngineCommand::Play => self.play(),
            EngineCommand::Pause => self.pause(),
            EngineCommand::Seek(ms) => self.seek(ms),
            EngineCommand::Stop => self.stop(),
            EngineCommand::SetSpeed => self.set_speed(),
            EngineCommand::SetMedia(media) => {
                self.cancel_run();
                self.reset_sinks();
                self.clear_error();
                self.shared.status.lock().unwrap().media = Some(media);
            }
            EngineCommand::StartAudioDecode {
                path,
                sample_rate,
                max_duration_ms,
                cancel,
            } => {
                let queue = Arc::clone(&self.shared.audio_queue);
                let flag = cancel.clone();
                let handle = thread::spawn(move || {
                    audio_engine::playback::decode_pcm_stream_range_cancellable(
                        &path,
                        &queue,
                        sample_rate,
                        0.0,
                        max_duration_ms,
                        &flag,
                    )
                });
                self.audio_decoder = Some(AudioWorker { cancel, handle });
            }
            EngineCommand::StartVideoDecode {
                path,
                max_width,
                max_duration_ms,
                cancel,
            } => {
                let queue = Arc::clone(&self.shared.video_queue);
                let flag = cancel.clone();
                let handle = thread::spawn(move || {
                    decode_frame_stream_range_cancellable(
                        &path,
                        &queue,
                        max_width,
                        0.0,
                        max_duration_ms,
                        &flag,
                    )
                });
                self.video_decoder = Some(VideoWorker { cancel, handle });
            }
            EngineCommand::StartFakeVideoDecode {
                frame_count,
                fps,
                width,
                height,
                cancel,
            } => {
                let queue = Arc::clone(&self.shared.video_queue);
                let generation = queue.generation();
                let flag = cancel.clone();
                let handle = thread::spawn(move || {
                    FakeFrameDecoder::new(frame_count, fps, width, height, generation)
                        .run(&queue, Some(&flag))
                });
                self.video_decoder = Some(VideoWorker { cancel, handle });
            }
            EngineCommand::StartAudioPresentation { cancel } => {
                let Some(sink) = self.shared.audio_sink.lock().unwrap().clone() else {
                    return;
                };
                let queue = Arc::clone(&self.shared.audio_queue);
                let clock = Arc::clone(&self.shared.clock);
                let start_ms = clock.lock().unwrap().position_ms();
                let sample_rate = queue.sample_rate();
                let flag = cancel.clone();
                let handle = thread::spawn(move || {
                    audio_present_loop(queue, sink, clock, flag, start_ms, sample_rate)
                });
                self.audio_presenter = Some(AudioPresenter { cancel, handle });
            }
            EngineCommand::StartVideoPresentation { cancel } => {
                let Some(sink) = self.shared.video_sink.lock().unwrap().clone() else {
                    return;
                };
                let queue = Arc::clone(&self.shared.video_queue);
                let clock = Arc::clone(&self.shared.clock);
                let start_ms = clock.lock().unwrap().position_ms();
                let flag = cancel.clone();
                let handle =
                    thread::spawn(move || video_present_loop(queue, sink, clock, flag, start_ms));
                self.video_presenter = Some(VideoPresenter { cancel, handle });
            }
            EngineCommand::Wait(sender) => self.waiters.push(sender),
            EngineCommand::Shutdown => {}
        }
    }

    fn media(&self) -> Option<MediaSource> {
        self.shared.status.lock().unwrap().media.clone()
    }

    fn clear_error(&self) {
        self.shared.status.lock().unwrap().error = None;
    }

    fn record_error(&self, error: impl std::fmt::Display) {
        let mut status = self.shared.status.lock().unwrap();
        if status.error.is_none() {
            status.error = Some(error.to_string());
        }
    }

    /// Start decoding and presentation at `from_ms` with the configured sinks.
    fn start_run(&mut self, from_ms: f64) {
        let Some(media) = self.media() else {
            return;
        };
        self.cancel_run();
        self.clear_error();
        let duration = self.shared.clock.lock().unwrap().duration_ms();
        let end_ms = duration
            .filter(|duration| *duration > from_ms)
            .unwrap_or(from_ms + UNKNOWN_DURATION_CAP_MS);
        let span_ms = (end_ms - from_ms).max(1.0);
        let cancel = Cancel::new();
        self.run_cancel = Some(cancel.clone());
        self.run_started = true;
        self.shared.status.lock().unwrap().running = true;

        let audio_sink = self.shared.audio_sink.lock().unwrap().clone();
        let video_sink = self.shared.video_sink.lock().unwrap().clone();
        if let Some(sink) = &audio_sink {
            let _ = sink.resume();
        }
        if let Some(sink) = &video_sink {
            let _ = sink.resume();
        }

        if let Some(sink) = audio_sink {
            let queue = Arc::clone(&self.shared.audio_queue);
            let path = media.path.clone();
            let sample_rate = media.sample_rate;
            let flag = cancel.clone();
            let handle = thread::spawn(move || {
                decode_pcm_stream_range_cancellable(
                    &path,
                    &queue,
                    sample_rate,
                    from_ms,
                    span_ms,
                    &flag,
                )
            });
            self.audio_decoder = Some(AudioWorker {
                cancel: cancel.clone(),
                handle,
            });

            let queue = Arc::clone(&self.shared.audio_queue);
            let clock = Arc::clone(&self.shared.clock);
            let flag = cancel.clone();
            let handle = thread::spawn(move || {
                audio_present_loop(queue, sink, clock, flag, from_ms, sample_rate)
            });
            self.audio_presenter = Some(AudioPresenter {
                cancel: cancel.clone(),
                handle,
            });
        }

        if let Some(sink) = video_sink {
            let queue = Arc::clone(&self.shared.video_queue);
            let path = media.path.clone();
            let max_width = media.max_width;
            let flag = cancel.clone();
            let handle = thread::spawn(move || {
                decode_frame_stream_range_cancellable(
                    &path, &queue, max_width, from_ms, end_ms, &flag,
                )
            });
            self.video_decoder = Some(VideoWorker {
                cancel: cancel.clone(),
                handle,
            });

            let queue = Arc::clone(&self.shared.video_queue);
            let clock = Arc::clone(&self.shared.clock);
            let flag = cancel.clone();
            let handle =
                thread::spawn(move || video_present_loop(queue, sink, clock, flag, from_ms));
            self.video_presenter = Some(VideoPresenter { cancel, handle });
        }
    }

    fn play(&mut self) {
        if self.run_started {
            return;
        }
        let position = self.shared.clock.lock().unwrap().position_ms();
        if self.media().is_some() {
            self.start_run(position);
        }
    }

    fn pause(&mut self) {
        self.cancel_run();
        self.pause_sinks();
    }

    fn seek(&mut self, position: f64) {
        let playing = self.shared.clock.lock().unwrap().state() == PlaybackState::Playing;
        self.cancel_run();
        if playing {
            self.start_run(position);
        } else {
            self.reset_sinks();
        }
    }

    fn stop(&mut self) {
        self.cancel_run();
        self.reset_sinks();
    }

    fn set_speed(&mut self) {
        let (position, playing) = {
            let clock = self.shared.clock.lock().unwrap();
            (clock.position_ms(), clock.state() == PlaybackState::Playing)
        };
        // The audio stream is not resampled for speed, so a run restarts at
        // the new position instead of drifting against the clock.
        if playing {
            self.start_run(position);
        }
    }

    fn pause_sinks(&self) {
        if let Some(sink) = self.shared.audio_sink.lock().unwrap().as_ref() {
            let _ = sink.pause();
        }
        if let Some(sink) = self.shared.video_sink.lock().unwrap().as_ref() {
            let _ = sink.pause();
        }
    }

    fn reset_sinks(&self) {
        if let Some(sink) = self.shared.audio_sink.lock().unwrap().as_ref() {
            let _ = sink.reset();
        }
        if let Some(sink) = self.shared.video_sink.lock().unwrap().as_ref() {
            let _ = sink.reset();
        }
    }

    /// Wake every blocked queue operation and join the workers.
    fn cancel_run(&mut self) {
        if let Some(cancel) = self.run_cancel.take() {
            cancel.cancel();
        }
        if let Some(worker) = &self.audio_decoder {
            worker.cancel.cancel();
        }
        if let Some(worker) = &self.video_decoder {
            worker.cancel.cancel();
        }
        if let Some(worker) = &self.audio_presenter {
            worker.cancel.cancel();
        }
        if let Some(worker) = &self.video_presenter {
            worker.cancel.cancel();
        }
        // A decoder blocked in a full queue and a presenter blocked in an
        // empty one both wake on the generation change.
        self.shared.audio_queue.invalidate();
        self.shared.video_queue.invalidate();
        self.shared.audio_queue.clear();
        self.shared.video_queue.clear();

        self.join_workers();
        self.run_started = false;
        self.shared.status.lock().unwrap().running = false;
    }

    /// Block until every worker has returned.
    ///
    /// Runs on the supervisor thread, never on the caller's: a worker wakes
    /// from a cancel within one poll interval, and the join is what keeps a
    /// restarted run from overlapping the previous ffmpeg child.
    fn join_workers(&mut self) {
        if let Some(worker) = self.audio_decoder.take() {
            let _ = worker.handle.join();
        }
        if let Some(worker) = self.video_decoder.take() {
            let _ = worker.handle.join();
        }
        if let Some(worker) = self.audio_presenter.take() {
            let _ = worker.handle.join();
        }
        if let Some(worker) = self.video_presenter.take() {
            let _ = worker.handle.join();
        }
    }

    /// Join workers that have finished and record what they answered.
    fn reap(&mut self) {
        if self
            .audio_decoder
            .as_ref()
            .is_some_and(|worker| worker.handle.is_finished())
        {
            let worker = self.audio_decoder.take().unwrap();
            match worker.handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(PlaybackError::Cancelled))
                | Ok(Err(PlaybackError::StaleGeneration { .. })) => {}
                Ok(Err(error)) => {
                    self.record_error(format!("audio decode failed: {error}"));
                    self.shared.audio_queue.signal_eos();
                }
                Err(_) => {
                    self.record_error("the audio decoder panicked");
                    self.shared.audio_queue.signal_eos();
                }
            }
        }
        if self
            .video_decoder
            .as_ref()
            .is_some_and(|worker| worker.handle.is_finished())
        {
            let worker = self.video_decoder.take().unwrap();
            match worker.handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(VideoSinkError::Cancelled))
                | Ok(Err(VideoSinkError::StaleGeneration { .. })) => {}
                Ok(Err(error)) => {
                    self.record_error(format!("video decode failed: {error}"));
                    self.shared.video_queue.signal_eos();
                }
                Err(_) => {
                    self.record_error("the video decoder panicked");
                    self.shared.video_queue.signal_eos();
                }
            }
        }
        if self
            .audio_presenter
            .as_ref()
            .is_some_and(|worker| worker.handle.is_finished())
        {
            let worker = self.audio_presenter.take().unwrap();
            match worker.handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(PlaybackError::Cancelled)) => {}
                Ok(Err(error)) => self.record_error(format!("audio output failed: {error}")),
                Err(_) => self.record_error("the audio presenter panicked"),
            }
        }
        if self
            .video_presenter
            .as_ref()
            .is_some_and(|worker| worker.handle.is_finished())
        {
            let worker = self.video_presenter.take().unwrap();
            match worker.handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(PlaybackEngineError::Cancelled)) => {}
                Ok(Err(error)) => self.record_error(format!("video presentation failed: {error}")),
                Err(_) => self.record_error("the video presenter panicked"),
            }
        }
    }

    fn all_finished(&self) -> bool {
        self.audio_decoder.is_none()
            && self.video_decoder.is_none()
            && self.audio_presenter.is_none()
            && self.video_presenter.is_none()
    }

    /// Mark end of stream once every worker of a run has returned.
    fn check_end_of_stream(&mut self) {
        if !self.run_started || !self.all_finished() {
            return;
        }
        self.run_started = false;
        self.shared.status.lock().unwrap().running = false;
        let mut clock = self.shared.clock.lock().unwrap();
        if clock.state() == PlaybackState::Playing {
            clock.mark_end_of_stream();
        }
    }

    fn answer_waiters(&mut self) {
        if !self.all_finished() || self.run_started || self.waiters.is_empty() {
            return;
        }
        let error = self.shared.status.lock().unwrap().error.clone();
        for waiter in self.waiters.drain(..) {
            let result = match &error {
                Some(message) => Err(PlaybackEngineError::Worker(message.clone())),
                None => Ok(()),
            };
            let _ = waiter.send(result);
        }
    }

    fn shutdown(&mut self) {
        self.cancel_run();
        self.reset_sinks();
        self.answer_waiters();
    }
}

/// Sleep until the clock reaches `target_ms`.
///
/// Re-reads the clock each step because it advances at the playback speed and
/// stops while paused; a cancelled wait returns at once.
fn wait_until(target_ms: f64, clock: &Mutex<PlaybackClock>, cancel: &Cancel) -> WaitOutcome {
    loop {
        if cancel.is_cancelled() {
            return WaitOutcome::Cancelled;
        }
        let (now, state) = {
            let clock = clock.lock().unwrap();
            (clock.position_ms(), clock.state())
        };
        match state {
            // A paused clock waits until playback resumes or the run is
            // cancelled; returning "reached" here would present or write one
            // more block while the transport is already paused.
            PlaybackState::Paused => {
                thread::sleep(PACING_STEP);
                continue;
            }
            PlaybackState::Stopped | PlaybackState::EndOfStream => {
                return WaitOutcome::Cancelled;
            }
            PlaybackState::Playing => {}
        }
        let remaining = target_ms - now;
        if remaining <= 0.0 {
            return WaitOutcome::Reached;
        }
        let step = PACING_STEP.min(Duration::from_millis(remaining.ceil() as u64));
        thread::sleep(step);
    }
}

enum WaitOutcome {
    Reached,
    Cancelled,
}

/// Pull PCM from the queue and write it to the sink at the clock's pace.
fn audio_present_loop(
    queue: Arc<PcmQueue>,
    sink: Arc<dyn AudioSink>,
    clock: Arc<Mutex<PlaybackClock>>,
    cancel: Cancel,
    start_ms: f64,
    sample_rate: u32,
) -> Result<(), PlaybackError> {
    let generation = queue.generation();
    let sample_rate = sample_rate.max(1);
    let mut buffer = vec![0.0f32; AUDIO_BLOCK_SAMPLES];
    let mut written_samples: u64 = 0;
    // Primed once the first block is popped: that is when decoder startup
    // latency is known and the clock can be pulled back to the run start.
    let mut primed = false;
    loop {
        if cancel.is_cancelled() {
            return Err(PlaybackError::Cancelled);
        }
        match clock.lock().unwrap().state() {
            PlaybackState::Paused => {
                thread::sleep(PACING_STEP);
                continue;
            }
            PlaybackState::Stopped | PlaybackState::EndOfStream => break,
            PlaybackState::Playing => {}
        }
        match queue.pop(&mut buffer, Some(&cancel), generation) {
            Ok(0) => {
                if queue.is_eos() {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
            Ok(read) => {
                // On the first block of a run, pull the clock back to the run
                // start when slow decoder startup left it past the beginning.
                if !primed {
                    let _ = clock
                        .lock()
                        .unwrap()
                        .align_run_start(start_ms, LATE_FRAME_DROP_MS);
                    primed = true;
                }
                // Pace by where the block starts in the media, not by where
                // the device happens to be: a real sink blocks on its own and
                // the clock then already covers the wait.
                let block_start_ms =
                    start_ms + written_samples as f64 * 1000.0 / sample_rate as f64;
                if matches!(
                    wait_until(block_start_ms, &clock, &cancel),
                    WaitOutcome::Cancelled
                ) {
                    return Err(PlaybackError::Cancelled);
                }
                let mut offset = 0;
                while offset < read {
                    if cancel.is_cancelled() {
                        return Err(PlaybackError::Cancelled);
                    }
                    match sink.write(&buffer[offset..read]) {
                        Ok(0) => thread::sleep(Duration::from_millis(1)),
                        Ok(count) => offset += count,
                        Err(error) => return Err(error),
                    }
                }
                written_samples += read as u64;
            }
            Err(PlaybackError::EndOfStream) => break,
            Err(PlaybackError::Cancelled) => return Err(PlaybackError::Cancelled),
            Err(error) => return Err(error),
        }
    }
    sink.flush(Some(&cancel))
}

/// Pull frames from the queue and present each at its timestamp.
fn video_present_loop(
    queue: Arc<FrameQueue>,
    sink: Arc<dyn VideoSink>,
    clock: Arc<Mutex<PlaybackClock>>,
    cancel: Cancel,
    start_ms: f64,
) -> Result<(), PlaybackEngineError> {
    let generation = queue.generation();
    // Primed once the first frame is popped: that is when decoder startup
    // latency is known and the clock can be pulled back to the run start.
    let mut primed = false;
    loop {
        if cancel.is_cancelled() {
            return Err(PlaybackEngineError::Cancelled);
        }
        match clock.lock().unwrap().state() {
            PlaybackState::Paused => {
                thread::sleep(PACING_STEP);
                continue;
            }
            PlaybackState::Stopped | PlaybackState::EndOfStream => break,
            PlaybackState::Playing => {}
        }
        match queue.pop(Some(&cancel), generation) {
            Ok(frame) => {
                // On the first frame of a run, pull the clock back to the run
                // start when slow decoder startup left it past the beginning,
                // so the opening of the media is shown instead of skipped.
                if !primed {
                    let _ = clock
                        .lock()
                        .unwrap()
                        .align_run_start(start_ms, LATE_FRAME_DROP_MS);
                    primed = true;
                }
                let now = clock.lock().unwrap().position_ms();
                if frame.pts_ms > now {
                    match wait_until(frame.pts_ms, &clock, &cancel) {
                        WaitOutcome::Reached => {}
                        WaitOutcome::Cancelled => return Err(PlaybackEngineError::Cancelled),
                    }
                } else if now - frame.pts_ms > LATE_FRAME_DROP_MS {
                    // The display is behind; this frame can no longer be shown
                    // at the right moment, so it is dropped to catch up.
                    continue;
                }
                sink.present(frame).map_err(PlaybackEngineError::Video)?;
            }
            Err(VideoSinkError::EndOfStream) => break,
            Err(VideoSinkError::Cancelled) => return Err(PlaybackEngineError::Cancelled),
            Err(error) => return Err(PlaybackEngineError::Video(error)),
        }
    }
    sink.flush(Some(&cancel))
        .map_err(PlaybackEngineError::Video)
}

#[cfg(test)]
mod tests {
    use super::*;
    use audio_engine::playback::FakeAudioSink;
    use std::process::{Command, Stdio};
    use std::time::Instant;
    use video_engine::playback::{DecodedFrame, FakeVideoSink};

    fn frame(pts_ms: f64, generation: u64) -> DecodedFrame {
        DecodedFrame::new(pts_ms, 4, 4, vec![0u8; 4 * 4 * 4], generation)
    }

    #[test]
    fn transport_commands_only_move_the_clock_when_no_media_is_set() {
        let engine = PlaybackEngine::new(Some(10_000.0));
        assert_eq!(engine.state(), PlaybackState::Stopped);

        engine.play().unwrap();
        assert_eq!(engine.state(), PlaybackState::Playing);

        engine.seek(5_000.0).unwrap();
        assert!((engine.position_ms() - 5_000.0).abs() < 1.0);

        engine.pause().unwrap();
        assert_eq!(engine.state(), PlaybackState::Paused);
        let paused_at = engine.position_ms();
        thread::sleep(Duration::from_millis(20));
        assert!(
            (engine.position_ms() - paused_at).abs() < 1.0,
            "a paused clock does not move"
        );

        engine.stop().unwrap();
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position_ms(), 0.0);
    }

    #[test]
    fn a_zero_duration_is_treated_as_unknown_rather_than_clamping_to_zero() {
        let engine = PlaybackEngine::new(Some(0.0));
        assert_eq!(engine.duration_ms(), None);
        engine.play().unwrap();
        thread::sleep(Duration::from_millis(10));
        assert!(engine.position_ms() > 0.0, "the clock advances");
        engine.stop().unwrap();
    }

    #[test]
    fn the_audio_presenter_drains_the_queue_into_the_sink() {
        let queue = Arc::new(PcmQueue::new(1_000, 8_000));
        let generation = queue.generation();
        queue.try_push(&[0.5; 400], generation).unwrap();
        queue.signal_eos();

        let sink = Arc::new(FakeAudioSink::new());
        let clock = Arc::new(Mutex::new(PlaybackClock::with_duration(10_000.0)));
        clock.lock().unwrap().play();

        audio_present_loop(
            Arc::clone(&queue),
            Arc::clone(&sink) as Arc<dyn AudioSink>,
            clock,
            Cancel::new(),
            0.0,
            8_000,
        )
        .expect("the presenter drains a finished queue");

        assert_eq!(sink.written_count(), 400);
        assert!(queue.is_empty());
    }

    #[test]
    fn the_audio_presenter_stops_when_cancelled_mid_queue() {
        let queue = Arc::new(PcmQueue::new(1_000, 8_000));
        let generation = queue.generation();
        queue.try_push(&[0.5; 400], generation).unwrap();

        let sink = Arc::new(FakeAudioSink::new());
        let clock = Arc::new(Mutex::new(PlaybackClock::with_duration(10_000.0)));
        clock.lock().unwrap().play();
        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        let worker_queue = Arc::clone(&queue);

        let handle = thread::spawn(move || {
            audio_present_loop(
                worker_queue,
                sink as Arc<dyn AudioSink>,
                clock,
                worker_cancel,
                0.0,
                8_000,
            )
        });
        thread::sleep(Duration::from_millis(20));
        cancel.cancel();

        let result = handle.join().expect("the presenter returns");
        assert!(matches!(result, Err(PlaybackError::Cancelled)));
    }

    #[test]
    fn the_video_presenter_presents_frames_in_timestamp_order() {
        let queue = Arc::new(FrameQueue::new(8));
        let generation = queue.generation();
        for pts in [0.0, 20.0, 40.0] {
            queue.try_push(frame(pts, generation), generation).unwrap();
        }
        queue.signal_eos();

        let sink = Arc::new(FakeVideoSink::new());
        let clock = Arc::new(Mutex::new(PlaybackClock::with_duration(10_000.0)));
        clock.lock().unwrap().play();

        video_present_loop(
            queue,
            Arc::clone(&sink) as Arc<dyn VideoSink>,
            clock,
            Cancel::new(),
            0.0,
        )
        .expect("the presenter drains a finished queue");

        let presented = sink.presented_frames();
        assert_eq!(presented.len(), 3);
        assert!(
            presented
                .windows(2)
                .all(|pair| pair[0].pts_ms <= pair[1].pts_ms)
        );
    }

    #[test]
    fn the_video_presenter_drops_frames_the_clock_has_left_behind() {
        let queue = Arc::new(FrameQueue::new(8));
        let generation = queue.generation();
        for pts in [0.0, 10.0, 20.0] {
            queue.try_push(frame(pts, generation), generation).unwrap();
        }
        queue.signal_eos();

        let sink = Arc::new(FakeVideoSink::new());
        let clock = Arc::new(Mutex::new(PlaybackClock::with_duration(10_000.0)));
        {
            let mut clock = clock.lock().unwrap();
            clock.play();
            clock.seek(9_000.0);
        }

        video_present_loop(
            queue,
            Arc::clone(&sink) as Arc<dyn VideoSink>,
            clock,
            Cancel::new(),
            9000.0,
        )
        .expect("the presenter drains a finished queue");

        assert_eq!(
            sink.presented_count(),
            0,
            "frames seconds behind the clock are dropped, not shown late"
        );
    }

    #[test]
    fn a_pause_freezes_presentation_and_a_resume_continues_it() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "pause transport test: ffmpeg/ffprobe are not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let Some(clip) = make_clip(directory.path()) else {
            test_support::external_tool_unavailable(
                "pause transport test: this build cannot encode mpeg4",
            );
            return;
        };

        let mut engine = PlaybackEngine::new(Some(1_000.0));
        let sink = Arc::new(FakeVideoSink::new());
        engine.set_video_sink(Arc::clone(&sink) as Arc<dyn VideoSink>);
        engine.set_media(&clip, 80, PLAYBACK_SAMPLE_RATE);
        engine.play().unwrap();

        let started = Instant::now();
        while sink.presented_count() < 2 && started.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(sink.presented_count() >= 2, "frames arrive while playing");

        engine.pause().unwrap();
        assert_eq!(engine.state(), PlaybackState::Paused);
        let paused_at = engine.position_ms();
        // `pause` freezes the clock before the supervisor cancels and joins
        // the workers; wait for that to finish so a frame already being
        // presented can land before the count is sampled.
        let settling = Instant::now();
        while engine.is_running() && settling.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!engine.is_running(), "a pause stops the workers");
        let after_pause = sink.presented_count();
        thread::sleep(Duration::from_millis(120));
        assert_eq!(
            sink.presented_count(),
            after_pause,
            "a pause stops the presenter"
        );
        assert!(
            (engine.position_ms() - paused_at).abs() < 1.0,
            "a pause freezes the clock"
        );

        engine.play().unwrap();
        let resumed_at = Instant::now();
        while sink.presented_count() <= after_pause
            && resumed_at.elapsed() < Duration::from_secs(10)
        {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(
            sink.presented_count() > after_pause,
            "a resume continues presentation"
        );
        engine.stop().unwrap();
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

    fn make_clip(directory: &Path) -> Option<PathBuf> {
        let path = directory.join("seek.avi");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=160x120:rate=10:duration=1",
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
    fn a_seek_while_playing_restarts_the_video_at_the_new_position() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "seek transport test: ffmpeg/ffprobe are not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let Some(clip) = make_clip(directory.path()) else {
            test_support::external_tool_unavailable(
                "seek transport test: this build cannot encode mpeg4",
            );
            return;
        };

        let mut engine = PlaybackEngine::new(Some(1_000.0));
        let sink = Arc::new(FakeVideoSink::new());
        engine.set_video_sink(Arc::clone(&sink) as Arc<dyn VideoSink>);
        engine.set_media(&clip, 80, PLAYBACK_SAMPLE_RATE);
        engine.play().unwrap();

        let started = Instant::now();
        while sink.presented_count() == 0 && started.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(sink.presented_count() > 0, "the first run presents");

        engine.seek(600.0).unwrap();
        let sought = Instant::now();
        let restarted = loop {
            let frames = sink.presented_frames();
            if frames.iter().any(|frame| frame.pts_ms >= 600.0) {
                break true;
            }
            if sought.elapsed() > Duration::from_secs(10) {
                break false;
            }
            thread::sleep(Duration::from_millis(5));
        };
        engine.stop().unwrap();
        assert!(
            restarted,
            "the restarted decoder presents frames from the seek position: {:?}",
            sink.presented_frames()
                .iter()
                .map(|frame| frame.pts_ms)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_short_clip_ends_with_the_end_of_stream_state() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "end of stream test: ffmpeg/ffprobe are not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let Some(clip) = make_clip(directory.path()) else {
            test_support::external_tool_unavailable(
                "end of stream test: this build cannot encode mpeg4",
            );
            return;
        };

        let mut engine = PlaybackEngine::new(Some(1_000.0));
        engine.set_video_sink(Arc::new(FakeVideoSink::new()) as Arc<dyn VideoSink>);
        engine.set_media(&clip, 80, PLAYBACK_SAMPLE_RATE);
        engine.play().unwrap();

        let started = Instant::now();
        while engine.state() != PlaybackState::EndOfStream
            && started.elapsed() < Duration::from_secs(10)
        {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(engine.state(), PlaybackState::EndOfStream);
        assert!(engine.take_error().is_none(), "the clip plays cleanly");
    }
}
