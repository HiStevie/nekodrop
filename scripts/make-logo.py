# SPDX-License-Identifier: GPL-2.0-only
"""Draws NotAirDrop's icon files in app/assets (needs Pillow)."""
from math import atan2, cos, hypot, pi, radians, sin
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / 'app' / 'assets'
BIG = 1024
WHITE, INK = (255, 255, 255, 255), (30, 30, 30, 255)
# The drop on a 32 x 32 board: start, then cubic curves.
DROP = [(16, 2), (18.2, 6.2), (26, 13.2), (26, 20), (26, 25.52), (21.52, 30), (16, 30),
        (10.48, 30), (6, 25.52), (6, 20), (6, 13.2), (13.8, 6.2), (16, 2)]
SCALE = 0.74  # Size of the drop in the mark; it stands on the bottom edge.
SLASH = (5.6, 28.6), (27, 6.4)
CENTRE = (16, 15.6)
WAVES = [(12.4, 212, 304), (7.9, 212, 305)]  # radius, from, to
WAVES_SMALL = [(12.2, 208, 296)]


def drop():
    pts = []
    for i in range(0, 12, 3):
        a, b, c, d = DROP[i:i + 4]
        for n in range(80):
            t = n / 80
            u = 1 - t
            pts.append(tuple(u**3 * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t**3 * d[k] for k in (0, 1)))
    return pts


def board(size):
    return Image.new('RGBA', (size, size), (0, 0, 0, 0))


def tile():
    grad = Image.new('RGBA', (64, 64))
    a, b = (92, 184, 255), (35, 71, 217)
    grad.putdata([tuple(round(p + (q - p) * (x + y) / 126) for p, q in zip(a, b)) + (255,) for y in range(64) for x in range(64)])
    mask = Image.new('L', (BIG, BIG), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, BIG - 1, BIG - 1], BIG * 0.23, fill=255)
    out = board(BIG)
    out.paste(grad.resize((BIG, BIG), Image.BICUBIC), (0, 0), mask)
    return out


def dot(p, r, start, n=16):
    """Half a circle: the round end of a line."""
    return [(p[0] + r * cos(start + pi * i / n), p[1] + r * sin(start + pi * i / n)) for i in range(n + 1)]


def wave(c, r, w, a, b):
    a, b = radians(a), radians(b)
    on = lambda q, t: (c[0] + q * cos(t), c[1] + q * sin(t))
    ts = [a + (b - a) * i / 48 for i in range(49)]
    return ([on(r + w / 2, t) for t in ts] + dot(on(r, b), w / 2, b)
            + [on(r - w / 2, t) for t in reversed(ts)] + dot(on(r, a), w / 2, a + pi))


def side(poly, a, b, off):
    """The part of poly more than off to the left (off > 0) or right (off < 0) of the line a-b."""
    n = hypot(b[0] - a[0], b[1] - a[1])
    far = lambda p: (((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / n - off) * (1 if off > 0 else -1)
    out = []
    for p, q in zip(poly, poly[1:] + poly[:1]):
        u, v = far(p), far(q)
        if u >= 0:
            out.append(p)
        if (u >= 0) != (v >= 0):
            out.append(tuple(p[k] + (q[k] - p[k]) * u / (u - v) for k in (0, 1)))
    return out


def mark(small):
    """Air (waves), Drop, and the stroke that says Not: outlines on a 32 x 32 board that never overlap."""
    w = 2.9 if small else 2.2
    gap = w / 2 + (1.8 if small else 1.15)
    a, b = SLASH
    body = [(16 + (x - 16) * SCALE, 30 + (y - 30) * SCALE) for x, y in drop()]
    t = atan2(b[1] - a[1], b[0] - a[0])
    slash = dot(b, w / 2, t - pi / 2) + dot(a, w / 2, t + pi / 2)
    waves = WAVES_SMALL if small else WAVES
    return [wave(CENTRE, r, w, i, j) for r, i, j in waves] + [side(body, a, b, gap), side(body, a, b, -gap), slash]


def svg(shapes):
    d = ' '.join('M ' + ' '.join(f'{x:.2f},{y:.2f}' for x, y in s) + ' Z' for s in shapes)
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">\n'
            f'  <path fill="#111111" d="{d}"/>\n</svg>\n')


def logo(share, small):
    out = tile()
    d = ImageDraw.Draw(out)
    k = BIG * share / 28
    for s in mark(small):
        d.polygon([(BIG / 2 + (x - 16) * k, BIG / 2 + (y - 16) * k) for x, y in s], fill=WHITE)
    return out


def tray(color, kind):
    out = board(BIG)
    d = ImageDraw.Draw(out)
    s = BIG / 128
    k = 4.5 * s
    d.polygon([(BIG / 2 + (x - 16) * k, BIG / 2 + (y - 16) * k) for x, y in drop()], fill=color)
    if kind == 'arrow':  # Stays inside the box that tray.rs flips for "sending".
        shape = [(56, 53), (72, 53), (72, 83), (87, 83), (64, 113), (41, 83), (56, 83)]
        d.polygon([(x * s, y * s) for x, y in shape], fill=INK)
    else:
        d.polygon([(x * s, y * s) for x, y in [(53, 44), (75, 44), (70, 88), (58, 88)]], fill=INK)
        d.ellipse([54 * s, 95 * s, 74 * s, 115 * s], fill=INK)
    return out


def fit(im, size):
    return im.resize((size, size), Image.LANCZOS)


for name, small in [('cat-mark.svg', False), ('tray-mark.svg', True)]:
    (OUT / name).write_text(svg(mark(small)), encoding='utf-8', newline='\n')
normal, small = logo(0.72, False), logo(0.9, True)
fit(normal, 512).save(OUT / 'nekodrop.png', optimize=True)
fit(normal, 150).save(OUT / 'logo150.png', optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
frames = [fit(small if n <= 32 else normal, n) for n in sizes]
frames[-1].save(OUT / 'nekodrop.ico', sizes=[(n, n) for n in sizes], append_images=frames[:-1])
fit(tile(), 128).save(OUT / 'tray-background.png', optimize=True)
fit(tray((247, 176, 22, 255), 'mark'), 128).save(OUT / 'tray-waiting.png', optimize=True)
fit(tray((45, 212, 191, 255), 'arrow'), 128).save(OUT / 'tray-receiving.png', optimize=True)
