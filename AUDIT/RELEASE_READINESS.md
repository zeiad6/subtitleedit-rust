# Release Readiness — 2026-12-18 (Wave 9 full run; Wave 10–18 updates)

**Final completion mission (2026-12-27, `main@7bccae2` + docs follow-up).**
The mission added the `spellcheck` crate and the CLI `lint`/`spellcheck`
verbs (3 code commits: `cd7443f`, `8f50469`, `a01e3ea`) and one test-only
timeout change in `apps/desktop/src/media.rs` (`114197f`, D-109); `7bccae2`
records the seven `FINAL_*` documents and living-doc updates. Hosted runs on
`7bccae2`: CI `52182560142` 11/11 PASS, Arabic ASR benchmark `52182560065`
PASS, Security `52182576503` 5/5 PASS (hosted `audit` job success with 5
allowed warnings and no yanked-crate timeout), Fuzz `52182587709` PASS,
tagless Release dry run `52182603301` 6/6 PASS. Local gates on the final
tree: fmt, `git diff --check`, check, clippy `-D warnings`, rustdoc
`-D warnings` and `cargo deny check` exit 0; workspace tests 2948 passed /
0 failed / 0 ignored across 70 result lines in
`AUDIT/FINAL_TEST_EVIDENCE.md`; `cargo audit` exit 0 with 5 allowed warnings
and a local yanked-check timeout (D-111); gitleaks 547 commits (~22.14 MB)
at `7bccae2`, no leaks. **Release readiness on the tag-gated rows is
unchanged:** no version tag or GitHub Release (D-033
`BLOCKED_EXTERNAL_AUTHORIZATION`), installers unsigned (D-019), D-105,
D-017/D-094, D-022/W23-L4, APP-05/W23-L1/L2 carried forward, plus the new
gaps D-108/D-110/D-112. Final mission status: `PARTIALLY_COMPLETED`.

**Wave 24 post-merge verification (2026-12-27, `main@e661374`).** PR #65
merged as `e6613747b74aa241eb6ee1fdd063e5f8dc3ee953`. Hosted runs on that
exact HEAD: CI `52127747553` attempt 2 11/11 PASS (attempt 1 `macos` job
cancelled with zero steps — runner not acquired — rerun `--failed` passed),
Arabic ASR benchmark `52127747500` PASS (30 clips, normalized WER 0.4433),
Security `52132544633` 5/5 PASS, Fuzz `52132553207` PASS, tagless Release
dry run `52132561500` attempt 2 6/6 PASS (attempt 1 `aarch64-apple-darwin`
cancelled after 15 min queued with zero steps; rerun passed; attest/publish
`SKIPPED` by design). The release job verified 38/38 `SHA256SUMS` entries
(9 artifacts + 29 CycloneDX SBOMs) and CLI/desktop/deb version `0.1.0`.
Record: [`AUDIT/WAVE24_MAIN_CI_VERIFICATION.md`](WAVE24_MAIN_CI_VERIFICATION.md).
**Release readiness on the tag-gated rows is unchanged:** no version tag or
GitHub Release (D-033 `BLOCKED_EXTERNAL_AUTHORIZATION`), installers unsigned
(D-019), D-105, D-017/D-094, D-022/W23-L4, APP-05/W23-L1/L2 carried forward.

**Wave 24 update (2026-12-27, branch `feat/design-polish-wave24` from
`main@798a5ec`).** Desktop typography and panel polish: eight IBM Plex faces
plus `OFL.txt` embedded in the binary (`assets/fonts/`), new type/spacing/
control/focus tokens and borderless empty-state style in `theme.rs`, shared
panel helpers applied to all seven side panels and media subviews in
`app.rs`, 11 release-build screenshots recaptured with hashes in
`docs/screenshots/README.md`, and `AI_X` capture coordinate fixed. Local
gates PASSED: fmt clean, `git diff --check` clean, desktop 328 passed,
workspace 2895 passed / 0 failed / 0 ignored (68 result lines), clippy
`-D warnings` exit 0, locale 675/675, 39 links valid; error memory 449 rows.
Hosted runs and independent review are recorded in
`AUDIT/WAVE24_DESIGN_POLISH.md` once the branch is pushed. **Release
readiness is unchanged on the tag-gated rows:** no version tag or GitHub
Release (D-033 `BLOCKED_EXTERNAL_AUTHORIZATION`), installers unsigned
(D-019), D-105, D-017/D-094, D-022/W23-L4, APP-05/W23-L1/L2 all carried
forward. Wave 23 snapshot below is preserved.

