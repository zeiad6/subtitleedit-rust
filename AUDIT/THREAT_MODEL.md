# Threat Model — ZeidexSoft Subtitle Edit (Rust Workspace)

**Model:** `nvidia/nvidia/nemotron-3-ultra-550b-a55b` (NVIDIA-hosted)  
**Commit inspected:** `00ce28f`  
**Method:** STRIDE per asset, with data-flow boundaries from `AI_PROVIDER_ARCHITECTURE.md` §9 and `SECURITY_BASELINE.md`  
**Date:** 2026-12-16  

---

## 1. System Context

### 1.1 Trust Boundaries

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                        USER MACHINE (TRUSTED)                               │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐   │
│  │  Desktop App │  │   CLI App    │  │  Model Store │  │  Media Files │   │
│  │  (iced GUI)  │  │  (seconv)    │  │  (~/models)  │  │  (user data) │   │
│  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘   │
│         │                 │                 │                 │           │
│         ▼                 ▼                 ▼                 ▼           │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │                    WORKSPACE CRATES (RUST, SAFE)                     │  │
│  │  core │ subtitle-engine │ subtitle-formats │ settings │ security    │  │
│  │  ai-orchestrator (PRIVACY GATE) │ invoker │ providers │ model-manager│  │
│  │  video-engine │ audio-engine │ ocr-engine │ media-pipeline          │  │
│  │  cloud-providers (HTTP adapters) │ local-providers (traits)         │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
│         │                 │                 │                 │           │
│         ▼                 ▼                 ▼                 ▼           │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐   │
│  │  ffmpeg/     │  │  Tesseract   │  │  OS Keyring  │  │  Local Model │   │
│  │  ffprobe     │  │  (CLI)       │  │  (secret svc)│  │  Servers     │   │
│  │  (child proc)│  │  (child proc)│  │  (DBus/      │  │  (llama.cpp,  │   │
│  │              │  │              │  │   Keychain,  │  │   Ollama,    │   │
│  └──────────────┘  └──────────────┘  │   CredMan)   │  │   LM Studio) │   │
│                                       └──────────────┘  └──────────────┘   │
└─────────────────────────────────────────────────────────────────────────────┘
                              │
                              │ HTTPS (gated)
                              ▼
