"""Headquarters: a pile driven into the rock by three hydraulic spikes, guyed central mast, two command blocks."""
import math

from kit import V, X, Y, Z
from works import block, crate, deck, flood, foundation, hazard, ladder, lattice, pipe, tank, window
from works import anchors, cabinet, door, roof_unit, valve


def build(m):
    b = m.root
    foundation(b, 1.47, 1.47, 0.08)
    deck(b, -1.2, 1.2, -1.2, 1.2, 0.08)

    # Central drum gripping the mast.
    b.lathe([(0.62, 0.14), (0.62, 0.22), (0.54, 0.34), (0.5, 0.56), (0.42, 0.66), (0.26, 0.7), (0, 0.7)], (0, 0, 0),
            "paint_primary", seg=12, bevel=0.015)
    b.lathe([(0.52, 0.42), (0.545, 0.43), (0.545, 0.49), (0.52, 0.5)], (0, 0, 0), "paint_accent", seg=12)
    for i in range(12):
        a = math.tau * (i + 0.5) / 12
        d = V((math.cos(a), math.sin(a), 0))
        b.cyl(d * 0.6 + Z * 0.14, d * 0.5 + Z * 0.56, 0.026, "metal_dark", seg=8)
        if i % 2:
            b.lamp(d * 0.55 + Z * 0.37, d, 0.02)
    for r, z in ((0.3, 0.72), (0.23, 0.8)):
        b.cyl((0, 0, z - 0.03), (0, 0, z + 0.03), r, "metal_dark", seg=24, bevel=0.015)
    lattice(b, (0, 0, 0.78), 0.23, 0.07, 1.65, bays=6, r=0.03)
    b.cyl((0, 0, 0.8), (0, 0, 2.42), 0.05, "metal_bare", seg=12)
    for z, r in ((1.55, 0.27), (2.42, 0.14)):
        b.cyl((0, 0, z), (0, 0, z + 0.035), r, "metal_dark", seg=12)
        b.rail([(r * math.cos(t), r * math.sin(t), z + 0.035) for t in (math.tau * i / 8 for i in range(9))], 0.1)
    b.cyl((0, 0, 2.45), (0, 0, 2.62), 0.07, "paint_accent", seg=12, bevel=0.015)
    b.lamp((0.07, 0, 2.55), X, 0.03, "lamp_0")
    b.lamp((-0.07, 0, 2.55), -X, 0.03, "lamp_1")
    b.antenna((0, 0.04, 2.62), 0.4, (0, 0, 0))
    ladder(b, (0.0, -0.22, 0.82), (0.0, -0.11, 1.55), X)
    for z, a in ((1.75, 0.3), (2.05, 2.6)):
        d = V((math.cos(a), math.sin(a), 0))
        b.cyl(d * 0.05 + Z * z, d * 0.3 + Z * z, 0.012, "metal_bare", seg=6)
        b.box((0.05, 0.11, 0.22), d * 0.32 + Z * z, "paint_primary", 0.015, rot=("Z", math.degrees(a)))

    # Three spikes: collar, jacks, shaft biting into the rock, guy cable to the mast.
    for ang in (90, 210, 330):
        a = math.radians(ang)
        d, q = V((math.cos(a), math.sin(a), 0)), V((-math.sin(a), math.cos(a), 0))
        c = d * 1.18
        b.cyl(c + Z * 0.06, c + Z * 0.2, 0.17, "metal_dark", seg=8, bevel=0.025)
        b.cyl(c + Z * 0.2, c + Z * 0.3, 0.13, "paint_accent", seg=8, bevel=0.02)
        b.cyl(c + Z * 0.3, c + Z * 0.58, 0.07, "metal_bare", seg=14)
        for z in (0.36, 0.42, 0.48):
            b.cyl(c + Z * z, c + Z * (z + 0.025), 0.085, "metal_dark", seg=14)
        b.cyl(c + Z * 0.58, c + Z * 0.66, 0.11, "metal_dark", seg=8, bevel=0.02)
        for s in (-1, 1):
            b.piston(d * 0.52 + q * s * 0.2 + Z * 0.52, c + q * s * 0.09 + Z * 0.24, 0.032)
        b.hull([d * r + q * s * w + Z * z for r, w, z in ((0.55, 0.11, 0.14), (1.02, 0.08, 0.14), (0.55, 0.09, 0.27),
                (1.02, 0.06, 0.2)) for s in (-1, 1)], "paint_primary", 0.015)
        b.cyl(c + Z * 0.66, d * 0.05 + Z * 2.4, 0.008, "metal_dark", seg=5, bevel=0)
        for i in range(6):
            t = math.tau * i / 6
            b.bolt(c + V((math.cos(t) * 0.14, math.sin(t) * 0.14, 0.2)), Z, 0.018)

    # Command block (west) and workshop (east), both facing the front yard.
    block(b, -1.13, -0.62, -0.22, 0.75, 0.14, 0.64)
    block(b, -1.08, -0.7, -0.05, 0.55, 0.63, 0.86, "paint_accent", 0.08, ribs=False)
    for y in (0.14, 0.36):
        window(b, (-0.705, y, 0.74), X, 0.14)
    for y in (-0.04, 0.24, 0.52):
        window(b, (-0.605, y, 0.44), X, 0.16)
    window(b, (-0.875, -0.235, 0.44), -Y, 0.22)
    block(b, 0.64, 1.14, -0.06, 0.52, 0.14, 0.52)
    for y in (0.08, 0.26, 0.42):
        b.cyl((0.72, y, 0.52), (1.06, y, 0.52), 0.06, "metal_dark", seg=12, bevel=0.015)
    b.box((0.02, 0.3, 0.24), (1.165, 0.23, 0.26), "metal_dark")
    b.stripes((1.178, 0.13, 0.26), 5, (0, 0.05, 0), (0.008, 0.02, 0.22), "metal_bare")

    for x in (-0.95, -0.66):
        tank(b, (x, 0.98, 0.14), 0.12, 0.46)
    pipe(b, [(-0.54, 0.98, 0.3), (-0.42, 0.98, 0.3), (-0.42, 0.55, 0.3), (-0.3, 0.45, 0.3)], 0.035)

    # Loading crane, north-east.
    b.cyl((0.95, 0.98, 0.14), (0.95, 0.98, 0.72), 0.055, "metal_dark", seg=12)
    b.box((0.18, 0.18, 0.14), (0.95, 0.98, 0.76), "paint_accent", 0.025)
    b.hull([(x, y, z) for x, w, h0, h1 in ((0.95, 0.04, 0.78, 0.86), (0.35, 0.02, 0.82, 0.86))
            for y in (0.98 - w, 0.98 + w) for z in (h0, h1)], "paint_primary", 0.008)
    b.piston((0.95, 0.98, 0.56), (0.68, 0.98, 0.8), 0.025)
    b.cyl((0.4, 0.98, 0.82), (0.4, 0.98, 0.45), 0.006, "metal_dark", seg=5)
    crate(b, (0.4, 0.98, 0.29), 0.16)

    for x, y, s, a in ((0.34, -0.9, 0.18, 8), (0.55, -0.95, 0.14, -14), (0.45, -0.68, 0.16, 3), (0.36, -0.9, 0.11, 30)):
        crate(b, (x, y, 0.14 if s > 0.12 else 0.28), s, "paint_accent" if a > 0 else "paint_primary", a)
    b.hatch((-0.55, -0.82, 0.15), 0.13)
    hazard(b, (-0.3, -1.16), (0.3, -1.16), 0.155)
    for i, (x, y) in enumerate(((-1.14, -1.14), (1.14, -1.14), (1.14, 1.14), (-1.14, 1.14))):
        flood(b, (x, y, 0.14), V((-x, -y, -1.0)), f"lamp_{i + 2}")
    b.rail([(-1.18, -0.72, 0.14), (-1.18, -1.18, 0.14), (-0.45, -1.18, 0.14)], 0.12)
    b.rail([(0.45, -1.18, 0.14), (1.18, -1.18, 0.14), (1.18, -0.2, 0.14)], 0.12)
    b.rail([(0.3, 1.18, 0.14), (0.72, 1.18, 0.14)], 0.12)
    detail(m, b)