**Wave 23 update (2026-12-27, `main@bf910d3`).** Desktop visual design system,
all-panel UX restyle, project-scoped design/UX skills, 11 real release
screenshots and a silent 14.2 s demo (GIF/MP4/WebM + poster) merged in PR #62
(`7ebca61`, merge `bf910d3`, 58 files, +10568/−644); `docs/design/
DESIGN_SYSTEM.md`, `docs/design/SKILLS_INVENTORY.md`, `docs/media/README.md`
and an updated README/USER_GUIDE/CHANGELOG ship with it. Local gate **2891
passed, 0 failed, 0 ignored** (68 result lines; desktop 324); clippy
`-D warnings` and fmt clean; `Cargo.lock` unchanged; 42 relative links valid.
Hosted on `main@bf910d3`: CI `52079992364` 11/11, Arabic
`52079992401` PASS (30 clips, normalized WER 0.4433), Security `52080091451`
5/5 PASS, Fuzz `52080098531` PASS,
tagless Release dry run `52080105051` 6/6 PASS
(attest/publish SKIPPED). **The repository is still not release-ready on the
tag-gated rows:** no version tag or GitHub Release exists (D-033
`BLOCKED_EXTERNAL_AUTHORIZATION`), installers are unsigned (D-019), macOS
Finder double-click document opening is not handled (D-105), AppImage is not
shipped, the `.rpm` has not been installed on an RPM distro, interactive
Windows/macOS GUI behaviour is unmeasured (D-022/W23-L4), and time-based UI
motion/screen-reader live regions remain `BLOCKED_TECHNICAL` (W23-L1,
APP-05). Wave 22 snapshot below is preserved.

