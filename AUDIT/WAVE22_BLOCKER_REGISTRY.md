# Wave 22 Blocker Resolution Registry

- Audit date: 2026-12-27 (UTC)
- Repository: `https://github.com/zeiad6/subtitleedit-rust`
- Historical Wave 21 registry: `AUDIT/WAVE21_BLOCKER_REGISTRY.md` (tracked file
  left unchanged); earlier Wave 20/21 audits are also unchanged
- Pre-Wave-22 `main` base: `939d7a9`
- Code / merge HEAD covered: `main@16fa6e2` (PR #60 merge, 2026-12-27T04:13:46Z)
- Closeout documentation branch: `docs/wave22-closeout`
- Hosted evidence baseline: CI `52055319178` (11/11), Arabic ASR benchmark
  `52055319208` (1/1), Security `52055404824` (5/5), Fuzz `52055412459` (1/1),
  Release dry run `52055396723` (6/6) — all on `main@16fa6e2`
- Status vocabulary: `RESOLVED_VERIFIED`, `IMPLEMENTED_UNVERIFIED`,
  `PARTIALLY_RESOLVED`, `BLOCKED_EXTERNAL_AUTHORIZATION`,
  `BLOCKED_EXTERNAL_RESOURCE`, `BLOCKED_TECHNICAL`, `NOT_REPRODUCED`,
  `NEEDS_REVIEW`

Wave 21 registry rows remain the historical record. This registry records the
Wave 22 status of every blocker that Wave 22 touched, plus new residual items
found in Wave 22 and the cross-cutting verification notes.

## Summary table

| ID | Blocker (short) | Wave 22 status | One-line evidence / limit |
| --- | --- | --- | --- |
| D-015 | Upstream Google Lens credential in upstream C# repo | `BLOCKED_EXTERNAL_RESOURCE` | Rust history/tree clean (`gitleaks git` 276 commits / 12.95 MB, `gitleaks dir` 12.07 MB, no leaks); hosted Security `gitleaks` passed; rotation is upstream owner's action; nothing suppressed |
| D-017 | Local OCR/ASR/TTS execution not fully wired | `PARTIALLY_RESOLVED` | Desktop forced alignment (PR #54) and local translation (PR #56) wired and tested; hosted installer checks ran installed CLI/desktop `--version`/`--help`; runtimes/models not bundled; OCR/TTS/diarization gaps remain |
| D-018 | Desktop video/waveform/AI panels (hardware audibility residual) | `RESOLVED_VERIFIED` panel/transport; hardware audibility `BLOCKED_EXTERNAL_RESOURCE` | Existing local transport tests pass in 2888-test gate; hosted `desktop` captures real Xvfb screenshots; no `/dev/snd` on host, so audible output not claimed |
| D-019 | No platform installers or code-signed artifacts | `PARTIALLY_RESOLVED` | PR #59 adds unsigned NSIS setup, ad-hoc DTX-free macOS `.app`/`.dmg` (ad-hoc `codesign` only), `.deb`, `.rpm`; hosted dry run `52055396723` built and verified all; signing/notarization blocked on owner certs (`BLOCKED_EXTERNAL_AUTHORIZATION` for signing) |
| D-022 | Windows/macOS desktop behaviour unmeasured | `PARTIALLY_RESOLVED` | Hosted windows-latest silent install/uninstall + registry/shortcuts + installed `--version`/`--help`; hosted macOS arm64/x64 `codesign --verify`, `hdiutil verify`, mount and run both binaries; real GUI interaction on Windows/macOS still NOT VERIFIED |
| D-023 | iced scroll latency / Slint alternative unmeasured | `BLOCKED_TECHNICAL` | No latency harness or permitted GPU/runner measurement; `UI_FRAMEWORK_DECISION.md` stays PROVISIONAL; no latency claim |
| D-024 | Paid-provider calls and GPU inference untested | `BLOCKED_EXTERNAL_AUTHORIZATION` / `BLOCKED_EXTERNAL_RESOURCE` | Paid inference prohibited; no GPU; CPU-only local `llama-completion`/whisper.cpp evidence does not satisfy this row |
| D-030 | `ttf-parser 0.25.1` unmaintained (RUSTSEC-2026-0192) | `BLOCKED_EXTERNAL_RESOURCE` | Hosted `audit`/`deny` on `main@16fa6e2` passed with the allowed warning; no fixed upstream release; no dependency bypass |
| D-032 | SonarCloud external quality check | `PARTIAL` | Cancelled on PR #54/#56 heads (external, not required — no green claim); success on PR #55, #57, #58 (after `c8fdd07`), #59, #60 |
| D-033 | Release publication on a version tag incl. `SHA256SUMS` and provenance | `BLOCKED_EXTERNAL_AUTHORIZATION` | Tagless dry run `52055396723` success 6/6, validation artifact `release-validation` 98,860,803 B `9980a20e…` with `SHA256SUMS` 38/38 OK; `Attest build provenance` and `Publish GitHub release` SKIPPED in dry run; `git tag -l` and `gh release list` empty |
| D-055 | `lru 0.16.4` unsound (RUSTSEC-2026-0253) | `BLOCKED_EXTERNAL_RESOURCE` | Hosted `audit`/`deny` passed (allowed warning); crate not in resolved feature graph (`tiny-skia` backend); no patched `cryoglyph` release |
| D-094 | Local ASR/TTS/diarization runtime/model gap | `PARTIALLY_RESOLVED` | Desktop alignment + local translation wired (PR #54/#56); hosted Arabic benchmark 30 clips normalized WER 0.4433 (base); runtime/model not bundled; TTS/diarization gaps remain |
| APP-05 | Screen-reader support | `BLOCKED_TECHNICAL` | Iced 0.14 has no live-region/AccessKit mechanism; no screen reader/AT-SPI on host; no announcement claim |
| D-105 (new) | macOS Finder double-click document open not handled | `OPEN` | Finder delivers Apple events, not argv; desktop has no AppleEvent handler and `unsafe_code = "forbid"`; positional `FILE` / `SUBTITLE_RUST_OPEN_FILE` work; documented in `packaging/README.md` |

## D-015 — Upstream Google Lens credential in the upstream C# repository

- **Status:** `BLOCKED_EXTERNAL_RESOURCE` (unchanged ownership; repository
  evidence re-verified in Wave 22).
- **Wave 22 evidence:** local `gitleaks git --log-opts=HEAD .` scanned 276
  commits (~12.95 MB): `no leaks found`; `gitleaks dir` on a `git archive HEAD`
  tree scanned ~12.07 MB: `no leaks found`; hosted Security workflow `gitleaks`
  job passed in `52055404824` on `main@16fa6e2`. `.gitleaks.toml` does not
  suppress the upstream historical secret.
- **Remaining action:** upstream C# repository owner rotates/revokes the
  credential; no secret value was reproduced or committed in this repository.

## D-017 — Local OCR/ASR/TTS execution not fully wired to the editor

- **Status:** `PARTIALLY_RESOLVED`.
- **Wave 22 changes:** desktop forced alignment wired into the speech panel
  (PR #54, `9f9ba22`, merged `a713925`); desktop local translation wired into
  the AI panel's explicit Local provider (PR #56, `0233b36`, merged `40a6c1d`),
  using `translate_subtitle_local_first` + `NoCloud` (no cloud fallback) and a
  4096-byte per-cue cap. Hosted Windows installer check ran installed
  `subtitle-edit-cli --version` / `subtitle-edit-desktop --version` (and
  `--help`), proving the desktop binary answers headlessly.
- **Verification:** local workspace gate 2888 passed, 0 failed, 0 ignored;
  hosted CI 11/11 on `main@16fa6e2`; desktop 321 tests / ui-components 43.
- **Remaining limitation:** local whisper/llama/piper/Tesseract runtimes and
  models are not bundled or auto-downloaded; OCR/TTS/diarization desktop gaps
  and alignment/translation quality limits remain.

## D-018 — Desktop playback/panels and hardware audibility

- **Status:** `RESOLVED_VERIFIED` for panel/transport; hardware audibility
  residual `BLOCKED_EXTERNAL_RESOURCE`.
- **Wave 22 evidence:** existing local ffmpeg→player-child PCM loopback and
  default-sink selection/pause tests remain part of the 2888-test gate; hosted
  `desktop` CI starts the real shell on `Xvfb :99` (1280×820) and captures two
  real screenshots (`desktop-shell-screenshots` artifact ID 17953674029).
- **Remaining limitation:** no `/dev/snd` on this host; no claim that audio is
  audibly rendered.

## D-019 — No platform installers or code-signed artifacts

- **Status:** `PARTIALLY_RESOLVED`; signing/notarization part
  `BLOCKED_EXTERNAL_AUTHORIZATION`.
- **Wave 22 changes (PR #59, `f87c615`, merged `296cb6b`):**
  - `packaging/windows/subtitle-edit.nsi` — NSIS 3 Unicode machine-wide
    installer (desktop, CLI, README, LICENSE, icon under
    `%ProgramFiles%\ZeidexSoft\Subtitle Edit`; Add/Remove Programs; Start Menu;
    optional `/o` associations for 12 extensions and desktop shortcut,
    unchecked by default; uninstall preserves associations changed later).
  - `scripts/build_windows_installer.ps1` / `scripts/verify_windows_installer.ps1`
    — build, assert `NotSigned`, silent install, files/shortcuts/registry,
    installed `--version`/`--help`, silent uninstall.
  - `scripts/build_macos_dmg.sh` — `Subtitle Edit.app`
    (`com.zeidexsoft.subtitle-edit`, min 11.0, both binaries, `AppIcon.icns`
    from `assets/branding/logo.icns`), ad-hoc `codesign --sign -`,
    `codesign --verify`, UDZO `.dmg` with `/Applications` symlink,
    `hdiutil verify`, mount and run both binaries.
  - `scripts/build_linux_rpm.sh` and updated `scripts/build_linux_deb.sh` /
    `scripts/verify_linux_deb.sh` — `.deb` and unsigned `.rpm` with both
    binaries, desktop entry, hicolor icons 16–512 and docs; `.rpm` uses
    `AutoReqProv: no` + explicit `Requires` mirroring the `.deb`.
- **Hosted evidence (`52055396723`, `main@16fa6e2`):** Windows setup 8,186,272
  B sha256 `6f7255a8…` verified install/shortcuts/registry/versions/uninstall;
  both DMGs `hdiutil verify VALID` and mounted binaries `0.1.0`; `.deb`
  10,421,294 B and `.rpm` 10,430,432 B built and content-validated; release job
  re-validated all names, metadata, contents and versions; `SHA256SUMS` 38/38
  OK. Unsigned artifacts are intentional (no certificates).
- **Remaining limits:** no Authenticode / Developer ID / notarization (D-019
  signing remains blocked); SmartScreen/Gatekeeper warn; `.rpm` not installed on
  Fedora/RHEL/openSUSE; AppImage not shipped; macOS Finder document open
  unsupported (D-105).

## D-022 — Windows and macOS desktop behaviour unmeasured

- **Status:** `PARTIALLY_RESOLVED` (headless install/run evidence added; real
  GUI behaviour still unmeasured).
- **Wave 22 evidence:** hosted Windows runner executed the installer silently,
  checked installed files, Start Menu shortcuts, registry, ran both installed
  binaries `--version`/`--help`, and uninstalled silently; hosted macOS arm64
  and x64 runners built the app, verified ad-hoc signature and `hdiutil verify`,
  mounted the DMG and ran both binaries `--version` (0.1.0). The Linux `desktop`
  job captures real Xvfb screenshots on every CI run.
- **Remaining limitation:** no interactive Windows or macOS GUI session or
  rendering/input verification; no claim of Windows/macOS GUI behaviour beyond
  the headless install and binary checks.

## D-023 — iced scroll latency and Slint alternative unmeasured

- **Status:** `BLOCKED_TECHNICAL` (unchanged).
- **Wave 22 note:** no latency benchmark or Slint toolchain was available or
  measured; `AUDIT/UI_FRAMEWORK_DECISION.md` stays PROVISIONAL; no latency or
  superiority claim is made.

## D-024 — Paid-provider calls and GPU inference untested

- **Status:** `BLOCKED_EXTERNAL_AUTHORIZATION` (paid) /
  `BLOCKED_EXTERNAL_RESOURCE` (GPU).
- **Wave 22 note:** no paid inference call or GPU run was made; the hosted
  Arabic benchmark and local CPU probes remain CPU-only evidence.

## D-030 — `ttf-parser 0.25.1` unmaintained, no fixed release

- **Status:** `BLOCKED_EXTERNAL_RESOURCE`.
- **Wave 22 evidence:** hosted Security `audit` and `deny` jobs passed on
  `main@16fa6e2`; `cargo audit` exits 0 with the advisory as an allowed
  warning; no dependency change or bypass.
- **Remaining action:** replace when a fixed upstream release exists.

## D-032 — SonarCloud external quality check

- **Status:** `PARTIAL`.
- **Wave 22 evidence:** SonarCloud external check was `CANCELLED` on PR #54
  head `9f9ba22` and PR #56 head `0233b36` (not a required gate; no green claim
  for those heads). All checks passed (13/13 including SonarCloud) on PR #55
  `cd038b0`, PR #57 `a83361a`, PR #58 `c8fdd07` (after fixing the taint/path
  traversal finding in `make_icns.py`), PR #59 `f87c615` and PR #60 `2d18d6c`.
- **Remaining action:** none required; record future SonarCloud results as
  observed.

## D-033 — Release publication on a version tag

- **Status:** `BLOCKED_EXTERNAL_AUTHORIZATION` (owner authorization required
  for tagging/publishing).
- **Wave 22 evidence:** tagless manual Release run `52055396723` on
  `main@16fa6e2` completed **success 6/6**:
  - build `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`,
    `x86_64-apple-darwin`, `aarch64-apple-darwin` all success;
  - `sbom` success (29 CycloneDX `.cdx.json` files in the validation bundle);
  - `release` job success: collected 9 deliverables + `SHA256SUMS` (3,461 B),
    all version checks passed (`0.1.0`), uploaded `release-validation`
    artifact ID 17954961942 (98,860,803 B, sha256
    `9980a20e6550bb58042defb1fe02a4c293f0e7ae9e04d87d8ed8140e0d5abf51`);
  - downloaded bundle verified locally: `sha256sum -c SHA256SUMS` → 38 OK,
    0 failed; individually downloaded setup.exe, deb, rpm, arm64 DMG, windows
    zip and linux tar.gz were byte-identical (`cmp`).
  - `Attest build provenance` and `Publish GitHub release` are `SKIPPED` in
    dry run (tag-gated); `git tag -l` empty, `gh release list` empty.
- **Remaining action:** owner approves a `v0.1.0` tag push; then verify the
  tag-gated attestation and GitHub Release jobs and compare published checksums
  with the table in `AUDIT/WAVE22_FINAL_REPORT.md`.

## D-055 — `lru 0.16.4` unsound under RUSTSEC-2026-0253

- **Status:** `BLOCKED_EXTERNAL_RESOURCE`.
- **Wave 22 evidence:** hosted `audit`/`deny` passed with the allowed warning;
  `lru` is in the lockfile but not in the resolved feature graph
  (`tiny-skia` backend, `cargo tree -i lru` empty); no patched `cryoglyph`
  release; no update attempted.
- **Remaining action:** revisit when upstream publishes a fixed `cryoglyph`.

## D-094 — Local ASR/TTS/diarization execution gap

- **Status:** `PARTIALLY_RESOLVED`.
- **Wave 22 evidence:** desktop forced alignment and local translation wired
  (PR #54 `a713925`, PR #56 `40a6c1d`); CLI `align`/`translate` from Wave 21
  (`1892565`) unchanged; hosted Arabic ASR benchmark `52055319208` passed with
  `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721
  normalized_cer=0.1372 language='ar' model='ggml-base.bin'`.
- **Remaining limitation:** whisper.cpp/llama.cpp/piper/Tesseract runtimes and
  models are not bundled or downloaded by the app; forced alignment and
  translation quality on broad material is unmeasured beyond the benchmark; TTS
  and diarization desktop gaps remain.

## APP-05 — Screen-reader support

- **Status:** `BLOCKED_TECHNICAL`.
- **Wave 22 note:** unchanged; Iced 0.14 lacks a live-region/AccessKit
  mechanism and this host has no screen reader or AT-SPI; no accessibility
  announcement claim is made.

## D-105 (new) — macOS Finder double-click document opening not handled

- **Status:** `OPEN`.
- **Description:** the macOS bundle declares subtitle document types in
  `Info.plist`, but Finder opens documents through an Apple event, not argv;
  `apps/desktop/src/main.rs` handles positional `FILE` and
  `SUBTITLE_RUST_OPEN_FILE` only, and the workspace forbids `unsafe`
  (`unsafe_code = "forbid"`). Documented in `packaging/README.md`.
- **Impact:** double-clicking a subtitle in Finder without the app already open
  will not hand the file to the editor; opening from terminal with the CLI or
  positional argument works (`subtitle-edit-desktop FILE`).
- **Remaining action:** implement Apple-event document handling only if an
  approved FFI/unsafe exception or safe bridge is authorized.

## Cross-cutting Wave 22 verification items

- **Full workflows on final main:** CI `52055319178` 11/11, Arabic
  `52055319208`, Security `52055404824` 5/5, Fuzz `52055412459`, Release dry run
  `52055396723` 6/6 — all `PASSED` on `main@16fa6e2`; no failed hosted jobs on
  that head.
- **PR head coverage:** PR #54 CI `52031217531` / Arabic `52031217524`; PR #55
  CI `52033286052` / Arabic `52033286099`; PR #56 CI `52037404401` / Arabic
  `52037404335`; PR #57 CI `52039484386` / Arabic `52039484270`; PR #58 CI
  `52051615016` / Arabic `52051614965`; PR #59 CI `52052848918` / Arabic
  `52052848929`; PR #60 CI `52054475027` / Arabic `52054475044` — all success;
  intermediate `main` push runs also success (see `AUDIT/WAVE22_FINAL_REPORT.md`
  §2).
- **AppImage:** evaluated and skipped — iced loads X11/Wayland client libraries
  at runtime, and FUSE/runtime bundling cannot be validated in this environment;
  not shipped, no claim.
- **`.rpm` installation:** built and inspected on hosted x86_64 and locally
  (aarch64 stub package), but not installed on Fedora/RHEL/openSUSE —
  `IMPLEMENTED_UNVERIFIED` for installation.
- **Hosted amd64 binaries on local arm64 host:** not executed locally
  (`NOT_RUN`); hosted Ubuntu runner built and validated them.
- **Local packaging smoke:** arm64 stub packages and a stub NSIS setup verify
  script logic only; real binaries and real installers are evidenced by hosted
  run `52055396723`.
- **Screenshots:** committed local captures and hosted `desktop` captures are
  real `import` images; no mockups or generated screenshots.
- **Error memory:** 439 rows; Wave 22 rows: `5033c79f-644d-49b7-8ca3-6ab6dc621562`
  (clippy `type_complexity`), `458d6310-80ca-48e1-abeb-511b27a31a95` (clippy
  `needless_borrows_for_generic_args`), `5862df07-75f6-493d-938e-976a45d3fdb6`
  (SonarCloud path traversal in `make_icns.py`), `fc2abbac-312d-4858-8c6e-d8c097ef5d4a`
  (Xvfb readiness race).
- **Not done by policy:** no version tag, GitHub Release, publication, signing
  or notarization claim, force-push, history rewrite, secret exposure, paid
  inference, or test disabling.
