//! Container tracks: what a media file holds, and how to take one of them out.
//!
//! A single-file video routinely carries several tracks - a video stream, two
//! audio languages, an embedded subtitle - and a subtitle editor needs to know
//! what is in there before it can pick one. ffprobe answers that question in
//! one call; this module turns the answer into typed values and refuses the
//! shapes a caller cannot act on.
//!
//! Three operations live here, all over the same tool seam as the rest of the
//! crate:
//!
//! - [`stream_info`] lists every track with the facts that matter for picking
//!   one: its index, kind, codec, language and title, and - for audio and
//!   video - the shape that makes it usable.
//! - [`extract_stream`] takes one track out of the container into its own
//!   file. A text subtitle becomes a file the format registry can read; a
//!   bitmap subtitle is refused, because turning it into text is OCR and OCR
//!   is a different engine with a different error message.
//! - [`keyframe_times`] lists the video's keyframe positions, which is what a
//!   cut detector and a seek table want.
//!
//! Every command runs through `run_tool`, so the output is capped, the input
//! path cannot be split into arguments, and a missing binary is a typed
//! [`Error`](super::video_error::Error) rather than a panic.

use std::path::{Path, PathBuf};

use core::Cancel;

use super::video_error;
use super::{ToolOutput, run_tool};

/// The most ffprobe output this module buffers.
///
/// A stream listing is a few hundred bytes per track, and a keyframe list is
/// one line per keyframe: a feature film has a few thousand. 8 MiB is far
/// above both and bounds what a hostile file can make the tool print.
const MAX_TOOL_OUTPUT_BYTES: u64 = 8 * 1024 * 1024;

/// What one track carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamKind {
    /// Moving pictures.
    Video,
    /// Sound.
    Audio,
    /// Subtitles or captions, text or bitmap.
    Subtitle,
    /// Anything else the container holds: chapters-as-a-stream, data, fonts.
    Other,
}

impl StreamKind {
    /// The kind ffprobe's `codec_type` names, or `Other` for the rest.
    fn from_codec_type(codec_type: &str) -> Self {
        match codec_type {
            "video" => Self::Video,
            "audio" => Self::Audio,
            "subtitle" => Self::Subtitle,
            _ => Self::Other,
        }
    }

    /// The `-map` selector this kind answers to.
    pub fn map_letter(self) -> &'static str {
        match self {
            Self::Video => "v",
            Self::Audio => "a",
            Self::Subtitle => "s",
            Self::Other => "d",
        }
    }
}

impl std::fmt::Display for StreamKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Subtitle => "subtitles",
            Self::Other => "data",
        })
    }
}

/// One track in a container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    /// The stream index the container uses, which is what `-map` selects.
    pub index: u32,
    /// What the stream carries.
    pub kind: StreamKind,
    /// The codec name as ffprobe reports it, such as `h264` or `subrip`.
    pub codec: String,
    /// The language tag, when the file carries one that means something.
    ///
    /// A missing tag and the container's `und` (undetermined) are both
    /// `None`: there is no language to show a user.
    pub language: Option<String>,
    /// The track's title, when the container names it.
    pub title: Option<String>,
    /// Audio channel count.
    pub channels: Option<u32>,
    /// Frame width and height, for a video stream.
    pub width: Option<u32>,
    /// Frame height.
    pub height: Option<u32>,
    /// Whether the file marks this track as the one to play by default.
    pub is_default: bool,
}

impl StreamInfo {
    /// A short line naming the track, for a picker or a status bar.
    pub fn label(&self) -> String {
        let mut label = format!("#{} {} ({})", self.index, self.kind, self.codec);
        if let Some(language) = &self.language {
            label.push_str(&format!(" {language}"));
        }
        if let Some(title) = &self.title {
            label.push_str(&format!(" — {title}"));
        }
        label
    }
}

/// The n-th track of a kind, in container order, or `None`.
///
/// Selection returns the stream, not the position, so a caller that maps one
/// track out uses the index the container uses.
pub fn nth_track(streams: &[StreamInfo], kind: StreamKind, position: usize) -> Option<&StreamInfo> {
    streams
        .iter()
        .filter(|stream| stream.kind == kind)
        .nth(position)
}

/// Whether an extracted subtitle of this codec can be a text file.
///
/// A text subtitle is copied or transcoded; a bitmap subtitle is pixels, and
/// reading it as text is OCR. The distinction is the difference between a
/// one-second extract and a different engine.
pub fn is_text_subtitle(codec: &str) -> bool {
    matches!(
        codec,
        "subrip"
            | "srt"
            | "ass"
            | "ssa"
            | "mov_text"
            | "webvtt"
            | "vtt"
            | "text"
            | "ttml"
            | "sami"
            | "mpl2"
            | "pjs"
            | "realtext"
            | "stl"
            | "subviewer"
            | "subviewer1"
            | "vplayer"
            | "xsub"
    )
}

