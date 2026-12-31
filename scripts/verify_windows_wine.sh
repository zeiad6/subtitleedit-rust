#!/usr/bin/env bash
# Verify the Windows release artifacts under Wine on a Linux runner.
#
# This is the cloud emulator check for the Windows x64 archive and NSIS
# installer. It proves that:
#   - the portable CLI and desktop binaries start under Wine and report the
#     workspace version (and the desktop prints its help);
#   - the NSIS installer runs silently into a private Wine prefix, writes the
#     expected files, shortcuts and uninstall registry entry;
#   - the installed CLI and desktop binaries run under Wine;
#   - the silent uninstaller removes the installed files and registry key.
#
# It does not prove interactive GUI rendering, DirectWrite font fallback or
# Authenticode behaviour on a real Windows host; those remain native-runner or
# owner checks (D-019/D-022).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION=""
PORTABLE_ZIP=""
INSTALLER=""

usage() {
    cat <<'EOF'
usage: scripts/verify_windows_wine.sh --portable-zip <zip> --installer <setup.exe> [--version <version>]

Runs the Windows x64 portable archive and NSIS installer under Wine in a
throwaway WINEPREFIX. Requires wine, wineboot, xvfb-run, timeout, unzip and
grep.

options:
  --portable-zip <zip>  subtitle-edit-windows-x64.zip
  --installer <exe>     subtitle-edit-<version>-windows-x64-setup.exe
  --version <version>   expected version (default: workspace Cargo.toml)
  --help                show this message
EOF
}