┌─────────────────────────────────────────────────────────────────────────────┐
│                        EXTERNAL (UNTRUSTED)                                 │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐   │
│  │ OpenAI-compat│  │  HuggingFace │  │  Model CDNs  │  │  Other Cloud │   │
│  │  Endpoints   │  │  (model DL)  │  │  (redirects) │  │  AI APIs     │   │
│  └──────────────┘  └──────────────┘  └──────────────┘  └──────────────┘   │
└─────────────────────────────────────────────────────────────────────────────┘
```

### 1.2 Data Classes (from `privacy.rs`)

| Class | Description | Sensitivity |
|---|---|---|
| `SubtitleText` | Cue text, timings, metadata | HIGH — user content |
| `Audio` | Media audio tracks | HIGH — user content |
| `Image` | Video frames, OCR inputs | HIGH — user content |
| `DerivedText` | Translations, OCR output, summaries | HIGH — derived from user content |
| `ProviderMetadata` | Model lists, health checks, capabilities | LOW — no user content |

---

## 2. Asset Inventory

| Asset | Location | Controls |
|---|---|---|
| **Subtitle documents** | User files (`.srt`, `.ass`, etc.) | Loaded via `subtitle-formats`; validated by format parsers; never leave machine unless user invokes cloud AI |
| **Media files** | User files (`.mp4`, `.wav`, etc.) | Probed by `ffprobe`; frames extracted by `ffmpeg`; audio decoded by `ffmpeg`; all child processes |
| **Model files** | `~/subtitle-rust/models/<id>-<version>` | Downloaded via `model-manager`; SHA-256 verified at install; atomic `rename`; digest re-verified on demand |
| **Credentials** | OS keyring (service: `subtitle-edit`) | Never in config, logs, `Debug`, error messages; `CredentialSource` seam |
| **Settings** | `~/subtitle-rust/subtitle-rust.json` | 4 MiB cap; `offline_mode` defaults `true`; `ai_cloud_consent` per-category; `ai_disclosure_acknowledged` per-provider |
| **Route records** | In-memory (`Invoker.records`) | No user content by construction (type lacks fields for it) |
| **Temporary files** | `BurnWorkspace`, download partials (`.part`) | Auto-cleanup on `Drop`/cancel; size-bounded |

---

## 3. STRIDE Analysis per Asset

### 3.1 Subtitle Documents

| Threat | Vector | Current Control | Residual | Finding |
|---|---|---|---|---|
| **Spoofing** | Malformed subtitle file parsed as valid | Format parsers validate structure; `FormatError::LoadFailed` on invalid | Low | ✅ |
| **Tampering** | Subtitle modified on disk | No integrity check on user files (user-owned) | Accepted | User data integrity not app responsibility |
| **Repudiation** | User denies edit | No audit log for local edits | Accepted | Local-first design |
| **Information Disclosure** | Cloud AI upload without consent | **Privacy gate** (`offline_mode` default `true`; per-category consent; per-provider disclosure) | Low | ✅ SA-001 (D-086) usability |
| **DoS** | Billion-cue file | Parser caps: 200k XML elements, 100k atoms, 16 MiB doc | Low | ✅ |
| **Elevation** | Subtitle triggers code exec | No code execution in parsers; pure data | None | ✅ |

### 3.2 Media Files

| Threat | Vector | Current Control | Residual | Finding |
|---|---|---|---|---|
| **Spoofing** | Malicious media file | `ffprobe`/`ffmpeg` handle decoding; sandboxed as child process | Medium | FFmpeg CVEs not in Cargo advisories |
| **Tampering** | Media file replaced | User-owned; no app integrity check | Accepted | |
| **Information Disclosure** | Media sent to cloud | Privacy gate blocks unless `Audio`/`Image` class approved for provider | Low | ✅ |
| **DoS** | Media triggers FFmpeg hang | Cancellation + kill-and-reap (10 ms poll); 12 h decode cap | Low | ✅ D-067 FIXED |
| **Elevation** | FFmpeg escape | Runs as child with user privs; no sandbox | Medium | OS-level mitigation only |

### 3.3 Model Files

| Threat | Vector | Current Control | Residual | Finding |
|---|---|---|---|---|
| **Spoofing** | Mirror serves malicious model | **SHA-256 digest verified** at install; mismatch → refused | Low | ✅ |
| **Tampering** | Installed model modified | `ModelStore::verify` re-hashes on demand; size check at load | Low | ✅ |
| **Repudiation** | Model provenance lost | Index records `source_url`, `sha256`, `license` | Low | ✅ |
| **Information Disclosure** | Model download leaks query | Download is separate from AI gate; user-initiated; can sideload | Low | ✅ |
| **DoS** | Unbounded download | **8 GiB ceiling** (configurable); partial discarded on cancel/over-ceiling | Low | ✅ D-065, D-077 FIXED |
| **Elevation** | Malicious model code exec | Models are data (GGUF, ONNX); executed by runtime (llama.cpp, ONNX Runtime) — not app | Medium | Runtime responsibility |

### 3.4 Credentials (OS Keyring)

| Threat | Vector | Current Control | Residual | Finding |
|---|---|---|---|---|
| **Spoofing** | Fake credential source | `CredentialSource` trait; production uses `KeyringCredentials` with OS store | Low | ✅ |
| **Tampering** | Keyring entry modified | OS keyring integrity; app cannot detect | Accepted | OS trust boundary |
| **Information Disclosure** | Secret in logs/errors/Debug | **Never** — `Debug` shows only service name; errors are `CredentialMissing`/`Unavailable` | None | ✅ Verified by tests |
| **DoS** | Keyring locked/unavailable | `CredentialUnavailable` distinct from `CredentialMissing`; app handles gracefully | Low | ✅ |
| **Elevation** | Credential used for wrong provider | `credential_ref` names account; `bearer_token(ref)` resolves per-call | Low | ✅ |

### 3.5 Settings

| Threat | Vector | Current Control | Residual | Finding |
|---|---|---|---|---|
| **Spoofing** | Corrupted settings file | 4 MiB cap; version check; parse error → reported, not reset | Low | ✅ |
| **Tampering** | `offline_mode` flipped | User action only; no auto-re-enable | Low | ✅ |
| **Information Disclosure** | Settings leak | Local file only; no cloud sync | None | ✅ |
| **DoS** | Oversized settings | 4 MiB cap enforced at read | Low | ✅ |
| **Elevation** | Settings inject code | Pure JSON; no deserialization of code | None | ✅ |

### 3.6 Network Requests (Cloud AI)

| Threat | Vector | Current Control | Residual | Finding |
|---|---|---|---|---|
| **Spoofing** | Impersonated provider | TLS (rustls); `https://` required for remote; loopback pin for local | Low | ✅ |
| **Tampering** | MITM on request/response | TLS; redirects **refused** for AI adapters (openai_compatible) | Low | ✅ |
| **Repudiation** | Provider denies request | Route record logs: provider, model, category, mode, destination, latency — no content | Low | ✅ |
| **Information Disclosure** | Cue text sent without consent | **Privacy gate** — `offline_mode`, `category_allows_cloud`, `policy_acknowledged`, `verified_loopback_host` | Low | SA-001 (D-086) |
| **DoS** | Provider hangs request | 120 s call timeout; 60 s read timeout; `with_timeout_in` in invoker | Low | ✅ |
| **Elevation** | Provider response executes code | Response parsed as JSON; `extract_text` validates shape; no `eval` | None | ✅ |

