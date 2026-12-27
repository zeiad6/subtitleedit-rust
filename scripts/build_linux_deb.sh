#!/usr/bin/env bash
# Build an unsigned Debian package for the Linux desktop app and CLI.
#
# The package is a local/portable artifact: it uses no signing key, has no
# maintainer scripts and does not install any system-wide service. Build the
# two binaries first, for example:
#
#   cargo build --locked --release -p subtitle-edit-cli -p subtitle-edit-desktop
#   scripts/build_linux_deb.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BINARY_DIR="$ROOT/target/release"
OUTPUT_DIR="$ROOT/dist"
VERSION=""
ARCH=""

usage() {
    cat <<'EOF'
usage: scripts/build_linux_deb.sh [options]

Builds an unsigned .deb containing subtitle-edit-desktop, subtitle-edit-cli,
the desktop entry and the checked-in icons.

options:
  --binary-dir <dir>   directory holding the release binaries (default: target/release)
  --output-dir <dir>   directory to write the .deb into (default: dist)
  --version <version>  package version (default: workspace Cargo.toml version)
  --arch <arch>        Debian architecture (default: dpkg --print-architecture)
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

command -v dpkg-deb >/dev/null 2>&1 || {
    echo "error: dpkg-deb is required (install dpkg)" >&2
    exit 1
}

if [[ -z "$VERSION" ]]; then
    VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
fi
[[ -n "$VERSION" ]] || { echo "error: could not read the workspace version" >&2; exit 1; }
if [[ -z "$ARCH" ]]; then
    ARCH="$(dpkg --print-architecture)"
fi

BINARY_DIR="$(cd "$BINARY_DIR" 2>/dev/null && pwd)" || {
    echo "error: binary directory not found: $BINARY_DIR" >&2
    exit 1
}
for binary in subtitle-edit-cli subtitle-edit-desktop; do
    if [[ ! -x "$BINARY_DIR/$binary" ]]; then
        echo "error: missing executable $BINARY_DIR/$binary (build with --release first)" >&2
        exit 1
    fi
done

DESKTOP_FILE="$ROOT/packaging/linux/subtitle-edit.desktop"
for icon in 16 24 32 48 64 128 256 512; do
    if [[ ! -f "$ROOT/assets/branding/logo-$icon.png" ]]; then
        echo "error: missing icon assets/branding/logo-$icon.png" >&2
        exit 1
    fi
done

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$DESKTOP_FILE"
fi

STAGE_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-deb.XXXXXX")"
trap 'rm -rf "$STAGE_ROOT"' EXIT
PKG_DIR="$STAGE_ROOT/subtitle-edit_${VERSION}_${ARCH}"

install -d \
    "$PKG_DIR/DEBIAN" \
    "$PKG_DIR/usr/bin" \
    "$PKG_DIR/usr/share/applications" \
    "$PKG_DIR/usr/share/doc/subtitle-edit"

install -m 0755 "$BINARY_DIR/subtitle-edit-cli" "$PKG_DIR/usr/bin/subtitle-edit-cli"
install -m 0755 "$BINARY_DIR/subtitle-edit-desktop" "$PKG_DIR/usr/bin/subtitle-edit-desktop"
install -m 0644 "$DESKTOP_FILE" "$PKG_DIR/usr/share/applications/subtitle-edit.desktop"
for icon in 16 24 32 48 64 128 256 512; do
    icon_dir="$PKG_DIR/usr/share/icons/hicolor/${icon}x${icon}/apps"
    install -d "$icon_dir"
    install -m 0644 "$ROOT/assets/branding/logo-$icon.png" "$icon_dir/subtitle-edit.png"
done
install -m 0644 "$ROOT/README.md" "$PKG_DIR/usr/share/doc/subtitle-edit/README.md"
install -m 0644 "$ROOT/LICENSE" "$PKG_DIR/usr/share/doc/subtitle-edit/LICENSE"

INSTALLED_KIB="$(du -sk "$PKG_DIR/usr" | cut -f1)"

cat >"$PKG_DIR/DEBIAN/control" <<EOF
Package: subtitle-edit
Version: $VERSION
Architecture: $ARCH
Maintainer: ZeidexSoft
Installed-Size: $INSTALLED_KIB
Section: video
Priority: optional
Depends: libc6, libgcc-s1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libxcursor1, libxrandr2, libxi6, libfontconfig1
Recommends: ffmpeg, alsa-utils | pulseaudio-utils | pipewire-bin
Description: ZeidexSoft Subtitle Edit (Subtitle Edit Rust Edition)
 Cross-platform subtitle editor with format conversion, comparison, repair,
 waveform-based sync, media analysis, OCR, speech recognition, translation
 and burn-in. This unsigned package ships the desktop app and the batch CLI.
EOF

mkdir -p "$OUTPUT_DIR"
OUTPUT_DIR="$(cd "$OUTPUT_DIR" && pwd)"
DEB_PATH="$OUTPUT_DIR/subtitle-edit_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$PKG_DIR" "$DEB_PATH"
sha256sum "$DEB_PATH"
echo "built $DEB_PATH"
