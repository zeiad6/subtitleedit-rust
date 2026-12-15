//! Hard-subtitle export for the editor.
//!
//! The current document is serialised to SRT under a private temporary
//! directory and ffmpeg burns it into a copy of the loaded video. The original
//! video is never replaced, and the temporary subtitle is removed whether the
//! pass succeeds or fails.
//!
//! # Limits
//!
//! - The video is re-encoded; the audio stream is copied.
//! - The installed ffmpeg must include the `subtitles` filter (libass).
//! - Styling is whatever the SRT writer preserves; ASS-only styling is not
//!   rendered unless it survives the document's text conversion.
//! - The pass is synchronous and must run from a background task.

use core::Cancel;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use subtitle_formats::SubtitleFormat;
use subtitle_formats::formats::Srt;

/// What one successful burn produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BurnReport {
    /// The video file that was written.
    pub output: PathBuf,
    /// The number of cues handed to ffmpeg.
    pub cues: usize,
}

/// Burn `subtitle` into `input`, writing a new file at `output`.
///
/// Refuses an empty document and an output that is the input. A failure from
/// the SRT writer, the temporary directory or ffmpeg is returned as text for
/// the panel; no partial subtitle file is left behind.
pub fn burn(
    subtitle: &subtitle_formats::Subtitle,
    input: &Path,
    output: &Path,
    cancel: &Cancel,
) -> Result<BurnReport, String> {
    if subtitle.paragraphs.is_empty() {
        return Err("the document has no cues to burn".to_string());
    }
    if input == output {
        return Err("choose an output file other than the source video".to_string());
    }
    let srt = Srt
        .to_text(subtitle, String::new())
        .map_err(|error| format!("the cues could not be written as SRT: {error}"))?;
    if srt.trim().is_empty() {
        return Err("the document produced no subtitle text".to_string());
    }

    let workspace = Workspace::new()?;
    let subtitles = workspace.path.join("captions.srt");
    fs::write(&subtitles, srt).map_err(|error| format!("the temporary SRT: {error}"))?;
    video_engine::burn_subtitles_cancellable(input, &subtitles, output, cancel)
        .map_err(|error| error.to_string())?;
    Ok(BurnReport {
        output: output.to_path_buf(),
        cues: subtitle.paragraphs.len(),
    })
}

/// A private temporary directory removed on drop.
struct Workspace {
    path: PathBuf,
}

impl Workspace {
    fn new() -> Result<Self, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        for _ in 0..16 {
            let path = std::env::temp_dir().join(format!(
                "subtitle-rust-export-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!("could not create an export directory: {error}"));
                }
            }
        }
        Err("could not create an export directory after 16 attempts".to_string())
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{Paragraph, TimeCode};
    use std::process::{Command, Stdio};

    fn sample_subtitle() -> subtitle_formats::Subtitle {
        let mut subtitle = subtitle_formats::Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "BURNED TEXT",
            TimeCode::new(0.0),
            TimeCode::new(900.0),
        ));
        subtitle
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

    fn make_black_video(directory: &Path) -> Option<PathBuf> {
        let path = directory.join("source.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:size=320x240:rate=25:duration=1",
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
    fn a_cancelled_burn_refuses_after_its_checks() {
        let directory = tempfile::tempdir().expect("a temp dir");
        let input = directory.path().join("in.mp4");
        let output = directory.path().join("out.mp4");
        std::fs::write(&input, b"not really a video").expect("the placeholder writes");

        let cancel = Cancel::new();
        cancel.cancel();
        let error = burn(&sample_subtitle(), &input, &output, &cancel)
            .expect_err("the flag was set before the call");
        assert!(error.contains("cancelled"), "{error}");
    }

    #[test]
    fn an_empty_document_and_same_output_are_refused_before_ffmpeg_runs() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("movie.mp4");
        std::fs::write(&input, b"placeholder").expect("the placeholder writes");

        let empty = subtitle_formats::Subtitle::empty();
        assert!(
            burn(
                &empty,
                &input,
                &directory.path().join("out.mp4"),
                &Cancel::new()
            )
            .is_err()
        );
        assert!(
            burn(&sample_subtitle(), &input, &input, &Cancel::new())
                .expect_err("the source cannot be replaced")
                .contains("other than the source")
        );
        assert!(
            burn(
                &sample_subtitle(),
                &input,
                &directory.path().join("out.mp4"),
                &Cancel::new()
            )
            .is_err()
        );
    }

    #[test]
    fn a_real_export_burns_the_document_into_a_new_video() {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            eprintln!("skipping the export test: the tools are not installed");
            return;
        }
        if !has_subtitles_filter() {
            eprintln!("skipping the export test: this ffmpeg has no subtitles filter");
            return;
        }
        let directory = tempfile::tempdir().expect("a temp directory");
        let Some(input) = make_black_video(directory.path()) else {
            eprintln!("skipping the export test: this build cannot encode mpeg4");
            return;
        };
        let output = directory.path().join("exported.mp4");

        let report = burn(&sample_subtitle(), &input, &output, &Cancel::new())
            .expect("the export writes a video");
        assert_eq!(report.cues, 1);
        assert_eq!(report.output, output);
        assert!(output.is_file());
        assert!(input.is_file(), "the source video is left untouched");

        let info = video_engine::probe_video(&output).expect("the export probes");
        assert_eq!((info.width, info.height), (320, 240));
        let frame = video_engine::extract_frame(&output, 400.0, 640)
            .expect("a frame of the export extracts");
        let bright = frame
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] > 160 && pixel[1] > 160 && pixel[2] > 160)
            .count();
        assert!(
            bright > 100,
            "the burned subtitle should be visible, found {bright} bright pixels"
        );
    }
}
