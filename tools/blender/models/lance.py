"""Defence turret: anchored hexagonal plinth, yoked head with a long coil-wound emitter ending in a split tip."""
import math

from kit import V, X, Y, Z
from works import deck, foundation, hazard, pipe, window
from works import anchors


def build(m):
    b = m.root
    foundation(b, 0.48, 0.48, 0.06, seed=6)
    b.lathe([(0.4, 0.05), (0.4, 0.12), (0.33, 0.18), (0.27, 0.42), (0.3, 0.46), (0.26, 0.5), (0, 0.5)], (0, 0, 0),
            "paint_primary", seg=6, bevel=0.018)
    for i in range(6):
        a = math.tau * i / 6
        d, q = V((math.cos(a), math.sin(a), 0)), V((-math.sin(a), math.cos(a), 0))
        b.hull([d * r + q * s * 0.035 + Z * z for r, z in ((0.3, 0.05), (0.46, 0.05), (0.27, 0.3), (0.31, 0.3),
                (0.46, 0.1)) for s in (-1, 1)], "metal_dark", 0.01)
        b.cyl(d * 0.43 + Z * 0.09, d * 0.43 + Z * 0.14, 0.03, "metal_bare", seg=8)
        m2 = a + math.tau / 12
        n = V((math.cos(m2), math.sin(m2), 0))
        b.box((0.015, 0.1, 0.1), n * 0.272 + Z * 0.26, "paint_accent", 0.008, rot=("Z", math.degrees(m2)))
        b.box((0.012, 0.07, 0.014), n * 0.263 + Z * 0.36, "glass_glow", 0, rot=("Z", math.degrees(m2)))
        b.tube([n * 0.37 + Z * 0.08, n * 0.36 + Z * 0.24, n * 0.24 + Z * 0.42], 0.018, "rubber")
    b.cyl((0, 0, 0.49), (0, 0, 0.55), 0.24, "metal_dark", seg=20, bevel=0.012)

    t = m.part("turret", (0, 0, 0.55))
    t.cyl((0, 0, 0.55), (0, 0, 0.61), 0.215, "paint_accent", seg=20, bevel=0.015)
    for i in range(10):
        a = math.tau * i / 10
        t.bolt((math.cos(a) * 0.19, math.sin(a) * 0.19, 0.61), Z, 0.012)
    for s in (-1, 1):
        t.prism([(-0.17, 0.59), (0.12, 0.59), (0.07, 0.87), (-0.07, 0.87)], s * 0.12, s * 0.18, "paint_primary", 0.018)
        t.cyl((0, s * 0.18, 0.79), (0, s * 0.215, 0.79), 0.055, "metal_dark", seg=14, bevel=0.01)
        t.bolt((0, s * 0.215, 0.79), Y * s, 0.028)
        t.piston((-0.15, s * 0.1, 0.62), (0.05, s * 0.1, 0.73), 0.022)
    t.box((0.14, 0.24, 0.14), (-0.19, 0, 0.68), "paint_primary", 0.03)
    t.vent((0.09, 0.18), (-0.19, 0, 0.752), slats=4)
    t.lamp((0.12, -0.15, 0.66), X, 0.022, "lamp_0")
    t.antenna((-0.22, 0.09, 0.75), 0.28)

    gun = m.part("barrel", (0, 0, 0.79), t)
    gun.box((0.26, 0.2, 0.16), (-0.04, 0, 0.79), "paint_primary", 0.04)
    gun.box((0.1, 0.212, 0.04), (-0.05, 0, 0.8), "paint_accent", 0.01)
    gun.cyl((-0.26, 0, 0.79), (-0.15, 0, 0.79), 0.07, "metal_dark", seg=16, bevel=0.015)
    gun.cyl((-0.285, 0, 0.79), (-0.26, 0, 0.79), 0.04, "glass_glow", seg=12)
    gun.cyl((0.08, 0, 0.79), (0.6, 0, 0.79), 0.028, "metal_bare", r2=0.02, seg=14)
    for i in range(7):
        x = 0.14 + i * 0.058
        r = 0.066 - i * 0.004
        gun.cyl((x, 0, 0.79), (x + 0.026, 0, 0.79), r, "metal_dark", seg=16, bevel=0.007)
    for s in (-1, 1):
        gun.tube([(0.06, s * 0.085, 0.79), (0.3, s * 0.075, 0.79), (0.52, s * 0.045, 0.79)], 0.01, "rubber")
        gun.hull([(x, y, 0.79 + s * z) for x, z0, z1 in ((0.56, 0.022, 0.06), (0.66, 0.03, 0.055), (0.8, 0.012, 0.02))
                  for y in (-0.016, 0.016) for z in (z0, z1)], "paint_accent", 0.006)
    gun.cyl((0.6, 0, 0.79), (0.68, 0, 0.79), 0.014, "glass_glow", r2=0.004, seg=8, bevel=0)
    m.empty("muzzle_0", (0.82, 0, 0.79), gun)
    detail(m, b)


def detail(m, b):
    """Ammunition lockers, power feeds, head armour and markings."""
    for a in (30, 150, 270):
        d = V((math.cos(math.radians(a)), math.sin(math.radians(a)), 0))
        b.box((0.09, 0.13, 0.09), d * 0.34 + Z * 0.17, "paint_trim", 0.014, rot=("Z", a))
        b.decal("voltage", d * 0.3865 + Z * 0.19, d, (0.1, 0.025), under="paint_trim")
    b.hose([(0.3, -0.3, 0.09), (0.22, -0.36, 0.11), (0.05, -0.37, 0.16), (0.0, -0.29, 0.34)], 0.014, count=3,
           gap=(0, 0, 0.03))
    b.placard("emblem", (0.0, -0.385, 0.27), (0, -1, 0.25), (0.14, 0.14), bolts=False)
    anchors(b, [(sx * 0.38, sy * 0.38) for sx in (-1, 1) for sy in (-1, 1)], 0.06)
    for i in range(24):
        a = math.tau * i / 24
        b.box((0.02, 0.016, 0.022), (math.cos(a) * 0.243, math.sin(a) * 0.243, 0.53), "metal_bare", 0,
              rot=("Z", math.degrees(a)))
    t = m.get("turret")
    for s in (-1, 1):
        t.slab([(-0.12, s * 0.182, 0.62), (0.08, s * 0.182, 0.62), (0.05, s * 0.182, 0.73), (-0.1, s * 0.182, 0.73)],
               0.02, "paint_trim", out=(0, s, 0))
        t.placard("number" if s > 0 else "stripes", (-0.02, s * 0.206, 0.675), (0, s, 0), (0.07, 0.07), "paint_primary",
                  bolts=False)
        t.hose([(-0.24, s * 0.08, 0.66), (-0.2, s * 0.16, 0.62), (-0.08, s * 0.14, 0.62)], 0.012, count=2,
               clamps=False)
    t.sensors((0.1, 0.17, 0.72), X)
    gun = m.get("barrel")
    gun.placard("hot", (-0.04, -0.102, 0.82), (0, -1, 0), (0.14, 0.035), "paint_trim", bolts=False)
    gun.placard("chevrons", (-0.03, 0.0, 0.872), (0, 0, 1), (0.08, 0.08), "paint_accent", bolts=False)
    for s in (-1, 1):
        gun.hose([(-0.2, s * 0.07, 0.81), (-0.1, s * 0.12, 0.85), (0.04, s * 0.11, 0.82), (0.09, s * 0.07, 0.8)], 0.012,
                 count=2, clamps=False)