/// List every track the container holds.
pub fn stream_info(path: &Path) -> Result<Vec<StreamInfo>, video_error::Error> {
    stream_info_with(
        &super::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"),
        path,
        None,
    )
}

/// List every track under a cancellation flag.
pub fn stream_info_cancellable(
    path: &Path,
    cancel: &Cancel,
) -> Result<Vec<StreamInfo>, video_error::Error> {
    stream_info_with(
        &super::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"),
        path,
        Some(cancel),
    )
}

/// List tracks with an explicit ffprobe binary.
pub fn stream_info_with(
    ffprobe: &Path,
    path: &Path,
    cancel: Option<&Cancel>,
) -> Result<Vec<StreamInfo>, video_error::Error> {
    let output = run_tool(
        "ffprobe",
        ffprobe,
        "SUBTITLE_RUST_FFPROBE",
        &["-v", "error", "-show_streams", "-of", "json", "@input"],
        Some(path),
        MAX_TOOL_OUTPUT_BYTES,
        cancel,
    )?;
    if !output.success {
        return Err(decode_error("ffprobe", &output));
    }
    parse_streams(&String::from_utf8_lossy(&output.stdout))
}

/// Extract one track into its own file.
///
/// The output must not be the input: an extraction that overwrote the media
/// file it came from would lose the user's source, which is the same rule the
/// burn path enforces.
///
/// A text subtitle is written as text, converting the codec when the output
/// extension asks for a different one (an `mov_text` track extracted to
/// `.srt` is transcoded to SubRip). A bitmap subtitle is refused: turning it
/// into text is OCR, and pretending a copy is a transcript would put words in
/// the user's document that nothing has read.
pub fn extract_stream(
    input: &Path,
    stream_index: u32,
    output: &Path,
) -> Result<PathBuf, video_error::Error> {
    extract_stream_with(
        &super::tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        &super::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"),
        input,
        stream_index,
        output,
        None,
    )
}

/// Extract one track under a cancellation flag.
///
/// The flag covers the probe that names the track and the extraction itself.
pub fn extract_stream_cancellable(
    input: &Path,
    stream_index: u32,
    output: &Path,
    cancel: &Cancel,
) -> Result<PathBuf, video_error::Error> {
    extract_stream_with(
        &super::tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        &super::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"),
        input,
        stream_index,
        output,
        Some(cancel),
    )
}

/// Extract one track with explicit ffmpeg and ffprobe binaries.
pub fn extract_stream_with(
    ffmpeg: &Path,
    ffprobe: &Path,
    input: &Path,
    stream_index: u32,
    output: &Path,
    cancel: Option<&Cancel>,
) -> Result<PathBuf, video_error::Error> {
    if !input.is_file() {
        return Err(video_error::Error::Decode(format!(
            "the media file {} does not exist",
            input.display()
        )));
    }
    if same_file(input, output) {
        return Err(video_error::Error::Decode(
            "the extracted track must not replace the media it came from".to_string(),
        ));
    }
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
        && !parent.is_dir()
    {
        return Err(video_error::Error::Decode(format!(
            "the output directory {} does not exist",
            parent.display()
        )));
    }

    // A subtitle track is chosen deliberately: asking for a bitmap subtitle to
    // be a text file is the one request that cannot be answered by copying.
    let wants_subrip = output
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("srt"));
    let stream = stream_info_with(ffprobe, input, cancel)?
        .into_iter()
        .find(|stream| stream.index == stream_index)
        .ok_or_else(|| {
            video_error::Error::Decode(format!("the media file has no stream #{stream_index}"))
        })?;
    if stream.kind == StreamKind::Subtitle && !is_text_subtitle(&stream.codec) {
        return Err(video_error::Error::Decode(format!(
            "subtitle track #{} is {} (a bitmap subtitle): reading it as text is OCR, \
             which this engine does not do",
            stream_index, stream.codec
        )));
    }

    let mut arguments: Vec<String> = vec![
        "-nostdin".to_string(),
        "-v".to_string(),
        "error".to_string(),
        "-y".to_string(),
        "-i".to_string(),
    ];
    arguments.push(input.as_os_str().to_string_lossy().to_string());
    arguments.push("-map".to_string());
    arguments.push(format!("0:{stream_index}"));
    if wants_subrip {
        arguments.push("-c:s".to_string());
        arguments.push("srt".to_string());
    } else {
        arguments.push("-c".to_string());
        arguments.push("copy".to_string());
    }
    arguments.push(output.as_os_str().to_string_lossy().to_string());

    let resolved: Vec<std::ffi::OsString> =
        arguments.iter().map(std::ffi::OsString::from).collect();
    let output_run = super::run_command(
        "ffmpeg",
        ffmpeg,
        "SUBTITLE_RUST_FFMPEG",
        &resolved,
        None,
        MAX_TOOL_OUTPUT_BYTES,
        cancel,
    )?;
    if !output_run.success {
        return Err(decode_error("ffmpeg", &output_run));
    }
    if !output.is_file() {
        return Err(video_error::Error::Decode(
            "ffmpeg reported success but wrote no track file".to_string(),
        ));
    }
    Ok(output.to_path_buf())
}

