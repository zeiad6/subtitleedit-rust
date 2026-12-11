# Final Engineering Report — Verification Snapshot

Review head: `a3c2b35ffe`. This is a final **status report for the current engineering stage**, not a claim that the release acceptance criteria are complete. The PR remains a draft and no derivative release has been published.

## 1. Repository inspection coverage

The audit covered the solution layout, `src/libse`, `src/libuilogic`, `src/ui`, `src/seconv`, tests, model/download services, HTTP clients, settings/language data, native packaging inputs, installer directories, GitHub workflows, dependency manifests/lockfiles, model/license documentation and prior `AUDIT` reports.

Detailed inventories live in `ARCHITECTURE.md`, `FEATURE_MATRIX.md` and `DEPENDENCY_AUDIT.md`. The source contains 429 subtitle-format handlers and a feature-first Avalonia application; no superficial README-only review was used as acceptance evidence.

## 2. Original architecture

The upstream snapshot was already Avalonia 12.2.1 on .NET 10, not a WinForms application requiring a rewrite:

```mermaid
flowchart LR
    UI[UI / Avalonia] --> Logic[LibUiLogic]
    Logic --> Core[LibSE]
    CLI[SeConv] --> Logic
    CLI --> Core
```

The original model-download and network behavior varied per engine. Offline enforcement and publisher-verified installation were not uniform, and the original release workflows did not require every new validation/security gate.

## 3. Updated architecture

The same process and project separation is preserved. Additions are focused gates and services:

- offline-aware HTTP handling and redirect enforcement;
- manifest/model-install verification and shared download-space handling;
- pinned engine-archive verification;
- Arabic localization/rendering tests and cloud screenshot capture;
- deterministic ASR scoring under `tools/asr-eval`;
- same-runner A/B benchmarking under `tools/benchmarks`;
- independent validation, security and release-gate workflows.

Mermaid diagrams for the ASR, model and release flows are in `ARCHITECTURE.md`.

## 4. Defects discovered

The reproducible defects and security findings included:

1. embedded Google Lens credential in source/history;
2. network clients bypassing the offline gate or checking only the first redirect destination;
3. wildcard bind addresses treated as loopback;
4. incomplete model integrity/resume/disk-space/tamper handling;
5. unverified CrispASR, CrispEmbed and Qwen3 ASR.cpp archives despite known hashes;
6. `seconv` host cancellation not reaching the existing Ctrl+C cancellation source;
7. OCR splitter fidelity and Arabic ink-edge alignment defects;
8. Linux X11 startup failing when GLX and EGL were unavailable because no software fallback remained;
9. SeConv packages containing unwanted `libse.xml` files;
10. workflow/release identity and check-selection defects;
11. ASR fixture mistakes in edit counts, normalization order and floating-point equality;
12. BenchmarkDotNet's default 120-second build timeout producing `Statistics: null` rather than usable measurements.

## 5. Fixes implemented

Each fix was kept scoped: user-key migration, guarded HTTP factory usage, per-hop redirect checks, `ModelStore`, download resume/restart and disk-space checks, publisher hash/size manifest entries, archive verification, cancellation propagation, OCR/Arabic tests, X11 software fallback, package cleanup, release identity/check gates, ASR-eval and the A/B summarizer.

No parser family, editor shell, subtitle format, settings directory or public engine interface was wholesale replaced.

## 6. Security findings and remediation

`SECURITY_AUDIT.md` is the authoritative report. Current source has no embedded Google Lens key; offline and model-integrity controls are tested. The historical key remains a real open finding and **must be rotated by its owner**. Gitleaks reports exactly one finding after narrowly scoped false-positive rules; that finding is intentionally not suppressed.

No stable release is permitted while this remains unresolved.

## 7. Dependency updates and audits

No blind package-wide upgrade was performed. Existing versions and licenses are inventoried in `DEPENDENCY_AUDIT.md` and `THIRD-PARTY-NOTICES.md`.