**Wave 22 update (2026-12-27, `main@16fa6e2`).** Branding, unsigned
installers, product README and screenshot CI merged (PR #58/#59/#60; earlier
#54/#56 wiring). Hosted runs on `main@16fa6e2`: CI `52055319178` 11/11 with
real desktop Xvfb screenshots artifact `desktop-shell-screenshots` (ID
17953674029), Arabic ASR benchmark `52055319208` PASS (30 clips, normalized
WER 0.4433), Security `52055404824` 5/5, Fuzz `52055412459` PASS, tagless
Release dry run `52055396723` 6/6. The dry run built and verified the NSIS
setup (8,186,272 B, `NotSigned`, silent install → shortcuts/registry →
`--version`/`--help` → silent uninstall), both macOS DMGs (`hdiutil verify
VALID`, mounted binaries 0.1.0), `.deb` (10,421,294 B) and `.rpm`
(10,430,432 B); `release-validation` artifact ID 17954961942 (98,860,803 B)
verified `SHA256SUMS` 38/38 locally. Local gate **2888 passed, 0 failed, 0
ignored** (68 result lines); gitleaks clean over 276 commits and the archive
tree. **The repository is still not release-ready on the tag-gated rows:**
no version tag or GitHub Release exists (D-033
`BLOCKED_EXTERNAL_AUTHORIZATION`), installers and packages are unsigned
(D-019; Authenticode/Developer ID certificates owner-held), macOS Finder
double-click document opening is not handled (D-105), AppImage is not shipped,
the `.rpm` has not been installed on an RPM distro, and Windows/macOS GUI
interaction is unmeasured. Earlier snapshots below are preserved.

Statuses: **READY**, **PARTIAL**, **NOT READY**, **NOT VERIFIED**. A release
requires every row to be READY or an explicitly accepted limitation; none of
the release-only rows is closed, so **the repository is not release-ready**.

This page supersedes the earlier wave-5 and wave-8 snapshots. Every row below
was re-measured or re-run on the Wave 9 code unless it says otherwise.

**Wave 18 follow-up (2026-12-23).** `engineering/wave12-integration` at
`32b75e7` repairs the `asr-engine` runtime contract against real `whisper-cli`
v1.9.6 (sidecar `<audio>.json`, `-sow` word splitting, `transcription[]`
offsets in ms; D-104 FIXED) and adds an env-gated real integration test over a
committed speech fixture that passed locally with tiny/base models; hosted CI
cannot install `whisper-cli`, so that test skips loudly and its skip is
published. The local gate at `32b75e7`: **2786 passed, 0 failed, 0 ignored
over 67 result lines** (strict media-ocr-equivalent 2728 plus `asr-engine`
58); fmt/clippy/rustdoc clean; `cargo audit` exit 0 with 2 allowed warnings;
`cargo deny check` exit 0; gitleaks 428 commits / 12.13 MB and a ~1.02 GB
worktree scan no leaks. Hosted CI `51425099897` at `32b75e7`: 13/13 green in attempt 2 (attempt 1
cancelled `clippy (macos-latest)` when no macOS runner was acquired; only that
job was rerun). D-025 (Arabic ASR quality/WER) was BLOCKED at that head and was closed by Wave 19 `22fb52f`; forced alignment absent.

**Later head (2026-12-23).** `d32898f` fixes the Windows parallel-test
temp-name collision exposed by run `51430781003` (`AtomicUsize` counters in
`word_document_reader::tests::write_temp`, `tts-engine::tests::tmp_dir` and
`named_formats_w17_b::tests::tmp_path`); local gate remains **2786 passed, 0
failed, 0 ignored over 67 result lines**, audit/deny exit 0, gitleaks no leaks
over 430 commits / 12.17 MB and 1.02 GB worktree. Hosted CI `51435388222` at
`d32898f`: 11/13 jobs success, 2 cancelled, 0 failed (`test (windows-latest)`
and `test (macos-latest)` passed; `check`/`clippy (macos-latest)` were not
acquired by a hosted macOS arm64 runner across attempts 1–3). No merge to
`main`, no tag.

**Wave 19 (2026-12-23).** `e2e10c9` consolidates the three macOS CI matrix
legs into one `macos` job (8 job definitions / 11 job instances) after
repeated unacquired macOS arm64 runner cancellations; `main` protection
required contexts were updated from 12 to 10. Hosted run `51455590624` at
`e2e10c9` ended **10/11 jobs success, 0 failed, `macos` cancelled
unacquired** after ~15 minutes. Hosted run `51462583003` at `1ba9a51` then
proved the consolidated `macos` job **green** (started 23:31:55Z, passed
23:36:55Z): 10/11 jobs success, with only `media-ocr` failing because its
`skipping the` log guard caught the opt-in D-028 test's unconfigured message;
all tests passed and no required media/OCR test skipped. `67cb620` rewrites
that message to `external HTTPS model download test not run: ...`; offline
`model-manager` tests pass 45 and the live HTTPS proof re-passed in 6.02 s,
while the default suite stays offline. Hosted run `51466631745` at `376580d`
(code `67cb620`) then passed **11/11 jobs** (0 failed, 0 cancelled;
`macos` 2m54s, `media-ocr` passed), with all required PR contexts green;
external `SonarCloud Code Analysis` remains failed (D-032 PARTIAL). `5a1e738` adds an opt-in external
HTTPS download + Range-resume test that passed against a public
`raw.githubusercontent.com` README (26,666 bytes; 1 passed in 0.90 s), closing
D-028 while keeping the default suite offline.
`22fb52f` measures the Rust `asr-engine` adapter on the first 30 pinned FLEURS
`ar_eg` clips (341.5 s, one dialect) through locally built whisper.cpp
`1.9.6-dev`: `ggml-base.bin` normalized WER 44.3316% / strict 53.8983% /
normalized CER 13.7168%, `ggml-tiny.bin` 57.0220% / 64.4068% / 19.6052%;
30/30 clips each, independently recomputed in Python; D-025 FIXED. Both models
trail the earlier CrispASR baselines on the same clips, larger models/other
dialects are unmeasured, hosted CI cannot install `whisper-cli`, and forced
alignment plus a bundled runtime/model remain absent. Local gate at `67cb620`:
**2787 passed, 0 failed, 0 ignored over 67 result lines**, fmt/check/clippy/
rustdoc clean, gitleaks no leaks over 434 commits / 12.32 MB and 1.02 GB; the
guard-message fix `67cb620` also repeats `cargo test -p model-manager --locked`
(45 passed) and the live HTTPS proof (1 passed, 6.02 s). No merge to `main`,
no tag.

**Wave 18 update (2026-12-21/22).** `engineering/wave12-integration` on top of
Wave 17 (`b5c573e`, read-only `ARIB` B-36/B24 reader and Unknown 103–108)
reconciles the audits and proves real TTS: `crates/tts-engine/tests/synthesizer_integration.rs`
synthesizes English and Arabic WAV through `espeak-ng 1.52.0` under
`SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`, and the hosted `media-ocr` job
installs `espeak-ng` and runs `tts-engine` inside its strict suite. The
capability matrix measures **418 registrations (394 text, 24 binary), 371
writable, 47 read-only**, covering **418 distinct C# identifiers of 429 (11
remain: 8 helper/base identifiers and 3 formats C# itself leaves unregistered;
no duplicate identifiers)**. Local gate on the Wave 18 tree: **2783 passed, 0
failed, 0 ignored over 66 result lines** (strict media-ocr-equivalent 2728
plus `asr-engine` 55); fmt, clippy `-D warnings` and rustdoc `-D warnings`
clean; `cargo audit` exit 0 with 2 allowed warnings; `cargo deny check` exit
0; gitleaks 424 commits / 12.03 MB no leaks. No merge to `main`, no tag.
Hosted CI `50952354809` at `b740641` is **13/13 green**: the `media-ocr` job
installed and version-proved `espeak-ng`, passed the strict suite with 2728
tests (0 failed, 0 ignored, including the real English/Arabic TTS test), and
`cargo test -p asr-engine --locked` passed 55 tests. Run `50935339004` at
`7aaaed2` failed only `test (macos-latest)` on the flaky blocking-task
cancellation test fixed deterministically in `b740641`.

