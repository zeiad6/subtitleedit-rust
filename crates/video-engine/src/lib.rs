//! # Video engine
//!
//! Video processing utilities related to subtitle rendering and timing.
//!
//! ## Interface contract
//! - Metadata extraction through ffprobe
//! - Still-frame extraction through ffmpeg, for the editor's video preview
//! - Subtitle overlay positioning
//! - Frame-rate conversion utilities matching the C# engine
//!
//! Both tools are child processes. The path to each can be overridden with
//! `SUBTITLE_RUST_FFMPEG` and `SUBTITLE_RUST_FFPROBE`; otherwise `ffmpeg` and
//! `ffprobe` are resolved on `PATH`. A missing tool is a typed error, not an
//! empty result.
//!
//! Every entry point has a `_cancellable` form that takes a
//! [`core::Cancel`]: the flag is polled while a tool runs, and a run whose
//! owner set it is killed and reaped and answers
//! [`video_error::Error::Cancelled`] instead of finishing work nobody will
//! read. A flag that is already set refuses before a child is spawned.
//!
//! # Limits
//!
//! - No codec is bundled. The format must be one the installed ffmpeg decodes.
//! - Frames are returned as raw RGBA at the requested width, capped so a frame
//!   cannot exhaust memory.
//! - There is no playback engine here. The editor extracts a still at a time;
//!   audio playback and A/V sync are separate workstreams.

use core::{Cancel, Paragraph};
use std::ffi::OsString;
pub mod tracks;

use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

/// The default maximum width of an extracted preview frame.
pub const DEFAULT_MAX_FRAME_WIDTH: u32 = 640;

/// The largest raw RGBA frame this engine will keep.
pub const MAX_FRAME_BYTES: u64 = 32 * 1024 * 1024;

/// The largest PNG frame this engine will keep.
///
/// Bounds the still PNG the editor and the OCR pass read; a 1280-wide frame is
/// far below this, so it is a durability cap, not a resolution limit.
pub const MAX_PNG_BYTES: u64 = 16 * 1024 * 1024;

/// The most metadata or diagnostic text kept from a child process.
const MAX_TOOL_OUTPUT_BYTES: u64 = 256 * 1024;

/// Video resolution descriptor.
///
/// Matches the width/height metadata that subtitle formats may reference
/// for positioning (e.g. ASS `Resolution` field, TTML `region` geometry).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Resolution {
    /// Create a new resolution.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{width}x{height}",
            width = self.width,
            height = self.height
        )
    }
}

/// Metadata for the first video stream in a file.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoInfo {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Stream or container duration, when the file declares one.
    pub duration_ms: Option<f64>,
    /// Average frame rate, when the file declares one.
    pub frame_rate: Option<f64>,
}

impl VideoInfo {
    /// The frame's resolution.
    pub fn resolution(&self) -> Resolution {
        Resolution::new(self.width, self.height)
    }
}

/// One decoded still frame, in RGBA order.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, row-major RGBA.
    pub pixels: Vec<u8>,
    /// The position that was requested, in milliseconds.
    pub time_ms: f64,
}

impl Frame {
    /// Whether the pixel buffer matches the stated dimensions.
    pub fn is_well_formed(&self) -> bool {
        self.pixels.len() == self.width as usize * self.height as usize * 4
    }
}

/// Error type for video engine operations.
pub mod video_error {
    use std::path::PathBuf;

    /// The video file could not be probed, decoded or read.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The ffmpeg or ffprobe binary is not installed or not on `PATH`.
        #[error("{tool} was not found at {path}; install it or set {variable}")]
        ToolNotFound {
            /// The tool name ("ffmpeg" or "ffprobe").
            tool: &'static str,
            /// The path that was tried.
            path: PathBuf,
            /// The environment variable that overrides it.
            variable: &'static str,
        },
        /// The child process could not be started.
        #[error("could not start {tool}: {message}")]
        Spawn {
            /// The tool name.
            tool: &'static str,
            /// The operating-system error.
            message: String,
        },
        /// The file has no video stream this engine can preview.
        #[error("the file has no video stream")]
        NoVideoStream,
        /// The file could not be probed or decoded.
        #[error("video error: {0}")]
        Decode(String),
        /// A frame exceeded the memory cap at every useful width.
        #[error("the requested frame would exceed the 32 MiB cap")]
        FrameTooLarge,
        /// The run was cancelled: the caller's flag was set while the tool was
        /// still working, and the child was killed and reaped.
        #[error("the {tool} run was cancelled")]
        Cancelled {
            /// The tool name ("ffmpeg" or "ffprobe").
            tool: &'static str,
        },
    }
}

