# Dependency & Licence Audit

> **Historical C# snapshot.** The managed packages below belong to the upstream
> .NET tree. The Rust workspace's advisories and licences are checked by
> `cargo audit` / `cargo deny`; see `CURRENT_STATE.md`.

Measured from the audited snapshot (`772d63c`), 2026-12-07. Every version below was read from the
`csproj` files; every licence was read from the package's `.nuspec` on nuget.org (or from the
package's licence file when the nuspec had no `license` element). Nothing here is copied from
README claims.

## 1. Managed packages (direct references)

| Package | Version | Licence | Notes |
|---|---|---|---|
| Avalonia, Avalonia.Desktop, Avalonia.Fonts.Inter, Avalonia.Headless, Avalonia.Headless.XUnit, Avalonia.Themes.Fluent2 | 12.2.1 | MIT | UI framework |
| Avalonia.Markup.Declarative | 12.2.0 | MIT | |
| Optris.Icons.Avalonia (+ FontAwesome, MaterialDesign) | 12.2.1 | MIT | icon fonts |
| Svg.Controls.Skia.Avalonia | 12.0.0.13 | MIT | SVG rendering |
| SkiaSharp, SkiaSharp.HarfBuzz | 3.119.4 | MIT | wrappers; native assets separate |
| SkiaSharp.NativeAssets.Linux | 3.119.4 | **not declared in nuspec** | native `libSkiaSharp.so`; upstream Skia is BSD-3-Clause, SkiaSharp repo MIT |
| HarfBuzzSharp.NativeAssets.Linux | 8.3.1.5 | **not declared in nuspec** | native HarfBuzz is MIT |
| CommunityToolkit.Mvvm | 8.4.2 | MIT | |
| Microsoft.Extensions.DependencyInjection(+.Abstractions), .Http | 11.0.0 | MIT | |
| System.Text.Encoding.CodePages | 10.0.2 | MIT | |
| SharpCompress | 0.50.11 | MIT | archives |
| Spectre.Console, Spectre.Console.Cli | 0.57.2 | MIT | `seconv` CLI |
| Tmds.DBus.Protocol | 0.95.2 | MIT | Linux desktop integration |
| UTF.Unknown | 2.8.0 | **MPL-1.1** | file encoding detection; weak copyleft, file-level |
| TagLibSharp | 2.3.0 | **LGPL-2.1-only** | media tags; dynamic linking, licence text must ship |
| WeCantSpell.Hunspell | 7.0.1 | **licence file only** (`license.txt`) | Hunspell-derived; LGPL/MPL/GPL tri-licence upstream |
| FFmpeg.AutoGen | 9.0.1.1 | **not declared in nuspec** | bindings only (MIT upstream); the FFmpeg binaries are separately licensed (GPL/LGPL) |
| Google.Cloud.TextToSpeech.V1 | 3.18.0 | Apache-2.0 | optional online TTS |
| AvaloniaUI.DiagnosticsSupport | 2.2.3 | **not declared in nuspec** | developer diagnostics |
| BenchmarkDotNet | 0.15.8 | MIT | benchmarks |
| Microsoft.NET.Test.Sdk | 18.12.0 | MIT | tests |
| xunit.v3, xunit.runner.visualstudio | 3.2.2 / 3.1.5 | Apache-2.0 | tests |
| coverlet.collector | 10.1.1 | MIT | coverage |

### Action taken

`THIRD-PARTY-NOTICES.md` in the repository root records the resolved licences, including the four
packages whose nuspec omits a licence and the two weak-copyleft packages (UTF.Unknown,
TagLibSharp), so a redistributor has one authoritative list. No dependency was removed: none of
them is copyleft-incompatible with an MIT application, provided the LGPL/MPL notices and the
ability to replace the LGPL library are preserved.

## 2. Native / bundled components

