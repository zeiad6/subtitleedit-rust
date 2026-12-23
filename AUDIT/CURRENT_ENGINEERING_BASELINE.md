# Current Engineering Baseline — 2026-12-14

> **Superseded** by the Wave 19 head `67cb620` recorded at the top of
> `AUDIT/CURRENT_STATE.md` (2026-12-23: macOS CI consolidation `e2e10c9`,
> hosted `macos` job green in run `51462583003`, final hosted run
> `51466631745` 11/11 green, D-028 external HTTPS proof
> `5a1e738` plus guard-safe message `67cb620`, D-025 Arabic ASR measurement
> `22fb52f`, local gate 2787 tests, gitleaks 434 commits no leaks), and by the
> Wave 18 snapshot in
> `AUDIT/CURRENT_STATE.md` (2026-12-21/22, branch `engineering/wave12-integration`
> after the Wave 16 merges, the Wave 17 named formats A, named batch B,
> CANVASs SSTG1, Blu-ray TextST, Unknown 37–47, ARIB B-36/B24 and
> Unknown 103–108, and the Wave 18 audit reconciliation); the tables below are
> the 2026-12-14 baseline and are not rewritten:
> **418 registrations (394 text, 24 binary), 371 writable, 47 read-only**,
> covering **418 distinct of 429 C# identifiers (11 remain: 8 helper/base and
> 3 implemented but intentionally unregistered; no duplicate matrix
> identifiers)**, from
> `AUDIT/FORMAT_CAPABILITY_MATRIX.json`. Wave 17 adds named formats A
> (`AbcIViewer`, `AdobeAfterEffectsFtme`, `Cappella`, `CaptionAssistant`,
> read-only `CaptionsInc` at `7c07022`), named batch B (`GpacTtxt`, `Dost`,
> `Drtic`, `Eeg708`, `Footage`, `Fte` at `99c9967`), the read-only binary
> CANVASs SSTG1 (`CanvassSstg1` at `0aedd82`), the read-only Blu-ray TextST
> reader (`.m2ts`, `7976d18`), Unknown 37–47 (`4b2b55c`), the read-only
> `ARIB` B-36 reader with its B24 decoder (`fe47fee`, wired at `b5c573e`) and
> Unknown 103–108 (`a6b5b7d`, wired at `b5c573e`). Wave
> 16 merges E3b (IaiSub, OpenDVT, Oresme Docx document), U2 (Unknown 48–58),
> U6 (Unknown 93–99/101), U5 (Unknown 81/83–92), M2 (Grid 608, InqScribe
> 1.1, nVivo transcript, Otter AI transcription, PE2, Smart Titler, TED
> Caption 2.0, TSB4, Titra, Wincaps W32 and Zero G), U3 (Unknown 59–69), U4
> (Unknown 70–80) and Belle Nuit Subtitler (`.stp`), plus `SamiYouTube` and
> the identifier corrections; Wave 14/15 code head
> `afaf8fa` passed the local gate: **2394 tests** (strict
> media-ocr-equivalent 2319; `subtitle-formats` 1442; desktop 268), and the
> reconciliation at `aee9465` passed the local gate (**2500 tests**) with
> hosted CI `50709610755` 13/13; fmt/
> clippy/rustdoc clean, `cargo audit` exit 0 with 2 allowed warnings, `cargo
> deny check` exit 0, gitleaks 389 commits / 10.33 MB no leaks. Hosted runs at
> `e804fd0` are CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz
> `50671984727` and Release `50671994762` 6/6; the earlier `c3cc6a6` runs are
> CI `50628542062` 13/13. The Wave 18 head `b740641` passes the local
> workspace gate: **2783 tests**, strict media-ocr-equivalent **2728** plus
> `asr-engine` 55; fmt/clippy/rustdoc clean; `cargo audit` exit 0 with 2
> allowed warnings; `cargo deny check` exit 0; gitleaks 424 commits / 12.03 MB
> no leaks; hosted CI `50952354809` at `b740641` is 13/13 green (`media-ocr`
> installed and version-proved `espeak-ng`, strict suite 2728 passed, `asr-engine`
> 55 passed; the prior run `50935339004` at `7aaaed2` failed only on a flaky
> macOS blocking-task cancellation test fixed at `b740641`). The Wave 18
> follow-up head `32b75e7` passes the local workspace gate with **2786 tests**
> (strict media-ocr-equivalent 2728 plus `asr-engine` 58), fixes the real
> whisper.cpp v1.9.6 ASR contract (D-104) and adds an env-gated real ASR
> integration test that passes locally with tiny/base models and skips loudly
> in hosted CI; audit/deny exit 0, gitleaks 428 commits / 12.13 MB no leaks,
> hosted CI `51425099897` at `32b75e7`: 13/13 green in attempt 2 (attempt 1
> cancelled `clippy (macos-latest)` without acquiring a macOS runner; only that
> job was rerun); `media-ocr` ran strict 2728 passed and `asr-engine` 58
> passed with the real-whisper skip published. The later head `d32898f` adds
> the Windows parallel-test temp-name counter fix (3 test helpers) after run
> `51430781003` exposed a collision; local gate remains **2786 tests** with
> audit/deny exit 0 and gitleaks 430 commits / 12.17 MB + 1.02 GB dir no leaks;
> hosted CI `51435388222` is 11/13 success with 2 `macos-latest`
> check/clippy jobs cancelled for runner non-acquisition (0 failed). The Wave
> 13 snapshot below is the prior record.
>
> **Wave 13 snapshot (superseded for counts).** `engineering/wave12-integration` at `6db464c`: 152
> registrations (139 text, 13 binary), 144 writable, 8 read-only, covering 150
> distinct of 429 C# identifiers (279 remain), from
> `AUDIT/FORMAT_CAPABILITY_MATRIX.json`. Wave 13 adds SCC roll-up caption
> loading, EBU STL header-only detection rejection, AWS Transcribe JSON and
> CCExtractor Timed Transcript formats, playback RGBA frame streaming, and CLI
> `edit`/`repair` with a benchmark harness. On the integration branch the local
> workspace gate passes (1890 tests; strict media-ocr-equivalent 1816;
> `subtitle-formats` 1033; fmt/clippy/rustdoc clean; `cargo audit` exit 0 with
> 2 allowed warnings; `cargo deny check` exit 0; gitleaks 352 commits /
> 8.44 MB no leaks); the branch is pushed as draft PR #43 and hosted runs at
> `6db464c` are recorded in `CURRENT_STATE.md`. Wave 12 was at `e22c2eb` (150
> registrations, 1847 tests, local only). The sections below remain the
> 2026-12-14 record.

