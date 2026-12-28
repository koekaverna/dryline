"""Radar: a slender four-leg mast carrying a slotted trough reflector that turns above the sensor hut."""
import math

from kit import V, X, Y, Z
from works import block, deck, flood, foundation, ladder, lattice, pipe, window
from works import anchors, cabinet, door, roof_unit, valve


def build(m):
    b = m.root
    foundation(b, 0.97, 0.97, 0.08, seed=5)
    deck(b, -0.8, 0.8, -0.8, 0.8, 0.08)
    lattice(b, (0, 0, 0.14), 0.56, 0.14, 1.75, sides=4, bays=6, r=0.035)
    for i in range(4):
        a = math.tau * i / 4 + 0.4
        d = V((math.cos(a), math.sin(a), 0))
        b.cyl(d * 0.56 + Z * 0.13, d * 0.56 + Z * 0.24, 0.085, "metal_dark", r2=0.06, seg=10, bevel=0.012)
        for k in range(3):
            t = math.tau * k / 3
            b.bolt(d * 0.56 + V((math.cos(t) * 0.06, math.sin(t) * 0.06, 0.2)), Z, 0.014)
    b.cyl((0, 0, 0.14), (0, 0, 1.95), 0.045, "metal_bare", seg=12)
    for z, r in ((1.02, 0.36), (1.87, 0.24)):
        b.cyl((0, 0, z), (0, 0, z + 0.035), r, "metal_dark", seg=8, bevel=0.01)
        b.rail([(r * math.cos(t), r * math.sin(t), z + 0.035) for t in (math.tau * i / 8 for i in range(9))], 0.11)
    # Fixed panel arrays on the lower platform.
    for a in (20, 140, 260):
        d = V((math.cos(math.radians(a)), math.sin(math.radians(a)), 0))
        b.cyl(Z * 1.12, d * 0.36 + Z * 1.12, 0.014, "metal_bare", seg=6)
        b.box((0.045, 0.17, 0.27), d * 0.39 + Z * 1.14, "paint_accent", 0.015, rot=("Z", a))
        b.box((0.02, 0.12, 0.21), d * 0.415 + Z * 1.14, "paint_primary", 0.006, rot=("Z", a))
    ladder(b, (0.34, 0.14, 0.14), (0.17, 0.07, 1.02), Y)

    block(b, -0.3, 0.3, -0.28, 0.28, 0.14, 0.52)
    for x in (-0.14, 0.14):
        window(b, (x, -0.297, 0.38), -Y, 0.15, 0.06, "glass_glow")
    window(b, (0.318, 0, 0.36), X, 0.2)
    b.vent((0.22, 0.22), (-0.08, 0.02, 0.525))
    block(b, -0.74, -0.44, 0.4, 0.72, 0.14, 0.4, "paint_accent", 0.05)
    block(b, 0.46, 0.72, -0.7, -0.46, 0.14, 0.32)
    pipe(b, [(-0.46, 0.56, 0.24), (-0.18, 0.56, 0.24), (-0.18, 0.28, 0.24)], 0.03)
    b.tube([(0.5, -0.5, 0.3), (0.38, -0.3, 0.2), (0.28, -0.2, 0.3)], 0.022, "rubber")
    for x, y, h in ((0.66, 0.66, 0.75), (0.5, 0.7, 0.5), (-0.68, -0.68, 0.6)):
        b.antenna((x, y, 0.14), h, (0, 0, 0))
    b.lathe([(0.02, 0), (0.15, 0.04), (0.19, 0.1), (0.17, 0.095), (0.02, 0.025)], (-0.52, -0.3, 0.32), "paint_primary",
            axis=(-0.6, -0.4, 0.7), seg=20)
    b.cyl((-0.52, -0.3, 0.14), (-0.52, -0.3, 0.33), 0.03, "metal_dark", seg=8)
    b.rail([(-0.78, 0.1, 0.14), (-0.78, -0.78, 0.14), (-0.1, -0.78, 0.14)], 0.11)
    flood(b, (0.74, -0.74, 0.14), V((-1, 1, -0.5)), "lamp_1")

    dish = m.part("dish", (0, 0, 1.95))
    dish.cyl((0, 0, 1.91), (0, 0, 2.06), 0.085, "metal_dark", seg=16, bevel=0.015)
    dish.box((0.2, 0.2, 0.14), (-0.02, 0, 2.12), "paint_accent", 0.03)

    def curve(y):
        return 0.04 + 0.42 * y * y

    # Reflector: vertical slats on a curved frame, gaps let the storm wind through.
    for i in range(15):
        y = -0.63 + 0.09 * i
        h = 0.2 - 0.11 * (y / 0.63) ** 2
        slope = math.degrees(math.atan(0.84 * y))
        dish.box((0.022, 0.07, h * 2), (curve(y), y, 2.22), "paint_primary", 0.006, rot=("Z", -slope))
    for z in (2.13, 2.31):
        dish.tube([(curve(y) - 0.025, y, z) for y in (-0.66, -0.44, -0.22, 0, 0.22, 0.44, 0.66)], 0.018, "metal_dark", seg=8)
    for s in (-1, 1):
        dish.cyl((-0.06, s * 0.05, 2.14), (curve(0.4) - 0.02, s * 0.4, 2.22), 0.016, "metal_bare", seg=8)
        dish.cyl((curve(0.6), s * 0.6, 2.22), (0.42, 0, 2.22), 0.009, "metal_bare", seg=6)
    dish.box((0.08, 0.1, 0.08), (0.42, 0, 2.22), "metal_dark", 0.02)
    dish.box((0.01, 0.06, 0.04), (0.377, 0, 2.22), "glass_glow", 0)
    dish.cyl((-0.08, 0, 2.18), (-0.24, 0, 2.18), 0.055, "metal_dark", seg=12, bevel=0.012)
    dish.antenna((-0.04, 0, 2.19), 0.36, (-0.04, 0, 0))
    dish.lamp((-0.09, 0.07, 2.2), -X, 0.018, "lamp_0")
    detail(m, b)


