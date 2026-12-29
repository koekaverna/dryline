"""The frames: panel and button are nine-slices, the card is one picture, stretched whole."""
import numpy as np
from PIL import Image

from lib import Canvas, blur, lin, mix, save, smooth

BRASS = lin(0.75, 0.59, 0.34)
BRASS_HOT = lin(0.94, 0.73, 0.38)
STEEL = lin(0.25, 0.31, 0.40)
PANE = np.array((0.0085, 0.0175, 0.0215), np.float32)
AMBER = np.array((1.0, 0.45, 0.07), np.float32)


def to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(np.float32)


def slice_uniform(img, corner):
    """Makes the stretch ranges exactly uniform by repeating their middle line."""
    a = np.array(img)
    h, w = a.shape[:2]
    a[:, corner:w - corner] = a[:, w // 2:w // 2 + 1]
    return Image.fromarray(a, "RGBA")


def slice_uniform_both(img, corner):
    a = np.array(slice_uniform(img, corner))
    h = a.shape[0]
    a[corner:h - corner] = a[h // 2:h // 2 + 1]
    return Image.fromarray(a, "RGBA")


def corner_mask(c, inner, outer):
    """1 in the four corner squares, fading to 0 before the stretch ranges."""
    dx = np.minimum(c.x, c.w - c.x)
    dy = np.minimum(c.y, c.h - c.y)
    return smooth(outer, inner, dx) * smooth(outer, inner, dy)


def fulgurite(c, start, angle, length, width, depth=0):
    """A jagged branching filament as a list of (points, width)."""
    pts = [start]
    out = []
    x, y = start
    n = 6
    for i in range(n):
        a = angle + c.rng.normal(0, 0.55)
        x, y = x + np.cos(a) * length / n, y + np.sin(a) * length / n
        pts.append((x, y))
        if depth < 1 and i in (1, 3):
            out += fulgurite(c, (x, y), angle + (0.9 if i == 1 else -0.9), length * 0.45, width * 0.6, depth + 1)
    out.append((pts, width))
    return out


def etched(c, branches, colour, strength):
    d = None
    for pts, w in branches:
        s = c.line(pts, w, taper=w * 0.25)
        d = s if d is None else np.minimum(d, s)
    c.add(colour, blur(c.cover(d), 1.4 * c.s) * strength * 0.9 + c.cover(d) * strength)


def panel():
    c = Canvas(192, 192, s=4, seed=5)
    W = 192
    mask = corner_mask(c, 34, 47)
    outer = c.box(1, 1, W - 1, W - 1, r=7)
    inner = c.box(13, 13, W - 13, W - 13, r=4)
    # The smoked pane: flat, a little darker under the rim.
    dist = np.maximum(-inner, 0)
    shade = 1 - 0.62 * np.exp(-dist / 5.0)
    shade *= 1 - 0.30 * np.exp(-np.maximum(c.y - 13, 0) / 7.0)
    pane = np.broadcast_to(PANE, c.rgb.shape) * shade[..., None]
    pane = pane * (1 + 0.16 * c.noise(9, 3) * mask)[..., None]
    c.over(pane, c.cover(c.box(8, 8, W - 8, W - 8, r=4)) * 0.945)
    # A thin line of light along the lower and right edges of the glass.
    catch = np.exp(-((inner + 3.2) / 0.55) ** 2)
    low = smooth(30, 0, np.minimum(W - 13 - c.y, W - 13 - c.x))
    c.add(np.array((0.10, 0.17, 0.17), np.float32), catch * (0.12 + 0.5 * low) * (inner < 0))
    for corner, angle in (((17, 17), 0.75), ((175, 175), 0.75 + np.pi)):
        etched(c, fulgurite(c, corner, angle, 25, 1.05), np.array((0.03, 0.20, 0.19), np.float32), 0.55)

    # Outer steel case, the brass rim, an inner steel lip.
    ring = np.maximum(outer, -c.box(8, 8, W - 8, W - 8, r=4))
    c.shadow(np.maximum(c.box(0, 0, W, W), -inner), dist=4, soft=2.2, strength=0.55)
    c.metal(ring, STEEL * 1.25, bevel=2.2, rough=0.4, wear=0.7, sand=0.5, mask=mask)
    brass = np.maximum(c.box(3.5, 3.5, W - 3.5, W - 3.5, r=5), -c.box(10, 10, W - 10, W - 10, r=3.5))
    c.metal(brass, np.clip(BRASS * 1.45, 0, 1), bevel=2.8, height=2.5, rough=0.34, wear=0.75, tarnish=0.35, sand=0.45, mask=mask)
    lip = np.maximum(c.box(10, 10, W - 10, W - 10, r=4), -inner)
    c.metal(lip, STEEL * 0.8, bevel=1.2, rough=0.3, wear=0.4, mask=mask)

    # Corner fittings: a blued-steel angle with a brass screw.
    for fx, fy in ((0, 0), (1, 0), (0, 1), (1, 1)):
        def p(x, y):
            return (W - x if fx else x, W - y if fy else y)
        plate = c.poly([p(1.5, 6), p(6, 1.5), p(37, 1.5), p(39, 6), p(35, 14), p(22, 15.5), p(15.5, 22),
                        p(14, 35), p(6, 39), p(1.5, 37)])
        c.shadow(plate, dist=2.6, soft=1.6, strength=0.6)
        c.metal(plate, STEEL * 1.7, bevel=2.6, height=2.2, rough=0.34, wear=0.9, tarnish=0.35, sand=0.55, mask=mask)
        c.metal(np.maximum(plate + 3.0, -(plate + 5.0)), np.clip(BRASS * 1.4, 0, 1), bevel=0.9, rough=0.3, wear=0.3, mask=mask)
        sx, sy = p(11.5, 11.5)
        c.screw(sx, sy, 5.6, np.clip(BRASS * 1.45, 0, 1), angle=0.5 + fx * 1.1 + fy * 2.0, mask=mask)
        for q in (p(30, 7.5), p(7.5, 30)):
            c.screw(*q, 2.8, BRASS * 0.85, angle=1.2 + fx, mask=mask)
        c.sand(plate, mask * (1.15 if fy else 0.5) * smooth(7, 11, np.minimum(np.minimum(c.x, W - c.x), np.minimum(c.y, W - c.y))))
    save(slice_uniform_both(c.image(), 48), "panel.png")


def button(state):
    w, h = 144, 96
    c = Canvas(w, h, s=4, seed=9)
    mask = corner_mask(c, 20, 27.5)
    hover, on = state == "hover", state == "on"
    outer = c.box(1, 1, w - 1, h - 1, chamfer=13, r=3)
    face = c.box(12, 12, w - 12, h - 12, chamfer=8, r=2)
    brass = BRASS_HOT if hover or on else BRASS * 0.82
    c.metal(outer, STEEL * (1.2 if hover else 0.9), bevel=2.4, rough=0.4, wear=0.6, sand=0.4, mask=mask)
    ring = np.maximum(c.box(3.2, 3.2, w - 3.2, h - 3.2, chamfer=11.5, r=2.5), -face)
    c.metal(ring, brass, bevel=3.6, height=3.2, rough=0.32, wear=0.7, tarnish=0.25 if on else 0.5,
            sand=0.3, mask=mask)

    # The key face: smoked glass, slightly domed from top to bottom.
    v = np.clip((c.y - 12) / (h - 24), 0, 1)
    top = np.array((0.026, 0.048, 0.056), np.float32)
    bot = np.array((0.007, 0.015, 0.019), np.float32)
    if hover:
        top, bot = np.array((0.085, 0.060, 0.030), np.float32), np.array((0.028, 0.019, 0.012), np.float32)
    if on:
        top, bot = np.array((0.050, 0.026, 0.008), np.float32), np.array((0.092, 0.040, 0.007), np.float32)
    col = mix(np.broadcast_to(top, c.rgb.shape), bot, smooth(0.0, 1.0, v))
    dist = np.maximum(-face, 0)
    col = col * (1 - 0.55 * np.exp(-dist / 3.0))[..., None]
    col = col * (1 + 0.14 * c.noise(6, 3) * mask)[..., None]
    c.over(col, c.cover(face) * 0.96)
    gloss = np.exp(-((c.y - 16.5) / 3.0) ** 2) * smooth(-2, -6, face)
    c.add(np.array((0.030, 0.042, 0.044), np.float32), gloss * (1.0 if not on else 0.5))
    if hover:
        c.add(AMBER * 0.10, np.exp(-((c.y - (h - 17)) / 5.0) ** 2) * (face < -1))
        c.add(AMBER * 0.10, np.exp(-((face + 1.0) / 1.2) ** 2))
    if on:
        # The rim itself glows like a filament behind amber glass.
        core = np.exp(-((face - 2.6) / 1.9) ** 2)
        c.add(AMBER * 1.0, core * 0.95)
        c.add(np.array((1.0, 0.82, 0.45), np.float32), np.exp(-((face - 2.6) / 0.8) ** 2) * 0.55)
        c.add(AMBER * 0.30, np.exp(-((face - 2.6) / 6.0) ** 2))
    lip = np.exp(-((face + 0.2) / 0.8) ** 2)
    c.over(np.broadcast_to(np.array((0.004, 0.004, 0.005), np.float32), c.rgb.shape), lip * (0.35 if on else 0.8))
    for x in (9.6, w - 9.6):
        for y in (9.6, h - 9.6):
            c.screw(x, y, 3.3, brass, angle=0.4 + x * 0.3 + y * 0.11, mask=mask)
    save(slice_uniform(c.image(), 28), "button.png" if state == "" else f"button_{state}.png")


def card(state):
    W = 256
    c = Canvas(W, W, s=4, seed=13)
    mask = 1.0
    hover, on = state == "hover", state == "on"
    outer = c.box(1, 1, W - 1, W - 1, r=9)
    niche = c.box(17, 17, W - 17, W - 17, r=5)

    # The picture window: a dusk sky over sand, the last light hanging in the dust.
    stops = [(17, (0.115, 0.135, 0.195)), (62, (0.180, 0.170, 0.205)), (104, (0.330, 0.245, 0.200)),
             (134, (0.500, 0.355, 0.215)), (144, (0.455, 0.315, 0.190)), (159, (0.330, 0.228, 0.140)),
             (184, (0.225, 0.158, 0.104))]
    wall = np.stack([np.interp(c.y, [p for p, _ in stops], [col[i] for _, col in stops])
                     for i in range(3)], axis=-1)
    wall = to_linear(wall)
    # Far dunes, soft in the haze.
    far = 137 + 5.0 * np.sin(c.x / 37.0 + 1.2) + 2.5 * np.sin(c.x / 15.0)
    near = 157 + 6.0 * np.sin(c.x / 52.0 + 3.6) + 2.0 * np.sin(c.x / 19.0 + 1.0)
    wall = wall * (1 - 0.24 * smooth(-1.5, 2.5, c.y - far) * smooth(26, 2, c.y - far))[..., None]
    wall = wall * (1 - 0.26 * smooth(-1.2, 1.8, c.y - near))[..., None]
    # The lamp behind the machine.
    r = np.hypot((c.x - 128) / 112.0, (c.y - 120) / 72.0)
    glow = np.clip(1 - r * r, 0, 1) ** 2
    warm = np.array((0.040, 0.022, 0.006), np.float32)
    if hover:
        warm = np.array((0.120, 0.066, 0.018), np.float32)
    if on:
        warm = np.array((0.160, 0.076, 0.010), np.float32)
    wall = wall + warm * glow[..., None]
    if hover:
        wall = wall * 1.10
    # Vignette, and shade thrown by the upper and left walls of the recess.
    vig = np.hypot((c.x - 128) / 128.0, (c.y - 102) / 110.0)
    wall = wall * (1 - 0.50 * smooth(0.45, 1.25, vig))[..., None]
    wall = wall * (1 - 0.35 * np.exp(-np.maximum(c.y - 17, 0) / 9.0))[..., None]
    wall = wall * (1 - 0.28 * np.exp(-np.maximum(c.x - 17, 0) / 8.0))[..., None]
    wall = wall * (1 + 0.07 * c.noise(9, 3) + 0.03 * c.noise(2.2))[..., None]
    c.over(wall.astype(np.float32), c.cover(c.box(12, 12, W - 12, W - 12, r=6)) * 0.97)

    # The strip for name and price, under the line the portraits stand on.
    strip = np.maximum(niche, 184 - c.y)
    col = np.broadcast_to(np.array((0.0060, 0.0105, 0.0135), np.float32), c.rgb.shape)
    if on:
        col = np.broadcast_to(np.array((0.026, 0.014, 0.004), np.float32), c.rgb.shape)
    c.over(col, c.cover(strip) * 0.94)
    ledge = np.maximum(niche, np.abs(c.y - 184) - 1.3)
    c.metal(ledge, BRASS * (1.0 if hover or on else 0.7), bevel=1.3, rough=0.35, wear=0.3, mask=mask)
    c.shadow(np.maximum(c.box(0, 0, W, W), -niche), dist=6, soft=3, strength=0.65)

    brass = BRASS_HOT if hover or on else BRASS * 0.85
    ring = np.maximum(outer, -c.box(12, 12, W - 12, W - 12, r=6))
    c.metal(ring, STEEL * (1.25 if hover else 1.0), bevel=3.0, rough=0.38, wear=0.75, sand=0.55, mask=mask)
    moulding = np.maximum(c.box(8.5, 8.5, W - 8.5, W - 8.5, r=7), -niche)
    groove = -np.exp(-((moulding + 4.2) / 0.7) ** 2) * 1.0
    c.metal(moulding, brass, bevel=4.2, height=3.6, rough=0.32, wear=0.7, tarnish=0.25 if on else 0.5,
            sand=0.4, extra=groove, mask=mask)
    if on:
        c.add(AMBER, np.exp(-((niche - 3.5) / 2.6) ** 2) * 0.9)
        c.add(np.array((1.0, 0.82, 0.45), np.float32), np.exp(-((niche - 3.0) / 1.0) ** 2) * 0.5)
        c.add(AMBER * 0.10, np.exp(-((niche + 1.0) / 6.0) ** 2))
    if hover:
        c.add(AMBER * 0.16, np.exp(-((niche + 0.5) / 2.0) ** 2))

    for fx, fy in ((0, 0), (1, 0), (0, 1), (1, 1)):
        def p(x, y):
            return (W - x if fx else x, W - y if fy else y)
        plate = c.poly([p(2, 8), p(8, 2), p(33, 2), p(36, 7), p(30, 14), p(20, 16), p(16, 20), p(14, 30),
                        p(7, 36), p(2, 33)])
        c.shadow(plate, dist=3, soft=1.8, strength=0.6)
        c.metal(plate, STEEL * 1.1, bevel=3.0, height=2.6, rough=0.34, wear=0.9, tarnish=0.35, sand=0.5, mask=mask)
        c.screw(*p(11.5, 11.5), 5.2, brass, angle=0.5 + fx * 1.1 + fy * 2.0, mask=mask)
        c.sand(plate, mask * (1.15 if fy else 0.45) * smooth(9, 14, np.minimum(np.minimum(c.x, W - c.x), np.minimum(c.y, W - c.y))))
    name = "card.png" if state == "" else f"card_{state}.png"
    save(c.image(), name, step=3)


if __name__ == "__main__":
    panel()
    for s in ("", "hover", "on"):
        button(s)
        card(s)
