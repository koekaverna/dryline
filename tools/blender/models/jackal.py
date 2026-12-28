"""Scout: narrow spine slung between four open wheels on long trailing arms, twin needle guns."""
from gear import wheel
from kit import V, X, Y, Z


def build(m):
    b = m.root
    for side, s in (("l", 1), ("r", -1)):
        for end, e in (("f", 1), ("b", -1)):
            hub = V((e * 0.29, s * 0.3, 0.14))
            w = m.part(f"wheel_{end}{side}", hub)
            wheel(w, hub, 0.14, 0.095, lugs=12)
            joint = V((e * 0.08, s * 0.11, 0.21))
            elbow = V((e * 0.22, s * 0.21, 0.25))
            b.cyl(joint - Y * s * 0.02, joint + Y * s * 0.035, 0.038, "metal_bare", seg=12)
            b.cyl(joint, elbow, 0.028, "paint_accent", seg=8)
            b.cyl(elbow, hub - Y * s * 0.06, 0.024, "paint_accent", seg=8)
            b.cyl(hub - Y * s * 0.085, hub - Y * s * 0.045, 0.048, "metal_dark", seg=12)
            b.cyl(joint - Z * 0.07, hub - Y * s * 0.07 - Z * 0.02, 0.012, "metal_bare", seg=6)
            top = V((e * 0.1, s * 0.09, 0.35))
            foot = elbow.lerp(hub - Y * s * 0.07, 0.5)
            b.piston(top, foot, 0.018)
            b.tube([foot + Z * 0.02 + X * e * k * 0.001 for k in (0, 1)], 0.02, "metal_dark", smooth=1)
            # Small mud guard riding the arm.
            b.hull([(hub.x + dx, hub.y + dy, z) for dy in (-0.05, 0.05)
                    for dx, z in ((-0.11, 0.27), (-0.05, 0.31), (0.05, 0.31), (0.11, 0.27),
                                  (-0.05, 0.296), (0.05, 0.296))], "paint_primary", 0.006)
            b.cyl((hub.x, hub.y - s * 0.055, 0.29), (elbow.x, elbow.y, 0.26), 0.008, "metal_dark", seg=5)

    # Spine: sharp nose, open seat tub, raised engine deck.
    b.hull([(0.43, -0.035, 0.2), (0.43, 0.035, 0.2), (0.43, -0.03, 0.235), (0.43, 0.03, 0.235),
            (0.12, -0.11, 0.17), (0.12, 0.11, 0.17), (0.1, -0.1, 0.32), (0.1, 0.1, 0.32)], "paint_primary", 0.016)
    b.box((0.28, 0.2, 0.09), (-0.02, 0, 0.2), "metal_dark", 0.02)
    for s in (-1, 1):
        b.hull([(x, s * y, z) for x, y, z in ((0.12, 0.085, 0.24), (0.12, 0.11, 0.24), (0.1, 0.08, 0.32),
                                              (0.1, 0.105, 0.32), (-0.16, 0.085, 0.24), (-0.16, 0.12, 0.24),
                                              (-0.16, 0.09, 0.34), (-0.16, 0.115, 0.34))], "paint_primary", 0.008)
    b.hull([(x, s * y, z) for s in (-1, 1) for x, y, z in (
        (-0.15, 0.12, 0.17), (-0.4, 0.085, 0.2), (-0.15, 0.11, 0.33), (-0.4, 0.075, 0.3))], "paint_primary", 0.018)
    b.vent((0.14, 0.11), (-0.29, 0, 0.322), rot=("Y", -7))
    b.plate((0.14, 0.11), (0.23, 0, 0.29), "paint_accent", rot=("Y", 15))
    b.box((0.05, 0.12, 0.1), (-0.07, 0, 0.29), "rubber", 0.018)
    b.box((0.03, 0.1, 0.035), (0.085, 0, 0.33), "metal_dark")
    b.box((0.012, 0.08, 0.02), (0.07, 0, 0.342), "glass_glow")
    b.tube([(0.09, -0.11, 0.3), (0.05, -0.1, 0.47), (-0.1, -0.1, 0.49), (-0.17, -0.11, 0.33)], 0.014, "metal_bare", smooth=4)
    b.tube([(0.09, 0.11, 0.3), (0.05, 0.1, 0.47), (-0.1, 0.1, 0.49), (-0.17, 0.11, 0.33)], 0.014, "metal_bare", smooth=4)
    b.cyl((0.05, -0.1, 0.47), (0.05, 0.1, 0.47), 0.012, "metal_bare", seg=6)
    for i, y in enumerate((-0.055, 0.055)):
        b.lamp((0.41, y, 0.245), X, 0.02, f"lamp_{i}")
        b.lamp((0.06, y, 0.487), X, 0.016)
    b.antenna((-0.37, 0.06, 0.3), 0.33, (-0.1, 0.02, 0))
    for i, s in enumerate((-1, 1)):
        b.tube([(-0.3, s * 0.09, 0.22), (-0.42, s * 0.1, 0.22), (-0.47, s * 0.11, 0.27)], 0.025, "metal_dark", seg=8)
        m.empty(f"exhaust_{i}", (-0.48, s * 0.11, 0.285))
    b.cyl((-0.42, -0.08, 0.17), (-0.42, 0.08, 0.17), 0.02, "metal_bare")

    for s in (-1, 1):
        b.box((0.08, 0.035, 0.11), (-0.24, s * 0.132, 0.25), "paint_accent", 0.01)
        b.box((0.085, 0.04, 0.012), (-0.24, s * 0.132, 0.275), "metal_dark", 0)
        b.rivets((0.14, s * 0.1, 0.283), (0.38, s * 0.04, 0.235), 5, r=0.006)
    b.tube([(-0.12, 0.08, 0.3), (-0.2, 0.1, 0.36), (-0.3, 0.05, 0.33)], 0.01, "rubber")

    # Gun ring behind the seat; barrels pass beside the roll hoops.
    b.cyl((-0.17, 0, 0.3), (-0.17, 0, 0.4), 0.05, "metal_dark", seg=12)
    t = m.part("turret", (-0.17, 0, 0.4))
    t.cyl((-0.17, 0, 0.39), (-0.17, 0, 0.5), 0.03, "metal_dark", seg=12)
    t.cyl((-0.17, 0, 0.39), (-0.17, 0, 0.42), 0.072, "paint_accent", seg=16)
    t.box((0.09, 0.1, 0.07), (-0.17, 0, 0.53), "paint_primary", 0.018)
    t.cyl((-0.17, -0.13, 0.53), (-0.17, 0.13, 0.53), 0.018, "metal_bare", seg=8)
    t.box((0.03, 0.035, 0.035), (-0.13, 0, 0.58), "metal_dark")
    t.lamp((-0.11, 0, 0.58), X, 0.012)
    gun = m.part("barrel", (-0.17, 0, 0.53), t)
    for i, s in enumerate((-1, 1)):
        y = s * 0.145
        gun.hull([(x, y + dy, 0.53 + dz) for x, k in ((-0.27, 0.8), (-0.21, 1), (-0.07, 1), (-0.03, 0.7))
                  for dy in (-0.032 * k, 0.032 * k) for dz in (-0.038 * k, 0.038 * k)], "paint_primary", 0.01)
        gun.cyl((-0.05, y, 0.53), (0.24, y, 0.53), 0.014, "metal_dark", seg=8)
        for x in (0.02, 0.06, 0.1):
            gun.cyl((x, y, 0.53), (x + 0.016, y, 0.53), 0.023, "metal_bare", seg=10)
        gun.cyl((0.22, y, 0.53), (0.27, y, 0.53), 0.022, "metal_dark", seg=8)
        gun.box((0.09, 0.045, 0.06), (-0.17, s * 0.19, 0.5), "paint_accent", 0.012)
        m.empty(f"muzzle_{i}", (0.28, y, 0.53), gun)
    detail(m, b)


