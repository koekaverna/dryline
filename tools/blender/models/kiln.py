"""Refinery: banded round furnace with a glowing crown, a glass channel to a casting basin, Gleaner dock in front."""
import math

from kit import V, X, Y, Z
from works import block, crate, deck, flood, foundation, hazard, ladder, pipe, tank, window

C = V((-0.72, 0.08, 0))
from works import anchors, cabinet, door, roof_unit, valve


def around(deg, r, z):
    return C + V((math.cos(math.radians(deg)) * r, math.sin(math.radians(deg)) * r, z))


def build(m):
    b = m.root
    foundation(b, 1.47, 0.97, 0.08, seed=3)
    deck(b, -1.36, 1.36, -0.86, 0.86, 0.08)

    b.lathe([(0.66, 0.14), (0.66, 0.24), (0.6, 0.3), (0.6, 0.66), (0.52, 0.82), (0.36, 0.93), (0.3, 0.93),
             (0.3, 1.0), (0.24, 1.0), (0.22, 0.9), (0, 0.9)], C, "paint_primary", seg=28, bevel=0.012)
    for z, r, mat in ((0.33, 0.625, "metal_dark"), (0.5, 0.615, "paint_accent"), (0.66, 0.625, "metal_dark")):
        b.lathe([(r - 0.03, -0.028), (r, -0.02), (r, 0.02), (r - 0.03, 0.028)], C + Z * z, mat, seg=28)
    b.lathe([(0.22, 0), (0.12, 0.03), (0, 0.04)], C + Z * 0.9, "glass_glow", seg=28)
    m.empty("exhaust_2", C + Z * 1.05)
    for i in range(10):
        a = i * 36 + 18
        d = V((math.cos(math.radians(a)), math.sin(math.radians(a)), 0))
        b.cyl(around(a, 0.64, 0.14), around(a, 0.61, 0.66), 0.028, "metal_dark", seg=8)
        b.cyl(around(a, 0.61, 0.66), around(a, 0.37, 0.95), 0.02, "metal_dark", seg=8)
        if i % 2 == 0:
            # Peep slits into the melt.
            at = around(a + 18, 0.603, 0.41)
            b.box((0.04, 0.12, 0.085), at, "metal_dark", 0.01, rot=("Z", a + 18))
            b.box((0.04, 0.08, 0.04), at + (at - C - Z * 0.41).normalized() * 0.008, "glass_glow", 0, rot=("Z", a + 18))
    ladder(b, around(-60, 0.66, 0.14), around(-60, 0.62, 0.7), V((0.87, 0.5, 0)))

    for i, (x, y, h) in enumerate(((-1.18, 0.66, 1.45), (-0.92, 0.72, 1.2))):
        b.cyl((x, y, 0.14), (x, y, 0.34), 0.13, "metal_dark", seg=16, bevel=0.02)
        b.cyl((x, y, 0.3), (x, y, h), 0.085, "paint_primary", seg=16)
        for k in (0.45, 0.7, 0.95):
            b.cyl((x, y, h * k), (x, y, h * k + 0.05), 0.098, "paint_accent" if k > 0.9 else "metal_dark", seg=16)
        b.lathe([(0.085, 0), (0.11, 0.1), (0.09, 0.1), (0.07, 0.02)], (x, y, h), "metal_dark", seg=16)
        m.empty(f"exhaust_{i}", (x, y, h + 0.12))
        pipe(b, [(x, y - 0.08, 0.5), (x, 0.45, 0.5), around(130, 0.55, 0.5)], 0.045)

    # Channel from the furnace mouth to the casting basin.
    b.box((0.2, 0.3, 0.26), (-0.11, 0.1, 0.33), "metal_dark", 0.035)
    b.box((0.72, 0.24, 0.07), (0.22, 0.1, 0.225), "metal_dark", 0.015)
    b.box((0.72, 0.13, 0.02), (0.22, 0.1, 0.27), "glass_glow", 0)
    for s in (-1, 1):
        b.box((0.72, 0.045, 0.07), (0.22, 0.1 + s * 0.095, 0.28), "metal_bare", 0.012)
    for x in (0.02, 0.24, 0.46):
        b.box((0.05, 0.3, 0.04), (x, 0.1, 0.32), "paint_accent", 0.01)
    b.box((0.54, 0.54, 0.14), (0.85, 0.1, 0.2), "metal_dark", 0.03)
    for s in (-1, 1):
        b.box((0.54, 0.07, 0.07), (0.85, 0.1 + s * 0.24, 0.3), "paint_primary", 0.018)
        b.box((0.07, 0.42, 0.07), (0.85 + s * 0.24, 0.1, 0.3), "paint_primary", 0.018)
    b.box((0.41, 0.41, 0.02), (0.85, 0.1, 0.285), "glass_glow", 0)
    b.shards((0.9, 0.18, 0.29), (0.12, 0.1), 4, 0.1, seed=4)

    # Storage and control block along the back.
    block(b, 0.42, 1.34, 0.46, 0.84, 0.14, 0.58)
    for x in (0.62, 0.88, 1.14):
        window(b, (x, 0.445, 0.42), -Y, 0.14)
    for x in (0.6, 0.84):
        b.vent((0.18, 0.22), (x, 0.65, 0.585))
    tank(b, (1.18, 0.66, 0.56), 0.11, 0.34, "paint_accent")
    for x in (0.1, 0.3):
        tank(b, (x, 0.66, 0.14), 0.095, 0.56)
    pipe(b, [(0.3, 0.66, 0.66), (0.3, 0.66, 0.76), (-0.35, 0.5, 0.76), around(35, 0.45, 0.76)], 0.032)

    # Dock: ribbed apron, intake grate, unloading arm over it.
    b.hull([(x, y, z) for x in (-0.05, 1.3) for y, z in ((-0.96, 0.02), (-0.96, 0.05), (-0.82, 0.155), (-0.82, 0.02))],
           "metal_dark", 0.01)
    for i in range(9):
        b.box((0.025, 0.12, 0.02), (0.06 + i * 0.145, -0.885, 0.112), "metal_bare", 0, rot=("X", 36))
    b.box((0.66, 0.46, 0.035), (0.62, -0.52, 0.15), "metal_bare", 0.012)
    b.box((0.54, 0.36, 0.01), (0.62, -0.52, 0.17), "rubber", 0)
    for i in range(8):
        b.box((0.022, 0.37, 0.016), (0.385 + i * 0.067, -0.52, 0.178), "metal_dark", 0)
    hazard(b, (0.24, -0.79), (1.0, -0.79), 0.158)
    hazard(b, (0.24, -0.26), (1.0, -0.26), 0.158)
    for x in (0.18, 1.08):
        b.box((0.11, 0.11, 0.62), (x, -0.27, 0.45), "paint_primary", 0.02)
        b.box((0.15, 0.15, 0.08), (x, -0.27, 0.18), "metal_dark", 0.02)
        b.piston((x, -0.33, 0.3), (x, -0.45, 0.72), 0.022)
    b.box((1.04, 0.1, 0.1), (0.63, -0.27, 0.77), "paint_accent", 0.02)
    b.hull([(0.63 + sx * w, y, z) for y, w, z in ((-0.27, 0.16, 0.74), (-0.56, 0.11, 0.7), (-0.27, 0.16, 0.8),
            (-0.56, 0.11, 0.74)) for sx in (-1, 1)], "paint_primary", 0.012)
    b.cyl((0.63, -0.52, 0.71), (0.63, -0.52, 0.55), 0.07, "metal_dark", r2=0.11, seg=12)
    b.tube([(0.7, -0.45, 0.76), (0.9, -0.2, 0.86), (0.95, 0.0, 0.32)], 0.035, "rubber")
    for i, x in enumerate((0.18, 1.08)):
        b.lamp((x, -0.335, 0.72), -Y, 0.03, f"lamp_{i}")

    for x, y, s, a in ((-1.18, -0.68, 0.17, 12), (-1.0, -0.72, 0.13, -20)):
        crate(b, (x, y, 0.14), s, "paint_accent", a)
    b.rail([(-1.34, -0.3, 0.14), (-1.34, -0.84, 0.14), (-0.3, -0.84, 0.14)], 0.11)
    b.rail([(1.34, -0.7, 0.14), (1.34, 0.4, 0.14)], 0.11)
    flood(b, (1.3, -0.8, 0.14), V((-1, 0.6, -0.6)), "lamp_2")
    detail(m, b)


