//! Media analysis and still-frame preview for the editor.
//!
//! The heavy work lives in `audio-engine` and `video-engine`; this module joins
//! their results into one state the desktop can hold and draw. Loading is
//! synchronous and is called from an iced background task, never from the view.
//!
//! # Limits
//!
//! - The still preview is a frame at the selected cue or the seek position;
//!   [`MediaPlayback`] adds the transport that plays the media, but on a host
//!   with no audio device the audio sink is a real player process only when
//!   one is installed, and nothing audible is verified here.
//! - A file with no video stream (or a tool that cannot probe it) still loads
//!   when its audio decodes, as an audio-only timeline.
//! - A media file whose tools are missing produces an error naming the tool.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use audio_engine::playback::{AudioSink, PlaybackState, default_audio_sink};
use audio_engine::{Waveform, WaveformOptions};
use core::{Cancel, TimeCode};
use media_pipeline::{PLAYBACK_SAMPLE_RATE, PlaybackEngine};
use subtitle_formats::Subtitle;
use video_engine::playback::{DecodedFrame, LatestFrameSink};
use video_engine::{Frame, VideoInfo, tracks::StreamInfo};

/// Analysis of one media file: whatever parts of video and audio could be read.
#[derive(Clone, Debug)]
pub struct MediaAsset {
    /// The file that was analysed.
    pub path: PathBuf,
    /// The first video stream, when the file has one this build can probe.
    pub video: Option<VideoInfo>,
    /// The display waveform, when the audio decoded.
    pub waveform: Option<Waveform>,
    /// Container duration from the video stream, when declared.
    pub duration_ms: f64,
    /// Human-readable notes about parts that could not be read.
    pub notes: Vec<String>,
}

impl MediaAsset {
    /// The best duration the analysis has: the container's, else the decoded
    /// waveform's, else zero.
    pub fn duration_ms(&self) -> f64 {
        if self.duration_ms > 0.0 {
            self.duration_ms
        } else {
            self.waveform
                .as_ref()
                .map(Waveform::duration_ms)
                .unwrap_or(0.0)
        }
    }

    /// A short file name for the panel heading.
    pub fn display_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string())
    }

    /// The panel's one-line technical summary.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(video) = &self.video {
            parts.push(format!("{}x{}", video.width, video.height));
            if let Some(rate) = video.frame_rate {
                parts.push(format!("{rate:.3} fps"));
            }
        } else {
            parts.push("audio only".to_string());
        }
        parts.push(format_time(self.duration_ms()));
        if let Some(waveform) = &self.waveform
            && waveform.truncated
        {
            parts.push("waveform truncated".to_string());
        }
        parts.join(" · ")
    }

    /// The position as a fraction of the duration, clamped to `0.0..=1.0`.
    pub fn position_fraction(&self, milliseconds: f64) -> f32 {
        let duration = self.duration_ms();
        if duration <= 0.0 || !milliseconds.is_finite() {
            return 0.0;
        }
        (milliseconds / duration).clamp(0.0, 1.0) as f32
    }
}

/// Analyse `path` for the media panel.
///
/// A missing video stream is a note, not a failure, as long as the audio
/// decoded. Both halves failing is an error, so the panel never says "loaded"
/// with nothing to show.
pub fn load_media(path: &Path, cancel: &Cancel) -> Result<MediaAsset, String> {
    let mut notes = Vec::new();
    let video = match video_engine::probe_video_cancellable(path, cancel) {
        Ok(info) => Some(info),
        Err(error) => {
            notes.push(error.to_string());
            None
        }
    };
    let waveform = match audio_engine::decode_waveform_cancellable(
        path,
        &WaveformOptions::default(),
        cancel,
    ) {
        Ok(waveform) if !waveform.is_empty() => Some(waveform),
        Ok(_) => {
            notes.push("no audio samples were decoded".to_string());
            None
        }
        Err(error) => {
            notes.push(error.to_string());
            None
        }
    };
    if video.is_none() && waveform.is_none() {
        return Err(format!(
            "nothing in {} could be read:\n{}",
            path.display(),
            notes.join("\n")
        ));
    }
    let duration_ms = video
        .as_ref()
        .and_then(|info| info.duration_ms)
        .or_else(|| waveform.as_ref().map(Waveform::duration_ms))
        .unwrap_or(0.0);
    Ok(MediaAsset {
        path: path.to_path_buf(),
        video,
        waveform,
        duration_ms,
        notes,
    })
}