/// The video's keyframe positions in seconds, ascending.
///
/// This is what a cut detector wants: ffprobe's decoder only emits the frames
/// ffmpeg's demuxer marks as key, so the list is the file's own seek points
/// rather than a scan of every frame.
pub fn keyframe_times(path: &Path) -> Result<Vec<f64>, video_error::Error> {
    keyframe_times_with(
        &super::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"),
        path,
        None,
    )
}

/// Keyframe positions under a cancellation flag.
pub fn keyframe_times_cancellable(
    path: &Path,
    cancel: &Cancel,
) -> Result<Vec<f64>, video_error::Error> {
    keyframe_times_with(
        &super::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"),
        path,
        Some(cancel),
    )
}

/// Keyframe positions with an explicit ffprobe binary.
pub fn keyframe_times_with(
    ffprobe: &Path,
    path: &Path,
    cancel: Option<&Cancel>,
) -> Result<Vec<f64>, video_error::Error> {
    let output = run_tool(
        "ffprobe",
        ffprobe,
        "SUBTITLE_RUST_FFPROBE",
        &[
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-skip_frame",
            "nokey",
            "-show_entries",
            "frame=best_effort_timestamp_time",
            "-of",
            "csv=p=0",
            "@input",
        ],
        Some(path),
        MAX_TOOL_OUTPUT_BYTES,
        cancel,
    )?;
    if !output.success {
        return Err(decode_error("ffprobe", &output));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut times: Vec<f64> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line == "N/A" {
            continue;
        }
        match line.parse::<f64>() {
            Ok(time) if time.is_finite() && time >= 0.0 => times.push(time),
            _ => {
                return Err(video_error::Error::Decode(format!(
                    "ffprobe reported the keyframe position {line:?}, which is not a time"
                )));
            }
        }
    }
    times.sort_by(|left, right| left.total_cmp(right));
    times.dedup_by(|left, right| left == right);
    Ok(times)
}

/// The most times one sweep proposes.
///
/// A user reviews proposals by hand, so a document-sized answer is not an
/// answer: a long film with an intra-only codec can hold tens of thousands of
/// keyframes, and one click must not turn all of them into cue starts.
pub const MAX_SWEEP_PROPOSALS: usize = 500;

/// What a keyframe sweep may propose, and where.
///
/// Every time field is in the unit of the times handed to
/// [`sweep_keyframe_times`] - seconds, when the list comes from
/// [`keyframe_times`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepBounds {
    /// Only keyframes at or after this time.
    pub start: Option<f64>,
    /// Only keyframes before this time.
    ///
    /// The window is half-open, so two windows that share a boundary tile
    /// without either proposing the boundary twice.
    pub end: Option<f64>,
    /// The smallest gap between two proposals, or zero to keep every distinct
    /// keyframe.
    ///
    /// A cluster closer together than this yields one proposal, at its first
    /// time: two cue starts a few frames apart are not two cues.
    pub min_separation: f64,
    /// The most proposals to keep, clamped to [`MAX_SWEEP_PROPOSALS`].
    pub max_proposals: usize,
}

impl Default for SweepBounds {
    fn default() -> Self {
        Self {
            start: None,
            end: None,
            min_separation: 0.0,
            max_proposals: MAX_SWEEP_PROPOSALS,
        }
    }
}

impl SweepBounds {
    /// The number of proposals this bound keeps.
    fn proposal_cap(&self) -> usize {
        self.max_proposals.min(MAX_SWEEP_PROPOSALS)
    }
}

