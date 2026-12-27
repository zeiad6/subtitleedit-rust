#!/usr/bin/env bash
# Verify an unsigned Debian package produced by scripts/build_linux_deb.sh.
#
# Checks the package metadata and contents, extracts it to a temporary root,
# runs the CLI version check and (when Xvfb is available) launches the
# extracted desktop app for a bounded smoke run. It does not install into the
# host system and does not need a signing key.
#
set -euo pipefail

if [[ $# -ne 1 ]]; then
    echo "usage: scripts/verify_linux_deb.sh <package.deb>" >&2
    exit 2
fi

DEB="$1"
[[ -f "$DEB" ]] || { echo "error: package not found: $DEB" >&2; exit 1; }
command -v dpkg-deb >/dev/null 2>&1 || { echo "error: dpkg-deb is required" >&2; exit 1; }

DEB_NAME="$(basename "$DEB")"
if [[ "$DEB_NAME" =~ ^subtitle-edit_([^_]+)_([^_]+)\.deb$ ]]; then
    PKG_VERSION="${BASH_REMATCH[1]}"
    PKG_ARCH="${BASH_REMATCH[2]}"
else
    echo "error: package name must be subtitle-edit_<version>_<arch>.deb: $DEB_NAME" >&2
    exit 1
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-deb-verify.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

echo "== package metadata"
dpkg-deb --info "$DEB"
INFO="$(dpkg-deb --field "$DEB")"
for field in Package Version Architecture Maintainer Description; do
    grep -q "^$field:" <<<"$INFO" || {
        echo "error: control file is missing $field" >&2
        exit 1
    }
done
grep -qx "Package: subtitle-edit" <<<"$INFO"
grep -qx "Version: $PKG_VERSION" <<<"$INFO"
grep -qx "Architecture: $PKG_ARCH" <<<"$INFO"

echo "== package contents"
CONTENTS="$(dpkg-deb --contents "$DEB")"
for entry in \
    usr/bin/subtitle-edit-cli \
    usr/bin/subtitle-edit-desktop \
    usr/share/applications/subtitle-edit.desktop \
    usr/share/icons/hicolor/16x16/apps/subtitle-edit.png \
    usr/share/icons/hicolor/24x24/apps/subtitle-edit.png \
    usr/share/icons/hicolor/32x32/apps/subtitle-edit.png \
    usr/share/icons/hicolor/48x48/apps/subtitle-edit.png \
    usr/share/icons/hicolor/64x64/apps/subtitle-edit.png \
    usr/share/icons/hicolor/128x128/apps/subtitle-edit.png \
    usr/share/icons/hicolor/256x256/apps/subtitle-edit.png \
    usr/share/icons/hicolor/512x512/apps/subtitle-edit.png \
    usr/share/doc/subtitle-edit/README.md \
    usr/share/doc/subtitle-edit/LICENSE; do
    grep -q "./$entry$" <<<"$CONTENTS" || {
        echo "error: package is missing $entry" >&2
        exit 1
    }
done

echo "== extracted package"
dpkg-deb --extract "$DEB" "$WORK/root"
ROOT="$WORK/root"

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$ROOT/usr/share/applications/subtitle-edit.desktop"
fi

CLI_VERSION="$("$ROOT/usr/bin/subtitle-edit-cli" --version)"
echo "$CLI_VERSION"
grep -q "$PKG_VERSION" <<<"$CLI_VERSION" || {
    echo "error: CLI version does not contain package version $PKG_VERSION" >&2
    exit 1
}

if command -v xvfb-run >/dev/null 2>&1 && [[ "${SKIP_XVFB:-0}" != "1" ]]; then
    echo "== desktop launch smoke under Xvfb"
    SMOKE_DIR="$WORK/smoke"
    mkdir -p "$SMOKE_DIR"
    cat >"$SMOKE_DIR/launch.srt" <<'EOF'
1
00:00:01,000 --> 00:00:02,000
Smoke test cue
EOF
    set +e
    SUBTITLE_RUST_OPEN_FILE="$SMOKE_DIR/launch.srt" \
        timeout 15s xvfb-run -a -s "-screen 0 1280x820x24" \
        "$ROOT/usr/bin/subtitle-edit-desktop" >"$SMOKE_DIR/desktop.log" 2>&1
    smoke_status=$?
    set -e
    if [[ $smoke_status -ne 124 ]]; then
        echo "error: desktop smoke exited before timeout with status $smoke_status" >&2
        cat "$SMOKE_DIR/desktop.log" >&2
        exit 1
    fi
    echo "desktop stayed alive for the 15s smoke window"
else
    echo "== desktop launch smoke skipped (xvfb-run unavailable or SKIP_XVFB=1)"
fi

echo "verified $DEB"