**Wave 17 update (2026-12-21).** `engineering/wave12-integration` adds named
formats A (`AbcIViewer`, `AdobeAfterEffectsFtme`, `Cappella`,
`CaptionAssistant` and read-only `CaptionsInc` at `7c07022`), named batch B
(`GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`, `Fte` at `99c9967`), the
read-only binary CANVASs SSTG1 (`CanvassSstg1` at `0aedd82`), the
read-only Blu-ray TextST reader (`.m2ts`, `7976d18`) and Unknown 37–47
(`unknown_subtitle_batch_u1.rs` at `4b2b55c`). The
capability matrix measures **411 registrations (387 text, 24 binary), 365
writable, 46 read-only**, covering **411 distinct C# identifiers of 429
(18 remain; no duplicate identifiers)**. No merge to `main`, no tag.
Hosted CI `50867301021` at `4a65c45` is 12/13 (every job green except the
macOS `test` job, cancelled in the queue by runner capacity); CI
`50861209849` at `99c9967` is 10/13 (the three macOS jobs cancelled in the
queue). The local workspace gates on the `7c07022` integration tree are
recorded in `AUDIT/CURRENT_STATE.md`.

**Wave 14/15 update (2026-12-20).** `engineering/wave12-integration` continues
from `6db464c` through 60 commits to code head `afaf8fa` (Wave 13b format
batches; Wave 14 line-oriented text formats, playback transport `0f515f0`,
accessibility helpers `10812e2`/`4ee1fd3`, engine sort criteria `81a4f7e`,
gated OCR/TTS invoker paths and workspace pipelines `fb3e58f`; Wave 15 format
packs A/B/C/E2, ASR workflow stage `50e8c6d`, desktop speech panel `b616a86`;
pack D rejected and not merged). The registry now measures **319 registrations
(299 text, 20 binary), 282 writable, 37 read-only**, covering **317 distinct of
429 C# identifiers (112 remain)**. The branch passes the local workspace gate:
fmt, workspace clippy `-D warnings` and rustdoc `-D warnings` clean; `cargo
test --workspace --offline` **2394 passed / 0 failed / 0 ignored over 65 result
lines**; strict media-ocr-equivalent **2319 passed / 0 failed / 0 ignored over
61 lines with no skip**; `subtitle-formats` 1442; desktop 268; CLI 39; `cargo
audit` exit 0 with 2 allowed warnings; `cargo deny check` exit 0; gitleaks 389
commits / 10.33 MB, no leaks. Draft PR #43 is at remote head `c3cc6a6`, where
CI `50628542062` is 13/13 green at `c3cc6a6`; `afaf8fa` was pushed with docs at `e804fd0`, where CI `50671632258` (13/13), Security `50671978368` (5/5), Fuzz `50671984727` and Release `50671994762` (6/6) are green.

