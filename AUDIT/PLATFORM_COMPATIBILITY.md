# Platform Compatibility

Which operating systems and architectures this snapshot can actually run on, what was verified on
this host, and what could not be verified here at all. Nothing in the "verified" column is inferred;
each line names the command or the file that proves it.

Host used for all verification: aarch64 Ubuntu 26.04 in PRoot on Android/Termux, 3 cores, 10 GB RAM,
no GPU. That host is unusual, and section 4 explains exactly how it differs from a normal Linux box.

## 1. Declared support (from source)

| Target | Declaration | File |
|---|---|---|
| .NET | `net10.0` for UI, libse (also `netstandard2.1`), libuilogic, seconv | `src/*/**.csproj` |
| Windows | win-x64, win-arm64 publish legs in CI | `.github/workflows/build-ui.yml` |
| macOS | osx-arm64, osx-x64 DMGs built in CI | `.github/workflows/build-ui.yml` |
| Linux | tarball + AppImage (flatpak workflow) | `.github/workflows/build-ui.yml`, `build-flatpak.yml` |
| Android | **not declared** | — |
| iOS | **not declared** | — |

The UI project is `src/ui/UI.csproj` (assembly name `SubtitleEdit`); `SubtitleEdit.sln` builds it,
`seconv` and the test projects. There is no WinForms target anywhere: the port to Avalonia is
already done upstream at Avalonia 12.2.1, so "rewrite WinForms to Avalonia" was a false premise in
the brief and no work was spent on it.

## 2. Verified on this host

| Item | Result | Evidence |
|---|---|---|
| Restore | succeeds | `dotnet restore SubtitleEdit.sln` |
| Build, all projects, Release | 0 errors, 1 warning (upstream `CS8604`) | `dotnet build SubtitleEdit.sln -c Release -t:Rebuild` |
| Build, UI test project | succeeds | `dotnet build tests/UI/UITests.csproj -c Release` |
| Core library tests | 3,782 passed, 0 failed | `LibSETests` run |
| Converter tests | 787 total, 0 failed, 2 skipped | `SeConvTests` run |
| Converter executable | runs, prints full help | `dotnet src/seconv/bin/Release/net10.0/seconv.dll --help` |
| Real conversion | 50,000-cue SRT → ASS in 0.72 s median, 162 MB peak RSS | `AUDIT/PERFORMANCE_BASELINE.md` |
| UI process | starts, opens a window and paints under `GALLIUM_DRIVER=softpipe`; the default llvmpipe path dies with SIGILL | `AUDIT/PLATFORM_COMPATIBILITY.md` §4 |
| CLI OCR to loopback Ollama | request path compiles and honours offline mode | `OfflineModeTests` |

Linux x64 was **not** exercised: this machine cannot produce x64 binaries that run, and emulation
was not attempted. The Linux publish artifact in this repository is aarch64-only, produced from
this host, and labelled as such.

## 3. Not verified here, and why

| Target | Why it was not verified | Consequence |
|---|---|---|
| Windows x64 / arm64 | no Windows host, no Wine that can run an Avalonia app reliably | installer, code signing, registry features, DirectWrite font paths: unverified |
| macOS arm64 / x64 | no macOS host | DMG bundling, notarisation, mpv/libmpv dylib loading: unverified |
| Linux x64 | no x64 host or working emulator | the shipped CI leg is the only future evidence |
| Android (native app) | not a declared target; the PRoot path is what is running | no mobile build is claimed |
| GPU acceleration (Vulkan, cuBLAS) | no GPU | faster-whisper and llama.cpp GPU paths unverified |

The CI matrix in `.github/workflows/build-ui.yml` already builds all of the above on real runners
and uploads artifacts. That workflow was hardened in this work (least-privilege permissions, SHA
pins, SBOM, checksums, provenance attestation) but its jobs cannot run from here — they need a
push to GitHub.