/// Probe the first video stream in `path`.
pub fn probe_video(path: &Path) -> Result<VideoInfo, video_error::Error> {
    probe_video_with(&tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"), path, None)
}

/// Probe the first video stream in `path` under a cancellation flag.
///
/// The flag is polled while ffprobe runs, so a task the editor superseded stops
/// the tool instead of leaving it to finish.
pub fn probe_video_cancellable(
    path: &Path,
    cancel: &Cancel,
) -> Result<VideoInfo, video_error::Error> {
    probe_video_with(
        &tool_path("SUBTITLE_RUST_FFPROBE", "ffprobe"),
        path,
        Some(cancel),
    )
}

/// Burn the subtitles in `subtitles` into `input`, writing `output`.
///
/// This is a real ffmpeg pass: video is re-encoded with the `subtitles` filter
/// and the first audio stream is copied without re-encoding. The output must
/// differ from the input; an existing output is replaced. A missing ffmpeg or
/// subtitle filter is a typed error, and nothing is written when ffmpeg fails.
pub fn burn_subtitles(
    input: &Path,
    subtitles: &Path,
    output: &Path,
) -> Result<(), video_error::Error> {
    burn_subtitles_with(
        &tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        input,
        subtitles,
        output,
        None,
    )
}

/// Burn subtitles into `input` under a cancellation flag.
///
/// The flag is polled for the whole ffmpeg pass, so a superseded burn stops the
/// encode rather than finishing it in the background.
pub fn burn_subtitles_cancellable(
    input: &Path,
    subtitles: &Path,
    output: &Path,
    cancel: &Cancel,
) -> Result<(), video_error::Error> {
    burn_subtitles_with(
        &tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        input,
        subtitles,
        output,
        Some(cancel),
    )
}

/// Burn subtitles with an explicit ffmpeg binary.
///
/// The subtitle file is copied into a fresh temporary directory under a plain
/// name, and ffmpeg runs there, so a path containing `:`, `'`, `[` or a space
/// cannot change the meaning of the filter graph. Input and output are made
/// absolute before the working directory changes.
pub fn burn_subtitles_with(
    ffmpeg: &Path,
    input: &Path,
    subtitles: &Path,
    output: &Path,
    cancel: Option<&Cancel>,
) -> Result<(), video_error::Error> {
    if !input.is_file() {
        return Err(video_error::Error::Decode(format!(
            "the input video {} does not exist",
            input.display()
        )));
    }
    if !subtitles.is_file() {
        return Err(video_error::Error::Decode(format!(
            "the subtitle file {} does not exist",
            subtitles.display()
        )));
    }
    let input = std::path::absolute(input)
        .map_err(|error| video_error::Error::Decode(format!("the input path: {error}")))?;
    let output = std::path::absolute(output)
        .map_err(|error| video_error::Error::Decode(format!("the output path: {error}")))?;
    if input == output {
        return Err(video_error::Error::Decode(
            "the output must not replace the input video".to_string(),
        ));
    }

    let workspace = BurnWorkspace::new()?;
    let extension = subtitles
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let subtitle_name = if extension == "ass" || extension == "ssa" {
        "subtitles.ass"
    } else {
        "subtitles.srt"
    };
    fs::copy(subtitles, workspace.path.join(subtitle_name))
        .map_err(|error| video_error::Error::Decode(format!("the subtitles: {error}")))?;

    let filter = format!("subtitles={subtitle_name}");
    let arguments: Vec<OsString> = vec![
        "-hide_banner".into(),
        "-nostdin".into(),
        "-y".into(),
        "-i".into(),
        input.into_os_string(),
        "-vf".into(),
        filter.into(),
        "-c:a".into(),
        "copy".into(),
        output.into_os_string(),
    ];
    let result = run_command(
        "ffmpeg",
        ffmpeg,
        "SUBTITLE_RUST_FFMPEG",
        &arguments,
        Some(&workspace.path),
        MAX_TOOL_OUTPUT_BYTES,
        cancel,
    )?;
    if !result.success {
        let message = String::from_utf8_lossy(&result.stderr).trim().to_string();
        return Err(video_error::Error::Decode(if message.is_empty() {
            format!("ffmpeg exited with {}", result.status)
        } else {
            format!("ffmpeg could not burn the subtitles: {message}")
        }));
    }
    Ok(())
}

/// A temporary working directory that is removed on drop, including after an
/// early error.
struct BurnWorkspace {
    path: PathBuf,
}

impl BurnWorkspace {
    fn new() -> Result<Self, video_error::Error> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        for _ in 0..16 {
            let path = std::env::temp_dir().join(format!(
                "subtitle-rust-burn-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(video_error::Error::Decode(format!(
                        "the burn workspace: {error}"
                    )));
                }
            }
        }
        Err(video_error::Error::Decode(
            "could not create a burn workspace after 16 attempts".to_string(),
        ))
    }
}

impl Drop for BurnWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Probe `path` with an explicit ffprobe binary.
pub fn probe_video_with(
    ffprobe: &Path,
    path: &Path,
    cancel: Option<&Cancel>,
) -> Result<VideoInfo, video_error::Error> {
    let output = run_tool(
        "ffprobe",
        ffprobe,
        "SUBTITLE_RUST_FFPROBE",
        &[
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate,duration:format=duration",
            "-of",
            "default=noprint_wrappers=1",
            "@input",
        ],
        Some(path),
        MAX_TOOL_OUTPUT_BYTES,
        cancel,
    )?;
    if !output.success {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(video_error::Error::Decode(if message.is_empty() {
            format!("ffprobe exited with {}", output.status)
        } else {
            message
        }));
    }
    parse_probe_output(&String::from_utf8_lossy(&output.stdout))
}

/// Extract the frame at `time_ms` as raw RGBA.
///
/// The returned width is at most `max_width` and never larger than the source.
/// Time is clamped to zero; a time past the end is an error because ffmpeg
/// produces no frame there.
pub fn extract_frame(
    path: &Path,
    time_ms: f64,
    max_width: u32,
) -> Result<Frame, video_error::Error> {
    let info = probe_video(path)?;
    extract_frame_with(
        &tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        path,
        &info,
        time_ms,
        max_width,
        None,
    )
}

/// Extract the frame at `time_ms` under a cancellation flag.
///
/// Both the probe and the extraction poll the flag, so a superseded preview
/// task kills the ffmpeg it started.
pub fn extract_frame_cancellable(
    path: &Path,
    time_ms: f64,
    max_width: u32,
    cancel: &Cancel,
) -> Result<Frame, video_error::Error> {
    let info = probe_video_cancellable(path, cancel)?;
    extract_frame_with(
        &tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        path,
        &info,
        time_ms,
        max_width,
        Some(cancel),
    )
}

/// Extract a frame with explicit tools and already-probed metadata.
pub fn extract_frame_with(
    ffmpeg: &Path,
    path: &Path,
    info: &VideoInfo,
    time_ms: f64,
    max_width: u32,
    cancel: Option<&Cancel>,
) -> Result<Frame, video_error::Error> {
    if info.width == 0 || info.height == 0 {
        return Err(video_error::Error::NoVideoStream);
    }
    let requested_width = max_width.max(1).min(info.width);
    let (width, height) = fit_frame(info.width, info.height, requested_width)?;
    let scale = format!("scale={width}:{height}");
    let seek = format!("{:.3}", time_ms.max(0.0) / 1000.0);
    let output = run_tool(
        "ffmpeg",
        ffmpeg,
        "SUBTITLE_RUST_FFMPEG",
        &[
            "-nostdin",
            "-v",
            "error",
            "-ss",
            &seek,
            "-i",
            "@input",
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ],
        Some(path),
        MAX_FRAME_BYTES,
        cancel,
    )?;
    if !output.success {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(video_error::Error::Decode(if message.is_empty() {
            format!("ffmpeg exited with {}", output.status)
        } else {
            message
        }));
    }
    let expected = width as usize * height as usize * 4;
    if output.stdout.len() != expected {
        return Err(video_error::Error::Decode(format!(
            "ffmpeg returned {} bytes for a {width}x{height} RGBA frame",
            output.stdout.len()
        )));
    }
    Ok(Frame {
        width,
        height,
        pixels: output.stdout,
        time_ms: time_ms.max(0.0),
    })
}

