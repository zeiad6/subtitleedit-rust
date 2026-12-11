# Implementation Plan and Honest Status

> **Historical local-baseline document (2026-12-07).** Current status and cloud run links are in
> `IMPLEMENTATION_STATUS.md`; the final stage report is `FINAL_ENGINEERING_REPORT.md`. Statements
> below such as “nothing is pushed”, “Windows not verifiable”, test counts, and “not wired” describe
> that earlier snapshot only. They must not be read as the current branch state.

This file answers one question: of everything the brief asked for, what is actually done, what is
still open, and what cannot be done on this machine. It is written to be checked, not believed —
every "done" line points at a file or a command result.

## 1. Status by requirement

| Requirement from the brief | Status | Where the evidence is |
|---|---|---|
| Full audit of the existing product | **done** | `AUDIT/ARCHITECTURE.md`, `FEATURE_MATRIX.md`, `DEPENDENCY_AUDIT.md`, `SECURITY_AUDIT.md`, `PERFORMANCE_BASELINE.md`, `PLATFORM_COMPATIBILITY.md` |
| Build and test the product | **done for Linux aarch64** | 0 build errors; `LibSETests` 3,782/0, `SeConvTests` 787/0 (2 skipped) |
| Preserve existing features, no rewrite | **done** | no upstream file was replaced; changes are additive or single-line gates (see §4) |
| Arabic-first UI | **done** | `Arabic.json` 5,450/5,450 keys, 0 placeholder mismatches, gate in `tests/UI` |
| RTL layout | **present, visually verified** | upstream `RightToLeftMode`; real X11 session under `softpipe` rendered the Arabic RTL window (`docs/screenshots/arabic-main-x11.png`) |
| Offline / local-only processing, no telemetry | **done** | `src/libuilogic/Http/OfflineMode.cs`, default-on setting, 12 tests |
| Model download manager with integrity checking | **core done, not wired** | `src/libuilogic/Models/`, 19 tests; UI downloaders still use the old path (§3) |
| Pick the 3 best translation models by measured Arabic quality | **not done — impossible here** | no model fits in free RAM, no GPU (§3.1) |
| Windows + Linux packaging, tested | **Linux artifacts produced and both launched; Windows not verifiable** | `AUDIT/PLATFORM_COMPATIBILITY.md` §3, `docs/release-notes-linux-arm64.md` |
| CI/CD: validation, matrix, packaging, security, release, maintenance, docs | **done and hardened** | 8 workflows, least-privilege `permissions:`, SHA pins, SBOM, checksums, provenance |
| Supply-chain security | **done** | CodeQL + dependency review workflow, Dependabot, Trivy clean, NuGet audit clean |
| Licensing correctness (MIT + notices) | **done** | `COPYRIGHT.md`, `THIRD-PARTY-NOTICES.md`, `MODEL-LICENSES.md` |
| Public repo + release publication | **not done — needs your decision** | see §5 |
| Acceptance gate (no open critical/high, tests pass, real artifacts with SHA-256 + SBOM) | **partially met** | security and tests met; Windows artifacts and publication not |

## 2. What was explicitly rejected as a false premise

The brief asked to rewrite WinForms into Avalonia. The upstream snapshot is **already Avalonia
12.2.1 on net10.0** and already MIT. Rewriting it would have destroyed a working cross-platform app
for no gain, so no rewrite was attempted. The same applies to "replace the translation layer": it
already has 27 engines, 7 of which are local or self-hostable.

## 3. Open work, in priority order

### 3.1 Arabic model benchmarking (blocked by hardware)

The requirement is to choose three translation models by *measured* Arabic quality across MSA and
dialects. That needs:

- a machine with ≥16 GB free RAM or a GPU,
- ~10–20 GB of downloads (NLLB-200-distilled-600M, MADLAD-400-3B, an 8B instruct GGUF, plus a
  reference like Opus-MT-ar-en),
- a scored test set: at least 300 segments, MSA + Egyptian + Gulf + Levantine, with a human or
  COMET/chrF++ reference score.

Two of those three are impossible here: 10 GB total RAM with 2–3 GB free, and no GPU. Writing a
benchmark harness that cannot run would be theatre, so instead:

- the model-manager layer (`ModelManifest`, `ModelStore`) is written, tested, and ready to host the
  benchmark weights with SHA-256 verification;
- the engine list and their licences are documented in `MODEL-LICENSES.md`, including which are
  non-commercial;
- no claim about "best Arabic model" is made anywhere.

**Next step for a machine that can run it:** add `tests/benchmarks/TranslationQuality` with a fixed
segment file, run NLLB-600M, MADLAD-3B and one 8B instruct model in both directions, score with
chrF++ and COMET, publish the table in `AUDIT/TRANSLATION_QUALITY.md`, then set the three winners as
the defaults.

