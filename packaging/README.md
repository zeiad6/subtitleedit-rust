# Installers and packages

Every installer here is built from the release binaries with the checked-in
brand assets (`assets/branding/`). None is code-signed: Authenticode and
Developer ID certificates are an owner-held resource (D-019 in
`AUDIT/WAVE21_BLOCKER_REGISTRY.md`), so Windows SmartScreen and macOS Gatekeeper
will warn about an unknown publisher on first launch.

The `Release` workflow (`.github/workflows/release.yml`) builds and verifies all
of them in a tagless dry run (`workflow_dispatch`, `dry_run=true`); a release
is only published on a `v*` tag push, which the owner has not authorized yet
(D-033).

| Platform | Artifact | Builder | Verification |
| --- | --- | --- | --- |
| Windows x64 | `subtitle-edit-<version>-windows-x64-setup.exe` | NSIS 3, `scripts/build_windows_installer.ps1` | silent install, files, shortcuts, registry, installed `--version`/`--help`, silent uninstall (`scripts/verify_windows_installer.ps1`) |
| Windows x64 (portable) | `subtitle-edit-windows-x64.zip` | `Compress-Archive` in the workflow | archive members checked in the release job |
| macOS arm64 / x64 | `subtitle-edit-<version>-macos-<arch>.dmg` | `scripts/build_macos_dmg.sh` | `codesign --verify`, `hdiutil verify`, mount and run both binaries from the mounted image |
| Linux x64 | `subtitle-edit_<version>_<arch>.deb` | `scripts/build_linux_deb.sh` | metadata, icons, desktop entry, extracted CLI `--version`, optional Xvfb smoke (`scripts/verify_linux_deb.sh`) |
| Linux x64 / arm64 | `subtitle-edit-<version>-1.<arch>.rpm` | `scripts/build_linux_rpm.sh` | `rpm -qip`, version, file list and icons (`rpm -qlp`) |
| Linux (portable) | `subtitle-edit-linux-x64.tar.gz` | workflow tar step | archive members, release CLI and desktop `--version` |

The release job also re-validates the collected artifacts on Ubuntu: package
metadata and contents (`.deb` with `dpkg-deb`, `.rpm` with `rpm`, Windows
installer and zip with `7z`), the DMG's UDZO `koly` trailer, the workspace
version in every name and `--version`, and `SHA256SUMS`.

## Windows

```powershell
cargo build --locked --release -p subtitle-edit-cli -p subtitle-edit-desktop
pwsh -File scripts/build_windows_installer.ps1
pwsh -File scripts/verify_windows_installer.ps1 -Installer .\subtitle-edit-0.1.0-windows-x64-setup.exe
```

`packaging/windows/subtitle-edit.nsi` is an NSIS 3 (Unicode, LZMA solid)
machine-wide installer: it installs the desktop app, the CLI, `LICENSE`,
`README.md` and the icon into `%ProgramFiles%\ZeidexSoft\Subtitle Edit`,
writes the Add/Remove Programs entry, creates Start Menu shortcuts, registers
`subtitle-edit-desktop.exe` under `Applications\` for "Open with", and offers
two unchecked optional components: a desktop shortcut and file associations
for `.srt .vtt .ass .ssa .sub .sbv .lrc .ttml .dfxp .smi .scc .stl`. Uninstall
removes the registry entries only when an extension still points at this
application, so an association the user changed later survives.

The NSIS script can be syntax-checked on Linux (`makensis -V3 -D...`), which is
how it was validated before the hosted Windows run; only the Windows runner can
execute the installer.

## macOS

```bash
cargo build --locked --release -p subtitle-edit-cli -p subtitle-edit-desktop
bash scripts/build_macos_dmg.sh --arch arm64   # or --arch x64 on an Intel host
```

`scripts/build_macos_dmg.sh` builds `Subtitle Edit.app` with
`Contents/MacOS/subtitle-edit-desktop`, `Contents/MacOS/subtitle-edit-cli`,
`Contents/Resources/AppIcon.icns` (from `assets/branding/logo.icns`),
`README.md`, `LICENSE` and an `Info.plist` (`com.zeidexsoft.subtitle-edit`,
version `0.1.0`, `LSMinimumSystemVersion` 11.0, common subtitle document types),
then wraps it in a UDZO `.dmg` with an `/Applications` symlink. The script
checks the binary architecture with `lipo` when available, signs the two
executables and the bundle ad-hoc (`codesign --sign -`) so macOS can verify
bundle integrity, verifies the signature, creates the image, runs
`hdiutil verify`, mounts it read-only and runs `--version` on both binaries.

This is an ad-hoc signature, not a Developer ID signature and not notarization
(D-019). Users must allow the app in Gatekeeper or clear the quarantine
attribute themselves. Finder may deliver a double-clicked file through an
Apple event rather than argv, which the desktop shell does not handle; opening
via the CLI or a positional argument from a terminal is the supported path.

## Linux

```bash
cargo build --locked --release -p subtitle-edit-cli -p subtitle-edit-desktop
scripts/build_linux_deb.sh
SKIP_XVFB=1 scripts/verify_linux_deb.sh subtitle-edit_*.deb
scripts/build_linux_rpm.sh           # needs rpm / rpmbuild
```

Both packages install `/usr/bin/subtitle-edit-desktop`,
`/usr/bin/subtitle-edit-cli`, `/usr/share/applications/subtitle-edit.desktop`,
the hicolor icons at 16/24/32/48/64/128/256/512 px and the docs under
`/usr/share/doc/subtitle-edit/`. The `.deb` recommends `ffmpeg` and an audio
backend; the `.rpm` mirrors the library `Requires` and recommends `ffmpeg`.

Limits: the `.deb` was built and verified locally on arm64 (metadata, icons,
extraction and a CLI run) and the hosted workflow builds it on amd64 and
re-runs the artifact checks, while the `.rpm` is built and inspected with
`rpmbuild`/`rpm` but has not been installed on a Fedora/RHEL/openSUSE host. An AppImage is not shipped: the desktop loads
X11/Wayland client libraries at runtime, so a self-contained AppImage would
need bundling and FUSE/runtime testing that this repository cannot verify yet.