/// The ffmpeg binary the environment or `PATH` resolves.
///
/// The same resolution the other entry points use, exposed so a caller that
/// samples many frames — the embedded-subtitle OCR pass — resolves the tool
/// once instead of re-resolving it per cue.
pub fn ffmpeg_path() -> PathBuf {
    tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg")
}

/// Extract the frame at `time_ms`, encoded as PNG.
///
/// PNG is the interchange form: the editor's image widgets and the local OCR
/// both read it, where [`extract_frame`]'s raw RGBA is only for the timeline.
/// The returned bytes are a complete PNG: the eight-byte signature at the
/// start and the IEND chunk at the end. Time is clamped
/// to zero, and a time past the end is an error because ffmpeg produces no
/// frame there.
pub fn extract_frame_png(
    path: &Path,
    time_ms: f64,
    max_width: u32,
) -> Result<Vec<u8>, video_error::Error> {
    let info = probe_video(path)?;
    extract_frame_png_with(
        &tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        path,
        &info,
        time_ms,
        max_width,
        None,
    )
}

/// Extract the PNG frame at `time_ms` under a cancellation flag.
///
/// Both the probe and the extraction poll the flag, so a superseded sample
/// kills the ffmpeg it started.
pub fn extract_frame_png_cancellable(
    path: &Path,
    time_ms: f64,
    max_width: u32,
    cancel: &Cancel,
) -> Result<Vec<u8>, video_error::Error> {
    let info = probe_video_cancellable(path, cancel)?;
    extract_frame_png_with(
        &tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg"),
        path,
        &info,
        time_ms,
        max_width,
        Some(cancel),
    )
}

/// Extract a PNG frame with an explicit ffmpeg binary and prompted metadata.
///
/// The frame is scaled to at most `max_width` and never larger than the source,
/// bounded by [`MAX_PNG_BYTES`]. Unlike the raw-RGBA path the output length is
/// not fixed by the dimensions, so the frame is validated as a complete PNG
/// (signature and IEND chunk) and a truncated or non-PNG frame is an error.
pub fn extract_frame_png_with(
    ffmpeg: &Path,
    path: &Path,
    info: &VideoInfo,
    time_ms: f64,
    max_width: u32,
    cancel: Option<&Cancel>,
) -> Result<Vec<u8>, video_error::Error> {
    if info.width == 0 || info.height == 0 {
        return Err(video_error::Error::NoVideoStream);
    }
    let requested_width = max_width.max(1).min(info.width);
    let (width, height) = fit_frame(info.width, info.height, requested_width)?;
    let scale = format!("scale={width}:{height}");
    let seek = format!("{:.3}", time_ms.max(0.0) / 1000.0);
    let output = run_tool(
        "ffmpeg",
        ffmpeg,
        "SUBTITLE_RUST_FFMPEG",
        &[
            "-nostdin",
            "-v",
            "error",
            "-ss",
            &seek,
            "-i",
            "@input",
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-f",
            "image2",
            "-c:v",
            "png",
            "-",
        ],
        Some(path),
        MAX_PNG_BYTES,
        cancel,
    )?;
    if !output.success {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(video_error::Error::Decode(if message.is_empty() {
            format!("ffmpeg exited with {}", output.status)
        } else {
            message
        }));
    }
    if !is_png(&output.stdout) {
        return Err(video_error::Error::Decode(format!(
            "ffmpeg produced {} bytes but no complete PNG frame at {}s",
            output.stdout.len(),
            seek
        )));
    }
    Ok(output.stdout)
}

/// Whether the bytes are a complete PNG: the eight-byte signature and the
/// final IEND chunk. The IEND check also catches the silent truncation
/// [`MAX_PNG_BYTES`] applies when a frame exceeds the cap.
fn is_png(bytes: &[u8]) -> bool {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    const IEND: [u8; 12] = [
        0x00, 0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];
    bytes.starts_with(&SIGNATURE) && bytes.ends_with(&IEND)
}

/// The largest frame size under [`MAX_FRAME_BYTES`] for an aspect ratio.
fn fit_frame(
    source_width: u32,
    source_height: u32,
    requested_width: u32,
) -> Result<(u32, u32), video_error::Error> {
    let mut width = requested_width.max(1);
    loop {
        let height = ((source_height as u64 * width as u64) / source_width as u64).max(1) as u32;
        let bytes = width as u64 * height as u64 * 4;
        if bytes <= MAX_FRAME_BYTES {
            return Ok((width, height));
        }
        if width == 1 {
            return Err(video_error::Error::FrameTooLarge);
        }
        width = (width * 9 / 10).max(1);
    }
}

/// Parse ffprobe's `key=value` lines.
fn parse_probe_output(text: &str) -> Result<VideoInfo, video_error::Error> {
    let mut width = None;
    let mut height = None;
    let mut frame_rate = None;
    let mut stream_duration = None;
    let mut format_duration = None;

    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        match key.trim() {
            "width" => width = value.trim().parse::<u32>().ok(),
            "height" => height = value.trim().parse::<u32>().ok(),
            "avg_frame_rate" => frame_rate = parse_rate(value.trim()),
            "duration" => {
                if stream_duration.is_none() {
                    stream_duration = parse_milliseconds(value.trim());
                } else {
                    format_duration = parse_milliseconds(value.trim());
                }
            }
            _ => {}
        }
    }
    let (Some(width), Some(height)) = (width, height) else {
        return Err(video_error::Error::NoVideoStream);
    };
    if width == 0 || height == 0 {
        return Err(video_error::Error::NoVideoStream);
    }
    Ok(VideoInfo {
        width,
        height,
        duration_ms: stream_duration.or(format_duration),
        frame_rate,
    })
}

