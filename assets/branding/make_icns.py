#!/usr/bin/env python3
"""Build a macOS .icns container from the PNG exports of the master logo.

The icon family is the modern PNG-based one that macOS 10.7+ reads: each
entry carries an already-rendered PNG, so no Apple-only tool (iconutil) is
needed to regenerate the file on Linux. Keeping the container assembly here
keeps `render-icons.sh` the single source of every export.

The inputs and the output are fixed names beside this script: `render-icons.sh`
changes into the branding directory, renders `logo-<size>.png` and this script
packs them into `logo.icns`. There are no path arguments to resolve.
"""

import struct
import sys
from pathlib import Path

# (OSType, pixel size). Both the 1x and 2x slots are filled from the same
# square exports: 16/32/64/128/256/512/1024.
SLOTS = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"icp6", 64),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic09", 512),
    (b"ic10", 1024),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic13", 256),
    (b"ic14", 512),
]

HERE = Path(__file__).resolve().parent
OUTPUT = HERE / "logo.icns"


def main() -> int:
    entries: list[bytes] = []
    for os_type, size in SLOTS:
        path = HERE / f"logo-{size}.png"
        data = path.read_bytes()
        if data[:8] != b"\x89PNG\r\n\x1a\n":
            print(f"not a PNG: {path}", file=sys.stderr)
            return 1
        entries.append(os_type + struct.pack(">I", len(data) + 8) + data)

    body = b"".join(entries)
    container = b"icns" + struct.pack(">I", len(body) + 8) + body
    OUTPUT.write_bytes(container)
    print(f"wrote {OUTPUT} ({len(container)} bytes, {len(entries)} entries)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