## 4. The UI SIGILL on this host, and the software-GL workaround

### Symptom

`dotnet src/ui/bin/Release/net10.0/SubtitleEdit.dll` under `xvfb-run` exits **132** with
`Illegal instruction`, after Avalonia initialises X11. The error log contains no managed exception:
the process dies inside native code before any window is shown.

### What gdb shows

```
Thread 18 "dotnet" received signal SIGILL, Illegal instruction.
0x00007a23898034 in ?? ()
=> 0x7a23898034: index  z3.s, #0, #1
   0x7a23898038: dup    v1.4s, w5
```

The faulting address `0x7a23898034` falls inside a **4 KB anonymous `r-xp` mapping**
(`0x7a23898000`–`0x7a23899000`), i.e. generated code, not a mapped shared library. The instruction
is SVE (`z` registers are scalable vectors).

### What it is not

- Not SkiaSharp: `libSkiaSharp.so` (linux-arm64, SkiaSharp 3.119.4) disassembles to **zero** SVE
  instructions (`llvm-objdump -d … | grep -c 'z[0-9]*\.s'` → 0), and it is 61 MB of `.text`.
- Not HarfBuzzSharp: same check on `libHarfBuzzSharp.so` → 0.
- Not a JIT-flag default I can flip. Four runs, each with a fresh config directory, all exit 132:

  | Env | Exit |
  |---|---|
  | `DOTNET_EnableArm64Sve=0` | 132 |
  | `DOTNET_PreferredVectorBitWidth=128` | 132 |
  | both together | 132 |
  | `DOTNET_TieredCompilation=0` | 132 |

  So the SVE code is not something the standard runtime knobs suppress on this host.
- Not an app defect reproduced upstream: no managed stack trace, no exception, no log line. The
  same binary is what CI publishes for `linux-arm64`.

### What the kernel actually advertises

The first version of this document guessed that the kernel exposed SVE with a vector length of 0.
That guess was tested and is **wrong**. Probes, run in the same PRoot environment:

| Probe | Result |
|---|---|
| `AT_HWCAP` bit 22 (`HWCAP_SVE`) in `/proc/self/auxv` | **0** — SVE is not advertised |
| `AT_HWCAP` bit 1 (`HWCAP_ASIMD`) | 1 — base NEON is present |
| `prctl(PR_SVE_GET_VL)` | `-1`, `errno 22` (`EINVAL`) |
| `prctl(PR_SVE_SET_VL, 0)` | `-1`, `errno 22` (`EINVAL`) |
| `Features` line in `/proc/cpuinfo` | `asimd asimddp asimdfhm asimdhp asimdrdm bf16 i8mm sm3 sm4` — no `sve` |
| Faulting instruction | `index z3.s, #0, #1`, anonymous 4 KB `r-xp` page |

`EINVAL` is the kernel saying it implements no SVE state at all (a kernel built without
`CONFIG_ARM64_SVE`, or one that refuses the prctl for this process). Whatever generated the code,
it did **not** learn about SVE from `HWCAP` or from `prctl` — both say no, consistently.

### What it is: the Mesa llvmpipe JIT

The emitter is the **software OpenGL path**, not the application. Mesa cannot get DRI3 in this
container (`MESA-EGL: warning: DRI3 error: Could not get DRI3 device`), so it falls back to
`llvmpipe`, whose code is generated at run time by LLVM's JIT into anonymous executable pages — the
same shape as the 4 KB `r-xp` mapping the fault was found in. Whatever the JIT emitted there, this
CPU cannot execute it.

The A/B changes one environment variable and nothing else:

| Run | `GALLIUM_DRIVER` | Result |
|---|---|---|
| 1 | unset (llvmpipe) | exit **132**, `Illegal instruction` |
| 2 | unset (llvmpipe) | exit **132**, `Illegal instruction` |
| 3 | `softpipe` | process **alive at 45 s** (stopped by `timeout`, exit 124) |
| 4 | `softpipe`, real X server | window `Subtitle Edit` appears, UI paints, survives 40 s of capture |

