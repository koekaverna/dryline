"""Generates the shared texture sets in assets/models/{hi,lo}/. Run with any Python that has
numpy and Pillow: `python textures.py`. Every pattern and emblem here is our own.

surface.png  tiling: RG normal (cast grain, dents, scratches), B roughness, A paint chip mask
grime.png    tiling: R dirt, G oil streaks (vertical), B sand grain, A broad blotches
trim.png     strip wrapping along x. Top half: armour edge (y = distance from the edge),
             bottom half: weld bead. RG normal, B occlusion, A chip likelihood
decals.png   8x8 cells: R light ink, G accent ink, B dark ink
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
FONT = ROOT / "assets" / "fonts" / "FiraSans-Medium.ttf"
rng = np.random.default_rng(11)


def noise(size, power, cut=0.5):
    """Tileable fractal noise, zero mean, unit variance."""
    h, w = size
    r = np.hypot(*np.meshgrid(np.fft.fftfreq(w), np.fft.fftfreq(h)))
    r[0, 0] = 1
    n = np.fft.ifft2(np.fft.fft2(rng.standard_normal(size)) * r ** -power * (r < cut)).real
    return (n - n.mean()) / n.std()


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def normals(height, strength):
    """Tangent-space XY from a height field (+y follows increasing row), packed to 0..1."""
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * strength
    dy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) * strength
    length = np.sqrt(dx * dx + dy * dy + 1)
    return -dx / length * 0.5 + 0.5, -dy / length * 0.5 + 0.5


def save(path, *channels):
    data = np.stack([np.clip(c, 0, 1) for c in channels], axis=-1)
    Image.fromarray((data * 255 + 0.5).astype(np.uint8), "RGBA").save(path, optimize=True)


def surface(size):
    n = 1024
    height = noise((n, n), 1.3, 0.25) * 0.5 + noise((n, n), 0.4) * 0.12
    height += -np.clip(noise((n, n), 1.8, 0.04) - 1.0, 0, 2) * 2.0
    canvas = Image.new("L", (n, n), 0)
    draw = ImageDraw.Draw(canvas)
    for _ in range(260):
        x, y = rng.uniform(0, n, 2)
        a, length = rng.normal(0.5, 0.9), rng.uniform(10, 90)
        end = (x + np.cos(a) * length, y + np.sin(a) * length)
        for ox in (-n, 0, n):
            for oy in (-n, 0, n):
                draw.line([(x + ox, y + oy), (end[0] + ox, end[1] + oy)], fill=int(rng.uniform(90, 255)), width=1)
    scratches = np.asarray(canvas, np.float64) / 255
    height -= scratches * 0.9
    nx, ny = normals(height, 0.45)
    chips = smooth(1.0, 2.4, noise((n, n), 1.15, 0.3) + noise((n, n), 0.5) * 0.45)
    chips = np.maximum(chips, scratches * 0.75)
    rough = 0.5 + noise((n, n), 1.5) * 0.11 - scratches * 0.25
    return [shrink(c, size) for c in (nx, ny, rough, chips)]


def grime(size):
    n = 1024
    dirt = 1 - smooth(0.4, 2.6, noise((n, n), 1.4, 0.3)) * 0.7 - smooth(2.0, 3.0, noise((n, n), 0.3)) * 0.4
    streak = np.fft.ifft2(np.fft.fft2(rng.standard_normal((n, n))) * np.exp(
        -(np.fft.fftfreq(n)[None, :] / 0.05) ** 2 - (np.fft.fftfreq(n)[:, None] / 0.004) ** 2)).real
    streak = smooth(0.9, 2.6, streak / streak.std())
    sand = 0.5 + noise((n, n), 0.7) * 0.2
    broad = 0.5 + noise((n, n), 1.9, 0.1) * 0.24
    return [shrink(c, size) for c in (dirt, streak, sand, broad)]


def shrink(a, size):
    k = a.shape[0] // size
    return a.reshape(size, k, size, k).mean(axis=(1, 3)) if k > 1 else a


def trim(width):
    """Rows 0..63: distance from a panel edge (0..0.08 units). Rows 64..127: weld bead."""
    d = np.linspace(0, 0.08, 64, endpoint=False) + 0.000625
    x = np.arange(512)
    wobble = noise((64, 512), 1.2, 0.2)
    lip = smooth(0.0, 0.009, d)
    groove = np.exp(-((d - 0.021) / 0.0028) ** 2)
    edge = np.repeat((lip * 1.4 - groove * 1.6)[:, None], 512, 1) + wobble * 0.06
    edge_ao = 1 - np.repeat((groove * 0.6)[:, None], 512, 1)
    chip = np.repeat((1 - smooth(0.0, 0.02, d))[:, None], 512, 1) * (0.75 + 0.45 * noise((64, 512), 1.1, 0.25))

    off = (np.arange(64) - 31.5) / 32
    ripple = 0.75 + 0.25 * np.cos(x * 2 * np.pi / 16)
    bead = np.exp(-(off / 0.22) ** 2)[:, None] * ripple[None, :] * 1.6 + wobble * 0.08
    weld_ao = 1 - np.repeat((np.exp(-((np.abs(off) - 0.27) / 0.07) ** 2) * 0.45)[:, None], 512, 1)
    height = np.vstack([edge, bead])
    nx, ny = normals(height, 1.6)
    # The strip does not wrap in y: redo the border rows so they stay flat.
    ny[[0, 64]], ny[[63, 127]] = ny[[1, 65]], 0.5
    out = [nx, ny, np.vstack([edge_ao, weld_ao]), np.vstack([np.clip(chip, 0, 1), np.zeros((64, 512))])]
    return [np.asarray(Image.fromarray((np.clip(c, 0, 1) * 255).astype(np.uint8)).resize((width, 128), Image.BOX),
                       np.float64) / 255 for c in out]


class Atlas:
    """Ink layers drawn at 256 px per cell."""

    CELL = 256

    def __init__(self):
        self.layers = [Image.new("L", (self.CELL * 8,) * 2, 0) for _ in range(3)]
        self.draw = [ImageDraw.Draw(layer) for layer in self.layers]

    def at(self, col, row):
        return col * self.CELL, row * self.CELL

    def poly(self, ink, cell, points, fill=255):
        x0, y0 = self.at(*cell)
        self.draw[ink].polygon([(x0 + x * self.CELL, y0 + y * self.CELL) for x, y in points], fill=fill)

    def line(self, ink, cell, points, width, fill=255):
        x0, y0 = self.at(*cell)
        self.draw[ink].line([(x0 + x * self.CELL, y0 + y * self.CELL) for x, y in points], fill=fill,
                            width=int(width * self.CELL), joint="curve")

    def circle(self, ink, cell, x, y, r, width=None, fill=255):
        x0, y0 = self.at(*cell)
        c = self.CELL
        box = [x0 + (x - r) * c, y0 + (y - r) * c, x0 + (x + r) * c, y0 + (y + r) * c]
        if width:
            self.draw[ink].ellipse(box, outline=fill, width=int(width * c))
        else:
            self.draw[ink].ellipse(box, fill=fill)

    def text(self, ink, cell, cells, string, scale=0.55):
        font = ImageFont.truetype(str(FONT), int(self.CELL * scale))
        x0, y0 = self.at(*cell)
        box = self.draw[ink].textbbox((0, 0), string, font=font)
        fit = min(1.0, (cells * self.CELL - 24) / (box[2] - box[0]))
        if fit < 1:
            font = ImageFont.truetype(str(FONT), int(self.CELL * scale * fit))
            box = self.draw[ink].textbbox((0, 0), string, font=font)
        self.draw[ink].text((x0 + (cells * self.CELL - box[2] - box[0]) / 2, y0 + (self.CELL - box[3] - box[1]) / 2),
                            string, font=font, fill=255)


def decals(size):
    a = Atlas()
    light, accent, dark = 0, 1, 2
    for n in range(10):
        cell = (n % 8, n // 8)
        a.text(light, cell, 1, str(n), 1.05)
    for i in range(-2, 10):
        a.poly(accent, (2, 1), [(i * 0.25, 0), (i * 0.25 + 0.125, 0), (i * 0.25 - 0.375, 1), (i * 0.25 - 0.5, 1)])
    for i in range(-2, 10):
        a.poly(dark, (2, 1), [(i * 0.25 + 0.125, 0), (i * 0.25 + 0.25, 0), (i * 0.25 - 0.25, 1), (i * 0.25 - 0.375, 1)])
    # Unclipped stripes spill into neighbours: wipe around the cell.
    for layer in (a.draw[accent], a.draw[dark]):
        layer.rectangle([0, 256, 511, 512], fill=0)
        layer.rectangle([768, 256, 2047, 512], fill=0)
    for k in range(3):
        y = 0.12 + k * 0.27
        a.poly(light, (3, 1), [(0.5, y), (0.92, y + 0.2), (0.92, y + 0.32), (0.5, y + 0.13), (0.08, y + 0.32),
                               (0.08, y + 0.2)])
    for i, w in enumerate((3, 1, 2, 1, 1, 3, 2, 1, 3, 1, 2, 2)):
        x = 0.06 + i * 0.075
        a.poly(light, (4, 1), [(x, 0.2), (x + w * 0.018, 0.2), (x + w * 0.018, 0.8), (x, 0.8)])
    a.poly(light, (5, 1), [(0.5, 0.08), (0.85, 0.48), (0.64, 0.48), (0.64, 0.92), (0.36, 0.92), (0.36, 0.48),
                           (0.15, 0.48)])
    a.circle(light, (6, 1), 0.5, 0.5, 0.4, 0.09)
    a.circle(light, (6, 1), 0.5, 0.5, 0.13)

    # Meridian Survey: a survey station. Triangle, the meridian through it, a fixed point.
    c = (0, 2)
    a.circle(accent, c, 0.5, 0.5, 0.48)
    a.line(light, c, [(0.5, 0.17), (0.79, 0.68), (0.21, 0.68), (0.5, 0.17), (0.58, 0.31)], 0.06)
    a.line(light, c, [(0.5, 0.06), (0.5, 0.94)], 0.045)
    a.circle(light, c, 0.5, 0.51, 0.085)
    a.circle(accent, c, 0.5, 0.51, 0.038, fill=255)
    a.circle(light, c, 0.5, 0.51, 0.038, fill=0)
    # Cinder Combine: three unequal flames of the furnace over a hearth bar, in a hexagon.
    c = (1, 2)
    hexagon = [(0.5 + 0.48 * np.cos(t), 0.5 + 0.48 * np.sin(t)) for t in np.arange(6) * np.pi / 3 + np.pi / 2]
    a.poly(accent, c, hexagon)
    for x, top, lean in ((0.3, 0.42, -0.02), (0.5, 0.18, 0.05), (0.7, 0.33, 0.03)):
        a.poly(light, c, [(x - 0.075, 0.68), (x - 0.05, (top + 0.68) / 2), (x + lean, top), (x + 0.075, 0.68)])
    a.poly(light, c, [(0.2, 0.73), (0.8, 0.73), (0.74, 0.82), (0.26, 0.82)])
    # Windward Compact: three gusts bending into one bolt.
    c = (2, 2)
    a.circle(accent, c, 0.5, 0.5, 0.48)
    for y, start, end in ((0.28, 0.16, 0.6), (0.47, 0.1, 0.52), (0.66, 0.2, 0.46)):
        a.line(light, c, [(start, y + 0.07), (start + 0.14, y), (end, y)], 0.075)
    a.poly(light, c, [(0.72, 0.14), (0.58, 0.54), (0.7, 0.52), (0.6, 0.86), (0.9, 0.42), (0.76, 0.44), (0.86, 0.14)])

    labels = ("LIFT HERE", "NO STEP", "HOT SURFACE", "GLASS LOAD", "KARST DRYLINE", "HIGH VOLTAGE",
              "KEEP CLEAR", "SERVICE  A-7")
    for i, label in enumerate(labels):
        cell = (i % 2 * 4, 3 + i // 2)
        a.text(light, cell, 4, label)
        x0, y0 = a.at(*cell)
        for dx in (8, 1012 - 4):
            a.draw[light].rectangle([x0 + dx, y0 + 70, x0 + dx + 8, y0 + 186], fill=255)
    for i, label in enumerate(("LAUNCH PAD 1", "BLAST AREA")):
        a.text(light, (i * 4, 7), 4, label)
        x0, y0 = a.at(i * 4, 7)
        for dx in (8, 1012 - 4):
            a.draw[light].rectangle([x0 + dx, y0 + 70, x0 + dx + 8, y0 + 186], fill=255)
    empty = Image.new("L", a.layers[0].size, 255)
    return Image.merge("RGBA", [*a.layers, empty]).resize((size, size), Image.LANCZOS)


for name, detail, strip, atlas in (("hi", 1024, 512, 2048), ("lo", 512, 256, 1024)):
    out = ROOT / "assets" / "models" / name
    out.mkdir(parents=True, exist_ok=True)
    rng = np.random.default_rng(11)
    save(out / "surface.png", *surface(detail))
    save(out / "grime.png", *grime(detail))
    save(out / "trim.png", *trim(strip))
    decals(atlas).save(out / "decals.png", optimize=True)
    print(name, {p.name: p.stat().st_size // 1024 for p in out.glob("*.png")}, "KiB")