def detail(m, b):
    """Suspension, roll cage gear, engine plumbing and markings."""
    for side, s in (("l", 1), ("r", -1)):
        for e in (1, -1):
            hub = V((e * 0.29, s * 0.3, 0.14))
            elbow = V((e * 0.22, s * 0.21, 0.25))
            joint = V((e * 0.08, s * 0.11, 0.21))
            b.spring(V((e * 0.11, s * 0.095, 0.34)), elbow.lerp(hub - Y * s * 0.07, 0.45), 0.027, 6, 0.0055)
            b.hose([joint + Z * 0.04, elbow + Z * 0.04, hub - Y * s * 0.08 + Z * 0.04], 0.006, count=2,
                   gap=(0.014, 0, 0), clamps=False)
            b.hinge(joint - X * 0.035, joint + X * 0.035, 0.016)
            b.decal("stripes", (hub.x, hub.y, 0.3115), Z, (0.07, 0.085), up=X)
        # Flank racks: fuel can, rolled net, rails.
        b.box((0.11, 0.05, 0.085), (0.01, s * 0.14, 0.225), "paint_trim", 0.014)
        b.box((0.035, 0.02, 0.02), (0.01, s * 0.14, 0.278), "metal_dark", 0.004)
        b.roll((-0.37, s * 0.125, 0.295), (-0.2, s * 0.15, 0.31), 0.028)
        b.rail([(-0.15, s * 0.125, 0.32), (0.09, s * 0.115, 0.31)], 0.035, 0.005)
        b.towhook((-0.41, s * 0.055, 0.2), -X, 0.016)
    b.towhook((0.445, 0, 0.19), X, 0.016)
    b.tube([(0.36, -0.07, 0.19), (0.47, -0.06, 0.19), (0.47, 0.06, 0.19), (0.36, 0.07, 0.19)], 0.008, "metal_bare",
           seg=6, smooth=1)
    # Exposed engine: finned heads, manifold, belts.
    for k in range(5):
        b.box((0.012, 0.075, 0.05), (-0.36 + 0.03 * k, 0, 0.165), "metal_bare", 0)
    b.cyl((-0.39, -0.06, 0.2), (-0.2, -0.06, 0.2), 0.018, "metal_dark", seg=8)
    b.hose([(-0.21, 0.02, 0.325), (-0.25, 0.07, 0.36), (-0.34, 0.08, 0.32)], 0.007, count=2)
    b.louvres((-0.402, 0, 0.245), 0.11, 0.07, 0.02, facing=-X, slats=4)
    b.sensors((0.16, 0, 0.345), X)
    b.toolbox((-0.33, -0.01, 0.345), (0.08, 0.07, 0.035))
    n = V((0.26, 0, 0.97))
    b.decal("emblem", (0.232, 0, 0.3), n, (0.095, 0.095), up=X, under="paint_accent")
    for s in (-1, 1):
        flank = V((0, s, 0.12))
        b.placard("number" if s > 0 else "emblem", (-0.02, s * 0.128, 0.3), flank, (0.062, 0.062), bolts=False)
    t = m.get("turret")
    t.hose([(-0.2, 0.05, 0.53), (-0.25, 0.0, 0.49), (-0.21, -0.04, 0.42)], 0.008, count=2, clamps=False)
    t.box((0.05, 0.09, 0.05), (-0.235, 0, 0.53), "paint_trim", 0.01)
    gun = m.get("barrel")
    for s in (-1, 1):
        gun.number((-0.14, s * 0.2127, 0.5), (0, s, 0), 0.042, under="paint_accent")
