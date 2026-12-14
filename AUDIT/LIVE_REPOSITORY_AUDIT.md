# Live Repository Audit — 2026-12-14

Every figure in this file was measured on the commit it names, on this machine,
with the commands shown. Nothing is carried forward from an earlier report.

## Repository state

| Item | Measured value |
|---|---|
| Repository | github.com/zeiad6/subtitleedit-rust |
| Branch under work | `fix/privacy-offline-disclosure`, merged to `main` as `7f6ea64` |
| Base | `3a2f954` (PR #5 merged on `main`) |
| Local `main` | fast-forwarded to `7f6ea64`; no local commits on `main` |
| Open pull requests from this work | none (PR #6 merged); a pre-existing upstream draft remains |
| Open issues | none |
| Published releases | none |
| Published tags | none |
| Toolchain | rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 |
| Workspace members | 28 crates plus `subtitle-edit-cli` and `subtitle-edit-desktop` |
| Rust edition | 2024; `unsafe_code = "forbid"` at the workspace level |
| Host machine | 4 logical CPUs, 3 GiB RAM, 79 GiB disk with ~1.4 GiB free after builds |

## Local gate measurements at `514dffb`

| Gate | Command | Result |
|---|---|---|
| Format | `cargo fmt --all --check` | clean |
| Compile | `cargo check --workspace --all-targets` | exit 0 |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| Tests | `cargo test --workspace` | **901 passed, 0 failed, 0 ignored** over 64 result lines |
| Documentation | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` | exit 0 |

Per-binary test counts at this head: desktop 134, subtitle-formats 398 plus its
10 fixture-parity tests, ai-orchestrator 48, subtitle-engine 51, model-manager
41, cloud-providers 26, ocr-engine 19 plus its Tesseract integration test,
video-engine 13, translation-engine 12, application 8, cli 10 plus 6
integration tests, and the remainder below 10 each.

The previous documented measurement was 858 tests at `3a2f954` (PR #5). The 43
added tests are the disclosure and offline regression tests, the keyring
lifecycle suite, the transfer-ceiling tests, the Sptx detector tests, the
adversarial endpoint-shape tests and the review fixes.

## Registry measurements at `514dffb`

Counted from `FormatRegistry::all()` and `BinaryFormatRegistry::all()` in
`crates/subtitle-formats/src/lib.rs`:

| Measure | Value |
|---|---|
| Text registrations | 62 |
| Binary registrations | 4 |
| Total registrations | 66 |
| Rust format families | 55 |
| C# identifiers covered | 67 of 429 |
| Remaining C# identifiers | 362 |

These agree with `AUDIT/FEATURE_PARITY.md`. The README section that claimed 33
families and 45 identifiers was stale and was corrected to the measured
figures in the same commit as the wave-1 repairs.

## Defects confirmed during this audit

Each was read in the source before any change was made, and each has a
regression test that failed before its fix:

| ID | Defect | Where | State |
|---|---|---|---|
| D-069 | The desktop translation path called `.acknowledged()` on the registry entry, so cloud consent alone passed the gate | `apps/desktop/src/translate.rs` | FIXED at `514dffb` |
| D-070 | The offline switch refused every destination except in-process, including literal loopback addresses | `crates/ai-orchestrator/src/privacy.rs` | FIXED at `514dffb` |
| D-071 | `with_fake` ignored its entries, store/delete were unreachable, and the `CredentialSource` impl built a store under a hardcoded service name | `crates/cloud-providers/src/keyring_source.rs`, `openai_compatible.rs` | FIXED at `514dffb` |
| D-065 | A byte source declaring no length had no transfer ceiling | `crates/model-manager/src/download.rs` | FIXED at `514dffb` |
| D-066 | `FakeServer` and `RecordedRequest` shipped in the public API | `crates/cloud-providers/src/openai_compatible.rs` | FIXED at `514dffb` |
| D-067 | ffprobe, ffmpeg and Tesseract ran inside `Task::perform` futures | `apps/desktop/src/app.rs` | FIXED at `514dffb` |
| D-068 | `Sptx::is_mine_bytes` full-parsed to decide detection | `crates/subtitle-formats/src/spt.rs` | FIXED at `514dffb` |

## What was not verified here

- **Hosted CI.** No run exists yet at `514dffb`; the last hosted green set is
  recorded in `AUDIT/CURRENT_STATE.md` at the head that produced it.
- **External inference.** No NVIDIA or other provider endpoint was called; no
  credentials were available, and no model availability is claimed.
- **Windows and macOS.** Only Linux was exercised locally. CI compiles all
  three platforms; only Linux has a launch smoke test (D-022 stands).
- **Security review of this wave.** The wave-1 diff awaits the independent
  review that closed wave 4; the review is recorded as the next task rather
  than assumed.