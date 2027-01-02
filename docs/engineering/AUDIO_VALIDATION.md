# Audio Output Validation (D-018)

Status: **decoding, software transport, PCM sink tests and null-sink checks are
automated; audible output on physical speakers/headphones is NOT RUN in this
environment**. Software tests and virtual/null devices do not prove audible
sound on real hardware.

## 1. Verification levels

| Level | What is verified | Evidence | Status |
| --- | --- | --- | --- |
| L1 Decoding / PCM | Real ffmpeg decodes WAV/audio to PCM; bounded range/seek/cancel; invalid duration refused | `crates/audio-engine/src/playback.rs` tests (`a_real_wav_decodes_pcm_when_ffmpeg_installed`, `decode_pcm_stream_range_*`, cancellation/stale-generation tests); `crates/media-pipeline` player tests | Automated (requires ffmpeg; hosted `media-ocr` installs it) |
| L2 Software transport | Play/pause/resume/seek/stop, clock re-anchor, generation invalidation, bounded PCM queue backpressure/EOS, volume/rate state | `audio_engine::playback` `PlaybackClock`/`PcmQueue` tests; `media-pipeline` player presenter tests | Automated unit/integration |
| L3 PCM to sink API | `FakeAudioSink`/`NullAudioSink` receive exact PCM with pause/resume semantics; null sink drops samples cleanly | `FakeAudioSink`, `NullAudioSink` tests in `crates/audio-engine/src/playback.rs`; desktop `the_playback_transport_feeds_decoded_audio_to_its_sink` | Automated |
| L4 Player child transport | Real child process receives raw PCM stdin when an installed player exists (`aplay`/`paplay`/`pw-play`); pause/resume/stop child handling; missing program is a typed fallback to `NullAudioSink` | `ProcessAudioSink` tests (`the_process_sink_delivers_pcm_to_a_real_player_child`, `a_starts_process_sink_pauses_and_resumes_its_child`, `the_default_sink_selects_the_first_installed_player_or_none`); desktop `the_playback_transport_streams_decoded_pcm_to_a_real_player_child` | Automated with fake/real child; **no audible output** |
| L5 Virtual audio device | Route PCM into OS virtual device and capture/measure it (e.g., WAV capture, RMS/spectral check) | Not run; no virtual audio device installed/validated in this environment | **NOT_RUN** |
| L6 Physical hardware | Audible sound on real speakers/headphones, device selection, sync by ear | Manual plan below | **NOT RUN (BLOCKED: no audio hardware in headless environment)** |

Implementation summary:

- Desktop playback (`apps/desktop/src/media.rs`, `MediaPlayback`) opens the
  transport with `audio_engine::playback::default_audio_sink(sample_rate)`.
  The default sink probes PATH for `aplay`, `paplay` or `pw-play`
  (`ProcessAudioSink`) and falls back to `NullAudioSink` when none is present;
  the UI reports the sink state honestly rather than claiming audio played.
- `ProcessAudioSink` writes raw PCM (fixed sample rate/channels declared in
  its arguments) to the child's stdin and handles pause/resume/stop. The
  desktop transport integrates the audio presenter with the playback clock,
  seeking restarts decoding at the new position, and stale generations are
  dropped.
- Playback/transport errors are typed (`PlaybackError`) and surfaced; missing
  ffmpeg or player is handled without panic.

## 2. Automated deterministic coverage checklist

- [x] PCM decoding from a real WAV file when ffmpeg is installed (test skips
      itself only when the tool is absent; hosted `media-ocr` requires no
      skips).
- [x] Sample rate/channel layout passed to the sink (desktop constant
      `PLAYBACK_SAMPLE_RATE`; player arguments name format/rate/channels).
- [x] Seeking / range decode starts at requested position and stops at the
      cap without draining the file; invalid range refused.
- [x] Pause freezes presentation/clock; resume continues; stop ends; short
      clip reaches end-of-stream.
- [x] PCM queue bounded backpressure (push blocks when full, pop blocks when
      empty, cancellation wakes waiters, EOS).
- [x] Volume/playback state updates covered by unit tests where exposed; no
      OS mixer claim.
- [x] Stale generation/cancellation stops decode and ignores late results.
- [x] Resource cleanup: child sink stopped/killed and stdin closed on stop,
      drop and desktop close; missing player falls back to null sink.
- [x] Error handling: missing ffmpeg, invalid duration cap, child failure.
- [ ] Audible hardware output (manual, below).

## 3. Virtual audio device investigation