`softpipe` is the non-JIT interpreter behind the same Gallium interface, so everything above the
driver is identical. Whether the offending encoding is a Mesa/LLVM bug on this platform or a CPU
feature mis-detection inside the JIT was not determined, and is not claimed. What is settled: no
Subtitle Edit code participates in the fault, and the failure is specific to this software-GL
container, not to the published build.

### Consequence

- **The UI does start here with `GALLIUM_DRIVER=softpipe`.** Three launches against a 1440×900 Xvfb
  server mapped the window after **10.2 s, 12.3 s and 14.3 s**. The window was still blank at the
  +5 s sample and painted by +10 s (PNG 221 B → 38–39 KB). These are software-rasteriser numbers on
  three ARM cores: an upper bound, not a desktop figure.
- **A real Arabic, right-to-left session was verified**, not only a headless render. With
  `General.Language = "Arabic"` and `Appearance.RightToLeft = true` in the user `Settings.json`, the
  running app showed an Arabic `MainView` in a 1080×630 X11 window. The capture is
  `docs/screenshots/arabic-main-x11.png`.
- **Headless renders also exist and are checked**: `tests/UI/Screenshots/ArabicScreenshots.cs` builds
  the real `MainView` and `SettingsWindow`, renders them with Skia (`UseHeadlessDrawing = false`),
  asserts the frames are not blank and that the window's `FlowDirection` is `RightToLeft`, and writes
  `docs/screenshots/arabic-main.png` and `docs/screenshots/arabic-settings.png`. It is opt-in
  (`SE_SCREENSHOTS=1`) because it builds a whole window and takes about a minute, so it is not part
  of the normal suite. The headless path needs no GL workaround.
- What none of the captures prove: input handling (no events were sent), theme switching, or GPU
  compositing (there is no GPU here; both paths are software rasterisation). The X11 session does
  exercise window creation, mapping and painting, which a headless render does not.
- The Arabic UI is also covered by the string gate (`ArabicTranslationCoverageTests`) and by the
  fact that the same JSON is loaded by the same code path on every platform.
- `seconv` has no UI dependency and runs correctly, which is why the measured performance number is
  real.

## 5. The UI test suite on this host

`UITests` is the suite most exposed to native graphics and video libraries. On this host it cannot be
run as one process: aggregate runs abort in native code before printing any test summary, and the
signature is not stable.

| Run | Selection | `GALLIUM_DRIVER` | Result |
|---|---|---|---|
| 1 | whole assembly | unset | exit **134**, `free(): invalid pointer` |
| 2 | whole assembly except `UITests.Features.Sync*` | unset | exit **132**, `Illegal instruction` |
| 3 | same, `-parallel none` | `softpipe` | exit **132**, `Illegal instruction`, after ~10 min of output |
| 4 | same, default parallelisation | `softpipe` | exit **132**, `Illegal instruction` |

Two things follow. The numbers below were produced by running one namespace group per process, and
every group listed exits 0 with the default driver. And the SIGILL here is **not** the llvmpipe fault
of §4: `GALLIUM_DRIVER=softpipe`, which fixes the application, does not prevent it. The emitter in the
test assembly is unidentified; no cause is claimed.

