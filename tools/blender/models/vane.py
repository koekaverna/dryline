"""Power: a twisted three-blade vertical rotor around a mast that ends in a lightning rod."""
import math

import bmesh
from kit import V, X, Y, Z
from works import block, deck, flood, foundation, ladder, pipe, window

BASE, TOP = 0.78, 1.95
from works import anchors, cabinet, door, roof_unit, valve


def blade(p, start, mat, r=0.56, chord=0.22, twist=math.radians(105), steps=16):
    """Helical aerofoil strip."""
    bm = bmesh.new()
    rings = []
    for i in range(steps + 1):
        k = i / steps
        a = start + twist * k
        z = BASE + (TOP - BASE) * k
        d, t = V((math.cos(a), math.sin(a), 0)), V((-math.sin(a), math.cos(a), 0))
        rr = r * (0.82 + 0.18 * math.sin(math.pi * k))
        c = chord * (0.6 + 0.4 * math.sin(math.pi * k))
        rings.append([bm.verts.new(d * (rr + o) + t * s + Z * z)
                      for s, o in ((c / 2, 0), (c * 0.12, 0.028), (-c / 2, 0.006), (c * 0.12, -0.012))])
    for lo, hi in zip(rings, rings[1:]):
        for j in range(4):
            bm.faces.new((lo[j], lo[(j + 1) % 4], hi[(j + 1) % 4], hi[j]))
    bm.faces.new(rings[0][::-1])
    bm.faces.new(rings[-1])
    p._take(bm, mat)


def build(m):
    b = m.root
    foundation(b, 0.97, 0.97, 0.08, seed=2)
    deck(b, -0.78, 0.78, -0.78, 0.78, 0.08)
    b.lathe([(0.44, 0.14), (0.44, 0.2), (0.3, 0.42), (0.2, 0.52), (0.14, 0.58), (0, 0.58)], (0, 0, 0),
            "paint_primary", seg=8, bevel=0.018)
    for i in range(4):
        a = math.tau * i / 4 + math.pi / 4
        d, q = V((math.cos(a), math.sin(a), 0)), V((-math.sin(a), math.cos(a), 0))
        b.hull([d * r + q * s * 0.035 + Z * z for r, z in ((0.3, 0.14), (0.72, 0.14), (0.14, 0.66), (0.22, 0.66))
                for s in (-1, 1)], "paint_accent", 0.012)
        b.cyl(d * 0.68 + Z * 0.13, d * 0.68 + Z * 0.19, 0.07, "metal_dark", seg=8, bevel=0.012)
        b.bolt(d * 0.68 + Z * 0.19, Z, 0.03)
    b.cyl((0, 0, 0.55), (0, 0, TOP + 0.12), 0.055, "metal_bare", seg=16)
    b.cyl((0, 0, 0.58), (0, 0, 0.7), 0.13, "metal_dark", seg=20, bevel=0.02)
    # Lightning rod on a stack of insulators.
    for i in range(5):
        z = TOP + 0.14 + i * 0.05
        b.lathe([(0.035, 0), (0.085 - i * 0.008, 0.012), (0.035, 0.035)], (0, 0, z), "paint_accent", seg=16)
    b.cyl((0, 0, TOP + 0.1), (0, 0, TOP + 0.42), 0.028, "metal_dark", seg=10)
    b.cyl((0, 0, TOP + 0.4), (0, 0, TOP + 0.85), 0.014, "metal_bare", r2=0.002, seg=8, bevel=0)
    b.lathe([(0.1, 0), (0.112, 0.012), (0.1, 0.024), (0.088, 0.012), (0.1, 0)], (0, 0, TOP + 0.5), "metal_bare", seg=20)
    for i in range(3):
        a = math.tau * i / 3
        b.cyl((0, 0, TOP + 0.45), (0.1 * math.cos(a), 0.1 * math.sin(a), TOP + 0.512), 0.006, "metal_bare", seg=5)
    b.lamp((0.04, 0, TOP + 0.3), X, 0.018, "lamp_0")

    rotor = m.part("rotor", (0, 0, BASE))
    for z in (BASE + 0.03, (BASE + TOP) / 2, TOP - 0.03):
        rotor.cyl((0, 0, z - 0.035), (0, 0, z + 0.035), 0.09, "metal_dark", seg=16, bevel=0.012)
    for i in range(3):
        a = math.tau * i / 3
        blade(rotor, a, "paint_primary")
        for k in (0.03, 0.5, 0.97):
            z = BASE + (TOP - BASE) * k
            t = a + math.radians(105) * k
            rr = 0.56 * (0.82 + 0.18 * math.sin(math.pi * k))
            end = V((math.cos(t) * rr, math.sin(t) * rr, z))
            rotor.cyl((0, 0, z), end, 0.016, "metal_bare", seg=8)
            rotor.box((0.08, 0.1, 0.05), end, "paint_accent", 0.012, rot=("Z", math.degrees(t)))

    # Transformer cabinets and capacitor bank with glowing sight glasses.
    block(b, -0.74, -0.38, 0.34, 0.72, 0.14, 0.46)
    window(b, (-0.56, 0.325, 0.32), -Y, 0.16, 0.05, "glass_glow")
    block(b, 0.38, 0.72, -0.72, -0.42, 0.14, 0.36, "paint_accent", 0.05)
    window(b, (0.55, -0.735, 0.26), -Y, 0.14, 0.04, "glass_glow")
    for i in range(3):
        x = 0.42 + i * 0.13
        b.cyl((x, 0.56, 0.14), (x, 0.56, 0.4), 0.055, "metal_dark", seg=14, bevel=0.012)
        b.cyl((x, 0.56, 0.27), (x, 0.56, 0.3), 0.063, "glass_glow", seg=14)
        for k in range(3):
            b.cyl((x, 0.56, 0.41 + k * 0.03), (x, 0.56, 0.425 + k * 0.03), 0.032, "paint_primary", seg=10)
        b.tube([(x, 0.56, 0.5), (x - 0.12, 0.34, 0.62), (0.06, 0.08, 0.66)], 0.012, "rubber")
    b.tube([(-0.5, 0.45, 0.46), (-0.3, 0.25, 0.3), (-0.2, 0.12, 0.48)], 0.028, "rubber")
    b.tube([(0.45, -0.5, 0.36), (0.3, -0.3, 0.22), (0.2, -0.18, 0.4)], 0.028, "rubber")
    pipe(b, [(-0.62, -0.62, 0.22), (-0.62, -0.1, 0.22), (-0.34, -0.02, 0.22)], 0.035)
    ladder(b, (0.0, -0.36, 0.14), (0.0, -0.12, 0.6), X)
    b.rail([(-0.76, -0.2, 0.14), (-0.76, -0.76, 0.14), (-0.2, -0.76, 0.14)], 0.11)
    b.rail([(0.76, 0.2, 0.14), (0.76, 0.76, 0.14), (0.3, 0.76, 0.14)], 0.11)
    b.hatch((-0.45, -0.45, 0.15), 0.09)
    flood(b, (-0.72, -0.72, 0.14), V((1, 1, -0.6)), "lamp_1")
    detail(m, b)


