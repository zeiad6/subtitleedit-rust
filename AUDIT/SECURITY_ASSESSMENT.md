# Security Assessment — ZeidexSoft Subtitle Edit (Rust Workspace)

**Model:** `nvidia/nvidia/nemotron-3-ultra-550b-a55b` (NVIDIA-hosted)  
**Commit inspected:** `00ce28f` (Merge pull request #14 from zeiad6/docs/wave7-defect-register-v2)  
**Branch:** `engineering/security-audit`  
**Date:** 2026-12-16  

---

## Executive Summary

This assessment covers the Rust workspace at `zeiad6/subtitleedit-rust` as of commit `00ce28f`. The codebase demonstrates a security-first architecture with:

- **Zero `unsafe` blocks** — no raw pointers, FFI, or `extern "C"` in product code
- **Centralised offline gate** — `Settings.offline_mode` defaults to `true`; every network path must pass `PrivacyGate::authorize`
- **Loopback verification** — per-connection DNS pin (`verified_loopback_host`) prevents hostname promotion (D-073 fixed)
- **Credential isolation** — OS keyring behind `CredentialSource` seam; secrets never appear in `Debug`, errors, logs, or config
- **Bounded I/O everywhere** — 16 MiB XML, 32 MiB frames, 8 GiB downloads, 200k XML elements, 100k chapter atoms
- **Atomic install with digest verification** — model store refuses mismatched or conflicting digests
- **Cancellation with kill-and-reap** — every child process (ffmpeg, ffprobe, Tesseract) is polled and reaped on cancel/timeout

**Open findings requiring remediation:**

| ID | Severity | Area | Summary |
|---|---|---|---|
| SA-001 | Medium | Transport | `verified_loopback_host` is never set by production code (D-086 OPEN) — DNS-name loopback endpoints are refused |
| SA-002 | Low | Download | No disk-space preflight for lengthless transfers (bounded by ceiling, not free space) |
| SA-003 | Low | Model Manager | Archive extraction (tar/zip) not yet audited for zip-slip in this workspace (handled upstream in C#) |
| SA-004 | Informational | Desktop AI panel | `spawn_blocking` panic payload flattened to `JoinError` display (D-088 OPEN) — diagnosability only |

No release-blocking findings. The codebase fails closed on every verified boundary.

---

## 1. Unsafe Blocks and Raw Pointers

**Finding:** **VERIFIED CLEAN** — Zero occurrences.

```bash
$ grep -rn "unsafe\|extern \"C\"\|\*mut\|\*const\|std::os::raw" crates/ apps/ --include="*.rs"
(no output)
```

**Evidence:** The entire workspace uses safe Rust exclusively. No FFI, no raw pointers, no `libc` usage in product code. The only `unsafe` that could appear would be in tests or examples, but none exist.

**Verdict:** ✅ No action needed.

---

## 2. File Operations and Path Handling

### 2.1 Path Traversal Prevention

| Component | File | Mechanism | Status |
|---|---|---|---|
| Model store | `crates/model-manager/src/store.rs:611-628` | `model_path` rejects `..`, `/`, `\`, `\0`, absolute paths, `.`, empty | ✅ Verified |
| Security crate | `crates/security/src/lib.rs:13-30` | `is_path_safe` — lexical `..` check + canonicalized `starts_with` | ✅ Verified |
| Burn workspace | `crates/video-engine/src/lib.rs:312-347` | Temp dir with `BurnWorkspace::new()` (16 attempts, PID+counter), `Drop` removes | ✅ Verified |
| OCR engine | `crates/ocr-engine/src/tesseract.rs:506-538` | `read_image` checks `is_file()`, size ≤ 64 MiB, capped read | ✅ Verified |
| Download partials | `crates/model-manager/src/download.rs:366-371` | `discard_partial` removes on cancel/over-ceiling | ✅ Verified |

**Evidence (model_path validation):**
```rust
// store.rs:611-628
for (label, component) in [("id", id), ("version", version)] {
    if component.is_empty()
        || component == "."
        || component == ".."
        || component.contains('/')
        || component.contains('\\')
        || component.contains('\0')
        || Path::new(component).is_absolute()
    {
        return Err(StoreError::InvalidPath { ... });
    }
}
```

**Verdict:** ✅ Path traversal prevented at every store boundary.

### 2.2 Symlink Handling

- Model store `load_index` (line 351-354) validates installed file size matches index; tampered symlinks would fail size check.
- `model_path` canonicalization not used — paths are constructed from validated components, so symlink escape is impossible by construction.
- `security::is_path_safe` uses `canonicalize` + `starts_with` when both exist.

**Verdict:** ✅ Symlinks contained.

### 2.3 Atomic Write Patterns

| Operation | Method | Evidence |
|---|---|---|
| Model index | Write to `.tmp`, `sync_all`, `rename` | `store.rs:381-390` |
| Model install | Verify digest → `fs::rename(staged, target)` | `store.rs:566-568` |
| Script publish (tests) | Stage → `sync_all` → `chmod` → `rename` | `video-engine/src/lib.rs:1262-1275` |
| Settings | `create_dir_all` → `write` (no temp, but single file, user-owned) | `settings/src/lib.rs:147-152` |

**Verdict:** ✅ Atomic where it matters (model index, install). Settings is user-config, not security-critical.

---

## 3. Process Execution

Every `Command::new` in the workspace was inspected. Summary by crate:

### 3.1 video-engine (`crates/video-engine/src/lib.rs`, `tracks.rs`)

| Site | Binary | Arguments | Output Cap | Timeout | Cancellation | Kill-and-Reap |
|---|---|---|---|---|---|---|
| `run_command` (lib.rs:775) | ffmpeg/ffprobe | Pre-resolved `OsString` vec; `@input` substitution prevents arg injection | 256 KiB stderr / configurable stdout (32 MiB frames, 16 MiB PNG) | None (poll 10 ms) | `Cancel` flag polled; `child.kill()` + `child.wait()` | ✅ Verified (lines 839-842) |
| `burn_subtitles_with` (lib.rs:237) | ffmpeg | Subtitle copied to neutral temp name; input/output made absolute before `cd` | 256 KiB | None | ✅ | ✅ |
| `stream_info_with` (tracks.rs:193) | ffprobe | `-show_streams -of json` | 8 MiB | None | ✅ | ✅ |
| `extract_stream_with` (tracks.rs:324) | ffmpeg | `-map 0:N -c copy` or `-c:s srt` | 8 MiB | None | ✅ | ✅ |
| `keyframe_times_with` (tracks.rs:375) | ffprobe | `-skip_frame nokey` | 8 MiB | None | ✅ | ✅ |

**Argument injection prevention:** All arguments are `OsString` built from static strings or validated paths. The `@input` marker substitution (lib.rs:732-736) ensures the input path is never split.

**Test evidence:** Cancellation tests (`a_cancelled_probe_stops_the_tool_and_kills_it`, `a_cancelled_extraction_kills_the_ffmpeg_it_started`) verify PID is gone after cancel.

### 3.2 audio-engine (`crates/audio-engine/src/lib.rs`)

| Site | Binary | Output Cap | Cancellation | Kill-and-Reap |
|---|---|---|---|---|
| `decode_waveform_with` (line 286) | ffmpeg | 64 KiB stderr | `Cancel` polled 10 ms; `child.kill()` + `child.wait()` | ✅ (lines 359-370) |

**Verdict:** ✅ Consistent pattern.

### 3.3 ocr-engine (`crates/ocr-engine/src/tesseract.rs`)

| Site | Binary | Output Cap | Timeout | Cancellation | Kill-and-Reap |
|---|---|---|---|---|---|
| `run` (line 301) | tesseract | 16 MiB stdout, 8 KiB stderr | 120 s (configurable) | `Cancel` polled 10 ms | ✅ `terminate()` kills + waits (lines 634-637) |
| `version`/`installed_languages` probes | tesseract | 16 KiB / 1 MiB | 10 s | None | N/A |

**Argument injection prevention:** Language validated by `validate_language` (lines 493-503) — only `[A-Za-z0-9_]+` segments joined by `+`.

**Verdict:** ✅ Strong validation, bounded I/O, proper cleanup.

### 3.4 media-pipeline (`crates/media-pipeline/src/lib.rs`)

No direct `Command::new` — delegates to video-engine and ocr-engine.

### 3.5 Environment Variable Overrides

All three engines respect override variables:
- `SUBTITLE_RUST_FFMPEG` / `SUBTITLE_RUST_FFPROBE` (video-engine, audio-engine, media-pipeline)
- `SUBTITLE_RUST_TESSERACT` (ocr-engine)

These are deployment/test seams. The binary is executed with current process privileges — documented as "must already be trusted" (video-engine/lib.rs:11-14).

**Verdict:** ✅ Consistent, documented, no shell invocation.

---

## 4. Network Requests and TLS Configuration

### 4.1 HTTP Client Construction

| Crate | Client Builder | Redirect Policy | TLS Verification |
|---|---|---|---|
| `cloud-providers` (openai_compatible.rs:326-334) | `reqwest::Client::builder().timeout(120s).read_timeout(60s)` | `redirect(Policy::none())` — **redirects refused** | Default (system roots) |
| `model-manager` (http_source.rs:47-54) | `connect_timeout(30s).read_timeout(60s)` | **Follows redirects** (by design for HF CDN) | Default |

**Critical finding:** The OpenAI-compatible adapter **refuses redirects** (line 332) because "a redirect is a second destination the privacy gate never saw." This is correct — a redirect would bypass the gate.

The HTTP model source **follows redirects** intentionally (http_source.rs:11-12: "HuggingFace and every other model host hand the bytes off to a CDN"). Safety relies on **digest verification at install time** (store.rs:543-548), not the transport.

### 4.2 Offline Gate and Loopback Handling

**Privacy gate** (`ai-orchestrator/src/privacy.rs`):

- `ExecutionMode::LocalOnly` — blocks all `Destination::Remote`
- `offline_mode` — blocks any destination where `!stays_on_this_machine()` (line 322)
- Loopback literal (`127.0.0.0/8`, `::1`) → `Destination::Loopback` → allowed
- Hostname (`localhost`, `whisper.local`) → `Destination::Remote` **unless** `verified_loopback_host == Some(host)` (line 303-306)

**D-073 FIXED (cccc456):** Per-connection pin replaces policy-wide boolean. `GateInputs::verified_loopback_host` names one host; a pin for `whisper.local` does not promote `sneaky.example.com` (test `a_verification_pin_names_one_host_and_cannot_move_another`).

**D-074 FIXED (cccc456):** Unsupported schemes (`ftp://`, `file://`, `unix://`) classified as `Destination::Unknown` → `is_remote() == true` → refused.

**D-086 OPEN:** `InvokerPolicy::verified_loopback_host` defaults to `None` and **no production code ever sets it** (grep confirms only definition, read at invoker.rs:377, and tests). Result: `http://localhost:11434` classified as `Destination::Remote` → refused even for `Loopback` profile. Literal `127.0.0.1` and `[::1]` pass.

> **Impact:** Usability defect (fails closed), not a leak. Local models configured by DNS name cannot be used until transport pins the address.

### 4.3 Credential Handling in Network Path

- `cloud-providers/openai_compatible.rs:217-228` — `token()` calls `CredentialSource::bearer_token(credential_ref)`; token added via `bearer_auth()`; **never logged**.
- `keyring_source.rs:319` — `bearer_token` delegates to `retrieve` → OS keyring; secret never in `Debug` (test `the_secret_is_not_reachable_through_an_error_or_the_debug_form`).
- `apps/desktop/src/translate.rs:417-424` — `EnvCredentialSource::bearer_token` reads from env var named by reference; reference in config, secret in env.

**Verdict:** ✅ Credentials isolated from logs, errors, config, Debug output.

---

## 5. AI Privacy Boundaries

### 5.1 Gate Enforcement Points

Every AI task path goes through `Invoker::gated` (invoker.rs:362-411):

```rust
let inputs = GateInputs { ... };
let destination = PrivacyGate::authorize(&entry.profile, &inputs);
match destination {
    Err(denial) => { record denial; return Err(ProviderError::PrivacyDenied(denial)); }
    Ok(destination) => { /* only now resolve adapter and build request */ }
}
```

**Key properties:**
- Denial **never reaches the provider** (invoker.rs:16-18)
- Every call gated independently — fallback candidates re-evaluated (invoker.rs:19-21)
- Route record carries **no user content** by construction (invoker.rs:53-55)

### 5.2 Provider Registration Controls

`cloud-providers/openai_compatible.rs:138-199` — `registry_entry` validates:
- Remote endpoint **must be `https://`** (line 164-172)
- Loopback endpoint allows `http://` or `https://`
- `ProviderProfile.location` must agree with classified destination (line 315)
- `approved_data_classes` enumerated per provider (lines 188-192)

**Test evidence:** `a_plaintext_remote_endpoint_is_refused_when_the_entry_is_built` (line 1257), `a_loopback_endpoint_registered_as_remote_is_refused` (line 1143).

### 5.3 Disclosure and Consent Flow

- `ai_cloud_consent` (per-category opt-in) — `GatePolicy::allow_cloud(category)`
- `ai_disclosure_acknowledged` (per-provider) — `entry.disclosure_acknowledged`
- Both required for remote routes in `Hybrid`/`CloudOnly` modes (privacy.rs:363-373)

**Verdict:** ✅ Gate is central, mandatory, and tested. No bypass path found.

---

## 6. Model Download Integrity

### 6.1 Digest Verification

- `ModelStore::install_staged` (store.rs:527-590) **streams SHA-256** (64 KiB chunks) — never buffers full file
- Mismatch → `StoreError::DigestMismatch` — staged file left, installed model untouched
- Different digest for same `id` → `StoreError::DigestConflict` — **refused, not overwritten** (line 557-559)
- Reinstall same digest → `StoreError::AlreadyInstalled` — no-op

### 6.2 Byte Ceiling (D-065 FIXED, D-077 FIXED)

- `DEFAULT_MAX_DOWNLOAD_BYTES = 8 GiB` (download.rs:56)
- Stated length > ceiling → refused **before body requested** (download.rs:212-217)
- Lengthless source → stopped **mid-stream** when count passes ceiling (download.rs:331-338)
- Partial file past ceiling → **discarded** (not left to wedge resume) (download.rs:334-338, 235-240)

### 6.3 Archive Extraction

**Not audited in this workspace.** The C# upstream uses `ZipUnpacker` with containment checks (SECURITY_AUDIT.md §4). Rust workspace downloads model files (GGUF, ONNX, etc.) that are **not archives** — they are placed directly. If archive extraction is added, zip-slip/tar-slip must be audited.

### 6.4 Pre-flight Checks

- `ModelStore::can_install` (store.rs:453-496) — digest present, free space, GPU/VRAM/RAM requirements
- `ModelStore::can_transfer` (store.rs:512-521) — stated size ≤ download ceiling
- Both checked **before download starts** (store.rs:449-451)

**Verdict:** ✅ Strong core. Remaining: no disk-space preflight for lengthless transfers (SA-002).

---

## 7. Secret Leakage Scan

**Method:** `grep -rn` for credential patterns (`sk-`, `AKIA`, `ghp_`, `hf_`, `password`, `secret`, `api.key`, `bearer`) across `.rs`, `.toml`, `.json`.

**Results:** Zero real secrets found. Only occurrences:
- Test tokens: `"sk-token"`, `"sk-rotated"`, `"sk-DO-NOT-SHOW-1234"` (clearly test fixtures)
- Configuration references: `credential_ref: "provider/compat/default"` (reference only)
- `.gitleaks.toml` rule definitions (policy, not secrets)

**Keyring debug safety:** `KeyringCredentials::Debug` shows only `service` name (line 310). `MemoryStore::Debug` shows account names only (line 157). Tests verify secret not in debug/error output (keyring_source.rs:436-448).

**Verdict:** ✅ No secret leakage in tracked files.

---

## 8. DoS / Resource Exhaustion

### 8.1 Input Size Caps (Parser Level)

| Parser | Cap | Location |
|---|---|---|
| Matroska chapters XML | 16 MiB document, 256 depth, 200k elements, 100k atoms | `matroska_chapters.rs:48-54` |
| Settings JSON | 4 MiB | `settings/src/lib.rs:163` |
| Model index JSON | 4 MiB | `store.rs:43` |
| OCR image | 64 MiB | `tesseract.rs:41` |
| TSV output | 16 MiB | `tesseract.rs:44` |
| Video frame RGBA | 32 MiB | `video-engine/lib.rs:47` |
| PNG frame | 16 MiB | `video-engine/lib.rs:53` |
| ffprobe output | 256 KiB / 8 MiB | `video-engine/lib.rs:56`, `tracks.rs:38` |
| Download ceiling | 8 GiB (configurable) | `download.rs:56` |
| HTTP request body | 4 MiB | `openai_compatible.rs:54` |
| HTTP response body | 8 MiB | `openai_compatible.rs:51` |
| SSE line buffer | 1 MiB | `openai_compatible.rs:57` |

### 8.2 Unbounded Allocation Checks

- **Matroska XML parser** (matroska_chapters.rs:383-396): `element_count` incremented per start tag; checked against `MAX_XML_ELEMENTS` (200k) at line 383-384. Stack depth checked against `MAX_XML_DEPTH` (256) at line 494-496.
- **XML text decoding** (line 691-714): Entity references resolved with 16-char lookahead; numeric refs validated as valid XML chars.
- **Download** (download.rs:316-339): `progress.received_bytes` checked against `max_bytes` after each chunk; partial discarded if exceeded.
- **HTTP streaming** (http_source.rs:116-134): Bounded channel (capacity 4) between response task and caller — backpressure prevents memory buildup.

**Verdict:** ✅ Every parser and network path has hard caps. No unbounded allocation on hostile input found.

---

## 9. Cross-Cutting Findings vs DEFECT_REGISTER

| Register Row | Status | Assessment Agreement | Evidence |
|---|---|---|---|
| **D-030** `ttf-parser` unmaintained | OPEN | **AGREE** — transitive via renderer; `cargo deny check` passes with `unmaintained = "workspace"` warning | `deny.toml:84` |
| **D-055** `lru 0.16.4` unsound (RUSTSEC-2026-0253) | BLOCKED | **AGREE** — not in resolved feature graph (`iced` uses `tiny-skia`); `cargo tree -i lru` empty | `DEFECT_REGISTER.md:66` |
| **D-056** Video frame 256 KiB cap | FIXED | **AGREE** — `run_tool` now takes explicit stdout limit (32 MiB frames) | `video-engine/lib.rs:56, 770` |
| **D-065** Model download byte ceiling | FIXED | **AGREE** — `DEFAULT_MAX_DOWNLOAD_BYTES`, `TooLarge` paths, `can_transfer` preflight | `download.rs:56, 212, 331`; `store.rs:512` |
| **D-067** Blocking calls in async / cancellation | FIXED | **AGREE** — `spawn_blocking` for ffmpeg/ffprobe/Tesseract; `Cancel` polled in all wait loops; kill-and-reap verified by tests | `app.rs` (W1-B concurrent), `video-engine/lib.rs:839`, `audio-engine/lib.rs:359`, `ocr-engine/tesseract.rs:634` |
| **D-073** Loopback verification pin | FIXED | **AGREE** — per-host pin in `GateInputs`/`GatePolicy`; test `a_verification_pin_names_one_host_and_cannot_move_another` | `privacy.rs:263-271`, `invoker.rs:76-81` |
| **D-074** Unsupported scheme assumed local | FIXED | **AGREE** — `Destination::Unknown` → `is_remote()` → refused | `privacy.rs:442-445`, test line 1005 |
| **D-077** Over-ceiling partial wedges download | FIXED | **AGREE** — partial discarded on both over-ceiling paths | `download.rs:235-240, 334-338` |
| **D-086** `verified_loopback_host` never set | OPEN | **CONFIRMED** — grep finds only definition, read, tests. DNS-name loopback refused. | `invoker.rs:92, 377`; `privacy.rs:1074-1078` |
| **D-088** `spawn_blocking` panic payload flattened | OPEN | **CONFIRMED** — 5 sites in `app.rs` use `.unwrap_or_else(|e| Err(format!(... {e})))` | `DEFECT_REGISTER.md:101` |

---

## 10. Release-Blocking Findings

**None.** All findings are either fixed, fail-closed usability defects (D-086), or diagnosability improvements (D-088). The security architecture fails closed on every verified boundary.

---

## 11. Recommended Corrections

| ID | Finding | Correction | Acceptance Criteria |
|---|---|---|---|
| SA-001 | `verified_loopback_host` never set (D-086) | Implement DNS resolution + pinning in transport layer; pass resolved IP to `GatePolicy`. Or: refuse DNS-name loopback endpoints with explicit error naming accepted literals (`127.0.0.1`, `[::1]`). | Offline-mode gateway call to `Loopback` profile at `http://localhost:<port>` either passes (pinned) or is refused with specific error message. |
| SA-002 | No disk-space preflight for lengthless transfers | Add `free_bytes` check in `Downloader::run` for lengthless sources, or document that ceiling is the only bound. | A lengthless transfer on a disk with < ceiling free space fails with `InsufficientSpace` before writing ceiling bytes. |
| SA-003 | Archive extraction not audited | If archive support added, implement containment check equivalent to `ZipUnpacker` (resolve entries against root, reject `..`, absolute, symlinks outside root). | Archive with `../etc/passwd` entry refused; symlink entry pointing outside root refused. |
| SA-004 | `spawn_blocking` panic payload lost (D-088) | Match `JoinError::try_into_panic()` and carry payload message into returned error. | A panic inside `spawn_blocking` closure produces an error containing the panic message, not just "task failed". |

---

## 12. Regression Test Requirements

Each correction above must add/extend a test:
- SA-001: `a_loopback_hostname_is_pinned_or_refused_with_clear_error` in `privacy` tests
- SA-002: `a_lengthless_transfer_on_full_disk_fails_before_ceiling` in `download` tests (mock `statvfs`)
- SA-003: Archive tests in new extraction module (if added)
- SA-004: `a_panic_in_spawn_blocking_preserves_payload` in `app.rs` tests

---

## 13. Conclusion

The Rust workspace demonstrates a mature security posture: zero `unsafe`, centralised offline gate with per-host loopback pinning, credential isolation via OS keyring seam, digest-verified atomic model installs, bounded I/O at every layer, and cancellation with kill-and-reap. The two open defects (D-086, D-088) are usability/diagnosability issues that fail closed. No release-blocking vulnerabilities found.

**Assessment status:** ✅ **PASS** (with documented open items)