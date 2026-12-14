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