fn parse_rate(text: &str) -> Option<f64> {
    let (numerator, denominator) = text.split_once('/')?;
    let numerator: f64 = numerator.parse().ok()?;
    let denominator: f64 = denominator.parse().ok()?;
    if numerator <= 0.0 || denominator <= 0.0 || !numerator.is_finite() || !denominator.is_finite()
    {
        return None;
    }
    let rate = numerator / denominator;
    rate.is_finite().then_some(rate)
}

fn parse_milliseconds(text: &str) -> Option<f64> {
    let seconds: f64 = text.parse().ok()?;
    if seconds.is_finite() && seconds >= 0.0 {
        Some(seconds * 1000.0)
    } else {
        None
    }
}

fn tool_path(variable: &str, fallback: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(fallback))
}

struct ToolOutput {
    success: bool,
    status: String,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Run a tool with a capped capture of both output pipes.
///
/// The two readers run on their own threads, so neither pipe can fill and
/// deadlock the child. The input path is substituted for the `@input` marker so
/// a caller cannot accidentally split it into arguments.
fn run_tool(
    tool: &'static str,
    binary: &Path,
    variable: &'static str,
    arguments: &[&str],
    input: Option<&Path>,
    stdout_limit: u64,
    cancel: Option<&Cancel>,
) -> Result<ToolOutput, video_error::Error> {
    let mut resolved = Vec::with_capacity(arguments.len());
    for argument in arguments {
        if *argument == "@input" {
            let path = input.ok_or_else(|| {
                video_error::Error::Decode("the tool arguments need an input path".to_string())
            })?;
            resolved.push(path.as_os_str().to_os_string());
        } else {
            resolved.push(OsString::from(argument));
        }
    }
    run_command(
        tool,
        binary,
        variable,
        &resolved,
        None,
        stdout_limit,
        cancel,
    )
}

/// Run a tool with already-resolved arguments and a capped capture of both
/// output pipes.
///
/// The two readers run on their own threads, so neither pipe can fill and
/// deadlock the child. `current_dir` is set only when a caller needs a
/// directory it controls.
///
/// With a `cancel` flag the wait polls it: a run whose owner set the flag stops
/// as a typed [`video_error::Error::Cancelled`] instead of blocking on a tool
/// nobody is waiting for, and the child is killed and reaped on the way out. A
/// task the editor dropped is therefore not a tool left running.
pub(crate) fn run_command(
    tool: &'static str,
    binary: &Path,
    variable: &'static str,
    arguments: &[OsString],
    current_dir: Option<&Path>,
    stdout_limit: u64,
    cancel: Option<&Cancel>,
) -> Result<ToolOutput, video_error::Error> {
    if cancel.is_some_and(Cancel::is_cancelled) {
        return Err(video_error::Error::Cancelled { tool });
    }
    let mut command = Command::new(binary);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(directory) = current_dir {
        command.current_dir(directory);
    }
    command.args(arguments);
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            video_error::Error::ToolNotFound {
                tool,
                path: binary.to_path_buf(),
                variable,
            }
        } else {
            video_error::Error::Spawn {
                tool,
                message: error.to_string(),
            }
        }
    })?;
    let stdout = child
        .stdout
        .take()
        .map(|pipe| thread::spawn(move || read_capped(pipe, stdout_limit)));
    let stderr = child
        .stderr
        .take()
        .map(|pipe| thread::spawn(move || read_capped(pipe, MAX_TOOL_OUTPUT_BYTES)));
    let status = wait_cancellable(tool, &mut child, cancel)?;
    Ok(ToolOutput {
        success: status.success(),
        status: status.to_string(),
        stdout: stdout
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default(),
        stderr: stderr
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default(),
    })
}

/// How often a cancellable wait looks at the flag while a tool still runs.
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Wait for the child, polling the cancel flag.
///
/// Killing the child closes both output pipes, so the reader threads finish
/// and are joined by the caller; the child itself is reaped here, so a
/// cancelled run leaves no zombie behind.
fn wait_cancellable(
    tool: &'static str,
    child: &mut std::process::Child,
    cancel: Option<&Cancel>,
) -> Result<std::process::ExitStatus, video_error::Error> {
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| video_error::Error::Decode(format!("waiting for {tool}: {error}")))?
        {
            return Ok(status);
        }
        if cancel.is_some_and(Cancel::is_cancelled) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(video_error::Error::Cancelled { tool });
        }
        thread::sleep(CANCEL_POLL_INTERVAL);
    }
}

fn read_capped(mut reader: impl Read, cap: u64) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                let room = (cap as usize).saturating_sub(kept.len());
                if room > 0 {
                    kept.extend_from_slice(&buffer[..read.min(room)]);
                }
            }
            Err(_) => break,
        }
    }
    kept
}

/// Parse a video dimension string (e.g. "1920x1080") into a `Resolution`.
pub fn parse_resolution(s: &str) -> Option<Resolution> {
    let parts: Vec<&str> = s.split('x').collect();
    if parts.len() == 2 {
        let w = parts[0].parse::<u32>().ok()?;
        let h = parts[1].parse::<u32>().ok()?;
        Some(Resolution {
            width: w,
            height: h,
        })
    } else {
        None
    }
}

/// Playback state machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaybackState {
    /// Not started or stopped.
    #[default]
    Idle,
    /// Actively playing.
    Playing,
    /// Paused at a position.
    Paused,
    /// Stopped after playing; position is 0.
    Stopped,
}

/// A monotonically increasing playback clock that survives pause/resume.
#[derive(Clone, Debug)]
pub struct PlaybackClock {
    /// The last known position in milliseconds when paused or stopped.
    base_ms: f64,
    /// The instant when playback last started, if playing.
    start_instant: Option<std::time::Instant>,
    /// Current state.
    state: PlaybackState,
    /// Playback rate (1.0 = normal).
    rate: f64,
}

impl Default for PlaybackClock {
    fn default() -> Self {
        Self {
            base_ms: 0.0,
            start_instant: None,
            state: PlaybackState::Idle,
            rate: 1.0,
        }
    }
}

