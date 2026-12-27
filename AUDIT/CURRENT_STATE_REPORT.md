# Current State Report — ZeidexSoft Subtitle Edit (Rust)

> **Superseded (Wave 23, 2026-12-27):** the latest code state is
> `main@bf910d3` (PR #62 merge, 2026-12-27T08:14:50Z). See the top of
> `AUDIT/CURRENT_STATE.md`,
> `AUDIT/WAVE23_FINAL_REPORT.md` and `AUDIT/WAVE23_BLOCKER_REGISTRY.md`. The
> Wave 23 change adds the desktop design system (`apps/desktop/src/theme.rs`),
> restyled shell and all seven panels, project-scoped design/UX skills,
> 11 real release screenshots and a 14.2 s demo (GIF/MP4/WebM + poster);
> local gate **2891 passed, 0 failed, 0 ignored**; hosted runs on
> `main@bf910d3`: CI `52079992364` 11/11, Arabic
> `52079992401` PASS, Security `52080091451` 5/5 PASS, Fuzz
> `52080098531` PASS, tagless Release dry run `52080105051`
> 6/6 PASS. No tag or release exists (D-033).
>
> **Earlier supersession (Wave 22, 2026-12-27):** the latest code state is
> `main@16fa6e2` (PR #60 merge) on hosted CI `52055319178` 11/11, Arabic
> benchmark `52055319208`, Security `52055404824` 5/5, Fuzz `52055412459`,
> tagless Release dry run `52055396723` 6/6 with `release-validation` artifact
> verified 38/38; local gate **2888 passed, 0 failed, 0 ignored**. See the top
> of `AUDIT/CURRENT_STATE.md`, `AUDIT/WAVE22_FINAL_REPORT.md` and
> `AUDIT/WAVE22_BLOCKER_REGISTRY.md`. The body of this report is the earlier
> snapshot and is not rewritten.
>
> **Earlier supersession:** Wave 19 head `67cb620` recorded at the top of
> `AUDIT/CURRENT_STATE.md` (2026-12-23: macOS CI consolidation `e2e10c9`,
> hosted `macos` job green in run `51462583003`, final hosted run
> `51466631745` 11/11 green, D-028 external HTTPS proof
> `5a1e738` plus guard-safe message `67cb620`, D-025 Arabic ASR measurement
> `22fb52f`, local gate 2787 tests, gitleaks 434 commits no leaks), and by the
> Wave 18 snapshot in
> `AUDIT/CURRENT_STATE.md` (2026-12-21/22, branch `engineering/wave12-integration`
> after the Wave 16 merges, the Wave 17 named formats A, named batch B,
> CANVASs SSTG1, Blu-ray TextST, Unknown 37–47, ARIB B-36/B24 and
> Unknown 103–108, and the Wave 18 audit reconciliation); the body of this
> report is the earlier snapshot and is not rewritten:
> **418 registrations (394 text, 24 binary), 371 writable, 47 read-only**,
> covering **418 distinct of 429 C# identifiers (11 remain: 8 helper/base and
> 3 implemented but intentionally unregistered; no duplicate matrix
> identifiers)**. Wave 17 adds named formats A (AbcIViewer,
> AdobeAfterEffectsFtme, Cappella, CaptionAssistant and read-only CaptionsInc
> at `7c07022`), named batch B (GpacTtxt, Dost, Drtic, Eeg708, Footage, Fte at
> `99c9967`), the read-only binary CANVASs SSTG1 (CanvassSstg1 at
> `0aedd82`), the read-only Blu-ray TextST reader (`.m2ts`, `7976d18`),
> Unknown 37–47 (`4b2b55c`), the read-only `ARIB` B-36 reader with its B24
> decoder (`fe47fee`, wired at `b5c573e`) and Unknown 103–108 (`a6b5b7d`,
> wired at `b5c573e`). Wave 16 merges E3b (IaiSub, OpenDVT, Oresme Docx
> document), U2 (Unknown 48–58), U6 (Unknown 93–99/101), U5 (Unknown
> 81/83–92), M2 (Grid 608, InqScribe 1.1, nVivo transcript, Otter AI
> transcription, PE2, Smart Titler, TED Caption 2.0, TSB4, Titra, Wincaps W32
> and Zero G), U3 (Unknown 59–69), U4 (Unknown 70–80) and Belle Nuit
> Subtitler (`.stp`), plus
> `SamiYouTube` and the
> `SAMI`/`Netflix IMSC 1.1 Japanese`/`Scenarist Closed Captions` identifier
> corrections; Wave 14/15 code head `afaf8fa` passed the local workspace
> gate (**2394 tests**; strict media-ocr-equivalent 2319), and the
> reconciliation at `aee9465` passed the local workspace gate (**2500
> tests**) with hosted CI `50709610755` 13/13. Hosted runs at
> `e804fd0` are CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz
> `50671984727` and Release `50671994762` 6/6; the earlier `c3cc6a6` runs are
> CI `50628542062` 13/13. The Wave 18 head `b740641` passes the local
> workspace gate (**2783 tests**; strict media-ocr-equivalent 2728 plus
> `asr-engine` 55) with fmt/clippy/rustdoc clean, `cargo audit` exit 0 with 2
> allowed warnings, `cargo deny check` exit 0 and gitleaks 424 commits /
> 12.03 MB no leaks; hosted CI `50952354809` at `b740641` is 13/13 green
> (`media-ocr` installed and version-proved `espeak-ng`, strict suite 2728
> passed, `asr-engine` 55 passed; the prior run `50935339004` at `7aaaed2`
> failed only on a flaky macOS cancellation test fixed at `b740641`). The
> Wave 18 follow-up head `32b75e7` passes the local workspace gate with
> **2786 tests** (strict media-ocr-equivalent 2728 plus `asr-engine` 58),
> fixes the real whisper.cpp v1.9.6 ASR contract (D-104) and adds an
> env-gated real ASR integration test that passes locally with tiny/base
> models and skips loudly in hosted CI; audit/deny exit 0, gitleaks 428
> commits / 12.13 MB no leaks, hosted CI `51425099897` at `32b75e7`: 13/13
> green in attempt 2 (attempt 1 cancelled `clippy (macos-latest)` without
> acquiring a macOS runner; only that job was rerun). The later head `d32898f`
> fixes the Windows parallel-test temp-name collision exposed by run
> `51430781003`; local gate remains **2786 tests** with audit/deny exit 0 and
> gitleaks 430 commits / 12.17 MB + 1.02 GB dir no leaks; hosted CI
> `51435388222` is 11/13 success with 2 `macos-latest` check/clippy jobs
> cancelled for runner non-acquisition (0 failed). The Wave 13 snapshot below
> remains the prior record.
>
> **Wave 13 snapshot (superseded for counts).** `engineering/wave12-integration` at `6db464c`: 152
> registrations (139 text, 13 binary), 144 writable, 8 read-only, covering 150
> distinct of 429 C# identifiers (279 remain). Wave 13 adds SCC roll-up caption
> loading, EBU STL header-only detection rejection, AWS Transcribe JSON and
> CCExtractor Timed Transcript formats, playback RGBA frame streaming, and CLI
> `edit`/`repair` with a benchmark harness. The integration branch passes the
> local workspace gate (1890 tests; strict media-ocr-equivalent 1816;
> `subtitle-formats` 1033; fmt/clippy/rustdoc clean; `cargo audit` exit 0 with
> 2 allowed warnings; `cargo deny check` exit 0; gitleaks 352 commits /
> 8.44 MB no leaks) and is pushed as draft PR #43; hosted runs at `6db464c`
> are recorded in `CURRENT_STATE.md`. Wave 12 was at `e22c2eb` (150
> registrations, 1847 tests, local only). This page remains the 2026-12-14
> coordinator snapshot.

Snapshot: **2026-12-14**, host Linux x86_64, branch
`engineering/wave5-ocr-timeline` based on `3748444`. The Wave 5 head is
`bfe260c` with docs at `cfae46c`; the Wave 6 code is `3878499` with the
cancellation-test fix at `7c769d8`, and the documentation is in the commit that
contains this page. Toolchain `1.100.0`
from `rust-toolchain.toml`. Nothing is pushed. Every status below was produced
by running the command named in the Evidence column on this host, or by reading
the file it names. Nothing is carried over from a previous report without
re-measuring it.

Statuses: **VERIFIED**, **PARTIALLY VERIFIED**, **UNVERIFIED**, **BLOCKED**,
**NOT IMPLEMENTED**.

This page is the coordinator's answer to "what is true right now"; it is the
index into the detailed records named at the end.

## A. Gates run on this branch

| Command | Result | Measured output |
|---|---|---|
| `cargo fmt --all -- --check` | VERIFIED PASS | exit 0, no findings |
| `cargo check --workspace --all-targets --locked` | VERIFIED PASS | `Finished dev profile ... in 2.37s`, exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | VERIFIED PASS | `Finished dev profile ... in 5.67s`, exit 0, zero warnings |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | VERIFIED PASS | `Finished dev profile ... in 8.34s`, exit 0, 29 documentation files generated |
| `cargo test --workspace --locked` | VERIFIED PASS | **994 passed, 0 failed, 0 ignored**, summed over 62 `test result:` lines, all `ok`, no `skipping the` line |
| `cargo audit --file Cargo.lock` | VERIFIED PASS | exit 0 at `3878499`; 2 allowed warnings (D-030, D-055) |
| `cargo deny check` | VERIFIED PASS | exit 0 at `3878499`: `advisories ok, bans ok, licenses ok, sources ok` |
| `gitleaks git --log-opts=HEAD` | VERIFIED PASS | 198 commits and 5.10 MB scanned at `3878499`, then 199 commits and 5.18 MB at `ca72dcc`; no leaks in either |

The Wave 5 head `bfe260c` measured 956 passed, 0 failed, 0 ignored. The 38-test
increase is the new coverage listed under B: 22 `audio-engine` sync tests, 15
desktop app wiring tests and one offset-format test. The tests that need real
tools found them on this host: ffmpeg 9.0.2, ffprobe 9.0.2, Tesseract 5.5.4.

Test distribution, summed by suite from the same run:

| Suite | Tests | | Suite | Tests |
|---|---|---|---|---|
| subtitle-formats (unit + fixtures) | 408 | | audio-engine | 34 |
| subtitle-edit-desktop | 176 | | core | 12 |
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

Sum: 994. **No test is skipped or ignored** (0 ignored, 0 filtered out). The
`media-pipeline` figure includes the real ffmpeg burn plus Tesseract read-back
of two cues; the `audio-engine` figure includes a generated WAV decoded by
ffmpeg that recovers a 1,500 ms shift.

## B. What this wave changed

| Item | Status | Evidence / exact limit |
|---|---|---|
| Constant-offset sync engine (D-017) | VERIFIED locally | `audio_engine::detect_sync_offset` / `_cancellable` and `analyze_sync_waveform` / `_cancellable` score every shift from -30 s to +30 s in waveform-bucket steps and return one offset plus coverage, baseline, margin, compared and ignored cue counts, detected speech duration, analysed audio duration and the decoder truncation flag. Nothing is written to the document |
| Speech mask and refusal | VERIFIED | P5 peak is the floor, P99 is the signal level, the active threshold sits between them; gaps of 150 ms or less are closed, then runs shorter than 50 ms are dropped. Prefix-sum scoring counts out-of-audio cue time as silence. Refuses with typed errors for missing/invalid audio, no amplitude contrast, fewer than two timed cues, fewer than two cues overlapping the audio, less than five seconds of cue time, a margin below 0.10 of the compared cue time over the best shift more than 500 ms away (capped at the largest difference that guard can produce), or less than 0.03 lift over the range average. The margin requirement is capped at the attainable difference for the guard: the sum over cues of `min(guard + 1, cue length)`. At most 5,000 cues are compared. A caller-built waveform uses its own bucket width, floored at 1 ms and capped at 5,000,000 buckets, and a bucket too coarse to keep a lag outside the 500 ms guard is refused; the ffmpeg decoder produces 10 ms buckets |
| Cancellation | VERIFIED | Checked before decoding, passed to the ffmpeg child and polled while scoring; a cancelled call returns `Cancelled` rather than a partial suggestion |
| Desktop surface | VERIFIED locally | The media panel's "Sync from audio" runs off the UI thread and shows the suggestion with coverage, baseline and margin; "Shift all cues" applies it through `Document::shift_all_timing` as one undo step, all-or-nothing, and does nothing for a zero offset. Cue times are fingerprinted at run start and checked on arrival and on apply, so a timing edit during the run wins. A new document, opened file, restored draft or media switch cancels the run and invalidates its result, and the panel's Cancel button stops the running pass without touching the cues. 15 app wiring tests and one `format_offset` test |
| Real end-to-end proof | VERIFIED locally | One `audio-engine` test generates a WAV with tone bursts, runs the real ffmpeg decode and recovers the 1,500 ms shift; the suite skips when ffmpeg is absent, and the CI integration job provisions it |
| Cancellation-test defect | FIXED | Four helpers wrote `echo $` instead of `echo $$`, so the PID file held `$` and `kill -0` failed on an invalid argument, making the assertion pass without proving the child died. All four write the real PID; the audio, OCR and video suites were re-run green with no such line |

## C. Product surface, status by area

| Area | Status | Evidence / exact limit |
|---|---|---|
| Subtitle formats | **PARTIALLY VERIFIED** | 55 families cover 67 of 429 C# identifiers (`AUDIT/FEATURE_PARITY.md`); 362 identifiers have no Rust implementation. Every shipped family has detection and round-trip tests |
| Batch CLI | VERIFIED | `subtitle-edit-cli formats/info/convert`; 16 tests; binary STL input and output |
| Desktop editing | VERIFIED, limited | open/save, search/replace, timing, split/merge, undo/redo, preferences, autosave recovery, drag-and-drop, burn-in export; 176 tests. No playback or audio output |
| Media panel | VERIFIED, limited | ffprobe metadata and tracks, ffmpeg waveform, still RGBA frame at the seek position or a supplied timestamp, keyframe-position listing, cue timeline, hard-subtitle export, embedded-subtitle extraction, and a constant-offset sync that suggests one shift and applies it in one undo step; no playback, audio output or keyframe sweep (D-018) |
| Local OCR | VERIFIED, limited | real Tesseract 5.5.4 over a committed PNG and over video frames burned for the test; the panel inserts timed cues from an image or re-reads the text of up to 500 eligible cues in document order from the loaded video as one undo step. No keyframe sweep, word-level alignment or ASR/TTS runtime (D-017) |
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
   timing and a global constant-offset sync are now wired; keyframe-driven cue
   discovery and word-level forced alignment are still unbuilt (D-017).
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
| Remaining workstreams and acceptance | `AUDIT/UPDATED_ROADMAP.md` |
| Wave and agent history | `AUDIT/AGENT_TASK_REGISTRY.md`, `AUDIT/AGENT_REPORTS.md` |
| Technical debt register | `AUDIT/TECHNICAL_DEBT.md` |
| Verified toolchain and missing tools | `AUDIT/DEVELOPMENT_TOOLCHAIN.md` |
| Model availability, measured | `AUDIT/MODEL_AVAILABILITY.md` |
| Security posture and the independent review | `AUDIT/SECURITY_REVIEW.md` |
| Release readiness | `AUDIT/RELEASE_READINESS.md` |

## F. Prioritized remaining work

The live P0–P3 queue, with evidence and acceptance criteria for each item, is
in `AUDIT/UPDATED_ROADMAP.md`. In summary:

- **P0**: push and run the hosted workflows at this head; rotate the exposed
  Google Lens credential (D-015); produce a signed installer with provenance
  (D-019). None can be closed by local work alone.
- **P1**: the remaining P0/P1 format families, video playback and audio output,
  a real ASR/TTS/alignment runtime, and Windows/macOS runtime verification.
- **P2**: drift correction and word timing, large-file benchmarks, Arabic RTL
  and accessibility, batch/settings screens, and a keyframe sweep.
- **P3**: the format long tail, GPU inference and diarization, auto-update and
  rollback, and access to the SonarCloud quality gate.