**Wave 13 update (2026-12-19).** `engineering/wave12-integration` continues from
`e22c2eb` to code head `6db464c` (SCC roll-up caption loading and EBU STL
header-only detection rejection at `9c90160` / merge `0a738bf`; AWS Transcribe
JSON and CCExtractor Timed Transcript at `9408a3f` / merge `2723808`; playback
RGBA frame streaming at `406eac3` / merge `4e51b02`; CLI `edit`/`repair` and
benchmark harness at `3e3d922` / merge `afb379f`; HTTPS range loopback TLS
test at `7a8cb5d`); the registry now measures 152 registrations (139 text, 13
binary), 144 writable, 8 read-only, covering 150 distinct of 429 C# identifiers
(279 remain). The branch passes the local workspace gate: fmt, workspace clippy
`-D warnings` and rustdoc `-D warnings` clean; `cargo test --workspace
--locked` 1890 passed / 0 failed / 0 ignored over 65 result lines; strict
media-ocr-equivalent 1816 passed / 0 failed / 0 ignored over 61 lines with no
skip; `subtitle-formats` 1033 tests; `cargo audit` exit 0 with 2 allowed
warnings; `cargo deny check` exit 0; gitleaks 352 commits / 8.44 MB, no leaks.
The branch is pushed as draft PR #43; hosted runs at `6db464c` are recorded in
`CURRENT_STATE.md` (CI `50511684488` 13/13, Security `50511692724` 5/5,
Fuzz `50511699137`, Release `50511705361`).

**Wave 12 update (2026-12-19).** `engineering/wave12-integration` at `e22c2eb`
merges 24 local branches and adds 56 registrations in 21 modules, the desktop
batch converter and settings, RTL layout wiring with 537 message IDs per
language, a bounded keyframe sweep, CLI benchmarks and `docs/USER_GUIDE.md`;
the registry now measures 150 registrations (137 text, 13 binary), 142
writable, 8 read-only, covering 148 distinct of 429 C# identifiers (281
remain). The branch passes the local workspace gate: fmt, workspace clippy
`-D warnings` and rustdoc `-D warnings` clean; `cargo test --workspace
--locked` 1847 passed / 0 failed / 0 ignored over 65 result lines; strict
media-ocr-equivalent 1773 passed / 0 failed / 0 ignored over 61 lines with no
skip; `cargo test -p subtitle-formats --locked` 1016 tests; `cargo audit` exit
0 with 2 allowed warnings; `cargo deny check` exit 0; gitleaks 343 commits /
8.23 MB, no leaks. The branch is local and not pushed; no hosted run exists
for Wave 12, and draft PR #42 at `62761e4` remains the separate playback
slice.

**Wave 11 update (2026-12-19).** `engineering/wave11-integration` at `45dcf76`
merges the chapter text formats (`75371c6`), Sony DVD Architect variants
(`f5b45b0`) and CSV/TSV formats (`76abfc0`); the registry now measures 94
registrations (87 text, 7 binary), 90 writable, 4 read-only, covering 92
distinct of 429 C# identifiers (337 remain). The branch passes the local
workspace gate: fmt, workspace clippy `-D warnings` and rustdoc `-D warnings`
clean; `cargo test --workspace --locked` 1484 passed / 0 failed / 0 ignored
over 65 result lines; strict media-ocr-equivalent 1410 passed / 0 failed / 0
ignored over 61 lines with no skip; `cargo audit` exit 0 with 2 allowed
warnings; `cargo deny check` exit 0; gitleaks 308 commits / 7.07 MB, no leaks.
The branch is local and not pushed; the separate playback slice is draft PR
#42 at `62761e4`.

**Wave 10 update (2026-12-18).** DVB Teletext is implemented at `891d480` on
`engineering/wave10-teletext-l10n`; the registry now measures 76 registrations
(69 text, 7 binary), 72 writable, 4 read-only, covering 74 of 429 C# identifiers
(355 remain). W10-02 desktop localization is merged at `0b2ce33` (from
`7a07ba2` on `engineering/wave10-l10n`; 478 message IDs per language, 49 new).
The Wave 10 integration branch passes the local workspace gate after the
`.dvbttx` dialog fix `221d2f7`: fmt, workspace clippy `-D warnings`, rustdoc
`-D warnings`; `cargo test --workspace --locked` 1375 passed / 0 failed / 0
ignored over 65 result lines; strict media-ocr-equivalent 1301 passed / 0
failed / 0 ignored over 61 lines with no skip; `cargo audit` exit 0 with 2
allowed warnings; `cargo deny check` exit 0; gitleaks 301 commits / 6.81 MB,
no leaks. Pushed as draft PR #35. Hosted at `0eacbcc`: CI `50382251883` 12/12,
Security `50382444113` 5/5, Fuzz `50382457550` green, and Release dry run
`50382473724` green after a rerun (first attempt's `aarch64-apple-darwin` job
was cancelled before steps while no runner was assigned).