On `a3c2b35ffe`, CodeQL, dependency review, actionlint, NuGet direct/transitive audit, Trivy and OSV-Scanner succeeded in [Security run 48737096740](https://github.com/zeiad6/subtitleedit/actions/runs/48737096740). Native-library CVE coverage remains a separate limitation.

## 8. UI and Arabic changes

Arabic and English now each contain 5,452 leaf UI strings. Arabic/RTL tests and actual cloud-generated screenshots cover the main, settings and speech-to-text views. OCR splitting and Arabic ink-edge alignment were corrected without widening tolerances. X11 retains OpenGL for mpv but can fall back to Skia's software framebuffer when no GL backend exists.

No premium-shell rewrite or shortcut reorganization was introduced; preserving established workflows was intentional.

## 9. ASR engine comparison

A reusable scoring harness computes strict/normalized WER/CER, timestamp error and DER with schemas and golden fixtures. Its CI run proves the calculator independently of model inference.

A real CrispASR v0.8.56 CPU comparison then ran Rumble-2-Flash Q8_0 and Qwen3-ASR 0.6B Q4_K on the same first 30 FLEURS `ar_eg` clips, with no failed clips. Rumble scored normalized WER 14.1156% versus Qwen3's 19.8980%, with lower RTF as well. This is one dataset subset and one run, not a universal model ranking or proof that application code improved accuracy. Full evidence is in `ASR_BENCHMARKS.md` and `AUDIT/results/fleurs-ar_eg-crisp-0.8.56-30/`.

## 10. Arabic benchmark results

The identified FLEURS source is pinned at `70bb2e84b976b7e960aa89f1c648e09c59f894dd` under CC-BY-4.0: 428 `ar_eg` test clips and 647 `en_us` test clips. The first 30 `ar_eg` clips (341.5 seconds) were evaluated for both models in [run 48737091031](https://github.com/zeiad6/subtitleedit/actions/runs/48737091031). Rumble's normalized WER was 5.7823 percentage points lower in this exact run. The remaining 398 `ar_eg` clips, `en_us`, and additional Arabic dialect datasets were not evaluated.

See `ASR_BENCHMARKS.md` and `tools/asr-eval/BENCHMARK.md`.

## 11. CPU/GPU performance results

The same-runner SeConv A/B run completed successfully on `2b642c4eb5` ([run 48725262183](https://github.com/zeiad6/subtitleedit/actions/runs/48725262183)). All four methods report `no statistically supported difference`; the drift control was unstable and WebVtt candidate 2 had N=14. The earlier build-timeout run produced no measurements and is retained only as failure evidence. Full results and raw artifacts are indexed in `PERFORMANCE_REPORT.md`.

The FLEURS CPU run measured process-per-clip RTF 0.23847 for Rumble and 0.27800 for Qwen3, including a fresh process/model initialization for every clip. Aggregate CPU utilization was about 377% for both models on the multi-core runner.

GPU inference is **blocked** because no authorized GPU infrastructure was provided. No VRAM, TensorRT or CUDA performance number is claimed.

## 12. Memory and processing performance

Historical local SeConv measurements remain documented in `PERFORMANCE_BASELINE.md`, but are not used as proof of branch superiority. BenchmarkDotNet `MemoryDiagnoser` data in the A/B harness measures the spawning host, not the SeConv child process, and is therefore excluded from any SeConv memory claim.

The real CPU ASR run recorded peak RSS of 1,208,436 KiB for Rumble and 1,207,300 KiB for Qwen3. Separate model-load time and persistent-server throughput were not measured; timing scope is explicitly process-per-clip.

## 13. Backward compatibility results

Settings directories, model locations, subtitle formats and application structure are preserved. The Google Lens shared-key behavior is the intentional security exception: users must supply their own key. `BACKWARD_COMPATIBILITY.md` records this and the absence of a destructive migration.

The full Tests suite passed on `a3c2b35ffe`, but a comprehensive upgrade matrix from every older supported version was not run and is not claimed.

## 14. Cross-platform build results

On `a3c2b35ffe`:

- [Tests 48737096727](https://github.com/zeiad6/subtitleedit/actions/runs/48737096727) succeeded.
- [Validation 48737090897](https://github.com/zeiad6/subtitleedit/actions/runs/48737090897) succeeded.
- Linux x64/ARM64 UI smoke passed after the X11 software fallback fix.
- All 12 UI/SeConv archives passed integrity, LICENSE, unwanted-file, executable, checksum and SBOM validation.
- Runtime and build-only legs remain distinguished in `PLATFORM_COMPATIBILITY.md`; a package existing does not prove every runtime feature on that OS.

## 15. CI/CD execution links

| Workflow | Evidence | Result |
|---|---|---|
| Tests | [48737096727](https://github.com/zeiad6/subtitleedit/actions/runs/48737096727) | Success on `a3c2b35ffe` |
| Validation | [48737090897](https://github.com/zeiad6/subtitleedit/actions/runs/48737090897) | Success on `a3c2b35ffe` |
| ASR evaluation | [48737096813](https://github.com/zeiad6/subtitleedit/actions/runs/48737096813) | Success on `a3c2b35ffe` |
| Security | [48737096740](https://github.com/zeiad6/subtitleedit/actions/runs/48737096740) | All jobs green except Gitleaks' one real historical finding |
| SeConv A/B | [48737090914](https://github.com/zeiad6/subtitleedit/actions/runs/48737090914) | Success; raw reviewed result is `no statistically supported difference` for every method |
| FLEURS CPU ASR | [48737091031](https://github.com/zeiad6/subtitleedit/actions/runs/48737091031) | Success: 30 `ar_eg` clips per model, 0 failed clips; measured WER/CER/RTF/RSS retained |

## 16. Release information

No release was published. PR [#1](https://github.com/zeiad6/subtitleedit/pull/1) remains a draft. No tag was created, no release was overwritten, and no stable release is authorized by this report.

Release workflows now contain identity/collision checks, required-check gates, checksums, SBOM and provenance configuration. These capabilities still require a successful end-to-end release-owner run after the blockers close.

## 17. Remaining limitations

- The historical Google Lens credential requires owner rotation and history-risk handling.
- Legacy download services are not universally migrated to `ModelStore`; model/license coverage is partial.
- Only the first 30 `ar_eg` clips were evaluated for two models. The full Arabic config, English, other dialects, VRAM and GPU behavior remain unmeasured.
- Additional Arabic dialect datasets and authorized GPU infrastructure are unavailable.
- No exhaustive subtitle-parser fuzzing campaign or complete old-version upgrade matrix was run.
- Native dependency vulnerability coverage is not equivalent to the managed NuGet result.

## 18. Deferred tasks and exact reasons

| Task | Reason deferred |
|---|---|
| Credential rotation | Only the credential owner can revoke/rotate it; agents must not claim or perform that external action without authorization |
| Real GPU ASR benchmark | No authorized GPU account/runner or permission to spend money |
| Dialect leaderboard | Appropriately licensed, pinned datasets beyond FLEURS `ar_eg` were not established |
| Full `ModelStore` migration | Each engine has distinct install/layout/update behavior; migration must remain incremental and verified rather than a blind rewrite |
| Published release | Security and acceptance gates are not all satisfied, and release publication is a human decision |

## 19. Recommended future development

1. Rotate the exposed key and re-run full-history security checks without suppressing the finding.
2. Complete the A/B review, then extend the same controlled method to real media/ASR workloads.
3. Add verified manifests per engine only with publisher evidence and explicit license terms.
4. Extend the verified FLEURS run to all 428 `ar_eg` clips and `en_us`, repeat timing runs, then add separately licensed dialect corpora and authorized GPU runners.
5. Add old-version settings fixtures and a parser fuzzing workflow.
6. Re-review release readiness only after all mandatory gates and measured acceptance criteria are green.

The engineering objective remains accuracy, reliability, compatibility and evidence—not a compilation-only declaration of success.
