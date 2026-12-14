# Current State Report — ZeidexSoft Subtitle Edit (Rust)

Snapshot: **2026-12-14**, host Linux x86_64, branch
`engineering/wave5-ocr-timeline` based on `3748444`, code head `bfe260c`
(`ab626d5` plus the review fixes), toolchain `1.100.0` from
`rust-toolchain.toml`. The wave is committed on the branch; nothing is pushed.
Every status below was produced by running the command named in the Evidence
column on this host, or by reading the file it names. Nothing is carried over
from a previous report without re-measuring it.

Statuses: **VERIFIED**, **PARTIALLY VERIFIED**, **UNVERIFIED**, **BLOCKED**,
**NOT IMPLEMENTED**.

This page is the coordinator's answer to "what is true right now"; it is the
index into the detailed records named at the end.

## A. Gates run on this branch

| Command | Result | Measured output |
|---|---|---|
| `cargo fmt --all -- --check` | VERIFIED PASS | exit 0, no findings |
| `cargo check --workspace --all-targets --locked` | VERIFIED PASS | `Finished dev profile ... in 7.55s`, exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | VERIFIED PASS | `Finished dev profile ... in 4.89s`, exit 0 |
| `cargo test --workspace --locked` | VERIFIED PASS | **956 passed, 0 failed, 0 ignored**, summed over 62 `test result:` lines, all `ok` |

The baseline at `3748444` measured 934 passed, 0 failed, 0 ignored. The
22-test increase is the new coverage listed under B. The tests that need real
tools found them on this host: ffmpeg 9.0.2, ffprobe 9.0.2, Tesseract 5.5.4.

Test distribution, summed by suite from the same run:

| Suite | Tests | | Suite | Tests |
|---|---|---|---|---|
| subtitle-formats (unit + fixtures) | 408 | | audio-engine | 12 |
| subtitle-edit-desktop | 160 | | core | 12 |
| ai-orchestrator | 53 | | translation-engine | 12 |
| subtitle-engine | 51 | | settings | 10 |
| model-manager | 41 | | application | 8 |
| video-engine | 31 | | database | 7 |
| cloud-providers | 26 | | forced-alignment | 7 |
| ocr-engine (unit + tesseract) | 22 | | testing (helpers + round-trip) | 9 |
| asr-engine | 21 | | security | 5 |
| media-pipeline | 17 | | tts-engine | 5 |
| subtitle-edit-cli (unit + cli) | 16 | | ui-components | 5 |
| | | | diarization | 4 |
| | | | subtitle-timing | 4 |
| | | | gpu-runtime | 3 |
| | | | plugin-system | 3 |
| | | | model-runtime | 2 |
| | | | local-providers | 2 |

Sum: 956. **No test is skipped or ignored** (0 ignored, 0 filtered out). The
`media-pipeline` figure includes the real ffmpeg burn plus Tesseract read-back
of two cues.

## B. What this wave changed

| Item | Status | Evidence / exact limit |
|---|---|---|
| OCR at each cue's own time (D-017) | VERIFIED locally | `media_pipeline::ocr_embedded_subtitles` / `_cancellable` probes the video once, samples a PNG at each cue's midpoint, recognises it and replaces only that cue's text. Times, numbers and other fields are preserved; no time is inferred from the picture |
| Limits and failure behaviour | VERIFIED | 500 sampled cues, 1,280-pixel sample width, 4,000 characters per cue; cues outside the declared duration and non-positive spans are skipped; empty reads clear the cue and are counted; text is truncated at a character boundary; cancellation returns `Cancelled` and leaves the document unchanged; the document is written only after every sample succeeds |
| Frame extraction | VERIFIED | `video_engine::extract_frame_png` / `_with` / `_cancellable` produce a complete PNG (signature and IEND) capped at 16 MiB and use the existing `SUBTITLE_RUST_FFMPEG` seam |
| Desktop surface | VERIFIED locally | The OCR panel's "Read cues from video" runs off the UI thread, drops a stale generation, reports sampled/recognised/empty/skipped counts and applies all changed texts as one undo step through `Document::replace_texts`; a cue the user edits during the pass keeps its text; a new document, opened file, restored draft or media file cancels the pass and invalidates its result; failure or cancel leaves the document untouched. 2 OCR wrapper tests and 6 app wiring tests |
| Real end-to-end proof | VERIFIED locally | One test burns `HELLO WORLD` and `SECOND LINE` into a 320x240 video with ffmpeg, runs the timeline pass and reads both back with Tesseract; the suite skips when a tool or encoder is absent, and the CI integration job provisions them |

## C. Product surface, status by area

