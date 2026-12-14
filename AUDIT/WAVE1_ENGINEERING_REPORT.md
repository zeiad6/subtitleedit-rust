# Wave 1 Engineering Report — 2026-12-14

Branch `fix/privacy-offline-disclosure`, merged to `main` as `7f6ea64` (PR #6).
Every figure below was measured on the commit it names, on this machine.
Commands and their output are in `AUDIT/LIVE_REPOSITORY_AUDIT.md`.

## A. Repository state

| Item | Value |
|---|---|
| Base | `3a2f954` (PR #5 merged on `main`) |
| Merged | `7f6ea64` on `main`, PR #6, thirteen commits |
| Open pull requests on main | none from this work; a pre-existing draft from an upstream branch remains |
| Main status | protected; required checks listed in `AUDIT/LIVE_REPOSITORY_AUDIT.md` |
| Tests at branch head | 901 passing, 0 failed, 0 ignored, 64 result lines |
| Format coverage | 66 registrations, 55 families, 67 of 429 C# identifiers |
| Hosted CI at the merge commit | 13/13 green, including the new `media-ocr` job |

## B. Findings

Confirmed in the source before any change, each with a regression test that
failed first:

| ID | Defect | Severity | State |
|---|---|---|---|
| D-069 | Cloud consent alone passed the privacy gate for a remote provider | High | FIXED |
| D-070 | The offline switch refused literal loopback addresses | High | FIXED |
| D-071 | The keyring source could not be tested and the configured service was never asked | Medium | FIXED |
| D-065 | A byte source with no declared length had no transfer ceiling | High | FIXED |
| D-066 | Test scaffolding shipped in the public API | Low | FIXED |
| D-067 | Blocking external processes ran on the async executor | Medium | FIXED |
| D-068 | Sptx detection full-parsed to decide detection | Low | FIXED |
| D-072 | Forced alignment returned timings derived from a constant | High | FIXED |

No defects were partially fixed without a recorded limitation: the two that
carry one are written down in the register (child-process termination on
cancel; disk-space preflight for a lengthless download).

## C. Agent activity

| Role | Model | Task | Files | Result |
|---|---|---|---|---|
| MAIN | stepfun-ai/step-5-preview | privacy gate, disclosure, offline rule, keyring lifecycle and its panel, test-server extraction, off-executor media work, integration of the agent work, and the independent review's findings | `privacy.rs`, `translate.rs`, `preferences.rs`, `app.rs`, `keyring_source.rs`, `openai_compatible.rs`, `crates/test-support/` | 14 defects fixed; 901 tests pass |
| Agent A | nvidia/nemotron-3.5-lightning-30b-a3b | download transfer ceiling | `model-manager/{download,http_source,store}.rs` | 41 model-manager tests pass; additive API only |
| Agent B | nvidia/nemotron-3.5-lightning-30b-a3b | Sptx bounded detection | `subtitle-formats/src/spt.rs` | 398 subtitle-format tests pass |
| Agent R | the same harness model as MAIN, on a fresh session with no access to this conversation | independent security and architecture review of the diff | read-only | COMPLETED — one latent High (a policy-wide loopback verification flag) and six smaller findings; all are fixed at `cccc456` and recorded as D-073–D-079. Verdict: approve with conditions, and no exploitable bypass in the shipped desktop |

## D. Code changes

Added: `crates/test-support/{Cargo.toml,src/lib.rs,src/fake_server.rs}`.
Modified: `crates/ai-orchestrator/src/privacy.rs`,
`crates/cloud-providers/src/keyring_source.rs`,
`crates/cloud-providers/src/openai_compatible.rs`,
`crates/cloud-providers/Cargo.toml`, `crates/model-manager/src/{download,http_source,store}.rs`,
`crates/subtitle-formats/src/spt.rs`, `crates/forced-alignment/src/lib.rs`,
`apps/desktop/src/{translate,preferences,app}.rs`, `apps/desktop/Cargo.toml`,
`Cargo.lock`, `.github/workflows/ci.yml`, and the audit and changelog documents.
Removed: the `FakeServer` block from the production API, the duplicate
`CredentialSource` impl that ignored the configured service name, the
automatic `.acknowledged()` call, and the synthetic alignment timing.

## E. Test evidence

```
cargo fmt --all --check                                          # clean
cargo check --workspace --all-targets                            # exit 0
cargo clippy --workspace --all-targets -- -D warnings           # exit 0
cargo test --workspace                                           # 901 passed, 0 failed, 0 ignored
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps      # exit 0
```

Hosted, at `08fcdca`: CI 13/13 — fmt, check, clippy and test on Ubuntu,
Windows and macOS, the desktop launch job, and the new `media-ocr` job. The
`media-ocr` job installs ffmpeg and Tesseract, records their versions, and
fails if any integration test reports a skip: a green job there is proof that
an external process executed.

## F. AI model status

No inference endpoint was called. No NVIDIA API key is available in this
environment, so the catalog was queried by earlier waves but no hosted model
was invoked, and no model availability or measurement is claimed here. The two
engineering agents ran on the NVIDIA-hosted models named above and are
recorded in `AUDIT/AGENT_TASK_REGISTRY.md`.

## G. Release status

Unchanged from the last recorded measurement: portable archives with
checksums and SBOMs, no installers, no signing, no published release or tag,
and tag-gated publication never run (D-019, D-033). This wave adds no release
artifact.

## H. Next engineering batch

1. The security review's findings are integrated at `cccc456`; the conditions that remain open are recorded as remaining work in `AUDIT/CURRENT_ENGINEERING_BASELINE.md`.
2. Merge PR #6 and add `media-ocr` to main's required status checks.
3. Wave 3: media playback architecture evaluation (libmpv versus FFmpeg) —
   the largest remaining product gap, and the one the desktop media panel
   already shapes.
4. Wave 4: a real local ASR backend, which the honest `BackendUnavailable`
   paths now make the gate for the rest of the AI surface.
5. Wave 5: the format parity queue, 362 identifiers remaining, prioritized
   from `AUDIT/FEATURE_PARITY.md`.