"""The two titles: letters of storm glass rooted in sand, lit from inside."""
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from lib import FONT, SUN, Canvas, blur, lin, mix, save, smooth, to_image

S = 2
WIDTH = 1600


def edt(mask, radius):
    """Distance in array pixels to the nearest set pixel, capped at `radius`."""
    far = float(radius * radius)
    f = np.where(mask, 0.0, far).astype(np.float32)
    for axis in (1, 0):
        g = f.copy()
        for k in range(1, radius + 1):
            a = np.moveaxis(f, axis, 0)
            b = np.moveaxis(g, axis, 0)
            np.minimum(b[k:], a[:-k] + k * k, out=b[k:])
            np.minimum(b[:-k], a[k:] + k * k, out=b[:-k])
        f = g
    return np.sqrt(f)


def signed(mask, radius=48):
    return ((edt(mask, radius) - edt(~mask, radius)) / S).astype(np.float32)


def sample(a, dx, dy):
    """`a` looked up at offsets in array pixels (bilinear)."""
    h, w = a.shape
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    x, y = np.clip(x + dx, 0, w - 1.001), np.clip(y + dy, 0, h - 1.001)
    ix, iy = x.astype(int), y.astype(int)
    tx, ty = x - ix, y - iy
    return (a[iy, ix] * (1 - tx) * (1 - ty) + a[iy, ix + 1] * tx * (1 - ty)
            + a[iy + 1, ix] * (1 - tx) * ty + a[iy + 1, ix + 1] * tx * ty)


def layout(text, tracking, width):
    """Font size that makes the tracked line `width` wide, and where each glyph starts."""
    probe = ImageFont.truetype(str(FONT), 200)

    def positions(font, size):
        xs, x = [], 0.0
        for i, ch in enumerate(text):
            xs.append(x)
            x += font.getlength(ch) + tracking * size
        return xs, x - tracking * size

    size = int(200 * width / positions(probe, 200)[1])
    font = ImageFont.truetype(str(FONT), size)
    return font, *positions(font, size)


def jag(c, a, b, spread, depth):
    """Midpoint-displaced path from `a` to `b`."""
    pts = [a, b]
    for _ in range(depth):
        out = [pts[0]]
        for p, q in zip(pts, pts[1:]):
            dx, dy = q[0] - p[0], q[1] - p[1]
            k = c.rng.normal(0, spread)
            out += [((p[0] + q[0]) / 2 - dy * k, (p[1] + q[1]) / 2 + dx * k), q]
        pts = out
    return pts


def stroke_mask(c, paths):
    """Tapering strokes as an antialiased mask. `paths` is (points, width0, width1)."""
    img = Image.new("L", (c.W, c.H), 0)
    d = ImageDraw.Draw(img)
    for pts, w0, w1 in paths:
        n = len(pts) - 1
        for i, (p, q) in enumerate(zip(pts, pts[1:])):
            w = (w0 + (w1 - w0) * i / n) * S
            d.line([(p[0] * S, p[1] * S), (q[0] * S, q[1] * S)], fill=255, width=max(1, int(round(w))))
            d.ellipse([q[0] * S - w / 2, q[1] * S - w / 2, q[0] * S + w / 2, q[1] * S + w / 2], fill=255)
    return np.asarray(img, np.float32) / 255


def branch(c, start, angle, length, width, paths, depth=0):
    end = (start[0] + np.cos(angle) * length, start[1] + np.sin(angle) * length)
    pts = jag(c, start, end, 0.30, 2)
    paths.append((pts, width, width * 0.12))
    if depth < 2:
        for i, side in ((1, -1), (2, 1), (3, -1)):
            a = angle + side * c.rng.uniform(0.55, 1.0)
            branch(c, pts[i], a, length * c.rng.uniform(0.32, 0.52), width * (1 - 0.8 * i / 4) + 0.6, paths, depth + 1)


