#!/usr/bin/env python3
"""Original 16x16 item art for Pumpkin Dynamics.

Thermal-like language: 1px dark outline, top-left light, stepped ramps.
Not a copy or trace of Thermal art (All Rights Reserved). From repo root:

    python3 scripts/gen_item_textures.py
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "pack/assets/pumpkin_dynamics/textures/item"
PREVIEW = ROOT / "scripts/_preview"

N = 16
CLEAR = (0, 0, 0, 0)

CU = [
    (40, 16, 6),
    (90, 42, 14),
    (148, 72, 26),
    (196, 110, 44),
    (228, 154, 76),
    (248, 198, 120),
    (255, 232, 172),
]
FE = [
    (24, 24, 28),
    (60, 62, 70),
    (104, 108, 118),
    (148, 152, 164),
    (192, 196, 208),
    (230, 232, 240),
]
RS = [
    (52, 8, 8),
    (118, 16, 14),
    (184, 30, 24),
    (228, 54, 40),
    (255, 100, 70),
    (255, 176, 132),
]
HOT = [
    (56, 16, 10),
    (140, 36, 18),
    (204, 64, 26),
    (236, 108, 40),
    (255, 160, 72),
    (255, 214, 140),
]
GOLD = [
    (56, 36, 8),
    (140, 96, 18),
    (204, 156, 32),
    (232, 196, 56),
    (248, 224, 108),
    (255, 248, 188),
]


def png(path: Path, pixels: list[list[tuple[int, int, int, int]]]) -> None:
    raw = b"".join(b"\x00" + b"".join(bytes(px) for px in row) for row in pixels)

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    h, w = len(pixels), len(pixels[0])
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def blank():
    return [[CLEAR for _ in range(N)] for _ in range(N)]


def put(g, x, y, rgb) -> None:
    if 0 <= x < N and 0 <= y < N:
        g[y][x] = (rgb[0], rgb[1], rgb[2], 255)


def opaque(g, x, y) -> bool:
    return 0 <= x < N and 0 <= y < N and g[y][x][3] > 0


def outline(g, color) -> None:
    extra = [
        (x, y)
        for y in range(N)
        for x in range(N)
        if not g[y][x][3]
        and any(opaque(g, x + dx, y + dy) for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)))
    ]
    for x, y in extra:
        put(g, x, y, color)


def scale_nn(g, k: int):
    return [[g[y // k][x // k] for x in range(N * k)] for y in range(N * k)]


def paint(rows: list[str], pal: dict[str, tuple[int, int, int]]):
    if len(rows) != N:
        raise SystemExit(f"need {N} rows, got {len(rows)}")
    for i, r in enumerate(rows):
        if len(r) != N:
            raise SystemExit(f"row {i} len {len(r)}: {r!r}")
    g = blank()
    missing = set()
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch == ".":
                continue
            if ch not in pal:
                missing.add(ch)
                continue
            put(g, x, y, pal[ch])
    if missing:
        raise SystemExit(f"unknown paint keys: {missing}")
    return g


# Palettes shared by the hand maps. `.` is transparent.
#
# Copper:  0 1 2 3 4 5 6   (deep → specular)
# Iron:    o d I i H h     (outline, dark, mid, light, bright, specular)
# Redstone:v s r R L y
# Gold:    g G w
# Hot red: p P q
COMMON = {
    "0": CU[0],
    "1": CU[1],
    "2": CU[2],
    "3": CU[3],
    "4": CU[4],
    "5": CU[5],
    "6": CU[6],
    "o": FE[0],
    "d": FE[1],
    "I": FE[2],
    "i": FE[3],
    "H": FE[4],
    "h": FE[5],
    "v": RS[0],
    "s": RS[1],
    "r": RS[2],
    "R": RS[3],
    "L": RS[4],
    "y": RS[5],
    "g": GOLD[2],
    "G": GOLD[4],
    "w": GOLD[5],
    "p": HOT[1],
    "P": HOT[3],
    "q": HOT[5],
    "n": (18, 18, 22),
}


def copper_coil():
    """Face-on wound spool: integer-radius copper turns, iron axle, redstone core.

    Grooves are a full pixel ring so the winding reads at 16x16. A 1px south lip
    is the spool thickness. Original construction — not a trace.
    """
    g = blank()
    cx, cy = 7.5, 7.0
    light = math.pi * 0.72

    def polar(x, y, ox=0.0, oy=0.0) -> tuple[int, float]:
        dx = x + 0.5 - (cx + ox)
        dy = y + 0.5 - (cy + oy)
        return int(round(math.hypot(dx, dy))), math.atan2(dy, dx)

    def wire(ang: float, hi: int, lo: int) -> tuple[int, int, int]:
        L = 0.5 + 0.5 * math.cos(ang + light)
        return CU[lo + int(round(L * (hi - lo)))]

    for y in range(N):
        for x in range(N):
            r, ang = polar(x, y)
            if r == 0:
                put(g, x, y, RS[5])
            elif r == 1:
                put(g, x, y, RS[3 + int((0.5 + 0.5 * math.cos(ang + light)) * 2)])
            elif r == 2:
                put(g, x, y, FE[1 + int((0.5 + 0.5 * math.cos(ang + light)) * 2)])
            elif r == 3:
                put(g, x, y, wire(ang, 5, 3))
            elif r == 4:
                put(g, x, y, CU[1])
            elif r == 5:
                put(g, x, y, wire(ang, 6, 3))
            elif r == 6:
                put(g, x, y, CU[1])
            elif r == 7:
                put(g, x, y, wire(ang, 4, 1))

    # 1px south lip = spool thickness, not a second disc.
    lip = [
        (x, y + 1)
        for y in range(N)
        for x in range(N)
        if g[y][x][3] and y + 1 < N and not g[y + 1][x][3]
    ]
    for x, y in lip:
        put(g, x, y, CU[0])

    put(g, 5, 2, CU[6])
    put(g, 4, 3, CU[5])
    put(g, 7, 7, RS[5])
    put(g, 8, 7, RS[4])
    put(g, 7, 6, RS[4])
    outline(g, CU[0])
    return g


def redstone_servo():
    # Front-view iron frame, redstone solenoid windings, centered plunger.
    # Horizontal dark rows are the turns of the coil. No side depth (reads as a mug).
    rows = [
        "................",
        ".......ho.......",
        "......hHIo......",
        "....ooHnHHnoo...",
        "...oHiyyyyLIio..",
        "...oIiLLLLLIio..",
        "...oIisssssIio..",
        "...oIiRRRRRIio..",
        "...oIisssssIio..",
        "...oIirrrrrIio..",
        "...oIdnnnnnIdo..",
        "....ooIIIIioo...",
        ".....oooooo.....",
        "................",
        "................",
        "................",
    ]
    return paint(rows, COMMON)


def output_augment():
    # Iron plate, hot well, gold up-arrow (more power out the coil).
    rows = [
        "................",
        "...oooooooooo...",
        "..ohHHHHHHiIo...",
        ".ohnnnnnnnnIod..",
        ".ohnpppGpppnIod.",
        ".ohnppGwGppnIodo",
        ".ohnpGwwwGpnIodo",
        ".ohnGGGwGGGnIodo",
        ".ohnppGwGppnIodo",
        ".ohnppGGGppnIod.",
        ".ohnnnnnnnnIod..",
        "..oiIIIIIIido...",
        "...oooooooooo...",
        "................",
        "................",
        "................",
    ]
    return paint(rows, COMMON)


def efficiency_augment():
    # Iron plate, gold well, plus (more energy from the same fuel).
    rows = [
        "................",
        "...oooooooooo...",
        "..ohHHHHHHiIo...",
        ".ohnnnnnnnnIod..",
        ".ohngggGgggnIod.",
        ".ohngggwgggnIodo",
        ".ohngGwwwGgnIodo",
        ".ohnGwwwwwGnIodo",
        ".ohngGwwwGgnIodo",
        ".ohngggGgggnIod.",
        ".ohnnnnnnnnIod..",
        "..oiIIIIIIido...",
        "...oooooooooo...",
        "................",
        "................",
        "................",
    ]
    return paint(rows, COMMON)


ITEMS = {
    "copper_coil.png": copper_coil,
    "redstone_servo.png": redstone_servo,
    "output_augment.png": output_augment,
    "efficiency_augment.png": efficiency_augment,
}


def mosaic(gs, pad=4, scale=12):
    """Pack the 16x16 sprites in a row, nearest-neighbour scaled."""
    n = len(gs)
    w = n * N * scale + (n + 1) * pad
    h = N * scale + 2 * pad
    out = [[(16, 16, 20, 255) for _ in range(w)] for _ in range(h)]
    for i, g in enumerate(gs):
        ox = pad + i * (N * scale + pad)
        oy = pad
        for y in range(N):
            for x in range(N):
                px = g[y][x]
                for dy in range(scale):
                    for dx in range(scale):
                        out[oy + y * scale + dy][ox + x * scale + dx] = px if px[3] else (16, 16, 20, 255)
    return out


def main() -> None:
    PREVIEW.mkdir(parents=True, exist_ok=True)
    gs = []
    for name, fn in ITEMS.items():
        g = fn()
        png(OUT / name, g)
        png(PREVIEW / name, scale_nn(g, 16))
        gs.append(g)
        print(f"wrote {OUT / name}")
    png(PREVIEW / "all.png", mosaic(gs))
    print(f"wrote {PREVIEW / 'all.png'}")


if __name__ == "__main__":
    main()
