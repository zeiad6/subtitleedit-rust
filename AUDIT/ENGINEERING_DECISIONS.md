# Engineering Decisions

Durable decision log for the Rust Edition. Each entry records the choice, the
alternatives, and the evidence or constraint behind it. Entries are never
rewritten to match a later state; a superseding decision gets its own entry.

## Wave 11 playback slice — 2026-12-18 (`engineering/wave11-playback`)

Base: `04e9580` (`engineering/wave11-integration`, one commit past
`origin/engineering/wave10-teletext-l10n` at `50aca8f`). Owner: coordinator
(`opencode/deepseek-v4.1-flash-free`). Scope: continuous video decode in
`video-engine` and the engine-level `PlaybackEngine` start path in
`media-pipeline`; desktop playback transport and audio output are out of scope.

### ED-W11-01 — Continuous decode is an ffmpeg pipe with `showinfo` timestamps

- **Decision:** `video-engine::playback::decode_frame_stream_with` probes the
  first video stream once with `ffprobe` (`probe_video_with`), then runs one
  `ffmpeg` child that scales to at most the requested width and outputs raw
  RGBA `rawvideo` to stdout with `-fps_mode passthrough`. Presentation
  timestamps are read from ffmpeg's `showinfo` filter lines on stderr
  (`Parsed_showinfo... pts_time:<seconds>` -> milliseconds).
- **Alternatives rejected:** `ffmpeg-next`/libav* bindings or GStreamer would
  add native dependencies, `unsafe` FFI and a build step the workspace forbids;
  libmpv is GPL-2.0-or-later and not installed (`MEDIA_PLAYBACK_EVALUATION.md`,
  option B). Estimating PTS from a nominal frame rate without `showinfo` would
  silently misplace variable-frame-rate media.
- **Trade-off:** software scaling and pipe I/O make this a software preview
  path, not hardware decode. The stream can be slower than real time on large
  frames on this host; the API does not claim real-time rendering.

### ED-W11-02 — Bounded channels and the bounded queue carry all backpressure

- **Decision:** stdout bytes flow through a bounded `sync_channel` (8 chunks
  of 8192 bytes), parsed PTS values through a bounded `sync_channel` (64
  entries), and frames into the existing bounded `FrameQueue`. The frame
  assembler blocks on the queue and re-checks cancellation and the queue's
  generation every 50 ms while waiting.
- **Alternative rejected:** collecting stdout in memory or using an unbounded
  channel would let a long input exhaust memory independent of consumer speed.
- **Trade-off:** stderr is drained continuously by its own parser thread so
  ffmpeg cannot block on a full stderr pipe; only the diagnostic tail is kept,
  capped at 64 KiB.

### ED-W11-03 — Duration cap and invalid input are rejected before work or at the frame boundary

- **Decision:** `max_duration_ms` must be finite and strictly positive, checked
  before `ffprobe` runs. A decoded frame whose PTS reaches the cap is not
  pushed; the child is terminated and EOS is signalled once the stream ends
  cleanly at the cap. A missing or non-numeric PTS (`NOPTS`) advances the
  previous PTS (or the frame index from zero) by one frame duration derived
  from the probed frame rate, defaulting to 40 ms. Incomplete trailing frame
  bytes, missing timestamps, and non-zero ffmpeg exits are typed
  `VideoSinkError::Decode` errors, not EOS.

### ED-W11-04 — The tool seam is explicit for tests and resolved from the environment in production

- **Decision:** public `decode_frame_stream` and
  `decode_frame_stream_cancellable` keep their existing signatures and resolve
  `SUBTITLE_RUST_FFMPEG` / `SUBTITLE_RUST_FFPROBE` (falling back to `ffmpeg` /
  `ffprobe`). `decode_frame_stream_with(ffmpeg, ffprobe, ...)` accepts explicit
  paths so tests can cover a missing binary and ffprobe failures without
  mutating process environment variables. `VideoSinkError` gains
  `ToolNotFound { tool, path, variable }` and `Decode(String)`; a
  `From<video_error::Error>` conversion preserves `ToolNotFound`, maps
  `Cancelled` to `VideoSinkError::Cancelled`, and folds the rest into `Decode`.
- **Trade-off:** `decode_frame_stream_with` takes seven arguments, at the
  workspace's documented clippy threshold (`clippy.toml`), rather than
  introducing a builder or configuration struct for one call site.

### ED-W11-05 — Cancellation and generation invalidation terminate the child process group

- **Decision:** cancellation and queue generation changes are checked while
  draining chunks, while waiting for PTS values, while blocked on the queue,
  and while waiting for ffmpeg to exit. On cancellation or invalidation the
  child is terminated. On Unix the decoder starts ffmpeg in its own process
  group (`CommandExt::process_group(0)`) and a best-effort `kill -9 -<pid>`
  terminates the whole group, with `Child::kill` and `wait` as the portable
  fallback. The workspace forbids `unsafe` and has no direct `libc`
  dependency, so the group signal uses the system `kill` command.
- **Alternative rejected:** adding `libc` or `nix` for one `killpg` call would
  add a dependency and platform-specific code; a bare `Child::kill` can leave
  ffmpeg descendants running on Unix.
- **Known limit:** the command-based group kill is Unix-only; Windows and
  macOS behaviour beyond compilation is unverified locally (D-022).

### ED-W11-06 — `PlaybackEngine` starts the real decoder on a worker thread

- **Decision:** `media_pipeline::PlaybackEngine::start_video_decode` spawns a
  thread running `decode_frame_stream_cancellable` into the engine's existing
  queue and stores its handle so `wait` joins it. A video sink must be set
  first or `PlaybackEngineError::NoVideoStream` is returned. The existing
  `start_video_decode_fake` is kept, documented as the deterministic test
  driver, and remains the path used by tests that do not need ffmpeg.
- **Trade-off:** the engine-level wiring was added in this slice because it
  reuses the existing queue/sink/presentation types with no new dependencies
  and gives `video-engine`'s stream decoder a real integration test. The
  desktop media panel still has no transport controls; that UI work and audio
  output remain for a separate slice (D-018).

### ED-W11-07 — Real-tool tests follow the workspace's external-tool policy

- **Decision:** new tests that need ffmpeg/ffprobe create their fixture clips
  at test time and call `test_support::external_tool_unavailable` when the
  tools are absent, so they skip normally and fail under
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`. Tests cover real RGBA frames and
  PTS values, no upscaling, the duration cap and EOS, missing ffprobe, missing
  ffmpeg after probing, cancellation unblocking a full queue, generation
  invalidation, and the `PlaybackEngine` presentation path.