impl PlaybackClock {
    /// Create a new clock at zero.
    pub fn new() -> Self {
        Self::default()
    }

    /// Current position in milliseconds.
    pub fn position_ms(&self) -> f64 {
        match (self.state, self.start_instant) {
            (PlaybackState::Playing, Some(start)) => {
                let elapsed = start.elapsed().as_secs_f64() * 1000.0 * self.rate;
                self.base_ms + elapsed
            }
            _ => self.base_ms,
        }
    }

    /// Current state.
    pub fn state(&self) -> PlaybackState {
        self.state
    }

    /// Current playback rate.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Set playback rate (must be > 0).
    pub fn set_rate(&mut self, rate: f64) {
        if rate > 0.0 && rate.is_finite() {
            // Update base to current position before changing rate
            self.base_ms = self.position_ms();
            self.start_instant = if self.state == PlaybackState::Playing {
                Some(std::time::Instant::now())
            } else {
                None
            };
            self.rate = rate;
        }
    }

    /// Start or resume playback from current position.
    pub fn play(&mut self) {
        if self.state == PlaybackState::Playing {
            return;
        }
        // If stopped, reset to zero
        if self.state == PlaybackState::Stopped {
            self.base_ms = 0.0;
        }
        self.start_instant = Some(std::time::Instant::now());
        self.state = PlaybackState::Playing;
    }

    /// Pause playback, keeping the current position.
    pub fn pause(&mut self) {
        if self.state != PlaybackState::Playing {
            return;
        }
        self.base_ms = self.position_ms();
        self.start_instant = None;
        self.state = PlaybackState::Paused;
    }

    /// Resume from paused position.
    pub fn resume(&mut self) {
        if self.state != PlaybackState::Paused {
            return;
        }
        self.start_instant = Some(std::time::Instant::now());
        self.state = PlaybackState::Playing;
    }

    /// Seek to an absolute position in milliseconds.
    pub fn seek(&mut self, ms: f64) {
        if !ms.is_finite() || ms < 0.0 {
            return;
        }
        self.base_ms = ms;
        self.start_instant = if self.state == PlaybackState::Playing {
            Some(std::time::Instant::now())
        } else {
            None
        };
        self.state = PlaybackState::Playing;
    }

    /// Stop playback and reset position to zero.
    pub fn stop(&mut self) {
        self.base_ms = 0.0;
        self.start_instant = None;
        self.state = PlaybackState::Stopped;
    }

    /// Set position directly (for synchronization with audio).
    pub fn set_position(&mut self, ms: f64) {
        if !ms.is_finite() || ms < 0.0 {
            return;
        }
        self.base_ms = ms;
        self.start_instant = if self.state == PlaybackState::Playing {
            Some(std::time::Instant::now())
        } else {
            None
        };
    }
}

/// A playback session that coordinates video frame extraction with a clock.
pub struct PlaybackSession {
    /// The video file path.
    path: std::path::PathBuf,
    /// Video metadata.
    info: VideoInfo,
    /// The playback clock.
    clock: PlaybackClock,
    /// Cancellation flag.
    cancel: Cancel,
    /// Maximum frame width for extraction.
    max_width: u32,
    /// FFmpeg binary path.
    ffmpeg: std::path::PathBuf,
}

impl std::fmt::Debug for PlaybackSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaybackSession")
            .field("path", &self.path)
            .field("info", &self.info)
            .field("clock", &self.clock)
            .field("max_width", &self.max_width)
            .field("ffmpeg", &self.ffmpeg)
            .finish()
    }
}

impl PlaybackSession {
    /// Create a new playback session for `path`.
    pub fn new(path: &std::path::Path, max_width: u32) -> Result<Self, video_error::Error> {
        let ffmpeg = tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg");
        let info = probe_video_with(&ffmpeg, path, None)?;
        Ok(Self {
            path: path.to_path_buf(),
            info,
            clock: PlaybackClock::new(),
            cancel: Cancel::new(),
            max_width,
            ffmpeg,
        })
    }

    /// Create a new cancellable playback session.
    pub fn new_cancellable(
        path: &std::path::Path,
        max_width: u32,
        cancel: &Cancel,
    ) -> Result<Self, video_error::Error> {
        let ffmpeg = tool_path("SUBTITLE_RUST_FFMPEG", "ffmpeg");
        let info = probe_video_with(&ffmpeg, path, Some(cancel))?;
        Ok(Self {
            path: path.to_path_buf(),
            info,
            clock: PlaybackClock::new(),
            cancel: cancel.clone(),
            max_width,
            ffmpeg,
        })
    }

    /// Get the video info.
    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    /// Get the current playback state.
    pub fn state(&self) -> PlaybackState {
        self.clock.state()
    }

    /// Get the current position in milliseconds.
    pub fn position_ms(&self) -> f64 {
        self.clock.position_ms()
    }

    /// Get the playback rate.
    pub fn rate(&self) -> f64 {
        self.clock.rate()
    }

    /// Set the playback rate.
    pub fn set_rate(&mut self, rate: f64) {
        self.clock.set_rate(rate);
    }

    /// Start or resume playback.
    pub fn play(&mut self) {
        self.clock.play();
    }

    /// Pause playback.
    pub fn pause(&mut self) {
        self.clock.pause();
    }

    /// Resume from pause.
    pub fn resume(&mut self) {
        self.clock.resume();
    }

    /// Seek to a position in milliseconds.
    pub fn seek(&mut self, ms: f64) {
        self.clock.seek(ms);
    }

    /// Stop playback.
    pub fn stop(&mut self) {
        self.clock.stop();
    }

    /// Extract the frame at the current playback position.
    pub fn frame_at_position(&self) -> Result<Frame, video_error::Error> {
        let time_ms = self.clock.position_ms();
        extract_frame_with(
            &self.ffmpeg,
            &self.path,
            &self.info,
            time_ms,
            self.max_width,
            Some(&self.cancel),
        )
    }

    /// Extract the frame at a specific time in milliseconds.
    pub fn frame_at(&self, time_ms: f64) -> Result<Frame, video_error::Error> {
        extract_frame_with(
            &self.ffmpeg,
            &self.path,
            &self.info,
            time_ms,
            self.max_width,
            Some(&self.cancel),
        )
    }