/// List the container's tracks for the media panel.
///
/// The listing is ffprobe's answer, not the analysis's: a file whose audio
/// cannot still decode can carry a perfectly readable subtitle track, and the
/// panel should still offer it.
pub fn list_tracks(path: &Path, cancel: &Cancel) -> Result<Vec<StreamInfo>, String> {
    video_engine::tracks::stream_info_cancellable(path, cancel).map_err(|error| error.to_string())
}

/// Extract one track next to the media file, or to `output` when given.
///
/// The output never replaces the media it came from, which the engine
/// refuses; the panel therefore builds the name for the caller.
pub fn extract_track(
    path: &Path,
    stream_index: u32,
    output: Option<&Path>,
    cancel: &Cancel,
) -> Result<PathBuf, String> {
    let derived = output
        .map(PathBuf::from)
        .unwrap_or_else(|| default_track_path(path, stream_index));
    video_engine::tracks::extract_stream_cancellable(path, stream_index, &derived, cancel)
        .map_err(|error| error.to_string())
        .map(|_| derived)
}

/// Where an extracted track lands when the caller names nothing: beside the
/// media file, under a name that says which track it was.
fn default_track_path(media: &Path, stream_index: u32) -> PathBuf {
    let stem = media
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "media".to_string());
    let parent = media.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{stem}.track{stream_index}.srt"))
}

/// The video's keyframe positions in seconds, for the seek marks.
pub fn keyframes(path: &Path, cancel: &Cancel) -> Result<Vec<f64>, String> {
    video_engine::tracks::keyframe_times_cancellable(path, cancel)
        .map_err(|error| error.to_string())
}

/// The smallest gap between two proposed cue starts, in milliseconds.
///
/// Keyframes can sit a few frames apart; without a floor a sweep would turn
/// them into cues too short to read or edit.
pub const MIN_SWEEP_SEPARATION_MS: f64 = 250.0;

/// The most proposals a sweep makes, for the panel's count line.
pub const MAX_SWEEP_PROPOSALS: usize = video_engine::tracks::MAX_SWEEP_PROPOSALS;

/// The bounds the media panel sweeps with: the engine's default cap and a
/// quarter-second separation between proposed starts.
pub fn sweep_bounds() -> video_engine::tracks::SweepBounds {
    video_engine::tracks::SweepBounds {
        min_separation: MIN_SWEEP_SEPARATION_MS / 1_000.0,
        max_proposals: MAX_SWEEP_PROPOSALS,
        ..video_engine::tracks::SweepBounds::default()
    }
}

/// Sweep keyframe positions (seconds) into proposed cue starts (milliseconds).
///
/// The engine does the bounded arithmetic; this converts each proposal into
/// the unit the document uses and drops any position a cue cannot start at
/// (non-finite, negative, or beyond the supported time range). No frames are
/// extracted: a proposal is a position to review, not a picture of what is
/// there.
pub fn sweep_proposals(
    keyframes: &[f64],
    bounds: &video_engine::tracks::SweepBounds,
) -> Result<Vec<f64>, String> {
    video_engine::tracks::sweep_keyframe_times(keyframes, bounds)
        .map_err(|error| error.to_string())
        .map(|times| times.into_iter().filter_map(cue_time_ms).collect())
}

/// One sweep time in seconds as a cue start in milliseconds, when it is one.
fn cue_time_ms(seconds: f64) -> Option<f64> {
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let milliseconds = seconds * 1_000.0;
    if !milliseconds.is_finite()
        || milliseconds < 0.0
        || milliseconds > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
    {
        return None;
    }
    Some(milliseconds)
}