def detail(m, b):
    """Switchgear, coolant lines and signage."""
    door(b, (-0.735, 0.53, 0.27), (-1, 0, 0), 0.16, 0.22)
    cabinet(b, (-0.375, 0.53, 0.33), (1, 0, 0))
    cabinet(b, (0.375, -0.57, 0.27), (-1, 0, 0), "hot")
    roof_unit(b, (-0.56, 0.53, 0.46), 0.2)
    roof_unit(b, (0.55, -0.57, 0.36), 0.14)
    for i in range(4):
        a = math.tau * i / 4 + math.pi / 4
        d, q = V((math.cos(a), math.sin(a), 0)), V((-math.sin(a), math.cos(a), 0))
        b.piston(d * 0.55 + q * 0.07 + Z * 0.15, d * 0.2 + q * 0.07 + Z * 0.52, 0.022)
        b.hose([d * 0.62 - q * 0.07 + Z * 0.17, d * 0.42 - q * 0.08 + Z * 0.33, d * 0.16 - q * 0.07 + Z * 0.55], 0.012,
               count=2, gap=q * 0.03, clamps=False)
        for k in range(8):
            t = math.tau * k / 8
            b.bolt(d * 0.68 + V((math.cos(t) * 0.055, math.sin(t) * 0.055, 0.19)), Z, 0.009)
    for i in range(16):
        a = math.tau * i / 16
        b.box((0.035, 0.02, 0.06), (math.cos(a) * 0.14, math.sin(a) * 0.14, 0.64), "metal_bare", 0,
              rot=("Z", math.degrees(a)))
    valve(b, (-0.62, -0.35, 0.26), (0, 0, 1))
    b.placard("emblem", (0.0, -0.34, 0.34), (0, -1, 0.6), (0.17, 0.17))
    b.placard("number", (-0.56, 0.33, 0.21), (0, -1, 0), (0.09, 0.09), "paint_trim")
    b.placard("voltage", (0.55, 0.45, 0.27), (0, -1, 0), (0.24, 0.06), "paint_trim")
    b.decal("clear", (0.0, -0.66, 0.1565), Z, (0.36, 0.08), up=Y, under="metal_bare")
    anchors(b, [(sx * 0.7, sy * 0.2) for sx in (-1, 1) for sy in (-1, 1)], 0.156)
    b.toolbox((0.62, 0.3, 0.2), (0.18, 0.12, 0.11))
    rotor = m.get("rotor")
    for i in range(3):
        a = math.tau * i / 3 + math.radians(105) * 0.5
        rotor.placard("chevrons", (math.cos(a) * 0.592, math.sin(a) * 0.592, (BASE + TOP) / 2),
                      (math.cos(a), math.sin(a), 0), (0.09, 0.09), "paint_accent", bolts=False)
