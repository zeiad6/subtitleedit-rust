#!/bin/sh
# Regenerate every raster export from the SVG master.
#
# ImageMagick 7 is the only tool required. The depth is fixed at 8 bits so the
# PNGs and the raw RGBA file do not change with the host's default depth.
set -eu
cd "$(dirname "$0")"

for size in 512 128 64 32; do
	convert -background none logo.svg -resize "${size}x${size}" -depth 8 "logo-${size}.png"
done

# winit's Icon::from_rgba wants straight 8-bit RGBA, width * height * 4 bytes.
convert -background none logo.svg -resize 64x64 -depth 8 rgba:logo-64.rgba
