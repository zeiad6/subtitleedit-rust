#!/bin/sh
# Regenerate every raster export from the SVG masters in this directory.
#
# ImageMagick 7 (magick or convert) is the only raster tool required; Python 3
# (standard library only) packages the .icns container. The depth is fixed at
# 8 bits and PNG metadata chunks are stripped, so the PNGs, icons and raw RGBA
# file hash the same on every run and host.
set -eu
cd "$(dirname "$0")"

MAGICK="convert"
if ! command -v "$MAGICK" >/dev/null 2>&1; then
	if command -v magick >/dev/null 2>&1; then
		MAGICK="magick"
	else
		echo "error: ImageMagick (convert or magick) is required" >&2
		exit 1
	fi
fi

# Every icon size the desktop integrations use: Windows ICO (16-256), macOS
# ICNS (16-1024, including the 2x slots), Linux hicolor (16-512) and the
# 1024 px master export for stores and documentation.
for size in 16 24 32 48 64 128 256 512 1024; do
	"$MAGICK" -background none logo.svg -resize "${size}x${size}" -depth 8 -strip "logo-${size}.png"
done

# Windows: one multi-resolution ICO. ImageMagick stores the small frames as
# BMP and the 256 px frame as PNG, which is the layout Windows expects.
"$MAGICK" logo-16.png logo-24.png logo-32.png logo-48.png logo-64.png \
	logo-128.png logo-256.png logo.ico

# macOS: modern PNG-based ICNS built from the same exports.
python3 make_icns.py

# winit's Icon::from_rgba wants straight 8-bit RGBA, width * height * 4 bytes.
"$MAGICK" -background none logo.svg -resize 64x64 -depth 8 "rgba:logo-64.rgba"

# README wordmarks as PNG for renderers that do not load the SVG sources.
# Prefer rsvg-convert (Pango/Cairo) so font kerning and letter-spacing render
# cleanly; fall back to ImageMagick when rsvg-convert is unavailable.
for scheme in dark light; do
	if command -v rsvg-convert >/dev/null 2>&1; then
		rsvg-convert -w 1020 -h 360 "wordmark-${scheme}.svg" -o "wordmark-${scheme}.png"
	else
		"$MAGICK" -background none "wordmark-${scheme}.svg" -resize 1020x360 -depth 8 -strip "wordmark-${scheme}.png"
	fi
done

# Installer artwork: NSIS reads the BMP exports (24-bit), and the PNGs are
# kept beside them for previews and other packagers.
mkdir -p installer
for entry in "wizard-banner 164 314" "header 150 57"; do
	set -- $entry
	"$MAGICK" -background none "installer/$1.svg" -resize "$2x$3" -depth 8 -strip "installer/$1.png"
	# NSIS reads the BMPs at wizard time; force opaque 24-bit BMP3 so the
	# pixels match across ImageMagick builds and hosts.
	"$MAGICK" "installer/$1.png" -background "#0B1F33" -alpha remove -type TrueColor -depth 8 "BMP3:installer/$1.bmp"
done

echo "rendered icons, wordmarks and installer artwork"
