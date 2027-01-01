#!/usr/bin/env bash
# Capture the real desktop-shell screenshots kept in docs/screenshots/.
#
# Launches a release build of the desktop binary on a private Xvfb display with
# a clean HOME, opens the checked-in bilingual fixture, drives the window with
# xdotool and saves unedited PNG captures with ImageMagick's import. Every
# image comes from the running application; nothing is composed or retouched.
#
# Usage: scripts/capture_desktop_screenshots.sh [binary] [output-dir]
# Requires: Xvfb, xdotool, ImageMagick (import), and a built desktop binary
# (cargo build --release -p subtitle-edit-desktop --locked).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${1:-${CARGO_TARGET_DIR:-$ROOT/target}/release/subtitle-edit-desktop}"
OUT="${2:-$ROOT/docs/screenshots}"
DISPLAY_NUM="${CAPTURE_DISPLAY:-:96}"
FIXTURE="$ROOT/docs/screenshots/fixture-bilingual.srt"
# Window coordinates for the 1280x820 layout with the ten-menu bar (File/Edit/
# Subtitle/Video/Audio/Tools/AI/View/Window/Help + Command palette + theme
# toggle), the toolbar, the recent strip, the search bar and the grid.
# Measured from a 1280x820 base capture.
MENU_Y=18
FILE_MENU_X=35
EDIT_MENU_X=77
SUBTITLE_MENU_X=136
VIDEO_MENU_X=194
AUDIO_MENU_X=252
TOOLS_MENU_X=307
AI_MENU_X=352
VIEW_MENU_X=396
WINDOW_MENU_X=456
HELP_MENU_X=513
PALETTE_X=605
THEME_X=1219
THEME_Y=18
ROW1_Y=192
ROW2_Y=221
TOOLBAR_Y=84
CHECKS_X=708
OCR_X=901
AI_X=947
WORKSPACE_X=1015
SPEECH_X=1085
BATCH_X=1147
PREFS_X=1223
# Neutral spot inside the empty grid area so the pointer does not hover a
# control in the captured frame.
PARK_X=640
PARK_Y=600

for tool in Xvfb xdotool import; do
    command -v "$tool" >/dev/null 2>&1 || { echo "error: $tool is required" >&2; exit 1; }
done
[[ -x "$BIN" ]] || { echo "error: desktop binary not found: $BIN" >&2; exit 1; }
[[ -f "$FIXTURE" ]] || { echo "error: fixture missing: $FIXTURE" >&2; exit 1; }
mkdir -p "$OUT"

# Fixed, documented scratch directory so the opened path shown in the status
# bar is stable across capture runs.
WORK="/tmp/se-shots"
rm -rf "$WORK"
mkdir -p "$WORK"
XVFB_PID=""
APP_PID=""
WID=""
cleanup() {
    if [[ -n "$APP_PID" ]]; then kill "$APP_PID" 2>/dev/null || true; wait "$APP_PID" 2>/dev/null || true; fi
    if [[ -n "$XVFB_PID" ]]; then kill "$XVFB_PID" 2>/dev/null || true; wait "$XVFB_PID" 2>/dev/null || true; fi
    rm -rf "$WORK"
}
trap cleanup EXIT

cp "$FIXTURE" "$WORK/sample.srt"

Xvfb "$DISPLAY_NUM" -screen 0 1280x820x24 -nolisten tcp >"$WORK/xvfb.log" 2>&1 &
XVFB_PID=$!
for _ in $(seq 1 50); do
    DISPLAY="$DISPLAY_NUM" xdotool getdisplaygeometry >/dev/null 2>&1 && break
    sleep 0.2
done

start_app() {
    local preferences="$1"
    local home="$WORK/home-$RANDOM$RANDOM"
    mkdir -p "$home/config"
    if [[ -n "$preferences" ]]; then
        printf '%s\n' "$preferences" >"$home/config/preferences.json"
    fi
    HOME="$home" SUBTITLE_RUST_CONFIG_DIR="$home/config" DISPLAY="$DISPLAY_NUM" LANG=C.UTF-8 \
        "$BIN" "$WORK/sample.srt" >"$home/app.log" 2>&1 &
    APP_PID=$!
    local deadline=$((SECONDS + 30))
    while ((SECONDS < deadline)); do
        if DISPLAY="$DISPLAY_NUM" xdotool search --onlyvisible --name 'ZeidexSoft Subtitle Edit' >/dev/null 2>&1; then
            break
        fi
        sleep 0.3
    done
    WID="$(DISPLAY="$DISPLAY_NUM" xdotool search --onlyvisible --name 'ZeidexSoft Subtitle Edit' | tail -1)"
    if [[ -z "$WID" ]]; then
        echo "error: window did not appear; application log:" >&2
        cat "$home/app.log" >&2
        exit 1
    fi
    DISPLAY="$DISPLAY_NUM" xdotool windowmove "$WID" 0 0 2>/dev/null || true
    DISPLAY="$DISPLAY_NUM" xdotool windowfocus --sync "$WID" 2>/dev/null || true
    sleep 2.5
}