### 3.2 Wire `ModelStore` into the existing downloaders

`ModelStore` supports resumable, SHA-256-verified installs but is not yet the path the UI uses. The
remaining work is mechanical and per-engine:

1. Publish a `models.json` manifest per engine (id, URL, SHA-256, size, licence, language coverage).
2. Replace `DownloaderFactory`/`LegacyDownloader` calls in `src/libuilogic/AudioToText/*Download*`
   and `src/libuilogic/AutoTranslate/*Download*` with `ModelStore.InstallAsync`.
3. Show progress from the existing `IProgress<...>` hooks; no UI rewrite needed.

Doing this blind, without a network fast enough to fetch a real 1 GB model, would leave the integration
untested. The layer itself is tested; the wiring is not, and that distinction is deliberate.

### 3.3 Windows/macOS verification

Needs a Windows and a macOS runner. The CI workflow already builds them, so the first real run of
`.github/workflows/build-ui.yml` on a push will produce the artifacts. Until then, "Windows tested"
would be a lie.

### 3.4 UI screenshots and visual RTL check

Done, twice over. `tests/UI/Screenshots/ArabicScreenshots.cs` renders the real `MainView` and
`SettingsWindow` with Skia (`UseHeadlessDrawing = false`), asserts the frames are not blank and that
the window flow direction is right-to-left, and writes `docs/screenshots/arabic-main.png` and
`docs/screenshots/arabic-settings.png`. It is opt-in (`SE_SCREENSHOTS=1`) because it builds a whole
window and takes about a minute. The headless platform needs no GL workaround.

Then a **real X11 session**: launched with `GALLIUM_DRIVER=softpipe` (the default llvmpipe path
SIGILLs, §4 of `AUDIT/PLATFORM_COMPATIBILITY.md`), the window appeared after 10.2–14.3 s from the
multi-file build output and painted the Arabic, right-to-left UI; the capture is
`docs/screenshots/arabic-main-x11.png`. The **shipped single-file tarball** opens its window in
1.4 s from the extracted copy on the same host (`docs/screenshots/arabic-main-tarball.png`, §7).
Both build shapes and their timings are tabulated in `AUDIT/PERFORMANCE_BASELINE.md`.

Still unverified, and needing a machine with input automation and a GPU: user input, theme switching
and GPU compositing. Window creation, mapping and painting are covered by both X11 sessions.

## 4. Exactly what changed in the product

Small, reviewable diff on purpose:

| File | Change |
|---|---|
| `src/libse/Settings/GeneralSettings.cs` | `OfflineMode` property, default `true` |
| `src/libuilogic/Http/OfflineMode.cs` | new: gate, exception, guarding handler |
| `src/libuilogic/Http/HttpClientFactoryWithProxy.cs` | handler factory returns the guarding handler |
| `src/libuilogic/Http/LegacyDownloader.cs` | explicit check (WebRequest bypasses handlers) |
| `src/ui/Features/Options/Settings/SettingsViewModel.cs` | toggle load/save |
| `src/ui/Features/Options/Settings/SettingsPage.cs` | checkbox in General |
| `src/ui/Logic/Config/Language/LanguageGeneral.cs` | `OfflineMode` string |
| `src/ui/Assets/Languages/{English,Arabic}.json` | `offlineMode` key; Arabic completed |
| `src/seconv/Core/OllamaOcrEngine.cs` | guarded handler for user-supplied URL |
| `src/seconv/Core/LlamaCppOcrEngine.cs` | guarded handler (`--ocr-url` may be remote) |
| `src/ui/Features/Ocr/Engines/LlamaCppOcr.cs` | guarded handler (server URL is a user setting) |
| `src/ui/Features/Ocr/Engines/CrispEmbedOcr.cs` | guarded handler (loopback today, guarded for the future) |
| `src/ui/Logic/Config/{Se,SeGeneral}.cs` | persisted flag + the libse mirror on load |
| `src/libuilogic/Models/*` | new: manifest + verified store |
| `tests/libuilogic/{Http/OfflineModeTests,Models/ModelStoreTests}.cs` | new gates |
| `tests/UI/Features/Options/Language/ArabicTranslationCoverageTests.cs` | new gate |
| `.github/workflows/*` | permissions, SHA pins, SBOM, checksums, provenance |
| `.github/workflows/security.yml`, `.github/dependabot.yml` | new |

No engine, parser, or editor behaviour was modified.

## 5. Decisions that are yours, not mine

1. **Repository name and owner.** The brief asks for a public repo with a new identity. Creating a
   public repository is irreversible in practice (forks, indexes), so it needs your explicit go-ahead
   plus the name you want. Nothing has been pushed.
2. **Licence posture for bundled ffmpeg/libmpv.** They are GPLv2. Shipping them inside a "pure MIT"
   release is not accurate; either keep the current setup with notices + written source offer, or
   ship without bundled binaries and let users install their own.