---

## 4. Cross-Boundary Threats

### 4.1 Child Process Boundary (ffmpeg, ffprobe, Tesseract)

| Threat | Mitigation |
|---|---|
| Argument injection | All arguments pre-resolved `OsString`; `@input` substitution; no shell |
| Unbounded output | Stdout/stderr capped (256 KiB – 32 MiB); reader threads with caps |
| Hang/DoS | Cancellation flag polled 10 ms; `child.kill()` + `child.wait()` on cancel/timeout |
| Zombie processes | `wait_cancellable` / `terminate` always reaps |
| Path traversal via input | Input path made absolute before `cd`; temp workspace for burn |
| Tool override hijack | `SUBTITLE_RUST_*` env vars documented as "must already be trusted" |

**Verdict:** ✅ Strong. Only residual: FFmpeg CVEs outside Cargo advisory scope.

### 4.2 OS Keyring Boundary

| Threat | Mitigation |
|---|---|
| Secret leakage | `CredentialSource` seam; `Debug`/`Error` never contain secret; tests verify |
| Store unavailability | `CredentialUnavailable` distinct from `CredentialMissing`; handled |
| Locked store | `MemoryStore::locked()` test drives path; returns `Unavailable` |

**Verdict:** ✅ Strong.

### 4.3 Model Download Boundary

| Threat | Mitigation |
|---|---|
| Mirror substitution | Digest verified at install; mismatch → `DigestMismatch` |
| Truncated download | Stated length checked; `Truncated` error if short |
| Over-ceiling | 8 GiB default; refused before body / mid-stream / partial discarded |
| Zip-slip (if archives) | Not applicable — models placed directly; archive support would need audit |

**Verdict:** ✅ Strong. SA-002 (disk-space preflight for lengthless) is minor.

---

## 5. Attack Surface Summary

| Surface | Exposure | Mitigation |
|---|---|---|
| **Subtitle parsers (429 formats)** | Hostile file input | Bounded parsers (16 MiB, 200k elements); no code exec |
| **FFmpeg/ffprobe child processes** | Malicious media | Caps, cancellation, kill-and-reap, no shell |
| **Tesseract child process** | Malicious image | 64 MiB image cap, 16 MiB TSV cap, 120 s timeout, language validation |
| **HTTP client (reqwest/rustls)** | MITM, redirect, oversized response | TLS, redirect refusal (AI), 8 MiB response cap, 4 MiB request cap |
| **Model download (reqwest)** | Mirror compromise | Digest verification, 8 GiB ceiling, atomic install |
| **OS Keyring** | Secret theft | Never in logs/errors/Debug; OS store integrity |
| **Privacy gate** | Bypass | Centralised, mandatory, per-call, fail-closed, tested |
| **Local model servers** | DNS-name loopback refused | D-086 — fails closed; usability only |

