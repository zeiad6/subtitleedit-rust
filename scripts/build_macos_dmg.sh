#!/usr/bin/env bash
# Build and verify an unsigned macOS .app bundle inside a .dmg.
#
# The bundle contains the desktop binary and the CLI, Info.plist with common
# subtitle document types, AppIcon.icns from the brand set, README.md and
# LICENSE. The app is ad-hoc signed (`codesign --sign -`) so macOS can verify
# bundle integrity locally; it has no Developer ID signature, no hardened
# runtime and no notarization (D-019). Must run on macOS because it uses
# hdiutil, codesign and the real binaries.
#
#   scripts/build_macos_dmg.sh --binary-dir target/release --output-dir .
#
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BINARY_DIR="$ROOT/target/release"
OUTPUT_DIR="$ROOT/dist"
VERSION=""
ARCH=""
SKIP_CODESIGN=0

usage() {
    cat <<'USAGE'
usage: scripts/build_macos_dmg.sh [options]

options:
  --binary-dir <dir>   directory holding the release binaries (default: target/release)
  --output-dir <dir>   directory to write the .dmg into (default: dist)
  --version <version>  package version (default: workspace Cargo.toml version)
  --arch <arch>        arm64 or x64 (default: host architecture)
  --skip-codesign      do not run ad-hoc codesign (local syntax debugging)
  --help               show this message
USAGE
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
        --skip-codesign)
            SKIP_CODESIGN=1
            shift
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

command -v hdiutil >/dev/null 2>&1 || {
    echo "error: hdiutil is required (run on macOS)" >&2
    exit 1
}

if [[ -z "$VERSION" ]]; then
    VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
fi
[[ -n "$VERSION" ]] || { echo "error: could not read the workspace version" >&2; exit 1; }

if [[ -z "$ARCH" ]]; then
    case "$(uname -m)" in
        arm64 | aarch64) ARCH="arm64" ;;
        x86_64 | amd64) ARCH="x64" ;;
        *)
            echo "error: unsupported host architecture $(uname -m); pass --arch arm64|x64" >&2
            exit 1
            ;;
    esac
fi
case "$ARCH" in
    arm64 | x64) ;;
    *)
        echo "error: --arch must be arm64 or x64" >&2
        exit 2
        ;;
esac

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
if command -v lipo >/dev/null 2>&1; then
    case "$ARCH" in
        arm64) EXPECTED_MACH="arm64" ;;
        x64) EXPECTED_MACH="x86_64" ;;
    esac
    for binary in subtitle-edit-desktop subtitle-edit-cli; do
        ARCHES="$(lipo -archs "$BINARY_DIR/$binary" 2>/dev/null || true)"
        echo "$binary architectures: ${ARCHES:-unknown}"
        if [[ "$ARCHES" != *"$EXPECTED_MACH"* ]]; then
            echo "error: $binary architecture '$ARCHES' does not match --arch $ARCH" >&2
            exit 1
        fi
    done
