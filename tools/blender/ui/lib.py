"""A small 2.5D renderer for the interface art: signed distance fields give height fields,
height fields are lit by one low warm sun from the upper left. numpy and Pillow only."""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "assets" / "ui"
FONT = ROOT / "assets" / "fonts" / "FiraSans-Medium.ttf"


def unit(v):
    v = np.array(v, np.float32)
    return v / np.linalg.norm(v)


# x right, y down, z to the viewer.
SUN = unit((-0.55, -0.68, 0.50))
FILL = unit((0.75, 0.55, 0.30))


def lin(r, g, b):
    """sRGB 0..1 to linear."""
    c = np.array((r, g, b), np.float32)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(np.float32)


def srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def mix(a, b, t):
    t = np.asarray(t, np.float32)
    if t.ndim == 2:
        t = t[..., None]
    return a * (1 - t) + b * t


def blur(a, sigma):
    """Gaussian blur of a 2D field, edges repeated."""
    if sigma <= 0.3:
        return a
    p = int(sigma * 3) + 2
    b = np.pad(a, p, mode="edge")
    h, w = b.shape
    g = np.exp(-2 * (np.pi * sigma) ** 2 * (np.fft.fftfreq(h)[:, None] ** 2 + np.fft.rfftfreq(w)[None, :] ** 2))
    return np.fft.irfft2(np.fft.rfft2(b) * g, s=b.shape)[p:-p, p:-p].astype(np.float32)