## Readiness matrix

| Row | Status | Evidence at this head | What closes it |
|---|---|---|---|
| Workspace builds | **READY** | fmt, workspace clippy `-D warnings` and rustdoc `-D warnings` exit 0 at `32b75e7` (and earlier at `b740641` and on the Wave 14/15 integration branch at `afaf8fa`) | — |
| Test suite green | **READY** locally | Wave 19 head `67cb620`: **2787 passed, 0 failed, 0 ignored over 67 result lines** (the new opt-in D-028 test adds one to `model-manager`; the gate at `22fb52f` had the identical 2787 count over 67 lines); earlier 2786 passed, 0 failed, 0 ignored over 67 result lines at `32b75e7` (strict media-ocr-equivalent 2728 plus `asr-engine` 58 = 57 unit + 1 integration; the real whisper.cpp v1.9.6 test passes locally with tiny/base models and skips loudly without its environment); hosted CI `51425099897` at `32b75e7` is 13/13 green in attempt 2 (attempt 1 cancelled the unacquired `clippy (macos-latest)` job; only that job was rerun), with `media-ocr` passing the strict suite (2728 tests over 64 result lines) and `asr-engine` 58 (57 unit + 1 integration) while publishing the real-whisper skip; earlier 2783 passed at `b740641` with hosted CI `50952354809` 13/13, and 2394 passed at `afaf8fa` with strict media-ocr-equivalent 2319; the remote draft PR #43 head `c3cc6a6` passes CI `50628542062` 13/13, and hosted runs at `e804fd0` are CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727`, Release `50671994762` 6/6 | — |
| Cross-platform compile + test | **READY** at `376580d` | hosted CI `51466631745` at `376580d` (code `67cb620`) passed **11/11 jobs** including the consolidated `macos` job (2m54s) and `media-ocr` (with the guard-safe message); earlier `51462583003` at `1ba9a51` passed `macos` and 10/11 jobs (`media-ocr` failed only on its log guard catching the opt-in D-028 message, fixed in `67cb620`); earlier `51425099897` at `32b75e7` passed 13/13 jobs; earlier `50952354809` at `b740641` passed 13/13; earlier green set at `e804fd0`: CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6; the earlier `f8e6237` run failed only the two model-manager TLS tests on macOS/Windows, fixed by `6db464c` | — |
| Cross-platform desktop runtime | **NOT VERIFIED** | only Linux launches the shell | a platform smoke test |
| Fuzz smoke | **READY** at `e804fd0` | hosted Fuzz `50671984727` green at `e804fd0` (Fuzz `50511699137` at `6db464c`) | — |
| Dependency advisories | **PARTIAL** | `cargo audit` at `afaf8fa` exit 0, 2 allowed warnings (`ttf-parser` RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253; D-055) | upstream fixes |
| Licence/bans/sources | **READY** | `cargo deny check` exit 0 | — |
| Secret scanning | **READY** for the tree | gitleaks at `32b75e7`: 428 commits / 12.13 MB and a ~1.02 GB worktree scan, no leaks (the synthetic loopback-only TLS key fixture is allowlisted by exact path) | owner rotation for upstream credential |
| Portable release archives | **READY** (dry run) | Release `50671994762` at `e804fd0` (6/6) and Release `50511705361` at `6db464c` built all four targets (x86_64 Linux, aarch64 and x86_64 macOS, x86_64 Windows), the SBOM, and the dry-run validation job; publish and attestation were correctly skipped (`dry_run=true`) | tag-gated publish |
| **Tag-gated publication** | **NOT VERIFIED** | the publish step is tag-gated and was skipped on every dry run | a tagged dispatch |
| **Installers** | **NOT READY** | no MSI/MSIX, dmg/pkg, AppImage/deb/rpm | per-platform packaging toolchains |
| **Code signing** | **NOT READY** | no certificate, no signed artifact | certificates and a signing step |
| **Update path** | **NOT READY** | no updater, no channel, no rollback | a designed update mechanism |
| User documentation | **READY** in-tree | `docs/USER_GUIDE.md` documents the desktop workflow, side panels, preferences, localization/RTL, shortcuts, CLI and formats; README, CHANGELOG and AUDIT/ reconcile at `6db464c` | — |
| Feature completeness | **PARTIAL** | 418 distinct of 429 C# identifiers (11 remain: 8 helper/base identifiers and 3 formats C# itself leaves unregistered, so no registered C# format remains; no duplicate matrix identifiers); 418 registrations (394 text, 24 binary), 371 writable, 47 read-only, including the read-only `ARIB` B-36/B24 reader and Unknown 103–108 (`fe47fee`, `a6b5b7d`, wired at `b5c573e`), Wave 17 named formats A (`AbcIViewer`, `AdobeAfterEffectsFtme`, `Cappella`, `CaptionAssistant`, read-only `CaptionsInc` at `7c07022`), named batch B (`GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`, `Fte` at `99c9967`), the read-only binary CANVASs SSTG1 (CanvassSstg1 at `0aedd82`), the read-only Blu-ray TextST reader (`.m2ts` at `7976d18`) and Unknown 37–47 (`unknown_subtitle_batch_u1.rs` at `4b2b55c`), Wave 16 E3b (IaiSub, OpenDVT, Oresme Docx document at `2db9e12`), U2 (Unknown 48–58 at `702fb71`), U6 (Unknown 93–99/101 at `aaca1eb`), U5 (Unknown 81/83–92, `0b2a107` merged into `aaca1eb`), the Wave 16 reconciliation (`SamiYouTube`, plus the `SAMI`/`Netflix IMSC 1.1 Japanese`/`Scenarist Closed Captions` identifier corrections), M2 (Grid 608, InqScribe 1.1, nVivo transcript, Otter AI transcription, PE2, Smart Titler, TED Caption 2.0, TSB4, Titra, Wincaps W32 and Zero G at `4d6a29a`), U3 (Unknown 59–69 at `bfe83af`), U4 (Unknown 70–80 at `37b38f5`) and Belle Nuit Subtitler (`.stp` at `2726d81`), with Wave 14/15's 167 new registrations, playback transport (`0f515f0`), accessibility helpers (`10812e2`/`4ee1fd3`), engine sort criteria (`81a4f7e`), gated OCR/TTS invoker paths (`fb3e58f`), ASR workflow stage (`50e8c6d`) and desktop speech panel (`b616a86`) merged at `afaf8fa`; local workspace gates green at `afaf8fa`, `aee9465` (2500 tests; hosted CI `50709610755` 13/13) and the M2 tree (2522 tests; hosted CI `50722051548` at `5a98c00` 13/13), with hosted runs at `e804fd0` CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727`, Release `50671994762` 6/6; real TTS runs locally through espeak-ng 1.52.0 in the integration test and in hosted CI, the ASR adapter matches real `whisper-cli` v1.9.6 and passes an env-gated local test with tiny/base models (hosted CI skips it loudly), while word-level forced alignment and audible output on hardware are not exercised (Arabic ASR quality is measured on 30 FLEURS clips with whisper.cpp base/tiny at Wave 19, D-025 FIXED); the desktop play/pause/stop/seek transport drives the `0f515f0` playback engine with a discovered `aplay`/`paplay`/`pw-play` sink or a null fallback (D-018) | roadmap in `AUDIT/UPDATED_ROADMAP.md` |

