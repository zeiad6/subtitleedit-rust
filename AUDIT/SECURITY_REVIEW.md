# Security Review — PR #4 at `4486299`

Reviewer: Agent R, model `nvidia/z-ai/glm-5.3-flash` (independent; read-only
pass over the local checkout, no network, no build of the tree). Date:
2026-12-13. The reviewer's full findings table was written to a temporary
file that a server restart wiped; the verdict, the confirmed findings and the
refuted classes are transcribed here from its completion report, and the
finding IDs are preserved for the follow-up work they assign.

## Verdict

**PR #4's security posture is acceptable to merge once documentation is
reconciled. No blocking findings.**

## Confirmed findings

| ID | Severity | Finding | Status |
|---|---|---|---|
| R-001 | Medium | `settings.offline_mode` (default on) was never wired into the gate: the desktop translation path built `GatePolicy` with the default `offline: false`, and with consent on, cue text went remote while the app claimed to be offline | **FIXED** in `0384d1d` — the settings' switch drives the policy, the panel gained the offline control, and a test pins that consent no longer reaches a remote endpoint while offline |
| R-002 | High | A second review pass rated the traversal gap High: `RegistryEntry::tasks()` was a public accessor over public adapter fields, so any crate holding an entry could call a provider with no gate, no policy and no record. Latent — no in-tree caller did it | **FIXED** in `0384d1d` — the accessor is gone and the adapters are private to the invoker; the public provider handle answers what an entry can do |
| R-003 | Medium | No TLS enforcement for remote destinations: `http://api.…` passed validation and a consented run sent cue text and the bearer token in the clear | **FIXED** in `0384d1d` — `registry_entry` refuses a remote endpoint that is not https before an entry exists, with tests at the unit and desktop level |
| R-004 | Low | Downloader disk-fill ceiling is optional (a download can fill the disk) | OPEN — D-065 |
| R-005 | Low | `FakeServer` is shipped in non-test code | OPEN — D-066 |
| R-006 | Low | Blocking calls inside async tasks | OPEN — D-067 |
| R-007 | Low | `Sptx` detection full-parses instead of a cheap marker scan | OPEN — D-068 |
| R-008 | Low | The disclosure acknowledgement is collapsed into the consent checkbox | OPEN — D-069 |

## Refuted (suspected, defended, with the defense named)

Sixteen suspicions were traced end-to-end and closed by existing defenses and
tests: gate bypass, the redirect hop (the target sees nothing), credential
channels, body/SSE buffer caps, streaming UTF-8, unsafe code (workspace
`unsafe_code = "forbid"`), the spt/ebu/scc/avidstl/ytt byte slicing, time-math
overflow, store path traversal, index atomicity, shared-extension writer
resolution, UI-thread freezing, and content leakage into logs and errors.

## What held up under reading

- The invoker authorizes each registry entry and resolves the adapter from
  that same entry — the confused-deputy class is structurally closed.
- Denials end the router walk; `OpenAiCompatibleProvider` is `pub(crate)`
  with no re-export leak.
- Unknown and malformed endpoints fail closed.
- Redirects are refused outright on the inference path.
- Credentials exist only as env-var *names*, read per call.
- Model installs are digest-gated with traversal-proof paths and an
  atomically persisted index.

## Corrections to the reviewer's arithmetic