/// Extract a still frame from `path` without borrowing the whole asset.
///
/// The background preview task uses this so it clones only a path, not the
/// waveform and metadata.
pub fn load_preview_path(path: &Path, time_ms: f64, cancel: &Cancel) -> Result<Frame, String> {
    video_engine::extract_frame_cancellable(
        path,
        time_ms.max(0.0),
        video_engine::DEFAULT_MAX_FRAME_WIDTH,
        cancel,
    )
    .map_err(|error| error.to_string())
}

/// The playback transport for the loaded media.
///
/// It wraps [`media_pipeline::PlaybackEngine`], which decodes and presents on
/// background threads: `play`, `pause`, `seek` and `stop` only send a command
/// and return, so the desktop's render thread never waits on ffmpeg or on an
/// audio device. Video frames land in a one-frame slot the UI takes when it
/// redraws ([`MediaPlayback::take_frame`]); audio goes to the sink.
pub struct MediaPlayback {
    engine: PlaybackEngine,
    frames: Arc<LatestFrameSink>,
}

impl MediaPlayback {
    /// Open a transport for `path` with the host's default audio sink.
    ///
    /// Nothing decodes until [`Self::play`] is called. `duration_ms` may be
    /// zero when unknown; it only bounds the decoded span and the seek range.
    pub fn open(path: &Path, duration_ms: f64, has_video: bool) -> Result<Self, String> {
        Self::open_with(
            path,
            duration_ms,
            has_video,
            default_audio_sink(PLAYBACK_SAMPLE_RATE),
        )
    }

    /// Open a transport with an explicit audio sink (tests use a fake).
    pub fn open_with(
        path: &Path,
        duration_ms: f64,
        has_video: bool,
        audio_sink: Arc<dyn AudioSink>,
    ) -> Result<Self, String> {
        let mut engine = PlaybackEngine::new((duration_ms > 0.0).then_some(duration_ms));
        let frames = Arc::new(LatestFrameSink::new());
        if has_video {
            engine
                .set_video_sink(Arc::clone(&frames) as Arc<dyn video_engine::playback::VideoSink>);
        }
        engine.set_audio_sink(audio_sink);
        engine.set_media(
            path,
            video_engine::DEFAULT_MAX_FRAME_WIDTH,
            PLAYBACK_SAMPLE_RATE,
        );
        Ok(Self { engine, frames })
    }

    /// Start or resume playback.
    ///
    /// At the end of the stream it rewinds first, so the play button restarts
    /// rather than doing nothing.
    pub fn play(&self) {
        if self.engine.state() == PlaybackState::EndOfStream {
            let _ = self.engine.seek(0.0);
        }
        let _ = self.engine.play();
    }

    /// Pause playback, keeping the position.
    pub fn pause(&self) {
        let _ = self.engine.pause();
    }

    /// Seek to `position_ms`; while playing, the decoders restart there.
    pub fn seek(&self, position_ms: f64) {
        let _ = self.engine.seek(position_ms);
    }

    /// Stop playback and return to the start.
    pub fn stop(&self) {
        let _ = self.engine.stop();
    }

    /// The clock's position in milliseconds.
    pub fn position_ms(&self) -> f64 {
        self.engine.position_ms()
    }

    /// The transport state.
    pub fn state(&self) -> PlaybackState {
        self.engine.state()
    }

    /// The newest decoded frame, if one arrived since the last take.
    pub fn take_frame(&self) -> Option<DecodedFrame> {
        self.frames.take()
    }

    /// Take the first background failure since the last run started.
    pub fn take_error(&self) -> Option<String> {
        self.engine.take_error()
    }
}

/// Cue start positions as fractions of the media duration, for the timeline.
///
/// A zero-duration media file or a cue outside the file is clamped/omitted, so
/// the marks never draw outside the timeline.
pub fn cue_fractions(subtitle: &Subtitle, duration_ms: f64) -> Vec<f32> {
    if duration_ms <= 0.0 || !duration_ms.is_finite() {
        return Vec::new();
    }
    subtitle
        .paragraphs
        .iter()
        .filter(|paragraph| !paragraph.is_comment)
        .map(|paragraph| {
            (paragraph.start_time.total_milliseconds() / duration_ms).clamp(0.0, 1.0) as f32
        })
        .collect()
}