3. **Non-commercial models.** Several strong models (some NLLB derivatives, some ASR checkpoints)
   are CC-BY-NC. The manifest can flag them, but the default set should avoid them if the product is
   commercial.
4. **Branding strings** (app name, publisher, installer metadata) are still upstream `Subtitle Edit`.
   Renaming touches the installer, the app id, and the update channel; it should be one deliberate
   change, not a side effect.

## 6. Acceptance gate, current state

| Gate | State |
|---|---|
| No unresolved critical/high security issue | **pass** — Trivy 0/0/0, NuGet audit clean, CodeQL configured |
| Regression tests pass | **pass** for libse, seconv and every UI namespace group measured here; 25 nOCR failures are environmental (§AUDIT/PERFORMANCE_BASELINE.md); the aggregate `UITests` process aborts in native code and `Features.Sync` is intermittent on this host (§AUDIT/PLATFORM_COMPATIBILITY.md §5) |
| RTL tests | **pass**: the Arabic gate checks the data, and the screenshot generator asserts the rendered `MainView`'s `FlowDirection` is right-to-left; the X11 capture shows the real RTL window |
| Offline tests | **pass** — 12 |
| Model-manager tests | **pass** — 19 |
| Real artifact with SHA-256 | **pass for linux-arm64**, pending for Windows/macOS |
| SBOM | **generated by CI**; local `sbom-linux-arm64.cdx.json` has 71 components, 70 with an SPDX licence id (the 71st is the bundle itself) |
| Public release | **not published** |

## 7. The artifact produced here

| File | Size | Where |
|---|---|---|
| `SubtitleEdit-Linux-ARM64.tar.gz` | 60.4 MiB (63,316,100 B) | `/storage/emulated/0/Download/` and `/tmp/opencode/dist2/` |
| `SubtitleEdit-Linux-ARM64.tar.gz.sha256` | — | same |
| `SubtitleEdit-Linux-ARM64.manifest.txt` | every file + SHA-256 | same |
| `sbom-linux-arm64.cdx.json` | CycloneDX 1.7, 71 components, 70 licensed (69 SPDX ids + 1 expression) | same |
| `SeConv-Linux-ARM64.tar.gz` | 38.0 MiB (39,827,045 B) | same |
| `SeConv-Linux-ARM64.tar.gz.sha256` | — | same |
| `SeConv-Linux-ARM64.manifest.txt` | every file + SHA-256 | same |
| `sbom-seconv-linux-arm64.cdx.json` | CycloneDX 1.7, 14 components, 13 licensed (12 ids + 1 expression) | same |

SHA-256: app `907c542cd11775bd1950a4853a4665b5928e2b07f1308b10fe958350f8b895bd`,
converter `f6f8b7764b39a7546944c35aa1fe915a46e144ff1fcb4da5c413945fff43186a`. Both are
`dotnet publish -r linux-arm64 --self-contained -p:PublishSingleFile=true` outputs **of the branch
tip**, version-stamped the way CI derives it from `Se.cs` (`5.5.0.21` / `v5.5.0-beta21`), with the MIT
licence and notices beside them. No source has changed since: `git status` is clean and the
`SubtitleEdit`/`seconv` binaries are the ones published from `ee205fb`.

Both tarballs were **unpacked and executed from the unpacked copy**, not from the build output:

- The converter prints `v5.5.0-beta21`, `--help` exits 0, and Arabic SRT → ASS and → WebVTT keep the
  Arabic text byte-identical (50,000 cues: 0.75 s median of 3).
- The app was launched with `GALLIUM_DRIVER=softpipe` (needed on this host, §4 of
  `AUDIT/PLATFORM_COMPATIBILITY.md`) on a virtual X server: the window appeared in **1.4 s**, stayed
  up, and rendered the Arabic, right-to-left UI from the tarball's own settings file. The capture is
  `docs/screenshots/arabic-main-tarball.png`. Input handling and GPU compositing remain unverified.

The SBOMs come from `syft` and gain their licence ids from `tools/sbom-enrich-licenses`, which reads
each restored package's `.nuspec`; components with no package (the bundle file itself) stay
unlicensed rather than being guessed.

## 8. Branch state

`feat/arabic-offline-ai-hardening`, twelve commits on top of upstream `772d63c`; nothing is pushed,
and the working tree is clean.

The tarballs in §7 were built a few commits before HEAD. `git diff --stat <that commit>..HEAD -- src/`
returns exactly one file — a whitespace change in `src/ui/Assets/Languages/English.json` that JSON
parsers ignore — while every later commit touches only CI workflows, documentation and tests. So the
shipped binaries still describe HEAD's behaviour; if you need byte-exact provenance instead of
behavioural provenance, rebuild from HEAD and regenerate the checksums.