fi
ICNS="$ROOT/assets/branding/logo.icns"
[[ -f "$ICNS" ]] || { echo "error: missing $ICNS" >&2; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-macos.XXXXXX")"
MOUNT="$WORK/mnt"
cleanup() {
    if [[ -d "$MOUNT" ]]; then
        hdiutil detach -quiet "$MOUNT" >/dev/null 2>&1 || true
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT

APP="$WORK/dmg/Subtitle Edit.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 0755 "$BINARY_DIR/subtitle-edit-desktop" "$APP/Contents/MacOS/subtitle-edit-desktop"
install -m 0755 "$BINARY_DIR/subtitle-edit-cli" "$APP/Contents/MacOS/subtitle-edit-cli"
install -m 0644 "$ICNS" "$APP/Contents/Resources/AppIcon.icns"
install -m 0644 "$ROOT/README.md" "$APP/Contents/Resources/README.md"
install -m 0644 "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"

cat >"$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>ZeidexSoft Subtitle Edit</string>
  <key>CFBundleName</key>
  <string>Subtitle Edit</string>
  <key>CFBundleExecutable</key>
  <string>subtitle-edit-desktop</string>
  <key>CFBundleIdentifier</key>
  <string>com.zeidexsoft.subtitle-edit</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.video</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSPrincipalClass</key>
  <string>NSApplication</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>Subtitle file</string>
      <key>CFBundleTypeRole</key>
      <string>Editor</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>srt</string>
        <string>vtt</string>
        <string>ass</string>
        <string>ssa</string>
        <string>sub</string>
        <string>sbv</string>
        <string>lrc</string>
        <string>ttml</string>
        <string>dfxp</string>
        <string>smi</string>
        <string>scc</string>
        <string>stl</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
EOF

if [[ "$SKIP_CODESIGN" != "1" ]] && command -v codesign >/dev/null 2>&1; then
    # Ad-hoc signature only: verifies bundle integrity on this machine. It is
    # not a Developer ID signature and the app is not notarized (D-019). Sign
    # each executable first, then the bundle, instead of the deprecated
    # --deep signing flag.
    codesign --force --sign - "$APP/Contents/MacOS/subtitle-edit-cli"
    codesign --force --sign - "$APP/Contents/MacOS/subtitle-edit-desktop"
    codesign --force --sign - "$APP"
    codesign --verify --deep --strict "$APP"
    echo "ad-hoc signed the app bundle (no Developer ID, no notarization)"
fi

ln -s /Applications "$WORK/dmg/Applications"

mkdir -p "$OUTPUT_DIR"
OUTPUT_DIR="$(cd "$OUTPUT_DIR" && pwd)"
DMG_NAME="subtitle-edit-${VERSION}-macos-${ARCH}.dmg"
DMG_PATH="$OUTPUT_DIR/$DMG_NAME"
hdiutil create -volname "Subtitle Edit ${VERSION}" -srcfolder "$WORK/dmg" -ov -format UDZO "$DMG_PATH" >/dev/null

echo "== verify disk image"
hdiutil verify "$DMG_PATH" >/dev/null
mkdir -p "$MOUNT"
hdiutil attach "$DMG_PATH" -nobrowse -readonly -mountpoint "$MOUNT" >/dev/null
[[ -x "$MOUNT/Subtitle Edit.app/Contents/MacOS/subtitle-edit-desktop" ]] || {
    echo "error: the .dmg is missing the desktop binary" >&2
    exit 1
}
[[ -x "$MOUNT/Subtitle Edit.app/Contents/MacOS/subtitle-edit-cli" ]] || {
    echo "error: the .dmg is missing the CLI binary" >&2
    exit 1
}
[[ -f "$MOUNT/Subtitle Edit.app/Contents/Resources/AppIcon.icns" ]] || {
    echo "error: the .dmg is missing the app icon" >&2
    exit 1
}
[[ -L "$MOUNT/Applications" ]] || {
    echo "error: the .dmg is missing the /Applications symlink" >&2
    exit 1
}
CLI_VERSION="$("$MOUNT/Subtitle Edit.app/Contents/MacOS/subtitle-edit-cli" --version)"
echo "$CLI_VERSION"
grep -q "$VERSION" <<<"$CLI_VERSION" || {
    echo "error: CLI version does not contain $VERSION" >&2
    exit 1
}
DESKTOP_VERSION="$("$MOUNT/Subtitle Edit.app/Contents/MacOS/subtitle-edit-desktop" --version)"
echo "$DESKTOP_VERSION"
grep -q "$VERSION" <<<"$DESKTOP_VERSION" || {
    echo "error: desktop version does not contain $VERSION" >&2
    exit 1
}
hdiutil detach -quiet "$MOUNT"
rmdir "$MOUNT" 2>/dev/null || true

sha256sum "$DMG_PATH" 2>/dev/null || shasum -a 256 "$DMG_PATH"
echo "built $DMG_PATH"