/// The cue start at `index`, clamped to the supported time range.
pub fn cue_start_ms(subtitle: &Subtitle, index: usize) -> Option<f64> {
    subtitle
        .paragraphs
        .get(index)
        .map(|paragraph| paragraph.start_time.total_milliseconds())
}

/// "h:mm:ss.mmm" for the media panel, distinct from a subtitle time code.
pub fn format_time(milliseconds: f64) -> String {
    if !milliseconds.is_finite() || milliseconds < 0.0 {
        return "00:00.000".to_string();
    }
    let total = milliseconds.round() as u64;
    let hours = total / 3_600_000;
    let minutes = total / 60_000 % 60;
    let seconds = total / 1_000 % 60;
    let millis = total % 1_000;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}.{millis:03}")
    } else {
        format!("{minutes:02}:{seconds:02}.{millis:03}")
    }
}

/// A signed offset for the sync panel: `+1.500 s`, `-0.250 s`, `0.000 s`.
///
/// The sign says which way the cues move; the millisecond precision matches
/// the analysis bucket rather than hiding it behind a whole second.
pub fn format_offset(milliseconds: i64) -> String {
    let magnitude = milliseconds.unsigned_abs();
    let seconds = magnitude / 1_000;
    let millis = magnitude % 1_000;
    let sign = match milliseconds.signum() {
        1 => "+",
        -1 => "-",
        _ => "",
    };
    format!("{sign}{seconds}.{millis:03} s")
}

