#!/usr/bin/env bash
# Record a short walkthrough of the running desktop shell into docs/media/.
#
# Records a private Xvfb display with ffmpeg's x11grab while xdotool performs
# real interactions on a release build: selecting an Arabic row, opening the
# checks panel with its real warning, opening the Local AI panel, and toggling
# the light theme. Produces an optimised GIF, an H.264 MP4, a VP9 WebM and a
# static PNG poster frame.
#
# Usage: scripts/capture_desktop_demo.sh [binary] [output-dir]
# Requires: Xvfb, xdotool, ffmpeg (libx264, libvpx-vp9), ImageMagick (import),
# gifsicle, and a built desktop binary.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${1:-${CARGO_TARGET_DIR:-$ROOT/target}/release/subtitle-edit-desktop}"
OUT="${2:-$ROOT/docs/media}"
DISPLAY_NUM="${CAPTURE_DISPLAY:-:97}"
FIXTURE="$ROOT/docs/screenshots/fixture-bilingual.srt"
ROW1_Y=185
ROW2_Y=213
TOOLBAR_Y=79
THEME_X=1234
THEME_Y=17
CHECKS_X=746
AI_X=967

for tool in Xvfb xdotool ffmpeg import gifsicle; do
    command -v "$tool" >/dev/null 2>&1 || { echo "error: $tool is required" >&2; exit 1; }
done
[[ -x "$BIN" ]] || { echo "error: desktop binary not found: $BIN" >&2; exit 1; }
[[ -f "$FIXTURE" ]] || { echo "error: fixture missing: $FIXTURE" >&2; exit 1; }
mkdir -p "$OUT"

WORK="/tmp/se-shots"
rm -rf "$WORK"
mkdir -p "$WORK"
XVFB_PID=""
APP_PID=""
FF_PID=""
cleanup() {
    if [[ -n "$FF_PID" ]]; then kill -INT "$FF_PID" 2>/dev/null || true; wait "$FF_PID" 2>/dev/null || true; fi
    if [[ -n "$APP_PID" ]]; then kill "$APP_PID" 2>/dev/null || true; wait "$APP_PID" 2>/dev/null || true; fi
    if [[ -n "$XVFB_PID" ]]; then kill "$XVFB_PID" 2>/dev/null || true; wait "$XVFB_PID" 2>/dev/null || true; fi
    rm -rf "$WORK"
}
trap cleanup EXIT

cp "$FIXTURE" "$WORK/sample.srt"
mkdir -p "$WORK/config"
printf '%s\n' '{"dark": true, "ai_provider": "local"}' >"$WORK/config/preferences.json"

Xvfb "$DISPLAY_NUM" -screen 0 1280x820x24 -nolisten tcp >"$WORK/xvfb.log" 2>&1 &
XVFB_PID=$!
for _ in $(seq 1 50); do
    DISPLAY="$DISPLAY_NUM" xdotool getdisplaygeometry >/dev/null 2>&1 && break
    sleep 0.2
done

HOME="$WORK" SUBTITLE_RUST_CONFIG_DIR="$WORK/config" DISPLAY="$DISPLAY_NUM" LANG=C.UTF-8 \
    "$BIN" "$WORK/sample.srt" >"$WORK/app.log" 2>&1 &
APP_PID=$!
deadline=$((SECONDS + 30))
while ((SECONDS < deadline)); do
    if DISPLAY="$DISPLAY_NUM" xdotool search --onlyvisible --name 'ZeidexSoft Subtitle Edit' >/dev/null 2>&1; then
        break
    fi
    sleep 0.3
done
WID="$(DISPLAY="$DISPLAY_NUM" xdotool search --onlyvisible --name 'ZeidexSoft Subtitle Edit' | tail -1)"
if [[ -z "$WID" ]]; then
    echo "error: window did not appear; application log:" >&2
    cat "$WORK/app.log" >&2
    exit 1
fi
DISPLAY="$DISPLAY_NUM" xdotool windowmove "$WID" 0 0 2>/dev/null || true
sleep 2.5

# Do not pass --sync to mousemove: it waits for a pointer-motion event and
# stalls for ~16 s when the pointer is already at the target coordinates
# (for example, toggling the same button twice in a row).
click() {
    DISPLAY="$DISPLAY_NUM" xdotool mousemove "$1" "$2" click 1
}

RAW="$WORK/raw.mkv"
ffmpeg -loglevel error -y -f x11grab -draw_mouse 0 -video_size 1280x820 -framerate 12 \
    -i "$DISPLAY_NUM.0+0,0" -c:v libx264rgb -preset ultrafast -crf 0 -pix_fmt bgr0 "$RAW" &
FF_PID=$!
sleep 1.0

# Arabic row 2 selected.
click 400 "$ROW2_Y"
sleep 1.4
# Checks panel with the real line-length warning.
click "$CHECKS_X" "$TOOLBAR_Y"
sleep 1.9
click "$CHECKS_X" "$TOOLBAR_Y"
sleep 0.9
# Local AI panel.
click "$AI_X" "$TOOLBAR_Y"
sleep 2.0
click "$AI_X" "$TOOLBAR_Y"
sleep 0.9
# Light theme with row 1 selected, then back to dark.
click "$THEME_X" "$THEME_Y"
sleep 0.6
click 400 "$ROW1_Y"
sleep 1.4
click "$THEME_X" "$THEME_Y"
sleep 0.6
click 400 "$ROW1_Y"
sleep 1.4
sleep 0.4

kill -INT "$FF_PID" 2>/dev/null || true
wait "$FF_PID" 2>/dev/null || true
FF_PID=""

[[ -s "$RAW" ]] || { echo "error: recording is empty" >&2; exit 1; }

ffmpeg -loglevel error -y -i "$RAW" \
    -vf "fps=10,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle" \
    -loop 0 "$WORK/raw.gif"
gifsicle -O3 --lossy=80 --colors 128 -o "$OUT/desktop-shell-tour.gif" "$WORK/raw.gif"

ffmpeg -loglevel error -y -i "$RAW" -vf "fps=12,scale=1280:-2:flags=lanczos" \
    -c:v libx264 -preset slow -crf 23 -pix_fmt yuv420p -movflags +faststart \
    "$OUT/desktop-shell-tour.mp4"
ffmpeg -loglevel error -y -i "$RAW" -vf "fps=12,scale=1280:-2:flags=lanczos" \
    -c:v libvpx-vp9 -crf 36 -b:v 0 -row-mt 1 -pix_fmt yuv420p \
    "$OUT/desktop-shell-tour.webm"

# Static poster: the checks panel open on the warning.
ffmpeg -loglevel error -y -ss 3.4 -i "$RAW" -frames:v 1 -update 1 \
    "$OUT/desktop-shell-tour-poster.png"

ls -l "$OUT/desktop-shell-tour.gif" "$OUT/desktop-shell-tour.mp4" \
    "$OUT/desktop-shell-tour.webm" "$OUT/desktop-shell-tour-poster.png"
