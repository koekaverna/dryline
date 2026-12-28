"""Fixtures shared by the structures."""
import math
import random

from kit import V, X, Y, Z


def foundation(p, hx, hy, h=0.08, seed=1):
    """Levelled bedrock pad with cut corners and broken rock around the rim."""
    c = min(hx, hy) * 0.28
    ring = [(hx - c, hy), (-hx + c, hy), (-hx, hy - c), (-hx, -hy + c), (-hx + c, -hy), (hx - c, -hy),
            (hx, -hy + c), (hx, hy - c)]
    p.hull([(x, y, 0) for x, y in ring] + [(x * 0.95, y * 0.95, h) for x, y in ring], "stone", 0.025)
    rng = random.Random(seed)
    for i, (a, b) in enumerate(zip(ring, ring[1:] + ring[:1])):
        a, b = V((*a, 0)), V((*b, 0))
        for _ in range(max(1, int((b - a).length * 3.5))):
            q = a.lerp(b, rng.random()) * 0.965
            s = rng.uniform(0.04, 0.085)
            p.hull([q + V((rng.uniform(-s, s), rng.uniform(-s, s), rng.uniform(0, s * 1.5))) for _ in range(9)],
                   "stone", 0)


def deck(p, x0, x1, y0, y1, z, t=0.06, tiles=0.42):
    """Floor of individually seamed metal plates on a dark frame."""
    p.box((x1 - x0, y1 - y0, t), ((x0 + x1) / 2, (y0 + y1) / 2, z + t / 2), "metal_dark", 0.02)
    nx, ny = max(1, round((x1 - x0) / tiles)), max(1, round((y1 - y0) / tiles))
    dx, dy = (x1 - x0) / nx, (y1 - y0) / ny
    for i in range(nx):
        for j in range(ny):
            at = (x0 + dx * (i + 0.5), y0 + dy * (j + 0.5), z + t + 0.004)
            worn = (i * 3 + j * 5) % 7 == 0
            p.plate((dx - 0.035, dy - 0.035), at, "metal_bare", thick=0.012, shade=0.62 if worn else 0.42)


def block(p, x0, x1, y0, y1, z0, z1, mat="paint_primary", slope=0.06, ribs=True):
    """Armoured building volume: chamfered roofline, buttress ribs, roof cap."""
    p.hull([(x, y, z) for x, y in ((x0, y0), (x1, y0), (x1, y1), (x0, y1)) for z in (z0, z1 - slope)]
           + [(x, y, z1) for x, y in ((x0 + slope, y0 + slope), (x1 - slope, y0 + slope),
                                      (x1 - slope, y1 - slope), (x0 + slope, y1 - slope))], mat, 0.022)
    if ribs:
        for axis, lo, hi, faces in ((0, x0, x1, (y0, y1)), (1, y0, y1, (x0, x1))):
            n = max(2, round((hi - lo) / 0.28) + 1)
            for i in range(n):
                t = lo + 0.05 + (hi - lo - 0.1) * i / (n - 1)
                for face in faces:
                    out = -0.018 if face == faces[0] else 0.018
                    size = (0.035, 0.036, (z1 - z0) * 0.8) if axis == 0 else (0.036, 0.035, (z1 - z0) * 0.8)
                    at = (t, face + out * 0.6, z0 + (z1 - z0) * 0.4) if axis == 0 else (face + out * 0.6, t, z0 + (z1 - z0) * 0.4)
                    p.box(size, at, "metal_dark", 0.008)


def window(p, at, facing, w=0.14, h=0.06, mat="lamp"):
    """Lit slit; `facing` is -Y, +Y, -X or +X."""
    at, d = V(at), V(facing)
    size = (w + 0.03, 0.02, h + 0.03) if d.y else (0.02, w + 0.03, h + 0.03)
    inner = (w, 0.02, h) if d.y else (0.02, w, h)
    p.box(size, at, "metal_dark", 0.006)
    p.box(inner, at + d * 0.006, mat, 0)
    p.box((w + 0.05, 0.05, 0.015) if d.y else (0.05, w + 0.05, 0.015), at + d * 0.02 + Z * (h / 2 + 0.028), "metal_bare", 0.004)


