# Installers and packages

Every installer here is built from the release binaries with the checked-in
brand assets (`assets/branding/`). OS code signing and notarization
(Authenticode, Developer ID) are an owner-held resource (D-019), so Windows
SmartScreen and macOS Gatekeeper will warn about an unknown publisher on first
launch.

The repository also carries project-owned release signing tooling (OpenPGP for
packages and `SHA256SUMS`, Ed25519 for the update manifest) documented below
and in [`keys/README.md`](keys/README.md). The public trust policy in
`packaging/keys/release-signing-policy.env` is **empty** until the owner
provisions keys and GitHub secrets, so a tagless release dry run reports the
artifacts as `UNSIGNED`; a provisioned tag run fails closed without signatures.

The `Release` workflow (`.github/workflows/release.yml`) builds the Linux and
Windows packages in the cloud and verifies them in a tagless dry run
(`workflow_dispatch`, `dry_run=true`); a release is only published on a `v*`
tag push, which the owner has not authorized yet (D-033). **macOS packages are
not built by the release workflow** (owner decision, 2026-12-31); macOS still
compiles and runs its test suite in CI.

| Platform | Artifact | Builder | Verification |
| --- | --- | --- | --- |
| Windows x64 | `subtitle-edit-<version>-windows-x64-setup.exe` | NSIS 3, `scripts/build_windows_installer.ps1` | native Windows runner: silent install, files, shortcuts, registry, installed `--version`/`--help`, silent uninstall (`scripts/verify_windows_installer.ps1`); cloud Wine emulator: portable archive and installer smoke (`scripts/verify_windows_wine.sh`) |
| Windows x64 (portable) | `subtitle-edit-windows-x64.zip` | `Compress-Archive` in the workflow | archive members in the release job; CLI/desktop `--version`/`--help` under Wine |
| Linux x64 | `subtitle-edit_<version>_<arch>.deb` | `scripts/build_linux_deb.sh` | metadata, icons, desktop entry, extracted CLI `--version`, optional Xvfb smoke (`scripts/verify_linux_deb.sh`); clean `ubuntu:26.04` container install in the workflow |
| Linux x64 | `subtitle-edit-<version>-1.<arch>.rpm` | `scripts/build_linux_rpm.sh` | `rpm -qip`, version, file list and icons (`rpm -qlp`); clean `fedora:44` container install in the workflow |
| Linux (portable) | `subtitle-edit-linux-x64.tar.gz` | workflow tar step | archive members, release CLI and desktop `--version` |
| Linux x64 (update feed) | `subtitle-edit-desktop-linux-x64` | raw copy of `target/release/subtitle-edit-desktop` | ELF magic, `cmp` against the portable archive member, `--version` |
| Windows x64 (update feed) | `subtitle-edit-desktop-windows-x64.exe` | raw copy of `target/release/subtitle-edit-desktop.exe` | PE magic, `cmp` against the portable zip member |

The release job also re-validates the collected artifacts on Ubuntu: package
metadata and contents (`.deb` with `dpkg-deb`, `.rpm` with `rpm`, Windows
installer and zip with `7z`), the workspace version in every name and
`--version`, and `SHA256SUMS`.

The signed update manifest lists only the **raw desktop executables**
(`subtitle-edit-desktop-linux-x64` and `subtitle-edit-desktop-windows-x64.exe`),
not the portable archives: the updater replaces `current_exe()` with the
downloaded bytes verbatim and has no extraction step. `validate_manifest`,
`apply_verified_update` and `release_dryrun` refuse archive labels or archive
file suffixes fail-closed (D-121). The portable `.tar.gz`/`.zip` assets remain
manual downloads.

## Signing tooling

The private keys never enter the repository. They are owner-held and reach the
workflow only through GitHub Actions secrets (`RELEASE_GPG_PRIVATE_KEY`,
optional `RELEASE_GPG_PASSPHRASE`, `RELEASE_MANIFEST_SIGNING_KEY_BASE64`).
Provisioning, rotation and threat limits are in
[`keys/README.md`](keys/README.md).

```bash
# One-time owner provisioning (outside the repository)
cargo run --locked -p updater --example manifest_keygen -- --output ~/release-manifest.key
# Import the OpenPGP key into the owner's secret store and record its
# fingerprint + manifest trust anchor in packaging/keys/release-signing-policy.env,
# commit packaging/keys/release-signing.asc, and set the three GitHub secrets.

# Prove the tooling end to end with throwaway keys (no owner material)
scripts/release_signing_selftest.sh

# Sign and self-verify a dist directory with owner-held keys
scripts/release_sign.sh --dist-dir dist --version 0.1.0

# Verify only (no private keys); fail closed against the pinned policy
scripts/release_verify.sh --dist-dir dist
```