def detail(m, b):
    """Sensor hut fittings, cable trunk and signage."""
    b.hose([(0.05, -0.02, 0.55), (0.06, -0.03, 0.95), (0.055, -0.03, 1.4), (0.05, -0.02, 1.86)], 0.013, count=4,
           gap=(0, 0.03, 0))
    door(b, (-0.315, 0.0, 0.3), (-1, 0, 0), 0.17, 0.24)
    cabinet(b, (-0.59, 0.39, 0.3), (0, -1, 0))
    roof_unit(b, (0.12, 0.08, 0.52), 0.19)
    roof_unit(b, (-0.59, 0.56, 0.4), 0.18)
    b.sensors((0.24, -0.22, 0.58), (1, -1, 0))
    for i in range(4):
        a = math.tau * i / 4 + 0.4
        d, q = V((math.cos(a), math.sin(a), 0)), V((-math.sin(a), math.cos(a), 0))
        b.piston(d * 0.66 + Z * 0.14, d * 0.44 + Z * 0.55, 0.022)
        for k in range(8):
            t = math.tau * k / 8
            b.bolt(d * 0.56 + V((math.cos(t) * 0.075, math.sin(t) * 0.075, 0.14)), Z, 0.01)
        for z, r in ((0.62, 0.41), (1.45, 0.21)):
            b.box((0.07, 0.07, 0.05), d * r + Z * z, "paint_accent", 0.01, rot=("Z", math.degrees(a)))
    pipe(b, [(0.46, -0.58, 0.22), (0.12, -0.58, 0.22), (0.12, -0.28, 0.22)], 0.03)
    b.placard("emblem", (-0.14, -0.298, 0.24), (0, -1, 0), (0.15, 0.15))
    b.placard("number", (0.12, -0.298, 0.23), (0, -1, 0), (0.1, 0.1), "paint_trim")
    b.placard("karst", (0.0, -0.37, 1.04), (0, -1, 0), (0.24, 0.055), "paint_trim", bolts=False)
    b.decal("clear", (-0.35, -0.68, 0.1565), Z, (0.34, 0.075), up=Y, under="metal_bare")
    anchors(b, [(sx * 0.72, sy * 0.2) for sx in (-1, 1) for sy in (-1, 1)], 0.156)
    b.toolbox((0.62, 0.3, 0.2), (0.18, 0.12, 0.11))
    dish = m.get("dish")
    dish.hose([(-0.08, -0.04, 2.1), (-0.14, -0.08, 2.06), (-0.08, -0.06, 1.99)], 0.01, count=2, clamps=False)
    dish.placard("emblem", (-0.125, 0, 2.12), -X, (0.11, 0.11), bolts=False)
    dish.sensors((0.0, -0.14, 2.12), X)