| Area | Status | Evidence / exact limit |
|---|---|---|
| Subtitle formats | **PARTIALLY VERIFIED** | 55 families cover 67 of 429 C# identifiers (`AUDIT/FEATURE_PARITY.md`); 362 identifiers have no Rust implementation. Every shipped family has detection and round-trip tests |
| Batch CLI | VERIFIED | `subtitle-edit-cli formats/info/convert`; 16 tests; binary STL input and output |
| Desktop editing | VERIFIED, limited | open/save, search/replace, timing, split/merge, undo/redo, preferences, autosave recovery, drag-and-drop, burn-in export; 160 tests. No playback or audio output |
| Media panel | VERIFIED, limited | ffprobe metadata and tracks, ffmpeg waveform, still RGBA frame, cue timeline, hard-subtitle export and embedded-subtitle extraction; no playback (D-018) |
| Local OCR | VERIFIED, limited | real Tesseract 5.5.4 over a committed PNG and over video frames burned for the test; the panel inserts timed cues from an image or re-reads each existing cue's text from the loaded video as one undo step. No automatic sync or keyframe discovery; no ASR/TTS runtime (D-017) |
| AI plumbing | VERIFIED for the transport | eight provider traits, privacy gate, invoker, router with call timeout and jittered retry, durable model store, one OpenAI-compatible adapter with TLS, refused redirects, size caps and incremental UTF-8 |
| Live AI inference | **UNVERIFIED** | no paid or hosted endpoint is exercised; the adapter is tested against the crate's loopback server only |
| Local ASR/TTS execution | **NOT IMPLEMENTED** | profiles are configuration; no runtime adapter executes |
| Installers and signing | **NOT IMPLEMENTED** | portable archives and SBOMs built on four hosted targets in dry runs; no MSI/dmg/deb/rpm, no signing |
| Cross-platform runtime | **UNVERIFIED** | hosted CI compiles and tests Ubuntu, Windows and macOS; only Linux launches the shell headlessly |
| Independent review | VERIFIED for the named boundaries | genuine child session of `nvidia/nvidia/nemotron-3-ultra-550b-a55b`, 2026-12-14, CLEAN on the disclosure, offline, keyring, downloader, parser and cancellation boundaries; MAIN spot-checked the two highest-blast-radius claims. A whole-repository pass is still outstanding |
| Hosted CI at this head | **NOT VERIFIED** | no run exists at this branch head. The last green CI/Security/Fuzz sets belong to earlier heads and are recorded in `AUDIT/CURRENT_STATE.md` |
| Hosted Release | NOT VERIFIED | the `release` job is tag-gated and has never run; no `SHA256SUMS` or attestation exists |

## D. Blockers carried into this cycle

1. 362 C# format identifiers unimplemented — the largest gap this environment
   can close without new hardware or credentials.
2. Local ASR and TTS runtimes need licensed models; no adapter executes. OCR
   timing is now closed; automatic sync and keyframe-driven cue discovery are
   still unbuilt (D-017).
3. Media playback and audio output (D-018).
4. Installers, signing and tag-gated publication.
5. Live-provider and GPU validation need credentials and hardware the
   permitted runners do not have.
6. The upstream credential needs its owner's rotation; this repository cannot
   remove it from upstream history.
7. Windows/macOS desktop runtime behaviour is unmeasured on a real display.
8. SonarCloud's check is red or cancelled for a reason its dashboard will not
   show without credentials; the known complexity findings are fixed and its
   issue list is empty, but the gate is not called green.
9. A whole-repository independent review still needs a reviewer with quota.
10. The validation render cost is unmeasured and no fixer reorders a wrongly
    ordered document (D-053); D-054's literal-brace defect is fixed.

## E. Where the detail lives

| Question | Page |
|---|---|
| Every open defect with its state | `AUDIT/DEFECT_REGISTER.md` |
| Per-area implementation detail and exact limits | `AUDIT/IMPLEMENTATION_STATUS.md` |
| The 429-identifier format matrix | `AUDIT/FEATURE_PARITY.md` |
| Gate history and hosted run IDs | `AUDIT/CURRENT_STATE.md` |
| Remaining workstreams and acceptance | `AUDIT/MASTER_COMPLETION_PLAN.md` |
| Wave and agent history | `AUDIT/AGENT_TASK_REGISTRY.md`, `AUDIT/AGENT_REPORTS.md` |
| Technical debt register | `AUDIT/TECHNICAL_DEBT.md` |
| Verified toolchain and missing tools | `AUDIT/DEVELOPMENT_TOOLCHAIN.md` |
| Model availability, measured | `AUDIT/MODEL_AVAILABILITY.md` |
| Security posture and the independent review | `AUDIT/SECURITY_REVIEW.md` |
| Release readiness | `AUDIT/RELEASE_READINESS.md` |
