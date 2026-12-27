#!/usr/bin/env bash
# Build an unsigned RPM package for the Linux desktop app and CLI.
#
# Uses the host rpmbuild; the package has no maintainer scripts and installs
# the two binaries, the desktop entry, the hicolor icons and the docs under
# /usr, mirroring scripts/build_linux_deb.sh. Build the release binaries first:
#
#   cargo build --locked --release -p subtitle-edit-cli -p subtitle-edit-desktop
#   scripts/build_linux_rpm.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BINARY_DIR="$ROOT/target/release"
OUTPUT_DIR="$ROOT/dist"
VERSION=""
ARCH=""

usage() {
    cat <<'EOF'
usage: scripts/build_linux_rpm.sh [options]

Builds an unsigned RPM containing subtitle-edit-desktop, subtitle-edit-cli,
the desktop entry, the checked-in hicolor icons and the docs.

options:
  --binary-dir <dir>   directory holding the release binaries (default: target/release)
  --output-dir <dir>   directory to write the .rpm into (default: dist)
  --version <version>  package version (default: workspace Cargo.toml version)
  --arch <arch>        rpm architecture (default: x86_64 on x86_64, aarch64 on arm64)
  --help               show this message
EOF
}

while (($# > 0)); do
    case "$1" in
        --binary-dir)
            [[ $# -ge 2 ]] || { echo "error: --binary-dir needs a value" >&2; exit 2; }
            BINARY_DIR="$2"
            shift 2
            ;;
        --output-dir)
            [[ $# -ge 2 ]] || { echo "error: --output-dir needs a value" >&2; exit 2; }
            OUTPUT_DIR="$2"
            shift 2
            ;;
        --version)
            [[ $# -ge 2 ]] || { echo "error: --version needs a value" >&2; exit 2; }
            VERSION="$2"
            shift 2
            ;;
        --arch)
            [[ $# -ge 2 ]] || { echo "error: --arch needs a value" >&2; exit 2; }
            ARCH="$2"
            shift 2
            ;;
        --help | -h)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

command -v rpmbuild >/dev/null 2>&1 || {
    echo "error: rpmbuild is required (install rpm)" >&2
    exit 1
}
command -v rpm >/dev/null 2>&1 || {
    echo "error: rpm is required" >&2
    exit 1
}

if [[ -z "$VERSION" ]]; then
    VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
fi
[[ -n "$VERSION" ]] || { echo "error: could not read the workspace version" >&2; exit 1; }

if [[ -z "$ARCH" ]]; then
    case "$(uname -m)" in
        x86_64 | amd64) ARCH="x86_64" ;;
        aarch64 | arm64) ARCH="aarch64" ;;
        *)
            echo "error: unsupported host architecture $(uname -m); pass --arch <rpm-arch>" >&2
            exit 1
            ;;
    esac
fi

BINARY_DIR="$(cd "$BINARY_DIR" 2>/dev/null && pwd)" || {
    echo "error: binary directory not found: $BINARY_DIR" >&2
    exit 1
}
for binary in subtitle-edit-cli subtitle-edit-desktop; do
    [[ -x "$BINARY_DIR/$binary" ]] || {
        echo "error: missing executable $BINARY_DIR/$binary (build with --release first)" >&2
        exit 1
    }
done
DESKTOP_FILE="$ROOT/packaging/linux/subtitle-edit.desktop"
[[ -f "$DESKTOP_FILE" ]] || { echo "error: missing $DESKTOP_FILE" >&2; exit 1; }
for icon in 16 24 32 48 64 128 256 512; do
    [[ -f "$ROOT/assets/branding/logo-$icon.png" ]] || {
        echo "error: missing icon assets/branding/logo-$icon.png" >&2
        exit 1
    }
done
if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$DESKTOP_FILE"
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-rpm.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/rpm/SPECS" "$WORK/rpm/BUILD" "$WORK/rpm/RPMS" "$WORK/rpm/SOURCES" "$WORK/rpm/SRPMS" "$WORK/rpm/BUILDROOT"

cat >"$WORK/rpm/SPECS/subtitle-edit.spec" <<EOF
%global debug_package %{nil}
%define __os_install_post %{nil}
%define _build_id_links none

Name: subtitle-edit
Version: ${VERSION}
Release: 1
Summary: ZeidexSoft Subtitle Edit - subtitle editor and CLI
License: MIT
URL: https://github.com/zeiad6/subtitleedit-rust
Group: Applications/Multimedia
BuildArch: ${ARCH}
AutoReqProv: no
Requires: glibc, libgcc, libX11, libxkbcommon, libxkbcommon-x11, libwayland-client, libXcursor, libXrandr, libXi, fontconfig
Recommends: ffmpeg

%description
ZeidexSoft Subtitle Edit is a cross-platform subtitle editor and command-line
tool: subtitle format conversion and repair, timing and text checks, waveform
sync, media analysis, OCR, speech recognition, forced alignment, translation
and burn-in. This unsigned package ships the desktop app and the batch CLI.

%install
install -d %{buildroot}%{_bindir}
install -m 0755 "${BINARY_DIR}/subtitle-edit-cli" %{buildroot}%{_bindir}/subtitle-edit-cli
install -m 0755 "${BINARY_DIR}/subtitle-edit-desktop" %{buildroot}%{_bindir}/subtitle-edit-desktop
install -d %{buildroot}%{_datadir}/applications
install -m 0644 "${DESKTOP_FILE}" %{buildroot}%{_datadir}/applications/subtitle-edit.desktop
install -d %{buildroot}%{_datadir}/doc/subtitle-edit
install -m 0644 "${ROOT}/README.md" %{buildroot}%{_datadir}/doc/subtitle-edit/README.md
install -m 0644 "${ROOT}/LICENSE" %{buildroot}%{_datadir}/doc/subtitle-edit/LICENSE
for size in 16 24 32 48 64 128 256 512; do
    install -d "%{buildroot}%{_datadir}/icons/hicolor/\${size}x\${size}/apps"
    install -m 0644 "${ROOT}/assets/branding/logo-\${size}.png" \
        "%{buildroot}%{_datadir}/icons/hicolor/\${size}x\${size}/apps/subtitle-edit.png"
done

%files
%{_bindir}/subtitle-edit-cli
%{_bindir}/subtitle-edit-desktop
%{_datadir}/applications/subtitle-edit.desktop
%{_datadir}/doc/subtitle-edit/README.md
%{_datadir}/doc/subtitle-edit/LICENSE
%{_datadir}/icons/hicolor/16x16/apps/subtitle-edit.png
%{_datadir}/icons/hicolor/24x24/apps/subtitle-edit.png
%{_datadir}/icons/hicolor/32x32/apps/subtitle-edit.png
%{_datadir}/icons/hicolor/48x48/apps/subtitle-edit.png
%{_datadir}/icons/hicolor/64x64/apps/subtitle-edit.png
%{_datadir}/icons/hicolor/128x128/apps/subtitle-edit.png
%{_datadir}/icons/hicolor/256x256/apps/subtitle-edit.png
%{_datadir}/icons/hicolor/512x512/apps/subtitle-edit.png

%changelog
* Sun Dec 27 2026 ZeidexSoft <noreply@zeidexsoft.invalid> - ${VERSION}-1
- Package built from the repository release workflow.
EOF

if ! rpmbuild -bb \
    --define "_topdir $WORK/rpm" \
    --target "$ARCH" \
    "$WORK/rpm/SPECS/subtitle-edit.spec" >"$WORK/rpmbuild.log" 2>&1; then
    cat "$WORK/rpmbuild.log" >&2
    echo "error: rpmbuild failed" >&2
    exit 1
fi

BUILT="$(find "$WORK/rpm/RPMS" -name 'subtitle-edit-*.rpm' -type f | head -1)"
[[ -n "$BUILT" ]] || { echo "error: rpmbuild produced no package" >&2; exit 1; }
RPM_NAME="subtitle-edit-${VERSION}-1.${ARCH}.rpm"
mkdir -p "$OUTPUT_DIR"
OUTPUT_DIR="$(cd "$OUTPUT_DIR" && pwd)"
RPM_PATH="$OUTPUT_DIR/$RPM_NAME"
cp "$BUILT" "$RPM_PATH"

echo "== verify rpm metadata and contents"
rpm -qip "$RPM_PATH" >/dev/null
RPM_VERSION="$(rpm -qp --qf '%{VERSION}' "$RPM_PATH")"
[[ "$RPM_VERSION" == "$VERSION" ]] || {
    echo "error: rpm version mismatch: $RPM_VERSION != $VERSION" >&2
    exit 1
}
CONTENTS="$(rpm -qlp "$RPM_PATH")"
for entry in \
    /usr/bin/subtitle-edit-cli \
    /usr/bin/subtitle-edit-desktop \
    /usr/share/applications/subtitle-edit.desktop \
    /usr/share/doc/subtitle-edit/README.md \
    /usr/share/doc/subtitle-edit/LICENSE \
    /usr/share/icons/hicolor/16x16/apps/subtitle-edit.png \
    /usr/share/icons/hicolor/24x24/apps/subtitle-edit.png \
    /usr/share/icons/hicolor/32x32/apps/subtitle-edit.png \
    /usr/share/icons/hicolor/48x48/apps/subtitle-edit.png \
    /usr/share/icons/hicolor/64x64/apps/subtitle-edit.png \
    /usr/share/icons/hicolor/128x128/apps/subtitle-edit.png \
    /usr/share/icons/hicolor/256x256/apps/subtitle-edit.png \
    /usr/share/icons/hicolor/512x512/apps/subtitle-edit.png; do
    grep -qx "$entry" <<<"$CONTENTS" || {
        echo "error: rpm is missing $entry" >&2
        exit 1
    }
done

sha256sum "$RPM_PATH"
echo "built $RPM_PATH"