/// Sweep a keyframe list into a bounded list of proposed cue starts.
///
/// The input is what [`keyframe_times`] returns (positions in seconds); the
/// proposals are in the same unit, ascending, and each one is a time a cue can
/// start at.
///
/// # Contract
///
/// - Malformed times are skipped, never panicked on: a position that is NaN,
///   infinite or negative is not a time a cue can start at.
/// - The list need not be sorted and may repeat times: proposals ascend and
///   exact duplicates collapse.
/// - With [`SweepBounds::start`] set, earlier times are dropped; with
///   [`SweepBounds::end`] set, times at or after it are dropped.
/// - With [`SweepBounds::min_separation`] positive, a time closer than it to
///   the previous proposal is dropped, keeping the earliest of each cluster.
/// - At most `min(max_proposals, MAX_SWEEP_PROPOSALS)` proposals are kept,
///   earliest first.
/// - A bound that is not a usable number (a non-finite window, an end before
///   its start, a negative or non-finite separation) is a typed error rather
///   than a silently ignored bound: the caller asked to exclude times, and a
///   sweep that quietly kept them would propose cues the caller excluded.
///
/// Nothing here runs a tool: the sweep is arithmetic over a list ffprobe has
/// already produced, and it extracts no frames - a proposal is a position to
/// review, not a picture of what is there.
pub fn sweep_keyframe_times(
    times: &[f64],
    bounds: &SweepBounds,
) -> Result<Vec<f64>, video_error::Error> {
    if let Some(start) = bounds.start
        && !start.is_finite()
    {
        return Err(video_error::Error::Decode(format!(
            "the sweep's window start {start} is not a finite time"
        )));
    }
    if let Some(end) = bounds.end
        && !end.is_finite()
    {
        return Err(video_error::Error::Decode(format!(
            "the sweep's window end {end} is not a finite time"
        )));
    }
    if let (Some(start), Some(end)) = (bounds.start, bounds.end)
        && end < start
    {
        return Err(video_error::Error::Decode(format!(
            "the sweep's window ends ({end}) before it starts ({start})"
        )));
    }
    if !bounds.min_separation.is_finite() || bounds.min_separation < 0.0 {
        return Err(video_error::Error::Decode(format!(
            "the sweep's separation {} is not a finite, non-negative time",
            bounds.min_separation
        )));
    }

    let mut candidates: Vec<f64> = times
        .iter()
        .copied()
        .filter(|time| time.is_finite() && *time >= 0.0)
        .filter(|time| bounds.start.is_none_or(|start| *time >= start))
        .filter(|time| bounds.end.is_none_or(|end| *time < end))
        .collect();
    candidates.sort_by(f64::total_cmp);

    let cap = bounds.proposal_cap();
    let mut proposals: Vec<f64> = Vec::new();
    for time in candidates {
        if proposals.len() >= cap {
            break;
        }
        match proposals.last() {
            Some(last) if time == *last => continue,
            Some(last) if bounds.min_separation > 0.0 => {
                // Both times are finite and non-negative, so the gap cannot
                // overflow; it is still checked before it is trusted, so an
                // extreme pair can never read as "separation satisfied" by
                // accident.
                let gap = time - *last;
                if !gap.is_finite() || gap < bounds.min_separation {
                    continue;
                }
                proposals.push(time);
            }
            _ => proposals.push(time),
        }
    }
    Ok(proposals)
}