- "39 text registrations" is a miscount: the registry holds **40 text + 4
  binary = 44** registrations, which `FormatRegistry::format_ids()` returns
  and the CLI prints; the family count is 33 (Adobe Encore, Avid Caption and
  Spruce register multiple descriptors per C# class).
- "Tests 757, not 756" is correct at the reviewed head and expected: the
  757th is the desktop dialog-extension pinning test added by the
  coordinator on `0c070ac`, after the 756 measurement at `4486299`.

# Independent re-review — 2026-12-14

Reviewer: `nvidia/nvidia/nemotron-3-ultra-550b-a55b` (NVIDIA-hosted model,
genuine child session `ses_d899d8171ffeVvURlqFSSKiUpA`, read-only pass over the
wave-5 checkout at code head `ab626d5`). Scope: the security boundaries touched
by the disclosure, offline, keyring, downloader and cancellation work, plus
parser safety and D-017's new OCR pass.

## Verdict

**CLEAN — no Critical, High or Medium findings.**

## Areas traced and confirmed

- **Privacy gate and disclosure (D-069, D-073):** the entry's
  `disclosure_acknowledged` defaults to `false` and is set only from a stored
  decision; the loopback pin is a named host (`Option<&str>`), not a
  policy-wide boolean.
- **Offline rule (D-070):** an in-process adapter and a verified loopback
  destination pass; remote shapes are refused.
- **No fabricated inference (D-072):** a transcript that needs timing reports
  `BackendUnavailable`; no constant-filled cue times are returned.
- **Unsupported schemes (D-074):** classified as unknown and refused, not
  assumed local.
- **Keyring lifecycle (D-058, D-071, D-075–D-079):** add, update, retrieve,
  delete and availability are real operations; the secret never enters an
  error, log or `Debug` string.
- **Downloader ceiling (D-065):** the 8 GiB bound is enforced for stated,
  lengthless and resumed transfers, and the partial file is discarded.
- **Parsers:** the reviewed byte-slicing, time arithmetic and detection paths
  fail closed without panicking.
- **Cancellation (D-067):** a superseded tool is killed and reaped, and a
  pre-set flag refuses before spawning.
- **D-017:** the new frame-sampling pass validates each PNG, caps cues, text
  and frame size, and writes the document only after every sample succeeds.

## MAIN's spot checks

- `crates/ai-orchestrator/src/invoker.rs:155`: the approval is registered with
  `disclosure_acknowledged: false`; line 163 is the only place that sets it.
- `crates/ai-orchestrator/src/privacy.rs:271`: the loopback verification is
  `verified_loopback_host: Option<&'a str>` and line 303 promotes only the
  host the pin names.

## Wave 6 addendum — audio sync security (2026-12-14)

Reviewer: Agent A, model `nvidia/nemotron-3-ultra-550b-a55b`, genuine child
session `ses_d892cd6e9ffeKmLPd26J5BDlq2`, read-only over the uncommitted Wave 6
tree. No network, no build, no file changes.

- **Fixed, Critical/High:** the public `analyze_sync_waveform` / `_cancellable`
  accepted a caller-built `Waveform` without bounds. A 1 µs bucket turned the
  ±30 s search into roughly 30 million lags and a gigabyte of scores; an
  unbounded peak count allocated hundreds of megabytes for the mask and prefix
  sum. The analysis now refuses a bucket below 1 ms, more than 5,000,000
  buckets, or a non-finite duration with `UnsupportedWaveform`, before any
  large allocation. The decoder's twelve-hour cap is unchanged, so decoded
  media stays inside the accepted range.
- **Documented, Medium:** `SUBTITLE_RUST_FFMPEG` is a trusted deployment and
  test seam; the named binary runs with the application's privileges. The
  `decode_waveform` rustdoc and the README state this.
- **Clean:** the ffmpeg command uses explicit arguments and no shell; paths are
  passed as arguments; a cancelled decode kills and reaps the child; a
  cancelled or stale analysis cannot return an offset; the desktop checks the
  generation and the exact timing fingerprint on arrival and on apply; a
  refused range change leaves the document untouched; the sync path makes no
  network call and writes no secret to a log or error.
- **Remaining:** the heuristic has not been measured against a corpus of real
  films, and the desktop test harness does not drive the async decode branch.
  Both are stated limits, not security findings.

The earlier full-repository and wave-5 sections remain the broader record. This
addendum closes the independent security review of the Wave 6 sync surface; it
does not turn hosted CI or any external action into a pass.

### Second-pass security review (2026-12-14)

Reviewer: `nvidia/nvidia/nemotron-3-ultra-550b-a55b`, genuine child session
`ses_d88f5a853ffeee05k7OrfitebP`, read-only over the Wave 6 tree. No network,
no build, no file changes.

**Verdict: no Critical or High finding; 3 Medium and 5 Low.** All are fixed or
documented in the working tree:

- The trusted `SUBTITLE_RUST_FFMPEG` seam is documented at the crate root as
  well as beside the decoder, so a reader of any entry point sees that the
  named binary runs with the application's privileges.
- A failed child kill is retained and a failed wait is returned as `Decode`
  instead of a silent success.
- The platform decode API's contract comment now matches the code.
- The percentile sort uses `f32::total_cmp`, so the sample order cannot depend
  on a comparison fallback; `clean()` still maps every non-finite peak to zero
  before sorting.
- The denominator for a cue that starts before the audio is documented: the
  full cue span is in the denominator while only its in-audio part can score.
- `Document::shift_all_timing` documents its strict boundary checks, matching
  `TimeCode::new`'s inclusive zero and supported ceiling.
- The worst-case score allocation is documented: at the 1 ms bucket floor the
  lag vector holds 60,001 entries, about 960 KiB.
- `frames_per_bucket.max(1)` was reviewed and accepted as harmless; the
  existing bucket bounds prevent a zero-width traversal.

## Scope limit

This review re-checked the named boundaries, not every file in the repository.
The earlier full-repository pass remains the broader record. Recording this
review closes the independent-review gap (task 13.4 / blocker B7) for these
areas; it does not convert any untested external action into a pass.