# Wave 22 — Final Master Execution Report

- Date: 2026-12-27 (UTC)
- Repository: `https://github.com/zeiad6/subtitleedit-rust` (owner `zeiad6`)
- Checkout: `/root/Downloads/subtitleedit-rust`
- `main` / `origin/main`: `16fa6e2a72082b57dece67e8a0e4e33b95b0ad1a` — merge commit
  of PR #60, 2026-12-27T04:13:46Z
- Pre-Wave-22 `main` base: `939d7a98c08e51860dc5b5cb08c03c309d0cdc22` (PR #53)
- Wave 22 merged PRs (all merge commits, zero open PRs):
  - #54 `a71392529ab6bf67e8cce2df3dce6433272b2172` — desktop forced alignment
    wiring (head `9f9ba22`, 6 files, +715/−78), 2026-12-27T00:33:23Z
  - #55 `5491ff964871d922844e26c191cad86ab98648b4` — post-alignment docs
    (head `cd038b0`, 8 files, +184/−31), 2026-12-27T00:50:48Z
  - #56 `40a6c1d0f4012dbf03669cdd06e919b9e883a566` — desktop local translation
    wiring (head `0233b36`, 7 files, +804/−135), 2026-12-27T01:29:56Z
  - #57 `f1bbbf6a0e9417e16ca2748263015d2cb54fad48` — post-translation docs
    (head `a83361a`, 12 files, +435/−139), 2026-12-27T02:34:34Z
  - #58 `1ec32ebc4cf44ae80e84490952a2d41109f9ffd2` — brand icon set,
    wordmarks and installer artwork (commits `6adca9c`, `c8fdd07`; head
    `c8fdd07`, 23 files, +169/−9), 2026-12-27T03:45:07Z
  - #59 `296cb6b2110d17282a5722976ab489322db06c80` — unsigned Windows, macOS
    and Linux installers plus desktop CLI flags (head `f87c615`, 10 files,
    +1323/−41), 2026-12-27T03:55:11Z
  - #60 `16fa6e2a72082b57dece67e8a0e4e33b95b0ad1a` — README product page,
    real screenshots and screenshot CI (head `2d18d6c`, 8 files, +440/−514),
    2026-12-27T04:13:46Z
  - Closeout documentation PR on branch `docs/wave22-closeout` (this report and
    the continuity updates); its own CI is not part of the evidence snapshot
    below.
- Historical Wave 21 audit documents (`AUDIT/WAVE21_*.md`, Wave 20 audits) are
  preserved unchanged. Wave 22 companion records:
  `AUDIT/WAVE22_BLOCKER_REGISTRY.md`, `AUDIT/CURRENT_STATE.md`,
  `AUDIT/INTEGRATION_STATE.md`, `AUDIT/SESSION_CONTINUITY.md`,
  `AUDIT/ENGINEERING_DECISIONS.md` (ADR-W22-01..07),
  `AUDIT/DEFECT_REGISTER.md`, `AUDIT/RELEASE_READINESS.md`,
  `AUDIT/AGENT_EXECUTION_LOG.md`, `AUDIT/AGENT_TASK_REGISTRY.md`,
  `packaging/README.md`, `assets/branding/BRAND.md`, `docs/screenshots/README.md`,
  `CHANGELOG.md`.

Status vocabulary: `RESOLVED_VERIFIED`, `IMPLEMENTED_UNVERIFIED`,
`PARTIALLY_RESOLVED`, `BLOCKED_EXTERNAL_AUTHORIZATION`,
`BLOCKED_EXTERNAL_RESOURCE`, `BLOCKED_TECHNICAL`, `NOT_REPRODUCED`,
`NEEDS_REVIEW`.
Test / CI vocabulary: `PASSED`, `FAILED`, `CANCELLED`, `SKIPPED`, `NOT_RUN`.

## 1. Headline status

| Mission task | Status | Evidence / limit |
| --- | --- | --- |
| Product completion: desktop forced alignment and local translation wiring, desktop CLI arguments | `RESOLVED_VERIFIED` for the wiring; D-017/D-094 remain `PARTIALLY_RESOLVED` | PR #54 (`a713925`), PR #56 (`40a6c1d`), PR #59 desktop CLI (`f87c615`) + 5 tests; local `cargo test --workspace --locked` 2888 passed, 0 failed, 0 ignored; hosted CI 11/11 on `main@16fa6e2`. Local runtimes/models are not bundled. |
| Technology evaluation and replacement with evidence | `RESOLVED_VERIFIED` for evaluated choices; residual unmeasured items stay blocked | Decisions and limits recorded in §3.1 and ADR-W22-01..07; earlier evaluations (`AUDIT/UI_FRAMEWORK_DECISION.md`, `AUDIT/ASR_ENGINE_EVALUATION.md`, `AUDIT/MEDIA_PLAYBACK_EVALUATION.md`) remain provisional where they say so. No claim of GPU, paid provider, Slint or scroll-latency measurement. |
| Branding and icon set | `RESOLVED_VERIFIED` | PR #58; deterministic regeneration (`render-icons.sh` twice → identical hashes), `logo.ico` 352,878 B, `logo.icns` 78,780 B (11 PNG slots), NSIS BMPs, wordmark PNGs; `BRAND.md`; SonarCloud pass after `c8fdd07`. |
| Windows / macOS / Linux installers | `RESOLVED_VERIFIED` as unsigned artifacts on hosted runners; D-019 remains `PARTIALLY_RESOLVED` for code signing | PR #59; hosted tagless Release dry run `52055396723` built and verified setup.exe (silent install/shortcuts/registry/`--version`/`--help`/silent uninstall), both DMGs (`codesign --verify`, `hdiutil verify`, mount and run), `.deb`, `.rpm`; validation artifact `release-validation` 98,860,803 B, `SHA256SUMS` 38/38 OK. Not signed or notarized; `.rpm` not installed on an RPM distro. |
| README product page, docs, real screenshots and screenshot CI | `RESOLVED_VERIFIED` | PR #60; README rebuilt; real 1280×820 screenshots committed and reproduced by the hosted `desktop` job artifact `desktop-shell-screenshots` (ID 17953674029, bytes 206,152); README links 25/25 valid. |
| All GitHub Actions workflows run and green on `main@16fa6e2` | `RESOLVED_VERIFIED` | CI `52055319178` 11/11, Arabic ASR benchmark `52055319208` 1/1, Security `52055404824` 5/5, Fuzz `52055412459` 1/1, Release dry run `52055396723` 6/6; zero failed jobs. |
| Release publication / version tag / provenance attestation | `BLOCKED_EXTERNAL_AUTHORIZATION` (D-033) | No tag exists (`git tag -l` empty), no GitHub Release; dry run skips `Attest build provenance` and `Publish GitHub release` by design. Owner authorization required. |
| Signing / notarization | `BLOCKED_EXTERNAL_AUTHORIZATION` (D-019) | Authenticode and Developer ID certificates are owner-held resources; installers are unsigned by design and verified as `NotSigned`. |
| Residual capability gaps (bundled ASR/TTS/translation runtime, hardware audio, screen readers, real Windows/macOS GUI, paid providers/GPU, AppImage, `.rpm` install on RPM distro, Finder document open) | `PARTIALLY_RESOLVED` / `BLOCKED_EXTERNAL_RESOURCE` / `BLOCKED_TECHNICAL` / `IMPLEMENTED_UNVERIFIED` | Listed in §5 and `AUDIT/WAVE22_BLOCKER_REGISTRY.md`. None is claimed verified without evidence. |
| Continuity docs, handoff, error memory | `RESOLVED_VERIFIED` | This report, `AUDIT/WAVE22_BLOCKER_REGISTRY.md`, updated continuity files, `CHANGELOG.md`, handoff (untracked, atomic update with backup); error DB 439 rows with four Wave 22 entries verified by SELECT. |

## 2. Repository and hosted CI baseline (`main@16fa6e2`)

| Workflow | Run ID | Result | Jobs (UTC start–end) |
| --- | --- | --- | --- |
| CI | `52055319178` | `PASSED` 11/11 | desktop 04:13:56–04:16:32; check ubuntu 04:13:55–04:14:30; test ubuntu 04:13:56–04:15:01; clippy ubuntu 04:14:03–04:14:41; check windows 04:13:51–04:14:58; clippy windows 04:13:51–04:15:15; test windows 04:13:51–04:16:07; benchmark 04:13:56–04:15:06; fmt 04:14:10–04:14:27; macos 04:13:53–04:19:55; media-ocr 04:13:56–04:15:37 |
| Arabic ASR benchmark | `52055319208` | `PASSED` 1/1 | arabic-benchmark 04:14:02–04:17:21; `clips=30 strict_wer=0.5390 normalized_wer=0.4433 strict_cer=0.1721 normalized_cer=0.1372 language='ar' model='ggml-base.bin'`; 70.34 s CPU evaluation; validator `PASS: Arabic benchmark report meets all expectations` |
| Security | `52055404824` | `PASSED` 5/5 | deny 04:14:47–04:15:06; audit 04:14:47–04:15:08; gitleaks 04:14:47–04:14:56; sbom 04:14:45–04:15:01; codeql 04:14:50–04:29:39 |
| Fuzz | `52055412459` | `PASSED` 1/1 | fuzz-smoke 04:14:53–04:20:47 |
| Release (manual dispatch, `dry_run=true`, tagless) | `52055396723` | `PASSED` 6/6 | build x86_64-unknown-linux-gnu 04:14:43–04:18:26; build x86_64-pc-windows-msvc 04:14:40–04:19:18; build x86_64-apple-darwin 04:14:41–04:26:46; build aarch64-apple-darwin 04:24:40–04:28:58; sbom 04:29:04–04:29:19; release 04:29:36–04:29:58 |

Release job steps observed in the log: `Collect artifacts and generate
SHA256SUMS` (`PASSED`, 9 files + 3,461-byte checksum manifest),
`Validate release artifacts` (`PASSED`; `✓ Release CLI version matches: 0.1.0`,
`✓ Release desktop version matches: 0.1.0`, `✓ .deb version matches: 0.1.0`,
`✓ .deb binaries report 0.1.0`, `✓ All artifact validation passed`),
`Upload validation artifacts (dry run evidence)` (`PASSED`, artifact
`release-validation`, 98,860,803 B). `Attest build provenance` and
`Publish GitHub release` are `SKIPPED` by design in a dry run.

### PR head runs (all `PASSED`; SonarCloud external check noted separately)

| PR | Head | CI run | Arabic run | SonarCloud | Merged as |
| --- | --- | --- | --- | --- | --- |
| #54 | `9f9ba22` | `52031217531` success | `52031217524` success | external check `CANCELLED` (D-032, not required) | `a713925` |
| #55 | `cd038b0` | `52033286052` success | `52033286099` success | 13/13 checks success | `5491ff9` |
| #56 | `0233b36` | `52037404401` success | `52037404335` success | external check `CANCELLED` (D-032, not required) | `40a6c1d` |
| #57 | `a83361a` | `52039484386` success | `52039484270` success | 13/13 checks success | `f1bbbf6` |
| #58 | `c8fdd07` | `52051615016` success | `52051614965` success | 13/13 checks success (after `c8fdd07`) | `1ec32eb` |
| #59 | `f87c615` | `52052848918` success | `52052848929` success | 13/13 checks success | `296cb6b` |
| #60 | `2d18d6c` | `52054475027` success | `52054475044` success | 13/13 checks success | `16fa6e2` |

`main` push runs observed at intermediate merges: `a713925` CI
`52032114105` / Arabic `52032114011` success; `40a6c1d` CI `52038262748` /
Arabic `52038262690` success; `f1bbbf6` CI `52045124519` / Arabic
`52045124615` success; `1ec32eb` CI `52052415682` / Arabic `52052415743`
success; `296cb6b` CI `52053427459` / Arabic `52053427515` success;
`16fa6e2` CI `52055319178` / Arabic `52055319208` success.

## 3. Task detail

### 3.1 Technology evaluation and replacement

| Area | Evaluated / rejected alternatives | Decision and reason | Evidence | Limit / residual |
| --- | --- | --- | --- | --- |
| UI shell | iced vs egui vs Slint (Avalonia is C#/.NET and rejected by the Rust-only constraint) | Keep iced 0.14 as the working choice; `UI_FRAMEWORK_DECISION.md` stays PROVISIONAL | Desktop build, 321 desktop tests (2888 workspace total), hosted `desktop` Xvfb run with real screenshots | Scroll latency and Slint remain unmeasured (D-023) |
| ASR runtime | whisper.cpp-compatible CLI adapter vs cloud API; whisper.cpp pinned to v1.9.6 (`96ec4d9…`), FLEURS `ar_eg` pinned revision | Keep local-first `whisper-cli` adapter; hosted benchmark proves the adapter end-to-end on CPU | Arabic benchmark `52055319208`: 30 clips, normalized WER 0.4433 (base model) | No GPU; 30 clips / one dialect; runtime and model not bundled (D-094) |
| Local translation | llama.cpp `llama-completion` + GGUF vs cloud fallback | Explicit `Cloud`/`Local` desktop provider; `Local` runs `translate_subtitle_local_first` behind a `NoCloud` wrapper — never falls back to cloud; 4096-byte per-cue limit | PR #56 tests (8 new desktop tests), desktop 316 after PR #56; local CPU probe from Wave 21 | Runtime/model not bundled; D-024 paid calls/GPU untested |
| TTS / OCR / playback | piper/espeak-ng, Tesseract, ffmpeg child + audio `player` | Keep existing adapters; hosted `media-ocr` installs `espeak-ng` and runs strict TTS test; playback covered by local transport tests | CI `media-ocr` job success; local tests 2888 total | No `/dev/snd` audible check (D-018 residual); diarization/TTS desktop gaps remain (D-094) |
| Icon generation | ImageMagick 7 + Python stdlib `.icns` assembler vs Node/sharp, Rust icon crates, `iconutil` (macOS-only), hand-edited binaries | Dependency-free deterministic pipeline; committed 8-bit exports are the packaging source of truth | `render-icons.sh` run twice → identical SHA-256 for every export; `logo.ico` 7 frames, 352,878 B; `logo.icns` 11 slots, 78,780 B; hosted PR #58 green | Rasterisation depends on host ImageMagick/FreeType SVG delegate; hashes are stable on one host only |
| Windows installer | NSIS 3 vs Inno Setup / WiX / MSI | NSIS 3 Unicode (LZMA solid) because `makensis` runs on Linux for syntax checks and the same script runs on `windows-latest`; add/remove programs, Start Menu, optional (`/o`, unchecked by default) associations for 12 extensions and desktop shortcut; uninstall preserves associations changed later | Local `makensis` smoke (532,114 B stub setup, `MZ`, members); hosted Windows build/verify: setup 8,186,272 B, `NotSigned`, silent install → `subtitle-edit-cli 0.1.0`/`subtitle-edit-desktop 0.1.0` → silent uninstall | Unsigned (D-019); only Windows runner executes it |
| macOS packaging | Native `codesign`/`hdiutil` bundle script vs third-party DMG tools; Developer ID + notarization | Native `scripts/build_macos_dmg.sh`: `Subtitle Edit.app` (both binaries, `AppIcon.icns`, `Info.plist` `com.zeidexsoft.subtitle-edit`, 11.0+), ad-hoc `codesign --sign -`, UDZO `.dmg` with `/Applications` symlink, `hdiutil verify`, mount and run both binaries | Hosted arm64 log: `codesign` ad-hoc, `hdiutil: verify ... VALID`, mounted binaries `0.1.0`; hosted x64 log: `hdiutil: verify ... VALID`, both `0.1.0` | No Developer ID / notarization (D-019); Finder double-click document open not handled (D-105) |
| Linux packaging | `.deb` + `.rpm` vs AppImage / Flatpak / Snap | Ship unsigned `.deb` (dpkg-deb) and `.rpm` (rpmbuild, `AutoReqProv: no` + explicit `Requires`, hicolor icons 16–512). AppImage skipped: iced loads X11/Wayland client libraries at runtime and FUSE/runtime bundling cannot be verified here; Flatpak/Snap likewise unverified | Hosted Linux job: `.deb` extracted CLI 0.1.0 and verified; `.rpm` metadata + contents verified; release job re-validates both with `dpkg-deb`/`rpm` | `.rpm` not installed on Fedora/RHEL/openSUSE; amd64 packages not executed on this arm64 host |
| Screenshot CI | Keep no image vs Xvfb + xdotool + ImageMagick `import` with readiness wait | Capture two real 1280×820 window screenshots on explicit `Xvfb :99`, fail on early exit/panic log, upload pinned `actions/upload-artifact@cf430e03…` (v7.0.2) as `desktop-shell-screenshots` | Hosted desktop job log: `Xvfb :99 -screen 0 1280x820x24`, `import` → 111,643 B and 110,050 B PNGs, artifact 17953674029 (206,152 B zip) | Linux Xvfb only; no Windows/macOS GUI screenshots |
| Workflow supply chain | Pinned action SHAs, `cargo audit`/`cargo deny`, gitleaks, CodeQL, CycloneDX SBOM | Kept pinned SHAs; added no new action except pinned upload-artifact; hosted Security 5/5 | Security `52055404824`; local gitleaks git 276 commits / 12.95 MB and dir 12.07 MB no leaks | D-030 (`ttf-parser 0.25.1`), D-055 (`lru 0.16.4`) allowed warnings, no fixed upstream release |

### 3.2 Product code changes

- **PR #54 — desktop forced alignment (`9f9ba22`):** `forced_alignment::align_with_cancel` + cancellation test; `apps/desktop/src/speech.rs` adds `Alignment` and `align_transcript` (local `whisper-cli` alignment of the current document text as reference, keeps transcript wording); speech panel wiring reuses `asr_audio`/`asr_model`/`asr_language`, background busy/generation/cancel state, bounded preview, one-undo-step insert/replace, mutual exclusion with transcription; English/Arabic locale keys; desktop tests 308.
- **PR #56 — desktop local translation (`0233b36`):** `TranslationProviderKind::{Cloud (default), Local}` (`snake_case`), `ai_provider`/`ai_llama_binary`/`ai_llama_model` preferences (trimmed, old files default to Cloud); `translate_cues_local` via `translate_subtitle_local_first` with `CancellableLocal` and `NoCloud` (no cloud fallback), 4096-byte per-cue limit enforced before starting, typed error mapping; AI panel Cloud/Local picker hides cloud fields for Local, needs no endpoint/consent/disclosure, runs on `tokio::task::spawn_blocking` with independent `ai_local_cancel` cancelled by shared `cancel_ai_run()`, applies results as one undo step; `FocusTarget::AiLlamaBinary`/`AiLlamaModel`; 11 English/Arabic locale keys; 8 new desktop tests; desktop tests 316, ui-components 43.
- **PR #59 — desktop CLI (`apps/desktop/src/main.rs`):** positional `FILE` opens that subtitle; `SUBTITLE_RUST_OPEN_FILE` fallback; `--version`/`-V` and `--help`/`-h` print and exit without opening a window; 5 unit tests. Workspace tests 2883 → 2888.

### 3.3 Branding, README and documentation

- `assets/branding/`: `render-icons.sh` regenerates deterministic stripped 8-bit
  PNGs (`logo-16` … `logo-1024`), `logo.ico` (7 frames, 352,878 B, sha256
  `e12ea2a373f316aaf318f96725ae6e58fd0be63cb3e5c8ddd515622e12ca0a7b`),
  `logo.icns` (11 slots, 78,780 B, sha256
  `aa8402d954e307b50889fe6c73cd7dae7dec6892591221dc219914688a6836dc`),
  `logo-64.rgba`, wordmark PNGs and NSIS BMPs from `installer/*.svg`
  (`make_icns.py` stdlib only, inputs resolved from the script directory after
  SonarCloud flagged the argv path; regenerated outputs byte-identical).
  `assets/branding/BRAND.md` documents palette, files, consumers and misuse.
- `README.md` rebuilt as a product page: light/dark wordmark `<picture>`,
  badges, bilingual screenshot, installer matrix, CLI reference, build/test
  gates, architecture, measured limits and links; 25 relative links valid.
- `docs/screenshots/`: `desktop-shell-bilingual.png` (125,777 B, sha256
  `c46e3e4986d4876413761d1fa88b88d1abc25c451e939efc28025632566e0dc9`),
  `desktop-shell-bilingual-checks.png` (122,042 B, sha256
  `462b4ebfd17a48bb431beca6236aab76e519edc5d956c17b7402a47f6ed915b7`),
  `fixture-bilingual.srt` (868 B, sha256
  `ce1da6c925f75b3829ef40e98d43a2bef84cb563bdfa67512d7798c6a0eba1d8`), with
  recipe/sizes/hashes in `docs/screenshots/README.md`.
- Hosted `desktop` job (main CI `52055319178` and PR #60 run `52054475027`)
  captured `desktop-shell-ci.png` (111,643 B, sha256
  `927c0f5fd37385f148846cbf98c4a9b41ef5079f0453f4e8e9e5adf0f7d7fd05`) and
  `desktop-shell-ci-selected.png` (110,050 B, sha256
  `01220ba53ddfe4052f0a3c7fe9d494933690154bd0301a672d27b2dfeb864c8b`),
  both 1280×820; identical hashes across PR #60 and `main` artifacts.
- `docs/USER_GUIDE.md`: Wave 22 status, desktop CLI arguments, truthful
  installer and Windows/macOS limits/troubleshooting.

### 3.4 Hosted artifact evidence (Release dry run `52055396723`, `main@16fa6e2`)

Downloaded `release-validation` artifact (ID 17954961942, 98,860,803 B, sha256
`9980a20e6550bb58042defb1fe02a4c293f0e7ae9e04d87d8ed8140e0d5abf51`, matching
the API digest and upload log) contains `SHA256SUMS` (3,461 B, 38 entries) plus
29 CycloneDX SBOM files and 9 deliverables. `sha256sum -c SHA256SUMS` → 38 OK,
0 failed. Individually downloaded artifacts were byte-identical (`cmp` OK) to
the bundle for setup.exe, deb, rpm, arm64 dmg, windows zip and linux tar.gz.

| Artifact (inner file) | Size (bytes) | SHA-256 | Hosted artifact (zip bytes / digest prefix) |
| --- | ---: | --- | --- |
| `subtitle-edit-0.1.0-windows-x64-setup.exe` | 8,186,272 | `6f7255a859b9561c0dbc4aff38636637e0619316202bb9631950c636760ec476` | `subtitle-edit-windows-x64-installer` 7,833,337 / `436688b7…` |
| `subtitle-edit_0.1.0_amd64.deb` | 10,421,294 | `3455d8d44534ae5e0f816b635ea3bbf4c4763b0c33ba9a75ad293c8b890a774e` | `subtitle-edit-linux-deb` 10,420,247 / `44fda2c6…` |
| `subtitle-edit-0.1.0-1.x86_64.rpm` | 10,430,432 | `3623cbeeedf6565e10be497ef4d3ac216f2bf67003dbef5e2b44ef7432914943` | `subtitle-edit-linux-rpm` 10,422,257 / `f5b21ad4…` |
| `subtitle-edit-0.1.0-macos-arm64.dmg` | 11,249,620 | `07b7d5122f6455c39a719cef74f39f77aa9d1a1b5b16edbe1d76f6f1dce9f3ad` | `subtitle-edit-macos-arm64-dmg` 11,210,072 / `70c07f65…` |
| `subtitle-edit-0.1.0-macos-x64.dmg` | 12,380,601 | `ddf46661f72180e598563d3fe774006bc67148bb3c4894a970078bf73524bbf0` | `subtitle-edit-macos-x64-dmg` 12,350,131 / `cc5e2ea4…` |
| `subtitle-edit-windows-x64.zip` | 11,201,571 | `6662d9fe43f3d8a54208a5f44eeef14d653da9e2757d67f00f90ce6caf24daaa` | `subtitle-edit-windows-x64` 11,180,438 / `47cfec15…` |
| `subtitle-edit-linux-x64.tar.gz` | 14,017,626 | `29889168b4bc25a5059ba10f7f466f2fa303f7e9f8b7fe4f20d42bd1b3acb7f2` | `subtitle-edit-linux-x64` 13,984,031 / `8cf0dd80…` |
| `subtitle-edit-macos-arm64.tar.gz` | 10,304,385 | `fb9a494f9b828f46a91ff2967dc02af4b72dee786a289660175856e9840d8b99` | `subtitle-edit-macos-arm64` 10,287,724 / `4877be20…` |
| `subtitle-edit-macos-x64.tar.gz` | 10,916,745 | `2da691886b70c2c13064a34db642d90825ea71eeef29153d30547c41d798b869` | `subtitle-edit-macos-x64` 10,902,622 / `11a3d493…` |

- **Windows installer verification (hosted `windows-latest` log):** setup built
  8,186,272 B, sha256 `6f7255a8…`; `signature status: NotSigned`; versions
  0.1.0; silent install, then installed `cli: subtitle-edit-cli 0.1.0`,
  `desktop: subtitle-edit-desktop 0.1.0`; silent uninstall; final log line
  `windows installer verified: install, shortcuts, registry, versions, uninstall`.
  7-Zip inspection: subtype NSIS-3 Unicode; members include desktop.exe
  20,571,136 B, cli.exe 8,352,768 B, LICENSE, README.md, modern wizard/header
  BMPs and NSIS DLLs. Portable zip members checked (LICENSE, README.md,
  cli.exe 8,352,768, desktop.exe 20,571,136).
- **macOS verification (hosted arm64 and x64 logs):** app built and ad-hoc
  signed, `hdiutil: verify ... VALID`, mounted image binaries report
  `subtitle-edit-cli 0.1.0` and `subtitle-edit-desktop 0.1.0`.
- **Linux packages (hosted ubuntu log + local inspection):** `.deb` built
  10,421,294 B, extracted CLI reports 0.1.0, `verified
  subtitle-edit_0.1.0_amd64.deb`; `dpkg-deb -I`/`-c` and `rpm -qip`/`-qlp`
  inspection on the downloaded files confirms version 0.1.0, both binaries,
  desktop entry, LICENSE/README, and hicolor icons 16–512 (8 sizes). `.rpm`
  built 10,430,432 B and verified in the release job.
- Local packaging smoke (arm64 host, stub binaries — not a substitute for the
  hosted real-binary evidence): NSIS setup 532,114 B sha256
  `ba6052677a618a3607f0311d3f5d2aaf89937d25501a120716a602be92b7e111` (`MZ`,
  members checked); `.deb` `subtitle-edit_0.1.0_arm64.deb` 34,164 B sha256
  `26fa3bd66854e56217f979640cb93b233ea0ea9a02b975bc58fd7b37ad0e4eeb` verified
  with 8 icons; `.rpm` `subtitle-edit-0.1.0-1.aarch64.rpm` 42,138 B sha256
  `72f6f5e81510ec6dd4a61f41dad77d19f122db53dba566e5d65af01fa6786e40`
  inspected; extracted release validation script simulation exit 0 against
  staged artifacts (`/tmp/opencode/relsim`); `bash -n` on shell builders.

### 3.5 Failures found and fixed in Wave 22

No hosted job failed on the final `main@16fa6e2` state. During the wave:

- Clippy `type_complexity` in desktop speech code (PR #54 work) — fixed with a
  `SpeechResultCues` type alias; error DB row
  `5033c79f-644d-49b7-8ca3-6ab6dc621562`.
- Clippy `needless_borrows_for_generic_args` in a desktop test (PR #56) —
  fixed; error DB row `458d6310-80ca-48e1-abeb-511b27a31a95`.
- SonarCloud external quality check cancelled on PR #54 and PR #56 heads
  (D-032, not a required gate; no green claim for those heads); PR #55, #57,
  #58, #59, #60 checks all passed including SonarCloud.
- SonarCloud taint analysis failed PR #58 on `make_icns.py` argv-backed paths
  — fixed in `c8fdd07` by deriving fixed inputs from the script directory
  (regenerated outputs byte-identical); error DB row
  `5862df07-75f6-493d-938e-976a45d3fdb6`.
- iced desktop panicking with `XNotSupported(XOpenDisplayFailed)` when launched
  before Xvfb readiness — the CI script now waits until
  `xdotool getdisplaygeometry` succeeds before starting the shell; error DB
  row `fc2abbac-312d-4858-8c6e-d8c097ef5d4a`.
- Earlier artifacts of this wave (desktop alignment/translation code, branding)
  were verified by hosted runs at their merge heads; no dependency was added
  beyond workspace path dependencies already present in the lockfile, and
  `Cargo.lock` was updated only for those merged PRs.
- Error memory: 439 rows total at closeout; the four Wave 22 rows above were
  inserted with explicit named columns and verified by SELECT.

### 3.6 Local verification

- `cargo test --workspace --locked` → **2888 passed, 0 failed, 0 ignored,
  68 result lines** (`/tmp/opencode/test-packaging.log`); desktop 321,
  ui-components 43.
- `cargo fmt --all -- --check` exit 0; workspace clippy clean on merged code;
  `bash -n` on `scripts/build_macos_dmg.sh`, `scripts/build_linux_rpm.sh` and
  `scripts/verify_linux_deb.sh`; `yaml.safe_load` valid for `ci.yml` and
  `release.yml`; 25 README relative links checked, 0 missing; docs links
  checked; `git diff --check` clean.
- Local gitleaks: `gitleaks git --no-banner --redact --log-opts=HEAD .` → 276
  commits, ~12.95 MB, `no leaks found`; `gitleaks dir` over a `git archive HEAD`
  tree → ~12.07 MB, `no leaks found`.
- No local tag, release, publication, force-push, secret exposure or test
  disabling occurred.

## 4. Local vs hosted — what is verified where

| Claim | Local evidence | Hosted evidence | Verdict |
| --- | --- | --- | --- |
| Workspace builds/tests | 2888 passed, 0 failed, 0 ignored (Linux arm64) | CI `test (ubuntu-latest)`, `test (windows-latest)`, `macos`, `media-ocr` all success on `16fa6e2` | `PASSED` |
| Desktop shell boots and renders real content | local Xvfb screenshots committed | `desktop` job captured two real screenshots and uploaded artifact 17953674029 | `PASSED` (Linux Xvfb only) |
| Windows installer installs/verifies/uninstalls | NSIS syntax/compile smoke with stub binaries only | windows-latest build + silent install + registry/shortcuts + `--version`/`--help` + silent uninstall, `NotSigned` | `PASSED` (unsigned, headless CLI checks; GUI unmeasured) |
| macOS DMG valid and binaries run | shell syntax only (no macOS host) | arm64 + x64: `codesign --verify`, `hdiutil verify`, mount and run both binaries | `PASSED` (ad-hoc signature; GUI unmeasured) |
| Linux `.deb`/`.rpm` contain correct files and metadata | arm64 stub-package build/verify + real hosted files inspected locally | ubuntu runner builds `.deb`/`.rpm`, release job validates metadata/contents/icons and extracted `--version` | `PASSED` (`.rpm` not installed on RPM distro; amd64 binaries not run locally) |
| Arabic ASR benchmark | Wave 19 local reports reproduced by validator | hosted benchmark `52055319208` PASS, 30 clips, normalized WER 0.4433 | `PASSED` (CPU, 30 clips) |
| Security/supply chain | local gitleaks clean; no new dependencies | Security `52055404824` 5/5 (audit, deny, gitleaks, CodeQL, SBOM) | `PASSED` (D-030/D-055 allowed warnings) |
| Release publication/attestation | not attempted | skipped in dry run (`dry_run=true`) | `BLOCKED_EXTERNAL_AUTHORIZATION` (D-033) |

## 5. Blockers and residual limitations

Full statuses and evidence: `AUDIT/WAVE22_BLOCKER_REGISTRY.md`.

- **D-033** — tag/release publication, provenance attestation and GitHub
  Release: `BLOCKED_EXTERNAL_AUTHORIZATION`. Dry run `52055396723` proves the
  pipeline through validation and evidence upload; nothing was tagged or
  published.
- **D-019** — code signing/notarization: `PARTIALLY_RESOLVED`. Unsigned
  installers exist and are verified; Authenticode and Developer ID certs are
  not available.
- **D-017 / D-094** — desktop forced alignment and local translation are wired
  and tested; local ASR/translation runtime and models are not bundled; OCR/
  TTS/diarization gaps remain: `PARTIALLY_RESOLVED`.
- **D-022** — hosted Windows/macOS installers and binaries are exercised
  headlessly; real GUI interaction on Windows/macOS is still unmeasured:
  `PARTIALLY_RESOLVED`.
- **D-018** — transport/panel verified locally; no `/dev/snd` hardware
  audibility check: residual `BLOCKED_EXTERNAL_RESOURCE`.
- **D-024** — paid providers and GPU inference untested:
  `BLOCKED_EXTERNAL_RESOURCE`.
- **D-023** — iced scroll latency and Slint alternative unmeasured:
  `BLOCKED_TECHNICAL`.
- **D-030 / D-055** — upstream advisories without fixed releases:
  `BLOCKED_EXTERNAL_RESOURCE` (audit/deny exit 0 with allowed warnings).
- **D-032** — SonarCloud external check: cancelled on PR #54/#56 (not
  required), green on PR #55/#57–#60; `PARTIAL`.
- **APP-05** — screen-reader live-region support: `BLOCKED_TECHNICAL` (Iced
  0.14 has no live-region/AccessKit; no screen reader or AT-SPI on this host).
- **D-105 (new)** — macOS Finder double-click document opening is not handled
  (Finder delivers files via Apple events, not argv; `unsafe_code = "forbid"`):
  `OPEN`; CLI positional `FILE` and `SUBTITLE_RUST_OPEN_FILE` work.
- **Packaging residuals** — AppImage not shipped (runtime library bundling and
  FUSE validation not possible here); `.rpm` not installed on Fedora/RHEL/
  openSUSE; Windows SmartScreen/macOS Gatekeeper will warn about unknown
  publisher; macOS Finder document open unsupported.
- **External** — D-015 upstream Google Lens credential rotation is the upstream
  C# repository owner's responsibility (Rust tracked history and worktree scans
  clean; nothing suppressed in `.gitleaks.toml`).

## 6. Release decision

- No version tag, GitHub Release, publication, provenance attestation or
  signing claim was made; `git tag -l` is empty and `gh release list` is empty.
- The tagless dry run `52055396723` (workflow_dispatch, `dry_run=true`) is
  **green 6/6** and its validation artifacts are uploaded (artifact ID
  17954961942) with `SHA256SUMS` verified 38/38. The publishing path remains
  tag-gated and requires explicit owner authorization (D-033).

## 7. Next actions (owner-gated)

1. **Authorize the release** (tag `v0.1.0` push) when ready; after authorization
   verify the tag-gated `Attest build provenance` and `Publish GitHub release`
   steps and compare published SHA-256 values against §3.4 (D-033).
2. **Provide signing identities** if signed installers are wanted: Authenticode
   certificate for Windows, Developer ID + notarization for macOS (D-019).
3. **Run real-host GUI smoke tests**: launch the `.deb`/`.rpm`/setup/DMG on
   physical Windows, macOS and Linux desktops; install the `.rpm` on
   Fedora/RHEL/openSUSE (D-022, packaging residuals).
4. **Decide local runtime/model distribution** for ASR/TTS/alignment/translation
   (bundle or guided download, licence review) and close the remaining
   D-017/D-094 gaps.
5. **Rotate the upstream Google Lens credential** in the upstream C# repository
   (D-015) — not possible from this repository.
6. Consider a macOS Apple-event handler (with an approved FFI/unsafe policy) to
   make Finder double-click document opening work (D-105).
7. Revisit D-030/D-055 when upstream fixed releases appear; do not bypass
   dependency resolution without review.
8. Keep monitoring hosted `main` runs after future commits; record any new
   failure in error memory and continuity docs.
