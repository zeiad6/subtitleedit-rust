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
| R-001 | Medium | `settings.offline_mode` (default on, with a documented "traits are never handed out" guarantee in cloud-providers) is never wired into the gate: the desktop translation path builds `GatePolicy` with the default `offline: false`, and no production caller sets it true. With consent on, cue text goes remote while the app claims to be offline. Defense-in-depth gap, not a bypass — mode, consent and category checks still hold | OPEN — wired into the gate by `wave4` follow-up work |
| R-002 | Low | Downloader disk-fill ceiling is optional (a download can fill the disk) | OPEN — recorded in the defect register |
| R-003 | Low | `FakeServer` is shipped in non-test code | OPEN — move behind `#[cfg(test)]` or a dev-dependency |
| R-004 | Low | Blocking calls inside async tasks | OPEN — audit and move off the executor |
| R-005 | Low | `Sptx` detection full-parses instead of a cheap marker scan | OPEN — bounded cheap pre-check |
| R-006 | Low | The disclosure acknowledgement is collapsed into the consent checkbox | OPEN — separate the acknowledgement from consent in the AI panel |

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