## Definition of done

| Requirement | State |
|---|---|
| Stable Rust workspace | MET |
| Professional desktop UI | PARTIAL — working editor; shell localized (`en`/`ar`, 537 IDs each); RTL layout and batch/preferences panels wired at `e22c2eb`; playback transport (play/pause/stop/seek) wired to a discovered process audio sink or null fallback, with audible output on real hardware unverified |
| Core subtitle editing functionality | MET for the shipped formats |
| Broad and verified subtitle-format compatibility | PARTIAL — 418/429 distinct identifiers (418 registrations, 418 unique); the 11 remaining are 8 C# helper/base identifiers and 3 formats C# itself leaves unregistered, so no registered C# format remains (D-016) |
| Cross-platform application builds | MET for archives; hosted CI `50511684488` green on Ubuntu, Windows and macOS at `6db464c`, CI `50671632258` 13/13 at `e804fd0`, and Release `50671994762` at `e804fd0` built all four dry-run archives |
| Audio and video processing | PARTIAL — analysis, constant-offset sync, two-point linear drift correction, burn-in, RGBA frame streaming through ffmpeg into a bounded queue (`406eac3`); playback transport (`0f515f0`) decodes audio and video frames and is wired to desktop play/pause/stop/seek with a discovered `aplay`/`paplay`/`pw-play` sink or null fallback; audible output on real hardware unverified (D-018 residual) |
| Functional local AI inference | PARTIAL — OCR runs Tesseract; TTS runs through a discovered `piper` or `espeak-ng` and the real espeak-ng 1.52.0 English/Arabic test passes locally and in hosted CI; ASR matches real `whisper-cli` v1.9.6, passes an env-gated local integration test with tiny/base models (hosted CI skips loudly; D-104 fixed at `32b75e7`) and is measured on 30 FLEURS `ar_eg` clips with whisper.cpp base/tiny (D-025 FIXED at `22fb52f`: normalized WER 44.3316% / 57.0220%); forced alignment and a bundled runtime/model are absent |
| Optional cloud AI integrations | NOT MET — one adapter, loopback-tested |
| Arabic-first speech recognition evaluation | PARTIAL — 30 of 428 FLEURS `ar_eg` clips measured through the Rust adapter with whisper.cpp `ggml-base.bin` (normalized WER 44.3316%, strict 53.8983%) and `ggml-tiny.bin` (57.0220% / 64.4068%), independently recomputed (`22fb52f`); both trail the CrispASR baselines (14.1156% / 19.8980%), only one dialect and the two smallest whisper models were measured, and no runtime/model ships with the app |
| OCR and forced alignment | PARTIAL — OCR on images and video midpoints; constant-offset sync and linear two-point drift correction; no forced alignment or word timing |
| Translation and TTS | PARTIAL — gated translation adapter; TTS adapter synthesizes through a discovered `piper` or `espeak-ng`, proven with a real `espeak-ng 1.52.0` English/Arabic WAV integration test locally and in hosted CI; `piper` unverified |
| Offline-by-default privacy enforcement | MET in code, unverified against live endpoints |
| Secure model management | PARTIAL — OS-keyring credential source and durable store; no remote registry |
| Automated testing and fuzzing | MET — 2786 local tests at `32b75e7` (strict media-ocr-equivalent 2728 plus `asr-engine` 58); hosted CI `51425099897` at `32b75e7` is 13/13 green in attempt 2 (attempt 1 cancelled the unacquired `clippy (macos-latest)` job; only that job was rerun); earlier 2783 at `b740641` with CI `50952354809` 13/13, 2394 local tests at `afaf8fa`, hosted CI `50671632258` 13/13 at `e804fd0`, fuzz `50671984727` green at `e804fd0` |
| CI/CD and release packaging | PARTIAL — dry-run archives at `e804fd0` (Release `50671994762`); tag-gated publication unverified |
| User and developer documentation | MET for the in-tree docs — `docs/USER_GUIDE.md`, README, CHANGELOG and AUDIT/ reconcile at `afaf8fa` |
| Verified licensing and dependency compliance | MET — cargo-deny, licence policy |

