# Security Audit

Current audit head: `a3c2b35ffe`. Earlier local-only results are retained in Git history; this report uses source review and GitHub Actions evidence, and does not infer success from configuration alone.

> **Scope:** this is the security audit of the upstream C# application in
> `zeiad6/subtitleedit`, not of the Rust workspace. The Google Lens key in
> SEC-1 lives in that repository's history and in the local, git-ignored `src/`
> reference tree; the Rust repository's tracked history contains no copy
> (76 commits across the local refs scanned by gitleaks, 0 findings, 2026-12-13). Rotation
> remains the owner's action. The current Rust status is in `CURRENT_STATE.md`.

## 1. Automated evidence

On `a3c2b35ffe`:

| Gate | Evidence | Result |
|---|---|---|
| Unit/regression tests | [Tests 48737096727](https://github.com/zeiad6/subtitleedit/actions/runs/48737096727) | Success |
| Cross-platform packages and smoke | [Validation 48737090897](https://github.com/zeiad6/subtitleedit/actions/runs/48737090897) | Success |
| ASR scoring tests | [ASR-eval 48737096813](https://github.com/zeiad6/subtitleedit/actions/runs/48737096813) | Success |
| CodeQL (C# security-extended) | [Security 48737096740](https://github.com/zeiad6/subtitleedit/actions/runs/48737096740) | Success |
| Dependency review | Same Security run | Success |
| Workflow lint + shellcheck | Same Security run | Success |
| NuGet direct/transitive advisory audit | Same Security run; `nuget-vulnerability-audit` artifact | Success |
| Trivy filesystem vulnerabilities/secrets/misconfiguration | Same Security run; redacted `trivy-fs-report` artifact | Success |
| OSV-Scanner | Same Security run; `osv-scanner-results` artifact | Success |
| Gitleaks full history | Same Security run; redacted `gitleaks-report` artifact | **Failure: exactly one real historical credential remains** |

A green result belongs only to the SHA and run listed above. Later product changes require fresh runs.

Repository controls enabled earlier and reviewed: dependency graph, Dependabot alerts/security updates, private vulnerability reporting, secret scanning and push protection.

## 2. Findings and remediation

### SEC-1 — Historical Google Lens credential (high, unresolved owner action)

A real Google Lens API key was compiled into `src/ui/Logic/Ocr/GoogleLens/Constants.cs` in the upstream-import commit. Anyone with the source or binary could recover it.

Remediation in the current tree:

- the constant and fallback were removed;
- `SeOcr.GoogleLensApiKey` is additive and empty by default;
- the OCR window accepts the user's own key through the existing masked API-key control;
- `LensCore` resolves the key before constructing the request and throws with a localized message when it is empty;
- `GoogleLensApiKeyTests` covers source-pattern removal, settings round-trip, request-header use and no-request-without-key behavior.

**Unresolved:** the key remains readable in Git history. Its owner must rotate/revoke it. Rotation is not claimed, and deleting the source line is not rotation. No allowlist or baseline suppresses `gcp-api-key` or `Constants.cs`; the full-history gate remains red deliberately.

The other 17 original Gitleaks findings were reviewed as false positives in public Piper voice IDs, test model filenames, synthetic GGUF tensor names and italic-setting member names. `.gitleaks.toml` scopes each exemption by rule, path and line shape; it does not suppress a commit.

### SEC-2 — Offline egress was not centrally enforced (high, remediated for reviewed paths)

Controls now present:

- `GeneralSettings.OfflineMode` defaults to `true`.
- `OfflineModeHttpClientHandler` checks the destination before sending and follows redirects itself so every hop is gated.
- Only actual loopback destinations are exempt: 127.0.0.0/8, ::1 and localhost. Wildcard bind addresses `0.0.0.0` and `[::]` are rejected.
- `HttpClientFactoryWithProxy.CreateHandler()` supplies the guarded handler to DI clients. Previously bare Ollama, ProPainter, llama.cpp, Google Lens and SeConv OCR paths were routed through it or an equivalent guard.
- `LegacyDownloader` has an explicit check because `WebRequest` bypasses `HttpClient` handlers.
- Redirect body buffering is asynchronous and cancellation-aware.

Residual boundary: this is application-level enforcement, not an OS firewall. A plugin or external process outside the reviewed process can have its own network behavior. Any new bare `new HttpClient()` in product code is a review defect.

### SEC-3 — Model/download integrity was inconsistent (high/medium, partially remediated)

`ModelStore` now provides:

- manifest SHA-256 and declared-size validation;
- resumable `.part` downloads and correct 200/206/range restart behavior;
- disk-space prechecks with a safety margin;
- atomic publication and per-model install locks;
- symlink refusal and installed-file revalidation, including same-size tampering;
- cancellation and failure cleanup.

`ArabicSpeechModels.json` contains 14 ASR/aligner entries whose hashes/sizes came from Hugging Face LFS metadata and whose license fields are explicit. Unknown URLs are not assigned invented hashes.

Legacy coverage is not universal. CrispASR, CrispEmbed and Qwen3 ASR.cpp archive paths now call `DownloadHashManager.VerifyDownloadAsync`; `DownloadServiceIntegrityTests` proves invalid payloads are rejected before unpacking. Other engines retain their existing service-specific verification or documented legacy behavior, and not every downloader is wired to `ModelStore`.

### SEC-4 — Archive and path handling (verified, no zip-slip finding)

`ZipUnpacker` resolves entries against the extraction root, rejects rooted/escaping paths, and validates tar symlink targets. Voice-pack installation flattens entry names. Model IDs are contained beneath the model root, and symbolic-link model folders are refused.

### SEC-5 — CI/release supply chain (remediated as configuration, release still blocked)

- Third-party actions are pinned to immutable commit SHAs; container images used by security jobs are digest-pinned except the documented nested OSV action-image limitation.
- Workflow/job permissions are least privilege. Release-only write/OIDC/attestation permissions are scoped to release jobs.
- Release identity is derived once, existing tags/releases are refused, and a reusable `source=build-ui` input distinguishes the legitimate SeConv caller from standalone dispatches.
- The release gate requires the four Tests shards, all security jobs and the required validation summary for the exact commit. It uses `filter=all` and the newest check-run ID, allows queued checks to register, and treats missing/skipped/failed checks as non-success.
- Packages produce SHA256SUMS, SPDX SBOM and build-provenance attestations. SeConv release assets cannot flip an existing release's name/body/prerelease state.

No release was published, so these release capabilities do not yet have an end-to-end published-artifact proof.

### SEC-6 — Licensing and redistribution (release obligation)

The application is MIT, but bundled FFmpeg/libmpv builds can be GPLv2. `THIRD-PARTY-NOTICES.md` and `MODEL-LICENSES.md` must remain with their source offers and model-specific terms. Non-commercial models are not to be presented as commercial defaults. Model weights are not committed.

## 3. Threat model summary

| Asset | Threat | Current control | Residual status |
|---|---|---|---|
| Subtitles/audio/images | Unwanted cloud upload | Default-on offline gate and loopback-only exemption | External processes/plugins remain outside the application gate |
| Vendor credentials | Source/binary/history disclosure | User settings, no embedded key, secret scanning | Historical Google Lens key still requires rotation |
| Model files | Mirror substitution, truncation, tampering | Publisher hashes, size checks, atomic verified install, pinned archive checks | Coverage is partial, not every legacy downloader |
| Archive extraction | Zip-slip/symlink escape | Containment and target validation | No known finding in reviewed extractor |
| CI credentials/artifacts | Action hijack, excessive token scope, tag collision | SHA pins, scoped permissions, release identity/check gates | No published derivative release yet |
| Native media libraries | CVEs outside NuGet feeds | Trivy/OSV plus upstream tracking | Native CVE coverage is not proven complete |

## 4. Not verified

- No comprehensive fuzzing campaign was run over the 429 subtitle parsers.
- No GPU-specific inference security or memory-safety validation was run.
- macOS signing/notarization depends on release secrets and was not proven by a published release.
- Real multi-gigabyte downloads on hostile/interrupted physical networks were not exercised; controlled tests cover the protocol logic.

## 5. Acceptance status

| Gate | Status |
|---|---|
| Managed dependency/static/workflow scans | Pass on the cited `a3c2b35ffe` Security run |
| Current source free of embedded vendor keys | Pass for the reviewed Google API-key pattern; regression test present |
| Upstream C# history free of exposed credentials | **Fail/open — one real historical key**; this Rust repository's 76-commit local history is clean |
| Offline-by-default network enforcement | Pass for reviewed application paths |
| Model integrity available and applied universally | **Partial** — strong core and selected legacy coverage; migration incomplete |
| Tests and cross-platform package validation | Pass on the cited `a3c2b35ffe` runs |
| Release authorized | **No** — historical secret, benchmark evidence and owner approval remain open |
