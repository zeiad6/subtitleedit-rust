# Integration State

Current branch, verification and PR state for the active slice. Historical
wave records remain in `CURRENT_STATE.md`, `AGENT_EXECUTION_LOG.md` and
`AGENT_TASK_REGISTRY.md`.

## Wave 11 playback slice — 2026-12-18

| Field | State |
|---|---|
| Base | `04e9580` on `engineering/wave11-integration` (one commit after `origin/engineering/wave10-teletext-l10n` at `50aca8f`, the draft PR #35 head) |
| Working branch | `engineering/wave11-playback` in `/tmp/opencode/subtitleedit-w11-playback` |
| Code commit | `5142d93` — `feat(playback): stream real RGBA video frames through ffmpeg` |
| Draft PR | #42 (base `main`); not merged, no tag, no release publication |
| Out-of-scope worktrees | `/tmp/opencode/subtitleedit-w11-csv`, `/tmp/opencode/subtitleedit-w11-chapters`, `/tmp/opencode/subtitleedit-w11-sony` — untouched |

### Changed

- `crates/video-engine/src/playback.rs`: real
  `decode_frame_stream`/`decode_frame_stream_cancellable` through an ffmpeg
  rawvideo pipe with `showinfo` PTS, width cap without upscaling, validated
  duration cap and EOS, bounded queue/chunk/PTS channels, cancellation and
  generation invalidation with process-group termination,
  `decode_frame_stream_with`, `VideoSinkError::{ToolNotFound, Decode}` and
  `From<video_error::Error>`; 9 new decode tests.
- `crates/media-pipeline/src/lib.rs`: `PlaybackEngine::start_video_decode`
  worker path over the existing queue/presentation types; 2 new tests.
- `crates/video-engine/src/lib.rs`: crate docs updated.
- `README.md`, `CHANGELOG.md`, `AUDIT/` records for this slice.

### Local verification at `5142d93`

Platform: Linux aarch64 (Ubuntu 26.04.1 PRoot on Android/Termux), `rustc 1.100.0` / `cargo 1.100.0`, `ffmpeg`/`ffprobe` 8.0.1-3ubuntu2.

- `cargo fmt --check --all`: exit 0.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0.
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`: exit 0.
- `cargo test --workspace --locked --no-fail-fast`: **1385 passed, 0 failed,
  0 ignored over 65 result lines** (was 1375 before this slice; +10 tests).
  `video-engine`: 55 passed (24 in `playback::tests`); `media-pipeline`: 19
  passed.
- `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1 cargo test --workspace --locked --exclude asr-engine --exclude tts-engine -- --nocapture` passes **1311 tests over 61 result lines (0 failed, 0 ignored, no skip)**;
- `cargo audit --file Cargo.lock` exits 0 with 2 allowed warnings (`ttf-parser 0.25.1` unmaintained, `lru 0.16.4` unsound); `cargo deny check` exits 0 (`advisories ok, bans ok, licenses ok, sources ok`); `gitleaks git --no-banner --redact --log-opts="HEAD" .` scans 306 commits / 6.86 MB with no leaks.

### Hosted verification

Hosted runs at `5142d93` on draft PR #42
(https://github.com/zeiad6/subtitleedit-rust/pull/42):

- CI `50407154283`: 12/12 green (fmt; clippy, check and test on Ubuntu,
  Windows and macOS; desktop; media-ocr);
- Security `50407393492`: 5/5 green (gitleaks, CodeQL, audit, deny, SBOM);
- Fuzz `50407409053`: `fuzz-smoke` green;
- Release dry run `50407420359`: four target builds, SBOM and dry-run release
  green. No merge to `main`, no tag and no release publication.

### Limits and next steps

- Desktop playback transport, seeking, audio device output and A/V
  synchronization remain unwired (D-018); no hardware decode and no real-time
  performance claim. `crates/security/WAVE8_SECURITY_REVIEW.md` and the
  dated `MEDIA_PLAYBACK_EVALUATION.md` remain historical records.
- Next slice owners can build on `PlaybackEngine::start_video_decode` and the
  frame queue; the original Wave 11 CSV/TSV, chapters and Sony work is not
  touched here.