`release_sign.sh` verifies the existing `SHA256SUMS`, embeds an OpenPGP
signature in each `.deb` (`debsigs` `_gpgorigin`) and `.rpm`, regenerates
`SHA256SUMS` and writes `SHA256SUMS.asc`, signs the update manifest with the
owner Ed25519 key, then runs `release_verify.sh`. It never publishes. An empty
policy allows `release_verify.sh --allow-unsigned` **only** for a tagless dry
run: it verifies `SHA256SUMS` and labels the artifacts `UNSIGNED`. In
`.github/workflows/release.yml`, the read-only `release` job validates and
uploads artifacts without secrets; a tag-only `publish` job runs inside the
protected `release-signing` environment, signs, verifies with
`release_verify.sh --require-manifest --version`, attests provenance and
publishes the GitHub Release.

Owner-held OS signing (D-019/D-118) is prepared but NOT provisioned:

- **Windows Authenticode:** `scripts/sign_windows_installer.ps1` signs an
  installer with a certificate thumbprint or PFX (SHA-256, RFC 3161 timestamp
  required for production modes) and verifies signer identity;
  `scripts/verify_windows_installer.ps1` accepts `-SignatureMode
  NotSigned|Signed|TestCertificate`, optional thumbprint/subject pinning and
  `-SignatureOnly`. The default remains `NotSigned` for the unsigned dry run.
  `-TestCertificate` creates an ephemeral self-signed certificate for
  mechanics only; it is untrusted and never production trust.
- **macOS Developer ID/notarization:** `scripts/build_macos_dmg.sh
  --sign-identity <identity>` signs nested binaries and the app with
  hardened runtime, timestamp and `packaging/macos/entitlements.plist` and
  signs the DMG; `--notarize` submits with `notarytool submit --wait`,
  staples, validates the staple and runs Gatekeeper `spctl` assessments.
  Without those flags the script keeps its ad-hoc, non-distributable path.
- **Update trust/feed:** `docs/engineering/UPDATE_TRUST_AND_FEED.md` documents
  the root/online architecture, `feed_generator --test-only` (always
  `TEST-ONLY-*`), `trust_root_tool`, and the `packaging/feed/` templates
  (`NOT_ACTIVATED_TEMPLATE_ONLY`). `docs/engineering/OWNER_ACTIONS.md` lists
  every owner-gated action.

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
how it was validated before the hosted Windows run. The cloud Wine emulator
(`scripts/verify_windows_wine.sh`, job `emulator-windows`) runs the portable
archive and the installer in a throwaway Wine prefix under Xvfb: portable and
installed `--version`/`--help`, silent install `/S /D=...`, installed files,
Start Menu shortcuts, uninstall registry entry, and silent uninstall cleanup.
Wine is an emulator, not a real Windows host: it does not prove interactive
GUI rendering, DirectWrite font fallback, Authenticode status or real Windows
registry/shell integration; those remain native-runner or owner checks
(D-019/D-022).

## macOS

The release workflow **no longer builds macOS packages** (owner decision,
2026-12-31): no DMG is built, validated or attached to a release. The macOS
compile/test job still runs in `.github/workflows/ci.yml`
(`macos-15-intel`). The older DMG builder remains in the tree for local owner
use:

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
(D-019). Finder may deliver a double-clicked file through an Apple event
rather than argv, which the desktop shell does not handle; opening via the CLI
or a positional argument from a terminal is the supported path.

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

The cloud `emulator-linux` job installs the built packages in clean pinned
containers (`ubuntu:26.04` for the `.deb`, `fedora:44` for the `.rpm`), runs
the installed CLI and desktop `--version`, and checks the desktop entry and
all eight icon sizes. Because the Linux binaries are built on the Ubuntu 26.04
runner, they require **glibc 2.43 or newer**; a clean Fedora 43 container
(glibc 2.42) failed to start `subtitle-edit-desktop` with
`GLIBC_2.43 not found` (D-120). Older distributions such as Ubuntu 24.04 or
Fedora 43 need a build on an older base, which this workflow does not do. Both the build and the installs run in GitHub Actions,
not on the development host. An AppImage is not shipped: the desktop loads
X11/Wayland client libraries at runtime, so a self-contained AppImage would
need bundling and FUSE/runtime testing that this repository cannot verify yet.