def detail(m, b):
    """Doors, cabinets, cooling gear, cable runs and signage."""
    door(b, (-0.875, -0.215, 0.27), (0, -1, 0), 0.17, 0.24)
    door(b, (0.89, -0.075, 0.27), (0, -1, 0), 0.16, 0.23)
    cabinet(b, (-0.6, 0.66, 0.34), (1, 0, 0))
    cabinet(b, (0.63, 0.1, 0.34), (-1, 0, 0), "hot")
    roof_unit(b, (-0.9, 0.62, 0.64), 0.2)
    roof_unit(b, (-0.875, 0.32, 0.86), 0.17)
    b.sensors((-0.72, 0.05, 0.9), X)
    b.antenna((-1.0, 0.0, 0.86), 0.45, (0, 0, 0))
    b.ladder((-0.62, -0.12, 0.14), (-0.62, -0.12, 0.66), 0.09, (0.05, 0, 0))
    b.rail([(-1.1, -0.19, 0.64), (-0.65, -0.19, 0.64)], 0.09)
    for y0 in (-0.35, 0.6):
        b.hose([(-0.6, y0, 0.19), (-0.42, y0 * 0.7, 0.19), (-0.3, y0 * 0.45, 0.22), (-0.28, y0 * 0.35, 0.36)], 0.022,
               count=3, gap=(0, 0.052, 0))
    b.hose([(0.66, 0.2, 0.19), (0.52, 0.22, 0.19), (0.4, 0.18, 0.24), (0.36, 0.14, 0.4)], 0.024, count=2,
           gap=(0, 0.055, 0))
    # Inner machinery behind the drum: pump manifold and valves.
    pipe(b, [(-0.3, 0.62, 0.2), (0.3, 0.62, 0.2), (0.42, 0.45, 0.2)], 0.045)
    for x in (-0.2, 0.05, 0.25):
        valve(b, (x, 0.62, 0.24), (0, 0, 1))
        b.cyl((x, 0.62, 0.2), (x, 0.5, 0.3), 0.025, "metal_dark", seg=10)
    # Signage.
    b.placard("emblem", (0.0, -0.575, 0.3), (0, -1, 0.35), (0.22, 0.22))
    b.placard("emblem", (-0.89, 0.25, 0.875), (0, 0, 1), (0.3, 0.3), "paint_accent", up=(0, 1, 0))
    b.placard("number", (-0.605, 0.66, 0.54), X, (0.12, 0.12))
    b.placard("karst", (0.89, -0.085, 0.45), (0, -1, 0), (0.32, 0.075), "paint_trim")
    b.decal("clear", (0.0, -1.0, 0.1565), Z, (0.4, 0.09), up=Y, under="metal_bare")
    b.decal("tow", (-0.55, -0.82, 0.163), Z, (0.18, 0.18), up=Y, under="paint_primary")
    anchors(b, [(sx * 1.08, sy * y) for sx in (-1, 1) for sy in (-1, 1) for y in (0.82,)], 0.156)
    for x, y in ((0.95, 0.98), (-0.95, 0.98), (-0.66, 0.98)):
        for i in range(8):
            a = math.tau * i / 8
            b.bolt((x + math.cos(a) * 0.11, y + math.sin(a) * 0.11, 0.165), Z, 0.014)
    b.roll((0.62, -0.78, 0.19), (0.86, -0.68, 0.19), 0.055)
    b.roll((0.64, -0.9, 0.19), (0.9, -0.82, 0.19), 0.055, "paint_accent")
    b.toolbox((0.98, -0.55, 0.2), (0.2, 0.12, 0.11))