def pipe(p, points, r, mat="metal_bare", flanges=True):
    """Straight runs with collars at every joint."""
    pts = [V(q) for q in points]
    for a, b in zip(pts, pts[1:]):
        p.cyl(a, b, r, mat, seg=12)
        if flanges:
            d = (b - a).normalized()
            for q in (a + d * r * 1.4, b - d * r * 1.4):
                p.cyl(q - d * r * 0.25, q + d * r * 0.25, r * 1.35, "metal_dark", seg=12)
    for q in pts[1:-1]:
        p.lathe([(0, -r * 1.15), (r * 0.8, -r * 0.8), (r * 1.15, 0), (r * 0.8, r * 0.8), (0, r * 1.15)], q, mat, seg=10)


def tank(p, at, r, h, mat="paint_primary"):
    """Upright pressure vessel with hoops and a domed cap."""
    at = V(at)
    p.lathe([(r * 0.8, 0), (r, h * 0.08), (r, h * 0.82), (r * 0.75, h * 0.94), (r * 0.25, h), (0, h)], at, mat, seg=20)
    for k in (0.2, 0.45, 0.72):
        p.cyl(at + Z * (h * k - 0.012), at + Z * (h * k + 0.012), r * 1.05, "metal_dark", seg=20)
    p.cyl(at + Z * h, at + Z * (h + 0.04), r * 0.22, "metal_bare", seg=10)


def crate(p, at, size=0.14, mat="paint_accent", angle=0):
    at = V(at)
    p.box((size, size, size * 0.8), at + Z * size * 0.4, mat, 0.012, rot=("Z", angle))
    p.box((size * 1.05, size * 0.16, size * 0.84), at + Z * size * 0.4, "metal_dark", 0.006, rot=("Z", angle))


def ladder(p, a, b, side, w=0.07):
    a, b, side = V(a), V(b), V(side).normalized() * w / 2
    for s in (-1, 1):
        p.cyl(a + side * s, b + side * s, 0.009, "metal_bare", seg=5, bevel=0)
    n = int((b - a).length / 0.06)
    for i in range(1, n):
        q = a.lerp(b, i / n)
        p.cyl(q - side, q + side, 0.006, "metal_bare", seg=4, bevel=0)


def lattice(p, at, base, top, height, sides=3, bays=5, r=0.024, mat="paint_primary"):
    """Braced mast from radius `base` to radius `top`."""
    at = V(at)

    def corner(i, k):
        radius = base + (top - base) * k / bays
        a = math.tau * i / sides + 0.4
        return at + V((math.cos(a) * radius, math.sin(a) * radius, height * k / bays))

    for i in range(sides):
        p.cyl(corner(i, 0), corner(i, bays), r, mat, r2=r * 0.7, seg=8)
        for k in range(bays):
            p.cyl(corner(i, k), corner(i + 1, k + 1), r * 0.4, "metal_bare", seg=5, bevel=0)
            p.cyl(corner(i + 1, k), corner(i, k + 1), r * 0.4, "metal_bare", seg=5, bevel=0)
            p.cyl(corner(i, k + 1), corner(i + 1, k + 1), r * 0.55, "metal_dark", seg=6, bevel=0)


def flood(p, at, facing, name=None):
    """Floodlight on a short post."""
    at = V(at)
    p.cyl(at, at + Z * 0.14, 0.012, "metal_dark", seg=8)
    p.box((0.06, 0.06, 0.02), at + Z * 0.01, "metal_bare", 0.005)
    p.lamp(at + Z * 0.16, facing, 0.032, name)


def hazard(p, a, b, z, n=9):
    """Alternating accent and dark bars marking an edge."""
    a, b = V((*a, z)), V((*b, z))
    d = b - a
    horizontal = abs(d.x) > abs(d.y)
    step = d.length / n
    for i in range(n):
        size = (step * 0.92, 0.06, 0.014) if horizontal else (0.06, step * 0.92, 0.014)
        p.box(size, a + d * ((i + 0.5) / n), "paint_accent" if i % 2 else "metal_dark", 0)


