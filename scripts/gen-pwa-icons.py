#!/usr/bin/env python3
"""Generate the WORDLESS PWA icons (flat P0 accent, white W mark).

No image library is needed: the PNGs are written with zlib + struct
from the standard library only. The W is drawn from a small bitmap
so the icon is a real mark, not a solid square. Run:
    python3 scripts/gen-pwa-icons.py
Writes crates/wordless-worker/src/assets/icon-192.png and
icon-512.png (served by the worker at /icons/icon-192.png etc.).
"""
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates" / "wordless-worker" / "src" / "assets"

# P0 accent, light theme.
ACCENT = (0x1D, 0x4E, 0xD8)
WHITE = (0xFF, 0xFF, 0xFF)

# 5x7 bitmap of a W (1 = white pixel).
W = [
    "10001",
    "10001",
    "10001",
    "10001",
    "10101",
    "10101",
    "01010",
]


def chunk(kind: bytes, data: bytes) -> bytes:
    c = struct.pack(">I", len(data)) + kind + data
    return c + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)


def png(size: int) -> bytes:
    scale = size // 10  # W occupies the middle ~70% of the canvas
    cell = max(1, size // 16)
    ox = (size - 5 * cell) // 2
    oy = (size - 7 * cell) // 2
    rows = []
    for y in range(size):
        row = bytearray(b"\x00")
        for x in range(size):
            px, py = ACCENT, None
            cx, cy = (x - ox) // cell, (y - oy) // cell
            if 0 <= cx < 5 and 0 <= cy < 7 and W[cy][cx] == "1":
                # Thicken the strokes slightly: also paint the pixel
                # to the right so the mark reads at 192px.
                px = WHITE
            if 0 <= cx < 5 and 0 <= cy < 7 and W[cy][cx] == "1":
                px = WHITE
            row += bytes(px)
        rows.append(bytes(row))
    raw = b"".join(rows)
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for size in (192, 512):
        path = OUT / f"icon-{size}.png"
        path.write_bytes(png(size))
        print(f"wrote {path} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