while (($# > 0)); do
    case "$1" in
        --portable-zip)
            [[ $# -ge 2 ]] || { echo "error: --portable-zip needs a value" >&2; exit 2; }
            PORTABLE_ZIP="$2"
            shift 2
            ;;
        --installer)
            [[ $# -ge 2 ]] || { echo "error: --installer needs a value" >&2; exit 2; }
            INSTALLER="$2"
            shift 2
            ;;
        --version)
            [[ $# -ge 2 ]] || { echo "error: --version needs a value" >&2; exit 2; }
            VERSION="$2"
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

[[ -n "$PORTABLE_ZIP" ]] || { echo "error: --portable-zip is required" >&2; exit 2; }
[[ -n "$INSTALLER" ]] || { echo "error: --installer is required" >&2; exit 2; }
[[ -f "$PORTABLE_ZIP" ]] || { echo "error: archive not found: $PORTABLE_ZIP" >&2; exit 1; }
[[ -f "$INSTALLER" ]] || { echo "error: installer not found: $INSTALLER" >&2; exit 1; }

for tool in wine wineboot xvfb-run timeout unzip grep find; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "error: required tool missing: $tool" >&2
        exit 1
    }
done

# Ubuntu 26.04's wine64 package installs wineserver under the multiarch
# library directory instead of /usr/bin, so it is not on PATH. Wine itself
# finds it beside the loader; this script calls it directly to wait for the
# prefix's background processes.
find_wineserver() {
    if command -v wineserver >/dev/null 2>&1; then
        command -v wineserver
        return 0
    fi
    local candidates=() candidate
    case "$(uname -m)" in
        x86_64) candidates+=(/usr/lib/x86_64-linux-gnu/wine/wineserver /usr/lib64/wine/wineserver) ;;
        aarch64) candidates+=(/usr/lib/aarch64-linux-gnu/wine/wineserver) ;;
    esac
    candidates+=(
        /usr/lib/*-linux-gnu/wine/wineserver
        /usr/lib/wine/wineserver
        /usr/lib64/wine/wineserver
        /usr/libexec/wine/wineserver
    )
    for candidate in "${candidates[@]}"; do
        if [[ -x "$candidate" ]]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    return 1
}
WINESERVER="$(find_wineserver || true)"
[[ -n "$WINESERVER" ]] || {
    echo "error: required tool missing: wineserver" >&2
    exit 1
}

if [[ -z "$VERSION" ]]; then
    VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)"
fi
[[ -n "$VERSION" ]] || { echo "error: could not read workspace version" >&2; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/subtitle-edit-wine.XXXXXX")"
export WINEPREFIX="$WORK/wineprefix"
export WINEARCH=win64
export WINEDEBUG="${WINEDEBUG:--all}"
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-mscoree,mshtml=}"

# Wine services can still be flushing the prefix when the script finishes; a
# plain `rm -rf` then fails with "Directory not empty" and turns a passing run
# into a failure. Kill this prefix's wineserver, wait, and retry the removal.
cleanup() {
    set +e
    if [[ -n "${WINESERVER:-}" ]]; then
        timeout 30 "$WINESERVER" -k >/dev/null 2>&1
        timeout 30 "$WINESERVER" -w >/dev/null 2>&1
    fi
    for _ in 1 2 3 4 5; do
        rm -rf "$WORK" 2>/dev/null && return 0
        sleep 1
    done
    rm -rf "$WORK" >/dev/null 2>&1
    return 0
}
trap cleanup EXIT

run_wine() {
    local log="$1"
    local status=0
    shift
    timeout 180 xvfb-run -a wine "$@" >"$log" 2>"$log.err" || status=$?
    if ((status != 0)); then
        echo "error: Wine command failed with exit $status: wine $*" >&2
        cat "$log" >&2 || true
        cat "$log.err" >&2 || true
        return 1
    fi
}

echo "== initialize a private Wine prefix"
timeout 180 xvfb-run -a wineboot --init >"$WORK/wineboot.log" 2>&1 || {
    cat "$WORK/wineboot.log" >&2
    echo "error: wineboot --init failed" >&2
    exit 1
}
"$WINESERVER" -w || true

echo "== portable archive"
mkdir -p "$WORK/portable"
unzip -q "$PORTABLE_ZIP" -d "$WORK/portable"
PORTABLE_CLI="$(find "$WORK/portable" -type f -name 'subtitle-edit-cli.exe' -print -quit)"
PORTABLE_DESKTOP="$(find "$WORK/portable" -type f -name 'subtitle-edit-desktop.exe' -print -quit)"
[[ -n "$PORTABLE_CLI" && -n "$PORTABLE_DESKTOP" ]] || {
    echo "error: portable archive is missing the Windows binaries" >&2
    exit 1
}

run_wine "$WORK/portable-cli-version.log" "$PORTABLE_CLI" --version
grep -qF "$VERSION" "$WORK/portable-cli-version.log" || {
    echo "error: portable CLI version did not contain $VERSION" >&2
    cat "$WORK/portable-cli-version.log" >&2
    exit 1
}
run_wine "$WORK/portable-desktop-version.log" "$PORTABLE_DESKTOP" --version
grep -qF "$VERSION" "$WORK/portable-desktop-version.log" || {
    echo "error: portable desktop version did not contain $VERSION" >&2
    cat "$WORK/portable-desktop-version.log" >&2
    exit 1
}
run_wine "$WORK/portable-desktop-help.log" "$PORTABLE_DESKTOP" --help
grep -q "Usage: subtitle-edit-desktop" "$WORK/portable-desktop-help.log" || {
    echo "error: portable desktop --help did not print usage" >&2
    cat "$WORK/portable-desktop-help.log" >&2
    exit 1
}
echo "portable CLI and desktop answered under Wine"

echo "== silent install"
INSTALL_WIN='C:\subtitle-edit-wine-test'
INSTALL_DIR="$WINEPREFIX/drive_c/subtitle-edit-wine-test"
cp "$INSTALLER" "$WORK/setup.exe"
timeout 300 xvfb-run -a wine "$WORK/setup.exe" /S "/D=$INSTALL_WIN" \
    >"$WORK/install.log" 2>"$WORK/install.log.err" || {
    status=$?
    echo "error: installer exited with $status under Wine" >&2
    cat "$WORK/install.log" >&2 || true
    cat "$WORK/install.log.err" >&2 || true
    exit 1
}
timeout 120 "$WINESERVER" -w || true

for file in subtitle-edit-desktop.exe subtitle-edit-cli.exe LICENSE README.md subtitle-edit.ico uninstall.exe; do
    [[ -s "$INSTALL_DIR/$file" ]] || {
        echo "error: installed file missing or empty: $file" >&2
        find "$WINEPREFIX/drive_c" -maxdepth 3 -type f >&2 || true
        exit 1
    }
done
echo "installed files present"

timeout 60 xvfb-run -a wine reg query \
    'HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\ZeidexSoft.SubtitleEdit' \
    /v DisplayVersion >"$WORK/reg-version.log" 2>&1 || {
    cat "$WORK/reg-version.log" >&2
    echo "error: uninstall registry key was not written" >&2
    exit 1
}
grep -qF "$VERSION" "$WORK/reg-version.log" || {
    cat "$WORK/reg-version.log" >&2
    echo "error: registry DisplayVersion does not contain $VERSION" >&2
    exit 1
}
grep -qi "ZeidexSoft Subtitle Edit" <<<"$(timeout 60 xvfb-run -a wine reg query \
    'HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\ZeidexSoft.SubtitleEdit' 2>&1)" || {
    echo "error: uninstall registry entry was not created" >&2
    exit 1
}
echo "uninstall registry entry present"

for shortcut in 'Subtitle Edit.lnk' 'README.lnk' 'Uninstall.lnk'; do
    if ! find "$WINEPREFIX/drive_c" -type f -iname "$shortcut" -print -quit | grep -q .; then
        echo "error: Start Menu shortcut was not created: $shortcut" >&2
        exit 1
    fi
done
echo "Start Menu shortcuts present"

echo "== installed binaries"
run_wine "$WORK/installed-cli-version.log" "$INSTALL_DIR/subtitle-edit-cli.exe" --version
grep -qF "$VERSION" "$WORK/installed-cli-version.log" || {
    echo "error: installed CLI version did not contain $VERSION" >&2
    cat "$WORK/installed-cli-version.log" >&2
    exit 1
}
run_wine "$WORK/installed-desktop-version.log" "$INSTALL_DIR/subtitle-edit-desktop.exe" --version
grep -qF "$VERSION" "$WORK/installed-desktop-version.log" || {
    echo "error: installed desktop version did not contain $VERSION" >&2
    cat "$WORK/installed-desktop-version.log" >&2
    exit 1
}
run_wine "$WORK/installed-desktop-help.log" "$INSTALL_DIR/subtitle-edit-desktop.exe" --help
grep -q "Usage: subtitle-edit-desktop" "$WORK/installed-desktop-help.log" || {
    echo "error: installed desktop --help did not print usage" >&2
    cat "$WORK/installed-desktop-help.log" >&2
    exit 1
}
echo "installed binaries answered under Wine"

echo "== silent uninstall"
timeout 180 xvfb-run -a wine "$INSTALL_DIR/uninstall.exe" /S \
    >"$WORK/uninstall.log" 2>"$WORK/uninstall.log.err" || {
    status=$?
    echo "error: uninstaller exited with $status under Wine" >&2
    cat "$WORK/uninstall.log" >&2 || true
    cat "$WORK/uninstall.log.err" >&2 || true
    exit 1
}
# NSIS copies the uninstaller to %TEMP% and returns before it finishes; wait
# for every Wine process so the polling loop below sees the final state.
timeout 120 "$WINESERVER" -w || true

deadline=$((SECONDS + 60))
while ((SECONDS < deadline)); do
    remaining=0
    for file in subtitle-edit-desktop.exe subtitle-edit-cli.exe LICENSE README.md subtitle-edit.ico uninstall.exe; do
        [[ -e "$INSTALL_DIR/$file" ]] && remaining=$((remaining + 1))
    done
    ((remaining == 0)) && break
    sleep 1
done
for file in subtitle-edit-desktop.exe subtitle-edit-cli.exe LICENSE README.md subtitle-edit.ico uninstall.exe; do
    [[ ! -e "$INSTALL_DIR/$file" ]] || {
        echo "error: uninstall left $file behind" >&2
        exit 1
    }
done
for shortcut in 'Subtitle Edit.lnk' 'README.lnk' 'Uninstall.lnk'; do
    if find "$WINEPREFIX/drive_c" -type f -iname "$shortcut" -print -quit | grep -q .; then
        echo "error: uninstall left Start Menu shortcut behind: $shortcut" >&2
        exit 1
    fi
done

deadline=$((SECONDS + 30))
while ((SECONDS < deadline)); do
    if ! timeout 30 xvfb-run -a wine reg query \
        'HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\ZeidexSoft.SubtitleEdit' \
        >/dev/null 2>&1; then
        echo "Wine verification passed: portable archive, installer, installed binaries and uninstall"
        exit 0
    fi
    sleep 1
done
echo "error: uninstall did not remove the uninstall registry key" >&2
exit 1
