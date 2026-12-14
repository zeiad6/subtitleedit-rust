# Media Playback Architecture Evaluation — 2026-12-14

Wave 3's largest remaining capability is playback: real-time video, audio
output and synchronized seeking with a subtitle overlay. This document is the
evaluation the mission requires *before* the architecture is chosen. It records
what is actually installed on the machine that builds this repository, what
each candidate would require, and the recommendation. No playback is
implemented by this document; D-018 stands.

## The requirement, from the mission

1. Real-time video playback. 2. Audio playback. 3. Synchronized audio/video
   seeking. 4. Subtitle overlay preview. 5. Accurate playhead position.
   6. Frame-accurate timing where supported. 7. Video stream selection.
   8. Audio track selection. 9. Embedded subtitle extraction. 10. MKV, MP4
   and other prioritized container workflows. 11. Keyframe extraction.
   12. Subtitle export and muxing. 13. Burn-in rendering. 14. Cancellation
   and process cleanup.

Items 7, 9 and 11 are delivered in the wave that merged this
(`video_engine::tracks`, PR #8). Items 1–6 and 14 are what this evaluation
gates.

## What this machine actually has

Measured, not assumed:

| Fact | Evidence |
|---|---|
| ffmpeg 9.0.2-6+b1 is installed and on `PATH` | `ffmpeg -version` |
| ffprobe is installed and on `PATH` | `ffprobe -version` |
| The installed ffmpeg carries the `subtitles` filter, `mpeg4`, `aac` and `mov_text` | `ffmpeg -hide_banner -filters`; the burn and caption-fixture tests run |
| Tesseract 5.5.4 is installed with `eng` data | `tesseract --version`; the OCR integration test runs |
| libmpv is **not** installed; no `mpv` binary, no headers, no `pkg-config` | `which mpv`, `ls /usr/include/mpv`, `pkg-config --exists mpv` |
| `libmpv-dev` is *available* from the distribution (0.42.0-3) but not installed | `apt-cache policy libmpv-dev` |
| The desktop renders through iced's `tiny-skia` backend | `apps/desktop/Cargo.toml`: `default-features = false, features = ["tiny-skia", …]` |
| iced runs its tasks on a real multi-thread tokio runtime | `iced_futures` `tokio` backend (established in wave 1) |
| No GPU, 4 logical CPUs, ~3 GiB RAM | this machine |

## Candidates

### A. libmpv (embed the player)

- **Cross-platform**: mpv builds on Linux, Windows and macOS. Linking it means
  building or shipping a native library for all three, plus its dependency
  stack (libavcodec, libavformat, libass, libbluray, libdvdnav, libplacebo,
  and more — see `apt-cache show libmpv-dev`).
- **Codec availability**: whatever the local libmpv was built with, and the
  application no longer controls which codecs exist.
- **Native dependency requirements**: a C library, a Rust binding
  (`libmpv-sys`-style unsafe FFI, against a workspace that forbids `unsafe`
  outside an audited seam), and a build step that compiles mpv from source
  where no package exists.
- **Licensing**: mpv is GPL-2.0-or-later as a whole. Debian packages its
  library in `main`, which means it is *distributable*, not that it is
  permissive: linking a GPL library into this MIT application means the
  combined work is offered under the GPL. The mission forbids bundling a GPL
  component without documenting the redistribution implications, and this
  application's licence is MIT. This is a first-order blocker, not a
  footnote.
- **Performance**: the best of the three: hardware decode, threaded audio,
  and demuxing in the library rather than through a pipe.
- **Maintainability**: mpv's API is a large C surface; every capability above
  becomes an FFI call with a lifetime the workspace has no `unsafe` budget
  for.
- **UI integration**: mpv renders to its own window or through OpenGL; iced's
  `tiny-skia` path has no GL context, so frames must be copied out as pixels
  anyway, which removes much of the rendering advantage.

### B. FFmpeg through a pipe (one long-lived process per playback)

- **Cross-platform**: the `ffmpeg` binary is resolved on `PATH`, exactly as
  `burn_subtitles`, `extract_frame` and `probe_video` already do. No new
  native dependency, no new build step, no new unsafe.
- **Codec availability**: the user's own ffmpeg decides, which is the same
  contract the burn and preview paths already have; a missing tool is a typed
  error, which this crate already models.
- **Native dependency requirements**: none beyond what is installed.
- **Licensing**: FFmpeg's own licence is a mix of LGPL-2.1+ and GPL-2.0+
  parts depending on the build; the application invokes an external binary
  the user already runs for export, so nothing is bundled or linked. The
  existing binary remains MIT.
- **Performance**: raw frames are copied through a pipe and rasterized by
  `tiny-skia` in software. For 320×240 previews that is comfortable; for
  1080p it is CPU-bound on a machine with no GPU, so the honest claim is
  "software preview", not "hardware playback".
- **Maintainability**: one `Command` per playback, the same `run_tool`
  seam, and the typed errors this crate already has. The work is process
  lifetime, cancellation and frame pacing.
- **UI integration**: frames already arrive as RGBA (`video_engine::Frame`),
  which is exactly what `image_widget` takes. The overlay is a paragraph
  drawn at `position_paragraph`, which already exists.

### C. A pure-Rust decoder

- No Rust crate decodes the codecs a user's media actually contains (H.264,
  HEVC, AV1) at the quality ffmpeg reaches; `symphonia` covers common audio
  only. This option does not meet the requirement, so it is not evaluated
  further.

## Recommendation

**Option B: FFmpeg through a pipe**, for these measured reasons:

1. It adds no native dependency to a workspace that forbids `unsafe`, and no
   GPL component to a MIT application.
2. It reuses the seam every other media operation in this repository already
   uses, so playback inherits the typed errors, the capped output and the
   `@input` substitution the review already approved.
3. iced's renderer takes the RGBA frames the engine already produces, so the
   overlay and the playhead need no new rendering architecture.

The costs are stated rather than hidden: software rasterization bounds the
resolution at which playback is smooth on a machine with no GPU, and the
frame rate is bounded by the pipe and the UI's redraw, so "real-time" here
means "as fast as a 1080p software pipeline can go on this hardware", which
has not been measured and must be measured before any performance claim.

Option A is not rejected for capability but for licence and integration: it
would put a GPL library inside a MIT application and still require copying
pixels into iced's software renderer. If playback later needs hardware decode,
the honest path is a separate licensed component with its own compliance
record, not a quiet dependency.

## What this evaluation gates

The next task, in dependency order:

1. A long-lived `ffmpeg` playback process with a typed lifetime: start, seek
   (a fresh process with `-ss`), pause, and cancel that terminates and reaps
   the child — which is also the remaining half of D-067.
2. Frame pacing into the UI through the existing `Frame` type, with the
   playhead derived from the frames that actually arrived rather than from a
   timer.
3. Audio: the decoded PCM is piped out; on a machine with no audio device
   library in the tree, this is the largest open question in the whole
   playback work and it is recorded here rather than assumed.

## Claims this document does not make

- No playback has been implemented, measured or benchmarked.
- No hardware decode is available or claimed.
- libmpv's licence position is stated as the standard reading of a GPL
  library linked into a non-GPL work; a lawyer's review is the only thing
  that would settle a redistribution, and no redistribution exists.