# Wave 0 — verified state at mission start

Recorded 2026-12-16 by the Principal Coordinator (`nvidia/stepfun-ai/step-5-preview`,
this session). Every row separates **verified** from implemented-but-unverified,
in-progress, blocked, not-implemented and not-applicable, per mission §10. Deeper
records already in this repository stay the source of truth for their subject; this
file is the index the mission plans from, not a second copy of them.

## 1. What was inspected

- Both GitHub-side and local state: branches, protection, PRs #1–#14 with diffs and
  run histories (`AUDIT/BRANCH_AND_PR_RECONCILIATION.md`), CI inventory and the
  baseline runs (`AUDIT/INITIAL_CI_BASELINE.md`).
- Source: every crate and both apps under `crates/` (30 crates) plus `apps/cli` and
  `apps/desktop`, the fuzz targets under `fuzz/`, the four workflows, `Cargo.toml`/
  `Cargo.lock`, `rust-toolchain.toml`, and the audit documents themselves — read as
  claims to verify, not as truth.
- Git history for the defect classes that recur (the ETXTBSY flake is traced to
  `370cdb6`, 2026-12-14, and re-hit today on the hosted runner).

## 2. Verified workspace shape

| Fact | Status |
|---|---|
| Cargo workspace, 30 crates + `apps/cli` + `apps/desktop`, Rust 1.100.0 pinned | verified |
| `subtitle-edit-cli formats` prints **70 registered formats (66 text, 4 binary)** at `907326e` | verified (measured, cited by D-082); unchanged by the Wave-1 fix; re-measured on each later head |
| Workspace suite reports **1040 passed, 0 failed, 0 ignored** at `907326e` | verified (measured, cited by D-082). Local pass; the hosted suite at that head failed the ETXTBSY flake once — the count is about assertions, the flake about the environment |
| Fuzz targets exist and ran 100,000 executions each in the recorded runs | verified via Fuzz runs; `D-035`–`D-037` closed |
| `main` branch protection: 12 required checks, strict, linear history, no force-push | verified via API |
| Zero GitHub releases; Release workflow tag-gated and never fired on a tag | verified (`D-033` stays NOT VERIFIED → not implemented) |
| Prior waves: media tracks/extraction (#8, #11), cancellation kill (#10), privacy/offline/credentials (#6), formats batch (#4), Wave-7 formats (#13) | merged and on `main` |

## 3. Architecture — verified map (summary)

The full map with call paths is `AUDIT/ARCHITECTURE.md` / `AUDIT/RUST_ARCHITECTURE.md`;
the rows below are this mission's own verification pass:

| Layer | Crates | Verified state |
|---|---|---|
| Core domain | `core` (time codes, paragraphs, documents, errors) | verified; overflow/NaN/ceiling hardening closed by `D-027` |
| Formats | `subtitle-formats` (incl. `matroska_chapters.rs` on PR #12), `subtitle-timing`, `subtitle-engine`, `application` | verified registry-driven; parity matrix machine-counted only as a doc table (`D-026` open) |
| Media | `video-engine` (tracks, frames, PNG on PR #12), `audio-engine` (+`sync.rs` on PR #12), `media-pipeline` | verified against real ffmpeg/ffprobe in the `media-ocr` job; playback deliberately not claimed (`MEDIA_PLAYBACK_EVALUATION.md`) |
| OCR/ASR/TTS | `ocr-engine`, `asr-engine`, `tts-engine`, `diarization`, `forced-alignment` | alignment fakes removed (`D-072` fixed); quality claims unmeasured on this hardware (`D-025` blocked) |
| AI | `ai-orchestrator`, `cloud-providers`, `local-providers`, `model-manager`, `model-runtime` | privacy gate verified (`D-070`, `D-073`, `D-074` fixed); loopback DNS-name promotion still broken (`D-081` open) |
| Desktop/CLI | `apps/desktop`, `apps/cli` | headless smoke job green; no interactive-GUI claim |
| Cross-cutting | `security`, `settings`, `database`, `plugin-system`, `gpu-runtime`, `testing`, `test-support`, `ui-components` | verified present; `test-support` extracted by `D-066` |

## 4. Open defects carried into this mission

From `AUDIT/DEFECT_REGISTER.md` (the authoritative register), status at mission start:

- **Open:** D-081 (loopback host pinning, High), D-082 (count drift, Medium),
  D-083 (panic payload flattened, Low), D-026 (machine-readable parity, Medium),
  D-046/D-047/D-048/D-051/D-052/D-060/D-061/D-062 (documented format subsets and
  limits, Medium), D-030 (unmaintained transitive dep, Low).
- **Blocked:** D-025 (ASR quality unmeasured on this hardware), D-055 (`lru` via
  the unused wgpu branch).
- **Not verified / not implemented:** D-033 (release publication).

## 5. Model policy compliance — corrections made at mission start

The prior `AUDIT/AGENT_REGISTRY.md` (2026-12-11) records model assignments that this
mission's §2 **prohibits**: `nvidia/moonshotai/kimi-k3.1-pro`, `nvidia/z-ai/glm-5.3-flash`
and `nvidia/minimaxai/minimax-m3.1-flash`. Being NVIDIA-*hosted* does not exempt a
model from the exclusions; the registry is treated as superseded for this mission and
will be rewritten in the Wave-1 documentation task.

Verified available and compliant (`opencode models`, 2026-12-16):

| Role | Model ID | Status |
|---|---|---|
| Principal Coordinator (this session) | `nvidia/stepfun-ai/step-5-preview` | active |
| Strongest reasoning / architecture | `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | available |
| Implementation | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b`, `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | available |
| Fast/small tasks | `nvidia/nvidia/nemotron-3.5-bolt-e4b` | available |

**Environment constraint, recorded not hidden:** this machine's global default model
is `openrouter/anthropic/claude-sonnet-5` — not NVIDIA-hosted. Every subagent launch
in this mission therefore pins one of the compliant IDs above explicitly; a task whose
compliant model is unavailable is **queued**, not silently re-routed. No prohibited
model has been invoked by this mission.

## 6. Mission wave plan (status after Wave 0)

| Wave | Content | Status |
|---|---|---|
| 0 | Reconnaissance, reconciliation, CI baseline | **complete** — this record's three documents |
| 1 | Critical defects, CI stabilization, security corrections | **in progress**: PR #12's ETXTBSY flake fixed in `384a54c` (CI 12/12 green) and merged as `85330d6`; PR #14 merged as `00ce28f` after resolving the D-081–D-085 id collision (its rows are D-086–D-088); three agents launched on pinned NVIDIA models — W1-A privacy loopback pinning (D-086, `nemotron-3.5-super-vl-120b-a12b`, branch `engineering/ai-loopback-pin`), W1-B desktop panic payload (D-088, same model, branch `engineering/desktop-panic-payload`), Agent 08 security assessment (`nemotron-3-ultra-550b-a55b`, branch `engineering/security-audit`); Fuzz dispatched on the merged head |
| 2 | Core Rust + subtitle formats parity | planned — starts from the D-087/D-026 measurement gap |
| 3–6 | Desktop/media/OCR, AI/ASR/TTS, performance, docs/release | planned, ordered by the verified dependency graph; re-planned after each wave |

### Agents launched in Wave 1 (model declaration, mission §2)

| Agent | Task | NVIDIA model (pinned) | Branch | Verification |
|---|---|---|---|---|
| W1-A | D-086 privacy loopback pinning | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | `engineering/ai-loopback-pin` | CI on the PR head |
| W1-B | D-088 blocking-task panic payload | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | `engineering/desktop-panic-payload` | CI on the PR head |
| 08 | SECURITY_ASSESSMENT / DEPENDENCY_REVIEW / THREAT_MODEL | `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | `engineering/security-audit` | CI on the PR head |

Independent review of every implementation PR is assigned to a different model
(`nemotron-3-ultra-550b-a55b` for the two W1 fixes) before integration, per the
mission's separation rule. Prohibited families (Kimi, GLM, MiniMax) and non-NVIDIA
providers are not used anywhere in this mission.