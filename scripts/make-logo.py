# SPDX-License-Identifier: GPL-2.0-only
"""Draws NotAirDrop's icon files in app/assets (needs Pillow)."""
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / 'app' / 'assets'
BIG = 1024
WHITE, INK, BLUE = (255, 255, 255, 255), (30, 30, 30, 255), (35, 71, 217, 255)
# The drop on a 32 x 32 board, as in cat-mark.svg: start, then cubic curves.
DROP = [(16, 2), (18.2, 6.2), (26, 13.2), (26, 20), (26, 25.52), (21.52, 30), (16, 30),
        (10.48, 30), (6, 25.52), (6, 20), (6, 13.2), (13.8, 6.2), (16, 2)]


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


def logo(share, weight):
    out = tile()
    d = ImageDraw.Draw(out)
    k = BIG * share / 28
    at = lambda x, y: (BIG / 2 + (x - 16) * k, BIG / 2 + (y - 16) * k)
    d.polygon([at(*p) for p in drop()], fill=WHITE)
    for a, b in [((10.8, 17.7), (21.2, 17.7)), ((10.8, 22.3), (21.2, 22.3)), ((19.3, 13.6), (12.7, 26.4))]:
        d.line([at(*a), at(*b)], fill=BLUE, width=round(weight * k))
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


normal, small = logo(0.72, 1.9), logo(0.86, 2.3)
fit(normal, 512).save(OUT / 'nekodrop.png', optimize=True)
fit(normal, 150).save(OUT / 'logo150.png', optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
frames = [fit(small if n <= 32 else normal, n) for n in sizes]
frames[-1].save(OUT / 'nekodrop.ico', sizes=[(n, n) for n in sizes], append_images=frames[:-1])
fit(tile(), 128).save(OUT / 'tray-background.png', optimize=True)
fit(tray((247, 176, 22, 255), 'mark'), 128).save(OUT / 'tray-waiting.png', optimize=True)
fit(tray((45, 212, 191, 255), 'arrow'), 128).save(OUT / 'tray-receiving.png', optimize=True)