| Selection | Tests | Failed | Skipped | Exit |
|---|---|---|---|---|
| `UITests.Logic*` | 2,544 | 0 | 38 | 0 |
| `UITests.Features.Main*` | 683 | 0 | 0 | 0 |
| `UITests.Features.Assa*` | 443 | 0 | 0 | 0 |
| `UITests.Features.Tools*` | 729 | 0 | 1 | 0 |
| `UITests.Features.Ocr*` | 1,242 | 0 | 8 | 0 |
| `UITests.Features.Shared*` | 292 | 0 | 0 | 0 |
| `UITests.Features.Options*` | 211 | 0 | 0 | 0 |
| `UITests.Features.Edit*` | 213 | 0 | 0 | 0 |
| `UITests.Features.Translate*` | 184 | 0 | 0 | 0 |
| `UITests.Features.SpellCheck*` | 79 | 0 | 0 | 0 |
| `UITests.Features.WebVtt*` | 44 | 0 | 0 | 0 |
| `UITests.Features.Bookmarks*` | 12 | 0 | 0 | 0 |
| `UITests.Features.Video*` | 1,696 | 0 | 1 | 0 |
| `UITests.Features` (classes directly in it) | 211 | 0 | 0 | 0 |
| `UITests.Controls*` | 356 | 0 | 0 | 0 |
| `Tests*` (classes outside the `UITests.` namespace) | 153 | 0 | 0 | 0 |
| `UITests` (classes directly in it) | 5 | 0 | 0 | 0 |
| `UITests.Screenshots` | 2 | 0 | 2 | 0 |
| `UITests.Features.Sync.ChangeFrameRate` | 20 | 0 | 0 | 0 |
| `UITests.Features.Sync.ChangeSpeed` | 10 | 0 | 0 | 0 |
| `UITests.Features.Sync.PointSync` | 31 | 0 | 0 | 0 |
| `UITests.Features.Sync.PointSyncViaOther` | 20 | 0 | 0 | 0 |

### The `Features.Sync` group is intermittent

The whole group (`-namespace "UITests.Features.Sync*"`, 132 tests including the sub-namespaces above)
does not give a stable result:

| Run | Driver | Outcome |
|---|---|---|
| 1 | default | exit **134**, `free(): invalid pointer` |
| 2 | default | **132 tests, 0 failed, 26.5 s** |
| 3 | default | exit **134** |
| 4 | `softpipe` | exit **134** |
| 5 | `softpipe` | exit **134** |

One run in five completed, so no green result is claimed for this group, and it is not reproducibly
red either. In the runs that aborted, gdb and `LD_DEBUG=files` showed the following:

```
#8  ???                         /usr/lib/aarch64-linux-gnu/libharfbuzz.so.0
#9  hb_font_create ()           .../runtimes/linux-arm64/native/libHarfBuzzSharp.so
#10 ???                         (managed frame below libcoreclr)
```

```
file=libharfbuzz.so.0; needed by /usr/lib/aarch64-linux-gnu/libass.so.9
file=/usr/lib/aarch64-linux-gnu/libharfbuzz.so.0; needed by
     .../runtimes/linux-arm64/native/libHarfBuzzSharp.so (relocation dependency)
```

That is where one abort surfaced, not a proven cause: the same group completed once under the same
driver. The chain `libmpv.so.2 → libass.so.9 → libharfbuzz.so.0`, and the bundled HarfBuzzSharp
taking a relocation dependency on the system copy, are recorded because they are unusual — not
because they explain the abort. Hiding `libmpv` from the loader did not work (the player resolves it
by absolute path), so no A/B was completed.

Why this may not appear in upstream CI: the workflows run on `ubuntu-latest`, which normally has no
`libmpv`, so the player takes a fallback path and `libass` is never loaded. Whether that is the
difference was not established. `Features.Sync` must be run in CI or on a host without `libmpv`; on
this host it is neither green nor reproducibly red.

## 6. Runtime requirements users must meet

These are read from the code and the workflow, not from a run:

| Requirement | Detail |
|---|---|
| .NET runtime | 10.0 or the self-contained bundle published by CI |
| ffmpeg | needed for waveform, burn-in, hard-sub removal, audio extraction; CI bundles a build |
| libmpv | needed for the embedded video player; CI bundles it for Windows/macOS |
| Fonts | a font with Arabic coverage is required for correct shaping; the app falls back to system fonts |
| Disk | model downloads are multi-GB and go under the per-user config folder |