---

## 6. Contradictions with DEFECT_REGISTER

| Register Row | Register Claim | Assessment Finding | Evidence |
|---|---|---|---|
| **D-056** | "Video frame extraction shared 256 KiB cap" | **AGREE FIXED** — `run_tool` now takes explicit stdout limit; frame extraction uses 32 MiB | `video-engine/lib.rs:56, 770` |
| **D-065** | "Model download with no declared length has no byte ceiling" | **AGREE FIXED** — `DEFAULT_MAX_DOWNLOAD_BYTES`, `TooLarge`, `can_transfer` | `download.rs:56, 212, 331`; `store.rs:512` |
| **D-067** | "Blocking calls in async / cancellation incomplete" | **AGREE FIXED** — `spawn_blocking` for all engines; `Cancel` polled; kill-and-reap verified | `app.rs` (W1-B), `video-engine/lib.rs:839`, `audio-engine/lib.rs:359`, `ocr-engine/tesseract.rs:634` |
| **D-073** | "Loopback verification was policy-wide boolean" | **AGREE FIXED** — Per-connection pin (`verified_loopback_host`) | `privacy.rs:263`, `invoker.rs:76`, test `a_verification_pin_names_one_host_and_cannot_move_another` |
| **D-074** | "Unsupported scheme assumed local" | **AGREE FIXED** — `Destination::Unknown` → refused | `privacy.rs:442`, test `an_unsupported_scheme_is_never_assumed_to_be_an_in_process_adapter` |
| **D-077** | "Over-ceiling partial wedges download" | **AGREE FIXED** — Partial discarded on both paths | `download.rs:235, 334` |
| **D-086** | "`verified_loopback_host` never set by production code" | **CONFIRMED OPEN** — grep finds only definition, read, tests | `invoker.rs:92, 377`; `privacy.rs:1074` |
| **D-088** | "`spawn_blocking` panic payload flattened" | **CONFIRMED OPEN** — 5 sites in `app.rs` | `DEFECT_REGISTER.md:101` |

**No disagreements.** Assessment corroborates all register claims with current source evidence.

---

## 7. Release-Blocking Threats

**None.** All STRIDE threats have mitigations that fail closed. The two open defects (D-086, D-088) are:
- **D-086:** Usability — DNS-name loopback refused (fails closed, no leak)
- **D-088:** Diagnosability — panic payload lost in `JoinError` display (operation still fails)

---

## 8. Recommended Hardening (Beyond Current)

| ID | Hardening | Rationale |
|---|---|---|
| TM-001 | Implement DNS pinning for loopback hostnames (resolve → verify IP in 127.0.0.0/8 or ::1 → pass to gate) | Closes D-086 usability gap |
| TM-002 | Add `JoinError::try_into_panic()` handling in `spawn_blocking` sites | Closes D-088 diagnosability gap |
| TM-003 | Add disk-space preflight for lengthless downloads | Closes SA-002 |
| TM-004 | Fuzz subtitle parsers (429 formats) with `cargo-fuzz` / `libFuzzer` | Not yet done (AUDIT/SECURITY_AUDIT.md §4) |
| TM-005 | GPU inference memory-safety validation (when local-providers adds ONNX/llama.cpp) | Not yet in scope |
| TM-006 | macOS signing/notarization proof via published release | Blocked on release |

---

## 9. Conclusion

The threat model reveals a **well-contained attack surface** with defence-in-depth at every boundary:
- **Parser layer:** Hard caps, no code execution
- **Process layer:** Capped I/O, cancellation, kill-and-reap, no shell
- **Network layer:** Centralised privacy gate, TLS, redirect refusal, response caps
- **Credential layer:** OS keyring seam, zero secret leakage
- **Model layer:** Digest-verified atomic install, byte ceiling

The two open defects are **fail-closed usability/diagnosability issues**, not vulnerabilities. The architecture correctly implements the `LOCAL DATA NEVER LEAVES THIS DEVICE` contract (`AI_PROVIDER_ARCHITECTURE.md` §9) with the sole exception of DNS-name loopback endpoints (D-086), which are refused rather than promoted.

**Threat model status:** ✅ **ACCEPTABLE** (with documented residual risks)