| Component | Where | Licence | Obligation |
|---|---|---|---|
| FFmpeg (static, macOS bundle) | `installer/macBundle/THIRD_PARTY_LICENSES.txt` | **GPL v2 or later** (GPL build, not LGPL) | Full GPL text + offer of corresponding source for the exact build |
| FFmpeg (Flatpak) | `installer/flatpak/*.yaml` | distro/GPL build | Flatpak manifest pins source; GPL notice required |
| libmpv (`libmpv-2.dll`, libmpv.so.2) | Windows installer, `Product.wxs`, Flatpak | **GPL v2+ / LGPL v2.1+** depending on build | Notice + source offer for the GPL build used |
| Tesseract data, PaddleOCR models, Crisp ASR/OCR/TTS models | downloaded at runtime, not in Git | per-model (see MODEL-LICENSES.md) | surfaced in the model manager |

This is the single most important licensing fact for a fork: the **macOS DMG and the Windows
installer are not purely MIT distributions**. They aggregate GPLv2 FFmpeg/libmpv binaries. A
downstream repository must keep those notices and, for GPL binaries, the corresponding-source
offer. `THIRD-PARTY-NOTICES.md` already carries this warning.

## 3. Model licences (verified via Hugging Face API)

| Model | Licence | Redistribution |
|---|---|---|
| `openai/whisper-large-v3` | Apache-2.0 | yes, with notice |
| `google/madlad400-3b-mt` | Apache-2.0 | yes, with notice |
| `pyannote/speaker-diarization-3.1` | MIT | yes |
| `rhasspy/piper-voices` | MIT | yes |
| `facebook/nllb-200-distilled-600M` | **CC-BY-NC-4.0** | **non-commercial only** |
| `bartowski/aya-expanse-8b-GGUF` | **CC-BY-NC-4.0** | **non-commercial only** |
| `snakers4/silero-vad` | gated (HTTP 401 without token) | terms must be checked on the model card |

The code references 163 Hugging Face repositories. The full per-model audit is impossible offline
and is **not** claimed here; `MODEL-LICENSES.md` lists the verified set and states the rule used by
the model manager: a model with a non-commercial licence must be marked as such in the UI and must
never be offered as part of a commercial build.

## 4. Vulnerabilities

`dotnet list SubtitleEdit.sln package --vulnerable --include-transitive` (2026-12-07) returned:

```
UI, LibSE, LibSETests, SeConv, UITests, SeConvTests, LibUiLogic, LibUiLogicTests
- no vulnerable packages given the current sources
```

This checks the NuGet advisory database only. It does not cover native libraries (FFmpeg, libmpv,
SkiaSharp) and does not prove absence of vulnerabilities. CI adds `dependency-review` and CodeQL
so a new advisory fails a pull request instead of being discovered after release.

## 5. Lock files / reproducibility

- Only `src/ui/packages.lock.json` exists (`RestorePackagesWithLockFile=true` in `UI.csproj`).
- `LibSE`, `LibUiLogic`, `SeConv` and all test projects restore floating within their version
  ranges; a transitive bump can change a build without a repository change.
- There is no `Directory.Packages.props` (central version management), so versions are duplicated
  per project.

Recommended (not yet applied, because it changes build inputs repo-wide and needs CI validation):
enable `RestorePackagesWithLockFile` for every project and restore with
`--locked-mode` in CI. Tracked as a follow-up rather than silently introduced.

## 6. Supply-chain posture of CI

Measured before changes: 7 workflows, only `deploy-docs.yml` declares `permissions:`, actions are
pinned to major tags (`actions/checkout@v5`), no dependency-review job, no CodeQL, no SBOM, no
artifact attestations. See SECURITY_AUDIT.md for the remediation applied.

## 7. Current cloud verification

The baseline above is historical. On `a3c2b35ffe`, [Security run 48737096740](https://github.com/zeiad6/subtitleedit/actions/runs/48737096740) confirmed success for dependency review, NuGet direct/transitive vulnerability audit, Trivy filesystem scan, OSV-Scanner, CodeQL and workflow lint. Machine-readable reports are uploaded as run artifacts. Gitleaks remains red for one historical Google Lens credential and is documented separately; it is not converted into a dependency-scan failure or suppressed.

No blanket dependency upgrade was made. `BenchmarkDotNet` 0.15.8 is used by the A/B workflow; `tools/asr-eval` uses only Python's standard library and adds no package dependency. The lockfile limitation in §5 remains: only `src/ui/packages.lock.json` exists, so full solution-wide locked restore is not claimed.