    /// Extract the frame at the current position as PNG.
    pub fn frame_png_at_position(&self) -> Result<Vec<u8>, video_error::Error> {
        let time_ms = self.clock.position_ms();
        extract_frame_png_with(
            &self.ffmpeg,
            &self.path,
            &self.info,
            time_ms,
            self.max_width,
            Some(&self.cancel),
        )
    }

    /// Extract the frame at a specific time as PNG.
    pub fn frame_png_at(&self, time_ms: f64) -> Result<Vec<u8>, video_error::Error> {
        extract_frame_png_with(
            &self.ffmpeg,
            &self.path,
            &self.info,
            time_ms,
            self.max_width,
            Some(&self.cancel),
        )
    }

    /// Get the cancellation flag.
    pub fn cancel(&self) -> &Cancel {
        &self.cancel
    }

    /// Cancel the session and reap any running child.
    pub fn cancel_session(&self) {
        self.cancel.cancel();
    }

    /// Duration in milliseconds if known.
    pub fn duration_ms(&self) -> Option<f64> {
        self.info.duration_ms
    }

    /// Frame rate if known.
    pub fn frame_rate(&self) -> Option<f64> {
        self.info.frame_rate
    }

    /// Get the frame at the nearest keyframe before or at the current position.
    /// This is faster for seeking but may not be exactly at the requested time.
    pub fn keyframe_at_position(&self) -> Result<Frame, video_error::Error> {
        // For now, just use the regular frame extraction
        // A future optimization could use ffmpeg's -noaccurate_seek
        self.frame_at_position()
    }
}

impl Drop for PlaybackSession {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[cfg(test)]
mod playback_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn playback_clock_starts_at_zero() {
        let clock = PlaybackClock::new();
        assert_eq!(clock.position_ms(), 0.0);
        assert_eq!(clock.state(), PlaybackState::Idle);
    }

    #[test]
    fn playback_clock_play_pause_resume() {
        let mut clock = PlaybackClock::new();
        clock.play();
        assert_eq!(clock.state(), PlaybackState::Playing);
        std::thread::sleep(Duration::from_millis(50));
        let pos1 = clock.position_ms();
        assert!(pos1 > 0.0);
        clock.pause();
        assert_eq!(clock.state(), PlaybackState::Paused);
        let paused_pos = clock.position_ms();
        std::thread::sleep(Duration::from_millis(50));
        let pos2 = clock.position_ms();
        assert!((pos2 - paused_pos).abs() < 1.0); // Position should not advance while paused
        clock.resume();
        assert_eq!(clock.state(), PlaybackState::Playing);
        std::thread::sleep(Duration::from_millis(50));
        let pos3 = clock.position_ms();
        assert!(pos3 > paused_pos);
    }

    #[test]
    fn playback_clock_seek() {
        let mut clock = PlaybackClock::new();
        clock.play();
        std::thread::sleep(Duration::from_millis(20));
        clock.seek(5000.0);
        assert!((clock.position_ms() - 5000.0).abs() < 50.0);
        clock.seek(10000.0);
        assert!((clock.position_ms() - 10000.0).abs() < 50.0);
    }

    #[test]
    fn playback_clock_stop() {
        let mut clock = PlaybackClock::new();
        clock.play();
        std::thread::sleep(Duration::from_millis(20));
        clock.stop();
        assert_eq!(clock.state(), PlaybackState::Stopped);
        assert_eq!(clock.position_ms(), 0.0);
    }

    #[test]
    fn playback_clock_rate() {
        let mut clock = PlaybackClock::new();
        clock.set_rate(2.0);
        assert_eq!(clock.rate(), 2.0);
        clock.play();
        std::thread::sleep(Duration::from_millis(100));
        let pos1 = clock.position_ms();
        clock.set_rate(0.5);
        std::thread::sleep(Duration::from_millis(100));
        let pos2 = clock.position_ms();
        // At 2x for 100ms + 0.5x for 100ms = 200 + 50 = 250ms equivalent
        assert!(pos2 > pos1);
    }

    #[test]
    fn playback_clock_negative_time_refused() {
        let mut clock = PlaybackClock::new();
        clock.seek(-100.0);
        assert_eq!(clock.position_ms(), 0.0);
        clock.set_position(-50.0);
        assert_eq!(clock.position_ms(), 0.0);
    }
}

/// Share of the frame height the default subtitle band sits at.
const DEFAULT_BOTTOM_RATIO: f64 = 0.9;

/// Position a subtitle paragraph relative to the video frame.
///
/// Horizontally the paragraph is centred. Vertically the paragraph's vertical
/// margin is used when it names a pixel offset (as ASS does), otherwise it sits
/// in the bottom band.
///
/// The positions come from the paragraph's own margins, so the function needs no
/// frame: a later wave burns the rendered paragraph in at these coordinates.
pub fn position_paragraph(paragraph: &Paragraph, resolution: &Resolution) -> (i32, i32) {
    let x = resolution.width as i32 / 2;
    let default_y = (resolution.height as f64 * DEFAULT_BOTTOM_RATIO) as i32;
    let y = parse_margin(&paragraph.margin_v)
        .unwrap_or(default_y)
        .clamp(0, resolution.height as i32);

    (x, y)
}

