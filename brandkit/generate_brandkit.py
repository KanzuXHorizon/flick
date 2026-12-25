#!/usr/bin/env python3
"""Generate FLICK 1.0 brand kit assets (SVG, PNG, multi-res ICO) using stdlib only."""
import math
import os
import struct
import zlib

OUT_DIR = os.path.dirname(os.path.abspath(__file__))

# FLICK Brand Palette
OBSIDIAN = (0x0B, 0x0D, 0x10)  # #0B0D10
GRAPHITE = (0x12, 0x14, 0x17)  # #121417
LIME = (0xC7, 0xEF, 0x99)      # #C7EF99
FROST = (0xED, 0xF1, 0xF5)     # #EDF1F5


def write_png(path: str, size: int, rgba_bytes: bytes) -> None:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw = bytearray()
    stride = size * 4
    for y in range(size):
        raw.append(0)  # filter type 0 (None)
        raw.extend(rgba_bytes[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", ihdr)
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def make_png_bytes(size: int, rgba_bytes: bytes) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw = bytearray()
    stride = size * 4
    for y in range(size):
        raw.append(0)
        raw.extend(rgba_bytes[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", ihdr)
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    return png


def point_in_poly(px: float, py: float, poly: list[tuple[float, float]]) -> bool:
    inside = False
    n = len(poly)
    j = n - 1
    for i in range(n):
        xi, yi = poly[i]
        xj, yj = poly[j]
        if ((yi > py) != (yj > py)) and (px < (xj - xi) * (py - yi) / (yj - yi + 1e-12) + xi):
            inside = not inside
        j = i
    return inside


def rounded_rect_cov(px: float, py: float, size: float, radius: float) -> float:
    hw = size * 0.5
    bx = hw - radius - 0.5
    by = hw - radius - 0.5
    dx = abs(px - hw) - bx
    dy = abs(py - hw) - by
    dist = math.hypot(max(dx, 0.0), max(dy, 0.0)) + min(max(dx, dy), 0.0) - radius
    return max(0.0, min(1.0, 0.5 - dist))


# Slanted geometric FLICK speed-F symbol in normalized [0..100] coordinates.
# Matches the sharp, italicized, forward-leaning F in the brand kit concept.
SYMBOL_POLY_STEM_TOP = [
    (31.0, 18.0),
    (77.0, 18.0),
    (72.0, 35.0),
    (46.0, 35.0),
    (42.5, 47.0),
    (66.0, 47.0),
    (61.5, 62.0),
    (38.0, 62.0),
    (32.5, 82.0),
    (16.0, 82.0),
]


def render_icon_rgba(size: int, bg: tuple[int, int, int] | None, fg: tuple[int, int, int], radius_ratio: float = 0.22) -> bytes:
    """Render anti-aliased RGBA pixels using 4x4 supersampling."""
    ss = 4
    inv_ss = 1.0 / ss
    inv_n = 1.0 / (ss * ss)
    out = bytearray(size * size * 4)
    radius = size * radius_ratio

    for y in range(size):
        for x in range(size):
            bg_cov = 0.0
            fg_cov = 0.0
            for sy in range(ss):
                py = y + (sy + 0.5) * inv_ss
                ny = (py / size) * 100.0
                for sx in range(ss):
                    px = x + (sx + 0.5) * inv_ss
                    nx = (px / size) * 100.0
                    in_bg = True
                    if bg is not None:
                        in_bg = rounded_rect_cov(px, py, float(size), radius) > 0.5
                    if in_bg:
                        bg_cov += inv_n
                    if point_in_poly(nx, ny, SYMBOL_POLY_STEM_TOP):
                        fg_cov += inv_n

            if bg is None:
                a = fg_cov
                r, g, b = fg
            else:
                # Blend fg over bg inside rounded square
                if bg_cov <= 0.0:
                    r, g, b, a = 0, 0, 0, 0.0
                else:
                    t = min(1.0, fg_cov / max(bg_cov, 1e-6))
                    r = bg[0] * (1.0 - t) + fg[0] * t
                    g = bg[1] * (1.0 - t) + fg[1] * t
                    b = bg[2] * (1.0 - t) + fg[2] * t
                    a = bg_cov

            idx = (y * size + x) * 4
            out[idx] = int(max(0, min(255, round(r))))
            out[idx + 1] = int(max(0, min(255, round(g))))
            out[idx + 2] = int(max(0, min(255, round(b))))
            out[idx + 3] = int(max(0, min(255, round(a * 255.0))))

    return bytes(out)


def write_ico(path: str, sizes: list[int], bg: tuple[int, int, int], fg: tuple[int, int, int]) -> None:
    png_blobs = []
    for sz in sizes:
        rgba = render_icon_rgba(sz, bg, fg, radius_ratio=0.22)
        png_blobs.append((sz, make_png_bytes(sz, rgba)))

    header = struct.pack("<HHH", 0, 1, len(png_blobs))
    dir_entries = bytearray()
    offset = 6 + 16 * len(png_blobs)
    for sz, blob in png_blobs:
        w = 0 if sz >= 256 else sz
        h = 0 if sz >= 256 else sz
        dir_entries.extend(struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(blob), offset))
        offset += len(blob)

    with open(path, "wb") as f:
        f.write(header)
        f.write(dir_entries)
        for _, blob in png_blobs:
            f.write(blob)


SVG_POLY_PTS = " ".join(f"{x:g},{y:g}" for x, y in SYMBOL_POLY_STEM_TOP)


def write_svgs() -> None:
    svgs = {
        "flick-symbol.svg": f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="256" height="256">
  <polygon points="{SVG_POLY_PTS}" fill="#C7EF99"/>
</svg>
""",
        "flick-app-icon.svg": f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="256" height="256">
  <rect x="0" y="0" width="100" height="100" rx="22" fill="#C7EF99"/>
  <polygon points="{SVG_POLY_PTS}" fill="#0B0D10"/>
</svg>
""",
        "flick-dark.svg": f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="256" height="256">
  <rect x="0" y="0" width="100" height="100" rx="22" fill="#121417"/>
  <polygon points="{SVG_POLY_PTS}" fill="#C7EF99"/>
</svg>
""",
        "flick-light.svg": f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="256" height="256">
  <rect x="0" y="0" width="100" height="100" rx="22" fill="#EDF1F5"/>
  <polygon points="{SVG_POLY_PTS}" fill="#0B0D10"/>
</svg>
""",
        "flick-mono.svg": f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="256" height="256">
  <polygon points="{SVG_POLY_PTS}" fill="#EDF1F5"/>
</svg>
""",
        "flick-wordmark.svg": f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 360 96" width="360" height="96">
  <rect x="0" y="0" width="360" height="96" rx="16" fill="#0B0D10"/>
  <g transform="translate(22,12) scale(0.72)">
    <polygon points="{SVG_POLY_PTS}" fill="#C7EF99"/>
  </g>
  <text x="104" y="54" fill="#EDF1F5" font-family="Segoe UI, Arial, sans-serif" font-size="38" font-weight="700" letter-spacing="8">FLICK</text>
  <text x="106" y="76" fill="#929EAA" font-family="Segoe UI, Arial, sans-serif" font-size="13" font-weight="400">Performance, without the overhead.</text>
</svg>
""",
    }
    for name, body in svgs.items():
        with open(os.path.join(OUT_DIR, name), "w", encoding="utf-8") as f:
            f.write(body)


def main() -> None:
    write_svgs()
    png_sizes = [16, 20, 24, 32, 64, 256]
    for sz in png_sizes:
        rgba = render_icon_rgba(sz, LIME, OBSIDIAN, radius_ratio=0.22)
        write_png(os.path.join(OUT_DIR, f"flick-{sz}.png"), sz, rgba)

    ico_sizes = [16, 20, 24, 32, 48, 64, 128, 256]
    write_ico(os.path.join(OUT_DIR, "flick.ico"), ico_sizes, LIME, OBSIDIAN)
    print(f"Generated FLICK brand kit in {OUT_DIR}")


if __name__ == "__main__":
    main()