/// Whether two paths name the same file, so an extraction cannot overwrite
/// its own source.
fn same_file(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// Turn a failed tool run into the typed error, naming what the tool said.
fn decode_error(tool: &str, output: &ToolOutput) -> video_error::Error {
    let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
    video_error::Error::Decode(if message.is_empty() {
        format!("{tool} exited with {}", output.status)
    } else {
        message
    })
}

/// Parse ffprobe's JSON stream listing.
///
/// A field the file does not carry is `None` rather than a default: a caller
/// asking "which language is this track" needs to be able to be told that the
/// container does not say.
fn parse_streams(text: &str) -> Result<Vec<StreamInfo>, video_error::Error> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| {
        video_error::Error::Decode("ffprobe did not report the streams as JSON".to_string())
    })?;
    let streams = value
        .get("streams")
        .and_then(|streams| streams.as_array())
        .ok_or_else(|| {
            video_error::Error::Decode("ffprobe reported no streams in the container".to_string())
        })?;

    let mut infos = Vec::with_capacity(streams.len());
    for stream in streams {
        let kind = StreamKind::from_codec_type(
            stream
                .get("codec_type")
                .and_then(|kind| kind.as_str())
                .unwrap_or_default(),
        );
        let tags = stream.get("tags");
        let language = tags
            .and_then(|tags| tags.get("language"))
            .and_then(|language| language.as_str())
            .map(str::trim)
            .filter(|language| !language.is_empty() && !language.eq_ignore_ascii_case("und"))
            .map(str::to_string);
        let title = tags
            .and_then(|tags| tags.get("title"))
            .and_then(|title| title.as_str())
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_string);
        let is_default = stream
            .get("disposition")
            .and_then(|disposition| disposition.get("default"))
            .and_then(|default| default.as_i64())
            .is_some_and(|default| default == 1);
        let channels = stream
            .get("channels")
            .and_then(|channels| channels.as_u64())
            .map(|channels| channels as u32);
        let width = stream
            .get("width")
            .and_then(|width| width.as_u64())
            .map(|width| width as u32);
        let height = stream
            .get("height")
            .and_then(|height| height.as_u64())
            .map(|height| height as u32);

        infos.push(StreamInfo {
            index: stream
                .get("index")
                .and_then(|index| index.as_u64())
                .map(|index| index as u32)
                .unwrap_or(infos.len() as u32),
            kind,
            codec: stream
                .get("codec_name")
                .and_then(|codec| codec.as_str())
                .unwrap_or_default()
                .to_string(),
            language,
            title,
            channels,
            width,
            height,
            is_default,
        });
    }
    Ok(infos)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn tool_available(binary: &str) -> bool {
        Command::new(binary)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// A clip with three tracks: video, audio and an embedded text subtitle.
    fn make_multitrack_clip(directory: &Path) -> Option<PathBuf> {
        let subtitles = directory.join("tracks.srt");
        std::fs::write(
            &subtitles,
            b"1\n00:00:00,000 --> 00:00:01,000\nHello track one\n\n2\n00:00:01,000 --> 00:00:02,000\nSecond line here\n",
        )
        .expect("the subtitle fixture writes");
        let path = directory.join("multitrack.mp4");
        let status = Command::new("ffmpeg")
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
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        (status.is_ok_and(|status| status.success()) && path.is_file()).then_some(path)
    }

    /// Read a file the way the input policy requires: bounded, so a test can
    /// never become the unbounded read the policy forbids.
    fn read_capped(path: &Path, cap: u64) -> std::io::Result<Vec<u8>> {
        use std::io::Read as _;
        let mut file = std::fs::File::open(path)?;
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                return Ok(bytes);
            }
            if bytes.len() as u64 + read as u64 > cap {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "the file is larger than the test cap",
                ));
            }
            bytes.extend_from_slice(&buffer[..read]);
        }
    }

    fn ffprobe() -> PathBuf {
        super::super::tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe")
    }

    fn ffmpeg() -> PathBuf {
        super::super::tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg")
    }

    #[test]
    fn a_container_lists_its_tracks_with_the_facts_a_picker_needs() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "track listing test: the tools are not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let Some(clip) = make_multitrack_clip(directory.path()) else {
            test_support::external_tool_unavailable(
                "track listing test: this ffmpeg cannot build the clip",
            );
            return;
        };

        let streams = stream_info_with(&ffprobe(), &clip, None).expect("the container is listed");

        assert_eq!(streams.len(), 3, "{streams:?}");
        assert_eq!(streams[0].kind, StreamKind::Video);
        assert_eq!(streams[0].codec, "mpeg4");
        assert_eq!(streams[0].width, Some(320));
        assert_eq!(streams[0].height, Some(240));
        assert_eq!(streams[1].kind, StreamKind::Audio);
        assert_eq!(streams[1].codec, "aac");
        assert!(streams[1].channels.is_some());
        assert_eq!(streams[2].kind, StreamKind::Subtitle);
        assert_eq!(streams[2].codec, "mov_text");
        // The track index is the container's, which is what -map selects.
        assert_eq!(streams[2].index, 2);
        assert!(is_text_subtitle(&streams[2].codec));
        assert!(!is_text_subtitle("hdmv_pgs_subtitle"));
    }

    #[test]
    fn a_track_is_selected_by_its_kind_and_its_position() {
        let streams = vec![
            StreamInfo {
                index: 0,
                kind: StreamKind::Video,
                codec: "h264".to_string(),
                language: None,
                title: None,
                channels: None,
                width: Some(1920),
                height: Some(1080),
                is_default: true,
            },
            StreamInfo {
                index: 1,
                kind: StreamKind::Audio,
                codec: "aac".to_string(),
                language: Some("en".to_string()),
                title: None,
                channels: Some(2),
                width: None,
                height: None,
                is_default: true,
            },
            StreamInfo {
                index: 2,
                kind: StreamKind::Audio,
                codec: "aac".to_string(),
                language: Some("ar".to_string()),
                title: Some("Arabic".to_string()),
                channels: Some(2),
                width: None,
                height: None,
                is_default: false,
            },
        ];

        let first_audio = nth_track(&streams, StreamKind::Audio, 0).expect("an audio track");
        assert_eq!(first_audio.language.as_deref(), Some("en"));
        let second_audio = nth_track(&streams, StreamKind::Audio, 1).expect("a second audio track");
        assert_eq!(second_audio.index, 2);
        assert_eq!(second_audio.language.as_deref(), Some("ar"));
        assert!(
            second_audio.label().contains("Arabic"),
            "{}",
            second_audio.label()
        );
        assert!(nth_track(&streams, StreamKind::Subtitle, 0).is_none());
    }

    #[test]
    fn an_embedded_subtitle_is_extracted_as_text() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable("extraction test: the tools are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let Some(clip) = make_multitrack_clip(directory.path()) else {
            test_support::external_tool_unavailable(
                "extraction test: this ffmpeg cannot build the clip",
            );
            return;
        };
        let extracted = directory.path().join("captions.srt");

        let written = extract_stream_with(&ffmpeg(), &ffprobe(), &clip, 2, &extracted, None)
            .expect("the subtitle track extracts");

        assert_eq!(written, extracted);
        let bytes = read_capped(&extracted, 1024 * 1024).expect("the extracted track reads");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("Hello track one"), "{text}");
        assert!(text.contains("Second line here"), "{text}");
    }

    #[test]
    fn an_extraction_refuses_to_replace_the_media_it_came_from() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "extraction refusal test: the tools are not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let Some(clip) = make_multitrack_clip(directory.path()) else {
            test_support::external_tool_unavailable(
                "extraction refusal test: this ffmpeg cannot build the clip",
            );
            return;
        };
        let before = std::fs::metadata(&clip).expect("the clip").len();

        let error = extract_stream_with(&ffmpeg(), &ffprobe(), &clip, 2, &clip, None)
            .expect_err("the extraction must not replace its source");
        assert!(error.to_string().contains("must not replace"), "{error}");
        assert_eq!(
            std::fs::metadata(&clip).expect("the clip").len(),
            before,
            "the source is untouched"
        );

        // A stream the container does not hold is refused, not silently the
        // first track.
        let error = extract_stream_with(
            &ffmpeg(),
            &ffprobe(),
            &clip,
            9,
            &directory.path().join("nope.srt"),
            None,
        )
        .expect_err("there is no stream 9");
        assert!(error.to_string().contains("no stream #9"), "{error}");
    }

    #[test]
    fn a_missing_input_is_reported_before_a_tool_runs() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let missing = directory.path().join("absent.mp4");

        let error = extract_stream_with(
            &ffmpeg(),
            &ffprobe(),
            &missing,
            0,
            &directory.path().join("out.srt"),
            None,
        )
        .expect_err("the input does not exist");
        assert!(error.to_string().contains("does not exist"), "{error}");
    }

    #[test]
    fn a_bitmap_subtitle_is_refused_rather_than_copied_as_text() {
        // PGS carries pixels; a copy of it named .srt would be a file the
        // registry cannot read, which is worse than a refusal that names OCR.
        assert!(!is_text_subtitle("hdmv_pgs_subtitle"));
        assert!(!is_text_subtitle("dvd_subtitle"));
        assert!(!is_text_subtitle("dvb_subtitle"));
        assert!(is_text_subtitle("subrip"));
        assert!(is_text_subtitle("mov_text"));
        assert!(is_text_subtitle("ass"));
    }

    #[test]
    fn keyframe_positions_are_reported_in_order() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable("keyframe test: the tools are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp dir");
        let clip = make_multitrack_clip(directory.path());
        let Some(clip) = clip else {
            test_support::external_tool_unavailable(
                "keyframe test: this ffmpeg cannot build the clip",
            );
            return;
        };

        let times = keyframe_times_with(&ffprobe(), &clip, None).expect("the keyframes are listed");

        assert!(!times.is_empty(), "a clip has at least one keyframe");
        assert!(times[0] >= 0.0, "{times:?}");
        assert!(
            times.windows(2).all(|pair| pair[0] <= pair[1]),
            "the positions ascend: {times:?}"
        );
    }

    #[test]
    fn a_keyframe_listing_on_a_file_without_video_is_refused() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let audio = directory.path().join("silence.m4a");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=8000:duration=1",
                "-y",
            ])
            .arg(&audio)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !(status.is_ok_and(|status| status.success()) && audio.is_file()) {
            test_support::external_tool_unavailable(
                "no-video keyframe test: this ffmpeg cannot build the clip",
            );
            return;
        }

        // No video stream means no keyframes: the answer is an empty list,
        // because ffprobe's -select_streams v:0 finds nothing rather than
        // erroring.
        let times = keyframe_times_with(&ffprobe(), &audio, None).expect("the listing answers");
        assert!(times.is_empty(), "{times:?}");
    }

    #[test]
    fn a_keyframe_sweep_is_bounded_and_skips_malformed_times() {
        let times = [
            2.0,
            f64::NAN,
            -1.0,
            0.5,
            f64::INFINITY,
            2.0,
            1.0,
            f64::NEG_INFINITY,
        ];
        let sweep =
            sweep_keyframe_times(&times, &SweepBounds::default()).expect("the sweep answers");
        assert_eq!(
            sweep,
            vec![0.5, 1.0, 2.0],
            "sorted, deduplicated, malformed times dropped"
        );

        let many: Vec<f64> = (0..MAX_SWEEP_PROPOSALS as u64 * 4)
            .map(|step| step as f64)
            .collect();
        let sweep =
            sweep_keyframe_times(&many, &SweepBounds::default()).expect("the sweep answers");
        assert_eq!(sweep.len(), MAX_SWEEP_PROPOSALS, "the cap holds");
        assert_eq!(sweep.first(), Some(&0.0), "the earliest proposals are kept");
        assert_eq!(sweep.last(), Some(&((MAX_SWEEP_PROPOSALS - 1) as f64)));

        // A caller's own bound is honoured, but can only lower the cap.
        let bounds = SweepBounds {
            max_proposals: 3,
            ..SweepBounds::default()
        };
        assert_eq!(
            sweep_keyframe_times(&many, &bounds).expect("the sweep answers"),
            vec![0.0, 1.0, 2.0]
        );
        let bounds = SweepBounds {
            max_proposals: usize::MAX,
            ..SweepBounds::default()
        };
        assert_eq!(
            sweep_keyframe_times(&many, &bounds)
                .expect("the sweep answers")
                .len(),
            MAX_SWEEP_PROPOSALS
        );
    }

    #[test]
    fn a_keyframe_sweep_respects_its_window_and_separation() {
        let times = [0.0, 0.5, 1.0, 1.2, 2.0, 3.0, 9.0];
        let bounds = SweepBounds {
            start: Some(0.5),
            end: Some(3.0),
            ..SweepBounds::default()
        };
        assert_eq!(
            sweep_keyframe_times(&times, &bounds).expect("the sweep answers"),
            vec![0.5, 1.0, 1.2, 2.0],
            "the window keeps its start and excludes its end"
        );

        let bounds = SweepBounds {
            min_separation: 0.6,
            ..SweepBounds::default()
        };
        assert_eq!(
            sweep_keyframe_times(&times, &bounds).expect("the sweep answers"),
            vec![0.0, 1.0, 2.0, 3.0, 9.0],
            "each cluster keeps its earliest time"
        );
    }

    #[test]
    fn a_keyframe_sweep_refuses_unusable_bounds() {
        let times = [0.0, 1.0];
        for bounds in [
            SweepBounds {
                start: Some(f64::NAN),
                ..SweepBounds::default()
            },
            SweepBounds {
                end: Some(f64::INFINITY),
                ..SweepBounds::default()
            },
            SweepBounds {
                start: Some(2.0),
                end: Some(1.0),
                ..SweepBounds::default()
            },
            SweepBounds {
                min_separation: -1.0,
                ..SweepBounds::default()
            },
            SweepBounds {
                min_separation: f64::NAN,
                ..SweepBounds::default()
            },
        ] {
            assert!(
                sweep_keyframe_times(&times, &bounds).is_err(),
                "{bounds:?} is unusable"
            );
        }

        // An empty list and an empty window are answers, not errors.
        assert!(
            sweep_keyframe_times(&[], &SweepBounds::default())
                .expect("the sweep answers")
                .is_empty()
        );
        let empty_window = SweepBounds {
            start: Some(1.0),
            end: Some(1.0),
            ..SweepBounds::default()
        };
        assert!(
            sweep_keyframe_times(&times, &empty_window)
                .expect("the sweep answers")
                .is_empty()
        );
    }

    #[test]
    fn a_keyframe_sweep_handles_extreme_times_without_panicking() {
        let times = [f64::MAX, 0.0, f64::MIN_POSITIVE, 1e308];
        let sweep =
            sweep_keyframe_times(&times, &SweepBounds::default()).expect("the sweep answers");
        assert_eq!(sweep.len(), 4);
        assert_eq!(sweep.first(), Some(&0.0));
        assert_eq!(sweep.last(), Some(&f64::MAX));

        // Even a separation as large as the range cannot overflow the gap.
        let bounds = SweepBounds {
            min_separation: f64::MAX,
            ..SweepBounds::default()
        };
        assert_eq!(
            sweep_keyframe_times(&times, &bounds).expect("the sweep answers"),
            vec![0.0, f64::MAX]
        );
    }

    #[test]
    fn a_probe_reply_parses_into_typed_streams() {
        let reply = r#"{"streams":[
            {"index":0,"codec_type":"video","codec_name":"h264","width":1920,"height":1080,"disposition":{"default":1}},
            {"index":1,"codec_type":"audio","codec_name":"aac","channels":6,"tags":{"language":"en","title":"Commentary"}},
            {"index":2,"codec_type":"subtitle","codec_name":"subrip","tags":{"language":"und"}}
        ]}"#;
        let streams = parse_streams(reply).expect("the reply parses");

        assert_eq!(streams.len(), 3);
        assert_eq!(streams[0].kind, StreamKind::Video);
        assert!(streams[0].is_default);
        assert_eq!(streams[1].channels, Some(6));
        assert_eq!(streams[1].language.as_deref(), Some("en"));
        assert_eq!(streams[1].title.as_deref(), Some("Commentary"));
        assert_eq!(streams[2].kind, StreamKind::Subtitle);
        // "und" is the container saying it does not know, which is not a
        // language to show a user.
        assert_eq!(streams[2].language, None);
        assert!(!streams[2].is_default);
    }

    #[test]
    fn a_reply_without_streams_is_refused_rather_than_an_empty_list() {
        assert!(parse_streams("{}").is_err());
        assert!(parse_streams("not json").is_err());
        assert!(parse_streams(r#"{"streams":[]}"#).is_ok());
    }

    /// A tool that sleeps until it is killed, recording its pid so the test
    /// can prove the run stopped the process and not merely stopped waiting.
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

    /// Whether nobody can signal the pid any more: killed and reaped.
    #[cfg(unix)]
    fn pid_is_gone(pid: &str) -> bool {
        !Command::new("kill")
            .arg("-0")
            .arg(pid)
            .status()
            .is_ok_and(|status| status.success())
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

    /// Read the pid a slow tool recorded, bounded like every other read.
    #[cfg(unix)]
    fn read_pid(path: &Path) -> String {
        let bytes = read_capped(path, 64).expect("the slow tool recorded its pid");
        String::from_utf8_lossy(&bytes).trim().to_string()
    }

    /// Wait until a slow tool has recorded its pid, so the flag that follows
    /// lands while the child is certainly running.
    #[cfg(unix)]
    fn wait_for_pid(pid_file: &Path) {
        for _ in 0..500 {
            if pid_file.is_file() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the slow tool never recorded its pid");
    }

    /// Whether a spawn error is the overlay-filesystem transient a hosted
    /// runner can answer for a just-published script.
    #[cfg(unix)]
    fn is_text_busy_spawn(error: &video_error::Error) -> bool {
        matches!(error, video_error::Error::Spawn { message, .. } if message.contains("Text file busy"))
    }

    #[cfg(unix)]
    #[test]
    fn a_cancelled_listing_stops_the_probe_and_kills_it() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let (tool, pid_file) = slow_tool(directory.path(), "slowprobe");
        let media = directory.path().join("media.mp4");
        std::fs::write(&media, b"not really a video").expect("the placeholder writes");

        let cancel = Cancel::new();
        let worker = cancel.clone();
        let listing = std::thread::spawn(move || {
            test_support::retry_while_text_busy(
                || stream_info_with(&tool, &media, Some(&worker)),
                is_text_busy_spawn,
            )
        });

        wait_for_pid(&pid_file);
        cancel.cancel();

        let started = std::time::Instant::now();
        let error = listing
            .join()
            .expect("the worker returns")
            .expect_err("the cancelled listing answers");
        assert!(
            matches!(error, video_error::Error::Cancelled { tool: "ffprobe" }),
            "{error:?}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        let pid = read_pid(&pid_file);
        assert!(pid_is_gone(&pid), "the tool {pid} is still running");
    }

    #[cfg(unix)]
    #[test]
    fn a_cancelled_extraction_kills_the_ffmpeg_it_started() {
        // The probe answers immediately and the extraction sleeps, so the flag
        // lands while ffmpeg is still working.
        let directory = tempfile::tempdir().expect("a temp dir");
        let (ffmpeg, ffmpeg_pid) = slow_tool(directory.path(), "slowffmpeg");
        let ffprobe = directory.path().join("fastffprobe");
        write_script(
            &ffprobe,
            "#!/bin/sh\ncat <<'JSON'\n{\"streams\":[{\"index\":2,\"codec_type\":\"subtitle\",\"codec_name\":\"subrip\"}]}\nJSON\n",
        );
        let media = directory.path().join("media.mp4");
        std::fs::write(&media, b"not really a video").expect("the placeholder writes");
        let extracted = directory.path().join("track.srt");

        let cancel = Cancel::new();
        let worker = cancel.clone();
        let extraction = std::thread::spawn(move || {
            test_support::retry_while_text_busy(
                || extract_stream_with(&ffmpeg, &ffprobe, &media, 2, &extracted, Some(&worker)),
                is_text_busy_spawn,
            )
        });

        wait_for_pid(&ffmpeg_pid);
        cancel.cancel();

        let started = std::time::Instant::now();
        let error = extraction
            .join()
            .expect("the worker returns")
            .expect_err("the cancelled extraction answers");
        assert!(
            matches!(error, video_error::Error::Cancelled { tool: "ffmpeg" }),
            "{error:?}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        let pid = read_pid(&ffmpeg_pid);
        assert!(pid_is_gone(&pid), "the tool {pid} is still running");
    }

    #[test]
    fn an_already_cancelled_listing_refuses_before_spawning() {
        let cancel = Cancel::new();
        cancel.cancel();

        let error = stream_info_with(
            Path::new("subtitle-rust-no-such-ffprobe"),
            Path::new("any.mp4"),
            Some(&cancel),
        )
        .expect_err("the flag was set before the call");
        assert!(
            matches!(error, video_error::Error::Cancelled { tool: "ffprobe" }),
            "{error:?}"
        );
    }
}