def title(text, name, tracking, seed, reach=1.0, span=1.0):
    margin = 125
    font, xs, line = layout(text, tracking, (WIDTH - 2 * margin) * S)
    top_box = font.getbbox("Н")
    cap = (top_box[3] - top_box[1]) / S
    head, foot = int(cap * 1.05), int(cap * 0.50)
    height = head + int(cap) + foot
    c = Canvas(WIDTH, height, s=S, seed=seed)
    base = head + cap
    left = margin * S
    glyphs, mask = [], np.zeros((c.H, c.W), bool)
    for ch, x in zip(text, xs):
        if ch == " ":
            continue
        img = Image.new("L", (c.W, c.H), 0)
        ImageDraw.Draw(img).text((left + x, head * S - top_box[1]), ch, font=font, fill=255)
        m = np.asarray(img) > 127
        mask |= m
        cols = np.where(m.any(0))[0]
        glyphs.append((ch, m, cols[0] / S, cols[-1] / S))

    # Heavier than the font, thicker at the root, and with the lumpy outline of fused sand.
    d = signed(mask)
    v = np.clip((c.y - head) / cap, 0, 1)
    d = d - cap * (0.030 + 0.012 * v ** 3)
    warp_x = c.noise(cap * 0.22, 2) * cap * 0.012 + c.noise(cap * 0.06, 2) * cap * 0.006
    warp_y = c.noise(cap * 0.22, 2) * cap * 0.010 + c.noise(cap * 0.06, 2) * cap * 0.005
    d = sample(d, warp_x * S, warp_y * S).astype(np.float32)
    body = d < 0

    # Behind the letters: a dark seat for dim deserts and a little warm light.
    ink = np.array((0.010, 0.006, 0.006), np.float32)
    c.halo(d - 7, 9.0, ink, 0.80)
    c.halo(d - 2, 26.0, lin(1.0, 0.55, 0.12) * 0.8, 0.32)

    # Fulgurite growing out of a few letters.
    paths = []
    picks = [(0, "l", -2.35), (len(glyphs) // 3, "a", -1.95), (len(glyphs) // 2 + 1, "t", -1.15),
             (len(glyphs) - 1, "r", -0.55)]
    for gi, where, angle in picks:
        ch, m, x0, x1 = glyphs[gi]
        x = x0 + (x1 - x0) * {"l": 0.12, "a": 0.14, "t": 0.5, "r": 0.88}[where]
        col = body[:, int(x * S)]
        for dx in range(0, 60):
            col = body[:, int((x + (dx if where != "r" else -dx)) * S)]
            if col.any():
                x = x + (dx if where != "r" else -dx)
                break
        y = np.argmax(col) / S + cap * 0.035
        length = cap * reach * (0.66 if where != "t" else 0.52)
        branch(c, (x, y), angle, length, cap * 0.070, paths)
    br = stroke_mask(c, paths)
    soft = blur(br, 6 * S)
    c.over(np.broadcast_to(ink, c.rgb.shape), np.clip(blur(br, 2.5 * S) * 2.6, 0, 1) * 0.85)
    c.add(lin(0.30, 0.85, 0.80), np.clip(soft * 1.6, 0, 1) * 0.25)
    rise = smooth(head - cap * 0.02, head - cap * 0.50, c.y)
    glass = mix(np.broadcast_to(lin(0.80, 0.40, 0.04), c.rgb.shape), lin(0.22, 0.78, 0.72), rise)
    h = blur(br, 1.2 * S) * 6 + c.noise(cap * 0.03, 2) * 1.0 * br
    nx, ny, nz = c.normals(h)
    lam = np.clip(nx * SUN[0] + ny * SUN[1] + nz * SUN[2], 0, 1)
    gleam = np.clip(nx * SUN[0] + ny * SUN[1] + nz * SUN[2], 0, 1) ** 14
    c.over((glass * (0.20 + 1.0 * lam)[..., None] + (gleam * 0.55)[..., None]).astype(np.float32), br)
    # A hot thread down the core, brightest where the glass is thick.
    thread = np.clip(blur(br, 1.8 * S) - 0.62, 0, 1) * 2.2
    c.add(lin(1.0, 0.88, 0.55), thread * (1 - rise * 0.6))

    # -- the glass --
    bevel = cap * 0.075
    t = np.clip(-d / bevel, 0, 1)
    h = (0.45 * t + 0.55 * np.sqrt(np.clip(1 - (1 - t) ** 2, 0, 1))) * bevel * 0.85
    h = blur(h.astype(np.float32), 1.3 * S)
    h = h + c.noise(cap * 0.16, 2) * cap * 0.010 + c.noise(cap * 0.05, 2) * cap * 0.003
    # Broken-glass facets: nearest-seed cells, each tipped a little its own way.
    cell = cap * 0.17
    gx, gy = c.x / cell, c.y / cell
    jit = c.rng.random((int(c.h / cell) + 4, int(c.w / cell) + 4, 4)).astype(np.float32)
    best = np.full(c.x.shape, 1e9, np.float32)
    tip_x, tip_y = np.zeros_like(best), np.zeros_like(best)
    for oy in (-1, 0, 1):
        for ox in (-1, 0, 1):
            ix, iy = np.maximum(gx.astype(int) + ox, 0), np.maximum(gy.astype(int) + oy, 0)
            j = jit[iy, ix]
            q = (gx - ix - j[..., 0]) ** 2 + (gy - iy - j[..., 1]) ** 2
            near = q < best
            best = np.where(near, q, best)
            tip_x, tip_y = np.where(near, j[..., 2] - 0.5, tip_x), np.where(near, j[..., 3] - 0.5, tip_y)
    nx, ny, nz = c.normals(h.astype(np.float32))
    nx, ny = nx + blur(tip_x, 0.7 * S) * 0.55, ny + blur(tip_y, 0.7 * S) * 0.55
    k = 1 / np.sqrt(nx * nx + ny * ny + nz * nz)
    nx, ny, nz = nx * k, ny * k, nz * k
    stops = [0.0, 0.30, 0.55, 0.80, 1.0]
    cols = [lin(1.0, 0.86, 0.45), lin(1.0, 0.68, 0.15), lin(0.86, 0.42, 0.04), lin(0.48, 0.17, 0.03),
            lin(0.25, 0.08, 0.04)]
    col = np.stack([np.interp(v, stops, [k[i] for k in cols]) for i in range(3)], -1).astype(np.float32)
    col *= (1 + 0.38 * c.noise(cap * 0.2, 3) + 0.10 * c.noise(cap * 0.04, 2))[..., None]
    col *= (1 + 0.55 * np.clip(blur(tip_x + tip_y, 0.7 * S), -0.6, 0.6))[..., None]
    # Smoky depth in the body of the glass, away from the edges.
    col *= (1 - 0.30 * smooth(bevel * 0.5, bevel * 1.4, -d) * smooth(-0.2, 0.6, c.noise(cap * 0.28, 2)))[..., None]
    # Light goes in at the upper left and pools against the far walls.
    facing = nx * SUN[0] + ny * SUN[1]
    col *= (1 + 0.45 * np.clip(facing, -1, 1))[..., None]
    pool = np.clip(-facing, 0, 1) * np.exp(-((-d - bevel * 0.55) / (bevel * 0.35)) ** 2)
    col = col + pool[..., None] * lin(1.0, 0.72, 0.25) * 0.75

    # Lightning caught inside each letter.
    bolts = []
    for ch, m, x0, x1 in glyphs:
        gw = x1 - x0
        for k in range(2):
            a = (x0 + gw * c.rng.uniform(0.0, 0.45) + k * gw * 0.4, base + 4)
            b = (x0 + gw * c.rng.uniform(0.2, 0.9), head + cap * c.rng.uniform(-0.05, 0.25) + k * cap * 0.2)
            pts = jag(c, a, b, 0.22, 4)
            bolts.append((pts, cap * 0.021, cap * 0.008))
            for i in (5, 9, 12):
                p = pts[i]
                q = (p[0] + c.rng.uniform(-0.35, 0.35) * gw, p[1] - c.rng.uniform(0.05, 0.22) * cap)
                bolts.append((jag(c, p, q, 0.25, 3), cap * 0.011, cap * 0.004))
    bolt = stroke_mask(c, bolts) * smooth(1.0, -bevel * 0.6, d)
    col = col + blur(bolt, 7 * S)[..., None] * lin(1.0, 0.74, 0.30) * 2.0
    col = mix(col, lin(1.0, 0.97, 0.82), np.clip(bolt * (1.05 - 0.45 * v), 0, 1))

    # Bubbles frozen in the melt.
    for _ in range(int(WIDTH / 14)):
        x, y = c.rng.uniform(margin, WIDTH - margin), c.rng.uniform(head, base)
        r = c.rng.uniform(0.8, 2.4)
        i0, j0 = int((x - 6) * S), int((y - 6) * S)
        win = (slice(j0, j0 + 12 * S), slice(i0, i0 + 12 * S))
        dist = np.hypot(c.x[win] - x, c.y[win] - y)
        ring = np.exp(-((dist - r) / 0.6) ** 2)
        side = ((c.x[win] - x) + (c.y[win] - y)) / (r * 1.4)
        col[win] *= (1 + ring * np.clip(side, -0.6, 0.9))[..., None]

    # Wet shine, a cool reflection on the shaded side, and a dark skin at the outline.
    rz = 2 * nz * nz - 1
    spec = np.clip(2 * nz * nx * SUN[0] + 2 * nz * ny * SUN[1] + rz * SUN[2], 0, 1)
    col = col + (spec ** 28 * 1.1 * (1 - 0.5 * v))[..., None] * np.array((1.0, 0.93, 0.78), np.float32)
    cool = np.clip(nx * 0.7 + ny * 0.7, 0, 1) ** 2
    col = col + cool[..., None] * np.array((0.10, 0.07, 0.30), np.float32)
    skin = np.exp(-((d + 0.6) / 1.7) ** 2)
    col = mix(col, lin(0.22, 0.07, 0.02), skin * 0.85)
    rim = np.exp(-((d + 3.6) / 1.1) ** 2) * np.clip(facing * 1.6 + 0.15, 0, 1)
    col = col + rim[..., None] * np.array((1.0, 0.90, 0.60), np.float32) * 0.8
    c.over(col.astype(np.float32), c.cover(d))

    # -- sand crusted round the feet --
    lumps = c.noise(cap * 0.55, 2) * cap * 0.050 + c.noise(cap * 0.12, 2) * cap * 0.018
    lo, hi = glyphs[0][2], glyphs[-1][3]
    ends = smooth(lo - cap * 0.45, lo + cap * 0.25, c.x) * smooth(hi + cap * 0.45, hi - cap * 0.25, c.x)
    # Higher against the letters, low in the gaps between them.
    feet = body[int((base - 3) * S)].astype(np.float32)[None, :]
    k = int(cap * 0.42) * S
    feet = np.convolve(np.pad(feet[0], k, mode="constant"), np.hanning(2 * k + 1) / np.hanning(2 * k + 1).sum(), "valid")
    rise_ = (cap * (0.045 + 0.060 * feet[None, :]) + lumps * 1.3) * ends
    crest = base + cap * 0.012 - rise_
    floor = base + cap * 0.012 + (cap * 0.065 + lumps * 0.5) * ends
    sand_d = np.maximum(crest - c.y, c.y - floor).astype(np.float32)
    sand_d = np.where(ends > 0.01, sand_d, 20.0).astype(np.float32)
    grain = c.noise(1.1) * 0.7 + c.noise(2.6) * 0.5
    t = np.clip(-sand_d / (cap * 0.09), 0, 1)
    ripple = np.sin((c.y - crest) / (cap * 0.022) * 3.0 + c.noise(cap * 0.4, 2) * 5)
    h = blur((np.sqrt(t) * cap * 0.06).astype(np.float32), 1.5 * S) + grain * 0.8 + c.noise(cap * 0.09, 3) * 2.0 + ripple * 0.25
    nx, ny, nz = c.normals(h.astype(np.float32))
    lam = np.clip(nx * SUN[0] + ny * SUN[1] + nz * SUN[2], 0, 1)
    sand = lin(0.76, 0.55, 0.32) * (0.10 + 0.90 * lam)[..., None] * np.clip(0.95 + grain * 0.45, 0.4, 1.6)[..., None]
    # The letters light the sand from above.
    sand = sand + (np.exp(-((c.y - crest) / (cap * 0.035)) ** 2) * feet[None, :])[..., None] * lin(1.0, 0.55, 0.10) * 0.55
    c.shadow(sand_d, dist=5, soft=3, strength=0.5)
    c.over(sand.astype(np.float32), c.cover(sand_d + grain * 0.6))
    # Loose grains fallen round the feet.
    spray = np.exp(-np.clip(sand_d, 0, None) / (cap * 0.05)) * smooth(base - cap * 0.02, base + cap * 0.05, c.y)
    loose = 0.6 * smooth(0.60, 0.80, c.noise(1.8) + spray * 0.55 - 0.3) * (spray > 0.08) * ends
    c.over(np.broadcast_to(lin(0.78, 0.56, 0.30), c.rgb.shape), loose * spray)

    # Crop to what is visible and bring the width to exactly WIDTH.
    # A clear border of 12 px and more stays round every branch and its glow.
    seen = c.a > 0.02
    ys, xs_ = np.where(seen.any(1))[0], np.where(seen.any(0))[0]
    assert ys[0] > 0 and xs_[0] > 0 and ys[-1] < c.H - 1 and xs_[-1] < c.W - 1, "the art runs off the canvas"
    border = int(np.ceil(15 * (xs_[-1] + 1 - xs_[0]) / (WIDTH * span - 30)))
    box = (ys[0] - border, ys[-1] + 1 + border, xs_[0] - border, xs_[-1] + 1 + border)
    pad = max(0, -box[0], -box[2], box[1] - c.H, box[3] - c.W)
    cut = (slice(box[0] + pad, box[1] + pad), slice(box[2] + pad, box[3] + pad))
    rgb, a = np.pad(c.rgb, ((pad, pad), (pad, pad), (0, 0)))[cut], np.pad(c.a, pad)[cut]
    # The wide warm halo runs out to nothing inside that border.
    yy, xx = np.ogrid[:a.shape[0], :a.shape[1]]
    edge = np.minimum(np.minimum(yy, a.shape[0] - 1 - yy), np.minimum(xx, a.shape[1] - 1 - xx))
    fade = smooth(0, border, edge).astype(np.float32)
    rgb, a = rgb * fade[..., None], a * fade
    out_w = int(WIDTH * span)
    out_h = int(round(a.shape[0] * out_w / a.shape[1]))

    def resize(x):
        return np.asarray(Image.fromarray(x.astype(np.float32), "F").resize((out_w, out_h), Image.BOX))

    rgb = np.dstack([resize(np.clip(rgb[..., i], 0, None)) for i in range(3)])
    a = resize(a)
    save(to_image(rgb, a), name, step=4)


if __name__ == "__main__":
    which = sys.argv[1:] or ["ru", "en"]
    if "ru" in which:
        title("СУХОЙ ФРОНТ", "title_ru.png", 0.055, 7)
    if "en" in which:
        title("DRYLINE", "title_en.png", 0.22, 8, reach=0.7, span=0.78)