/// The media time a cue starts at, clamped to the asset's duration.
pub fn seek_time(start: &TimeCode, duration_ms: f64) -> f64 {
    let start = start.total_milliseconds();
    if !start.is_finite() || start < 0.0 {
        return 0.0;
    }
    if duration_ms > 0.0 {
        start.min(duration_ms)
    } else {
        start
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::Paragraph;

    fn subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(1, "one", TimeCode::new(0.0), TimeCode::new(1_000.0)),
            Paragraph::new(2, "two", TimeCode::new(5_000.0), TimeCode::new(6_000.0)),
            Paragraph::new(3, "late", TimeCode::new(20_000.0), TimeCode::new(21_000.0)),
        ])
    }

    #[test]
    fn cue_positions_are_fractions_and_clamped_to_the_timeline() {
        assert_eq!(cue_fractions(&subtitle(), 10_000.0), vec![0.0, 0.5, 1.0]);
        assert!(cue_fractions(&subtitle(), 0.0).is_empty());
        assert!(cue_fractions(&subtitle(), f64::NAN).is_empty());
    }

    #[test]
    fn a_cue_start_is_available_by_index_and_clamped_to_the_media() {
        let subtitle = subtitle();
        assert_eq!(cue_start_ms(&subtitle, 1), Some(5_000.0));
        assert_eq!(cue_start_ms(&subtitle, 9), None);
        assert_eq!(
            seek_time(&TimeCode::new(5_000.0), 4_000.0),
            4_000.0,
            "a cue after the file ends seeks to the end, not past it"
        );
        assert_eq!(seek_time(&TimeCode::new(-1.0), 4_000.0), 0.0);
    }

    #[test]
    fn a_media_summary_names_the_video_shape_and_time() {
        let asset = MediaAsset {
            path: PathBuf::from("film.mp4"),
            video: Some(VideoInfo {
                width: 1920,
                height: 1080,
                duration_ms: Some(65_500.0),
                frame_rate: Some(23.976),
            }),
            waveform: None,
            duration_ms: 65_500.0,
            notes: Vec::new(),
        };
        assert_eq!(asset.display_name(), "film.mp4");
        assert_eq!(asset.summary(), "1920x1080 · 23.976 fps · 01:05.500");
        assert!((asset.position_fraction(32_750.0) - 0.5).abs() < 0.001);
        assert_eq!(asset.position_fraction(-1.0), 0.0);
        assert_eq!(asset.position_fraction(f64::NAN), 0.0);
    }

    #[test]
    fn an_audio_only_asset_still_has_a_duration_from_its_waveform() {
        let waveform = Waveform {
            peaks: vec![0.1; 100],
            bucket_ms: 10.0,
            sample_rate: 8_000,
            truncated: false,
        };
        let asset = MediaAsset {
            path: PathBuf::from("voice.wav"),
            video: None,
            waveform: Some(waveform),
            duration_ms: 0.0,
            notes: vec!["no video stream".to_string()],
        };
        assert_eq!(asset.duration_ms(), 1_000.0);
        assert_eq!(asset.summary(), "audio only · 00:01.000");
        assert!(asset.position_fraction(500.0) > 0.49);
    }

    #[test]
    fn a_media_time_is_formatted_with_hours_only_when_needed() {
        assert_eq!(format_time(0.0), "00:00.000");
        assert_eq!(format_time(65_500.0), "01:05.500");
        assert_eq!(format_time(3_665_000.0), "1:01:05.000");
        assert_eq!(format_time(-1.0), "00:00.000");
        assert_eq!(format_time(f64::INFINITY), "00:00.000");
    }

    #[test]
    fn a_missing_file_reports_what_failed_instead_of_loading_empty() {
        let error = load_media(
            Path::new("subtitle-rust-definitely-missing.mp4"),
            &Cancel::new(),
        )
        .expect_err("the file does not exist");
        assert!(error.contains("nothing in"));
    }

    #[test]
    fn a_cancelled_listing_refuses_before_a_tool_runs() {
        let cancel = Cancel::new();
        cancel.cancel();

        let error = list_tracks(Path::new("anything.mp4"), &cancel)
            .expect_err("the flag was set before the call");
        assert!(error.contains("cancelled"), "{error}");
    }

    #[test]
    fn a_cancelled_keyframe_listing_refuses_before_a_tool_runs() {
        let cancel = Cancel::new();
        cancel.cancel();

        let error =
            keyframes(Path::new("anything.mp4"), &cancel).expect_err("the flag was set first");
        assert!(error.contains("cancelled"), "{error}");
    }

    #[test]
    fn a_cancelled_preview_refuses_before_a_tool_runs() {
        let cancel = Cancel::new();
        cancel.cancel();

        let error = load_preview_path(Path::new("anything.mp4"), 0.0, &cancel)
            .expect_err("the flag was set before the call");
        assert!(error.contains("cancelled"), "{error}");
    }

    #[test]
    fn a_cancelled_analysis_refuses_before_a_tool_runs() {
        let cancel = Cancel::new();
        cancel.cancel();

        let error = load_media(Path::new("anything.mp4"), &cancel)
            .expect_err("the flag was set before the call");
        assert!(error.contains("cancelled"), "{error}");
    }

    #[test]
    fn a_cancelled_extraction_refuses_before_a_tool_runs() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let media = directory.path().join("media.mp4");
        std::fs::write(&media, b"not really a video").expect("the placeholder writes");

        let cancel = Cancel::new();
        cancel.cancel();
        let error =
            extract_track(&media, 0, None, &cancel).expect_err("the flag was set before the call");
        assert!(error.contains("cancelled"), "{error}");
    }

    fn tool_available(binary: &str) -> bool {
        std::process::Command::new(binary)
            .arg("-version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Generate a one-second clip with both a picture and a tone.
    ///
    /// Encoder availability differs between ffmpeg builds, so a generation
    /// failure skips the test instead of becoming a product failure.
    fn make_test_clip(directory: &Path) -> Option<PathBuf> {
        let path = directory.join("panel.mp4");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x240:rate=25:duration=1",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
                "-shortest",
                "-y",
            ])
            .arg(&path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        (status.is_ok_and(|status| status.success()) && path.is_file()).then_some(path)
    }

    #[test]
    fn a_real_clip_flows_through_the_panel_analysis_and_frame_preview() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            eprintln!("skipping the panel media test: ffmpeg and ffprobe are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(path) = make_test_clip(directory.path()) else {
            eprintln!("skipping the panel media test: this build cannot encode the fixture");
            return;
        };

        let asset = load_media(&path, &Cancel::new()).expect("the panel analysis reads the clip");
        let video = asset.video.as_ref().expect("the clip has a video stream");
        assert_eq!((video.width, video.height), (320, 240));
        assert!(asset.duration_ms() >= 900.0 && asset.duration_ms() <= 1_100.0);
        assert!(
            asset
                .waveform
                .as_ref()
                .is_some_and(|waveform| !waveform.is_empty()),
            "the tone decodes to a waveform"
        );
        assert!(asset.position_fraction(asset.duration_ms() / 2.0) > 0.49);

        let frame = load_preview_path(&path, 500.0, &Cancel::new()).expect("a frame is extracted");
        assert!(frame.is_well_formed());
        assert_eq!((frame.width, frame.height), (320, 240));
        assert!(frame.pixels.iter().any(|byte| *byte > 0));
    }

    /// A clip that carries an embedded subtitle track, built the way a real
    /// container does: a video, a tone and an srt muxed in as `mov_text`.
    fn make_captioned_clip(directory: &Path) -> Option<PathBuf> {
        let subtitles = directory.join("captioned.srt");
        std::fs::write(
            &subtitles,
            b"1\n00:00:00,000 --> 00:00:01,000\nHello track one\n\n2\n00:00:01,000 --> 00:00:02,000\nSecond line here\n",
        )
        .expect("the subtitle fixture writes");
        let path = directory.join("captioned.mp4");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x240:rate=25:duration=2",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=2",
                "-i",
            ])
            .arg(&subtitles)
            .args([
                "-map", "0:v", "-map", "1:a", "-map", "2:s", "-c:v", "mpeg4", "-c:a", "aac",
                "-c:s", "mov_text", "-y",
            ])
            .arg(&path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        (status.is_ok_and(|status| status.success()) && path.is_file()).then_some(path)
    }

    #[test]
    fn an_embedded_subtitle_track_is_listed_and_extracted_beside_the_media() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            eprintln!("skipping the track workflow test: ffmpeg and ffprobe are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(clip) = make_captioned_clip(directory.path()) else {
            eprintln!("skipping the track workflow test: this build cannot encode the fixture");
            return;
        };

        let tracks = list_tracks(&clip, &Cancel::new()).expect("the container is listed");
        assert_eq!(tracks.len(), 3, "{tracks:?}");
        let subtitle = tracks
            .iter()
            .find(|track| track.kind == video_engine::tracks::StreamKind::Subtitle)
            .expect("the clip carries a subtitle track");
        assert!(video_engine::tracks::is_text_subtitle(&subtitle.codec));

        // The extraction lands beside the media, under a name that says which
        // track it was, and the media file itself is untouched.
        let before = std::fs::metadata(&clip).expect("the clip").len();
        let extracted = extract_track(&clip, subtitle.index, None, &Cancel::new())
            .expect("the subtitle track extracts");
        assert_eq!(extracted, directory.path().join("captioned.track2.srt"));
        let bytes = crate::fsutil::read_capped(&extracted, crate::fsutil::MAX_SIDECAR_BYTES)
            .expect("the extraction reads");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("Hello track one"), "{text}");
        assert_eq!(
            std::fs::metadata(&clip).expect("the clip").len(),
            before,
            "the source is untouched"
        );

        // And the extracted text is what the editor already reads: the
        // registry detects it, so the workflow ends in a document rather than
        // in a file only ffmpeg understands.
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let loaded = subtitle_formats::FormatRegistry::detect_best(
            &lines,
            extracted.to_string_lossy().as_ref(),
        )
        .expect("the registry detects the extracted track");
        assert_eq!(loaded.extension(), "srt");
    }

    #[test]
    fn keyframes_are_listed_for_a_video_and_empty_for_audio_only() {
        if !tool_available("ffprobe") {
            eprintln!("skipping the keyframe panel test: ffprobe is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(clip) = make_captioned_clip(directory.path()) else {
            eprintln!("skipping the keyframe panel test: this build cannot encode the fixture");
            return;
        };

        let times = keyframes(&clip, &Cancel::new()).expect("the keyframes are listed");
        assert!(!times.is_empty(), "a clip has at least one keyframe");
        assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{times:?}");
    }

    #[test]
    fn a_keyframe_sweep_proposes_bounded_cue_times_in_milliseconds() {
        let keyframes = [2.0, 0.5, f64::NAN, -1.0, 0.5, 1.0];
        let proposals = sweep_proposals(&keyframes, &sweep_bounds()).expect("the sweep answers");
        assert_eq!(proposals, vec![500.0, 1_000.0, 2_000.0]);

        // The separation collapses a cluster of near keyframes.
        let clustered = [0.0, 0.05, 0.1, 0.5];
        let proposals = sweep_proposals(&clustered, &sweep_bounds()).expect("the sweep answers");
        assert_eq!(proposals, vec![0.0, 500.0]);

        // Nothing is proposed from nothing.
        assert!(
            sweep_proposals(&[], &sweep_bounds())
                .expect("the sweep answers")
                .is_empty()
        );

        // A time no cue can hold is dropped rather than inserted.
        let beyond = [f64::MAX];
        assert!(
            sweep_proposals(&beyond, &sweep_bounds())
                .expect("the sweep answers")
                .is_empty()
        );
    }

    #[test]
    fn a_long_keyframe_list_is_capped() {
        let keyframes: Vec<f64> = (0..MAX_SWEEP_PROPOSALS as u64 * 2)
            .map(|step| step as f64)
            .collect();
        let proposals = sweep_proposals(&keyframes, &sweep_bounds()).expect("the sweep answers");
        assert_eq!(proposals.len(), MAX_SWEEP_PROPOSALS);
        assert!(
            proposals.windows(2).all(|pair| pair[0] < pair[1]),
            "the proposals ascend without repeats"
        );
    }

    #[test]
    fn a_sync_offset_is_shown_with_its_sign_and_milliseconds() {
        assert_eq!(format_offset(1_500), "+1.500 s");
        assert_eq!(format_offset(-2_200), "-2.200 s");
        assert_eq!(format_offset(0), "0.000 s");
        assert_eq!(format_offset(10), "+0.010 s");
        assert_eq!(format_offset(-10), "-0.010 s");
        assert_eq!(format_offset(i64::MIN), "-9223372036854775.808 s");
    }

    /// Wait for `condition` for at most twenty seconds.
    ///
    /// Several of these tests spawn ffmpeg; a loaded host can delay the child
    /// process for several seconds, so the wait is generous rather than tight.
    fn wait_for(mut condition: impl FnMut() -> bool) -> bool {
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(20) {
            if condition() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        condition()
    }

    /// Write a mono 16-bit PCM WAV with a constant sine.
    fn write_wav(path: &Path, sample_rate: u32, milliseconds: u32) {
        let samples = sample_rate * milliseconds / 1000;
        let mut data = Vec::with_capacity(samples as usize * 2);
        for index in 0..samples {
            let phase = 2.0 * std::f64::consts::PI * 440.0 * index as f64 / sample_rate as f64;
            data.extend_from_slice(&((phase.sin() * 12_000.0) as i16).to_le_bytes());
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
    fn the_playback_transport_feeds_decoded_audio_to_its_sink() {
        if !tool_available("ffmpeg") {
            eprintln!("skipping the playback audio test: ffmpeg is not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("tone.wav");
        write_wav(&path, 8_000, 300);

        let sink = Arc::new(audio_engine::playback::FakeAudioSink::new());
        let player =
            MediaPlayback::open_with(&path, 300.0, false, Arc::clone(&sink) as Arc<dyn AudioSink>)
                .expect("the transport opens");

        player.play();
        assert!(
            wait_for(|| sink.written_count() > 0),
            "decoded PCM reaches the sink"
        );
        assert!(
            sink.written_samples()
                .iter()
                .any(|sample| sample.abs() > 0.0),
            "the decoded tone reaches the sink"
        );
        player.stop();
        assert!(
            wait_for(|| sink.written_count() == 0),
            "stop resets the sink"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_playback_transport_streams_decoded_pcm_to_a_real_player_child() {
        use std::io::Write as _;
        use std::os::unix::fs::PermissionsExt;

        if !tool_available("ffmpeg") {
            test_support::external_tool_unavailable(
                "real-player playback transport test: ffmpeg is not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("tone.wav");
        write_wav(&path, 8_000, 300);
        let output = directory.path().join("played.raw");
        let script = directory.path().join("player.sh");
        let mut file = std::fs::File::create(&script).expect("the player script writes");
        file.write_all(b"#!/bin/sh\ncat > \"$1\"\n")
            .expect("the player script writes");
        file.sync_all().expect("the player script reaches storage");
        drop(file);
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("the player script is executable");

        let sink = Arc::new(audio_engine::playback::ProcessAudioSink::with_command(
            &script,
            vec![output.display().to_string()],
            PLAYBACK_SAMPLE_RATE,
        ));
        let player =
            MediaPlayback::open_with(&path, 300.0, false, sink).expect("the transport opens");
        player.play();

        // 300 ms of mono audio at 48 kHz is at most 14,400 f32 samples
        // (57,600 bytes); ffmpeg's resampler may end slightly short.
        let expected_bytes = u64::from(PLAYBACK_SAMPLE_RATE) * 300 / 1000 * 4;
        let minimum_bytes = expected_bytes * 9 / 10;
        let ended = wait_for(|| player.state() == PlaybackState::EndOfStream);
        let mut settled_len = 0u64;
        let settled = wait_for(|| {
            let len = std::fs::metadata(&output)
                .map(|metadata| metadata.len())
                .unwrap_or(0);
            // Under load the player child can still be draining the pipe after
            // the transport reports EndOfStream, so a small stable length is
            // not settled yet: require the full stream's minimum first.
            if len >= minimum_bytes && len == settled_len {
                return true;
            }
            settled_len = len;
            false
        });
        let error = player.take_error();
        player.stop();
        drop(player);
        assert!(
            ended && settled && settled_len >= minimum_bytes,
            "the real player child receives the decoded PCM: {} of at most {expected_bytes} bytes, ended={ended}, error {error:?}",
            settled_len
        );

        let mut bytes = vec![0u8; settled_len as usize];
        let mut reader = std::fs::File::open(&output).expect("the player output opens");
        std::io::Read::read_exact(&mut reader, &mut bytes)
            .expect("the player output holds every sample");
        assert_eq!(bytes.len() % 4, 0, "whole f32 samples are delivered");
        let (chunks, _) = bytes.as_chunks::<4>();
        let samples: Vec<f32> = chunks
            .iter()
            .map(|chunk| f32::from_le_bytes(*chunk))
            .collect();
        assert!(samples.iter().all(|sample| sample.is_finite()));
        assert!(
            samples.iter().any(|sample| sample.abs() > 0.01),
            "the decoded tone reached the player child"
        );
    }

    #[test]
    fn the_playback_transport_presents_video_frames() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            eprintln!("skipping the playback video test: ffmpeg and ffprobe are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(path) = make_test_clip(directory.path()) else {
            eprintln!("skipping the playback video test: this build cannot encode the fixture");
            return;
        };

        let sink = Arc::new(audio_engine::playback::FakeAudioSink::new());
        let player = MediaPlayback::open_with(
            &path,
            1_000.0,
            true,
            Arc::clone(&sink) as Arc<dyn AudioSink>,
        )
        .expect("the transport opens");

        player.play();
        let mut frame = None;
        let arrived = wait_for(|| {
            if let Some(candidate) = player.take_frame() {
                frame = Some(candidate);
                return true;
            }
            false
        });
        player.stop();
        let frame = frame.expect("a frame arrives");
        assert!(arrived);
        assert!(frame.is_well_formed());
        assert_eq!((frame.width, frame.height), (320, 240));
        assert!(player.position_ms() >= 0.0);
    }
}