The one authoritative current-state report. Where another document disagrees
with this one, this file is the measurement; the other document is history
attributed to its own commit.

## In flight

| Branch | What it changes | Measured here |
|---|---|---|
| `fix/tool-cancellation` | `core::Cancel` threaded through the video, audio-waveform and OCR wait loops and the desktop task areas, so a superseded task kills the child it started (D-067) | 932 tests passing, 0 failed, 0 ignored; fmt, clippy `-D warnings` and `cargo doc` with warnings denied all pass at the branch head |

## Head and gates

Merged to `main` as `7f6ea64` (PR #6); the work was done on
`fix/privacy-offline-disclosure` over thirteen commits based on `3a2f954`
(PR #5). All seven local gates pass at this head: `cargo fmt --all
--check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo test --workspace` (1058 tests, 0 failed,
0 ignored, 63 result lines), and `RUSTDOCFLAGS="-D warnings" cargo doc
--workspace --no-deps`. `cargo audit --file Cargo.lock` and `cargo deny check`
were not re-run in this wave; their last recorded state is in
`AUDIT/DEPENDENCY_AUDIT.md`, and no dependency was added except a path
dev-dependency on the new `crates/test-support` crate, which has no upstream
dependencies at all.

## What the wave-1 repairs changed

Four rules now hold where they did not before, and each is enforced at the
seam its documentation already described rather than by a new mechanism:

1. **The disclosure is its own decision.** `RegistryEntry::acknowledged` is
   no longer called automatically. The desktop marks an entry acknowledged
   only from a decision the preferences file records — the provider identity
   it named and the policy version it carried — and the invoker's gate refuses
   a remote call without it, before a credential is resolved or a cue is sent.
2. **Offline is a rule about destinations.** `Destination::stays_on_this_machine`
   is the switch's rule: in-process and verified loopback pass, everything
   else is refused. The default-on offline switch no longer breaks a local
   model.
3. **Credentials have a lifecycle.** `KeyringCredentials` delegates to a
   `CredentialStore` that the OS keyring and an in-memory fake both
   implement, with add, update, retrieve, delete and availability, a missing
   entry distinguished from an unavailable store, and no fallback to an
   environment variable.
4. **A transfer is bounded and detection is cheap.** A download runs under a
   ceiling whether or not its source declares a length, the store refuses an
   over-ceiling model before a download starts, and `Sptx` detection reads
   seventeen bytes instead of parsing the file.

Two structural repairs landed alongside them: the loopback test server is a
dev-dependency crate rather than public API, and no `Task::perform` body in
the desktop blocks an async worker on an external process.

## Counts at this head

| Measure | Value |
|---|---|
| Tests | 1058 passing, 0 failed, 0 ignored (63 result lines) |
| Text format registrations | 66 |
| Binary format registrations | 4 |
| Total registrations | 70 |
| Rust format families | 55 |
| C# identifiers covered | 67 of 429 (362 remaining) |
| Crates | 28 plus the CLI and desktop applications |

## Remaining known gaps, in priority order

| Gap | Where it stands |
|---|---|
| Child-process termination on cancellation | Closed on `fix/tool-cancellation` (D-067): the wait loops poll a `core::Cancel` flag and kill and reap the child; not merged yet, so the row stays until CI is green |
| Disk-space preflight for a lengthless download | Bounded by the ceiling, not by free space (D-065 partial) |
| Endpoint pinning and redirect re-gating | Named in the privacy module header as follow-ups; the transport still does not pin a resolved address |
| Hosted CI at this head | 13/13 green at the merge commit; `media-ocr` is now a required check on `main` |
| Windows/macOS runtime behaviour | Compiled only (D-022) |
| Paid-provider and GPU inference | Untested, blocked on credentials (D-024) |

## How a figure in this file was produced

`cargo test --workspace` on this machine, summed over its result lines. The
per-crate breakdown is in `AUDIT/LIVE_REPOSITORY_AUDIT.md`. The registry counts
were counted from the two `all()` functions in `crates/subtitle-formats/src/lib.rs`
and cross-checked against the registry test that asserts every registration is
covered by the round-trip.