These are reproducible ways to move from L4 to L5 without physical speakers.
They are documented, **not executed** here (no audio server/device in the
hosted headless runner):

- **Linux:** PipeWire/PulseAudio null sink:
  `pactl load-module module-null-sink sink_name=subedit_capture` then set the
  default sink or run `paplay --device=subedit_capture`; record from
  `subedit_capture.monitor` with `parecord --device=subedit_capture.monitor
  capture.wav` and assert non-silent PCM/RMS/duration. Alternative ALSA
  loopback: `sudo modprobe snd-aloop` and use the loopback card. A headless
  container needs PulseAudio/PipeWire running with the null sink; install
  `pulseaudio-utils`/`pipewire-pulse` in a dedicated job.
- **Windows:** install a virtual audio cable driver (e.g., VB-Audio Virtual
  Cable / Virtual Audio Cable) on a disposable Windows VM, set it as default
  playback device, configure its recording endpoint as capture, play the
  fixture, and analyze the captured WAV (non-silent, expected sample
  rate/channels/duration, seek/pause gaps match). Driver installation and
  license acceptance must be handled by the validation environment; do not
  bundle drivers.
- **macOS:** install a virtual audio device (e.g., BlackHole) on a test Mac,
  route app output to it and record with QuickTime/ffmpeg avfoundation;
  assert non-silent PCM and expected timing.

A virtual-device capture proves PCM reaches the OS mixer/device path; it still
does not prove physical speaker/headphone audibility or hardware-specific
quirks.

## 4. Physical hardware manual test plan (L6)

Run on real Windows/macOS/Linux hardware with speakers or headphones. Record
host, OS version, audio device(s), sample rate, app version and pass/fail.

1. **Device discovery/selection:** list output devices (OS mixer and app
   selection if exposed); select built-in speakers, then wired headphones,
   then Bluetooth headset; verify playback follows the selected/default
   device without restarting the app.
2. **File/format matrix:** test at least a video with AAC stereo audio (MP4),
   an MP3, and a WAV (44.1 kHz and 48 kHz, mono and stereo). Load media,
   confirm duration/waveform and playhead are correct.
3. **Play/pause/resume:** start playback -> audible sound; pause -> silence
   and playhead stops; resume -> sound continues from the same position.
4. **Seek:** seek forward/backward while playing and while paused; audio
   starts at the target position aligned with subtitles (within ~100 ms by
   ear/visual check); repeated seeks do not overlap or leave stuck audio.
5. **Stop/close:** stop returns to start; closing media stops sound; closing
   app leaves no background player/audio and no stuck child process.
6. **Volume/mute:** verify app volume/mute (if exposed) and OS mixer changes;
   no clipping/distortion at normal levels.
7. **Rate/speed (if exposed):** verify pitch/tempo or disabled state is clear;
   no crash.
8. **Synchronization:** with subtitles visible, confirm cue changes align with
   speech; test after seek and after pause/resume; use an audio-sync test clip
   with known timing.
9. **Error handling:** select a corrupt/unsupported media file, missing file,
   device unplugged mid-playback, and a host with no audio device/player:
   app shows a readable error/fallback, remains responsive, no panic.
10. **Resource cleanup:** after repeated play/stop/seek and app shutdown, task
    manager/`ps` shows no leftover ffmpeg or player child; CPU idle returns to
    baseline.

Diagnostics to capture on failure: app version/build SHA, OS and audio
backend, device names and sample rate, ffmpeg version, selected player
(`aplay`/`paplay`/`pw-play`/null), console/app logs, and whether the issue
reproduces with a WAV file and another device.

## 5. Troubleshooting

- No sound but transport advances: check whether `default_audio_sink` selected
  `NullAudioSink` (no `aplay`/`paplay`/`pw-play` on PATH), OS output device,
  volume/mute, and whether ffmpeg produced PCM.
- Wrong speed/pitch: verify sample rate/channel arguments match the sink and
  source; try a 48 kHz stereo WAV.
- Seek misalignment: check decode-range restart and pause/resume clock tests;
  reproduce with a constant-tone/original-audio fixture.
- Child process left behind: inspect stop/drop paths and kill stale children;
  report as a bug with process list.
- Virtual device capture silent: confirm default sink/routing and recording
  permission (Linux `pulse`/`pipewire`, macOS microphone permission for the
  recorder, Windows exclusive-mode conflicts).

## 6. Blocker statement

Physical audible output and hardware device coverage remain **NOT RUN** and
blocked on audio hardware/interactive desktop availability. They are not
claimed as verified by the automated null/fake/process-child tests.