def detail(m, b):
    """Furnace plumbing, service gallery, dock fittings and signage."""
    # Gallery around the furnace with a rail.
    for i in range(14):
        a = 100 + i * 20
        at = around(a, 0.67, 0.6)
        b.box((0.11, 0.21, 0.016), at, "metal_bare", 0.004, rot=("Z", a))
        b.cyl(around(a, 0.6, 0.5), around(a, 0.7, 0.59), 0.012, "metal_dark", seg=6)
    b.rail([around(100 + i * 20, 0.715, 0.605) for i in range(14)], 0.1)
    # Bellows ducts and a valve train on the outer wall.
    for a in (175, 215):
        pipe(b, [around(a, 0.8, 0.14), around(a, 0.8, 0.34), around(a, 0.6, 0.42)], 0.05)
        valve(b, around(a, 0.85, 0.27), around(a, 1.0, 0.27) - around(a, 0.0, 0.27))
    b.hose([around(-20, 0.63, 0.57), around(5, 0.66, 0.55), around(28, 0.65, 0.57), around(50, 0.62, 0.6)], 0.016,
           count=3, gap=(0, 0, 0.042))
    cabinet(b, around(-90, 0.6, 0.44), (0, -1, 0), "hot")
    door(b, (0.55, 0.445, 0.26), (0, -1, 0), 0.15, 0.22)
    door(b, (1.335, 0.62, 0.27), (1, 0, 0), 0.16, 0.23)
    roof_unit(b, (0.62, 0.67, 0.585), 0.17)
    b.rail([(0.48, 0.5, 0.58), (1.04, 0.5, 0.58)], 0.09)
    b.ladder((0.41, 0.6, 0.14), (0.41, 0.6, 0.6), 0.09, (-0.05, 0, 0))
    b.hose([(1.0, 0.45, 0.2), (1.2, 0.3, 0.2), (1.26, 0.05, 0.2), (1.16, -0.12, 0.2)], 0.022, count=2,
           gap=(0.05, 0, 0))
    # Casting basin: tie bolts and drain chutes.
    for s in (-1, 1):
        for x in (0.66, 0.85, 1.04):
            b.cyl((x, 0.1 + s * 0.27, 0.2), (x, 0.1 + s * 0.295, 0.2), 0.02, "metal_bare", seg=8)
    b.shards((0.82, 0.06, 0.29), (0.14, 0.13), 5, 0.13, seed=14)
    b.shards(C + Z * 0.91, (0.09, 0.09), 4, 0.09, seed=15)
    # Signage.
    b.placard("emblem", (0.88, 0.445, 0.27), (0, -1, 0), (0.2, 0.2))
    b.placard("emblem", around(-60, 0.575, 0.76), around(-60, 0.8, 1.2) - C, (0.2, 0.2), "paint_accent")
    b.placard("number", (1.14, 0.445, 0.25), (0, -1, 0), (0.12, 0.12), "paint_trim")
    b.placard("glass", (0.63, -0.325, 0.77), (0, -1, 0), (0.28, 0.065), "paint_trim", bolts=False)
    b.decal("arrow", (0.14, -0.52, 0.1665), Z, (0.16, 0.16), up=-X, under="metal_bare")
    b.decal("no_step", (-0.12, -0.6, 0.1565), Z, (0.28, 0.07), up=Y, under="metal_bare")
    anchors(b, [(x, y) for x in (-1.25, 0.0, 1.25) for y in (-0.42, 0.34)], 0.156)
    for x, y in ((-0.3, -0.72), (-0.46, -0.66)):
        tank(b, (x, y, 0.14), 0.065, 0.22, "paint_trim")
    b.toolbox((-0.75, -0.72, 0.2), (0.2, 0.12, 0.11))