## Release blockers, in order

1. Tag-gated publication has never run.
2. No installer and no signing.
3. 11 C# identifiers are outside the registry: 8 helper/base identifiers and 3 formats C# itself leaves unregistered (418 of 429 covered, 418 registrations); no registered C# format remains.
4. Real ASR passes only in an env-gated local test against built `whisper-cli` v1.9.6 (hosted CI cannot install it and publishes the skip); Arabic quality is measured on 30 FLEURS `ar_eg` clips with the two smallest whisper models (normalized WER 44.3316% base / 57.0220% tiny, trailing CrispASR baselines), while larger models, other dialects, forced alignment, a bundled runtime/model and audible playback on real hardware remain unverified; TTS is proven with espeak-ng and playback transport is wired to a process sink or null fallback.
5. Cross-platform desktop runtime unmeasured (hosted CI `50511684488` 13/13 and docs-only CI `50513637815` at `5de3c5b` are green for compile/test; the recorded `6db464c` runs remain the code-head evidence).
6. No independent review of the whole codebase; the wave-8 security review
   covers the merged slice (`crates/security/WAVE8_SECURITY_REVIEW.md`).

## Recommended release sequence

1. Push this branch, run hosted CI/security/fuzz at the pushed head, fix any
   platform failure, then continue format parity.
2. Measure larger whisper models and other Arabic dialects (Wave 19 records
   base/tiny on 30 FLEURS `ar_eg` clips at D-025 FIXED), exercise piper,
   and add word-level forced alignment.
3. Verify audible playback output on real hardware (the desktop transport and
   the discovered `aplay`/`paplay`/`pw-play` sink path are wired).
4. Run the tagged dry run, add installers and signing, then the user guide.