The bundled ffmpeg/libmpv builds are **GPLv2**, which is why the distribution is not purely MIT.
See `THIRD-PARTY-NOTICES.md` and `MODEL-LICENSES.md`.

## 7. GitHub-hosted cross-platform validation (current)

The local-only limitations above are historical and must not be used to erase newer cloud evidence. On `a3c2b35ffe`, [Validation run 48737090897](https://github.com/zeiad6/subtitleedit/actions/runs/48737090897) succeeded.

| Leg | Validation performed | Result |
|---|---|---|
| Linux x64 | Whole-solution build, self-contained UI/SeConv publish, SeConv conversion, 45-second UI smoke under Xvfb, packages | Success |
| Linux ARM64 | Native ARM64 publish, SeConv conversion, 45-second UI smoke under Xvfb, packages | Success |
| Windows x64 | Publish, PE architecture assertion, UI/SeConv runtime smoke, packages | Success |
| Windows ARM64 | Cross-publish and PE architecture assertion; **build-only**, not executed on the x64 host | Success as build-only |
| macOS ARM64 | Publish, Mach-O architecture assertion, runtime smoke, packages | Success |
| macOS x64 | Cross-publish and architecture/package validation; **build-only**, not executed on the ARM64 host | Success as build-only |

The artifact-validation job downloaded all 12 UI/SeConv packages and verified archive integrity, staged `LICENSE`, absence of PDB and `libse.xml`, single-file executable presence, SHA256SUMS and an SPDX SBOM. `validation-summary (required)` also passed.

The first Linux attempts failed before 45 seconds with `X11PlatformOptions.RenderingMode has a value of "Glx, Egl", but no options were applied`. `src/ui/Program.cs` now uses `Glx, Egl, Software`, preserving OpenGL preference for mpv while allowing Skia's framebuffer on headless/minimal X11. Both Linux smoke legs then passed. This CI issue is distinct from the local PRoot llvmpipe SIGILL documented above; no attempt was made to “fix” that host JIT fault.

Windows/macOS package and runtime success does not prove code signing/notarization. Those require the release secrets and a release-owner run.

## 2026-12-31 release-hardening update

- **macOS release packages stopped:** the `Release` workflow no longer builds
  macOS archives or `.dmg` packages (owner decision, 2026-12-31). Earlier rows
  in this document describing macOS DMGs built in CI refer to historical
  release runs. macOS still compiles and runs tests in `ci.yml`;
  `scripts/build_macos_dmg.sh` remains available for manual packaging but is
  not part of a release.
- **Windows release emulation:** a cloud `emulator-windows` job now runs the
  Windows x64 portable zip and NSIS installer under Wine on `ubuntu-latest`
  (`scripts/verify_windows_wine.sh`), checking CLI/desktop `--version`/`--help`,
  install files/shortcuts/registry, installed binaries and silent uninstall.
  This supplements the native `windows-latest` installer verification; it
  does not prove interactive GUI rendering or Authenticode (`D-022`, `D-019`).
- **Linux release emulation:** a cloud `emulator-linux` job installs the
  `.deb` in a clean pinned `ubuntu:26.04` container and the `.rpm` in a clean
  pinned `fedora:44` container, checking binaries, desktop entry and icons.
- The repository contains no Android/iOS targets; emulator scope is the
  Wine/container release checks above. Hosted verification: tagless Release
  dry run `52897539106` on `e03afad` passed 6/6 (Wine Windows emulator,
  clean Ubuntu 26.04 `.deb` and Fedora 44 `.rpm` containers, release
  validation/signing selftest/`UNSIGNED` gate). Linux binaries built on
  Ubuntu 26.04 require glibc 2.43 (`D-120`), so the clean Fedora emulator uses
  Fedora 44; Fedora 43 failed with `GLIBC_2.43 not found`. Full results are in
  `AUDIT/FINAL_TEST_EVIDENCE.md` §11.3.