/// Parse a margin such as "10", "10px" or "10pt" into pixels.
fn parse_margin(margin: &str) -> Option<i32> {
    let digits: String = margin
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::time::Instant;

    #[test]
    fn a_resolution_parses_and_displays() {
        let resolution = parse_resolution("1920x1080").expect("the dimensions parse");
        assert_eq!(resolution, Resolution::new(1920, 1080));
        assert_eq!(resolution.to_string(), "1920x1080");
        assert!(parse_resolution("1920 by 1080").is_none());
    }

    #[test]
    fn a_paragraph_is_centred_at_the_bottom_by_default() {
        let paragraph = core::Paragraph::new(
            1,
            "text",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        );
        let resolution = Resolution::new(1920, 1080);

        let (x, y) = position_paragraph(&paragraph, &resolution);
        assert_eq!(x, 960);
        assert_eq!(y, 972);
    }

    #[test]
    fn a_stated_margin_moves_the_paragraph() {
        let mut paragraph = core::Paragraph::new(
            1,
            "text",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        );
        paragraph.margin_v = "40".to_string();
        let resolution = Resolution::new(1920, 1080);

        assert_eq!(position_paragraph(&paragraph, &resolution), (960, 40));
    }

    #[test]
    fn a_margin_past_the_frame_is_clamped() {
        let mut paragraph = core::Paragraph::new(
            1,
            "text",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        );
        paragraph.margin_v = "9999".to_string();
        let resolution = Resolution::new(1920, 1080);

        assert_eq!(position_paragraph(&paragraph, &resolution), (960, 1080));
    }

    #[test]
    fn a_probe_reply_parses_dimensions_rate_and_duration() {
        let info = parse_probe_output(
            "width=1920\nheight=1080\navg_frame_rate=24000/1001\nduration=12.345000\n\
             duration=12.345000\n",
        )
        .expect("the probe output parses");
        assert_eq!(info.width, 1920);
        assert_eq!(info.height, 1080);
        assert_eq!(info.frame_rate, Some(24000.0 / 1001.0));
        assert_eq!(info.duration_ms, Some(12_345.0));
    }

    #[test]
    fn a_probe_reply_without_a_stream_is_rejected() {
        assert!(matches!(
            parse_probe_output("duration=1.0\n"),
            Err(video_error::Error::NoVideoStream)
        ));
        assert!(matches!(
            parse_probe_output("width=0\nheight=0\n"),
            Err(video_error::Error::NoVideoStream)
        ));
        assert!(parse_probe_output("nonsense").is_err());
    }

    #[test]
    fn a_rate_of_zero_or_garbage_is_none() {
        assert_eq!(parse_rate("0/1"), None);
        assert_eq!(parse_rate("25/0"), None);
        assert_eq!(parse_rate("N/A"), None);
        assert_eq!(parse_rate("25"), None);
        assert_eq!(parse_rate("50/2"), Some(25.0));
    }

    #[test]
    fn frames_are_limited_by_width_and_by_the_memory_cap() {
        assert_eq!(
            fit_frame(1920, 1080, 640).expect("a small frame"),
            (640, 360)
        );
        let (width, height) = fit_frame(16_384, 16_384, 16_384).expect("a capped frame");
        assert!(width as u64 * height as u64 * 4 <= MAX_FRAME_BYTES);
        assert!(width < 16_384);
    }

    #[test]
    fn a_frame_reports_whether_its_pixels_match_its_size() {
        let frame = Frame {
            width: 2,
            height: 2,
            pixels: vec![0; 16],
            time_ms: 0.0,
        };
        assert!(frame.is_well_formed());
        let broken = Frame {
            pixels: vec![0; 15],
            ..frame
        };
        assert!(!broken.is_well_formed());
    }

    #[test]
    fn a_missing_ffprobe_is_a_typed_error() {
        let error = probe_video_with(
            Path::new("subtitle-rust-definitely-not-ffprobe"),
            Path::new("anything.mp4"),
            None,
        )
        .expect_err("the binary does not exist");
        assert!(matches!(
            error,
            video_error::Error::ToolNotFound {
                tool: "ffprobe",
                ..
            }
        ));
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

    #[test]
    fn burn_in_refuses_missing_files_and_replacing_the_input() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("movie.mp4");
        let subtitles = directory.path().join("captions.srt");

        let error = burn_subtitles(&input, &subtitles, &directory.path().join("out.mp4"))
            .expect_err("the input does not exist");
        assert!(error.to_string().contains("does not exist"));

        std::fs::write(&input, b"not really a video").expect("the placeholder writes");
        let error = burn_subtitles(&input, &subtitles, &directory.path().join("out.mp4"))
            .expect_err("the subtitles do not exist");
        assert!(error.to_string().contains("does not exist"));

        std::fs::write(&subtitles, b"1\n00:00:00,000 --> 00:00:01,000\nx\n")
            .expect("the subtitle writes");
        let error = burn_subtitles(&input, &subtitles, &input)
            .expect_err("the output must differ from the input");
        assert!(error.to_string().contains("must not replace"));
    }

    fn make_test_video(directory: &Path) -> Option<PathBuf> {
        make_test_video_from(
            directory,
            "preview.mp4",
            "testsrc=size=320x240:rate=25:duration=1",
        )
    }

    /// Build a black clip so rendered subtitle pixels are the only bright ones.
    fn make_black_video(directory: &Path) -> Option<PathBuf> {
        make_test_video_from(
            directory,
            "black.mp4",
            "color=c=black:size=320x240:rate=25:duration=1",
        )
    }

    /// Build a one-second clip with the installed ffmpeg.
    ///
    /// `mpeg4` is an optional encoder in some builds, so a generation failure
    /// skips the integration test rather than turning a missing encoder into a
    /// product failure.
    fn make_test_video_from(directory: &Path, name: &str, source: &str) -> Option<PathBuf> {
        let path = directory.join(name);
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin", "-v", "error", "-f", "lavfi", "-i", source, "-c:v", "mpeg4", "-y",
            ])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        (status.is_ok_and(|status| status.success()) && path.is_file()).then_some(path)
    }

    fn has_subtitles_filter() -> bool {
        Command::new("ffmpeg")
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

    #[test]
    fn a_png_frame_is_a_valid_image_when_ffmpeg_is_installed() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable("png frame test: the tools are not installed");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(path) = make_test_video(directory.path()) else {
            test_support::external_tool_unavailable(
                "png frame test: this build cannot encode mpeg4",
            );
            return;
        };

        let info = probe_video(&path).expect("the test clip probes");
        let png = extract_frame_png_with(&ffmpeg_path(), &path, &info, 400.0, 640, None)
            .expect("a png frame is extracted");
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        assert!(png.len() > 8 && (png.len() as u64) <= MAX_PNG_BYTES);

        // A time past the end yields no frame, which is a typed error rather
        // than an empty or truncated image.
        let error = extract_frame_png(&path, 60_000.0, 640).expect_err("no frame past the end");
        assert!(matches!(error, video_error::Error::Decode(_)), "{error:?}");
    }

    #[test]
    fn a_real_clip_probes_and_yields_a_frame_when_ffmpeg_is_installed() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable(
                "ffmpeg preview test: the tools are not installed",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(path) = make_test_video(directory.path()) else {
            test_support::external_tool_unavailable(
                "ffmpeg preview test: this build cannot encode mpeg4",
            );
            return;
        };

        let info = probe_video(&path).expect("the test clip probes");
        assert_eq!((info.width, info.height), (320, 240));
        assert!(info.duration_ms.is_some_and(|duration| duration > 0.0));
        assert!(info.frame_rate.is_some_and(|rate| rate > 0.0));

        let frame = extract_frame(&path, 500.0, 640).expect("a frame is extracted");
        assert_eq!((frame.width, frame.height), (320, 240));
        assert!(frame.is_well_formed());
        assert_eq!(frame.time_ms, 500.0);
        assert!(
            frame
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] > 0 || pixel[1] > 0 || pixel[2] > 0),
            "the test pattern is not entirely black"
        );
    }

    #[test]
    fn a_real_burn_renders_subtitle_pixels_when_ffmpeg_has_libass() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            test_support::external_tool_unavailable("burn-in test: the tools are not installed");
            return;
        }
        if !has_subtitles_filter() {
            test_support::external_tool_unavailable(
                "burn-in test: this ffmpeg has no subtitles filter",
            );
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(video) = make_black_video(directory.path()) else {
            test_support::external_tool_unavailable("burn-in test: this build cannot encode mpeg4");
            return;
        };

        // A directory and file name with filter metacharacters proves the
        // engine's neutral working copy is what ffmpeg sees.
        let awkward = directory.path().join("sub titles:take [1]");
        std::fs::create_dir(&awkward).expect("the awkward directory");
        let subtitles = awkward.join("captions 'one'.srt");
        std::fs::write(
            &subtitles,
            "1\n00:00:00,000 --> 00:00:00,900\nBURNED TEXT\n",
        )
        .expect("the subtitle fixture writes");
        let output = directory.path().join("burned.mp4");

        burn_subtitles(&video, &subtitles, &output).expect("the real burn writes a video");
        let info = probe_video(&output).expect("the burned video probes");
        assert_eq!((info.width, info.height), (320, 240));
        assert!(info.duration_ms.is_some_and(|duration| duration > 0.0));

        let frame = extract_frame(&output, 400.0, 640).expect("a burned frame extracts");
        let bright = frame
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] > 160 && pixel[1] > 160 && pixel[2] > 160)
            .count();
        assert!(
            bright > 100,
            "the burn should render visible white text, found {bright} bright pixels"
        );
    }

    /// Read the pid a slow tool recorded, bounded like every other read.
    #[cfg(unix)]
    fn read_pid(path: &Path) -> String {
        let file = std::fs::File::open(path).expect("the slow tool recorded its pid");
        String::from_utf8_lossy(&read_capped(file, 64))
            .trim()
            .to_string()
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

    /// Whether a spawn error is the overlay-filesystem transient a hosted
    /// runner can answer for a just-published script.
    #[cfg(unix)]
    fn is_text_busy_spawn(error: &video_error::Error) -> bool {
        matches!(error, video_error::Error::Spawn { message, .. } if message.contains("Text file busy"))
    }

    #[cfg(unix)]
    #[test]
    fn a_cancelled_probe_stops_the_tool_and_kills_it() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let (tool, pid_file) = slow_tool(directory.path(), "slowprobe");
        let media = directory.path().join("media.mp4");
        std::fs::write(&media, b"not really a video").expect("the placeholder writes");

        let cancel = Cancel::new();
        let worker = cancel.clone();
        let probe = std::thread::spawn(move || {
            test_support::retry_while_text_busy(
                || probe_video_with(&tool, &media, Some(&worker)),
                is_text_busy_spawn,
            )
        });

        for _ in 0..500 {
            if pid_file.is_file() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        cancel.cancel();

        let started = Instant::now();
        let error = probe
            .join()
            .expect("the worker returns")
            .expect_err("the cancelled probe answers");
        assert!(
            matches!(error, video_error::Error::Cancelled { tool: "ffprobe" }),
            "{error:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        let pid = read_pid(&pid_file);
        let alive = Command::new("kill")
            .arg("-0")
            .arg(&pid)
            .status()
            .is_ok_and(|status| status.success());
        assert!(!alive, "the tool {pid} is still running");
    }

    #[test]
    fn a_cancelled_probe_refuses_before_spawning_a_child() {
        let cancel = Cancel::new();
        cancel.cancel();

        // A binary that does not exist: had the flag not been checked first,
        // the answer would be ToolNotFound rather than a refusal to run.
        let error = probe_video_with(
            Path::new("subtitle-rust-no-such-ffprobe"),
            Path::new("a.mp4"),
            Some(&cancel),
        )
        .expect_err("the flag was set before the call");
        assert!(
            matches!(error, video_error::Error::Cancelled { tool: "ffprobe" }),
            "{error:?}"
        );
    }

    #[test]
    fn a_cancelled_frame_extraction_refuses_before_a_probe_is_spawned() {
        let cancel = Cancel::new();
        cancel.cancel();

        let error = extract_frame_cancellable(Path::new("a.mp4"), 0.0, 640, &cancel)
            .expect_err("the flag was set before the call");
        assert!(
            matches!(error, video_error::Error::Cancelled { tool: "ffprobe" }),
            "{error:?}"
        );
    }

    #[test]
    fn a_cancelled_burn_refuses_after_its_checks() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let input = directory.path().join("in.mp4");
        let subtitles = directory.path().join("in.srt");
        let output = directory.path().join("out.mp4");
        std::fs::write(&input, b"not really a video").expect("the placeholder writes");
        std::fs::write(&subtitles, b"1\n00:00:00,000 --> 00:00:01,000\nx\n")
            .expect("the fixture writes");

        let cancel = Cancel::new();
        cancel.cancel();
        let error = burn_subtitles_cancellable(&input, &subtitles, &output, &cancel)
            .expect_err("the flag was set before the call");
        assert!(
            matches!(error, video_error::Error::Cancelled { tool: "ffmpeg" }),
            "{error:?}"
        );
    }
}