stop_app() {
    if [[ -n "$APP_PID" ]]; then
        kill "$APP_PID" 2>/dev/null || true
        wait "$APP_PID" 2>/dev/null || true
        APP_PID=""
    fi
    sleep 0.5
}

# Do not pass --sync to mousemove: it waits for a pointer-motion event and
# stalls for ~16 s when the pointer is already at the target coordinates
# (for example, toggling the same button twice in a row).
click() {
    DISPLAY="$DISPLAY_NUM" xdotool mousemove "$1" "$2" click 1
    sleep "${3:-0.6}"
}

park_pointer() {
    DISPLAY="$DISPLAY_NUM" xdotool mousemove "$PARK_X" "$PARK_Y"
}

type_keys() {
    DISPLAY="$DISPLAY_NUM" xdotool type --delay 120 "$1"
}

shot() {
    park_pointer
    sleep "${2:-1.2}"
    DISPLAY="$DISPLAY_NUM" import -window "$WID" "$OUT/$1"
    echo "captured $1"
}

# 1. Default preferences: dark English workspace (the Media panel opens by
#    default), checks panel, light theme, then every other side panel. The AI
#    panel gets its own Local-provider session below.
start_app ""
click 400 "$ROW1_Y"
shot desktop-shell-bilingual.png
click "$CHECKS_X" "$TOOLBAR_Y"
shot desktop-shell-bilingual-checks.png 1.5
click "$CHECKS_X" "$TOOLBAR_Y"
sleep 0.8
click "$THEME_X" "$THEME_Y"
sleep 1.2
click 400 "$ROW2_Y"
shot desktop-shell-bilingual-light.png 1.2
click "$THEME_X" "$THEME_Y"
sleep 1.2
click 400 "$ROW2_Y"
shot desktop-shell-media.png 1.5
click "$OCR_X" "$TOOLBAR_Y"
shot desktop-shell-ocr.png 1.5
click "$WORKSPACE_X" "$TOOLBAR_Y"
shot desktop-shell-workspace.png 1.5
click "$SPEECH_X" "$TOOLBAR_Y"
shot desktop-shell-speech.png 1.5
click "$BATCH_X" "$TOOLBAR_Y"
shot desktop-shell-batch.png 1.5
click "$PREFS_X" "$TOOLBAR_Y"
shot desktop-shell-preferences.png 1.5
stop_app

# 2. New menu dropdowns, command palette, spell-check panel and update center.
#    The palette opens from the menu-bar button and, after a scan, from the
#    global Ctrl/Cmd+Shift+P shortcut; filtering "spelling" and "update" and
#    pressing Enter runs those commands through the palette itself. "spelling"
#    selects the View > Spell check panel, not the Subtitle > Run spell check
#    scan, because the fixture document makes both commands available.
start_app ""
click 400 "$ROW1_Y"
click "$SUBTITLE_MENU_X" "$MENU_Y"
shot desktop-shell-menu-subtitle.png 1.2
click 640 500
sleep 0.6
click "$AUDIO_MENU_X" "$MENU_Y"
shot desktop-shell-menu-audio.png 1.2
click 640 500
sleep 0.6
click "$VIEW_MENU_X" "$MENU_Y"
shot desktop-shell-menu-view.png 1.2
click 640 500
sleep 0.6
click "$PALETTE_X" "$MENU_Y"
shot desktop-shell-command-palette.png 1.2
type_keys "spelling"
shot desktop-shell-command-palette-filtered.png 1.2
DISPLAY="$DISPLAY_NUM" xdotool key Return
shot desktop-shell-spellcheck.png 1.4
DISPLAY="$DISPLAY_NUM" xdotool key ctrl+shift+p
sleep 0.8
type_keys "update"
DISPLAY="$DISPLAY_NUM" xdotool key Return
shot desktop-shell-update-center.png 1.4
stop_app

# 3. AI panel with the Local provider selected in preferences.json (the same
#    file the Preferences panel writes when the user picks Local), cue 1
#    selected so the "Translate selected" target is a real row.
start_app '{"dark": true, "ai_provider": "local"}'
click 400 "$ROW1_Y"
sleep 0.8
click "$AI_X" "$TOOLBAR_Y"
shot desktop-shell-ai-local.png 1.6
stop_app

# 4. Arabic interface (language ar in preferences.json), dark theme. The grid
#    paints rows in RTL visual order (cue 8 at the top), so the first visual
#    row is the Arabic closing cue 8. The command palette is opened with the
#    keyboard shortcut and renders its Arabic labels and categories.
start_app '{"dark": true, "language": "ar"}'
click 640 "$ROW1_Y"
shot desktop-shell-arabic-ui.png 1.6
DISPLAY="$DISPLAY_NUM" xdotool key ctrl+shift+p
shot desktop-shell-arabic-palette.png 1.4
stop_app

echo "screenshots written to $OUT"