def door(p, at, facing, w=0.16, h=0.26):
    """Hatch door in a wall: frame, leaf, hinges, handle and a sill step."""
    at, n = V(at), V(facing)
    side = Z.cross(n)
    yaw = ("Z", math.degrees(math.atan2(n.y, n.x)))
    p.box((0.03, w + 0.045, h + 0.045), at, "metal_dark", 0.008, yaw)
    p.box((0.03, w, h), at + n * 0.012, "paint_trim", 0.008, yaw)
    for z in (-0.32, 0.32):
        c = at + side * (w / 2) + n * 0.03 + Z * h * z
        p.cyl(c - Z * 0.025, c + Z * 0.025, 0.011, "metal_bare", seg=8, bevel=0)
    p.handle(at + n * 0.027 - side * w * 0.3 - Z * 0.03, at + n * 0.027 - side * w * 0.3 + Z * 0.05, n * 0.022)
    p.box((0.09, w + 0.06, 0.016), at + n * 0.045 - Z * (h / 2 + 0.02), "metal_bare", 0.004, yaw)


def cabinet(p, at, facing, cell="voltage"):
    """Wall junction box with a warning label and conduits running down."""
    at, n = V(at), V(facing)
    side = Z.cross(n)
    yaw = ("Z", math.degrees(math.atan2(n.y, n.x)))
    p.box((0.07, 0.17, 0.13), at + n * 0.03, "paint_trim", 0.012, yaw)
    p.decal(cell, at + n * 0.0665 + Z * 0.025, n, (0.14, 0.035), under="paint_trim")
    for k in (-0.05, 0.0, 0.05):
        c = at + side * k + n * 0.04
        p.tube([c - Z * 0.06, c - Z * 0.14, c - Z * 0.17 - n * 0.04], 0.009, "rubber", seg=5)


def roof_unit(p, at, size=0.22):
    """Cooler on a roof: casing, fan under a guard, side louvres."""
    at = V(at)
    p.box((size, size, size * 0.4), at + Z * size * 0.2, "paint_trim", 0.014)
    top = at + Z * size * 0.4
    p.cyl(top, top + Z * 0.015, size * 0.38, "metal_dark", seg=20)
    p.cyl(top + Z * 0.014, top + Z * 0.019, size * 0.32, "rubber", seg=20, bevel=0)
    if p.hi:
        for i in range(5):
            a = math.tau * i / 5
            p.box((size * 0.28, size * 0.07, 0.004),
                  top + V((math.cos(a) * size * 0.15, math.sin(a) * size * 0.15, 0.022)), "metal_bare", 0,
                  rot=("Z", math.degrees(a) + 25))
        for k in (-0.2, 0.0, 0.2):
            p.box((size * 0.76, 0.008, 0.008), top + V((0, size * k, 0.034)), "metal_dark", 0)
        for k in range(3):
            p.box((size * 0.7, 0.008, 0.012), at + V((0, -size / 2 - 0.002, size * (0.1 + 0.09 * k))), "rubber", 0)
    p.cyl(top + Z * 0.015, top + Z * 0.04, size * 0.07, "metal_bare", seg=10)


def valve(p, at, axis, r=0.055):
    """Handwheel on a stem."""
    at, d = V(at), V(axis).normalized()
    a = d.orthogonal().normalized()
    b = d.cross(a)
    c = at + d * 0.05
    p.cyl(at, c, 0.014, "metal_bare", seg=8)
    p.tube([c + (a * math.cos(t) + b * math.sin(t)) * r for t in (math.tau * i / 10 for i in range(11))], 0.009,
           "paint_accent", seg=5, smooth=1)
    for k in range(3):
        t = math.tau * k / 3
        p.cyl(c, c + (a * math.cos(t) + b * math.sin(t)) * r, 0.006, "paint_accent", seg=5, bevel=0)


def anchors(p, points, z):
    """Heavy anchor bolts on washers."""
    for x, y in points:
        p.cyl((x, y, z), (x, y, z + 0.015), 0.04, "metal_dark", seg=8)
        p.cyl((x, y, z + 0.015), (x, y, z + 0.045), 0.018, "metal_bare", seg=6)