class Canvas:
    """`w` x `h` output pixels drawn `s` times larger. All coordinates are output pixels.
    `pad` adds room on every side of the drawing, which `image` then shrinks back into `w` x `h`."""

    def __init__(self, w, h, s=4, seed=1, pad=0):
        self.size, self.pad = (w, h), pad
        w, h = w + 2 * pad, h + 2 * pad
        self.w, self.h, self.s = w, h, s
        self.W, self.H = w * s, h * s
        self.x = ((np.arange(self.W, dtype=np.float32) + 0.5) / s - pad)[None, :].repeat(self.H, 0)
        self.y = ((np.arange(self.H, dtype=np.float32) + 0.5) / s - pad)[:, None].repeat(self.W, 1)
        self.rgb = np.zeros((self.H, self.W, 3), np.float32)  # premultiplied linear
        self.a = np.zeros((self.H, self.W), np.float32)
        self.rng = np.random.default_rng(seed)

    # -- noise ------------------------------------------------------------
    def noise(self, cell, octaves=1):
        """Value noise in -1..1 with features about `cell` output pixels."""
        total, amp, norm = 0, 1.0, 0
        for o in range(octaves):
            c = max(cell / 2 ** o, 1 / self.s)
            gw, gh = int(self.w / c) + 3, int(self.h / c) + 3
            grid = self.rng.random((gh, gw)).astype(np.float32) * 2 - 1
            fx, fy = (self.x + self.pad) / c, (self.y + self.pad) / c
            ix, iy = fx.astype(int), fy.astype(int)
            tx, ty = fx - ix, fy - iy
            tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
            top = grid[iy, ix] * (1 - tx) + grid[iy, ix + 1] * tx
            bot = grid[iy + 1, ix] * (1 - tx) + grid[iy + 1, ix + 1] * tx
            total = total + (top * (1 - ty) + bot * ty) * amp
            norm += amp
            amp *= 0.55
        return (total / norm).astype(np.float32)

    def strokes(self, count, length=(4, 18), width=0.5, angle=(0.6, 0.9)):
        """Mask of random fine scratches."""
        img = Image.new("L", (self.W, self.H), 0)
        d = ImageDraw.Draw(img)
        for _ in range(count):
            x, y = self.rng.uniform(0, self.W), self.rng.uniform(0, self.H)
            a, n = self.rng.normal(*angle), self.rng.uniform(*length) * self.s
            d.line([(x, y), (x + np.cos(a) * n, y + np.sin(a) * n)], fill=int(self.rng.uniform(80, 255)),
                   width=max(1, int(width * self.s)))
        return np.asarray(img, np.float32) / 255

    # -- distance fields (negative inside, output pixels) ------------------
    def box(self, x0, y0, x1, y1, r=0.0, chamfer=0.0):
        cx, cy, hw, hh = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2
        px, py = np.abs(self.x - cx), np.abs(self.y - cy)
        qx, qy = px - hw + r, py - hh + r
        d = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r
        if chamfer > 0:
            d = np.maximum(d, (px + py - (hw + hh - chamfer)) * 0.70711)
        return d.astype(np.float32)

    def circle(self, cx, cy, r):
        return (np.hypot(self.x - cx, self.y - cy) - r).astype(np.float32)

    def segment(self, a, b, ra, rb=None):
        """Capsule with radius going from `ra` to `rb`."""
        rb = ra if rb is None else rb
        dx, dy = b[0] - a[0], b[1] - a[1]
        px, py = self.x - a[0], self.y - a[1]
        t = np.clip((px * dx + py * dy) / max(dx * dx + dy * dy, 1e-6), 0, 1)
        return (np.hypot(px - dx * t, py - dy * t) - (ra + (rb - ra) * t)).astype(np.float32)

    def line(self, pts, r, taper=None):
        d = None
        n = len(pts) - 1
        for i, (a, b) in enumerate(zip(pts, pts[1:])):
            ra, rb = (r, r) if taper is None else (r + (taper - r) * i / n, r + (taper - r) * (i + 1) / n)
            s = self.segment(a, b, ra, rb)
            d = s if d is None else np.minimum(d, s)
        return d

    def poly(self, pts):
        pts = np.array(pts, np.float32)
        d = np.full(self.x.shape, 1e12, np.float32)
        inside = np.zeros(self.x.shape, bool)
        for (ax, ay), (bx, by) in zip(pts, np.roll(pts, -1, 0)):
            ex, ey = bx - ax, by - ay
            px, py = self.x - ax, self.y - ay
            t = np.clip((px * ex + py * ey) / max(ex * ex + ey * ey, 1e-9), 0, 1)
            d = np.minimum(d, (px - ex * t) ** 2 + (py - ey * t) ** 2)
            if ay != by:
                cross = ((ay > self.y) != (by > self.y)) & (self.x < ax + (self.y - ay) / (by - ay) * ex)
                inside ^= cross
        return np.where(inside, -1, 1) * np.sqrt(d)

    def cover(self, d):
        return np.clip(0.5 - d * self.s, 0, 1)

    # -- shading ----------------------------------------------------------
    def normals(self, height):
        gy, gx = np.gradient(height)
        gx, gy = gx * self.s, gy * self.s
        k = 1 / np.sqrt(gx * gx + gy * gy + 1)
        return -gx * k, -gy * k, k

    def over(self, rgb, alpha):
        """Puts straight linear colour with `alpha` on top."""
        alpha = np.clip(alpha, 0, 1)
        self.rgb = rgb * alpha[..., None] + self.rgb * (1 - alpha[..., None])
        self.a = alpha + self.a * (1 - alpha)

    def fill(self, d, colour, alpha=1.0):
        rgb = np.broadcast_to(np.asarray(colour, np.float32), self.rgb.shape)
        self.over(rgb, self.cover(d) * alpha)

    def add(self, colour, amount):
        """Adds light to what is already drawn (does not grow the silhouette)."""
        self.rgb = self.rgb + np.asarray(colour, np.float32) * (amount * self.a)[..., None]

    def shadow(self, d, dist=3.0, soft=2.5, strength=0.6):
        k = int(round(dist * self.s))
        m = np.zeros_like(self.a)
        src = self.cover(d)
        dx, dy = int(k * 0.62), int(k * 0.78)
        m[dy:, dx:] = src[:self.H - dy, :self.W - dx]
        m = blur(m, soft * self.s) * strength
        self.rgb *= (1 - m)[..., None]

    def halo(self, d, radius, colour, strength):
        """Soft glow or shade outside a shape, under everything drawn after."""
        m = blur(self.cover(d), radius * self.s) * strength
        self.over(np.broadcast_to(np.asarray(colour, np.float32), self.rgb.shape), m)

    def metal(self, d, base, bevel=3.0, height=None, rough=0.35, wear=0.5, tarnish=0.5,
              sand=0.0, extra=None, alpha=1.0, mask=None, profile="round"):
        """A plate of metal with outline `d`. `mask` limits grain and wear (for 9-slices)."""
        height = bevel * 0.8 if height is None else height
        t = np.clip(-d / max(bevel, 1e-3), 0, 1)
        if profile == "round":
            h = np.sqrt(np.clip(1 - (1 - t) ** 2, 0, 1)) * height
        else:
            h = t * height
        h = blur(h.astype(np.float32), 0.45 * self.s)
        if extra is not None:
            h = h + extra
        m = 1.0 if mask is None else mask
        grain = self.noise(1.3, 2) * m
        blotch = self.noise(14, 3) * m
        scratch = self.strokes(int(self.w * self.h / 260 * wear) + 1, width=0.35) * m
        h = h + grain * 0.10 - scratch * 0.25
        nx, ny, nz = self.normals(h)
        col = self.light(nx, ny, nz, rough)
        base = np.asarray(base, np.float32)
        dirty = smooth(-0.1, 0.7, blotch + self.noise(4, 2) * 0.4 * m) * tarnish
        f0 = np.broadcast_to(base, self.rgb.shape) * (1 - 0.55 * dirty)[..., None]
        edge = np.clip((h - blur(h, 2.2 * self.s)) * 0.9, 0, 1) * wear
        edge = edge * np.clip(0.75 + 0.6 * self.noise(5, 3) * m, 0, 1)
        f0 = mix(f0, np.clip(base * 1.9 + 0.05, 0, 1), np.clip(edge * 1.3 + scratch * 0.45, 0, 1))
        out = f0 * col + col.max(axis=-1, keepdims=True) ** 3 * 0.015
        ao = 1 - np.clip((blur(h, 3 * self.s) - h) * 0.35, 0, 0.75)
        out = out * ao[..., None]
        if sand > 0:
            cav = np.clip((blur(h, 3.5 * self.s) - h) * 0.9, 0, 1)
            amount = smooth(0.12, 0.6, cav * 2.4 + self.noise(6, 3) * 0.6 - 0.12) * np.clip(sand * 1.6, 0, 1) * m
            grains = self.noise(0.9) * 0.55 + self.noise(2.2) * 0.3
            sc = lin(0.70, 0.52, 0.30) * np.clip(0.8 + grains, 0.15, 1.9)[..., None]
            lum = np.clip(nx * SUN[0] + ny * SUN[1] + nz * SUN[2], 0, 1)
            out = mix(out, sc * (0.18 + 0.75 * lum * ao)[..., None], amount * np.clip(0.9 + grains, 0, 1))
        self.over(out, self.cover(d) * alpha)
        return h

    def light(self, nx, ny, nz, rough):
        """What a polished surface with this normal reflects."""
        rx, ry, rz = 2 * nz * nx, 2 * nz * ny, 2 * nz * nz - 1
        sun = np.clip(rx * SUN[0] + ry * SUN[1] + rz * SUN[2], 0, 1) ** (2 + (1 - rough) ** 2 * 40)
        lam = np.clip(nx * SUN[0] + ny * SUN[1] + nz * SUN[2], 0, 1)
        sky = smooth(-0.9, 0.9, -ry)
        low = np.clip(rx * FILL[0] + ry * FILL[1] + rz * FILL[2], 0, 1) ** 8
        ground = smooth(0.1, 0.9, ry) * smooth(-0.6, 0.6, rz)
        col = (0.05 + 0.26 * sky + 0.62 * lam ** 1.6)[..., None] * np.array((1.0, 0.94, 0.86), np.float32)
        col = col + (sun * (3.8 - 2.2 * rough))[..., None] * np.array((1.0, 0.80, 0.52), np.float32)
        col = col + (low * 0.55)[..., None] * np.array((0.35, 0.55, 0.95), np.float32)
        col = col + (ground * 0.22)[..., None] * np.array((1.0, 0.55, 0.25), np.float32)
        return col.astype(np.float32)

    def sand(self, d, amount):
        """Grains packed against the outside of `d`, where `amount` allows."""
        grain = self.noise(1.0) * 0.7 + self.noise(2.4) * 0.4
        near = np.exp(-np.clip(d, 0, None) / 2.6) * smooth(-1.6, 0.2, d)
        heap = near * amount * (0.9 + 0.8 * self.noise(5, 2))
        a = smooth(0.30, 0.55, heap + grain * 0.28 * smooth(0.02, 0.25, heap))
        col = lin(0.74, 0.56, 0.33) * np.clip(0.62 + grain * 0.8, 0.12, 1.5)[..., None]
        self.over(col, a * smooth(0.02, 0.2, self.a))

    def screw(self, cx, cy, r, base, angle=0.6, mask=None):
        self.shadow(self.circle(cx, cy, r), dist=r * 0.45, soft=r * 0.25, strength=0.75)
        ux, uy = np.cos(angle), np.sin(angle)
        across = np.abs((self.x - cx) * -uy + (self.y - cy) * ux)
        slot = -smooth(r * 0.24, r * 0.1, across) * r * 0.45
        self.metal(self.circle(cx, cy, r), base, bevel=r * 0.75, height=r * 0.6, rough=0.3, wear=0.3,
                   extra=slot.astype(np.float32), mask=mask)

    # -- output -----------------------------------------------------------
    def image(self):
        """Box-filtered to size, straight alpha, colour bled into clear pixels."""
        s = self.s
        def down(a):
            return a.reshape(self.h, s, self.w, s, *a.shape[2:]).mean(axis=(1, 3))
        rgb, a = down(np.clip(self.rgb, 0, None)), down(self.a)
        if self.pad:
            def fit(x):
                return np.asarray(Image.fromarray(x.astype(np.float32), "F").resize(self.size, Image.LANCZOS))
            rgb = np.clip(np.dstack([fit(rgb[..., i]) for i in range(3)]), 0, None)
            a = np.clip(fit(a), 0, 1)
        return to_image(rgb, a)


def to_image(rgb, a):
    """Premultiplied linear colour and alpha to a straight-alpha sRGB image."""
    a = np.where(a < 1.5 / 255, 0, a)
    col = rgb / np.maximum(a, 1e-4)[..., None]
    col = np.where((a > 0)[..., None], col, 0)
    # Soft shoulder instead of clipped highlights.
    col = np.where(col > 0.75, 0.75 + 0.25 * np.tanh((col - 0.75) / 0.25), col)
    weight = (a > 0).astype(np.float32)
    bleed, bw = col * weight[..., None], weight.copy()
    for _ in range(6):
        grown = sum(np.roll(bleed, k, ax) for k in (-1, 1) for ax in (0, 1))
        gw = sum(np.roll(bw, k, ax) for k in (-1, 1) for ax in (0, 1))
        new = (bw == 0) & (gw > 0)
        bleed[new] = grown[new] / gw[new][:, None]
        bw[new] = 1
    out = np.dstack([srgb(bleed), np.clip(a, 0, 1)])
    return Image.fromarray((out * 255 + 0.5).astype(np.uint8), "RGBA")


def save(img, name, step=1):
    """`step` > 1 coarsens the colour levels (with a little dither) so that PNG packs better."""
    OUT.mkdir(parents=True, exist_ok=True)
    if step > 1:
        a = np.asarray(img).astype(np.float32)
        noise = np.random.default_rng(3).random(a.shape[:2])[..., None] - 0.5
        rgb = np.clip(np.round((a[..., :3] + noise * step * 0.6) / step) * step, 0, 255)
        alpha = a[..., 3:]
        alpha = np.where((alpha > 3) & (alpha < 252), np.round(alpha / 3) * 3, alpha)
        img = Image.fromarray(np.dstack([rgb, alpha]).astype(np.uint8), "RGBA")
    img.save(OUT / name, optimize=True)
    print(f"{name:22s} {img.size[0]}x{img.size[1]} {(OUT / name).stat().st_size / 1024:.0f} KiB")
